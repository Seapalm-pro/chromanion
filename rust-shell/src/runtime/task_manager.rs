//! Renderer RAM sampling, process attribution, and the `chromanion://tasks` Task Manager.

use super::*;

impl BrowserRuntime {
    pub(in crate::runtime) fn request_renderer_ram_refresh(&self) {
        let has_loaded_tabs = self.windows.values().any(|w| !w.tab_webviews.is_empty());
        if !has_loaded_tabs {
            return;
        }
        let Some(host_wv) = self
            .any_normal_shell_webview()
            .or_else(|| self.windows.values().next().map(|w| &w.shell_webview))
        else {
            return;
        };
        let proxy = self.proxy.clone();
        query_renderer_process_ram(host_wv, move |infos| {
            let _ = proxy.send_event(UserEvent::RendererRamUpdated { infos });
        });
    }

    pub(in crate::runtime) fn recompute_tab_ram_map(&mut self, infos: Vec<RendererRamInfo>) {
        let mut loaded_tabs: Vec<(u64, String)> = Vec::new();
        for win in &self.session.windows {
            let Some(inst) = self.windows.get(&win.id) else {
                continue;
            };
            for ws in &win.workspaces {
                for tab in &ws.tabs {
                    if !tab.is_internal() && inst.tab_webviews.contains_key(&tab.id) {
                        loaded_tabs.push((tab.id, tab.url.clone()));
                    }
                }
            }
        }

        let mut tab_pid: HashMap<u64, (u32, u64)> = HashMap::new();
        let mut pid_counts: HashMap<u32, usize> = HashMap::new();

        for (tid, url) in &loaded_tabs {
            let url_trim = url.trim_end_matches('/');
            let tab_origin = favicons::extract_origin(url);
            // 1. Prefer exact URL match in associated frame infos
            let mut matched = infos.iter().find(|info| {
                info.frame_sources
                    .iter()
                    .any(|s| s.trim_end_matches('/').eq_ignore_ascii_case(url_trim))
            });
            // 2. Fallback to same origin match
            if matched.is_none() {
                if let Some(ref org) = tab_origin {
                    matched = infos.iter().find(|info| {
                        info.frame_sources.iter().any(|s| {
                            favicons::extract_origin(s)
                                .map(|o| o.eq_ignore_ascii_case(org))
                                .unwrap_or(false)
                        })
                    });
                }
            }
            if let Some(info) = matched {
                tab_pid.insert(*tid, (info.pid, info.ram_mb));
                *pid_counts.entry(info.pid).or_insert(0) += 1;
            }
        }

        let mut next_map = HashMap::new();
        for (tid, (pid, ram_mb)) in tab_pid {
            let shared = pid_counts.get(&pid).copied().unwrap_or(1) > 1;
            next_map.insert(tid, (ram_mb, shared));
        }
        self.tab_ram_map = next_map;

        // Live-refresh any currently visible tab hover preview card
        let open_wins: Vec<u64> = self
            .windows
            .iter()
            .filter(|(_, inst)| inst.tab_preview_open)
            .map(|(&wid, _)| wid)
            .collect();
        for wid in open_wins {
            self.push_tab_preview_state(wid);
        }
    }

    pub(in crate::runtime) fn is_window_viewing_tasks(&self, win_id: u64) -> bool {
        let Some(win) = self.session.window(win_id) else {
            return false;
        };
        let visible_ids = win.visible_tab_ids();
        visible_ids.into_iter().any(|tid| {
            win.find_tab(tid)
                .map(|(_, t)| t.url.trim().to_ascii_lowercase().starts_with(TASKS_URL))
                .unwrap_or(false)
        })
    }

    pub(in crate::runtime) fn protected_process_pids(&self) -> Vec<u32> {
        let mut protected = vec![std::process::id()];
        for p in &self.last_wv_processes {
            let is_shell_ui = p.kind == WebViewProcessKind::Renderer
                && p.frame_sources
                    .iter()
                    .any(|s| s.to_ascii_lowercase().contains("chromanion-ui.localhost"));
            if p.kind == WebViewProcessKind::Browser || is_shell_ui {
                if !protected.contains(&p.pid) {
                    protected.push(p.pid);
                }
            }
        }
        protected
    }

