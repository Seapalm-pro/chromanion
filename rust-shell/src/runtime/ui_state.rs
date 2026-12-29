//! UI state snapshot serialization, incremental RAM/download patches, and context menu synchronization.

use super::*;

impl BrowserRuntime {
    pub(in crate::runtime) fn context_menu_fingerprint(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.session.settings.search_engine_url.hash(&mut h);
        self.session.windows.len().hash(&mut h);
        for win in &self.session.windows {
            win.id.hash(&mut h);
            win.is_private.hash(&mut h);
            win.active_workspace_id.hash(&mut h);
            win.workspaces.len().hash(&mut h);
            for ws in &win.workspaces {
                ws.id.hash(&mut h);
                ws.name.hash(&mut h);
                ws.icon.hash(&mut h);
                ws.tabs.len().hash(&mut h);
                for tab in &ws.tabs {
                    tab.id.hash(&mut h);
                }
            }
        }
        self.places.bookmarks.len().hash(&mut h);
        for bm in &self.places.bookmarks {
            bm.url.hash(&mut h);
        }
        if let Ok(mgr) = self.ext_manager.read() {
            for ext in &mgr.extensions {
                if !ext.enabled {
                    continue;
                }
                let Some(items) = self.context_menus.get(&ext.key) else {
                    continue;
                };
                if items.is_empty() {
                    continue;
                }
                ext.key.hash(&mut h);
                ext.name.hash(&mut h);
                ext.allow_in_private.hash(&mut h);
                items.len().hash(&mut h);
                for it in items {
                    it.id.hash(&mut h);
                    it.title.hash(&mut h);
                    it.parent_id.hash(&mut h);
                    it.enabled.hash(&mut h);
                    it.visible.hash(&mut h);
                    it.contexts.hash(&mut h);
                }
            }
        }
        h.finish().max(1)
    }

    pub(in crate::runtime) fn sync_context_menu_shared(&self) {
        let fp = self.context_menu_fingerprint();
        if self.last_context_menu_hash.load(Ordering::Relaxed) == fp {
            return;
        }
        let mut windows = HashMap::with_capacity(self.session.windows.len());
        let mut tab_locations = HashMap::new();
        for win in &self.session.windows {
            let workspaces = win
                .workspaces
                .iter()
                .map(|ws| ContextWorkspaceInfo {
                    id: ws.id,
                    name: ws.name.clone(),
                    icon: ws.icon.clone(),
                    is_active: ws.id == win.active_workspace_id,
                })
                .collect();
            for ws in &win.workspaces {
                for tab in &ws.tabs {
                    tab_locations.insert(tab.id, (win.id, ws.id));
                }
            }
            windows.insert(
                win.id,
                WindowMenuState {
                    is_private: win.is_private,
                    workspaces,
                },
            );
        }

        let bookmarked_urls: HashSet<String> = self
            .places
            .bookmarks
            .iter()
            .map(|b| b.url.clone())
            .collect();

        let mut extensions = Vec::new();
        if let Ok(mgr) = self.ext_manager.read() {
            for ext in &mgr.extensions {
                if !ext.enabled {
                    continue;
                }
                let Some(items) = self.context_menus.get(&ext.key) else {
                    continue;
                };
                if items.is_empty() {
                    continue;
                }
                let cached = self
                    .ext_menu_icon_cache
                    .read()
                    .ok()
                    .and_then(|c| c.get(&ext.key).cloned());
                let icon_png = match cached {
                    Some(v) => v,
                    None => {
                        let loaded = mgr.read_icon_bytes(&ext.key).and_then(|(mime, bytes)| {
                            if matches!(
                                mime,
                                "image/png" | "image/x-icon" | "image/bmp" | "image/jpeg"
                            ) {
                                Some(bytes)
                            } else {
                                None
                            }
                        });
                        if let Ok(mut c) = self.ext_menu_icon_cache.write() {
                            c.insert(ext.key.clone(), loaded.clone());
                        }
                        loaded
                    }
                };
                extensions.push(ExtensionMenuSnapshot {
                    ext_key: ext.key.clone(),
                    ext_name: ext.name.clone(),
                    allow_in_private: ext.allow_in_private,
                    icon_png,
                    items: items.clone(),
                });
            }
        }

        let next = ContextMenuSharedState {
            search_engine_name: search_engine_display_name(
                &self.session.settings.search_engine_url,
            ),
            windows,
            tab_locations,
            bookmarked_urls,
            extensions,
        };
        if let Ok(mut guard) = self.context_menu_shared.write() {
            *guard = next;
        }
        self.last_context_menu_hash.store(fp, Ordering::Relaxed);
    }

