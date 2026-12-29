//! Cross-window tab drag-and-drop hit-testing, hover hints, and ghost window coordination.

use super::*;

impl BrowserRuntime {
    pub(in crate::runtime) fn reposition_window_to_drop(&mut self, win_id: u64, px: i32, py: i32) {
        if self.headless {
            return;
        }
        let layout = self.session.settings.layout;
        if let Some(inst) = self.windows.get_mut(&win_id) {
            if inst.window_maximized || inst.window.is_maximized() {
                inst.window.set_maximized(false);
                inst.window_maximized = false;
            }
            let scale = inst.window.scale_factor().max(1.0);
            let outer = inst.window.outer_size();
            let phys_w = (outer.width as i32).max((800.0 * scale) as i32);
            let phys_h = (outer.height as i32).max((520.0 * scale) as i32);
            let (off_x, off_y) = match layout {
                LayoutMode::Top => ((160.0 * scale).round() as i32, (24.0 * scale).round() as i32),
                LayoutMode::Left => ((110.0 * scale).round() as i32, (56.0 * scale).round() as i32),
                LayoutMode::Right => (phys_w - (110.0 * scale).round() as i32, (56.0 * scale).round() as i32),
            };
            let (cx, cy) = clamp_window_pos_to_monitor(px - off_x, py - off_y, phys_w, phys_h);
            inst.window
                .set_outer_position(PhysicalPosition::new(cx, cy));
        }
        self.focus_window(win_id);
        self.push_ui_state(win_id);
    }

    pub(in crate::runtime) fn resolve_drag_cursor_pos(
        &self,
        src_win_id: u64,
        screen_x: Option<f64>,
        screen_y: Option<f64>,
    ) -> Option<(i32, i32)> {
        if !self.headless {
            if let Some(pos) = current_cursor_screen_pos() {
                return Some(pos);
            }
        }
        let (sx, sy) = (screen_x?, screen_y?);
        if !sx.is_finite() || !sy.is_finite() {
            return None;
        }
        if self.headless {
            Some((sx.round() as i32, sy.round() as i32))
        } else {
            let scale = self
                .windows
                .get(&src_win_id)
                .map(|w| w.window.scale_factor().max(1.0))
                .unwrap_or(1.0);
            Some(((sx * scale).round() as i32, (sy * scale).round() as i32))
        }
    }

    pub(in crate::runtime) fn hit_test_chromanion_window_at(&self, px: i32, py: i32, src_win_id: u64) -> Option<u64> {
        if !self.headless {
            #[cfg(target_os = "windows")]
            {
                let hit_hwnd = hit_test_window_hwnd_at(px, py, self.tab_drag_ghost.hwnd())?;
                return self
                    .windows
                    .iter()
                    .find(|(_, inst)| inst.window.hwnd() == hit_hwnd)
                    .map(|(&wid, _)| wid);
            }
        }
        // Headless / non-Windows fallback: hit-test against window outer rectangles
        // (checking non-source windows first so overlapping headless windows still target cleanly).
        let mut src_hit = false;
        for (&wid, inst) in &self.windows {
            if inst.window_minimized {
                continue;
            }
            if let Ok(pos) = inst.window.outer_position() {
                let sz = inst.window.outer_size();
                let x0 = pos.x;
                let y0 = pos.y;
                let x1 = x0 + sz.width as i32;
                let y1 = y0 + sz.height as i32;
                if px >= x0 && px < x1 && py >= y0 && py < y1 {
                    if wid == src_win_id {
                        src_hit = true;
                    } else {
                        return Some(wid);
                    }
                }
            }
        }
        if src_hit {
            Some(src_win_id)
        } else {
            None
        }
    }

    pub(in crate::runtime) fn clear_external_drag_hover(&self, win_id: u64) {
        if let Some(inst) = self.windows.get(&win_id) {
            let _ = inst.shell_webview.evaluate_script(
                "window.__chromanionExternalDragLeave && window.__chromanionExternalDragLeave();",
            );
        }
    }

