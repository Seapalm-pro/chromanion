//! Layout metrics and deterministic WebView rectangle calculations for `WindowInstance`.

use super::*;

pub(in crate::runtime) const SIDEBAR_WIDTH: f64 = 256.0;
pub(in crate::runtime) const SIDEBAR_COLLAPSED_WIDTH: f64 = 56.0;
pub(in crate::runtime) const WORKSPACE_RAIL_WIDTH: f64 = 48.0;
pub(in crate::runtime) const TOOLBAR_HEIGHT: f64 = 42.0;
pub(in crate::runtime) const TOP_LAYOUT_CHROME_HEIGHT: f64 = 80.0;
pub(in crate::runtime) const BOOKMARKS_BAR_HEIGHT: f64 = 30.0;
pub(in crate::runtime) const POPUP_WIDTH: f64 = 380.0;
pub(in crate::runtime) const POPUP_HEIGHT: f64 = 480.0;
pub(in crate::runtime) const POPUP_MIN_WIDTH: f64 = 220.0;
pub(in crate::runtime) const POPUP_MAX_WIDTH: f64 = 800.0;
pub(in crate::runtime) const POPUP_MIN_HEIGHT: f64 = 120.0;
pub(in crate::runtime) const POPUP_MAX_HEIGHT: f64 = 600.0;
pub(in crate::runtime) const SIDE_PANEL_DEFAULT_WIDTH: f64 = 360.0;
pub(in crate::runtime) const SIDE_PANEL_MIN_WIDTH: f64 = 260.0;
pub(in crate::runtime) const SIDE_PANEL_MAX_WIDTH: f64 = 560.0;
pub(in crate::runtime) const SIDE_PANEL_HEADER_HEIGHT: f64 = 36.0;
pub(in crate::runtime) const DEVTOOLS_HEADER_HEIGHT: f64 = 30.0;
pub(in crate::runtime) const DEVTOOLS_RESIZER_SIZE: f64 = 6.0;
pub(in crate::runtime) const DEVTOOLS_MIN_WIDTH: f64 = 300.0;
pub(in crate::runtime) const DEVTOOLS_MAX_WIDTH: f64 = 1200.0;
pub(in crate::runtime) const DEVTOOLS_MIN_HEIGHT: f64 = 180.0;
pub(in crate::runtime) const DEVTOOLS_MAX_HEIGHT: f64 = 900.0;
pub(in crate::runtime) const SPLIT_PANE_HEADER_HEIGHT: f64 = 28.0;
pub(in crate::runtime) const SPLIT_DIVIDER_WIDTH: f64 = 6.0;
pub(in crate::runtime) const SPLIT_MIN_PANE_WIDTH: f64 = 180.0;
pub(in crate::runtime) const SPLIT_MIN_PANE_HEIGHT: f64 = 120.0;
pub(in crate::runtime) const EXT_AUTO_UPDATE_INTERVAL_SECS: u64 = 6 * 3600;
pub(in crate::runtime) const EXT_AUTO_UPDATE_STARTUP_DELAY_SECS: u64 = 60;
pub(in crate::runtime) const APP_MENU_WIDTH: f64 = 276.0;
pub(in crate::runtime) const APP_MENU_DEFAULT_HEIGHT: f64 = 524.0;
pub(in crate::runtime) const SITE_INFO_WIDTH: f64 = 386.0;
pub(in crate::runtime) const SITE_INFO_DEFAULT_HEIGHT: f64 = 410.0;
pub(in crate::runtime) const MEDIA_HUB_WIDTH: f64 = 368.0;
pub(in crate::runtime) const MEDIA_HUB_DEFAULT_HEIGHT: f64 = 220.0;
pub(in crate::runtime) const TAB_PREVIEW_WIDTH: f64 = 276.0;
pub(in crate::runtime) const TAB_PREVIEW_HEIGHT: f64 = 248.0;
pub(in crate::runtime) const TAB_PREVIEW_MAX_ENTRIES: usize = 24;
pub(in crate::runtime) const FIND_BAR_WIDTH: f64 = 416.0;
pub(in crate::runtime) const FIND_BAR_HEIGHT: f64 = 44.0;

