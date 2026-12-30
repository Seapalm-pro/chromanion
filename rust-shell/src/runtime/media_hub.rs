//! Global Media Controller floating popover (`media-hub.html`) and Picture-in-Picture (PiP) orchestration.

use super::*;

impl BrowserRuntime {
    pub(in crate::runtime) fn collect_media_hub_items(&self, viewer_win_id: u64) -> Vec<MediaHubItem> {
        let viewer_private = self.session.is_window_private(viewer_win_id);
        let active_tab_in_viewer = self
            .session
            .window(viewer_win_id)
            .and_then(|w| w.active_tab_id());
        let is_dark = matches!(self.effective_tao_theme(viewer_private), TaoTheme::Dark);
        let fav_guard = self.favicons.read().ok();
        let mut items = Vec::new();

        for win in &self.session.windows {
            if win.is_private != viewer_private {
                continue;
            }
            for ws in &win.workspaces {
                let ws_color = if win.is_private {
                    "#9d86f5".to_string()
                } else {
                    self.resolve_color_hex(&ws.color, is_dark)
                };
                for tab in &ws.tabs {
                    if tab.is_internal()
                        || !matches!(tab.load_state, TabLoadState::Loaded | TabLoadState::Loading)
                    {
                        continue;
                    }
                    let m = self.tab_media.get(&tab.id);
                    let relevant = tab.is_audible
                        || tab.in_pip
                        || m.map(|st| st.is_relevant(tab.is_audible)).unwrap_or(false);
                    if !relevant {
                        continue;
                    }

                    let domain = normalize_site_domain(&tab.url).unwrap_or_else(|| tab.url.clone());
                    let favicon_key = fav_guard.as_ref().and_then(|favs| {
                        tab.favicon_key
                            .as_deref()
                            .filter(|k| favs.has_key(k, win.is_private))
                            .map(|k| k.to_string())
                            .or_else(|| favs.lookup_key_for_url(&tab.url, win.is_private))
                    });

                    let tab_title = tab.display_title();
                    let media_title = m
                        .map(|st| st.title.trim())
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| tab_title.clone());
                    let media_artist = m
                        .map(|st| st.artist.trim())
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| domain.clone());
                    let media_album = m.map(|st| st.album.clone()).unwrap_or_default();
                    let artwork_url = m.and_then(|st| st.artwork_url.clone());
                    let is_playing =
                        m.map(|st| st.is_playing).unwrap_or(false) || tab.is_audible;
                    let has_video = m.map(|st| st.has_video).unwrap_or(false) || tab.in_pip;
                    let can_pip = m.map(|st| st.can_pip).unwrap_or(false) || tab.in_pip;
                    let in_pip = tab.in_pip || m.map(|st| st.in_pip).unwrap_or(false);
                    let current_time = m.map(|st| st.current_time).unwrap_or(0.0);
                    let duration = m.map(|st| st.duration).unwrap_or(0.0);
                    let is_live = m.map(|st| st.is_live).unwrap_or(false);
                    let can_seek = m.map(|st| st.can_seek).unwrap_or(false);
                    let can_prev = m.map(|st| st.can_prev).unwrap_or(false);
                    let can_next = m.map(|st| st.can_next).unwrap_or(false);
                    let updated_at_ms = m.map(|st| st.updated_at_ms).unwrap_or(0);

                    items.push(MediaHubItem {
                        tab_id: tab.id,
                        window_id: win.id,
                        workspace_id: ws.id,
                        workspace_name: ws.name.clone(),
                        workspace_color: ws_color.clone(),
                        is_active_tab: win.id == viewer_win_id
                            && active_tab_in_viewer == Some(tab.id),
                        is_current_window: win.id == viewer_win_id,
                        is_private: win.is_private,
                        tab_title,
                        url: tab.url.clone(),
                        domain,
                        favicon_key,
                        media_title,
                        media_artist,
                        media_album,
                        artwork_url,
                        is_playing,
                        is_audible: tab.is_audible,
                        is_muted: tab.is_muted,
                        has_video,
                        can_pip,
                        in_pip,
                        current_time,
                        duration,
                        is_live,
                        can_seek,
                        can_prev,
                        can_next,
                        updated_at_ms,
                    });
                }
            }
        }

        sort_media_hub_items(&mut items);
        items
    }

    /// Returns `(media_count, playing_count, pip_count, active_tab_has_video, active_tab_in_pip)`
    /// scoped to the viewer window's privacy mode (normal vs InPrivate).
    pub(in crate::runtime) fn media_summary_for_window(
        &self,
        win_id: u64,
    ) -> (usize, usize, usize, bool, bool) {
        let viewer_private = self.session.is_window_private(win_id);
        let active_tab_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
        let mut total = 0usize;
        let mut playing = 0usize;
        let mut pip = 0usize;
        let mut active_has_video = false;
        let mut active_in_pip = false;

        for win in &self.session.windows {
            if win.is_private != viewer_private {
                continue;
            }
            for ws in &win.workspaces {
                for tab in &ws.tabs {
                    if tab.is_internal()
                        || !matches!(tab.load_state, TabLoadState::Loaded | TabLoadState::Loading)
                    {
                        continue;
                    }
                    let m = self.tab_media.get(&tab.id);
                    let relevant = tab.is_audible
                        || tab.in_pip
                        || m.map(|st| st.is_relevant(tab.is_audible)).unwrap_or(false);
                    if relevant {
                        total += 1;
                        if tab.is_audible || m.map(|st| st.is_playing).unwrap_or(false) {
                            playing += 1;
                        }
                        if tab.in_pip || m.map(|st| st.in_pip).unwrap_or(false) {
                            pip += 1;
                        }
                    }
                    if win.id == win_id && active_tab_id == Some(tab.id) {
                        active_has_video =
                            m.map(|st| st.can_pip || st.has_video).unwrap_or(false) || tab.in_pip;
                        active_in_pip = tab.in_pip || m.map(|st| st.in_pip).unwrap_or(false);
                    }
                }
            }
        }

        (total, playing, pip, active_has_video, active_in_pip)
    }

    pub(in crate::runtime) fn schedule_media_hub_refresh_tick(&mut self) {
        if self.media_hub_refresh_scheduled {
            return;
        }
        if !self.windows.values().any(|w| w.media_hub_open) {
            return;
        }
        self.media_hub_refresh_scheduled = true;
        let proxy = self.proxy.clone();
        std::thread::Builder::new()
            .name("chromanion-media-tick".into())
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(1000));
                let _ = proxy.send_event(UserEvent::MediaHubRefreshTick);
            })
            .ok();
    }

    pub(in crate::runtime) fn handle_media_hub_refresh_tick(&mut self) {
        self.media_hub_refresh_scheduled = false;
        let open_wins: Vec<u64> = self
            .windows
            .iter()
            .filter(|(_, inst)| inst.media_hub_open && !inst.window_minimized)
            .map(|(&wid, _)| wid)
            .collect();
        if open_wins.is_empty() {
            return;
        }

        // Refresh timestamps only on tabs that currently have media or audio
        for inst in self.windows.values() {
            for (&tid, wv) in &inst.tab_webviews {
                let has_interest = self.tab_media.contains_key(&tid)
                    || self
                        .session
                        .find_tab(tid)
                        .map(|(_, _, t)| t.is_audible || t.in_pip)
                        .unwrap_or(false);
                if has_interest {
                    query_tab_media_state(wv);
                }
            }
        }
        for wid in open_wins {
            self.push_media_hub_state(wid);
        }
        self.schedule_media_hub_refresh_tick();
    }

    pub(in crate::runtime) fn close_media_hub(&mut self, win_id: u64, from_blur: bool) {
        let was_open = if let Some(inst) = self.windows.get_mut(&win_id) {
            if inst.media_hub_open {
                if from_blur
                    && inst
                        .media_hub_opened_at
                        .map(|t| t.elapsed() < Duration::from_millis(220))
                        .unwrap_or(false)
                {
                    return;
                }
                inst.media_hub_open = false;
                inst.media_hub_opened_at = None;
                inst.media_hub_status = None;
                inst.media_hub_closed_at = Some(Instant::now());
                if from_blur {
                    inst.media_hub_blur_closed_at = Some(Instant::now());
                } else {
                    inst.media_hub_blur_closed_at = None;
                }
                if let Some(mh_wv) = &inst.media_hub_webview {
                    let _ = mh_wv.set_visible(false);
                    #[cfg(target_os = "windows")]
                    let _ = mh_wv.set_memory_usage_level(MemoryUsageLevel::Low);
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

    pub(in crate::runtime) fn toggle_media_hub(
        &mut self,
        win_id: u64,
        anchor_x: Option<f64>,
        anchor_y: Option<f64>,
    ) {
        let (is_open, recently_blur_closed) = match self.windows.get_mut(&win_id) {
            Some(inst) => {
                let recent = inst
                    .media_hub_blur_closed_at
                    .map(|t| t.elapsed() < Duration::from_millis(280))
                    .unwrap_or(false);
                if recent {
                    inst.media_hub_blur_closed_at = None;
                }
                if anchor_x.is_some() {
                    inst.media_hub_anchor_x = anchor_x;
                }
                if anchor_y.is_some() {
                    inst.media_hub_anchor_y = anchor_y;
                }
                (inst.media_hub_open, recent)
            }
            None => return,
        };
        if is_open {
            self.close_media_hub(win_id, false);
            return;
        }
        if recently_blur_closed {
            return;
        }

        self.hide_tab_hover_preview(win_id);
        self.close_app_menu(win_id, false);
        self.close_site_info(win_id, false);
        self.close_extension_popup(win_id);

        // Ping loaded same-mode tabs for fresh media timestamps immediately
        let viewer_private = self.session.is_window_private(win_id);
        for (&wid, inst) in &self.windows {
            if self.session.is_window_private(wid) != viewer_private {
                continue;
            }
            for wv in inst.tab_webviews.values() {
                query_tab_media_state(wv);
            }
        }

        let need_create = self
            .windows
            .get(&win_id)
            .map(|inst| inst.media_hub_webview.is_none())
            .unwrap_or(false);

        if need_create {
            let (is_private, is_dark, rect, mw, mh, scale) = match self.windows.get(&win_id) {
                Some(inst) => {
                    let (r, mw, mh) = inst.media_hub_rect(&self.session.settings);
                    let dark = matches!(self.effective_tao_theme(inst.is_private), TaoTheme::Dark);
                    (inst.is_private, dark, r, mw, mh, inst.window.scale_factor())
                }
                None => return,
            };

            let mh_url = if cfg!(target_os = "windows") {
                "http://chromanion-ui.localhost/media-hub.html"
            } else {
                "chromanion-ui://localhost/media-hub.html"
            };
            let bg_rgba = if is_private {
                (31, 28, 43, 255)
            } else if is_dark {
                (30, 32, 38, 255)
            } else {
                (255, 255, 255, 255)
            };

            let proxy = self.proxy.clone();
            let favicons = Arc::clone(&self.favicons);
            #[cfg(target_os = "windows")]
            let shared_env = self.shared_webview2_env.clone();
            let builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
                .with_incognito(is_private)
                .with_background_color(bg_rgba)
                .with_focused(!self.headless)
                .with_custom_protocol("chromanion-ui".into(), move |_id, req| {
                    let path = req.uri().path();
                    if let Some(fav_key) = path.strip_prefix("/favicon/") {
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
                    } else {
                        Response::builder()
                            .header(CONTENT_TYPE, "text/html; charset=utf-8")
                            .body(Cow::Borrowed(MEDIA_HUB_HTML.as_bytes()))
                            .unwrap()
                    }
                })
                .with_url(mh_url)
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
                Ok(mh_wv) => {
                    apply_reputation_checking_setting(&mh_wv, self.session.settings.smartscreen_enabled);
                    #[cfg(target_os = "windows")]
                    bring_webview_to_top_rounded(&mh_wv, mw, mh, scale, 10.0);
                    let _ = mh_wv.set_visible(true);
                    if !self.headless {
                        let _ = mh_wv.focus();
                    }
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        inst.media_hub_webview = Some(mh_wv);
                        inst.media_hub_open = true;
                        inst.media_hub_opened_at = Some(Instant::now());
                        inst.media_hub_blur_closed_at = None;
                        inst.media_hub_status = None;
                        inst.media_hub_closed_at = None;
                    }
                    self.push_media_hub_state(win_id);
                    self.push_ui_state(win_id);
                    self.schedule_media_hub_refresh_tick();
                }
                Err(err) => {
                    eprintln!("[chromanion] failed to create floating media-hub webview: {err}");
                }
            }
        } else {
            if let Some(inst) = self.windows.get_mut(&win_id) {
                let (rect, mw, mh) = inst.media_hub_rect(&self.session.settings);
                let scale = inst.window.scale_factor();
                inst.media_hub_open = true;
                inst.media_hub_opened_at = Some(Instant::now());
                inst.media_hub_blur_closed_at = None;
                inst.media_hub_status = None;
                inst.media_hub_closed_at = None;
                if let Some(mh_wv) = &inst.media_hub_webview {
                    #[cfg(target_os = "windows")]
                    let _ = mh_wv.set_memory_usage_level(MemoryUsageLevel::Normal);
                    let _ = mh_wv.set_bounds(rect);
                    #[cfg(target_os = "windows")]
                    bring_webview_to_top_rounded(mh_wv, mw, mh, scale, 10.0);
                    let _ = mh_wv.set_visible(true);
                    if !self.headless {
                        let _ = mh_wv.focus();
                    }
                }
            }
            self.push_media_hub_state(win_id);
            self.push_ui_state(win_id);
            self.schedule_media_hub_refresh_tick();
        }
    }

    pub(in crate::runtime) fn push_media_hub_state(&self, win_id: u64) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        if !inst.media_hub_open {
            return;
        }
        let Some(mh_wv) = &inst.media_hub_webview else {
            return;
        };

        let effective_theme = match self.effective_tao_theme(inst.is_private) {
            TaoTheme::Dark => "dark".to_string(),
            _ => "light".to_string(),
        };
        let active_tab_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
        let snapshot = MediaHubSnapshot {
            effective_theme,
            is_private: inst.is_private,
            accent_color: self.accent_css_for_window(win_id),
            active_tab_id,
            items: self.collect_media_hub_items(win_id),
            status_message: inst.media_hub_status.clone(),
        };
        if let Ok(json) = serde_json::to_string(&snapshot) {
            let script = format!(
                "window.__chromanionMediaHubRender && window.__chromanionMediaHubRender({json});"
            );
            let _ = mh_wv.evaluate_script(&script);
        }
    }

    pub(in crate::runtime) fn push_media_hub_state_all(&self) {
        let open_wins: Vec<u64> = self
            .windows
            .iter()
            .filter(|(_, inst)| inst.media_hub_open)
            .map(|(&wid, _)| wid)
            .collect();
        for wid in open_wins {
            self.push_media_hub_state(wid);
        }
    }

    pub(in crate::runtime) fn handle_tab_media_state_update(
        &mut self,
        tab_id: u64,
        state: TabMediaState,
    ) {
        let Some((win_id, _, _)) = self.session.find_tab(tab_id) else {
            return;
        };
        let prev = self.tab_media.get(&tab_id);
        let pip_changed = self
            .session
            .set_tab_in_pip(tab_id, state.in_pip)
            .map(|(_, ch)| ch)
            .unwrap_or(false);

        let structural_changed = match prev {
            None => state.has_media || state.is_playing || state.in_pip,
            Some(p) => {
                p.has_media != state.has_media
                    || p.has_video != state.has_video
                    || p.is_playing != state.is_playing
                    || p.in_pip != state.in_pip
                    || p.can_pip != state.can_pip
                    || p.title != state.title
                    || p.artist != state.artist
                    || p.artwork_url != state.artwork_url
                    || p.is_live != state.is_live
                    || p.can_prev != state.can_prev
                    || p.can_next != state.can_next
            }
        };

        if state.has_media || state.is_playing || state.in_pip {
            self.tab_media.insert(tab_id, state);
        } else {
            self.tab_media.remove(&tab_id);
        }

        if pip_changed {
            // Keep PiP tab WebView at Normal memory priority when active in background
            self.sync_active_webview(win_id);
        }
        if structural_changed || pip_changed {
            self.push_ui_state_all();
        }
        self.push_media_hub_state_all();
    }

    pub(in crate::runtime) fn execute_media_action_on_tab(
        &mut self,
        caller_win_id: u64,
        tab_id: u64,
        action: MediaControlAction,
    ) {
        let Some((target_win_id, _, _)) = self.session.find_tab(tab_id) else {
            return;
        };
        // Enforce strict privacy isolation between normal and InPrivate windows
        if self.session.is_window_private(caller_win_id)
            != self.session.is_window_private(target_win_id)
        {
            return;
        }
        if let Some(inst) = self.windows.get_mut(&caller_win_id) {
            inst.media_hub_status = None;
        }
        let Some(wv) = self
            .windows
            .get(&target_win_id)
            .and_then(|inst| inst.tab_webviews.get(&tab_id))
        else {
            return;
        };
        let proxy = self.proxy.clone();
        execute_media_control_with_user_gesture(wv, action, move |outcome| {
            let _ = proxy.send_event(UserEvent::MediaControlCompleted {
                win_id: caller_win_id,
                tab_id,
                action,
                outcome,
            });
        });
    }

    pub(in crate::runtime) fn handle_media_control_completed(
        &mut self,
        win_id: u64,
        tab_id: u64,
        action: MediaControlAction,
        outcome: MediaControlOutcome,
    ) {
        let mut changed = false;
        if let Some(in_pip) = outcome.in_pip {
            if let Some((_, true)) = self.session.set_tab_in_pip(tab_id, in_pip) {
                changed = true;
            }
            if let Some(st) = self.tab_media.get_mut(&tab_id) {
                if st.in_pip != in_pip {
                    st.in_pip = in_pip;
                    changed = true;
                }
            }
        }
        if let Some(is_playing) = outcome.is_playing {
            if let Some(st) = self.tab_media.get_mut(&tab_id) {
                if st.is_playing != is_playing {
                    st.is_playing = is_playing;
                    changed = true;
                }
            }
        }
        if let Some(err) = outcome.error {
            if let Some(inst) = self.windows.get_mut(&win_id) {
                inst.media_hub_status = Some(err);
            }
        } else if !outcome.ok {
            if let Some(inst) = self.windows.get_mut(&win_id) {
                inst.media_hub_status = Some("Action média non prise en charge sur cet onglet.".to_string());
            }
        } else if action.is_pip_action() {
            if let Some(inst) = self.windows.get_mut(&win_id) {
                inst.media_hub_status = None;
            }
        }

        // Request an immediate state refresh from the tab so timestamps & play state stay exact
        if let Some((target_wid, _, _)) = self.session.find_tab(tab_id) {
            if let Some(wv) = self
                .windows
                .get(&target_wid)
                .and_then(|inst| inst.tab_webviews.get(&tab_id))
            {
                query_tab_media_state(wv);
            }
            if changed {
                self.sync_active_webview(target_wid);
            }
        }

        if changed {
            self.push_ui_state_all();
        }
        self.push_media_hub_state_all();
    }

    pub(in crate::runtime) fn handle_toggle_pip(
        &mut self,
        win_id: u64,
        explicit_tab_id: Option<u64>,
    ) {
        if let Some(tid) = explicit_tab_id {
            self.execute_media_action_on_tab(win_id, tid, MediaControlAction::TogglePip);
            return;
        }

        let viewer_private = self.session.is_window_private(win_id);
        let active_tab_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
        let mut candidates = Vec::new();

        for win in &self.session.windows {
            if win.is_private != viewer_private {
                continue;
            }
            let win_active = win.active_tab_id();
            for ws in &win.workspaces {
                for tab in &ws.tabs {
                    if tab.is_internal()
                        || !matches!(tab.load_state, TabLoadState::Loaded | TabLoadState::Loading)
                    {
                        continue;
                    }
                    let m = self.tab_media.get(&tab.id);
                    let in_pip = tab.in_pip || m.map(|st| st.in_pip).unwrap_or(false);
                    let can_pip = m.map(|st| st.can_pip || st.has_video).unwrap_or(false) || in_pip;
                    let is_playing =
                        tab.is_audible || m.map(|st| st.is_playing).unwrap_or(false);
                    if in_pip || can_pip {
                        candidates.push(PipCandidate {
                            tab_id: tab.id,
                            is_current_window: win.id == win_id,
                            is_active: win.id == win_id && win_active == Some(tab.id),
                            in_pip,
                            is_playing,
                            can_pip,
                            updated_at_ms: m.map(|st| st.updated_at_ms).unwrap_or(0),
                        });
                    }
                }
            }
        }

        match resolve_pip_shortcut_target(active_tab_id, &candidates) {
            Some(PipDecision::Exit(tid)) => {
                self.execute_media_action_on_tab(win_id, tid, MediaControlAction::ExitPip);
            }
            Some(PipDecision::Enter(tid)) => {
                self.execute_media_action_on_tab(win_id, tid, MediaControlAction::EnterPip);
            }
            None => {
                // Fallback: try directly on the active external tab in case a <video> exists
                // before any media event fired.
                if let Some(aid) = active_tab_id {
                    let is_loaded_ext = self
                        .windows
                        .get(&win_id)
                        .map(|inst| inst.tab_webviews.contains_key(&aid))
                        .unwrap_or(false);
                    if is_loaded_ext {
                        self.execute_media_action_on_tab(
                            win_id,
                            aid,
                            MediaControlAction::TogglePip,
                        );
                    }
                }
            }
        }
    }

    pub(in crate::runtime) fn focus_media_tab(&mut self, caller_win_id: u64, tab_id: u64) {
        self.close_media_hub(caller_win_id, false);
        let Some((target_win_id, _, _)) = self.session.find_tab(tab_id) else {
            return;
        };
        if self.session.is_window_private(caller_win_id)
            != self.session.is_window_private(target_win_id)
        {
            return;
        }
        if let Some(inst) = self.windows.get_mut(&target_win_id) {
            if !inst.window.is_minimized() {
                inst.has_ever_focused = true;
            }
            inst.overlay_open = false;
        }
        let (wid, mutation) = self.session.activate_tab(tab_id);
        if let Some(w) = wid {
            if w != caller_win_id {
                self.focus_window(w);
            }
            self.apply_mutation(w, mutation);
        }
    }

    pub(in crate::runtime) fn pause_all_media(&mut self, caller_win_id: u64) {
        let playing_tabs: Vec<u64> = self
            .collect_media_hub_items(caller_win_id)
            .into_iter()
            .filter(|it| it.is_playing || it.is_audible)
            .map(|it| it.tab_id)
            .collect();
        for tid in playing_tabs {
            self.execute_media_action_on_tab(caller_win_id, tid, MediaControlAction::Pause);
        }
    }
}
