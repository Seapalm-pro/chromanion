//! Application bootstrap, single-instance handoff, background timers, and the `tao` event loop.

use super::*;

fn apply_startup_urls_to_session(session: &mut SessionState, raw_urls: &[String]) {
    if raw_urls.is_empty() {
        return;
    }
    let https_only = session.settings.https_only_mode;
    let urls: Vec<String> = raw_urls
        .iter()
        .filter(|u| !u.trim().is_empty())
        .map(|u| upgrade_url_https_if_needed(u, https_only))
        .collect();
    if urls.is_empty() {
        return;
    }

    let win_id = session.active_window_id;
    let Some(ws_id) = session.window(win_id).map(|w| w.active_workspace_id) else {
        return;
    };

    let solitary_newtab_id = session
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
                if let Some(ws) = session
                    .window_mut(win_id)
                    .and_then(|w| w.active_workspace_mut())
                {
                    ws.tabs[0] = Tab::from_url(reuse_id, url, false);
                    ws.active_tab_id = Some(reuse_id);
                }
            } else {
                let _ = session.open_tab(win_id, ws_id, url, false);
            }
        } else {
            // Preserve strict deferred loading: extra CLI URLs stay Deferred until clicked.
            let _ = session.open_tab(win_id, ws_id, url, true);
        }
    }
}

