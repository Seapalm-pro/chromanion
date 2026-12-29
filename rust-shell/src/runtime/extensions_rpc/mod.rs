//! Chrome MV3 extension bridge RPC serializers and `tabs` / `windows` / `tabGroups` handlers.

mod apis;

use super::*;

impl BrowserRuntime {
    pub(in crate::runtime) fn tab_to_chrome_json(&self, win_id: u64, ws_id: u64, tab: &Tab) -> Value {
        let win = self.session.window(win_id);
        let is_private = win.map(|w| w.is_private).unwrap_or(false);
        let is_active_ws = win.map(|w| w.active_workspace_id == ws_id).unwrap_or(false);
        let is_active =
            is_active_ws && win.and_then(|w| w.active_tab_id()) == Some(tab.id);
        let index = win
            .map(|w| {
                let mut offset = 0usize;
                for ws in &w.workspaces {
                    if ws.id == ws_id {
                        if let Some(pos) = ws.tabs.iter().position(|t| t.id == tab.id) {
                            return offset + pos;
                        }
                    }
                    offset += ws.tabs.len();
                }
                0
            })
            .unwrap_or(0);
        let status = match tab.load_state {
            TabLoadState::Deferred => "unloaded",
            TabLoadState::Loading => "loading",
            TabLoadState::Loaded | TabLoadState::Internal => "complete",
        };
        let mut obj = json!({
            "id": tab.id,
            "index": index,
            "windowId": win_id,
            "groupId": ws_id,
            "active": is_active,
            "highlighted": is_active,
            "pinned": tab.pinned,
            "audible": tab.is_audible,
            "mutedInfo": { "muted": tab.is_muted },
            "discarded": tab.load_state == TabLoadState::Deferred,
            "autoDiscardable": true,
            "incognito": is_private,
            "status": status,
            "url": tab.url,
            "pendingUrl": if tab.load_state == TabLoadState::Deferred { Value::String(tab.url.clone()) } else { Value::Null },
            "title": tab.display_title(),
        });
        if let Some(ref fav_url) = tab.favicon_url {
            obj["favIconUrl"] = Value::String(fav_url.clone());
        }
        obj
    }

    pub(in crate::runtime) fn broadcast_tab_updated(&self, tab_id: u64, change_info: Value) {
        if let Some((win_id, ws_id, tab)) = self.session.find_tab(tab_id) {
            let tab_json = self.tab_to_chrome_json(win_id, ws_id, tab);
            self.bridge.broadcast_event(
                "tabs.onUpdated",
                json!({
                    "tabId": tab_id,
                    "changeInfo": change_info,
                    "tab": tab_json,
                }),
                None,
            );
        }
    }

    pub(in crate::runtime) fn resolve_rpc_window_id(&self, val: Option<&Value>) -> Option<u64> {
        match val.and_then(|v| v.as_i64()) {
            Some(-2) => self.target_window_id(),
            Some(id) if id > 0 => Some(id as u64),
            _ => None,
        }
    }

    pub(in crate::runtime) fn bookmark_to_chrome_json(bm: &places::Bookmark, parent_id: &str, index: usize) -> Value {
        json!({
            "id": format!("bm_{}", bm.id),
            "parentId": parent_id,
            "index": index,
            "title": bm.title,
            "url": bm.url,
            "dateAdded": bm.created_at_ms,
        })
    }

    pub(in crate::runtime) fn bookmarks_tree_json(&self) -> Value {
        let folders = self.places.all_folders();
        let mut folder_nodes = Vec::new();
        for (fi, folder) in folders.iter().enumerate() {
            let folder_id = if fi == 0 {
                "1".to_string()
            } else {
                format!("folder_{}", fi + 1)
            };
            let children: Vec<Value> = self
                .places
                .bookmarks
                .iter()
                .filter(|b| &b.folder == folder)
                .enumerate()
                .map(|(idx, bm)| Self::bookmark_to_chrome_json(bm, &folder_id, idx))
                .collect();
            folder_nodes.push(json!({
                "id": folder_id,
                "parentId": "0",
                "index": fi,
                "title": folder,
                "children": children,
            }));
        }
        json!([{
            "id": "0",
            "title": "",
            "children": folder_nodes,
        }])
    }

    pub(in crate::runtime) fn download_to_chrome_json(d: &downloads::DownloadItem) -> Value {
        let state = match d.status {
            downloads::DownloadStatus::InProgress | downloads::DownloadStatus::Paused => {
                "in_progress"
            }
            downloads::DownloadStatus::Completed => "complete",
            downloads::DownloadStatus::Canceled | downloads::DownloadStatus::Interrupted => {
                "interrupted"
            }
        };
        json!({
            "id": d.id,
            "url": d.url,
            "finalUrl": d.url,
            "filename": d.file_path,
            "mime": d.mime_type,
            "bytesReceived": d.bytes_received,
            "totalBytes": d.total_bytes.map(|b| b as i64).unwrap_or(-1),
            "fileSize": d.total_bytes.map(|b| b as i64).unwrap_or(-1),
            "state": state,
            "exists": std::path::Path::new(&d.file_path).exists(),
            "paused": d.status == downloads::DownloadStatus::Paused,
            "canResume": d.can_resume,
            "startTime": d.started_at.to_string(),
            "error": d.error,
        })
    }

