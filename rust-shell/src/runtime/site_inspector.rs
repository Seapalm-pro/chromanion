//! Site Info popover, TLS security details, cookies inspection, and per-origin permissions.

use super::*;

impl BrowserRuntime {
    pub(in crate::runtime) fn permissions_store_for_window(&self, win_id: u64) -> Arc<RwLock<SitePermissionsStore>> {
        if let Some(inst) = self.windows.get(&win_id) {
            if let Some(priv_store) = &inst.private_site_permissions {
                return Arc::clone(priv_store);
            }
        }
        Arc::clone(&self.site_permissions)
    }

    pub(in crate::runtime) fn save_site_permissions(&self) {
        if let Ok(guard) = self.site_permissions.read() {
            if let Err(err) = guard.save(&self.site_permissions_path) {
                eprintln!("[chromanion] failed to save site-permissions.json: {err}");
            }
        }
    }

    pub(in crate::runtime) fn close_site_info(&mut self, win_id: u64, from_blur: bool) {
        let was_open = if let Some(inst) = self.windows.get_mut(&win_id) {
            if inst.site_info_open {
                if from_blur
                    && inst
                        .site_info_opened_at
                        .map(|t| t.elapsed() < Duration::from_millis(220))
                        .unwrap_or(false)
                {
                    return;
                }
                inst.site_info_open = false;
                inst.site_info_opened_at = None;
                inst.site_info_status = None;
                inst.site_info_initial_tab = None;
                inst.site_info_closed_at = Some(Instant::now());
                if from_blur {
                    inst.site_info_blur_closed_at = Some(Instant::now());
                } else {
                    inst.site_info_blur_closed_at = None;
                }
                if let Some(si_wv) = &inst.site_info_webview {
                    let _ = si_wv.set_visible(false);
                    #[cfg(target_os = "windows")]
                    let _ = si_wv.set_memory_usage_level(MemoryUsageLevel::Low);
                }
                true
            } else {
                false
            }
        } else {
            false
        };
        if was_open {
            if !from_blur {
                let active_ext_id = self
                    .session
                    .window(win_id)
                    .and_then(|w| w.active_tab())
                    .filter(|t| !t.is_internal())
                    .map(|t| t.id);
                if !self.headless {
                    if let Some(inst) = self.windows.get(&win_id) {
                        if let Some(wv) = active_ext_id.and_then(|tid| inst.tab_webviews.get(&tid))
                        {
                            let _ = wv.focus();
                        } else {
                            let _ = inst.shell_webview.focus();
                        }
                    }
                }
            }
            self.push_ui_state(win_id);
        }
    }

