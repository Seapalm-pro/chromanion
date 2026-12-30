//! Window lifecycle, shell WebView creation, resizing, theming, minimize/restore, and external launches.

use super::*;

impl BrowserRuntime {
    pub(in crate::runtime) fn target_window_id(&self) -> Option<u64> {
        self.last_focused_window_id
            .filter(|id| self.windows.contains_key(id))
            .or_else(|| {
                if self.windows.contains_key(&self.session.active_window_id) {
                    Some(self.session.active_window_id)
                } else {
                    self.session
                        .windows
                        .iter()
                        .find(|w| !w.is_private && self.windows.contains_key(&w.id))
                        .or_else(|| {
                            self.session
                                .windows
                                .iter()
                                .find(|w| self.windows.contains_key(&w.id))
                        })
                        .map(|w| w.id)
                }
            })
    }

    pub(in crate::runtime) fn any_normal_shell_webview(&self) -> Option<&WebView> {
        self.windows
            .values()
            .find(|w| !w.is_private)
            .map(|w| &w.shell_webview)
    }

    pub(in crate::runtime) fn any_private_shell_webview(&self) -> Option<&WebView> {
        self.windows
            .values()
            .find(|w| w.is_private)
            .map(|w| &w.shell_webview)
    }

    pub(in crate::runtime) fn effective_tao_theme(&self, is_private: bool) -> TaoTheme {
        if is_private {
            return TaoTheme::Dark;
        }
        match self.session.settings.theme {
            ThemePreference::System => {
                if self.system_dark {
                    TaoTheme::Dark
                } else {
                    TaoTheme::Light
                }
            }
            ThemePreference::Dark => TaoTheme::Dark,
            ThemePreference::Light => TaoTheme::Light,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::runtime) fn create_shell_webview(
        web_context: &mut WebContext,
        #[cfg(target_os = "windows")] shared_env: Option<&ICoreWebView2Environment>,
        window: &Window,
        win_id: u64,
        is_private: bool,
        is_dark: bool,
        focused: bool,
        proxy: EventLoopProxy<UserEvent>,
        ext_manager: Arc<RwLock<ExtensionManager>>,
        favicons: Arc<RwLock<FaviconStore>>,
        tab_previews: Arc<RwLock<HashMap<u64, (u64, Instant, Vec<u8>)>>>,
        browser_shortcuts: BrowserShortcutMap,
        ext_shortcuts: ExtShortcutMap,
        shortcut_capture_active: Arc<AtomicBool>,
        data_dir: PathBuf,
    ) -> wry::Result<WebView> {
        let shell_rect = {
            let phys = window.inner_size();
            let logical: LogicalSize<f64> = phys.to_logical(window.scale_factor());
            Rect {
                position: WryLogicalPosition::new(0.0, 0.0).into(),
                size: WryLogicalSize::new(logical.width.max(320.0), logical.height.max(240.0))
                    .into(),
            }
        };

        let shell_url = if cfg!(target_os = "windows") {
            "http://chromanion-ui.localhost/index.html"
        } else {
            "chromanion-ui://localhost/index.html"
        };

        let bg_rgba = if is_private {
            (17, 16, 23, 255)
        } else if is_dark {
            (17, 18, 21, 255)
        } else {
            (244, 244, 246, 255)
        };

        let accel_proxy = proxy.clone();
        let shell_builder = WebViewBuilder::new_with_web_context(web_context)
            .with_incognito(is_private)
            .with_background_color(bg_rgba)
            .with_focused(focused)
            .with_custom_protocol("chromanion-ui".into(), move |_id, req| {
                let path = req.uri().path();
                if path == "/logo.png" {
                    Response::builder()
                        .header(CONTENT_TYPE, "image/png")
                        .body(Cow::Borrowed(LOGO_PNG))
                        .unwrap()
                } else if let Some(wp_id) = path
                    .strip_prefix("/wallpapers/")
                    .and_then(|s| s.strip_suffix(".webp"))
                {
                    if is_private {
                        Response::builder()
                            .status(404)
                            .body(Cow::Borrowed(&[] as &[u8]))
                            .unwrap()
                    } else if let Some((_, bytes)) =
                        BUILTIN_WALLPAPERS.iter().find(|(id, _)| *id == wp_id)
                    {
                        Response::builder()
                            .header(CONTENT_TYPE, "image/webp")
                            .header("Cache-Control", "public, max-age=31536000, immutable")
                            .body(Cow::Borrowed(*bytes))
                            .unwrap()
                    } else {
                        Response::builder()
                            .status(404)
                            .body(Cow::Borrowed(&[] as &[u8]))
                            .unwrap()
                    }
                } else if path == "/newtab-wallpaper" {
                    if is_private {
                        Response::builder()
                            .status(404)
                            .body(Cow::Borrowed(&[] as &[u8]))
                            .unwrap()
                    } else if let Some((mime, bytes)) = read_custom_wallpaper_file(&data_dir) {
                        Response::builder()
                            .header(CONTENT_TYPE, mime)
                            .header("Cache-Control", "private, max-age=3600")
                            .body(Cow::Owned(bytes))
                            .unwrap()
                    } else {
                        Response::builder()
                            .status(404)
                            .body(Cow::Borrowed(&[] as &[u8]))
                            .unwrap()
                    }
                } else if let Some(fav_key) = path.strip_prefix("/favicon/") {
                    let fav_opt = favicons
                        .read()
                        .ok()
                        .and_then(|store| store.read_favicon(fav_key, is_private));
                    if let Some((mime, bytes)) = fav_opt {
                        Response::builder()
                            .header(CONTENT_TYPE, mime)
                            .header("Cache-Control", "public, max-age=86400")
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
                        tab_previews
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
                } else if let Some(ext_key) = path.strip_prefix("/ext-icon/") {
                    let bytes_opt = ext_manager
                        .read()
                        .ok()
                        .and_then(|m| m.read_icon_bytes(ext_key));
                    if let Some((mime, bytes)) = bytes_opt {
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
                } else {
                    Response::builder()
                        .header(CONTENT_TYPE, "text/html; charset=utf-8")
                        .body(Cow::Borrowed(SHELL_HTML.as_bytes()))
                        .unwrap()
                }
            })
            .with_url(shell_url)
            .with_bounds(shell_rect)
            .with_ipc_handler(move |req| {
                let _ = proxy.send_event(UserEvent::UiMessage {
                    win_id,
                    body: req.into_body(),
                });
            });

        #[cfg(target_os = "windows")]
        let shell_builder = apply_shared_webview2_env(shell_builder, shared_env);

        let wv = shell_builder.build_as_child(window)?;
        if let Err(err) = attach_webview2_accelerator_handler(
            &wv,
            browser_shortcuts,
            ext_shortcuts,
            shortcut_capture_active,
            move |event| {
                let _ = accel_proxy.send_event(UserEvent::WindowAccelerator { win_id, event });
            },
        ) {
            eprintln!("[chromanion] failed to attach accelerator handler for shell {win_id}: {err}");
        }
        Ok(wv)
    }

    /// Creates the OS window + shell WebView for an existing `WindowState` entry in `self.session`.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::runtime) fn spawn_window_instance(
        &mut self,
        win_id: u64,
        elwt: &EventLoopWindowTarget<UserEvent>,
        focus_on_create: bool,
        start_minimized: bool,
        runtime_created: bool,
        spawn_pos: WindowSpawnPos,
        initial_logical_size: Option<(f64, f64)>,
    ) -> wry::Result<()> {
        let is_private = self.session.is_window_private(win_id);
        let initial_theme = self.effective_tao_theme(is_private);
        let initial_title = if is_private {
            "Chromanion (Navigation privée)"
        } else {
            "Chromanion"
        };
        let (init_w, init_h) = initial_logical_size
            .map(|(w, h)| (w.clamp(680.0, 2400.0), h.clamp(460.0, 1600.0)))
            .unwrap_or((1280.0, 820.0));

        let mut wb = WindowBuilder::new()
            .with_title(initial_title)
            .with_decorations(false)
            .with_inner_size(LogicalSize::new(init_w, init_h))
            .with_min_inner_size(LogicalSize::new(640.0, 420.0))
            .with_visible(!start_minimized && !self.headless)
            .with_focused(focus_on_create && !start_minimized && !self.headless)
            .with_theme(Some(initial_theme));

        #[cfg(target_os = "windows")]
        {
            wb = wb
                .with_undecorated_shadow(!self.headless)
                .with_window_classname("ChromanionWindow")
                .with_window_icon(self.app_icon_small.clone())
                .with_taskbar_icon(self.app_icon_big.clone());
            if self.headless {
                wb = wb.with_skip_taskbar(true);
            }
        }

        match spawn_pos {
            WindowSpawnPos::Default => {}
            WindowSpawnPos::CascadeFrom(px, py) => {
                wb = wb.with_position(PhysicalPosition::new(px + 28, py + 28));
            }
            WindowSpawnPos::ExactPhysical(px, py) => {
                wb = wb.with_position(PhysicalPosition::new(px, py));
            }
        }

        let window = wb
            .build(elwt)
            .expect("Failed to create Chromanion window");

        #[cfg(target_os = "windows")]
        apply_windows_class_icons(&window);

        if !self.headless {
            if start_minimized {
                window.set_minimized(true);
                window.set_visible(true);
            } else if runtime_created && focus_on_create {
                window.set_focus();
            }
        }

        let initial_minimized = if self.headless {
            start_minimized
        } else {
            start_minimized || window.is_minimized()
        };
        let initial_maximized = if self.headless {
            false
        } else {
            window.is_maximized()
        };
        let initial_focused = if self.headless {
            focus_on_create && !start_minimized && !initial_minimized
        } else if runtime_created {
            focus_on_create && !initial_minimized
        } else {
            focus_on_create && !start_minimized && !initial_minimized && window.is_focused()
        };

        let shell_webview = Self::create_shell_webview(
            &mut self.web_context,
            #[cfg(target_os = "windows")]
            self.shared_webview2_env.as_ref(),
            &window,
            win_id,
            is_private,
            matches!(initial_theme, TaoTheme::Dark),
            focus_on_create && !start_minimized && !self.headless,
            self.proxy.clone(),
            Arc::clone(&self.ext_manager),
            Arc::clone(&self.favicons),
            Arc::clone(&self.tab_previews),
            Arc::clone(&self.browser_shortcuts),
            Arc::clone(&self.ext_shortcuts),
            Arc::clone(&self.shortcut_capture_active),
            self.data_dir.clone(),
        )?;

        #[cfg(target_os = "windows")]
        if self.shared_webview2_env.is_none() {
            self.shared_webview2_env = Some(shell_webview.environment());
        }
        apply_reputation_checking_setting(&shell_webview, self.session.settings.smartscreen_enabled);

        let tao_id = window.id();
        self.tao_to_win.insert(tao_id, win_id);
        self.windows.insert(
            win_id,
            WindowInstance {
                tao_id,
                is_private,
                window,
                shell_webview,
                menu_webview: None,
                menu_open: false,
                menu_height: APP_MENU_DEFAULT_HEIGHT,
                menu_opened_at: None,
                menu_blur_closed_at: None,
                menu_closed_at: None,
                site_info_webview: None,
                site_info_open: false,
                site_info_height: SITE_INFO_DEFAULT_HEIGHT,
                site_info_anchor_x: None,
                site_info_anchor_y: None,
                site_info_opened_at: None,
                site_info_blur_closed_at: None,
                site_info_closed_at: None,
                site_info_security: None,
                site_info_cookies: None,
                site_info_cookies_loading: false,
                site_info_profile_perms: Vec::new(),
                site_info_status: None,
                site_info_initial_tab: None,
                media_hub_webview: None,
                media_hub_open: false,
                media_hub_height: MEDIA_HUB_DEFAULT_HEIGHT,
                media_hub_anchor_x: None,
                media_hub_anchor_y: None,
                media_hub_opened_at: None,
                media_hub_blur_closed_at: None,
                media_hub_closed_at: None,
                media_hub_status: None,
                tab_preview_webview: None,
                tab_preview_open: false,
                tab_preview_tab_id: None,
                tab_preview_anchor: None,
                tab_preview_closed_at: None,
                find_bar_webview: None,
                find_bar_open: false,
                find_bar_tab_id: None,
                find_bar_closed_at: None,
                find_bar_query: String::new(),
                find_bar_case_sensitive: false,
                find_bar_whole_word: false,
                find_bar_active_match: 0,
                find_bar_match_count: 0,
                find_bar_pending: false,
                find_bar_seq: 0,
                tab_find_sessions: HashMap::new(),
                tab_find_fallback_used: HashSet::new(),
                screenshot_webview: None,
                screenshot_open: false,
                screenshot_tab_id: None,
                screenshot_is_internal: false,
                screenshot_mode: ScreenshotMode::Region,
                screenshot_closed_at: None,
                screenshot_req_seq: 0,
                screenshot_backdrop_seq: 0,
                screenshot_backdrop_dims: (0, 0),
                screenshot_backdrop_dpi: 1.0,
                screenshot_backdrop_bytes: Arc::new(RwLock::new(Vec::new())),
                screenshot_fullpage_seq: 0,
                screenshot_fullpage_loading: false,
                screenshot_fullpage_dims: (0, 0),
                screenshot_fullpage_error: None,
                screenshot_fullpage_bytes: Arc::new(RwLock::new(Vec::new())),
                screenshot_busy: false,
                screenshot_status: None,
                screenshot_status_seq: 0,
                quick_peek: None,
                quick_peek_seq: 0,
                sidebar_hover_expanded: false,
                private_site_permissions: if is_private {
                    Some(Arc::new(RwLock::new(SitePermissionsStore::default())))
                } else {
                    None
                },
                popup_webview: None,
                popup_size: (POPUP_WIDTH, POPUP_HEIGHT),
                side_panel: None,
                devtools: None,
                devtools_req_seq: 0,
                autocomplete_seq: 0,
                tab_webviews: HashMap::new(),
                overlay_open: false,
                split_drop_overlay_open: false,
                window_focused: initial_focused,
                window_minimized: initial_minimized,
                window_maximized: initial_maximized,
                window_fullscreen: false,
                blocked_popup_url: None,
                pending_password_save: None,
                has_ever_focused: initial_focused,
            },
        );

        if initial_focused {
            self.last_focused_window_id = Some(win_id);
            if !is_private {
                self.session.active_window_id = win_id;
            }
        }

        if !is_private {
            if let Some(inst) = self.windows.get(&win_id) {
                apply_profile_privacy_settings(
                    &inst.shell_webview,
                    &self.session.settings,
                    self.system_dark,
                );
            }
            self.ensure_extensions_loaded_into_webview2();
        } else {
            self.sync_private_extensions_in_webview2();
        }

        // Start loading the active external tab right away when focused & no enabled extensions
        // need an async AddBrowserExtension head-start, overlapping tab load with shell.html parse.
        let has_enabled_exts = self
            .ext_manager
            .read()
            .map(|m| m.extensions.iter().any(|e| e.enabled))
            .unwrap_or(false);
        if initial_focused && !initial_minimized && !has_enabled_exts {
            self.sync_active_webview(win_id);
        }

        Ok(())
    }

    pub(in crate::runtime) fn open_new_window(
        &mut self,
        is_private: bool,
        initial_urls: Vec<String>,
        focused: bool,
        parent_win_id: Option<u64>,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) -> Option<u64> {
        let spawn_pos = parent_win_id
            .and_then(|pid| self.windows.get(&pid))
            .and_then(|w| w.window.outer_position().ok())
            .map(|p| WindowSpawnPos::CascadeFrom(p.x, p.y))
            .unwrap_or(WindowSpawnPos::Default);

        let (win_id, mutation) = self.session.create_window(is_private, initial_urls);
        if let Err(err) =
            self.spawn_window_instance(win_id, elwt, focused, false, true, spawn_pos, None)
        {
            eprintln!("[chromanion] failed to open new window: {err}");
            let _ = self.session.close_window(win_id);
            return None;
        }

        self.sync_active_webview(win_id);
        if mutation.dirty {
            self.save_session();
        }
        self.push_ui_state_all();

        let win_json = self.window_chrome_json(win_id, true);
        self.bridge
            .broadcast_event("windows.onCreated", json!({ "window": win_json }), None);
        if let Some(win_state) = self.session.window(win_id) {
            for ws in &win_state.workspaces {
                for tab in &ws.tabs {
                    let tj = self.tab_to_chrome_json(win_id, ws.id, tab);
                    self.bridge
                        .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                }
            }
        }

        Some(win_id)
    }

    pub(in crate::runtime) fn close_window(&mut self, win_id: u64) -> bool {
        let is_private = self.session.is_window_private(win_id);
        let is_last_normal = !is_private && self.session.normal_window_count() == 1;

        // Clear local history on exit if requested when closing the last normal window.
        if is_last_normal && self.session.settings.clear_on_exit_history {
            self.places.clear_history(ClearHistoryRange::All);
            self.save_history();
        }

        // If cookies/cache should be cleared on exit, run WebView2 async clear while hidden,
        // then finish closing once `UserEvent::ExitClearComplete` fires.
        if is_last_normal
            && (self.session.settings.clear_on_exit_cookies
                || self.session.settings.clear_on_exit_cache)
        {
            if let Some(inst) = self.windows.get(&win_id) {
                let cookies = self.session.settings.clear_on_exit_cookies;
                let cache = self.session.settings.clear_on_exit_cache;
                let proxy = self.proxy.clone();
                if matches!(
                    clear_webview2_browsing_data(
                        &inst.shell_webview,
                        cookies,
                        cache,
                        false,
                        false,
                        ClearHistoryRange::All,
                        move |_| {
                            let _ = proxy.send_event(UserEvent::ExitClearComplete { win_id });
                        },
                    ),
                    Ok(true)
                ) {
                    self.save_session();
                    inst.window.set_visible(false);
                    return false;
                }
            }
        }

        self.close_window_immediate(win_id)
    }

    pub(in crate::runtime) fn close_window_immediate(&mut self, win_id: u64) -> bool {
        if let Some(drag) = &self.active_tab_drag {
            if drag.src_win_id == win_id || drag.hovered_win_id == Some(win_id) {
                self.cancel_active_tab_drag();
            }
        }
        let is_private = self.session.is_window_private(win_id);
        let is_last_normal = !is_private && self.session.normal_window_count() == 1;

        // Preserve the user's last normal window in session.json before dropping it!
        if is_last_normal {
            self.flush_dirty_persistence();
            self.save_session();
        }

        let removed_tabs = match self.session.close_window(win_id) {
            Some((_, m)) => m.destroy_webviews,
            None => Vec::new(),
        };

        if let Some(mut inst) = self.windows.remove(&win_id) {
            self.tao_to_win.remove(&inst.tao_id);
            if let Some(mwv) = inst.menu_webview.take() {
                let _ = mwv.set_visible(false);
                drop(mwv);
            }
            if let Some(mh_wv) = inst.media_hub_webview.take() {
                let _ = mh_wv.set_visible(false);
                drop(mh_wv);
            }
            if let Some(fwv) = inst.find_bar_webview.take() {
                let _ = fwv.set_visible(false);
                drop(fwv);
            }
            if let Some(swv) = inst.screenshot_webview.take() {
                let _ = swv.set_visible(false);
                drop(swv);
            }
            if let Some(qp) = inst.quick_peek.take() {
                let _ = qp.webview.set_visible(false);
                drop(qp.webview);
            }
            inst.tab_find_sessions.clear();
            inst.tab_find_fallback_used.clear();
            if let Some((_, pwv)) = inst.popup_webview.take() {
                let _ = pwv.set_visible(false);
                drop(pwv);
            }
            if let Some(sp) = inst.side_panel.take() {
                let _ = sp.webview.set_visible(false);
                drop(sp.webview);
            }
            if let Some(dt) = inst.devtools.take() {
                let _ = dt.webview.set_visible(false);
                drop(dt.webview);
            }
            for (_, wv) in inst.tab_webviews.drain() {
                let _ = wv.set_visible(false);
                drop(wv);
            }
            let _ = inst.shell_webview.set_visible(false);
            drop(inst.shell_webview);
            drop(inst.window);
        }

        if self.last_focused_window_id == Some(win_id) {
            self.last_focused_window_id = self.target_window_id();
        }

        // If other normal windows remain, update session.json so the closed one stays closed.
        if !is_private && !is_last_normal {
            self.save_session();
        }

        // Purge ephemeral private download entries, in-memory favicons, & private ext IDs once last private window closes.
        if is_private && self.session.private_window_count() == 0 {
            self.downloads.items.retain(|d| !d.is_private);
            self.private_ext_wv2_ids.clear();
            if let Ok(mut favs) = self.favicons.write() {
                favs.clear_private();
            }
        }

        for tid in removed_tabs {
            self.bridge.broadcast_event(
                "tabs.onRemoved",
                json!({ "tabId": tid, "windowId": win_id, "isWindowClosing": true }),
                None,
            );
        }
        self.bridge
            .broadcast_event("windows.onRemoved", json!({ "windowId": win_id }), None);

        self.push_ui_state_all();
        self.windows.is_empty()
    }

    pub(in crate::runtime) fn focus_window(&mut self, win_id: u64) {
        let headless = self.headless;
        if let Some(inst) = self.windows.get_mut(&win_id) {
            if !headless {
                inst.window.set_minimized(false);
                inst.window.set_visible(true);
                #[cfg(target_os = "windows")]
                bring_hwnd_to_foreground(inst.window.hwnd());
                inst.window.set_focus();
            }
            inst.window_minimized = false;
            inst.window_focused = true;
            inst.has_ever_focused = true;
            let is_private = inst.is_private;
            self.last_focused_window_id = Some(win_id);
            if !is_private {
                self.session.active_window_id = win_id;
            }
            self.sync_active_webview(win_id);
            self.push_ui_state(win_id);
        }
    }

    /// Handles a launch forwarded from a secondary process over the single-instance Named Pipe
    /// (e.g. clicking a link in Discord/Outlook/VS Code or double-clicking a local `.html`/`.pdf`).
    pub(in crate::runtime) fn handle_external_launch(
        &mut self,
        req: ExternalLaunchRequest,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) {
        let https_only = self.session.settings.https_only_mode;
        let urls: Vec<String> = req
            .urls
            .into_iter()
            .filter(|u| !u.trim().is_empty())
            .map(|u| upgrade_url_https_if_needed(&u, https_only))
            .collect();
        let should_focus = req.activate && !req.start_minimized;

        if req.private {
            let existing_private = if req.new_window {
                None
            } else {
                self.last_focused_window_id
                    .filter(|id| {
                        self.windows.contains_key(id) && self.session.is_window_private(*id)
                    })
                    .or_else(|| {
                        self.session
                            .windows
                            .iter()
                            .find(|w| w.is_private && self.windows.contains_key(&w.id))
                            .map(|w| w.id)
                    })
            };

            if let Some(win_id) = existing_private {
                self.open_external_urls_in_window(win_id, urls, should_focus);
            } else {
                let initial_urls = if urls.is_empty() {
                    vec![NEWTAB_URL.to_string()]
                } else {
                    urls
                };
                self.open_new_window(true, initial_urls, should_focus, self.target_window_id(), elwt);
            }
            return;
        }

        if req.new_window {
            let initial_urls = if urls.is_empty() {
                vec![NEWTAB_URL.to_string()]
            } else {
                urls
            };
            self.open_new_window(
                false,
                initial_urls,
                should_focus,
                self.target_window_id(),
                elwt,
            );
            return;
        }

        let target_normal = self
            .last_focused_window_id
            .filter(|id| self.windows.contains_key(id) && !self.session.is_window_private(*id))
            .or_else(|| {
                let aid = self.session.active_window_id;
                if self.windows.contains_key(&aid) && !self.session.is_window_private(aid) {
                    Some(aid)
                } else {
                    None
                }
            })
            .or_else(|| {
                self.session
                    .windows
                    .iter()
                    .find(|w| !w.is_private && self.windows.contains_key(&w.id))
                    .map(|w| w.id)
            });

        if let Some(win_id) = target_normal {
            self.open_external_urls_in_window(win_id, urls, should_focus);
        } else {
            let initial_urls = if urls.is_empty() {
                vec![NEWTAB_URL.to_string()]
            } else {
                urls
            };
            self.open_new_window(
                false,
                initial_urls,
                should_focus,
                self.target_window_id(),
                elwt,
            );
        }
    }

    pub(in crate::runtime) fn open_external_urls_in_window(
        &mut self,
        win_id: u64,
        urls: Vec<String>,
        should_focus: bool,
    ) {
        let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id) else {
            return;
        };
        let is_private = self.session.is_window_private(win_id);

        if !urls.is_empty() {
            let mut created_ids: Vec<u64> = Vec::new();
            let mut active_changed = false;

            // If the active workspace only holds a solitary untouched New Tab, replace it
            // with the first external URL instead of leaving an empty New Tab behind.
            let solitary_newtab_id = self
                .session
                .window(win_id)
                .and_then(|w| w.active_workspace())
                .and_then(|ws| {
                    if ws.tabs.len() == 1 && ws.tabs[0].url == NEWTAB_URL {
                        Some(ws.tabs[0].id)
                    } else {
                        None
                    }
                });

            for (idx, url) in urls.into_iter().enumerate() {
                if idx == 0 {
                    if let Some(reuse_id) = solitary_newtab_id {
                        if let Some(ws) = self
                            .session
                            .window_mut(win_id)
                            .and_then(|w| w.active_workspace_mut())
                        {
                            ws.tabs[0] = Tab::from_url(reuse_id, url.clone(), false);
                            ws.active_tab_id = Some(reuse_id);
                            active_changed = true;
                        }
                        self.broadcast_tab_updated(reuse_id, json!({ "url": url }));
                        continue;
                    }
                    let (new_id, mut m) = self.session.open_tab(win_id, ws_id, url, false);
                    created_ids.push(new_id);
                    active_changed |= m.active_tab_changed;
                    m.dirty = false;
                } else {
                    // Additional URLs stay strictly Deferred in the background until clicked.
                    let (new_id, _m) = self.session.open_tab(win_id, ws_id, url, true);
                    created_ids.push(new_id);
                }
            }

            for tid in created_ids {
                if let Some((wid, w, t)) = self.session.find_tab(tid) {
                    let tj = self.tab_to_chrome_json(wid, w, t);
                    self.bridge
                        .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                }
            }

            if active_changed {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    inst.overlay_open = false;
                    inst.blocked_popup_url = None;
                }
                self.close_app_menu(win_id, false);
                self.close_quick_peek(win_id, false);
                self.close_site_info(win_id, false);
                self.close_media_hub(win_id, false);
                self.close_extension_popup(win_id);
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    self.bridge.broadcast_event(
                        "tabs.onActivated",
                        json!({ "tabId": aid, "windowId": win_id }),
                        None,
                    );
                }
            }

            if !is_private {
                self.save_session();
            }
        }

