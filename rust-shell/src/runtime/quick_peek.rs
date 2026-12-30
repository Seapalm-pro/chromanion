//! Quick Peek ("Aperçu Éclair") ephemeral modal WebView overlay.
//!
//! Opens a link in a centered 80% modal WebView sharing the single unified `WebContext`
//! without creating any tab in `SessionState`. Dismissing via `Escape` or clicking outside
//! destroys the WebView immediately (0 tab created, 0 residual renderer RAM). Users can also
//! promote the peeked page to a real tab or side-by-side Split View at any time.

use super::*;

pub(in crate::runtime) const QUICK_PEEK_HEADER_HEIGHT: f64 = 44.0;
pub(in crate::runtime) const QUICK_PEEK_SCREEN_RATIO: f64 = 0.80;
const QUICK_PEEK_ADBLOCK_ID_BASE: u64 = u64::MAX - 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::runtime) struct QuickPeekLayout {
    pub card_x: f64,
    pub card_y: f64,
    pub card_w: f64,
    pub card_h: f64,
    pub header_h: f64,
    pub webview_x: f64,
    pub webview_y: f64,
    pub webview_w: f64,
    pub webview_h: f64,
}

impl QuickPeekLayout {
    pub(in crate::runtime) fn webview_rect(&self) -> Rect {
        Rect {
            position: WryLogicalPosition::new(self.webview_x, self.webview_y).into(),
            size: WryLogicalSize::new(self.webview_w, self.webview_h).into(),
        }
    }
}

pub(in crate::runtime) struct QuickPeekInstance {
    pub(in crate::runtime) seq: u64,
    pub(in crate::runtime) webview: WebView,
    pub(in crate::runtime) url: String,
    pub(in crate::runtime) title: String,
    pub(in crate::runtime) loading: bool,
    pub(in crate::runtime) can_go_back: bool,
    pub(in crate::runtime) can_go_forward: bool,
    pub(in crate::runtime) favicon_key: Option<String>,
    pub(in crate::runtime) source_tab_id: Option<u64>,
    pub(in crate::runtime) backdrop_tab_id: Option<u64>,
}

/// Computes the exact centered 80% modal card and inner WebView bounds for a window.
pub(in crate::runtime) fn compute_quick_peek_layout(win_w: f64, win_h: f64) -> QuickPeekLayout {
    let w = win_w.max(320.0);
    let h = win_h.max(240.0);
    let margin_x = 16.0_f64.min((w * 0.08).max(8.0));
    let margin_y = 16.0_f64.min((h * 0.08).max(8.0));
    let max_w = (w - margin_x * 2.0).max(280.0);
    let max_h = (h - margin_y * 2.0).max(200.0);
    let min_w = 460.0_f64.min(max_w);
    let min_h = 340.0_f64.min(max_h);

    let card_w = (w * QUICK_PEEK_SCREEN_RATIO).clamp(min_w, max_w).round();
    let card_h = (h * QUICK_PEEK_SCREEN_RATIO).clamp(min_h, max_h).round();
    let card_x = ((w - card_w) * 0.5).max(0.0).round();
    let card_y = ((h - card_h) * 0.5).max(0.0).round();
    let header_h = QUICK_PEEK_HEADER_HEIGHT;

    let webview_x = card_x + 1.0;
    let webview_y = card_y + header_h;
    let webview_w = (card_w - 2.0).max(1.0);
    let webview_h = (card_h - header_h - 1.0).max(1.0);

    QuickPeekLayout {
        card_x,
        card_y,
        card_w,
        card_h,
        header_h,
        webview_x,
        webview_y,
        webview_w,
        webview_h,
    }
}

/// Validates and normalizes a URL for Quick Peek (HTTP/HTTPS only).
pub(in crate::runtime) fn normalize_quick_peek_url(raw: &str, https_only: bool) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return None;
    }
    let upgraded = upgrade_url_https_if_needed(trimmed, https_only);
    if upgraded.is_empty() || is_internal_url(&upgraded) {
        return None;
    }
    Some(upgraded)
}

pub(in crate::runtime) fn quick_peek_display_host(url: &str) -> String {
    let after_scheme = url
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(url);
    let host_port = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(after_scheme);
    let host = host_port
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(host_port);
    if host.is_empty() {
        url.to_string()
    } else {
        host.to_string()
    }
}