pub(crate) fn run() -> wry::Result<()> {
    init_windows_app_id();

    let data_dir = default_data_dir();
    let launch_args = LaunchArgs::from_env(DEFAULT_SEARCH_TEMPLATE);

    if launch_args.register_os {
        match register_current_exe_in_hkcu() {
            Ok(exe) => {
                eprintln!(
                    "[chromanion] Registered OS browser & file associations in HKCU for {}",
                    exe.display()
                );
                return Ok(());
            }
            Err(err) => {
                eprintln!("[chromanion] Failed to register OS associations: {err}");
                std::process::exit(1);
            }
        }
    }
    if launch_args.unregister_os {
        match unregister_from_hkcu() {
            Ok(()) => {
                eprintln!("[chromanion] Unregistered OS browser & file associations from HKCU.");
                return Ok(());
            }
            Err(err) => {
                eprintln!("[chromanion] Failed to unregister OS associations: {err}");
                std::process::exit(1);
            }
        }
    }

    let user_data_dir = data_dir.join("User Data");
    let _ = std::fs::create_dir_all(&user_data_dir);

    // Single-instance check BEFORE creating WebContext or touching User Data!
    // Clicking a link from Discord/Outlook/VS Code forwards the URL to the already-running
    // primary instance over a profile-scoped Windows Named Pipe and exits cleanly.
    let single_instance_guard = if launch_args.disable_single_instance {
        None
    } else {
        let req = launch_args.to_external_launch_request();
        match acquire_single_instance_or_forward(&data_dir, &req) {
            SingleInstanceOutcome::Primary(guard) => Some(guard),
            SingleInstanceOutcome::ForwardedToPrimary => return Ok(()),
        }
    };

    let session_path = data_dir.join("session.json");
    let bookmarks_path = data_dir.join("bookmarks.json");
    let history_path = data_dir.join("history.json");
    let downloads_path = data_dir.join("downloads.json");
    let passwords_path = data_dir.join("passwords.json");

    let places = PlacesStore::load_or_default(&bookmarks_path, &history_path);
    let passwords = PasswordStore::load_or_default(&passwords_path);
    let wv2_scan = scan_webview2_logins(&data_dir);

    let start_private = launch_args.private;

    let mut session = if start_private {
        SessionState::new_private_with_settings_from(&session_path)
    } else {
        SessionState::load_or_default(&session_path)
    };

    apply_startup_urls_to_session(&mut session, &launch_args.urls);

    if let Ok(raw_timeout) = std::env::var("CHROMANION_SHELL_MEMORY_TIMEOUT_SECS") {
        if let Ok(secs) = raw_timeout.trim().parse::<u64>() {
            session.settings.memory_saver_enabled = secs > 0;
            session.settings.memory_saver_timeout_secs = secs;
        }
    }
    let system_dark = theme::is_system_dark_mode();

    let start_minimized = launch_args.start_minimized;
    let headless = launch_args.headless;

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    // Start the single-instance Named Pipe server immediately so any rapid secondary launch
    // queues into our event loop even while WebView2 finishes initializing.
    if let Some(ref guard) = single_instance_guard {
        let ipc_proxy = proxy.clone();
        guard.start_ipc_server(move |req| {
            ipc_proxy.send_event(UserEvent::ExternalLaunch(req)).is_ok()
        });
    }

    #[cfg(target_os = "windows")]
    let (app_icon_small, app_icon_big) = load_windows_app_icons();

    // Start local loopback Chrome Extension API bridge (127.0.0.1:<ephemeral>)
    let rpc_proxy = proxy.clone();
    let bridge = ExtensionBridge::start(move |req, reply_tx| {
        if rpc_proxy
            .send_event(UserEvent::ExtensionRpc { req, reply_tx })
            .is_err()
        {
            // Event loop already closed
        }
    })
    .expect("Failed to start Chromanion extension RPC bridge");

    // Load extension registry and refresh chromanion-shim.js with fresh port & token
    let mut ext_manager_raw = ExtensionManager::load(&data_dir);
    if let Ok(extra_ext) = std::env::var("CHROMANION_SHELL_LOAD_EXTENSION") {
        let trimmed = extra_ext.trim();
        if !trimmed.is_empty() {
            match ext_manager_raw.stage_local_folder(
                PathBuf::from(trimmed).as_path(),
                &bridge.base_url(),
                &bridge.token,
            ) {
                Ok(ext) => ext_manager_raw.register_or_update(ext),
                Err(e) => {
                    eprintln!("[chromanion] failed to load CHROMANION_SHELL_LOAD_EXTENSION: {e}")
                }
            }
        }
    }
    if let Ok(store_ext) = std::env::var("CHROMANION_SHELL_INSTALL_STORE") {
        let trimmed = store_ext.trim();
        if !trimmed.is_empty() {
            match ext_manager_raw.stage_from_chrome_web_store(
                trimmed,
                &bridge.base_url(),
                &bridge.token,
            ) {
                Ok(ext) => {
                    eprintln!(
                        "[chromanion-ext] staged store ext: {} v{} popup={:?}",
                        ext.name, ext.version, ext.default_popup
                    );
                    ext_manager_raw.register_or_update(ext);
                }
                Err(e) => eprintln!("[chromanion-ext] failed to stage store ext {trimmed}: {e}"),
            }
        }
    }
    ext_manager_raw.refresh_all_shims(&bridge.base_url(), &bridge.token);
    let ext_manager = Arc::new(RwLock::new(ext_manager_raw));
    let favicons = Arc::new(RwLock::new(FaviconStore::load(&data_dir)));

    // Single unified WebContext shared by ALL windows (normal + InPrivate), tabs & popups:
    // keeps ONLY ONE WebView2 browser/GPU/network process tree!
    let web_context = WebContext::new(Some(user_data_dir));

    let active_win_id = session.active_window_id;
    let startup_win_ids: Vec<u64> = {
        // Build background restored windows FIRST (unfocused), and the active foreground window LAST!
        let mut ids: Vec<u64> = session
            .windows
            .iter()
            .map(|w| w.id)
            .filter(|&id| id != active_win_id)
            .collect();
        if session.window(active_win_id).is_some() {
            ids.push(active_win_id);
        }
        ids
    };

    let downloads = DownloadManager::load_or_default(&downloads_path);
    let site_permissions_path = data_dir.join("site-permissions.json");
    let site_permissions = Arc::new(RwLock::new(SitePermissionsStore::load(
        &site_permissions_path,
    )));
    let next_download_id = Arc::new(AtomicU64::new(downloads.next_id.max(1)));
    let download_dir_shared = Arc::new(RwLock::new(effective_downloads_dir(
        &session.settings.download_dir,
    )));
    let download_ask_save_as_shared =
        Arc::new(AtomicBool::new(session.settings.download_ask_save_as));

    let adblock = AdblockRuntime::initialize(
        &data_dir,
        AdblockConfig {
            enabled: session.settings.adblock_enabled,
            easylist: session.settings.adblock_easylist,
            easyprivacy: session.settings.adblock_easyprivacy,
            ublock_filters: session.settings.adblock_ublock_filters,
            liste_fr: session.settings.adblock_liste_fr,
        },
        &session.settings.adblock_whitelisted_domains,
    );

    let suggest_proxy = proxy.clone();
    let suggest_worker = LiveSuggestWorker::spawn(move |res| {
        let _ = suggest_proxy.send_event(UserEvent::SearchSuggestionsFetched(res));
    });

    let mut runtime = BrowserRuntime {
        proxy: proxy.clone(),
        #[cfg(target_os = "windows")]
        app_icon_small,
        #[cfg(target_os = "windows")]
        app_icon_big,
        web_context,
        #[cfg(target_os = "windows")]
        shared_webview2_env: None,
        windows: HashMap::new(),
        tao_to_win: HashMap::new(),
        last_focused_window_id: None,
        session,
        places,
        passwords,
        passwords_path,
        webview2_logins: wv2_scan.logins,
        webview2_never_save_domains: wv2_scan.never_save_domains,
        password_status: None,
        session_path,
        bookmarks_path,
        history_path,
        site_permissions,
        site_permissions_path,
        adblock,
        adblock_updating: false,
        adblock_status: None,
        tab_adblock_script_ids: HashMap::new(),
        downloads,
        downloads_path,
        download_dir_shared,
        download_ask_save_as_shared,
        next_download_id,
        download_status: None,
        settings_status: None,
        newtab_wallpaper_version: if has_custom_wallpaper_file(&data_dir) {
            1
        } else {
            0
        },
        newtab_status: None,
        detected_profiles: Vec::new(),
        import_in_progress: false,
        last_import_report: None,
        os_registration: query_os_registration_status(),
        updater: AppUpdaterState::load(&data_dir),
        _single_instance_guard: single_instance_guard,
        webview2_version: webview2_runtime_version(),
        data_dir,
        system_dark,
        auto_unloaded_count: 0,
        resources: ResourceSnapshot::default(),
        ram_measure_in_flight: Arc::new(AtomicBool::new(false)),
        cpu_sampler: CpuSampler::new(),
        task_manager_refresh_in_flight: Arc::new(AtomicBool::new(false)),
        task_manager_status: None,
        last_wv_processes: Vec::new(),
        history_dirty: AtomicBool::new(false),
        session_dirty: AtomicBool::new(false),
        persistence_flush_scheduled: false,
        last_context_menu_hash: AtomicU64::new(0),
        pending_ui_windows: RefCell::new(HashSet::new()),
        tab_ram_map: HashMap::new(),
        tab_media: HashMap::new(),
        media_hub_refresh_scheduled: false,
        tab_previews: Arc::new(RwLock::new(HashMap::new())),
        tab_preview_seq: 0,
        bridge,
        ext_manager,
        favicons,
        ext_status: None,
        installing_extensions: HashSet::new(),
        ext_install_errors: HashMap::new(),
        extensions_loaded_in_wv2: false,
        private_ext_wv2_ids: HashMap::new(),
        ext_update_checking: false,
        startup_instant: Instant::now(),
        recently_closed: VecDeque::new(),
        context_menus: HashMap::new(),
        context_menu_shared: Arc::new(RwLock::new(ContextMenuSharedState::default())),
        ext_menu_icon_cache: RwLock::new(HashMap::new()),
        browser_shortcuts: Arc::new(RwLock::new(HashMap::new())),
        ext_shortcuts: Arc::new(RwLock::new(HashMap::new())),
        shortcut_capture_active: Arc::new(AtomicBool::new(false)),
        side_panel_states: HashMap::new(),
        action_tab_overrides: HashMap::new(),
        suggest_worker,
        suggest_cache: SuggestionCache::new(),
        active_tab_drag: None,
        tab_drag_ghost: TabDragGhost::new(),
        headless,
    };
    runtime.rebuild_browser_shortcuts();
    runtime.rebuild_ext_shortcuts();
    runtime.sync_context_menu_shared();

    for (idx, wid) in startup_win_ids.iter().copied().enumerate() {
        let is_primary = wid == active_win_id;
        let spawn_pos = if idx > 0 {
            WindowSpawnPos::CascadeFrom((idx as i32) * 28, (idx as i32) * 28)
        } else {
            WindowSpawnPos::Default
        };
        // Rule: only the foreground window (active_win_id) gets focus at startup (unless --start-minimized);
        // background restored windows start unfocused and stay strictly Deferred (0 requests) until focused!
        runtime.spawn_window_instance(
            wid,
            &event_loop,
            is_primary && !start_minimized,
            start_minimized,
            false,
            spawn_pos,
            None,
        )?;
    }

    // Optional automated test hook: CHROMANION_IMPORT_AUTO_BROWSER=all|chrome|firefox|opera_gx
    // Runs the full direct browser import pipeline synchronously on startup and writes
    // `import-reports.json` into `data_dir` (used by tests/verify-browser-import.mjs).
    if let Ok(auto_target) = std::env::var("CHROMANION_IMPORT_AUTO_BROWSER") {
        let filter = auto_target.trim().to_ascii_lowercase();
        if !filter.is_empty() {
            let profiles = discover_browser_profiles();
            runtime.detected_profiles = profiles.clone();
            let mut reports: Vec<ImportReport> = Vec::new();
            let opts = ImportOptions::default();
            for prof in profiles {
                let matches = filter == "all"
                    || (filter == "chrome" && prof.browser == BrowserKind::Chrome)
                    || (filter == "firefox" && prof.browser == BrowserKind::Firefox)
                    || (filter == "opera_gx" && prof.browser == BrowserKind::OperaGx);
                if matches {
                    let extracted = extract_profile_data(&prof, &opts);
                    let rep = runtime.finish_browser_import(active_win_id, prof, opts.clone(), extracted);
                    reports.push(rep);
                }
            }
            if let Ok(json) = serde_json::to_string_pretty(&reports) {
                let _ = std::fs::write(runtime.data_dir.join("import-reports.json"), json);
            }
        }
    }

    // Start automatic Memory Saver background ticker (default 5s; configurable via env for tests)
    let sweep_ms: u64 = std::env::var("CHROMANION_SHELL_SWEEP_MS")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .filter(|&ms| ms >= 100)
        .unwrap_or(5000);
    let ticker_proxy = proxy.clone();
    std::thread::Builder::new()
        .name("chromanion-memory-saver".into())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_millis(sweep_ms));
            if ticker_proxy.send_event(UserEvent::MemorySaverTick).is_err() {
                break;
            }
        })
        .ok();

    event_loop.run(move |event, elwt, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                window_id, event, ..
            } => {
                if runtime.handle_window_event(window_id, event) {
                    *control_flow = ControlFlow::Exit;
                }
            }
            Event::UserEvent(user_event) => {
                if runtime.handle_user_event(user_event, elwt) {
                    *control_flow = ControlFlow::Exit;
                }
            }
            Event::MainEventsCleared => {
                runtime.flush_pending_ui_states();
            }
            Event::LoopDestroyed => {
                runtime.flush_dirty_persistence();
            }
            _ => {}
        }
    });
}