impl WindowInstance {
    pub(in crate::runtime) fn logical_window_size(&self) -> (f64, f64) {
        let phys = self.window.inner_size();
        let scale = self.window.scale_factor();
        let logical: LogicalSize<f64> = phys.to_logical(scale);
        (logical.width.max(320.0), logical.height.max(240.0))
    }

    pub(in crate::runtime) fn full_window_rect(&self) -> Rect {
        let (w, h) = self.logical_window_size();
        Rect {
            position: WryLogicalPosition::new(0.0, 0.0).into(),
            size: WryLogicalSize::new(w, h).into(),
        }
    }

    pub(in crate::runtime) fn content_area_geometry(&self, settings: &BrowserSettings) -> (f64, f64, f64, f64) {
        let (w, h) = self.logical_window_size();
        let sidebar_w = if settings.sidebar_collapsed && !self.sidebar_hover_expanded {
            SIDEBAR_COLLAPSED_WIDTH
        } else {
            SIDEBAR_WIDTH
        };
        let rail_w = match settings.workspace_display {
            WorkspaceDisplayMode::Sidebar => WORKSPACE_RAIL_WIDTH,
            WorkspaceDisplayMode::Selector => 0.0,
        };
        let bm_h = if settings.show_bookmarks_bar {
            BOOKMARKS_BAR_HEIGHT
        } else {
            0.0
        };

        match settings.layout {
            LayoutMode::Left => (
                rail_w + sidebar_w,
                TOOLBAR_HEIGHT + bm_h,
                (w - rail_w - sidebar_w).max(1.0),
                (h - TOOLBAR_HEIGHT - bm_h).max(1.0),
            ),
            LayoutMode::Right => (
                0.0,
                TOOLBAR_HEIGHT + bm_h,
                (w - rail_w - sidebar_w).max(1.0),
                (h - TOOLBAR_HEIGHT - bm_h).max(1.0),
            ),
            LayoutMode::Top => (
                rail_w,
                TOP_LAYOUT_CHROME_HEIGHT + bm_h,
                (w - rail_w).max(1.0),
                (h - TOP_LAYOUT_CHROME_HEIGHT - bm_h).max(1.0),
            ),
        }
    }

    pub(in crate::runtime) fn effective_side_panel_width(&self, settings: &BrowserSettings) -> f64 {
        let Some(sp) = &self.side_panel else {
            return 0.0;
        };
        let (_, _, avail_w, _) = self.content_area_geometry(settings);
        let max_allowed = (avail_w - 280.0)
            .max(SIDE_PANEL_MIN_WIDTH)
            .min(SIDE_PANEL_MAX_WIDTH);
        sp.width
            .clamp(SIDE_PANEL_MIN_WIDTH, max_allowed)
            .min(avail_w.max(1.0))
    }

    pub(in crate::runtime) fn effective_devtools_metrics(
        &self,
        settings: &BrowserSettings,
    ) -> Option<(DevToolsDockSide, f64, f64)> {
        let dt = self.devtools.as_ref()?;
        if !dt.visible {
            return None;
        }
        let (_, _, cw, ch) = self.content_area_geometry(settings);
        let sp_w = self.effective_side_panel_width(settings);
        let avail_w = (cw - sp_w).max(1.0);
        let avail_h = ch.max(1.0);
        match settings.devtools_dock_side {
            DevToolsDockSide::Right | DevToolsDockSide::Left => {
                let max_w = (avail_w - 240.0 - DEVTOOLS_RESIZER_SIZE)
                    .max(DEVTOOLS_MIN_WIDTH)
                    .min(DEVTOOLS_MAX_WIDTH);
                let dt_w = settings
                    .devtools_width
                    .clamp(DEVTOOLS_MIN_WIDTH, max_w)
                    .min((avail_w - DEVTOOLS_RESIZER_SIZE).max(1.0))
                    .round();
                Some((settings.devtools_dock_side, dt_w, avail_h))
            }
            DevToolsDockSide::Bottom => {
                let max_h = (avail_h - 140.0 - DEVTOOLS_RESIZER_SIZE)
                    .max(DEVTOOLS_MIN_HEIGHT)
                    .min(DEVTOOLS_MAX_HEIGHT);
                let dt_h = settings
                    .devtools_height
                    .clamp(DEVTOOLS_MIN_HEIGHT, max_h)
                    .min((avail_h - DEVTOOLS_RESIZER_SIZE).max(1.0))
                    .round();
                Some((DevToolsDockSide::Bottom, avail_w, dt_h))
            }
        }
    }

