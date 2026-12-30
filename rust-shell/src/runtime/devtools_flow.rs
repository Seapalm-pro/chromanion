//! Integrated Chromium DevTools inspector (docking, CDP target binding, element picker, device emulation).

use super::*;

impl BrowserRuntime {
    pub(in crate::runtime) fn open_or_update_devtools(
        &mut self,
        win_id: u64,
        explicit_tab_id: Option<u64>,
        intent: DevToolsOpenIntent,
    ) {
        if !self.session.settings.enable_devtools {
            return;
        }
        let target_tab_id = explicit_tab_id
            .or_else(|| self.session.window(win_id).and_then(|w| w.active_tab_id()));
        let Some(tab_id) = target_tab_id else {
            return;
        };

        let is_internal = self
            .session
            .window(win_id)
            .and_then(|w| w.find_tab(tab_id))
            .map(|(_, t)| t.is_internal())
            .unwrap_or(true);
        if is_internal {
            if matches!(intent, DevToolsOpenIntent::Toggle)
                && self
                    .windows
                    .get(&win_id)
                    .map(|w| w.devtools.is_some())
                    .unwrap_or(false)
            {
                self.close_devtools(win_id);
            }
            return;
        }

        // Toggle closes DevTools when it is already open and visible on this tab
        if matches!(intent, DevToolsOpenIntent::Toggle) {
            let already_open_same_tab = self
                .windows
                .get(&win_id)
                .and_then(|w| w.devtools.as_ref())
                .map(|dt| dt.visible && dt.attached_tab_id == tab_id)
                .unwrap_or(false);
            if already_open_same_tab {
                self.close_devtools(win_id);
                return;
            }
        }

        self.close_app_menu(win_id, false);
        self.close_site_info(win_id, false);
        self.close_find_bar(win_id, false);
        self.close_screenshot_tool(win_id, false);
        self.close_extension_popup(win_id);

        // Compute CSS coordinates if inspecting a right-clicked point
        let inspect_css = match intent {
            DevToolsOpenIntent::InspectPoint { phys_x, phys_y } => {
                let scale = self
                    .windows
                    .get(&win_id)
                    .map(|w| w.window.scale_factor())
                    .unwrap_or(1.0);
                let zoom = self
                    .session
                    .window(win_id)
                    .and_then(|w| w.find_tab(tab_id))
                    .map(|(_, t)| self.session.effective_tab_zoom(t))
                    .unwrap_or(self.session.settings.default_zoom_percent);
                Some(physical_point_to_css(phys_x, phys_y, scale, zoom))
            }
            _ => None,
        };

        // Fast path: DevTools is already open and attached to this exact live tab!
        let reused_existing = if let Some(inst) = self.windows.get_mut(&win_id) {
            if let Some(dt) = &mut inst.devtools {
                if dt.attached_tab_id == tab_id && !dt.target_id.is_empty() {
                    dt.visible = true;
                    match intent {
                        DevToolsOpenIntent::Panel(panel) => {
                            dt.panel = panel;
                            let _ = dt.webview.evaluate_script(&format!(
                                "window.__chromanionDevToolsSelectPanel && window.__chromanionDevToolsSelectPanel('{}');",
                                panel.as_str()
                            ));
                        }
                        DevToolsOpenIntent::ElementPicker => {
                            dt.panel = DevToolsPanel::Elements;
                            let _ = dt.webview.evaluate_script(
                                "window.__chromanionDevToolsStartPicker && window.__chromanionDevToolsStartPicker();",
                            );
                        }
                        DevToolsOpenIntent::InspectPoint { .. } => {
                            dt.panel = DevToolsPanel::Elements;
                            if let Some((cx, cy)) = inspect_css {
                                let _ = dt.webview.evaluate_script(&format!(
                                    "window.__chromanionDevToolsInspectPoint && window.__chromanionDevToolsInspectPoint({cx}, {cy});"
                                ));
                            }
                        }
                        DevToolsOpenIntent::Toggle => {}
                    }
                    if !inst.overlay_open {
                        let _ = dt.webview.set_visible(true);
                        if !self.headless {
                            let _ = dt.webview.focus();
                        }
                    }
                    true
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            return;
        };

        if reused_existing {
            self.resize_window(win_id);
            self.push_ui_state(win_id);
            return;
        }

        // Resolve the tab's exact CDP targetId via ICoreWebView2::CallDevToolsProtocolMethod
        let Some(port) = cdp_port() else {
            if let Some(wv) = self
                .windows
                .get(&win_id)
                .and_then(|inst| inst.tab_webviews.get(&tab_id))
            {
                open_webview_devtools(wv);
            }
            return;
        };
        let _ = port;

        let panel = match intent {
            DevToolsOpenIntent::Panel(p) => p,
            DevToolsOpenIntent::ElementPicker | DevToolsOpenIntent::InspectPoint { .. } => {
                DevToolsPanel::Elements
            }
            DevToolsOpenIntent::Toggle => self
                .windows
                .get(&win_id)
                .and_then(|w| w.devtools.as_ref())
                .map(|d| d.panel)
                .unwrap_or(DevToolsPanel::Elements),
        };
        let start_picker = matches!(intent, DevToolsOpenIntent::ElementPicker);

        let req_seq = match self.windows.get_mut(&win_id) {
            Some(inst) => {
                inst.devtools_req_seq = inst.devtools_req_seq.wrapping_add(1);
                inst.devtools_req_seq
            }
            None => return,
        };

        if !self
            .windows
            .get(&win_id)
            .map(|inst| inst.tab_webviews.contains_key(&tab_id))
            .unwrap_or(false)
        {
            self.sync_active_webview(win_id);
        }

        let Some(tab_wv) = self
            .windows
            .get(&win_id)
            .and_then(|inst| inst.tab_webviews.get(&tab_id))
        else {
            return;
        };

        let proxy = self.proxy.clone();
        if let Err(err) = query_tab_cdp_target_id(tab_wv, move |target_id| {
            let _ = proxy.send_event(UserEvent::DevToolsTargetResolved {
                win_id,
                tab_id,
                req_seq,
                target_id,
                panel,
                inspect_css,
                start_picker,
            });
        }) {
            eprintln!("[chromanion] failed to query CDP targetId for tab {tab_id}: {err}");
            open_webview_devtools(tab_wv);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::runtime) fn finish_devtools_target_resolved(
        &mut self,
        win_id: u64,
        tab_id: u64,
        req_seq: u64,
        target_id_opt: Option<String>,
        panel: DevToolsPanel,
        inspect_css: Option<(i32, i32)>,
        start_picker: bool,
    ) {
        if !self.session.settings.enable_devtools {
            return;
        }
        let still_current = self
            .windows
            .get(&win_id)
            .map(|inst| inst.devtools_req_seq == req_seq && inst.tab_webviews.contains_key(&tab_id))
            .unwrap_or(false);
        if !still_current {
            return;
        }

        let (Some(port), Some(target_id)) = (cdp_port(), target_id_opt) else {
            if let Some(wv) = self
                .windows
                .get(&win_id)
                .and_then(|inst| inst.tab_webviews.get(&tab_id))
            {
                open_webview_devtools(wv);
            }
            return;
        };

        let dock_side = self.session.settings.devtools_dock_side;
        let dt_url = build_devtools_frontend_url(port, &target_id, panel);

        // Reuse existing docked DevTools WebView when switching tabs
        let updated_existing = if let Some(inst) = self.windows.get_mut(&win_id) {
            if let Some(dt) = &mut inst.devtools {
                dt.attached_tab_id = tab_id;
                dt.panel = panel;
                dt.visible = true;
                dt.pending_inspect_css = inspect_css;
                dt.pending_start_picker = start_picker;
                if dt.target_id != target_id {
                    dt.target_id = target_id.clone();
                    dt.device_mode = false;
                    let _ = dt.webview.load_url(&dt_url);
                } else {
                    if let Some((cx, cy)) = dt.pending_inspect_css.take() {
                        let _ = dt.webview.evaluate_script(&format!(
                            "window.__chromanionDevToolsInspectPoint && window.__chromanionDevToolsInspectPoint({cx}, {cy});"
                        ));
                    }
                    if std::mem::take(&mut dt.pending_start_picker) {
                        let _ = dt.webview.evaluate_script(
                            "window.__chromanionDevToolsStartPicker && window.__chromanionDevToolsStartPicker();",
                        );
                    }
                }
                if !inst.overlay_open {
                    let _ = dt.webview.set_visible(true);
                }
                true
            } else {
                false
            }
        } else {
            return;
        };

        if updated_existing {
            self.resize_window(win_id);
            self.push_ui_state(win_id);
            return;
        }

        // Compute initial docked DevTools rect before spawning
        let (dt_rect, is_dark, overlay_open) = match self.windows.get(&win_id) {
            Some(inst) => {
                let (x, y, cw, ch) = inst.content_area_geometry(&self.session.settings);
                let sp_w = inst.effective_side_panel_width(&self.session.settings);
                let rem_w = (cw - sp_w).max(1.0);
                let rect = match dock_side {
                    DevToolsDockSide::Right => {
                        let max_w = (rem_w - 240.0)
                            .max(DEVTOOLS_MIN_WIDTH)
                            .min(DEVTOOLS_MAX_WIDTH);
                        let dt_w = self
                            .session
                            .settings
                            .devtools_width
                            .clamp(DEVTOOLS_MIN_WIDTH, max_w)
                            .min(rem_w)
                            .round();
                        Rect {
                            position: WryLogicalPosition::new(
                                (x + rem_w - dt_w).max(x),
                                y + DEVTOOLS_HEADER_HEIGHT,
                            )
                            .into(),
                            size: WryLogicalSize::new(dt_w, (ch - DEVTOOLS_HEADER_HEIGHT).max(1.0))
                                .into(),
                        }
                    }
                    DevToolsDockSide::Left => {
                        let max_w = (rem_w - 240.0)
                            .max(DEVTOOLS_MIN_WIDTH)
                            .min(DEVTOOLS_MAX_WIDTH);
                        let dt_w = self
                            .session
                            .settings
                            .devtools_width
                            .clamp(DEVTOOLS_MIN_WIDTH, max_w)
                            .min(rem_w)
                            .round();
                        Rect {
                            position: WryLogicalPosition::new(x, y + DEVTOOLS_HEADER_HEIGHT).into(),
                            size: WryLogicalSize::new(dt_w, (ch - DEVTOOLS_HEADER_HEIGHT).max(1.0))
                                .into(),
                        }
                    }
                    DevToolsDockSide::Bottom => {
                        let max_h = (ch - 140.0)
                            .max(DEVTOOLS_MIN_HEIGHT)
                            .min(DEVTOOLS_MAX_HEIGHT);
                        let dt_h = self
                            .session
                            .settings
                            .devtools_height
                            .clamp(DEVTOOLS_MIN_HEIGHT, max_h)
                            .min(ch)
                            .round();
                        Rect {
                            position: WryLogicalPosition::new(
                                x,
                                (y + ch - dt_h).max(y) + DEVTOOLS_HEADER_HEIGHT,
                            )
                            .into(),
                            size: WryLogicalSize::new(
                                rem_w,
                                (dt_h - DEVTOOLS_HEADER_HEIGHT).max(1.0),
                            )
                            .into(),
                        }
                    }
                };
                let dark = matches!(self.effective_tao_theme(inst.is_private), TaoTheme::Dark);
                (rect, dark, inst.overlay_open)
            }
            None => return,
        };

        let bg_rgba = if is_dark {
            (40, 40, 40, 255)
        } else {
            (255, 255, 255, 255)
        };
        let dt_proxy = self.proxy.clone();
        let dt_win_proxy = self.proxy.clone();
        #[cfg(target_os = "windows")]
        let shared_env = self.shared_webview2_env.clone();
        let init_script = build_devtools_init_script(is_dark);
        let builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
            .with_incognito(false)
            .with_background_color(bg_rgba)
            .with_focused(!self.headless)
            .with_url(&dt_url)
            .with_bounds(dt_rect)
            .with_initialization_script(&init_script)
            .with_new_window_req_handler(move |new_url, _features| {
                // Ignore DevTools' internal helper popups (e.g. device_mode_emulation_frame.html)
                let lower = new_url.to_ascii_lowercase();
                if !lower.contains("/devtools/")
                    && !lower.starts_with("devtools://")
                    && !lower.starts_with("about:")
                    && (lower.starts_with("http://") || lower.starts_with("https://"))
                {
                    let _ = dt_win_proxy.send_event(UserEvent::DevToolsOpenUrl {
                        win_id,
                        url: new_url,
                    });
                }
                NewWindowResponse::Deny
            })
            .with_ipc_handler(move |req| {
                let _ = dt_proxy.send_event(UserEvent::DevToolsMessage {
                    win_id,
                    body: req.into_body(),
                });
            });

        #[cfg(target_os = "windows")]
        let builder = apply_shared_webview2_env(builder, shared_env.as_ref());

        let build_res = {
            let Some(inst) = self.windows.get(&win_id) else {
                return;
            };
            builder.build_as_child(&inst.window)
        };

        match build_res {
            Ok(wv) => {
                apply_reputation_checking_setting(&wv, self.session.settings.smartscreen_enabled);
                let accel_proxy = self.proxy.clone();
                if let Err(err) = attach_devtools_accelerator_handler(
                    &wv,
                    Arc::clone(&self.browser_shortcuts),
                    move |action| {
                        let _ = accel_proxy
                            .send_event(UserEvent::DevToolsAccelerator { win_id, action });
                    },
                ) {
                    eprintln!("[chromanion] failed to attach DevTools accelerator handler: {err}");
                }
                let _ = wv.set_visible(!overlay_open);
                if let Some(inst_mut) = self.windows.get_mut(&win_id) {
                    inst_mut.devtools = Some(DevToolsInstance {
                        webview: wv,
                        attached_tab_id: tab_id,
                        target_id,
                        panel,
                        visible: true,
                        device_mode: false,
                        device_preset: "iphone".to_string(),
                        device_landscape: false,
                        pending_inspect_css: inspect_css,
                        pending_start_picker: start_picker,
                    });
                }
                self.resize_window(win_id);
                self.push_ui_state(win_id);
            }
            Err(err) => {
                eprintln!("[chromanion] failed to build docked DevTools webview: {err}");
                if let Some(wv) = self
                    .windows
                    .get(&win_id)
                    .and_then(|inst| inst.tab_webviews.get(&tab_id))
                {
                    open_webview_devtools(wv);
                }
            }
        }
    }

    pub(in crate::runtime) fn handle_devtools_message(&mut self, win_id: u64, body: &str) {
        let Ok(val) = serde_json::from_str::<Value>(body) else {
            return;
        };
        let cmd = val.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
        match cmd {
            "devtools_frontend_ready" => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if let Some(dt) = &mut inst.devtools {
                        if let Some((cx, cy)) = dt.pending_inspect_css.take() {
                            let _ = dt.webview.evaluate_script(&format!(
                                "window.__chromanionDevToolsInspectPoint && window.__chromanionDevToolsInspectPoint({cx}, {cy});"
                            ));
                        }
                        if std::mem::take(&mut dt.pending_start_picker) {
                            let _ = dt.webview.evaluate_script(
                                "window.__chromanionDevToolsStartPicker && window.__chromanionDevToolsStartPicker();",
                            );
                        }
                    }
                }
            }
            "close_devtools" => self.close_devtools(win_id),
            "undock_devtools" => self.undock_devtools(win_id),
            "set_devtools_dock" => {
                let side = match val.get("side").and_then(|v| v.as_str()) {
                    Some("bottom") => DevToolsDockSide::Bottom,
                    Some("left") => DevToolsDockSide::Left,
                    _ => DevToolsDockSide::Right,
                };
                self.set_devtools_dock(win_id, side);
            }
            "devtools_open_url" => {
                if let Some(url) = val.get("url").and_then(|v| v.as_str()) {
                    let trimmed = url.trim();
                    if !trimmed.is_empty() {
                        self.open_url_from_devtools(win_id, trimmed.to_string());
                    }
                }
            }
            "devtools_copy_text" => {
                if let Some(text) = val.get("text").and_then(|v| v.as_str()) {
                    copy_text_to_clipboard(text);
                }
            }
            "devtools_panel_changed" => {
                if let Some(raw_panel) = val.get("panel").and_then(|v| v.as_str()) {
                    let panel = DevToolsPanel::from_str_opt(Some(raw_panel));
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        if let Some(dt) = &mut inst.devtools {
                            dt.panel = panel;
                        }
                    }
                }
            }
            "devtools_device_state" => {
                let active = val.get("active").and_then(|v| v.as_bool()).unwrap_or(false);
                let preset = val
                    .get("preset")
                    .and_then(|v| v.as_str())
                    .unwrap_or("iphone")
                    .to_string();
                let landscape = val
                    .get("landscape")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if let Some(dt) = &mut inst.devtools {
                        dt.device_mode = active;
                        dt.device_preset = preset;
                        dt.device_landscape = landscape;
                    }
                }
                self.push_ui_state(win_id);
            }
            _ => {}
        }
    }

    pub(in crate::runtime) fn open_url_from_devtools(&mut self, win_id: u64, url: String) {
        let lower = url.to_ascii_lowercase();
        if lower.contains("/devtools/")
            || lower.starts_with("devtools://")
            || lower.starts_with("about:")
        {
            return;
        }
        if let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id) {
            let final_url = upgrade_url_https_if_needed(&url, self.session.settings.https_only_mode);
            let (_, mutation) = self.session.open_tab(win_id, ws_id, final_url, false);
            self.apply_mutation(win_id, mutation);
        }
    }

    pub(in crate::runtime) fn devtools_set_device(&mut self, win_id: u64, active: bool, preset: &str, landscape: bool) {
        if let Some(inst) = self.windows.get(&win_id) {
            if let Some(dt) = &inst.devtools {
                if dt.visible {
                    let preset_json = serde_json::to_string(preset).unwrap_or_else(|_| "\"iphone\"".into());
                    let _ = dt.webview.evaluate_script(&format!(
                        "window.__chromanionDevToolsSetDevice && window.__chromanionDevToolsSetDevice({active}, {preset_json}, {landscape});"
                    ));
                }
            }
        }
    }

    pub(in crate::runtime) fn close_devtools(&mut self, win_id: u64) {
        let closed = if let Some(inst) = self.windows.get_mut(&win_id) {
            inst.devtools_req_seq = inst.devtools_req_seq.wrapping_add(1);
            if let Some(dt) = inst.devtools.take() {
                let _ = dt.webview.set_visible(false);
                drop(dt.webview);
                true
            } else {
                false
            }
        } else {
            false
        };
        if closed {
            self.resize_window(win_id);
            self.push_ui_state(win_id);
        }
    }

    pub(in crate::runtime) fn close_all_devtools(&mut self) {
        let ids: Vec<u64> = self.windows.keys().copied().collect();
        for wid in ids {
            self.close_devtools(wid);
        }
    }

    pub(in crate::runtime) fn undock_devtools(&mut self, win_id: u64) {
        let target_tab_id = self
            .windows
            .get(&win_id)
            .and_then(|w| w.devtools.as_ref().map(|d| d.attached_tab_id))
            .or_else(|| self.session.window(win_id).and_then(|w| w.active_tab_id()));
        self.close_devtools(win_id);
        if let Some(tid) = target_tab_id {
            if let Some(wv) = self
                .windows
                .get(&win_id)
                .and_then(|inst| inst.tab_webviews.get(&tid))
            {
                open_webview_devtools(wv);
            }
        }
    }

    pub(in crate::runtime) fn set_devtools_dock(&mut self, win_id: u64, side: DevToolsDockSide) {
        if self.session.settings.devtools_dock_side != side {
            self.session.settings.devtools_dock_side = side;
            self.save_session();
        }
        self.resize_window(win_id);
        self.push_ui_state_all();
    }

    pub(in crate::runtime) fn resize_devtools(&mut self, win_id: u64, size: f64, commit: bool) {
        if !size.is_finite() {
            return;
        }
        match self.session.settings.devtools_dock_side {
            DevToolsDockSide::Right | DevToolsDockSide::Left => {
                self.session.settings.devtools_width =
                    size.clamp(DEVTOOLS_MIN_WIDTH, DEVTOOLS_MAX_WIDTH).round();
            }
            DevToolsDockSide::Bottom => {
                self.session.settings.devtools_height =
                    size.clamp(DEVTOOLS_MIN_HEIGHT, DEVTOOLS_MAX_HEIGHT).round();
            }
        }
        self.resize_window(win_id);
        if commit {
            self.save_session();
            self.push_ui_state_all();
        }
    }

    pub(in crate::runtime) fn devtools_start_picker(&mut self, win_id: u64) {
        if let Some(inst) = self.windows.get(&win_id) {
            if let Some(dt) = &inst.devtools {
                if dt.visible {
                    let _ = dt.webview.evaluate_script(
                        "window.__chromanionDevToolsStartPicker && window.__chromanionDevToolsStartPicker();",
                    );
                    return;
                }
            }
        }
        self.open_or_update_devtools(win_id, None, DevToolsOpenIntent::ElementPicker);
    }

    pub(in crate::runtime) fn devtools_toggle_device(&mut self, win_id: u64) {
        if let Some(inst) = self.windows.get(&win_id) {
            if let Some(dt) = &inst.devtools {
                if dt.visible {
                    let _ = dt.webview.evaluate_script(
                        "window.__chromanionDevToolsToggleDevice && window.__chromanionDevToolsToggleDevice();",
                    );
                }
            }
        }
    }

    pub(in crate::runtime) fn sync_devtools_for_active_tab(&mut self, win_id: u64) {
        let Some((attached_tab_id, target_is_alive, current_panel, was_visible)) = self
            .windows
            .get(&win_id)
            .and_then(|w| w.devtools.as_ref())
            .map(|dt| (dt.attached_tab_id, !dt.target_id.is_empty(), dt.panel, dt.visible))
        else {
            return;
        };

        let active_web_tab_id = self
            .session
            .window(win_id)
            .and_then(|w| w.active_tab())
            .filter(|t| !t.is_internal())
            .map(|t| t.id)
            .filter(|tid| {
                self.windows
                    .get(&win_id)
                    .map(|inst| inst.tab_webviews.contains_key(tid))
                    .unwrap_or(false)
            });

        match active_web_tab_id {
            None => {
                if was_visible {
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        if let Some(dt) = &mut inst.devtools {
                            dt.visible = false;
                            let _ = dt.webview.set_visible(false);
                        }
                    }
                    self.resize_window(win_id);
                    self.push_ui_state(win_id);
                }
            }
            Some(active_id) if active_id == attached_tab_id && target_is_alive => {
                if !was_visible {
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        if let Some(dt) = &mut inst.devtools {
                            dt.visible = true;
                            if !inst.overlay_open {
                                let _ = dt.webview.set_visible(true);
                            }
                        }
                    }
                    self.resize_window(win_id);
                    self.push_ui_state(win_id);
                }
            }
            Some(active_id) => {
                self.open_or_update_devtools(
                    win_id,
                    Some(active_id),
                    DevToolsOpenIntent::Panel(current_panel),
                );
            }
        }
    }
}
