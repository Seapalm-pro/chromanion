//! Floating child WebView overlays: App Menu, Tab Hover Preview, and Find-in-Page Bar.

use super::*;

impl BrowserRuntime {
    pub(in crate::runtime) fn capture_tab_preview_if_needed(&self, win_id: u64, tab_id: u64, force: bool) {
        if self.headless || !self.session.settings.show_tab_hover_preview {
            return;
        }
        let is_external = self
            .session
            .find_tab(tab_id)
            .map(|(_, _, t)| !t.is_internal())
            .unwrap_or(false);
        if !is_external {
            return;
        }
        if !force {
            if let Ok(guard) = self.tab_previews.read() {
                if let Some((_, ts, _)) = guard.get(&tab_id) {
                    if ts.elapsed() < Duration::from_secs(4) {
                        return;
                    }
                }
            }
        }
        let Some(wv) = self
            .windows
            .get(&win_id)
            .and_then(|inst| inst.tab_webviews.get(&tab_id))
        else {
            return;
        };
        let proxy = self.proxy.clone();
        capture_webview_preview(wv, move |bytes| {
            if !bytes.is_empty() {
                let _ = proxy.send_event(UserEvent::TabPreviewCaptured { tab_id, bytes });
            }
        });
    }

    pub(in crate::runtime) fn hide_tab_hover_preview(&mut self, win_id: u64) {
        if let Some(inst) = self.windows.get_mut(&win_id) {
            if inst.tab_preview_open {
                inst.tab_preview_open = false;
                inst.tab_preview_tab_id = None;
                inst.tab_preview_closed_at = Some(Instant::now());
                if let Some(pv) = &inst.tab_preview_webview {
                    let _ = pv.set_visible(false);
                    #[cfg(target_os = "windows")]
                    let _ = pv.set_memory_usage_level(MemoryUsageLevel::Low);
                }
            }
        }
    }