    pub(in crate::runtime) fn page_viewport_geometry(&self, settings: &BrowserSettings) -> (f64, f64, f64, f64) {
        let (x, y, cw, ch) = self.content_area_geometry(settings);
        let sp_w = self.effective_side_panel_width(settings);
        let rem_w = (cw - sp_w).max(1.0);
        // Reserve DEVTOOLS_RESIZER_SIZE (6px) of exposed shell_webview between the page WebView
        // and the DevTools WebView so `#devtools-resizer` is 100% grabbable along the full edge!
        match self.effective_devtools_metrics(settings) {
            Some((DevToolsDockSide::Right, dt_w, _)) => (
                x,
                y,
                (rem_w - dt_w - DEVTOOLS_RESIZER_SIZE).max(1.0),
                ch,
            ),
            Some((DevToolsDockSide::Left, dt_w, _)) => (
                x + dt_w + DEVTOOLS_RESIZER_SIZE,
                y,
                (rem_w - dt_w - DEVTOOLS_RESIZER_SIZE).max(1.0),
                ch,
            ),
            Some((DevToolsDockSide::Bottom, _, dt_h)) => (
                x,
                y,
                rem_w,
                (ch - dt_h - DEVTOOLS_RESIZER_SIZE).max(1.0),
            ),
            None => (x, y, rem_w, ch),
        }
    }

    pub(in crate::runtime) fn devtools_webview_rect(&self, settings: &BrowserSettings) -> Option<Rect> {
        let (side, dt_w, dt_h) = self.effective_devtools_metrics(settings)?;
        let (x, y, cw, ch) = self.content_area_geometry(settings);
        let sp_w = self.effective_side_panel_width(settings);
        let rem_w = (cw - sp_w).max(1.0);
        let (dx, dy, dw, dh) = match side {
            DevToolsDockSide::Right => (
                (x + rem_w - dt_w).max(x),
                y + DEVTOOLS_HEADER_HEIGHT,
                dt_w,
                (ch - DEVTOOLS_HEADER_HEIGHT).max(1.0),
            ),
            DevToolsDockSide::Left => (
                x,
                y + DEVTOOLS_HEADER_HEIGHT,
                dt_w,
                (ch - DEVTOOLS_HEADER_HEIGHT).max(1.0),
            ),
            DevToolsDockSide::Bottom => (
                x,
                (y + ch - dt_h).max(y) + DEVTOOLS_HEADER_HEIGHT,
                rem_w,
                (dt_h - DEVTOOLS_HEADER_HEIGHT).max(1.0),
            ),
        };
        Some(Rect {
            position: WryLogicalPosition::new(dx, dy).into(),
            size: WryLogicalSize::new(dw, dh).into(),
        })
    }

    pub(in crate::runtime) fn content_rect(&self, settings: &BrowserSettings) -> Rect {
        let (vx, vy, vw, vh) = self.page_viewport_geometry(settings);
        Rect {
            position: WryLogicalPosition::new(vx, vy).into(),
            size: WryLogicalSize::new(vw, vh).into(),
        }
    }

