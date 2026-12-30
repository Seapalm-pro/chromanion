//! Screenshot capture tool overlay, backdrop/full-page capture, cropping, PDF export, and save flow.

use super::*;

impl BrowserRuntime {
    pub(in crate::runtime) fn active_screenshot_rect(&self, win_id: u64) -> Option<(Rect, (f64, f64, f64, f64), (f64, f64))> {
        let inst = self.windows.get(&win_id)?;
        let scale = inst.window.scale_factor();
        let win_logical = inst.logical_window_size();
        let rect = if let Some((pane_idx, sv)) = self.active_split_for_find(win_id) {
            let rects = inst.split_pane_rects(&self.session.settings, &sv);
            rects
                .get(pane_idx)
                .copied()
                .unwrap_or_else(|| inst.content_rect(&self.session.settings))
        } else {
            inst.content_rect(&self.session.settings)
        };
        let pos = rect.position.to_logical::<f64>(scale);
        let size = rect.size.to_logical::<f64>(scale);
        Some((rect, (pos.x, pos.y, size.width, size.height), win_logical))
    }

    pub(in crate::runtime) fn reposition_screenshot_overlay(&self, win_id: u64) {
        let target_rect = self.active_screenshot_rect(win_id).map(|(r, _, _)| r);
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let Some(sc_wv) = &inst.screenshot_webview else {
            return;
        };
        if !inst.screenshot_open || inst.overlay_open {
            let _ = sc_wv.set_visible(false);
            return;
        }
        if let Some(rect) = target_rect {
            let _ = sc_wv.set_bounds(rect);
        }
        #[cfg(target_os = "windows")]
        bring_webview_to_top(sc_wv);
        let _ = sc_wv.set_visible(true);
    }