    pub(in crate::runtime) fn push_ui_state(&self, win_id: u64) {
        if self.windows.contains_key(&win_id) {
            self.pending_ui_windows.borrow_mut().insert(win_id);
        }
    }

    pub(in crate::runtime) fn flush_ui_state_if_pending(&self, win_id: u64) {
        let is_pending = self.pending_ui_windows.borrow_mut().remove(&win_id);
        if is_pending {
            self.push_ui_state_now(win_id);
        }
    }

    pub(in crate::runtime) fn flush_pending_ui_states(&self) {
        let ids: Vec<u64> = {
            let mut pending = self.pending_ui_windows.borrow_mut();
            if pending.is_empty() {
                return;
            }
            pending.drain().collect()
        };
        for id in ids {
            self.push_ui_state_now(id);
        }
    }

    pub(in crate::runtime) fn push_ui_state_now(&self, win_id: u64) {
        self.pending_ui_windows.borrow_mut().remove(&win_id);
        self.sync_context_menu_shared();
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let active_tab_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
        let (mut exts, last_ext_update_check) = self
            .ext_manager
            .read()
            .map(|m| (m.extensions.clone(), m.last_update_check))
            .unwrap_or_default();
        if let Some(tid) = active_tab_id {
            for ext in &mut exts {
                if let Some(ov) = self.action_tab_overrides.get(&(ext.key.clone(), tid)) {
                    if let Some(ref text) = ov.badge_text {
                        ext.badge_text = text.clone();
                    }
                    if let Some(ref color) = ov.badge_color {
                        ext.badge_color = color.clone();
                    }
                    if let Some(ref title) = ov.title {
                        ext.title = title.clone();
                    }
                    if let Some(ref popup) = ov.popup {
                        ext.runtime_popup = Some(popup.clone());
                    }
                }
            }
        }
        let mut ext_has_side_panel: HashMap<String, bool> = HashMap::new();
        for ext in &exts {
            let (sp_path, sp_enabled) = self.resolve_side_panel_options(&ext.key, active_tab_id);
            ext_has_side_panel.insert(ext.key.clone(), sp_enabled && sp_path.is_some());
        }
        let mut ext_action_menus: HashMap<String, Vec<UiActionMenuItem>> = HashMap::new();
        for (ext_key, items) in &self.context_menus {
            let action_items: Vec<UiActionMenuItem> = items
                .iter()
                .filter(|it| {
                    it.visible
                        && it.enabled
                        && it.parent_id.is_none()
                        && !it.title.trim().is_empty()
                        && it.contexts.iter().any(|c| {
                            matches!(
                                c.as_str(),
                                "action" | "browser_action" | "page_action" | "all"
                            )
                        })
                })
                .take(6)
                .map(|it| UiActionMenuItem {
                    id: it.id.clone(),
                    title: it.title.clone(),
                })
                .collect();
            if !action_items.is_empty() {
                ext_action_menus.insert(ext_key.clone(), action_items);
            }
        }
        let active_popup = inst.popup_webview.as_ref().map(|(k, _)| k.as_str());
        let active_side_panel = inst.side_panel.as_ref().map(|sp| {
            let ext_meta = exts.iter().find(|e| e.key == sp.ext_key);
            UiSidePanel {
                ext_key: sp.ext_key.clone(),
                title: ext_meta
                    .map(|e| e.name.clone())
                    .unwrap_or_else(|| sp.ext_key.clone()),
                has_icon: ext_meta.map(|e| e.icon_path.is_some()).unwrap_or(false),
                width: inst.effective_side_panel_width(&self.session.settings),
            }
        });
        let active_devtools = inst.devtools.as_ref().map(|dt| {
            let target_tab = self
                .session
                .window(win_id)
                .and_then(|w| w.find_tab(dt.attached_tab_id))
                .map(|(_, t)| t);
            let (eff_w, eff_h) = match inst.effective_devtools_metrics(&self.session.settings) {
                Some((DevToolsDockSide::Bottom, _, h)) => (self.session.settings.devtools_width, h),
                Some((_, w, _)) => (w, self.session.settings.devtools_height),
                None => (
                    self.session.settings.devtools_width,
                    self.session.settings.devtools_height,
                ),
            };
            UiDevTools {
                dock_side: self.session.settings.devtools_dock_side,
                width: eff_w,
                height: eff_h,
                tab_id: dt.attached_tab_id,
                target_title: target_tab
                    .map(|t| t.display_title())
                    .unwrap_or_else(|| "Page".to_string()),
                target_url: target_tab.map(|t| t.url.clone()).unwrap_or_default(),
                visible: dt.visible,
                device_mode: dt.device_mode,
                device_preset: dt.device_preset.clone(),
                device_landscape: dt.device_landscape,
            }
        });
        let effective_dl_dir = effective_downloads_dir(&self.session.settings.download_dir)
            .to_string_lossy()
            .to_string();
        let Ok(fav_guard) = self.favicons.read() else {
            return;
        };
        let data_dir_str = self.data_dir.to_string_lossy().to_string();
        let mut installing_ids: Vec<String> = self.installing_extensions.iter().cloned().collect();
        installing_ids.sort();
        let has_custom_wallpaper = self.newtab_wallpaper_version > 0
            && has_custom_wallpaper_file(&self.data_dir);
        let perm_store_arc = self.permissions_store_for_window(win_id);
        let Ok(perm_guard) = perm_store_arc.read() else {
            return;
        };
        let wv2_summaries = summarize_webview2_logins(&self.webview2_logins, &self.passwords);
        let pending_password_save = inst
            .pending_password_save
            .as_ref()
            .filter(|p| active_tab_id == Some(p.tab_id))
            .map(|p| UiPendingPasswordSave {
                tab_id: p.tab_id,
                origin: p.origin.clone(),
                domain: p.domain.clone(),
                url: p.url.clone(),
                title: p.title.clone(),
                username: p.username.clone(),
                is_update: p.is_update,
                existing_id: p.existing_id,
            });
        let (media_count, media_playing_count, media_pip_count, active_tab_has_video, active_tab_in_pip) =
            self.media_summary_for_window(win_id);
        let Some(snapshot) = UiSnapshot::from_window(
            &self.session,
            &self.places,
            &self.passwords,
            &wv2_summaries,
            &self.webview2_never_save_domains,
            self.password_status.as_deref(),
            pending_password_save,
            &fav_guard,
            win_id,
            self.system_dark,
            &exts,
            &ext_has_side_panel,
            &ext_action_menus,
            &self.private_ext_wv2_ids,
            &installing_ids,
            active_popup,
            active_side_panel,
            active_devtools,
            self.ext_status.as_deref(),
            self.ext_update_checking,
            last_ext_update_check,
            &self.downloads.items,
            &effective_dl_dir,
            self.download_status.as_deref(),
            &data_dir_str,
            &self.webview2_version,
            self.settings_status.as_deref(),
            has_custom_wallpaper,
            self.newtab_wallpaper_version,
            self.newtab_status.as_deref(),
            self.import_in_progress,
            self.last_import_report.clone(),
            self.os_registration.clone(),
            !inst.has_ever_focused,
            inst.window.is_maximized(),
            inst.window_fullscreen,
            inst.window_focused,
            inst.sidebar_hover_expanded,
            inst.menu_open,
            inst.site_info_open,
            inst.media_hub_open,
            media_count,
            media_playing_count,
            media_pip_count,
            active_tab_has_video,
            active_tab_in_pip,
            inst.find_bar_open,
            inst.screenshot_open,
            inst.screenshot_status.clone(),
            &perm_guard,
            self.recently_closed.len(),
            inst.blocked_popup_url.as_deref(),
            self.auto_unloaded_count,
            self.resources,
            &self.tab_ram_map,
            &self.adblock,
            self.adblock_updating,
            self.adblock_status.as_deref(),
            self.updater.to_ui_state(),
        ) else {
            return;
        };
        drop(perm_guard);
        drop(fav_guard);
        if let Ok(json) = serde_json::to_string(&snapshot) {
            let script =
                format!("window.__chromanionRender && window.__chromanionRender({json});");
            let _ = inst.shell_webview.evaluate_script(&script);
            if inst.menu_open {
                if let Some(mwv) = &inst.menu_webview {
                    let menu_script = format!(
                        "window.__chromanionMenuRender && window.__chromanionMenuRender({json});"
                    );
                    let _ = mwv.evaluate_script(&menu_script);
                }
            }
        }
        if inst.site_info_open {
            self.push_site_info_state(win_id);
        }
        if inst.media_hub_open {
            self.push_media_hub_state(win_id);
        }
        if inst.find_bar_open {
            self.push_find_bar_state(win_id, false, false, false);
        }
        if inst.screenshot_open {
            self.push_screenshot_overlay_state(win_id, false);
        }
        self.sync_window_title(win_id);
    }