    pub(in crate::runtime) fn split_pane_rects(&self, settings: &BrowserSettings, sv: &SplitViewState) -> Vec<Rect> {
        let (vx, vy, vw, vh) = self.page_viewport_geometry(settings);
        let d = SPLIT_DIVIDER_WIDTH;
        let hh = SPLIT_PANE_HEADER_HEIGHT;

        let make_rect = |cx: f64, cy: f64, cw: f64, ch: f64| Rect {
            position: WryLogicalPosition::new(cx, cy + hh).into(),
            size: WryLogicalSize::new(cw.max(1.0), (ch - hh).max(1.0)).into(),
        };

        let col2 = || -> (f64, f64) {
            let usable_w = (vw - d).max(2.0);
            let min_w = SPLIT_MIN_PANE_WIDTH.min(usable_w * 0.45);
            let max_w = (usable_w - min_w).max(min_w);
            let w0 = (usable_w * normalize_split_ratio(sv.col_ratio))
                .clamp(min_w, max_w)
                .round();
            let w1 = (usable_w - w0).max(1.0);
            (w0, w1)
        };

        let row2 = || -> (f64, f64) {
            let usable_h = (vh - d).max(2.0);
            let min_h = SPLIT_MIN_PANE_HEIGHT.min(usable_h * 0.45);
            let max_h = (usable_h - min_h).max(min_h);
            let h0 = (usable_h * normalize_split_ratio(sv.row_ratio))
                .clamp(min_h, max_h)
                .round();
            let h1 = (usable_h - h0).max(1.0);
            (h0, h1)
        };

        match sv.layout {
            SplitLayoutKind::Columns2 => {
                let (w0, w1) = col2();
                vec![
                    make_rect(vx, vy, w0, vh),
                    make_rect(vx + w0 + d, vy, w1, vh),
                ]
            }
            SplitLayoutKind::Rows2 => {
                let (h0, h1) = row2();
                vec![
                    make_rect(vx, vy, vw, h0),
                    make_rect(vx, vy + h0 + d, vw, h1),
                ]
            }
            SplitLayoutKind::Columns3 => {
                let usable_w = (vw - 2.0 * d).max(3.0);
                let (r1, r2) = normalize_split_col3_ratios(sv.col_ratio, sv.col_ratio_2);
                let w0 = (usable_w * r1).round().clamp(1.0, (usable_w - 2.0).max(1.0));
                let x2_end = (usable_w * r2)
                    .round()
                    .clamp((w0 + 1.0).min(usable_w - 1.0), (usable_w - 1.0).max(1.0));
                let w1 = (x2_end - w0).max(1.0);
                let w2 = (usable_w - w0 - w1).max(1.0);
                vec![
                    make_rect(vx, vy, w0, vh),
                    make_rect(vx + w0 + d, vy, w1, vh),
                    make_rect(vx + w0 + d + w1 + d, vy, w2, vh),
                ]
            }
            SplitLayoutKind::LeftMainRightStack => {
                let (w0, w1) = col2();
                let (h0, h1) = row2();
                vec![
                    make_rect(vx, vy, w0, vh),
                    make_rect(vx + w0 + d, vy, w1, h0),
                    make_rect(vx + w0 + d, vy + h0 + d, w1, h1),
                ]
            }
            SplitLayoutKind::RightMainLeftStack => {
                let (w0, w1) = col2();
                let (h0, h1) = row2();
                vec![
                    make_rect(vx, vy, w0, h0),
                    make_rect(vx, vy + h0 + d, w0, h1),
                    make_rect(vx + w0 + d, vy, w1, vh),
                ]
            }
            SplitLayoutKind::Grid4 => {
                let (w0, w1) = col2();
                let (h0, h1) = row2();
                vec![
                    make_rect(vx, vy, w0, h0),
                    make_rect(vx + w0 + d, vy, w1, h0),
                    make_rect(vx, vy + h0 + d, w0, h1),
                    make_rect(vx + w0 + d, vy + h0 + d, w1, h1),
                ]
            }
        }
    }

    pub(in crate::runtime) fn side_panel_rect(&self, settings: &BrowserSettings) -> Option<Rect> {
        self.side_panel.as_ref()?;
        let (x, y, cw, ch) = self.content_area_geometry(settings);
        let sp_w = self.effective_side_panel_width(settings);
        if sp_w < 1.0 {
            return None;
        }
        let sp_x = (x + cw - sp_w).max(x);
        let sp_y = y + SIDE_PANEL_HEADER_HEIGHT;
        let sp_h = (ch - SIDE_PANEL_HEADER_HEIGHT).max(1.0);
        Some(Rect {
            position: WryLogicalPosition::new(sp_x, sp_y).into(),
            size: WryLogicalSize::new(sp_w, sp_h).into(),
        })
    }

