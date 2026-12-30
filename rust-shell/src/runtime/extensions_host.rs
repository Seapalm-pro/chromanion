//! WebView2 extension loading, popups, side panels, Chrome Web Store sync, shortcuts, and auto-updates.

use super::*;

impl BrowserRuntime {
    pub(in crate::runtime) fn rebuild_browser_shortcuts(&self) {
        let map = build_browser_shortcut_map(&self.session.settings.custom_shortcuts);
        if let Ok(mut guard) = self.browser_shortcuts.write() {
            *guard = map;
        }
    }

    pub(in crate::runtime) fn rebuild_ext_shortcuts(&self) {
        let mut map = HashMap::new();
        if let Ok(mgr) = self.ext_manager.read() {
            for ext in &mgr.extensions {
                if !ext.enabled {
                    continue;
                }
                for cmd in &ext.commands {
                    let eff = cmd.effective_shortcut();
                    if let Some(chord) = parse_shortcut_chord(eff) {
                        map.entry(chord)
                            .or_insert_with(|| (ext.key.clone(), cmd.name.clone()));
                    }
                }
            }
        }
        if let Ok(mut guard) = self.ext_shortcuts.write() {
            *guard = map;
        }
    }

    pub(in crate::runtime) fn sync_private_extensions_in_webview2(&mut self) {
        if self.any_private_shell_webview().is_none() {
            return;
        }
        let desired: Vec<(String, PathBuf)> = self
            .ext_manager
            .read()
            .map(|m| {
                m.extensions
                    .iter()
                    .filter(|e| e.enabled && e.allow_in_private)
                    .map(|e| (e.key.clone(), m.staged_dir(&e.key)))
                    .collect()
            })
            .unwrap_or_default();

        let desired_keys: HashSet<String> = desired.iter().map(|(k, _)| k.clone()).collect();

        // Remove any extension that was revoked or disabled from the InPrivate profile
        let to_remove: Vec<(String, String)> = self
            .private_ext_wv2_ids
            .iter()
            .filter(|(k, _)| !desired_keys.contains(*k))
            .map(|(k, id)| (k.clone(), id.clone()))
            .collect();
        for (k, wv2_id) in to_remove {
            if let Some(priv_shell_wv) = self.any_private_shell_webview() {
                let _ = remove_extension_from_webview2(priv_shell_wv, &wv2_id);
            }
            self.private_ext_wv2_ids.remove(&k);
            // Close private popup/side panel for revoked extension
            let priv_wids: Vec<u64> = self
                .windows
                .iter()
                .filter(|(_, w)| w.is_private)
                .map(|(&id, _)| id)
                .collect();
            for wid in priv_wids {
                if self
                    .windows
                    .get(&wid)
                    .and_then(|w| w.popup_webview.as_ref())
                    .map(|(pk, _)| pk == &k)
                    .unwrap_or(false)
                {
                    self.close_extension_popup(wid);
                }
                if self
                    .windows
                    .get(&wid)
                    .and_then(|w| w.side_panel.as_ref())
                    .map(|sp| sp.ext_key == k)
                    .unwrap_or(false)
                {
                    self.close_side_panel(wid);
                }
            }
        }

        // Add any allowed extension not yet loaded in the InPrivate profile
        let Some(priv_shell_wv) = self.any_private_shell_webview() else {
            return;
        };
        for (key, dir) in desired {
            if self.private_ext_wv2_ids.contains_key(&key) || !dir.join("manifest.json").exists() {
                continue;
            }
            let proxy = self.proxy.clone();
            let k_clone = key.clone();
            if let Err(err) = add_extension_to_webview2(priv_shell_wv, &dir, move |result| {
                let _ = proxy.send_event(UserEvent::ExtensionLoadedInPrivateWebView2 {
                    key: k_clone,
                    result,
                });
            }) {
                eprintln!("[chromanion] failed to load private extension {key}: {err}");
            }
        }
    }

