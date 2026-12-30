//! Windows-specific Win32 helpers (icons, z-order, frameless drag/resize, monitor clamping, modifiers).

use super::*;

#[cfg(target_os = "windows")]
const APP_ICON_RESOURCE_ID: u16 = 1;

#[cfg(target_os = "windows")]
pub(in crate::runtime) fn load_windows_app_icons() -> (Option<Icon>, Option<Icon>) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON,
    };

    let small_size = unsafe {
        let w = GetSystemMetrics(SM_CXSMICON);
        let h = GetSystemMetrics(SM_CYSMICON);
        (w > 0 && h > 0).then(|| PhysicalSize::new(w as u32, h as u32))
    };
    let big_size = unsafe {
        let w = GetSystemMetrics(SM_CXICON);
        let h = GetSystemMetrics(SM_CYICON);
        (w > 0 && h > 0).then(|| PhysicalSize::new(w as u32, h as u32))
    };

    let small_icon = Icon::from_resource(APP_ICON_RESOURCE_ID, small_size)
        .or_else(|_| Icon::from_resource(APP_ICON_RESOURCE_ID, None))
        .ok();
    let big_icon = Icon::from_resource(APP_ICON_RESOURCE_ID, big_size)
        .or_else(|_| Icon::from_resource(APP_ICON_RESOURCE_ID, None))
        .ok();

    (small_icon, big_icon)
}

#[cfg(target_os = "windows")]
pub(in crate::runtime) fn apply_windows_class_icons(window: &Window) {
    use windows_sys::Win32::Foundation::{HINSTANCE, HWND};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, LoadImageW, SetClassLongPtrW, GCLP_HICON, GCLP_HICONSM, IMAGE_ICON,
        LR_DEFAULTSIZE, LR_SHARED, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON,
    };

    let hwnd = window.hwnd() as HWND;
    let hinst = window.hinstance() as HINSTANCE;
    let res_id = APP_ICON_RESOURCE_ID as usize as *const u16;

    unsafe {
        let big_w = GetSystemMetrics(SM_CXICON).max(0);
        let big_h = GetSystemMetrics(SM_CYICON).max(0);
        let hicon_big = LoadImageW(
            hinst,
            res_id,
            IMAGE_ICON,
            big_w,
            big_h,
            LR_DEFAULTSIZE | LR_SHARED,
        );
        if !hicon_big.is_null() {
            SetClassLongPtrW(hwnd, GCLP_HICON, hicon_big as isize);
        }

        let sm_w = GetSystemMetrics(SM_CXSMICON).max(0);
        let sm_h = GetSystemMetrics(SM_CYSMICON).max(0);
        let hicon_small = LoadImageW(
            hinst,
            res_id,
            IMAGE_ICON,
            sm_w,
            sm_h,
            LR_DEFAULTSIZE | LR_SHARED,
        );
        if !hicon_small.is_null() {
            SetClassLongPtrW(hwnd, GCLP_HICONSM, hicon_small as isize);
        }
    }
}

#[cfg(target_os = "windows")]
pub(in crate::runtime) fn bring_webview_to_top(wv: &WebView) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };

    let controller = wv.controller();
    let mut parent = windows::Win32::Foundation::HWND::default();
    if unsafe { controller.ParentWindow(&mut parent) }.is_ok() && !parent.0.is_null() {
        let hwnd = parent.0 as HWND;
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

#[cfg(target_os = "windows")]
pub(in crate::runtime) fn bring_webview_to_top_rounded(
    wv: &WebView,
    logical_w: f64,
    logical_h: f64,
    scale: f64,
    radius_logical: f64,
) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };

    let controller = wv.controller();
    let mut parent = windows::Win32::Foundation::HWND::default();
    if unsafe { controller.ParentWindow(&mut parent) }.is_ok() && !parent.0.is_null() {
        let hwnd = parent.0 as HWND;
        let pw = (logical_w * scale).round().max(1.0) as i32;
        let ph = (logical_h * scale).round().max(1.0) as i32;
        let diameter = (radius_logical * 2.0 * scale).round().max(2.0) as i32;
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            let rgn = CreateRoundRectRgn(0, 0, pw + 1, ph + 1, diameter, diameter);
            if !rgn.is_null() {
                let _ = SetWindowRgn(hwnd, rgn, 1);
            }
        }
    }
}