    pub(in crate::runtime) fn popup_rect(&self, settings: &BrowserSettings) -> (Rect, f64, f64) {
        let (w, h) = self.logical_window_size();
        let rail_w = match settings.workspace_display {
            WorkspaceDisplayMode::Sidebar => WORKSPACE_RAIL_WIDTH,
            WorkspaceDisplayMode::Selector => 0.0,
        };
        let bm_h = if settings.show_bookmarks_bar {
            BOOKMARKS_BAR_HEIGHT
        } else {
            0.0
        };
        let top_y = match settings.layout {
            LayoutMode::Top => TOP_LAYOUT_CHROME_HEIGHT + bm_h + 4.0,
            _ => TOOLBAR_HEIGHT + bm_h + 4.0,
        };
        let right_margin = match settings.layout {
            LayoutMode::Top => 12.0,
            LayoutMode::Left | LayoutMode::Right => 144.0,
        };
        let left_margin = match settings.layout {
            LayoutMode::Left | LayoutMode::Top => rail_w + 10.0,
            LayoutMode::Right => 10.0,
        };
        let max_w = (w - left_margin - right_margin)
            .max(POPUP_MIN_WIDTH)
            .min(POPUP_MAX_WIDTH);
        let max_h = (h - top_y - 14.0)
            .max(POPUP_MIN_HEIGHT)
            .min(POPUP_MAX_HEIGHT);
        let pw = self.popup_size.0.clamp(POPUP_MIN_WIDTH, max_w);
        let ph = self.popup_size.1.clamp(POPUP_MIN_HEIGHT, max_h);
        let px = (w - right_margin - pw).max(left_margin);

        let rect = Rect {
            position: WryLogicalPosition::new(px, top_y).into(),
            size: WryLogicalSize::new(pw, ph).into(),
        };
        (rect, pw, ph)
    }

    pub(in crate::runtime) fn app_menu_rect(&self, settings: &BrowserSettings) -> (Rect, f64, f64) {
        let (w, h) = self.logical_window_size();
        let top_y = match settings.layout {
            LayoutMode::Top => 42.0,
            LayoutMode::Left | LayoutMode::Right => 44.0,
        };
        let mw = APP_MENU_WIDTH.min((w - 16.0).max(220.0));
        let mh = self
            .menu_height
            .clamp(180.0, (h - top_y - 12.0).max(180.0));
        let rect = Rect {
            position: WryLogicalPosition::new(8.0, top_y).into(),
            size: WryLogicalSize::new(mw, mh).into(),
        };
        (rect, mw, mh)
    }

    pub(in crate::runtime) fn site_info_rect(&self, settings: &BrowserSettings) -> (Rect, f64, f64) {
        let (w, h) = self.logical_window_size();
        let default_top = match settings.layout {
            LayoutMode::Top => TOP_LAYOUT_CHROME_HEIGHT + 2.0,
            LayoutMode::Left | LayoutMode::Right => TOOLBAR_HEIGHT + 2.0,
        };
        let top_y = self
            .site_info_anchor_y
            .unwrap_or(default_top)
            .clamp(34.0, (h - 210.0).max(34.0));
        let sw = SITE_INFO_WIDTH.min((w - 16.0).max(260.0));
        let sh = self
            .site_info_height
            .clamp(200.0, (h - top_y - 12.0).max(200.0));
        let default_x = ((w - sw) * 0.5).max(8.0);
        let x = self
            .site_info_anchor_x
            .unwrap_or(default_x)
            .clamp(8.0, (w - sw - 8.0).max(8.0));
        let rect = Rect {
            position: WryLogicalPosition::new(x, top_y).into(),
            size: WryLogicalSize::new(sw, sh).into(),
        };
        (rect, sw, sh)
    }