    pub(in crate::runtime) fn push_ui_state_all(&self) {
        let mut pending = self.pending_ui_windows.borrow_mut();
        for &id in self.windows.keys() {
            pending.insert(id);
        }
    }

    pub(in crate::runtime) fn push_ram_patch_visible(&self) {
        let script = format!(
            "window.__chromanionPatchRam && window.__chromanionPatchRam({}, {});",
            self.resources.total_ram_mb, self.resources.process_count
        );
        for inst in self.windows.values() {
            if inst.window_minimized {
                continue;
            }
            let _ = inst.shell_webview.evaluate_script(&script);
            if inst.menu_open {
                if let Some(mwv) = &inst.menu_webview {
                    let _ = mwv.evaluate_script(&script);
                }
            }
        }
    }

    pub(in crate::runtime) fn push_download_progress_patch(
        &self,
        id: u64,
        bytes_received: u64,
        total_bytes: Option<u64>,
        speed_bps: Option<u64>,
        eta_secs: Option<u64>,
    ) {
        let total_js = match total_bytes {
            Some(t) => t.to_string(),
            None => "null".to_string(),
        };
        let speed_js = match speed_bps {
            Some(s) => s.to_string(),
            None => "null".to_string(),
        };
        let eta_js = match eta_secs {
            Some(e) => e.to_string(),
            None => "null".to_string(),
        };
        let script = format!(
            "window.__chromanionPatchDownloadProgress && window.__chromanionPatchDownloadProgress({id}, {bytes_received}, {total_js}, {speed_js}, {eta_js});"
        );
        for inst in self.windows.values() {
            if inst.window_minimized {
                continue;
            }
            let _ = inst.shell_webview.evaluate_script(&script);
        }
    }

    pub(in crate::runtime) fn request_browser_ram_async(&self) {
        if self
            .ram_measure_in_flight
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let proxy = self.proxy.clone();
        let flag = Arc::clone(&self.ram_measure_in_flight);
        if std::thread::Builder::new()
            .name("chromanion-ram-probe".into())
            .spawn(move || {
                let snapshot = measure_browser_ram();
                flag.store(false, Ordering::Release);
                let _ = proxy.send_event(UserEvent::BrowserRamUpdated { snapshot });
            })
            .is_err()
        {
            self.ram_measure_in_flight.store(false, Ordering::Release);
        }
    }
}
