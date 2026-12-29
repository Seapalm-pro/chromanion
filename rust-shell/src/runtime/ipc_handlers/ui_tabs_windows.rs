//! `FromUi` handlers for navigation, tabs, tab groups, workspaces, split view, and window controls.

use crate::runtime::*;

impl BrowserRuntime {
    pub(in crate::runtime) fn handle_ui_tabs_windows(
        &mut self,
        win_id: u64,
        cmd: FromUi,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) -> bool {
        match cmd {
            FromUi::Ready => {
                self.apply_window_theme(win_id);
                self.request_browser_ram_async();
                self.sync_active_webview(win_id);
                self.push_ui_state_now(win_id);
            }
            FromUi::Navigate { input } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                }
                self.navigate_active_tab(win_id, &input);
            }
            FromUi::Back => {
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    if let Some(wv) = self
                        .windows
                        .get(&win_id)
                        .and_then(|inst| inst.tab_webviews.get(&aid))
                    {
                        let _ = wv.evaluate_script("history.back();");
                    }
                }
            }
            FromUi::Forward => {
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    if let Some(wv) = self
                        .windows
                        .get(&win_id)
                        .and_then(|inst| inst.tab_webviews.get(&aid))
                    {
                        let _ = wv.evaluate_script("history.forward();");
                    }
                }
            }
            FromUi::Reload => {
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    self.adblock.reset_tab_stats(aid, None);
                    if let Some(wv) = self
                        .windows
                        .get(&win_id)
                        .and_then(|inst| inst.tab_webviews.get(&aid))
                    {
                        let _ = wv.evaluate_script("location.reload();");
                    }
                    self.push_ui_state(win_id);
                }
            }
            FromUi::HardReload => {
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    self.adblock.reset_tab_stats(aid, None);
                    if let Some(wv) = self
                        .windows
                        .get(&win_id)
                        .and_then(|inst| inst.tab_webviews.get(&aid))
                    {
                        let _ = wv.evaluate_script(
                            "try { fetch(location.href, { cache: 'reload', credentials: 'include' }).finally(() => location.reload()); } catch(_) { location.reload(); }",
                        );
                    }
                    self.push_ui_state(win_id);
                }
            }
            FromUi::ReloadTab { tab_id } => {
                if let Some((wid, _, tab)) = self.session.find_tab(tab_id) {
                    if !tab.is_internal() {
                        self.adblock.reset_tab_stats(tab_id, None);
                        if let Some(wv) = self
                            .windows
                            .get(&wid)
                            .and_then(|inst| inst.tab_webviews.get(&tab_id))
                        {
                            let _ = wv.evaluate_script("location.reload();");
                        }
                        self.push_ui_state(wid);
                    }
                }
            }
            FromUi::GoHome { background } => {
                let home = normalize_home_url(&self.session.settings.home_url);
                if background {
                    if let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id)
                    {
                        let (tab_id, mutation) = self.session.open_tab(win_id, ws_id, home, true);
                        self.apply_mutation(win_id, mutation);
                        if let Some((wid, w, t)) = self.session.find_tab(tab_id) {
                            let tj = self.tab_to_chrome_json(wid, w, t);
                            self.bridge
                                .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                        }
                    }
                } else {
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        if !inst.window.is_minimized() {
                            inst.has_ever_focused = true;
                        }
                    }
                    self.navigate_active_tab(win_id, &home);
                }
            }
            FromUi::NewTab { url, background } => {
                let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id) else {
                    return false;
                };
                let bg = background.unwrap_or(false);
                let target_url = url
                    .map(|u| {
                        let resolved = resolve_address_with_keywords(
                            &u,
                            &self.session.settings.search_engine_url,
                            &self.session.settings.search_keywords,
                        );
                        upgrade_url_https_if_needed(&resolved, self.session.settings.https_only_mode)
                    })
                    .unwrap_or_else(|| NEWTAB_URL.to_string());
                let target_is_newtab = target_url.eq_ignore_ascii_case(NEWTAB_URL);
                let (tab_id, mutation) = self.session.open_tab(win_id, ws_id, target_url, bg);
                self.apply_mutation(win_id, mutation);
                if target_is_newtab
                    && !bg
                    && !self.headless
                    && !self.session.is_window_private(win_id)
                {
                    let s = &self.session.settings;
                    let use_custom = s.newtab_tiles_source == NewTabTilesSource::Custom
                        || (s.newtab_tiles_source == NewTabTilesSource::Auto
                            && !s.newtab_tiles.is_empty());
                    let tile_urls: Vec<String> = if use_custom {
                        s.newtab_tiles.iter().map(|t| t.url.clone()).collect()
                    } else if !self.places.bookmarks.is_empty() {
                        self.places
                            .bookmarks
                            .iter()
                            .take(12)
                            .map(|b| b.url.clone())
                            .collect()
                    } else {
                        state::default_newtab_starter_tiles()
                            .into_iter()
                            .map(|t| t.url)
                            .collect()
                    };
                    self.spawn_fetch_site_favicons(tile_urls, false, false);
                }
                if let Some((wid, w, t)) = self.session.find_tab(tab_id) {
                    let tj = self.tab_to_chrome_json(wid, w, t);
                    self.bridge
                        .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                }
                if !bg
                    && self
                        .session
                        .window(win_id)
                        .and_then(|w| w.active_tab())
                        .map(|t| t.is_internal())
                        .unwrap_or(false)
                {
                    self.flush_ui_state_if_pending(win_id);
                    if let Some(inst) = self.windows.get(&win_id) {
                        if !self.headless {
                            let _ = inst.shell_webview.focus();
                        }
                        let _ = inst.shell_webview.evaluate_script(
                            "window.__chromanionFocusOmnibox && window.__chromanionFocusOmnibox();",
                        );
                    }
                }
            }
            FromUi::ActivateTab { tab_id } => {
                if let Some(prev_aid) = self.session.window(win_id).and_then(|w| w.active_tab_id())
                {
                    if prev_aid != tab_id {
                        self.capture_tab_preview_if_needed(win_id, prev_aid, false);
                    }
                }
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                }
                let (wid, mutation) = self.session.activate_tab(tab_id);
                if let Some(w) = wid {
                    if w != win_id {
                        self.focus_window(w);
                    }
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::CloseTab { tab_id } => {
                self.record_closed_tab(tab_id);
                let (wid, mutation) = self.session.close_tab(tab_id);
                if let Some(w) = wid {
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::DuplicateTab { tab_id } => {
                let (info, mutation) = self.session.duplicate_tab(tab_id);
                if let Some((wid, new_id)) = info {
                    self.apply_mutation(wid, mutation);
                    if let Some((w, ws, t)) = self.session.find_tab(new_id) {
                        let tj = self.tab_to_chrome_json(w, ws, t);
                        self.bridge
                            .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                    }
                }
            }
            FromUi::ToggleMuteTab { tab_id } => {
                let next_muted = self
                    .session
                    .find_tab(tab_id)
                    .map(|(_, _, t)| !t.is_muted)
                    .unwrap_or(false);
                if let Some((wid, true)) = self.session.set_tab_muted(tab_id, next_muted) {
                    if let Some(wv) = self
                        .windows
                        .get(&wid)
                        .and_then(|inst| inst.tab_webviews.get(&tab_id))
                    {
                        set_webview_muted(wv, next_muted);
                    }
                    self.push_ui_state(wid);
                    self.push_media_hub_state_all();
                }
            }
            FromUi::CloseOtherTabs { tab_id } => {
                let (wid, closed, mutation) = self.session.close_other_tabs(tab_id);
                if let Some(w) = wid {
                    if !self.session.is_window_private(w) {
                        for (url, title) in closed {
                            self.push_recently_closed(url, title);
                        }
                    }
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::CloseTabsToRight { tab_id } => {
                let (wid, closed, mutation) = self.session.close_tabs_to_right(tab_id);
                if let Some(w) = wid {
                    if !self.session.is_window_private(w) {
                        for (url, title) in closed {
                            self.push_recently_closed(url, title);
                        }
                    }
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::ReopenClosedTab => {
                if !self.session.is_window_private(win_id) {
                    if let Some(rec) = self.recently_closed.pop_front() {
                        if let Some(ws_id) =
                            self.session.window(win_id).map(|w| w.active_workspace_id)
                        {
                            if let Some(inst) = self.windows.get_mut(&win_id) {
                                if !inst.window.is_minimized() {
                                    inst.has_ever_focused = true;
                                }
                                inst.overlay_open = false;
                            }
                            let (tab_id, mutation) =
                                self.session.open_tab(win_id, ws_id, rec.url, false);
                            self.apply_mutation(win_id, mutation);
                            if let Some((wid, w, t)) = self.session.find_tab(tab_id) {
                                let tj = self.tab_to_chrome_json(wid, w, t);
                                self.bridge.broadcast_event(
                                    "tabs.onCreated",
                                    json!({ "tab": tj }),
                                    None,
                                );
                            }
                        }
                    }
                }
            }
            FromUi::ZoomIn => {
                self.adjust_active_tab_zoom(win_id, 1, false);
            }
            FromUi::ZoomOut => {
                self.adjust_active_tab_zoom(win_id, -1, false);
            }
            FromUi::ZoomReset => {
                self.adjust_active_tab_zoom(win_id, 0, true);
            }
            FromUi::ToggleFullscreen => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    let next = !inst.window_fullscreen;
                    inst.window_fullscreen = next;
                    if next {
                        inst.window
                            .set_fullscreen(Some(tao::window::Fullscreen::Borderless(None)));
                    } else {
                        inst.window.set_fullscreen(None);
                    }
                }
                self.resize_window(win_id);
                self.push_ui_state(win_id);
            }
            FromUi::PrintPage => {
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    if let Some(wv) = self
                        .windows
                        .get(&win_id)
                        .and_then(|inst| inst.tab_webviews.get(&aid))
                    {
                        print_webview(wv);
                    }
                }
            }
            FromUi::CreateTabGroup {
                tab_id,
                title,
                color,
            } => {
                let (res, mutation) = self.session.create_tab_group(tab_id, title, color);
                if let Some((w, _)) = res {
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::UpdateTabGroup {
                group_id,
                title,
                color,
            } => {
                let mutation = self.session.update_tab_group(win_id, group_id, title, color);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::ToggleTabGroupCollapsed { group_id } => {
                let mutation = self.session.toggle_tab_group_collapsed(win_id, group_id);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::AddTabToGroup { tab_id, group_id } => {
                let (wid, mutation) = self.session.add_tab_to_group(tab_id, group_id);
                if let Some(w) = wid {
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::RemoveTabFromGroup { tab_id } => {
                let (wid, mutation) = self.session.remove_tab_from_group(tab_id);
                if let Some(w) = wid {
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::UngroupTabGroup { group_id } => {
                let mutation = self.session.ungroup_tab_group(win_id, group_id);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::CloseTabGroup { group_id } => {
                let (closed_records, mutation) = self.session.close_tab_group(win_id, group_id);
                if !self.session.is_window_private(win_id) {
                    for (url, title) in closed_records {
                        self.push_recently_closed(url, title);
                    }
                }
                self.apply_mutation(win_id, mutation);
            }
            FromUi::UnloadTabGroup { group_id } => {
                let mutation = self.session.unload_tab_group(win_id, group_id);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::NewTabInGroup {
                group_id,
                url,
                background,
            } => {
                if let Some((new_id, mutation)) =
                    self.session.new_tab_in_group(win_id, group_id, url, background)
                {
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        if !inst.window.is_minimized() {
                            inst.has_ever_focused = true;
                        }
                    }
                    self.apply_mutation(win_id, mutation);
                    if let Some((wid, ws_id, tab)) = self.session.find_tab(new_id) {
                        let tj = self.tab_to_chrome_json(wid, ws_id, tab);
                        self.bridge
                            .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                    }
                }
            }
            FromUi::ForceCloseWindow => {
                return self.close_window(win_id);
            }
            FromUi::UnloadTab { tab_id } => {
                let (wid, mutation) = self.session.unload_tab(tab_id);
                if let Some(w) = wid {
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::UnloadOtherTabs => {
                let mutation = self.session.unload_other_tabs(win_id);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::TogglePinTab { tab_id } => {
                let (wid, mutation) = self.session.toggle_pin_tab(tab_id);
                if let Some(w) = wid {
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::ReorderTab {
                tab_id,
                target_index,
                target_group_id,
            } => {
                let (wid, mutation) =
                    self.session
                        .reorder_tab_with_group(tab_id, target_index, target_group_id);
                if let Some(w) = wid {
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::MoveTabToWorkspace {
                tab_id,
                workspace_id,
            } => {
                let (wid, mutation) = self.session.move_tab_to_workspace(tab_id, workspace_id);
                if let Some(w) = wid {
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::MoveTabToWindow {
                tab_id,
                target_window_id,
            } => {
                let _ = self.transfer_tab_to_window(
                    tab_id,
                    target_window_id,
                    None,
                    None,
                    None,
                    false,
                    true,
                );
            }
            FromUi::MoveTabToNewWindow { tab_id } => {
                let _ = self.detach_tab_to_new_window(tab_id, None, true, elwt);
            }
            FromUi::TabDragStart { tab_id } => {
                self.handle_tab_drag_start(win_id, tab_id);
            }
            FromUi::TabDragMove {
                tab_id,
                detached,
                screen_x,
                screen_y,
            } => {
                self.handle_tab_drag_move(win_id, tab_id, detached, screen_x, screen_y);
            }
            FromUi::TabDragTargetHint {
                workspace_id,
                target_index,
                target_group_id,
            } => {
                self.handle_tab_drag_target_hint(
                    win_id,
                    workspace_id,
                    target_index,
                    target_group_id,
                );
            }
            FromUi::TabDragEnd {
                tab_id,
                handled_locally,
                cancelled,
                detached,
                screen_x,
                screen_y,
            } => {
                if self.handle_tab_drag_end(
                    win_id,
                    tab_id,
                    handled_locally,
                    cancelled,
                    detached,
                    screen_x,
                    screen_y,
                    elwt,
                ) {
                    return true;
                }
            }
            FromUi::OpenUrlInPrivate { url } => {
                let resolved = resolve_address_with_keywords(
                    &url,
                    &self.session.settings.search_engine_url,
                    &self.session.settings.search_keywords,
                );
                self.open_new_window(true, vec![resolved], true, Some(win_id), elwt);
            }
            FromUi::NewWindow { private, url } => {
                let urls = url
                    .map(|u| {
                        vec![resolve_address_with_keywords(
                            &u,
                            &self.session.settings.search_engine_url,
                            &self.session.settings.search_keywords,
                        )]
                    })
                    .unwrap_or_default();
                self.open_new_window(private, urls, true, Some(win_id), elwt);
            }
            FromUi::CloseWindow => {
                let tab_count = self
                    .session
                    .window(win_id)
                    .map(|w| w.tab_counts().0)
                    .unwrap_or(0);
                if self.session.settings.confirm_close_multiple_tabs && tab_count > 1 {
                    if let Some(inst) = self.windows.get(&win_id) {
                        if !self.headless {
                            let _ = inst.shell_webview.focus();
                        }
                        let _ = inst.shell_webview.evaluate_script(
                            "window.__chromanionRequestCloseConfirm && window.__chromanionRequestCloseConfirm();",
                        );
                    }
                    return false;
                } else {
                    return self.close_window(win_id);
                }
            }
            FromUi::MinimizeWindow => {
                let headless = self.headless;
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !headless {
                        inst.window.set_minimized(true);
                    }
                    inst.window_minimized = true;
                }
            }
            FromUi::ToggleMaximizeWindow => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    let next = !inst.window.is_maximized();
                    inst.window.set_maximized(next);
                    inst.window_maximized = next;
                }
                self.push_ui_state(win_id);
            }
            FromUi::StartWindowDrag => {
                if let Some(inst) = self.windows.get(&win_id) {
                    #[cfg(target_os = "windows")]
                    {
                        use windows_sys::Win32::UI::WindowsAndMessaging::HTCAPTION;
                        start_windows_nc_drag(&inst.window, HTCAPTION);
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        let _ = inst.window.drag_window();
                    }
                }
            }
            FromUi::StartWindowResize { direction } => {
                if let Some(inst) = self.windows.get(&win_id) {
                    if !inst.window.is_maximized() {
                        #[cfg(target_os = "windows")]
                        {
                            use windows_sys::Win32::UI::WindowsAndMessaging::{
                                HTTOP, HTTOPLEFT, HTTOPRIGHT,
                            };
                            let ht = match direction.as_str() {
                                "nw" => Some(HTTOPLEFT),
                                "ne" => Some(HTTOPRIGHT),
                                "n" => Some(HTTOP),
                                _ => None,
                            };
                            if let Some(code) = ht {
                                start_windows_nc_drag(&inst.window, code);
                            }
                        }
                        #[cfg(not(target_os = "windows"))]
                        {
                            let _ = direction;
                        }
                    }
                }
            }
            FromUi::OpenWindowSystemMenu => {
                #[cfg(target_os = "windows")]
                if let Some(inst) = self.windows.get(&win_id) {
                    open_windows_system_menu(&inst.window);
                }
            }
            FromUi::FocusWindow { window_id } => {
                self.focus_window(window_id);
            }
            FromUi::SwitchWorkspace { workspace_id } => {
                let mutation = self.session.switch_workspace(win_id, workspace_id);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::CreateWorkspace { name, icon, color } => {
                let mutation =
                    self.session
                        .create_workspace(win_id, name.clone(), icon, color.clone());
                self.apply_mutation(win_id, mutation);
                if let Some(gid) = self.session.window(win_id).map(|w| w.active_workspace_id) {
                    self.bridge.broadcast_event(
                        "tabGroups.onCreated",
                        json!({
                            "group": {
                                "id": gid,
                                "title": name,
                                "color": color,
                                "collapsed": false,
                                "windowId": win_id,
                            }
                        }),
                        None,
                    );
                }
            }
            FromUi::UpdateWorkspace {
                workspace_id,
                name,
                icon,
                color,
            } => {
                let mutation = self.session.update_workspace(
                    win_id,
                    workspace_id,
                    name.clone(),
                    icon,
                    color.clone(),
                );
                self.apply_mutation(win_id, mutation);
                self.bridge.broadcast_event(
                    "tabGroups.onUpdated",
                    json!({
                        "group": {
                            "id": workspace_id,
                            "title": name,
                            "color": color,
                            "collapsed": false,
                            "windowId": win_id,
                        }
                    }),
                    None,
                );
            }
            FromUi::DeleteWorkspace { workspace_id } => {
                let removed_group = self
                    .session
                    .window(win_id)
                    .and_then(|w| w.workspaces.iter().find(|ws| ws.id == workspace_id))
                    .map(|ws| {
                        json!({
                            "id": ws.id,
                            "title": ws.name,
                            "color": ws.color,
                            "collapsed": false,
                            "windowId": win_id,
                        })
                    });
                let mutation = self.session.delete_workspace(win_id, workspace_id);
                self.apply_mutation(win_id, mutation);
                if let Some(group) = removed_group {
                    self.bridge
                        .broadcast_event("tabGroups.onRemoved", json!({ "group": group }), None);
                }
            }
            FromUi::NextTab => {
                let mutation = self.session.cycle_tab(win_id, 1);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::PrevTab => {
                let mutation = self.session.cycle_tab(win_id, -1);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::ActivateTabIndex { index } => {
                let mutation = self.session.activate_tab_index(win_id, index);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::MoveActiveTab { delta } => {
                let mutation = self.session.move_active_tab_by(win_id, delta);
                self.apply_mutation(win_id, mutation);
            }
            // Split View (Vue scindée) commands
            FromUi::ToggleSplitView => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                    inst.split_drop_overlay_open = false;
                }
                let (created_ids, mutation) = self.session.toggle_split_view(win_id);
                self.apply_mutation(win_id, mutation);
                for tid in &created_ids {
                    if let Some((wid, ws, t)) = self.session.find_tab(*tid) {
                        let tj = self.tab_to_chrome_json(wid, ws, t);
                        self.bridge
                            .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                    }
                }
                if !created_ids.is_empty() {
                    self.flush_ui_state_if_pending(win_id);
                    if let Some(inst) = self.windows.get(&win_id) {
                        if !self.headless {
                            let _ = inst.shell_webview.focus();
                        }
                        let _ = inst.shell_webview.evaluate_script(
                            "window.__chromanionFocusOmnibox && window.__chromanionFocusOmnibox();",
                        );
                    }
                }
            }
            FromUi::SetSplitLayout { layout } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                    inst.split_drop_overlay_open = false;
                }
                let (created_ids, mutation) = self.session.set_split_layout(win_id, layout);
                self.apply_mutation(win_id, mutation);
                for tid in created_ids {
                    if let Some((wid, ws, t)) = self.session.find_tab(tid) {
                        let tj = self.tab_to_chrome_json(wid, ws, t);
                        self.bridge
                            .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                    }
                }
            }
            FromUi::SplitWithTab { tab_id } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                    inst.split_drop_overlay_open = false;
                }
                let (new_tab_id, mutation) = self.session.split_with_active(win_id, tab_id);
                self.apply_mutation(win_id, mutation);
                if let Some(tid) = new_tab_id {
                    if let Some((wid, ws, t)) = self.session.find_tab(tid) {
                        let tj = self.tab_to_chrome_json(wid, ws, t);
                        self.bridge
                            .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                    }
                }
            }
            FromUi::SplitWithNewTab { tab_id, url } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                    inst.split_drop_overlay_open = false;
                }
                let anchor = tab_id
                    .or_else(|| self.session.window(win_id).and_then(|w| w.active_tab_id()));
                if let Some(anchor_id) = anchor {
                    let resolved_url = url.map(|u| {
                        let r = resolve_address_with_keywords(
                            &u,
                            &self.session.settings.search_engine_url,
                            &self.session.settings.search_keywords,
                        );
                        upgrade_url_https_if_needed(&r, self.session.settings.https_only_mode)
                    });
                    let (new_tab_id, mutation) =
                        self.session
                            .split_tab_with_new_tab(win_id, anchor_id, resolved_url);
                    self.apply_mutation(win_id, mutation);
                    if let Some(tid) = new_tab_id {
                        if let Some((wid, ws, t)) = self.session.find_tab(tid) {
                            let tj = self.tab_to_chrome_json(wid, ws, t);
                            self.bridge
                                .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                        }
                    }
                }
            }
            FromUi::DropTabInSplit { tab_id, action } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                    inst.split_drop_overlay_open = false;
                }
                let (created_ids, mutation) =
                    self.session.drop_tab_in_split(win_id, tab_id, action);
                self.apply_mutation(win_id, mutation);
                for tid in created_ids {
                    if let Some((wid, ws, t)) = self.session.find_tab(tid) {
                        let tj = self.tab_to_chrome_json(wid, ws, t);
                        self.bridge
                            .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                    }
                }
            }
            FromUi::ReplaceSplitPane { pane_index, tab_id } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    inst.overlay_open = false;
                    inst.split_drop_overlay_open = false;
                }
                let mutation = self
                    .session
                    .replace_split_pane_with_tab(win_id, pane_index, tab_id);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::DetachSplitPane { pane_index } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    inst.overlay_open = false;
                    inst.split_drop_overlay_open = false;
                }
                let mutation = self.session.detach_pane_from_split(win_id, pane_index);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::SetSplitDropOverlay { active } => {
                let changed = if let Some(inst) = self.windows.get_mut(&win_id) {
                    let prev = inst.split_drop_overlay_open;
                    inst.split_drop_overlay_open = active;
                    prev != active
                } else {
                    false
                };
                if changed {
                    if active {
                        self.close_app_menu(win_id, false);
                        self.close_site_info(win_id, false);
                        self.close_extension_popup(win_id);
                    }
                    self.sync_active_webview(win_id);
                }
            }
            FromUi::CloseSplitView { keep_pane_index } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    inst.overlay_open = false;
                    inst.split_drop_overlay_open = false;
                }
                let mutation = self.session.close_split_view(win_id, keep_pane_index);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::SwapSplitPanes { pane_a, pane_b } => {
                let mutation = self.session.swap_split_panes(win_id, pane_a, pane_b);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::ResizeSplitView {
                col_ratio,
                col_ratio_2,
                row_ratio,
                commit,
            } => {
                if self
                    .session
                    .set_split_ratios(win_id, col_ratio, col_ratio_2, row_ratio)
                {
                    self.resize_window(win_id);
                    if commit {
                        self.push_ui_state(win_id);
                        if !self.session.is_window_private(win_id) {
                            self.save_session();
                        }
                    }
                }
            }
            FromUi::FocusSplitPane { pane_index } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                }
                let (changed, mutation) = self.session.focus_split_pane_index(win_id, pane_index);
                if changed {
                    self.apply_mutation(win_id, mutation);
                }
            }
            FromUi::NavigatePane { tab_id, input } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                }
                if self
                    .session
                    .window(win_id)
                    .map(|w| w.is_tab_visible(tab_id))
                    .unwrap_or(false)
                {
                    let _ = self.session.activate_tab(tab_id);
                    self.navigate_tab(win_id, tab_id, &input);
                }
            }
            _ => unreachable!("routed exclusively by ipc_handlers::handle_ui_command"),
        }
        false
    }
}