    pub(in crate::runtime) fn media_hub_rect(&self, settings: &BrowserSettings) -> (Rect, f64, f64) {
        let (w, h) = self.logical_window_size();
        let default_top = match settings.layout {
            LayoutMode::Top => TOP_LAYOUT_CHROME_HEIGHT + 2.0,
            LayoutMode::Left | LayoutMode::Right => TOOLBAR_HEIGHT + 2.0,
        };
        let top_y = self
            .media_hub_anchor_y
            .unwrap_or(default_top)
            .clamp(34.0, (h - 170.0).max(34.0));
        let mw = MEDIA_HUB_WIDTH.min((w - 16.0).max(260.0));
        let mh = self
            .media_hub_height
            .clamp(140.0, (h - top_y - 12.0).max(140.0));
        let right_margin = match settings.layout {
            LayoutMode::Top => 12.0,
            LayoutMode::Left | LayoutMode::Right => 144.0,
        };
        let default_x = (w - right_margin - mw).max(8.0);
        let x = self
            .media_hub_anchor_x
            .unwrap_or(default_x)
            .clamp(8.0, (w - mw - 8.0).max(8.0));
        let rect = Rect {
            position: WryLogicalPosition::new(x, top_y).into(),
            size: WryLogicalSize::new(mw, mh).into(),
        };
        (rect, mw, mh)
    }

    pub(in crate::runtime) fn tab_preview_rect(&self, settings: &BrowserSettings) -> (Rect, f64, f64) {
        let (w, h) = self.logical_window_size();
        let pw = TAB_PREVIEW_WIDTH.min((w - 16.0).max(200.0));
        let ph = TAB_PREVIEW_HEIGHT.min((h - 16.0).max(160.0));
        let (ax, ay, aw, ah) = self.tab_preview_anchor.unwrap_or((64.0, 64.0, 200.0, 32.0));
        let (x, y) = match settings.layout {
            LayoutMode::Left => (
                (ax + aw + 8.0).clamp(8.0, (w - pw - 8.0).max(8.0)),
                (ay - 8.0).clamp(8.0, (h - ph - 8.0).max(8.0)),
            ),
            LayoutMode::Right => (
                (ax - pw - 8.0).clamp(8.0, (w - pw - 8.0).max(8.0)),
                (ay - 8.0).clamp(8.0, (h - ph - 8.0).max(8.0)),
            ),
            LayoutMode::Top => (
                ax.clamp(8.0, (w - pw - 8.0).max(8.0)),
                (ay + ah + 6.0).clamp(8.0, (h - ph - 8.0).max(8.0)),
            ),
        };
        let rect = Rect {
            position: WryLogicalPosition::new(x, y).into(),
            size: WryLogicalSize::new(pw, ph).into(),
        };
        (rect, pw, ph)
    }

    pub(in crate::runtime) fn find_bar_rect(
        &self,
        settings: &BrowserSettings,
        active_split: Option<(usize, SplitViewState)>,
    ) -> (Rect, f64, f64) {
        let (pane_x, pane_y, pane_w, _pane_h) = if let Some((pane_idx, sv)) = active_split {
            let rects = self.split_pane_rects(settings, &sv);
            let target = rects
                .get(pane_idx)
                .or_else(|| rects.first())
                .copied()
                .unwrap_or_else(|| self.content_rect(settings));
            let pos = target.position.to_logical::<f64>(1.0);
            let size = target.size.to_logical::<f64>(1.0);
            (pos.x, pos.y, size.width, size.height)
        } else {
            self.page_viewport_geometry(settings)
        };
        let fw = FIND_BAR_WIDTH.min((pane_w - 16.0).max(240.0));
        let fh = FIND_BAR_HEIGHT;
        let fx = (pane_x + pane_w - fw - 14.0).max(pane_x + 8.0);
        let fy = pane_y + 10.0;
        let rect = Rect {
            position: WryLogicalPosition::new(fx, fy).into(),
            size: WryLogicalSize::new(fw, fh).into(),
        };
        (rect, fw, fh)
    }
}