fn quick_peek_adblock_id(win_id: u64) -> u64 {
    QUICK_PEEK_ADBLOCK_ID_BASE.saturating_add(win_id % 1_000_000)
}

#[cfg(target_os = "windows")]
fn query_webview_nav_state(webview: &WebView) -> (bool, bool) {
    use windows::core::BOOL;
    let wv = webview.webview();
    unsafe {
        let mut back = BOOL(0);
        let mut fwd = BOOL(0);
        let can_back = wv.CanGoBack(&mut back).is_ok() && back.as_bool();
        let can_fwd = wv.CanGoForward(&mut fwd).is_ok() && fwd.as_bool();
        (can_back, can_fwd)
    }
}

#[cfg(not(target_os = "windows"))]
fn query_webview_nav_state(_webview: &WebView) -> (bool, bool) {
    (false, false)
}

#[cfg(target_os = "windows")]
fn webview_go_back(webview: &WebView) {
    unsafe {
        let _ = webview.webview().GoBack();
    }
}

#[cfg(not(target_os = "windows"))]
fn webview_go_back(webview: &WebView) {
    let _ = webview.evaluate_script("history.back();");
}

#[cfg(target_os = "windows")]
fn webview_go_forward(webview: &WebView) {
    unsafe {
        let _ = webview.webview().GoForward();
    }
}

#[cfg(not(target_os = "windows"))]
fn webview_go_forward(webview: &WebView) {
    let _ = webview.evaluate_script("history.forward();");
}

#[cfg(target_os = "windows")]
fn webview_reload(webview: &WebView) {
    unsafe {
        let _ = webview.webview().Reload();
    }
}

#[cfg(not(target_os = "windows"))]
fn webview_reload(webview: &WebView) {
    let _ = webview.evaluate_script("location.reload();");
}

impl WindowInstance {
    pub(in crate::runtime) fn is_quick_peek_open(&self) -> bool {
        self.quick_peek.is_some()
    }

    pub(in crate::runtime) fn quick_peek_layout(&self) -> (QuickPeekLayout, Rect) {
        let (w, h) = self.logical_window_size();
        let layout = compute_quick_peek_layout(w, h);
        let rect = layout.webview_rect();
        (layout, rect)
    }
}

