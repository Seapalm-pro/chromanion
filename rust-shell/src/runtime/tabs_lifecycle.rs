//! Tab WebView creation, deferred activation, navigation, zoom, reparenting, and Memory Saver sweeps.

use super::*;

impl BrowserRuntime {
    /// Core lazy-loading synchronizer for a specific window:
    /// - Never spawns ANY tab WebView in this window while it has never received focus
    ///   (protects both minimized startup AND background restored windows in multi-window!).
    /// - Hides all non-visible WebViews without destroying them (`MemoryUsageLevel::Low`).
    /// - Spawns child WebView(s) ONLY for the currently visible external tab(s)
    ///   (1 tab normally, or both visible panes in Split View) using `.with_incognito(is_private)`.
    pub(in crate::runtime) fn sync_active_webview(&mut self, win_id: u64) {
        let Some((
            has_ever_focused,
            window_focused,
            window_minimized,
            overlay_open,
            split_drop_open,
            quick_peek_open,
            is_private,
        )) = self.windows.get(&win_id).map(|w| {
            (
                w.has_ever_focused,
                w.window_focused,
                w.window_minimized,
                w.overlay_open,
                w.split_drop_overlay_open,
                w.is_quick_peek_open(),
                w.is_private,
            )
        }) else {
            return;
        };

        // Strict focus gate per window: unfocused/minimized restored windows stay at 0 WebViews.
        if !has_ever_focused && (!window_focused || window_minimized) {
            return;
        }

        let content_hidden = overlay_open || split_drop_open || quick_peek_open;

        // Collect all currently visible tab targets with their exact target bounds.
        let visible_targets: Vec<(u64, String, bool, Rect)> = {
            let Some(inst) = self.windows.get(&win_id) else {
                return;
            };
            let Some(win) = self.session.window(win_id) else {
                return;
            };
            let settings = &self.session.settings;
            if let Some(sv) = win.active_split() {
                let rects = inst.split_pane_rects(settings, sv);
                let mut out = Vec::with_capacity(sv.pane_tab_ids.len());
                for (&tid, &rect) in sv.pane_tab_ids.iter().zip(rects.iter()) {
                    if let Some((_, t)) = win.find_tab(tid) {
                        out.push((t.id, t.url.clone(), t.is_internal(), rect));
                    }
                }
                out
            } else if let Some(t) = win.active_tab() {
                vec![(
                    t.id,
                    t.url.clone(),
                    t.is_internal(),
                    inst.content_rect(settings),
                )]
            } else {
                Vec::new()
            }
        };

        let visible_id_set: HashSet<u64> = visible_targets.iter().map(|(id, _, _, _)| *id).collect();

        let pip_ids: HashSet<u64> = self
            .session
            .window(win_id)
            .map(|w| {
                w.workspaces
                    .iter()
                    .flat_map(|ws| ws.tabs.iter())
                    .filter(|t| t.in_pip)
                    .map(|t| t.id)
                    .collect()
            })
            .unwrap_or_default();

        if let Some(inst) = self.windows.get(&win_id) {
            for (&tid, wv) in &inst.tab_webviews {
                let is_vis = visible_id_set.contains(&tid);
                if !is_vis || content_hidden {
                    let _ = wv.set_visible(false);
                    #[cfg(target_os = "windows")]
                    if !is_vis && !pip_ids.contains(&tid) {
                        let _ = wv.set_memory_usage_level(MemoryUsageLevel::Low);
                    }
                }
            }
            if let Some(sp) = &inst.side_panel {
                if content_hidden {
                    let _ = sp.webview.set_visible(false);
                } else {
                    if let Some(sp_rect) = inst.side_panel_rect(&self.session.settings) {
                        let _ = sp.webview.set_bounds(sp_rect);
                    }
                    let _ = sp.webview.set_visible(true);
                }
            }
            if let Some(dt) = &inst.devtools {
                if content_hidden || !dt.visible {
                    let _ = dt.webview.set_visible(false);
                } else {
                    if let Some(dt_rect) = inst.devtools_webview_rect(&self.session.settings) {
                        let _ = dt.webview.set_bounds(dt_rect);
                    }
                    let _ = dt.webview.set_visible(true);
                }
            }
            if content_hidden {
                if let Some(fb_wv) = &inst.find_bar_webview {
                    let _ = fb_wv.set_visible(false);
                }
                if let Some(sc_wv) = &inst.screenshot_webview {
                    let _ = sc_wv.set_visible(false);
                }
            }
        }

        if content_hidden {
            if overlay_open {
                self.close_extension_popup(win_id);
                if !self.headless {
                    if let Some(inst) = self.windows.get(&win_id) {
                        let _ = inst.shell_webview.focus();
                    }
                }
            }
            return;
        }

        let mut spawned_any = false;
        for (tab_id, url, is_internal, bounds) in visible_targets {
            if is_internal {
                if let Some(inst) = self.windows.get(&win_id) {
                    if let Some(wv) = inst.tab_webviews.get(&tab_id) {
                        let _ = wv.set_visible(false);
                    }
                }
                continue;
            }

            let already_exists = if let Some(inst) = self.windows.get(&win_id) {
                if let Some(existing) = inst.tab_webviews.get(&tab_id) {
                    #[cfg(target_os = "windows")]
                    let _ = existing.set_memory_usage_level(MemoryUsageLevel::Normal);
                    let _ = existing.set_bounds(bounds);
                    let _ = existing.set_visible(true);
                    true
                } else {
                    false
                }
            } else {
                return;
            };

            if already_exists {
                continue;
            }

            // First display of a deferred tab: spawn its child WebView on this window now!
            match self.spawn_tab_webview(win_id, tab_id, &url, bounds, is_private) {
                Ok(wv) => {
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        inst.tab_webviews.insert(tab_id, wv);
                    }
                    self.session
                        .set_tab_load_state(tab_id, TabLoadState::Loading);
                    spawned_any = true;
                }
                Err(err) => {
                    eprintln!("[chromanion] failed to spawn webview for tab {tab_id}: {err}");
                }
            }
        }

