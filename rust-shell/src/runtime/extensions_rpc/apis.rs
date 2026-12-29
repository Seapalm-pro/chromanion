//! Chrome MV3 extension bridge RPC handlers for `action`, `sidePanel`, `contextMenus`, `sessions`, `bookmarks`, `history`, and `downloads`.

use crate::runtime::*;

impl BrowserRuntime {
    pub(in crate::runtime) fn handle_extension_rpc_apis(
        &mut self,
        req: ExtensionRpcRequest,
    ) -> ExtensionRpcResponse {
        match req.method.as_str() {
            // ==================== chrome.action.* -> Chromanion Toolbar ====================
            "action.setBadgeText" => {
                let details = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let text = details
                    .get("text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let mut changed = false;
                if let Some(tab_id) = details.get("tabId").and_then(|v| v.as_u64()) {
                    let entry = self
                        .action_tab_overrides
                        .entry((req.ext_key.clone(), tab_id))
                        .or_default();
                    if entry.badge_text.as_deref() != Some(text.as_str()) {
                        entry.badge_text = Some(text);
                        changed = true;
                    }
                } else if let Ok(mut mgr) = self.ext_manager.write() {
                    if let Some(ext) = mgr.find_mut(&req.ext_key) {
                        if ext.badge_text != text {
                            ext.badge_text = text;
                            changed = true;
                        }
                    }
                }
                if changed {
                    self.push_ui_state_all();
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "action.getBadgeText" => {
                let tab_id = req
                    .args
                    .first()
                    .and_then(|v| v.get("tabId"))
                    .and_then(|v| v.as_u64());
                let text = tab_id
                    .and_then(|tid| self.action_tab_overrides.get(&(req.ext_key.clone(), tid)))
                    .and_then(|ov| ov.badge_text.clone())
                    .unwrap_or_else(|| {
                        self.ext_manager
                            .read()
                            .ok()
                            .and_then(|m| m.find(&req.ext_key).map(|e| e.badge_text.clone()))
                            .unwrap_or_default()
                    });
                ExtensionRpcResponse::ok(json!(text))
            }

            "action.setBadgeBackgroundColor" => {
                let details = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let color_val = details.get("color");
                let css = match color_val {
                    Some(Value::String(s)) => s.clone(),
                    Some(Value::Array(arr)) if arr.len() >= 4 => {
                        let r = arr[0].as_u64().unwrap_or(37);
                        let g = arr[1].as_u64().unwrap_or(99);
                        let b = arr[2].as_u64().unwrap_or(235);
                        let a = arr[3].as_f64().unwrap_or(255.0) / 255.0;
                        format!("rgba({r},{g},{b},{a:.3})")
                    }
                    Some(Value::Array(arr)) if arr.len() >= 3 => {
                        let r = arr[0].as_u64().unwrap_or(37);
                        let g = arr[1].as_u64().unwrap_or(99);
                        let b = arr[2].as_u64().unwrap_or(235);
                        format!("rgb({r},{g},{b})")
                    }
                    _ => String::new(),
                };
                let mut changed = false;
                if let Some(tab_id) = details.get("tabId").and_then(|v| v.as_u64()) {
                    let entry = self
                        .action_tab_overrides
                        .entry((req.ext_key.clone(), tab_id))
                        .or_default();
                    if entry.badge_color.as_deref() != Some(css.as_str()) {
                        entry.badge_color = Some(css);
                        changed = true;
                    }
                } else if let Ok(mut mgr) = self.ext_manager.write() {
                    if let Some(ext) = mgr.find_mut(&req.ext_key) {
                        if ext.badge_color != css {
                            ext.badge_color = css;
                            changed = true;
                        }
                    }
                }
                if changed {
                    self.push_ui_state_all();
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "action.getBadgeBackgroundColor" => {
                let tab_id = req
                    .args
                    .first()
                    .and_then(|v| v.get("tabId"))
                    .and_then(|v| v.as_u64());
                let color = tab_id
                    .and_then(|tid| self.action_tab_overrides.get(&(req.ext_key.clone(), tid)))
                    .and_then(|ov| ov.badge_color.clone())
                    .unwrap_or_else(|| {
                        self.ext_manager
                            .read()
                            .ok()
                            .and_then(|m| m.find(&req.ext_key).map(|e| e.badge_color.clone()))
                            .unwrap_or_default()
                    });
                ExtensionRpcResponse::ok(json!(parse_css_color_rgba(&color)))
            }

            "action.setTitle" => {
                let details = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let title = details
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let mut changed = false;
                if let Some(tab_id) = details.get("tabId").and_then(|v| v.as_u64()) {
                    let entry = self
                        .action_tab_overrides
                        .entry((req.ext_key.clone(), tab_id))
                        .or_default();
                    if entry.title.as_deref() != Some(title.as_str()) {
                        entry.title = Some(title);
                        changed = true;
                    }
                } else if let Ok(mut mgr) = self.ext_manager.write() {
                    if let Some(ext) = mgr.find_mut(&req.ext_key) {
                        if ext.title != title {
                            ext.title = title;
                            changed = true;
                        }
                    }
                }
                if changed {
                    self.push_ui_state_all();
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "action.getTitle" => {
                let tab_id = req
                    .args
                    .first()
                    .and_then(|v| v.get("tabId"))
                    .and_then(|v| v.as_u64());
                let title = tab_id
                    .and_then(|tid| self.action_tab_overrides.get(&(req.ext_key.clone(), tid)))
                    .and_then(|ov| ov.title.clone())
                    .unwrap_or_else(|| {
                        self.ext_manager
                            .read()
                            .ok()
                            .and_then(|m| m.find(&req.ext_key).map(|e| e.display_title().to_string()))
                            .unwrap_or_default()
                    });
                ExtensionRpcResponse::ok(json!(title))
            }

            "action.setPopup" => {
                let details = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let popup = details
                    .get("popup")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim_start_matches('/').to_string())
                    .unwrap_or_default();
                if let Some(tab_id) = details.get("tabId").and_then(|v| v.as_u64()) {
                    self.action_tab_overrides
                        .entry((req.ext_key.clone(), tab_id))
                        .or_default()
                        .popup = Some(popup);
                } else if let Ok(mut mgr) = self.ext_manager.write() {
                    if let Some(ext) = mgr.find_mut(&req.ext_key) {
                        ext.runtime_popup = Some(popup);
                        mgr.save();
                    }
                }
                self.push_ui_state_all();
                ExtensionRpcResponse::ok(Value::Null)
            }

            "action.getPopup" => {
                let tab_id = req
                    .args
                    .first()
                    .and_then(|v| v.get("tabId"))
                    .and_then(|v| v.as_u64());
                let popup = if let Some(ov_popup) = tab_id
                    .and_then(|tid| self.action_tab_overrides.get(&(req.ext_key.clone(), tid)))
                    .and_then(|ov| ov.popup.clone())
                {
                    ov_popup
                } else {
                    self.ext_manager
                        .read()
                        .ok()
                        .and_then(|m| {
                            m.find(&req.ext_key)
                                .and_then(|e| e.effective_popup().map(|s| s.to_string()))
                        })
                        .unwrap_or_default()
                };
                ExtensionRpcResponse::ok(json!(popup))
            }

            "action.setEnabled" => {
                let tab_id = req.args.first().and_then(|v| v.as_u64());
                let enabled = req.args.get(1).and_then(|v| v.as_bool()).unwrap_or(true);
                if let Some(tid) = tab_id {
                    self.action_tab_overrides
                        .entry((req.ext_key.clone(), tid))
                        .or_default()
                        .enabled = Some(enabled);
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "action.isEnabled" => {
                let tab_id = req.args.first().and_then(|v| v.as_u64());
                let enabled = tab_id
                    .and_then(|tid| self.action_tab_overrides.get(&(req.ext_key.clone(), tid)))
                    .and_then(|ov| ov.enabled)
                    .unwrap_or(true);
                ExtensionRpcResponse::ok(json!(enabled))
            }

            "action.getUserSettings" => {
                let is_on_toolbar = self
                    .ext_manager
                    .read()
                    .ok()
                    .and_then(|m| m.find(&req.ext_key).map(|e| e.pinned))
                    .unwrap_or(true);
                ExtensionRpcResponse::ok(json!({ "isOnToolbar": is_on_toolbar }))
            }

            "action.openPopup" => {
                let target_wid = self
                    .target_window_id()
                    .filter(|wid| self.is_extension_allowed_in_window(*wid, &req.ext_key))
                    .or_else(|| {
                        self.session
                            .windows
                            .iter()
                            .find(|w| {
                                self.windows.contains_key(&w.id)
                                    && self.is_extension_allowed_in_window(w.id, &req.ext_key)
                            })
                            .map(|w| w.id)
                    });
                if let Some(wid) = target_wid {
                    self.open_extension_popup(wid, &req.ext_key);
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "action.closePopup" => {
                self.close_all_extension_popups(Some(&req.ext_key));
                ExtensionRpcResponse::ok(Value::Null)
            }

            "action.resizePopup" => {
                let details = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let w = details.get("width").and_then(|v| v.as_f64());
                let h = details.get("height").and_then(|v| v.as_f64());
                if let (Some(width), Some(height)) = (w, h) {
                    let target_wids: Vec<u64> = self
                        .windows
                        .iter()
                        .filter(|(_, inst)| {
                            inst.popup_webview
                                .as_ref()
                                .map(|(k, _)| k == &req.ext_key)
                                .unwrap_or(false)
                        })
                        .map(|(&wid, _)| wid)
                        .collect();
                    for wid in target_wids {
                        self.resize_extension_popup(wid, width, height);
                    }
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            // ==================== chrome.commands.* ====================
            "commands.getAll" => {
                let cmds: Vec<Value> = self
                    .ext_manager
                    .read()
                    .ok()
                    .and_then(|m| {
                        m.find(&req.ext_key).map(|e| {
                            e.commands
                                .iter()
                                .map(|c| {
                                    json!({
                                        "name": c.name,
                                        "description": c.description,
                                        "shortcut": c.effective_shortcut(),
                                    })
                                })
                                .collect()
                        })
                    })
                    .unwrap_or_default();
                ExtensionRpcResponse::ok(Value::Array(cmds))
            }

            // ==================== chrome.extension.* ====================
            "extension.isAllowedIncognitoAccess" => {
                let allowed = self
                    .ext_manager
                    .read()
                    .ok()
                    .and_then(|m| m.find(&req.ext_key).map(|e| e.allow_in_private))
                    .unwrap_or(false);
                ExtensionRpcResponse::ok(json!(allowed))
            }

            // ==================== chrome.sidePanel.* ====================
            "sidePanel.setPanelBehavior" => {
                let behavior = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let entry = self.side_panel_states.entry(req.ext_key).or_default();
                if let Some(v) = behavior
                    .get("openPanelOnActionClick")
                    .and_then(|v| v.as_bool())
                {
                    entry.open_panel_on_action_click = v;
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "sidePanel.getPanelBehavior" => {
                let open_on_click = self
                    .side_panel_states
                    .get(&req.ext_key)
                    .map(|s| s.open_panel_on_action_click)
                    .unwrap_or(false);
                ExtensionRpcResponse::ok(json!({ "openPanelOnActionClick": open_on_click }))
            }

            "sidePanel.setOptions" => {
                let opts = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let tab_id = opts.get("tabId").and_then(|v| v.as_u64());
                let path = opts
                    .get("path")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim_start_matches('/').trim_start_matches("./").to_string());
                let enabled = opts.get("enabled").and_then(|v| v.as_bool());
                {
                    let entry = self.side_panel_states.entry(req.ext_key.clone()).or_default();
                    if let Some(tid) = tab_id {
                        let tab_ov = entry.tab_overrides.entry(tid).or_default();
                        if let Some(p) = path {
                            tab_ov.path = Some(p);
                        }
                        if let Some(en) = enabled {
                            tab_ov.enabled = Some(en);
                        }
                    } else {
                        if let Some(p) = path {
                            entry.default_path = Some(p);
                        }
                        if let Some(en) = enabled {
                            entry.default_enabled = Some(en);
                        }
                    }
                }
                let wids: Vec<u64> = self.windows.keys().copied().collect();
                for wid in wids {
                    self.sync_side_panel_for_active_tab(wid);
                }
                self.push_ui_state_all();
                ExtensionRpcResponse::ok(Value::Null)
            }

            "sidePanel.getOptions" => {
                let opts = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let tab_id = opts.get("tabId").and_then(|v| v.as_u64());
                let (path_opt, enabled) = self.resolve_side_panel_options(&req.ext_key, tab_id);
                let mut res = json!({ "enabled": enabled });
                if let Some(p) = path_opt {
                    res["path"] = Value::String(p);
                }
                if let Some(tid) = tab_id {
                    res["tabId"] = json!(tid);
                }
                ExtensionRpcResponse::ok(res)
            }

            "sidePanel.open" => {
                let opts = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let tab_id = opts.get("tabId").and_then(|v| v.as_u64());
                let explicit_wid = self.resolve_rpc_window_id(opts.get("windowId"));
                let target_wid = explicit_wid
                    .or_else(|| tab_id.and_then(|tid| self.session.find_tab(tid).map(|(w, _, _)| w)))
                    .or_else(|| {
                        self.target_window_id()
                            .filter(|wid| self.is_extension_allowed_in_window(*wid, &req.ext_key))
                    })
                    .or_else(|| {
                        self.session
                            .windows
                            .iter()
                            .find(|w| {
                                self.windows.contains_key(&w.id)
                                    && self.is_extension_allowed_in_window(w.id, &req.ext_key)
                            })
                            .map(|w| w.id)
                    });
                let Some(wid) = target_wid else {
                    return ExtensionRpcResponse::err("Aucune fenêtre cible disponible");
                };
                match self.open_extension_side_panel(wid, &req.ext_key, tab_id) {
                    Ok(()) => ExtensionRpcResponse::ok(Value::Null),
                    Err(e) => ExtensionRpcResponse::err(e),
                }
            }

            "sidePanel.close" => {
                self.close_all_side_panels(Some(&req.ext_key));
                ExtensionRpcResponse::ok(Value::Null)
            }

            // ==================== chrome.runtime.* ====================
            "runtime.openOptionsPage" => {
                let opt_url = self
                    .ext_manager
                    .read()
                    .ok()
                    .and_then(|m| m.find(&req.ext_key).and_then(|e| e.options_url()));
                let Some(url) = opt_url else {
                    return ExtensionRpcResponse::err("Aucune page d'options déclarée");
                };
                let target_wid = self
                    .target_window_id()
                    .filter(|wid| !self.session.is_window_private(*wid))
                    .or_else(|| {
                        self.session
                            .windows
                            .iter()
                            .find(|w| !w.is_private && self.windows.contains_key(&w.id))
                            .map(|w| w.id)
                    });
                if let Some(wid) = target_wid {
                    self.close_extension_popup(wid);
                    if let Some(ws_id) = self.session.window(wid).map(|w| w.active_workspace_id) {
                        let (tab_id, m) = self.session.open_tab(wid, ws_id, url, false);
                        self.apply_mutation(wid, m);
                        if let Some((w, ws, t)) = self.session.find_tab(tab_id) {
                            let tj = self.tab_to_chrome_json(w, ws, t);
                            self.bridge
                                .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                        }
                    }
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            // ==================== chrome.contextMenus.* ====================
            "contextMenus.create" => {
                if let Some(raw) = req.args.first() {
                    if let Some(item) = ExtContextMenuItem::from_create_props(raw) {
                        let is_action_ctx = item.contexts.iter().any(|c| {
                            matches!(c.as_str(), "action" | "browser_action" | "page_action" | "all")
                        });
                        let list = self.context_menus.entry(req.ext_key).or_default();
                        list.retain(|existing| existing.id != item.id);
                        list.push(item);
                        self.sync_context_menu_shared();
                        if is_action_ctx {
                            self.push_ui_state_all();
                        }
                    }
                }
                ExtensionRpcResponse::ok(Value::Null)
            }
            "contextMenus.update" => {
                if let (Some(target_val), Some(props)) = (req.args.first(), req.args.get(1)) {
                    let target_id = target_val
                        .as_str()
                        .map(|s| s.to_string())
                        .or_else(|| target_val.as_i64().map(|n| n.to_string()))
                        .or_else(|| target_val.as_u64().map(|n| n.to_string()));
                    if let Some(tid) = target_id {
                        if let Some(list) = self.context_menus.get_mut(&req.ext_key) {
                            if let Some(existing) = list.iter_mut().find(|it| it.id == tid) {
                                existing.apply_update_props(props);
                                self.sync_context_menu_shared();
                                self.push_ui_state_all();
                            }
                        }
                    }
                }
                ExtensionRpcResponse::ok(Value::Null)
            }
            "contextMenus.remove" => {
                if let Some(target_val) = req.args.first() {
                    let target_id = target_val
                        .as_str()
                        .map(|s| s.to_string())
                        .or_else(|| target_val.as_i64().map(|n| n.to_string()))
                        .or_else(|| target_val.as_u64().map(|n| n.to_string()));
                    if let Some(tid) = target_id {
                        if let Some(list) = self.context_menus.get_mut(&req.ext_key) {
                            ExtContextMenuItem::remove_with_descendants(list, &tid);
                            self.sync_context_menu_shared();
                            self.push_ui_state_all();
                        }
                    }
                }
                ExtensionRpcResponse::ok(Value::Null)
            }
            "contextMenus.removeAll" => {
                self.context_menus.remove(&req.ext_key);
                self.sync_context_menu_shared();
                self.push_ui_state_all();
                ExtensionRpcResponse::ok(Value::Null)
            }

            // ==================== chrome.sessions.* ====================
            "sessions.getRecentlyClosed" => {
                let max_results = req
                    .args
                    .first()
                    .and_then(|v| v.get("maxResults"))
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize)
                    .unwrap_or(25);
                let items: Vec<Value> = self
                    .recently_closed
                    .iter()
                    .take(max_results)
                    .enumerate()
                    .map(|(idx, r)| {
                        json!({
                            "lastModified": r.closed_at,
                            "tab": {
                                "sessionId": idx.to_string(),
                                "url": r.url,
                                "title": r.title,
                                "windowId": self.target_window_id().unwrap_or(1),
                            }
                        })
                    })
                    .collect();
                ExtensionRpcResponse::ok(Value::Array(items))
            }

            "sessions.restore" => {
                let idx = req
                    .args
                    .first()
                    .and_then(|v| v.as_str())
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(0);
                let rec = if idx < self.recently_closed.len() {
                    self.recently_closed.remove(idx)
                } else {
                    self.recently_closed.pop_front()
                };
                let Some(rec) = rec else {
                    return ExtensionRpcResponse::err("Aucune session récente à restaurer");
                };
                let Some(wid) = self.target_window_id() else {
                    return ExtensionRpcResponse::err("Aucune fenêtre");
                };
                let Some(ws_id) = self.session.window(wid).map(|w| w.active_workspace_id) else {
                    return ExtensionRpcResponse::err("Aucun espace actif");
                };
                let (tab_id, m) = self.session.open_tab(wid, ws_id, rec.url, false);
                self.apply_mutation(wid, m);
                let tj = self
                    .session
                    .find_tab(tab_id)
                    .map(|(w, ws, t)| self.tab_to_chrome_json(w, ws, t))
                    .unwrap_or(Value::Null);
                self.bridge
                    .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                ExtensionRpcResponse::ok(json!({ "lastModified": rec.closed_at, "tab": tj }))
            }

            // ==================== chrome.bookmarks.* ====================
            "bookmarks.getTree" => ExtensionRpcResponse::ok(self.bookmarks_tree_json()),

            "bookmarks.getChildren" => {
                let id = req.args.first().and_then(|v| v.as_str()).unwrap_or("0");
                let tree = self.bookmarks_tree_json();
                let children = find_bookmark_node(&tree, id)
                    .and_then(|n| n.get("children"))
                    .cloned()
                    .unwrap_or_else(|| Value::Array(Vec::new()));
                ExtensionRpcResponse::ok(children)
            }

            "bookmarks.get" => {
                let ids: Vec<String> = req
                    .args
                    .first()
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let tree = self.bookmarks_tree_json();
                let found: Vec<Value> = ids
                    .iter()
                    .filter_map(|id| find_bookmark_node(&tree, id).cloned())
                    .collect();
                ExtensionRpcResponse::ok(Value::Array(found))
            }

            "bookmarks.search" => {
                let q_val = req.args.first().cloned().unwrap_or(Value::Null);
                let (q_text, q_url, q_title) = match &q_val {
                    Value::String(s) => (Some(s.to_ascii_lowercase()), None, None),
                    Value::Object(map) => (
                        map.get("query")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_ascii_lowercase()),
                        map.get("url").and_then(|v| v.as_str()),
                        map.get("title").and_then(|v| v.as_str()),
                    ),
                    _ => (None, None, None),
                };
                let matches: Vec<Value> = self
                    .places
                    .bookmarks
                    .iter()
                    .enumerate()
                    .filter(|(_, bm)| {
                        if let Some(u) = q_url {
                            if bm.url != u {
                                return false;
                            }
                        }
                        if let Some(t) = q_title {
                            if bm.title != t {
                                return false;
                            }
                        }
                        if let Some(ref qt) = q_text {
                            if !qt.is_empty()
                                && !bm.title.to_ascii_lowercase().contains(qt)
                                && !bm.url.to_ascii_lowercase().contains(qt)
                            {
                                return false;
                            }
                        }
                        true
                    })
                    .map(|(i, bm)| Self::bookmark_to_chrome_json(bm, "1", i))
                    .collect();
                ExtensionRpcResponse::ok(Value::Array(matches))
            }

            "bookmarks.create" => {
                let props = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let title = props
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let url = props
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if let Some(bm) = self.places.add_or_update_bookmark(url, title, None) {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                    let node = Self::bookmark_to_chrome_json(&bm, "1", 0);
                    self.bridge.broadcast_event(
                        "bookmarks.onCreated",
                        json!({ "id": format!("bm_{}", bm.id), "bookmark": node }),
                        None,
                    );
                    ExtensionRpcResponse::ok(node)
                } else {
                    ExtensionRpcResponse::err("Impossible de créer le favori")
                }
            }

            "bookmarks.update" => {
                let raw_id = req.args.first().and_then(|v| v.as_str()).unwrap_or("");
                let bm_id = raw_id
                    .strip_prefix("bm_")
                    .unwrap_or(raw_id)
                    .parse::<u64>()
                    .ok();
                let changes = req.args.get(1).cloned().unwrap_or_else(|| json!({}));
                let Some(id) = bm_id else {
                    return ExtensionRpcResponse::err("Identifiant de favori invalide");
                };
                let existing = self.places.bookmarks.iter().find(|b| b.id == id).cloned();
                let Some(ex) = existing else {
                    return ExtensionRpcResponse::err("Favori introuvable");
                };
                let next_title = changes
                    .get("title")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or(ex.title);
                let next_url = changes
                    .get("url")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or(ex.url);
                if self
                    .places
                    .update_bookmark(id, next_title.clone(), next_url.clone(), ex.folder)
                {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                    let updated = self
                        .places
                        .bookmarks
                        .iter()
                        .find(|b| b.id == id)
                        .map(|b| Self::bookmark_to_chrome_json(b, "1", 0))
                        .unwrap_or(Value::Null);
                    self.bridge.broadcast_event(
                        "bookmarks.onChanged",
                        json!({
                            "id": format!("bm_{id}"),
                            "changeInfo": { "title": next_title, "url": next_url }
                        }),
                        None,
                    );
                    ExtensionRpcResponse::ok(updated)
                } else {
                    ExtensionRpcResponse::err("Échec de la mise à jour du favori")
                }
            }

            "bookmarks.remove" => {
                let raw_id = req.args.first().and_then(|v| v.as_str()).unwrap_or("");
                let bm_id = raw_id
                    .strip_prefix("bm_")
                    .unwrap_or(raw_id)
                    .parse::<u64>()
                    .ok();
                if let Some(id) = bm_id {
                    if self.places.remove_bookmark(id) {
                        self.save_bookmarks();
                        self.push_ui_state_all();
                        self.bridge.broadcast_event(
                            "bookmarks.onRemoved",
                            json!({ "id": format!("bm_{id}"), "removeInfo": { "parentId": "1", "index": 0 } }),
                            None,
                        );
                    }
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            // ==================== chrome.history.* ====================
            "history.search" => {
                let q = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let text = q.get("text").and_then(|v| v.as_str()).unwrap_or("");
                let max_results = q
                    .get("maxResults")
                    .and_then(|v| v.as_u64())
                    .map(|n| (n as usize).clamp(1, 2000))
                    .unwrap_or(100);
                let start_time = q.get("startTime").and_then(|v| v.as_f64()).map(|n| n as u64);
                let end_time = q.get("endTime").and_then(|v| v.as_f64()).map(|n| n as u64);

                let items: Vec<Value> = self
                    .places
                    .search_history(text, max_results)
                    .into_iter()
                    .filter(|h| {
                        start_time.map(|s| h.last_visited_ms >= s).unwrap_or(true)
                            && end_time.map(|e| h.last_visited_ms <= e).unwrap_or(true)
                    })
                    .map(|h| {
                        json!({
                            "id": h.id.to_string(),
                            "url": h.url,
                            "title": h.title,
                            "lastVisitTime": h.last_visited_ms,
                            "visitCount": h.visit_count,
                            "typedCount": 0,
                        })
                    })
                    .collect();
                ExtensionRpcResponse::ok(Value::Array(items))
            }

            "history.getVisits" => {
                let target_url = req
                    .args
                    .first()
                    .and_then(|v| v.get("url"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let visits: Vec<Value> = self
                    .places
                    .history
                    .iter()
                    .filter(|h| h.url == target_url)
                    .map(|h| {
                        json!({
                            "id": h.id.to_string(),
                            "visitId": h.id.to_string(),
                            "visitTime": h.last_visited_ms,
                            "referringVisitId": "0",
                            "transition": "link",
                        })
                    })
                    .collect();
                ExtensionRpcResponse::ok(Value::Array(visits))
            }

            "history.addUrl" => {
                let url = req
                    .args
                    .first()
                    .and_then(|v| v.get("url"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if self.places.record_visit(url, "") {
                    self.save_history();
                    self.push_ui_state_all();
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "history.deleteUrl" => {
                let url = req
                    .args
                    .first()
                    .and_then(|v| v.get("url"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let matching_ids: Vec<u64> = self
                    .places
                    .history
                    .iter()
                    .filter(|h| h.url == url)
                    .map(|h| h.id)
                    .collect();
                let mut removed_any = false;
                for id in matching_ids {
                    removed_any |= self.places.delete_history_entry(id);
                }
                if removed_any {
                    self.save_history();
                    self.push_ui_state_all();
                    self.bridge.broadcast_event(
                        "history.onVisitRemoved",
                        json!({ "removed": { "allHistory": false, "urls": [url] } }),
                        None,
                    );
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "history.deleteAll" => {
                self.places.clear_history(ClearHistoryRange::All);
                self.save_history();
                self.push_ui_state_all();
                self.bridge.broadcast_event(
                    "history.onVisitRemoved",
                    json!({ "removed": { "allHistory": true, "urls": [] } }),
                    None,
                );
                ExtensionRpcResponse::ok(Value::Null)
            }

            // ==================== chrome.downloads.* ====================
            "downloads.search" => {
                let q = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let filter_id = q.get("id").and_then(|v| v.as_u64());
                let filter_state = q.get("state").and_then(|v| v.as_str());
                let limit = q
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize)
                    .unwrap_or(100);
                let items: Vec<Value> = self
                    .downloads
                    .items
                    .iter()
                    .filter(|d| !d.is_private)
                    .filter(|d| filter_id.map(|id| d.id == id).unwrap_or(true))
                    .map(Self::download_to_chrome_json)
                    .filter(|v| {
                        filter_state
                            .map(|st| v.get("state").and_then(|s| s.as_str()) == Some(st))
                            .unwrap_or(true)
                    })
                    .take(limit)
                    .collect();
                ExtensionRpcResponse::ok(Value::Array(items))
            }

            "downloads.pause" => {
                if let Some(id) = req.args.first().and_then(|v| v.as_u64()) {
                    let _ = pause_native_download(id);
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "downloads.resume" => {
                if let Some(id) = req.args.first().and_then(|v| v.as_u64()) {
                    let _ = resume_native_download(id);
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "downloads.cancel" => {
                if let Some(id) = req.args.first().and_then(|v| v.as_u64()) {
                    let _ = cancel_native_download(id);
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "downloads.open" => {
                if let Some(id) = req.args.first().and_then(|v| v.as_u64()) {
                    if let Some(item) = self.downloads.find(id) {
                        let _ = open_file_in_os(&item.file_path);
                    }
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "downloads.show" => {
                if let Some(id) = req.args.first().and_then(|v| v.as_u64()) {
                    if let Some(item) = self.downloads.find(id) {
                        let _ = reveal_in_folder(&item.file_path);
                    }
                }
                ExtensionRpcResponse::ok(Value::Null)
            }

            "downloads.showDefaultFolder" => {
                let dir = effective_downloads_dir(&self.session.settings.download_dir);
                let _ = open_folder_in_os(&dir);
                ExtensionRpcResponse::ok(Value::Null)
            }

            "downloads.erase" => {
                let q = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let filter_id = q.get("id").and_then(|v| v.as_u64());
                let mut erased = Vec::new();
                if let Some(id) = filter_id {
                    forget_native_download(id);
                    if self.downloads.remove_item(id) {
                        erased.push(json!(id));
                    }
                } else {
                    let ids: Vec<u64> = self
                        .downloads
                        .items
                        .iter()
                        .filter(|d| !d.is_private && !d.status.is_active())
                        .map(|d| d.id)
                        .collect();
                    for id in ids {
                        forget_native_download(id);
                        if self.downloads.remove_item(id) {
                            erased.push(json!(id));
                        }
                    }
                }
                if !erased.is_empty() {
                    self.save_downloads();
                    self.push_ui_state_all();
                }
                ExtensionRpcResponse::ok(Value::Array(erased))
            }

            other => ExtensionRpcResponse::err(format!("Méthode non prise en charge : {other}")),
        }
    }
}