    pub(in crate::runtime) fn request_task_manager_refresh(&self, target_win_id: Option<u64>) {
        if self
            .task_manager_refresh_in_flight
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let Some(host_wv) = self
            .any_normal_shell_webview()
            .or_else(|| self.windows.values().next().map(|w| &w.shell_webview))
        else {
            self.task_manager_refresh_in_flight
                .store(false, Ordering::Release);
            return;
        };
        let proxy = self.proxy.clone();
        let flag = Arc::clone(&self.task_manager_refresh_in_flight);
        query_all_webview_processes(host_wv, move |wv_procs| {
            let proxy_bg = proxy.clone();
            let flag_bg = Arc::clone(&flag);
            let spawn_res = std::thread::Builder::new()
                .name("chromanion-taskmgr-probe".into())
                .spawn(move || {
                    let os_procs = collect_process_tree_snapshot();
                    flag_bg.store(false, Ordering::Release);
                    let _ = proxy_bg.send_event(UserEvent::TaskManagerProcessesCollected {
                        target_win_id,
                        wv_procs,
                        os_procs,
                    });
                });
            if spawn_res.is_err() {
                flag.store(false, Ordering::Release);
            }
        });
    }

    pub(in crate::runtime) fn schedule_delayed_task_manager_refresh(&self, target_win_id: Option<u64>, delay_ms: u64) {
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new()
            .name("chromanion-taskmgr-delay".into())
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(delay_ms));
                let _ = proxy.send_event(UserEvent::DelayedTaskManagerRefresh { target_win_id });
            });
    }

    pub(in crate::runtime) fn handle_task_manager_processes_collected(
        &mut self,
        target_win_id: Option<u64>,
        wv_procs: Vec<WebViewProcessInfo>,
        os_procs: Vec<OsProcessInfo>,
    ) {
        // 1. Update global browser RAM snapshot & lightweight RAM pill
        let total_bytes: u64 = os_procs
            .iter()
            .fold(0u64, |acc, p| acc.saturating_add(p.ram_bytes));
        let next_res = ResourceSnapshot {
            total_ram_mb: total_bytes / (1024 * 1024),
            process_count: os_procs.len(),
        };
        if next_res.total_ram_mb != self.resources.total_ram_mb
            || next_res.process_count != self.resources.process_count
        {
            self.resources = next_res;
            self.push_ram_patch_visible();
        }

        // 2. Keep per-tab RAM map synchronized for tab hover previews
        let renderer_infos: Vec<RendererRamInfo> = wv_procs
            .iter()
            .filter(|p| p.kind == WebViewProcessKind::Renderer)
            .map(|p| RendererRamInfo {
                pid: p.pid,
                ram_mb: (p.ram_bytes + 512 * 1024) / (1024 * 1024),
                frame_sources: p.frame_sources.clone(),
            })
            .collect();
        self.recompute_tab_ram_map(renderer_infos);

        // 3. Sample CPU % ONCE per live OS PID so multi-window snapshots never clobber baselines
        let now = Instant::now();
        let live_pids: HashSet<u32> = os_procs.iter().map(|p| p.pid).collect();
        let mut cpu_by_pid: HashMap<u32, f64> = HashMap::with_capacity(os_procs.len());
        let mut total_cpu_raw = 0.0f64;
        for proc_info in &os_procs {
            let pct = self
                .cpu_sampler
                .sample_cpu_percent(proc_info.pid, proc_info.cpu_time_100ns, now);
            cpu_by_pid.insert(proc_info.pid, pct);
            total_cpu_raw += pct;
        }
        self.cpu_sampler.retain_pids(&live_pids);
        let total_cpu_percent = ((total_cpu_raw.clamp(0.0, 100.0)) * 10.0).round() / 10.0;

        self.last_wv_processes = wv_procs.clone();

        // 4. Push snapshot to all windows currently viewing chromanion://tasks (plus target_win_id)
        let mut recipients: Vec<u64> = self
            .windows
            .keys()
            .copied()
            .filter(|&wid| self.is_window_viewing_tasks(wid))
            .collect();
        if let Some(tw) = target_win_id {
            if self.windows.contains_key(&tw) && !recipients.contains(&tw) {
                recipients.push(tw);
            }
        }
        for wid in recipients {
            let snap = self.build_task_manager_snapshot(
                wid,
                &wv_procs,
                &os_procs,
                &cpu_by_pid,
                total_cpu_percent,
            );
            self.push_task_manager_snapshot(wid, &snap);
        }
    }

    pub(in crate::runtime) fn build_task_manager_snapshot(
        &self,
        viewer_win_id: u64,
        wv_procs: &[WebViewProcessInfo],
        os_procs: &[OsProcessInfo],
        cpu_by_pid: &HashMap<u32, f64>,
        total_cpu_percent: f64,
    ) -> TaskManagerSnapshot {
        let viewer_is_private = self.session.is_window_private(viewer_win_id);
        let host_pid = std::process::id();
        let os_by_pid: HashMap<u32, &OsProcessInfo> = os_procs.iter().map(|p| (p.pid, p)).collect();
        let wv_by_pid: HashMap<u32, &WebViewProcessInfo> =
            wv_procs.iter().map(|p| (p.pid, p)).collect();

        let shell_ui_pids: HashSet<u32> = wv_procs
            .iter()
            .filter(|p| {
                p.kind == WebViewProcessKind::Renderer
                    && p.frame_sources
                        .iter()
                        .any(|s| s.to_ascii_lowercase().contains("chromanion-ui.localhost"))
            })
            .map(|p| p.pid)
            .collect();

        let ram_kb_for_pid = |pid: u32| -> u64 {
            let bytes = os_by_pid
                .get(&pid)
                .map(|p| p.ram_bytes)
                .or_else(|| wv_by_pid.get(&pid).map(|p| p.ram_bytes))
                .unwrap_or(0);
            (bytes + 512) / 1024
        };
        let cpu_for_pid = |pid: u32| -> f64 { cpu_by_pid.get(&pid).copied().unwrap_or(0.0) };

        let mut entries: Vec<TaskManagerEntry> = Vec::new();
        let mut claimed_renderer_pids: HashSet<u32> = HashSet::new();

        // --- 1. TABS ---
        let matching_windows: Vec<&state::WindowState> = self
            .session
            .windows
            .iter()
            .filter(|w| w.is_private == viewer_is_private)
            .collect();
        let multi_win = matching_windows.len() > 1;

        // First pass: match loaded tabs to renderer PIDs so we can flag shared processes
        let mut tab_matched_pid: HashMap<u64, u32> = HashMap::new();
        let mut pid_tab_usage: HashMap<u32, usize> = HashMap::new();
        for win in &matching_windows {
            let Some(inst) = self.windows.get(&win.id) else {
                continue;
            };
            for ws in &win.workspaces {
                for tab in &ws.tabs {
                    if tab.is_internal() || !inst.tab_webviews.contains_key(&tab.id) {
                        continue;
                    }
                    let url_trim = tab.url.trim_end_matches('/');
                    let tab_origin = favicons::extract_origin(&tab.url);
                    let mut matched = wv_procs.iter().find(|p| {
                        p.kind == WebViewProcessKind::Renderer
                            && !shell_ui_pids.contains(&p.pid)
                            && p.frame_sources
                                .iter()
                                .any(|s| s.trim_end_matches('/').eq_ignore_ascii_case(url_trim))
                    });
                    if matched.is_none() {
                        if let Some(ref org) = tab_origin {
                            matched = wv_procs.iter().find(|p| {
                                p.kind == WebViewProcessKind::Renderer
                                    && !shell_ui_pids.contains(&p.pid)
                                    && p.frame_sources.iter().any(|s| {
                                        favicons::extract_origin(s)
                                            .map(|o| o.eq_ignore_ascii_case(org))
                                            .unwrap_or(false)
                                    })
                            });
                        }
                    }
                    if let Some(info) = matched {
                        tab_matched_pid.insert(tab.id, info.pid);
                        *pid_tab_usage.entry(info.pid).or_insert(0) += 1;
                        claimed_renderer_pids.insert(info.pid);
                    }
                }
            }
        }

        let mut loaded_tabs_count = 0usize;
        let mut deferred_tabs_count = 0usize;

        for (win_idx, win) in matching_windows.iter().enumerate() {
            let inst_opt = self.windows.get(&win.id);
            let visible_ids = win.visible_tab_ids();
            for ws in &win.workspaces {
                for tab in &ws.tabs {
                    let is_internal = tab.is_internal();
                    let is_tasks_self = win.id == viewer_win_id
                        && tab.url.trim().to_ascii_lowercase().starts_with(TASKS_URL);
                    let has_wv = !is_internal
                        && inst_opt
                            .map(|inst| inst.tab_webviews.contains_key(&tab.id))
                            .unwrap_or(false);
                    let is_active =
                        ws.id == win.active_workspace_id && visible_ids.contains(&tab.id);
                    let is_deferred = !is_internal && !has_wv;

                    if has_wv {
                        loaded_tabs_count += 1;
                    } else if is_deferred {
                        deferred_tabs_count += 1;
                    }

                    let pid = tab_matched_pid.get(&tab.id).copied();
                    let ram_kb = pid.map(ram_kb_for_pid).unwrap_or(0);
                    let cpu_percent = pid.map(cpu_for_pid).unwrap_or(0.0);
                    let shared_process = pid
                        .and_then(|p| pid_tab_usage.get(&p).copied())
                        .unwrap_or(0)
                        > 1;

                    let status = if is_internal {
                        if is_tasks_self {
                            "Actif · Page interne".to_string()
                        } else {
                            "Page interne (0 WebView)".to_string()
                        }
                    } else if has_wv {
                        if tab.is_audible {
                            "Audio actif".to_string()
                        } else if is_active {
                            "Actif".to_string()
                        } else if tab.load_state == TabLoadState::Loading {
                            "Chargement…".to_string()
                        } else {
                            "Chargé (arrière-plan)".to_string()
                        }
                    } else {
                        "En veille (0 RAM)".to_string()
                    };

                    let mut subtitle = tab.url.clone();
                    if multi_win {
                        subtitle = format!("Fenêtre {} · {}", win_idx + 1, subtitle);
                    }

                    let (is_protected, can_terminate, terminate_label) = if is_tasks_self {
                        (true, false, "Actif".to_string())
                    } else if has_wv {
                        (false, true, "Terminer".to_string())
                    } else {
                        (false, true, "Fermer".to_string())
                    };

                    entries.push(TaskManagerEntry {
                        id: format!("tab:{}", tab.id),
                        kind: TaskKind::Tab,
                        title: tab.display_title(),
                        subtitle,
                        pid,
                        ram_kb,
                        cpu_percent,
                        shared_process,
                        status,
                        badge: Some(ws.name.clone()),
                        badge_color: Some(ws.color.clone()),
                        tab_id: Some(tab.id),
                        window_id: Some(win.id),
                        ext_key: None,
                        is_active,
                        is_audible: tab.is_audible,
                        is_pinned: tab.pinned,
                        is_deferred,
                        is_protected,
                        can_terminate,
                        terminate_label,
                        can_focus: !is_tasks_self,
                        can_enable: false,
                    });
                }
            }
        }

        // --- 2. EXTENSIONS ---
        let mut extensions_count = 0usize;
        let mut active_extensions_count = 0usize;
        let extensions_list: Vec<InstalledExtension> = self
            .ext_manager
            .read()
            .map(|m| m.extensions.clone())
            .unwrap_or_default();

        for ext in extensions_list
            .into_iter()
            .filter(|e| !viewer_is_private || (e.enabled && e.allow_in_private))
        {
            extensions_count += 1;
            if ext.enabled {
                active_extensions_count += 1;
            }
            let effective_wv2_id = if viewer_is_private {
                self.private_ext_wv2_ids.get(&ext.key).cloned()
            } else {
                ext.wv2_id.clone()
            };

            let mut matched_pids: Vec<u32> = Vec::new();
            if let Some(ref wv2_id) = effective_wv2_id {
                let prefix = format!("chrome-extension://{}/", wv2_id.to_ascii_lowercase());
                let bare = format!("chrome-extension://{}", wv2_id.to_ascii_lowercase());
                for proc_info in wv_procs {
                    if proc_info.kind != WebViewProcessKind::Renderer {
                        continue;
                    }
                    let hits_ext = proc_info.frame_sources.iter().any(|s| {
                        let sl = s.to_ascii_lowercase();
                        sl.starts_with(&prefix) || sl == bare
                    });
                    if hits_ext && !matched_pids.contains(&proc_info.pid) {
                        matched_pids.push(proc_info.pid);
                        claimed_renderer_pids.insert(proc_info.pid);
                    }
                }
            }

            let popup_open = self.windows.values().any(|inst| {
                inst.popup_webview
                    .as_ref()
                    .map(|(k, _)| k.as_str())
                    == Some(ext.key.as_str())
            });
            let side_panel_open = self.windows.values().any(|inst| {
                inst.side_panel
                    .as_ref()
                    .map(|sp| sp.ext_key.as_str())
                    == Some(ext.key.as_str())
            });

            let pid = matched_pids.first().copied();
            let ram_kb: u64 = matched_pids.iter().map(|&p| ram_kb_for_pid(p)).sum();
            let cpu_percent: f64 = ((matched_pids.iter().map(|&p| cpu_for_pid(p)).sum::<f64>())
                .clamp(0.0, 100.0)
                * 10.0)
                .round()
                / 10.0;

            let status = if !ext.enabled {
                "Désactivée".to_string()
            } else if popup_open {
                "Popup ouverte".to_string()
            } else if side_panel_open {
                "Panneau latéral actif".to_string()
            } else if !matched_pids.is_empty() {
                "Active".to_string()
            } else {
                "Activée (veille SW)".to_string()
            };

            let subtitle = format!(
                "Extension MV3 · v{}{}",
                ext.version,
                if let Some(ref wid) = effective_wv2_id {
                    format!(" · {wid}")
                } else {
                    String::new()
                }
            );

            entries.push(TaskManagerEntry {
                id: format!("ext:{}", ext.key),
                kind: TaskKind::Extension,
                title: ext.name.clone(),
                subtitle,
                pid,
                ram_kb,
                cpu_percent,
                shared_process: matched_pids.len() > 1,
                status,
                badge: Some("Extension".to_string()),
                badge_color: Some("purple".to_string()),
                tab_id: None,
                window_id: None,
                ext_key: Some(ext.key.clone()),
                is_active: ext.enabled && (!matched_pids.is_empty() || popup_open || side_panel_open),
                is_audible: false,
                is_pinned: ext.pinned,
                is_deferred: !ext.enabled,
                is_protected: false,
                can_terminate: ext.enabled,
                terminate_label: if ext.enabled {
                    "Terminer".to_string()
                } else {
                    "Arrêtée".to_string()
                },
                can_focus: false,
                can_enable: !ext.enabled,
            });
        }

        // --- 3. SUBPROCESSES (Host + WebView2 Engine + Auxiliary OS Processes) ---
        let mut subprocesses_count = 0usize;
        let mut listed_subproc_pids: HashSet<u32> = HashSet::new();

        // 3a. Main Chromanion Rust host process
        listed_subproc_pids.insert(host_pid);
        subprocesses_count += 1;
        let host_exe = os_by_pid
            .get(&host_pid)
            .map(|p| p.exe_name.clone())
            .unwrap_or_else(|| "chromanion-shell.exe".to_string());
        entries.push(TaskManagerEntry {
            id: format!("proc:{host_pid}"),
            kind: TaskKind::Subprocess,
            title: WebViewProcessKind::Host.label_fr().to_string(),
            subtitle: format!("{host_exe} · Shell natif Rust + Pont extensions"),
            pid: Some(host_pid),
            ram_kb: ram_kb_for_pid(host_pid),
            cpu_percent: cpu_for_pid(host_pid),
            shared_process: false,
            status: "Processus hôte".to_string(),
            badge: Some(WebViewProcessKind::Host.badge_fr().to_string()),
            badge_color: Some("blue".to_string()),
            tab_id: None,
            window_id: None,
            ext_key: None,
            is_active: true,
            is_audible: false,
            is_pinned: false,
            is_deferred: false,
            is_protected: true,
            can_terminate: false,
            terminate_label: "Protégé".to_string(),
            can_focus: false,
            can_enable: false,
        });

        // 3b. All WebView2 processes reported by GetProcessExtendedInfos
        for wvp in wv_procs {
            if wvp.pid == host_pid || !listed_subproc_pids.insert(wvp.pid) {
                continue;
            }
            let is_shell_ui = shell_ui_pids.contains(&wvp.pid);
            // Skip renderers already dedicated to user tabs or extensions (they are shown in Tabs / Extensions)
            if wvp.kind == WebViewProcessKind::Renderer
                && !is_shell_ui
                && claimed_renderer_pids.contains(&wvp.pid)
            {
                continue;
            }

            subprocesses_count += 1;
            let exe = os_by_pid
                .get(&wvp.pid)
                .map(|p| p.exe_name.as_str())
                .unwrap_or("msedgewebview2.exe");

            let (title, subtitle, status, badge, badge_color, is_protected) = if is_shell_ui {
                (
                    "Interface Chromanion (Shell UI)".to_string(),
                    format!("{exe} · Barre latérale, onglets et pages chromanion://"),
                    "Protégé".to_string(),
                    "Interface".to_string(),
                    "cyan".to_string(),
                    true,
                )
            } else {
                match wvp.kind {
                    WebViewProcessKind::Browser => (
                        WebViewProcessKind::Browser.label_fr().to_string(),
                        format!("{exe} · Coordination Chromium & profils"),
                        "Protégé".to_string(),
                        "Navigateur".to_string(),
                        "indigo".to_string(),
                        true,
                    ),
                    WebViewProcessKind::Gpu => (
                        "Processus GPU".to_string(),
                        format!("{exe} · Composition & accélération matérielle"),
                        "Actif".to_string(),
                        "GPU".to_string(),
                        "emerald".to_string(),
                        false,
                    ),
                    WebViewProcessKind::Utility => (
                        "Service utilitaire WebView2".to_string(),
                        format!("{exe} · Réseau, audio ou stockage isolé"),
                        "Actif".to_string(),
                        "Utilitaire".to_string(),
                        "amber".to_string(),
                        false,
                    ),
                    WebViewProcessKind::SandboxHelper => (
                        "Assistant Sandbox".to_string(),
                        format!("{exe} · Isolation sécurité"),
                        "Actif".to_string(),
                        "Sandbox".to_string(),
                        "slate".to_string(),
                        false,
                    ),
                    WebViewProcessKind::Plugin => (
                        "Plugin / Broker".to_string(),
                        format!("{exe} · Extension native"),
                        "Actif".to_string(),
                        "Plugin".to_string(),
                        "orange".to_string(),
                        false,
                    ),
                    WebViewProcessKind::Renderer => {
                        let first_frame = wvp
                            .frame_sources
                            .first()
                            .cloned()
                            .unwrap_or_else(|| "Rendu auxiliaire / Service Worker / Pré-rendu".to_string());
                        (
                            "Processus de rendu auxiliaire".to_string(),
                            format!("{exe} · {first_frame}"),
                            "Actif".to_string(),
                            "Rendu".to_string(),
                            "teal".to_string(),
                            false,
                        )
                    }
                    WebViewProcessKind::Host | WebViewProcessKind::Other => (
                        WebViewProcessKind::Other.label_fr().to_string(),
                        exe.to_string(),
                        "Actif".to_string(),
                        "Système".to_string(),
                        "slate".to_string(),
                        false,
                    ),
                }
            };

            entries.push(TaskManagerEntry {
                id: format!("proc:{}", wvp.pid),
                kind: TaskKind::Subprocess,
                title,
                subtitle,
                pid: Some(wvp.pid),
                ram_kb: ram_kb_for_pid(wvp.pid),
                cpu_percent: cpu_for_pid(wvp.pid),
                shared_process: false,
                status,
                badge: Some(badge),
                badge_color: Some(badge_color),
                tab_id: None,
                window_id: None,
                ext_key: None,
                is_active: true,
                is_audible: false,
                is_pinned: false,
                is_deferred: false,
                is_protected,
                can_terminate: !is_protected,
                terminate_label: if is_protected {
                    "Protégé".to_string()
                } else {
                    "Terminer".to_string()
                },
                can_focus: false,
                can_enable: false,
            });
        }

        // 3c. Any remaining OS child processes not already listed (e.g. crashpad / extra utility / worker)
        for osp in os_procs {
            if osp.pid == host_pid
                || listed_subproc_pids.contains(&osp.pid)
                || claimed_renderer_pids.contains(&osp.pid)
            {
                continue;
            }
            listed_subproc_pids.insert(osp.pid);
            subprocesses_count += 1;
            entries.push(TaskManagerEntry {
                id: format!("proc:{}", osp.pid),
                kind: TaskKind::Subprocess,
                title: format!("Sous-processus ({})", osp.exe_name),
                subtitle: format!("Processus enfant · Parent PID {}", osp.parent_pid),
                pid: Some(osp.pid),
                ram_kb: ram_kb_for_pid(osp.pid),
                cpu_percent: cpu_for_pid(osp.pid),
                shared_process: false,
                status: "Actif".to_string(),
                badge: Some("Sous-processus".to_string()),
                badge_color: Some("slate".to_string()),
                tab_id: None,
                window_id: None,
                ext_key: None,
                is_active: true,
                is_audible: false,
                is_pinned: false,
                is_deferred: false,
                is_protected: false,
                can_terminate: true,
                terminate_label: "Terminer".to_string(),
                can_focus: false,
                can_enable: false,
            });
        }

        let updated_at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        TaskManagerSnapshot {
            total_ram_mb: self.resources.total_ram_mb,
            total_cpu_percent,
            process_count: self.resources.process_count,
            loaded_tabs_count,
            deferred_tabs_count,
            extensions_count,
            active_extensions_count,
            subprocesses_count,
            logical_cpus: self.cpu_sampler.logical_cpus(),
            entries,
            status_message: self.task_manager_status.clone(),
            updated_at_ms,
        }
    }

    pub(in crate::runtime) fn push_task_manager_snapshot(&self, win_id: u64, snapshot: &TaskManagerSnapshot) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        if let Ok(encoded) = serde_json::to_string(snapshot) {
            let script = format!(
                "window.__chromanionTaskManagerSnapshot && window.__chromanionTaskManagerSnapshot({encoded});"
            );
            let _ = inst.shell_webview.evaluate_script(&script);
        }
    }

    pub(in crate::runtime) fn handle_end_task(
        &mut self,
        win_id: u64,
        kind: TaskKind,
        pid: Option<u32>,
        tab_id: Option<u64>,
        ext_key: Option<String>,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) -> bool {
        match kind {
            TaskKind::Tab => {
                let Some(tid) = tab_id else {
                    return false;
                };
                let Some((tab_win_id, _, tab_title, is_internal, is_tasks_self, has_wv)) =
                    self.session.find_tab(tid).map(|(w, ws, t)| {
                        let is_int = t.is_internal();
                        let is_self = w == win_id
                            && t.url.trim().to_ascii_lowercase().starts_with(TASKS_URL);
                        let wv = self
                            .windows
                            .get(&w)
                            .map(|inst| inst.tab_webviews.contains_key(&tid))
                            .unwrap_or(false);
                        (w, ws, t.display_title(), is_int, is_self, wv)
                    })
                else {
                    self.task_manager_status = Some("Cet onglet n'existe plus.".to_string());
                    self.request_task_manager_refresh(Some(win_id));
                    return false;
                };

                if is_tasks_self {
                    self.task_manager_status =
                        Some("L'onglet actif du Gestionnaire de tâches est protégé.".to_string());
                    self.request_task_manager_refresh(Some(win_id));
                    return false;
                }

                if has_wv && !is_internal {
                    // Check if this tab had a dedicated non-protected renderer PID
                    let protected = self.protected_process_pids();
                    let dedicated_pid = pid.filter(|&p| {
                        !protected.contains(&p)
                            && !self.tab_ram_map.get(&tid).map(|(_, shared)| *shared).unwrap_or(false)
                    });
                    let (target_win, mutation) = self.session.terminate_tab_process(tid);
                    if let Some(tw) = target_win {
                        self.apply_mutation(tw, mutation);
                    } else {
                        self.remove_tab_webview_anywhere(tid);
                        self.tab_ram_map.remove(&tid);
                    }
                    // If the renderer process was dedicated and is still alive (e.g. hung script), terminate it
                    if let Some(dpid) = dedicated_pid {
                        let _ = terminate_child_process(dpid, &protected);
                    }
                    self.broadcast_tab_updated(tid, json!({ "discarded": true, "status": "unloaded" }));
                    self.task_manager_status = Some(format!(
                        "Onglet « {tab_title} » terminé — mémoire libérée (rechargé à la demande)."
                    ));
                    self.push_ui_state_all();
                    self.request_task_manager_refresh(Some(win_id));
                    self.schedule_delayed_task_manager_refresh(Some(win_id), 350);
                    return false;
                }

                // Deferred or other internal tab: close it cleanly
                let should_exit = self.handle_ui_command(
                    tab_win_id,
                    FromUi::CloseTab { tab_id: tid },
                    elwt,
                );
                self.task_manager_status = Some(format!("Onglet « {tab_title} » fermé."));
                if !should_exit {
                    self.request_task_manager_refresh(Some(win_id));
                }
                should_exit
            }
            TaskKind::Extension => {
                let Some(key) = ext_key else {
                    return false;
                };
                let ext_name = self
                    .ext_manager
                    .read()
                    .ok()
                    .and_then(|m| m.find(&key).map(|e| e.name.clone()))
                    .unwrap_or_else(|| key.clone());
                let protected = self.protected_process_pids();

                let _ = self.handle_ui_command(
                    win_id,
                    FromUi::ToggleExtension {
                        key: key.clone(),
                        enabled: false,
                    },
                    elwt,
                );
                if let Some(ext_pid) = pid {
                    if !protected.contains(&ext_pid) {
                        let _ = terminate_child_process(ext_pid, &protected);
                    }
                }
                self.task_manager_status = Some(format!(
                    "Extension « {ext_name} » terminée et désactivée."
                ));
                self.request_task_manager_refresh(Some(win_id));
                self.schedule_delayed_task_manager_refresh(Some(win_id), 350);
                false
            }
            TaskKind::Subprocess => {
                let Some(target_pid) = pid else {
                    return false;
                };
                let protected = self.protected_process_pids();
                match terminate_child_process(target_pid, &protected) {
                    Ok(()) => {
                        self.task_manager_status =
                            Some(format!("Sous-processus PID {target_pid} terminé."));
                    }
                    Err(err) => {
                        self.task_manager_status = Some(err);
                    }
                }
                self.request_task_manager_refresh(Some(win_id));
                self.schedule_delayed_task_manager_refresh(Some(win_id), 350);
                false
            }
        }
    }
}