        if spawned_any {
            if let Some(w) = self.session.window_mut(win_id) {
                w.stamp_active_tab_now();
            }
            self.sync_devtools_for_active_tab(win_id);
        }
        self.reposition_find_bar(win_id);
        self.reposition_screenshot_overlay(win_id);
    }

    pub(in crate::runtime) fn spawn_tab_webview(
        &mut self,
        win_id: u64,
        tab_id: u64,
        url: &str,
        bounds: Rect,
        is_private: bool,
    ) -> wry::Result<WebView> {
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
            .with_bounds(bounds)
            .with_initialization_script(CONTENT_INIT_SCRIPT)
            .with_initialization_script(&adblock_init_script)
            .with_ipc_handler(move |req| {
                let _ = proxy_ipc.send_event(UserEvent::ContentMessage {
                    tab_id,
                    body: req.into_body(),
                });
            })
            .with_document_title_changed_handler(move |title| {
                let _ = proxy_title.send_event(UserEvent::TabTitleChanged { tab_id, title });
            })
            .with_navigation_handler(move |nav_url| {
                let _ = proxy_nav.send_event(UserEvent::TabNavigation {
                    tab_id,
                    url: nav_url,
                });
                true
            })
            .with_on_page_load_handler(move |evt, page_url| {
                let started = matches!(evt, PageLoadEvent::Started);
                let _ = proxy_load.send_event(UserEvent::TabPageLoad {
                    tab_id,
                    started,
                    url: page_url,
                });
            })
            .with_new_window_req_handler(move |new_url, _features| {
                let (disposition, user_modifier) = current_link_modifier_disposition();
                let _ = proxy_win.send_event(UserEvent::TabNewWindow {
                    source_tab_id: tab_id,
                    url: new_url,
                    disposition,
                    user_modifier,
                });
                NewWindowResponse::Deny
            });

        #[cfg(target_os = "windows")]
        let builder = apply_shared_webview2_env(builder, shared_env.as_ref());

        let window = &self.windows.get(&win_id).expect("window exists").window;
        #[cfg(target_os = "windows")]
        let owner_hwnd = window.hwnd();
        #[cfg(not(target_os = "windows"))]
        let owner_hwnd = 0isize;
        let wv = builder.build_as_child(window)?;
        let (zoom_ov, muted) = self
            .session
            .find_tab(tab_id)
            .map(|(_, _, t)| (t.zoom_percent, t.is_muted))
            .unwrap_or((None, false));
        apply_tab_webview_settings(&wv, &self.session.settings, zoom_ov, muted);
        let dl_proxy = self.proxy.clone();
        let save_as_proxy = self.proxy.clone();
        if let Err(err) = attach_webview2_download_handler(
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
        ) {
            eprintln!("[chromanion] failed to attach download handler for tab {tab_id}: {err}");
        }
        let fav_proxy = self.proxy.clone();
        if let Err(err) = attach_webview2_favicon_handler(&wv, move |favicon_uri, png_bytes| {
            let _ = fav_proxy.send_event(UserEvent::TabFaviconChanged {
                tab_id,
                favicon_uri,
                png_bytes,
            });
        }) {
            eprintln!("[chromanion] failed to attach favicon handler for tab {tab_id}: {err}");
        }
        let audio_proxy = self.proxy.clone();
        if let Err(err) = attach_webview2_audio_changed_handler(&wv, move |playing| {
            let _ = audio_proxy.send_event(UserEvent::TabAudioChanged { tab_id, playing });
        }) {
            eprintln!("[chromanion] failed to attach audio handler for tab {tab_id}: {err}");
        }
        let accel_proxy = self.proxy.clone();
        if let Err(err) = attach_webview2_accelerator_handler(
            &wv,
            Arc::clone(&self.browser_shortcuts),
            Arc::clone(&self.ext_shortcuts),
            Arc::clone(&self.shortcut_capture_active),
            move |event| {
                let _ = accel_proxy.send_event(UserEvent::TabAccelerator { tab_id, event });
            },
        ) {
            eprintln!("[chromanion] failed to attach accelerator handler for tab {tab_id}: {err}");
        }
        let cm_proxy = self.proxy.clone();
        if let Err(err) = attach_webview2_context_menu_handler(
            &wv,
            tab_id,
            Arc::clone(&self.context_menu_shared),
            move |action| {
                let _ = cm_proxy.send_event(UserEvent::ContextMenuAction { tab_id, action });
            },
        ) {
            eprintln!("[chromanion] failed to attach context menu handler for tab {tab_id}: {err}");
        }
        let perm_store = self.permissions_store_for_window(win_id);
        attach_webview2_permission_handler(&wv, perm_store, self.headless);
        self.adblock.set_tab_url(tab_id, url);
        let adblock_proxy = self.proxy.clone();
        if let Err(err) = attach_webview2_adblock_handler(
            &wv,
            tab_id,
            Arc::clone(&self.adblock),
            move |tid| {
                let _ = adblock_proxy.send_event(UserEvent::AdblockBlocked { tab_id: tid });
            },
        ) {
            eprintln!("[chromanion] failed to attach adblock handler for tab {tab_id}: {err}");
        }
        // Navigate ONLY after WebResourceRequested / permission / download / audio COM handlers
        // are attached so initial page loads never race ahead of the native adblocker.
        let _ = wv.load_url(url);
        Ok(wv)
    }

    pub(in crate::runtime) fn remove_tab_webview_anywhere(&mut self, tab_id: u64) -> Option<u64> {
        self.adblock.remove_tab_stats(tab_id);
        self.tab_adblock_script_ids.remove(&tab_id);
        self.tab_media.remove(&tab_id);
        let _ = self.session.set_tab_in_pip(tab_id, false);
        for (&wid, inst) in &mut self.windows {
            inst.tab_find_sessions.remove(&tab_id);
            inst.tab_find_fallback_used.remove(&tab_id);
            if let Some(dt) = &mut inst.devtools {
                if dt.attached_tab_id == tab_id {
                    // Mark target dead so re-spawning this tab (internal->web or Memory Saver wake)
                    // always re-queries Target.getTargetInfo and re-attaches live!
                    dt.target_id.clear();
                    dt.device_mode = false;
                }
            }
            if let Some(wv) = inst.tab_webviews.remove(&tab_id) {
                let _ = wv.set_visible(false);
                drop(wv);
                return Some(wid);
            }
        }
        None
    }

    /// Attempts zero-reload live reparenting of an existing tab WebView2 child HWND
    /// from `src_wid` to `dst_wid` (normal windows only, preserving video/scroll/DOM state).
    /// Returns `true` if the live WebView was moved and attached to `dst_wid`.
    pub(in crate::runtime) fn reparent_tab_webview(
        &mut self,
        tab_id: u64,
        src_wid: u64,
        dst_wid: u64,
        prev_load_state: TabLoadState,
    ) -> bool {
        if src_wid == dst_wid {
            return false;
        }
        let src_private = self.session.is_window_private(src_wid);
        let dst_private = self.session.is_window_private(dst_wid);
        if src_private || dst_private {
            return false;
        }
        if !matches!(prev_load_state, TabLoadState::Loaded | TabLoadState::Loading) {
            return false;
        }

        let Some(wv) = self.windows.get_mut(&src_wid).and_then(|inst| {
            inst.tab_find_sessions.remove(&tab_id);
            inst.tab_find_fallback_used.remove(&tab_id);
            inst.tab_webviews.remove(&tab_id)
        }) else {
            return false;
        };

        #[cfg(target_os = "windows")]
        {
            let Some(dst_hwnd) = self.windows.get(&dst_wid).map(|w| w.window.hwnd()) else {
                let _ = wv.set_visible(false);
                drop(wv);
                return false;
            };
            if let Err(err) = wv.reparent(dst_hwnd) {
                eprintln!("[chromanion] live reparent failed for tab {tab_id}, falling back to respawn: {err}");
                let _ = wv.set_visible(false);
                drop(wv);
                return false;
            }
            bring_child_hwnd_to_top(&wv);
            let _ = unsafe { wv.controller().NotifyParentWindowPositionChanged() };
            if let Some(dst_inst) = self.windows.get_mut(&dst_wid) {
                dst_inst.tab_webviews.insert(tab_id, wv);
                if let Some((_, _, tab)) = self.session.find_tab_mut(tab_id) {
                    tab.load_state = prev_load_state;
                }
                return true;
            }
            return false;
        }

        #[cfg(not(target_os = "windows"))]
        {
            let _ = wv.set_visible(false);
            drop(wv);
            false
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::runtime) fn transfer_tab_to_window(
        &mut self,
        tab_id: u64,
        target_win_id: u64,
        target_ws_id: Option<u64>,
        target_index: Option<usize>,
        target_group_id: Option<Option<u64>>,
        close_empty_source: bool,
        focus_target: bool,
    ) -> bool {
        let prev_info = self.session.find_tab(tab_id).map(|(sw, sws, t)| {
            let old_pos = self
                .session
                .window(sw)
                .and_then(|w| w.workspaces.iter().find(|ws| ws.id == sws))
                .and_then(|ws| ws.tabs.iter().position(|x| x.id == tab_id))
                .unwrap_or(0);
            (t.load_state, old_pos)
        });
        let Some((prev_load_state, old_pos)) = prev_info else {
            return false;
        };

        let Some(res) = self.session.move_tab_to_window_at(
            tab_id,
            target_win_id,
            target_ws_id,
            target_index,
            target_group_id,
            close_empty_source,
        ) else {
            return false;
        };

        let reparented =
            self.reparent_tab_webview(tab_id, res.src_win_id, res.dst_win_id, prev_load_state);
        if !reparented {
            for tid in &res.mutation.destroy_webviews {
                self.remove_tab_webview_anywhere(*tid);
            }
        }

        if res.src_window_emptied {
            let _ = self.close_window_immediate(res.src_win_id);
        } else {
            self.sync_active_webview(res.src_win_id);
            self.sync_devtools_for_active_tab(res.src_win_id);
        }

        if focus_target {
            self.focus_window(res.dst_win_id);
        } else {
            self.sync_active_webview(res.dst_win_id);
        }

        if res.mutation.dirty {
            self.save_session();
        }
        self.push_ui_state_all();

        self.bridge.broadcast_event(
            "tabs.onDetached",
            json!({
                "tabId": tab_id,
                "oldWindowId": res.src_win_id,
                "oldPosition": old_pos,
            }),
            None,
        );
        self.bridge.broadcast_event(
            "tabs.onAttached",
            json!({
                "tabId": tab_id,
                "newWindowId": res.dst_win_id,
                "newPosition": res.dst_index,
            }),
            None,
        );
        self.bridge.broadcast_event(
            "tabs.onActivated",
            json!({ "tabId": tab_id, "windowId": res.dst_win_id }),
            None,
        );
        true
    }

    pub(in crate::runtime) fn detach_tab_to_new_window(
        &mut self,
        tab_id: u64,
        drop_pos: Option<(i32, i32)>,
        focus_new: bool,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) -> Option<u64> {
        let prev_info = self.session.find_tab(tab_id).map(|(sw, sws, t)| {
            let old_pos = self
                .session
                .window(sw)
                .and_then(|w| w.workspaces.iter().find(|ws| ws.id == sws))
                .and_then(|ws| ws.tabs.iter().position(|x| x.id == tab_id))
                .unwrap_or(0);
            (sw, t.load_state, old_pos)
        });
        let (src_wid_pre, prev_load_state, old_pos) = prev_info?;

        let (src_size_opt, src_scale, src_outer_pos) = self
            .windows
            .get(&src_wid_pre)
            .map(|inst| {
                let sz = if inst.window_maximized || inst.window_fullscreen {
                    (1280.0, 820.0)
                } else {
                    inst.logical_window_size()
                };
                let scale = inst.window.scale_factor().max(1.0);
                let pos = inst.window.outer_position().ok().map(|p| (p.x, p.y));
                (Some(sz), scale, pos)
            })
            .unwrap_or((None, 1.0, None));

        let (src_wid, new_wid, mutation) = self.session.move_tab_to_new_window(tab_id)?;

        let (win_lw, win_lh) = src_size_opt.unwrap_or((1280.0, 820.0));
        let spawn_pos = if let Some((px, py)) = drop_pos {
            let phys_w = (win_lw * src_scale).round() as i32;
            let phys_h = (win_lh * src_scale).round() as i32;
            let (off_x, off_y) = match self.session.settings.layout {
                LayoutMode::Top => ((160.0 * src_scale).round() as i32, (24.0 * src_scale).round() as i32),
                LayoutMode::Left => ((110.0 * src_scale).round() as i32, (56.0 * src_scale).round() as i32),
                LayoutMode::Right => (phys_w - (110.0 * src_scale).round() as i32, (56.0 * src_scale).round() as i32),
            };
            let (cx, cy) = clamp_window_pos_to_monitor(px - off_x, py - off_y, phys_w, phys_h);
            WindowSpawnPos::ExactPhysical(cx, cy)
        } else if let Some((sx, sy)) = src_outer_pos {
            WindowSpawnPos::CascadeFrom(sx, sy)
        } else {
            WindowSpawnPos::Default
        };

        if let Err(err) = self.spawn_window_instance(
            new_wid,
            elwt,
            focus_new,
            false,
            true,
            spawn_pos,
            Some((win_lw, win_lh)),
        ) {
            eprintln!("[chromanion] failed to spawn window for moved tab: {err}");
            let _ = self.session.close_window(new_wid);
            return None;
        }

        let reparented = self.reparent_tab_webview(tab_id, src_wid, new_wid, prev_load_state);
        if !reparented {
            for tid in &mutation.destroy_webviews {
                self.remove_tab_webview_anywhere(*tid);
            }
        }

        self.sync_active_webview(src_wid);
        self.sync_devtools_for_active_tab(src_wid);
        if focus_new {
            self.focus_window(new_wid);
        } else {
            self.sync_active_webview(new_wid);
        }

        if mutation.dirty {
            self.save_session();
        }
        self.push_ui_state_all();

        let win_json = self.window_chrome_json(new_wid, true);
        self.bridge
            .broadcast_event("windows.onCreated", json!({ "window": win_json }), None);
        self.bridge.broadcast_event(
            "tabs.onDetached",
            json!({
                "tabId": tab_id,
                "oldWindowId": src_wid,
                "oldPosition": old_pos,
            }),
            None,
        );
        self.bridge.broadcast_event(
            "tabs.onAttached",
            json!({
                "tabId": tab_id,
                "newWindowId": new_wid,
                "newPosition": 0,
            }),
            None,
        );
        Some(new_wid)
    }

    pub(in crate::runtime) fn run_memory_saver_sweep(&mut self) {
        let mut changed_windows: Vec<u64> = Vec::new();

        // 1. Update live native WebView2 audio state across all windows
        let loaded_pairs: Vec<(u64, u64)> = self
            .windows
            .iter()
            .flat_map(|(&wid, inst)| inst.tab_webviews.keys().map(move |&tid| (wid, tid)))
            .collect();
        for (wid, tid) in loaded_pairs {
            if let Some(wv) = self
                .windows
                .get(&wid)
                .and_then(|inst| inst.tab_webviews.get(&tid))
            {
                let playing = is_webview_playing_audio(wv);
                if let Some((w, true)) = self.session.set_tab_audible(tid, playing) {
                    changed_windows.push(w);
                }
            }
        }

        // 2. Collect background tabs eligible for automatic unloading across all windows
        let to_unload = self.session.collect_tabs_to_auto_unload(Instant::now());
        for (wid, tid) in to_unload {
            self.remove_tab_webview_anywhere(tid);
            self.auto_unloaded_count += 1;
            changed_windows.push(wid);
            #[cfg(debug_assertions)]
            eprintln!("[chromanion-mem] auto-unloaded idle tab {tid} in window {wid}");
            self.broadcast_tab_updated(tid, json!({ "discarded": true, "status": "unloaded" }));
        }

        // 3. Evict idle hidden overlay WebViews (app menu, site info, tab preview, find bar)
        self.evict_idle_overlay_webviews();

        // 4. Measure live process-tree RAM asynchronously ONLY when at least one window is visible,
        //    and refresh per-renderer RAM only when a consumer (hover preview / settings / overlay) is open.
        let any_visible = self.windows.values().any(|w| !w.window_minimized);
        if any_visible {
            self.request_browser_ram_async();
            let needs_renderer_ram = self.windows.iter().any(|(&wid, inst)| {
                if inst.window_minimized {
                    return false;
                }
                if inst.tab_preview_open || inst.overlay_open {
                    return true;
                }
                self.session
                    .window(wid)
                    .and_then(|w| w.active_tab())
                    .map(|t| t.url.to_ascii_lowercase().starts_with(state::SETTINGS_URL))
                    .unwrap_or(false)
            });
            if needs_renderer_ram {
                self.request_renderer_ram_refresh();
            }
        }

        // Only push a full UI snapshot for windows where tab audio or auto-unload state actually changed.
        // Pure RAM changes are delivered via the lightweight `__chromanionPatchRam` hook.
        let any_changed = !changed_windows.is_empty();
        for wid in changed_windows {
            self.push_ui_state(wid);
        }
        if any_changed {
            self.push_media_hub_state_all();
        }

        // 5. Periodically check for Chrome Web Store extension updates, adblock list updates
        //    and Chromanion app releases (if enabled & focused)
        self.maybe_schedule_auto_extension_update();
        self.maybe_schedule_auto_adblock_update();
        self.maybe_schedule_auto_app_update();
    }

    pub(in crate::runtime) fn apply_mutation(&mut self, win_id: u64, mutation: StateMutation) {
        for tid in &mutation.destroy_webviews {
            self.remove_tab_webview_anywhere(*tid);
            self.tab_ram_map.remove(tid);
            if let Ok(mut guard) = self.tab_previews.write() {
                guard.remove(tid);
            }
            self.action_tab_overrides.retain(|(_, t), _| t != tid);
            for sp in self.side_panel_states.values_mut() {
                sp.tab_overrides.remove(tid);
            }
            self.bridge.broadcast_event(
                "tabs.onRemoved",
                json!({ "tabId": tid, "windowId": win_id }),
                None,
            );
        }
        for tid in &mutation.unload_webviews {
            self.remove_tab_webview_anywhere(*tid);
            self.tab_ram_map.remove(tid);
        }
        if mutation.active_tab_changed {
            if let Some(inst) = self.windows.get_mut(&win_id) {
                inst.blocked_popup_url = None;
            }
            self.hide_tab_hover_preview(win_id);
            self.close_quick_peek(win_id, false);
            self.close_app_menu(win_id, false);
            self.close_site_info(win_id, false);
            self.close_media_hub(win_id, false);
            self.close_find_bar(win_id, false);
            self.close_screenshot_tool(win_id, false);
            self.close_extension_popup(win_id);
            self.sync_side_panel_for_active_tab(win_id);
            self.sync_active_webview(win_id);
            self.sync_devtools_for_active_tab(win_id);
            if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                self.bridge.broadcast_event(
                    "tabs.onActivated",
                    json!({ "tabId": aid, "windowId": win_id }),
                    None,
                );
            }
            self.maybe_check_updates_for_about_page(win_id);
        }
        self.push_ui_state(win_id);
        if mutation.dirty {
            self.save_session();
        }
    }

    pub(in crate::runtime) fn navigate_active_tab(&mut self, win_id: u64, raw_input: &str) {
        let Some(tab_id) = self.session.window(win_id).and_then(|w| w.active_tab_id()) else {
            return;
        };
        self.navigate_tab(win_id, tab_id, raw_input);
    }

    pub(in crate::runtime) fn navigate_tab(&mut self, win_id: u64, tab_id: u64, raw_input: &str) {
        self.suggest_worker.cancel_window(win_id);
        let resolved_raw = resolve_address_with_keywords(
            raw_input,
            &self.session.settings.search_engine_url,
            &self.session.settings.search_keywords,
        );
        let resolved =
            upgrade_url_https_if_needed(&resolved_raw, self.session.settings.https_only_mode);

        if let Some(inst) = self.windows.get_mut(&win_id) {
            inst.overlay_open = false;
            inst.blocked_popup_url = None;
        }
        self.close_quick_peek(win_id, false);
        self.close_app_menu(win_id, false);
        self.close_site_info(win_id, false);
        self.close_media_hub(win_id, false);
        self.close_find_bar(win_id, false);
        self.close_screenshot_tool(win_id, false);
        self.close_extension_popup(win_id);
        self.session.update_tab_url(tab_id, resolved.clone());

        if is_internal_url(&resolved) {
            self.remove_tab_webview_anywhere(tab_id);
            self.session
                .set_tab_load_state(tab_id, TabLoadState::Internal);
            self.sync_devtools_for_active_tab(win_id);
            self.maybe_check_updates_for_about_page(win_id);
        } else {
            let target_bounds = self.tab_bounds_for(win_id, tab_id);
            let navigated_existing = if let Some(inst) = self.windows.get(&win_id) {
                if let Some(wv) = inst.tab_webviews.get(&tab_id) {
                    let _ = wv.load_url(&resolved);
                    if !inst.overlay_open {
                        if let Some(bounds) = target_bounds {
                            let _ = wv.set_bounds(bounds);
                        }
                        let _ = wv.set_visible(true);
                    }
                    true
                } else {
                    false
                }
            } else {
                false
            };

            if navigated_existing {
                self.session
                    .set_tab_load_state(tab_id, TabLoadState::Loading);
            } else {
                self.sync_active_webview(win_id);
            }
        }

        self.push_ui_state(win_id);
        if !self.session.is_window_private(win_id) {
            self.save_session();
        }
        self.broadcast_tab_updated(tab_id, json!({ "url": resolved, "status": "loading" }));
    }

    pub(in crate::runtime) fn record_closed_tab(&mut self, tab_id: u64) {
        if let Some((win_id, _, tab)) = self.session.find_tab(tab_id) {
            // Never record tabs from private windows in recently_closed!
            if self.session.is_window_private(win_id) || tab.is_internal() {
                return;
            }
            self.push_recently_closed(tab.url.clone(), tab.display_title());
        }
    }

    pub(in crate::runtime) fn push_recently_closed(&mut self, url: String, title: String) {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.recently_closed.push_front(ClosedTabRecord {
            url,
            title,
            closed_at: ts,
        });
        while self.recently_closed.len() > 25 {
            self.recently_closed.pop_back();
        }
    }

    pub(in crate::runtime) fn adjust_active_tab_zoom(&mut self, win_id: u64, delta: i32, reset: bool) {
        let Some((tab_id, current_zoom)) = self
            .session
            .window(win_id)
            .and_then(|w| w.active_tab())
            .filter(|t| !t.is_internal())
            .map(|t| (t.id, self.session.effective_tab_zoom(t)))
        else {
            return;
        };
        let next_opt = if reset {
            None
        } else {
            Some(step_zoom_percent(current_zoom, delta))
        };
        if let Some((wid, effective)) = self.session.set_tab_zoom(tab_id, next_opt) {
            if let Some(wv) = self
                .windows
                .get(&wid)
                .and_then(|inst| inst.tab_webviews.get(&tab_id))
            {
                apply_tab_zoom(wv, effective);
            }
            self.push_ui_state(wid);
        }
    }
}