    pub(in crate::runtime) fn ensure_extensions_loaded_into_webview2(&mut self) {
        if self.extensions_loaded_in_wv2 {
            return;
        }
        let Some(shell_wv) = self.any_normal_shell_webview() else {
            return;
        };

        let entries: Vec<(String, PathBuf, bool)> = self
            .ext_manager
            .read()
            .map(|m| {
                m.extensions
                    .iter()
                    .map(|e| (e.key.clone(), m.staged_dir(&e.key), e.enabled))
                    .collect()
            })
            .unwrap_or_default();

        for (key, dir, _enabled) in entries {
            if !dir.join("manifest.json").exists() {
                continue;
            }
            let proxy = self.proxy.clone();
            let k_clone = key.clone();
            if let Err(err) = add_extension_to_webview2(shell_wv, &dir, move |result| {
                let _ = proxy.send_event(UserEvent::ExtensionLoadedInWebView2 {
                    key: k_clone,
                    result,
                    from_install: false,
                });
            }) {
                eprintln!("[chromanion] failed to load extension {key}: {err}");
            }
        }
        self.extensions_loaded_in_wv2 = true;
    }

    pub(in crate::runtime) fn build_store_sync_script(&self, is_private: bool) -> Option<String> {
        let installed_ids: Vec<String> = if is_private {
            Vec::new()
        } else {
            self.ext_manager
                .read()
                .map(|m| m.extensions.iter().map(|e| e.key.clone()).collect())
                .unwrap_or_default()
        };
        let installing_ids: Vec<String> = if is_private {
            Vec::new()
        } else {
            self.installing_extensions.iter().cloned().collect()
        };
        let payload = json!({
            "installedIds": installed_ids,
            "installingIds": installing_ids,
            "errors": if is_private { Value::Object(Default::default()) } else { json!(self.ext_install_errors) },
            "isPrivate": is_private,
        });
        serde_json::to_string(&payload).ok().map(|encoded| {
            format!("window.__chromanionStoreSync && window.__chromanionStoreSync({encoded});")
        })
    }

