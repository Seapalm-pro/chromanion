//! Lightweight native floating drag-ghost pill shown when tearing a tab out of
//! the tab bar or dragging it across windows.
//!
//! Uses a single click-through, non-activating Win32 layered popup window (`WS_POPUP`,
//! `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`)
//! with 0 extra WebViews and 0 Chromium RAM overhead.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GhostAction {
    NewWindow,
    MoveWindow,
    DockIntoWindow(String),
    IncompatibleDetach,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GhostAppearance {
    pub title: String,
    pub action: GhostAction,
    pub is_dark: bool,
    pub is_private: bool,
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::{GhostAction, GhostAppearance};
    use std::ptr::{null, null_mut};
    use std::sync::Once;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, CreateFontW, CreatePen, CreateRoundRectRgn, CreateSolidBrush, DeleteObject,
        DrawTextW, EndPaint, InvalidateRect, RoundRect, SelectObject, SetBkMode, SetTextColor,
        SetWindowRgn, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
        DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_NORMAL,
        FW_SEMIBOLD, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, RegisterClassExW,
        SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, CS_HREDRAW,
        CS_VREDRAW, GWLP_USERDATA, HTTRANSPARENT, HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE,
        SWP_SHOWWINDOW, SW_HIDE, WM_ERASEBKGND, WM_NCHITTEST, WM_PAINT, WNDCLASSEXW,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
        WS_POPUP,
    };

    const GHOST_BASE_WIDTH: f64 = 252.0;
    const GHOST_BASE_HEIGHT: f64 = 52.0;
    const GHOST_RADIUS: f64 = 12.0;
    const CURSOR_OFFSET_X: i32 = 16;
    const CURSOR_OFFSET_Y: i32 = 20;

    static REGISTER_CLASS: Once = Once::new();

    fn wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    const fn rgb(r: u8, g: u8, b: u8) -> u32 {
        (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
    }

    struct GhostPaintState {
        appearance: GhostAppearance,
        scale: f64,
        width: i32,
        height: i32,
    }

    unsafe extern "system" fn ghost_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_NCHITTEST => HTTRANSPARENT as LRESULT,
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
                let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
                if !hdc.is_null() {
                    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) }
                        as *const GhostPaintState;
                    if !ptr.is_null() {
                        let st = unsafe { &*ptr };
                        unsafe { paint_ghost(hdc, st) };
                    }
                    unsafe { EndPaint(hwnd, &ps) };
                }
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    unsafe fn paint_ghost(hdc: windows_sys::Win32::Graphics::Gdi::HDC, st: &GhostPaintState) {
        let dark = st.appearance.is_dark || st.appearance.is_private;
        let is_dock = matches!(st.appearance.action, GhostAction::DockIntoWindow(_));
        let is_incompat = matches!(st.appearance.action, GhostAction::IncompatibleDetach);

        let bg_color = if st.appearance.is_private {
            rgb(26, 22, 38)
        } else if dark {
            rgb(26, 29, 36)
        } else {
            rgb(252, 253, 255)
        };

        let accent_color = if is_incompat {
            rgb(234, 154, 48)
        } else if st.appearance.is_private {
            rgb(157, 134, 245)
        } else if dark {
            rgb(94, 158, 255)
        } else {
            rgb(37, 99, 235)
        };

        let border_color = if is_dock || is_incompat {
            accent_color
        } else if st.appearance.is_private {
            rgb(94, 78, 150)
        } else if dark {
            rgb(56, 62, 76)
        } else {
            rgb(208, 215, 226)
        };

        let title_color = if dark {
            rgb(243, 244, 246)
        } else {
            rgb(17, 24, 39)
        };

        let sub_color = if is_dock || is_incompat {
            accent_color
        } else if dark {
            rgb(156, 163, 175)
        } else {
            rgb(100, 116, 139)
        };

        let scale = st.scale.max(1.0);
        let rad = (GHOST_RADIUS * 2.0 * scale).round() as i32;

        // Background + crisp border
        let bg_brush = unsafe { CreateSolidBrush(bg_color) };
        let border_w = if is_dock {
            (2.0 * scale).round().max(2.0) as i32
        } else {
            (1.0 * scale).round().max(1.0) as i32
        };
        let border_pen = unsafe { CreatePen(PS_SOLID as i32, border_w, border_color) };
        let old_brush = unsafe { SelectObject(hdc, bg_brush) };
        let old_pen = unsafe { SelectObject(hdc, border_pen) };
        unsafe {
            let _ = RoundRect(hdc, 0, 0, st.width, st.height, rad, rad);
        }
        unsafe {
            SelectObject(hdc, old_brush);
            SelectObject(hdc, old_pen);
            DeleteObject(bg_brush);
            DeleteObject(border_pen);
        }

        // Left accent bar
        let bar_x = (10.0 * scale).round() as i32;
        let bar_y = (10.0 * scale).round() as i32;
        let bar_w = (4.0 * scale).round().max(3.0) as i32;
        let bar_h = st.height - bar_y * 2;
        let bar_brush = unsafe { CreateSolidBrush(accent_color) };
        let bar_pen = unsafe { CreatePen(PS_SOLID as i32, 1, accent_color) };
        let ob2 = unsafe { SelectObject(hdc, bar_brush) };
        let op2 = unsafe { SelectObject(hdc, bar_pen) };
        unsafe {
            let _ = RoundRect(
                hdc,
                bar_x,
                bar_y,
                bar_x + bar_w,
                bar_y + bar_h,
                bar_w,
                bar_w,
            );
            SelectObject(hdc, ob2);
            SelectObject(hdc, op2);
            DeleteObject(bar_brush);
            DeleteObject(bar_pen);
        }

        unsafe {
            SetBkMode(hdc, TRANSPARENT as i32);
        }

        let font_face = wide_null("Segoe UI");
        let title_h = -((13.0 * scale).round() as i32);
        let sub_h = -((11.0 * scale).round() as i32);
        let title_font = unsafe {
            CreateFontW(
                title_h,
                0,
                0,
                0,
                FW_SEMIBOLD as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                (DEFAULT_PITCH | FF_SWISS) as u32,
                font_face.as_ptr(),
            )
        };
        let sub_font = unsafe {
            CreateFontW(
                sub_h,
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                (DEFAULT_PITCH | FF_SWISS) as u32,
                font_face.as_ptr(),
            )
        };

        let text_left = (22.0 * scale).round() as i32;
        let text_right = st.width - (12.0 * scale).round() as i32;
        let mid_y = (st.height as f64 * 0.52).round() as i32;

        let mut title_rect = RECT {
            left: text_left,
            top: (6.0 * scale).round() as i32,
            right: text_right,
            bottom: mid_y,
        };
        let mut sub_rect = RECT {
            left: text_left,
            top: mid_y - (1.0 * scale).round() as i32,
            right: text_right,
            bottom: st.height - (6.0 * scale).round() as i32,
        };

        let title_str = if st.appearance.title.trim().is_empty() {
            "Onglet".to_string()
        } else {
            st.appearance.title.trim().to_string()
        };
        let mut title_w: Vec<u16> = title_str.encode_utf16().collect();

        let sub_str = match &st.appearance.action {
            GhostAction::NewWindow => {
                if st.appearance.is_private {
                    "Nouvelle fenêtre privée".to_string()
                } else {
                    "Nouvelle fenêtre".to_string()
                }
            }
            GhostAction::MoveWindow => "Déplacer la fenêtre".to_string(),
            GhostAction::DockIntoWindow(label) => {
                let clean = label.trim();
                if clean.is_empty() {
                    "Déposer dans cette fenêtre".to_string()
                } else {
                    format!("Déposer dans « {clean} »")
                }
            }
            GhostAction::IncompatibleDetach => "Mode différent · Nouvelle fenêtre".to_string(),
        };
        let mut sub_w: Vec<u16> = sub_str.encode_utf16().collect();

        let fmt = DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX;

        if !title_font.is_null() {
            let old_f = unsafe { SelectObject(hdc, title_font) };
            unsafe {
                SetTextColor(hdc, title_color);
                DrawTextW(
                    hdc,
                    title_w.as_mut_ptr(),
                    title_w.len() as i32,
                    &mut title_rect,
                    fmt,
                );
                SelectObject(hdc, old_f);
                DeleteObject(title_font);
            }
        }
        if !sub_font.is_null() {
            let old_f = unsafe { SelectObject(hdc, sub_font) };
            unsafe {
                SetTextColor(hdc, sub_color);
                DrawTextW(
                    hdc,
                    sub_w.as_mut_ptr(),
                    sub_w.len() as i32,
                    &mut sub_rect,
                    fmt,
                );
                SelectObject(hdc, old_f);
                DeleteObject(sub_font);
            }
        }
    }

    pub struct TabDragGhost {
        hwnd: HWND,
        state: Box<GhostPaintState>,
        visible: bool,
    }

    impl TabDragGhost {
        pub fn new() -> Self {
            Self {
                hwnd: null_mut(),
                state: Box::new(GhostPaintState {
                    appearance: GhostAppearance {
                        title: String::new(),
                        action: GhostAction::NewWindow,
                        is_dark: true,
                        is_private: false,
                    },
                    scale: 1.0,
                    width: GHOST_BASE_WIDTH as i32,
                    height: GHOST_BASE_HEIGHT as i32,
                }),
                visible: false,
            }
        }

        pub fn hwnd(&self) -> isize {
            self.hwnd as isize
        }

        fn ensure_window(&mut self) -> bool {
            if !self.hwnd.is_null() {
                return true;
            }
            let class_name = wide_null("ChromanionTabDragGhost");
            REGISTER_CLASS.call_once(|| {
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(ghost_wnd_proc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: null_mut(),
                    hIcon: null_mut(),
                    hCursor: null_mut(),
                    hbrBackground: null_mut(),
                    lpszMenuName: null(),
                    lpszClassName: class_name.as_ptr(),
                    hIconSm: null_mut(),
                };
                unsafe {
                    let _ = RegisterClassExW(&wc);
                }
            });

            let ex_style = WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE;
            let hwnd = unsafe {
                CreateWindowExW(
                    ex_style,
                    class_name.as_ptr(),
                    null(),
                    WS_POPUP,
                    0,
                    0,
                    self.state.width,
                    self.state.height,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            if hwnd.is_null() {
                return false;
            }
            unsafe {
                let _ = SetLayeredWindowAttributes(hwnd, 0, 236, LWA_ALPHA);
                SetWindowLongPtrW(
                    hwnd,
                    GWLP_USERDATA,
                    (&*self.state) as *const GhostPaintState as isize,
                );
            }
            self.hwnd = hwnd;
            true
        }

        pub fn show_at(
            &mut self,
            cursor_px: i32,
            cursor_py: i32,
            scale: f64,
            appearance: GhostAppearance,
        ) {
            if !self.ensure_window() {
                return;
            }
            let clamped_scale = scale.clamp(1.0, 3.0);
            let new_w = (GHOST_BASE_WIDTH * clamped_scale).round() as i32;
            let new_h = (GHOST_BASE_HEIGHT * clamped_scale).round() as i32;
            let size_changed = new_w != self.state.width || new_h != self.state.height;
            let appearance_changed = self.state.appearance != appearance
                || (self.state.scale - clamped_scale).abs() > 0.01;

            self.state.appearance = appearance;
            self.state.scale = clamped_scale;
            self.state.width = new_w;
            self.state.height = new_h;

            let x = cursor_px + (CURSOR_OFFSET_X as f64 * clamped_scale).round() as i32;
            let y = cursor_py + (CURSOR_OFFSET_Y as f64 * clamped_scale).round() as i32;

            unsafe {
                // Keep GWLP_USERDATA pointing at the heap-boxed GhostPaintState.
                SetWindowLongPtrW(
                    self.hwnd,
                    GWLP_USERDATA,
                    (&*self.state) as *const GhostPaintState as isize,
                );
                if size_changed || !self.visible {
                    let diam = (GHOST_RADIUS * 2.0 * clamped_scale).round().max(4.0) as i32;
                    let rgn = CreateRoundRectRgn(0, 0, new_w + 1, new_h + 1, diam, diam);
                    if !rgn.is_null() {
                        let _ = SetWindowRgn(self.hwnd, rgn, 1);
                    }
                }
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    x,
                    y,
                    new_w,
                    new_h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                if appearance_changed || size_changed || !self.visible {
                    let _ = InvalidateRect(self.hwnd, null(), 0);
                }
            }
            self.visible = true;
        }

        pub fn hide(&mut self) {
            if self.visible && !self.hwnd.is_null() {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                self.visible = false;
            }
        }
    }

    impl Drop for TabDragGhost {
        fn drop(&mut self) {
            if !self.hwnd.is_null() {
                unsafe {
                    SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                    let _ = DestroyWindow(self.hwnd);
                }
                self.hwnd = null_mut();
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod stub_impl {
    use super::GhostAppearance;

    pub struct TabDragGhost;

    impl TabDragGhost {
        pub fn new() -> Self {
            Self
        }
        pub fn hwnd(&self) -> isize {
            0
        }
        pub fn show_at(&mut self, _x: i32, _y: i32, _scale: f64, _appearance: GhostAppearance) {}
        pub fn hide(&mut self) {}
    }
}

#[cfg(target_os = "windows")]
pub use win_impl::TabDragGhost;

#[cfg(not(target_os = "windows"))]
pub use stub_impl::TabDragGhost;