impl BrowserRuntime {
    pub(in crate::runtime) fn open_quick_peek(
        &mut self,
        win_id: u64,
        raw_url: String,
        source_tab_id: Option<u64>,
    ) {
        let Some(url) =
            normalize_quick_peek_url(&raw_url, self.session.settings.https_only_mode)
        else {
            return;
        };

        // Never wake or spawn WebViews in an unfocused/minimized startup window before first focus.
        let Some((has_ever_focused, window_focused, window_minimized, is_private, scale)) =
            self.windows.get(&win_id).map(|inst| {
                (
                    inst.has_ever_focused,
                    inst.window_focused,
                    inst.window_minimized,
                    inst.is_private,
                    inst.window.scale_factor(),
                )
            })
        else {
            return;
        };
        if !has_ever_focused && (!window_focused || window_minimized) {
            return;
        }

        // Dismiss competing popovers/overlays cleanly first.
        self.hide_tab_hover_preview(win_id);
        self.close_app_menu(win_id, false);
        self.close_site_info(win_id, false);
        self.close_media_hub(win_id, false);
        self.close_find_bar(win_id, false);
        self.close_screenshot_tool(win_id, false);
        self.close_extension_popup(win_id);
        if let Some(inst) = self.windows.get_mut(&win_id) {
            inst.overlay_open = false;
        }

        // If a Quick Peek is already open in this window, navigate inside it cleanly
        // (preserving its modal frame & Back history) instead of recreating a WebView.
        let navigated_existing = if let Some(inst) = self.windows.get_mut(&win_id) {
            if let Some(qp) = &mut inst.quick_peek {
                let adblock_id = quick_peek_adblock_id(win_id);
                self.adblock.reset_tab_stats(adblock_id, Some(&url));
                qp.url = url.clone();
                qp.title = quick_peek_display_host(&url);
                qp.loading = true;
                qp.favicon_key = self
                    .favicons
                    .read()
                    .ok()
                    .and_then(|f| f.lookup_key_for_url(&url, is_private));
                let _ = qp.webview.load_url(&url);
                if !self.headless {
                    let _ = qp.webview.focus();
                }
                true
            } else {
                false
            }
        } else {
            false
        };
        if navigated_existing {
            self.push_quick_peek_state(win_id);
            return;
        }

        // Record the active external tab so the blurred backdrop can show its cached snapshot.
        let active_tab = self
            .session
            .window(win_id)
            .and_then(|w| w.active_tab())
            .map(|t| (t.id, !t.is_internal()));
        let backdrop_tab_id = active_tab.filter(|(_, ext)| *ext).map(|(id, _)| id);
        let effective_source = source_tab_id.or_else(|| active_tab.map(|(id, _)| id));

        // Capture a fresh preview if none is cached yet (non-blocking, updates smoothly when ready).
        if let Some(btid) = backdrop_tab_id {
            let has_cached = self
                .tab_previews
                .read()
                .map(|m| m.contains_key(&btid))
                .unwrap_or(false);
            if !has_cached {
                self.capture_tab_preview_if_needed(win_id, btid, false);
            }
        }

        let (seq, layout, wv_rect) = match self.windows.get_mut(&win_id) {
            Some(inst) => {
                inst.quick_peek_seq = inst.quick_peek_seq.wrapping_add(1).max(1);
                let (l, r) = inst.quick_peek_layout();
                (inst.quick_peek_seq, l, r)
            }
            None => return,
        };

        let proxy_ipc = self.proxy.clone();
        let proxy_title = self.proxy.clone();
        let proxy_nav = self.proxy.clone();
        let proxy_load = self.proxy.clone();
        let proxy_win = self.proxy.clone();

        #[cfg(target_os = "windows")]
        let shared_env = self.shared_webview2_env.clone();
        let adblock_init_script = build_adblock_document_init_script(
            self.adblock.is_enabled(),
            &self.adblock.whitelisted_domains_snapshot(),
        );

        let builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
            .with_incognito(is_private)
            .with_focused(!self.headless)
            .with_bounds(wv_rect)
            .with_initialization_script(CONTENT_INIT_SCRIPT)
            .with_initialization_script(&adblock_init_script)
            .with_ipc_handler(move |req| {
                let _ = proxy_ipc.send_event(UserEvent::QuickPeekContentMessage {
                    win_id,
                    seq,
                    body: req.into_body(),
                });
            })
            .with_document_title_changed_handler(move |title| {
                let _ = proxy_title.send_event(UserEvent::QuickPeekTitleChanged {
                    win_id,
                    seq,
                    title,
                });
            })
            .with_navigation_handler(move |nav_url| {
                let _ = proxy_nav.send_event(UserEvent::QuickPeekNavigation {
                    win_id,
                    seq,
                    url: nav_url,
                });
                true
            })
            .with_on_page_load_handler(move |evt, page_url| {
                let started = matches!(evt, PageLoadEvent::Started);
                let _ = proxy_load.send_event(UserEvent::QuickPeekPageLoad {
                    win_id,
                    seq,
                    started,
                    url: page_url,
                });
            })
            .with_new_window_req_handler(move |new_url, _features| {
                let (disposition, _user_modifier) = current_link_modifier_disposition();
                let _ = proxy_win.send_event(UserEvent::QuickPeekNewWindow {
                    win_id,
                    seq,
                    url: new_url,
                    disposition,
                });
                NewWindowResponse::Deny
            });

        #[cfg(target_os = "windows")]
        let builder = apply_shared_webview2_env(builder, shared_env.as_ref());

        let (owner_hwnd, res) = {
            let Some(inst) = self.windows.get(&win_id) else {
                return;
            };
            #[cfg(target_os = "windows")]
            let hwnd = inst.window.hwnd();
            #[cfg(not(target_os = "windows"))]
            let hwnd = 0isize;
            (hwnd, builder.build_as_child(&inst.window))
        };

        let wv = match res {
            Ok(wv) => wv,
            Err(err) => {
                eprintln!("[chromanion] failed to create Quick Peek webview: {err}");
                return;
            }
        };

        apply_tab_webview_settings(&wv, &self.session.settings, None, false);

        let dl_proxy = self.proxy.clone();
        let save_as_proxy = self.proxy.clone();
        let _ = attach_webview2_download_handler(
            &wv,
            owner_hwnd,
            Arc::clone(&self.download_dir_shared),
            Arc::clone(&self.download_ask_save_as_shared),
            self.headless,
            Arc::clone(&self.next_download_id),
            move |event| {
                let _ = dl_proxy.send_event(UserEvent::DownloadEvent { is_private, event });
            },
            move |token, selected_path| {
                let _ = save_as_proxy.send_event(UserEvent::DownloadSaveAsResolved {
                    token,
                    selected_path,
                });
            },
        );

        let fav_proxy = self.proxy.clone();
        let _ = attach_webview2_favicon_handler(&wv, move |favicon_uri, png_bytes| {
            let _ = fav_proxy.send_event(UserEvent::QuickPeekFaviconChanged {
                win_id,
                seq,
                favicon_uri,
                png_bytes,
            });
        });

        let accel_proxy = self.proxy.clone();
        let _ = attach_webview2_accelerator_handler(
            &wv,
            Arc::clone(&self.browser_shortcuts),
            Arc::clone(&self.ext_shortcuts),
            Arc::clone(&self.shortcut_capture_active),
            move |event| {
                let _ = accel_proxy.send_event(UserEvent::WindowAccelerator { win_id, event });
            },
        );

        let perm_store = self.permissions_store_for_window(win_id);
        attach_webview2_permission_handler(&wv, perm_store, self.headless);

        let adblock_id = quick_peek_adblock_id(win_id);
        self.adblock.set_tab_url(adblock_id, &url);
        let _ = attach_webview2_adblock_handler(
            &wv,
            adblock_id,
            Arc::clone(&self.adblock),
            |_tid| {},
        );

        let _ = wv.load_url(&url);

        let initial_fav = self
            .favicons
            .read()
            .ok()
            .and_then(|f| f.lookup_key_for_url(&url, is_private));
        let initial_title = quick_peek_display_host(&url);

        if let Some(inst) = self.windows.get_mut(&win_id) {
            inst.quick_peek = Some(QuickPeekInstance {
                seq,
                webview: wv,
                url: url.clone(),
                title: initial_title,
                loading: true,
                can_go_back: false,
                can_go_forward: false,
                favicon_key: initial_fav,
                source_tab_id: effective_source,
                backdrop_tab_id,
            });
        }

        // Hide underlying content WebViews so the shell backdrop covers the full window
        // cleanly without accidental clicks leaking to the underlying page.
        self.sync_active_webview(win_id);

        if let Some(inst) = self.windows.get(&win_id) {
            if let Some(qp) = &inst.quick_peek {
                #[cfg(target_os = "windows")]
                bring_webview_to_top_bottom_rounded(
                    &qp.webview,
                    layout.webview_w,
                    layout.webview_h,
                    scale,
                    11.0,
                );
                let _ = qp.webview.set_visible(true);
                if !self.headless {
                    let _ = qp.webview.focus();
                }
            }
        }

        self.push_quick_peek_state(win_id);
        self.push_ui_state(win_id);
    }

