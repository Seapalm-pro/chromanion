//! Context menu actions, link dispositions, keyboard shortcuts, and content-script IPC messages.

use crate::runtime::*;

impl BrowserRuntime {
    pub(in crate::runtime) fn handle_context_menu_action(
        &mut self,
        tab_id: u64,
        action: ContextMenuAction,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) {
        let Some((win_id, ws_id, tab_title)) = self
            .session
            .find_tab(tab_id)
            .map(|(w, ws, t)| (w, ws, t.display_title()))
        else {
            return;
        };

        match action {
            ContextMenuAction::OpenLinkInNewTab { url, background } => {
                let disp = if background {
                    LinkDisposition::BackgroundTab
                } else {
                    LinkDisposition::ForegroundTab
                };
                self.open_link_with_disposition(win_id, ws_id, tab_id, url, disp, elwt);
            }
            ContextMenuAction::OpenLinkInQuickPeek { url } => {
                self.open_quick_peek(win_id, url, Some(tab_id));
            }
            ContextMenuAction::OpenLinkInSplitView { url } => {
                let final_url =
                    upgrade_url_https_if_needed(&url, self.session.settings.https_only_mode);
                let (new_tab_id, mutation) =
                    self.session
                        .split_tab_with_new_tab(win_id, tab_id, Some(final_url));
                self.apply_mutation(win_id, mutation);
                if let Some(tid) = new_tab_id {
                    if let Some((wid, w, t)) = self.session.find_tab(tid) {
                        let tj = self.tab_to_chrome_json(wid, w, t);
                        self.bridge
                            .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                    }
                }
            }
            ContextMenuAction::OpenLinkInWorkspace { url, workspace_id } => {
                let final_url =
                    upgrade_url_https_if_needed(&url, self.session.settings.https_only_mode);
                let (new_id, mutation) =
                    self.session.open_tab(win_id, workspace_id, final_url, true);
                self.apply_mutation(win_id, mutation);
                if let Some((wid, w, t)) = self.session.find_tab(new_id) {
                    let tj = self.tab_to_chrome_json(wid, w, t);
                    self.bridge
                        .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                }
            }
            ContextMenuAction::OpenLinkInNewWorkspace { url } => {
                if self.session.is_window_private(win_id) {
                    return;
                }
                let final_url =
                    upgrade_url_https_if_needed(&url, self.session.settings.https_only_mode);
                if let Some((new_ws_id, new_tab_id, name, color, mutation)) =
                    self.session.create_workspace_with_url(win_id, final_url)
                {
                    self.apply_mutation(win_id, mutation);
                    self.bridge.broadcast_event(
                        "tabGroups.onCreated",
                        json!({
                            "group": {
                                "id": new_ws_id,
                                "title": name,
                                "color": color,
                                "collapsed": false,
                                "windowId": win_id,
                            }
                        }),
                        None,
                    );
                    if let Some((wid, w, t)) = self.session.find_tab(new_tab_id) {
                        let tj = self.tab_to_chrome_json(wid, w, t);
                        self.bridge
                            .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                    }
                }
            }
            ContextMenuAction::OpenLinkInNewWindow { url } => {
                let final_url =
                    upgrade_url_https_if_needed(&url, self.session.settings.https_only_mode);
                self.open_new_window(false, vec![final_url], true, Some(win_id), elwt);
            }
            ContextMenuAction::OpenLinkInPrivateWindow { url } => {
                let final_url =
                    upgrade_url_https_if_needed(&url, self.session.settings.https_only_mode);
                self.open_new_window(true, vec![final_url], true, Some(win_id), elwt);
            }
            ContextMenuAction::SearchSelection { query } => {
                let url = build_search_url(&query, &self.session.settings.search_engine_url);
                self.open_link_with_disposition(
                    win_id,
                    ws_id,
                    tab_id,
                    url,
                    LinkDisposition::ForegroundTab,
                    elwt,
                );
            }
            ContextMenuAction::OpenSelectionUrl { url } => {
                self.open_link_with_disposition(
                    win_id,
                    ws_id,
                    tab_id,
                    url,
                    LinkDisposition::ForegroundTab,
                    elwt,
                );
            }
            ContextMenuAction::OpenMediaInNewTab { url } => {
                self.open_link_with_disposition(
                    win_id,
                    ws_id,
                    tab_id,
                    url,
                    LinkDisposition::ForegroundTab,
                    elwt,
                );
            }
            ContextMenuAction::ToggleVideoPip => {
                self.handle_toggle_pip(win_id, Some(tab_id));
            }
            ContextMenuAction::ToggleBookmarkPage { url } => {
                if self.places.is_bookmarked(&url) {
                    let _ = self.handle_ui_command(
                        win_id,
                        FromUi::RemoveBookmarkByUrl { url },
                        elwt,
                    );
                } else {
                    let _ = self.handle_ui_command(
                        win_id,
                        FromUi::AddBookmark {
                            url,
                            title: tab_title,
                            folder: None,
                        },
                        elwt,
                    );
                }
            }
            ContextMenuAction::BookmarkLink { url, title } => {
                if !self.places.is_bookmarked(&url) {
                    let _ = self.handle_ui_command(
                        win_id,
                        FromUi::AddBookmark {
                            url,
                            title,
                            folder: None,
                        },
                        elwt,
                    );
                }
            }
            ContextMenuAction::InspectElement { x, y } => {
                self.open_or_update_devtools(
                    win_id,
                    Some(tab_id),
                    DevToolsOpenIntent::InspectPoint {
                        phys_x: x,
                        phys_y: y,
                    },
                );
            }
            ContextMenuAction::OpenScreenshotTool => {
                self.open_screenshot_tool(win_id, ScreenshotMode::Region);
            }
            ContextMenuAction::ExtensionItemClicked {
                ext_key,
                menu_item_id,
                target,
            } => {
                let click_state = self
                    .context_menus
                    .get_mut(&ext_key)
                    .and_then(|items| ExtContextMenuItem::apply_click_state(items, &menu_item_id));
                let (id_json, parent_id_json, was_checked, checked) =
                    click_state.unwrap_or_else(|| (json!(menu_item_id), None, None, None));
                if was_checked.is_some() {
                    self.sync_context_menu_shared();
                }
                let info = target.to_chrome_on_click_data(
                    id_json,
                    parent_id_json,
                    was_checked,
                    checked,
                );
                let tab_json = self
                    .session
                    .find_tab(tab_id)
                    .map(|(w, ws, t)| self.tab_to_chrome_json(w, ws, t))
                    .unwrap_or(Value::Null);
                self.bridge.broadcast_event(
                    "contextMenus.onClicked",
                    json!({
                        "info": info,
                        "tab": tab_json,
                    }),
                    Some(&ext_key),
                );
            }
        }
    }