    pub(in crate::runtime) fn toggle_site_info(
        &mut self,
        win_id: u64,
        anchor_x: Option<f64>,
        anchor_y: Option<f64>,
        initial_tab: Option<String>,
    ) {
        let (is_open, switching_tab, recently_blur_closed) = match self.windows.get_mut(&win_id) {
            Some(inst) => {
                let recent = inst
                    .site_info_blur_closed_at
                    .map(|t| t.elapsed() < Duration::from_millis(280))
                    .unwrap_or(false);
                if recent {
                    inst.site_info_blur_closed_at = None;
                }
                if anchor_x.is_some() {
                    inst.site_info_anchor_x = anchor_x;
                }
                if anchor_y.is_some() {
                    inst.site_info_anchor_y = anchor_y;
                }
                let switching = inst.site_info_open
                    && initial_tab.is_some()
                    && inst.site_info_initial_tab != initial_tab;
                if switching || !inst.site_info_open {
                    inst.site_info_initial_tab = initial_tab.clone();
                }
                (inst.site_info_open, switching, recent)
            }
            None => return,
        };
        if switching_tab {
            if let Some(inst) = self.windows.get(&win_id) {
                let (rect, sw, sh) = inst.site_info_rect(&self.session.settings);
                let scale = inst.window.scale_factor();
                if let Some(si_wv) = &inst.site_info_webview {
                    let _ = si_wv.set_bounds(rect);
                    #[cfg(target_os = "windows")]
                    bring_webview_to_top_rounded(si_wv, sw, sh, scale, 10.0);
                }
            }
            self.push_site_info_state(win_id);
            return;
        }
        if is_open {
            self.close_site_info(win_id, false);
            return;
        }
        if recently_blur_closed {
            return;
        }

        self.close_app_menu(win_id, false);
        self.close_media_hub(win_id, false);
        self.close_extension_popup(win_id);

        let need_create = self
            .windows
            .get(&win_id)
            .map(|inst| inst.site_info_webview.is_none())
            .unwrap_or(false);

        if need_create {
            let (is_private, is_dark, rect, sw, sh, scale) = match self.windows.get(&win_id) {
                Some(inst) => {
                    let (r, sw, sh) = inst.site_info_rect(&self.session.settings);
                    let dark = matches!(self.effective_tao_theme(inst.is_private), TaoTheme::Dark);
                    (inst.is_private, dark, r, sw, sh, inst.window.scale_factor())
                }
                None => return,
            };

            let si_url = if cfg!(target_os = "windows") {
                "http://chromanion-ui.localhost/site-info.html"
            } else {
                "chromanion-ui://localhost/site-info.html"
            };
            let bg_rgba = if is_private {
                (31, 28, 43, 255)
            } else if is_dark {
                (30, 32, 38, 255)
            } else {
                (255, 255, 255, 255)
            };

            let proxy = self.proxy.clone();
            #[cfg(target_os = "windows")]
            let shared_env = self.shared_webview2_env.clone();
            let builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
                .with_incognito(is_private)
                .with_background_color(bg_rgba)
                .with_focused(!self.headless)
                .with_custom_protocol("chromanion-ui".into(), move |_id, _req| {
                    Response::builder()
                        .header(CONTENT_TYPE, "text/html; charset=utf-8")
                        .body(Cow::Borrowed(SITE_INFO_HTML.as_bytes()))
                        .unwrap()
                })
                .with_url(si_url)
                .with_bounds(rect)
                .with_ipc_handler(move |req| {
                    let _ = proxy.send_event(UserEvent::UiMessage {
                        win_id,
                        body: req.into_body(),
                    });
                });

            #[cfg(target_os = "windows")]
            let builder = apply_shared_webview2_env(builder, shared_env.as_ref());

            let res = {
                let Some(inst) = self.windows.get(&win_id) else {
                    return;
                };
                builder.build_as_child(&inst.window)
            };

            match res {
                Ok(si_wv) => {
                    apply_reputation_checking_setting(&si_wv, self.session.settings.smartscreen_enabled);
                    #[cfg(target_os = "windows")]
                    bring_webview_to_top_rounded(&si_wv, sw, sh, scale, 10.0);
                    let _ = si_wv.set_visible(true);
                    if !self.headless {
                        let _ = si_wv.focus();
                    }
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        inst.site_info_webview = Some(si_wv);
                        inst.site_info_open = true;
                        inst.site_info_opened_at = Some(Instant::now());
                        inst.site_info_blur_closed_at = None;
                        inst.site_info_status = None;
                        inst.site_info_closed_at = None;
                    }
                    self.refresh_site_info(win_id);
                    self.push_ui_state(win_id);
                }
                Err(err) => {
                    eprintln!("[chromanion] failed to create floating site-info webview: {err}");
                }
            }
        } else {
            if let Some(inst) = self.windows.get_mut(&win_id) {
                let (rect, sw, sh) = inst.site_info_rect(&self.session.settings);
                let scale = inst.window.scale_factor();
                inst.site_info_open = true;
                inst.site_info_opened_at = Some(Instant::now());
                inst.site_info_blur_closed_at = None;
                inst.site_info_status = None;
                inst.site_info_closed_at = None;
                if let Some(si_wv) = &inst.site_info_webview {
                    #[cfg(target_os = "windows")]
                    let _ = si_wv.set_memory_usage_level(MemoryUsageLevel::Normal);
                    let _ = si_wv.set_bounds(rect);
                    #[cfg(target_os = "windows")]
                    bring_webview_to_top_rounded(si_wv, sw, sh, scale, 10.0);
                    let _ = si_wv.set_visible(true);
                    if !self.headless {
                        let _ = si_wv.focus();
                    }
                }
            }
            self.refresh_site_info(win_id);
            self.push_ui_state(win_id);
        }
    }

    pub(in crate::runtime) fn refresh_site_info(&mut self, win_id: u64) {
        let Some((tab_id, url, is_internal)) = self
            .session
            .window(win_id)
            .and_then(|w| w.active_tab())
            .map(|t| (t.id, t.url.clone(), t.is_internal()))
        else {
            return;
        };

        if let Some(inst) = self.windows.get_mut(&win_id) {
            let init_sec = SiteSecurityInfo::initial_for_url(&url, is_internal);
            inst.site_info_security = Some((url.clone(), init_sec));
            inst.site_info_cookies = Some((url.clone(), Vec::new()));
            inst.site_info_cookies_loading = !is_internal && extract_site_origin(&url).is_some();
        }
        self.push_site_info_state(win_id);

        if is_internal {
            return;
        }

        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let target_wv = inst.tab_webviews.get(&tab_id).unwrap_or(&inst.shell_webview);

        // 1. Live HTTPS / TLS certificate inspection via WebView2 CDP + Windows CryptoAPI
        if url.to_ascii_lowercase().starts_with("https://") {
            if let Some(tab_wv) = inst.tab_webviews.get(&tab_id) {
                let sec_proxy = self.proxy.clone();
                let url_for_sec = url.clone();
                if inspect_tab_security(tab_wv, &url, move |info| {
                    let _ = sec_proxy.send_event(UserEvent::SiteSecurityLoaded {
                        win_id,
                        url: url_for_sec,
                        info,
                    });
                })
                .is_err()
                {
                    let mut fallback = SiteSecurityInfo::initial_for_url(&url, false);
                    fallback.loading = false;
                    let _ = self.proxy.send_event(UserEvent::SiteSecurityLoaded {
                        win_id,
                        url: url.clone(),
                        info: fallback,
                    });
                }
            } else {
                let mut fallback = SiteSecurityInfo::initial_for_url(&url, false);
                fallback.loading = false;
                let _ = self.proxy.send_event(UserEvent::SiteSecurityLoaded {
                    win_id,
                    url: url.clone(),
                    info: fallback,
                });
            }
        }

        // 2. Live cookies for the active URL via ICoreWebView2CookieManager::GetCookies
        if extract_site_origin(&url).is_some() {
            let ck_proxy = self.proxy.clone();
            let url_for_ck = url.clone();
            if get_webview2_cookies_for_url(target_wv, &url, move |res| {
                let cookies = res.unwrap_or_default();
                let _ = ck_proxy.send_event(UserEvent::SiteCookiesLoaded {
                    win_id,
                    url: url_for_ck,
                    cookies,
                });
            })
            .is_err()
            {
                let _ = self.proxy.send_event(UserEvent::SiteCookiesLoaded {
                    win_id,
                    url: url.clone(),
                    cookies: Vec::new(),
                });
            }
        }

        // 3. Native WebView2 non-default permissions (so prompt grants can be inspected & revoked!)
        let perm_proxy = self.proxy.clone();
        let _ = get_webview2_non_default_permissions(target_wv, move |res| {
            if let Ok(entries) = res {
                let _ = perm_proxy
                    .send_event(UserEvent::SiteProfilePermissionsLoaded { win_id, entries });
            }
        });
    }

    pub(in crate::runtime) fn push_site_info_state(&self, win_id: u64) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        if !inst.site_info_open {
            return;
        }
        let Some(si_wv) = &inst.site_info_webview else {
            return;
        };
        let Some(active_tab) = self.session.window(win_id).and_then(|w| w.active_tab()) else {
            return;
        };

        let url = active_tab.url.clone();
        let is_internal = active_tab.is_internal();
        let origin = if is_internal {
            None
        } else {
            extract_site_origin(&url)
        };
        let domain = if is_internal {
            None
        } else {
            normalize_site_domain(&url)
        };

        let security = inst
            .site_info_security
            .as_ref()
            .filter(|(u, _)| u == &url)
            .map(|(_, s)| s.clone())
            .unwrap_or_else(|| SiteSecurityInfo::initial_for_url(&url, is_internal));

        let cookies = inst
            .site_info_cookies
            .as_ref()
            .filter(|(u, _)| u == &url)
            .map(|(_, c)| c.clone())
            .unwrap_or_default();

        let profile_for_domain: Vec<(SitePermissionKind, PermissionDecision)> = domain
            .as_deref()
            .map(|dom| {
                inst.site_info_profile_perms
                    .iter()
                    .filter(|(_, orig, _)| {
                        origin.as_deref().map(|o| orig.eq_ignore_ascii_case(o)).unwrap_or(false)
                            || normalize_site_domain(orig).as_deref() == Some(dom)
                    })
                    .map(|(k, _, d)| (*k, *d))
                    .collect()
            })
            .unwrap_or_default();

        let perm_store_arc = self.permissions_store_for_window(win_id);
        let permissions = perm_store_arc
            .read()
            .map(|guard| {
                build_site_permission_items(&guard, domain.as_deref(), &profile_for_domain)
            })
            .unwrap_or_default();

        let effective_theme = match self.effective_tao_theme(inst.is_private) {
            TaoTheme::Dark => "dark".to_string(),
            _ => "light".to_string(),
        };

        let adblock_info = if is_internal {
            adblock::SiteAdblockInfo::default()
        } else {
            self.adblock.site_info_for_tab(active_tab.id, &url)
        };

        let snapshot = SiteInspectorSnapshot {
            url,
            origin,
            domain,
            is_internal,
            is_private: inst.is_private,
            effective_theme,
            accent_color: self.accent_css_for_window(win_id),
            global_block_popups: self.session.settings.block_popups,
            blocked_popup_url: inst.blocked_popup_url.clone(),
            security,
            cookies,
            cookies_loading: inst.site_info_cookies_loading,
            permissions,
            adblock: adblock_info,
            initial_tab: inst.site_info_initial_tab.clone(),
            status_message: inst.site_info_status.clone(),
        };

        if let Ok(json) = serde_json::to_string(&snapshot) {
            let script = format!(
                "window.__chromanionSiteInfoRender && window.__chromanionSiteInfoRender({json});"
            );
            let _ = si_wv.evaluate_script(&script);
        }
    }

    pub(in crate::runtime) fn sync_domain_permissions_to_webview_origin(&self, win_id: u64, tab_id: u64, url: &str) {
        let Some(origin) = extract_site_origin(url) else {
            return;
        };
        let Some(domain) = normalize_site_domain(url) else {
            return;
        };
        let overrides: Vec<(SitePermissionKind, PermissionDecision)> = {
            let store_arc = self.permissions_store_for_window(win_id);
            let Ok(guard) = store_arc.read() else {
                return;
            };
            let dom_perms = guard.get_domain(&domain);
            if dom_perms.is_all_default() {
                return;
            }
            SitePermissionKind::WEBVIEW2_KINDS
                .iter()
                .filter_map(|&k| {
                    let d = dom_perms.get(k);
                    if d.is_default() {
                        None
                    } else {
                        Some((k, d))
                    }
                })
                .collect()
        };
        if overrides.is_empty() {
            return;
        }
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let host_wv = inst.tab_webviews.get(&tab_id).unwrap_or(&inst.shell_webview);
        for (kind, decision) in overrides {
            let _ = set_webview2_permission_state(host_wv, kind, &origin, decision, |_| {});
        }
    }

    pub(in crate::runtime) fn apply_site_permission_change(
        &mut self,
        win_id: u64,
        domain: String,
        origin: Option<String>,
        kind: SitePermissionKind,
        decision: PermissionDecision,
    ) {
        let Some(norm_domain) = normalize_site_domain(&domain) else {
            return;
        };
        let is_private = self.session.is_window_private(win_id);
        let store_arc = self.permissions_store_for_window(win_id);
        if let Ok(mut guard) = store_arc.write() {
            guard.set(&norm_domain, kind, decision);
        }
        if !is_private {
            self.save_site_permissions();
        }

        if kind.is_webview2_native() {
            let mut target_origins: Vec<String> = Vec::new();
            if let Some(o) = origin.as_deref().and_then(extract_site_origin) {
                target_origins.push(o);
            }
            if let Some(inst) = self.windows.get_mut(&win_id) {
                for (k, orig, _) in &inst.site_info_profile_perms {
                    if *k == kind
                        && normalize_site_domain(orig).as_deref() == Some(norm_domain.as_str())
                        && !target_origins.iter().any(|x| x.eq_ignore_ascii_case(orig))
                    {
                        target_origins.push(orig.clone());
                    }
                }
                inst.site_info_profile_perms.retain(|(k, orig, _)| {
                    !(*k == kind
                        && normalize_site_domain(orig).as_deref() == Some(norm_domain.as_str()))
                });
                if !decision.is_default() {
                    if let Some(first) = target_origins.first() {
                        inst.site_info_profile_perms
                            .push((kind, first.clone(), decision));
                    }
                }
            }
            if target_origins.is_empty() {
                target_origins.push(format!("https://{norm_domain}"));
                target_origins.push(format!("http://{norm_domain}"));
            }
            if let Some(inst) = self.windows.get(&win_id) {
                let active_tab_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
                let host_wv = active_tab_id
                    .and_then(|tid| inst.tab_webviews.get(&tid))
                    .unwrap_or(&inst.shell_webview);
                for orig in &target_origins {
                    let _ = set_webview2_permission_state(host_wv, kind, orig, decision, |_| {});
                }
            }
        }

        if is_private {
            self.push_ui_state(win_id);
        } else {
            self.push_ui_state_all();
        }
    }

    pub(in crate::runtime) fn clear_site_permissions_for_domain(
        &mut self,
        win_id: u64,
        domain: String,
        origin: Option<String>,
    ) {
        let Some(norm_domain) = normalize_site_domain(&domain) else {
            return;
        };
        let is_private = self.session.is_window_private(win_id);
        let store_arc = self.permissions_store_for_window(win_id);
        if let Ok(mut guard) = store_arc.write() {
            guard.clear_domain(&norm_domain);
        }
        if !is_private {
            self.save_site_permissions();
        }

        let mut target_origins: Vec<String> = Vec::new();
        if let Some(o) = origin.as_deref().and_then(extract_site_origin) {
            target_origins.push(o);
        }
        if let Some(inst) = self.windows.get_mut(&win_id) {
            for (_, orig, _) in &inst.site_info_profile_perms {
                if normalize_site_domain(orig).as_deref() == Some(norm_domain.as_str())
                    && !target_origins.iter().any(|x| x.eq_ignore_ascii_case(orig))
                {
                    target_origins.push(orig.clone());
                }
            }
            inst.site_info_profile_perms.retain(|(_, orig, _)| {
                normalize_site_domain(orig).as_deref() != Some(norm_domain.as_str())
            });
            inst.site_info_status = Some(format!("Permissions révoquées pour {norm_domain}."));
        }
        if target_origins.is_empty() {
            target_origins.push(format!("https://{norm_domain}"));
            target_origins.push(format!("http://{norm_domain}"));
        }

        if let Some(inst) = self.windows.get(&win_id) {
            let active_tab_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
            let host_wv = active_tab_id
                .and_then(|tid| inst.tab_webviews.get(&tid))
                .unwrap_or(&inst.shell_webview);
            for orig in &target_origins {
                for &kind in SitePermissionKind::WEBVIEW2_KINDS {
                    let _ = set_webview2_permission_state(
                        host_wv,
                        kind,
                        orig,
                        PermissionDecision::Default,
                        |_| {},
                    );
                }
            }
        }

        if is_private {
            self.push_ui_state(win_id);
        } else {
            self.push_ui_state_all();
        }
    }

    pub(in crate::runtime) fn clear_all_site_permissions(&mut self, win_id: u64) {
        let is_private = self.session.is_window_private(win_id);
        let domains_before: Vec<String> = {
            let store_arc = self.permissions_store_for_window(win_id);
            let Ok(mut guard) = store_arc.write() else {
                return;
            };
            let doms = guard.domains.keys().cloned().collect();
            guard.clear_all();
            doms
        };
        if !is_private {
            self.save_site_permissions();
        }
        if let Some(inst) = self.windows.get(&win_id) {
            let host_wv = &inst.shell_webview;
            for dom in &domains_before {
                for scheme in ["https", "http"] {
                    let orig = format!("{scheme}://{dom}");
                    for &kind in SitePermissionKind::WEBVIEW2_KINDS {
                        let _ = set_webview2_permission_state(
                            host_wv,
                            kind,
                            &orig,
                            PermissionDecision::Default,
                            |_| {},
                        );
                    }
                }
            }
        }
        if let Some(inst) = self.windows.get_mut(&win_id) {
            inst.site_info_profile_perms.clear();
        }
        if !is_private {
            self.settings_status = Some("Toutes les permissions par domaine ont été révoquées.".to_string());
            self.push_ui_state_all();
        } else {
            self.push_ui_state(win_id);
        }
    }
}