    /// Immediately destroys the Quick Peek WebView (0 tab created) and restores the active tab.
    /// Returns `true` if a Quick Peek overlay was open and closed.
    pub(in crate::runtime) fn close_quick_peek(&mut self, win_id: u64, restore_focus: bool) -> bool {
        let removed = self
            .windows
            .get_mut(&win_id)
            .and_then(|inst| inst.quick_peek.take());
        let Some(qp) = removed else {
            return false;
        };

        let _ = qp.webview.set_visible(false);
        drop(qp.webview);
        self.adblock.remove_tab_stats(quick_peek_adblock_id(win_id));

        self.sync_active_webview(win_id);
        self.push_quick_peek_state(win_id);
        self.push_ui_state(win_id);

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
        true
    }

    pub(in crate::runtime) fn reposition_quick_peek(&self, win_id: u64) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let Some(qp) = &inst.quick_peek else {
            return;
        };
        if inst.window_minimized {
            let _ = qp.webview.set_visible(false);
            return;
        }
        let (layout, rect) = inst.quick_peek_layout();
        let _ = qp.webview.set_bounds(rect);
        #[cfg(target_os = "windows")]
        bring_webview_to_top_bottom_rounded(
            &qp.webview,
            layout.webview_w,
            layout.webview_h,
            inst.window.scale_factor(),
            11.0,
        );
        let _ = qp.webview.set_visible(true);
        self.push_quick_peek_state(win_id);
    }

    pub(in crate::runtime) fn push_quick_peek_state(&self, win_id: u64) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let payload = if let Some(qp) = &inst.quick_peek {
            let (layout, _) = inst.quick_peek_layout();
            let (cx, cy, cw, ch) = inst.page_viewport_geometry(&self.session.settings);
            let backdrop_preview_url = qp.backdrop_tab_id.and_then(|tid| {
                self.tab_previews
                    .read()
                    .ok()
                    .and_then(|m| m.get(&tid).map(|(ver, _, _)| format!("/tab-shot/{tid}?v={ver}")))
            });
            let is_secure = qp.url.to_ascii_lowercase().starts_with("https://");
            json!({
                "open": true,
                "url": qp.url,
                "host": quick_peek_display_host(&qp.url),
                "title": qp.title,
                "loading": qp.loading,
                "is_secure": is_secure,
                "can_go_back": qp.can_go_back,
                "can_go_forward": qp.can_go_forward,
                "favicon_key": qp.favicon_key,
                "backdrop_preview_url": backdrop_preview_url,
                "viewport": { "x": cx, "y": cy, "w": cw, "h": ch },
                "layout": {
                    "card_x": layout.card_x,
                    "card_y": layout.card_y,
                    "card_w": layout.card_w,
                    "card_h": layout.card_h,
                    "header_h": layout.header_h,
                },
            })
        } else {
            json!({ "open": false })
        };

        if let Ok(serialized) = serde_json::to_string(&payload) {
            let script = format!(
                "window.__chromanionRenderQuickPeek && window.__chromanionRenderQuickPeek({serialized});"
            );
            let _ = inst.shell_webview.evaluate_script(&script);
        }
    }

    pub(in crate::runtime) fn quick_peek_go_back(&mut self, win_id: u64) {
        if let Some(qp) = self
            .windows
            .get(&win_id)
            .and_then(|inst| inst.quick_peek.as_ref())
        {
            webview_go_back(&qp.webview);
        }
    }

    pub(in crate::runtime) fn quick_peek_go_forward(&mut self, win_id: u64) {
        if let Some(qp) = self
            .windows
            .get(&win_id)
            .and_then(|inst| inst.quick_peek.as_ref())
        {
            webview_go_forward(&qp.webview);
        }
    }

    pub(in crate::runtime) fn quick_peek_reload(&mut self, win_id: u64) {
        if let Some(qp) = self
            .windows
            .get(&win_id)
            .and_then(|inst| inst.quick_peek.as_ref())
        {
            webview_reload(&qp.webview);
        }
    }

    /// Promotes the currently peeked page into a real tab (foreground by default, or Deferred background).
    pub(in crate::runtime) fn promote_quick_peek_to_tab(&mut self, win_id: u64, background: bool) {
        let Some((url, source_tab_id)) = self
            .windows
            .get(&win_id)
            .and_then(|inst| inst.quick_peek.as_ref())
            .map(|qp| (qp.url.clone(), qp.source_tab_id))
        else {
            return;
        };

        self.close_quick_peek(win_id, false);

        let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id) else {
            return;
        };
        let final_url = upgrade_url_https_if_needed(&url, self.session.settings.https_only_mode);
        let anchor_tab = source_tab_id
            .filter(|&tid| {
                self.session
                    .window(win_id)
                    .and_then(|w| w.find_tab(tid))
                    .map(|(w_id, _)| w_id == ws_id)
                    .unwrap_or(false)
            })
            .or_else(|| self.session.window(win_id).and_then(|w| w.active_tab_id()));

        let (new_id, mutation) = if let Some(after_id) = anchor_tab {
            self.session
                .open_tab_after(win_id, ws_id, after_id, final_url, background)
        } else {
            self.session.open_tab(win_id, ws_id, final_url, background)
        };
        self.apply_mutation(win_id, mutation);
        if let Some((wid, w, t)) = self.session.find_tab(new_id) {
            let tj = self.tab_to_chrome_json(wid, w, t);
            self.bridge
                .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
        }
    }

    /// Promotes the currently peeked page into Split View alongside the active tab.
    pub(in crate::runtime) fn promote_quick_peek_to_split(&mut self, win_id: u64) {
        let Some((url, source_tab_id)) = self
            .windows
            .get(&win_id)
            .and_then(|inst| inst.quick_peek.as_ref())
            .map(|qp| (qp.url.clone(), qp.source_tab_id))
        else {
            return;
        };

        self.close_quick_peek(win_id, false);

        let anchor_tab = source_tab_id
            .filter(|&tid| {
                self.session
                    .window(win_id)
                    .and_then(|w| w.find_tab(tid))
                    .is_some()
            })
            .or_else(|| self.session.window(win_id).and_then(|w| w.active_tab_id()));
        let Some(base_tab_id) = anchor_tab else {
            return;
        };

        let final_url = upgrade_url_https_if_needed(&url, self.session.settings.https_only_mode);
        let (new_tab_id, mutation) =
            self.session
                .split_tab_with_new_tab(win_id, base_tab_id, Some(final_url));
        self.apply_mutation(win_id, mutation);
        if let Some(tid) = new_tab_id {
            if let Some((wid, w, t)) = self.session.find_tab(tid) {
                let tj = self.tab_to_chrome_json(wid, w, t);
                self.bridge
                    .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
            }
        }
    }

    pub(in crate::runtime) fn handle_quick_peek_title_changed(
        &mut self,
        win_id: u64,
        seq: u64,
        title: String,
    ) {
        let updated = if let Some(qp) = self
            .windows
            .get_mut(&win_id)
            .and_then(|inst| inst.quick_peek.as_mut())
            .filter(|qp| qp.seq == seq)
        {
            let trimmed = title.trim();
            if !trimmed.is_empty() && qp.title != trimmed {
                qp.title = trimmed.to_string();
                true
            } else {
                false
            }
        } else {
            false
        };
        if updated {
            self.push_quick_peek_state(win_id);
        }
    }

    pub(in crate::runtime) fn handle_quick_peek_navigation(
        &mut self,
        win_id: u64,
        seq: u64,
        url: String,
    ) {
        if url.starts_with("about:") || url.is_empty() {
            return;
        }
        let is_private = self.session.is_window_private(win_id);
        let upgraded = upgrade_url_https_if_needed(&url, self.session.settings.https_only_mode);
        let updated = if let Some(qp) = self
            .windows
            .get_mut(&win_id)
            .and_then(|inst| inst.quick_peek.as_mut())
            .filter(|qp| qp.seq == seq)
        {
            if upgraded != url {
                let _ = qp.webview.load_url(&upgraded);
            }
            self.adblock
                .reset_tab_stats(quick_peek_adblock_id(win_id), Some(&upgraded));
            qp.url = upgraded.clone();
            qp.loading = true;
            let (back, fwd) = query_webview_nav_state(&qp.webview);
            qp.can_go_back = back;
            qp.can_go_forward = fwd;
            qp.favicon_key = self
                .favicons
                .read()
                .ok()
                .and_then(|f| f.lookup_key_for_url(&upgraded, is_private));
            true
        } else {
            false
        };
        if updated {
            self.push_quick_peek_state(win_id);
        }
    }

    pub(in crate::runtime) fn handle_quick_peek_page_load(
        &mut self,
        win_id: u64,
        seq: u64,
        started: bool,
        url: String,
    ) {
        let mut request_fav = false;
        let updated = if let Some(qp) = self
            .windows
            .get_mut(&win_id)
            .and_then(|inst| inst.quick_peek.as_mut())
            .filter(|qp| qp.seq == seq)
        {
            if !url.starts_with("about:") && !url.is_empty() {
                qp.url = url.clone();
                let css = self.adblock.cosmetic_css_for_url(&url);
                apply_cosmetic_css_to_webview(&qp.webview, css.as_deref());
            }
            qp.loading = started;
            let (back, fwd) = query_webview_nav_state(&qp.webview);
            qp.can_go_back = back;
            qp.can_go_forward = fwd;
            if !started && qp.favicon_key.is_none() {
                request_fav = true;
            }
            true
        } else {
            false
        };

        if request_fav {
            if let Some(qp) = self
                .windows
                .get(&win_id)
                .and_then(|inst| inst.quick_peek.as_ref())
                .filter(|qp| qp.seq == seq)
            {
                let fav_proxy = self.proxy.clone();
                let _ = request_webview2_favicon(&qp.webview, move |favicon_uri, png_bytes| {
                    if !png_bytes.is_empty() {
                        let _ = fav_proxy.send_event(UserEvent::QuickPeekFaviconChanged {
                            win_id,
                            seq,
                            favicon_uri,
                            png_bytes,
                        });
                    }
                });
            }
        }

        if updated {
            self.push_quick_peek_state(win_id);
        }
    }

    pub(in crate::runtime) fn handle_quick_peek_favicon_changed(
        &mut self,
        win_id: u64,
        seq: u64,
        favicon_uri: String,
        png_bytes: Vec<u8>,
    ) {
        if png_bytes.is_empty() {
            return;
        }
        let is_private = self.session.is_window_private(win_id);
        let Some(page_url) = self
            .windows
            .get(&win_id)
            .and_then(|inst| inst.quick_peek.as_ref())
            .filter(|qp| qp.seq == seq)
            .map(|qp| qp.url.clone())
        else {
            return;
        };
        let stored_key = self
            .favicons
            .write()
            .ok()
            .and_then(|mut store| store.store(&page_url, &favicon_uri, png_bytes, is_private));
        if let Some(key) = stored_key {
            if let Some(qp) = self
                .windows
                .get_mut(&win_id)
                .and_then(|inst| inst.quick_peek.as_mut())
                .filter(|qp| qp.seq == seq)
            {
                qp.favicon_key = Some(key);
            }
            self.push_quick_peek_state(win_id);
        }
    }

    pub(in crate::runtime) fn handle_quick_peek_new_window(
        &mut self,
        win_id: u64,
        seq: u64,
        url: String,
        disposition: LinkDisposition,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) {
        let Some(valid_url) =
            normalize_quick_peek_url(&url, self.session.settings.https_only_mode)
        else {
            return;
        };
        let Some(source_tab_id) = self
            .windows
            .get(&win_id)
            .and_then(|inst| inst.quick_peek.as_ref())
            .filter(|qp| qp.seq == seq)
            .map(|qp| qp.source_tab_id)
        else {
            return;
        };

        match disposition {
            // Plain target="_blank" link inside Quick Peek stays inside Quick Peek!
            LinkDisposition::Default => {
                if let Some(qp) = self
                    .windows
                    .get_mut(&win_id)
                    .and_then(|inst| inst.quick_peek.as_mut())
                    .filter(|qp| qp.seq == seq)
                {
                    qp.url = valid_url.clone();
                    qp.loading = true;
                    let _ = qp.webview.load_url(&valid_url);
                }
                self.push_quick_peek_state(win_id);
            }
            LinkDisposition::BackgroundTab => {
                if let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id) {
                    let src = source_tab_id
                        .or_else(|| self.session.window(win_id).and_then(|w| w.active_tab_id()));
                    let (new_id, mutation) = if let Some(after_id) = src {
                        self.session
                            .open_tab_after(win_id, ws_id, after_id, valid_url, true)
                    } else {
                        self.session.open_tab(win_id, ws_id, valid_url, true)
                    };
                    self.apply_mutation(win_id, mutation);
                    if let Some((wid, w, t)) = self.session.find_tab(new_id) {
                        let tj = self.tab_to_chrome_json(wid, w, t);
                        self.bridge
                            .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                    }
                }
            }
            LinkDisposition::ForegroundTab => {
                self.close_quick_peek(win_id, false);
                if let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id) {
                    let src = source_tab_id
                        .or_else(|| self.session.window(win_id).and_then(|w| w.active_tab_id()));
                    let (new_id, mutation) = if let Some(after_id) = src {
                        self.session
                            .open_tab_after(win_id, ws_id, after_id, valid_url, false)
                    } else {
                        self.session.open_tab(win_id, ws_id, valid_url, false)
                    };
                    self.apply_mutation(win_id, mutation);
                    if let Some((wid, w, t)) = self.session.find_tab(new_id) {
                        let tj = self.tab_to_chrome_json(wid, w, t);
                        self.bridge
                            .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                    }
                }
            }
            LinkDisposition::NewWindow => {
                self.close_quick_peek(win_id, false);
                let is_private = self.session.is_window_private(win_id);
                let _ = self.handle_ui_command(
                    win_id,
                    FromUi::NewWindow {
                        private: is_private,
                        url: Some(valid_url),
                    },
                    elwt,
                );
            }
        }
    }

    pub(in crate::runtime) fn handle_quick_peek_content_message(
        &mut self,
        win_id: u64,
        seq: u64,
        body: &str,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) -> bool {
        let is_current = self
            .windows
            .get(&win_id)
            .and_then(|inst| inst.quick_peek.as_ref())
            .map(|qp| qp.seq == seq)
            .unwrap_or(false);
        if !is_current {
            return false;
        }
        let Ok(msg) = serde_json::from_str::<FromContent>(body) else {
            return false;
        };
        match msg {
            FromContent::QuickPeekLink { url } => {
                self.open_quick_peek(win_id, url, None);
                false
            }
            FromContent::OpenBackgroundLink { url } => {
                self.handle_quick_peek_new_window(
                    win_id,
                    seq,
                    url,
                    LinkDisposition::BackgroundTab,
                    elwt,
                );
                false
            }
            FromContent::OpenLink { url, disposition } => {
                let disp = match disposition.as_str() {
                    "background_tab" => LinkDisposition::BackgroundTab,
                    "foreground_tab" => LinkDisposition::ForegroundTab,
                    "new_window" => LinkDisposition::NewWindow,
                    _ => LinkDisposition::Default,
                };
                self.handle_quick_peek_new_window(win_id, seq, url, disp, elwt);
                false
            }
            FromContent::Shortcut { action } => match action.as_str() {
                "escape" => {
                    self.close_quick_peek(win_id, true);
                    false
                }
                "back" => {
                    self.quick_peek_go_back(win_id);
                    false
                }
                "forward" => {
                    self.quick_peek_go_forward(win_id);
                    false
                }
                "reload" | "hard_reload" => {
                    self.quick_peek_reload(win_id);
                    false
                }
                other => self.handle_shortcut_action(win_id, other, elwt),
            },
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_peek_layout_is_centered_80_percent() {
        let l = compute_quick_peek_layout(1280.0, 820.0);
        assert_eq!(l.card_w, 1024.0);
        assert_eq!(l.card_h, 656.0);
        assert_eq!(l.card_x, 128.0);
        assert_eq!(l.card_y, 82.0);
        assert_eq!(l.header_h, QUICK_PEEK_HEADER_HEIGHT);
        assert_eq!(l.webview_x, 129.0);
        assert_eq!(l.webview_y, 82.0 + QUICK_PEEK_HEADER_HEIGHT);
        assert_eq!(l.webview_w, 1022.0);
        assert_eq!(l.webview_h, 656.0 - QUICK_PEEK_HEADER_HEIGHT - 1.0);

        let fhd = compute_quick_peek_layout(1920.0, 1080.0);
        assert_eq!(fhd.card_w, 1536.0);
        assert_eq!(fhd.card_h, 864.0);
        assert_eq!(fhd.card_x, 192.0);
        assert_eq!(fhd.card_y, 108.0);
    }

    #[test]
    fn quick_peek_layout_clamps_safely_on_compact_windows() {
        let small = compute_quick_peek_layout(500.0, 360.0);
        assert!(small.card_x >= 0.0 && small.card_y >= 0.0);
        assert!(small.card_x + small.card_w <= 500.0);
        assert!(small.card_y + small.card_h <= 360.0);
        assert!(small.webview_w > 0.0 && small.webview_h > 0.0);
    }

    #[test]
    fn quick_peek_url_validation_rejects_non_web_schemes() {
        assert_eq!(
            normalize_quick_peek_url("https://fr.wikipedia.org/wiki/Rust", false),
            Some("https://fr.wikipedia.org/wiki/Rust".to_string())
        );
        assert_eq!(
            normalize_quick_peek_url("  http://example.com/test  ", false),
            Some("http://example.com/test".to_string())
        );
        assert_eq!(
            normalize_quick_peek_url("http://example.com/test", true),
            Some("https://example.com/test".to_string())
        );
        assert_eq!(normalize_quick_peek_url("javascript:alert(1)", false), None);
        assert_eq!(normalize_quick_peek_url("data:text/html,hi", false), None);
        assert_eq!(normalize_quick_peek_url("chromanion://settings", false), None);
        assert_eq!(normalize_quick_peek_url("mailto:a@b.com", false), None);
        assert_eq!(normalize_quick_peek_url("", false), None);
    }

    #[test]
    fn quick_peek_display_host_extracts_clean_domain() {
        assert_eq!(
            quick_peek_display_host("https://github.com/rust-lang/rust/issues/1"),
            "github.com"
        );
        assert_eq!(
            quick_peek_display_host("http://127.0.0.1:8080/article?q=1"),
            "127.0.0.1:8080"
        );
    }
}