    pub(in crate::runtime) fn window_chrome_json(&self, win_id: u64, populate: bool) -> Value {
        let (w, h) = self
            .windows
            .get(&win_id)
            .map(|inst| inst.logical_window_size())
            .unwrap_or((1280.0, 820.0));
        let (left, top) = self
            .windows
            .get(&win_id)
            .and_then(|inst| inst.window.outer_position().ok())
            .map(|p| (p.x, p.y))
            .unwrap_or((0, 0));
        let focused = self
            .windows
            .get(&win_id)
            .map(|inst| inst.window_focused)
            .unwrap_or(false);
        let state_str = self
            .windows
            .get(&win_id)
            .map(|inst| {
                if inst.window_fullscreen {
                    "fullscreen"
                } else if inst.window_minimized {
                    "minimized"
                } else if inst.window.is_maximized() {
                    "maximized"
                } else {
                    "normal"
                }
            })
            .unwrap_or("normal");
        let is_private = self.session.is_window_private(win_id);

        let mut obj = json!({
            "id": win_id,
            "focused": focused,
            "incognito": is_private,
            "alwaysOnTop": false,
            "type": "normal",
            "state": state_str,
            "left": left,
            "top": top,
            "width": w as i64,
            "height": h as i64,
        });
        if populate {
            let mut tabs = Vec::new();
            if let Some(win_state) = self.session.window(win_id) {
                for ws in &win_state.workspaces {
                    for tab in &ws.tabs {
                        tabs.push(self.tab_to_chrome_json(win_id, ws.id, tab));
                    }
                }
            }
            obj["tabs"] = Value::Array(tabs);
        }
        obj
    }

