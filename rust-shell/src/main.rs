#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod context_menu;
mod downloads;
mod extensions;
mod favicons;
mod importer;
mod ipc;
mod os_integration;
mod places;
mod resources;
mod site_info;
mod state;
mod theme;
mod webview_settings;

use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use context_menu::{
    attach_webview2_context_menu_handler, ContextMenuAction, ContextMenuSharedState,
    ContextWorkspaceInfo, ExtContextMenuItem, ExtensionMenuSnapshot, WindowMenuState,
};
use downloads::{
    attach_webview2_download_handler, cancel_native_download, effective_downloads_dir,
    open_file_in_os, open_folder_in_os, reveal_in_folder, DownloadManager, DownloadNativeEvent,
};
use extensions::{
    bridge::{ExtensionBridge, ExtensionRpcRequest, ExtensionRpcResponse},
    extract_store_id, is_chrome_web_store_url, parse_shortcut_chord,
    webview2_loader::{
        add_extension_to_webview2, remove_extension_from_webview2,
        set_extension_enabled_in_webview2,
    },
    ExtensionManager, InstalledExtension, StoreUpdateOutcome,
};
use favicons::{
    attach_webview2_favicon_handler, fetch_favicon_for_url, request_webview2_favicon, FaviconStore,
};
use importer::{
    discover_browser_profiles, extract_profile_data, inspect_custom_profile, BrowserKind,
    DetectedProfile, ExtractedBrowserData, ImportOptions, ImportReport,
};
use ipc::{FromContent, FromUi, UiActionMenuItem, UiSidePanel, UiSnapshot};
use os_integration::{
    acquire_single_instance_or_forward, init_windows_app_id, query_os_registration_status,
    register_current_exe_in_hkcu, unregister_from_hkcu, ExternalLaunchRequest, LaunchArgs,
    OsRegistrationStatus, SingleInstanceGuard, SingleInstanceOutcome,
};
#[cfg(target_os = "windows")]
use os_integration::bring_hwnd_to_foreground;
use places::{AutocompleteFilters, ClearHistoryRange, OpenTabCandidate, PlacesStore};
use resources::{is_webview_playing_audio, measure_browser_ram, ResourceSnapshot};
use serde_json::{json, Value};
use site_info::{
    attach_webview2_permission_handler, build_site_permission_items, delete_webview2_cookie,
    delete_webview2_cookies_batch, extract_site_origin, get_webview2_cookies_for_url,
    get_webview2_non_default_permissions, inspect_tab_security, normalize_site_domain,
    set_webview2_permission_state, PermissionDecision, SiteCookieInfo, SiteInspectorSnapshot,
    SitePermissionKind, SitePermissionsStore, SiteSecurityInfo,
};
use state::{
    build_search_url, default_data_dir, is_internal_url, normalize_accent_mode,
    normalize_domain_pattern, normalize_home_url, normalize_newtab_greeting,
    normalize_newtab_wallpaper_color, normalize_newtab_wallpaper_gallery,
    normalize_newtab_wallpaper_preset, normalize_startup_urls, resolve_address,
    search_engine_display_name, step_zoom_percent, upgrade_url_https_if_needed, BrowserSettings,
    LayoutMode, NewTabTilesSource, NewTabWallpaperMode, SessionState, StateMutation, Tab,
    TabLoadState, ThemePreference, WorkspaceDisplayMode, BOOKMARKS_URL, DEFAULT_SEARCH_TEMPLATE,
    HISTORY_URL, NEWTAB_URL,
};
use webview_settings::{
    apply_profile_privacy_settings, apply_tab_webview_settings, apply_tab_zoom,
    attach_webview2_accelerator_handler, clear_webview2_browsing_data,
    inject_cookies_into_webview2, open_default_apps_settings, open_webview_devtools,
    print_webview, set_webview_muted, webview2_runtime_version, AcceleratorEvent, ExtShortcutMap,
};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, RwLock};
use std::time::{Duration, Instant};
use tao::{
    dpi::{LogicalSize, PhysicalPosition},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    window::{Theme as TaoTheme, Window, WindowBuilder, WindowId as TaoWindowId},
};
#[cfg(target_os = "windows")]
use tao::{
    dpi::PhysicalSize,
    platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows},
    window::Icon,
};
use wry::{
    dpi::{LogicalPosition as WryLogicalPosition, LogicalSize as WryLogicalSize},
    http::{header::CONTENT_TYPE, Response},
    NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder,
};

#[cfg(target_os = "windows")]
use wry::{MemoryUsageLevel, WebViewBuilderExtWindows, WebViewExtWindows};

const SHELL_HTML: &str = include_str!("ui/shell.html");
const APP_MENU_HTML: &str = include_str!("ui/app-menu.html");
const SITE_INFO_HTML: &str = include_str!("ui/site-info.html");
const LOGO_PNG: &[u8] = include_bytes!("../assets/chromanion-128.png");

const NEWTAB_WALLPAPER_MAX_BYTES: usize = 12 * 1024 * 1024;
const BUILTIN_WALLPAPERS: &[(&str, &[u8])] = &[
    ("alpine", include_bytes!("../assets/wallpapers/alpine.webp")),
    ("forest", include_bytes!("../assets/wallpapers/forest.webp")),
    ("dunes", include_bytes!("../assets/wallpapers/dunes.webp")),
    ("fjord", include_bytes!("../assets/wallpapers/fjord.webp")),
    ("cosmos", include_bytes!("../assets/wallpapers/cosmos.webp")),
    ("alabaster", include_bytes!("../assets/wallpapers/alabaster.webp")),
];
const NEWTAB_WALLPAPER_EXTS: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("webp", "image/webp"),
    ("gif", "image/gif"),
    ("avif", "image/avif"),
];

fn detect_wallpaper_image_format(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.len() < 12 || bytes.len() > NEWTAB_WALLPAPER_MAX_BYTES {
        return None;
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(("png", "image/png"));
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(("jpg", "image/jpeg"));
    }
    if &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(("webp", "image/webp"));
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(("gif", "image/gif"));
    }
    if &bytes[4..8] == b"ftyp" {
        let brand = &bytes[8..12];
        if brand == b"avif" || brand == b"avis" || brand == b"mif1" {
            return Some(("avif", "image/avif"));
        }
    }
    None
}

fn remove_custom_wallpaper_file(data_dir: &std::path::Path) {
    for (ext, _) in NEWTAB_WALLPAPER_EXTS {
        let p = data_dir.join(format!("newtab-wallpaper.{ext}"));
        if p.exists() {
            let _ = std::fs::remove_file(p);
        }
    }
}

fn save_custom_wallpaper_file(data_dir: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > NEWTAB_WALLPAPER_MAX_BYTES {
        return Err("Image trop volumineuse (maximum 12 Mo).".to_string());
    }
    let Some((ext, _)) = detect_wallpaper_image_format(bytes) else {
        return Err("Format d'image non pris en charge (PNG, JPG, WebP, GIF ou AVIF).".to_string());
    };
    std::fs::create_dir_all(data_dir)
        .map_err(|e| format!("Impossible de créer le dossier de profil : {e}"))?;
    let tmp = data_dir.join(format!("newtab-wallpaper.{ext}.tmp"));
    let target = data_dir.join(format!("newtab-wallpaper.{ext}"));
    std::fs::write(&tmp, bytes)
        .map_err(|e| format!("Échec d'écriture du fond d'écran : {e}"))?;
    remove_custom_wallpaper_file(data_dir);
    std::fs::rename(&tmp, &target).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Échec d'enregistrement du fond d'écran : {e}")
    })?;
    Ok(())
}

fn read_custom_wallpaper_file(data_dir: &std::path::Path) -> Option<(&'static str, Vec<u8>)> {
    for (ext, mime) in NEWTAB_WALLPAPER_EXTS {
        let p = data_dir.join(format!("newtab-wallpaper.{ext}"));
        if p.is_file() {
            if let Ok(bytes) = std::fs::read(&p) {
                if bytes.len() <= NEWTAB_WALLPAPER_MAX_BYTES && !bytes.is_empty() {
                    return Some((mime, bytes));
                }
            }
        }
    }
    None
}

fn has_custom_wallpaper_file(data_dir: &std::path::Path) -> bool {
    NEWTAB_WALLPAPER_EXTS
        .iter()
        .any(|(ext, _)| data_dir.join(format!("newtab-wallpaper.{ext}")).is_file())
}

#[cfg(target_os = "windows")]
const APP_ICON_RESOURCE_ID: u16 = 1;

#[cfg(target_os = "windows")]
fn load_windows_app_icons() -> (Option<Icon>, Option<Icon>) {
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
fn apply_windows_class_icons(window: &Window) {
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

const SIDEBAR_WIDTH: f64 = 256.0;
const SIDEBAR_COLLAPSED_WIDTH: f64 = 56.0;
const WORKSPACE_RAIL_WIDTH: f64 = 48.0;
const TOOLBAR_HEIGHT: f64 = 42.0;
const TOP_LAYOUT_CHROME_HEIGHT: f64 = 80.0;
const BOOKMARKS_BAR_HEIGHT: f64 = 30.0;
const POPUP_WIDTH: f64 = 380.0;
const POPUP_HEIGHT: f64 = 480.0;
const POPUP_MIN_WIDTH: f64 = 220.0;
const POPUP_MAX_WIDTH: f64 = 800.0;
const POPUP_MIN_HEIGHT: f64 = 120.0;
const POPUP_MAX_HEIGHT: f64 = 600.0;
const SIDE_PANEL_DEFAULT_WIDTH: f64 = 360.0;
const SIDE_PANEL_MIN_WIDTH: f64 = 260.0;
const SIDE_PANEL_MAX_WIDTH: f64 = 560.0;
const SIDE_PANEL_HEADER_HEIGHT: f64 = 36.0;
const EXT_AUTO_UPDATE_INTERVAL_SECS: u64 = 6 * 3600;
const EXT_AUTO_UPDATE_STARTUP_DELAY_SECS: u64 = 60;
const APP_MENU_WIDTH: f64 = 284.0;
const APP_MENU_DEFAULT_HEIGHT: f64 = 516.0;
const SITE_INFO_WIDTH: f64 = 386.0;
const SITE_INFO_DEFAULT_HEIGHT: f64 = 410.0;

#[cfg(target_os = "windows")]
fn bring_webview_to_top_rounded(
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
fn start_windows_nc_drag(window: &Window, hit_test: u32) {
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
fn open_windows_system_menu(window: &Window) {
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
const WEBVIEW2_LIGHTWEIGHT_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,BackForwardCache,Translate,OptimizationHints,MediaRouter --disable-background-networking --renderer-process-limit=8";

const CONTENT_INIT_SCRIPT: &str = r#"
(() => {
  if (window.__chromanionHooked) return;
  window.__chromanionHooked = true;

  function post(payload) {
    const msg = JSON.stringify(payload);
    try {
      if (window.ipc && typeof window.ipc.postMessage === "function") {
        window.ipc.postMessage(msg);
        return true;
      }
      if (window.chrome && window.chrome.webview && typeof window.chrome.webview.postMessage === "function") {
        window.chrome.webview.postMessage(msg);
        return true;
      }
    } catch (_) {}
    return false;
  }

  function extractAnchorHref(el) {
    if (!el || el.nodeType !== 1) return null;
    const tag = (el.tagName || "").toLowerCase();
    if (tag !== "a" && tag !== "area") return null;
    if (el.hasAttribute && el.hasAttribute("download")) return null;
    let raw = null;
    if (typeof el.href === "string") {
      raw = el.href;
    } else if (el.href && typeof el.href.baseVal === "string") {
      raw = el.href.baseVal;
    } else if (el.getAttribute) {
      raw = el.getAttribute("href") || el.getAttribute("xlink:href");
    }
    if (!raw) return null;
    const trimmed = raw.trim();
    if (!trimmed || /^(javascript|mailto|tel|data|blob):/i.test(trimmed)) return null;
    try {
      const resolved = new URL(trimmed, document.baseURI).href;
      if (/^https?:/i.test(resolved)) return resolved;
    } catch (_) {}
    return null;
  }

  function findLinkHref(e) {
    if (typeof e.composedPath === "function") {
      const path = e.composedPath();
      for (let i = 0; i < path.length; i++) {
        const href = extractAnchorHref(path[i]);
        if (href) return href;
      }
    }
    let el = e.target;
    while (el && el !== document) {
      const href = extractAnchorHref(el);
      if (href) return href;
      el = el.parentElement || (el.getRootNode && el.getRootNode().host) || null;
    }
    return null;
  }

  // Prevent autoscroll on middle-click over links so auxclick opens a tab cleanly like Chrome
  document.addEventListener("mousedown", (e) => {
    if (e.button === 1 && findLinkHref(e)) {
      e.preventDefault();
    }
  }, true);

  // Chrome click modifiers on links:
  // Ctrl+click -> background tab (Deferred)
  // Ctrl+Shift+click -> foreground tab
  // Shift+click -> new window
  document.addEventListener("click", (e) => {
    if (e.button !== 0 || e.altKey) return;
    const hasCtrl = !!(e.ctrlKey || e.metaKey);
    const hasShift = !!e.shiftKey;
    if (!hasCtrl && !hasShift) return;
    const href = findLinkHref(e);
    if (!href) return;
    const disposition = hasCtrl
      ? (hasShift ? "foreground_tab" : "background_tab")
      : "new_window";
    if (post({ cmd: "open_link", url: href, disposition })) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  }, true);

  // Middle-click -> background tab (Deferred); Shift+Middle-click -> foreground tab
  document.addEventListener("auxclick", (e) => {
    if (e.button !== 1) return;
    const href = findLinkHref(e);
    if (!href) return;
    const disposition = e.shiftKey ? "foreground_tab" : "background_tab";
    if (post({ cmd: "open_link", url: href, disposition })) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  }, true);

  // Hardware mouse Back / Forward side buttons (XButton1 / XButton2)
  window.addEventListener("mouseup", (e) => {
    if (e.button === 3) {
      e.preventDefault();
      post({ cmd: "shortcut", action: "back" });
    } else if (e.button === 4) {
      e.preventDefault();
      post({ cmd: "shortcut", action: "forward" });
    }
  }, true);

  // Bubble-phase Ctrl+K / Ctrl+E (focus omnibox for search, only when the website did not capture it)
  window.addEventListener("keydown", (e) => {
    if (e.defaultPrevented) return;
    if (e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) {
      const k = (e.key || "").toLowerCase();
      if (k === "k" || k === "e") {
        e.preventDefault();
        post({ cmd: "shortcut", action: "focus_omnibox_search" });
      }
    }
  }, false);

  // Non-Windows fallback (on Windows, native WebView2 AcceleratorKeyPressed handles browser shortcuts)
  if (!/Windows/i.test(navigator.userAgent || "")) {
    window.addEventListener("keydown", (e) => {
      if (e.ctrlKey && e.altKey) return;
      if (e.key === "Escape") { post({ cmd: "shortcut", action: "escape" }); return; }
      if (e.key === "F11" && !e.ctrlKey && !e.altKey && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "toggle_fullscreen" }); return; }
      if (e.key === "F12" && !e.ctrlKey && !e.altKey && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "open_devtools" }); return; }
      if (e.key === "F5") { e.preventDefault(); post({ cmd: "shortcut", action: (e.ctrlKey || e.shiftKey) ? "hard_reload" : "reload" }); return; }
      if (e.key === "F6" && !e.ctrlKey && !e.altKey && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "focus_omnibox" }); return; }
      if (e.ctrlKey && e.shiftKey && !e.altKey) {
        const k = (e.key || "").toLowerCase();
        if (k === "n") { e.preventDefault(); post({ cmd: "shortcut", action: "new_private_window" }); return; }
        if (k === "w") { e.preventDefault(); post({ cmd: "shortcut", action: "close_window" }); return; }
        if (k === "t") { e.preventDefault(); post({ cmd: "shortcut", action: "reopen_closed_tab" }); return; }
        if (k === "a") { e.preventDefault(); post({ cmd: "shortcut", action: "tab_search" }); return; }
        if (k === "r") { e.preventDefault(); post({ cmd: "shortcut", action: "hard_reload" }); return; }
        if (k === "i" || k === "j" || k === "c") { e.preventDefault(); post({ cmd: "shortcut", action: "open_devtools" }); return; }
        if (k === "y") { e.preventDefault(); post({ cmd: "shortcut", action: "ext_open_popup" }); return; }
        if (k === "l") { e.preventDefault(); post({ cmd: "shortcut", action: "ext_autofill_login" }); return; }
        if (k === "o") { e.preventDefault(); post({ cmd: "shortcut", action: "open_bookmarks" }); return; }
        if (k === "b") { e.preventDefault(); post({ cmd: "shortcut", action: "toggle_bookmarks_bar" }); return; }
        if (e.key === "Delete") { e.preventDefault(); post({ cmd: "shortcut", action: "open_clear_browsing_data" }); return; }
        if (e.key === "PageUp") { e.preventDefault(); post({ cmd: "shortcut", action: "move_tab_prev" }); return; }
        if (e.key === "PageDown") { e.preventDefault(); post({ cmd: "shortcut", action: "move_tab_next" }); return; }
      }
      if (e.ctrlKey && !e.altKey) {
        const k = (e.key || "").toLowerCase();
        if (k === "n" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "new_window" }); return; }
        if (k === "t" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "new_tab" }); return; }
        if ((k === "w" || e.key === "F4") && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "close_tab" }); return; }
        if (k === "l" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "focus_omnibox" }); return; }
        if (k === "r" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "reload" }); return; }
        if (k === "b" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "toggle_sidebar" }); return; }
        if (k === "d" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "bookmark_current" }); return; }
        if (k === "h" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "open_history" }); return; }
        if (k === "j" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "open_downloads" }); return; }
        if (k === "m" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "toggle_mute_tab" }); return; }
        if (k === "p" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "print_page" }); return; }
        if (k === "u" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "view_source" }); return; }
        if (e.key === "+" || e.key === "=" || e.code === "NumpadAdd") { e.preventDefault(); post({ cmd: "shortcut", action: "zoom_in" }); return; }
        if (e.key === "-" || e.key === "_" || e.code === "NumpadSubtract") { e.preventDefault(); post({ cmd: "shortcut", action: "zoom_out" }); return; }
        if (e.key === "0" || e.code === "Digit0" || e.code === "Numpad0") { e.preventDefault(); post({ cmd: "shortcut", action: "zoom_reset" }); return; }
        if (e.key === "," && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "open_settings" }); return; }
        if (e.key === "Tab") { e.preventDefault(); post({ cmd: "shortcut", action: e.shiftKey ? "prev_tab" : "next_tab" }); return; }
        if (e.key === "PageDown" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "next_tab" }); return; }
        if (e.key === "PageUp" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "prev_tab" }); return; }
        const dm = /^(?:Digit|Numpad)([1-9])$/.exec(e.code || "");
        const digit = dm ? dm[1] : (k >= "1" && k <= "9" ? k : null);
        if (digit && !e.shiftKey) {
          e.preventDefault();
          post({ cmd: "shortcut", action: digit === "9" ? "tab_last" : `tab_${digit}` });
          return;
        }
      }
      if (e.altKey && !e.ctrlKey && !e.shiftKey) {
        if (e.key === "ArrowLeft") { e.preventDefault(); post({ cmd: "shortcut", action: "back" }); return; }
        if (e.key === "ArrowRight") { e.preventDefault(); post({ cmd: "shortcut", action: "forward" }); return; }
        if (e.key === "Home") { e.preventDefault(); post({ cmd: "shortcut", action: "go_home" }); return; }
        if ((e.key || "").toLowerCase() === "d") { e.preventDefault(); post({ cmd: "shortcut", action: "focus_omnibox" }); return; }
      }
    }, true);
  }

  // Native in-page Chrome Web Store integration:
  // Replaces Google's disabled "Add to Chrome" / "Ajouter à Google Chrome" button with a
  // live "Ajouter à Chromanion" / "Supprimer de Chromanion" CTA and syncs SPA navigations.
  const isCwsHost =
    window === window.top &&
    (location.hostname === "chromewebstore.google.com" ||
      (location.hostname === "chrome.google.com" && location.pathname.startsWith("/webstore")));

  if (isCwsHost) {
    const storeState = {
      installedIds: new Set(),
      installingIds: new Set(),
      errors: {},
      isPrivate: false,
      synced: false,
    };

    const INSTALL_BTN_RE =
      /^(?:ajouter\s+[àa]\s+(?:google\s+)?chrome|supprimer\s+de\s+(?:google\s+)?chrome|add\s+to\s+(?:google\s+)?chrome|remove\s+from\s+(?:google\s+)?chrome|a[ñn]adir\s+a\s+(?:google\s+)?chrome|eliminar\s+de\s+(?:google\s+)?chrome|zu\s+chrome\s+hinzuf[üu]gen|aus\s+chrome\s+entfernen|hinzuf[üu]gen|aggiungi\s+a\s+(?:google\s+)?chrome|rimuovi\s+da\s+(?:google\s+)?chrome|adicionar\s+ao\s+(?:google\s+)?chrome|remover\s+do\s+(?:google\s+)?chrome|toevoegen\s+aan\s+chrome|dodaj\s+do\s+chrome|добавить\s+в\s+chrome|chrome\s*に追加|chrome에\s*추가)$/i;

    const SWITCH_BANNER_RE =
      /(?:passez\s+[àa]\s+(?:google\s+)?chrome|switch\s+to\s+(?:google\s+)?chrome|t[ée]l[ée]charger\s+(?:google\s+)?chrome|download\s+(?:google\s+)?chrome|pour\s+installer\s+des\s+extensions|to\s+install\s+extensions|use\s+chrome\s+to\s+install)/i;

    function normText(str) {
      return (str || "").replace(/\s+/g, " ").trim();
    }

    function getListingIdFromUrl(href) {
      try {
        const u = new URL(href || location.href);
        const path = u.pathname || "";
        if (!/\/detail\//i.test(path)) return null;
        const segs = path.split("/").filter(Boolean);
        for (let i = segs.length - 1; i >= 0; i--) {
          if (/^[a-p]{32}$/i.test(segs[i])) return segs[i].toLowerCase();
        }
      } catch (_) {}
      return null;
    }

    function isEnglishPage() {
      const lang = (document.documentElement && document.documentElement.lang || "").toLowerCase();
      return lang.startsWith("en");
    }

    function isDarkPage() {
      try {
        const bg = getComputedStyle(document.body || document.documentElement).backgroundColor || "";
        const m = bg.match(/rgba?\(\s*(\d+)[,\s]+(\d+)[,\s]+(\d+)(?:[,\s/]+([\d.]+))?/i);
        if (m) {
          const alpha = m[4] !== undefined ? parseFloat(m[4]) : 1;
          if (alpha > 0.1) {
            const lum = 0.299 * (+m[1]) + 0.587 * (+m[2]) + 0.114 * (+m[3]);
            return lum < 128;
          }
        }
      } catch (_) {}
      return !!(window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches);
    }

    function ensureStoreStyles() {
      if (document.getElementById("chromanion-cws-style")) return;
      const root = document.head || document.documentElement;
      if (!root) return;
      const style = document.createElement("style");
      style.id = "chromanion-cws-style";
      const existingNonce = document.querySelector("style[nonce], script[nonce]");
      if (existingNonce && existingNonce.nonce) {
        style.setAttribute("nonce", existingNonce.nonce);
      }
      style.textContent = `
        .chromanion-cws-wrap {
          display: inline-flex;
          flex-direction: column;
          align-items: flex-start;
          gap: 6px;
          vertical-align: middle;
          --chr-btn-bg: #0b57d0;
          --chr-btn-bg-hover: #0a4ec0;
          --chr-btn-bg-active: #0842a0;
          --chr-btn-fg: #ffffff;
          --chr-btn-shadow: 0 1px 2px rgba(0, 0, 0, 0.18);
          --chr-btn-shadow-hover: 0 2px 6px rgba(11, 87, 208, 0.34);
          --chr-rm-bg: #eef3fc;
          --chr-rm-fg: #0b57d0;
          --chr-rm-border: #c2d7fa;
          --chr-rm-hover-bg: #fce8e6;
          --chr-rm-hover-fg: #b3261e;
          --chr-rm-hover-border: #f2b8b5;
          --chr-dis-bg: rgba(31, 31, 31, 0.10);
          --chr-dis-fg: rgba(31, 31, 31, 0.52);
          --chr-err-fg: #b3261e;
        }
        .chromanion-cws-wrap[data-chromanion-cws-dark="1"] {
          --chr-btn-bg: #a8c7fa;
          --chr-btn-bg-hover: #bad3fb;
          --chr-btn-bg-active: #93b8f6;
          --chr-btn-fg: #062e6f;
          --chr-btn-shadow: 0 1px 3px rgba(0, 0, 0, 0.36);
          --chr-btn-shadow-hover: 0 2px 8px rgba(168, 199, 250, 0.28);
          --chr-rm-bg: rgba(168, 199, 250, 0.12);
          --chr-rm-fg: #a8c7fa;
          --chr-rm-border: rgba(168, 199, 250, 0.34);
          --chr-rm-hover-bg: rgba(242, 184, 181, 0.16);
          --chr-rm-hover-fg: #f2b8b5;
          --chr-rm-hover-border: rgba(242, 184, 181, 0.45);
          --chr-dis-bg: rgba(227, 227, 227, 0.12);
          --chr-dis-fg: rgba(227, 227, 227, 0.55);
          --chr-err-fg: #f2b8b5;
        }
        .chromanion-cws-btn {
          appearance: none;
          border: 1px solid transparent;
          outline: none;
          display: inline-flex;
          align-items: center;
          justify-content: center;
          gap: 8px;
          min-height: 44px;
          padding: 0 22px;
          border-radius: 9999px;
          font-family: "Google Sans", "Segoe UI Variable Text", "Segoe UI", Roboto, Arial, sans-serif;
          font-size: 14px;
          font-weight: 500;
          letter-spacing: 0.01em;
          line-height: 1.2;
          white-space: nowrap;
          cursor: pointer;
          user-select: none;
          background: var(--chr-btn-bg);
          color: var(--chr-btn-fg);
          box-shadow: var(--chr-btn-shadow);
          transition: background-color 140ms ease, color 140ms ease, border-color 140ms ease, box-shadow 140ms ease, transform 100ms ease, opacity 140ms ease;
        }
        .chromanion-cws-btn:hover:not(:disabled) {
          background: var(--chr-btn-bg-hover);
          box-shadow: var(--chr-btn-shadow-hover);
        }
        .chromanion-cws-btn:active:not(:disabled) {
          background: var(--chr-btn-bg-active);
          transform: scale(0.985);
        }
        .chromanion-cws-btn:focus-visible {
          outline: 2px solid var(--chr-btn-bg);
          outline-offset: 2px;
        }
        .chromanion-cws-btn[data-state="installed"] {
          background: var(--chr-rm-bg);
          color: var(--chr-rm-fg);
          border-color: var(--chr-rm-border);
          box-shadow: none;
        }
        .chromanion-cws-btn[data-state="installed"]:hover:not(:disabled) {
          background: var(--chr-rm-hover-bg);
          color: var(--chr-rm-hover-fg);
          border-color: var(--chr-rm-hover-border);
          box-shadow: none;
        }
        .chromanion-cws-btn[data-state="installing"] {
          opacity: 0.86;
          cursor: progress;
        }
        .chromanion-cws-btn[data-state="private"],
        .chromanion-cws-btn:disabled:not([data-state="installing"]) {
          background: var(--chr-dis-bg);
          color: var(--chr-dis-fg);
          box-shadow: none;
          cursor: not-allowed;
        }
        .chromanion-cws-spinner {
          width: 15px;
          height: 15px;
          border-radius: 50%;
          border: 2px solid currentColor;
          border-right-color: transparent;
          display: inline-block;
          flex-shrink: 0;
          animation: chromanionCwsSpin 0.72s linear infinite;
        }
        @keyframes chromanionCwsSpin {
          to { transform: rotate(360deg); }
        }
        .chromanion-cws-icon {
          width: 16px;
          height: 16px;
          flex-shrink: 0;
          display: inline-block;
        }
        .chromanion-cws-error {
          font-family: "Segoe UI Variable Text", "Segoe UI", Roboto, Arial, sans-serif;
          font-size: 12px;
          line-height: 1.35;
          color: var(--chr-err-fg);
          max-width: 340px;
        }
      `;
      root.appendChild(style);
    }

    function createSvgIcon(paths, strokeWidth) {
      const ns = "http://www.w3.org/2000/svg";
      const svg = document.createElementNS(ns, "svg");
      svg.setAttribute("class", "chromanion-cws-icon");
      svg.setAttribute("viewBox", "0 0 24 24");
      svg.setAttribute("fill", "none");
      svg.setAttribute("stroke", "currentColor");
      svg.setAttribute("stroke-width", String(strokeWidth || 2));
      svg.setAttribute("stroke-linecap", "round");
      svg.setAttribute("stroke-linejoin", "round");
      svg.setAttribute("aria-hidden", "true");
      for (const spec of paths) {
        const el = document.createElementNS(ns, spec.tag);
        for (const [k, v] of Object.entries(spec.attrs)) {
          el.setAttribute(k, v);
        }
        svg.appendChild(el);
      }
      return svg;
    }

    function createIconNode(kind) {
      if (kind === "spinner") {
        const span = document.createElement("span");
        span.className = "chromanion-cws-spinner";
        span.setAttribute("aria-hidden", "true");
        return span;
      }
      if (kind === "remove") {
        return createSvgIcon([
          { tag: "polyline", attrs: { points: "3 6 5 6 21 6" } },
          { tag: "path", attrs: { d: "M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6" } },
          { tag: "path", attrs: { d: "M10 11v6" } },
          { tag: "path", attrs: { d: "M14 11v6" } },
        ], 2);
      }
      if (kind === "private") {
        return createSvgIcon([
          { tag: "path", attrs: { d: "M12 2 4 5v6c0 5.5 3.4 9.7 8 11 4.6-1.3 8-5.5 8-11V5l-8-3Z" } },
        ], 2);
      }
      return createSvgIcon([
        { tag: "path", attrs: { d: "M12 5v14" } },
        { tag: "path", attrs: { d: "M5 12h14" } },
      ], 2.2);
    }

    function hideSwitchBanner(el) {
      if (!el || el.nodeType !== 1) return;
      if (el.dataset.chromanionHiddenBanner === "1") return;
      const txt = normText(el.textContent);
      if (!txt || txt.length > 320) return;
      if (SWITCH_BANNER_RE.test(txt)) {
        el.dataset.chromanionHiddenBanner = "1";
        el.style.setProperty("display", "none", "important");
      }
    }

    function findNativeInstallButtons() {
      const scope = document.querySelector("main, [role='main']") || document.body;
      if (!scope) return [];
      const found = [];
      const buttons = scope.querySelectorAll("button:not([data-chromanion-store-btn])");
      for (const btn of buttons) {
        const text = normText(btn.textContent);
        const aria = normText(btn.getAttribute("aria-label"));
        const matchesText = INSTALL_BTN_RE.test(text) || INSTALL_BTN_RE.test(aria);
        const inActionSlot = !!(btn.closest(".OdjmDb, .kgmDH") && (btn.hasAttribute("aria-describedby") || /chrome/i.test(text)));
        if (matchesText || inActionSlot) {
          found.push(btn);
        }
      }
      return found;
    }

    function updateInjectedButton(wrap, extId) {
      const btn = wrap.querySelector("button[data-chromanion-store-btn]");
      const errEl = wrap.querySelector(".chromanion-cws-error");
      if (!btn) return;
      const en = isEnglishPage();
      const dark = isDarkPage();
      wrap.dataset.chromanionCwsDark = dark ? "1" : "0";
      btn.dataset.extId = extId;

      const isPrivate = !!storeState.isPrivate;
      const isInstalling = storeState.installingIds.has(extId);
      const isInstalled = storeState.installedIds.has(extId);
      const errMsg = storeState.errors && storeState.errors[extId];

      let nextState = "install";
      let label = en ? "Add to Chromanion" : "Ajouter à Chromanion";
      let icon = "add";
      let disabled = false;

      if (isPrivate) {
        nextState = "private";
        label = en ? "Unavailable in Private mode" : "Indisponible en mode privé";
        icon = "private";
        disabled = true;
      } else if (isInstalling) {
        nextState = "installing";
        label = en ? "Installing…" : "Installation…";
        icon = "spinner";
        disabled = true;
      } else if (isInstalled) {
        nextState = "installed";
        label = en ? "Remove from Chromanion" : "Supprimer de Chromanion";
        icon = "remove";
        disabled = false;
      }

      if (btn.dataset.state !== nextState || btn.dataset.label !== label || btn.disabled !== disabled) {
        btn.dataset.state = nextState;
        btn.dataset.label = label;
        btn.disabled = disabled;
        const labelSpan = document.createElement("span");
        labelSpan.textContent = label;
        btn.replaceChildren(createIconNode(icon), labelSpan);
        btn.title =
          nextState === "private"
            ? (en ? "Switch to a normal window to install extensions" : "Ouvrez une fenêtre normale pour installer des extensions")
            : label;
      }

      if (errEl) {
        if (errMsg && !isInstalling && !isInstalled) {
          errEl.textContent = errMsg;
          errEl.style.display = "block";
        } else {
          errEl.textContent = "";
          errEl.style.display = "none";
        }
      }
    }

    function enhanceStorePage() {
      if (!document.body) return;
      ensureStoreStyles();

      // Hide Google's "Switch to Chrome to install extensions" notices cleanly
      document.querySelectorAll(".gSrP5d, [role='alert'], [role='status']").forEach(hideSwitchBanner);

      const extId = getListingIdFromUrl(location.href);
      if (!extId) {
        document.querySelectorAll("[data-chromanion-store-wrap]").forEach((el) => el.remove());
        return;
      }

      const nativeBtns = findNativeInstallButtons();
      document.querySelectorAll("[data-chromanion-store-wrap='1']").forEach((wrap) => {
        const prev = wrap.previousElementSibling;
        if (!prev || prev.dataset.chromanionOrig !== "1") {
          wrap.remove();
        }
      });
      for (const origBtn of nativeBtns) {
        const descIds = (origBtn.getAttribute("aria-describedby") || "").split(/\s+/).filter(Boolean);
        for (const id of descIds) {
          hideSwitchBanner(document.getElementById(id));
        }
        origBtn.style.setProperty("display", "none", "important");
        origBtn.dataset.chromanionOrig = "1";

        const parent = origBtn.parentElement;
        if (!parent) continue;
        let wrap = parent.querySelector(":scope > [data-chromanion-store-wrap='1']");
        if (!wrap) {
          wrap = document.createElement("div");
          wrap.className = "chromanion-cws-wrap";
          wrap.setAttribute("data-chromanion-store-wrap", "1");

          const btn = document.createElement("button");
          btn.type = "button";
          btn.className = "chromanion-cws-btn";
          btn.setAttribute("data-chromanion-store-btn", "1");
          btn.addEventListener("click", (e) => {
            e.preventDefault();
            e.stopPropagation();
            const currentId = btn.dataset.extId || getListingIdFromUrl(location.href);
            if (!currentId || storeState.isPrivate) return;
            if (storeState.installingIds.has(currentId)) return;
            if (storeState.installedIds.has(currentId)) {
              post({ cmd: "store_remove", ext_id: currentId });
            } else {
              storeState.installingIds.add(currentId);
              if (storeState.errors) delete storeState.errors[currentId];
              updateAllInjectedButtons(currentId);
              post({ cmd: "store_install", ext_id: currentId });
            }
          });

          const errEl = document.createElement("div");
          errEl.className = "chromanion-cws-error";
          errEl.style.display = "none";

          wrap.appendChild(btn);
          wrap.appendChild(errEl);
          origBtn.insertAdjacentElement("afterend", wrap);
        }
        updateInjectedButton(wrap, extId);
      }
    }

    function updateAllInjectedButtons(extId) {
      if (!extId) return;
      document.querySelectorAll("[data-chromanion-store-wrap='1']").forEach((wrap) => {
        updateInjectedButton(wrap, extId);
      });
    }

    window.__chromanionStoreSync = function (payload) {
      if (!payload || typeof payload !== "object") return;
      storeState.installedIds = new Set(Array.isArray(payload.installedIds) ? payload.installedIds : []);
      storeState.installingIds = new Set(Array.isArray(payload.installingIds) ? payload.installingIds : []);
      storeState.errors = payload.errors && typeof payload.errors === "object" ? payload.errors : {};
      storeState.isPrivate = !!payload.isPrivate;
      storeState.synced = true;
      enhanceStorePage();
    };

    let lastHref = "";
    let enhanceTimer = null;
    function scheduleEnhance() {
      if (enhanceTimer) return;
      enhanceTimer = setTimeout(() => {
        enhanceTimer = null;
        enhanceStorePage();
      }, 40);
    }

    function notifyStoreUrl(force) {
      const href = location.href;
      if (!force && href === lastHref) return;
      lastHref = href;
      post({ cmd: "store_sync", url: href });
      scheduleEnhance();
    }

    const origPushState = history.pushState;
    if (typeof origPushState === "function") {
      history.pushState = function () {
        const res = origPushState.apply(this, arguments);
        notifyStoreUrl(false);
        return res;
      };
    }
    const origReplaceState = history.replaceState;
    if (typeof origReplaceState === "function") {
      history.replaceState = function () {
        const res = origReplaceState.apply(this, arguments);
        notifyStoreUrl(false);
        return res;
      };
    }
    let observerStarted = false;
    function startObserver() {
      if (observerStarted || !document.documentElement) return;
      observerStarted = true;
      const obs = new MutationObserver(() => {
        if (location.href !== lastHref) {
          notifyStoreUrl(false);
        } else {
          scheduleEnhance();
        }
      });
      obs.observe(document.documentElement, { childList: true, subtree: true });
    }

    window.addEventListener("popstate", () => notifyStoreUrl(false));
    window.addEventListener("DOMContentLoaded", () => {
      startObserver();
      notifyStoreUrl(true);
    });
    window.addEventListener("load", () => {
      startObserver();
      notifyStoreUrl(true);
    });
    if (window.matchMedia) {
      try {
        window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", scheduleEnhance);
      } catch (_) {}
    }
    if (document.readyState !== "loading") {
      startObserver();
      notifyStoreUrl(true);
    }
  }
})();
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinkDisposition {
    Default,
    BackgroundTab,
    ForegroundTab,
    NewWindow,
}