impl BrowserRuntime {
    fn handle_window_event(&mut self, window_id: TaoWindowId, event: WindowEvent<'_>) -> bool {
        let Some(&win_id) = self.tao_to_win.get(&window_id) else {
            return false;
        };
        match event {
            WindowEvent::CloseRequested => {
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
                } else if self.close_window(win_id) {
                    return true;
                }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                let (woke, max_changed, became_min, restored_from_min) =
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        let was_min = inst.window_minimized;
                        let phys = inst.window.inner_size();
                        let now_min = inst.window.is_minimized()
                            || (!self.headless && phys.width == 0 && phys.height == 0);
                        inst.window_minimized = now_min;
                        let now_max = if now_min {
                            inst.window_maximized
                        } else {
                            inst.window.is_maximized()
                        };
                        let max_changed = now_max != inst.window_maximized;
                        inst.window_maximized = now_max;
                        let woke = if !now_min
                            && inst.window_focused
                            && !inst.has_ever_focused
                        {
                            inst.has_ever_focused = true;
                            true
                        } else {
                            false
                        };
                        (woke, max_changed, now_min && !was_min, !now_min && was_min)
                    } else {
                        (false, false, false, false)
                    };
                if became_min {
                    self.hide_window_webviews_for_minimize(win_id);
                } else if restored_from_min {
                    self.restore_window_from_minimize(win_id);
                    if woke || max_changed {
                        self.push_ui_state(win_id);
                    }
                } else {
                    if woke {
                        self.sync_active_webview(win_id);
                        self.push_ui_state(win_id);
                    } else if max_changed {
                        self.push_ui_state(win_id);
                    }
                    self.resize_window(win_id);
                }
            }
            WindowEvent::Focused(focused) => {
                let mut woke = false;
                let mut focus_changed = false;
                let mut is_priv = false;
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    focus_changed = inst.window_focused != focused;
                    inst.window_focused = focused;
                    inst.window_minimized = inst.window.is_minimized();
                    is_priv = inst.is_private;
                    if focused && !inst.window_minimized && !inst.has_ever_focused {
                        inst.has_ever_focused = true;
                        woke = true;
                    }
                }
                if focused {
                    self.last_focused_window_id = Some(win_id);
                    if !is_priv {
                        self.session.active_window_id = win_id;
                    }
                    let latest_os = query_os_registration_status();
                    if latest_os != self.os_registration {
                        self.os_registration = latest_os;
                        focus_changed = true;
                    }
                    self.bridge.broadcast_event(
                        "windows.onFocusChanged",
                        json!({ "windowId": win_id }),
                        None,
                    );
                } else {
                    self.hide_tab_hover_preview(win_id);
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        if inst.sidebar_hover_expanded {
                            inst.sidebar_hover_expanded = false;
                            self.resize_window(win_id);
                        }
                    }
                    self.close_app_menu(win_id, true);
                    self.close_site_info(win_id, true);
                    self.close_media_hub(win_id, true);
                    if !self.windows.values().any(|w| w.window_focused) {
                        self.bridge.broadcast_event(
                            "windows.onFocusChanged",
                            json!({ "windowId": -1 }),
                            None,
                        );
                    }
                }
                if woke {
                    self.sync_active_webview(win_id);
                    self.push_ui_state(win_id);
                } else if focus_changed {
                    self.push_ui_state(win_id);
                }
            }
            WindowEvent::ThemeChanged(new_theme) => {
                self.system_dark = matches!(new_theme, TaoTheme::Dark);
                if self.session.settings.theme == ThemePreference::System {
                    self.apply_theme_all();
                }
                self.push_ui_state_all();
            }
            _ => {}
        }
        false
    }

    fn handle_user_event(
        &mut self,
        user_event: UserEvent,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) -> bool {
        match user_event {
            UserEvent::UiMessage { win_id, body } => {
                match serde_json::from_str::<FromUi>(&body) {
                    Ok(cmd) => {
                        if self.handle_ui_command(win_id, cmd, elwt) {
                            return true;
                        }
                    }
                    Err(err) => eprintln!("[chromanion] invalid UI IPC '{body}': {err}"),
                }
            }
            UserEvent::ContentMessage { tab_id, body } => {
                if self.handle_content_message(tab_id, &body, elwt) {
                    return true;
                }
            }
            UserEvent::TabAccelerator { tab_id, event } => {
                if let Some((win_id, _, _)) = self.session.find_tab(tab_id) {
                    match event {
                        AcceleratorEvent::BuiltIn(action) => {
                            if self.handle_shortcut_action(win_id, action, elwt) {
                                return true;
                            }
                        }
                        AcceleratorEvent::ExtensionCommand { ext_key, command } => {
                            self.handle_extension_command(win_id, &ext_key, &command);
                        }
                        AcceleratorEvent::ShortcutCaptured(chord_opt) => {
                            self.dispatch_shortcut_captured(win_id, chord_opt);
                        }
                        AcceleratorEvent::ShortcutCaptureRejected(reason) => {
                            self.dispatch_shortcut_capture_rejected(win_id, reason);
                        }
                    }
                }
            }
            UserEvent::ContextMenuAction { tab_id, action } => {
                self.handle_context_menu_action(tab_id, action, elwt);
            }
            UserEvent::WindowAccelerator { win_id, event } => match event {
                AcceleratorEvent::BuiltIn(action) => {
                    if self.handle_shortcut_action(win_id, action, elwt) {
                        return true;
                    }
                }
                AcceleratorEvent::ExtensionCommand { ext_key, command } => {
                    self.handle_extension_command(win_id, &ext_key, &command);
                }
                AcceleratorEvent::ShortcutCaptured(chord_opt) => {
                    self.dispatch_shortcut_captured(win_id, chord_opt);
                }
                AcceleratorEvent::ShortcutCaptureRejected(reason) => {
                    self.dispatch_shortcut_capture_rejected(win_id, reason);
                }
            },
            UserEvent::TabTitleChanged { tab_id, title } => {
                let tab_info = self
                    .session
                    .find_tab(tab_id)
                    .map(|(wid, _, t)| (wid, t.url.clone()));
                let updated = self.session.update_tab_title(tab_id, title.clone());
                let hist_changed = tab_info
                    .as_ref()
                    .filter(|(wid, _)| {
                        self.session.settings.record_history
                            && !self.session.is_window_private(*wid)
                    })
                    .map(|(_, url)| self.places.update_history_title(url, &title))
                    .unwrap_or(false);
                if hist_changed {
                    self.schedule_save_history();
                }
                if let Some((win_id, true)) = updated {
                    if !self.session.is_window_private(win_id) {
                        self.schedule_save_session();
                    }
                    self.push_ui_state(win_id);
                    self.broadcast_tab_updated(tab_id, json!({ "title": title }));
                } else if hist_changed {
                    if let Some((win_id, _)) = tab_info {
                        self.push_ui_state(win_id);
                    }
                }
            }
            UserEvent::SiteFaviconFetched {
                origins,
                favicon_uri,
                bytes,
            } => {
                let stored = self
                    .favicons
                    .write()
                    .ok()
                    .and_then(|mut store| {
                        store.store_for_origins(&origins, &favicon_uri, bytes, false)
                    })
                    .is_some();
                if stored {
                    self.push_ui_state_all();
                }
            }
            UserEvent::SiteFaviconBatchDone { fetched, announce } => {
                if announce {
                    self.newtab_status = Some(if fetched > 0 {
                        format!("{fetched} favicon(s) mis à jour.")
                    } else {
                        "Aucun nouveau favicon trouvé.".to_string()
                    });
                    self.push_ui_state_all();
                }
            }
            UserEvent::TabFaviconChanged {
                tab_id,
                favicon_uri,
                png_bytes,
            } => {
                if let Some((win_id, page_url, is_internal)) = self
                    .session
                    .find_tab(tab_id)
                    .map(|(wid, _, t)| (wid, t.url.clone(), t.is_internal()))
                {
                    if !is_internal {
                        let is_private = self.session.is_window_private(win_id);
                        if !png_bytes.is_empty() {
                            let stored_key = self
                                .favicons
                                .write()
                                .ok()
                                .and_then(|mut store| {
                                    store.store(&page_url, &favicon_uri, png_bytes, is_private)
                                });
                            if let Some(key) = stored_key {
                                let uri_opt = if favicon_uri.trim().is_empty() {
                                    None
                                } else {
                                    Some(favicon_uri.clone())
                                };
                                let updated = self.session.update_tab_favicon(
                                    tab_id,
                                    Some(key),
                                    uri_opt,
                                );
                                if !is_private {
                                    if matches!(updated, Some((_, true))) {
                                        self.save_session();
                                    }
                                    self.push_ui_state_all();
                                } else {
                                    self.push_ui_state(win_id);
                                }
                                if !favicon_uri.trim().is_empty() {
                                    self.broadcast_tab_updated(
                                        tab_id,
                                        json!({ "favIconUrl": favicon_uri }),
                                    );
                                }
                            }
                        } else if favicon_uri.trim().is_empty() {
                            if let Some((wid, true)) =
                                self.session.update_tab_favicon(tab_id, None, None)
                            {
                                if !is_private {
                                    self.save_session();
                                }
                                self.push_ui_state(wid);
                            }
                        }
                    }
                }
            }
            UserEvent::TabNavigation { tab_id, url } => {
                if !url.starts_with("about:") {
                    let upgraded = upgrade_url_https_if_needed(
                        &url,
                        self.session.settings.https_only_mode,
                    );
                    if upgraded != url {
                        if let Some((wid, _, _)) = self.session.find_tab(tab_id) {
                            if let Some(wv) = self
                                .windows
                                .get(&wid)
                                .and_then(|inst| inst.tab_webviews.get(&tab_id))
                            {
                                let _ = wv.load_url(&upgraded);
                            }
                        }
                    }
                    let nav_res = self.session.update_tab_url(tab_id, url.clone());
                    self.adblock.reset_tab_stats(tab_id, Some(&url));
                    self.tab_media.remove(&tab_id);
                    let _ = self.session.set_tab_in_pip(tab_id, false);
                    self.record_tab_visit(tab_id, &url);
                    if let Some((win_id, ch)) = nav_res {
                        self.sync_domain_permissions_to_webview_origin(win_id, tab_id, &url);
                        if ch {
                            self.action_tab_overrides.retain(|(_, tid), _| *tid != tab_id);
                            if !self.session.is_window_private(win_id) {
                                self.schedule_save_session();
                            }
                            self.broadcast_tab_updated(tab_id, json!({ "url": url }));
                        }
                        self.push_ui_state(win_id);
                    }
                }
            }
            UserEvent::TabPreviewCaptured { tab_id, bytes } => {
                if !bytes.is_empty() {
                    self.tab_preview_seq = self.tab_preview_seq.saturating_add(1);
                    let ver = self.tab_preview_seq;
                    if let Ok(mut guard) = self.tab_previews.write() {
                        if guard.len() >= TAB_PREVIEW_MAX_ENTRIES && !guard.contains_key(&tab_id) {
                            if let Some((&oldest_id, _)) =
                                guard.iter().min_by_key(|(_, (_, ts, _))| *ts)
                            {
                                guard.remove(&oldest_id);
                            }
                        }
                        guard.insert(tab_id, (ver, Instant::now(), bytes));
                    }
                    let open_wins: Vec<u64> = self
                        .windows
                        .iter()
                        .filter(|(_, inst)| {
                            inst.tab_preview_open && inst.tab_preview_tab_id == Some(tab_id)
                        })
                        .map(|(&wid, _)| wid)
                        .collect();
                    for wid in open_wins {
                        self.push_tab_preview_state(wid);
                    }
                    let qp_wins: Vec<u64> = self
                        .windows
                        .iter()
                        .filter(|(_, inst)| {
                            inst.quick_peek
                                .as_ref()
                                .and_then(|qp| qp.backdrop_tab_id)
                                == Some(tab_id)
                        })
                        .map(|(&wid, _)| wid)
                        .collect();
                    for wid in qp_wins {
                        self.push_quick_peek_state(wid);
                    }
                }
            }
            UserEvent::RendererRamUpdated { infos } => {
                self.recompute_tab_ram_map(infos);
            }
            UserEvent::TabPageLoad {
                tab_id,
                started,
                url,
            } => {
                let mut changed = false;
                let mut target_win = None;
                if !url.starts_with("about:") && !url.is_empty() {
                    if let Some((wid, ch)) =
                        self.session.update_tab_url(tab_id, url.clone())
                    {
                        target_win = Some(wid);
                        changed |= ch;
                    }
                    self.apply_adblock_cosmetics_for_tab(tab_id, &url);
                    if !started {
                        self.record_tab_visit(tab_id, &url);
                    } else if let Some(wid) = target_win {
                        self.sync_domain_permissions_to_webview_origin(wid, tab_id, &url);
                    }
                }
                let next_state = if started {
                    TabLoadState::Loading
                } else {
                    TabLoadState::Loaded
                };
                if let Some((wid, ch)) = self.session.set_tab_load_state(tab_id, next_state)
                {
                    target_win = Some(wid);
                    changed |= ch;
                }
                if !started {
                    if let Some(wid) = target_win
                        .or_else(|| self.session.find_tab(tab_id).map(|(w, _, _)| w))
                    {
                        let is_active_tab = self
                            .session
                            .window(wid)
                            .and_then(|w| w.active_tab_id())
                            == Some(tab_id);
                        if is_active_tab {
                            self.capture_tab_preview_if_needed(wid, tab_id, true);
                            let should_refind = self
                                .windows
                                .get(&wid)
                                .map(|inst| {
                                    inst.find_bar_open
                                        && inst.find_bar_tab_id == Some(tab_id)
                                        && !inst.find_bar_query.is_empty()
                                })
                                .unwrap_or(false);
                            if should_refind {
                                self.execute_find_query(wid);
                            }
                        }
                    }
                    if is_chrome_web_store_url(&url) {
                        if let Some(wid) = target_win
                            .or_else(|| self.session.find_tab(tab_id).map(|(w, _, _)| w))
                        {
                            self.sync_chrome_web_store_tab(wid, tab_id);
                        }
                    }
                    if let Some((wid, needs_favicon)) = self
                        .session
                        .find_tab(tab_id)
                        .map(|(wid, _, t)| (wid, !t.is_internal() && t.favicon_url.is_none()))
                    {
                        if needs_favicon {
                            if let Some(wv) = self
                                .windows
                                .get(&wid)
                                .and_then(|inst| inst.tab_webviews.get(&tab_id))
                            {
                                let fav_proxy = self.proxy.clone();
                                let _ = request_webview2_favicon(
                                    wv,
                                    move |favicon_uri, png_bytes| {
                                        if !png_bytes.is_empty() {
                                            let _ = fav_proxy.send_event(
                                                UserEvent::TabFaviconChanged {
                                                    tab_id,
                                                    favicon_uri,
                                                    png_bytes,
                                                },
                                            );
                                        }
                                    },
                                );
                            }
                        }
                    }
                }
                if changed {
                    if let Some(wid) = target_win {
                        self.push_ui_state(wid);
                        if !self.session.is_window_private(wid) {
                            self.schedule_save_session();
                        }
                    }
                    self.broadcast_tab_updated(
                        tab_id,
                        json!({
                            "status": if started { "loading" } else { "complete" },
                            "url": url
                        }),
                    );
                }
            }
            UserEvent::TabNewWindow {
                source_tab_id,
                url,
                disposition,
                user_modifier,
            } => {
                if !url.is_empty() && !url.starts_with("about:") {
                    if let Some((win_id, ws_id, tab)) = self.session.find_tab(source_tab_id)
                    {
                        let source_url = tab.url.clone();
                        let should_block = !user_modifier
                            && self
                                .permissions_store_for_window(win_id)
                                .read()
                                .map(|store| {
                                    store.should_block_popup(
                                        &source_url,
                                        self.session.settings.block_popups,
                                    )
                                })
                                .unwrap_or(self.session.settings.block_popups);
                        if should_block {
                            if let Some(inst) = self.windows.get_mut(&win_id) {
                                inst.blocked_popup_url = Some(url);
                            }
                            self.push_ui_state(win_id);
                        } else {
                            self.open_link_with_disposition(
                                win_id,
                                ws_id,
                                source_tab_id,
                                url,
                                disposition,
                                elwt,
                            );
                        }
                    }
                }
            }
            UserEvent::PopupNewWindow { win_id, url } => {
                if !url.is_empty() && !url.starts_with("about:") {
                    self.close_extension_popup(win_id);
                    if let Some(ws_id) =
                        self.session.window(win_id).map(|w| w.active_workspace_id)
                    {
                        let (new_id, mutation) =
                            self.session.open_tab(win_id, ws_id, url, false);
                        self.apply_mutation(win_id, mutation);
                        if let Some((wid, w, t)) = self.session.find_tab(new_id) {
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
            UserEvent::SidePanelNewWindow { win_id, url } => {
                if !url.is_empty() && !url.starts_with("about:") {
                    if let Some(ws_id) =
                        self.session.window(win_id).map(|w| w.active_workspace_id)
                    {
                        let (new_id, mutation) =
                            self.session.open_tab(win_id, ws_id, url, false);
                        self.apply_mutation(win_id, mutation);
                        if let Some((wid, w, t)) = self.session.find_tab(new_id) {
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
            UserEvent::ExtensionRpc { req, reply_tx } => {
                #[cfg(debug_assertions)]
                eprintln!("[chromanion-ext] RPC {} from {}", req.method, req.ext_key);
                let resp = self.handle_extension_rpc(req, elwt);
                let _ = reply_tx.send(resp);
            }
            UserEvent::ExtensionStaged {
                requested_id,
                result,
            } => match result {
                Ok(ext) => {
                    let key = ext.key.clone();
                    let name = ext.name.clone();
                    self.installing_extensions.insert(key.clone());
                    self.ext_install_errors.remove(&key);
                    let staged_dir = if let Ok(mut mgr) = self.ext_manager.write() {
                        let d = mgr.staged_dir(&key);
                        mgr.register_or_update(ext);
                        d
                    } else {
                        self.data_dir.join("Extensions").join(&key)
                    };
                    self.ext_status = Some(format!("Installation de « {name} »…"));
                    self.push_ui_state_all();
                    self.sync_all_chrome_web_store_tabs();

                    let proxy = self.proxy.clone();
                    let k_clone = key.clone();
                    if let Some(shell_wv) = self.any_normal_shell_webview() {
                        if let Err(err) =
                            add_extension_to_webview2(shell_wv, &staged_dir, move |res| {
                                let _ = proxy.send_event(UserEvent::ExtensionLoadedInWebView2 {
                                    key: k_clone,
                                    result: res,
                                    from_install: true,
                                });
                            })
                        {
                            self.installing_extensions.remove(&key);
                            self.ext_install_errors.insert(
                                key,
                                format!("Impossible de charger l'extension : {err}"),
                            );
                            self.ext_status =
                                Some(format!("Impossible de charger l'extension : {err}"));
                            self.push_ui_state_all();
                            self.sync_all_chrome_web_store_tabs();
                        }
                    } else {
                        self.installing_extensions.remove(&key);
                        self.sync_all_chrome_web_store_tabs();
                    }
                }
                Err(err) => {
                    if let Some(id) = requested_id {
                        self.installing_extensions.remove(&id);
                        self.ext_install_errors.insert(id, err.clone());
                    }
                    self.ext_status = Some(format!("Erreur d'installation : {err}"));
                    self.push_ui_state_all();
                    self.sync_all_chrome_web_store_tabs();
                }
            },
            UserEvent::ExtensionLoadedInWebView2 {
                key,
                result,
                from_install,
            } => match result {
                Ok((wv2_id, wv2_name)) => {
                    #[cfg(debug_assertions)]
                    eprintln!(
                        "[chromanion-ext] loaded key={key} wv2_id={wv2_id} name={wv2_name}"
                    );
                    self.installing_extensions.remove(&key);
                    self.ext_install_errors.remove(&key);
                    let (display_name, should_disable) =
                        if let Ok(mut mgr) = self.ext_manager.write() {
                            mgr.set_wv2_id(&key, wv2_id.clone(), Some(wv2_name));
                            let ext = mgr.find(&key);
                            (
                                ext.map(|e| e.name.clone()).unwrap_or_else(|| key.clone()),
                                ext.map(|e| !e.enabled).unwrap_or(false),
                            )
                        } else {
                            (key.clone(), false)
                        };
                    if should_disable {
                        if let Some(shell_wv) = self.any_normal_shell_webview() {
                            let _ =
                                set_extension_enabled_in_webview2(shell_wv, &wv2_id, false);
                        }
                    }
                    if from_install {
                        self.ext_status =
                            Some(format!("Extension « {display_name} » installée et active."));
                    }
                    self.rebuild_ext_shortcuts();
                    self.sync_private_extensions_in_webview2();
                    self.push_ui_state_all();
                    self.sync_all_chrome_web_store_tabs();
                }
                Err(err) => {
                    #[cfg(debug_assertions)]
                    eprintln!("[chromanion-ext] FAILED key={key}: {err}");
                    self.installing_extensions.remove(&key);
                    if from_install {
                        self.ext_install_errors.insert(
                            key.clone(),
                            format!("Échec du chargement de l'extension : {err}"),
                        );
                    }
                    self.ext_status =
                        Some(format!("Échec du chargement de l'extension : {err}"));
                    self.push_ui_state_all();
                    self.sync_all_chrome_web_store_tabs();
                }
            },
            UserEvent::ExtensionLoadedInPrivateWebView2 { key, result } => {
                if let Ok((wv2_id, _)) = result {
                    self.private_ext_wv2_ids.insert(key, wv2_id);
                    self.push_ui_state_all();
                }
            }
            UserEvent::ExtensionUpdatesChecked {
                manual,
                checked,
                result,
            } => {
                self.ext_update_checking = false;
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                if let Ok(mut mgr) = self.ext_manager.write() {
                    mgr.last_update_check = now;
                    mgr.save();
                }
                match result {
                    Ok(updates) if !updates.is_empty() => {
                        let count = updates.len();
                        let mut names = Vec::new();
                        for upd in updates {
                            let key = upd.key.clone();
                            let new_ver = upd.new_ext.version.clone();
                            let ext_name = upd.new_ext.name.clone();
                            names.push(format!("{ext_name} v{new_ver}"));
                            self.close_all_extension_popups(Some(&key));
                            self.close_all_side_panels(Some(&key));
                            let (old_wv2, staged_dir) =
                                if let Ok(mut mgr) = self.ext_manager.write() {
                                    let old = mgr.find(&key).and_then(|e| e.wv2_id.clone());
                                    let dir = mgr.staged_dir(&key);
                                    mgr.register_or_update(upd.new_ext);
                                    (old, dir)
                                } else {
                                    (None, self.data_dir.join("Extensions").join(&key))
                                };
                            if let Some(shell_wv) = self.any_normal_shell_webview() {
                                if let Some(old_id) = old_wv2 {
                                    let _ = remove_extension_from_webview2(shell_wv, &old_id);
                                }
                                let proxy = self.proxy.clone();
                                let k_clone = key.clone();
                                let _ =
                                    add_extension_to_webview2(shell_wv, &staged_dir, move |res| {
                                        let _ = proxy.send_event(
                                            UserEvent::ExtensionLoadedInWebView2 {
                                                key: k_clone,
                                                result: res,
                                                from_install: false,
                                            },
                                        );
                                    });
                            }
                            if let Some(old_priv_id) = self.private_ext_wv2_ids.remove(&key) {
                                if let Some(priv_wv) = self.any_private_shell_webview() {
                                    let _ = remove_extension_from_webview2(priv_wv, &old_priv_id);
                                }
                            }
                        }
                        self.rebuild_ext_shortcuts();
                        self.sync_private_extensions_in_webview2();
                        self.ext_status = Some(format!(
                            "{count} extension(s) mise(s) à jour : {}.",
                            names.join(", ")
                        ));
                    }
                    Ok(_) => {
                        if manual {
                            self.ext_status = Some(format!(
                                "Toutes vos extensions du Store ({checked}) sont déjà à jour."
                            ));
                        }
                    }
                    Err(err) => {
                        if manual {
                            self.ext_status =
                                Some(format!("Erreur lors de la vérification : {err}"));
                        }
                    }
                }
                self.push_ui_state_all();
            }
            UserEvent::DownloadEvent { is_private, event } => {
                self.handle_download_native_event(is_private, event);
            }
            UserEvent::DownloadSaveAsResolved {
                token,
                selected_path,
            } => {
                resolve_pending_save_as(token, selected_path);
            }
            UserEvent::DownloadRetrySaveAsResolved {
                win_id,
                download_id,
                selected_path,
            } => {
                if let Some(dest_path) = selected_path {
                    self.launch_retry_download_to_path(win_id, download_id, dest_path);
                }
            }
            UserEvent::DownloadRetryReady {
                download_id,
                is_private,
                url,
                dest_path,
                cookie_header,
            } => {
                self.start_retry_download_worker(
                    download_id,
                    is_private,
                    url,
                    dest_path,
                    cookie_header,
                );
            }
            UserEvent::BrowsingDataCleared { summary } => {
                self.refresh_webview2_logins();
                self.settings_status = Some(summary);
                self.push_ui_state_all();
            }
            UserEvent::BrowserProfilesScanned { win_id, profiles } => {
                self.detected_profiles = profiles;
                self.push_detected_profiles(win_id);
            }
            UserEvent::SearchSuggestionsFetched(res) => {
                self.handle_search_suggestions_fetched(res);
            }
            UserEvent::BrowserImportFinished {
                win_id,
                profile,
                options,
                extracted,
            } => {
                self.finish_browser_import(win_id, profile, options, extracted);
            }
            UserEvent::ExternalLaunch(req) => {
                self.handle_external_launch(req, elwt);
            }
            UserEvent::ExitClearComplete { win_id } => {
                if self.close_window_immediate(win_id) {
                    return true;
                }
            }
            UserEvent::SiteSecurityLoaded { win_id, url, info } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    inst.site_info_security = Some((url, info));
                }
                self.push_site_info_state(win_id);
            }
            UserEvent::SiteCookiesLoaded {
                win_id,
                url,
                cookies,
            } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    inst.site_info_cookies = Some((url, cookies));
                    inst.site_info_cookies_loading = false;
                }
                self.push_site_info_state(win_id);
            }
            UserEvent::SiteProfilePermissionsLoaded { win_id, entries } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    inst.site_info_profile_perms = entries;
                }
                self.push_site_info_state(win_id);
            }
            UserEvent::DevToolsTargetResolved {
                win_id,
                tab_id,
                req_seq,
                target_id,
                panel,
                inspect_css,
                start_picker,
            } => {
                self.finish_devtools_target_resolved(
                    win_id,
                    tab_id,
                    req_seq,
                    target_id,
                    panel,
                    inspect_css,
                    start_picker,
                );
            }
            UserEvent::DevToolsMessage { win_id, body } => {
                self.handle_devtools_message(win_id, &body);
            }
            UserEvent::DevToolsAccelerator { win_id, action } => {
                let _ = self.handle_shortcut_action(win_id, action, elwt);
            }
            UserEvent::DevToolsOpenUrl { win_id, url } => {
                self.open_url_from_devtools(win_id, url);
            }
            UserEvent::FindResultsUpdated {
                win_id,
                tab_id,
                seq,
                state,
            } => {
                self.apply_find_result(win_id, tab_id, seq, state);
            }
            UserEvent::ScreenshotBackdropCaptured {
                win_id,
                seq,
                tab_id,
                is_internal,
                initial_mode,
                crop_logical,
                dpi_scale,
                result,
            } => {
                self.finish_screenshot_backdrop_captured(
                    win_id,
                    seq,
                    tab_id,
                    is_internal,
                    initial_mode,
                    crop_logical,
                    dpi_scale,
                    result,
                );
            }
            UserEvent::ScreenshotFullPageCaptured {
                win_id,
                seq,
                tab_id,
                result,
            } => {
                self.finish_screenshot_full_page_captured(win_id, seq, tab_id, result);
            }
            UserEvent::ScreenshotDirectCaptured {
                win_id,
                seq,
                tab_id,
                mode,
                format,
                action,
                region,
                crop_logical,
                dpi_scale,
                page_url,
                page_title,
                is_raw_pdf,
                result,
            } => {
                self.finish_screenshot_direct_captured(
                    win_id,
                    seq,
                    tab_id,
                    mode,
                    format,
                    action,
                    region,
                    crop_logical,
                    dpi_scale,
                    page_url,
                    page_title,
                    is_raw_pdf,
                    result,
                );
            }
            UserEvent::ScreenshotSaveAsResolved {
                win_id,
                format,
                bytes,
                target_path,
                page_url,
            } => {
                self.finish_screenshot_save_as_resolved(
                    win_id,
                    format,
                    bytes,
                    target_path,
                    page_url,
                );
            }
            UserEvent::BrowserRamUpdated { snapshot } => {
                let changed = snapshot.total_ram_mb != self.resources.total_ram_mb
                    || snapshot.process_count != self.resources.process_count;
                if changed {
                    self.resources = snapshot;
                    self.push_ram_patch_visible();
                }
            }
            UserEvent::TaskManagerProcessesCollected {
                target_win_id,
                wv_procs,
                os_procs,
            } => {
                self.handle_task_manager_processes_collected(
                    target_win_id,
                    wv_procs,
                    os_procs,
                );
            }
            UserEvent::DelayedTaskManagerRefresh { target_win_id } => {
                let should_refresh = target_win_id
                    .map(|wid| self.is_window_viewing_tasks(wid))
                    .unwrap_or_else(|| {
                        self
                            .windows
                            .keys()
                            .copied()
                            .any(|wid| self.is_window_viewing_tasks(wid))
                    });
                if should_refresh {
                    self.request_task_manager_refresh(target_win_id);
                }
            }
            UserEvent::AdblockBlocked { .. } => {
                // The latch stays set until the flush, so a burst costs one UI push, not one per request.
                let proxy = self.proxy.clone();
                let spawned = std::thread::Builder::new()
                    .name("chromanion-adblock-debounce".into())
                    .spawn(move || {
                        std::thread::sleep(Duration::from_millis(ADBLOCK_COUNTERS_DEBOUNCE_MS));
                        let _ = proxy.send_event(UserEvent::AdblockCountersFlush);
                    });
                if spawned.is_err() {
                    self.adblock.take_notify_pending();
                    self.push_ui_state_all();
                }
            }
            UserEvent::AdblockCountersFlush => {
                self.adblock.take_notify_pending();
                self.push_ui_state_all();
            }
            UserEvent::AdblockScriptIdRegistered { tab_id, script_id } => {
                self.tab_adblock_script_ids.insert(tab_id, script_id);
            }
            UserEvent::AdblockEngineBuilt {
                result,
                from_update,
            } => {
                self.adblock_updating = false;
                if from_update || result.downloaded_any {
                    self.adblock_status = Some(result.summary.clone());
                }
                self.adblock.apply_built_engine(result);
                self.sync_adblock_scripts_and_cosmetics_all();
                self.push_ui_state_all();
            }
            UserEvent::AppUpdateChecked { manual, result } => {
                self.handle_app_update_checked(manual, result);
            }
            UserEvent::AppUpdateDownloadProgress { bytes, total } => {
                self.updater.bytes_downloaded = bytes;
                if total.is_some() {
                    self.updater.total_bytes = total;
                }
                self.push_ui_state_all();
            }
            UserEvent::AppUpdateDownloaded { result } => {
                if self.handle_app_update_downloaded(result) {
                    return true;
                }
            }
            UserEvent::TabAudioChanged { tab_id, playing } => {
                if let Some((win_id, true)) = self.session.set_tab_audible(tab_id, playing) {
                    if let Some(wv) = self
                        .windows
                        .get(&win_id)
                        .and_then(|inst| inst.tab_webviews.get(&tab_id))
                    {
                        query_tab_media_state(wv);
                    }
                    self.push_ui_state_all();
                    self.push_media_hub_state_all();
                }
            }
            UserEvent::MediaControlCompleted {
                win_id,
                tab_id,
                action,
                outcome,
            } => {
                self.handle_media_control_completed(win_id, tab_id, action, outcome);
            }
            UserEvent::MediaHubRefreshTick => {
                self.handle_media_hub_refresh_tick();
            }
            UserEvent::PersistenceFlushTick => {
                self.flush_dirty_persistence();
            }
            UserEvent::MemorySaverTick => {
                self.run_memory_saver_sweep();
            }
            UserEvent::QuickPeekContentMessage { win_id, seq, body } => {
                if self.handle_quick_peek_content_message(win_id, seq, &body, elwt) {
                    return true;
                }
            }
            UserEvent::QuickPeekTitleChanged { win_id, seq, title } => {
                self.handle_quick_peek_title_changed(win_id, seq, title);
            }
            UserEvent::QuickPeekNavigation { win_id, seq, url } => {
                self.handle_quick_peek_navigation(win_id, seq, url);
            }
            UserEvent::QuickPeekPageLoad {
                win_id,
                seq,
                started,
                url,
            } => {
                self.handle_quick_peek_page_load(win_id, seq, started, url);
            }
            UserEvent::QuickPeekFaviconChanged {
                win_id,
                seq,
                favicon_uri,
                png_bytes,
            } => {
                self.handle_quick_peek_favicon_changed(win_id, seq, favicon_uri, png_bytes);
            }
            UserEvent::QuickPeekNewWindow {
                win_id,
                seq,
                url,
                disposition,
            } => {
                self.handle_quick_peek_new_window(win_id, seq, url, disposition, elwt);
            }
        }
        false
    }
}