    pub(in crate::runtime) fn cancel_active_tab_drag(&mut self) {
        self.tab_drag_ghost.hide();
        if let Some(drag) = self.active_tab_drag.take() {
            if let Some(prev_win) = drag.hovered_win_id {
                self.clear_external_drag_hover(prev_win);
            }
        }
    }

    pub(in crate::runtime) fn handle_tab_drag_start(&mut self, win_id: u64, tab_id: u64) {
        self.cancel_active_tab_drag();
        let Some((tab_win_id, _, tab)) = self.session.find_tab(tab_id) else {
            return;
        };
        if tab_win_id != win_id {
            return;
        }
        let is_private = self.session.is_window_private(win_id);
        let pinned = tab.pinned;
        let title = tab.display_title();
        let sole_tab = self.session.is_sole_tab_in_window(tab_id);

        self.hide_tab_hover_preview(win_id);
        self.close_app_menu(win_id, false);
        self.close_site_info(win_id, false);
        self.close_extension_popup(win_id);

        self.active_tab_drag = Some(ActiveTabDrag {
            tab_id,
            src_win_id: win_id,
            is_private,
            pinned,
            title,
            sole_tab,
            hovered_win_id: None,
            target_hint: TabDragTargetHintState::default(),
        });
    }

    pub(in crate::runtime) fn handle_tab_drag_move(
        &mut self,
        win_id: u64,
        tab_id: u64,
        detached: bool,
        screen_x: Option<f64>,
        screen_y: Option<f64>,
    ) {
        let Some((src_win_id, is_private, pinned, title, sole_tab, prev_hovered)) = self
            .active_tab_drag
            .as_ref()
            .filter(|d| d.src_win_id == win_id && d.tab_id == tab_id)
            .map(|d| {
                (
                    d.src_win_id,
                    d.is_private,
                    d.pinned,
                    d.title.clone(),
                    d.sole_tab,
                    d.hovered_win_id,
                )
            })
        else {
            return;
        };

        let Some((px, py)) = self.resolve_drag_cursor_pos(src_win_id, screen_x, screen_y) else {
            return;
        };

        let hit_win = self.hit_test_chromanion_window_at(px, py, src_win_id);
        let other_win = hit_win.filter(|&w| w != src_win_id);
        let is_dark = matches!(self.effective_tao_theme(is_private), TaoTheme::Dark);
        let scale = self
            .windows
            .get(&src_win_id)
            .map(|w| w.window.scale_factor().max(1.0))
            .unwrap_or(1.0);

        if let Some(dst_wid) = other_win {
            let compatible = self.session.is_window_private(dst_wid) == is_private;
            if compatible {
                if prev_hovered != Some(dst_wid) {
                    if let Some(old_w) = prev_hovered {
                        self.clear_external_drag_hover(old_w);
                    }
                    if let Some(d) = self.active_tab_drag.as_mut() {
                        d.hovered_win_id = Some(dst_wid);
                        d.target_hint = TabDragTargetHintState::default();
                    }
                }
                if let Some(dst_inst) = self.windows.get(&dst_wid) {
                    let (lx, ly) = screen_point_to_client_logical(&dst_inst.window, px, py);
                    let payload = json!({
                        "tabId": tab_id,
                        "pinned": pinned,
                        "title": title,
                        "x": lx,
                        "y": ly,
                    });
                    let _ = dst_inst.shell_webview.evaluate_script(&format!(
                        "window.__chromanionExternalDragHover && window.__chromanionExternalDragHover({payload});"
                    ));
                }
                if !self.headless {
                    let dst_title = self
                        .session
                        .window(dst_wid)
                        .and_then(|w| w.active_tab())
                        .map(|t| t.display_title())
                        .unwrap_or_else(|| "Chromanion".to_string());
                    self.tab_drag_ghost.show_at(
                        px,
                        py,
                        scale,
                        GhostAppearance {
                            title,
                            action: GhostAction::DockIntoWindow(dst_title),
                            is_dark,
                            is_private,
                        },
                    );
                }
                return;
            }

            // Incompatible privacy mode window under cursor: never dock across boundary.
            if let Some(old_w) = prev_hovered {
                self.clear_external_drag_hover(old_w);
                if let Some(d) = self.active_tab_drag.as_mut() {
                    d.hovered_win_id = None;
                    d.target_hint = TabDragTargetHintState::default();
                }
            }
            if !self.headless {
                self.tab_drag_ghost.show_at(
                    px,
                    py,
                    scale,
                    GhostAppearance {
                        title,
                        action: GhostAction::IncompatibleDetach,
                        is_dark,
                        is_private,
                    },
                );
            }
            return;
        }

        // Not over another Chromanion window
        if let Some(old_w) = prev_hovered {
            self.clear_external_drag_hover(old_w);
            if let Some(d) = self.active_tab_drag.as_mut() {
                d.hovered_win_id = None;
                d.target_hint = TabDragTargetHintState::default();
            }
        }

        let outside_src = hit_win != Some(src_win_id);
        let src_maximized = self
            .windows
            .get(&src_win_id)
            .map(|w| w.window_maximized)
            .unwrap_or(false);
        let show_ghost = detached || outside_src;

        if !self.headless && show_ghost {
            let action = if sole_tab {
                if outside_src || src_maximized {
                    GhostAction::MoveWindow
                } else {
                    self.tab_drag_ghost.hide();
                    return;
                }
            } else {
                GhostAction::NewWindow
            };
            self.tab_drag_ghost.show_at(
                px,
                py,
                scale,
                GhostAppearance {
                    title,
                    action,
                    is_dark,
                    is_private,
                },
            );
        } else {
            self.tab_drag_ghost.hide();
        }
    }