    pub(in crate::runtime) fn open_link_with_disposition(
        &mut self,
        win_id: u64,
        ws_id: u64,
        source_tab_id: u64,
        url: String,
        disposition: LinkDisposition,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) {
        let final_url = upgrade_url_https_if_needed(&url, self.session.settings.https_only_mode);
        match disposition {
            LinkDisposition::NewWindow => {
                let is_private = self.session.is_window_private(win_id);
                let _ = self.handle_ui_command(
                    win_id,
                    FromUi::NewWindow {
                        private: is_private,
                        url: Some(final_url),
                    },
                    elwt,
                );
            }
            LinkDisposition::BackgroundTab => {
                let (new_id, mutation) =
                    self.session
                        .open_tab_after(win_id, ws_id, source_tab_id, final_url, true);
                self.apply_mutation(win_id, mutation);
                if let Some((wid, w, t)) = self.session.find_tab(new_id) {
                    let tj = self.tab_to_chrome_json(wid, w, t);
                    self.bridge
                        .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                }
            }
            LinkDisposition::ForegroundTab | LinkDisposition::Default => {
                let (new_id, mutation) =
                    self.session
                        .open_tab_after(win_id, ws_id, source_tab_id, final_url, false);
                self.apply_mutation(win_id, mutation);
                if let Some((wid, w, t)) = self.session.find_tab(new_id) {
                    let tj = self.tab_to_chrome_json(wid, w, t);
                    self.bridge
                        .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                }
            }
        }
    }