    pub(in crate::runtime) fn handle_extension_rpc(
        &mut self,
        req: ExtensionRpcRequest,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) -> ExtensionRpcResponse {
        // Hydrate wv2_id immediately if the SW called an RPC before AddBrowserExtension's async callback ran
        if let Some(ref runtime_id) = req.wv2_id {
            if !runtime_id.is_empty() {
                let needs_id = self
                    .ext_manager
                    .read()
                    .ok()
                    .and_then(|m| m.find(&req.ext_key).map(|e| e.wv2_id.is_none()))
                    .unwrap_or(false);
                if needs_id {
                    if let Ok(mut mgr) = self.ext_manager.write() {
                        mgr.set_wv2_id(&req.ext_key, runtime_id.clone(), None);
                    }
                }
            }
        }
        match req.method.as_str() {
            // ==================== chrome.tabs.* ====================
            "tabs.query" => {
                let q = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let filter_active = q.get("active").and_then(|v| v.as_bool());
                let filter_highlighted = q.get("highlighted").and_then(|v| v.as_bool());
                let filter_pinned = q.get("pinned").and_then(|v| v.as_bool());
                let filter_discarded = q.get("discarded").and_then(|v| v.as_bool());
                let filter_audible = q.get("audible").and_then(|v| v.as_bool());
                let filter_muted = q.get("muted").and_then(|v| v.as_bool());
                let filter_status = q.get("status").and_then(|v| v.as_str());
                let filter_title = q.get("title").and_then(|v| v.as_str());
                let filter_index = q.get("index").and_then(|v| v.as_u64()).map(|n| n as usize);
                let filter_window_type = q.get("windowType").and_then(|v| v.as_str());
                let filter_group = q.get("groupId").and_then(|v| v.as_i64());
                let filter_window_id = self.resolve_rpc_window_id(q.get("windowId"));
                let filter_current_win =
                    q.get("currentWindow").and_then(|v| v.as_bool()).unwrap_or(false)
                        || q.get("lastFocusedWindow")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                let filter_urls: Vec<&str> = match q.get("url") {
                    Some(Value::String(s)) => vec![s.as_str()],
                    Some(Value::Array(arr)) => arr.iter().filter_map(|v| v.as_str()).collect(),
                    _ => Vec::new(),
                };
                let target_win = self.target_window_id();

                if let Some(wt) = filter_window_type {
                    if wt != "normal" {
                        return ExtensionRpcResponse::ok(Value::Array(Vec::new()));
                    }
                }

                let mut out = Vec::new();
                for win in &self.session.windows {
                    if let Some(wid) = filter_window_id {
                        if win.id != wid {
                            continue;
                        }
                    } else if filter_current_win && Some(win.id) != target_win {
                        continue;
                    }
                    let mut flat_idx = 0usize;
                    for ws in &win.workspaces {
                        for tab in &ws.tabs {
                            let cur_idx = flat_idx;
                            flat_idx += 1;

                            if let Some(gid) = filter_group {
                                if gid >= 0 && ws.id != gid as u64 {
                                    continue;
                                }
                            }
                            if filter_current_win
                                && filter_active == Some(true)
                                && ws.id != win.active_workspace_id
                            {
                                continue;
                            }
                            let is_active = ws.id == win.active_workspace_id
                                && ws.active_tab_id == Some(tab.id);
                            if let Some(a) = filter_active {
                                if is_active != a {
                                    continue;
                                }
                            }
                            if let Some(h) = filter_highlighted {
                                if is_active != h {
                                    continue;
                                }
                            }
                            if let Some(p) = filter_pinned {
                                if tab.pinned != p {
                                    continue;
                                }
                            }
                            if let Some(d) = filter_discarded {
                                if (tab.load_state == TabLoadState::Deferred) != d {
                                    continue;
                                }
                            }
                            if let Some(a) = filter_audible {
                                if tab.is_audible != a {
                                    continue;
                                }
                            }
                            if let Some(m) = filter_muted {
                                if tab.is_muted != m {
                                    continue;
                                }
                            }
                            if let Some(st) = filter_status {
                                let tab_st = match tab.load_state {
                                    TabLoadState::Deferred => "unloaded",
                                    TabLoadState::Loading => "loading",
                                    TabLoadState::Loaded | TabLoadState::Internal => "complete",
                                };
                                if tab_st != st {
                                    continue;
                                }
                            }
                            if let Some(idx) = filter_index {
                                if cur_idx != idx {
                                    continue;
                                }
                            }
                            if let Some(pat) = filter_title {
                                if !url_matches_pattern(&tab.display_title(), pat) {
                                    continue;
                                }
                            }
                            if !filter_urls.is_empty()
                                && !filter_urls
                                    .iter()
                                    .any(|pattern| url_matches_pattern(&tab.url, pattern))
                            {
                                continue;
                            }
                            out.push(self.tab_to_chrome_json(win.id, ws.id, tab));
                        }
                    }
                }
                ExtensionRpcResponse::ok(Value::Array(out))
            }

            "tabs.get" => {
                let Some(tab_id) = req.args.first().and_then(|v| v.as_u64()) else {
                    return ExtensionRpcResponse::err("tabId manquant");
                };
                if let Some((win_id, ws_id, tab)) = self.session.find_tab(tab_id) {
                    ExtensionRpcResponse::ok(self.tab_to_chrome_json(win_id, ws_id, tab))
                } else {
                    ExtensionRpcResponse::err(format!("Onglet {tab_id} introuvable"))
                }
            }

            "tabs.create" => {
                let props = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let active = props
                    .get("active")
                    .and_then(|v| v.as_bool())
                    .or_else(|| props.get("selected").and_then(|v| v.as_bool()))
                    .unwrap_or(true);
                let pinned = props
                    .get("pinned")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let opener_tab_id = props.get("openerTabId").and_then(|v| v.as_u64());
                let target_index = props
                    .get("index")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize);
                let raw_url = props
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or(NEWTAB_URL);

                let explicit_group = props.get("groupId").and_then(|v| v.as_u64());
                let win_id = self
                    .resolve_rpc_window_id(props.get("windowId"))
                    .filter(|wid| self.session.window(*wid).is_some())
                    .or_else(|| {
                        explicit_group.and_then(|gid| self.session.find_workspace_window(gid))
                    })
                    .or_else(|| {
                        opener_tab_id.and_then(|oid| self.session.find_tab(oid).map(|(w, _, _)| w))
                    })
                    .or_else(|| self.target_window_id());

                let Some(win_id) = win_id else {
                    return ExtensionRpcResponse::err("Aucune fenêtre disponible");
                };

                let ws_id = explicit_group
                    .filter(|gid| {
                        self.session
                            .window(win_id)
                            .map(|w| w.workspaces.iter().any(|ws| ws.id == *gid))
                            .unwrap_or(false)
                    })
                    .or_else(|| {
                        opener_tab_id.and_then(|oid| {
                            self.session
                                .find_tab(oid)
                                .filter(|(w, _, _)| *w == win_id)
                                .map(|(_, ws, _)| ws)
                        })
                    })
                    .or_else(|| self.session.window(win_id).map(|w| w.active_workspace_id))
                    .unwrap_or(0);

                let (tab_id, mutation) = if let Some(oid) = opener_tab_id {
                    self.session
                        .open_tab_after(win_id, ws_id, oid, raw_url.to_string(), !active)
                } else {
                    self.session
                        .open_tab(win_id, ws_id, raw_url.to_string(), !active)
                };
                self.apply_mutation(win_id, mutation);

                if pinned {
                    let (wid, m) = self.session.toggle_pin_tab(tab_id);
                    if let Some(w) = wid {
                        self.apply_mutation(w, m);
                    }
                }
                if let Some(idx) = target_index {
                    let (wid, m) = self.session.reorder_tab(tab_id, idx);
                    if let Some(w) = wid {
                        self.apply_mutation(w, m);
                    }
                }

                let tab_json = self
                    .session
                    .find_tab(tab_id)
                    .map(|(wid, w, t)| self.tab_to_chrome_json(wid, w, t))
                    .unwrap_or(Value::Null);
                self.bridge
                    .broadcast_event("tabs.onCreated", json!({ "tab": tab_json }), None);
                ExtensionRpcResponse::ok(tab_json)
            }

            "tabs.update" => {
                let target_id = req
                    .args
                    .first()
                    .and_then(|v| v.as_u64())
                    .or_else(|| {
                        self.target_window_id()
                            .and_then(|wid| self.session.window(wid))
                            .and_then(|w| w.active_tab_id())
                    });
                let Some(tab_id) = target_id else {
                    return ExtensionRpcResponse::err("Aucun onglet actif");
                };
                let Some((win_id, _, _)) = self.session.find_tab(tab_id) else {
                    return ExtensionRpcResponse::err(format!("Onglet {tab_id} introuvable"));
                };
                let props = req.args.get(1).cloned().unwrap_or_else(|| json!({}));

                let mut dirty = false;
                let mut need_sync = false;
                if let Some(new_url) = props.get("url").and_then(|v| v.as_str()) {
                    self.session.update_tab_url(tab_id, new_url.to_string());
                    self.action_tab_overrides.retain(|(_, tid), _| *tid != tab_id);
                    if is_internal_url(new_url) {
                        self.remove_tab_webview_anywhere(tab_id);
                        self.session
                            .set_tab_load_state(tab_id, TabLoadState::Internal);
                    } else if let Some(wv) = self
                        .windows
                        .get(&win_id)
                        .and_then(|inst| inst.tab_webviews.get(&tab_id))
                    {
                        let _ = wv.load_url(new_url);
                        self.session
                            .set_tab_load_state(tab_id, TabLoadState::Loading);
                    } else if self
                        .session
                        .window(win_id)
                        .and_then(|w| w.active_tab_id())
                        == Some(tab_id)
                    {
                        // Navigating the currently active internal tab to an external URL must load it!
                        need_sync = true;
                    }
                    dirty = true;
                }
                if let Some(muted) = props.get("muted").and_then(|v| v.as_bool()) {
                    if let Some((wid, true)) = self.session.set_tab_muted(tab_id, muted) {
                        if let Some(wv) = self
                            .windows
                            .get(&wid)
                            .and_then(|inst| inst.tab_webviews.get(&tab_id))
                        {
                            set_webview_muted(wv, muted);
                        }
                        dirty = true;
                    }
                }
                if let Some(pinned) = props.get("pinned").and_then(|v| v.as_bool()) {
                    if let Some((_, _, tab)) = self.session.find_tab(tab_id) {
                        if tab.pinned != pinned {
                            let (wid, m) = self.session.toggle_pin_tab(tab_id);
                            if let Some(w) = wid {
                                self.apply_mutation(w, m);
                            }
                        }
                    }
                }
                let want_active = props.get("active").and_then(|v| v.as_bool()) == Some(true)
                    || props.get("highlighted").and_then(|v| v.as_bool()) == Some(true)
                    || props.get("selected").and_then(|v| v.as_bool()) == Some(true);
                if want_active {
                    let (wid, m) = self.session.activate_tab(tab_id);
                    if let Some(w) = wid {
                        self.apply_mutation(w, m);
                    }
                } else if need_sync {
                    self.sync_active_webview(win_id);
                    if !self.session.is_window_private(win_id) {
                        self.save_session();
                    }
                    self.push_ui_state(win_id);
                } else if dirty {
                    if !self.session.is_window_private(win_id) {
                        self.save_session();
                    }
                    self.push_ui_state(win_id);
                }

                let tab_json = self
                    .session
                    .find_tab(tab_id)
                    .map(|(wid, w, t)| self.tab_to_chrome_json(wid, w, t))
                    .unwrap_or(Value::Null);
                self.broadcast_tab_updated(tab_id, props);
                ExtensionRpcResponse::ok(tab_json)
            }

            "tabs.remove" => {
                let ids: Vec<u64> = req
                    .args
                    .first()
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|x| x.as_u64()).collect())
                    .unwrap_or_default();
                for id in ids {
                    self.record_closed_tab(id);
                    let (wid, m) = self.session.close_tab(id);
                    if let Some(w) = wid {
                        self.apply_mutation(w, m);
                    }
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "tabs.reload" => {
                let tid = req.args.first().and_then(|v| v.as_u64()).or_else(|| {
                    self.target_window_id()
                        .and_then(|wid| self.session.window(wid))
                        .and_then(|w| w.active_tab_id())
                });
                let bypass_cache = req
                    .args
                    .get(1)
                    .and_then(|v| v.get("bypassCache"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if let Some(id) = tid {
                    if let Some((wid, _, _)) = self.session.find_tab(id) {
                        if let Some(wv) = self
                            .windows
                            .get(&wid)
                            .and_then(|inst| inst.tab_webviews.get(&id))
                        {
                            let js = if bypass_cache {
                                "location.reload(true);"
                            } else {
                                "location.reload();"
                            };
                            let _ = wv.evaluate_script(js);
                        }
                    }
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "tabs.duplicate" => {
                let Some(tab_id) = req.args.first().and_then(|v| v.as_u64()) else {
                    return ExtensionRpcResponse::err("tabId manquant");
                };
                let (info, mutation) = self.session.duplicate_tab(tab_id);
                if let Some((wid, new_id)) = info {
                    self.apply_mutation(wid, mutation);
                    let tj = self
                        .session
                        .find_tab(new_id)
                        .map(|(w, ws, t)| self.tab_to_chrome_json(w, ws, t))
                        .unwrap_or(Value::Null);
                    self.bridge
                        .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                    ExtensionRpcResponse::ok(tj)
                } else {
                    ExtensionRpcResponse::err(format!("Onglet {tab_id} introuvable"))
                }
            }

            "tabs.discard" => {
                let tid = req.args.first().and_then(|v| v.as_u64()).or_else(|| {
                    self.target_window_id()
                        .and_then(|wid| self.session.window(wid))
                        .and_then(|w| w.active_tab_id())
                });
                let Some(tab_id) = tid else {
                    return ExtensionRpcResponse::err("Aucun onglet à décharger");
                };
                let (wid, mutation) = self.session.unload_tab(tab_id);
                if let Some(w) = wid {
                    self.apply_mutation(w, mutation);
                    self.broadcast_tab_updated(
                        tab_id,
                        json!({ "discarded": true, "status": "unloaded" }),
                    );
                    let tj = self
                        .session
                        .find_tab(tab_id)
                        .map(|(w, ws, t)| self.tab_to_chrome_json(w, ws, t))
                        .unwrap_or(Value::Null);
                    ExtensionRpcResponse::ok(tj)
                } else {
                    ExtensionRpcResponse::err(format!("Onglet {tab_id} introuvable"))
                }
            }

            "tabs.move" => {
                let ids: Vec<u64> = req
                    .args
                    .first()
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|x| x.as_u64()).collect())
                    .unwrap_or_default();
                let props = req.args.get(1).cloned().unwrap_or_else(|| json!({}));
                let target_win = self.resolve_rpc_window_id(props.get("windowId"));
                let target_idx = props.get("index").and_then(|v| v.as_i64()).unwrap_or(-1);

                let mut moved = Vec::new();
                for (offset, tid) in ids.iter().copied().enumerate() {
                    if let Some(dst_wid) = target_win {
                        if let Some((src_wid, _, _)) = self.session.find_tab(tid) {
                            if src_wid != dst_wid {
                                let opt_idx = if target_idx >= 0 {
                                    Some((target_idx as usize).saturating_add(offset))
                                } else {
                                    None
                                };
                                let _ = self.transfer_tab_to_window(
                                    tid, dst_wid, None, opt_idx, None, false, false,
                                );
                                if let Some((w, ws, t)) = self.session.find_tab(tid) {
                                    moved.push(self.tab_to_chrome_json(w, ws, t));
                                }
                                continue;
                            }
                        }
                    }
                    if target_idx >= 0 {
                        let idx = (target_idx as usize).saturating_add(offset);
                        let (wid, m) = self.session.reorder_tab(tid, idx);
                        if let Some(w) = wid {
                            self.apply_mutation(w, m);
                            self.bridge.broadcast_event(
                                "tabs.onMoved",
                                json!({ "tabId": tid, "windowId": w, "toIndex": idx }),
                                None,
                            );
                        }
                    }
                    if let Some((w, ws, t)) = self.session.find_tab(tid) {
                        moved.push(self.tab_to_chrome_json(w, ws, t));
                    }
                }
                if moved.len() == 1 {
                    ExtensionRpcResponse::ok(moved.remove(0))
                } else {
                    ExtensionRpcResponse::ok(Value::Array(moved))
                }
            }

            "tabs.ungroup" => {
                let ids: Vec<u64> = req
                    .args
                    .first()
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|x| x.as_u64()).collect())
                    .unwrap_or_default();
                for tid in ids {
                    if let Some((wid, cur_ws, _)) = self.session.find_tab(tid) {
                        let first_ws = self
                            .session
                            .window(wid)
                            .and_then(|w| w.workspaces.first().map(|ws| ws.id));
                        if let Some(dst_ws) = first_ws.filter(|&id| id != cur_ws) {
                            let (w, m) = self.session.move_tab_to_workspace(tid, dst_ws);
                            if let Some(w) = w {
                                self.apply_mutation(w, m);
                            }
                        }
                    }
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "tabs.getZoom" => {
                let tid = req.args.first().and_then(|v| v.as_u64()).or_else(|| {
                    self.target_window_id()
                        .and_then(|wid| self.session.window(wid))
                        .and_then(|w| w.active_tab_id())
                });
                let factor = tid
                    .and_then(|id| self.session.find_tab(id))
                    .map(|(_, _, t)| self.session.effective_tab_zoom(t) as f64 / 100.0)
                    .unwrap_or(self.session.settings.default_zoom_percent as f64 / 100.0);
                ExtensionRpcResponse::ok(json!(factor))
            }

            "tabs.setZoom" => {
                let tid = req.args.first().and_then(|v| v.as_u64()).or_else(|| {
                    self.target_window_id()
                        .and_then(|wid| self.session.window(wid))
                        .and_then(|w| w.active_tab_id())
                });
                let factor = req.args.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0);
                if let Some(tab_id) = tid {
                    let zoom_opt = if factor <= 0.0 {
                        None
                    } else {
                        Some((factor * 100.0).round().clamp(25.0, 500.0) as u16)
                    };
                    if let Some((wid, effective)) = self.session.set_tab_zoom(tab_id, zoom_opt) {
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
                ExtensionRpcResponse::ok(Value::Null)
            }

            "tabs.goBack" => {
                let tid = req.args.first().and_then(|v| v.as_u64()).or_else(|| {
                    self.target_window_id()
                        .and_then(|wid| self.session.window(wid))
                        .and_then(|w| w.active_tab_id())
                });
                if let Some(id) = tid {
                    if let Some((wid, _, _)) = self.session.find_tab(id) {
                        if let Some(wv) = self
                            .windows
                            .get(&wid)
                            .and_then(|inst| inst.tab_webviews.get(&id))
                        {
                            let _ = wv.evaluate_script("history.back();");
                        }
                    }
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "tabs.goForward" => {
                let tid = req.args.first().and_then(|v| v.as_u64()).or_else(|| {
                    self.target_window_id()
                        .and_then(|wid| self.session.window(wid))
                        .and_then(|w| w.active_tab_id())
                });
                if let Some(id) = tid {
                    if let Some((wid, _, _)) = self.session.find_tab(id) {
                        if let Some(wv) = self
                            .windows
                            .get(&wid)
                            .and_then(|inst| inst.tab_webviews.get(&id))
                        {
                            let _ = wv.evaluate_script("history.forward();");
                        }
                    }
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "tabs.group" => {
                let opts = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let tab_ids: Vec<u64> = match opts.get("tabIds") {
                    Some(Value::Array(arr)) => arr.iter().filter_map(|x| x.as_u64()).collect(),
                    Some(Value::Number(n)) => n.as_u64().into_iter().collect(),
                    _ => Vec::new(),
                };
                let win_id = tab_ids
                    .first()
                    .and_then(|tid| self.session.find_tab(*tid).map(|(w, _, _)| w))
                    .or_else(|| self.target_window_id());
                let Some(win_id) = win_id else {
                    return ExtensionRpcResponse::err("Aucune fenêtre");
                };

                let target_ws = if let Some(gid) = opts.get("groupId").and_then(|v| v.as_u64()) {
                    gid
                } else {
                    let m = self.session.create_workspace(
                        win_id,
                        "Espace".into(),
                        "🧩".into(),
                        "purple".into(),
                    );
                    self.apply_mutation(win_id, m);
                    let new_gid = self
                        .session
                        .window(win_id)
                        .map(|w| w.active_workspace_id)
                        .unwrap_or(0);
                    self.bridge.broadcast_event(
                        "tabGroups.onCreated",
                        json!({
                            "group": {
                                "id": new_gid,
                                "title": "Espace",
                                "color": "purple",
                                "collapsed": false,
                                "windowId": win_id,
                            }
                        }),
                        None,
                    );
                    new_gid
                };
                for tid in tab_ids {
                    let (wid, m) = self.session.move_tab_to_workspace(tid, target_ws);
                    if let Some(w) = wid {
                        self.apply_mutation(w, m);
                    }
                }
                ExtensionRpcResponse::ok(json!(target_ws))
            }

            "tabs.highlight" => {
                let info = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let wid = self
                    .resolve_rpc_window_id(info.get("windowId"))
                    .or_else(|| self.target_window_id())
                    .unwrap_or(1);
                let first_idx = match info.get("tabs") {
                    Some(Value::Number(n)) => n.as_u64().map(|v| v as usize),
                    Some(Value::Array(arr)) => arr.first().and_then(|v| v.as_u64()).map(|v| v as usize),
                    _ => None,
                };
                if let Some(idx) = first_idx {
                    let m = self.session.activate_tab_index(wid, idx);
                    self.apply_mutation(wid, m);
                }
                ExtensionRpcResponse::ok(self.window_chrome_json(wid, false))
            }

            // ==================== chrome.windows.* ====================
            "windows.getCurrent" => {
                let populate = req
                    .args
                    .first()
                    .and_then(|v| v.get("populate"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let Some(wid) = self.target_window_id() else {
                    return ExtensionRpcResponse::err("Aucune fenêtre");
                };
                ExtensionRpcResponse::ok(self.window_chrome_json(wid, populate))
            }

            "windows.get" => {
                let wid = self
                    .resolve_rpc_window_id(req.args.first())
                    .or_else(|| self.target_window_id());
                let populate = req
                    .args
                    .get(1)
                    .and_then(|v| v.get("populate"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if let Some(id) = wid.filter(|id| self.session.window(*id).is_some()) {
                    ExtensionRpcResponse::ok(self.window_chrome_json(id, populate))
                } else {
                    ExtensionRpcResponse::err("Fenêtre introuvable")
                }
            }

            "windows.getAll" => {
                let populate = req
                    .args
                    .first()
                    .and_then(|v| v.get("populate"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let wins: Vec<Value> = self
                    .session
                    .windows
                    .iter()
                    .map(|w| self.window_chrome_json(w.id, populate))
                    .collect();
                ExtensionRpcResponse::ok(Value::Array(wins))
            }

            "windows.create" => {
                let data = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let incognito = data
                    .get("incognito")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let focused = data
                    .get("focused")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                if let Some(move_tid) = data.get("tabId").and_then(|v| v.as_u64()) {
                    if let Some(new_wid) =
                        self.detach_tab_to_new_window(move_tid, None, focused, elwt)
                    {
                        let win_json = self.window_chrome_json(new_wid, true);
                        return ExtensionRpcResponse::ok(win_json);
                    }
                }
                let urls: Vec<String> = match data.get("url") {
                    Some(Value::String(s)) if !s.trim().is_empty() => vec![s.clone()],
                    Some(Value::Array(arr)) => arr
                        .iter()
                        .filter_map(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .map(|s| s.to_string())
                        .collect(),
                    _ => Vec::new(),
                };
                let parent = self.target_window_id();
                if let Some(new_wid) = self.open_new_window(incognito, urls, focused, parent, elwt) {
                    ExtensionRpcResponse::ok(self.window_chrome_json(new_wid, true))
                } else {
                    ExtensionRpcResponse::err("Impossible de créer la fenêtre")
                }
            }

            "windows.update" => {
                let wid = self
                    .resolve_rpc_window_id(req.args.first())
                    .or_else(|| self.target_window_id());
                let info = req.args.get(1).cloned().unwrap_or_else(|| json!({}));
                let Some(wid) = wid.filter(|id| self.windows.contains_key(id)) else {
                    return ExtensionRpcResponse::err("Fenêtre introuvable");
                };
                if let Some(state_str) = info.get("state").and_then(|v| v.as_str()) {
                    let headless = self.headless;
                    if let Some(inst) = self.windows.get_mut(&wid) {
                        match state_str {
                            "minimized" => {
                                if !headless {
                                    inst.window.set_minimized(true);
                                }
                                inst.window_minimized = true;
                            }
                            "maximized" => {
                                if !headless {
                                    inst.window.set_minimized(false);
                                    inst.window.set_maximized(true);
                                }
                                inst.window_minimized = false;
                                inst.window_maximized = true;
                            }
                            "normal" => {
                                if !headless {
                                    inst.window.set_fullscreen(None);
                                    inst.window.set_minimized(false);
                                    inst.window.set_maximized(false);
                                }
                                inst.window_fullscreen = false;
                                inst.window_minimized = false;
                                inst.window_maximized = false;
                            }
                            "fullscreen" => {
                                if !headless {
                                    inst.window.set_fullscreen(Some(
                                        tao::window::Fullscreen::Borderless(None),
                                    ));
                                }
                                inst.window_fullscreen = true;
                            }
                            _ => {}
                        }
                    }
                    self.resize_window(wid);
                    self.push_ui_state(wid);
                }
                if info.get("focused").and_then(|v| v.as_bool()) == Some(true) {
                    self.focus_window(wid);
                }
                ExtensionRpcResponse::ok(self.window_chrome_json(wid, false))
            }

            "windows.remove" => {
                let wid = self
                    .resolve_rpc_window_id(req.args.first())
                    .or_else(|| self.target_window_id());
                if let Some(id) = wid.filter(|id| self.windows.contains_key(id)) {
                    if self.windows.len() > 1 {
                        self.close_window(id);
                    }
                    ExtensionRpcResponse::ok(Value::Null)
                } else {
                    ExtensionRpcResponse::err("Fenêtre introuvable")
                }
            }

            // ==================== chrome.tabGroups.* -> Chromanion Workspaces ====================
            "tabGroups.query" => {
                let q = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let filter_wid = self.resolve_rpc_window_id(q.get("windowId"));
                let filter_title = q.get("title").and_then(|v| v.as_str());
                let filter_color = q.get("color").and_then(|v| v.as_str());
                let mut groups = Vec::new();
                for win in &self.session.windows {
                    if let Some(wid) = filter_wid {
                        if win.id != wid {
                            continue;
                        }
                    }
                    for ws in &win.workspaces {
                        if let Some(t) = filter_title {
                            if !url_matches_pattern(&ws.name, t) {
                                continue;
                            }
                        }
                        if let Some(c) = filter_color {
                            if !ws.color.eq_ignore_ascii_case(c) {
                                continue;
                            }
                        }
                        groups.push(json!({
                            "id": ws.id,
                            "title": ws.name,
                            "color": ws.color,
                            "collapsed": false,
                            "windowId": win.id,
                        }));
                    }
                }
                ExtensionRpcResponse::ok(Value::Array(groups))
            }

            "tabGroups.get" => {
                let gid = req.args.first().and_then(|v| v.as_u64()).unwrap_or(0);
                for win in &self.session.windows {
                    if let Some(ws) = win.workspaces.iter().find(|w| w.id == gid) {
                        return ExtensionRpcResponse::ok(json!({
                            "id": ws.id,
                            "title": ws.name,
                            "color": ws.color,
                            "collapsed": false,
                            "windowId": win.id,
                        }));
                    }
                }
                ExtensionRpcResponse::err("Groupe introuvable")
            }

            "tabGroups.update" => {
                let gid = req.args.first().and_then(|v| v.as_u64()).unwrap_or(0);
                let props = req.args.get(1).cloned().unwrap_or_else(|| json!({}));
                let found = self.session.windows.iter().find_map(|win| {
                    win.workspaces
                        .iter()
                        .find(|w| w.id == gid)
                        .map(|ws| (win.id, ws.clone()))
                });
                if let Some((win_id, ws)) = found {
                    let name = props
                        .get("title")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or(ws.name);
                    let color = props
                        .get("color")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or(ws.color);
                    let m = self.session.update_workspace(
                        win_id,
                        gid,
                        name.clone(),
                        ws.icon,
                        color.clone(),
                    );
                    self.apply_mutation(win_id, m);
                    let group_json = json!({
                        "id": gid,
                        "title": name,
                        "color": color,
                        "collapsed": false,
                        "windowId": win_id,
                    });
                    self.bridge.broadcast_event(
                        "tabGroups.onUpdated",
                        json!({ "group": group_json }),
                        None,
                    );
                    ExtensionRpcResponse::ok(group_json)
                } else {
                    ExtensionRpcResponse::err("Groupe introuvable")
                }
            }

            _ => self.handle_extension_rpc_apis(req),
        }
    }
}

pub(in crate::runtime) fn url_matches_pattern(url: &str, pattern: &str) -> bool {
    if pattern == "<all_urls>" || pattern == "*" || pattern == "*://*/*" {
        return true;
    }
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return url == pattern;
    }
    let mut rest = url;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if i == 0 {
            if !rest.starts_with(part) {
                return false;
            }
            rest = &rest[part.len()..];
        } else if i == parts.len() - 1 {
            if !rest.ends_with(part) {
                return false;
            }
        } else if let Some(idx) = rest.find(part) {
            rest = &rest[idx + part.len()..];
        } else {
            return false;
        }
    }
    true
}

pub(in crate::runtime) fn find_bookmark_node<'a>(val: &'a Value, target_id: &str) -> Option<&'a Value> {
    match val {
        Value::Array(arr) => arr.iter().find_map(|item| find_bookmark_node(item, target_id)),
        Value::Object(map) => {
            if map.get("id").and_then(|v| v.as_str()) == Some(target_id) {
                return Some(val);
            }
            if let Some(children) = map.get("children") {
                return find_bookmark_node(children, target_id);
            }
            None
        }
        _ => None,
    }
}

pub(in crate::runtime) fn parse_css_color_rgba(css: &str) -> [u8; 4] {
    let trimmed = css.trim();
    if let Some(hex) = trimmed.strip_prefix('#') {
        if hex.len() == 6 {
            let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(37);
            let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(99);
            let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(235);
            return [r, g, b, 255];
        }
        if hex.len() == 3 {
            let dup = |c: &str| u8::from_str_radix(c, 16).map(|n| n * 17).unwrap_or(0);
            return [dup(&hex[0..1]), dup(&hex[1..2]), dup(&hex[2..3]), 255];
        }
    }
    if let Some(inner) = trimmed
        .strip_prefix("rgb(")
        .or_else(|| trimmed.strip_prefix("rgba("))
        .and_then(|s| s.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').map(|s| s.trim()).collect();
        if parts.len() >= 3 {
            let r = parts[0].parse::<u8>().unwrap_or(37);
            let g = parts[1].parse::<u8>().unwrap_or(99);
            let b = parts[2].parse::<u8>().unwrap_or(235);
            let a = parts
                .get(3)
                .and_then(|s| s.parse::<f64>().ok())
                .map(|f| (f * 255.0).round().clamp(0.0, 255.0) as u8)
                .unwrap_or(255);
            return [r, g, b, a];
        }
    }
    [0, 0, 0, 0]
}

