//! Persistence, adblock, passwords/autofill, downloads, browser import, places/autocomplete, and favicons.

use super::*;

impl BrowserRuntime {
    /// Spawns background favicon fetches for explicit user tile actions (never called at startup).
    pub(in crate::runtime) fn spawn_fetch_site_favicons(&self, urls: Vec<String>, force: bool, announce: bool) {
        let mut to_fetch: Vec<String> = Vec::new();
        {
            let Ok(store) = self.favicons.read() else {
                return;
            };
            for raw in urls {
                let u = raw.trim();
                if !(u.starts_with("https://") || u.starts_with("http://")) {
                    continue;
                }
                if !force && store.lookup_key_for_url(u, false).is_some() {
                    continue;
                }
                if !to_fetch.iter().any(|existing| existing.eq_ignore_ascii_case(u)) {
                    to_fetch.push(u.to_string());
                    if to_fetch.len() >= 16 {
                        break;
                    }
                }
            }
        }
        if to_fetch.is_empty() {
            if announce {
                let _ = self.proxy.send_event(UserEvent::SiteFaviconBatchDone {
                    fetched: 0,
                    announce: true,
                });
            }
            return;
        }
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let mut fetched = 0usize;
            for url in to_fetch {
                if let Some((origins, favicon_uri, bytes)) = fetch_favicon_for_url(&url) {
                    fetched += 1;
                    let _ = proxy.send_event(UserEvent::SiteFaviconFetched {
                        origins,
                        favicon_uri,
                        bytes,
                    });
                }
            }
            let _ = proxy.send_event(UserEvent::SiteFaviconBatchDone { fetched, announce });
        });
    }

    pub(in crate::runtime) fn save_session(&self) {
        self.session_dirty.store(false, Ordering::Release);
        if let Err(err) = self.session.save_to_disk(&self.session_path) {
            eprintln!("[chromanion] failed to save session: {err}");
        }
    }

    pub(in crate::runtime) fn schedule_save_session(&mut self) {
        self.session_dirty.store(true, Ordering::Release);
        self.ensure_persistence_flush_timer();
    }

    pub(in crate::runtime) fn save_bookmarks(&self) {
        if let Err(err) = self.places.save_bookmarks(&self.bookmarks_path) {
            eprintln!("[chromanion] failed to save bookmarks: {err}");
        }
    }

    pub(in crate::runtime) fn save_history(&self) {
        self.history_dirty.store(false, Ordering::Release);
        if let Err(err) = self.places.save_history(&self.history_path) {
            eprintln!("[chromanion] failed to save history: {err}");
        }
    }

    pub(in crate::runtime) fn schedule_save_history(&mut self) {
        self.history_dirty.store(true, Ordering::Release);
        self.ensure_persistence_flush_timer();
    }

    pub(in crate::runtime) fn ensure_persistence_flush_timer(&mut self) {
        if self.persistence_flush_scheduled {
            return;
        }
        self.persistence_flush_scheduled = true;
        let proxy = self.proxy.clone();
        std::thread::Builder::new()
            .name("chromanion-persist-debounce".into())
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(PERSISTENCE_DEBOUNCE_MS));
                let _ = proxy.send_event(UserEvent::PersistenceFlushTick);
            })
            .ok();
    }

    pub(in crate::runtime) fn flush_dirty_persistence(&mut self) {
        self.persistence_flush_scheduled = false;
        if self.history_dirty.swap(false, Ordering::AcqRel) {
            if let Err(err) = self.places.save_history(&self.history_path) {
                eprintln!("[chromanion] failed to flush history: {err}");
            }
        }
        if self.session_dirty.swap(false, Ordering::AcqRel) {
            if let Err(err) = self.session.save_to_disk(&self.session_path) {
                eprintln!("[chromanion] failed to flush session: {err}");
            }
        }
        self.adblock.flush_meta();
    }

    pub(in crate::runtime) fn adblock_config_from_settings(&self) -> AdblockConfig {
        AdblockConfig {
            enabled: self.session.settings.adblock_enabled,
            easylist: self.session.settings.adblock_easylist,
            easyprivacy: self.session.settings.adblock_easyprivacy,
            ublock_filters: self.session.settings.adblock_ublock_filters,
            liste_fr: self.session.settings.adblock_liste_fr,
        }
    }

    pub(in crate::runtime) fn sync_adblock_from_settings(&mut self, rebuild_if_lists_changed: bool) {
        let cfg = self.adblock_config_from_settings();
        let lists_changed = self.adblock.set_config(cfg);
        self.adblock
            .set_whitelisted_domains(&self.session.settings.adblock_whitelisted_domains);
        self.sync_adblock_scripts_and_cosmetics_all();
        if rebuild_if_lists_changed && lists_changed {
            self.start_adblock_local_rebuild();
        }
    }

    pub(in crate::runtime) fn apply_adblock_cosmetics_for_tab(&self, tab_id: u64, url: &str) {
        let Some((wid, _, tab)) = self.session.find_tab(tab_id) else {
            return;
        };
        if tab.is_internal() {
            return;
        }
        let Some(wv) = self
            .windows
            .get(&wid)
            .and_then(|inst| inst.tab_webviews.get(&tab_id))
        else {
            return;
        };
        let css = self.adblock.cosmetic_css_for_url(url);
        apply_cosmetic_css_to_webview(wv, css.as_deref());
    }

    pub(in crate::runtime) fn sync_adblock_scripts_and_cosmetics_all(&mut self) {
        let enabled = self.adblock.is_enabled();
        let whitelist = self.adblock.whitelisted_domains_snapshot();
        let mut targets: Vec<(u64, u64, String)> = Vec::new();
        for (&wid, inst) in &self.windows {
            for &tid in inst.tab_webviews.keys() {
                let url = self
                    .session
                    .find_tab(tid)
                    .map(|(_, _, t)| t.url.clone())
                    .unwrap_or_default();
                targets.push((wid, tid, url));
            }
        }

        for (wid, tid, url) in targets {
            let prev_id = self.tab_adblock_script_ids.remove(&tid);
            if let Some(wv) = self
                .windows
                .get(&wid)
                .and_then(|inst| inst.tab_webviews.get(&tid))
            {
                let proxy = self.proxy.clone();
                sync_webview2_adblock_config_script(
                    wv,
                    prev_id,
                    enabled,
                    &whitelist,
                    move |script_id| {
                        let _ = proxy.send_event(UserEvent::AdblockScriptIdRegistered {
                            tab_id: tid,
                            script_id,
                        });
                    },
                );
                let css = self.adblock.cosmetic_css_for_url(&url);
                apply_cosmetic_css_to_webview(wv, css.as_deref());
            }
        }
    }

    pub(in crate::runtime) fn start_adblock_local_rebuild(&mut self) {
        let adblock_dir = self.adblock.adblock_dir().to_path_buf();
        let cfg = self.adblock_config_from_settings();
        let proxy = self.proxy.clone();
        std::thread::Builder::new()
            .name("chromanion-adblock-build".into())
            .spawn(move || {
                let result = rebuild_engine_local(&adblock_dir, cfg);
                let _ = proxy.send_event(UserEvent::AdblockEngineBuilt {
                    result,
                    from_update: false,
                });
            })
            .ok();
    }

    pub(in crate::runtime) fn start_adblock_list_update(&mut self, manual: bool) {
        if self.adblock_updating {
            return;
        }
        self.adblock_updating = true;
        if manual {
            self.adblock_status =
                Some("Téléchargement des listes EasyList / EasyPrivacy…".to_string());
            self.push_ui_state_all();
        }
        let adblock_dir = self.adblock.adblock_dir().to_path_buf();
        let cfg = self.adblock_config_from_settings();
        let proxy = self.proxy.clone();
        std::thread::Builder::new()
            .name("chromanion-adblock-update".into())
            .spawn(move || {
                let result = download_and_rebuild_lists(&adblock_dir, cfg);
                let _ = proxy.send_event(UserEvent::AdblockEngineBuilt {
                    result,
                    from_update: manual,
                });
            })
            .ok();
    }

    pub(in crate::runtime) fn maybe_schedule_auto_adblock_update(&mut self) {
        if !self.session.settings.adblock_enabled
            || !self.session.settings.adblock_auto_update
            || self.adblock_updating
            || self.headless
        {
            return;
        }
        if std::env::var("CHROMANION_SHELL_DISABLE_ADBLOCK_AUTO_UPDATE")
            .ok()
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
        {
            return;
        }
        // Respect strict zero-network-before-focus invariant
        if !self
            .windows
            .values()
            .any(|w| !w.is_private && w.has_ever_focused)
        {
            return;
        }
        if self.startup_instant.elapsed() < Duration::from_secs(3) {
            return;
        }
        if self.adblock.needs_auto_update() {
            self.start_adblock_list_update(false);
        }
    }

    pub(in crate::runtime) fn save_downloads(&self) {
        if let Err(err) = self.downloads.save_to_disk(&self.downloads_path) {
            eprintln!("[chromanion] failed to save downloads: {err}");
        }
    }

    pub(in crate::runtime) fn sync_download_dir_shared(&self) {
        let dir = effective_downloads_dir(&self.session.settings.download_dir);
        if let Ok(mut guard) = self.download_dir_shared.write() {
            *guard = dir;
        }
        self.download_ask_save_as_shared
            .store(self.session.settings.download_ask_save_as, Ordering::Relaxed);
    }

    pub(in crate::runtime) fn handle_download_native_event(&mut self, is_private: bool, event: DownloadNativeEvent) {
        match event {
            DownloadNativeEvent::Started {
                id,
                url,
                file_path,
                mime_type,
                total_bytes,
            } => {
                self.downloads
                    .record_started(id, url, file_path, mime_type, total_bytes, is_private);
                self.download_status = None;
                if !is_private {
                    self.save_downloads();
                }
                if self.session.settings.auto_open_downloads {
                    if let Some(wid) = self.target_window_id() {
                        let m = self
                            .session
                            .open_or_focus_internal_page(wid, state::DOWNLOADS_URL);
                        self.apply_mutation(wid, m);
                    }
                }
                self.push_ui_state_all();
            }
            DownloadNativeEvent::Progress {
                id,
                bytes_received,
                total_bytes,
            } => {
                if let Some((recv, total, speed_bps, eta_secs)) =
                    self.downloads.update_progress(id, bytes_received, total_bytes)
                {
                    self.push_download_progress_patch(id, recv, total, speed_bps, eta_secs);
                }
            }
            DownloadNativeEvent::Paused {
                id,
                bytes_received,
                total_bytes,
                can_resume,
            } => {
                if self
                    .downloads
                    .mark_paused(id, bytes_received, total_bytes, can_resume)
                {
                    if !is_private {
                        self.save_downloads();
                    }
                    self.push_ui_state_all();
                }
            }
            DownloadNativeEvent::Resumed {
                id,
                bytes_received,
                total_bytes,
            } => {
                if self.downloads.mark_resumed(id, bytes_received, total_bytes) {
                    self.download_status = None;
                    if !is_private {
                        self.save_downloads();
                    }
                    self.push_ui_state_all();
                }
            }
            DownloadNativeEvent::Finished {
                id,
                status,
                file_path,
                bytes_received,
                total_bytes,
                error,
                can_resume,
            } => {
                if self.downloads.mark_finished(
                    id,
                    status,
                    file_path,
                    bytes_received,
                    total_bytes,
                    error,
                    can_resume,
                ) {
                    if !is_private {
                        self.save_downloads();
                    }
                    self.push_ui_state_all();
                }
            }
        }
    }

    pub(in crate::runtime) fn retry_download(&mut self, win_id: u64, download_id: u64) {
        let Some(item) = self.downloads.find(download_id).cloned() else {
            return;
        };

        // 1. If a native WebView2 or Rust download operation is still resumable in-place, resume it!
        if matches!(
            item.status,
            DownloadStatus::Paused | DownloadStatus::Interrupted
        ) && can_resume_native_download(download_id)
        {
            if resume_native_download(download_id) {
                self.download_status = None;
                self.push_ui_state_all();
                return;
            }
        }

        // 2. Otherwise relaunch cleanly via our Rust streaming downloader (zero orphaned tabs!).
        let url_lower = item.url.trim().to_ascii_lowercase();
        if !(url_lower.starts_with("http://") || url_lower.starts_with("https://")) {
            self.download_status = Some(
                "Impossible de relancer ce téléchargement (adresse non HTTP/HTTPS).".to_string(),
            );
            self.push_ui_state(win_id);
            return;
        }

        // Release any stale native COM handle before relaunching under the same download_id.
        forget_native_download(download_id);

        let ask = self.session.settings.download_ask_save_as
            && (!self.headless || has_test_save_as_override());
        if ask {
            let default_dir = std::path::Path::new(&item.file_path)
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| effective_downloads_dir(&self.session.settings.download_dir));
            let suggested_name = if !item.filename.trim().is_empty() {
                item.filename.clone()
            } else {
                "telechargement".to_string()
            };
            #[cfg(target_os = "windows")]
            let owner_hwnd = self
                .windows
                .get(&win_id)
                .map(|inst| inst.window.hwnd())
                .unwrap_or(0);
            #[cfg(not(target_os = "windows"))]
            let owner_hwnd = 0isize;

            let proxy = self.proxy.clone();
            let _ = std::thread::Builder::new()
                .name(format!("chromanion-retry-save-as-{download_id}"))
                .spawn(move || {
                    let chosen = pick_save_download_path(owner_hwnd, &default_dir, &suggested_name);
                    let _ = proxy.send_event(UserEvent::DownloadRetrySaveAsResolved {
                        win_id,
                        download_id,
                        selected_path: chosen,
                    });
                });
            return;
        }

        // Preserve the target path if it doesn't collide with an existing completed file
        // (so a leftover `.crdownload` can resume via HTTP Range); otherwise pick a unique path.
        let prev_path = PathBuf::from(&item.file_path);
        let dest_path = if !item.file_path.trim().is_empty() && !prev_path.exists() {
            prev_path
        } else {
            let dir = prev_path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| effective_downloads_dir(&self.session.settings.download_dir));
            let name = if !item.filename.trim().is_empty() {
                item.filename.as_str()
            } else {
                "telechargement"
            };
            resolve_unique_download_path(&dir, name)
        };

        self.launch_retry_download_to_path(win_id, download_id, dest_path);
    }

    pub(in crate::runtime) fn launch_retry_download_to_path(
        &mut self,
        win_id: u64,
        download_id: u64,
        dest_path: PathBuf,
    ) {
        let Some(item) = self.downloads.find(download_id).cloned() else {
            return;
        };
        let is_private = item.is_private || self.session.is_window_private(win_id);
        let url = item.url.clone();

        // Forward session cookies from WebView2's unified profile if available.
        let cookie_host = self
            .windows
            .get(&win_id)
            .map(|inst| &inst.shell_webview)
            .or_else(|| self.any_normal_shell_webview());

        if let Some(wv) = cookie_host {
            let proxy = self.proxy.clone();
            let url_c = url.clone();
            let dest_c = dest_path.clone();
            get_webview2_cookie_header_for_url(wv, &url, move |cookie_header| {
                let _ = proxy.send_event(UserEvent::DownloadRetryReady {
                    download_id,
                    is_private,
                    url: url_c,
                    dest_path: dest_c,
                    cookie_header,
                });
            });
        } else {
            self.start_retry_download_worker(download_id, is_private, url, dest_path, None);
        }
    }

    pub(in crate::runtime) fn start_retry_download_worker(
        &mut self,
        download_id: u64,
        is_private: bool,
        url: String,
        dest_path: PathBuf,
        cookie_header: Option<String>,
    ) {
        let dest_str = dest_path.to_string_lossy().to_string();
        if !self.downloads.restart_existing(download_id, dest_str, None) {
            return;
        }
        self.download_status = None;
        if !is_private {
            self.save_downloads();
        }
        self.push_ui_state_all();

        let dl_proxy = self.proxy.clone();
        start_rust_http_download(download_id, url, dest_path, cookie_header, move |event| {
            let _ = dl_proxy.send_event(UserEvent::DownloadEvent { is_private, event });
        });
    }

    pub(in crate::runtime) fn save_passwords(&self) {
        if let Err(err) = self.passwords.save(&self.passwords_path) {
            eprintln!("[chromanion] failed to save passwords: {err}");
        }
    }

    pub(in crate::runtime) fn refresh_webview2_logins(&mut self) {
        let scan = scan_webview2_logins(&self.data_dir);
        self.webview2_logins = scan.logins;
        self.webview2_never_save_domains = scan.never_save_domains;
    }

    pub(in crate::runtime) fn push_password_secret(
        &self,
        win_id: u64,
        source: &str,
        key: &str,
        action: &str,
        result: Result<String, String>,
    ) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let payload = match result {
            Ok(password) => json!({
                "source": source,
                "key": key,
                "action": action,
                "ok": true,
                "password": password,
            }),
            Err(error) => json!({
                "source": source,
                "key": key,
                "action": action,
                "ok": false,
                "error": error,
            }),
        };
        if let Ok(serialized) = serde_json::to_string(&payload) {
            let script = format!(
                "window.__chromanionPasswordSecret && window.__chromanionPasswordSecret({serialized});"
            );
            let _ = inst.shell_webview.evaluate_script(&script);
        }
    }

    pub(in crate::runtime) fn push_generated_password(&self, win_id: u64, password: &str) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        if let Ok(serialized) = serde_json::to_string(&json!({ "password": password })) {
            let script = format!(
                "window.__chromanionGeneratedPassword && window.__chromanionGeneratedPassword({serialized});"
            );
            let _ = inst.shell_webview.evaluate_script(&script);
        }
    }

    pub(in crate::runtime) fn autofill_credentials_in_active_tab(&mut self, win_id: u64, password_id: u64) {
        let Some((tab_id, tab_url)) = self
            .session
            .window(win_id)
            .and_then(|w| w.active_tab())
            .filter(|t| !t.is_internal())
            .map(|t| (t.id, t.url.clone()))
        else {
            return;
        };
        let lower = tab_url.to_ascii_lowercase();
        if !lower.starts_with("http://") && !lower.starts_with("https://") {
            return;
        }
        let Some(entry) = self.passwords.entries.iter().find(|e| e.id == password_id) else {
            return;
        };
        let username = entry.username.clone();
        let Ok(password) = self.passwords.reveal_entry_password(password_id) else {
            return;
        };
        let Ok(user_json) = serde_json::to_string(&username) else {
            return;
        };
        let Ok(pass_json) = serde_json::to_string(&password) else {
            return;
        };
        let script = format!(
            r#"(() => {{
  const username = {user_json};
  const password = {pass_json};
  const nativeSetter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value")?.set;
  function fill(el, val) {{
    if (!el || !val) return false;
    el.focus();
    if (nativeSetter) nativeSetter.call(el, val);
    else el.value = val;
    el.dispatchEvent(new Event("input", {{ bubbles: true }}));
    el.dispatchEvent(new Event("change", {{ bubbles: true }}));
    return true;
  }}
  function isVis(el) {{
    if (!el || el.disabled || el.readOnly || el.type === "hidden") return false;
    const st = getComputedStyle(el);
    if (st.display === "none" || st.visibility === "hidden") return false;
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  }}
  const pwInputs = Array.from(document.querySelectorAll('input[type="password"]')).filter(isVis);
  const pwEl = pwInputs[0] || null;
  let userEl = null;
  const scope = (pwEl && pwEl.form) || document;
  const allInputs = Array.from(scope.querySelectorAll("input")).filter(isVis);
  for (const inp of allInputs) {{
    if (inp === pwEl) break;
    const t = (inp.type || "text").toLowerCase();
    if (!["text", "email", "tel"].includes(t)) continue;
    const hint = `${{inp.autocomplete || ""}} ${{inp.name || ""}} ${{inp.id || ""}} ${{inp.placeholder || ""}}`.toLowerCase();
    if (hint.includes("username") || hint.includes("email") || t === "email" || hint.includes("user") || hint.includes("login") || hint.includes("ident")) {{
      userEl = inp;
      break;
    }}
    userEl = inp;
  }}
  if (userEl && username) fill(userEl, username);
  if (pwEl && password) fill(pwEl, password);
}})();"#
        );
        if let Some(wv) = self
            .windows
            .get(&win_id)
            .and_then(|inst| inst.tab_webviews.get(&tab_id))
        {
            let _ = wv.evaluate_script(&script);
            if self.passwords.mark_entry_used(password_id) {
                self.save_passwords();
                self.push_ui_state(win_id);
            }
        }
    }

    pub(in crate::runtime) fn autofill_profile_in_active_tab(&mut self, win_id: u64, profile_id: u64) {
        let Some((tab_id, tab_url)) = self
            .session
            .window(win_id)
            .and_then(|w| w.active_tab())
            .filter(|t| !t.is_internal())
            .map(|t| (t.id, t.url.clone()))
        else {
            return;
        };
        let lower = tab_url.to_ascii_lowercase();
        if !lower.starts_with("http://") && !lower.starts_with("https://") {
            return;
        }
        let Some(profile) = self
            .passwords
            .autofill_profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
        else {
            return;
        };
        let Ok(profile_json) = serde_json::to_string(&profile) else {
            return;
        };
        let script = format!(
            r#"(() => {{
  const p = {profile_json};
  const nativeSetter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value")?.set;
  function fill(el, val) {{
    if (!el || !val) return;
    if (nativeSetter) nativeSetter.call(el, val);
    else el.value = val;
    el.dispatchEvent(new Event("input", {{ bubbles: true }}));
    el.dispatchEvent(new Event("change", {{ bubbles: true }}));
  }}
  const parts = (p.full_name || "").trim().split(/\s+/);
  const firstName = parts[0] || "";
  const lastName = parts.length > 1 ? parts.slice(1).join(" ") : "";
  const inputs = Array.from(document.querySelectorAll("input, textarea")).filter(el => {{
    if (el.disabled || el.readOnly) return false;
    const t = (el.type || "text").toLowerCase();
    if (["hidden", "password", "submit", "button", "checkbox", "radio", "file"].includes(t)) return false;
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  }});
  for (const el of inputs) {{
    const ac = (el.autocomplete || "").toLowerCase();
    const h = `${{ac}} ${{el.name || ""}} ${{el.id || ""}} ${{el.placeholder || ""}}`.toLowerCase();
    const t = (el.type || "").toLowerCase();
    if (p.email && (t === "email" || ac === "email" || h.includes("email") || h.includes("courriel"))) {{
      fill(el, p.email);
    }} else if (p.phone && (t === "tel" || ac.includes("tel") || h.includes("phone") || h.includes("tel") || h.includes("mobile"))) {{
      fill(el, p.phone);
    }} else if (p.postal_code && (ac === "postal-code" || h.includes("postal") || h.includes("zip") || h.includes("cp"))) {{
      fill(el, p.postal_code);
    }} else if (p.city && (ac === "address-level2" || h.includes("city") || h.includes("ville"))) {{
      fill(el, p.city);
    }} else if (p.country && (ac === "country-name" || h.includes("country") || h.includes("pays"))) {{
      fill(el, p.country);
    }} else if (p.street && (ac === "street-address" || ac === "address-line1" || h.includes("street") || h.includes("address") || h.includes("adresse"))) {{
      fill(el, p.street);
    }} else if (p.organization && (ac === "organization" || h.includes("company") || h.includes("organization") || h.includes("societe") || h.includes("entreprise"))) {{
      fill(el, p.organization);
    }} else if (firstName && (ac === "given-name" || h.includes("first_name") || h.includes("firstname") || h.includes("prenom") || h.includes("prénom"))) {{
      fill(el, firstName);
    }} else if (lastName && (ac === "family-name" || h.includes("last_name") || h.includes("lastname") || h.includes("surname"))) {{
      fill(el, lastName);
    }} else if (p.full_name && (ac === "name" || h.includes("fullname") || h.includes("full_name") || h.includes("nom"))) {{
      fill(el, p.full_name);
    }}
  }}
}})();"#
        );
        if let Some(wv) = self
            .windows
            .get(&win_id)
            .and_then(|inst| inst.tab_webviews.get(&tab_id))
        {
            let _ = wv.evaluate_script(&script);
        }
    }

    pub(in crate::runtime) fn push_detected_profiles(&self, win_id: u64) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let payload = json!({
            "profiles": self.detected_profiles,
            "importing": self.import_in_progress,
        });
        if let Ok(serialized) = serde_json::to_string(&payload) {
            let script = format!(
                "window.__chromanionBrowserProfiles && window.__chromanionBrowserProfiles({serialized});"
            );
            let _ = inst.shell_webview.evaluate_script(&script);
        }
    }

    pub(in crate::runtime) fn scan_browser_profiles_async(&self, win_id: u64) {
        let proxy = self.proxy.clone();
        std::thread::Builder::new()
            .name("chromanion-browser-scan".into())
            .spawn(move || {
                let profiles = discover_browser_profiles();
                let _ = proxy.send_event(UserEvent::BrowserProfilesScanned { win_id, profiles });
            })
            .ok();
    }

    pub(in crate::runtime) fn start_browser_import(
        &mut self,
        win_id: u64,
        profile: DetectedProfile,
        options: ImportOptions,
    ) {
        if self.import_in_progress {
            self.settings_status = Some("Un import est déjà en cours…".to_string());
            self.push_ui_state(win_id);
            return;
        }
        self.import_in_progress = true;
        self.settings_status = Some(format!(
            "Import depuis {} ({}) en cours…",
            profile.browser_label, profile.profile_name
        ));
        self.push_ui_state_all();

        let proxy = self.proxy.clone();
        std::thread::Builder::new()
            .name("chromanion-browser-import".into())
            .spawn(move || {
                let extracted = extract_profile_data(&profile, &options);
                let _ = proxy.send_event(UserEvent::BrowserImportFinished {
                    win_id,
                    profile,
                    options,
                    extracted,
                });
            })
            .ok();
    }

    pub(in crate::runtime) fn finish_browser_import(
        &mut self,
        win_id: u64,
        profile: DetectedProfile,
        options: ImportOptions,
        extracted: ExtractedBrowserData,
    ) -> ImportReport {
        self.import_in_progress = false;

        let mut report = ImportReport {
            browser_label: profile.browser_label.clone(),
            profile_name: profile.profile_name.clone(),
            cookies_requested: options.cookies,
            cookies_locked: extracted.cookies_locked,
            cookies_skipped_app_bound: extracted.cookies_skipped_app_bound,
            cookies_failed: extracted.cookies_skipped_unreadable,
            passwords_requested: options.passwords,
            passwords_locked: extracted.passwords_locked,
            passwords_skipped_app_bound: extracted.passwords_skipped_app_bound,
            passwords_failed: extracted.passwords_skipped_unreadable,
            warnings: extracted.warnings,
            ..Default::default()
        };

        // 1. Bookmarks
        if options.bookmarks && !extracted.bookmarks.is_empty() {
            let added = self.places.merge_imported_bookmarks(&extracted.bookmarks);
            report.bookmarks_imported = added;
            if added > 0 {
                self.save_bookmarks();
            }
        }

        // 2. History
        if options.history && !extracted.history.is_empty() {
            let added = self.places.merge_imported_history(&extracted.history);
            report.history_imported = added;
            if added > 0 {
                self.save_history();
            }
        }

        // 3. Cookies -> inject into unified WebView2 profile via ICoreWebView2CookieManager
        if options.cookies && !extracted.cookies.is_empty() {
            if let Some(shell_wv) = self.any_normal_shell_webview() {
                match inject_cookies_into_webview2(shell_wv, &extracted.cookies) {
                    Ok((ok_count, err_count)) => {
                        report.cookies_imported = ok_count;
                        report.cookies_failed = report.cookies_failed.saturating_add(err_count);
                    }
                    Err(e) => {
                        report.warnings.push(format!("Injection des cookies WebView2 : {e}"));
                    }
                }
            } else {
                report.warnings.push(
                    "Impossible d'injecter les cookies : aucune fenêtre normale ouverte."
                        .to_string(),
                );
            }
        }

        // 3b. Passwords -> DPAPI-encrypted Chromanion vault (passwords.json)
        if options.passwords
            && (!extracted.passwords.is_empty() || !extracted.never_save_domains.is_empty())
        {
            let stats = self.passwords.merge_imported_passwords(
                &extracted.passwords,
                &extracted.never_save_domains,
                &profile.browser_label,
            );
            report.passwords_imported = stats.added;
            report.passwords_updated = stats.updated;
            report.passwords_failed = report.passwords_failed.saturating_add(stats.skipped);
            if stats.added > 0 || stats.updated > 0 || !extracted.never_save_domains.is_empty() {
                self.save_passwords();
            }
        }

        // 4. Open tabs -> strictly Deferred (0 WebView, 0 HTTP request, 0 RAM until clicked!)
        let mut session_dirty = false;
        if options.open_tabs && !extracted.open_tabs.is_empty() {
            let target_win = self
                .windows
                .get(&win_id)
                .filter(|w| !w.is_private)
                .map(|_| win_id)
                .or_else(|| {
                    self.session
                        .windows
                        .iter()
                        .find(|w| !w.is_private)
                        .map(|w| w.id)
                });
            if let Some(tw) = target_win {
                let new_ws = if options.tabs_in_new_workspace {
                    Some((
                        profile.browser.workspace_name().to_string(),
                        profile.browser.workspace_icon().to_string(),
                        profile.browser.workspace_color().to_string(),
                    ))
                } else {
                    None
                };
                let (added_tabs, created_ws, mutation) =
                    self.session
                        .import_deferred_tabs(tw, &extracted.open_tabs, new_ws);
                report.tabs_imported = added_tabs;
                report.workspace_created = created_ws;
                session_dirty |= mutation.dirty;
            }
        }

        // 5. Downloads history
        if options.downloads && !extracted.downloads.is_empty() {
            let added = self
                .downloads
                .merge_imported_downloads(&extracted.downloads);
            report.downloads_imported = added;
            if added > 0 {
                self.next_download_id
                    .fetch_max(self.downloads.next_id, std::sync::atomic::Ordering::Relaxed);
                self.save_downloads();
            }
        }

        // 6. Optional default search engine
        if options.search_engine {
            if let Some(tpl) = extracted.search_engine_template {
                self.session.settings.search_engine_url = tpl;
                report.search_engine_updated = true;
                session_dirty = true;
            }
        }

        if session_dirty {
            self.save_session();
        }

        if options.cookies || options.passwords {
            if let Some(p) = self
                .detected_profiles
                .iter_mut()
                .find(|p| p.id == profile.id)
            {
                if options.cookies {
                    p.cookies_locked = extracted.cookies_locked;
                }
                if options.passwords {
                    p.passwords_locked = extracted.passwords_locked;
                }
            }
            self.push_detected_profiles(win_id);
        }

        let summary = report.summary_line();
        if options.passwords {
            self.password_status = Some(summary.clone());
        }
        self.settings_status = Some(summary);
        self.last_import_report = Some(report.clone());
        self.push_ui_state_all();
        report
    }

    pub(in crate::runtime) fn record_tab_visit(&mut self, tab_id: u64, url: &str) {
        if !self.session.settings.record_history {
            return;
        }
        let Some((win_id, _, tab)) = self.session.find_tab(tab_id) else {
            return;
        };
        // Strict privacy: never record history for private / incognito windows!
        if self.session.is_window_private(win_id) {
            return;
        }
        let title = tab.title.clone();
        if self.places.record_visit(url, &title) {
            self.schedule_save_history();
        }
    }

    pub(in crate::runtime) fn push_autocomplete(&mut self, win_id: u64, query: &str) {
        let seq = {
            let Some(inst) = self.windows.get_mut(&win_id) else {
                return;
            };
            inst.autocomplete_seq = inst.autocomplete_seq.wrapping_add(1);
            inst.autocomplete_seq
        };
        let is_priv = self.session.is_window_private(win_id);
        let active_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
        let mut open_tabs = Vec::new();
        for win in &self.session.windows {
            // Do not leak normal-window tabs into private windows (or vice versa)
            if win.is_private != is_priv {
                continue;
            }
            for ws in &win.workspaces {
                for tab in &ws.tabs {
                    if (win.id == win_id && Some(tab.id) == active_id) || tab.is_internal() {
                        continue;
                    }
                    open_tabs.push(OpenTabCandidate {
                        tab_id: tab.id,
                        url: tab.url.clone(),
                        title: tab.display_title(),
                    });
                }
            }
        }
        let filters = AutocompleteFilters {
            bookmarks: self.session.settings.autocomplete_bookmarks,
            history: self.session.settings.autocomplete_history,
            open_tabs: self.session.settings.autocomplete_open_tabs,
        };
        let default_engine_name =
            search_engine_display_name(&self.session.settings.search_engine_url);

        let keyword_match = parse_keyword_query(query, &self.session.settings.search_keywords)
            .map(|(kw, term)| (kw.clone(), term.to_string()));
        let keyword_hints: Vec<search_suggest::SearchKeyword> = if keyword_match.is_none() {
            match_keyword_hints(query, &self.session.settings.search_keywords, 8)
                .into_iter()
                .cloned()
                .collect()
        } else {
            Vec::new()
        };

        let mut suggestions = if let Some((ref kw, ref term)) = keyword_match {
            // In site-keyword mode, surface up to 3 local matches restricted to that site's host
            if let Some(site_host) = extract_bare_host(&kw.url_template) {
                let local_query = if term.is_empty() {
                    site_host.as_str()
                } else {
                    term.as_str()
                };
                self.places
                    .autocomplete_with_filters(local_query, &open_tabs, 12, filters)
                    .into_iter()
                    .filter(|s| {
                        extract_bare_host(&s.url)
                            .map(|h| h == site_host || h.ends_with(&format!(".{site_host}")))
                            .unwrap_or(false)
                    })
                    .take(3)
                    .collect()
            } else {
                Vec::new()
            }
        } else if !keyword_hints.is_empty() {
            Vec::new()
        } else {
            self.places
                .autocomplete_with_filters(query, &open_tabs, 8, filters)
        };

        // Determine live search suggestion eligibility (never in InPrivate windows!)
        let mut live_suggestions: Vec<Value> = Vec::new();
        let mut live_pending = false;
        let can_fetch_live =
            !is_priv && self.session.settings.autocomplete_search_suggestions;

        if can_fetch_live {
            let live_target = if let Some((ref kw, ref term)) = keyword_match {
                if should_fetch_live_suggestions(term) {
                    resolve_suggest_endpoint(
                        kw.suggest_url.as_deref(),
                        &kw.url_template,
                        &kw.keyword,
                    )
                    .map(|endpoint| {
                        (
                            term.clone(),
                            kw.name.clone(),
                            Some(kw.keyword.clone()),
                            kw.url_template.clone(),
                            endpoint,
                        )
                    })
                } else {
                    None
                }
            } else if keyword_hints.is_empty() && should_fetch_live_suggestions(query) {
                resolve_suggest_endpoint(
                    None,
                    &self.session.settings.search_engine_url,
                    &default_engine_name,
                )
                .map(|endpoint| {
                    (
                        query.trim().to_string(),
                        default_engine_name.clone(),
                        None,
                        self.session.settings.search_engine_url.clone(),
                        endpoint,
                    )
                })
            } else {
                None
            };

            if let Some((term, engine_name, kw_tag, url_template, endpoint)) = live_target {
                if let Some(cached) = self.suggest_cache.get(&endpoint, &term) {
                    live_suggestions = cached
                        .into_iter()
                        .map(|s| {
                            json!({
                                "query": s,
                                "url": build_search_url(&s, &url_template),
                                "engine_name": engine_name,
                                "keyword": kw_tag,
                            })
                        })
                        .collect();
                } else {
                    live_pending = true;
                    self.suggest_worker.schedule(SuggestRequest {
                        win_id,
                        seq,
                        raw_query: query.to_string(),
                        search_term: term,
                        engine_name,
                        keyword: kw_tag,
                        url_template,
                        suggest_endpoint: endpoint,
                    });
                }
            } else {
                self.suggest_worker.cancel_window(win_id);
            }
        } else {
            self.suggest_worker.cancel_window(win_id);
        }

        // Keep local suggestions compact when live suggestions are active
        if !live_suggestions.is_empty() && suggestions.len() > 5 {
            suggestions.truncate(5);
        }

        let mut favicon_urls: Vec<String> = suggestions.iter().map(|s| s.url.clone()).collect();
        for kw in &keyword_hints {
            favicon_urls.push(site_home_url_for_template(&kw.url_template));
        }
        if let Some((ref kw, _)) = keyword_match {
            favicon_urls.push(site_home_url_for_template(&kw.url_template));
        }

        let site_favicons = self
            .favicons
            .read()
            .map(|store| {
                store.build_site_map(favicon_urls.iter().map(|s| s.as_str()), is_priv)
            })
            .unwrap_or_default();

        let active_keyword_json = keyword_match.as_ref().map(|(kw, _)| {
            json!({
                "keyword": kw.keyword,
                "name": kw.name,
                "url_template": kw.url_template,
                "home_url": site_home_url_for_template(&kw.url_template),
                "has_suggest": kw.suggest_url.is_some(),
            })
        });
        let keyword_hints_json: Vec<Value> = keyword_hints
            .iter()
            .map(|kw| {
                json!({
                    "keyword": kw.keyword,
                    "name": kw.name,
                    "url_template": kw.url_template,
                    "home_url": site_home_url_for_template(&kw.url_template),
                    "has_suggest": kw.suggest_url.is_some(),
                })
            })
            .collect();
        let search_term = keyword_match
            .as_ref()
            .map(|(_, t)| t.as_str())
            .unwrap_or_else(|| query.trim());

        let payload = json!({
            "query": query,
            "search_engine_name": default_engine_name,
            "active_keyword": active_keyword_json,
            "search_term": search_term,
            "suggestions": suggestions,
            "keyword_hints": keyword_hints_json,
            "live_suggestions": live_suggestions,
            "live_pending": live_pending,
            "site_favicons": site_favicons,
        });
        if let Some(inst) = self.windows.get(&win_id) {
            if let Ok(serialized) = serde_json::to_string(&payload) {
                let script = format!(
                    "window.__chromanionAutocomplete && window.__chromanionAutocomplete({serialized});"
                );
                let _ = inst.shell_webview.evaluate_script(&script);
            }
        }
    }

    pub(in crate::runtime) fn handle_search_suggestions_fetched(&mut self, res: SuggestResult) {
        self.suggest_cache
            .insert(&res.suggest_endpoint, &res.search_term, res.suggestions.clone());

        let Some(inst) = self.windows.get(&res.win_id) else {
            return;
        };
        if inst.autocomplete_seq != res.seq {
            return;
        }
        let live_suggestions: Vec<Value> = res
            .suggestions
            .into_iter()
            .map(|s| {
                json!({
                    "query": s,
                    "url": build_search_url(&s, &res.url_template),
                    "engine_name": res.engine_name,
                    "keyword": res.keyword,
                })
            })
            .collect();
        let payload = json!({
            "query": res.raw_query,
            "live_suggestions": live_suggestions,
            "live_pending": false,
        });
        if let Ok(serialized) = serde_json::to_string(&payload) {
            let script = format!(
                "window.__chromanionLiveSuggestions && window.__chromanionLiveSuggestions({serialized});"
            );
            let _ = inst.shell_webview.evaluate_script(&script);
        }
    }

    pub(in crate::runtime) fn push_history_query(&self, win_id: u64, query: &str, limit: usize) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let items = self.places.search_history(query, limit);
        let is_priv = self.session.is_window_private(win_id);
        let site_favicons = self
            .favicons
            .read()
            .map(|store| store.build_site_map(items.iter().map(|h| h.url.as_str()), is_priv))
            .unwrap_or_default();
        let payload = json!({
            "query": query,
            "items": items,
            "total": self.places.history.len(),
            "site_favicons": site_favicons,
        });
        if let Ok(serialized) = serde_json::to_string(&payload) {
            let script = format!(
                "window.__chromanionHistoryData && window.__chromanionHistoryData({serialized});"
            );
            let _ = inst.shell_webview.evaluate_script(&script);
        }
    }

    // =========================================================================
    // Native Self-Updater (GitHub Releases + Inno Setup)
    // =========================================================================

    pub(in crate::runtime) fn start_app_update_check(&mut self, manual: bool) {
        if self.updater.check_in_flight || self.updater.download_in_flight {
            return;
        }
        self.updater.check_in_flight = true;
        self.updater.error_message = None;
        if manual || self.updater.phase != UpdaterPhase::ReadyToInstall {
            self.updater.phase = UpdaterPhase::Checking;
            self.updater.status_message = Some("Recherche de mises à jour sur GitHub…".to_string());
        }
        self.push_ui_state_all();
        let current = current_app_version();
        let proxy = self.proxy.clone();
        std::thread::Builder::new()
            .name("chromanion-app-update-check".into())
            .spawn(move || {
                let result = check_for_updates(&current);
                let _ = proxy.send_event(UserEvent::AppUpdateChecked { manual, result });
            })
            .ok();
    }

    fn auto_app_update_env_allowed(&self) -> bool {
        let force_test = std::env::var("CHROMANION_UPDATER_AUTO_CHECK_TEST")
            .ok()
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        if self.headless && !force_test {
            return false;
        }
        if std::env::var("CHROMANION_SHELL_DISABLE_APP_AUTO_UPDATE")
            .ok()
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
        {
            return false;
        }
        true
    }

    pub(in crate::runtime) fn maybe_schedule_auto_app_update(&mut self) {
        if !self.session.settings.auto_check_updates
            || self.updater.check_in_flight
            || self.updater.download_in_flight
            || !self.auto_app_update_env_allowed()
        {
            return;
        }
        let force_test = std::env::var("CHROMANION_UPDATER_AUTO_CHECK_TEST")
            .ok()
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        // Respect strict zero-network-before-focus invariant
        if !self
            .windows
            .values()
            .any(|w| !w.is_private && w.has_ever_focused)
        {
            return;
        }
        let min_uptime = if force_test {
            Duration::from_millis(150)
        } else {
            Duration::from_secs(4)
        };
        if self.startup_instant.elapsed() < min_uptime {
            return;
        }
        if self.updater.needs_auto_check() {
            self.start_app_update_check(false);
            return;
        }
        // If an update was restored as Available from disk and auto-download is enabled,
        // resume downloading it automatically once the window is focused.
        if self.updater.phase == UpdaterPhase::Available
            && self.session.settings.auto_download_updates
            && self.updater.available_release.is_some()
            && !self.updater.download_failed_this_session
        {
            self.start_app_update_download();
        }
    }

    pub(in crate::runtime) fn maybe_check_updates_for_about_page(&mut self, win_id: u64) {
        if !self.session.settings.auto_check_updates
            || self.updater.check_in_flight
            || self.updater.download_in_flight
            || !self.auto_app_update_env_allowed()
        {
            return;
        }
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        if inst.is_private || !inst.has_ever_focused {
            return;
        }
        let viewing_about = self
            .session
            .window(win_id)
            .and_then(|w| w.active_tab())
            .map(|t| t.url.to_ascii_lowercase().starts_with(state::ABOUT_URL))
            .unwrap_or(false);
        if !viewing_about {
            return;
        }
        if self.updater.needs_about_check() {
            self.start_app_update_check(false);
        }
    }

    pub(in crate::runtime) fn start_app_update_download(&mut self) {
        if self.updater.download_in_flight {
            return;
        }
        let Some(release) = self.updater.available_release.clone() else {
            self.updater.error_message =
                Some("Aucune mise à jour disponible à télécharger.".to_string());
            self.push_ui_state_all();
            return;
        };
        self.updater.download_in_flight = true;
        self.updater.download_failed_this_session = false;
        self.updater.phase = UpdaterPhase::Downloading;
        self.updater.bytes_downloaded = 0;
        self.updater.total_bytes = release.installer_size;
        self.updater.error_message = None;
        self.updater.status_message = Some(format!(
            "Téléchargement de Chromanion v{}…",
            release.version
        ));
        self.push_ui_state_all();

        let updates_dir = self.updater.updates_dir.clone();
        let proxy = self.proxy.clone();
        let progress_proxy = self.proxy.clone();
        std::thread::Builder::new()
            .name("chromanion-app-update-dl".into())
            .spawn(move || {
                let result = download_release_installer(&release, &updates_dir, |bytes, total| {
                    let _ = progress_proxy
                        .send_event(UserEvent::AppUpdateDownloadProgress { bytes, total });
                });
                let _ = proxy.send_event(UserEvent::AppUpdateDownloaded { result });
            })
            .ok();
    }

    pub(in crate::runtime) fn handle_app_update_checked(
        &mut self,
        manual: bool,
        result: Result<UpdateCheckOutcome, String>,
    ) {
        self.updater.check_in_flight = false;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        match result {
            Ok(UpdateCheckOutcome::UpToDate) => {
                self.updater.session_checked = true;
                self.updater.last_error_at = None;
                self.updater.meta.last_check_at = now;
                self.updater.meta.last_release = None;
                self.updater.phase = UpdaterPhase::UpToDate;
                self.updater.available_release = None;
                self.updater.error_message = None;
                self.updater.status_message = Some(format!(
                    "Chromanion est à jour (v{}).",
                    current_app_version()
                ));
                self.updater.save_meta();
            }
            Ok(UpdateCheckOutcome::NoReleaseYet) => {
                self.updater.session_checked = true;
                self.updater.last_error_at = None;
                self.updater.meta.last_check_at = now;
                self.updater.meta.last_release = None;
                self.updater.phase = UpdaterPhase::UpToDate;
                self.updater.available_release = None;
                self.updater.error_message = None;
                if manual {
                    self.updater.status_message =
                        Some("Aucune release publiée sur GitHub pour l'instant.".to_string());
                } else {
                    self.updater.status_message = None;
                }
                self.updater.save_meta();
            }
            Ok(UpdateCheckOutcome::UpdateAvailable(release)) => {
                self.updater.session_checked = true;
                self.updater.last_error_at = None;
                self.updater.meta.last_check_at = now;
                let ver = release.version.clone();
                let already_ready = self.updater.downloaded_installer.as_ref().is_some_and(|p| {
                    p.is_file()
                        && self.updater.meta.downloaded_version.as_deref() == Some(ver.as_str())
                });
                self.updater.available_release = Some(release.clone());
                self.updater.meta.last_release = Some(release);
                self.updater.error_message = None;
                if already_ready {
                    self.updater.phase = UpdaterPhase::ReadyToInstall;
                    self.updater.status_message = Some(format!(
                        "Chromanion v{ver} est prêt à être installé."
                    ));
                    self.updater.save_meta();
                } else {
                    self.updater.phase = UpdaterPhase::Available;
                    self.updater.status_message = Some(format!(
                        "Nouvelle version disponible : Chromanion v{ver}."
                    ));
                    self.updater.save_meta();
                    if self.session.settings.auto_download_updates {
                        self.start_app_update_download();
                        return;
                    }
                }
            }
            Err(err) => {
                // Do NOT advance `meta.last_check_at` or `session_checked` on transient errors,
                // so automatic checks retry after `ERROR_RETRY_INTERVAL_SECS` instead of 6 hours.
                self.updater.last_error_at = Some(now);
                self.updater.error_message = Some(err.clone());
                if manual {
                    self.updater.phase = UpdaterPhase::Error;
                    self.updater.status_message = Some(err);
                } else if self.updater.phase == UpdaterPhase::Checking {
                    if let Some(rel) = self.updater.available_release.as_ref() {
                        if crate::updater::is_newer_version(&current_app_version(), &rel.version) {
                            self.updater.phase = UpdaterPhase::Available;
                            self.updater.status_message = Some(format!(
                                "Nouvelle version disponible : Chromanion v{}.",
                                rel.version
                            ));
                        } else {
                            self.updater.phase = UpdaterPhase::Idle;
                            self.updater.status_message = None;
                        }
                    } else {
                        self.updater.phase = UpdaterPhase::Idle;
                        self.updater.status_message = None;
                    }
                }
            }
        }
        self.push_ui_state_all();
    }

    pub(in crate::runtime) fn handle_app_update_downloaded(
        &mut self,
        result: Result<UpdateDownloadResult, String>,
    ) -> bool {
        self.updater.download_in_flight = false;
        match result {
            Ok(dl) => {
                self.updater.download_failed_this_session = false;
                self.updater.phase = UpdaterPhase::ReadyToInstall;
                self.updater.bytes_downloaded = dl.bytes;
                self.updater.total_bytes = Some(dl.bytes);
                self.updater.downloaded_installer = Some(dl.installer_path.clone());
                self.updater.error_message = None;
                self.updater.status_message = Some(format!(
                    "Chromanion v{} téléchargé et vérifié (SHA-256). Redémarrez pour installer.",
                    dl.version
                ));
                self.updater.meta.downloaded_version = Some(dl.version);
                self.updater.meta.downloaded_path =
                    Some(dl.installer_path.to_string_lossy().to_string());
                self.updater.meta.downloaded_sha256 = Some(dl.sha256);
                self.updater.save_meta();
                self.push_ui_state_all();

                let auto_install_test = std::env::var("CHROMANION_UPDATER_AUTO_INSTALL_TEST")
                    .ok()
                    .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                    .unwrap_or(false);
                if auto_install_test {
                    return self.trigger_app_update_install();
                }
            }
            Err(err) => {
                self.updater.download_failed_this_session = true;
                self.updater.phase = UpdaterPhase::Error;
                self.updater.error_message = Some(err.clone());
                self.updater.status_message = Some(err);
                self.updater.save_meta();
                self.push_ui_state_all();
            }
        }
        false
    }

    pub(in crate::runtime) fn trigger_app_update_install(&mut self) -> bool {
        let Some(installer_path) = self.updater.downloaded_installer.clone() else {
            self.updater.error_message =
                Some("Aucun installateur téléchargé prêt à être lancé.".to_string());
            self.updater.phase = UpdaterPhase::Error;
            self.push_ui_state_all();
            return false;
        };
        let expected_sha = self
            .updater
            .meta
            .downloaded_sha256
            .clone()
            .or_else(|| {
                self.updater
                    .available_release
                    .as_ref()
                    .and_then(|r| r.expected_sha256.clone())
            });

        self.updater.phase = UpdaterPhase::Installing;
        self.updater.status_message =
            Some("Lancement de l'installateur Chromanion…".to_string());
        self.updater.save_meta();

        // Persist everything cleanly before handing off to Inno Setup.
        self.flush_dirty_persistence();
        self.save_session();
        self.save_bookmarks();
        self.save_downloads();

        match launch_installer_for_update(
            &installer_path,
            expected_sha.as_deref(),
            self.updater.install_scope,
            &self.updater.updates_dir,
        ) {
            Ok(()) => {
                // Release single-instance guard so the relaunched updated browser takes over immediately.
                self._single_instance_guard = None;
                self.windows.clear();
                self.tao_to_win.clear();
                true
            }
            Err(err) => {
                self.updater.phase = UpdaterPhase::Error;
                self.updater.error_message = Some(err.clone());
                self.updater.status_message = Some(err);
                self.push_ui_state_all();
                false
            }
        }
    }
}