    pub(in crate::runtime) fn push_tab_preview_state(&self, win_id: u64) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        if !inst.tab_preview_open {
            return;
        }
        let Some(pv_wv) = &inst.tab_preview_webview else {
            return;
        };
        let Some(tab_id) = inst.tab_preview_tab_id else {
            return;
        };
        let Some(win) = self.session.window(win_id) else {
            return;
        };
        let Some((ws_id, tab)) = win.find_tab(tab_id) else {
            return;
        };
        let is_dark = matches!(self.effective_tao_theme(inst.is_private), TaoTheme::Dark);
        let theme_str = if inst.is_private || is_dark {
            "dark"
        } else {
            "light"
        };
        let accent = self.accent_css_for_window(win_id);
        let favicon_key = if tab.is_internal() {
            None
        } else {
            self.favicons.read().ok().and_then(|favs| {
                tab.favicon_key
                    .as_deref()
                    .filter(|k| favs.has_key(k, inst.is_private))
                    .map(|k| k.to_string())
                    .or_else(|| favs.lookup_key_for_url(&tab.url, inst.is_private))
            })
        };
        let (group_title, group_color) = tab
            .group_id
            .and_then(|gid| {
                win.workspaces
                    .iter()
                    .find(|w| w.id == ws_id)
                    .and_then(|ws| ws.tab_groups.iter().find(|g| g.id == gid))
            })
            .map(|g| {
                (
                    Some(g.title.clone()),
                    Some(self.resolve_color_hex(&g.color, is_dark)),
                )
            })
            .unwrap_or((None, None));
        let preview_ver = self
            .tab_previews
            .read()
            .ok()
            .and_then(|map| map.get(&tab_id).map(|(ver, _, _)| *ver));
        let (ram_mb, ram_shared) = if matches!(tab.load_state, TabLoadState::Loaded | TabLoadState::Loading) {
            match self.tab_ram_map.get(&tab_id).copied() {
                Some((mb, shared)) => (Some(mb), shared),
                None => (None, false),
            }
        } else {
            (None, false)
        };
        let is_active = win.active_tab_id() == Some(tab_id);
        let sleep_in_secs = win.seconds_until_sleep(&self.session.settings, tab, Instant::now());
        let load_state_str = match tab.load_state {
            TabLoadState::Deferred => "deferred",
            TabLoadState::Loading => "loading",
            TabLoadState::Loaded => "loaded",
            TabLoadState::Internal => "internal",
        };
        let payload = json!({
            "theme": theme_str,
            "is_private": inst.is_private,
            "accent": accent,
            "tab_id": tab.id,
            "title": tab.display_title(),
            "url": tab.url,
            "favicon_key": favicon_key,
            "load_state": load_state_str,
            "is_active": is_active,
            "pinned": tab.pinned,
            "is_audible": tab.is_audible,
            "is_muted": tab.is_muted,
            "auto_unloaded": tab.auto_unloaded,
            "awaiting_focus": !inst.has_ever_focused,
            "protect_pinned": self.session.settings.protect_pinned_tabs,
            "sleep_in_secs": sleep_in_secs,
            "ram_mb": ram_mb,
            "ram_shared": ram_shared,
            "group_title": group_title,
            "group_color": group_color,
            "has_preview": preview_ver.is_some(),
            "preview_url": preview_ver.map(|v| format!("/tab-shot/{tab_id}?v={v}")),
        });
        if let Ok(json_str) = serde_json::to_string(&payload) {
            let script = format!(
                "window.__chromanionRenderTabPreview && window.__chromanionRenderTabPreview({json_str});"
            );
            let _ = pv_wv.evaluate_script(&script);
        }
    }

    pub(in crate::runtime) fn show_tab_hover_preview(
        &mut self,
        win_id: u64,
        tab_id: u64,
        anchor_x: f64,
        anchor_y: f64,
        anchor_w: f64,
        anchor_h: f64,
    ) {
        if self.headless || !self.session.settings.show_tab_hover_preview {
            return;
        }
        let Some((blocked, need_create, is_private, is_dark, scale)) =
            self.windows.get(&win_id).map(|inst| {
                let blocked = inst.overlay_open
                    || inst.menu_open
                    || inst.site_info_open
                    || inst.media_hub_open
                    || inst.is_quick_peek_open();
                let dark = matches!(self.effective_tao_theme(inst.is_private), TaoTheme::Dark);
                (
                    blocked,
                    inst.tab_preview_webview.is_none(),
                    inst.is_private,
                    dark,
                    inst.window.scale_factor(),
                )
            })
        else {
            return;
        };
        if blocked {
            self.hide_tab_hover_preview(win_id);
            return;
        }
        let Some((tab_win_id, _, tab_is_loaded, tab_is_active)) = self
            .session
            .find_tab(tab_id)
            .map(|(w, _, t)| {
                let loaded = matches!(t.load_state, TabLoadState::Loaded | TabLoadState::Loading);
                let active = self
                    .session
                    .window(w)
                    .and_then(|ww| ww.active_tab_id())
                    == Some(t.id);
                (w, t.id, loaded, active)
            })
        else {
            return;
        };
        if tab_win_id != win_id {
            return;
        }

        if let Some(inst) = self.windows.get_mut(&win_id) {
            inst.tab_preview_tab_id = Some(tab_id);
            inst.tab_preview_anchor = Some((anchor_x, anchor_y, anchor_w, anchor_h));
        }

        if need_create {
            let (rect, pw, ph) = match self.windows.get(&win_id) {
                Some(inst) => inst.tab_preview_rect(&self.session.settings),
                None => return,
            };
            let pv_url = if cfg!(target_os = "windows") {
                "http://chromanion-ui.localhost/tab-preview.html"
            } else {
                "chromanion-ui://localhost/tab-preview.html"
            };
            let bg_rgba = if is_private {
                (31, 28, 43, 255)
            } else if is_dark {
                (28, 30, 36, 255)
            } else {
                (255, 255, 255, 255)
            };
            let favicons = Arc::clone(&self.favicons);
            let previews = Arc::clone(&self.tab_previews);
            #[cfg(target_os = "windows")]
            let shared_env = self.shared_webview2_env.clone();
            let builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
                .with_incognito(is_private)
                .with_background_color(bg_rgba)
                .with_focused(false)
                .with_custom_protocol("chromanion-ui".into(), move |_id, req| {
                    let path = req.uri().path();
                    if path == "/logo.png" {
                        Response::builder()
                            .header(CONTENT_TYPE, "image/png")
                            .body(Cow::Borrowed(LOGO_PNG))
                            .unwrap()
                    } else if let Some(fav_key) = path.strip_prefix("/favicon/") {
                        let fav_opt = favicons
                            .read()
                            .ok()
                            .and_then(|store| store.read_favicon(fav_key, is_private));
                        if let Some((mime, bytes)) = fav_opt {
                            Response::builder()
                                .header(CONTENT_TYPE, mime)
                                .body(Cow::Owned(bytes))
                                .unwrap()
                        } else {
                            Response::builder()
                                .status(404)
                                .body(Cow::Borrowed(&[] as &[u8]))
                                .unwrap()
                        }
                    } else if let Some(tid_str) = path.strip_prefix("/tab-shot/") {
                        let bytes_opt = tid_str.parse::<u64>().ok().and_then(|tid| {
                            previews
                                .read()
                                .ok()
                                .and_then(|m| m.get(&tid).map(|(_, _, b)| b.clone()))
                        });
                        if let Some(bytes) = bytes_opt {
                            Response::builder()
                                .header(CONTENT_TYPE, "image/jpeg")
                                .header("Cache-Control", "no-store")
                                .body(Cow::Owned(bytes))
                                .unwrap()
                        } else {
                            Response::builder()
                                .status(404)
                                .body(Cow::Borrowed(&[] as &[u8]))
                                .unwrap()
                        }
                    } else {
                        Response::builder()
                            .header(CONTENT_TYPE, "text/html; charset=utf-8")
                            .body(Cow::Borrowed(TAB_PREVIEW_HTML.as_bytes()))
                            .unwrap()
                    }
                })
                .with_url(pv_url)
                .with_bounds(rect);

            #[cfg(target_os = "windows")]
            let builder = apply_shared_webview2_env(builder, shared_env.as_ref());

            let res = {
                let Some(inst) = self.windows.get(&win_id) else {
                    return;
                };
                builder.build_as_child(&inst.window)
            };

            match res {
                Ok(pv_wv) => {
                    apply_reputation_checking_setting(&pv_wv, self.session.settings.smartscreen_enabled);
                    #[cfg(target_os = "windows")]
                    bring_webview_to_top_rounded(&pv_wv, pw, ph, scale, 10.0);
                    let _ = pv_wv.set_visible(true);
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        inst.tab_preview_webview = Some(pv_wv);
                        inst.tab_preview_open = true;
                        inst.tab_preview_closed_at = None;
                    }
                }
                Err(err) => {
                    eprintln!("[chromanion] failed to create tab preview webview: {err}");
                    return;
                }
            }
        } else if let Some(inst) = self.windows.get_mut(&win_id) {
            let (rect, pw, ph) = inst.tab_preview_rect(&self.session.settings);
            inst.tab_preview_open = true;
            inst.tab_preview_closed_at = None;
            if let Some(pv_wv) = &inst.tab_preview_webview {
                #[cfg(target_os = "windows")]
                let _ = pv_wv.set_memory_usage_level(MemoryUsageLevel::Normal);
                let _ = pv_wv.set_bounds(rect);
                #[cfg(target_os = "windows")]
                bring_webview_to_top_rounded(pv_wv, pw, ph, scale, 10.0);
                let _ = pv_wv.set_visible(true);
            }
        }

        // Refresh live screenshot if hovering the currently visible active tab
        if tab_is_loaded && tab_is_active {
            self.capture_tab_preview_if_needed(win_id, tab_id, false);
        }
        if tab_is_loaded && !self.tab_ram_map.contains_key(&tab_id) {
            self.request_renderer_ram_refresh();
        }
        self.push_tab_preview_state(win_id);
    }

    pub(in crate::runtime) fn close_app_menu(&mut self, win_id: u64, from_blur: bool) {
        let was_open = if let Some(inst) = self.windows.get_mut(&win_id) {
            if inst.menu_open {
                if from_blur
                    && inst
                        .menu_opened_at
                        .map(|t| t.elapsed() < Duration::from_millis(220))
                        .unwrap_or(false)
                {
                    return;
                }
                inst.menu_open = false;
                inst.menu_opened_at = None;
                inst.menu_closed_at = Some(Instant::now());
                if from_blur {
                    inst.menu_blur_closed_at = Some(Instant::now());
                } else {
                    inst.menu_blur_closed_at = None;
                }
                if let Some(mwv) = &inst.menu_webview {
                    let _ = mwv.set_visible(false);
                    let _ = mwv.evaluate_script(
                        "window.__chromanionMenuReset && window.__chromanionMenuReset();",
                    );
                    #[cfg(target_os = "windows")]
                    let _ = mwv.set_memory_usage_level(MemoryUsageLevel::Low);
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
                        if let Some(wv) = active_ext_id.and_then(|tid| inst.tab_webviews.get(&tid)) {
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

    pub(in crate::runtime) fn toggle_app_menu(&mut self, win_id: u64) {
        let (is_open, recently_blur_closed) = match self.windows.get_mut(&win_id) {
            Some(inst) => {
                let recent = inst
                    .menu_blur_closed_at
                    .map(|t| t.elapsed() < Duration::from_millis(280))
                    .unwrap_or(false);
                if recent {
                    inst.menu_blur_closed_at = None;
                }
                (inst.menu_open, recent)
            }
            None => return,
        };
        if is_open {
            self.close_app_menu(win_id, false);
            return;
        }
        if recently_blur_closed {
            return;
        }

        // Open floating app-menu WebView directly over the active tab without hiding the page!
        self.close_quick_peek(win_id, false);
        self.close_site_info(win_id, false);
        self.close_media_hub(win_id, false);
        self.close_extension_popup(win_id);
        let need_create = self
            .windows
            .get(&win_id)
            .map(|inst| inst.menu_webview.is_none())
            .unwrap_or(false);

        if need_create {
            let (is_private, is_dark, rect, mw, mh, scale) = match self.windows.get(&win_id) {
                Some(inst) => {
                    let (r, mw, mh) = inst.app_menu_rect(&self.session.settings);
                    let dark = matches!(self.effective_tao_theme(inst.is_private), TaoTheme::Dark);
                    (
                        inst.is_private,
                        dark,
                        r,
                        mw,
                        mh,
                        inst.window.scale_factor(),
                    )
                }
                None => return,
            };

            let menu_url = if cfg!(target_os = "windows") {
                "http://chromanion-ui.localhost/app-menu.html"
            } else {
                "chromanion-ui://localhost/app-menu.html"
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
                .with_custom_protocol("chromanion-ui".into(), move |_id, req| {
                    let path = req.uri().path();
                    if path == "/logo.png" {
                        Response::builder()
                            .header(CONTENT_TYPE, "image/png")
                            .body(Cow::Borrowed(LOGO_PNG))
                            .unwrap()
                    } else {
                        Response::builder()
                            .header(CONTENT_TYPE, "text/html; charset=utf-8")
                            .body(Cow::Borrowed(APP_MENU_HTML.as_bytes()))
                            .unwrap()
                    }
                })
                .with_url(menu_url)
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
                Ok(mwv) => {
                    apply_reputation_checking_setting(&mwv, self.session.settings.smartscreen_enabled);
                    #[cfg(target_os = "windows")]
                    bring_webview_to_top_rounded(&mwv, mw, mh, scale, 10.0);
                    let _ = mwv.set_visible(true);
                    if !self.headless {
                        let _ = mwv.focus();
                    }
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        inst.menu_webview = Some(mwv);
                        inst.menu_open = true;
                        inst.menu_opened_at = Some(Instant::now());
                        inst.menu_blur_closed_at = None;
                        inst.menu_closed_at = None;
                    }
                    self.push_ui_state(win_id);
                }
                Err(err) => {
                    eprintln!("[chromanion] failed to create floating app-menu webview: {err}");
                }
            }
        } else {
            if let Some(inst) = self.windows.get_mut(&win_id) {
                inst.menu_height = APP_MENU_DEFAULT_HEIGHT;
                let (rect, mw, mh) = inst.app_menu_rect(&self.session.settings);
                let scale = inst.window.scale_factor();
                inst.menu_open = true;
                inst.menu_opened_at = Some(Instant::now());
                inst.menu_blur_closed_at = None;
                inst.menu_closed_at = None;
                if let Some(mwv) = &inst.menu_webview {
                    #[cfg(target_os = "windows")]
                    let _ = mwv.set_memory_usage_level(MemoryUsageLevel::Normal);
                    let _ = mwv.evaluate_script(
                        "window.__chromanionMenuReset && window.__chromanionMenuReset();",
                    );
                    let _ = mwv.set_bounds(rect);
                    #[cfg(target_os = "windows")]
                    bring_webview_to_top_rounded(mwv, mw, mh, scale, 10.0);
                    let _ = mwv.set_visible(true);
                    if !self.headless {
                        let _ = mwv.focus();
                    }
                }
            }
            self.push_ui_state(win_id);
        }
    }

    pub(in crate::runtime) fn active_split_for_find(&self, win_id: u64) -> Option<(usize, SplitViewState)> {
        let win = self.session.window(win_id)?;
        let sv = win.active_split()?.clone();
        let pane_idx = win.active_split_pane_index().unwrap_or(0);
        Some((pane_idx, sv))
    }

    pub(in crate::runtime) fn reposition_find_bar(&self, win_id: u64) {
        let split_info = self.active_split_for_find(win_id);
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let Some(fb_wv) = &inst.find_bar_webview else {
            return;
        };
        if !inst.find_bar_open || inst.overlay_open {
            let _ = fb_wv.set_visible(false);
            return;
        }
        let (rect, fw, fh) = inst.find_bar_rect(&self.session.settings, split_info);
        let _ = fb_wv.set_bounds(rect);
        #[cfg(target_os = "windows")]
        bring_webview_to_top_rounded(fb_wv, fw, fh, inst.window.scale_factor(), 10.0);
        let _ = fb_wv.set_visible(true);
    }

    pub(in crate::runtime) fn push_find_bar_state(
        &self,
        win_id: u64,
        sync_input: bool,
        focus_input: bool,
        select_all: bool,
    ) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let Some(fb_wv) = &inst.find_bar_webview else {
            return;
        };
        let effective_theme = if inst.is_private {
            "dark"
        } else {
            match self.effective_tao_theme(false) {
                TaoTheme::Dark => "dark",
                _ => "light",
            }
        };
        let accent = self.accent_css_for_window(win_id);
        let payload = json!({
            "effective_theme": effective_theme,
            "is_private": inst.is_private,
            "accent": accent,
            "query": inst.find_bar_query,
            "case_sensitive": inst.find_bar_case_sensitive,
            "whole_word": inst.find_bar_whole_word,
            "active_match": inst.find_bar_active_match,
            "match_count": inst.find_bar_match_count,
            "pending": inst.find_bar_pending,
            "sync_input": sync_input,
            "focus_input": focus_input,
            "select_all": select_all,
        });
        if let Ok(serialized) = serde_json::to_string(&payload) {
            let script = format!(
                "window.__chromanionFindRender && window.__chromanionFindRender({serialized});"
            );
            let _ = fb_wv.evaluate_script(&script);
        }
    }

    pub(in crate::runtime) fn stop_find_on_tab(&mut self, win_id: u64, tab_id: u64) {
        if let Some(inst) = self.windows.get(&win_id) {
            if let Some(session) = inst.tab_find_sessions.get(&tab_id) {
                session.stop();
            }
            if inst.tab_find_fallback_used.contains(&tab_id) {
                if let Some(wv) = inst.tab_webviews.get(&tab_id) {
                    fallback_js_stop(wv);
                }
            }
            let _ = inst.shell_webview.evaluate_script(
                "window.__chromanionInternalFindStop && window.__chromanionInternalFindStop();",
            );
        }
    }

    pub(in crate::runtime) fn open_find_bar(&mut self, win_id: u64) {
        let Some((tab_id, _is_internal)) = self
            .session
            .window(win_id)
            .and_then(|w| w.active_tab())
            .map(|t| (t.id, t.is_internal()))
        else {
            return;
        };

        self.hide_tab_hover_preview(win_id);
        self.close_quick_peek(win_id, false);
        self.close_app_menu(win_id, false);
        self.close_site_info(win_id, false);
        self.close_media_hub(win_id, false);
        self.close_screenshot_tool(win_id, false);
        self.close_extension_popup(win_id);

        let split_info = self.active_split_for_find(win_id);
        let prev_tab = self
            .windows
            .get(&win_id)
            .and_then(|inst| inst.find_bar_tab_id);
        if let Some(old_tid) = prev_tab {
            if old_tid != tab_id {
                self.stop_find_on_tab(win_id, old_tid);
            }
        }

        let need_create = self
            .windows
            .get(&win_id)
            .map(|inst| inst.find_bar_webview.is_none())
            .unwrap_or(false);

        if need_create {
            let (is_private, is_dark, rect, fw, fh, scale) = match self.windows.get(&win_id) {
                Some(inst) => {
                    let (r, fw, fh) = inst.find_bar_rect(&self.session.settings, split_info);
                    let dark = matches!(self.effective_tao_theme(inst.is_private), TaoTheme::Dark);
                    (inst.is_private, dark, r, fw, fh, inst.window.scale_factor())
                }
                None => return,
            };

            let fb_url = if cfg!(target_os = "windows") {
                "http://chromanion-ui.localhost/find-bar.html"
            } else {
                "chromanion-ui://localhost/find-bar.html"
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
                        .body(Cow::Borrowed(FIND_BAR_HTML.as_bytes()))
                        .unwrap()
                })
                .with_url(fb_url)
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
                Ok(fb_wv) => {
                    apply_reputation_checking_setting(&fb_wv, self.session.settings.smartscreen_enabled);
                    let accel_proxy = self.proxy.clone();
                    let _ = attach_webview2_accelerator_handler(
                        &fb_wv,
                        Arc::clone(&self.browser_shortcuts),
                        Arc::clone(&self.ext_shortcuts),
                        Arc::clone(&self.shortcut_capture_active),
                        move |event| {
                            let _ = accel_proxy
                                .send_event(UserEvent::WindowAccelerator { win_id, event });
                        },
                    );
                    #[cfg(target_os = "windows")]
                    bring_webview_to_top_rounded(&fb_wv, fw, fh, scale, 10.0);
                    let _ = fb_wv.set_visible(true);
                    if !self.headless {
                        let _ = fb_wv.focus();
                    }
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        inst.find_bar_webview = Some(fb_wv);
                        inst.find_bar_open = true;
                        inst.find_bar_tab_id = Some(tab_id);
                        inst.find_bar_closed_at = None;
                    }
                }
                Err(err) => {
                    eprintln!("[chromanion] failed to create floating find-bar webview: {err}");
                    return;
                }
            }
        } else if let Some(inst) = self.windows.get_mut(&win_id) {
            let (rect, fw, fh) = inst.find_bar_rect(&self.session.settings, split_info);
            let scale = inst.window.scale_factor();
            inst.find_bar_open = true;
            inst.find_bar_tab_id = Some(tab_id);
            inst.find_bar_closed_at = None;
            if let Some(fb_wv) = &inst.find_bar_webview {
                #[cfg(target_os = "windows")]
                let _ = fb_wv.set_memory_usage_level(MemoryUsageLevel::Normal);
                let _ = fb_wv.set_bounds(rect);
                #[cfg(target_os = "windows")]
                bring_webview_to_top_rounded(fb_wv, fw, fh, scale, 10.0);
                let _ = fb_wv.set_visible(!inst.overlay_open);
                if !self.headless && !inst.overlay_open {
                    let _ = fb_wv.focus();
                }
            }
        }

        let has_query = self
            .windows
            .get(&win_id)
            .map(|inst| !inst.find_bar_query.is_empty())
            .unwrap_or(false);
        self.push_find_bar_state(win_id, true, true, true);
        if has_query {
            self.execute_find_query(win_id);
        }
        self.push_ui_state(win_id);
    }

    pub(in crate::runtime) fn close_find_bar(&mut self, win_id: u64, restore_focus: bool) {
        let prev_tab = self
            .windows
            .get(&win_id)
            .filter(|inst| inst.find_bar_open)
            .and_then(|inst| inst.find_bar_tab_id);

        let was_open = if let Some(inst) = self.windows.get_mut(&win_id) {
            if inst.find_bar_open {
                inst.find_bar_open = false;
                inst.find_bar_pending = false;
                inst.find_bar_active_match = 0;
                inst.find_bar_match_count = 0;
                inst.find_bar_tab_id = None;
                inst.find_bar_closed_at = Some(Instant::now());
                if let Some(fb_wv) = &inst.find_bar_webview {
                    let _ = fb_wv.set_visible(false);
                    #[cfg(target_os = "windows")]
                    let _ = fb_wv.set_memory_usage_level(MemoryUsageLevel::Low);
                }
                true
            } else {
                false
            }
        } else {
            false
        };

        if let Some(tid) = prev_tab {
            self.stop_find_on_tab(win_id, tid);
        } else if was_open {
            if let Some(inst) = self.windows.get(&win_id) {
                let _ = inst.shell_webview.evaluate_script(
                    "window.__chromanionInternalFindStop && window.__chromanionInternalFindStop();",
                );
            }
        }

        if was_open {
            if restore_focus && !self.headless {
                let active_ext_id = self
                    .session
                    .window(win_id)
                    .and_then(|w| w.active_tab())
                    .filter(|t| !t.is_internal())
                    .map(|t| t.id);
                if let Some(inst) = self.windows.get(&win_id) {
                    if let Some(wv) = active_ext_id.and_then(|tid| inst.tab_webviews.get(&tid)) {
                        let _ = wv.focus();
                    } else {
                        let _ = inst.shell_webview.focus();
                    }
                }
            }
            self.push_ui_state(win_id);
        }
    }

    pub(in crate::runtime) fn execute_find_query(&mut self, win_id: u64) {
        let Some((tab_id, is_internal)) = self
            .session
            .window(win_id)
            .and_then(|w| w.active_tab())
            .map(|t| (t.id, t.is_internal()))
        else {
            return;
        };

        let (opts, seq) = match self.windows.get_mut(&win_id) {
            Some(inst) => {
                inst.find_bar_tab_id = Some(tab_id);
                inst.find_bar_seq = inst.find_bar_seq.wrapping_add(1).max(1);
                let seq = inst.find_bar_seq;
                let opts = FindQueryOptions {
                    query: inst.find_bar_query.clone(),
                    case_sensitive: inst.find_bar_case_sensitive,
                    whole_word: inst.find_bar_whole_word,
                };
                if opts.query.is_empty() {
                    inst.find_bar_active_match = 0;
                    inst.find_bar_match_count = 0;
                    inst.find_bar_pending = false;
                } else {
                    inst.find_bar_pending = true;
                }
                (opts, seq)
            }
            None => return,
        };

        if opts.query.is_empty() {
            self.stop_find_on_tab(win_id, tab_id);
            self.push_find_bar_state(win_id, false, false, false);
            return;
        }

        if is_internal {
            if let Some(inst) = self.windows.get(&win_id) {
                let payload = json!({
                    "tab_id": tab_id,
                    "seq": seq,
                    "query": opts.query,
                    "case_sensitive": opts.case_sensitive,
                    "whole_word": opts.whole_word,
                });
                if let Ok(serialized) = serde_json::to_string(&payload) {
                    let script = format!(
                        "window.__chromanionInternalFindStart && window.__chromanionInternalFindStart({serialized});"
                    );
                    let _ = inst.shell_webview.evaluate_script(&script);
                }
            }
            return;
        }

        // External tab: prefer native WebView2 ICoreWebView2Find, fallback to CSS Highlight JS
        let has_native = self
            .windows
            .get(&win_id)
            .map(|inst| inst.tab_find_sessions.contains_key(&tab_id))
            .unwrap_or(false);
        let fallback_marked = self
            .windows
            .get(&win_id)
            .map(|inst| inst.tab_find_fallback_used.contains(&tab_id))
            .unwrap_or(false);

        if !has_native && !fallback_marked {
            let proxy = self.proxy.clone();
            let attached = self
                .windows
                .get(&win_id)
                .and_then(|inst| inst.tab_webviews.get(&tab_id))
                .and_then(|wv| {
                    NativeFindSession::attach(wv, move |state| {
                        let _ = proxy.send_event(UserEvent::FindResultsUpdated {
                            win_id,
                            tab_id,
                            seq: 0,
                            state,
                        });
                    })
                });
            if let Some(inst) = self.windows.get_mut(&win_id) {
                if let Some(session) = attached {
                    inst.tab_find_sessions.insert(tab_id, session);
                } else if inst.tab_webviews.contains_key(&tab_id) {
                    inst.tab_find_fallback_used.insert(tab_id);
                }
            }
        }

        let started_native = if let Some(inst) = self.windows.get(&win_id) {
            if let Some(session) = inst.tab_find_sessions.get(&tab_id) {
                let proxy = self.proxy.clone();
                session
                    .start(&opts, move |state| {
                        let _ = proxy.send_event(UserEvent::FindResultsUpdated {
                            win_id,
                            tab_id,
                            seq,
                            state,
                        });
                    })
                    .is_ok()
            } else {
                false
            }
        } else {
            false
        };

        if !started_native {
            if let Some(inst) = self.windows.get_mut(&win_id) {
                if let Some(wv) = inst.tab_webviews.get(&tab_id) {
                    inst.tab_find_fallback_used.insert(tab_id);
                    fallback_js_start(wv, &opts, seq);
                } else {
                    inst.find_bar_pending = false;
                    inst.find_bar_active_match = 0;
                    inst.find_bar_match_count = 0;
                    self.push_find_bar_state(win_id, false, false, false);
                }
            }
        }
    }

    pub(in crate::runtime) fn step_find_match(&mut self, win_id: u64, forward: bool) {
        let is_open = self
            .windows
            .get(&win_id)
            .map(|inst| inst.find_bar_open)
            .unwrap_or(false);
        if !is_open {
            self.open_find_bar(win_id);
            return;
        }

        let Some((tab_id, is_internal)) = self
            .session
            .window(win_id)
            .and_then(|w| w.active_tab())
            .map(|t| (t.id, t.is_internal()))
        else {
            return;
        };

        let (has_query, seq) = match self.windows.get_mut(&win_id) {
            Some(inst) => {
                if inst.find_bar_query.is_empty() {
                    (false, inst.find_bar_seq)
                } else {
                    inst.find_bar_seq = inst.find_bar_seq.wrapping_add(1).max(1);
                    (true, inst.find_bar_seq)
                }
            }
            None => return,
        };
        if !has_query {
            self.push_find_bar_state(win_id, false, true, false);
            return;
        }

        if is_internal {
            if let Some(inst) = self.windows.get(&win_id) {
                let payload = json!({
                    "tab_id": tab_id,
                    "seq": seq,
                    "forward": forward,
                });
                if let Ok(serialized) = serde_json::to_string(&payload) {
                    let script = format!(
                        "window.__chromanionInternalFindStep && window.__chromanionInternalFindStep({serialized});"
                    );
                    let _ = inst.shell_webview.evaluate_script(&script);
                }
            }
            return;
        }

        let stepped = if let Some(inst) = self.windows.get(&win_id) {
            if let Some(session) = inst.tab_find_sessions.get(&tab_id) {
                let res = if forward {
                    session.find_next()
                } else {
                    session.find_previous()
                };
                res.ok()
            } else {
                None
            }
        } else {
            None
        };

        if let Some(st) = stepped {
            self.apply_find_result(win_id, tab_id, seq, st);
        } else if let Some(inst) = self.windows.get(&win_id) {
            if let Some(wv) = inst.tab_webviews.get(&tab_id) {
                fallback_js_step(wv, if forward { 1 } else { -1 }, seq);
            }
        }
    }

    pub(in crate::runtime) fn apply_find_result(&mut self, win_id: u64, tab_id: u64, seq: u64, state: FindMatchState) {
        let should_push = if let Some(inst) = self.windows.get_mut(&win_id) {
            if !inst.find_bar_open || inst.find_bar_tab_id != Some(tab_id) {
                false
            } else if seq != 0 && seq < inst.find_bar_seq {
                false
            } else {
                inst.find_bar_pending = false;
                inst.find_bar_active_match = state.active_match;
                inst.find_bar_match_count = state.match_count;
                true
            }
        } else {
            false
        };
        if should_push {
            self.push_find_bar_state(win_id, false, false, false);
        }
    }
}