#[cfg(target_os = "windows")]
fn current_link_modifier_disposition() -> (LinkDisposition, bool) {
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
fn current_link_modifier_disposition() -> (LinkDisposition, bool) {
    (LinkDisposition::Default, false)
}

#[derive(Debug)]
enum UserEvent {
    UiMessage {
        win_id: u64,
        body: String,
    },
    ContentMessage {
        tab_id: u64,
        body: String,
    },
    TabAccelerator {
        tab_id: u64,
        event: AcceleratorEvent,
    },
    ContextMenuAction {
        tab_id: u64,
        action: ContextMenuAction,
    },
    WindowAccelerator {
        win_id: u64,
        event: AcceleratorEvent,
    },
    TabTitleChanged {
        tab_id: u64,
        title: String,
    },
    TabFaviconChanged {
        tab_id: u64,
        favicon_uri: String,
        png_bytes: Vec<u8>,
    },
    SiteFaviconFetched {
        origins: Vec<String>,
        favicon_uri: String,
        bytes: Vec<u8>,
    },
    SiteFaviconBatchDone {
        fetched: usize,
        announce: bool,
    },
    TabNavigation {
        tab_id: u64,
        url: String,
    },
    TabPageLoad {
        tab_id: u64,
        started: bool,
        url: String,
    },
    TabNewWindow {
        source_tab_id: u64,
        url: String,
        disposition: LinkDisposition,
        user_modifier: bool,
    },
    PopupNewWindow {
        win_id: u64,
        url: String,
    },
    SidePanelNewWindow {
        win_id: u64,
        url: String,
    },
    ExtensionRpc {
        req: ExtensionRpcRequest,
        reply_tx: mpsc::Sender<ExtensionRpcResponse>,
    },
    ExtensionStaged {
        requested_id: Option<String>,
        result: Result<InstalledExtension, String>,
    },
    ExtensionLoadedInWebView2 {
        key: String,
        result: Result<(String, String), String>,
        from_install: bool,
    },
    ExtensionLoadedInPrivateWebView2 {
        key: String,
        result: Result<(String, String), String>,
    },
    ExtensionUpdatesChecked {
        manual: bool,
        checked: usize,
        result: Result<Vec<StoreUpdateOutcome>, String>,
    },
    DownloadEvent {
        is_private: bool,
        event: DownloadNativeEvent,
    },
    BrowsingDataCleared {
        summary: String,
    },
    BrowserProfilesScanned {
        win_id: u64,
        profiles: Vec<DetectedProfile>,
    },
    BrowserImportFinished {
        win_id: u64,
        profile: DetectedProfile,
        options: ImportOptions,
        extracted: ExtractedBrowserData,
    },
    ExternalLaunch(ExternalLaunchRequest),
    ExitClearComplete {
        win_id: u64,
    },
    SiteSecurityLoaded {
        win_id: u64,
        url: String,
        info: SiteSecurityInfo,
    },
    SiteCookiesLoaded {
        win_id: u64,
        url: String,
        cookies: Vec<SiteCookieInfo>,
    },
    SiteProfilePermissionsLoaded {
        win_id: u64,
        entries: Vec<(SitePermissionKind, String, PermissionDecision)>,
    },
    MemorySaverTick,
}

#[derive(Debug, Clone)]
struct ClosedTabRecord {
    url: String,
    title: String,
    closed_at: u64,
}

#[derive(Debug, Clone, Default)]
struct ActionTabOverride {
    badge_text: Option<String>,
    badge_color: Option<String>,
    title: Option<String>,
    popup: Option<String>,
    enabled: Option<bool>,
}

#[derive(Debug, Clone, Default)]
struct SidePanelTabOptions {
    path: Option<String>,
    enabled: Option<bool>,
}

#[derive(Debug, Clone, Default)]
struct SidePanelExtState {
    open_panel_on_action_click: bool,
    default_path: Option<String>,
    default_enabled: Option<bool>,
    tab_overrides: HashMap<u64, SidePanelTabOptions>,
}

struct SidePanelInstance {
    ext_key: String,
    url: String,
    width: f64,
    webview: WebView,
}

struct WindowInstance {
    tao_id: TaoWindowId,
    is_private: bool,
    window: Window,
    shell_webview: WebView,
    menu_webview: Option<WebView>,
    menu_open: bool,
    menu_height: f64,
    menu_opened_at: Option<Instant>,
    menu_blur_closed_at: Option<Instant>,
    site_info_webview: Option<WebView>,
    site_info_open: bool,
    site_info_height: f64,
    site_info_anchor_x: Option<f64>,
    site_info_anchor_y: Option<f64>,
    site_info_opened_at: Option<Instant>,
    site_info_blur_closed_at: Option<Instant>,
    site_info_security: Option<(String, SiteSecurityInfo)>,
    site_info_cookies: Option<(String, Vec<SiteCookieInfo>)>,
    site_info_cookies_loading: bool,
    site_info_profile_perms: Vec<(SitePermissionKind, String, PermissionDecision)>,
    site_info_status: Option<String>,
    private_site_permissions: Option<Arc<RwLock<SitePermissionsStore>>>,
    popup_webview: Option<(String, WebView)>,
    popup_size: (f64, f64),
    side_panel: Option<SidePanelInstance>,
    tab_webviews: HashMap<u64, WebView>,
    overlay_open: bool,
    window_focused: bool,
    window_minimized: bool,
    window_maximized: bool,
    window_fullscreen: bool,
    blocked_popup_url: Option<String>,
    /// Remains `false` if this window started minimized or unfocused (including background
    /// restored windows); zero tabs load in this window until it actually receives focus.
    has_ever_focused: bool,
}

impl WindowInstance {
    fn logical_window_size(&self) -> (f64, f64) {
        let phys = self.window.inner_size();
        let scale = self.window.scale_factor();
        let logical: LogicalSize<f64> = phys.to_logical(scale);
        (logical.width.max(320.0), logical.height.max(240.0))
    }

    fn full_window_rect(&self) -> Rect {
        let (w, h) = self.logical_window_size();
        Rect {
            position: WryLogicalPosition::new(0.0, 0.0).into(),
            size: WryLogicalSize::new(w, h).into(),
        }
    }

    fn content_area_geometry(&self, settings: &BrowserSettings) -> (f64, f64, f64, f64) {
        let (w, h) = self.logical_window_size();
        let sidebar_w = if settings.sidebar_collapsed {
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

    fn effective_side_panel_width(&self, settings: &BrowserSettings) -> f64 {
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

    fn content_rect(&self, settings: &BrowserSettings) -> Rect {
        let (x, y, cw, ch) = self.content_area_geometry(settings);
        let sp_w = self.effective_side_panel_width(settings);
        let effective_cw = (cw - sp_w).max(1.0);
        Rect {
            position: WryLogicalPosition::new(x, y).into(),
            size: WryLogicalSize::new(effective_cw, ch).into(),
        }
    }

    fn side_panel_rect(&self, settings: &BrowserSettings) -> Option<Rect> {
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

    fn popup_rect(&self, settings: &BrowserSettings) -> (Rect, f64, f64) {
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

    fn app_menu_rect(&self, settings: &BrowserSettings) -> (Rect, f64, f64) {
        let (w, h) = self.logical_window_size();
        let top_y = match settings.layout {
            LayoutMode::Top => 42.0,
            LayoutMode::Left | LayoutMode::Right => 44.0,
        };
        let mw = APP_MENU_WIDTH.min((w - 16.0).max(220.0));
        let mh = self
            .menu_height
            .clamp(200.0, (h - top_y - 12.0).max(200.0));
        let rect = Rect {
            position: WryLogicalPosition::new(8.0, top_y).into(),
            size: WryLogicalSize::new(mw, mh).into(),
        };
        (rect, mw, mh)
    }

    fn site_info_rect(&self, settings: &BrowserSettings) -> (Rect, f64, f64) {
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
}

struct BrowserRuntime {
    proxy: EventLoopProxy<UserEvent>,
    #[cfg(target_os = "windows")]
    app_icon_small: Option<Icon>,
    #[cfg(target_os = "windows")]
    app_icon_big: Option<Icon>,
    /// Single unified WebView2 context shared by ALL windows (normal & InPrivate),
    /// tabs, and extension popups (avoids spawning a second Chromium process tree!).
    web_context: WebContext,
    windows: HashMap<u64, WindowInstance>,
    tao_to_win: HashMap<TaoWindowId, u64>,
    last_focused_window_id: Option<u64>,
    session: SessionState,
    places: PlacesStore,
    session_path: PathBuf,
    bookmarks_path: PathBuf,
    history_path: PathBuf,
    site_permissions: Arc<RwLock<SitePermissionsStore>>,
    site_permissions_path: PathBuf,
    downloads: DownloadManager,
    downloads_path: PathBuf,
    download_dir_shared: Arc<RwLock<PathBuf>>,
    next_download_id: Arc<AtomicU64>,
    download_status: Option<String>,
    settings_status: Option<String>,
    newtab_wallpaper_version: u64,
    newtab_status: Option<String>,
    detected_profiles: Vec<DetectedProfile>,
    import_in_progress: bool,
    last_import_report: Option<ImportReport>,
    os_registration: OsRegistrationStatus,
    _single_instance_guard: Option<SingleInstanceGuard>,
    webview2_version: String,
    data_dir: PathBuf,
    system_dark: bool,
    auto_unloaded_count: usize,
    resources: ResourceSnapshot,
    bridge: ExtensionBridge,
    ext_manager: Arc<RwLock<ExtensionManager>>,
    favicons: Arc<RwLock<FaviconStore>>,
    ext_status: Option<String>,
    installing_extensions: HashSet<String>,
    ext_install_errors: HashMap<String, String>,
    extensions_loaded_in_wv2: bool,
    private_ext_wv2_ids: HashMap<String, String>,
    ext_update_checking: bool,
    startup_instant: Instant,
    recently_closed: VecDeque<ClosedTabRecord>,
    context_menus: HashMap<String, Vec<ExtContextMenuItem>>,
    context_menu_shared: Arc<RwLock<ContextMenuSharedState>>,
    ext_menu_icon_cache: RwLock<HashMap<String, Option<Vec<u8>>>>,
    ext_shortcuts: ExtShortcutMap,
    shortcut_capture_active: Arc<AtomicBool>,
    side_panel_states: HashMap<String, SidePanelExtState>,
    action_tab_overrides: HashMap<(String, u64), ActionTabOverride>,
    headless: bool,
}

impl BrowserRuntime {
    fn target_window_id(&self) -> Option<u64> {
        self.last_focused_window_id
            .filter(|id| self.windows.contains_key(id))
            .or_else(|| {
                if self.windows.contains_key(&self.session.active_window_id) {
                    Some(self.session.active_window_id)
                } else {
                    self.session
                        .windows
                        .iter()
                        .find(|w| !w.is_private && self.windows.contains_key(&w.id))
                        .or_else(|| {
                            self.session
                                .windows
                                .iter()
                                .find(|w| self.windows.contains_key(&w.id))
                        })
                        .map(|w| w.id)
                }
            })
    }

    fn any_normal_shell_webview(&self) -> Option<&WebView> {
        self.windows
            .values()
            .find(|w| !w.is_private)
            .map(|w| &w.shell_webview)
    }

    fn any_private_shell_webview(&self) -> Option<&WebView> {
        self.windows
            .values()
            .find(|w| w.is_private)
            .map(|w| &w.shell_webview)
    }

    fn rebuild_ext_shortcuts(&self) {
        let mut map = HashMap::new();
        if let Ok(mgr) = self.ext_manager.read() {
            for ext in &mgr.extensions {
                if !ext.enabled {
                    continue;
                }
                for cmd in &ext.commands {
                    let eff = cmd.effective_shortcut();
                    if let Some(chord) = parse_shortcut_chord(eff) {
                        map.entry(chord)
                            .or_insert_with(|| (ext.key.clone(), cmd.name.clone()));
                    }
                }
            }
        }
        if let Ok(mut guard) = self.ext_shortcuts.write() {
            *guard = map;
        }
    }

    fn sync_private_extensions_in_webview2(&mut self) {
        if self.any_private_shell_webview().is_none() {
            return;
        }
        let desired: Vec<(String, PathBuf)> = self
            .ext_manager
            .read()
            .map(|m| {
                m.extensions
                    .iter()
                    .filter(|e| e.enabled && e.allow_in_private)
                    .map(|e| (e.key.clone(), m.staged_dir(&e.key)))
                    .collect()
            })
            .unwrap_or_default();

        let desired_keys: HashSet<String> = desired.iter().map(|(k, _)| k.clone()).collect();

        // Remove any extension that was revoked or disabled from the InPrivate profile
        let to_remove: Vec<(String, String)> = self
            .private_ext_wv2_ids
            .iter()
            .filter(|(k, _)| !desired_keys.contains(*k))
            .map(|(k, id)| (k.clone(), id.clone()))
            .collect();
        for (k, wv2_id) in to_remove {
            if let Some(priv_shell_wv) = self.any_private_shell_webview() {
                let _ = remove_extension_from_webview2(priv_shell_wv, &wv2_id);
            }
            self.private_ext_wv2_ids.remove(&k);
            // Close private popup/side panel for revoked extension
            let priv_wids: Vec<u64> = self
                .windows
                .iter()
                .filter(|(_, w)| w.is_private)
                .map(|(&id, _)| id)
                .collect();
            for wid in priv_wids {
                if self
                    .windows
                    .get(&wid)
                    .and_then(|w| w.popup_webview.as_ref())
                    .map(|(pk, _)| pk == &k)
                    .unwrap_or(false)
                {
                    self.close_extension_popup(wid);
                }
                if self
                    .windows
                    .get(&wid)
                    .and_then(|w| w.side_panel.as_ref())
                    .map(|sp| sp.ext_key == k)
                    .unwrap_or(false)
                {
                    self.close_side_panel(wid);
                }
            }
        }

        // Add any allowed extension not yet loaded in the InPrivate profile
        let Some(priv_shell_wv) = self.any_private_shell_webview() else {
            return;
        };
        for (key, dir) in desired {
            if self.private_ext_wv2_ids.contains_key(&key) || !dir.join("manifest.json").exists() {
                continue;
            }
            let proxy = self.proxy.clone();
            let k_clone = key.clone();
            if let Err(err) = add_extension_to_webview2(priv_shell_wv, &dir, move |result| {
                let _ = proxy.send_event(UserEvent::ExtensionLoadedInPrivateWebView2 {
                    key: k_clone,
                    result,
                });
            }) {
                eprintln!("[chromanion] failed to load private extension {key}: {err}");
            }
        }
    }

    /// Spawns background favicon fetches for explicit user tile actions (never called at startup).
    fn spawn_fetch_site_favicons(&self, urls: Vec<String>, force: bool, announce: bool) {
        let mut to_fetch: Vec<String> = Vec::new();
        {
            let Ok(store) = self.favicons.read() else {
                return;
            };
            for raw in urls {
                let u = raw.trim();
                if !(u.starts_with("https://") || u.starts_with("http://")) {
                    continue;
                }
                if !force && store.lookup_key_for_url(u, false).is_some() {
                    continue;
                }
                if !to_fetch.iter().any(|existing| existing.eq_ignore_ascii_case(u)) {
                    to_fetch.push(u.to_string());
                    if to_fetch.len() >= 16 {
                        break;
                    }
                }
            }
        }
        if to_fetch.is_empty() {
            if announce {
                let _ = self.proxy.send_event(UserEvent::SiteFaviconBatchDone {
                    fetched: 0,
                    announce: true,
                });
            }
            return;
        }
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let mut fetched = 0usize;
            for url in to_fetch {
                if let Some((origins, favicon_uri, bytes)) = fetch_favicon_for_url(&url) {
                    fetched += 1;
                    let _ = proxy.send_event(UserEvent::SiteFaviconFetched {
                        origins,
                        favicon_uri,
                        bytes,
                    });
                }
            }
            let _ = proxy.send_event(UserEvent::SiteFaviconBatchDone { fetched, announce });
        });
    }

    fn effective_tao_theme(&self, is_private: bool) -> TaoTheme {
        if is_private {
            return TaoTheme::Dark;
        }
        match self.session.settings.theme {
            ThemePreference::System => {
                if self.system_dark {
                    TaoTheme::Dark
                } else {
                    TaoTheme::Light
                }
            }
            ThemePreference::Dark => TaoTheme::Dark,
            ThemePreference::Light => TaoTheme::Light,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn create_shell_webview(
        web_context: &mut WebContext,
        window: &Window,
        win_id: u64,
        is_private: bool,
        is_dark: bool,
        focused: bool,
        proxy: EventLoopProxy<UserEvent>,
        ext_manager: Arc<RwLock<ExtensionManager>>,
        favicons: Arc<RwLock<FaviconStore>>,
        ext_shortcuts: ExtShortcutMap,
        shortcut_capture_active: Arc<AtomicBool>,
        data_dir: PathBuf,
    ) -> wry::Result<WebView> {
        let shell_rect = {
            let phys = window.inner_size();
            let logical: LogicalSize<f64> = phys.to_logical(window.scale_factor());
            Rect {
                position: WryLogicalPosition::new(0.0, 0.0).into(),
                size: WryLogicalSize::new(logical.width.max(320.0), logical.height.max(240.0))
                    .into(),
            }
        };

        let shell_url = if cfg!(target_os = "windows") {
            "http://chromanion-ui.localhost/index.html"
        } else {
            "chromanion-ui://localhost/index.html"
        };

        let bg_rgba = if is_private {
            (17, 16, 23, 255)
        } else if is_dark {
            (17, 18, 21, 255)
        } else {
            (244, 244, 246, 255)
        };

        let accel_proxy = proxy.clone();
        let shell_builder = WebViewBuilder::new_with_web_context(web_context)
            .with_incognito(is_private)
            .with_background_color(bg_rgba)
            .with_focused(focused)
            .with_custom_protocol("chromanion-ui".into(), move |_id, req| {
                let path = req.uri().path();
                if path == "/logo.png" {
                    Response::builder()
                        .header(CONTENT_TYPE, "image/png")
                        .body(Cow::Borrowed(LOGO_PNG))
                        .unwrap()
                } else if let Some(wp_id) = path
                    .strip_prefix("/wallpapers/")
                    .and_then(|s| s.strip_suffix(".webp"))
                {
                    if is_private {
                        Response::builder()
                            .status(404)
                            .body(Cow::Borrowed(&[] as &[u8]))
                            .unwrap()
                    } else if let Some((_, bytes)) =
                        BUILTIN_WALLPAPERS.iter().find(|(id, _)| *id == wp_id)
                    {
                        Response::builder()
                            .header(CONTENT_TYPE, "image/webp")
                            .header("Cache-Control", "public, max-age=31536000, immutable")
                            .body(Cow::Borrowed(*bytes))
                            .unwrap()
                    } else {
                        Response::builder()
                            .status(404)
                            .body(Cow::Borrowed(&[] as &[u8]))
                            .unwrap()
                    }
                } else if path == "/newtab-wallpaper" {
                    if is_private {
                        Response::builder()
                            .status(404)
                            .body(Cow::Borrowed(&[] as &[u8]))
                            .unwrap()
                    } else if let Some((mime, bytes)) = read_custom_wallpaper_file(&data_dir) {
                        Response::builder()
                            .header(CONTENT_TYPE, mime)
                            .header("Cache-Control", "private, max-age=3600")
                            .body(Cow::Owned(bytes))
                            .unwrap()
                    } else {
                        Response::builder()
                            .status(404)
                            .body(Cow::Borrowed(&[] as &[u8]))
                            .unwrap()
                    }
                } else if let Some(fav_key) = path.strip_prefix("/favicon/") {
                    let fav_opt = favicons
                        .read()
                        .ok()
                        .and_then(|store| store.read_favicon(fav_key, is_private));
                    if let Some((mime, bytes)) = fav_opt {
                        Response::builder()
                            .header(CONTENT_TYPE, mime)
                            .header("Cache-Control", "public, max-age=86400")
                            .body(Cow::Owned(bytes))
                            .unwrap()
                    } else {
                        Response::builder()
                            .status(404)
                            .body(Cow::Borrowed(&[] as &[u8]))
                            .unwrap()
                    }
                } else if let Some(ext_key) = path.strip_prefix("/ext-icon/") {
                    let bytes_opt = ext_manager
                        .read()
                        .ok()
                        .and_then(|m| m.read_icon_bytes(ext_key));
                    if let Some((mime, bytes)) = bytes_opt {
                        Response::builder()
                            .header(CONTENT_TYPE, mime)
                            .body(Cow::Owned(bytes))
                            .unwrap()
                    } else {
                        Response::builder()
                            .status(404)
                            .body(Cow::Borrowed(&[] as &[u8]))
                            .unwrap()
                    }
                } else {
                    Response::builder()
                        .header(CONTENT_TYPE, "text/html; charset=utf-8")
                        .body(Cow::Borrowed(SHELL_HTML.as_bytes()))
                        .unwrap()
                }
            })
            .with_url(shell_url)
            .with_bounds(shell_rect)
            .with_ipc_handler(move |req| {
                let _ = proxy.send_event(UserEvent::UiMessage {
                    win_id,
                    body: req.into_body(),
                });
            });

        #[cfg(target_os = "windows")]
        let shell_builder = shell_builder
            .with_browser_extensions_enabled(true)
            .with_additional_browser_args(WEBVIEW2_LIGHTWEIGHT_ARGS);

        let wv = shell_builder.build_as_child(window)?;
        if let Err(err) = attach_webview2_accelerator_handler(
            &wv,
            ext_shortcuts,
            shortcut_capture_active,
            move |event| {
                let _ = accel_proxy.send_event(UserEvent::WindowAccelerator { win_id, event });
            },
        ) {
            eprintln!("[chromanion] failed to attach accelerator handler for shell {win_id}: {err}");
        }
        Ok(wv)
    }

    /// Creates the OS window + shell WebView for an existing `WindowState` entry in `self.session`.
    #[allow(clippy::too_many_arguments)]
    fn spawn_window_instance(
        &mut self,
        win_id: u64,
        elwt: &EventLoopWindowTarget<UserEvent>,
        focus_on_create: bool,
        start_minimized: bool,
        runtime_created: bool,
        cascade_from: Option<(i32, i32)>,
    ) -> wry::Result<()> {
        let is_private = self.session.is_window_private(win_id);
        let initial_theme = self.effective_tao_theme(is_private);
        let initial_title = if is_private {
            "Chromanion (Navigation privée)"
        } else {
            "Chromanion"
        };

        let mut wb = WindowBuilder::new()
            .with_title(initial_title)
            .with_decorations(false)
            .with_inner_size(LogicalSize::new(1280.0, 820.0))
            .with_min_inner_size(LogicalSize::new(640.0, 420.0))
            .with_visible(!start_minimized && !self.headless)
            .with_focused(focus_on_create && !start_minimized && !self.headless)
            .with_theme(Some(initial_theme));

        #[cfg(target_os = "windows")]
        {
            wb = wb
                .with_undecorated_shadow(!self.headless)
                .with_window_classname("ChromanionWindow")
                .with_window_icon(self.app_icon_small.clone())
                .with_taskbar_icon(self.app_icon_big.clone());
            if self.headless {
                wb = wb.with_skip_taskbar(true);
            }
        }

        if let Some((px, py)) = cascade_from {
            wb = wb.with_position(PhysicalPosition::new(px + 28, py + 28));
        }

        let window = wb
            .build(elwt)
            .expect("Failed to create Chromanion window");

        #[cfg(target_os = "windows")]
        apply_windows_class_icons(&window);

        if !self.headless {
            if start_minimized {
                window.set_minimized(true);
                window.set_visible(true);
            } else if runtime_created && focus_on_create {
                window.set_focus();
            }
        }

        let initial_minimized = if self.headless {
            start_minimized
        } else {
            start_minimized || window.is_minimized()
        };
        let initial_maximized = if self.headless {
            false
        } else {
            window.is_maximized()
        };
        let initial_focused = if self.headless {
            focus_on_create && !start_minimized && !initial_minimized
        } else if runtime_created {
            focus_on_create && !initial_minimized
        } else {
            focus_on_create && !start_minimized && !initial_minimized && window.is_focused()
        };

        let shell_webview = Self::create_shell_webview(
            &mut self.web_context,
            &window,
            win_id,
            is_private,
            matches!(initial_theme, TaoTheme::Dark),
            focus_on_create && !start_minimized && !self.headless,
            self.proxy.clone(),
            Arc::clone(&self.ext_manager),
            Arc::clone(&self.favicons),
            Arc::clone(&self.ext_shortcuts),
            Arc::clone(&self.shortcut_capture_active),
            self.data_dir.clone(),
        )?;

        let tao_id = window.id();
        self.tao_to_win.insert(tao_id, win_id);
        self.windows.insert(
            win_id,
            WindowInstance {
                tao_id,
                is_private,
                window,
                shell_webview,
                menu_webview: None,
                menu_open: false,
                menu_height: APP_MENU_DEFAULT_HEIGHT,
                menu_opened_at: None,
                menu_blur_closed_at: None,
                site_info_webview: None,
                site_info_open: false,
                site_info_height: SITE_INFO_DEFAULT_HEIGHT,
                site_info_anchor_x: None,
                site_info_anchor_y: None,
                site_info_opened_at: None,
                site_info_blur_closed_at: None,
                site_info_security: None,
                site_info_cookies: None,
                site_info_cookies_loading: false,
                site_info_profile_perms: Vec::new(),
                site_info_status: None,
                private_site_permissions: if is_private {
                    Some(Arc::new(RwLock::new(SitePermissionsStore::default())))
                } else {
                    None
                },
                popup_webview: None,
                popup_size: (POPUP_WIDTH, POPUP_HEIGHT),
                side_panel: None,
                tab_webviews: HashMap::new(),
                overlay_open: false,
                window_focused: initial_focused,
                window_minimized: initial_minimized,
                window_maximized: initial_maximized,
                window_fullscreen: false,
                blocked_popup_url: None,
                has_ever_focused: initial_focused,
            },
        );

        if initial_focused {
            self.last_focused_window_id = Some(win_id);
            if !is_private {
                self.session.active_window_id = win_id;
            }
        }

        if !is_private {
            if let Some(inst) = self.windows.get(&win_id) {
                apply_profile_privacy_settings(
                    &inst.shell_webview,
                    &self.session.settings,
                    self.system_dark,
                );
            }
            self.ensure_extensions_loaded_into_webview2();
        } else {
            self.sync_private_extensions_in_webview2();
        }

        Ok(())
    }

    fn open_new_window(
        &mut self,
        is_private: bool,
        initial_urls: Vec<String>,
        focused: bool,
        parent_win_id: Option<u64>,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) -> Option<u64> {
        let cascade_from = parent_win_id
            .and_then(|pid| self.windows.get(&pid))
            .and_then(|w| w.window.outer_position().ok())
            .map(|p| (p.x, p.y));

        let (win_id, mutation) = self.session.create_window(is_private, initial_urls);
        if let Err(err) =
            self.spawn_window_instance(win_id, elwt, focused, false, true, cascade_from)
        {
            eprintln!("[chromanion] failed to open new window: {err}");
            let _ = self.session.close_window(win_id);
            return None;
        }

        self.sync_active_webview(win_id);
        if mutation.dirty {
            self.save_session();
        }
        self.push_ui_state_all();

        let win_json = self.window_chrome_json(win_id, true);
        self.bridge
            .broadcast_event("windows.onCreated", json!({ "window": win_json }), None);
        if let Some(win_state) = self.session.window(win_id) {
            for ws in &win_state.workspaces {
                for tab in &ws.tabs {
                    let tj = self.tab_to_chrome_json(win_id, ws.id, tab);
                    self.bridge
                        .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                }
            }
        }

        Some(win_id)
    }

    fn close_window(&mut self, win_id: u64) -> bool {
        let is_private = self.session.is_window_private(win_id);
        let is_last_normal = !is_private && self.session.normal_window_count() == 1;

        // Clear local history on exit if requested when closing the last normal window.
        if is_last_normal && self.session.settings.clear_on_exit_history {
            self.places.clear_history(ClearHistoryRange::All);
            self.save_history();
        }

        // If cookies/cache should be cleared on exit, run WebView2 async clear while hidden,
        // then finish closing once `UserEvent::ExitClearComplete` fires.
        if is_last_normal
            && (self.session.settings.clear_on_exit_cookies
                || self.session.settings.clear_on_exit_cache)
        {
            if let Some(inst) = self.windows.get(&win_id) {
                let cookies = self.session.settings.clear_on_exit_cookies;
                let cache = self.session.settings.clear_on_exit_cache;
                let proxy = self.proxy.clone();
                if matches!(
                    clear_webview2_browsing_data(
                        &inst.shell_webview,
                        cookies,
                        cache,
                        false,
                        false,
                        ClearHistoryRange::All,
                        move |_| {
                            let _ = proxy.send_event(UserEvent::ExitClearComplete { win_id });
                        },
                    ),
                    Ok(true)
                ) {
                    self.save_session();
                    inst.window.set_visible(false);
                    return false;
                }
            }
        }

        self.close_window_immediate(win_id)
    }

    fn close_window_immediate(&mut self, win_id: u64) -> bool {
        let is_private = self.session.is_window_private(win_id);
        let is_last_normal = !is_private && self.session.normal_window_count() == 1;

        // Preserve the user's last normal window in session.json before dropping it!
        if is_last_normal {
            self.save_session();
        }

        let removed_tabs = match self.session.close_window(win_id) {
            Some((_, m)) => m.destroy_webviews,
            None => Vec::new(),
        };

        if let Some(mut inst) = self.windows.remove(&win_id) {
            self.tao_to_win.remove(&inst.tao_id);
            if let Some(mwv) = inst.menu_webview.take() {
                let _ = mwv.set_visible(false);
                drop(mwv);
            }
            if let Some((_, pwv)) = inst.popup_webview.take() {
                let _ = pwv.set_visible(false);
                drop(pwv);
            }
            if let Some(sp) = inst.side_panel.take() {
                let _ = sp.webview.set_visible(false);
                drop(sp.webview);
            }
            for (_, wv) in inst.tab_webviews.drain() {
                let _ = wv.set_visible(false);
                drop(wv);
            }
            let _ = inst.shell_webview.set_visible(false);
            drop(inst.shell_webview);
            drop(inst.window);
        }

        if self.last_focused_window_id == Some(win_id) {
            self.last_focused_window_id = self.target_window_id();
        }

        // If other normal windows remain, update session.json so the closed one stays closed.
        if !is_private && !is_last_normal {
            self.save_session();
        }

        // Purge ephemeral private download entries, in-memory favicons, & private ext IDs once last private window closes.
        if is_private && self.session.private_window_count() == 0 {
            self.downloads.items.retain(|d| !d.is_private);
            self.private_ext_wv2_ids.clear();
            if let Ok(mut favs) = self.favicons.write() {
                favs.clear_private();
            }
        }

        for tid in removed_tabs {
            self.bridge.broadcast_event(
                "tabs.onRemoved",
                json!({ "tabId": tid, "windowId": win_id, "isWindowClosing": true }),
                None,
            );
        }
        self.bridge
            .broadcast_event("windows.onRemoved", json!({ "windowId": win_id }), None);

        self.push_ui_state_all();
        self.windows.is_empty()
    }

    fn focus_window(&mut self, win_id: u64) {
        let headless = self.headless;
        if let Some(inst) = self.windows.get_mut(&win_id) {
            if !headless {
                inst.window.set_minimized(false);
                inst.window.set_visible(true);
                #[cfg(target_os = "windows")]
                bring_hwnd_to_foreground(inst.window.hwnd());
                inst.window.set_focus();
            }
            inst.window_minimized = false;
            inst.window_focused = true;
            inst.has_ever_focused = true;
            let is_private = inst.is_private;
            self.last_focused_window_id = Some(win_id);
            if !is_private {
                self.session.active_window_id = win_id;
            }
            self.sync_active_webview(win_id);
            self.push_ui_state(win_id);
        }
    }

    /// Handles a launch forwarded from a secondary process over the single-instance Named Pipe
    /// (e.g. clicking a link in Discord/Outlook/VS Code or double-clicking a local `.html`/`.pdf`).
    fn handle_external_launch(
        &mut self,
        req: ExternalLaunchRequest,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) {
        let https_only = self.session.settings.https_only_mode;
        let urls: Vec<String> = req
            .urls
            .into_iter()
            .filter(|u| !u.trim().is_empty())
            .map(|u| upgrade_url_https_if_needed(&u, https_only))
            .collect();
        let should_focus = req.activate && !req.start_minimized;

        if req.private {
            let existing_private = if req.new_window {
                None
            } else {
                self.last_focused_window_id
                    .filter(|id| {
                        self.windows.contains_key(id) && self.session.is_window_private(*id)
                    })
                    .or_else(|| {
                        self.session
                            .windows
                            .iter()
                            .find(|w| w.is_private && self.windows.contains_key(&w.id))
                            .map(|w| w.id)
                    })
            };

            if let Some(win_id) = existing_private {
                self.open_external_urls_in_window(win_id, urls, should_focus);
            } else {
                let initial_urls = if urls.is_empty() {
                    vec![NEWTAB_URL.to_string()]
                } else {
                    urls
                };
                self.open_new_window(true, initial_urls, should_focus, self.target_window_id(), elwt);
            }
            return;
        }

        if req.new_window {
            let initial_urls = if urls.is_empty() {
                vec![NEWTAB_URL.to_string()]
            } else {
                urls
            };
            self.open_new_window(
                false,
                initial_urls,
                should_focus,
                self.target_window_id(),
                elwt,
            );
            return;
        }

        let target_normal = self
            .last_focused_window_id
            .filter(|id| self.windows.contains_key(id) && !self.session.is_window_private(*id))
            .or_else(|| {
                let aid = self.session.active_window_id;
                if self.windows.contains_key(&aid) && !self.session.is_window_private(aid) {
                    Some(aid)
                } else {
                    None
                }
            })
            .or_else(|| {
                self.session
                    .windows
                    .iter()
                    .find(|w| !w.is_private && self.windows.contains_key(&w.id))
                    .map(|w| w.id)
            });

        if let Some(win_id) = target_normal {
            self.open_external_urls_in_window(win_id, urls, should_focus);
        } else {
            let initial_urls = if urls.is_empty() {
                vec![NEWTAB_URL.to_string()]
            } else {
                urls
            };
            self.open_new_window(
                false,
                initial_urls,
                should_focus,
                self.target_window_id(),
                elwt,
            );
        }
    }

    fn open_external_urls_in_window(
        &mut self,
        win_id: u64,
        urls: Vec<String>,
        should_focus: bool,
    ) {
        let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id) else {
            return;
        };
        let is_private = self.session.is_window_private(win_id);

        if !urls.is_empty() {
            let mut created_ids: Vec<u64> = Vec::new();
            let mut active_changed = false;

            // If the active workspace only holds a solitary untouched New Tab, replace it
            // with the first external URL instead of leaving an empty New Tab behind.
            let solitary_newtab_id = self
                .session
                .window(win_id)
                .and_then(|w| w.active_workspace())
                .and_then(|ws| {
                    if ws.tabs.len() == 1 && ws.tabs[0].url == NEWTAB_URL {
                        Some(ws.tabs[0].id)
                    } else {
                        None
                    }
                });

            for (idx, url) in urls.into_iter().enumerate() {
                if idx == 0 {
                    if let Some(reuse_id) = solitary_newtab_id {
                        if let Some(ws) = self
                            .session
                            .window_mut(win_id)
                            .and_then(|w| w.active_workspace_mut())
                        {
                            ws.tabs[0] = Tab::from_url(reuse_id, url.clone(), false);
                            ws.active_tab_id = Some(reuse_id);
                            active_changed = true;
                        }
                        self.broadcast_tab_updated(reuse_id, json!({ "url": url }));
                        continue;
                    }
                    let (new_id, mut m) = self.session.open_tab(win_id, ws_id, url, false);
                    created_ids.push(new_id);
                    active_changed |= m.active_tab_changed;
                    m.dirty = false;
                } else {
                    // Additional URLs stay strictly Deferred in the background until clicked.
                    let (new_id, _m) = self.session.open_tab(win_id, ws_id, url, true);
                    created_ids.push(new_id);
                }
            }

            for tid in created_ids {
                if let Some((wid, w, t)) = self.session.find_tab(tid) {
                    let tj = self.tab_to_chrome_json(wid, w, t);
                    self.bridge
                        .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                }
            }

            if active_changed {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    inst.overlay_open = false;
                    inst.blocked_popup_url = None;
                }
                self.close_app_menu(win_id, false);
                self.close_site_info(win_id, false);
                self.close_extension_popup(win_id);
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    self.bridge.broadcast_event(
                        "tabs.onActivated",
                        json!({ "tabId": aid, "windowId": win_id }),
                        None,
                    );
                }
            }

            if !is_private {
                self.save_session();
            }
        }

        if should_focus {
            self.focus_window(win_id);
        } else {
            self.sync_active_webview(win_id);
            self.push_ui_state(win_id);
        }
    }

    fn apply_window_theme(&self, win_id: u64) {
        if let Some(inst) = self.windows.get(&win_id) {
            let theme = self.effective_tao_theme(inst.is_private);
            inst.window.set_theme(Some(theme));
        }
    }

    fn apply_theme_all(&self) {
        let ids: Vec<u64> = self.windows.keys().copied().collect();
        for id in ids {
            self.apply_window_theme(id);
        }
        if let Some(shell_wv) = self.any_normal_shell_webview() {
            apply_profile_privacy_settings(shell_wv, &self.session.settings, self.system_dark);
        }
    }

    fn apply_webview_settings_all(&self) {
        if let Some(shell_wv) = self.any_normal_shell_webview() {
            apply_profile_privacy_settings(shell_wv, &self.session.settings, self.system_dark);
        }
        for inst in self.windows.values() {
            for (&tid, wv) in &inst.tab_webviews {
                let (zoom_ov, muted) = self
                    .session
                    .find_tab(tid)
                    .map(|(_, _, t)| (t.zoom_percent, t.is_muted))
                    .unwrap_or((None, false));
                apply_tab_webview_settings(wv, &self.session.settings, zoom_ov, muted);
            }
        }
    }

    fn sync_window_title(&self, win_id: u64) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let Some(win_state) = self.session.window(win_id) else {
            return;
        };
        let title = match win_state.active_tab() {
            Some(tab) if !tab.is_internal() => {
                if win_state.is_private {
                    format!("{} — Chromanion (Privé)", tab.display_title())
                } else {
                    format!("{} — Chromanion", tab.display_title())
                }
            }
            _ => {
                if win_state.is_private {
                    "Chromanion (Navigation privée)".to_string()
                } else {
                    "Chromanion".to_string()
                }
            }
        };
        inst.window.set_title(&title);
    }

    fn sync_context_menu_shared(&self) {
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
    }

    fn push_ui_state(&self, win_id: u64) {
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
        let Some(snapshot) = UiSnapshot::from_window(
            &self.session,
            &self.places,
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
            inst.menu_open,
            inst.site_info_open,
            &perm_guard,
            self.recently_closed.len(),
            inst.blocked_popup_url.as_deref(),
            self.auto_unloaded_count,
            self.resources,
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
        self.sync_window_title(win_id);
    }

    fn push_ui_state_all(&self) {
        let ids: Vec<u64> = self.windows.keys().copied().collect();
        for id in ids {
            self.push_ui_state(id);
        }
    }

    fn build_store_sync_script(&self, is_private: bool) -> Option<String> {
        let installed_ids: Vec<String> = if is_private {
            Vec::new()
        } else {
            self.ext_manager
                .read()
                .map(|m| m.extensions.iter().map(|e| e.key.clone()).collect())
                .unwrap_or_default()
        };
        let installing_ids: Vec<String> = if is_private {
            Vec::new()
        } else {
            self.installing_extensions.iter().cloned().collect()
        };
        let payload = json!({
            "installedIds": installed_ids,
            "installingIds": installing_ids,
            "errors": if is_private { Value::Object(Default::default()) } else { json!(self.ext_install_errors) },
            "isPrivate": is_private,
        });
        serde_json::to_string(&payload).ok().map(|encoded| {
            format!("window.__chromanionStoreSync && window.__chromanionStoreSync({encoded});")
        })
    }

    fn sync_chrome_web_store_tab(&self, win_id: u64, tab_id: u64) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let Some(wv) = inst.tab_webviews.get(&tab_id) else {
            return;
        };
        let actual_url = wv
            .url()
            .ok()
            .or_else(|| self.session.find_tab(tab_id).map(|(_, _, t)| t.url.clone()))
            .unwrap_or_default();
        if !is_chrome_web_store_url(&actual_url) {
            return;
        }
        if let Some(script) = self.build_store_sync_script(inst.is_private) {
            let _ = wv.evaluate_script(&script);
        }
    }

    fn sync_all_chrome_web_store_tabs(&self) {
        for inst in self.windows.values() {
            let Some(script) = self.build_store_sync_script(inst.is_private) else {
                continue;
            };
            for (&tab_id, wv) in &inst.tab_webviews {
                let actual_url = wv
                    .url()
                    .ok()
                    .or_else(|| self.session.find_tab(tab_id).map(|(_, _, t)| t.url.clone()))
                    .unwrap_or_default();
                if is_chrome_web_store_url(&actual_url) {
                    let _ = wv.evaluate_script(&script);
                }
            }
        }
    }

    fn remove_extension_by_key(&mut self, key: &str) {
        self.installing_extensions.remove(key);
        self.ext_install_errors.remove(key);
        self.context_menus.remove(key);
        self.side_panel_states.remove(key);
        if let Ok(mut cache) = self.ext_menu_icon_cache.write() {
            cache.remove(key);
        }
        self.close_all_extension_popups(Some(key));
        self.close_all_side_panels(Some(key));
        if let Some(priv_id) = self.private_ext_wv2_ids.remove(key) {
            if let Some(priv_wv) = self.any_private_shell_webview() {
                let _ = remove_extension_from_webview2(priv_wv, &priv_id);
            }
        }
        let removed = self
            .ext_manager
            .write()
            .ok()
            .and_then(|mut mgr| mgr.remove_entry(key));
        if let Some(ext) = removed {
            if let Some(id) = ext.wv2_id {
                if let Some(shell_wv) = self.any_normal_shell_webview() {
                    let _ = remove_extension_from_webview2(shell_wv, &id);
                }
            }
            self.ext_status = Some(format!("Extension « {} » supprimée.", ext.name));
        }
        self.rebuild_ext_shortcuts();
        self.push_ui_state_all();
        self.sync_all_chrome_web_store_tabs();
    }

    fn save_session(&self) {
        if let Err(err) = self.session.save_to_disk(&self.session_path) {
            eprintln!("[chromanion] failed to save session: {err}");
        }
    }

    fn save_bookmarks(&self) {
        if let Err(err) = self.places.save_bookmarks(&self.bookmarks_path) {
            eprintln!("[chromanion] failed to save bookmarks: {err}");
        }
    }

    fn save_history(&self) {
        if let Err(err) = self.places.save_history(&self.history_path) {
            eprintln!("[chromanion] failed to save history: {err}");
        }
    }

    fn save_downloads(&self) {
        if let Err(err) = self.downloads.save_to_disk(&self.downloads_path) {
            eprintln!("[chromanion] failed to save downloads: {err}");
        }
    }

    fn sync_download_dir_shared(&self) {
        let dir = effective_downloads_dir(&self.session.settings.download_dir);
        if let Ok(mut guard) = self.download_dir_shared.write() {
            *guard = dir;
        }
    }

    fn handle_download_native_event(&mut self, is_private: bool, event: DownloadNativeEvent) {
        match event {
            DownloadNativeEvent::Started {
                id,
                url,
                file_path,
                mime_type,
                total_bytes,
            } => {
                self.downloads
                    .record_started(id, url, file_path, mime_type, total_bytes, is_private);
                self.download_status = None;
                if !is_private {
                    self.save_downloads();
                }
                if self.session.settings.auto_open_downloads {
                    if let Some(wid) = self.target_window_id() {
                        let m = self
                            .session
                            .open_or_focus_internal_page(wid, state::DOWNLOADS_URL);
                        self.apply_mutation(wid, m);
                    }
                }
                self.push_ui_state_all();
            }
            DownloadNativeEvent::Progress {
                id,
                bytes_received,
                total_bytes,
            } => {
                if self.downloads.update_progress(id, bytes_received, total_bytes) {
                    self.push_ui_state_all();
                }
            }
            DownloadNativeEvent::Finished {
                id,
                status,
                file_path,
                bytes_received,
                total_bytes,
                error,
            } => {
                if self.downloads.mark_finished(
                    id,
                    status,
                    file_path,
                    bytes_received,
                    total_bytes,
                    error,
                ) {
                    if !is_private {
                        self.save_downloads();
                    }
                    self.push_ui_state_all();
                }
            }
        }
    }

    fn push_detected_profiles(&self, win_id: u64) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let payload = json!({
            "profiles": self.detected_profiles,
            "importing": self.import_in_progress,
        });
        if let Ok(serialized) = serde_json::to_string(&payload) {
            let script = format!(
                "window.__chromanionBrowserProfiles && window.__chromanionBrowserProfiles({serialized});"
            );
            let _ = inst.shell_webview.evaluate_script(&script);
        }
    }

    fn scan_browser_profiles_async(&self, win_id: u64) {
        let proxy = self.proxy.clone();
        std::thread::Builder::new()
            .name("chromanion-browser-scan".into())
            .spawn(move || {
                let profiles = discover_browser_profiles();
                let _ = proxy.send_event(UserEvent::BrowserProfilesScanned { win_id, profiles });
            })
            .ok();
    }

    fn start_browser_import(
        &mut self,
        win_id: u64,
        profile: DetectedProfile,
        options: ImportOptions,
    ) {
        if self.import_in_progress {
            self.settings_status = Some("Un import est déjà en cours…".to_string());
            self.push_ui_state(win_id);
            return;
        }
        self.import_in_progress = true;
        self.settings_status = Some(format!(
            "Import depuis {} ({}) en cours…",
            profile.browser_label, profile.profile_name
        ));
        self.push_ui_state_all();

        let proxy = self.proxy.clone();
        std::thread::Builder::new()
            .name("chromanion-browser-import".into())
            .spawn(move || {
                let extracted = extract_profile_data(&profile, &options);
                let _ = proxy.send_event(UserEvent::BrowserImportFinished {
                    win_id,
                    profile,
                    options,
                    extracted,
                });
            })
            .ok();
    }

    fn finish_browser_import(
        &mut self,
        win_id: u64,
        profile: DetectedProfile,
        options: ImportOptions,
        extracted: ExtractedBrowserData,
    ) -> ImportReport {
        self.import_in_progress = false;

        let mut report = ImportReport {
            browser_label: profile.browser_label.clone(),
            profile_name: profile.profile_name.clone(),
            cookies_requested: options.cookies,
            cookies_locked: extracted.cookies_locked,
            cookies_skipped_app_bound: extracted.cookies_skipped_app_bound,
            cookies_failed: extracted.cookies_skipped_unreadable,
            warnings: extracted.warnings,
            ..Default::default()
        };

        // 1. Bookmarks
        if options.bookmarks && !extracted.bookmarks.is_empty() {
            let added = self.places.merge_imported_bookmarks(&extracted.bookmarks);
            report.bookmarks_imported = added;
            if added > 0 {
                self.save_bookmarks();
            }
        }

        // 2. History
        if options.history && !extracted.history.is_empty() {
            let added = self.places.merge_imported_history(&extracted.history);
            report.history_imported = added;
            if added > 0 {
                self.save_history();
            }
        }

        // 3. Cookies -> inject into unified WebView2 profile via ICoreWebView2CookieManager
        if options.cookies && !extracted.cookies.is_empty() {
            if let Some(shell_wv) = self.any_normal_shell_webview() {
                match inject_cookies_into_webview2(shell_wv, &extracted.cookies) {
                    Ok((ok_count, err_count)) => {
                        report.cookies_imported = ok_count;
                        report.cookies_failed = report.cookies_failed.saturating_add(err_count);
                    }
                    Err(e) => {
                        report.warnings.push(format!("Injection des cookies WebView2 : {e}"));
                    }
                }
            } else {
                report.warnings.push(
                    "Impossible d'injecter les cookies : aucune fenêtre normale ouverte."
                        .to_string(),
                );
            }
        }

        // 4. Open tabs -> strictly Deferred (0 WebView, 0 HTTP request, 0 RAM until clicked!)
        let mut session_dirty = false;
        if options.open_tabs && !extracted.open_tabs.is_empty() {
            let target_win = self
                .windows
                .get(&win_id)
                .filter(|w| !w.is_private)
                .map(|_| win_id)
                .or_else(|| {
                    self.session
                        .windows
                        .iter()
                        .find(|w| !w.is_private)
                        .map(|w| w.id)
                });
            if let Some(tw) = target_win {
                let new_ws = if options.tabs_in_new_workspace {
                    Some((
                        profile.browser.workspace_name().to_string(),
                        profile.browser.workspace_icon().to_string(),
                        profile.browser.workspace_color().to_string(),
                    ))
                } else {
                    None
                };
                let (added_tabs, created_ws, mutation) =
                    self.session
                        .import_deferred_tabs(tw, &extracted.open_tabs, new_ws);
                report.tabs_imported = added_tabs;
                report.workspace_created = created_ws;
                session_dirty |= mutation.dirty;
            }
        }

        // 5. Downloads history
        if options.downloads && !extracted.downloads.is_empty() {
            let added = self
                .downloads
                .merge_imported_downloads(&extracted.downloads);
            report.downloads_imported = added;
            if added > 0 {
                self.next_download_id
                    .fetch_max(self.downloads.next_id, std::sync::atomic::Ordering::Relaxed);
                self.save_downloads();
            }
        }

        // 6. Optional default search engine
        if options.search_engine {
            if let Some(tpl) = extracted.search_engine_template {
                self.session.settings.search_engine_url = tpl;
                report.search_engine_updated = true;
                session_dirty = true;
            }
        }

        if session_dirty {
            self.save_session();
        }

        if options.cookies {
            if let Some(p) = self
                .detected_profiles
                .iter_mut()
                .find(|p| p.id == profile.id)
            {
                p.cookies_locked = extracted.cookies_locked;
            }
            self.push_detected_profiles(win_id);
        }

        self.settings_status = Some(report.summary_line());
        self.last_import_report = Some(report.clone());
        self.push_ui_state_all();
        report
    }

    fn record_tab_visit(&mut self, tab_id: u64, url: &str) {
        if !self.session.settings.record_history {
            return;
        }
        let Some((win_id, _, tab)) = self.session.find_tab(tab_id) else {
            return;
        };
        // Strict privacy: never record history for private / incognito windows!
        if self.session.is_window_private(win_id) {
            return;
        }
        let title = tab.title.clone();
        if self.places.record_visit(url, &title) {
            self.save_history();
        }
    }

    fn push_autocomplete(&self, win_id: u64, query: &str) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let is_priv = self.session.is_window_private(win_id);
        let active_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
        let mut open_tabs = Vec::new();
        for win in &self.session.windows {
            // Do not leak normal-window tabs into private windows (or vice versa)
            if win.is_private != is_priv {
                continue;
            }
            for ws in &win.workspaces {
                for tab in &ws.tabs {
                    if (win.id == win_id && Some(tab.id) == active_id) || tab.is_internal() {
                        continue;
                    }
                    open_tabs.push(OpenTabCandidate {
                        tab_id: tab.id,
                        url: tab.url.clone(),
                        title: tab.display_title(),
                    });
                }
            }
        }
        let filters = AutocompleteFilters {
            bookmarks: self.session.settings.autocomplete_bookmarks,
            history: self.session.settings.autocomplete_history,
            open_tabs: self.session.settings.autocomplete_open_tabs,
        };
        let suggestions = self
            .places
            .autocomplete_with_filters(query, &open_tabs, 8, filters);
        let site_favicons = self
            .favicons
            .read()
            .map(|store| {
                store.build_site_map(suggestions.iter().map(|s| s.url.as_str()), is_priv)
            })
            .unwrap_or_default();
        let payload = json!({
            "query": query,
            "suggestions": suggestions,
            "site_favicons": site_favicons,
        });
        if let Ok(serialized) = serde_json::to_string(&payload) {
            let script = format!(
                "window.__chromanionAutocomplete && window.__chromanionAutocomplete({serialized});"
            );
            let _ = inst.shell_webview.evaluate_script(&script);
        }
    }

    fn push_history_query(&self, win_id: u64, query: &str, limit: usize) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let items = self.places.search_history(query, limit);
        let is_priv = self.session.is_window_private(win_id);
        let site_favicons = self
            .favicons
            .read()
            .map(|store| store.build_site_map(items.iter().map(|h| h.url.as_str()), is_priv))
            .unwrap_or_default();
        let payload = json!({
            "query": query,
            "items": items,
            "total": self.places.history.len(),
            "site_favicons": site_favicons,
        });
        if let Ok(serialized) = serde_json::to_string(&payload) {
            let script = format!(
                "window.__chromanionHistoryData && window.__chromanionHistoryData({serialized});"
            );
            let _ = inst.shell_webview.evaluate_script(&script);
        }
    }

    fn resize_window(&self, win_id: u64) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let settings = &self.session.settings;

        let _ = inst.shell_webview.set_bounds(inst.full_window_rect());
        if let Some(active_id) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
            if let Some(wv) = inst.tab_webviews.get(&active_id) {
                let _ = wv.set_bounds(inst.content_rect(settings));
            }
        }
        if let Some(sp) = &inst.side_panel {
            if let Some(sp_rect) = inst.side_panel_rect(settings) {
                let _ = sp.webview.set_bounds(sp_rect);
            }
        }
        if let Some((_, popup_wv)) = &inst.popup_webview {
            let (rect, pw, ph) = inst.popup_rect(settings);
            let _ = popup_wv.set_bounds(rect);
            #[cfg(target_os = "windows")]
            bring_webview_to_top_rounded(popup_wv, pw, ph, inst.window.scale_factor(), 10.0);
        }
        if inst.menu_open {
            if let Some(menu_wv) = &inst.menu_webview {
                let (rect, mw, mh) = inst.app_menu_rect(settings);
                let _ = menu_wv.set_bounds(rect);
                #[cfg(target_os = "windows")]
                bring_webview_to_top_rounded(menu_wv, mw, mh, inst.window.scale_factor(), 10.0);
            }
        }
        if inst.site_info_open {
            if let Some(si_wv) = &inst.site_info_webview {
                let (rect, sw, sh) = inst.site_info_rect(settings);
                let _ = si_wv.set_bounds(rect);
                #[cfg(target_os = "windows")]
                bring_webview_to_top_rounded(si_wv, sw, sh, inst.window.scale_factor(), 10.0);
            }
        }
    }

    fn permissions_store_for_window(&self, win_id: u64) -> Arc<RwLock<SitePermissionsStore>> {
        if let Some(inst) = self.windows.get(&win_id) {
            if let Some(priv_store) = &inst.private_site_permissions {
                return Arc::clone(priv_store);
            }
        }
        Arc::clone(&self.site_permissions)
    }

    fn save_site_permissions(&self) {
        if let Ok(guard) = self.site_permissions.read() {
            if let Err(err) = guard.save(&self.site_permissions_path) {
                eprintln!("[chromanion] failed to save site-permissions.json: {err}");
            }
        }
    }

    fn accent_css_for_window(&self, win_id: u64) -> String {
        let is_private = self.session.is_window_private(win_id);
        let is_dark = matches!(self.effective_tao_theme(is_private), TaoTheme::Dark);
        if is_private {
            return "#9d86f5".to_string();
        }
        let raw = if self.session.settings.accent_mode.eq_ignore_ascii_case("workspace") {
            self.session
                .window(win_id)
                .and_then(|w| w.active_workspace())
                .map(|ws| ws.color.as_str())
                .unwrap_or("blue")
        } else {
            self.session.settings.accent_mode.as_str()
        };
        if raw.starts_with('#') {
            return raw.to_string();
        }
        match (raw, is_dark) {
            ("blue", false) => "#2563eb",
            ("blue", true) => "#60a5fa",
            ("indigo", false) => "#4f46e5",
            ("indigo", true) => "#818cf8",
            ("purple", false) => "#7c3aed",
            ("purple", true) => "#a78bfa",
            ("fuchsia", false) => "#c026d3",
            ("fuchsia", true) => "#e879f9",
            ("pink", false) => "#db2777",
            ("pink", true) => "#f472b6",
            ("rose", false) => "#e11d48",
            ("rose", true) => "#fb7185",
            ("red", false) => "#dc2626",
            ("red", true) => "#f87171",
            ("orange", false) => "#ea580c",
            ("orange", true) => "#fb923c",
            ("amber", false) => "#d97706",
            ("amber", true) => "#f59e0b",
            ("yellow", false) => "#ca8a04",
            ("yellow", true) => "#fde047",
            ("lime", false) => "#65a30d",
            ("lime", true) => "#a3e635",
            ("green", false) => "#16a34a",
            ("green", true) => "#4ade80",
            ("emerald", false) => "#059669",
            ("emerald", true) => "#10b981",
            ("teal", false) => "#0d9488",
            ("teal", true) => "#14b8a6",
            ("cyan", false) => "#0284c7",
            ("cyan", true) => "#38bdf8",
            ("slate", false) => "#64748b",
            ("slate", true) => "#94a3b8",
            (_, true) => "#60a5fa",
            (_, false) => "#2563eb",
        }
        .to_string()
    }

    fn close_site_info(&mut self, win_id: u64, from_blur: bool) {
        let was_open = if let Some(inst) = self.windows.get_mut(&win_id) {
            if inst.site_info_open {
                if from_blur
                    && inst
                        .site_info_opened_at
                        .map(|t| t.elapsed() < Duration::from_millis(220))
                        .unwrap_or(false)
                {
                    return;
                }
                inst.site_info_open = false;
                inst.site_info_opened_at = None;
                inst.site_info_status = None;
                if from_blur {
                    inst.site_info_blur_closed_at = Some(Instant::now());
                } else {
                    inst.site_info_blur_closed_at = None;
                }
                if let Some(si_wv) = &inst.site_info_webview {
                    let _ = si_wv.set_visible(false);
                    #[cfg(target_os = "windows")]
                    let _ = si_wv.set_memory_usage_level(MemoryUsageLevel::Low);
                }
                true
            } else {
                false
            }
        } else {
            false
        };
        if was_open {
            if !from_blur {
                let active_ext_id = self
                    .session
                    .window(win_id)
                    .and_then(|w| w.active_tab())
                    .filter(|t| !t.is_internal())
                    .map(|t| t.id);
                if !self.headless {
                    if let Some(inst) = self.windows.get(&win_id) {
                        if let Some(wv) = active_ext_id.and_then(|tid| inst.tab_webviews.get(&tid))
                        {
                            let _ = wv.focus();
                        } else {
                            let _ = inst.shell_webview.focus();
                        }
                    }
                }
            }
            self.push_ui_state(win_id);
        }
    }

    fn toggle_site_info(&mut self, win_id: u64, anchor_x: Option<f64>, anchor_y: Option<f64>) {
        let (is_open, recently_blur_closed) = match self.windows.get_mut(&win_id) {
            Some(inst) => {
                let recent = inst
                    .site_info_blur_closed_at
                    .map(|t| t.elapsed() < Duration::from_millis(280))
                    .unwrap_or(false);
                if recent {
                    inst.site_info_blur_closed_at = None;
                }
                if anchor_x.is_some() {
                    inst.site_info_anchor_x = anchor_x;
                }
                if anchor_y.is_some() {
                    inst.site_info_anchor_y = anchor_y;
                }
                (inst.site_info_open, recent)
            }
            None => return,
        };
        if is_open {
            self.close_site_info(win_id, false);
            return;
        }
        if recently_blur_closed {
            return;
        }

        self.close_app_menu(win_id, false);
        self.close_extension_popup(win_id);

        let need_create = self
            .windows
            .get(&win_id)
            .map(|inst| inst.site_info_webview.is_none())
            .unwrap_or(false);

        if need_create {
            let (is_private, is_dark, rect, sw, sh, scale) = match self.windows.get(&win_id) {
                Some(inst) => {
                    let (r, sw, sh) = inst.site_info_rect(&self.session.settings);
                    let dark = matches!(self.effective_tao_theme(inst.is_private), TaoTheme::Dark);
                    (inst.is_private, dark, r, sw, sh, inst.window.scale_factor())
                }
                None => return,
            };

            let si_url = if cfg!(target_os = "windows") {
                "http://chromanion-ui.localhost/site-info.html"
            } else {
                "chromanion-ui://localhost/site-info.html"
            };
            let bg_rgba = if is_private {
                (31, 28, 43, 255)
            } else if is_dark {
                (30, 32, 38, 255)
            } else {
                (255, 255, 255, 255)
            };

            let proxy = self.proxy.clone();
            let builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
                .with_incognito(is_private)
                .with_background_color(bg_rgba)
                .with_focused(!self.headless)
                .with_custom_protocol("chromanion-ui".into(), move |_id, _req| {
                    Response::builder()
                        .header(CONTENT_TYPE, "text/html; charset=utf-8")
                        .body(Cow::Borrowed(SITE_INFO_HTML.as_bytes()))
                        .unwrap()
                })
                .with_url(si_url)
                .with_bounds(rect)
                .with_ipc_handler(move |req| {
                    let _ = proxy.send_event(UserEvent::UiMessage {
                        win_id,
                        body: req.into_body(),
                    });
                });

            #[cfg(target_os = "windows")]
            let builder = builder
                .with_browser_extensions_enabled(true)
                .with_additional_browser_args(WEBVIEW2_LIGHTWEIGHT_ARGS);

            let res = {
                let Some(inst) = self.windows.get(&win_id) else {
                    return;
                };
                builder.build_as_child(&inst.window)
            };

            match res {
                Ok(si_wv) => {
                    #[cfg(target_os = "windows")]
                    bring_webview_to_top_rounded(&si_wv, sw, sh, scale, 10.0);
                    let _ = si_wv.set_visible(true);
                    if !self.headless {
                        let _ = si_wv.focus();
                    }
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        inst.site_info_webview = Some(si_wv);
                        inst.site_info_open = true;
                        inst.site_info_opened_at = Some(Instant::now());
                        inst.site_info_blur_closed_at = None;
                        inst.site_info_status = None;
                    }
                    self.refresh_site_info(win_id);
                    self.push_ui_state(win_id);
                }
                Err(err) => {
                    eprintln!("[chromanion] failed to create floating site-info webview: {err}");
                }
            }
        } else {
            if let Some(inst) = self.windows.get_mut(&win_id) {
                let (rect, sw, sh) = inst.site_info_rect(&self.session.settings);
                let scale = inst.window.scale_factor();
                inst.site_info_open = true;
                inst.site_info_opened_at = Some(Instant::now());
                inst.site_info_blur_closed_at = None;
                inst.site_info_status = None;
                if let Some(si_wv) = &inst.site_info_webview {
                    #[cfg(target_os = "windows")]
                    let _ = si_wv.set_memory_usage_level(MemoryUsageLevel::Normal);
                    let _ = si_wv.set_bounds(rect);
                    #[cfg(target_os = "windows")]
                    bring_webview_to_top_rounded(si_wv, sw, sh, scale, 10.0);
                    let _ = si_wv.set_visible(true);
                    if !self.headless {
                        let _ = si_wv.focus();
                    }
                }
            }
            self.refresh_site_info(win_id);
            self.push_ui_state(win_id);
        }
    }

    fn refresh_site_info(&mut self, win_id: u64) {
        let Some((tab_id, url, is_internal)) = self
            .session
            .window(win_id)
            .and_then(|w| w.active_tab())
            .map(|t| (t.id, t.url.clone(), t.is_internal()))
        else {
            return;
        };

        if let Some(inst) = self.windows.get_mut(&win_id) {
            let init_sec = SiteSecurityInfo::initial_for_url(&url, is_internal);
            inst.site_info_security = Some((url.clone(), init_sec));
            inst.site_info_cookies = Some((url.clone(), Vec::new()));
            inst.site_info_cookies_loading = !is_internal && extract_site_origin(&url).is_some();
        }
        self.push_site_info_state(win_id);

        if is_internal {
            return;
        }

        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let target_wv = inst.tab_webviews.get(&tab_id).unwrap_or(&inst.shell_webview);

        // 1. Live HTTPS / TLS certificate inspection via WebView2 CDP + Windows CryptoAPI
        if url.to_ascii_lowercase().starts_with("https://") {
            if let Some(tab_wv) = inst.tab_webviews.get(&tab_id) {
                let sec_proxy = self.proxy.clone();
                let url_for_sec = url.clone();
                if inspect_tab_security(tab_wv, &url, move |info| {
                    let _ = sec_proxy.send_event(UserEvent::SiteSecurityLoaded {
                        win_id,
                        url: url_for_sec,
                        info,
                    });
                })
                .is_err()
                {
                    let mut fallback = SiteSecurityInfo::initial_for_url(&url, false);
                    fallback.loading = false;
                    let _ = self.proxy.send_event(UserEvent::SiteSecurityLoaded {
                        win_id,
                        url: url.clone(),
                        info: fallback,
                    });
                }
            } else {
                let mut fallback = SiteSecurityInfo::initial_for_url(&url, false);
                fallback.loading = false;
                let _ = self.proxy.send_event(UserEvent::SiteSecurityLoaded {
                    win_id,
                    url: url.clone(),
                    info: fallback,
                });
            }
        }

        // 2. Live cookies for the active URL via ICoreWebView2CookieManager::GetCookies
        if extract_site_origin(&url).is_some() {
            let ck_proxy = self.proxy.clone();
            let url_for_ck = url.clone();
            if get_webview2_cookies_for_url(target_wv, &url, move |res| {
                let cookies = res.unwrap_or_default();
                let _ = ck_proxy.send_event(UserEvent::SiteCookiesLoaded {
                    win_id,
                    url: url_for_ck,
                    cookies,
                });
            })
            .is_err()
            {
                let _ = self.proxy.send_event(UserEvent::SiteCookiesLoaded {
                    win_id,
                    url: url.clone(),
                    cookies: Vec::new(),
                });
            }
        }

        // 3. Native WebView2 non-default permissions (so prompt grants can be inspected & revoked!)
        let perm_proxy = self.proxy.clone();
        let _ = get_webview2_non_default_permissions(target_wv, move |res| {
            if let Ok(entries) = res {
                let _ = perm_proxy
                    .send_event(UserEvent::SiteProfilePermissionsLoaded { win_id, entries });
            }
        });
    }

    fn push_site_info_state(&self, win_id: u64) {
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        if !inst.site_info_open {
            return;
        }
        let Some(si_wv) = &inst.site_info_webview else {
            return;
        };
        let Some(active_tab) = self.session.window(win_id).and_then(|w| w.active_tab()) else {
            return;
        };

        let url = active_tab.url.clone();
        let is_internal = active_tab.is_internal();
        let origin = if is_internal {
            None
        } else {
            extract_site_origin(&url)
        };
        let domain = if is_internal {
            None
        } else {
            normalize_site_domain(&url)
        };

        let security = inst
            .site_info_security
            .as_ref()
            .filter(|(u, _)| u == &url)
            .map(|(_, s)| s.clone())
            .unwrap_or_else(|| SiteSecurityInfo::initial_for_url(&url, is_internal));

        let cookies = inst
            .site_info_cookies
            .as_ref()
            .filter(|(u, _)| u == &url)
            .map(|(_, c)| c.clone())
            .unwrap_or_default();

        let profile_for_domain: Vec<(SitePermissionKind, PermissionDecision)> = domain
            .as_deref()
            .map(|dom| {
                inst.site_info_profile_perms
                    .iter()
                    .filter(|(_, orig, _)| {
                        origin.as_deref().map(|o| orig.eq_ignore_ascii_case(o)).unwrap_or(false)
                            || normalize_site_domain(orig).as_deref() == Some(dom)
                    })
                    .map(|(k, _, d)| (*k, *d))
                    .collect()
            })
            .unwrap_or_default();

        let perm_store_arc = self.permissions_store_for_window(win_id);
        let permissions = perm_store_arc
            .read()
            .map(|guard| {
                build_site_permission_items(&guard, domain.as_deref(), &profile_for_domain)
            })
            .unwrap_or_default();

        let effective_theme = match self.effective_tao_theme(inst.is_private) {
            TaoTheme::Dark => "dark".to_string(),
            _ => "light".to_string(),
        };

        let snapshot = SiteInspectorSnapshot {
            url,
            origin,
            domain,
            is_internal,
            is_private: inst.is_private,
            effective_theme,
            accent_color: self.accent_css_for_window(win_id),
            global_block_popups: self.session.settings.block_popups,
            blocked_popup_url: inst.blocked_popup_url.clone(),
            security,
            cookies,
            cookies_loading: inst.site_info_cookies_loading,
            permissions,
            status_message: inst.site_info_status.clone(),
        };

        if let Ok(json) = serde_json::to_string(&snapshot) {
            let script = format!(
                "window.__chromanionSiteInfoRender && window.__chromanionSiteInfoRender({json});"
            );
            let _ = si_wv.evaluate_script(&script);
        }
    }

    fn sync_domain_permissions_to_webview_origin(&self, win_id: u64, tab_id: u64, url: &str) {
        let Some(origin) = extract_site_origin(url) else {
            return;
        };
        let Some(domain) = normalize_site_domain(url) else {
            return;
        };
        let overrides: Vec<(SitePermissionKind, PermissionDecision)> = {
            let store_arc = self.permissions_store_for_window(win_id);
            let Ok(guard) = store_arc.read() else {
                return;
            };
            let dom_perms = guard.get_domain(&domain);
            if dom_perms.is_all_default() {
                return;
            }
            SitePermissionKind::WEBVIEW2_KINDS
                .iter()
                .filter_map(|&k| {
                    let d = dom_perms.get(k);
                    if d.is_default() {
                        None
                    } else {
                        Some((k, d))
                    }
                })
                .collect()
        };
        if overrides.is_empty() {
            return;
        }
        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let host_wv = inst.tab_webviews.get(&tab_id).unwrap_or(&inst.shell_webview);
        for (kind, decision) in overrides {
            let _ = set_webview2_permission_state(host_wv, kind, &origin, decision, |_| {});
        }
    }

    fn apply_site_permission_change(
        &mut self,
        win_id: u64,
        domain: String,
        origin: Option<String>,
        kind: SitePermissionKind,
        decision: PermissionDecision,
    ) {
        let Some(norm_domain) = normalize_site_domain(&domain) else {
            return;
        };
        let is_private = self.session.is_window_private(win_id);
        let store_arc = self.permissions_store_for_window(win_id);
        if let Ok(mut guard) = store_arc.write() {
            guard.set(&norm_domain, kind, decision);
        }
        if !is_private {
            self.save_site_permissions();
        }

        if kind.is_webview2_native() {
            let mut target_origins: Vec<String> = Vec::new();
            if let Some(o) = origin.as_deref().and_then(extract_site_origin) {
                target_origins.push(o);
            }
            if let Some(inst) = self.windows.get_mut(&win_id) {
                for (k, orig, _) in &inst.site_info_profile_perms {
                    if *k == kind
                        && normalize_site_domain(orig).as_deref() == Some(norm_domain.as_str())
                        && !target_origins.iter().any(|x| x.eq_ignore_ascii_case(orig))
                    {
                        target_origins.push(orig.clone());
                    }
                }
                inst.site_info_profile_perms.retain(|(k, orig, _)| {
                    !(*k == kind
                        && normalize_site_domain(orig).as_deref() == Some(norm_domain.as_str()))
                });
                if !decision.is_default() {
                    if let Some(first) = target_origins.first() {
                        inst.site_info_profile_perms
                            .push((kind, first.clone(), decision));
                    }
                }
            }
            if target_origins.is_empty() {
                target_origins.push(format!("https://{norm_domain}"));
                target_origins.push(format!("http://{norm_domain}"));
            }
            if let Some(inst) = self.windows.get(&win_id) {
                let active_tab_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
                let host_wv = active_tab_id
                    .and_then(|tid| inst.tab_webviews.get(&tid))
                    .unwrap_or(&inst.shell_webview);
                for orig in &target_origins {
                    let _ = set_webview2_permission_state(host_wv, kind, orig, decision, |_| {});
                }
            }
        }

        if is_private {
            self.push_ui_state(win_id);
        } else {
            self.push_ui_state_all();
        }
    }

    fn clear_site_permissions_for_domain(
        &mut self,
        win_id: u64,
        domain: String,
        origin: Option<String>,
    ) {
        let Some(norm_domain) = normalize_site_domain(&domain) else {
            return;
        };
        let is_private = self.session.is_window_private(win_id);
        let store_arc = self.permissions_store_for_window(win_id);
        if let Ok(mut guard) = store_arc.write() {
            guard.clear_domain(&norm_domain);
        }
        if !is_private {
            self.save_site_permissions();
        }

        let mut target_origins: Vec<String> = Vec::new();
        if let Some(o) = origin.as_deref().and_then(extract_site_origin) {
            target_origins.push(o);
        }
        if let Some(inst) = self.windows.get_mut(&win_id) {
            for (_, orig, _) in &inst.site_info_profile_perms {
                if normalize_site_domain(orig).as_deref() == Some(norm_domain.as_str())
                    && !target_origins.iter().any(|x| x.eq_ignore_ascii_case(orig))
                {
                    target_origins.push(orig.clone());
                }
            }
            inst.site_info_profile_perms.retain(|(_, orig, _)| {
                normalize_site_domain(orig).as_deref() != Some(norm_domain.as_str())
            });
            inst.site_info_status = Some(format!("Permissions révoquées pour {norm_domain}."));
        }
        if target_origins.is_empty() {
            target_origins.push(format!("https://{norm_domain}"));
            target_origins.push(format!("http://{norm_domain}"));
        }

        if let Some(inst) = self.windows.get(&win_id) {
            let active_tab_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
            let host_wv = active_tab_id
                .and_then(|tid| inst.tab_webviews.get(&tid))
                .unwrap_or(&inst.shell_webview);
            for orig in &target_origins {
                for &kind in SitePermissionKind::WEBVIEW2_KINDS {
                    let _ = set_webview2_permission_state(
                        host_wv,
                        kind,
                        orig,
                        PermissionDecision::Default,
                        |_| {},
                    );
                }
            }
        }

        if is_private {
            self.push_ui_state(win_id);
        } else {
            self.push_ui_state_all();
        }
    }

    fn clear_all_site_permissions(&mut self, win_id: u64) {
        let is_private = self.session.is_window_private(win_id);
        let domains_before: Vec<String> = {
            let store_arc = self.permissions_store_for_window(win_id);
            let Ok(mut guard) = store_arc.write() else {
                return;
            };
            let doms = guard.domains.keys().cloned().collect();
            guard.clear_all();
            doms
        };
        if !is_private {
            self.save_site_permissions();
        }
        if let Some(inst) = self.windows.get(&win_id) {
            let host_wv = &inst.shell_webview;
            for dom in &domains_before {
                for scheme in ["https", "http"] {
                    let orig = format!("{scheme}://{dom}");
                    for &kind in SitePermissionKind::WEBVIEW2_KINDS {
                        let _ = set_webview2_permission_state(
                            host_wv,
                            kind,
                            &orig,
                            PermissionDecision::Default,
                            |_| {},
                        );
                    }
                }
            }
        }
        if let Some(inst) = self.windows.get_mut(&win_id) {
            inst.site_info_profile_perms.clear();
        }
        if !is_private {
            self.settings_status = Some("Toutes les permissions par domaine ont été révoquées.".to_string());
            self.push_ui_state_all();
        } else {
            self.push_ui_state(win_id);
        }
    }

    fn close_app_menu(&mut self, win_id: u64, from_blur: bool) {
        let was_open = if let Some(inst) = self.windows.get_mut(&win_id) {
            if inst.menu_open {
                if from_blur
                    && inst
                        .menu_opened_at
                        .map(|t| t.elapsed() < Duration::from_millis(220))
                        .unwrap_or(false)
                {
                    return;
                }
                inst.menu_open = false;
                inst.menu_opened_at = None;
                if from_blur {
                    inst.menu_blur_closed_at = Some(Instant::now());
                } else {
                    inst.menu_blur_closed_at = None;
                }
                if let Some(mwv) = &inst.menu_webview {
                    let _ = mwv.set_visible(false);
                    #[cfg(target_os = "windows")]
                    let _ = mwv.set_memory_usage_level(MemoryUsageLevel::Low);
                }
                true
            } else {
                false
            }
        } else {
            false
        };
        if was_open {
            if !from_blur {
                let active_ext_id = self
                    .session
                    .window(win_id)
                    .and_then(|w| w.active_tab())
                    .filter(|t| !t.is_internal())
                    .map(|t| t.id);
                if !self.headless {
                    if let Some(inst) = self.windows.get(&win_id) {
                        if let Some(wv) = active_ext_id.and_then(|tid| inst.tab_webviews.get(&tid)) {
                            let _ = wv.focus();
                        } else {
                            let _ = inst.shell_webview.focus();
                        }
                    }
                }
            }
            self.push_ui_state(win_id);
        }
    }

    fn toggle_app_menu(&mut self, win_id: u64) {
        let (is_open, recently_blur_closed) = match self.windows.get_mut(&win_id) {
            Some(inst) => {
                let recent = inst
                    .menu_blur_closed_at
                    .map(|t| t.elapsed() < Duration::from_millis(280))
                    .unwrap_or(false);
                if recent {
                    inst.menu_blur_closed_at = None;
                }
                (inst.menu_open, recent)
            }
            None => return,
        };
        if is_open {
            self.close_app_menu(win_id, false);
            return;
        }
        if recently_blur_closed {
            return;
        }

        // Open floating app-menu WebView directly over the active tab without hiding the page!
        self.close_site_info(win_id, false);
        self.close_extension_popup(win_id);
        let need_create = self
            .windows
            .get(&win_id)
            .map(|inst| inst.menu_webview.is_none())
            .unwrap_or(false);

        if need_create {
            let (is_private, is_dark, rect, mw, mh, scale) = match self.windows.get(&win_id) {
                Some(inst) => {
                    let (r, mw, mh) = inst.app_menu_rect(&self.session.settings);
                    let dark = matches!(self.effective_tao_theme(inst.is_private), TaoTheme::Dark);
                    (
                        inst.is_private,
                        dark,
                        r,
                        mw,
                        mh,
                        inst.window.scale_factor(),
                    )
                }
                None => return,
            };

            let menu_url = if cfg!(target_os = "windows") {
                "http://chromanion-ui.localhost/app-menu.html"
            } else {
                "chromanion-ui://localhost/app-menu.html"
            };
            let bg_rgba = if is_private {
                (31, 28, 43, 255)
            } else if is_dark {
                (30, 32, 38, 255)
            } else {
                (255, 255, 255, 255)
            };

            let proxy = self.proxy.clone();
            let builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
                .with_incognito(is_private)
                .with_background_color(bg_rgba)
                .with_focused(!self.headless)
                .with_custom_protocol("chromanion-ui".into(), move |_id, req| {
                    let path = req.uri().path();
                    if path == "/logo.png" {
                        Response::builder()
                            .header(CONTENT_TYPE, "image/png")
                            .body(Cow::Borrowed(LOGO_PNG))
                            .unwrap()
                    } else {
                        Response::builder()
                            .header(CONTENT_TYPE, "text/html; charset=utf-8")
                            .body(Cow::Borrowed(APP_MENU_HTML.as_bytes()))
                            .unwrap()
                    }
                })
                .with_url(menu_url)
                .with_bounds(rect)
                .with_ipc_handler(move |req| {
                    let _ = proxy.send_event(UserEvent::UiMessage {
                        win_id,
                        body: req.into_body(),
                    });
                });

            #[cfg(target_os = "windows")]
            let builder = builder
                .with_browser_extensions_enabled(true)
                .with_additional_browser_args(WEBVIEW2_LIGHTWEIGHT_ARGS);

            let res = {
                let Some(inst) = self.windows.get(&win_id) else {
                    return;
                };
                builder.build_as_child(&inst.window)
            };

            match res {
                Ok(mwv) => {
                    #[cfg(target_os = "windows")]
                    bring_webview_to_top_rounded(&mwv, mw, mh, scale, 10.0);
                    let _ = mwv.set_visible(true);
                    if !self.headless {
                        let _ = mwv.focus();
                    }
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        inst.menu_webview = Some(mwv);
                        inst.menu_open = true;
                        inst.menu_opened_at = Some(Instant::now());
                        inst.menu_blur_closed_at = None;
                    }
                    self.push_ui_state(win_id);
                }
                Err(err) => {
                    eprintln!("[chromanion] failed to create floating app-menu webview: {err}");
                }
            }
        } else {
            if let Some(inst) = self.windows.get_mut(&win_id) {
                let (rect, mw, mh) = inst.app_menu_rect(&self.session.settings);
                let scale = inst.window.scale_factor();
                inst.menu_open = true;
                inst.menu_opened_at = Some(Instant::now());
                inst.menu_blur_closed_at = None;
                if let Some(mwv) = &inst.menu_webview {
                    #[cfg(target_os = "windows")]
                    let _ = mwv.set_memory_usage_level(MemoryUsageLevel::Normal);
                    let _ = mwv.set_bounds(rect);
                    #[cfg(target_os = "windows")]
                    bring_webview_to_top_rounded(mwv, mw, mh, scale, 10.0);
                    let _ = mwv.set_visible(true);
                    if !self.headless {
                        let _ = mwv.focus();
                    }
                }
            }
            self.push_ui_state(win_id);
        }
    }

    fn resize_all_windows(&self) {
        let ids: Vec<u64> = self.windows.keys().copied().collect();
        for id in ids {
            self.resize_window(id);
        }
    }

    fn close_extension_popup(&mut self, win_id: u64) {
        let closed = if let Some(inst) = self.windows.get_mut(&win_id) {
            inst.popup_size = (POPUP_WIDTH, POPUP_HEIGHT);
            if let Some((_, wv)) = inst.popup_webview.take() {
                let _ = wv.set_visible(false);
                drop(wv);
                true
            } else {
                false
            }
        } else {
            false
        };
        if closed {
            self.push_ui_state(win_id);
        }
    }

    fn close_all_extension_popups(&mut self, only_key: Option<&str>) {
        let ids: Vec<u64> = self.windows.keys().copied().collect();
        for wid in ids {
            let matches = self
                .windows
                .get(&wid)
                .and_then(|w| w.popup_webview.as_ref())
                .map(|(k, _)| only_key.map(|ok| ok == k).unwrap_or(true))
                .unwrap_or(false);
            if matches {
                self.close_extension_popup(wid);
            }
        }
    }

    fn resize_extension_popup(&mut self, win_id: u64, width: f64, height: f64) {
        let Some(inst) = self.windows.get_mut(&win_id) else {
            return;
        };
        if inst.popup_webview.is_none() {
            return;
        }
        inst.popup_size = (
            width.clamp(POPUP_MIN_WIDTH, POPUP_MAX_WIDTH),
            height.clamp(POPUP_MIN_HEIGHT, POPUP_MAX_HEIGHT),
        );
        let (rect, pw, ph) = inst.popup_rect(&self.session.settings);
        let scale = inst.window.scale_factor();
        if let Some((_, popup_wv)) = &inst.popup_webview {
            let _ = popup_wv.set_bounds(rect);
            #[cfg(target_os = "windows")]
            bring_webview_to_top_rounded(popup_wv, pw, ph, scale, 10.0);
        }
    }

    fn is_extension_allowed_in_window(&self, win_id: u64, key: &str) -> bool {
        let is_private = self.session.is_window_private(win_id);
        self.ext_manager
            .read()
            .ok()
            .and_then(|m| {
                m.find(key)
                    .map(|e| e.enabled && (!is_private || e.allow_in_private))
            })
            .unwrap_or(false)
    }

    fn wv2_id_for_window(&self, win_id: u64, key: &str) -> Option<String> {
        if self.session.is_window_private(win_id) {
            self.private_ext_wv2_ids.get(key).cloned()
        } else {
            self.ext_manager
                .read()
                .ok()
                .and_then(|m| m.find(key).and_then(|e| e.wv2_id.clone()))
        }
    }

    fn resolve_side_panel_options(&self, key: &str, tab_id: Option<u64>) -> (Option<String>, bool) {
        let manifest_path = self
            .ext_manager
            .read()
            .ok()
            .and_then(|m| m.find(key).and_then(|e| e.default_side_panel.clone()));
        let sp = self.side_panel_states.get(key);
        let tab_ov = tab_id.and_then(|tid| sp.and_then(|s| s.tab_overrides.get(&tid)));

        let path = tab_ov
            .and_then(|t| t.path.clone())
            .or_else(|| sp.and_then(|s| s.default_path.clone()))
            .or(manifest_path.clone())
            .filter(|s| !s.trim().is_empty());

        let enabled = tab_ov
            .and_then(|t| t.enabled)
            .or_else(|| sp.and_then(|s| s.default_enabled))
            .unwrap_or_else(|| path.is_some());

        (path, enabled)
    }

    fn close_side_panel(&mut self, win_id: u64) {
        let closed_key = if let Some(inst) = self.windows.get_mut(&win_id) {
            if let Some(sp) = inst.side_panel.take() {
                let _ = sp.webview.set_visible(false);
                drop(sp.webview);
                Some(sp.ext_key)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(ext_key) = closed_key {
            self.resize_window(win_id);
            self.push_ui_state(win_id);
            self.bridge.broadcast_event(
                "sidePanel.onClosed",
                json!({ "windowId": win_id }),
                Some(&ext_key),
            );
        }
    }

    fn close_all_side_panels(&mut self, only_key: Option<&str>) {
        let ids: Vec<u64> = self.windows.keys().copied().collect();
        for wid in ids {
            let matches = self
                .windows
                .get(&wid)
                .and_then(|w| w.side_panel.as_ref())
                .map(|sp| only_key.map(|ok| ok == sp.ext_key).unwrap_or(true))
                .unwrap_or(false);
            if matches {
                self.close_side_panel(wid);
            }
        }
    }

    fn open_extension_side_panel(
        &mut self,
        win_id: u64,
        key: &str,
        tab_id_opt: Option<u64>,
    ) -> Result<(), String> {
        if !self.is_extension_allowed_in_window(win_id, key) {
            return Err("Extension désactivée ou non autorisée dans cette fenêtre.".into());
        }
        let is_private = self.session.is_window_private(win_id);
        let active_tab_id = tab_id_opt
            .or_else(|| self.session.window(win_id).and_then(|w| w.active_tab_id()));
        let (path_opt, enabled) = self.resolve_side_panel_options(key, active_tab_id);
        if !enabled {
            return Err("Le panneau latéral est désactivé pour cet onglet.".into());
        }
        let wv2_id = self.wv2_id_for_window(win_id, key);
        let url = self
            .ext_manager
            .read()
            .ok()
            .and_then(|m| {
                m.find(key)
                    .and_then(|e| e.side_panel_url_for_wv2(wv2_id.as_deref(), path_opt.as_deref()))
            })
            .ok_or_else(|| "Aucun panneau latéral configuré pour cette extension.".to_string())?;

        self.close_app_menu(win_id, false);
        self.close_site_info(win_id, false);
        self.close_extension_popup(win_id);

        // If the same extension's side panel is already open on this window, navigate or keep it
        if let Some(inst) = self.windows.get_mut(&win_id) {
            if let Some(sp) = &mut inst.side_panel {
                if sp.ext_key == key {
                    if sp.url != url {
                        let _ = sp.webview.load_url(&url);
                        sp.url = url;
                    }
                    if !inst.overlay_open {
                        let _ = sp.webview.set_visible(true);
                    }
                    self.resize_window(win_id);
                    self.push_ui_state(win_id);
                    return Ok(());
                }
            }
        }

        // Close any other extension's side panel in this window first
        if self
            .windows
            .get(&win_id)
            .map(|w| w.side_panel.is_some())
            .unwrap_or(false)
        {
            self.close_side_panel(win_id);
        }

        let Some(inst) = self.windows.get(&win_id) else {
            return Err("Fenêtre introuvable.".into());
        };
        let (x, y, cw, ch) = inst.content_area_geometry(&self.session.settings);
        let sp_w = SIDE_PANEL_DEFAULT_WIDTH
            .min((cw - 280.0).max(SIDE_PANEL_MIN_WIDTH))
            .min(cw.max(1.0));
        let sp_rect = Rect {
            position: WryLogicalPosition::new((x + cw - sp_w).max(x), y + SIDE_PANEL_HEADER_HEIGHT)
                .into(),
            size: WryLogicalSize::new(sp_w, (ch - SIDE_PANEL_HEADER_HEIGHT).max(1.0)).into(),
        };
        let init_script = format!(
            "window.__chromanionIsSidePanel = true; window.__chromanionIsPrivate = {};",
            if is_private { "true" } else { "false" }
        );
        let sp_proxy = self.proxy.clone();
        let builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
            .with_incognito(is_private)
            .with_focused(!self.headless)
            .with_url(&url)
            .with_bounds(sp_rect)
            .with_initialization_script(&init_script)
            .with_new_window_req_handler(move |new_url, _features| {
                let _ = sp_proxy.send_event(UserEvent::SidePanelNewWindow {
                    win_id,
                    url: new_url,
                });
                NewWindowResponse::Deny
            });
        #[cfg(target_os = "windows")]
        let builder = builder
            .with_browser_extensions_enabled(true)
            .with_additional_browser_args(WEBVIEW2_LIGHTWEIGHT_ARGS);

        let overlay_open = inst.overlay_open;
        match builder.build_as_child(&inst.window) {
            Ok(wv) => {
                let _ = wv.set_visible(!overlay_open);
                if let Some(inst_mut) = self.windows.get_mut(&win_id) {
                    inst_mut.side_panel = Some(SidePanelInstance {
                        ext_key: key.to_string(),
                        url,
                        width: sp_w,
                        webview: wv,
                    });
                }
                self.resize_window(win_id);
                self.push_ui_state(win_id);
                self.bridge.broadcast_event(
                    "sidePanel.onOpened",
                    json!({ "windowId": win_id, "tabId": active_tab_id }),
                    Some(key),
                );
                Ok(())
            }
            Err(err) => Err(format!("Erreur ouverture panneau latéral : {err}")),
        }
    }

    fn sync_side_panel_for_active_tab(&mut self, win_id: u64) {
        let Some(ext_key) = self
            .windows
            .get(&win_id)
            .and_then(|w| w.side_panel.as_ref())
            .map(|sp| sp.ext_key.clone())
        else {
            return;
        };
        let active_tab_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
        let (path_opt, enabled) = self.resolve_side_panel_options(&ext_key, active_tab_id);
        if !enabled {
            self.close_side_panel(win_id);
            return;
        }
        let wv2_id = self.wv2_id_for_window(win_id, &ext_key);
        let next_url = self.ext_manager.read().ok().and_then(|m| {
            m.find(&ext_key)
                .and_then(|e| e.side_panel_url_for_wv2(wv2_id.as_deref(), path_opt.as_deref()))
        });
        if let Some(url) = next_url {
            if let Some(inst) = self.windows.get_mut(&win_id) {
                if let Some(sp) = &mut inst.side_panel {
                    if sp.url != url {
                        let _ = sp.webview.load_url(&url);
                        sp.url = url;
                    }
                }
            }
        }
    }

    fn click_extension_action(&mut self, win_id: u64, key: &str) {
        if !self.is_extension_allowed_in_window(win_id, key) {
            return;
        }
        let open_sp_on_click = self
            .side_panel_states
            .get(key)
            .map(|s| s.open_panel_on_action_click)
            .unwrap_or(false);
        if open_sp_on_click {
            let already_open = self
                .windows
                .get(&win_id)
                .and_then(|w| w.side_panel.as_ref())
                .map(|sp| sp.ext_key == key)
                .unwrap_or(false);
            if already_open {
                self.close_side_panel(win_id);
            } else {
                let _ = self.open_extension_side_panel(win_id, key, None);
            }
            return;
        }
        self.open_extension_popup(win_id, key);
    }

    fn handle_extension_command(&mut self, win_id: u64, ext_key: &str, command: &str) {
        if !self.is_extension_allowed_in_window(win_id, ext_key) {
            return;
        }
        if command == "_execute_action" || command == "_execute_browser_action" {
            self.click_extension_action(win_id, ext_key);
            return;
        }
        let active_tab_json = self
            .session
            .window(win_id)
            .and_then(|w| {
                w.active_tab()
                    .map(|t| self.tab_to_chrome_json(win_id, w.active_workspace_id, t))
            })
            .unwrap_or(Value::Null);
        self.bridge.broadcast_event(
            "commands.onCommand",
            json!({ "command": command, "tab": active_tab_json }),
            Some(ext_key),
        );
    }

    fn start_extension_update_check(&mut self, manual: bool) {
        if self.ext_update_checking {
            return;
        }
        let has_store_exts = self
            .ext_manager
            .read()
            .map(|m| m.extensions.iter().any(|e| e.source == "store"))
            .unwrap_or(false);
        if !has_store_exts {
            if manual {
                self.ext_status =
                    Some("Aucune extension du Chrome Web Store à mettre à jour.".to_string());
                self.push_ui_state_all();
            }
            return;
        }

        self.ext_update_checking = true;
        if manual {
            self.ext_status = Some("Vérification des mises à jour d'extensions…".to_string());
        }
        self.push_ui_state_all();

        let data_dir = self.data_dir.clone();
        let bridge_url = self.bridge.base_url();
        let bridge_token = self.bridge.token.clone();
        let proxy = self.proxy.clone();

        std::thread::Builder::new()
            .name("chromanion-ext-updater".into())
            .spawn(move || {
                let mgr = ExtensionManager::load(&data_dir);
                match mgr.check_and_stage_store_updates(&bridge_url, &bridge_token) {
                    Ok((checked, updates)) => {
                        let _ = proxy.send_event(UserEvent::ExtensionUpdatesChecked {
                            manual,
                            checked,
                            result: Ok(updates),
                        });
                    }
                    Err(err) => {
                        let _ = proxy.send_event(UserEvent::ExtensionUpdatesChecked {
                            manual,
                            checked: 0,
                            result: Err(err),
                        });
                    }
                }
            })
            .ok();
    }

    fn maybe_schedule_auto_extension_update(&mut self) {
        if !self.session.settings.auto_update_extensions || self.ext_update_checking {
            return;
        }
        // Respect strict zero-network-before-focus invariant
        if !self
            .windows
            .values()
            .any(|w| !w.is_private && w.has_ever_focused)
        {
            return;
        }
        let delay_override_ms = std::env::var("CHROMANION_EXT_UPDATE_DELAY_MS")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok());
        let min_delay = match delay_override_ms {
            Some(ms) => Duration::from_millis(ms),
            None => Duration::from_secs(EXT_AUTO_UPDATE_STARTUP_DELAY_SECS),
        };
        if self.startup_instant.elapsed() < min_delay {
            return;
        }
        let (has_store_exts, last_check) = self
            .ext_manager
            .read()
            .map(|m| {
                (
                    m.extensions.iter().any(|e| e.source == "store"),
                    m.last_update_check,
                )
            })
            .unwrap_or((false, 0));
        if !has_store_exts {
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let due = if delay_override_ms.is_some() {
            last_check == 0
        } else {
            now.saturating_sub(last_check) >= EXT_AUTO_UPDATE_INTERVAL_SECS
        };
        if due {
            self.start_extension_update_check(false);
        }
    }

    fn open_extension_popup(&mut self, win_id: u64, key: &str) {
        if !self.is_extension_allowed_in_window(win_id, key) {
            return;
        }
        let is_private = self.session.is_window_private(win_id);
        if self
            .windows
            .get(&win_id)
            .and_then(|w| w.popup_webview.as_ref())
            .map(|(k, _)| k == key)
            .unwrap_or(false)
        {
            self.close_extension_popup(win_id);
            return;
        }
        self.close_app_menu(win_id, false);
        self.close_site_info(win_id, false);
        self.close_extension_popup(win_id);

        let active_tab_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
        let tab_popup_override = active_tab_id
            .and_then(|tid| self.action_tab_overrides.get(&(key.to_string(), tid)))
            .and_then(|ov| ov.popup.as_deref());

        let wv2_id = self.wv2_id_for_window(win_id, key);
        let popup_url = self.ext_manager.read().ok().and_then(|m| {
            m.find(key)
                .and_then(|e| e.popup_url_for_wv2(wv2_id.as_deref(), tab_popup_override))
        });

        let Some(url) = popup_url else {
            // If the extension has no popup but has a default side panel, open the side panel;
            // otherwise dispatch `chrome.action.onClicked`.
            let active_tab_json = self
                .session
                .window(win_id)
                .and_then(|w| {
                    w.active_tab()
                        .map(|t| self.tab_to_chrome_json(win_id, w.active_workspace_id, t))
                })
                .unwrap_or(Value::Null);
            self.bridge.broadcast_event(
                "action.onClicked",
                json!({ "tab": active_tab_json }),
                Some(key),
            );
            return;
        };

        let Some(inst) = self.windows.get(&win_id) else {
            return;
        };
        let (bounds, pw, ph) = inst.popup_rect(&self.session.settings);
        let scale = inst.window.scale_factor();
        let popup_proxy = self.proxy.clone();
        let init_script = format!(
            "window.__chromanionIsPopup = true; window.__chromanionIsPrivate = {};",
            if is_private { "true" } else { "false" }
        );

        let builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
            .with_incognito(is_private)
            .with_focused(!self.headless)
            .with_url(&url)
            .with_bounds(bounds)
            .with_initialization_script(&init_script)
            .with_new_window_req_handler(move |new_url, _features| {
                let _ = popup_proxy.send_event(UserEvent::PopupNewWindow {
                    win_id,
                    url: new_url,
                });
                NewWindowResponse::Deny
            });
        #[cfg(target_os = "windows")]
        let builder = builder
            .with_browser_extensions_enabled(true)
            .with_additional_browser_args(WEBVIEW2_LIGHTWEIGHT_ARGS);

        let res = builder.build_as_child(&inst.window);
        match res {
            Ok(wv) => {
                #[cfg(target_os = "windows")]
                bring_webview_to_top_rounded(&wv, pw, ph, scale, 10.0);
                let _ = wv.set_visible(true);
                if !self.headless {
                    let _ = wv.focus();
                }
                if let Some(inst_mut) = self.windows.get_mut(&win_id) {
                    inst_mut.popup_webview = Some((key.to_string(), wv));
                }
                self.push_ui_state(win_id);
            }
            Err(err) => {
                self.ext_status = Some(format!("Erreur ouverture popup : {err}"));
                self.push_ui_state(win_id);
            }
        }
    }

    fn ensure_extensions_loaded_into_webview2(&mut self) {
        if self.extensions_loaded_in_wv2 {
            return;
        }
        let Some(shell_wv) = self.any_normal_shell_webview() else {
            return;
        };

        let entries: Vec<(String, PathBuf, bool)> = self
            .ext_manager
            .read()
            .map(|m| {
                m.extensions
                    .iter()
                    .map(|e| (e.key.clone(), m.staged_dir(&e.key), e.enabled))
                    .collect()
            })
            .unwrap_or_default();

        for (key, dir, _enabled) in entries {
            if !dir.join("manifest.json").exists() {
                continue;
            }
            let proxy = self.proxy.clone();
            let k_clone = key.clone();
            if let Err(err) = add_extension_to_webview2(shell_wv, &dir, move |result| {
                let _ = proxy.send_event(UserEvent::ExtensionLoadedInWebView2 {
                    key: k_clone,
                    result,
                    from_install: false,
                });
            }) {
                eprintln!("[chromanion] failed to load extension {key}: {err}");
            }
        }
        self.extensions_loaded_in_wv2 = true;
    }

    /// Core lazy-loading synchronizer for a specific window:
    /// - Never spawns ANY tab WebView in this window while it has never received focus
    ///   (protects both minimized startup AND background restored windows in multi-window!).
    /// - Hides all non-active WebViews without destroying them (`MemoryUsageLevel::Low`).
    /// - Spawns a child WebView ONLY for the single currently visible active external tab
    ///   using `.with_incognito(is_private)`.
    fn sync_active_webview(&mut self, win_id: u64) {
        let Some((has_ever_focused, window_focused, window_minimized, overlay_open, is_private)) =
            self.windows.get(&win_id).map(|w| {
                (
                    w.has_ever_focused,
                    w.window_focused,
                    w.window_minimized,
                    w.overlay_open,
                    w.is_private,
                )
            })
        else {
            return;
        };

        // Strict focus gate per window: unfocused/minimized restored windows stay at 0 WebViews.
        if !has_ever_focused && (!window_focused || window_minimized) {
            return;
        }

        let active_info = self
            .session
            .window(win_id)
            .and_then(|w| w.active_tab())
            .map(|t| (t.id, t.url.clone(), t.is_internal()));
        let active_id = active_info.as_ref().map(|(id, _, _)| *id);

        if let Some(inst) = self.windows.get(&win_id) {
            for (&tid, wv) in &inst.tab_webviews {
                if Some(tid) != active_id || overlay_open {
                    let _ = wv.set_visible(false);
                    #[cfg(target_os = "windows")]
                    if Some(tid) != active_id {
                        let _ = wv.set_memory_usage_level(MemoryUsageLevel::Low);
                    }
                }
            }
            if let Some(sp) = &inst.side_panel {
                if overlay_open {
                    let _ = sp.webview.set_visible(false);
                } else {
                    if let Some(sp_rect) = inst.side_panel_rect(&self.session.settings) {
                        let _ = sp.webview.set_bounds(sp_rect);
                    }
                    let _ = sp.webview.set_visible(true);
                }
            }
        }

        if overlay_open {
            self.close_extension_popup(win_id);
            if !self.headless {
                if let Some(inst) = self.windows.get(&win_id) {
                    let _ = inst.shell_webview.focus();
                }
            }
            return;
        }

        let Some((tab_id, url, is_internal)) = active_info else {
            return;
        };

        if is_internal {
            if let Some(inst) = self.windows.get(&win_id) {
                if let Some(wv) = inst.tab_webviews.get(&tab_id) {
                    let _ = wv.set_visible(false);
                }
            }
            return;
        }

        if let Some(inst) = self.windows.get(&win_id) {
            let bounds = inst.content_rect(&self.session.settings);
            if let Some(existing) = inst.tab_webviews.get(&tab_id) {
                #[cfg(target_os = "windows")]
                let _ = existing.set_memory_usage_level(MemoryUsageLevel::Normal);
                let _ = existing.set_bounds(bounds);
                let _ = existing.set_visible(true);
                return;
            }
        }

        // First display of a deferred tab: spawn its child WebView on this window now!
        let bounds = match self.windows.get(&win_id) {
            Some(inst) => inst.content_rect(&self.session.settings),
            None => return,
        };
        match self.spawn_tab_webview(win_id, tab_id, &url, bounds, is_private) {
            Ok(wv) => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    inst.tab_webviews.insert(tab_id, wv);
                }
                self.session
                    .set_tab_load_state(tab_id, TabLoadState::Loading);
                if let Some(w) = self.session.window_mut(win_id) {
                    w.stamp_active_tab_now();
                }
            }
            Err(err) => {
                eprintln!("[chromanion] failed to spawn webview for tab {tab_id}: {err}");
            }
        }
    }

    fn spawn_tab_webview(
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

        let builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
            .with_incognito(is_private)
            .with_focused(!self.headless)
            .with_url(url)
            .with_bounds(bounds)
            .with_initialization_script(CONTENT_INIT_SCRIPT)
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
        let builder = builder
            .with_browser_extensions_enabled(true)
            .with_additional_browser_args(WEBVIEW2_LIGHTWEIGHT_ARGS);

        let window = &self.windows.get(&win_id).expect("window exists").window;
        let wv = builder.build_as_child(window)?;
        let (zoom_ov, muted) = self
            .session
            .find_tab(tab_id)
            .map(|(_, _, t)| (t.zoom_percent, t.is_muted))
            .unwrap_or((None, false));
        apply_tab_webview_settings(&wv, &self.session.settings, zoom_ov, muted);
        let dl_proxy = self.proxy.clone();
        if let Err(err) = attach_webview2_download_handler(
            &wv,
            Arc::clone(&self.download_dir_shared),
            Arc::clone(&self.next_download_id),
            move |event| {
                let _ = dl_proxy.send_event(UserEvent::DownloadEvent { is_private, event });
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
        let accel_proxy = self.proxy.clone();
        if let Err(err) = attach_webview2_accelerator_handler(
            &wv,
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
        Ok(wv)
    }

    fn remove_tab_webview_anywhere(&mut self, tab_id: u64) -> Option<u64> {
        for (&wid, inst) in &mut self.windows {
            if let Some(wv) = inst.tab_webviews.remove(&tab_id) {
                let _ = wv.set_visible(false);
                drop(wv);
                return Some(wid);
            }
        }
        None
    }

    fn run_memory_saver_sweep(&mut self) {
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

        // 3. Measure live process-tree RAM
        let new_res = measure_browser_ram();
        let ram_changed = new_res.total_ram_mb != self.resources.total_ram_mb
            || new_res.process_count != self.resources.process_count;
        if ram_changed {
            self.resources = new_res;
        }

        let all_ids: Vec<u64> = self.windows.keys().copied().collect();
        for wid in all_ids {
            let viewing_settings = self
                .session
                .window(wid)
                .and_then(|w| w.active_tab())
                .map(|t| t.url.to_ascii_lowercase().starts_with(state::SETTINGS_URL))
                .unwrap_or(false);
            let overlay = self
                .windows
                .get(&wid)
                .map(|w| w.overlay_open)
                .unwrap_or(false);
            if ram_changed || changed_windows.contains(&wid) || overlay || viewing_settings {
                self.push_ui_state(wid);
            }
        }

        // 4. Periodically check for Chrome Web Store extension updates (if enabled & focused)
        self.maybe_schedule_auto_extension_update();
    }

    fn apply_mutation(&mut self, win_id: u64, mutation: StateMutation) {
        for tid in &mutation.destroy_webviews {
            self.remove_tab_webview_anywhere(*tid);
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
        }
        if mutation.active_tab_changed {
            if let Some(inst) = self.windows.get_mut(&win_id) {
                inst.blocked_popup_url = None;
            }
            self.close_app_menu(win_id, false);
            self.close_site_info(win_id, false);
            self.close_extension_popup(win_id);
            self.sync_side_panel_for_active_tab(win_id);
            self.sync_active_webview(win_id);
            if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                self.bridge.broadcast_event(
                    "tabs.onActivated",
                    json!({ "tabId": aid, "windowId": win_id }),
                    None,
                );
            }
        }
        self.push_ui_state(win_id);
        if mutation.dirty {
            self.save_session();
        }
    }

    fn navigate_active_tab(&mut self, win_id: u64, raw_input: &str) {
        let resolved_raw = resolve_address(raw_input, &self.session.settings.search_engine_url);
        let resolved =
            upgrade_url_https_if_needed(&resolved_raw, self.session.settings.https_only_mode);
        let Some(tab_id) = self.session.window(win_id).and_then(|w| w.active_tab_id()) else {
            return;
        };

        if let Some(inst) = self.windows.get_mut(&win_id) {
            inst.overlay_open = false;
            inst.blocked_popup_url = None;
        }
        self.close_app_menu(win_id, false);
        self.close_site_info(win_id, false);
        self.close_extension_popup(win_id);
        self.session.update_tab_url(tab_id, resolved.clone());

        if is_internal_url(&resolved) {
            self.remove_tab_webview_anywhere(tab_id);
            self.session
                .set_tab_load_state(tab_id, TabLoadState::Internal);
        } else {
            let navigated_existing = if let Some(inst) = self.windows.get(&win_id) {
                if let Some(wv) = inst.tab_webviews.get(&tab_id) {
                    let _ = wv.load_url(&resolved);
                    if !inst.overlay_open {
                        let _ = wv.set_bounds(inst.content_rect(&self.session.settings));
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

    fn record_closed_tab(&mut self, tab_id: u64) {
        if let Some((win_id, _, tab)) = self.session.find_tab(tab_id) {
            // Never record tabs from private windows in recently_closed!
            if self.session.is_window_private(win_id) || tab.is_internal() {
                return;
            }
            self.push_recently_closed(tab.url.clone(), tab.display_title());
        }
    }

    fn push_recently_closed(&mut self, url: String, title: String) {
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

    fn adjust_active_tab_zoom(&mut self, win_id: u64, delta: i32, reset: bool) {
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

    fn tab_to_chrome_json(&self, win_id: u64, ws_id: u64, tab: &Tab) -> Value {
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

    fn broadcast_tab_updated(&self, tab_id: u64, change_info: Value) {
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

    fn resolve_rpc_window_id(&self, val: Option<&Value>) -> Option<u64> {
        match val.and_then(|v| v.as_i64()) {
            Some(-2) => self.target_window_id(),
            Some(id) if id > 0 => Some(id as u64),
            _ => None,
        }
    }

    fn bookmark_to_chrome_json(bm: &places::Bookmark, parent_id: &str, index: usize) -> Value {
        json!({
            "id": format!("bm_{}", bm.id),
            "parentId": parent_id,
            "index": index,
            "title": bm.title,
            "url": bm.url,
            "dateAdded": bm.created_at_ms,
        })
    }

    fn bookmarks_tree_json(&self) -> Value {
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

    fn download_to_chrome_json(d: &downloads::DownloadItem) -> Value {
        let state = match d.status {
            downloads::DownloadStatus::InProgress => "in_progress",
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
            "paused": false,
            "canResume": false,
            "startTime": d.started_at.to_string(),
            "error": d.error,
        })
    }

    fn window_chrome_json(&self, win_id: u64, populate: bool) -> Value {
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

    fn handle_extension_rpc(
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
                                if let Some((sw, m)) = self.session.move_tab_to_window(tid, dst_wid)
                                {
                                    for dt in &m.destroy_webviews {
                                        self.remove_tab_webview_anywhere(*dt);
                                    }
                                    self.sync_active_webview(sw);
                                    self.sync_active_webview(dst_wid);
                                    if m.dirty {
                                        self.save_session();
                                    }
                                    self.push_ui_state_all();
                                }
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
                    if let Some((src_wid, new_wid, mutation)) =
                        self.session.move_tab_to_new_window(move_tid)
                    {
                        for tid in &mutation.destroy_webviews {
                            self.remove_tab_webview_anywhere(*tid);
                        }
                        let cascade_from = self
                            .windows
                            .get(&src_wid)
                            .and_then(|w| w.window.outer_position().ok())
                            .map(|p| (p.x, p.y));
                        if self
                            .spawn_window_instance(new_wid, elwt, focused, false, true, cascade_from)
                            .is_ok()
                        {
                            self.sync_active_webview(src_wid);
                            self.sync_active_webview(new_wid);
                            if mutation.dirty {
                                self.save_session();
                            }
                            self.push_ui_state_all();
                            let win_json = self.window_chrome_json(new_wid, true);
                            self.bridge.broadcast_event(
                                "windows.onCreated",
                                json!({ "window": win_json }),
                                None,
                            );
                            return ExtensionRpcResponse::ok(win_json);
                        } else {
                            let _ = self.session.close_window(new_wid);
                        }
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

            // ==================== chrome.action.* -> Chromanion Toolbar ====================
            "action.setBadgeText" => {
                let details = req.args.first().cloned().unwrap_or_else(|| json!({}));
                let text = details
                    .get("text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if let Some(tab_id) = details.get("tabId").and_then(|v| v.as_u64()) {
                    self.action_tab_overrides
                        .entry((req.ext_key.clone(), tab_id))
                        .or_default()
                        .badge_text = Some(text);
                } else if let Ok(mut mgr) = self.ext_manager.write() {
                    if let Some(ext) = mgr.find_mut(&req.ext_key) {
                        ext.badge_text = text;
                    }
                }
                self.push_ui_state_all();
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
                if let Some(tab_id) = details.get("tabId").and_then(|v| v.as_u64()) {
                    self.action_tab_overrides
                        .entry((req.ext_key.clone(), tab_id))
                        .or_default()
                        .badge_color = Some(css);
                } else if let Ok(mut mgr) = self.ext_manager.write() {
                    if let Some(ext) = mgr.find_mut(&req.ext_key) {
                        ext.badge_color = css;
                    }
                }
                self.push_ui_state_all();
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
                if let Some(tab_id) = details.get("tabId").and_then(|v| v.as_u64()) {
                    self.action_tab_overrides
                        .entry((req.ext_key.clone(), tab_id))
                        .or_default()
                        .title = Some(title);
                } else if let Ok(mut mgr) = self.ext_manager.write() {
                    if let Some(ext) = mgr.find_mut(&req.ext_key) {
                        ext.title = title;
                    }
                }
                self.push_ui_state_all();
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
                    if self.downloads.remove_item(id) {
                        erased.push(json!(id));
                    }
                } else {
                    let ids: Vec<u64> = self
                        .downloads
                        .items
                        .iter()
                        .filter(|d| {
                            !d.is_private && d.status != downloads::DownloadStatus::InProgress
                        })
                        .map(|d| d.id)
                        .collect();
                    for id in ids {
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

    fn start_store_install(&mut self, input: String) {
        let requested_id = extract_store_id(&input);
        if let Some(ref id) = requested_id {
            if self.installing_extensions.contains(id) {
                return;
            }
            self.installing_extensions.insert(id.clone());
            self.ext_install_errors.remove(id);
        }
        self.ext_status = Some("Téléchargement de l'extension…".to_string());
        self.push_ui_state_all();
        self.sync_all_chrome_web_store_tabs();

        let data_dir = self.data_dir.clone();
        let bridge_url = self.bridge.base_url();
        let bridge_token = self.bridge.token.clone();
        let proxy = self.proxy.clone();

        std::thread::spawn(move || {
            let mgr = ExtensionManager::load(&data_dir);
            let result = mgr.stage_from_chrome_web_store(&input, &bridge_url, &bridge_token);
            let _ = proxy.send_event(UserEvent::ExtensionStaged {
                requested_id,
                result,
            });
        });
    }

    fn start_local_install(&mut self, raw_path: String) {
        let trimmed = raw_path.trim().trim_matches('"').to_string();
        if trimmed.is_empty() {
            self.ext_status = Some("Indiquez le chemin du dossier de l'extension.".to_string());
            self.push_ui_state_all();
            return;
        }
        self.ext_status = Some("Chargement de l'extension locale…".to_string());
        self.push_ui_state_all();

        let data_dir = self.data_dir.clone();
        let bridge_url = self.bridge.base_url();
        let bridge_token = self.bridge.token.clone();
        let proxy = self.proxy.clone();

        std::thread::spawn(move || {
            let mgr = ExtensionManager::load(&data_dir);
            let result =
                mgr.stage_local_folder(PathBuf::from(&trimmed).as_path(), &bridge_url, &bridge_token);
            let _ = proxy.send_event(UserEvent::ExtensionStaged {
                requested_id: None,
                result,
            });
        });
    }

    /// Returns `true` if the application should exit (no windows remain).
    fn handle_ui_command(
        &mut self,
        win_id: u64,
        cmd: FromUi,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) -> bool {
        if !self.windows.contains_key(&win_id) {
            return false;
        }
        match cmd {
            FromUi::Ready => {
                self.apply_window_theme(win_id);
                self.resources = measure_browser_ram();
                self.sync_active_webview(win_id);
                self.push_ui_state(win_id);
            }
            FromUi::Navigate { input } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                }
                self.navigate_active_tab(win_id, &input);
            }
            FromUi::Back => {
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    if let Some(wv) = self
                        .windows
                        .get(&win_id)
                        .and_then(|inst| inst.tab_webviews.get(&aid))
                    {
                        let _ = wv.evaluate_script("history.back();");
                    }
                }
            }
            FromUi::Forward => {
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    if let Some(wv) = self
                        .windows
                        .get(&win_id)
                        .and_then(|inst| inst.tab_webviews.get(&aid))
                    {
                        let _ = wv.evaluate_script("history.forward();");
                    }
                }
            }
            FromUi::Reload => {
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    if let Some(wv) = self
                        .windows
                        .get(&win_id)
                        .and_then(|inst| inst.tab_webviews.get(&aid))
                    {
                        let _ = wv.evaluate_script("location.reload();");
                    }
                }
            }
            FromUi::HardReload => {
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    if let Some(wv) = self
                        .windows
                        .get(&win_id)
                        .and_then(|inst| inst.tab_webviews.get(&aid))
                    {
                        let _ = wv.evaluate_script(
                            "try { fetch(location.href, { cache: 'reload', credentials: 'include' }).finally(() => location.reload()); } catch(_) { location.reload(); }",
                        );
                    }
                }
            }
            FromUi::ReloadTab { tab_id } => {
                if let Some((wid, _, tab)) = self.session.find_tab(tab_id) {
                    if !tab.is_internal() {
                        if let Some(wv) = self
                            .windows
                            .get(&wid)
                            .and_then(|inst| inst.tab_webviews.get(&tab_id))
                        {
                            let _ = wv.evaluate_script("location.reload();");
                        }
                    }
                }
            }
            FromUi::GoHome { background } => {
                let home = normalize_home_url(&self.session.settings.home_url);
                if background {
                    if let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id)
                    {
                        let (tab_id, mutation) = self.session.open_tab(win_id, ws_id, home, true);
                        self.apply_mutation(win_id, mutation);
                        if let Some((wid, w, t)) = self.session.find_tab(tab_id) {
                            let tj = self.tab_to_chrome_json(wid, w, t);
                            self.bridge
                                .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                        }
                    }
                } else {
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        if !inst.window.is_minimized() {
                            inst.has_ever_focused = true;
                        }
                    }
                    self.navigate_active_tab(win_id, &home);
                }
            }
            FromUi::NewTab { url, background } => {
                let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id) else {
                    return false;
                };
                let bg = background.unwrap_or(false);
                let target_url = url
                    .map(|u| {
                        let resolved = resolve_address(&u, &self.session.settings.search_engine_url);
                        upgrade_url_https_if_needed(&resolved, self.session.settings.https_only_mode)
                    })
                    .unwrap_or_else(|| NEWTAB_URL.to_string());
                let target_is_newtab = target_url.eq_ignore_ascii_case(NEWTAB_URL);
                let (tab_id, mutation) = self.session.open_tab(win_id, ws_id, target_url, bg);
                self.apply_mutation(win_id, mutation);
                if target_is_newtab
                    && !bg
                    && !self.headless
                    && !self.session.is_window_private(win_id)
                {
                    let s = &self.session.settings;
                    let use_custom = s.newtab_tiles_source == NewTabTilesSource::Custom
                        || (s.newtab_tiles_source == NewTabTilesSource::Auto
                            && !s.newtab_tiles.is_empty());
                    let tile_urls: Vec<String> = if use_custom {
                        s.newtab_tiles.iter().map(|t| t.url.clone()).collect()
                    } else if !self.places.bookmarks.is_empty() {
                        self.places
                            .bookmarks
                            .iter()
                            .take(12)
                            .map(|b| b.url.clone())
                            .collect()
                    } else {
                        state::default_newtab_starter_tiles()
                            .into_iter()
                            .map(|t| t.url)
                            .collect()
                    };
                    self.spawn_fetch_site_favicons(tile_urls, false, false);
                }
                if let Some((wid, w, t)) = self.session.find_tab(tab_id) {
                    let tj = self.tab_to_chrome_json(wid, w, t);
                    self.bridge
                        .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                }
                if !bg
                    && self
                        .session
                        .window(win_id)
                        .and_then(|w| w.active_tab())
                        .map(|t| t.is_internal())
                        .unwrap_or(false)
                {
                    if let Some(inst) = self.windows.get(&win_id) {
                        if !self.headless {
                            let _ = inst.shell_webview.focus();
                        }
                        let _ = inst.shell_webview.evaluate_script(
                            "window.__chromanionFocusOmnibox && window.__chromanionFocusOmnibox();",
                        );
                    }
                }
            }
            FromUi::ActivateTab { tab_id } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                }
                let (wid, mutation) = self.session.activate_tab(tab_id);
                if let Some(w) = wid {
                    if w != win_id {
                        self.focus_window(w);
                    }
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::CloseTab { tab_id } => {
                self.record_closed_tab(tab_id);
                let (wid, mutation) = self.session.close_tab(tab_id);
                if let Some(w) = wid {
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::DuplicateTab { tab_id } => {
                let (info, mutation) = self.session.duplicate_tab(tab_id);
                if let Some((wid, new_id)) = info {
                    self.apply_mutation(wid, mutation);
                    if let Some((w, ws, t)) = self.session.find_tab(new_id) {
                        let tj = self.tab_to_chrome_json(w, ws, t);
                        self.bridge
                            .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                    }
                }
            }
            FromUi::ToggleMuteTab { tab_id } => {
                let next_muted = self
                    .session
                    .find_tab(tab_id)
                    .map(|(_, _, t)| !t.is_muted)
                    .unwrap_or(false);
                if let Some((wid, true)) = self.session.set_tab_muted(tab_id, next_muted) {
                    if let Some(wv) = self
                        .windows
                        .get(&wid)
                        .and_then(|inst| inst.tab_webviews.get(&tab_id))
                    {
                        set_webview_muted(wv, next_muted);
                    }
                    self.push_ui_state(wid);
                }
            }
            FromUi::CloseOtherTabs { tab_id } => {
                let (wid, closed, mutation) = self.session.close_other_tabs(tab_id);
                if let Some(w) = wid {
                    if !self.session.is_window_private(w) {
                        for (url, title) in closed {
                            self.push_recently_closed(url, title);
                        }
                    }
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::CloseTabsToRight { tab_id } => {
                let (wid, closed, mutation) = self.session.close_tabs_to_right(tab_id);
                if let Some(w) = wid {
                    if !self.session.is_window_private(w) {
                        for (url, title) in closed {
                            self.push_recently_closed(url, title);
                        }
                    }
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::ReopenClosedTab => {
                if !self.session.is_window_private(win_id) {
                    if let Some(rec) = self.recently_closed.pop_front() {
                        if let Some(ws_id) =
                            self.session.window(win_id).map(|w| w.active_workspace_id)
                        {
                            if let Some(inst) = self.windows.get_mut(&win_id) {
                                if !inst.window.is_minimized() {
                                    inst.has_ever_focused = true;
                                }
                                inst.overlay_open = false;
                            }
                            let (tab_id, mutation) =
                                self.session.open_tab(win_id, ws_id, rec.url, false);
                            self.apply_mutation(win_id, mutation);
                            if let Some((wid, w, t)) = self.session.find_tab(tab_id) {
                                let tj = self.tab_to_chrome_json(wid, w, t);
                                self.bridge.broadcast_event(
                                    "tabs.onCreated",
                                    json!({ "tab": tj }),
                                    None,
                                );
                            }
                        }
                    }
                }
            }
            FromUi::ZoomIn => {
                self.adjust_active_tab_zoom(win_id, 1, false);
            }
            FromUi::ZoomOut => {
                self.adjust_active_tab_zoom(win_id, -1, false);
            }
            FromUi::ZoomReset => {
                self.adjust_active_tab_zoom(win_id, 0, true);
            }
            FromUi::ToggleFullscreen => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    let next = !inst.window_fullscreen;
                    inst.window_fullscreen = next;
                    if next {
                        inst.window
                            .set_fullscreen(Some(tao::window::Fullscreen::Borderless(None)));
                    } else {
                        inst.window.set_fullscreen(None);
                    }
                }
                self.resize_window(win_id);
                self.push_ui_state(win_id);
            }
            FromUi::PrintPage => {
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    if let Some(wv) = self
                        .windows
                        .get(&win_id)
                        .and_then(|inst| inst.tab_webviews.get(&aid))
                    {
                        print_webview(wv);
                    }
                }
            }
            FromUi::OpenDevTools => {
                if self.session.settings.enable_devtools {
                    if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                        if let Some(wv) = self
                            .windows
                            .get(&win_id)
                            .and_then(|inst| inst.tab_webviews.get(&aid))
                        {
                            open_webview_devtools(wv);
                        }
                    }
                }
            }
            FromUi::ViewPageSource => {
                let target = self
                    .session
                    .window(win_id)
                    .and_then(|w| w.active_tab())
                    .filter(|t| !t.is_internal() && !t.url.starts_with("view-source:"))
                    .map(|t| (t.id, format!("view-source:{}", t.url)));
                if let Some((src_id, vs_url)) = target {
                    if let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id)
                    {
                        let (_, mutation) =
                            self.session.open_tab_after(win_id, ws_id, src_id, vs_url, false);
                        self.apply_mutation(win_id, mutation);
                    }
                }
            }
            FromUi::OpenTabSearch => {
                self.close_app_menu(win_id, false);
                self.close_site_info(win_id, false);
                self.close_extension_popup(win_id);
                if let Some(inst) = self.windows.get(&win_id) {
                    if !self.headless {
                        let _ = inst.shell_webview.focus();
                    }
                    let _ = inst.shell_webview.evaluate_script(
                        "window.__chromanionOpenTabSearch && window.__chromanionOpenTabSearch();",
                    );
                }
            }
            FromUi::AllowBlockedPopup => {
                let popup_url = self
                    .windows
                    .get_mut(&win_id)
                    .and_then(|inst| inst.blocked_popup_url.take());
                if let Some(url) = popup_url {
                    if let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id)
                    {
                        let (new_id, mutation) = self.session.open_tab(win_id, ws_id, url, false);
                        self.apply_mutation(win_id, mutation);
                        if let Some((wid, w, t)) = self.session.find_tab(new_id) {
                            let tj = self.tab_to_chrome_json(wid, w, t);
                            self.bridge
                                .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                        }
                    }
                } else {
                    self.push_ui_state(win_id);
                }
            }
            FromUi::AllowBlockedPopupForDomain => {
                let active_url = self
                    .session
                    .window(win_id)
                    .and_then(|w| w.active_tab())
                    .map(|t| t.url.clone());
                if let Some(url) = active_url {
                    if let Some(dom) = normalize_site_domain(&url) {
                        self.apply_site_permission_change(
                            win_id,
                            dom,
                            extract_site_origin(&url),
                            SitePermissionKind::Popups,
                            PermissionDecision::Allow,
                        );
                    }
                }
                let popup_url = self
                    .windows
                    .get_mut(&win_id)
                    .and_then(|inst| inst.blocked_popup_url.take());
                if let Some(url) = popup_url {
                    if let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id)
                    {
                        let (new_id, mutation) = self.session.open_tab(win_id, ws_id, url, false);
                        self.apply_mutation(win_id, mutation);
                        if let Some((wid, w, t)) = self.session.find_tab(new_id) {
                            let tj = self.tab_to_chrome_json(wid, w, t);
                            self.bridge
                                .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                        }
                    }
                } else {
                    self.push_ui_state(win_id);
                }
            }
            FromUi::ToggleSiteInfo { anchor_x, anchor_y } => {
                self.toggle_site_info(win_id, anchor_x, anchor_y);
            }
            FromUi::CloseSiteInfo { from_blur } => {
                self.close_site_info(win_id, from_blur);
            }
            FromUi::SiteInfoReady => {
                if self
                    .windows
                    .get(&win_id)
                    .map(|w| w.site_info_open)
                    .unwrap_or(false)
                {
                    self.push_site_info_state(win_id);
                }
            }
            FromUi::ResizeSiteInfo { height } => {
                let clamped = height.clamp(200.0, 560.0);
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if (inst.site_info_height - clamped).abs() > 1.0 {
                        inst.site_info_height = clamped;
                        if inst.site_info_open {
                            let (rect, sw, sh) = inst.site_info_rect(&self.session.settings);
                            let scale = inst.window.scale_factor();
                            if let Some(si_wv) = &inst.site_info_webview {
                                let _ = si_wv.set_bounds(rect);
                                #[cfg(target_os = "windows")]
                                bring_webview_to_top_rounded(si_wv, sw, sh, scale, 10.0);
                            }
                        }
                    }
                }
            }
            FromUi::RefreshSiteInfo => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    inst.site_info_status = None;
                }
                self.refresh_site_info(win_id);
            }
            FromUi::SetSitePermission {
                domain,
                origin,
                kind,
                decision,
            } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    inst.site_info_status = None;
                }
                self.apply_site_permission_change(win_id, domain, origin, kind, decision);
            }
            FromUi::ClearSitePermissions { domain, origin } => {
                self.clear_site_permissions_for_domain(win_id, domain, origin);
            }
            FromUi::ClearAllSitePermissions => {
                self.clear_all_site_permissions(win_id);
            }
            FromUi::DeleteSiteCookie { name, domain, path } => {
                let deleted = if let Some(inst) = self.windows.get(&win_id) {
                    let active_tab_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
                    let host_wv = active_tab_id
                        .and_then(|tid| inst.tab_webviews.get(&tid))
                        .unwrap_or(&inst.shell_webview);
                    delete_webview2_cookie(host_wv, &name, &domain, &path)
                } else {
                    Err("Fenêtre introuvable.".to_string())
                };
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    match deleted {
                        Ok(()) => {
                            if let Some((_, list)) = &mut inst.site_info_cookies {
                                list.retain(|c| {
                                    !(c.name == name && c.domain == domain && c.path == path)
                                });
                            }
                            inst.site_info_status = Some(format!("Cookie « {name} » supprimé."));
                        }
                        Err(err) => {
                            inst.site_info_status = Some(err);
                        }
                    }
                }
                self.push_site_info_state(win_id);
            }
            FromUi::ClearSiteCookies => {
                let to_delete: Vec<(String, String, String)> = self
                    .windows
                    .get(&win_id)
                    .and_then(|inst| inst.site_info_cookies.as_ref())
                    .map(|(_, list)| {
                        list.iter()
                            .map(|c| (c.name.clone(), c.domain.clone(), c.path.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                let res = if let Some(inst) = self.windows.get(&win_id) {
                    let active_tab_id = self.session.window(win_id).and_then(|w| w.active_tab_id());
                    let host_wv = active_tab_id
                        .and_then(|tid| inst.tab_webviews.get(&tid))
                        .unwrap_or(&inst.shell_webview);
                    delete_webview2_cookies_batch(host_wv, &to_delete)
                } else {
                    Err("Fenêtre introuvable.".to_string())
                };
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    match res {
                        Ok(count) => {
                            if let Some((_, list)) = &mut inst.site_info_cookies {
                                list.clear();
                            }
                            inst.site_info_status = Some(format!(
                                "{count} cookie{} supprimé{} pour ce site.",
                                if count > 1 { "s" } else { "" },
                                if count > 1 { "s" } else { "" }
                            ));
                        }
                        Err(err) => {
                            inst.site_info_status = Some(err);
                        }
                    }
                }
                self.push_site_info_state(win_id);
            }
            FromUi::ForceCloseWindow => {
                return self.close_window(win_id);
            }
            FromUi::UnloadTab { tab_id } => {
                let (wid, mutation) = self.session.unload_tab(tab_id);
                if let Some(w) = wid {
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::UnloadOtherTabs => {
                let mutation = self.session.unload_other_tabs(win_id);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::TogglePinTab { tab_id } => {
                let (wid, mutation) = self.session.toggle_pin_tab(tab_id);
                if let Some(w) = wid {
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::ReorderTab {
                tab_id,
                target_index,
            } => {
                let (wid, mutation) = self.session.reorder_tab(tab_id, target_index);
                if let Some(w) = wid {
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::MoveTabToWorkspace {
                tab_id,
                workspace_id,
            } => {
                let (wid, mutation) = self.session.move_tab_to_workspace(tab_id, workspace_id);
                if let Some(w) = wid {
                    self.apply_mutation(w, mutation);
                }
            }
            FromUi::MoveTabToWindow {
                tab_id,
                target_window_id,
            } => {
                if let Some((src_wid, mutation)) =
                    self.session.move_tab_to_window(tab_id, target_window_id)
                {
                    for tid in &mutation.destroy_webviews {
                        self.remove_tab_webview_anywhere(*tid);
                    }
                    self.sync_active_webview(src_wid);
                    self.focus_window(target_window_id);
                    if mutation.dirty {
                        self.save_session();
                    }
                    self.push_ui_state_all();
                }
            }
            FromUi::MoveTabToNewWindow { tab_id } => {
                if let Some((src_wid, new_wid, mutation)) =
                    self.session.move_tab_to_new_window(tab_id)
                {
                    for tid in &mutation.destroy_webviews {
                        self.remove_tab_webview_anywhere(*tid);
                    }
                    let cascade_from = self
                        .windows
                        .get(&src_wid)
                        .and_then(|w| w.window.outer_position().ok())
                        .map(|p| (p.x, p.y));
                    if let Err(err) =
                        self.spawn_window_instance(new_wid, elwt, true, false, true, cascade_from)
                    {
                        eprintln!("[chromanion] failed to spawn window for moved tab: {err}");
                        let _ = self.session.close_window(new_wid);
                    } else {
                        self.sync_active_webview(src_wid);
                        self.sync_active_webview(new_wid);
                        if mutation.dirty {
                            self.save_session();
                        }
                        self.push_ui_state_all();
                        let win_json = self.window_chrome_json(new_wid, true);
                        self.bridge.broadcast_event(
                            "windows.onCreated",
                            json!({ "window": win_json }),
                            None,
                        );
                    }
                }
            }
            FromUi::OpenUrlInPrivate { url } => {
                let resolved = resolve_address(&url, &self.session.settings.search_engine_url);
                self.open_new_window(true, vec![resolved], true, Some(win_id), elwt);
            }
            FromUi::NewWindow { private, url } => {
                let urls = url
                    .map(|u| vec![resolve_address(&u, &self.session.settings.search_engine_url)])
                    .unwrap_or_default();
                self.open_new_window(private, urls, true, Some(win_id), elwt);
            }
            FromUi::CloseWindow => {
                let tab_count = self
                    .session
                    .window(win_id)
                    .map(|w| w.tab_counts().0)
                    .unwrap_or(0);
                if self.session.settings.confirm_close_multiple_tabs && tab_count > 1 {
                    if let Some(inst) = self.windows.get(&win_id) {
                        if !self.headless {
                            let _ = inst.shell_webview.focus();
                        }
                        let _ = inst.shell_webview.evaluate_script(
                            "window.__chromanionRequestCloseConfirm && window.__chromanionRequestCloseConfirm();",
                        );
                    }
                    return false;
                } else {
                    return self.close_window(win_id);
                }
            }
            FromUi::MinimizeWindow => {
                let headless = self.headless;
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !headless {
                        inst.window.set_minimized(true);
                    }
                    inst.window_minimized = true;
                }
            }
            FromUi::ToggleMaximizeWindow => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    let next = !inst.window.is_maximized();
                    inst.window.set_maximized(next);
                    inst.window_maximized = next;
                }
                self.push_ui_state(win_id);
            }
            FromUi::StartWindowDrag => {
                if let Some(inst) = self.windows.get(&win_id) {
                    #[cfg(target_os = "windows")]
                    {
                        use windows_sys::Win32::UI::WindowsAndMessaging::HTCAPTION;
                        start_windows_nc_drag(&inst.window, HTCAPTION);
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        let _ = inst.window.drag_window();
                    }
                }
            }
            FromUi::StartWindowResize { direction } => {
                if let Some(inst) = self.windows.get(&win_id) {
                    if !inst.window.is_maximized() {
                        #[cfg(target_os = "windows")]
                        {
                            use windows_sys::Win32::UI::WindowsAndMessaging::{
                                HTTOP, HTTOPLEFT, HTTOPRIGHT,
                            };
                            let ht = match direction.as_str() {
                                "nw" => Some(HTTOPLEFT),
                                "ne" => Some(HTTOPRIGHT),
                                "n" => Some(HTTOP),
                                _ => None,
                            };
                            if let Some(code) = ht {
                                start_windows_nc_drag(&inst.window, code);
                            }
                        }
                        #[cfg(not(target_os = "windows"))]
                        {
                            let _ = direction;
                        }
                    }
                }
            }
            FromUi::OpenWindowSystemMenu => {
                #[cfg(target_os = "windows")]
                if let Some(inst) = self.windows.get(&win_id) {
                    open_windows_system_menu(&inst.window);
                }
            }
            FromUi::ToggleAppMenu => {
                self.toggle_app_menu(win_id);
            }
            FromUi::CloseAppMenu { from_blur } => {
                self.close_app_menu(win_id, from_blur);
            }
            FromUi::AppMenuReady => {
                if self
                    .windows
                    .get(&win_id)
                    .map(|w| w.menu_open)
                    .unwrap_or(false)
                {
                    self.push_ui_state(win_id);
                }
            }
            FromUi::ResizeAppMenu { height } => {
                let clamped = height.clamp(200.0, 760.0);
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if (inst.menu_height - clamped).abs() > 1.0 {
                        inst.menu_height = clamped;
                        if inst.menu_open {
                            let (rect, mw, mh) = inst.app_menu_rect(&self.session.settings);
                            let scale = inst.window.scale_factor();
                            if let Some(mwv) = &inst.menu_webview {
                                let _ = mwv.set_bounds(rect);
                                #[cfg(target_os = "windows")]
                                bring_webview_to_top_rounded(mwv, mw, mh, scale, 10.0);
                            }
                        }
                    }
                }
            }
            FromUi::FocusWindow { window_id } => {
                self.focus_window(window_id);
            }
            FromUi::SwitchWorkspace { workspace_id } => {
                let mutation = self.session.switch_workspace(win_id, workspace_id);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::CreateWorkspace { name, icon, color } => {
                let mutation =
                    self.session
                        .create_workspace(win_id, name.clone(), icon, color.clone());
                self.apply_mutation(win_id, mutation);
                if let Some(gid) = self.session.window(win_id).map(|w| w.active_workspace_id) {
                    self.bridge.broadcast_event(
                        "tabGroups.onCreated",
                        json!({
                            "group": {
                                "id": gid,
                                "title": name,
                                "color": color,
                                "collapsed": false,
                                "windowId": win_id,
                            }
                        }),
                        None,
                    );
                }
            }
            FromUi::UpdateWorkspace {
                workspace_id,
                name,
                icon,
                color,
            } => {
                let mutation = self.session.update_workspace(
                    win_id,
                    workspace_id,
                    name.clone(),
                    icon,
                    color.clone(),
                );
                self.apply_mutation(win_id, mutation);
                self.bridge.broadcast_event(
                    "tabGroups.onUpdated",
                    json!({
                        "group": {
                            "id": workspace_id,
                            "title": name,
                            "color": color,
                            "collapsed": false,
                            "windowId": win_id,
                        }
                    }),
                    None,
                );
            }
            FromUi::DeleteWorkspace { workspace_id } => {
                let removed_group = self
                    .session
                    .window(win_id)
                    .and_then(|w| w.workspaces.iter().find(|ws| ws.id == workspace_id))
                    .map(|ws| {
                        json!({
                            "id": ws.id,
                            "title": ws.name,
                            "color": ws.color,
                            "collapsed": false,
                            "windowId": win_id,
                        })
                    });
                let mutation = self.session.delete_workspace(win_id, workspace_id);
                self.apply_mutation(win_id, mutation);
                if let Some(group) = removed_group {
                    self.bridge
                        .broadcast_event("tabGroups.onRemoved", json!({ "group": group }), None);
                }
            }
            FromUi::SetLayout { layout } => {
                self.session.settings.layout = layout;
                self.resize_all_windows();
                self.push_ui_state_all();
                self.save_session();
            }
            FromUi::SetWorkspaceDisplay { display } => {
                self.session.settings.workspace_display = display;
                self.resize_all_windows();
                self.push_ui_state_all();
                self.save_session();
            }
            FromUi::ToggleSidebarCollapsed => {
                self.session.settings.sidebar_collapsed = !self.session.settings.sidebar_collapsed;
                self.resize_all_windows();
                self.push_ui_state_all();
                self.save_session();
            }
            FromUi::SetTheme { theme } => {
                self.session.settings.theme = theme;
                self.apply_theme_all();
                self.push_ui_state_all();
                self.save_session();
            }
            FromUi::SetStartup { startup } => {
                self.session.settings.startup = startup;
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetMemorySaver {
                enabled,
                timeout_secs,
                max_loaded_tabs,
                protect_pinned,
                protect_audible,
            } => {
                self.session.settings.memory_saver_enabled = enabled;
                self.session.settings.memory_saver_timeout_secs = timeout_secs;
                self.session.settings.max_loaded_tabs = max_loaded_tabs;
                self.session.settings.protect_pinned_tabs = protect_pinned;
                self.session.settings.protect_audible_tabs = protect_audible;
                self.save_session();
                self.run_memory_saver_sweep();
                self.push_ui_state_all();
            }
            FromUi::SetSearchEngine { template } => {
                let clean = template.trim().to_string();
                if clean.contains("{}")
                    && (clean.starts_with("https://") || clean.starts_with("http://"))
                {
                    self.session.settings.search_engine_url = clean;
                    self.settings_status = Some("Moteur de recherche enregistré.".to_string());
                    self.save_session();
                    self.push_ui_state_all();
                } else {
                    self.settings_status = Some(
                        "URL de recherche invalide : utilisez http(s)://… avec {} pour la requête."
                            .to_string(),
                    );
                    self.push_ui_state(win_id);
                }
            }
            FromUi::SetUiDensity { density } => {
                self.session.settings.ui_density = density;
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetAccentMode { mode } => {
                if let Some(clean) = normalize_accent_mode(&mode) {
                    self.session.settings.accent_mode = clean;
                    self.save_session();
                    self.push_ui_state_all();
                }
            }
            FromUi::SetDefaultZoom { percent } => {
                self.session.settings.default_zoom_percent = percent.clamp(50, 200);
                self.apply_webview_settings_all();
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetNewTabPrefs {
                show_search,
                show_shortcuts,
                show_recent,
                show_status,
            } => {
                self.session.settings.newtab_show_search = show_search;
                self.session.settings.newtab_show_shortcuts = show_shortcuts;
                self.session.settings.newtab_show_recent = show_recent;
                self.session.settings.newtab_show_status = show_status;
                self.newtab_status = None;
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetNewTabCustomization {
                show_search,
                show_shortcuts,
                show_recent,
                show_status,
                wallpaper_mode,
                wallpaper_preset,
                wallpaper_gallery,
                wallpaper_color,
                wallpaper_dim,
                wallpaper_blur,
                tiles_source,
                tile_style,
                tile_columns,
                header_mode,
                clock_24h,
                greeting,
                layout_align,
            } => {
                if let Some(v) = show_search {
                    self.session.settings.newtab_show_search = v;
                }
                if let Some(v) = show_shortcuts {
                    self.session.settings.newtab_show_shortcuts = v;
                }
                if let Some(v) = show_recent {
                    self.session.settings.newtab_show_recent = v;
                }
                if let Some(v) = show_status {
                    self.session.settings.newtab_show_status = v;
                }
                if let Some(mode) = wallpaper_mode {
                    if mode == NewTabWallpaperMode::CustomImage
                        && !has_custom_wallpaper_file(&self.data_dir)
                    {
                        // Keep current mode if no image has been uploaded yet.
                    } else {
                        self.session.settings.newtab_wallpaper_mode = mode;
                    }
                }
                if let Some(preset) = wallpaper_preset {
                    self.session.settings.newtab_wallpaper_preset =
                        normalize_newtab_wallpaper_preset(&preset);
                }
                if let Some(gallery) = wallpaper_gallery {
                    self.session.settings.newtab_wallpaper_gallery =
                        normalize_newtab_wallpaper_gallery(&gallery);
                }
                if let Some(color) = wallpaper_color {
                    if let Some(clean) = normalize_newtab_wallpaper_color(&color) {
                        self.session.settings.newtab_wallpaper_color = clean;
                    }
                }
                if let Some(dim) = wallpaper_dim {
                    self.session.settings.newtab_wallpaper_dim = dim.min(80);
                }
                if let Some(blur) = wallpaper_blur {
                    self.session.settings.newtab_wallpaper_blur = blur.min(24);
                }
                if let Some(src) = tiles_source {
                    if src == NewTabTilesSource::Custom
                        && self.session.settings.newtab_tiles.is_empty()
                    {
                        let bm_pairs: Vec<(String, String)> = self
                            .places
                            .bookmarks
                            .iter()
                            .take(8)
                            .map(|b| (b.title.clone(), b.url.clone()))
                            .collect();
                        self.session.settings.ensure_custom_tiles_seeded(&bm_pairs);
                        let urls: Vec<String> = self
                            .session
                            .settings
                            .newtab_tiles
                            .iter()
                            .map(|t| t.url.clone())
                            .collect();
                        self.spawn_fetch_site_favicons(urls, false, false);
                    }
                    self.session.settings.newtab_tiles_source = src;
                }
                if let Some(style) = tile_style {
                    self.session.settings.newtab_tile_style = style;
                }
                if let Some(cols) = tile_columns {
                    self.session.settings.newtab_tile_columns = cols.clamp(3, 6);
                }
                if let Some(hm) = header_mode {
                    self.session.settings.newtab_header_mode = hm;
                }
                if let Some(c24) = clock_24h {
                    self.session.settings.newtab_clock_24h = c24;
                }
                if let Some(gr) = greeting {
                    self.session.settings.newtab_greeting = normalize_newtab_greeting(&gr);
                }
                if let Some(align) = layout_align {
                    self.session.settings.newtab_layout_align = align;
                }
                self.newtab_status = None;
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetNewTabWallpaperImage { data_base64 } => {
                let raw = data_base64
                    .split_once(',')
                    .map(|(_, b64)| b64)
                    .unwrap_or(&data_base64)
                    .trim();
                match BASE64_STANDARD.decode(raw) {
                    Ok(bytes) => match save_custom_wallpaper_file(&self.data_dir, &bytes) {
                        Ok(()) => {
                            self.newtab_wallpaper_version =
                                self.newtab_wallpaper_version.saturating_add(1).max(1);
                            self.session.settings.newtab_wallpaper_mode =
                                NewTabWallpaperMode::CustomImage;
                            self.newtab_status =
                                Some("Image de fond enregistrée.".to_string());
                            self.save_session();
                        }
                        Err(err) => {
                            self.newtab_status = Some(err);
                        }
                    },
                    Err(_) => {
                        self.newtab_status =
                            Some("Fichier image invalide ou corrompu.".to_string());
                    }
                }
                self.push_ui_state_all();
            }
            FromUi::RemoveNewTabWallpaperImage => {
                remove_custom_wallpaper_file(&self.data_dir);
                self.newtab_wallpaper_version = 0;
                if self.session.settings.newtab_wallpaper_mode == NewTabWallpaperMode::CustomImage {
                    self.session.settings.newtab_wallpaper_mode = NewTabWallpaperMode::None;
                }
                self.newtab_status = Some("Image de fond supprimée.".to_string());
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::AddNewTabTile {
                title,
                url,
                icon,
                color,
            } => {
                if self.session.settings.newtab_tiles_source == NewTabTilesSource::Auto
                    && self.session.settings.newtab_tiles.is_empty()
                {
                    let bm_pairs: Vec<(String, String)> = self
                        .places
                        .bookmarks
                        .iter()
                        .take(8)
                        .map(|b| (b.title.clone(), b.url.clone()))
                        .collect();
                    self.session.settings.ensure_custom_tiles_seeded(&bm_pairs);
                }
                if let Some(new_id) = self
                    .session
                    .settings
                    .add_newtab_tile(title, url, icon, color)
                {
                    self.newtab_status = None;
                    self.save_session();
                    let mut urls = Vec::new();
                    if let Some(t) = self
                        .session
                        .settings
                        .newtab_tiles
                        .iter()
                        .find(|t| t.id == new_id)
                    {
                        urls.push(t.url.clone());
                    }
                    // Also fetch missing icons for newly seeded tiles if any
                    for t in &self.session.settings.newtab_tiles {
                        if !urls.contains(&t.url) {
                            urls.push(t.url.clone());
                        }
                    }
                    self.spawn_fetch_site_favicons(urls, false, false);
                } else {
                    self.newtab_status = Some(
                        "Impossible d'ajouter la tuile (URL invalide ou limite atteinte)."
                            .to_string(),
                    );
                }
                self.push_ui_state_all();
            }
            FromUi::UpdateNewTabTile {
                id,
                title,
                url,
                icon,
                color,
            } => {
                if self
                    .session
                    .settings
                    .update_newtab_tile(id, title, url, icon, color)
                {
                    self.newtab_status = None;
                    self.save_session();
                    if let Some(t) = self
                        .session
                        .settings
                        .newtab_tiles
                        .iter()
                        .find(|t| t.id == id)
                    {
                        self.spawn_fetch_site_favicons(vec![t.url.clone()], false, false);
                    }
                } else {
                    self.newtab_status = Some("URL de tuile invalide.".to_string());
                }
                self.push_ui_state_all();
            }
            FromUi::RemoveNewTabTile { id } => {
                if self.session.settings.remove_newtab_tile(id) {
                    self.newtab_status = None;
                    self.save_session();
                    self.push_ui_state_all();
                }
            }
            FromUi::ReorderNewTabTile { id, target_index } => {
                if self.session.settings.reorder_newtab_tile(id, target_index) {
                    self.newtab_status = None;
                    self.save_session();
                    self.push_ui_state_all();
                }
            }
            FromUi::ImportBookmarksToNewTabTiles => {
                let bm_pairs: Vec<(String, String)> = self
                    .places
                    .bookmarks
                    .iter()
                    .map(|b| (b.title.clone(), b.url.clone()))
                    .collect();
                let count = self
                    .session
                    .settings
                    .import_bookmarks_to_newtab_tiles(&bm_pairs);
                self.newtab_status = Some(if count > 0 {
                    format!("{count} favori(s) ajouté(s) aux tuiles.")
                } else {
                    "Aucun nouveau favori à importer.".to_string()
                });
                self.save_session();
                let urls: Vec<String> = self
                    .session
                    .settings
                    .newtab_tiles
                    .iter()
                    .map(|t| t.url.clone())
                    .collect();
                self.spawn_fetch_site_favicons(urls, false, false);
                self.push_ui_state_all();
            }
            FromUi::RefreshNewTabTileFavicons { url, force } => {
                let urls: Vec<String> = if let Some(single) = url {
                    vec![single]
                } else {
                    let s = &self.session.settings;
                    let use_custom = s.newtab_tiles_source == NewTabTilesSource::Custom
                        || (s.newtab_tiles_source == NewTabTilesSource::Auto
                            && !s.newtab_tiles.is_empty());
                    if use_custom {
                        s.newtab_tiles.iter().map(|t| t.url.clone()).collect()
                    } else if !self.places.bookmarks.is_empty() {
                        self.places
                            .bookmarks
                            .iter()
                            .take(12)
                            .map(|b| b.url.clone())
                            .collect()
                    } else {
                        state::default_newtab_starter_tiles()
                            .into_iter()
                            .map(|t| t.url)
                            .collect()
                    }
                };
                if force {
                    self.newtab_status = Some("Récupération des favicons en cours…".to_string());
                    self.push_ui_state_all();
                }
                self.spawn_fetch_site_favicons(urls, force, force);
            }
            FromUi::ResetNewTabTiles => {
                self.session.settings.reset_newtab_tiles();
                self.newtab_status = Some("Tuiles par défaut restaurées.".to_string());
                self.save_session();
                let urls: Vec<String> = self
                    .session
                    .settings
                    .newtab_tiles
                    .iter()
                    .map(|t| t.url.clone())
                    .collect();
                self.spawn_fetch_site_favicons(urls, false, false);
                self.push_ui_state_all();
            }
            FromUi::ResetNewTabCustomization => {
                self.session.settings.reset_newtab_customization();
                remove_custom_wallpaper_file(&self.data_dir);
                self.newtab_wallpaper_version = 0;
                self.newtab_status = Some("Page Nouvel onglet réinitialisée.".to_string());
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetStartupUrls { urls } => {
                self.session.settings.startup_urls = normalize_startup_urls(urls);
                self.settings_status = Some(format!(
                    "{} page(s) de démarrage enregistrée(s).",
                    self.session.settings.startup_urls.len()
                ));
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetNewTabPosition { position } => {
                self.session.settings.new_tab_position = position;
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::AddMemoryExcludedDomain { domain } => {
                if let Some(clean) = normalize_domain_pattern(&domain) {
                    if !self
                        .session
                        .settings
                        .memory_saver_excluded_domains
                        .contains(&clean)
                    {
                        self.session
                            .settings
                            .memory_saver_excluded_domains
                            .push(clean.clone());
                        self.session.settings.memory_saver_excluded_domains.sort();
                        self.save_session();
                    }
                    self.settings_status =
                        Some(format!("Domaine « {clean} » protégé contre la mise en veille."));
                    self.push_ui_state_all();
                } else {
                    self.settings_status = Some(
                        "Nom de domaine invalide (ex. mail.google.com ou slack.com).".to_string(),
                    );
                    self.push_ui_state(win_id);
                }
            }
            FromUi::RemoveMemoryExcludedDomain { domain } => {
                let target = domain.trim().to_ascii_lowercase();
                let before = self.session.settings.memory_saver_excluded_domains.len();
                self.session
                    .settings
                    .memory_saver_excluded_domains
                    .retain(|d| d != &target);
                if self.session.settings.memory_saver_excluded_domains.len() != before {
                    self.save_session();
                    self.push_ui_state_all();
                }
            }
            FromUi::SetPrivacySettings {
                tracking_prevention,
                record_history,
                enable_native_autofill,
                enable_native_password_save,
                show_link_status_bar,
                enable_devtools,
                enable_pinch_zoom,
                https_only_mode,
                block_popups,
                enable_javascript,
                enable_swipe_navigation,
                clear_on_exit_history,
                clear_on_exit_cookies,
                clear_on_exit_cache,
            } => {
                self.session.settings.tracking_prevention = tracking_prevention;
                self.session.settings.record_history = record_history;
                self.session.settings.enable_native_autofill = enable_native_autofill;
                self.session.settings.enable_native_password_save = enable_native_password_save;
                self.session.settings.show_link_status_bar = show_link_status_bar;
                self.session.settings.enable_devtools = enable_devtools;
                self.session.settings.enable_pinch_zoom = enable_pinch_zoom;
                self.session.settings.https_only_mode = https_only_mode;
                self.session.settings.block_popups = block_popups;
                self.session.settings.enable_javascript = enable_javascript;
                self.session.settings.enable_swipe_navigation = enable_swipe_navigation;
                self.session.settings.clear_on_exit_history = clear_on_exit_history;
                self.session.settings.clear_on_exit_cookies = clear_on_exit_cookies;
                self.session.settings.clear_on_exit_cache = clear_on_exit_cache;
                self.apply_webview_settings_all();
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetToolbarPrefs {
                show_home_button,
                home_url,
                show_full_url,
                web_color_scheme,
            } => {
                self.session.settings.show_home_button = show_home_button;
                self.session.settings.home_url = normalize_home_url(&home_url);
                self.session.settings.show_full_url = show_full_url;
                self.session.settings.web_color_scheme = web_color_scheme;
                self.apply_webview_settings_all();
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetTabBehaviorPrefs {
                new_tab_position,
                close_tab_focus,
                double_click_close_tab,
                confirm_close_multiple_tabs,
                auto_open_downloads,
            } => {
                self.session.settings.new_tab_position = new_tab_position;
                self.session.settings.close_tab_focus = close_tab_focus;
                self.session.settings.double_click_close_tab = double_click_close_tab;
                self.session.settings.confirm_close_multiple_tabs = confirm_close_multiple_tabs;
                self.session.settings.auto_open_downloads = auto_open_downloads;
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::SetAutocompletePrefs {
                bookmarks,
                history,
                open_tabs,
            } => {
                self.session.settings.autocomplete_bookmarks = bookmarks;
                self.session.settings.autocomplete_history = history;
                self.session.settings.autocomplete_open_tabs = open_tabs;
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::ExportBookmarksHtml => {
                let html = self.places.export_bookmarks_html();
                let dir = effective_downloads_dir(&self.session.settings.download_dir);
                let target = downloads::resolve_unique_download_path(&dir, "chromanion-favoris.html");
                match std::fs::write(&target, html) {
                    Ok(()) => {
                        let _ = reveal_in_folder(&target.to_string_lossy());
                        self.settings_status = Some(format!(
                            "{} favori(s) exporté(s) vers {}",
                            self.places.bookmarks.len(),
                            target.display()
                        ));
                    }
                    Err(e) => {
                        self.settings_status =
                            Some(format!("Échec de l'export des favoris : {e}"));
                    }
                }
                self.push_ui_state_all();
            }
            FromUi::ImportBookmarksHtml { html } => {
                let count = self.places.import_bookmarks_html(&html);
                if count > 0 {
                    self.save_bookmarks();
                    self.settings_status =
                        Some(format!("{count} favori(s) importé(s) depuis le fichier HTML."));
                } else {
                    self.settings_status = Some(
                        "Aucun favori valide trouvé dans ce fichier HTML (format Netscape requis)."
                            .to_string(),
                    );
                }
                self.push_ui_state_all();
            }
            FromUi::ScanBrowserProfiles => {
                self.scan_browser_profiles_async(win_id);
            }
            FromUi::ImportFromBrowser {
                profile_id,
                custom_browser,
                custom_path,
                options,
            } => {
                let target_profile = if let Some(path_str) = custom_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let browser = custom_browser.unwrap_or(BrowserKind::Chrome);
                    match inspect_custom_profile(browser, std::path::Path::new(path_str)) {
                        Ok(p) => Some(p),
                        Err(err) => {
                            self.settings_status = Some(err);
                            self.push_ui_state(win_id);
                            None
                        }
                    }
                } else {
                    self.detected_profiles
                        .iter()
                        .find(|p| p.id == profile_id)
                        .cloned()
                        .or_else(|| {
                            let fresh = discover_browser_profiles();
                            let hit = fresh.iter().find(|p| p.id == profile_id).cloned();
                            self.detected_profiles = fresh;
                            hit
                        })
                };

                if let Some(profile) = target_profile {
                    self.start_browser_import(win_id, profile, options);
                } else if custom_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .is_none()
                {
                    self.settings_status = Some(
                        "Profil source introuvable. Cliquez sur Actualiser pour relancer la détection."
                            .to_string(),
                    );
                    self.push_ui_state(win_id);
                }
            }
            FromUi::ExportSettingsJson => {
                let dir = effective_downloads_dir(&self.session.settings.download_dir);
                let target =
                    downloads::resolve_unique_download_path(&dir, "chromanion-parametres.json");
                match serde_json::to_string_pretty(&self.session.settings)
                    .map_err(|e| e.to_string())
                    .and_then(|json| std::fs::write(&target, json).map_err(|e| e.to_string()))
                {
                    Ok(()) => {
                        let _ = reveal_in_folder(&target.to_string_lossy());
                        self.settings_status = Some(format!(
                            "Paramètres exportés vers {}",
                            target.display()
                        ));
                    }
                    Err(e) => {
                        self.settings_status =
                            Some(format!("Échec de l'export des paramètres : {e}"));
                    }
                }
                self.push_ui_state_all();
            }
            FromUi::ImportSettingsJson { json } => {
                match serde_json::from_str::<BrowserSettings>(&json) {
                    Ok(mut imported) => {
                        imported.normalize();
                        self.session.settings = imported;
                        self.sync_download_dir_shared();
                        self.apply_theme_all();
                        self.apply_webview_settings_all();
                        self.resize_all_windows();
                        self.save_session();
                        self.settings_status = Some(
                            "Paramètres importés et appliqués avec succès.".to_string(),
                        );
                    }
                    Err(e) => {
                        self.settings_status =
                            Some(format!("Fichier de paramètres JSON invalide : {e}"));
                    }
                }
                self.push_ui_state_all();
            }
            FromUi::OpenDefaultAppsSettings => {
                match open_default_apps_settings() {
                    Ok(status) => {
                        self.os_registration = status;
                        self.settings_status = Some(
                            "Chromanion enregistré dans Windows (http, https, .html, .pdf) — Paramètres « Applications par défaut » ouverts."
                                .to_string(),
                        );
                    }
                    Err(e) => self.settings_status = Some(e),
                }
                self.push_ui_state_all();
            }
            FromUi::RegisterOsAssociations => {
                match register_current_exe_in_hkcu() {
                    Ok(_) => {
                        self.os_registration = query_os_registration_status();
                        self.settings_status = Some(
                            "Associations Windows enregistrées (http, https, .html, .pdf)."
                                .to_string(),
                        );
                    }
                    Err(e) => self.settings_status = Some(e),
                }
                self.push_ui_state_all();
            }
            FromUi::UnregisterOsAssociations => {
                match unregister_from_hkcu() {
                    Ok(()) => {
                        self.os_registration = query_os_registration_status();
                        self.settings_status = Some(
                            "Enregistrement utilisateur Windows supprimé.".to_string(),
                        );
                    }
                    Err(e) => self.settings_status = Some(e),
                }
                self.push_ui_state_all();
            }
            FromUi::ClearBrowsingData {
                range,
                clear_history,
                clear_downloads,
                clear_favicons,
                clear_cookies,
                clear_cache,
                clear_site_storage,
                clear_autofill,
            } => {
                let mut local_done: Vec<&'static str> = Vec::new();
                if clear_history {
                    self.places.clear_history(range);
                    self.save_history();
                    local_done.push("historique");
                }
                if clear_downloads {
                    self.downloads.clear_finished();
                    self.save_downloads();
                    local_done.push("téléchargements");
                }
                if clear_favicons {
                    if let Ok(mut favs) = self.favicons.write() {
                        favs.clear_all();
                    }
                    for win in &mut self.session.windows {
                        for ws in &mut win.workspaces {
                            for tab in &mut ws.tabs {
                                tab.favicon_key = None;
                                tab.favicon_url = None;
                            }
                        }
                    }
                    self.save_session();
                    local_done.push("favicons");
                }

                let want_wv2 = clear_cookies || clear_cache || clear_site_storage || clear_autofill;
                if want_wv2 {
                    if let Some(shell_wv) = self.any_normal_shell_webview() {
                        let proxy = self.proxy.clone();
                        let mut parts: Vec<&'static str> = local_done.clone();
                        if clear_cookies {
                            parts.push("cookies");
                        }
                        if clear_cache {
                            parts.push("cache");
                        }
                        if clear_site_storage {
                            parts.push("stockage des sites");
                        }
                        if clear_autofill {
                            parts.push("saisie automatique");
                        }
                        let joined = parts.join(", ");
                        match clear_webview2_browsing_data(
                            shell_wv,
                            clear_cookies,
                            clear_cache,
                            clear_site_storage,
                            clear_autofill,
                            range,
                            move |res| {
                                let summary = match res {
                                    Ok(()) => format!("Données effacées : {joined}."),
                                    Err(err) => err,
                                };
                                let _ = proxy
                                    .send_event(UserEvent::BrowsingDataCleared { summary });
                            },
                        ) {
                            Ok(true) => {
                                self.settings_status =
                                    Some("Effacement des données en cours…".to_string());
                            }
                            Ok(false) => {
                                self.settings_status = if local_done.is_empty() {
                                    Some("Aucune catégorie sélectionnée.".to_string())
                                } else {
                                    Some(format!("Données effacées : {}.", local_done.join(", ")))
                                };
                            }
                            Err(err) => {
                                self.settings_status = Some(err);
                            }
                        }
                    } else {
                        self.settings_status = if local_done.is_empty() {
                            Some("Disponible uniquement dans une fenêtre normale.".to_string())
                        } else {
                            Some(format!("Données locales effacées : {}.", local_done.join(", ")))
                        };
                    }
                } else if !local_done.is_empty() {
                    self.settings_status =
                        Some(format!("Données effacées : {}.", local_done.join(", ")));
                } else {
                    self.settings_status = Some("Aucune catégorie sélectionnée.".to_string());
                }
                self.push_ui_state_all();
            }
            FromUi::OpenDataDir => {
                match open_folder_in_os(&self.data_dir) {
                    Ok(()) => self.settings_status = None,
                    Err(e) => self.settings_status = Some(e),
                }
                self.push_ui_state(win_id);
            }
            FromUi::ResetSettings => {
                self.session.settings = BrowserSettings::default();
                remove_custom_wallpaper_file(&self.data_dir);
                self.newtab_wallpaper_version = 0;
                self.newtab_status = None;
                self.sync_download_dir_shared();
                self.apply_theme_all();
                self.apply_webview_settings_all();
                self.resize_all_windows();
                self.save_session();
                self.settings_status =
                    Some("Tous les paramètres ont été réinitialisés par défaut.".to_string());
                self.push_ui_state_all();
            }
            FromUi::OpenSettings { section } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                }
                self.settings_status = None;
                let url = match section.as_deref() {
                    Some(s) if !s.trim().is_empty() => {
                        format!("{}#{}", state::SETTINGS_URL, s.trim())
                    }
                    _ => state::SETTINGS_URL.to_string(),
                };
                let mutation = self.session.open_or_focus_internal_page(win_id, &url);
                self.resources = measure_browser_ram();
                self.apply_mutation(win_id, mutation);
            }
            FromUi::OpenBookmarks => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                }
                let mutation = self.session.open_or_focus_internal_page(win_id, BOOKMARKS_URL);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::OpenHistory => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                }
                let mutation = self.session.open_or_focus_internal_page(win_id, HISTORY_URL);
                self.apply_mutation(win_id, mutation);
                self.push_history_query(win_id, "", 500);
            }
            FromUi::SetShowBookmarksBar { show } => {
                self.session.settings.show_bookmarks_bar = show;
                self.resize_all_windows();
                self.push_ui_state_all();
                self.save_session();
            }
            FromUi::AddBookmark { url, title, folder } => {
                if self.places.add_or_update_bookmark(url, title, folder).is_some() {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::UpdateBookmark {
                id,
                title,
                url,
                folder,
            } => {
                if self.places.update_bookmark(id, title, url, folder) {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::RemoveBookmark { id } => {
                if self.places.remove_bookmark(id) {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::RemoveBookmarkByUrl { url } => {
                if self.places.remove_bookmark_by_url(&url) {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::CreateBookmarkFolder { name } => {
                if self.places.create_bookmark_folder(name).is_some() {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::RenameBookmarkFolder { old_name, new_name } => {
                if self.places.rename_bookmark_folder(&old_name, new_name) {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::DeleteBookmarkFolder {
                name,
                delete_bookmarks,
            } => {
                if self.places.delete_bookmark_folder(&name, delete_bookmarks) {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::MoveBookmark {
                id,
                folder,
                target_id,
                place_after,
            } => {
                if self.places.move_bookmark(id, folder, target_id, place_after) {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::MoveBookmarksToFolder { ids, folder } => {
                if self.places.move_bookmarks_to_folder(&ids, folder) > 0 {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::RemoveBookmarks { ids } => {
                if self.places.remove_bookmarks(&ids) > 0 {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::RestoreBookmarks { bookmarks } => {
                if self.places.restore_bookmarks(bookmarks) > 0 {
                    self.save_bookmarks();
                    self.push_ui_state_all();
                }
            }
            FromUi::OpenBookmarksBatch { urls, background } => {
                let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id) else {
                    return false;
                };
                let mut first = true;
                let mut opened = false;
                for raw in urls.into_iter().take(40) {
                    let clean = raw.trim().to_string();
                    if clean.is_empty() {
                        continue;
                    }
                    let target_url =
                        upgrade_url_https_if_needed(&clean, self.session.settings.https_only_mode);
                    let bg = if background { true } else { !first };
                    first = false;
                    let (_tab_id, mutation) = self.session.open_tab(win_id, ws_id, target_url, bg);
                    self.apply_mutation(win_id, mutation);
                    opened = true;
                }
                if opened {
                    self.save_session();
                }
            }
            FromUi::QueryAutocomplete { query } => {
                self.push_autocomplete(win_id, &query);
            }
            FromUi::QueryHistory { query, limit } => {
                self.push_history_query(win_id, &query, limit.unwrap_or(500).clamp(1, 2000));
            }
            FromUi::DeleteHistoryEntry { id } => {
                if self.places.delete_history_entry(id) {
                    self.save_history();
                    self.push_ui_state_all();
                }
            }
            FromUi::ClearHistory { range } => {
                self.places.clear_history(range);
                self.save_history();
                self.push_ui_state_all();
                self.push_history_query(win_id, "", 500);
            }
            FromUi::SetOverlayOpen { open } => {
                if open {
                    self.close_app_menu(win_id, false);
                    self.close_site_info(win_id, false);
                }
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    inst.overlay_open = open;
                }
                self.sync_active_webview(win_id);
            }
            FromUi::NextTab => {
                let mutation = self.session.cycle_tab(win_id, 1);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::PrevTab => {
                let mutation = self.session.cycle_tab(win_id, -1);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::ActivateTabIndex { index } => {
                let mutation = self.session.activate_tab_index(win_id, index);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::MoveActiveTab { delta } => {
                let mutation = self.session.move_active_tab_by(win_id, delta);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::OpenClearBrowsingData => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                }
                self.settings_status = None;
                let url = format!("{}#privacy", state::SETTINGS_URL);
                let mutation = self.session.open_or_focus_internal_page(win_id, &url);
                self.resources = measure_browser_ram();
                self.apply_mutation(win_id, mutation);
                if let Some(inst) = self.windows.get(&win_id) {
                    let _ = inst.shell_webview.evaluate_script(
                        "window.__chromanionJumpSetting && window.__chromanionJumpSetting('privacy', 'clear_browsing_data');",
                    );
                }
            }
            FromUi::ExtOpenPopup => {
                let is_private = self.session.is_window_private(win_id);
                let first_popup_key = self.ext_manager.read().ok().and_then(|m| {
                    m.extensions
                        .iter()
                        .find(|e| {
                            e.enabled
                                && (!is_private || e.allow_in_private)
                                && e.effective_popup().is_some()
                        })
                        .map(|e| e.key.clone())
                });
                if let Some(key) = first_popup_key {
                    self.open_extension_popup(win_id, &key);
                }
            }
            FromUi::ExtAutofillLogin => {
                let is_private = self.session.is_window_private(win_id);
                let targets: Vec<String> = self
                    .ext_manager
                    .read()
                    .map(|m| {
                        m.extensions
                            .iter()
                            .filter(|e| e.enabled && (!is_private || e.allow_in_private))
                            .map(|e| e.key.clone())
                            .collect()
                    })
                    .unwrap_or_default();
                let active_tab_json = self
                    .session
                    .window(win_id)
                    .and_then(|w| {
                        w.active_tab()
                            .map(|t| self.tab_to_chrome_json(win_id, w.active_workspace_id, t))
                    })
                    .unwrap_or(Value::Null);
                for ext_key in targets {
                    self.bridge.broadcast_event(
                        "commands.onCommand",
                        json!({ "command": "autofill_login", "tab": active_tab_json }),
                        Some(&ext_key),
                    );
                }
            }
            FromUi::InstallExtensionStore { input } => {
                if !self.session.is_window_private(win_id) {
                    self.start_store_install(input);
                }
            }
            FromUi::InstallExtensionLocal { path } => {
                if !self.session.is_window_private(win_id) {
                    self.start_local_install(path);
                }
            }
            FromUi::ToggleExtension { key, enabled } => {
                let wv2_id = if let Ok(mut mgr) = self.ext_manager.write() {
                    if let Some(ext) = mgr.find_mut(&key) {
                        ext.enabled = enabled;
                        let id = ext.wv2_id.clone();
                        mgr.save();
                        id
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(id) = wv2_id {
                    if let Some(shell_wv) = self.any_normal_shell_webview() {
                        let _ = set_extension_enabled_in_webview2(shell_wv, &id, enabled);
                    }
                }
                if !enabled {
                    self.close_all_extension_popups(Some(&key));
                    self.close_all_side_panels(Some(&key));
                }
                self.sync_private_extensions_in_webview2();
                self.rebuild_ext_shortcuts();
                self.push_ui_state_all();
            }
            FromUi::SetExtensionPinned { key, pinned } => {
                if let Ok(mut mgr) = self.ext_manager.write() {
                    if let Some(ext) = mgr.find_mut(&key) {
                        ext.pinned = pinned;
                        mgr.save();
                    }
                }
                self.push_ui_state_all();
            }
            FromUi::SetExtensionAllowInPrivate { key, allowed } => {
                if !self.session.is_window_private(win_id) {
                    if let Ok(mut mgr) = self.ext_manager.write() {
                        if let Some(ext) = mgr.find_mut(&key) {
                            ext.allow_in_private = allowed;
                            mgr.save();
                        }
                    }
                    self.sync_private_extensions_in_webview2();
                    self.push_ui_state_all();
                }
            }
            FromUi::SetExtensionCommandShortcut {
                key,
                command,
                shortcut,
            } => {
                let res = self
                    .ext_manager
                    .write()
                    .ok()
                    .map(|mut mgr| mgr.set_command_shortcut(&key, &command, Some(&shortcut)));
                match res {
                    Some(Ok(_)) => {
                        self.ext_status = None;
                        self.rebuild_ext_shortcuts();
                    }
                    Some(Err(err)) => {
                        self.ext_status = Some(err);
                    }
                    None => {}
                }
                self.push_ui_state_all();
            }
            FromUi::ResetExtensionCommandShortcut { key, command } => {
                if let Ok(mut mgr) = self.ext_manager.write() {
                    let _ = mgr.set_command_shortcut(&key, &command, None);
                }
                self.rebuild_ext_shortcuts();
                self.push_ui_state_all();
            }
            FromUi::SetShortcutCapture { active } => {
                self.shortcut_capture_active.store(active, Ordering::Relaxed);
            }
            FromUi::RemoveExtension { key } => {
                self.remove_extension_by_key(&key);
            }
            FromUi::ClickExtensionAction { key } => {
                self.click_extension_action(win_id, &key);
            }
            FromUi::OpenExtensionSidePanel { key } => {
                let already_open = self
                    .windows
                    .get(&win_id)
                    .and_then(|w| w.side_panel.as_ref())
                    .map(|sp| sp.ext_key == key)
                    .unwrap_or(false);
                if already_open {
                    self.close_side_panel(win_id);
                } else if let Err(err) = self.open_extension_side_panel(win_id, &key, None) {
                    self.ext_status = Some(err);
                    self.push_ui_state(win_id);
                }
            }
            FromUi::CloseSidePanel => {
                self.close_side_panel(win_id);
            }
            FromUi::ResizeSidePanel { width } => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if let Some(sp) = &mut inst.side_panel {
                        sp.width = width.clamp(SIDE_PANEL_MIN_WIDTH, SIDE_PANEL_MAX_WIDTH);
                    }
                }
                self.resize_window(win_id);
                self.push_ui_state(win_id);
            }
            FromUi::OpenExtensionOptions { key } => {
                if !self.is_extension_allowed_in_window(win_id, &key) {
                    return false;
                }
                let wv2_id = self.wv2_id_for_window(win_id, &key);
                let url = self
                    .ext_manager
                    .read()
                    .ok()
                    .and_then(|m| m.find(&key).and_then(|e| e.options_url_for_wv2(wv2_id.as_deref())));
                if let Some(opt_url) = url {
                    if let Some(inst) = self.windows.get_mut(&win_id) {
                        inst.overlay_open = false;
                    }
                    if let Some(ws_id) = self.session.window(win_id).map(|w| w.active_workspace_id) {
                        let (_, m) = self.session.open_tab(win_id, ws_id, opt_url, false);
                        self.apply_mutation(win_id, m);
                    }
                }
            }
            FromUi::CloseExtensionPopup => {
                self.close_extension_popup(win_id);
            }
            FromUi::CheckExtensionUpdates => {
                if !self.session.is_window_private(win_id) {
                    self.start_extension_update_check(true);
                }
            }
            FromUi::SetAutoUpdateExtensions { enabled } => {
                self.session.settings.auto_update_extensions = enabled;
                self.save_session();
                self.push_ui_state_all();
            }
            FromUi::TriggerExtensionActionContextMenu { key, menu_item_id } => {
                if !self.is_extension_allowed_in_window(win_id, &key) {
                    return false;
                }
                let click_state = self
                    .context_menus
                    .get_mut(&key)
                    .and_then(|items| ExtContextMenuItem::apply_click_state(items, &menu_item_id));
                let (id_json, parent_id_json, was_checked, checked) =
                    click_state.unwrap_or_else(|| (json!(menu_item_id), None, None, None));
                let active_tab_json = self
                    .session
                    .window(win_id)
                    .and_then(|w| {
                        w.active_tab()
                            .map(|t| self.tab_to_chrome_json(win_id, w.active_workspace_id, t))
                    })
                    .unwrap_or(Value::Null);
                let page_url = self
                    .session
                    .window(win_id)
                    .and_then(|w| w.active_tab())
                    .map(|t| t.url.clone())
                    .unwrap_or_default();
                let mut info = json!({
                    "menuItemId": id_json,
                    "editable": false,
                    "pageUrl": page_url,
                });
                if let Some(pid) = parent_id_json {
                    info["parentMenuItemId"] = pid;
                }
                if let Some(wc) = was_checked {
                    info["wasChecked"] = json!(wc);
                }
                if let Some(c) = checked {
                    info["checked"] = json!(c);
                }
                self.bridge.broadcast_event(
                    "contextMenus.onClicked",
                    json!({ "info": info, "tab": active_tab_json }),
                    Some(&key),
                );
            }
            FromUi::OpenDownloads => {
                if let Some(inst) = self.windows.get_mut(&win_id) {
                    if !inst.window.is_minimized() {
                        inst.has_ever_focused = true;
                    }
                    inst.overlay_open = false;
                }
                self.download_status = None;
                let mutation = self
                    .session
                    .open_or_focus_internal_page(win_id, state::DOWNLOADS_URL);
                self.apply_mutation(win_id, mutation);
            }
            FromUi::CancelDownload { download_id } => {
                if !cancel_native_download(download_id) {
                    if self.downloads.mark_finished(
                        download_id,
                        downloads::DownloadStatus::Canceled,
                        None,
                        0,
                        None,
                        Some("Annulé".to_string()),
                    ) {
                        self.save_downloads();
                        self.push_ui_state_all();
                    }
                }
            }
            FromUi::OpenDownloadFile { download_id } => {
                if let Some(item) = self.downloads.find(download_id) {
                    match open_file_in_os(&item.file_path) {
                        Ok(()) => self.download_status = None,
                        Err(e) => self.download_status = Some(e),
                    }
                    self.push_ui_state(win_id);
                }
            }
            FromUi::RevealDownloadInFolder { download_id } => {
                if let Some(item) = self.downloads.find(download_id) {
                    match reveal_in_folder(&item.file_path) {
                        Ok(()) => self.download_status = None,
                        Err(e) => self.download_status = Some(e),
                    }
                    self.push_ui_state(win_id);
                }
            }
            FromUi::RemoveDownload { download_id } => {
                if self.downloads.remove_item(download_id) {
                    self.save_downloads();
                    self.push_ui_state_all();
                }
            }
            FromUi::ClearFinishedDownloads => {
                if self.downloads.clear_finished() > 0 {
                    self.save_downloads();
                    self.push_ui_state_all();
                }
            }
            FromUi::OpenDownloadsFolder => {
                let dir = effective_downloads_dir(&self.session.settings.download_dir);
                match open_folder_in_os(&dir) {
                    Ok(()) => self.download_status = None,
                    Err(e) => self.download_status = Some(e),
                }
                self.push_ui_state(win_id);
            }
            FromUi::SetDownloadDir { path } => {
                let clean = path.trim().trim_matches('"').to_string();
                self.session.settings.download_dir = clean;
                self.sync_download_dir_shared();
                self.save_session();
                self.download_status = Some(format!(
                    "Dossier de téléchargement : {}",
                    effective_downloads_dir(&self.session.settings.download_dir).display()
                ));
                self.push_ui_state_all();
            }
        }
        false
    }

    fn handle_context_menu_action(
        &mut self,
        tab_id: u64,
        action: ContextMenuAction,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) {
        let Some((win_id, ws_id, tab_title)) = self
            .session
            .find_tab(tab_id)
            .map(|(w, ws, t)| (w, ws, t.display_title()))
        else {
            return;
        };

        match action {
            ContextMenuAction::OpenLinkInNewTab { url, background } => {
                let disp = if background {
                    LinkDisposition::BackgroundTab
                } else {
                    LinkDisposition::ForegroundTab
                };
                self.open_link_with_disposition(win_id, ws_id, tab_id, url, disp, elwt);
            }
            ContextMenuAction::OpenLinkInWorkspace { url, workspace_id } => {
                let final_url =
                    upgrade_url_https_if_needed(&url, self.session.settings.https_only_mode);
                let (new_id, mutation) =
                    self.session.open_tab(win_id, workspace_id, final_url, true);
                self.apply_mutation(win_id, mutation);
                if let Some((wid, w, t)) = self.session.find_tab(new_id) {
                    let tj = self.tab_to_chrome_json(wid, w, t);
                    self.bridge
                        .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                }
            }
            ContextMenuAction::OpenLinkInNewWorkspace { url } => {
                if self.session.is_window_private(win_id) {
                    return;
                }
                let final_url =
                    upgrade_url_https_if_needed(&url, self.session.settings.https_only_mode);
                if let Some((new_ws_id, new_tab_id, name, color, mutation)) =
                    self.session.create_workspace_with_url(win_id, final_url)
                {
                    self.apply_mutation(win_id, mutation);
                    self.bridge.broadcast_event(
                        "tabGroups.onCreated",
                        json!({
                            "group": {
                                "id": new_ws_id,
                                "title": name,
                                "color": color,
                                "collapsed": false,
                                "windowId": win_id,
                            }
                        }),
                        None,
                    );
                    if let Some((wid, w, t)) = self.session.find_tab(new_tab_id) {
                        let tj = self.tab_to_chrome_json(wid, w, t);
                        self.bridge
                            .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                    }
                }
            }
            ContextMenuAction::OpenLinkInNewWindow { url } => {
                let final_url =
                    upgrade_url_https_if_needed(&url, self.session.settings.https_only_mode);
                self.open_new_window(false, vec![final_url], true, Some(win_id), elwt);
            }
            ContextMenuAction::OpenLinkInPrivateWindow { url } => {
                let final_url =
                    upgrade_url_https_if_needed(&url, self.session.settings.https_only_mode);
                self.open_new_window(true, vec![final_url], true, Some(win_id), elwt);
            }
            ContextMenuAction::SearchSelection { query } => {
                let url = build_search_url(&query, &self.session.settings.search_engine_url);
                self.open_link_with_disposition(
                    win_id,
                    ws_id,
                    tab_id,
                    url,
                    LinkDisposition::ForegroundTab,
                    elwt,
                );
            }
            ContextMenuAction::OpenSelectionUrl { url } => {
                self.open_link_with_disposition(
                    win_id,
                    ws_id,
                    tab_id,
                    url,
                    LinkDisposition::ForegroundTab,
                    elwt,
                );
            }
            ContextMenuAction::OpenMediaInNewTab { url } => {
                self.open_link_with_disposition(
                    win_id,
                    ws_id,
                    tab_id,
                    url,
                    LinkDisposition::ForegroundTab,
                    elwt,
                );
            }
            ContextMenuAction::ToggleBookmarkPage { url } => {
                if self.places.is_bookmarked(&url) {
                    let _ = self.handle_ui_command(
                        win_id,
                        FromUi::RemoveBookmarkByUrl { url },
                        elwt,
                    );
                } else {
                    let _ = self.handle_ui_command(
                        win_id,
                        FromUi::AddBookmark {
                            url,
                            title: tab_title,
                            folder: None,
                        },
                        elwt,
                    );
                }
            }
            ContextMenuAction::BookmarkLink { url, title } => {
                if !self.places.is_bookmarked(&url) {
                    let _ = self.handle_ui_command(
                        win_id,
                        FromUi::AddBookmark {
                            url,
                            title,
                            folder: None,
                        },
                        elwt,
                    );
                }
            }
            ContextMenuAction::ExtensionItemClicked {
                ext_key,
                menu_item_id,
                target,
            } => {
                let click_state = self
                    .context_menus
                    .get_mut(&ext_key)
                    .and_then(|items| ExtContextMenuItem::apply_click_state(items, &menu_item_id));
                let (id_json, parent_id_json, was_checked, checked) =
                    click_state.unwrap_or_else(|| (json!(menu_item_id), None, None, None));
                if was_checked.is_some() {
                    self.sync_context_menu_shared();
                }
                let info = target.to_chrome_on_click_data(
                    id_json,
                    parent_id_json,
                    was_checked,
                    checked,
                );
                let tab_json = self
                    .session
                    .find_tab(tab_id)
                    .map(|(w, ws, t)| self.tab_to_chrome_json(w, ws, t))
                    .unwrap_or(Value::Null);
                self.bridge.broadcast_event(
                    "contextMenus.onClicked",
                    json!({
                        "info": info,
                        "tab": tab_json,
                    }),
                    Some(&ext_key),
                );
            }
        }
    }

    fn open_link_with_disposition(
        &mut self,
        win_id: u64,
        ws_id: u64,
        source_tab_id: u64,
        url: String,
        disposition: LinkDisposition,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) {
        let final_url = upgrade_url_https_if_needed(&url, self.session.settings.https_only_mode);
        match disposition {
            LinkDisposition::NewWindow => {
                let is_private = self.session.is_window_private(win_id);
                let _ = self.handle_ui_command(
                    win_id,
                    FromUi::NewWindow {
                        private: is_private,
                        url: Some(final_url),
                    },
                    elwt,
                );
            }
            LinkDisposition::BackgroundTab => {
                let (new_id, mutation) =
                    self.session
                        .open_tab_after(win_id, ws_id, source_tab_id, final_url, true);
                self.apply_mutation(win_id, mutation);
                if let Some((wid, w, t)) = self.session.find_tab(new_id) {
                    let tj = self.tab_to_chrome_json(wid, w, t);
                    self.bridge
                        .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                }
            }
            LinkDisposition::ForegroundTab | LinkDisposition::Default => {
                let (new_id, mutation) =
                    self.session
                        .open_tab_after(win_id, ws_id, source_tab_id, final_url, false);
                self.apply_mutation(win_id, mutation);
                if let Some((wid, w, t)) = self.session.find_tab(new_id) {
                    let tj = self.tab_to_chrome_json(wid, w, t);
                    self.bridge
                        .broadcast_event("tabs.onCreated", json!({ "tab": tj }), None);
                }
            }
        }
    }

    /// Returns `true` if the application should exit (no windows remain).
    fn handle_shortcut_action(
        &mut self,
        win_id: u64,
        action: &str,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) -> bool {
        match action {
            "escape" => {
                self.close_app_menu(win_id, false);
                self.close_site_info(win_id, false);
                self.close_extension_popup(win_id);
                false
            }
            "new_window" => self.handle_ui_command(
                win_id,
                FromUi::NewWindow {
                    private: false,
                    url: None,
                },
                elwt,
            ),
            "new_private_window" => self.handle_ui_command(
                win_id,
                FromUi::NewWindow {
                    private: true,
                    url: None,
                },
                elwt,
            ),
            "close_window" => {
                let tab_count = self
                    .session
                    .window(win_id)
                    .map(|w| w.tab_counts().0)
                    .unwrap_or(0);
                if self.session.settings.confirm_close_multiple_tabs && tab_count > 1 {
                    if let Some(inst) = self.windows.get(&win_id) {
                        if !self.headless {
                            let _ = inst.shell_webview.focus();
                        }
                        let _ = inst.shell_webview.evaluate_script(
                            "window.__chromanionRequestCloseConfirm && window.__chromanionRequestCloseConfirm();",
                        );
                    }
                    false
                } else {
                    self.handle_ui_command(win_id, FromUi::CloseWindow, elwt)
                }
            }
            "reopen_closed_tab" => self.handle_ui_command(win_id, FromUi::ReopenClosedTab, elwt),
            "tab_search" => {
                self.close_extension_popup(win_id);
                if let Some(inst) = self.windows.get(&win_id) {
                    if !self.headless {
                        let _ = inst.shell_webview.focus();
                    }
                    let _ = inst.shell_webview.evaluate_script(
                        "window.__chromanionOpenTabSearch && window.__chromanionOpenTabSearch();",
                    );
                }
                false
            }
            "reload" => self.handle_ui_command(win_id, FromUi::Reload, elwt),
            "hard_reload" => self.handle_ui_command(win_id, FromUi::HardReload, elwt),
            "toggle_fullscreen" => self.handle_ui_command(win_id, FromUi::ToggleFullscreen, elwt),
            "open_devtools" => self.handle_ui_command(win_id, FromUi::OpenDevTools, elwt),
            "print_page" => self.handle_ui_command(win_id, FromUi::PrintPage, elwt),
            "view_source" => self.handle_ui_command(win_id, FromUi::ViewPageSource, elwt),
            "toggle_mute_tab" => {
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    self.handle_ui_command(win_id, FromUi::ToggleMuteTab { tab_id: aid }, elwt)
                } else {
                    false
                }
            }
            "zoom_in" => self.handle_ui_command(win_id, FromUi::ZoomIn, elwt),
            "zoom_out" => self.handle_ui_command(win_id, FromUi::ZoomOut, elwt),
            "zoom_reset" => self.handle_ui_command(win_id, FromUi::ZoomReset, elwt),
            "go_home" => {
                self.handle_ui_command(win_id, FromUi::GoHome { background: false }, elwt)
            }
            "ext_open_popup" => self.handle_ui_command(win_id, FromUi::ExtOpenPopup, elwt),
            "ext_autofill_login" => self.handle_ui_command(win_id, FromUi::ExtAutofillLogin, elwt),
            "new_tab" => self.handle_ui_command(
                win_id,
                FromUi::NewTab {
                    url: None,
                    background: Some(false),
                },
                elwt,
            ),
            "close_tab" => {
                if let Some(aid) = self.session.window(win_id).and_then(|w| w.active_tab_id()) {
                    self.handle_ui_command(win_id, FromUi::CloseTab { tab_id: aid }, elwt)
                } else {
                    false
                }
            }
            "focus_omnibox" => {
                self.close_extension_popup(win_id);
                if let Some(inst) = self.windows.get(&win_id) {
                    if !self.headless {
                        let _ = inst.shell_webview.focus();
                    }
                    let _ = inst.shell_webview.evaluate_script(
                        "window.__chromanionFocusOmnibox && window.__chromanionFocusOmnibox();",
                    );
                }
                false
            }
            "focus_omnibox_search" => {
                self.close_extension_popup(win_id);
                if let Some(inst) = self.windows.get(&win_id) {
                    if !self.headless {
                        let _ = inst.shell_webview.focus();
                    }
                    let _ = inst.shell_webview.evaluate_script(
                        "window.__chromanionFocusOmniboxSearch && window.__chromanionFocusOmniboxSearch();",
                    );
                }
                false
            }
            "toggle_sidebar" => {
                self.handle_ui_command(win_id, FromUi::ToggleSidebarCollapsed, elwt)
            }
            "toggle_bookmarks_bar" => {
                let next = !self.session.settings.show_bookmarks_bar;
                self.handle_ui_command(win_id, FromUi::SetShowBookmarksBar { show: next }, elwt)
            }
            "bookmark_current" => {
                self.close_extension_popup(win_id);
                if let Some(inst) = self.windows.get(&win_id) {
                    if !self.headless {
                        let _ = inst.shell_webview.focus();
                    }
                    let _ = inst.shell_webview.evaluate_script(
                        "window.__chromanionBookmarkCurrent && window.__chromanionBookmarkCurrent();",
                    );
                }
                false
            }
            "open_bookmarks" => self.handle_ui_command(win_id, FromUi::OpenBookmarks, elwt),
            "open_history" => self.handle_ui_command(win_id, FromUi::OpenHistory, elwt),
            "open_downloads" => self.handle_ui_command(win_id, FromUi::OpenDownloads, elwt),
            "open_clear_browsing_data" => {
                self.handle_ui_command(win_id, FromUi::OpenClearBrowsingData, elwt)
            }
            "open_settings" => self.handle_ui_command(
                win_id,
                FromUi::OpenSettings {
                    section: Some("resources".to_string()),
                },
                elwt,
            ),
            "next_tab" => self.handle_ui_command(win_id, FromUi::NextTab, elwt),
            "prev_tab" => self.handle_ui_command(win_id, FromUi::PrevTab, elwt),
            "move_tab_prev" => {
                self.handle_ui_command(win_id, FromUi::MoveActiveTab { delta: -1 }, elwt)
            }
            "move_tab_next" => {
                self.handle_ui_command(win_id, FromUi::MoveActiveTab { delta: 1 }, elwt)
            }
            "tab_1" => self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 0 }, elwt),
            "tab_2" => self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 1 }, elwt),
            "tab_3" => self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 2 }, elwt),
            "tab_4" => self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 3 }, elwt),
            "tab_5" => self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 4 }, elwt),
            "tab_6" => self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 5 }, elwt),
            "tab_7" => self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 6 }, elwt),
            "tab_8" => self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 7 }, elwt),
            "tab_last" => {
                self.handle_ui_command(win_id, FromUi::ActivateTabIndex { index: 8 }, elwt)
            }
            "back" => self.handle_ui_command(win_id, FromUi::Back, elwt),
            "forward" => self.handle_ui_command(win_id, FromUi::Forward, elwt),
            _ => false,
        }
    }

    /// Returns `true` if the application should exit (no windows remain).
    fn handle_content_message(
        &mut self,
        tab_id: u64,
        body: &str,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) -> bool {
        let Ok(msg) = serde_json::from_str::<FromContent>(body) else {
            return false;
        };
        let Some((win_id, ws_id, _)) = self.session.find_tab(tab_id) else {
            return false;
        };
        match msg {
            FromContent::OpenBackgroundLink { url } => {
                self.open_link_with_disposition(
                    win_id,
                    ws_id,
                    tab_id,
                    url,
                    LinkDisposition::BackgroundTab,
                    elwt,
                );
                false
            }
            FromContent::OpenLink { url, disposition } => {
                let disp = match disposition.as_str() {
                    "background_tab" => LinkDisposition::BackgroundTab,
                    "foreground_tab" => LinkDisposition::ForegroundTab,
                    "new_window" => LinkDisposition::NewWindow,
                    _ => LinkDisposition::Default,
                };
                self.open_link_with_disposition(win_id, ws_id, tab_id, url, disp, elwt);
                false
            }
            FromContent::Shortcut { action } => self.handle_shortcut_action(win_id, &action, elwt),
            FromContent::StoreSync { url } => {
                let verified_origin = self
                    .windows
                    .get(&win_id)
                    .and_then(|inst| inst.tab_webviews.get(&tab_id))
                    .and_then(|wv| wv.url().ok())
                    .or_else(|| self.session.find_tab(tab_id).map(|(_, _, t)| t.url.clone()))
                    .map(|u| is_chrome_web_store_url(&u))
                    .unwrap_or(false);
                if verified_origin {
                    if is_chrome_web_store_url(&url) {
                        if let Some((wid, true)) = self.session.update_tab_url(tab_id, url.clone())
                        {
                            self.record_tab_visit(tab_id, &url);
                            if !self.session.is_window_private(wid) {
                                self.save_session();
                            }
                            self.broadcast_tab_updated(tab_id, json!({ "url": url }));
                            self.push_ui_state(wid);
                        }
                    }
                    self.sync_chrome_web_store_tab(win_id, tab_id);
                }
                false
            }
            FromContent::StoreInstall { ext_id } => {
                let verified_origin = !self.session.is_window_private(win_id)
                    && self
                        .windows
                        .get(&win_id)
                        .and_then(|inst| inst.tab_webviews.get(&tab_id))
                        .and_then(|wv| wv.url().ok())
                        .or_else(|| self.session.find_tab(tab_id).map(|(_, _, t)| t.url.clone()))
                        .map(|u| is_chrome_web_store_url(&u))
                        .unwrap_or(false);
                if verified_origin {
                    if let Some(clean_id) = extract_store_id(&ext_id) {
                        if clean_id.eq_ignore_ascii_case(ext_id.trim()) {
                            self.start_store_install(clean_id);
                        }
                    }
                }
                false
            }
            FromContent::StoreRemove { ext_id } => {
                let verified_origin = !self.session.is_window_private(win_id)
                    && self
                        .windows
                        .get(&win_id)
                        .and_then(|inst| inst.tab_webviews.get(&tab_id))
                        .and_then(|wv| wv.url().ok())
                        .or_else(|| self.session.find_tab(tab_id).map(|(_, _, t)| t.url.clone()))
                        .map(|u| is_chrome_web_store_url(&u))
                        .unwrap_or(false);
                if verified_origin {
                    if let Some(clean_id) = extract_store_id(&ext_id) {
                        if clean_id.eq_ignore_ascii_case(ext_id.trim()) {
                            self.remove_extension_by_key(&clean_id);
                        }
                    }
                }
                false
            }
        }
    }
}

fn url_matches_pattern(url: &str, pattern: &str) -> bool {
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

fn find_bookmark_node<'a>(val: &'a Value, target_id: &str) -> Option<&'a Value> {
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

fn parse_css_color_rgba(css: &str) -> [u8; 4] {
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

fn apply_startup_urls_to_session(session: &mut SessionState, raw_urls: &[String]) {
    if raw_urls.is_empty() {
        return;
    }
    let https_only = session.settings.https_only_mode;
    let urls: Vec<String> = raw_urls
        .iter()
        .filter(|u| !u.trim().is_empty())
        .map(|u| upgrade_url_https_if_needed(u, https_only))
        .collect();
    if urls.is_empty() {
        return;
    }

    let win_id = session.active_window_id;
    let Some(ws_id) = session.window(win_id).map(|w| w.active_workspace_id) else {
        return;
    };

    let solitary_newtab_id = session
        .window(win_id)
        .and_then(|w| w.active_workspace())
        .and_then(|ws| {
            if ws.tabs.len() == 1 && ws.tabs[0].url == NEWTAB_URL {
                Some(ws.tabs[0].id)
            } else {
                None
            }
        });

    for (idx, url) in urls.into_iter().enumerate() {
        if idx == 0 {
            if let Some(reuse_id) = solitary_newtab_id {
                if let Some(ws) = session
                    .window_mut(win_id)
                    .and_then(|w| w.active_workspace_mut())
                {
                    ws.tabs[0] = Tab::from_url(reuse_id, url, false);
                    ws.active_tab_id = Some(reuse_id);
                }
            } else {
                let _ = session.open_tab(win_id, ws_id, url, false);
            }
        } else {
            // Preserve strict deferred loading: extra CLI URLs stay Deferred until clicked.
            let _ = session.open_tab(win_id, ws_id, url, true);
        }
    }
}

fn main() -> wry::Result<()> {
    init_windows_app_id();

    let data_dir = default_data_dir();
    let launch_args = LaunchArgs::from_env(DEFAULT_SEARCH_TEMPLATE);

    if launch_args.register_os {
        match register_current_exe_in_hkcu() {
            Ok(exe) => {
                eprintln!(
                    "[chromanion] Registered OS browser & file associations in HKCU for {}",
                    exe.display()
                );
                return Ok(());
            }
            Err(err) => {
                eprintln!("[chromanion] Failed to register OS associations: {err}");
                std::process::exit(1);
            }
        }
    }
    if launch_args.unregister_os {
        match unregister_from_hkcu() {
            Ok(()) => {
                eprintln!("[chromanion] Unregistered OS browser & file associations from HKCU.");
                return Ok(());
            }
            Err(err) => {
                eprintln!("[chromanion] Failed to unregister OS associations: {err}");
                std::process::exit(1);
            }
        }
    }

    let user_data_dir = data_dir.join("User Data");
    let _ = std::fs::create_dir_all(&user_data_dir);

    // Single-instance check BEFORE creating WebContext or touching User Data!
    // Clicking a link from Discord/Outlook/VS Code forwards the URL to the already-running
    // primary instance over a profile-scoped Windows Named Pipe and exits cleanly.
    let single_instance_guard = if launch_args.disable_single_instance {
        None
    } else {
        let req = launch_args.to_external_launch_request();
        match acquire_single_instance_or_forward(&data_dir, &req) {
            SingleInstanceOutcome::Primary(guard) => Some(guard),
            SingleInstanceOutcome::ForwardedToPrimary => return Ok(()),
        }
    };

    let session_path = data_dir.join("session.json");
    let bookmarks_path = data_dir.join("bookmarks.json");
    let history_path = data_dir.join("history.json");
    let downloads_path = data_dir.join("downloads.json");

    let places = PlacesStore::load_or_default(&bookmarks_path, &history_path);

    let start_private = launch_args.private;

    let mut session = if start_private {
        SessionState::new_private_with_settings_from(&session_path)
    } else {
        SessionState::load_or_default(&session_path)
    };

    apply_startup_urls_to_session(&mut session, &launch_args.urls);

    if let Ok(raw_timeout) = std::env::var("CHROMANION_SHELL_MEMORY_TIMEOUT_SECS") {
        if let Ok(secs) = raw_timeout.trim().parse::<u64>() {
            session.settings.memory_saver_enabled = secs > 0;
            session.settings.memory_saver_timeout_secs = secs;
        }
    }
    let system_dark = theme::is_system_dark_mode();

    let start_minimized = launch_args.start_minimized;
    let headless = launch_args.headless;

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    // Start the single-instance Named Pipe server immediately so any rapid secondary launch
    // queues into our event loop even while WebView2 finishes initializing.
    if let Some(ref guard) = single_instance_guard {
        let ipc_proxy = proxy.clone();
        guard.start_ipc_server(move |req| {
            ipc_proxy.send_event(UserEvent::ExternalLaunch(req)).is_ok()
        });
    }

    #[cfg(target_os = "windows")]
    let (app_icon_small, app_icon_big) = load_windows_app_icons();

    // Start local loopback Chrome Extension API bridge (127.0.0.1:<ephemeral>)
    let rpc_proxy = proxy.clone();
    let bridge = ExtensionBridge::start(move |req, reply_tx| {
        if rpc_proxy
            .send_event(UserEvent::ExtensionRpc { req, reply_tx })
            .is_err()
        {
            // Event loop already closed
        }
    })
    .expect("Failed to start Chromanion extension RPC bridge");

    // Load extension registry and refresh chromanion-shim.js with fresh port & token
    let mut ext_manager_raw = ExtensionManager::load(&data_dir);
    if let Ok(extra_ext) = std::env::var("CHROMANION_SHELL_LOAD_EXTENSION") {
        let trimmed = extra_ext.trim();
        if !trimmed.is_empty() {
            match ext_manager_raw.stage_local_folder(
                PathBuf::from(trimmed).as_path(),
                &bridge.base_url(),
                &bridge.token,
            ) {
                Ok(ext) => ext_manager_raw.register_or_update(ext),
                Err(e) => {
                    eprintln!("[chromanion] failed to load CHROMANION_SHELL_LOAD_EXTENSION: {e}")
                }
            }
        }
    }
    if let Ok(store_ext) = std::env::var("CHROMANION_SHELL_INSTALL_STORE") {
        let trimmed = store_ext.trim();
        if !trimmed.is_empty() {
            match ext_manager_raw.stage_from_chrome_web_store(
                trimmed,
                &bridge.base_url(),
                &bridge.token,
            ) {
                Ok(ext) => {
                    eprintln!(
                        "[chromanion-ext] staged store ext: {} v{} popup={:?}",
                        ext.name, ext.version, ext.default_popup
                    );
                    ext_manager_raw.register_or_update(ext);
                }
                Err(e) => eprintln!("[chromanion-ext] failed to stage store ext {trimmed}: {e}"),
            }
        }
    }
    ext_manager_raw.refresh_all_shims(&bridge.base_url(), &bridge.token);
    let ext_manager = Arc::new(RwLock::new(ext_manager_raw));
    let favicons = Arc::new(RwLock::new(FaviconStore::load(&data_dir)));

    // Single unified WebContext shared by ALL windows (normal + InPrivate), tabs & popups:
    // keeps ONLY ONE WebView2 browser/GPU/network process tree!
    let web_context = WebContext::new(Some(user_data_dir));

    let active_win_id = session.active_window_id;
    let startup_win_ids: Vec<u64> = {
        // Build background restored windows FIRST (unfocused), and the active foreground window LAST!
        let mut ids: Vec<u64> = session
            .windows
            .iter()
            .map(|w| w.id)
            .filter(|&id| id != active_win_id)
            .collect();
        if session.window(active_win_id).is_some() {
            ids.push(active_win_id);
        }
        ids
    };

    let downloads = DownloadManager::load_or_default(&downloads_path);
    let site_permissions_path = data_dir.join("site-permissions.json");
    let site_permissions = Arc::new(RwLock::new(SitePermissionsStore::load(
        &site_permissions_path,
    )));
    let next_download_id = Arc::new(AtomicU64::new(downloads.next_id.max(1)));
    let download_dir_shared = Arc::new(RwLock::new(effective_downloads_dir(
        &session.settings.download_dir,
    )));

    let mut runtime = BrowserRuntime {
        proxy: proxy.clone(),
        #[cfg(target_os = "windows")]
        app_icon_small,
        #[cfg(target_os = "windows")]
        app_icon_big,
        web_context,
        windows: HashMap::new(),
        tao_to_win: HashMap::new(),
        last_focused_window_id: None,
        session,
        places,
        session_path,
        bookmarks_path,
        history_path,
        site_permissions,
        site_permissions_path,
        downloads,
        downloads_path,
        download_dir_shared,
        next_download_id,
        download_status: None,
        settings_status: None,
        newtab_wallpaper_version: if has_custom_wallpaper_file(&data_dir) {
            1
        } else {
            0
        },
        newtab_status: None,
        detected_profiles: Vec::new(),
        import_in_progress: false,
        last_import_report: None,
        os_registration: query_os_registration_status(),
        _single_instance_guard: single_instance_guard,
        webview2_version: webview2_runtime_version(),
        data_dir,
        system_dark,
        auto_unloaded_count: 0,
        resources: measure_browser_ram(),
        bridge,
        ext_manager,
        favicons,
        ext_status: None,
        installing_extensions: HashSet::new(),
        ext_install_errors: HashMap::new(),
        extensions_loaded_in_wv2: false,
        private_ext_wv2_ids: HashMap::new(),
        ext_update_checking: false,
        startup_instant: Instant::now(),
        recently_closed: VecDeque::new(),
        context_menus: HashMap::new(),
        context_menu_shared: Arc::new(RwLock::new(ContextMenuSharedState::default())),
        ext_menu_icon_cache: RwLock::new(HashMap::new()),
        ext_shortcuts: Arc::new(RwLock::new(HashMap::new())),
        shortcut_capture_active: Arc::new(AtomicBool::new(false)),
        side_panel_states: HashMap::new(),
        action_tab_overrides: HashMap::new(),
        headless,
    };
    runtime.rebuild_ext_shortcuts();
    runtime.sync_context_menu_shared();

    for (idx, wid) in startup_win_ids.iter().copied().enumerate() {
        let is_primary = wid == active_win_id;
        let cascade = if idx > 0 {
            Some(((idx as i32) * 28, (idx as i32) * 28))
        } else {
            None
        };
        // Rule: only the foreground window (active_win_id) gets focus at startup (unless --start-minimized);
        // background restored windows start unfocused and stay strictly Deferred (0 requests) until focused!
        runtime.spawn_window_instance(
            wid,
            &event_loop,
            is_primary && !start_minimized,
            start_minimized,
            false,
            cascade,
        )?;
    }

    // Optional automated test hook: CHROMANION_IMPORT_AUTO_BROWSER=all|chrome|firefox|opera_gx
    // Runs the full direct browser import pipeline synchronously on startup and writes
    // `import-reports.json` into `data_dir` (used by tests/verify-browser-import.mjs).
    if let Ok(auto_target) = std::env::var("CHROMANION_IMPORT_AUTO_BROWSER") {
        let filter = auto_target.trim().to_ascii_lowercase();
        if !filter.is_empty() {
            let profiles = discover_browser_profiles();
            runtime.detected_profiles = profiles.clone();
            let mut reports: Vec<ImportReport> = Vec::new();
            let opts = ImportOptions::default();
            for prof in profiles {
                let matches = filter == "all"
                    || (filter == "chrome" && prof.browser == BrowserKind::Chrome)
                    || (filter == "firefox" && prof.browser == BrowserKind::Firefox)
                    || (filter == "opera_gx" && prof.browser == BrowserKind::OperaGx);
                if matches {
                    let extracted = extract_profile_data(&prof, &opts);
                    let rep = runtime.finish_browser_import(active_win_id, prof, opts.clone(), extracted);
                    reports.push(rep);
                }
            }
            if let Ok(json) = serde_json::to_string_pretty(&reports) {
                let _ = std::fs::write(runtime.data_dir.join("import-reports.json"), json);
            }
        }
    }

    // Start automatic Memory Saver background ticker (default 5s; configurable via env for tests)
    let sweep_ms: u64 = std::env::var("CHROMANION_SHELL_SWEEP_MS")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .filter(|&ms| ms >= 100)
        .unwrap_or(5000);
    let ticker_proxy = proxy.clone();
    std::thread::Builder::new()
        .name("chromanion-memory-saver".into())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_millis(sweep_ms));
            if ticker_proxy.send_event(UserEvent::MemorySaverTick).is_err() {
                break;
            }
        })
        .ok();

    event_loop.run(move |event, elwt, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                window_id, event, ..
            } => {
                let Some(&win_id) = runtime.tao_to_win.get(&window_id) else {
                    return;
                };
                match event {
                    WindowEvent::CloseRequested => {
                        let tab_count = runtime
                            .session
                            .window(win_id)
                            .map(|w| w.tab_counts().0)
                            .unwrap_or(0);
                        if runtime.session.settings.confirm_close_multiple_tabs && tab_count > 1 {
                            if let Some(inst) = runtime.windows.get(&win_id) {
                                if !runtime.headless {
                                    let _ = inst.shell_webview.focus();
                                }
                                let _ = inst.shell_webview.evaluate_script(
                                    "window.__chromanionRequestCloseConfirm && window.__chromanionRequestCloseConfirm();",
                                );
                            }
                        } else if runtime.close_window(win_id) {
                            *control_flow = ControlFlow::Exit;
                        }
                    }
                    WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                        let (woke, max_changed) = if let Some(inst) = runtime.windows.get_mut(&win_id)
                        {
                            inst.window_minimized = inst.window.is_minimized();
                            let now_max = inst.window.is_maximized();
                            let max_changed = now_max != inst.window_maximized;
                            inst.window_maximized = now_max;
                            let woke = if !inst.window_minimized
                                && inst.window_focused
                                && !inst.has_ever_focused
                            {
                                inst.has_ever_focused = true;
                                true
                            } else {
                                false
                            };
                            (woke, max_changed)
                        } else {
                            (false, false)
                        };
                        if woke {
                            runtime.sync_active_webview(win_id);
                            runtime.push_ui_state(win_id);
                        } else if max_changed {
                            runtime.push_ui_state(win_id);
                        }
                        runtime.resize_window(win_id);
                    }
                    WindowEvent::Focused(focused) => {
                        let mut woke = false;
                        let mut focus_changed = false;
                        let mut is_priv = false;
                        if let Some(inst) = runtime.windows.get_mut(&win_id) {
                            focus_changed = inst.window_focused != focused;
                            inst.window_focused = focused;
                            inst.window_minimized = inst.window.is_minimized();
                            is_priv = inst.is_private;
                            if focused && !inst.window_minimized && !inst.has_ever_focused {
                                inst.has_ever_focused = true;
                                woke = true;
                            }
                        }
                        if focused {
                            runtime.last_focused_window_id = Some(win_id);
                            if !is_priv {
                                runtime.session.active_window_id = win_id;
                            }
                            let latest_os = query_os_registration_status();
                            if latest_os != runtime.os_registration {
                                runtime.os_registration = latest_os;
                                focus_changed = true;
                            }
                            runtime.bridge.broadcast_event(
                                "windows.onFocusChanged",
                                json!({ "windowId": win_id }),
                                None,
                            );
                        } else {
                            runtime.close_app_menu(win_id, true);
                            runtime.close_site_info(win_id, true);
                            if !runtime.windows.values().any(|w| w.window_focused) {
                                runtime.bridge.broadcast_event(
                                    "windows.onFocusChanged",
                                    json!({ "windowId": -1 }),
                                    None,
                                );
                            }
                        }
                        if woke {
                            runtime.sync_active_webview(win_id);
                            runtime.push_ui_state(win_id);
                        } else if focus_changed {
                            runtime.push_ui_state(win_id);
                        }
                    }
                    WindowEvent::ThemeChanged(new_theme) => {
                        runtime.system_dark = matches!(new_theme, TaoTheme::Dark);
                        if runtime.session.settings.theme == ThemePreference::System {
                            runtime.apply_theme_all();
                        }
                        runtime.push_ui_state_all();
                    }
                    _ => {}
                }
            }
            Event::UserEvent(user_event) => match user_event {
                UserEvent::UiMessage { win_id, body } => {
                    match serde_json::from_str::<FromUi>(&body) {
                        Ok(cmd) => {
                            if runtime.handle_ui_command(win_id, cmd, elwt) {
                                *control_flow = ControlFlow::Exit;
                            }
                        }
                        Err(err) => eprintln!("[chromanion] invalid UI IPC '{body}': {err}"),
                    }
                }
                UserEvent::ContentMessage { tab_id, body } => {
                    if runtime.handle_content_message(tab_id, &body, elwt) {
                        *control_flow = ControlFlow::Exit;
                    }
                }
                UserEvent::TabAccelerator { tab_id, event } => {
                    if let Some((win_id, _, _)) = runtime.session.find_tab(tab_id) {
                        match event {
                            AcceleratorEvent::BuiltIn(action) => {
                                if runtime.handle_shortcut_action(win_id, action, elwt) {
                                    *control_flow = ControlFlow::Exit;
                                }
                            }
                            AcceleratorEvent::ExtensionCommand { ext_key, command } => {
                                runtime.handle_extension_command(win_id, &ext_key, &command);
                            }
                        }
                    }
                }
                UserEvent::ContextMenuAction { tab_id, action } => {
                    runtime.handle_context_menu_action(tab_id, action, elwt);
                }
                UserEvent::WindowAccelerator { win_id, event } => match event {
                    AcceleratorEvent::BuiltIn(action) => {
                        if runtime.handle_shortcut_action(win_id, action, elwt) {
                            *control_flow = ControlFlow::Exit;
                        }
                    }
                    AcceleratorEvent::ExtensionCommand { ext_key, command } => {
                        runtime.handle_extension_command(win_id, &ext_key, &command);
                    }
                },
                UserEvent::TabTitleChanged { tab_id, title } => {
                    let tab_info = runtime
                        .session
                        .find_tab(tab_id)
                        .map(|(wid, _, t)| (wid, t.url.clone()));
                    let updated = runtime.session.update_tab_title(tab_id, title.clone());
                    let hist_changed = tab_info
                        .as_ref()
                        .filter(|(wid, _)| {
                            runtime.session.settings.record_history
                                && !runtime.session.is_window_private(*wid)
                        })
                        .map(|(_, url)| runtime.places.update_history_title(url, &title))
                        .unwrap_or(false);
                    if hist_changed {
                        runtime.save_history();
                    }
                    if let Some((win_id, true)) = updated {
                        if !runtime.session.is_window_private(win_id) {
                            runtime.save_session();
                        }
                        runtime.push_ui_state(win_id);
                        runtime.broadcast_tab_updated(tab_id, json!({ "title": title }));
                    } else if hist_changed {
                        if let Some((win_id, _)) = tab_info {
                            runtime.push_ui_state(win_id);
                        }
                    }
                }
                UserEvent::SiteFaviconFetched {
                    origins,
                    favicon_uri,
                    bytes,
                } => {
                    let stored = runtime
                        .favicons
                        .write()
                        .ok()
                        .and_then(|mut store| {
                            store.store_for_origins(&origins, &favicon_uri, bytes, false)
                        })
                        .is_some();
                    if stored {
                        runtime.push_ui_state_all();
                    }
                }
                UserEvent::SiteFaviconBatchDone { fetched, announce } => {
                    if announce {
                        runtime.newtab_status = Some(if fetched > 0 {
                            format!("{fetched} favicon(s) mis à jour.")
                        } else {
                            "Aucun nouveau favicon trouvé.".to_string()
                        });
                        runtime.push_ui_state_all();
                    }
                }
                UserEvent::TabFaviconChanged {
                    tab_id,
                    favicon_uri,
                    png_bytes,
                } => {
                    if let Some((win_id, page_url, is_internal)) = runtime
                        .session
                        .find_tab(tab_id)
                        .map(|(wid, _, t)| (wid, t.url.clone(), t.is_internal()))
                    {
                        if !is_internal {
                            let is_private = runtime.session.is_window_private(win_id);
                            if !png_bytes.is_empty() {
                                let stored_key = runtime
                                    .favicons
                                    .write()
                                    .ok()
                                    .and_then(|mut store| {
                                        store.store(&page_url, &favicon_uri, png_bytes, is_private)
                                    });
                                if let Some(key) = stored_key {
                                    let uri_opt = if favicon_uri.trim().is_empty() {
                                        None
                                    } else {
                                        Some(favicon_uri.clone())
                                    };
                                    let updated = runtime.session.update_tab_favicon(
                                        tab_id,
                                        Some(key),
                                        uri_opt,
                                    );
                                    if !is_private {
                                        if matches!(updated, Some((_, true))) {
                                            runtime.save_session();
                                        }
                                        runtime.push_ui_state_all();
                                    } else {
                                        runtime.push_ui_state(win_id);
                                    }
                                    if !favicon_uri.trim().is_empty() {
                                        runtime.broadcast_tab_updated(
                                            tab_id,
                                            json!({ "favIconUrl": favicon_uri }),
                                        );
                                    }
                                }
                            } else if favicon_uri.trim().is_empty() {
                                if let Some((wid, true)) =
                                    runtime.session.update_tab_favicon(tab_id, None, None)
                                {
                                    if !is_private {
                                        runtime.save_session();
                                    }
                                    runtime.push_ui_state(wid);
                                }
                            }
                        }
                    }
                }
                UserEvent::TabNavigation { tab_id, url } => {
                    if !url.starts_with("about:") {
                        let upgraded = upgrade_url_https_if_needed(
                            &url,
                            runtime.session.settings.https_only_mode,
                        );
                        if upgraded != url {
                            if let Some((wid, _, _)) = runtime.session.find_tab(tab_id) {
                                if let Some(wv) = runtime
                                    .windows
                                    .get(&wid)
                                    .and_then(|inst| inst.tab_webviews.get(&tab_id))
                                {
                                    let _ = wv.load_url(&upgraded);
                                }
                            }
                        }
                        let nav_res = runtime.session.update_tab_url(tab_id, url.clone());
                        runtime.record_tab_visit(tab_id, &url);
                        if let Some((win_id, ch)) = nav_res {
                            runtime.sync_domain_permissions_to_webview_origin(win_id, tab_id, &url);
                            if ch {
                                runtime.action_tab_overrides.retain(|(_, tid), _| *tid != tab_id);
                                if !runtime.session.is_window_private(win_id) {
                                    runtime.save_session();
                                }
                                runtime.broadcast_tab_updated(tab_id, json!({ "url": url }));
                            }
                            runtime.push_ui_state(win_id);
                        }
                    }
                }
                UserEvent::TabPageLoad {
                    tab_id,
                    started,
                    url,
                } => {
                    let mut changed = false;
                    let mut target_win = None;
                    if !url.starts_with("about:") && !url.is_empty() {
                        if let Some((wid, ch)) =
                            runtime.session.update_tab_url(tab_id, url.clone())
                        {
                            target_win = Some(wid);
                            changed |= ch;
                        }
                        if !started {
                            runtime.record_tab_visit(tab_id, &url);
                        } else if let Some(wid) = target_win {
                            runtime.sync_domain_permissions_to_webview_origin(wid, tab_id, &url);
                        }
                    }
                    let next_state = if started {
                        TabLoadState::Loading
                    } else {
                        TabLoadState::Loaded
                    };
                    if let Some((wid, ch)) = runtime.session.set_tab_load_state(tab_id, next_state)
                    {
                        target_win = Some(wid);
                        changed |= ch;
                    }
                    if !started {
                        if is_chrome_web_store_url(&url) {
                            if let Some(wid) = target_win
                                .or_else(|| runtime.session.find_tab(tab_id).map(|(w, _, _)| w))
                            {
                                runtime.sync_chrome_web_store_tab(wid, tab_id);
                            }
                        }
                        if let Some((wid, needs_favicon)) = runtime
                            .session
                            .find_tab(tab_id)
                            .map(|(wid, _, t)| (wid, !t.is_internal() && t.favicon_url.is_none()))
                        {
                            if needs_favicon {
                                if let Some(wv) = runtime
                                    .windows
                                    .get(&wid)
                                    .and_then(|inst| inst.tab_webviews.get(&tab_id))
                                {
                                    let fav_proxy = runtime.proxy.clone();
                                    let _ = request_webview2_favicon(
                                        wv,
                                        move |favicon_uri, png_bytes| {
                                            if !png_bytes.is_empty() {
                                                let _ = fav_proxy.send_event(
                                                    UserEvent::TabFaviconChanged {
                                                        tab_id,
                                                        favicon_uri,
                                                        png_bytes,
                                                    },
                                                );
                                            }
                                        },
                                    );
                                }
                            }
                        }
                    }
                    if changed {
                        if let Some(wid) = target_win {
                            runtime.push_ui_state(wid);
                            if !runtime.session.is_window_private(wid) {
                                runtime.save_session();
                            }
                        }
                        runtime.broadcast_tab_updated(
                            tab_id,
                            json!({
                                "status": if started { "loading" } else { "complete" },
                                "url": url
                            }),
                        );
                    }
                }
                UserEvent::TabNewWindow {
                    source_tab_id,
                    url,
                    disposition,
                    user_modifier,
                } => {
                    if !url.is_empty() && !url.starts_with("about:") {
                        if let Some((win_id, ws_id, tab)) = runtime.session.find_tab(source_tab_id)
                        {
                            let source_url = tab.url.clone();
                            let should_block = !user_modifier
                                && runtime
                                    .permissions_store_for_window(win_id)
                                    .read()
                                    .map(|store| {
                                        store.should_block_popup(
                                            &source_url,
                                            runtime.session.settings.block_popups,
                                        )
                                    })
                                    .unwrap_or(runtime.session.settings.block_popups);
                            if should_block {
                                if let Some(inst) = runtime.windows.get_mut(&win_id) {
                                    inst.blocked_popup_url = Some(url);
                                }
                                runtime.push_ui_state(win_id);
                            } else {
                                runtime.open_link_with_disposition(
                                    win_id,
                                    ws_id,
                                    source_tab_id,
                                    url,
                                    disposition,
                                    elwt,
                                );
                            }
                        }
                    }
                }
                UserEvent::PopupNewWindow { win_id, url } => {
                    if !url.is_empty() && !url.starts_with("about:") {
                        runtime.close_extension_popup(win_id);
                        if let Some(ws_id) =
                            runtime.session.window(win_id).map(|w| w.active_workspace_id)
                        {
                            let (new_id, mutation) =
                                runtime.session.open_tab(win_id, ws_id, url, false);
                            runtime.apply_mutation(win_id, mutation);
                            if let Some((wid, w, t)) = runtime.session.find_tab(new_id) {
                                let tj = runtime.tab_to_chrome_json(wid, w, t);
                                runtime.bridge.broadcast_event(
                                    "tabs.onCreated",
                                    json!({ "tab": tj }),
                                    None,
                                );
                            }
                        }
                    }
                }
                UserEvent::SidePanelNewWindow { win_id, url } => {
                    if !url.is_empty() && !url.starts_with("about:") {
                        if let Some(ws_id) =
                            runtime.session.window(win_id).map(|w| w.active_workspace_id)
                        {
                            let (new_id, mutation) =
                                runtime.session.open_tab(win_id, ws_id, url, false);
                            runtime.apply_mutation(win_id, mutation);
                            if let Some((wid, w, t)) = runtime.session.find_tab(new_id) {
                                let tj = runtime.tab_to_chrome_json(wid, w, t);
                                runtime.bridge.broadcast_event(
                                    "tabs.onCreated",
                                    json!({ "tab": tj }),
                                    None,
                                );
                            }
                        }
                    }
                }
                UserEvent::ExtensionRpc { req, reply_tx } => {
                    #[cfg(debug_assertions)]
                    eprintln!("[chromanion-ext] RPC {} from {}", req.method, req.ext_key);
                    let resp = runtime.handle_extension_rpc(req, elwt);
                    let _ = reply_tx.send(resp);
                }
                UserEvent::ExtensionStaged {
                    requested_id,
                    result,
                } => match result {
                    Ok(ext) => {
                        let key = ext.key.clone();
                        let name = ext.name.clone();
                        runtime.installing_extensions.insert(key.clone());
                        runtime.ext_install_errors.remove(&key);
                        let staged_dir = if let Ok(mut mgr) = runtime.ext_manager.write() {
                            let d = mgr.staged_dir(&key);
                            mgr.register_or_update(ext);
                            d
                        } else {
                            runtime.data_dir.join("Extensions").join(&key)
                        };
                        runtime.ext_status = Some(format!("Installation de « {name} »…"));
                        runtime.push_ui_state_all();
                        runtime.sync_all_chrome_web_store_tabs();

                        let proxy = runtime.proxy.clone();
                        let k_clone = key.clone();
                        if let Some(shell_wv) = runtime.any_normal_shell_webview() {
                            if let Err(err) =
                                add_extension_to_webview2(shell_wv, &staged_dir, move |res| {
                                    let _ = proxy.send_event(UserEvent::ExtensionLoadedInWebView2 {
                                        key: k_clone,
                                        result: res,
                                        from_install: true,
                                    });
                                })
                            {
                                runtime.installing_extensions.remove(&key);
                                runtime.ext_install_errors.insert(
                                    key,
                                    format!("Impossible de charger l'extension : {err}"),
                                );
                                runtime.ext_status =
                                    Some(format!("Impossible de charger l'extension : {err}"));
                                runtime.push_ui_state_all();
                                runtime.sync_all_chrome_web_store_tabs();
                            }
                        } else {
                            runtime.installing_extensions.remove(&key);
                            runtime.sync_all_chrome_web_store_tabs();
                        }
                    }
                    Err(err) => {
                        if let Some(id) = requested_id {
                            runtime.installing_extensions.remove(&id);
                            runtime.ext_install_errors.insert(id, err.clone());
                        }
                        runtime.ext_status = Some(format!("Erreur d'installation : {err}"));
                        runtime.push_ui_state_all();
                        runtime.sync_all_chrome_web_store_tabs();
                    }
                },
                UserEvent::ExtensionLoadedInWebView2 {
                    key,
                    result,
                    from_install,
                } => match result {
                    Ok((wv2_id, wv2_name)) => {
                        #[cfg(debug_assertions)]
                        eprintln!(
                            "[chromanion-ext] loaded key={key} wv2_id={wv2_id} name={wv2_name}"
                        );
                        runtime.installing_extensions.remove(&key);
                        runtime.ext_install_errors.remove(&key);
                        let (display_name, should_disable) =
                            if let Ok(mut mgr) = runtime.ext_manager.write() {
                                mgr.set_wv2_id(&key, wv2_id.clone(), Some(wv2_name));
                                let ext = mgr.find(&key);
                                (
                                    ext.map(|e| e.name.clone()).unwrap_or_else(|| key.clone()),
                                    ext.map(|e| !e.enabled).unwrap_or(false),
                                )
                            } else {
                                (key.clone(), false)
                            };
                        if should_disable {
                            if let Some(shell_wv) = runtime.any_normal_shell_webview() {
                                let _ =
                                    set_extension_enabled_in_webview2(shell_wv, &wv2_id, false);
                            }
                        }
                        if from_install {
                            runtime.ext_status =
                                Some(format!("Extension « {display_name} » installée et active."));
                        }
                        runtime.rebuild_ext_shortcuts();
                        runtime.sync_private_extensions_in_webview2();
                        runtime.push_ui_state_all();
                        runtime.sync_all_chrome_web_store_tabs();
                    }
                    Err(err) => {
                        #[cfg(debug_assertions)]
                        eprintln!("[chromanion-ext] FAILED key={key}: {err}");
                        runtime.installing_extensions.remove(&key);
                        if from_install {
                            runtime.ext_install_errors.insert(
                                key.clone(),
                                format!("Échec du chargement de l'extension : {err}"),
                            );
                        }
                        runtime.ext_status =
                            Some(format!("Échec du chargement de l'extension : {err}"));
                        runtime.push_ui_state_all();
                        runtime.sync_all_chrome_web_store_tabs();
                    }
                },
                UserEvent::ExtensionLoadedInPrivateWebView2 { key, result } => {
                    if let Ok((wv2_id, _)) = result {
                        runtime.private_ext_wv2_ids.insert(key, wv2_id);
                        runtime.push_ui_state_all();
                    }
                }
                UserEvent::ExtensionUpdatesChecked {
                    manual,
                    checked,
                    result,
                } => {
                    runtime.ext_update_checking = false;
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    if let Ok(mut mgr) = runtime.ext_manager.write() {
                        mgr.last_update_check = now;
                        mgr.save();
                    }
                    match result {
                        Ok(updates) if !updates.is_empty() => {
                            let count = updates.len();
                            let mut names = Vec::new();
                            for upd in updates {
                                let key = upd.key.clone();
                                let new_ver = upd.new_ext.version.clone();
                                let ext_name = upd.new_ext.name.clone();
                                names.push(format!("{ext_name} v{new_ver}"));
                                runtime.close_all_extension_popups(Some(&key));
                                runtime.close_all_side_panels(Some(&key));
                                let (old_wv2, staged_dir) =
                                    if let Ok(mut mgr) = runtime.ext_manager.write() {
                                        let old = mgr.find(&key).and_then(|e| e.wv2_id.clone());
                                        let dir = mgr.staged_dir(&key);
                                        mgr.register_or_update(upd.new_ext);
                                        (old, dir)
                                    } else {
                                        (None, runtime.data_dir.join("Extensions").join(&key))
                                    };
                                if let Some(shell_wv) = runtime.any_normal_shell_webview() {
                                    if let Some(old_id) = old_wv2 {
                                        let _ = remove_extension_from_webview2(shell_wv, &old_id);
                                    }
                                    let proxy = runtime.proxy.clone();
                                    let k_clone = key.clone();
                                    let _ =
                                        add_extension_to_webview2(shell_wv, &staged_dir, move |res| {
                                            let _ = proxy.send_event(
                                                UserEvent::ExtensionLoadedInWebView2 {
                                                    key: k_clone,
                                                    result: res,
                                                    from_install: false,
                                                },
                                            );
                                        });
                                }
                                if let Some(old_priv_id) = runtime.private_ext_wv2_ids.remove(&key) {
                                    if let Some(priv_wv) = runtime.any_private_shell_webview() {
                                        let _ = remove_extension_from_webview2(priv_wv, &old_priv_id);
                                    }
                                }
                            }
                            runtime.rebuild_ext_shortcuts();
                            runtime.sync_private_extensions_in_webview2();
                            runtime.ext_status = Some(format!(
                                "{count} extension(s) mise(s) à jour : {}.",
                                names.join(", ")
                            ));
                        }
                        Ok(_) => {
                            if manual {
                                runtime.ext_status = Some(format!(
                                    "Toutes vos extensions du Store ({checked}) sont déjà à jour."
                                ));
                            }
                        }
                        Err(err) => {
                            if manual {
                                runtime.ext_status =
                                    Some(format!("Erreur lors de la vérification : {err}"));
                            }
                        }
                    }
                    runtime.push_ui_state_all();
                }
                UserEvent::DownloadEvent { is_private, event } => {
                    runtime.handle_download_native_event(is_private, event);
                }
                UserEvent::BrowsingDataCleared { summary } => {
                    runtime.settings_status = Some(summary);
                    runtime.push_ui_state_all();
                }
                UserEvent::BrowserProfilesScanned { win_id, profiles } => {
                    runtime.detected_profiles = profiles;
                    runtime.push_detected_profiles(win_id);
                }
                UserEvent::BrowserImportFinished {
                    win_id,
                    profile,
                    options,
                    extracted,
                } => {
                    runtime.finish_browser_import(win_id, profile, options, extracted);
                }
                UserEvent::ExternalLaunch(req) => {
                    runtime.handle_external_launch(req, elwt);
                }
                UserEvent::ExitClearComplete { win_id } => {
                    if runtime.close_window_immediate(win_id) {
                        *control_flow = ControlFlow::Exit;
                    }
                }
                UserEvent::SiteSecurityLoaded { win_id, url, info } => {
                    if let Some(inst) = runtime.windows.get_mut(&win_id) {
                        inst.site_info_security = Some((url, info));
                    }
                    runtime.push_site_info_state(win_id);
                }
                UserEvent::SiteCookiesLoaded {
                    win_id,
                    url,
                    cookies,
                } => {
                    if let Some(inst) = runtime.windows.get_mut(&win_id) {
                        inst.site_info_cookies = Some((url, cookies));
                        inst.site_info_cookies_loading = false;
                    }
                    runtime.push_site_info_state(win_id);
                }
                UserEvent::SiteProfilePermissionsLoaded { win_id, entries } => {
                    if let Some(inst) = runtime.windows.get_mut(&win_id) {
                        inst.site_info_profile_perms = entries;
                    }
                    runtime.push_site_info_state(win_id);
                }
                UserEvent::MemorySaverTick => {
                    runtime.run_memory_saver_sweep();
                }
            },
            _ => {}
        }
    });
}

#[cfg(test)]
mod wallpaper_tests {
    use super::*;

    #[test]
    fn wallpaper_format_detection_and_disk_lifecycle() {
        let png = b"\x89PNG\r\n\x1a\n00000000";
        let jpg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0, 0, 0, 0, 0, 0];
        let webp = b"RIFF1234WEBP0000";
        let gif = b"GIF89a00000000";
        let avif = b"\x00\x00\x00\x1cftypavif0000";

        assert_eq!(detect_wallpaper_image_format(png), Some(("png", "image/png")));
        assert_eq!(detect_wallpaper_image_format(&jpg), Some(("jpg", "image/jpeg")));
        assert_eq!(detect_wallpaper_image_format(webp), Some(("webp", "image/webp")));
        assert_eq!(detect_wallpaper_image_format(gif), Some(("gif", "image/gif")));
        assert_eq!(detect_wallpaper_image_format(avif), Some(("avif", "image/avif")));
        assert_eq!(detect_wallpaper_image_format(b"not-an-image-at-all"), None);
        assert_eq!(detect_wallpaper_image_format(b"short"), None);

        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("chromanion-wp-test-{unique}"));
        std::fs::create_dir_all(&dir).unwrap();

        assert!(!has_custom_wallpaper_file(&dir));
        assert!(save_custom_wallpaper_file(&dir, b"not-valid-image-bytes").is_err());
        assert!(save_custom_wallpaper_file(&dir, png).is_ok());
        assert!(has_custom_wallpaper_file(&dir));
        let (mime, bytes) = read_custom_wallpaper_file(&dir).unwrap();
        assert_eq!(mime, "image/png");
        assert_eq!(bytes, png);

        // Replacing PNG with JPEG removes old PNG file cleanly
        assert!(save_custom_wallpaper_file(&dir, &jpg).is_ok());
        assert!(!dir.join("newtab-wallpaper.png").exists());
        assert!(dir.join("newtab-wallpaper.jpg").is_file());
        let (mime2, bytes2) = read_custom_wallpaper_file(&dir).unwrap();
        assert_eq!(mime2, "image/jpeg");
        assert_eq!(bytes2, jpg);

        remove_custom_wallpaper_file(&dir);
        assert!(!has_custom_wallpaper_file(&dir));
        let _ = std::fs::remove_dir_all(&dir);

        // Every gallery wallpaper ID declared in state.rs must be embedded as valid high-res WebP
        fn webp_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
            if bytes.len() < 30 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
                return None;
            }
            match &bytes[12..16] {
                b"VP8X" => {
                    let w = 1 + (bytes[24] as u32 | ((bytes[25] as u32) << 8) | ((bytes[26] as u32) << 16));
                    let h = 1 + (bytes[27] as u32 | ((bytes[28] as u32) << 8) | ((bytes[29] as u32) << 16));
                    Some((w, h))
                }
                b"VP8 " => {
                    let w = (u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3fff) as u32;
                    let h = (u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3fff) as u32;
                    Some((w, h))
                }
                b"VP8L" => {
                    let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
                    Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
                }
                _ => None,
            }
        }
        assert_eq!(BUILTIN_WALLPAPERS.len(), state::NEWTAB_WALLPAPER_GALLERY.len());
        for id in state::NEWTAB_WALLPAPER_GALLERY {
            let found = BUILTIN_WALLPAPERS.iter().find(|(k, _)| k == id);
            assert!(found.is_some(), "missing embedded wallpaper for {id}");
            let bytes = found.unwrap().1;
            assert_eq!(detect_wallpaper_image_format(bytes), Some(("webp", "image/webp")));
            let (w, h) = webp_dimensions(bytes).expect("valid webp header dimensions");
            assert!(w >= 3840 && h >= 2160, "wallpaper {id} too low-res: {w}x{h}");
        }
    }
}