#[cfg(target_os = "windows")]
pub(in crate::runtime) fn bring_webview_to_top_bottom_rounded(
    wv: &WebView,
    logical_w: f64,
    logical_h: f64,
    scale: f64,
    radius_logical: f64,
) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_OR,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };

    let controller = wv.controller();
    let mut parent = windows::Win32::Foundation::HWND::default();
    if unsafe { controller.ParentWindow(&mut parent) }.is_ok() && !parent.0.is_null() {
        let hwnd = parent.0 as HWND;
        let pw = (logical_w * scale).round().max(1.0) as i32;
        let ph = (logical_h * scale).round().max(1.0) as i32;
        let rad = (radius_logical * scale).round().max(1.0) as i32;
        let diameter = (rad * 2).max(2);
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            let round_rgn = CreateRoundRectRgn(0, 0, pw + 1, ph + 1, diameter, diameter);
            let top_cap_h = rad.min(ph).max(1);
            let top_rgn = CreateRectRgn(0, 0, pw + 1, top_cap_h + 1);
            if !round_rgn.is_null() && !top_rgn.is_null() {
                let _ = CombineRgn(round_rgn, round_rgn, top_rgn, RGN_OR);
                let _ = DeleteObject(top_rgn as _);
                let _ = SetWindowRgn(hwnd, round_rgn, 1);
            } else {
                if !top_rgn.is_null() {
                    let _ = DeleteObject(top_rgn as _);
                }
                if !round_rgn.is_null() {
                    let _ = SetWindowRgn(hwnd, round_rgn, 1);
                }
            }
        }
    }
}

#[cfg(target_os = "windows")]
pub(in crate::runtime) fn start_windows_nc_drag(window: &Window, hit_test: u32) {
    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, PostMessageW, WM_NCLBUTTONDOWN,
    };

    let hwnd = window.hwnd() as HWND;
    unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        let _ = GetCursorPos(&mut pt);
        let lparam = (((pt.y as i16 as u16 as u32) << 16) | (pt.x as i16 as u16 as u32)) as isize;
        let _ = ReleaseCapture();
        let _ = PostMessageW(hwnd, WM_NCLBUTTONDOWN, hit_test as usize, lparam);
    }
}

#[cfg(target_os = "windows")]
pub(in crate::runtime) fn open_windows_system_menu(window: &Window) {
    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnableMenuItem, GetCursorPos, GetSystemMenu, PostMessageW, SetForegroundWindow,
        TrackPopupMenu, MF_BYCOMMAND, MF_ENABLED, MF_GRAYED, SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE,
        SC_MOVE, SC_RESTORE, SC_SIZE, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_SYSCOMMAND,
    };

    let hwnd = window.hwnd() as HWND;
    let maximized = window.is_maximized();
    unsafe {
        let hmenu = GetSystemMenu(hwnd, 0);
        if hmenu.is_null() {
            return;
        }
        let _ = EnableMenuItem(
            hmenu,
            SC_RESTORE,
            MF_BYCOMMAND | if maximized { MF_ENABLED } else { MF_GRAYED },
        );
        let _ = EnableMenuItem(
            hmenu,
            SC_MOVE,
            MF_BYCOMMAND | if maximized { MF_GRAYED } else { MF_ENABLED },
        );
        let _ = EnableMenuItem(
            hmenu,
            SC_SIZE,
            MF_BYCOMMAND | if maximized { MF_GRAYED } else { MF_ENABLED },
        );
        let _ = EnableMenuItem(hmenu, SC_MINIMIZE, MF_BYCOMMAND | MF_ENABLED);
        let _ = EnableMenuItem(
            hmenu,
            SC_MAXIMIZE,
            MF_BYCOMMAND | if maximized { MF_GRAYED } else { MF_ENABLED },
        );
        let _ = EnableMenuItem(hmenu, SC_CLOSE, MF_BYCOMMAND | MF_ENABLED);

        let mut pt = POINT { x: 0, y: 0 };
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            hmenu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        if cmd > 0 {
            let _ = PostMessageW(hwnd, WM_SYSCOMMAND, cmd as usize, 0);
        }
    }
}

#[cfg(target_os = "windows")]
pub(in crate::runtime) fn current_cursor_screen_pos() -> Option<(i32, i32)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let mut pt = POINT { x: 0, y: 0 };
    if unsafe { GetCursorPos(&mut pt) } != 0 {
        Some((pt.x, pt.y))
    } else {
        None
    }
}

