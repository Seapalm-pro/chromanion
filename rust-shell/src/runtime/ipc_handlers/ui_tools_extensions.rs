//! `FromUi` handlers for DevTools, Find Bar, Screenshot, Site Info, App Menu, Extensions, and Task Manager.

use crate::runtime::*;

impl BrowserRuntime {
    pub(in crate::runtime) fn handle_ui_tools_extensions(
        &mut self,
        win_id: u64,
        cmd: FromUi,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) -> bool {
        match cmd {
            FromUi::OpenDevTools {
                panel,
                picker,
                toggle,
            } => {
                let intent = if picker {
                    DevToolsOpenIntent::ElementPicker
                } else if panel.is_some() && toggle != Some(true) {
                    DevToolsOpenIntent::Panel(DevToolsPanel::from_str_opt(panel.as_deref()))
                } else if toggle == Some(false) {
                    DevToolsOpenIntent::Panel(DevToolsPanel::from_str_opt(panel.as_deref()))
                } else {
                    DevToolsOpenIntent::Toggle
                };
                self.open_or_update_devtools(win_id, None, intent);
            }
            FromUi::CloseDevTools => {
                self.close_devtools(win_id);
            }
            FromUi::SetDevToolsDock { side } => {
                self.set_devtools_dock(win_id, side);
            }
            FromUi::UndockDevTools => {
                self.undock_devtools(win_id);
            }
            FromUi::ResizeDevTools { size, commit } => {
                self.resize_devtools(win_id, size, commit);
            }
            FromUi::DevToolsStartPicker => {
                self.devtools_start_picker(win_id);
            }
            FromUi::DevToolsToggleDevice => {
                self.devtools_toggle_device(win_id);
            }
            FromUi::DevToolsSetDevice {
                active,
                preset,
                landscape,
            } => {
                self.devtools_set_device(win_id, active, &preset, landscape);
            }
            FromUi::ViewPageSource => {
                let target = self
                    .session
                    .window(win_id)
                    .and_then(|w| w.active_tab())
                    .filter(|t| !t.is_internal() && !t.url.starts_with("view-source:"))
                    .map(|t| (t.id, format!("view-source:{}", t.url)));
                if let Some((src_id, vs_url)) = target {
                    if let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id)
                    {
                        let (_, mutation) =
                            self.session.open_tab_after(win_id, ws_id, src_id, vs_url, false);
                        self.apply_mutation(win_id, mutation);
                    }
                }
            }
            FromUi::OpenTabSearch => {
                self.hide_tab_hover_preview(win_id);
                self.close_quick_peek(win_id, false);
                self.close_app_menu(win_id, false);
                self.close_site_info(win_id, false);
                self.close_media_hub(win_id, false);
                self.close_extension_popup(win_id);
                if let Some(inst) = self.windows.get(&win_id) {
                    if !self.headless {
                        let _ = inst.shell_webview.focus();
                    }
                    let _ = inst.shell_webview.evaluate_script(
                        "window.__chromanionOpenCommandPalette ? window.__chromanionOpenCommandPalette('tabs') : (window.__chromanionOpenTabSearch && window.__chromanionOpenTabSearch());",
                    );
                }
            }
            FromUi::OpenCommandPalette { mode } => {
                self.hide_tab_hover_preview(win_id);
                self.close_quick_peek(win_id, false);
                self.close_app_menu(win_id, false);
                self.close_site_info(win_id, false);
                self.close_media_hub(win_id, false);
                self.close_extension_popup(win_id);
                let safe_mode = match mode.as_deref() {
                    Some("commands") => "commands",
                    Some("tabs") => "tabs",
                    Some("spaces") => "spaces",
                    Some("bookmarks") => "bookmarks",
                    _ => "all",
                };
                if let Some(inst) = self.windows.get(&win_id) {
                    if !self.headless {
                        let _ = inst.shell_webview.focus();
                    }
                    let script = format!(
                        "window.__chromanionOpenCommandPalette && window.__chromanionOpenCommandPalette('{safe_mode}');"
                    );
                    let _ = inst.shell_webview.evaluate_script(&script);
                }
            }
            FromUi::ShowTabHoverPreview {
                tab_id,
                anchor_x,
                anchor_y,
                anchor_w,
                anchor_h,
            } => {
                self.show_tab_hover_preview(win_id, tab_id, anchor_x, anchor_y, anchor_w, anchor_h);
            }
            FromUi::HideTabHoverPreview => {
                self.hide_tab_hover_preview(win_id);
            }
            FromUi::SetSidebarHoverExpanded { expanded } => {
                let effective = expanded
                    && self.session.settings.sidebar_collapsed
                    && self.session.settings.sidebar_auto_expand_on_hover
                    && self.session.settings.layout != LayoutMode::Top;
                let changed = if let Some(inst) = self.windows.get_mut(&win_id) {
                    if inst.sidebar_hover_expanded != effective {
                        inst.sidebar_hover_expanded = effective;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if changed {
                    self.resize_window(win_id);
                }
            }
            FromUi::SetTabComfortPrefs {
                show_tab_hover_preview,
                sidebar_auto_expand_on_hover,
            } => {
                self.session.settings.show_tab_hover_preview = show_tab_hover_preview;
                self.session.settings.sidebar_auto_expand_on_hover = sidebar_auto_expand_on_hover;
                if !show_tab_hover_preview {
                    let wids: Vec<u64> = self.windows.keys().copied().collect();
                    for w in wids {
                        self.hide_tab_hover_preview(w);
                    }
                }
                if !sidebar_auto_expand_on_hover {
                    let mut resized = false;
                    for inst in self.windows.values_mut() {
                        if inst.sidebar_hover_expanded {
                            inst.sidebar_hover_expanded = false;
                            resized = true;
                        }
                    }
                    if resized {
                        self.resize_all_windows();
                    }
                }
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::AllowBlockedPopup => {
                let popup_url = self
                    .windows
                    .get_mut(&win_id)
                    .and_then(|inst| inst.blocked_popup_url.take());
                if let Some(url) = popup_url {
                    if let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id)
                    {
                        let (new_id, mutation) = self.session.open_tab(win_id, ws_id, url, false);
                        self.apply_mutation(win_id, mutation);
                        if let Some((wid, w, t)) = self.session.find_tab(new_id) {
                            let tj = self.tab_to_chrome_json(wid, w, t);
                            self.bridge
                                .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                        }
                    }
                } else {
                    self.push_ui_state(win_id);
                }
            }
            FromUi::AllowBlockedPopupForDomain => {
                let active_url = self
                    .session
                    .window(win_id)
                    .and_then(|w| w.active_tab())
                    .map(|t| t.url.clone());
                if let Some(url) = active_url {
                    if let Some(dom) = normalize_site_domain(&url) {
                        self.apply_site_permission_change(
                            win_id,
                            dom,
                            extract_site_origin(&url),
                            SitePermissionKind::Popups,
                            PermissionDecision::Allow,
                        );
                    }
                }
                let popup_url = self
                    .windows
                    .get_mut(&win_id)
                    .and_then(|inst| inst.blocked_popup_url.take());
                if let Some(url) = popup_url {
                    if let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id)
                    {
                        let (new_id, mutation) = self.session.open_tab(win_id, ws_id, url, false);
                        self.apply_mutation(win_id, mutation);
                        if let Some((wid, w, t)) = self.session.find_tab(new_id) {
                            let tj = self.tab_to_chrome_json(wid, w, t);
                            self.bridge
                                .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                        }
                    }
                } else {
                    self.push_ui_state(win_id);
                }
            }
            FromUi::ToggleSiteInfo {
                anchor_x,
                anchor_y,
                initial_tab,
            } => {
                self.toggle_site_info(win_id, anchor_x, anchor_y, initial_tab);
            }
            FromUi::ToggleMediaHub { anchor_x, anchor_y } => {
                self.toggle_media_hub(win_id, anchor_x, anchor_y);
            }
            FromUi::CloseMediaHub { from_blur } => {
                self.close_media_hub(win_id, from_blur);
            }
            FromUi::MediaHubReady => {
                if self
                    .windows
                    .get(&win_id)
                    .map(|w| w.media_hub_open)
                    .unwrap_or(false)
                {
                    self.push_media_hub_state(win_id);
                }
            }
            FromUi::ResizeMediaHub { height } => {
                let clamped = height.clamp(140.0, 540.0);
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if (inst.media_hub_height - clamped).abs() > 1.0 {
                        inst.media_hub_height = clamped;
                        if inst.media_hub_open {
                            let (rect, mw, mh) = inst.media_hub_rect(&self.session.settings);
                            let scale = inst.window.scale_factor();
                            if let Some(mh_wv) = &inst.media_hub_webview {
                                let _ = mh_wv.set_bounds(rect);
                                #[cfg(target_os = "windows")]
                                bring_webview_to_top_rounded(mh_wv, mw, mh, scale, 10.0);
                            }
                        }
                    }
                }
            }
            FromUi::MediaControl {
                tab_id,
                action,
                value,
            } => {
                if let Some(act) = MediaControlAction::from_str_and_value(&action, value) {
                    self.execute_media_action_on_tab(win_id, tab_id, act);
                }
            }
            FromUi::TogglePip { tab_id } => {
                self.handle_toggle_pip(win_id, tab_id);
            }
            FromUi::FocusMediaTab { tab_id } => {
                self.focus_media_tab(win_id, tab_id);
            }
            FromUi::PauseAllMedia => {
                self.pause_all_media(win_id);
            }
            FromUi::OpenFindBar => {
                self.open_find_bar(win_id);
            }
            FromUi::CloseFindBar => {
                self.close_find_bar(win_id, true);
            }
            FromUi::FindBarReady => {
                if self
                    .windows
                    .get(&win_id)
                    .map(|w| w.find_bar_open)
                    .unwrap_or(false)
                {
                    self.push_find_bar_state(win_id, true, true, true);
                }
            }
            FromUi::FindInPageQuery {
                query,
                case_sensitive,
                whole_word,
            } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    inst.find_bar_query = query;
                    inst.find_bar_case_sensitive = case_sensitive;
                    inst.find_bar_whole_word = whole_word;
                }
                self.execute_find_query(win_id);
            }
            FromUi::FindInPageNext => {
                self.step_find_match(win_id, true);
            }
            FromUi::FindInPagePrev => {
                self.step_find_match(win_id, false);
            }
            FromUi::OpenScreenshotTool { mode } => {
                let is_open = self
                    .windows
                    .get(&win_id)
                    .map(|w| w.screenshot_open)
                    .unwrap_or(false);
                if is_open && mode.is_none() {
                    self.close_screenshot_tool(win_id, true);
                } else {
                    self.open_screenshot_tool(win_id, ScreenshotMode::from_str_opt(mode.as_deref()));
                }
            }
            FromUi::CloseScreenshotTool => {
                self.close_screenshot_tool(win_id, true);
            }
            FromUi::ScreenshotOverlayReady => {
                if self
                    .windows
                    .get(&win_id)
                    .map(|w| w.screenshot_open)
                    .unwrap_or(false)
                {
                    self.push_screenshot_overlay_state(win_id, false);
                }
            }
            FromUi::RequestFullPageScreenshotPreview => {
                self.request_full_page_screenshot_preview(win_id);
            }
            FromUi::ExecuteScreenshot {
                mode,
                format,
                action,
                region,
            } => {
                self.execute_screenshot(
                    win_id,
                    ScreenshotMode::from_str_opt(Some(&mode)),
                    ScreenshotFormat::from_str_opt(format.as_deref()),
                    ScreenshotAction::from_str_opt(action.as_deref()),
                    region,
                );
            }
            FromUi::InternalFindResult {
                tab_id,
                seq,
                active_match,
                match_count,
            } => {
                self.apply_find_result(
                    win_id,
                    tab_id,
                    seq,
                    FindMatchState {
                        active_match,
                        match_count,
                    },
                );
            }
            FromUi::CloseSiteInfo { from_blur } => {
                self.close_site_info(win_id, from_blur);
            }
            FromUi::SiteInfoReady => {
                if self
                    .windows
                    .get(&win_id)
                    .map(|w| w.site_info_open)
                    .unwrap_or(false)
                {
                    self.push_site_info_state(win_id);
                }
            }
            FromUi::ResizeSiteInfo { height } => {
                let clamped = height.clamp(200.0, 560.0);
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if (inst.site_info_height - clamped).abs() > 1.0 {
                        inst.site_info_height = clamped;
                        if inst.site_info_open {
                            let (rect, sw, sh) = inst.site_info_rect(&self.session.settings);
                            let scale = inst.window.scale_factor();
                            if let Some(si_wv) = &inst.site_info_webview {
                                let _ = si_wv.set_bounds(rect);
                                #[cfg(target_os = "windows")]
                                bring_webview_to_top_rounded(si_wv, sw, sh, scale, 10.0);
                            }
                        }
                    }
                }
            }
            FromUi::RefreshSiteInfo => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    inst.site_info_status = None;
                }
                self.refresh_site_info(win_id);
            }
            FromUi::SetSitePermission {
                domain,
                origin,
                kind,
                decision,
            } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    inst.site_info_status = None;
                }
                self.apply_site_permission_change(win_id, domain, origin, kind, decision);
            }
            FromUi::ClearSitePermissions { domain, origin } => {
                self.clear_site_permissions_for_domain(win_id, domain, origin);
            }
            FromUi::ClearAllSitePermissions => {
                self.clear_all_site_permissions(win_id);
            }
            FromUi::DeleteSiteCookie { name, domain, path } => {
                let deleted = if let Some(inst) = self.windows.get(&win_id) {
                    let active_tab_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
                    let host_wv = active_tab_id
                        .and_then(|tid| inst.tab_webviews.get(&tid))
                        .unwrap_or(&inst.shell_webview);
                    delete_webview2_cookie(host_wv, &name, &domain, &path)
                } else {
                    Err("Fenêtre introuvable.".to_string())
                };
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    match deleted {
                        Ok(()) => {
                            if let Some((_, list)) = &mut inst.site_info_cookies {
                                list.retain(|c| {
                                    !(c.name == name && c.domain == domain && c.path == path)
                                });
                            }
                            inst.site_info_status = Some(format!("Cookie « {name} » supprimé."));
                        }
                        Err(err) => {
                            inst.site_info_status = Some(err);
                        }
                    }
                }
                self.push_site_info_state(win_id);
            }
            FromUi::ClearSiteCookies => {
                let to_delete: Vec<(String, String, String)> = self
                    .windows
                    .get(&win_id)
                    .and_then(|inst| inst.site_info_cookies.as_ref())
                    .map(|(_, list)| {
                        list.iter()
                            .map(|c| (c.name.clone(), c.domain.clone(), c.path.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                let res = if let Some(inst) = self.windows.get(&win_id) {
                    let active_tab_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
                    let host_wv = active_tab_id
                        .and_then(|tid| inst.tab_webviews.get(&tid))
                        .unwrap_or(&inst.shell_webview);
                    delete_webview2_cookies_batch(host_wv, &to_delete)
                } else {
                    Err("Fenêtre introuvable.".to_string())
                };
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    match res {
                        Ok(count) => {
                            if let Some((_, list)) = &mut inst.site_info_cookies {
                                list.clear();
                            }
                            inst.site_info_status = Some(format!(
                                "{count} cookie{} supprimé{} pour ce site.",
                                if count > 1 { "s" } else { "" },
                                if count > 1 { "s" } else { "" }
                            ));
                        }
                        Err(err) => {
                            inst.site_info_status = Some(err);
                        }
                    }
                }
                self.push_site_info_state(win_id);
            }
            FromUi::ToggleAppMenu => {
                self.toggle_app_menu(win_id);
            }
            FromUi::CloseAppMenu { from_blur } => {
                self.close_app_menu(win_id, from_blur);
            }
            FromUi::AppMenuReady => {
                if self
                    .windows
                    .get(&win_id)
                    .map(|w| w.menu_open)
                    .unwrap_or(false)
                {
                    self.push_ui_state(win_id);
                }
            }
            FromUi::ResizeAppMenu { height } => {
                let clamped = height.clamp(180.0, 680.0);
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if (inst.menu_height - clamped).abs() > 1.0 {
                        inst.menu_height = clamped;
                        if inst.menu_open {
                            let (rect, mw, mh) = inst.app_menu_rect(&self.session.settings);
                            let scale = inst.window.scale_factor();
                            if let Some(mwv) = &inst.menu_webview {
                                let _ = mwv.set_bounds(rect);
                                #[cfg(target_os = "windows")]
                                bring_webview_to_top_rounded(mwv, mw, mh, scale, 10.0);
                            }
                        }
                    }
                }
            }
            FromUi::SetOverlayOpen { open } => {
                if open {
                    self.hide_tab_hover_preview(win_id);
                    self.close_quick_peek(win_id, false);
                    self.close_app_menu(win_id, false);
                    self.close_site_info(win_id, false);
                    self.close_media_hub(win_id, false);
                } else {
                    self.suggest_worker.cancel_window(win_id);
                }
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    inst.overlay_open = open;
                }
                self.sync_active_webview(win_id);
            }
            FromUi::OpenQuickPeek { url } => {
                self.open_quick_peek(win_id, url, None);
            }
            FromUi::CloseQuickPeek => {
                self.close_quick_peek(win_id, true);
            }
            FromUi::QuickPeekBack => {
                self.quick_peek_go_back(win_id);
            }
            FromUi::QuickPeekForward => {
                self.quick_peek_go_forward(win_id);
            }
            FromUi::QuickPeekReload => {
                self.quick_peek_reload(win_id);
            }
            FromUi::PromoteQuickPeekToTab { background } => {
                self.promote_quick_peek_to_tab(win_id, background);
            }
            FromUi::PromoteQuickPeekToSplit => {
                self.promote_quick_peek_to_split(win_id);
            }
            FromUi::ExtOpenPopup => {
                let is_private = self.session.is_window_private(win_id);
                let first_popup_key = self.ext_manager.read().ok().and_then(|m| {
                    m.extensions
                        .iter()
                        .find(|e| {
                            e.enabled
                                && (!is_private || e.allow_in_private)
                                && e.effective_popup().is_some()
                        })
                        .map(|e| e.key.clone())
                });
                if let Some(key) = first_popup_key {
                    self.open_extension_popup(win_id, &key);
                }
            }
            FromUi::ExtAutofillLogin => {
                let is_private = self.session.is_window_private(win_id);
                let targets: Vec<String> = self
                    .ext_manager
                    .read()
                    .map(|m| {
                        m.extensions
                            .iter()
                            .filter(|e| e.enabled && (!is_private || e.allow_in_private))
                            .map(|e| e.key.clone())
                            .collect()
                    })
                    .unwrap_or_default();
                let active_tab_json = self
                    .session
                    .window(win_id)
                    .and_then(|w| {
                        w.active_tab()
                            .map(|t| self.tab_to_chrome_json(win_id, w.active_workspace_id, t))
                    })
                    .unwrap_or(Value::Null);
                for ext_key in targets {
                    self.bridge.broadcast_event(
                        "commands.onCommand",
                        json!({ "command": "autofill_login", "tab": active_tab_json }),
                        Some(&ext_key),
                    );
                }
            }
            FromUi::InstallExtensionStore { input } => {
                if !self.session.is_window_private(win_id) {
                    self.start_store_install(input);
                }
            }
            FromUi::InstallExtensionLocal { path } => {
                if !self.session.is_window_private(win_id) {
                    self.start_local_install(path);
                }
            }
            FromUi::ToggleExtension { key, enabled } => {
                let wv2_id = if let Ok(mut mgr) = self.ext_manager.write() {
                    if let Some(ext) = mgr.find_mut(&key) {
                        ext.enabled = enabled;
                        let id = ext.wv2_id.clone();
                        mgr.save();
                        id
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(id) = wv2_id {
                    if let Some(shell_wv) = self.any_normal_shell_webview() {
                        let _ = set_extension_enabled_in_webview2(shell_wv, &id, enabled);
                    }
                }
                if !enabled {
                    self.close_all_extension_popups(Some(&key));
                    self.close_all_side_panels(Some(&key));
                }
                self.sync_private_extensions_in_webview2();
                self.rebuild_ext_shortcuts();
                self.push_ui_state_all();
            }
            FromUi::SetExtensionPinned { key, pinned } => {
                if let Ok(mut mgr) = self.ext_manager.write() {
                    if let Some(ext) = mgr.find_mut(&key) {
                        ext.pinned = pinned;
                        mgr.save();
                    }
                }
                self.push_ui_state_all();
            }
            FromUi::SetExtensionAllowInPrivate { key, allowed } => {
                if !self.session.is_window_private(win_id) {
                    if let Ok(mut mgr) = self.ext_manager.write() {
                        if let Some(ext) = mgr.find_mut(&key) {
                            ext.allow_in_private = allowed;
                            mgr.save();
                        }
                    }
                    self.sync_private_extensions_in_webview2();
                    self.push_ui_state_all();
                }
            }
            FromUi::SetExtensionCommandShortcut {
                key,
                command,
                shortcut,
            } => {
                let res = self
                    .ext_manager
                    .write()
                    .ok()
                    .map(|mut mgr| mgr.set_command_shortcut(&key, &command, Some(&shortcut)));
                match res {
                    Some(Ok(_)) => {
                        self.ext_status = None;
                        self.rebuild_ext_shortcuts();
                    }
                    Some(Err(err)) => {
                        self.ext_status = Some(err);
                    }
                    None => {}
                }
                self.push_ui_state_all();
            }
            FromUi::ResetExtensionCommandShortcut { key, command } => {
                if let Ok(mut mgr) = self.ext_manager.write() {
                    let _ = mgr.set_command_shortcut(&key, &command, None);
                }
                self.rebuild_ext_shortcuts();
                self.push_ui_state_all();
            }
            FromUi::SetShortcutCapture { active } => {
                self.shortcut_capture_active.store(active, Ordering::Relaxed);
            }
            FromUi::RemoveExtension { key } => {
                self.remove_extension_by_key(&key);
            }
            FromUi::ClickExtensionAction { key } => {
                self.click_extension_action(win_id, &key);
            }
            FromUi::OpenExtensionSidePanel { key } => {
                let already_open = self
                    .windows
                    .get(&win_id)
                    .and_then(|w| w.side_panel.as_ref())
                    .map(|sp| sp.ext_key == key)
                    .unwrap_or(false);
                if already_open {
                    self.close_side_panel(win_id);
                } else if let Err(err) = self.open_extension_side_panel(win_id, &key, None) {
                    self.ext_status = Some(err);
                    self.push_ui_state(win_id);
                }
            }
            FromUi::CloseSidePanel => {
                self.close_side_panel(win_id);
            }
            FromUi::ResizeSidePanel { width, commit } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if let Some(sp) = &mut inst.side_panel {
                        sp.width = width.clamp(SIDE_PANEL_MIN_WIDTH, SIDE_PANEL_MAX_WIDTH);
                    }
                }
                self.resize_window(win_id);
                if commit {
                    self.push_ui_state(win_id);
                }
            }
            FromUi::OpenExtensionOptions { key } => {
                if !self.is_extension_allowed_in_window(win_id, &key) {
                    return false;
                }
                let wv2_id = self.wv2_id_for_window(win_id, &key);
                let url = self
                    .ext_manager
                    .read()
                    .ok()
                    .and_then(|m| m.find(&key).and_then(|e| e.options_url_for_wv2(wv2_id.as_deref())));
                if let Some(opt_url) = url {
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        inst.overlay_open = false;
                    }
                    if let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id) {
                        let (_, m) = self.session.open_tab(win_id, ws_id, opt_url, false);
                        self.apply_mutation(win_id, m);
                    }
                }
            }
            FromUi::CloseExtensionPopup => {
                self.close_extension_popup(win_id);
            }
            FromUi::CheckExtensionUpdates => {
                if !self.session.is_window_private(win_id) {
                    self.start_extension_update_check(true);
                }
            }
            FromUi::SetAutoUpdateExtensions { enabled } => {
                self.session.settings.auto_update_extensions = enabled;
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::TriggerExtensionActionContextMenu { key, menu_item_id } => {
                if !self.is_extension_allowed_in_window(win_id, &key) {
                    return false;
                }
                let click_state = self
                    .context_menus
                    .get_mut(&key)
                    .and_then(|items| ExtContextMenuItem::apply_click_state(items, &menu_item_id));
                let (id_json, parent_id_json, was_checked, checked) =
                    click_state.unwrap_or_else(|| (json!(menu_item_id), None, None, None));
                let active_tab_json = self
                    .session
                    .window(win_id)
                    .and_then(|w| {
                        w.active_tab()
                            .map(|t| self.tab_to_chrome_json(win_id, w.active_workspace_id, t))
                    })
                    .unwrap_or(Value::Null);
                let page_url = self
                    .session
                    .window(win_id)
                    .and_then(|w| w.active_tab())
                    .map(|t| t.url.clone())
                    .unwrap_or_default();
                let mut info = json!({
                    "menuItemId": id_json,
                    "editable": false,
                    "pageUrl": page_url,
                });
                if let Some(pid) = parent_id_json {
                    info["parentMenuItemId"] = pid;
                }
                if let Some(wc) = was_checked {
                    info["wasChecked"] = json!(wc);
                }
                if let Some(c) = checked {
                    info["checked"] = json!(c);
                }
                self.bridge.broadcast_event(
                    "contextMenus.onClicked",
                    json!({ "info": info, "tab": active_tab_json }),
                    Some(&key),
                );
            }
            FromUi::OpenTaskManager => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                }
                self.task_manager_status = None;
                let mutation = self.session.open_or_focus_internal_page(win_id, TASKS_URL);
                self.apply_mutation(win_id, mutation);
                self.request_task_manager_refresh(Some(win_id));
                self.schedule_delayed_task_manager_refresh(Some(win_id), 650);
            }
            FromUi::RefreshTaskManager => {
                self.request_task_manager_refresh(Some(win_id));
            }
            FromUi::EndTask {
                kind,
                pid,
                tab_id,
                ext_key,
            } => {
                return self.handle_end_task(win_id, kind, pid, tab_id, ext_key, elwt);
            }
            _ => unreachable!("routed exclusively by ipc_handlers::handle_ui_command"),
        }
        false
    }
}