    pub(in crate::runtime) fn sync_chrome_web_store_tab(&self, win_id: u64, tab_id: u64) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let Some(wv) = inst.tab_webviews.get(&tab_id) else {
            return;
        };
        let actual_url = wv
            .url()
            .ok()
            .or_else(|| self.session.find_tab(tab_id).map(|(_, _, t)| t.url.clone()))
            .unwrap_or_default();
        if !is_chrome_web_store_url(&actual_url) {
            return;
        }
        if let Some(script) = self.build_store_sync_script(inst.is_private) {
            let _ = wv.evaluate_script(&script);
        }
    }

    pub(in crate::runtime) fn sync_all_chrome_web_store_tabs(&self) {
        for inst in self.windows.values() {
            let Some(script) = self.build_store_sync_script(inst.is_private) else {
                continue;
            };
            for (&tab_id, wv) in &inst.tab_webviews {
                let actual_url = wv
                    .url()
                    .ok()
                    .or_else(|| self.session.find_tab(tab_id).map(|(_, _, t)| t.url.clone()))
                    .unwrap_or_default();
                if is_chrome_web_store_url(&actual_url) {
                    let _ = wv.evaluate_script(&script);
                }
            }
        }
    }

    pub(in crate::runtime) fn remove_extension_by_key(&mut self, key: &str) {
        self.installing_extensions.remove(key);
        self.ext_install_errors.remove(key);
        self.context_menus.remove(key);
        self.side_panel_states.remove(key);
        if let Ok(mut cache) = self.ext_menu_icon_cache.write() {
            cache.remove(key);
        }
        self.close_all_extension_popups(Some(key));
        self.close_all_side_panels(Some(key));
        if let Some(priv_id) = self.private_ext_wv2_ids.remove(key) {
            if let Some(priv_wv) = self.any_private_shell_webview() {
                let _ = remove_extension_from_webview2(priv_wv, &priv_id);
            }
        }
        let removed = self
            .ext_manager
            .write()
            .ok()
            .and_then(|mut mgr| mgr.remove_entry(key));
        if let Some(ext) = removed {
            if let Some(id) = ext.wv2_id {
                if let Some(shell_wv) = self.any_normal_shell_webview() {
                    let _ = remove_extension_from_webview2(shell_wv, &id);
                }
            }
            self.ext_status = Some(format!("Extension « {} » supprimée.", ext.name));
        }
        self.rebuild_ext_shortcuts();
        self.push_ui_state_all();
        self.sync_all_chrome_web_store_tabs();
    }

    pub(in crate::runtime) fn close_extension_popup(&mut self, win_id: u64) {
        let closed = if let Some(inst) = self.windows.get_mut(&win_id) {
            inst.popup_size = (POPUP_WIDTH, POPUP_HEIGHT);
            if let Some((_, wv)) = inst.popup_webview.take() {
                let _ = wv.set_visible(false);
                drop(wv);
                true
            } else {
                false
            }
        } else {
            false
        };
        if closed {
            self.push_ui_state(win_id);
        }
    }

    pub(in crate::runtime) fn close_all_extension_popups(&mut self, only_key: Option<&str>) {
        let ids: Vec<u64> = self.windows.keys().copied().collect();
        for wid in ids {
            let matches = self
                .windows
                .get(&wid)
                .and_then(|w| w.popup_webview.as_ref())
                .map(|(k, _)| only_key.map(|ok| ok == k).unwrap_or(true))
                .unwrap_or(false);
            if matches {
                self.close_extension_popup(wid);
            }
        }
    }

    pub(in crate::runtime) fn resize_extension_popup(&mut self, win_id: u64, width: f64, height: f64) {
        let Some(inst) = self.windows.get_mut(&win_id) else {
            return;
        };
        if inst.popup_webview.is_none() {
            return;
        }
        inst.popup_size = (
            width.clamp(POPUP_MIN_WIDTH, POPUP_MAX_WIDTH),
            height.clamp(POPUP_MIN_HEIGHT, POPUP_MAX_HEIGHT),
        );
        let (rect, pw, ph) = inst.popup_rect(&self.session.settings);
        let scale = inst.window.scale_factor();
        if let Some((_, popup_wv)) = &inst.popup_webview {
            let _ = popup_wv.set_bounds(rect);
            #[cfg(target_os = "windows")]
            bring_webview_to_top_rounded(popup_wv, pw, ph, scale, 10.0);
        }
    }

    pub(in crate::runtime) fn open_extension_popup(&mut self, win_id: u64, key: &str) {
        if !self.is_extension_allowed_in_window(win_id, key) {
            return;
        }
        let is_private = self.session.is_window_private(win_id);
        if self
            .windows
            .get(&win_id)
            .and_then(|w| w.popup_webview.as_ref())
            .map(|(k, _)| k == key)
            .unwrap_or(false)
        {
            self.close_extension_popup(win_id);
            return;
        }
        self.close_app_menu(win_id, false);
        self.close_site_info(win_id, false);
        self.close_find_bar(win_id, false);
        self.close_screenshot_tool(win_id, false);
        self.close_extension_popup(win_id);

        let active_tab_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
        let tab_popup_override = active_tab_id
            .and_then(|tid| self.action_tab_overrides.get(&(key.to_string(), tid)))
            .and_then(|ov| ov.popup.as_deref());

        let wv2_id = self.wv2_id_for_window(win_id, key);
        let popup_url = self.ext_manager.read().ok().and_then(|m| {
            m.find(key)
                .and_then(|e| e.popup_url_for_wv2(wv2_id.as_deref(), tab_popup_override))
        });

        let Some(url) = popup_url else {
            // If the extension has no popup but has a default side panel, open the side panel;
            // otherwise dispatch `chrome.action.onClicked`.
            let active_tab_json = self
                .session
                .window(win_id)
                .and_then(|w| {
                    w.active_tab()
                        .map(|t| self.tab_to_chrome_json(win_id, w.active_workspace_id, t))
                })
                .unwrap_or(Value::Null);
            self.bridge.broadcast_event(
                "action.onClicked",
                json!({ "tab": active_tab_json }),
                Some(key),
            );
            return;
        };

        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let (bounds, pw, ph) = inst.popup_rect(&self.session.settings);
        let scale = inst.window.scale_factor();
        let popup_proxy = self.proxy.clone();
        let init_script = format!(
            "window.__chromanionIsPopup = true; window.__chromanionIsPrivate = {};",
            if is_private { "true" } else { "false" }
        );

        #[cfg(target_os = "windows")]
        let shared_env = self.shared_webview2_env.clone();
        let builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
            .with_incognito(is_private)
            .with_focused(!self.headless)
            .with_url(&url)
            .with_bounds(bounds)
            .with_initialization_script(&init_script)
            .with_new_window_req_handler(move |new_url, _features| {
                let _ = popup_proxy.send_event(UserEvent::PopupNewWindow {
                    win_id,
                    url: new_url,
                });
                NewWindowResponse::Deny
            });
        #[cfg(target_os = "windows")]
        let builder = apply_shared_webview2_env(builder, shared_env.as_ref());

        let res = builder.build_as_child(&inst.window);
        match res {
            Ok(wv) => {
                apply_reputation_checking_setting(&wv, self.session.settings.smartscreen_enabled);
                #[cfg(target_os = "windows")]
                bring_webview_to_top_rounded(&wv, pw, ph, scale, 10.0);
                let _ = wv.set_visible(true);
                if !self.headless {
                    let _ = wv.focus();
                }
                if let Some(inst_mut) = self.windows.get_mut(&win_id) {
                    inst_mut.popup_webview = Some((key.to_string(), wv));
                }
                self.push_ui_state(win_id);
            }
            Err(err) => {
                self.ext_status = Some(format!("Erreur ouverture popup : {err}"));
                self.push_ui_state(win_id);
            }
        }
    }

    pub(in crate::runtime) fn is_extension_allowed_in_window(&self, win_id: u64, key: &str) -> bool {
        let is_private = self.session.is_window_private(win_id);
        self.ext_manager
            .read()
            .ok()
            .and_then(|m| {
                m.find(key)
                    .map(|e| e.enabled && (!is_private || e.allow_in_private))
            })
            .unwrap_or(false)
    }

    pub(in crate::runtime) fn wv2_id_for_window(&self, win_id: u64, key: &str) -> Option<String> {
        if self.session.is_window_private(win_id) {
            self.private_ext_wv2_ids.get(key).cloned()
        } else {
            self.ext_manager
                .read()
                .ok()
                .and_then(|m| m.find(key).and_then(|e| e.wv2_id.clone()))
        }
    }

    pub(in crate::runtime) fn resolve_side_panel_options(&self, key: &str, tab_id: Option<u64>) -> (Option<String>, bool) {
        let manifest_path = self
            .ext_manager
            .read()
            .ok()
            .and_then(|m| m.find(key).and_then(|e| e.default_side_panel.clone()));
        let sp = self.side_panel_states.get(key);
        let tab_ov = tab_id.and_then(|tid| sp.and_then(|s| s.tab_overrides.get(&tid)));

        let path = tab_ov
            .and_then(|t| t.path.clone())
            .or_else(|| sp.and_then(|s| s.default_path.clone()))
            .or(manifest_path.clone())
            .filter(|s| !s.trim().is_empty());

        let enabled = tab_ov
            .and_then(|t| t.enabled)
            .or_else(|| sp.and_then(|s| s.default_enabled))
            .unwrap_or_else(|| path.is_some());

        (path, enabled)
    }

    pub(in crate::runtime) fn close_side_panel(&mut self, win_id: u64) {
        let closed_key = if let Some(inst) = self.windows.get_mut(&win_id) {
            if let Some(sp) = inst.side_panel.take() {
                let _ = sp.webview.set_visible(false);
                drop(sp.webview);
                Some(sp.ext_key)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(ext_key) = closed_key {
            self.resize_window(win_id);
            self.push_ui_state(win_id);
            self.bridge.broadcast_event(
                "sidePanel.onClosed",
                json!({ "windowId": win_id }),
                Some(&ext_key),
            );
        }
    }

    pub(in crate::runtime) fn close_all_side_panels(&mut self, only_key: Option<&str>) {
        let ids: Vec<u64> = self.windows.keys().copied().collect();
        for wid in ids {
            let matches = self
                .windows
                .get(&wid)
                .and_then(|w| w.side_panel.as_ref())
                .map(|sp| only_key.map(|ok| ok == sp.ext_key).unwrap_or(true))
                .unwrap_or(false);
            if matches {
                self.close_side_panel(wid);
            }
        }
    }

    pub(in crate::runtime) fn open_extension_side_panel(
        &mut self,
        win_id: u64,
        key: &str,
        tab_id_opt: Option<u64>,
    ) -> Result<(), String> {
        if !self.is_extension_allowed_in_window(win_id, key) {
            return Err("Extension désactivée ou non autorisée dans cette fenêtre.".into());
        }
        let is_private = self.session.is_window_private(win_id);
        let active_tab_id = tab_id_opt
            .or_else(|| self.session.window(win_id).and_then(|w| w.active_tab_id()));
        let (path_opt, enabled) = self.resolve_side_panel_options(key, active_tab_id);
        if !enabled {
            return Err("Le panneau latéral est désactivé pour cet onglet.".into());
        }
        let wv2_id = self.wv2_id_for_window(win_id, key);
        let url = self
            .ext_manager
            .read()
            .ok()
            .and_then(|m| {
                m.find(key)
                    .and_then(|e| e.side_panel_url_for_wv2(wv2_id.as_deref(), path_opt.as_deref()))
            })
            .ok_or_else(|| "Aucun panneau latéral configuré pour cette extension.".to_string())?;

        self.close_app_menu(win_id, false);
        self.close_site_info(win_id, false);
        self.close_find_bar(win_id, false);
        self.close_screenshot_tool(win_id, false);
        self.close_extension_popup(win_id);

        // If the same extension's side panel is already open on this window, navigate or keep it
        if let Some(inst) = self.windows.get_mut(&win_id) {
            if let Some(sp) = &mut inst.side_panel {
                if sp.ext_key == key {
                    if sp.url != url {
                        let _ = sp.webview.load_url(&url);
                        sp.url = url;
                    }
                    if !inst.overlay_open {
                        let _ = sp.webview.set_visible(true);
                    }
                    self.resize_window(win_id);
                    self.push_ui_state(win_id);
                    return Ok(());
                }
            }
        }

        // Close any other extension's side panel in this window first
        if self
            .windows
            .get(&win_id)
            .map(|w| w.side_panel.is_some())
            .unwrap_or(false)
        {
            self.close_side_panel(win_id);
        }

        let Some(inst) = self.windows.get(&win_id) else {
            return Err("Fenêtre introuvable.".into());
        };
        let (x, y, cw, ch) = inst.content_area_geometry(&self.session.settings);
        let sp_w = SIDE_PANEL_DEFAULT_WIDTH
            .min((cw - 280.0).max(SIDE_PANEL_MIN_WIDTH))
            .min(cw.max(1.0));
        let sp_rect = Rect {
            position: WryLogicalPosition::new((x + cw - sp_w).max(x), y + SIDE_PANEL_HEADER_HEIGHT)
                .into(),
            size: WryLogicalSize::new(sp_w, (ch - SIDE_PANEL_HEADER_HEIGHT).max(1.0)).into(),
        };
        let init_script = format!(
            "window.__chromanionIsSidePanel = true; window.__chromanionIsPrivate = {};",
            if is_private { "true" } else { "false" }
        );
        let sp_proxy = self.proxy.clone();
        #[cfg(target_os = "windows")]
        let shared_env = self.shared_webview2_env.clone();
        let builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
            .with_incognito(is_private)
            .with_focused(!self.headless)
            .with_url(&url)
            .with_bounds(sp_rect)
            .with_initialization_script(&init_script)
            .with_new_window_req_handler(move |new_url, _features| {
                let _ = sp_proxy.send_event(UserEvent::SidePanelNewWindow {
                    win_id,
                    url: new_url,
                });
                NewWindowResponse::Deny
            });
        #[cfg(target_os = "windows")]
        let builder = apply_shared_webview2_env(builder, shared_env.as_ref());

        let overlay_open = inst.overlay_open;
        match builder.build_as_child(&inst.window) {
            Ok(wv) => {
                apply_reputation_checking_setting(&wv, self.session.settings.smartscreen_enabled);
                let _ = wv.set_visible(!overlay_open);
                if let Some(inst_mut) = self.windows.get_mut(&win_id) {
                    inst_mut.side_panel = Some(SidePanelInstance {
                        ext_key: key.to_string(),
                        url,
                        width: sp_w,
                        webview: wv,
                    });
                }
                self.resize_window(win_id);
                self.push_ui_state(win_id);
                self.bridge.broadcast_event(
                    "sidePanel.onOpened",
                    json!({ "windowId": win_id, "tabId": active_tab_id }),
                    Some(key),
                );
                Ok(())
            }
            Err(err) => Err(format!("Erreur ouverture panneau latéral : {err}")),
        }
    }

    pub(in crate::runtime) fn sync_side_panel_for_active_tab(&mut self, win_id: u64) {
        let Some(ext_key) = self
            .windows
            .get(&win_id)
            .and_then(|w| w.side_panel.as_ref())
            .map(|sp| sp.ext_key.clone())
        else {
            return;
        };
        let active_tab_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
        let (path_opt, enabled) = self.resolve_side_panel_options(&ext_key, active_tab_id);
        if !enabled {
            self.close_side_panel(win_id);
            return;
        }
        let wv2_id = self.wv2_id_for_window(win_id, &ext_key);
        let next_url = self.ext_manager.read().ok().and_then(|m| {
            m.find(&ext_key)
                .and_then(|e| e.side_panel_url_for_wv2(wv2_id.as_deref(), path_opt.as_deref()))
        });
        if let Some(url) = next_url {
            if let Some(inst) = self.windows.get_mut(&win_id) {
                if let Some(sp) = &mut inst.side_panel {
                    if sp.url != url {
                        let _ = sp.webview.load_url(&url);
                        sp.url = url;
                    }
                }
            }
        }
    }

    pub(in crate::runtime) fn click_extension_action(&mut self, win_id: u64, key: &str) {
        if !self.is_extension_allowed_in_window(win_id, key) {
            return;
        }
        let open_sp_on_click = self
            .side_panel_states
            .get(key)
            .map(|s| s.open_panel_on_action_click)
            .unwrap_or(false);
        if open_sp_on_click {
            let already_open = self
                .windows
                .get(&win_id)
                .and_then(|w| w.side_panel.as_ref())
                .map(|sp| sp.ext_key == key)
                .unwrap_or(false);
            if already_open {
                self.close_side_panel(win_id);
            } else {
                let _ = self.open_extension_side_panel(win_id, key, None);
            }
            return;
        }
        self.open_extension_popup(win_id, key);
    }

    pub(in crate::runtime) fn handle_extension_command(&mut self, win_id: u64, ext_key: &str, command: &str) {
        if !self.is_extension_allowed_in_window(win_id, ext_key) {
            return;
        }
        if command == "_execute_action" || command == "_execute_browser_action" {
            self.click_extension_action(win_id, ext_key);
            return;
        }
        let active_tab_json = self
            .session
            .window(win_id)
            .and_then(|w| {
                w.active_tab()
                    .map(|t| self.tab_to_chrome_json(win_id, w.active_workspace_id, t))
            })
            .unwrap_or(Value::Null);
        self.bridge.broadcast_event(
            "commands.onCommand",
            json!({ "command": command, "tab": active_tab_json }),
            Some(ext_key),
        );
    }

    pub(in crate::runtime) fn start_extension_update_check(&mut self, manual: bool) {
        if self.ext_update_checking {
            return;
        }
        let has_store_exts = self
            .ext_manager
            .read()
            .map(|m| m.extensions.iter().any(|e| e.source == "store"))
            .unwrap_or(false);
        if !has_store_exts {
            if manual {
                self.ext_status =
                    Some("Aucune extension du Chrome Web Store à mettre à jour.".to_string());
                self.push_ui_state_all();
            }
            return;
        }

        self.ext_update_checking = true;
        if manual {
            self.ext_status = Some("Vérification des mises à jour d'extensions…".to_string());
        }
        self.push_ui_state_all();

        let data_dir = self.data_dir.clone();
        let bridge_url = self.bridge.base_url();
        let bridge_token = self.bridge.token.clone();
        let proxy = self.proxy.clone();

        std::thread::Builder::new()
            .name("chromanion-ext-updater".into())
            .spawn(move || {
                let mgr = ExtensionManager::load(&data_dir);
                match mgr.check_and_stage_store_updates(&bridge_url, &bridge_token) {
                    Ok((checked, updates)) => {
                        let _ = proxy.send_event(UserEvent::ExtensionUpdatesChecked {
                            manual,
                            checked,
                            result: Ok(updates),
                        });
                    }
                    Err(err) => {
                        let _ = proxy.send_event(UserEvent::ExtensionUpdatesChecked {
                            manual,
                            checked: 0,
                            result: Err(err),
                        });
                    }
                }
            })
            .ok();
    }

    pub(in crate::runtime) fn maybe_schedule_auto_extension_update(&mut self) {
        if !self.session.settings.auto_update_extensions || self.ext_update_checking {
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
        let delay_override_ms = std::env::var("CHROMANION_EXT_UPDATE_DELAY_MS")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok());
        let min_delay = match delay_override_ms {
            Some(ms) => Duration::from_millis(ms),
            None => Duration::from_secs(EXT_AUTO_UPDATE_STARTUP_DELAY_SECS),
        };
        if self.startup_instant.elapsed() < min_delay {
            return;
        }
        let (has_store_exts, last_check) = self
            .ext_manager
            .read()
            .map(|m| {
                (
                    m.extensions.iter().any(|e| e.source == "store"),
                    m.last_update_check,
                )
            })
            .unwrap_or((false, 0));
        if !has_store_exts {
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let due = if delay_override_ms.is_some() {
            last_check == 0
        } else {
            now.saturating_sub(last_check) >= EXT_AUTO_UPDATE_INTERVAL_SECS
        };
        if due {
            self.start_extension_update_check(false);
        }
    }

    pub(in crate::runtime) fn start_store_install(&mut self, input: String) {
        let requested_id = extract_store_id(&input);
        if let Some(ref id) = requested_id {
            if self.installing_extensions.contains(id) {
                return;
            }
            self.installing_extensions.insert(id.clone());
            self.ext_install_errors.remove(id);
        }
        self.ext_status = Some("Téléchargement de l'extension…".to_string());
        self.push_ui_state_all();
        self.sync_all_chrome_web_store_tabs();

        let data_dir = self.data_dir.clone();
        let bridge_url = self.bridge.base_url();
        let bridge_token = self.bridge.token.clone();
        let proxy = self.proxy.clone();

        std::thread::spawn(move || {
            let mgr = ExtensionManager::load(&data_dir);
            let result = mgr.stage_from_chrome_web_store(&input, &bridge_url, &bridge_token);
            let _ = proxy.send_event(UserEvent::ExtensionStaged {
                requested_id,
                result,
            });
        });
    }

    pub(in crate::runtime) fn start_local_install(&mut self, raw_path: String) {
        let trimmed = raw_path.trim().trim_matches('"').to_string();
        if trimmed.is_empty() {
            self.ext_status = Some("Indiquez le chemin du dossier de l'extension.".to_string());
            self.push_ui_state_all();
            return;
        }
        self.ext_status = Some("Chargement de l'extension locale…".to_string());
        self.push_ui_state_all();

        let data_dir = self.data_dir.clone();
        let bridge_url = self.bridge.base_url();
        let bridge_token = self.bridge.token.clone();
        let proxy = self.proxy.clone();

        std::thread::spawn(move || {
            let mgr = ExtensionManager::load(&data_dir);
            let result =
                mgr.stage_local_folder(PathBuf::from(&trimmed).as_path(), &bridge_url, &bridge_token);
            let _ = proxy.send_event(UserEvent::ExtensionStaged {
                requested_id: None,
                result,
            });
        });
    }
}