    pub(in crate::runtime) fn dispatch_shortcut_captured(
        &self,
        win_id: u64,
        chord: Option<String>,
    ) {
        self.shortcut_capture_active.store(false, Ordering::Relaxed);
        if let Some(inst) = self.windows.get(&win_id) {
            let arg = match chord {
                Some(c) => serde_json::to_string(&c).unwrap_or_else(|_| "null".to_string()),
                None => "null".to_string(),
            };
            let script = format!(
                "window.__chromanionShortcutCaptured && window.__chromanionShortcutCaptured({arg});"
            );
            let _ = inst.shell_webview.evaluate_script(&script);
        }
    }

    pub(in crate::runtime) fn dispatch_shortcut_capture_rejected(
        &self,
        win_id: u64,
        reason: &'static str,
    ) {
        if let Some(inst) = self.windows.get(&win_id) {
            let arg = serde_json::to_string(reason).unwrap_or_else(|_| "\"\"".to_string());
            let script = format!(
                "window.__chromanionShortcutCaptureHint && window.__chromanionShortcutCaptureHint({arg});"
            );
            let _ = inst.shell_webview.evaluate_script(&script);
        }
    }

    /// Returns `true` if the application should exit (no windows remain).
    pub(in crate::runtime) fn handle_shortcut_action(
        &mut self,
        win_id: u64,
        action: &str,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) -> bool {
        match action {
            "escape" => {
                if self.close_quick_peek(win_id, true) {
                    return false;
                }
                self.hide_tab_hover_preview(win_id);
                self.close_app_menu(win_id, false);
                self.close_site_info(win_id, false);
                self.close_media_hub(win_id, false);
                self.close_find_bar(win_id, true);
                self.close_screenshot_tool(win_id, true);
                self.close_extension_popup(win_id);
                false
            }
            "toggle_pip" => {
                self.handle_toggle_pip(win_id, None);
                false
            }
            "toggle_media_hub" => {
                self.toggle_media_hub(win_id, None, None);
                false
            }
            "open_screenshot" => self.handle_ui_command(
                win_id,
                FromUi::OpenScreenshotTool { mode: None },
                elwt,
            ),
            "find_in_page" => self.handle_ui_command(win_id, FromUi::OpenFindBar, elwt),
            "find_next" => self.handle_ui_command(win_id, FromUi::FindInPageNext, elwt),
            "find_previous" => self.handle_ui_command(win_id, FromUi::FindInPagePrev, elwt),
            "new_window" => self.handle_ui_command(
                win_id,
                FromUi::NewWindow {
                    private: false,
                    url: None,
                },
                elwt,
            ),
            "new_private_window" => self.handle_ui_command(
                win_id,
                FromUi::NewWindow {
                    private: true,
                    url: None,
                },
                elwt,
            ),
            "close_window" => {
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
                    false
                } else {
                    self.handle_ui_command(win_id, FromUi::CloseWindow, elwt)
                }
            }
            "reopen_closed_tab" => self.handle_ui_command(win_id, FromUi::ReopenClosedTab, elwt),
            "tab_search" => self.handle_ui_command(
                win_id,
                FromUi::OpenCommandPalette {
                    mode: Some("tabs".to_string()),
                },
                elwt,
            ),
            "command_palette" => self.handle_ui_command(
                win_id,
                FromUi::OpenCommandPalette {
                    mode: Some("all".to_string()),
                },
                elwt,
            ),
            "command_palette_commands" => self.handle_ui_command(
                win_id,
                FromUi::OpenCommandPalette {
                    mode: Some("commands".to_string()),
                },
                elwt,
            ),
            "reload" => self.handle_ui_command(win_id, FromUi::Reload, elwt),
            "hard_reload" => self.handle_ui_command(win_id, FromUi::HardReload, elwt),
            "toggle_fullscreen" => self.handle_ui_command(win_id, FromUi::ToggleFullscreen, elwt),
            "open_devtools" => self.handle_ui_command(
                win_id,
                FromUi::OpenDevTools {
                    panel: None,
                    picker: false,
                    toggle: Some(true),
                },
                elwt,
            ),
            "open_devtools_console" => self.handle_ui_command(
                win_id,
                FromUi::OpenDevTools {
                    panel: Some("console".to_string()),
                    picker: false,
                    toggle: Some(false),
                },
                elwt,
            ),
            "open_devtools_picker" => self.handle_ui_command(
                win_id,
                FromUi::OpenDevTools {
                    panel: Some("elements".to_string()),
                    picker: true,
                    toggle: Some(false),
                },
                elwt,
            ),
            "devtools_toggle_device" => {
                self.handle_ui_command(win_id, FromUi::DevToolsToggleDevice, elwt)
            }
            "print_page" => self.handle_ui_command(win_id, FromUi::PrintPage, elwt),
            "view_source" => self.handle_ui_command(win_id, FromUi::ViewPageSource, elwt),
            "toggle_mute_tab" => {
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    self.handle_ui_command(win_id, FromUi::ToggleMuteTab { tab_id: aid }, elwt)
                } else {
                    false
                }
            }
            "duplicate_tab" => {
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    self.handle_ui_command(win_id, FromUi::DuplicateTab { tab_id: aid }, elwt)
                } else {
                    false
                }
            }
            "toggle_pin_tab" => {
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    self.handle_ui_command(win_id, FromUi::TogglePinTab { tab_id: aid }, elwt)
                } else {
                    false
                }
            }
            "unload_other_tabs" => {
                self.handle_ui_command(win_id, FromUi::UnloadOtherTabs, elwt)
            }
            "open_passwords" => self.handle_ui_command(
                win_id,
                FromUi::OpenPasswords { section: None },
                elwt,
            ),
            "zoom_in" => self.handle_ui_command(win_id, FromUi::ZoomIn, elwt),
            "zoom_out" => self.handle_ui_command(win_id, FromUi::ZoomOut, elwt),
            "zoom_reset" => self.handle_ui_command(win_id, FromUi::ZoomReset, elwt),
            "go_home" => {
                self.handle_ui_command(win_id, FromUi::GoHome { background: false }, elwt)
            }
            "ext_open_popup" => self.handle_ui_command(win_id, FromUi::ExtOpenPopup, elwt),
            "ext_autofill_login" => self.handle_ui_command(win_id, FromUi::ExtAutofillLogin, elwt),
            "new_tab" => self.handle_ui_command(
                win_id,
                FromUi::NewTab {
                    url: None,
                    background: Some(false),
                },
                elwt,
            ),
            "close_tab" => {
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    self.handle_ui_command(win_id, FromUi::CloseTab { tab_id: aid }, elwt)
                } else {
                    false
                }
            }
            "focus_omnibox" => {
                self.close_extension_popup(win_id);
                if let Some(inst) = self.windows.get(&win_id) {
                    if !self.headless {
                        let _ = inst.shell_webview.focus();
                    }
                    let _ = inst.shell_webview.evaluate_script(
                        "window.__chromanionFocusOmnibox && window.__chromanionFocusOmnibox();",
                    );
                }
                false
            }
            "focus_omnibox_search" => {
                self.close_extension_popup(win_id);
                if let Some(inst) = self.windows.get(&win_id) {
                    if !self.headless {
                        let _ = inst.shell_webview.focus();
                    }
                    let _ = inst.shell_webview.evaluate_script(
                        "window.__chromanionFocusOmniboxSearch && window.__chromanionFocusOmniboxSearch();",
                    );
                }
                false
            }
            "toggle_sidebar" => {
                self.handle_ui_command(win_id, FromUi::ToggleSidebarCollapsed, elwt)
            }
            "toggle_bookmarks_bar" => {
                let next = !self.session.settings.show_bookmarks_bar;
                self.handle_ui_command(win_id, FromUi::SetShowBookmarksBar { show: next }, elwt)
            }
            "toggle_split_view" => self.handle_ui_command(win_id, FromUi::ToggleSplitView, elwt),
            "swap_split_panes" => self.handle_ui_command(
                win_id,
                FromUi::SwapSplitPanes {
                    pane_a: None,
                    pane_b: None,
                },
                elwt,
            ),
            "bookmark_current" => {
                self.close_extension_popup(win_id);
                if let Some(inst) = self.windows.get(&win_id) {
                    if !self.headless {
                        let _ = inst.shell_webview.focus();
                    }
                    let _ = inst.shell_webview.evaluate_script(
                        "window.__chromanionBookmarkCurrent && window.__chromanionBookmarkCurrent();",
                    );
                }
                false
            }
            "open_bookmarks" => self.handle_ui_command(win_id, FromUi::OpenBookmarks, elwt),
            "open_history" => self.handle_ui_command(win_id, FromUi::OpenHistory, elwt),
            "open_downloads" => self.handle_ui_command(win_id, FromUi::OpenDownloads, elwt),
            "open_task_manager" => self.handle_ui_command(win_id, FromUi::OpenTaskManager, elwt),
            "open_clear_browsing_data" => {
                self.handle_ui_command(win_id, FromUi::OpenClearBrowsingData, elwt)
            }
            "open_settings" => self.handle_ui_command(
                win_id,
                FromUi::OpenSettings {
                    section: Some("resources".to_string()),
                },
                elwt,
            ),
            "next_tab" => self.handle_ui_command(win_id, FromUi::NextTab, elwt),
            "prev_tab" => self.handle_ui_command(win_id, FromUi::PrevTab, elwt),
            "move_tab_prev" => {
                self.handle_ui_command(win_id, FromUi::MoveActiveTab { delta: -1 }, elwt)
            }
            "move_tab_next" => {
                self.handle_ui_command(win_id, FromUi::MoveActiveTab { delta: 1 }, elwt)
            }
            "tab_1" => self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 0 }, elwt),
            "tab_2" => self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 1 }, elwt),
            "tab_3" => self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 2 }, elwt),
            "tab_4" => self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 3 }, elwt),
            "tab_5" => self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 4 }, elwt),
            "tab_6" => self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 5 }, elwt),
            "tab_7" => self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 6 }, elwt),
            "tab_8" => self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 7 }, elwt),
            "tab_last" => {
                self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 8 }, elwt)
            }
            "back" => self.handle_ui_command(win_id, FromUi::Back, elwt),
            "forward" => self.handle_ui_command(win_id, FromUi::Forward, elwt),
            _ => false,
        }
    }

    /// Returns `true` if the application should exit (no windows remain).
    pub(in crate::runtime) fn handle_content_message(
        &mut self,
        tab_id: u64,
        body: &str,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) -> bool {
        let Ok(msg) = serde_json::from_str::<FromContent>(body) else {
            return false;
        };
        let Some((win_id, ws_id, _)) = self.session.find_tab(tab_id) else {
            return false;
        };
        match msg {
            FromContent::OpenBackgroundLink { url } => {
                self.open_link_with_disposition(
                    win_id,
                    ws_id,
                    tab_id,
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
                self.open_link_with_disposition(win_id, ws_id, tab_id, url, disp, elwt);
                false
            }
            FromContent::QuickPeekLink { url } => {
                self.open_quick_peek(win_id, url, Some(tab_id));
                false
            }
            FromContent::Shortcut { action } => self.handle_shortcut_action(win_id, &action, elwt),
            FromContent::FocusTab => {
                let switch_idx = self.session.window(win_id).and_then(|w| {
                    let sv = w.active_split()?;
                    if w.active_tab_id() == Some(tab_id) {
                        return None;
                    }
                    sv.pane_index_of(tab_id)
                });
                if let Some(pane_index) = switch_idx {
                    let (changed, mutation) =
                        self.session.focus_split_pane_index(win_id, pane_index);
                    if changed {
                        self.close_app_menu(win_id, false);
                        self.close_site_info(win_id, false);
                        self.close_media_hub(win_id, false);
                        self.close_find_bar(win_id, false);
                        self.close_screenshot_tool(win_id, false);
                        self.close_extension_popup(win_id);
                        self.sync_side_panel_for_active_tab(win_id);
                        self.push_ui_state(win_id);
                        self.bridge.broadcast_event(
                            "tabs.onActivated",
                            json!({ "tabId": tab_id, "windowId": win_id }),
                            None,
                        );
                        if mutation.dirty {
                            self.save_session();
                        }
                    }
                }
                false
            }
            FromContent::StoreSync { url } => {
                let verified_origin = self
                    .windows
                    .get(&win_id)
                    .and_then(|inst| inst.tab_webviews.get(&tab_id))
                    .and_then(|wv| wv.url().ok())
                    .or_else(|| self.session.find_tab(tab_id).map(|(_, _, t)| t.url.clone()))
                    .map(|u| is_chrome_web_store_url(&u))
                    .unwrap_or(false);
                if verified_origin {
                    if is_chrome_web_store_url(&url) {
                        if let Some((wid, true)) = self.session.update_tab_url(tab_id, url.clone())
                        {
                            self.record_tab_visit(tab_id, &url);
                            if !self.session.is_window_private(wid) {
                                self.save_session();
                            }
                            self.broadcast_tab_updated(tab_id, json!({ "url": url }));
                            self.push_ui_state(wid);
                        }
                    }
                    self.sync_chrome_web_store_tab(win_id, tab_id);
                }
                false
            }
            FromContent::StoreInstall { ext_id } => {
                let verified_origin = !self.session.is_window_private(win_id)
                    && self
                        .windows
                        .get(&win_id)
                        .and_then(|inst| inst.tab_webviews.get(&tab_id))
                        .and_then(|wv| wv.url().ok())
                        .or_else(|| self.session.find_tab(tab_id).map(|(_, _, t)| t.url.clone()))
                        .map(|u| is_chrome_web_store_url(&u))
                        .unwrap_or(false);
                if verified_origin {
                    if let Some(clean_id) = extract_store_id(&ext_id) {
                        if clean_id.eq_ignore_ascii_case(ext_id.trim()) {
                            self.start_store_install(clean_id);
                        }
                    }
                }
                false
            }
            FromContent::StoreRemove { ext_id } => {
                let verified_origin = !self.session.is_window_private(win_id)
                    && self
                        .windows
                        .get(&win_id)
                        .and_then(|inst| inst.tab_webviews.get(&tab_id))
                        .and_then(|wv| wv.url().ok())
                        .or_else(|| self.session.find_tab(tab_id).map(|(_, _, t)| t.url.clone()))
                        .map(|u| is_chrome_web_store_url(&u))
                        .unwrap_or(false);
                if verified_origin {
                    if let Some(clean_id) = extract_store_id(&ext_id) {
                        if clean_id.eq_ignore_ascii_case(ext_id.trim()) {
                            self.remove_extension_by_key(&clean_id);
                        }
                    }
                }
                false
            }
            FromContent::FindResult {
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
                false
            }
            FromContent::AdblockScriptletBlocked { host, kind, count } => {
                let effective_host = if host.trim().is_empty() {
                    self.session
                        .find_tab(tab_id)
                        .and_then(|(_, _, t)| normalize_site_domain(&t.url))
                        .unwrap_or_else(|| "youtube.com".to_string())
                } else {
                    host
                };
                let effective_kind = if kind.trim().is_empty() {
                    "video-ad".to_string()
                } else {
                    kind
                };
                self.adblock
                    .record_scriptlet_blocked(tab_id, &effective_host, &effective_kind, count);
                self.push_ui_state(win_id);
                false
            }
            FromContent::MediaState {
                has_media,
                has_video,
                is_playing,
                in_pip,
                can_pip,
                title,
                artist,
                album,
                artwork_url,
                current_time,
                duration,
                is_live,
                can_seek,
                can_prev,
                can_next,
            } => {
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                let safe_time = if current_time.is_finite() && current_time >= 0.0 {
                    current_time
                } else {
                    0.0
                };
                let safe_dur = if duration.is_finite() && duration > 0.0 {
                    duration
                } else {
                    0.0
                };
                let st = TabMediaState {
                    has_media,
                    has_video,
                    is_playing,
                    in_pip,
                    can_pip,
                    title: TabMediaState::sanitize_text(&title),
                    artist: TabMediaState::sanitize_text(&artist),
                    album: TabMediaState::sanitize_text(&album),
                    artwork_url: sanitize_artwork_url(&artwork_url),
                    current_time: safe_time,
                    duration: safe_dur,
                    is_live,
                    can_seek: can_seek && safe_dur > 0.0 && !is_live,
                    can_prev,
                    can_next,
                    updated_at_ms: now_ms,
                };
                self.handle_tab_media_state_update(tab_id, st);
                false
            }
            FromContent::PasswordSubmitted {
                url,
                title,
                username,
                password,
            } => {
                if !self.session.is_window_private(win_id)
                    && self.session.settings.enable_native_password_save
                    && !password.is_empty()
                {
                    let verified_url = self
                        .windows
                        .get(&win_id)
                        .and_then(|inst| inst.tab_webviews.get(&tab_id))
                        .and_then(|wv| wv.url().ok())
                        .unwrap_or_else(|| url.clone());
                    let use_url = if normalize_credential_url(&verified_url).is_some() {
                        verified_url
                    } else {
                        url
                    };
                    match self
                        .passwords
                        .classify_submission(&use_url, &username, &password)
                    {
                        SubmissionStatus::OfferSave { origin, domain } => {
                            if let Some(inst) = self.windows.get_mut(&win_id) {
                                inst.pending_password_save = Some(PendingPasswordSave {
                                    tab_id,
                                    origin,
                                    domain: domain.clone(),
                                    url: use_url,
                                    title: if title.trim().is_empty() {
                                        domain
                                    } else {
                                        title
                                    },
                                    username: username.trim().to_string(),
                                    password,
                                    is_update: false,
                                    existing_id: None,
                                });
                            }
                            self.push_ui_state(win_id);
                        }
                        SubmissionStatus::OfferUpdate {
                            existing_id,
                            origin,
                            domain,
                        } => {
                            if let Some(inst) = self.windows.get_mut(&win_id) {
                                inst.pending_password_save = Some(PendingPasswordSave {
                                    tab_id,
                                    origin,
                                    domain: domain.clone(),
                                    url: use_url,
                                    title: if title.trim().is_empty() {
                                        domain
                                    } else {
                                        title
                                    },
                                    username: username.trim().to_string(),
                                    password,
                                    is_update: true,
                                    existing_id: Some(existing_id),
                                });
                            }
                            self.push_ui_state(win_id);
                        }
                        SubmissionStatus::AlreadyMatches(existing_id) => {
                            if self.passwords.mark_entry_used(existing_id) {
                                self.save_passwords();
                            }
                        }
                        SubmissionStatus::Ignore => {}
                    }
                }
                false
            }
        }
    }
}