        if should_focus {
            self.focus_window(win_id);
        } else {
            self.sync_active_webview(win_id);
            self.push_ui_state(win_id);
        }
    }

    pub(in crate::runtime) fn apply_window_theme(&self, win_id: u64) {
        if let Some(inst) = self.windows.get(&win_id) {
            let theme = self.effective_tao_theme(inst.is_private);
            inst.window.set_theme(Some(theme));
        }
    }

    pub(in crate::runtime) fn apply_theme_all(&self) {
        let ids: Vec<u64> = self.windows.keys().copied().collect();
        for id in ids {
            self.apply_window_theme(id);
        }
        if let Some(shell_wv) = self.any_normal_shell_webview() {
            apply_profile_privacy_settings(shell_wv, &self.session.settings, self.system_dark);
        }
    }

    pub(in crate::runtime) fn apply_webview_settings_all(&self) {
        if let Some(shell_wv) = self.any_normal_shell_webview() {
            apply_profile_privacy_settings(shell_wv, &self.session.settings, self.system_dark);
        }
        let smartscreen = self.session.settings.smartscreen_enabled;
        for inst in self.windows.values() {
            // WebView2 evaluates SmartScreen across the shared User Data Folder: every active
            // CoreWebView2 instance must agree on `IsReputationCheckingRequired` so toggling it off
            // in chromanion://settings takes effect immediately without restarting.
            apply_reputation_checking_setting(&inst.shell_webview, smartscreen);
            if let Some(wv) = &inst.menu_webview {
                apply_reputation_checking_setting(wv, smartscreen);
            }
            if let Some(wv) = &inst.site_info_webview {
                apply_reputation_checking_setting(wv, smartscreen);
            }
            if let Some(wv) = &inst.media_hub_webview {
                apply_reputation_checking_setting(wv, smartscreen);
            }
            if let Some(wv) = &inst.tab_preview_webview {
                apply_reputation_checking_setting(wv, smartscreen);
            }
            if let Some(wv) = &inst.find_bar_webview {
                apply_reputation_checking_setting(wv, smartscreen);
            }
            if let Some(wv) = &inst.screenshot_webview {
                apply_reputation_checking_setting(wv, smartscreen);
            }
            if let Some(qp) = &inst.quick_peek {
                apply_tab_webview_settings(&qp.webview, &self.session.settings, None, false);
            }
            if let Some((_, wv)) = &inst.popup_webview {
                apply_reputation_checking_setting(wv, smartscreen);
            }
            if let Some(sp) = &inst.side_panel {
                apply_reputation_checking_setting(&sp.webview, smartscreen);
            }
            if let Some(dt) = &inst.devtools {
                apply_reputation_checking_setting(&dt.webview, smartscreen);
            }
            for (&tid, wv) in &inst.tab_webviews {
                let (zoom_ov, muted) = self
                    .session
                    .find_tab(tid)
                    .map(|(_, _, t)| (t.zoom_percent, t.is_muted))
                    .unwrap_or((None, false));
                apply_tab_webview_settings(wv, &self.session.settings, zoom_ov, muted);
            }
        }
    }

    pub(in crate::runtime) fn sync_window_title(&self, win_id: u64) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let Some(win_state) = self.session.window(win_id) else {
            return;
        };
        let title = match win_state.active_tab() {
            Some(tab) if !tab.is_internal() => {
                if win_state.is_private {
                    format!("{} — Chromanion (Privé)", tab.display_title())
                } else {
                    format!("{} — Chromanion", tab.display_title())
                }
            }
            _ => {
                if win_state.is_private {
                    "Chromanion (Navigation privée)".to_string()
                } else {
                    "Chromanion".to_string()
                }
            }
        };
        inst.window.set_title(&title);
    }

    pub(in crate::runtime) fn tab_bounds_for(&self, win_id: u64, tab_id: u64) -> Option<Rect> {
        let inst = self.windows.get(&win_id)?;
        let settings = &self.session.settings;
        if let Some(sv) = self.session.window(win_id).and_then(|w| w.active_split()) {
            let rects = inst.split_pane_rects(settings, sv);
            if let Some(idx) = sv.pane_index_of(tab_id) {
                if let Some(&r) = rects.get(idx) {
                    return Some(r);
                }
            }
        }
        Some(inst.content_rect(settings))
    }

    pub(in crate::runtime) fn resize_window(&self, win_id: u64) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        if inst.window_minimized {
            return;
        }
        let settings = &self.session.settings;

        let _ = inst.shell_webview.set_bounds(inst.full_window_rect());
        if let Some(win) = self.session.window(win_id) {
            if let Some(sv) = win.active_split() {
                let rects = inst.split_pane_rects(settings, sv);
                for (&tid, &rect) in sv.pane_tab_ids.iter().zip(rects.iter()) {
                    if let Some(wv) = inst.tab_webviews.get(&tid) {
                        let _ = wv.set_bounds(rect);
                    }
                }
            } else if let Some(active_id) = win.active_tab_id() {
                if let Some(wv) = inst.tab_webviews.get(&active_id) {
                    let _ = wv.set_bounds(inst.content_rect(settings));
                }
            }
        }
        if let Some(sp) = &inst.side_panel {
            if let Some(sp_rect) = inst.side_panel_rect(settings) {
                let _ = sp.webview.set_bounds(sp_rect);
            }
        }
        if let Some(dt) = &inst.devtools {
            if let Some(dt_rect) = inst.devtools_webview_rect(settings) {
                let _ = dt.webview.set_bounds(dt_rect);
            }
        }
        if let Some((_, popup_wv)) = &inst.popup_webview {
            let (rect, pw, ph) = inst.popup_rect(settings);
            let _ = popup_wv.set_bounds(rect);
            #[cfg(target_os = "windows")]
            bring_webview_to_top_rounded(popup_wv, pw, ph, inst.window.scale_factor(), 10.0);
        }
        if inst.menu_open {
            if let Some(menu_wv) = &inst.menu_webview {
                let (rect, mw, mh) = inst.app_menu_rect(settings);
                let _ = menu_wv.set_bounds(rect);
                #[cfg(target_os = "windows")]
                bring_webview_to_top_rounded(menu_wv, mw, mh, inst.window.scale_factor(), 10.0);
            }
        }
        if inst.site_info_open {
            if let Some(si_wv) = &inst.site_info_webview {
                let (rect, sw, sh) = inst.site_info_rect(settings);
                let _ = si_wv.set_bounds(rect);
                #[cfg(target_os = "windows")]
                bring_webview_to_top_rounded(si_wv, sw, sh, inst.window.scale_factor(), 10.0);
            }
        }
        if inst.media_hub_open {
            if let Some(mh_wv) = &inst.media_hub_webview {
                let (rect, mw, mh) = inst.media_hub_rect(settings);
                let _ = mh_wv.set_bounds(rect);
                #[cfg(target_os = "windows")]
                bring_webview_to_top_rounded(mh_wv, mw, mh, inst.window.scale_factor(), 10.0);
            }
        }
        if inst.tab_preview_open {
            if let Some(pv_wv) = &inst.tab_preview_webview {
                let (rect, pw, ph) = inst.tab_preview_rect(settings);
                let _ = pv_wv.set_bounds(rect);
                #[cfg(target_os = "windows")]
                bring_webview_to_top_rounded(pv_wv, pw, ph, inst.window.scale_factor(), 10.0);
            }
        }
        self.reposition_find_bar(win_id);
        self.reposition_screenshot_overlay(win_id);
        self.reposition_quick_peek(win_id);
    }

    pub(in crate::runtime) fn resize_all_windows(&self) {
        let ids: Vec<u64> = self.windows.keys().copied().collect();
        for id in ids {
            self.resize_window(id);
        }
    }

    pub(in crate::runtime) fn hide_window_webviews_for_minimize(&self, win_id: u64) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        if !self.headless {
            let _ = inst.shell_webview.set_visible(false);
        }
        for wv in inst.tab_webviews.values() {
            let _ = wv.set_visible(false);
        }
        if let Some(sp) = &inst.side_panel {
            let _ = sp.webview.set_visible(false);
        }
        if let Some(dt) = &inst.devtools {
            let _ = dt.webview.set_visible(false);
        }
        if let Some((_, pwv)) = &inst.popup_webview {
            let _ = pwv.set_visible(false);
        }
        if let Some(mwv) = &inst.menu_webview {
            let _ = mwv.set_visible(false);
        }
        if let Some(si_wv) = &inst.site_info_webview {
            let _ = si_wv.set_visible(false);
        }
        if let Some(mh_wv) = &inst.media_hub_webview {
            let _ = mh_wv.set_visible(false);
        }
        if let Some(pv_wv) = &inst.tab_preview_webview {
            let _ = pv_wv.set_visible(false);
        }
        if let Some(fb_wv) = &inst.find_bar_webview {
            let _ = fb_wv.set_visible(false);
        }
        if let Some(sc_wv) = &inst.screenshot_webview {
            let _ = sc_wv.set_visible(false);
        }
        if let Some(qp) = &inst.quick_peek {
            let _ = qp.webview.set_visible(false);
        }
    }

    pub(in crate::runtime) fn restore_window_from_minimize(&mut self, win_id: u64) {
        if let Some(inst) = self.windows.get(&win_id) {
            if !self.headless {
                let _ = inst.shell_webview.set_visible(true);
            }
            if inst.menu_open {
                if let Some(mwv) = &inst.menu_webview {
                    let _ = mwv.set_visible(true);
                }
            }
            if inst.site_info_open {
                if let Some(si_wv) = &inst.site_info_webview {
                    let _ = si_wv.set_visible(true);
                }
            }
            if inst.media_hub_open {
                if let Some(mh_wv) = &inst.media_hub_webview {
                    let _ = mh_wv.set_visible(true);
                }
            }
            if inst.find_bar_open {
                if let Some(fb_wv) = &inst.find_bar_webview {
                    let _ = fb_wv.set_visible(true);
                }
            }
            if inst.screenshot_open {
                if let Some(sc_wv) = &inst.screenshot_webview {
                    let _ = sc_wv.set_visible(true);
                }
            }
            if let Some(qp) = &inst.quick_peek {
                let _ = qp.webview.set_visible(true);
            }
            if let Some((_, pwv)) = &inst.popup_webview {
                let _ = pwv.set_visible(true);
            }
        }
        self.resize_window(win_id);
        self.sync_active_webview(win_id);
    }

    pub(in crate::runtime) fn evict_idle_overlay_webviews(&mut self) {
        let cutoff = Duration::from_secs(OVERLAY_WEBVIEW_IDLE_EVICT_SECS);
        for inst in self.windows.values_mut() {
            if !inst.menu_open
                && inst.menu_webview.is_some()
                && inst
                    .menu_closed_at
                    .map(|t| t.elapsed() >= cutoff)
                    .unwrap_or(false)
            {
                if let Some(wv) = inst.menu_webview.take() {
                    let _ = wv.set_visible(false);
                    drop(wv);
                }
                inst.menu_closed_at = None;
            }
            if !inst.site_info_open
                && inst.site_info_webview.is_some()
                && inst
                    .site_info_closed_at
                    .map(|t| t.elapsed() >= cutoff)
                    .unwrap_or(false)
            {
                if let Some(wv) = inst.site_info_webview.take() {
                    let _ = wv.set_visible(false);
                    drop(wv);
                }
                inst.site_info_closed_at = None;
            }
            if !inst.media_hub_open
                && inst.media_hub_webview.is_some()
                && inst
                    .media_hub_closed_at
                    .map(|t| t.elapsed() >= cutoff)
                    .unwrap_or(false)
            {
                if let Some(wv) = inst.media_hub_webview.take() {
                    let _ = wv.set_visible(false);
                    drop(wv);
                }
                inst.media_hub_closed_at = None;
            }
            if !inst.tab_preview_open
                && inst.tab_preview_webview.is_some()
                && inst
                    .tab_preview_closed_at
                    .map(|t| t.elapsed() >= cutoff)
                    .unwrap_or(false)
            {
                if let Some(wv) = inst.tab_preview_webview.take() {
                    let _ = wv.set_visible(false);
                    drop(wv);
                }
                inst.tab_preview_closed_at = None;
            }
            if !inst.find_bar_open
                && inst.find_bar_webview.is_some()
                && inst
                    .find_bar_closed_at
                    .map(|t| t.elapsed() >= cutoff)
                    .unwrap_or(false)
            {
                if let Some(wv) = inst.find_bar_webview.take() {
                    let _ = wv.set_visible(false);
                    drop(wv);
                }
                inst.find_bar_closed_at = None;
            }
            if !inst.screenshot_open
                && inst.screenshot_webview.is_some()
                && inst
                    .screenshot_closed_at
                    .map(|t| t.elapsed() >= cutoff)
                    .unwrap_or(false)
            {
                if let Some(wv) = inst.screenshot_webview.take() {
                    let _ = wv.set_visible(false);
                    drop(wv);
                }
                inst.screenshot_closed_at = None;
            }
        }
    }

    pub(in crate::runtime) fn resolve_color_hex(&self, color: &str, is_dark: bool) -> String {
        if color.starts_with('#') {
            return color.to_string();
        }
        match (color, is_dark) {
            ("blue", false) => "#2563eb",
            ("blue", true) => "#60a5fa",
            ("indigo", false) => "#4f46e5",
            ("indigo", true) => "#818cf8",
            ("purple", false) => "#7c3aed",
            ("purple", true) => "#a78bfa",
            ("fuchsia", false) => "#c026d3",
            ("fuchsia", true) => "#e879f9",
            ("pink", false) => "#db2777",
            ("pink", true) => "#f472b6",
            ("rose", false) => "#e11d48",
            ("rose", true) => "#fb7185",
            ("red", false) => "#dc2626",
            ("red", true) => "#f87171",
            ("orange", false) => "#ea580c",
            ("orange", true) => "#fb923c",
            ("amber", false) => "#d97706",
            ("amber", true) => "#f59e0b",
            ("yellow", false) => "#eab308",
            ("yellow", true) => "#fde047",
            ("lime", false) => "#65a30d",
            ("lime", true) => "#a3e635",
            ("green", false) => "#16a34a",
            ("green", true) => "#4ade80",
            ("emerald", false) => "#059669",
            ("emerald", true) => "#10b981",
            ("teal", false) => "#0d9488",
            ("teal", true) => "#14b8a6",
            ("cyan", false) => "#0284c7",
            ("cyan", true) => "#38bdf8",
            ("slate", false) => "#64748b",
            ("slate", true) => "#94a3b8",
            (_, true) => "#60a5fa",
            (_, false) => "#2563eb",
        }
        .to_string()
    }

    pub(in crate::runtime) fn accent_css_for_window(&self, win_id: u64) -> String {
        let is_private = self.session.is_window_private(win_id);
        let is_dark = matches!(self.effective_tao_theme(is_private), TaoTheme::Dark);
        if is_private {
            return "#9d86f5".to_string();
        }
        let raw = if self.session.settings.accent_mode.eq_ignore_ascii_case("workspace") {
            self.session
                .window(win_id)
                .and_then(|w| w.active_workspace())
                .map(|ws| ws.color.as_str())
                .unwrap_or("blue")
        } else {
            self.session.settings.accent_mode.as_str()
        };
        if raw.starts_with('#') {
            return raw.to_string();
        }
        match (raw, is_dark) {
            ("blue", false) => "#2563eb",
            ("blue", true) => "#60a5fa",
            ("indigo", false) => "#4f46e5",
            ("indigo", true) => "#818cf8",
            ("purple", false) => "#7c3aed",
            ("purple", true) => "#a78bfa",
            ("fuchsia", false) => "#c026d3",
            ("fuchsia", true) => "#e879f9",
            ("pink", false) => "#db2777",
            ("pink", true) => "#f472b6",
            ("rose", false) => "#e11d48",
            ("rose", true) => "#fb7185",
            ("red", false) => "#dc2626",
            ("red", true) => "#f87171",
            ("orange", false) => "#ea580c",
            ("orange", true) => "#fb923c",
            ("amber", false) => "#d97706",
            ("amber", true) => "#f59e0b",
            ("yellow", false) => "#ca8a04",
            ("yellow", true) => "#fde047",
            ("lime", false) => "#65a30d",
            ("lime", true) => "#a3e635",
            ("green", false) => "#16a34a",
            ("green", true) => "#4ade80",
            ("emerald", false) => "#059669",
            ("emerald", true) => "#10b981",
            ("teal", false) => "#0d9488",
            ("teal", true) => "#14b8a6",
            ("cyan", false) => "#0284c7",
            ("cyan", true) => "#38bdf8",
            ("slate", false) => "#64748b",
            ("slate", true) => "#94a3b8",
            (_, true) => "#60a5fa",
            (_, false) => "#2563eb",
        }
        .to_string()
    }
}