    pub(in crate::runtime) fn handle_tab_drag_target_hint(
        &mut self,
        win_id: u64,
        workspace_id: Option<u64>,
        target_index: Option<usize>,
        target_group_id: Option<Option<u64>>,
    ) {
        if let Some(drag) = self.active_tab_drag.as_mut() {
            if drag.hovered_win_id == Some(win_id) {
                drag.target_hint = TabDragTargetHintState {
                    workspace_id,
                    target_index,
                    target_group_id,
                };
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::runtime) fn handle_tab_drag_end(
        &mut self,
        win_id: u64,
        tab_id: u64,
        handled_locally: bool,
        cancelled: bool,
        detached: bool,
        screen_x: Option<f64>,
        screen_y: Option<f64>,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) -> bool {
        self.tab_drag_ghost.hide();
        let drag = self.active_tab_drag.take();
        if let Some(ref d) = drag {
            if let Some(prev_win) = d.hovered_win_id {
                self.clear_external_drag_hover(prev_win);
            }
        }

        if cancelled || handled_locally {
            return false;
        }

        let Some(drag) = drag.filter(|d| d.src_win_id == win_id && d.tab_id == tab_id) else {
            return false;
        };

        let cursor_pos = self.resolve_drag_cursor_pos(win_id, screen_x, screen_y);
        let hit_win = cursor_pos.and_then(|(px, py)| self.hit_test_chromanion_window_at(px, py, win_id));

        // 1. Dropped over another compatible Chromanion window -> dock into target window!
        if let Some(dst_wid) = hit_win.filter(|&w| w != win_id) {
            if self.session.is_window_private(dst_wid) == drag.is_private {
                let hint = if drag.hovered_win_id == Some(dst_wid) {
                    drag.target_hint
                } else {
                    TabDragTargetHintState::default()
                };
                let _ = self.transfer_tab_to_window(
                    tab_id,
                    dst_wid,
                    hint.workspace_id,
                    hint.target_index,
                    hint.target_group_id,
                    true,
                    true,
                );
                return false;
            }
        }

        // 2. Dropped outside tab bar / outside window -> detach to new window (or move sole-tab window)
        let outside_src = hit_win != Some(win_id);
        if detached || outside_src {
            if drag.sole_tab {
                let src_maximized = self
                    .windows
                    .get(&win_id)
                    .map(|w| w.window_maximized)
                    .unwrap_or(false);
                if outside_src || src_maximized {
                    if let Some((px, py)) = cursor_pos {
                        self.reposition_window_to_drop(win_id, px, py);
                    }
                }
            } else {
                let _ = self.detach_tab_to_new_window(tab_id, cursor_pos, true, elwt);
            }
        }

        false
    }
}