    pub(in crate::runtime) fn push_screenshot_overlay_state(&self, win_id: u64, reset_selection: bool) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let Some(sc_wv) = &inst.screenshot_webview else {
            return;
        };
        let effective_theme = if inst.is_private {
            "dark"
        } else {
            match self.effective_tao_theme(false) {
                TaoTheme::Dark => "dark",
                _ => "light",
            }
        };
        let accent = self.accent_css_for_window(win_id);
        let payload = json!({
            "effective_theme": effective_theme,
            "is_private": inst.is_private,
            "accent": accent,
            "mode": inst.screenshot_mode.as_str(),
            "backdrop_seq": inst.screenshot_backdrop_seq,
            "backdrop_width": inst.screenshot_backdrop_dims.0,
            "backdrop_height": inst.screenshot_backdrop_dims.1,
            "fullpage_seq": inst.screenshot_fullpage_seq,
            "fullpage_loading": inst.screenshot_fullpage_loading,
            "fullpage_width": inst.screenshot_fullpage_dims.0,
            "fullpage_height": inst.screenshot_fullpage_dims.1,
            "fullpage_error": inst.screenshot_fullpage_error.as_deref().unwrap_or(""),
            "busy": inst.screenshot_busy,
            "is_internal": inst.screenshot_is_internal,
            "reset_selection": reset_selection,
        });
        if let Ok(serialized) = serde_json::to_string(&payload) {
            let script = format!(
                "window.__chromanionScreenshotRender && window.__chromanionScreenshotRender({serialized});"
            );
            let _ = sc_wv.evaluate_script(&script);
        }
    }

    pub(in crate::runtime) fn set_screenshot_status(
        &mut self,
        win_id: u64,
        message: String,
        file_path: Option<String>,
        download_id: Option<u64>,
        is_error: bool,
    ) {
        if let Some(inst) = self.windows.get_mut(&win_id) {
            inst.screenshot_status_seq = inst.screenshot_status_seq.wrapping_add(1);
            inst.screenshot_status = Some(UiScreenshotStatus {
                seq: inst.screenshot_status_seq,
                message,
                file_path,
                download_id,
                is_error,
            });
        }
        self.push_ui_state(win_id);
    }

    pub(in crate::runtime) fn open_screenshot_tool(&mut self, win_id: u64, initial_mode: ScreenshotMode) {
        let Some((tab_id, is_internal)) = self
            .session
            .window(win_id)
            .and_then(|w| w.active_tab())
            .map(|t| (t.id, t.is_internal()))
        else {
            return;
        };

        self.hide_tab_hover_preview(win_id);
        self.close_app_menu(win_id, false);
        self.close_site_info(win_id, false);
        self.close_find_bar(win_id, false);
        self.close_extension_popup(win_id);

        let Some((_, (vx, vy, vw, vh), (win_w, win_h))) = self.active_screenshot_rect(win_id)
        else {
            return;
        };

        let (seq, dpi_scale, has_ext_wv) = {
            let Some(inst) = self.windows.get_mut(&win_id) else {
                return;
            };
            inst.screenshot_req_seq = inst.screenshot_req_seq.wrapping_add(1);
            inst.screenshot_mode = initial_mode;
            inst.screenshot_tab_id = Some(tab_id);
            inst.screenshot_is_internal = is_internal;
            inst.screenshot_busy = false;
            inst.screenshot_fullpage_seq = 0;
            inst.screenshot_fullpage_loading = false;
            inst.screenshot_fullpage_dims = (0, 0);
            inst.screenshot_fullpage_error = None;
            if let Ok(mut g) = inst.screenshot_fullpage_bytes.write() {
                g.clear();
            }
            (
                inst.screenshot_req_seq,
                inst.window.scale_factor(),
                !is_internal && inst.tab_webviews.contains_key(&tab_id),
            )
        };

        let proxy = self.proxy.clone();
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };

        if has_ext_wv {
            if let Some(tab_wv) = inst.tab_webviews.get(&tab_id) {
                capture_visible_png(tab_wv, move |result| {
                    let _ = proxy.send_event(UserEvent::ScreenshotBackdropCaptured {
                        win_id,
                        seq,
                        tab_id,
                        is_internal: false,
                        initial_mode,
                        crop_logical: None,
                        dpi_scale,
                        result,
                    });
                });
                return;
            }
        }

        // Internal chromanion:// page (or unloaded tab): capture shell_webview cropped to content viewport
        capture_visible_png(&inst.shell_webview, move |result| {
            let _ = proxy.send_event(UserEvent::ScreenshotBackdropCaptured {
                win_id,
                seq,
                tab_id,
                is_internal: true,
                initial_mode,
                crop_logical: Some((vx, vy, vw, vh, win_w, win_h)),
                dpi_scale,
                result,
            });
        });
    }

    pub(in crate::runtime) fn finish_screenshot_backdrop_captured(
        &mut self,
        win_id: u64,
        seq: u64,
        tab_id: u64,
        is_internal: bool,
        initial_mode: ScreenshotMode,
        crop_logical: Option<(f64, f64, f64, f64, f64, f64)>,
        dpi_scale: f64,
        result: Result<Vec<u8>, String>,
    ) {
        let current_seq = self
            .windows
            .get(&win_id)
            .map(|w| w.screenshot_req_seq)
            .unwrap_or(0);
        if seq != current_seq {
            return;
        }

        let png_bytes = match result.and_then(|b| apply_logical_viewport_crop(b, crop_logical)) {
            Ok(bytes) => bytes,
            Err(err) => {
                self.set_screenshot_status(
                    win_id,
                    format!("Impossible de démarrer la capture : {err}"),
                    None,
                    None,
                    true,
                );
                return;
            }
        };

        let dims = png_dimensions(&png_bytes).unwrap_or((0, 0));
        let Some((rect, _, _)) = self.active_screenshot_rect(win_id) else {
            return;
        };

        let need_create = {
            let Some(inst) = self.windows.get_mut(&win_id) else {
                return;
            };
            if let Ok(mut guard) = inst.screenshot_backdrop_bytes.write() {
                *guard = png_bytes;
            }
            inst.screenshot_backdrop_seq = inst.screenshot_backdrop_seq.wrapping_add(1).max(1);
            inst.screenshot_backdrop_dims = dims;
            inst.screenshot_backdrop_dpi = dpi_scale;
            inst.screenshot_tab_id = Some(tab_id);
            inst.screenshot_is_internal = is_internal;
            inst.screenshot_mode = initial_mode;
            inst.screenshot_webview.is_none()
        };

        if need_create {
            let (is_private, is_dark, backdrop_arc, fullpage_arc) = match self.windows.get(&win_id) {
                Some(inst) => (
                    inst.is_private,
                    matches!(self.effective_tao_theme(inst.is_private), TaoTheme::Dark),
                    Arc::clone(&inst.screenshot_backdrop_bytes),
                    Arc::clone(&inst.screenshot_fullpage_bytes),
                ),
                None => return,
            };

            let sc_url = if cfg!(target_os = "windows") {
                "http://chromanion-ui.localhost/screenshot-overlay.html"
            } else {
                "chromanion-ui://localhost/screenshot-overlay.html"
            };
            let bg_rgba = if is_dark {
                (17, 19, 24, 255)
            } else {
                (235, 238, 244, 255)
            };

            let proxy = self.proxy.clone();
            #[cfg(target_os = "windows")]
            let shared_env = self.shared_webview2_env.clone();
            let builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
                .with_incognito(is_private)
                .with_background_color(bg_rgba)
                .with_focused(!self.headless)
                .with_custom_protocol("chromanion-ui".into(), move |_id, req| {
                    let path = req.uri().path();
                    if path == "/screenshot-backdrop" {
                        let bytes = backdrop_arc
                            .read()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        Response::builder()
                            .header(CONTENT_TYPE, "image/png")
                            .header("Cache-Control", "no-store")
                            .body(Cow::Owned(bytes))
                            .unwrap()
                    } else if path == "/screenshot-fullpage" {
                        let bytes = fullpage_arc
                            .read()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        Response::builder()
                            .header(CONTENT_TYPE, "image/png")
                            .header("Cache-Control", "no-store")
                            .body(Cow::Owned(bytes))
                            .unwrap()
                    } else {
                        Response::builder()
                            .header(CONTENT_TYPE, "text/html; charset=utf-8")
                            .body(Cow::Borrowed(SCREENSHOT_OVERLAY_HTML.as_bytes()))
                            .unwrap()
                    }
                })
                .with_url(sc_url)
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
                Ok(sc_wv) => {
                    apply_reputation_checking_setting(&sc_wv, self.session.settings.smartscreen_enabled);
                    let accel_proxy = self.proxy.clone();
                    let _ = attach_webview2_accelerator_handler(
                        &sc_wv,
                        Arc::clone(&self.browser_shortcuts),
                        Arc::clone(&self.ext_shortcuts),
                        Arc::clone(&self.shortcut_capture_active),
                        move |event| {
                            let _ = accel_proxy
                                .send_event(UserEvent::WindowAccelerator { win_id, event });
                        },
                    );
                    #[cfg(target_os = "windows")]
                    bring_webview_to_top(&sc_wv);
                    let _ = sc_wv.set_visible(true);
                    if !self.headless {
                        let _ = sc_wv.focus();
                    }
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        inst.screenshot_webview = Some(sc_wv);
                        inst.screenshot_open = true;
                        inst.screenshot_closed_at = None;
                    }
                }
                Err(err) => {
                    self.set_screenshot_status(
                        win_id,
                        format!("Échec création de l'interface de capture : {err}"),
                        None,
                        None,
                        true,
                    );
                    return;
                }
            }
        } else if let Some(inst) = self.windows.get_mut(&win_id) {
            inst.screenshot_open = true;
            inst.screenshot_closed_at = None;
            if let Some(sc_wv) = &inst.screenshot_webview {
                #[cfg(target_os = "windows")]
                let _ = sc_wv.set_memory_usage_level(MemoryUsageLevel::Normal);
                let _ = sc_wv.set_bounds(rect);
                #[cfg(target_os = "windows")]
                bring_webview_to_top(sc_wv);
                let _ = sc_wv.set_visible(!inst.overlay_open);
                if !self.headless && !inst.overlay_open {
                    let _ = sc_wv.focus();
                }
            }
        }

        self.push_screenshot_overlay_state(win_id, true);
        if initial_mode == ScreenshotMode::FullPage {
            self.request_full_page_screenshot_preview(win_id);
        }
        self.push_ui_state(win_id);
    }

    pub(in crate::runtime) fn request_full_page_screenshot_preview(&mut self, win_id: u64) {
        let Some((_, (vx, vy, vw, vh), (win_w, win_h))) = self.active_screenshot_rect(win_id)
        else {
            return;
        };
        let (tab_id, is_internal, seq) = {
            let Some(inst) = self.windows.get_mut(&win_id) else {
                return;
            };
            if !inst.screenshot_open {
                return;
            }
            let Some(tid) = inst.screenshot_tab_id else {
                return;
            };
            inst.screenshot_req_seq = inst.screenshot_req_seq.wrapping_add(1);
            inst.screenshot_mode = ScreenshotMode::FullPage;
            inst.screenshot_fullpage_loading = true;
            inst.screenshot_fullpage_error = None;
            (tid, inst.screenshot_is_internal, inst.screenshot_req_seq)
        };
        self.push_screenshot_overlay_state(win_id, false);

        let proxy = self.proxy.clone();
        if is_internal {
            let Some(inst) = self.windows.get(&win_id) else {
                return;
            };
            capture_full_page_png_with_crop(
                &inst.shell_webview,
                Some((vx, vy, vw, vh, win_w, win_h)),
                move |result| {
                    let _ = proxy.send_event(UserEvent::ScreenshotFullPageCaptured {
                        win_id,
                        seq,
                        tab_id,
                        result,
                    });
                },
            );
            return;
        }

        if let Some(tab_wv) = self
            .windows
            .get(&win_id)
            .and_then(|inst| inst.tab_webviews.get(&tab_id))
        {
            capture_full_page_png(tab_wv, move |result| {
                let _ = proxy.send_event(UserEvent::ScreenshotFullPageCaptured {
                    win_id,
                    seq,
                    tab_id,
                    result,
                });
            });
        } else {
            self.finish_screenshot_full_page_captured(
                win_id,
                seq,
                tab_id,
                Err("Onglet non chargé".to_string()),
            );
        }
    }

    pub(in crate::runtime) fn finish_screenshot_full_page_captured(
        &mut self,
        win_id: u64,
        seq: u64,
        tab_id: u64,
        result: Result<Vec<u8>, String>,
    ) {
        let should_push = if let Some(inst) = self.windows.get_mut(&win_id) {
            if !inst.screenshot_open
                || inst.screenshot_req_seq != seq
                || inst.screenshot_tab_id != Some(tab_id)
            {
                false
            } else {
                inst.screenshot_fullpage_loading = false;
                match result {
                    Ok(bytes) => {
                        let dims = png_dimensions(&bytes).unwrap_or((0, 0));
                        if let Ok(mut guard) = inst.screenshot_fullpage_bytes.write() {
                            *guard = bytes;
                        }
                        inst.screenshot_fullpage_seq =
                            inst.screenshot_fullpage_seq.wrapping_add(1).max(1);
                        inst.screenshot_fullpage_dims = dims;
                        inst.screenshot_fullpage_error = None;
                    }
                    Err(err) => {
                        inst.screenshot_fullpage_error = Some(err);
                    }
                }
                true
            }
        } else {
            false
        };
        if should_push {
            self.reposition_screenshot_overlay(win_id);
            if !self.headless {
                if let Some(sc_wv) = self
                    .windows
                    .get(&win_id)
                    .and_then(|w| w.screenshot_webview.as_ref())
                {
                    let _ = sc_wv.focus();
                }
            }
            self.push_screenshot_overlay_state(win_id, false);
        }
    }

    pub(in crate::runtime) fn execute_screenshot(
        &mut self,
        win_id: u64,
        mode: ScreenshotMode,
        format: ScreenshotFormat,
        action: ScreenshotAction,
        region: Option<ScreenshotRegion>,
    ) {
        let Some((tab_id, page_url, page_title, is_internal)) = self
            .session
            .window(win_id)
            .and_then(|w| w.active_tab())
            .map(|t| (t.id, t.url.clone(), t.display_title(), t.is_internal()))
        else {
            return;
        };

        let effective_format = if action == ScreenshotAction::CopyClipboard {
            ScreenshotFormat::Png
        } else {
            format
        };

        // Check if we can serve directly from cached overlay buffers (Region, Visible, or already-captured FullPage PNG)
        let cached_attempt: Option<(Vec<u8>, f64)> = {
            let Some(inst) = self.windows.get_mut(&win_id) else {
                return;
            };
            inst.screenshot_busy = true;
            let dpi = inst.screenshot_backdrop_dpi.max(1.0);
            let same_tab = inst.screenshot_open && inst.screenshot_tab_id == Some(tab_id);
            if same_tab {
                match (mode, effective_format) {
                    (ScreenshotMode::Region, _) | (ScreenshotMode::Visible, _) => {
                        let bytes = inst
                            .screenshot_backdrop_bytes
                            .read()
                            .ok()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        if !bytes.is_empty() {
                            Some((bytes, dpi))
                        } else {
                            None
                        }
                    }
                    (ScreenshotMode::FullPage, ScreenshotFormat::Png) => {
                        let bytes = inst
                            .screenshot_fullpage_bytes
                            .read()
                            .ok()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        if !bytes.is_empty() {
                            Some((bytes, dpi))
                        } else {
                            None
                        }
                    }
                    (ScreenshotMode::FullPage, ScreenshotFormat::Pdf) if is_internal => {
                        let fp = inst
                            .screenshot_fullpage_bytes
                            .read()
                            .ok()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        if !fp.is_empty() {
                            Some((fp, dpi))
                        } else {
                            None
                        }
                    }
                    (ScreenshotMode::FullPage, ScreenshotFormat::Pdf) => None,
                }
            } else {
                None
            }
        };

        if let Some((png_bytes, dpi)) = cached_attempt {
            self.finish_screenshot_direct_captured(
                win_id,
                0,
                tab_id,
                mode,
                effective_format,
                action,
                region,
                None,
                dpi,
                page_url,
                page_title,
                false,
                Ok(png_bytes),
            );
            return;
        }

        // Otherwise capture live asynchronously (e.g. FullPage native CDP PDF, or direct Command Palette / API call)
        let Some((_, (vx, vy, vw, vh), (win_w, win_h))) = self.active_screenshot_rect(win_id)
        else {
            return;
        };
        let (seq, dpi_scale, has_ext_wv) = {
            let Some(inst) = self.windows.get_mut(&win_id) else {
                return;
            };
            inst.screenshot_req_seq = inst.screenshot_req_seq.wrapping_add(1);
            (
                inst.screenshot_req_seq,
                inst.window.scale_factor(),
                !is_internal && inst.tab_webviews.contains_key(&tab_id),
            )
        };
        let proxy = self.proxy.clone();
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };

        if has_ext_wv {
            if let Some(tab_wv) = inst.tab_webviews.get(&tab_id) {
                match (mode, effective_format) {
                    (ScreenshotMode::FullPage, ScreenshotFormat::Pdf) => {
                        capture_page_pdf(tab_wv, move |result| {
                            let _ = proxy.send_event(UserEvent::ScreenshotDirectCaptured {
                                win_id,
                                seq,
                                tab_id,
                                mode,
                                format: effective_format,
                                action,
                                region,
                                crop_logical: None,
                                dpi_scale,
                                page_url,
                                page_title,
                                is_raw_pdf: true,
                                result,
                            });
                        });
                    }
                    (ScreenshotMode::FullPage, ScreenshotFormat::Png) => {
                        capture_full_page_png(tab_wv, move |result| {
                            let _ = proxy.send_event(UserEvent::ScreenshotDirectCaptured {
                                win_id,
                                seq,
                                tab_id,
                                mode,
                                format: effective_format,
                                action,
                                region,
                                crop_logical: None,
                                dpi_scale,
                                page_url,
                                page_title,
                                is_raw_pdf: false,
                                result,
                            });
                        });
                    }
                    _ => {
                        capture_visible_png(tab_wv, move |result| {
                            let _ = proxy.send_event(UserEvent::ScreenshotDirectCaptured {
                                win_id,
                                seq,
                                tab_id,
                                mode,
                                format: effective_format,
                                action,
                                region,
                                crop_logical: None,
                                dpi_scale,
                                page_url,
                                page_title,
                                is_raw_pdf: false,
                                result,
                            });
                        });
                    }
                }
                return;
            }
        }

        // Internal chromanion:// page direct capture from shell_webview cropped to content_rect
        if mode == ScreenshotMode::FullPage {
            capture_full_page_png_with_crop(
                &inst.shell_webview,
                Some((vx, vy, vw, vh, win_w, win_h)),
                move |result| {
                    let _ = proxy.send_event(UserEvent::ScreenshotDirectCaptured {
                        win_id,
                        seq,
                        tab_id,
                        mode,
                        format: effective_format,
                        action,
                        region,
                        crop_logical: None,
                        dpi_scale,
                        page_url,
                        page_title,
                        is_raw_pdf: false,
                        result,
                    });
                },
            );
        } else {
            capture_visible_png(&inst.shell_webview, move |result| {
                let _ = proxy.send_event(UserEvent::ScreenshotDirectCaptured {
                    win_id,
                    seq,
                    tab_id,
                    mode,
                    format: effective_format,
                    action,
                    region,
                    crop_logical: Some((vx, vy, vw, vh, win_w, win_h)),
                    dpi_scale,
                    page_url,
                    page_title,
                    is_raw_pdf: false,
                    result,
                });
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::runtime) fn finish_screenshot_direct_captured(
        &mut self,
        win_id: u64,
        seq: u64,
        _tab_id: u64,
        mode: ScreenshotMode,
        format: ScreenshotFormat,
        action: ScreenshotAction,
        region: Option<ScreenshotRegion>,
        crop_logical: Option<(f64, f64, f64, f64, f64, f64)>,
        dpi_scale: f64,
        page_url: String,
        page_title: String,
        is_raw_pdf: bool,
        result: Result<Vec<u8>, String>,
    ) {
        if seq != 0 {
            let cur_seq = self
                .windows
                .get(&win_id)
                .map(|w| w.screenshot_req_seq)
                .unwrap_or(0);
            if seq != cur_seq {
                return;
            }
        }

        let processed = if is_raw_pdf {
            match result {
                Ok(pdf_bytes) => Ok(pdf_bytes),
                Err(pdf_err) => {
                    // Fallback: if CDP Page.printToPDF fails, encode cached full-page (or backdrop) PNG to PDF
                    let fallback_png = self.windows.get(&win_id).and_then(|inst| {
                        let fp = inst
                            .screenshot_fullpage_bytes
                            .read()
                            .ok()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        if !fp.is_empty() {
                            return Some(fp);
                        }
                        let bd = inst
                            .screenshot_backdrop_bytes
                            .read()
                            .ok()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        if !bd.is_empty() { Some(bd) } else { None }
                    });
                    if let Some(png) = fallback_png {
                        encode_png_to_pdf(&png, dpi_scale)
                    } else {
                        Err(pdf_err)
                    }
                }
            }
        } else {
            result
                .and_then(|b| apply_logical_viewport_crop(b, crop_logical))
                .and_then(|png| {
                    if mode == ScreenshotMode::Region {
                        if let Some(reg) = region {
                            crop_png_normalized(&png, reg).map(|(b, _, _)| b)
                        } else {
                            Ok(png)
                        }
                    } else {
                        Ok(png)
                    }
                })
                .and_then(|png| match format {
                    ScreenshotFormat::Png => Ok(png),
                    ScreenshotFormat::Pdf => encode_png_to_pdf(&png, dpi_scale),
                })
        };

        match processed {
            Ok(bytes) => {
                self.finalize_screenshot_bytes(
                    win_id,
                    mode,
                    format,
                    action,
                    bytes,
                    page_url,
                    page_title,
                );
            }
            Err(err) => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    inst.screenshot_busy = false;
                }
                self.reposition_screenshot_overlay(win_id);
                self.push_screenshot_overlay_state(win_id, false);
                self.set_screenshot_status(
                    win_id,
                    format!("Échec de la capture : {err}"),
                    None,
                    None,
                    true,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::runtime) fn finalize_screenshot_bytes(
        &mut self,
        win_id: u64,
        mode: ScreenshotMode,
        format: ScreenshotFormat,
        action: ScreenshotAction,
        bytes: Vec<u8>,
        page_url: String,
        page_title: String,
    ) {
        match action {
            ScreenshotAction::CopyClipboard => match copy_png_to_clipboard(&bytes) {
                Ok((w, h)) => {
                    self.close_screenshot_tool(win_id, true);
                    self.set_screenshot_status(
                        win_id,
                        format!("Capture copiée dans le presse-papiers ({w} × {h} px)"),
                        None,
                        None,
                        false,
                    );
                }
                Err(err) => {
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        inst.screenshot_busy = false;
                    }
                    self.push_screenshot_overlay_state(win_id, false);
                    self.set_screenshot_status(
                        win_id,
                        format!("Impossible de copier dans le presse-papiers : {err}"),
                        None,
                        None,
                        true,
                    );
                }
            },
            ScreenshotAction::Save => {
                let dl_dir = effective_downloads_dir(&self.session.settings.download_dir);
                let suggested = build_screenshot_filename(&page_url, &page_title, mode, format);
                let dest_path = resolve_unique_download_path(&dl_dir, &suggested);
                self.save_screenshot_to_path(win_id, format, &bytes, dest_path, &page_url);
            }
            ScreenshotAction::SaveAs => {
                let dl_dir = effective_downloads_dir(&self.session.settings.download_dir);
                let suggested = build_screenshot_filename(&page_url, &page_title, mode, format);
                if self.headless {
                    let dest_path = resolve_unique_download_path(&dl_dir, &suggested);
                    self.save_screenshot_to_path(win_id, format, &bytes, dest_path, &page_url);
                    return;
                }
                #[cfg(target_os = "windows")]
                let owner_hwnd = self
                    .windows
                    .get(&win_id)
                    .map(|w| w.window.hwnd())
                    .unwrap_or(0);
                #[cfg(not(target_os = "windows"))]
                let owner_hwnd = 0isize;
                let proxy = self.proxy.clone();
                std::thread::spawn(move || {
                    let target_path =
                        pick_save_screenshot_path(owner_hwnd, &dl_dir, &suggested, format);
                    let _ = proxy.send_event(UserEvent::ScreenshotSaveAsResolved {
                        win_id,
                        format,
                        bytes,
                        target_path,
                        page_url,
                    });
                });
            }
        }
    }

    pub(in crate::runtime) fn save_screenshot_to_path(
        &mut self,
        win_id: u64,
        format: ScreenshotFormat,
        bytes: &[u8],
        dest_path: PathBuf,
        page_url: &str,
    ) {
        if let Some(parent) = dest_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(err) = std::fs::write(&dest_path, bytes) {
            if let Some(inst) = self.windows.get_mut(&win_id) {
                inst.screenshot_busy = false;
            }
            self.push_screenshot_overlay_state(win_id, false);
            self.set_screenshot_status(
                win_id,
                format!("Impossible d'enregistrer la capture : {err}"),
                None,
                None,
                true,
            );
            return;
        }

        let is_private = self.session.is_window_private(win_id);
        let path_str = dest_path.to_string_lossy().to_string();
        let filename = dest_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("capture")
            .to_string();

        let dl_id = self.next_download_id.fetch_add(1, Ordering::Relaxed);
        let size = bytes.len() as u64;
        self.downloads.record_started(
            dl_id,
            page_url.to_string(),
            path_str.clone(),
            format.mime_type().to_string(),
            Some(size),
            is_private,
        );
        self.downloads.mark_finished(
            dl_id,
            DownloadStatus::Completed,
            Some(path_str.clone()),
            size,
            Some(size),
            None,
            false,
        );
        if !is_private {
            self.save_downloads();
        }

        self.close_screenshot_tool(win_id, true);
        self.set_screenshot_status(
            win_id,
            format!("Capture enregistrée : {filename}"),
            Some(path_str),
            Some(dl_id),
            false,
        );
    }

    pub(in crate::runtime) fn finish_screenshot_save_as_resolved(
        &mut self,
        win_id: u64,
        format: ScreenshotFormat,
        bytes: Vec<u8>,
        target_path: Option<PathBuf>,
        page_url: String,
    ) {
        if let Some(path) = target_path {
            self.save_screenshot_to_path(win_id, format, &bytes, path, &page_url);
        } else {
            if let Some(inst) = self.windows.get_mut(&win_id) {
                inst.screenshot_busy = false;
            }
            self.reposition_screenshot_overlay(win_id);
            self.push_screenshot_overlay_state(win_id, false);
        }
    }

    pub(in crate::runtime) fn close_screenshot_tool(&mut self, win_id: u64, restore_focus: bool) {
        let was_open = if let Some(inst) = self.windows.get_mut(&win_id) {
            if inst.screenshot_open {
                inst.screenshot_open = false;
                inst.screenshot_busy = false;
                inst.screenshot_fullpage_loading = false;
                inst.screenshot_tab_id = None;
                inst.screenshot_closed_at = Some(Instant::now());
                if let Ok(mut g) = inst.screenshot_backdrop_bytes.write() {
                    g.clear();
                    g.shrink_to_fit();
                }
                if let Ok(mut g) = inst.screenshot_fullpage_bytes.write() {
                    g.clear();
                    g.shrink_to_fit();
                }
                inst.screenshot_fullpage_seq = 0;
                if let Some(sc_wv) = &inst.screenshot_webview {
                    let _ = sc_wv.set_visible(false);
                    #[cfg(target_os = "windows")]
                    let _ = sc_wv.set_memory_usage_level(MemoryUsageLevel::Low);
                }
                true
            } else {
                false
            }
        } else {
            false
        };

        if was_open {
            if restore_focus && !self.headless {
                let active_ext_id = self
                    .session
                    .window(win_id)
                    .and_then(|w| w.active_tab())
                    .filter(|t| !t.is_internal())
                    .map(|t| t.id);
                if let Some(inst) = self.windows.get(&win_id) {
                    if let Some(aid) = active_ext_id {
                        if let Some(wv) = inst.tab_webviews.get(&aid) {
                            let _ = wv.focus();
                        }
                    } else {
                        let _ = inst.shell_webview.focus();
                    }
                }
            }
            self.push_ui_state(win_id);
        }
    }
}