#[cfg(not(target_os = "windows"))]
pub(in crate::runtime) fn current_cursor_screen_pos() -> Option<(i32, i32)> {
    None
}

#[cfg(target_os = "windows")]
pub(in crate::runtime) fn screen_point_to_client_logical(window: &Window, px: i32, py: i32) -> (f64, f64) {
    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;

    let mut pt = POINT { x: px, y: py };
    let scale = window.scale_factor().max(0.5);
    if unsafe { ScreenToClient(window.hwnd() as HWND, &mut pt) } != 0 {
        (pt.x as f64 / scale, pt.y as f64 / scale)
    } else if let Ok(pos) = window.inner_position() {
        ((px - pos.x) as f64 / scale, (py - pos.y) as f64 / scale)
    } else {
        (0.0, 0.0)
    }
}

#[cfg(not(target_os = "windows"))]
pub(in crate::runtime) fn screen_point_to_client_logical(window: &Window, px: i32, py: i32) -> (f64, f64) {
    let scale = window.scale_factor().max(0.5);
    if let Ok(pos) = window.inner_position() {
        ((px - pos.x) as f64 / scale, (py - pos.y) as f64 / scale)
    } else {
        (0.0, 0.0)
    }
}

#[cfg(target_os = "windows")]
pub(in crate::runtime) fn clamp_window_pos_to_monitor(px: i32, py: i32, win_w: i32, win_h: i32) -> (i32, i32) {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };

    unsafe {
        let hmon = MonitorFromPoint(POINT { x: px, y: py }, MONITOR_DEFAULTTONEAREST);
        if hmon.is_null() {
            return (px, py);
        }
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            rcWork: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            dwFlags: 0,
        };
        if GetMonitorInfoW(hmon, &mut mi) == 0 {
            return (px, py);
        }
        let work = mi.rcWork;
        let max_x = (work.right - win_w).max(work.left);
        let max_y = (work.bottom - win_h).max(work.top);
        (px.clamp(work.left, max_x), py.clamp(work.top, max_y))
    }
}

#[cfg(not(target_os = "windows"))]
pub(in crate::runtime) fn clamp_window_pos_to_monitor(px: i32, py: i32, _win_w: i32, _win_h: i32) -> (i32, i32) {
    (px, py)
}

#[cfg(target_os = "windows")]
pub(in crate::runtime) fn hit_test_window_hwnd_at(px: i32, py: i32, ghost_hwnd: isize) -> Option<isize> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetAncestor, WindowFromPoint, GA_ROOT};

    unsafe {
        let hit = WindowFromPoint(POINT { x: px, y: py });
        if hit.is_null() {
            return None;
        }
        let root = GetAncestor(hit, GA_ROOT);
        let effective = if !root.is_null() { root } else { hit };
        let addr = effective as isize;
        if addr == 0 || addr == ghost_hwnd {
            None
        } else {
            Some(addr)
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub(in crate::runtime) fn hit_test_window_hwnd_at(_px: i32, _py: i32, _ghost_hwnd: isize) -> Option<isize> {
    None
}

#[cfg(target_os = "windows")]
pub(in crate::runtime) fn bring_child_hwnd_to_top(wv: &WebView) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };

    let hwnd = wv.hwnd().0 as HWND;
    if !hwnd.is_null() {
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

#[cfg(target_os = "windows")]
pub(in crate::runtime) fn current_link_modifier_disposition() -> (LinkDisposition, bool) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_MBUTTON, VK_SHIFT,
    };
    unsafe {
        let ctrl = (GetAsyncKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
        let shift = (GetAsyncKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0;
        let middle = (GetAsyncKeyState(VK_MBUTTON as i32) as u16 & 0x8000) != 0;
        if (ctrl || middle) && shift {
            (LinkDisposition::ForegroundTab, true)
        } else if ctrl || middle {
            (LinkDisposition::BackgroundTab, true)
        } else if shift {
            (LinkDisposition::NewWindow, true)
        } else {
            (LinkDisposition::Default, false)
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub(in crate::runtime) fn current_link_modifier_disposition() -> (LinkDisposition, bool) {
    (LinkDisposition::Default, false)
}

