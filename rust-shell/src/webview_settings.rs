use crate::extensions::{vk_to_shortcut_key, ShortcutChord};
use crate::importer::{CookieSameSite, ImportedCookie};
use crate::places::ClearHistoryRange;
use crate::state::{BrowserSettings, ThemePreference, TrackingPreventionLevel};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use wry::WebView;

#[derive(Debug, Clone)]
pub enum AcceleratorEvent {
    BuiltIn(&'static str),
    ExtensionCommand { ext_key: String, command: String },
}

pub type ExtShortcutMap = Arc<RwLock<HashMap<ShortcutChord, (String, String)>>>;

/// Applies per-WebView engine preferences (zoom, mute, JavaScript, swipe navigation,
/// link status bar, DevTools, native autofill/password save, pinch zoom) to a content tab WebView.
pub fn apply_tab_webview_settings(
    webview: &WebView,
    settings: &BrowserSettings,
    tab_zoom_override: Option<u16>,
    tab_muted: bool,
) {
    let effective_zoom = tab_zoom_override
        .unwrap_or(settings.default_zoom_percent)
        .clamp(50, 300);
    let factor = (effective_zoom as f64) / 100.0;
    let _ = webview.zoom(factor);

    #[cfg(target_os = "windows")]
    native::apply_tab_com_settings(webview, settings, tab_muted);

    #[cfg(not(target_os = "windows"))]
    let _ = tab_muted;
}

/// Applies per-tab zoom factor immediately on a loaded WebView.
pub fn apply_tab_zoom(webview: &WebView, percent: u16) {
    let factor = (percent.clamp(50, 300) as f64) / 100.0;
    let _ = webview.zoom(factor);
}

/// Sets native WebView2 audio mute state (`ICoreWebView2_8::SetIsMuted`) on a tab WebView.
pub fn set_webview_muted(webview: &WebView, muted: bool) {
    #[cfg(target_os = "windows")]
    native::set_webview_muted_com(webview, muted);

    #[cfg(not(target_os = "windows"))]
    let _ = (webview, muted);
}

/// Opens the native WebView2 DevTools inspector (`ICoreWebView2::OpenDevToolsWindow`).
pub fn open_webview_devtools(webview: &WebView) {
    #[cfg(target_os = "windows")]
    native::open_devtools_com(webview);

    #[cfg(not(target_os = "windows"))]
    let _ = webview;
}

/// Opens the native WebView2 Print dialog (`ICoreWebView2_16::ShowPrintUI`), falling back to JS `window.print()`.
pub fn print_webview(webview: &WebView) {
    #[cfg(target_os = "windows")]
    if native::show_print_ui_com(webview) {
        return;
    }
    let _ = webview.evaluate_script("window.print();");
}

/// Attaches a native WebView2 `AcceleratorKeyPressed` handler on a WebView so
/// standard Chrome browser shortcuts AND user-configurable extension commands (`chrome.commands`)
/// work reliably inside web pages, iframes, PDFs, and SPAs.
pub fn attach_webview2_accelerator_handler<F>(
    webview: &WebView,
    ext_shortcuts: ExtShortcutMap,
    shortcut_capture_active: Arc<AtomicBool>,
    on_event: F,
) -> Result<(), String>
where
    F: Fn(AcceleratorEvent) + 'static,
{
    #[cfg(target_os = "windows")]
    {
        native::attach_accelerator_com(webview, ext_shortcuts, shortcut_capture_active, on_event)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (webview, ext_shortcuts, shortcut_capture_active, on_event);
        Ok(())
    }
}

/// Registers Chromanion in Windows HKCU (if needed) and opens Windows Default Apps settings
/// directly to Chromanion so the user can configure `http`, `https`, `.html`, and `.pdf`.
pub fn open_default_apps_settings() -> Result<crate::os_integration::OsRegistrationStatus, String> {
    crate::os_integration::register_and_open_default_apps()
}

/// Applies profile-wide WebView2 privacy, color scheme & autofill preferences
/// (Tracking Prevention, PreferredColorScheme, profile autofill & password autosave).
pub fn apply_profile_privacy_settings(
    host_webview: &WebView,
    settings: &BrowserSettings,
    system_dark: bool,
) {
    #[cfg(target_os = "windows")]
    native::apply_profile_com_settings(host_webview, settings, system_dark);

    #[cfg(not(target_os = "windows"))]
    let _ = (host_webview, settings, system_dark);
}

/// Clears selected WebView2 browsing data kinds asynchronously on the active profile.
#[allow(clippy::too_many_arguments)]
pub fn clear_webview2_browsing_data<F>(
    host_webview: &WebView,
    cookies: bool,
    cache: bool,
    site_storage: bool,
    autofill: bool,
    range: ClearHistoryRange,
    on_done: F,
) -> Result<bool, String>
where
    F: FnOnce(Result<(), String>) + 'static,
{
    #[cfg(target_os = "windows")]
    {
        native::clear_browsing_data_com(
            host_webview,
            cookies,
            cache,
            site_storage,
            autofill,
            range,
            on_done,
        )
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (host_webview, cookies, cache, site_storage, autofill, range);
        on_done(Ok(()));
        Ok(false)
    }
}

/// Injects imported browser cookies directly into the shared WebView2 profile via
/// `ICoreWebView2CookieManager`. Returns `(imported_count, failed_count)`.
pub fn inject_cookies_into_webview2(
    host_webview: &WebView,
    cookies: &[ImportedCookie],
) -> Result<(usize, usize), String> {
    if cookies.is_empty() {
        return Ok((0, 0));
    }
    #[cfg(target_os = "windows")]
    {
        native::inject_cookies_com(host_webview, cookies)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (host_webview, cookies);
        Ok((0, 0))
    }
}

/// Returns the installed WebView2 Runtime version string (e.g. `"131.0.2903.112"`).
pub fn webview2_runtime_version() -> String {
    #[cfg(target_os = "windows")]
    {
        native::runtime_version_com()
    }
    #[cfg(not(target_os = "windows"))]
    {
        "N/A".to_string()
    }
}

#[cfg(target_os = "windows")]
mod native {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    use webview2_com::{
        take_pwstr, AcceleratorKeyPressedEventHandler, ClearBrowsingDataCompletedHandler,
        Microsoft::Web::WebView2::Win32::{
            GetAvailableCoreWebView2BrowserVersionString, ICoreWebView2Profile2,
            ICoreWebView2Profile3, ICoreWebView2Profile5, ICoreWebView2Profile6,
            ICoreWebView2Settings4, ICoreWebView2Settings5, ICoreWebView2Settings6,
            ICoreWebView2_13, ICoreWebView2_16, ICoreWebView2_2, ICoreWebView2_8,
            COREWEBVIEW2_BROWSING_DATA_KINDS, COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE,
            COREWEBVIEW2_BROWSING_DATA_KINDS_CACHE_STORAGE,
            COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES, COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE,
            COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL,
            COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE,
            COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX, COREWEBVIEW2_COOKIE_SAME_SITE_KIND_NONE,
            COREWEBVIEW2_COOKIE_SAME_SITE_KIND_STRICT, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
            COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN, COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
            COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK, COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
            COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER, COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
            COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
            COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
            COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
        },
    };
    use windows::core::{Interface, HSTRING, PCWSTR, PWSTR};
    use wry::WebViewExtWindows;

    pub fn apply_tab_com_settings(
        webview: &WebView,
        settings: &BrowserSettings,
        tab_muted: bool,
    ) {
        let wv = webview.webview();
        unsafe {
            if let Ok(s) = wv.Settings() {
                let _ = s.SetIsStatusBarEnabled(settings.show_link_status_bar);
                let _ = s.SetAreDevToolsEnabled(settings.enable_devtools);
                let _ = s.SetIsScriptEnabled(settings.enable_javascript);

                if let Ok(s4) = s.cast::<ICoreWebView2Settings4>() {
                    let _ = s4.SetIsGeneralAutofillEnabled(settings.enable_native_autofill);
                    let _ = s4.SetIsPasswordAutosaveEnabled(settings.enable_native_password_save);
                }
                if let Ok(s5) = s.cast::<ICoreWebView2Settings5>() {
                    let _ = s5.SetIsPinchZoomEnabled(settings.enable_pinch_zoom);
                }
                if let Ok(s6) = s.cast::<ICoreWebView2Settings6>() {
                    let _ = s6.SetIsSwipeNavigationEnabled(settings.enable_swipe_navigation);
                }
            }
            if let Ok(wv8) = wv.cast::<ICoreWebView2_8>() {
                let _ = wv8.SetIsMuted(tab_muted);
            }
        }
    }

    pub fn set_webview_muted_com(webview: &WebView, muted: bool) {
        let wv = webview.webview();
        unsafe {
            if let Ok(wv8) = wv.cast::<ICoreWebView2_8>() {
                let _ = wv8.SetIsMuted(muted);
            }
        }
    }

    pub fn open_devtools_com(webview: &WebView) {
        let wv = webview.webview();
        unsafe {
            let _ = wv.OpenDevToolsWindow();
        }
    }

    pub fn show_print_ui_com(webview: &WebView) -> bool {
        let wv = webview.webview();
        unsafe {
            if let Ok(wv16) = wv.cast::<ICoreWebView2_16>() {
                return wv16
                    .ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER)
                    .is_ok();
            }
        }
        false
    }

    pub fn attach_accelerator_com<F>(
        webview: &WebView,
        ext_shortcuts: ExtShortcutMap,
        shortcut_capture_active: Arc<AtomicBool>,
        on_event: F,
    ) -> Result<(), String>
    where
        F: Fn(AcceleratorEvent) + 'static,
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            GetKeyState, VK_ADD, VK_BROWSER_BACK, VK_BROWSER_FORWARD, VK_BROWSER_HOME,
            VK_BROWSER_REFRESH, VK_CONTROL, VK_DELETE, VK_ESCAPE, VK_F11, VK_F12, VK_F4, VK_F5,
            VK_F6, VK_HOME, VK_LEFT, VK_MENU, VK_NEXT, VK_NUMPAD0, VK_NUMPAD1, VK_NUMPAD2,
            VK_NUMPAD3, VK_NUMPAD4, VK_NUMPAD5, VK_NUMPAD6, VK_NUMPAD7, VK_NUMPAD8, VK_NUMPAD9,
            VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PLUS, VK_PRIOR, VK_RIGHT, VK_SHIFT, VK_SUBTRACT,
            VK_TAB,
        };

        let controller = webview.controller();
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_ctrl, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
            if unsafe { args.KeyEventKind(&mut kind) }.is_err() {
                return Ok(());
            }
            if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
            {
                return Ok(());
            }

            // While the user is recording a custom extension shortcut in chromanion://extensions,
            // let the key event pass directly to the UI keydown listener.
            if shortcut_capture_active.load(Ordering::Relaxed) {
                return Ok(());
            }

            let mut vk: u32 = 0;
            if unsafe { args.VirtualKey(&mut vk) }.is_err() {
                return Ok(());
            }

            let (ctrl, shift, alt) = unsafe {
                (
                    GetKeyState(VK_CONTROL as i32) < 0,
                    GetKeyState(VK_SHIFT as i32) < 0,
                    GetKeyState(VK_MENU as i32) < 0,
                )
            };

            let vk_u16 = vk as u16;

            // Check dynamic extension command shortcuts first (allows overriding e.g. Ctrl+Shift+L / Y
            // or binding any custom chord like Alt+Shift+K per extension).
            if let Some(key_name) = vk_to_shortcut_key(vk_u16) {
                let is_altgr_plain = ctrl && alt && !shift;
                if !is_altgr_plain {
                    let chord = ShortcutChord {
                        ctrl,
                        shift,
                        alt,
                        key: key_name,
                    };
                    let matched = ext_shortcuts
                        .read()
                        .ok()
                        .and_then(|map| map.get(&chord).cloned());
                    if let Some((ext_key, command)) = matched {
                        let _ = unsafe { args.SetHandled(true) };
                        on_event(AcceleratorEvent::ExtensionCommand { ext_key, command });
                        return Ok(());
                    }
                }
            }

            // Never hijack AltGr combinations (Ctrl+Alt on European/AZERTY keyboards)
            if ctrl && alt {
                return Ok(());
            }

            // Escape: notify shell to close popups/menus without blocking page Escape handlers
            if vk_u16 == VK_ESCAPE && !ctrl && !shift && !alt {
                on_event(AcceleratorEvent::BuiltIn("escape"));
                return Ok(());
            }

            let action: Option<&'static str> = if !ctrl && !alt && !shift {
                match vk_u16 {
                    x if x == VK_BROWSER_BACK => Some("back"),
                    x if x == VK_BROWSER_FORWARD => Some("forward"),
                    x if x == VK_BROWSER_REFRESH || x == VK_F5 => Some("reload"),
                    x if x == VK_BROWSER_HOME => Some("go_home"),
                    x if x == VK_F6 => Some("focus_omnibox"),
                    x if x == VK_F11 => Some("toggle_fullscreen"),
                    x if x == VK_F12 => Some("open_devtools"),
                    _ => None,
                }
            } else if shift && !ctrl && !alt {
                match vk_u16 {
                    x if x == VK_F5 => Some("hard_reload"),
                    _ => None,
                }
            } else if alt && !ctrl && !shift {
                match vk_u16 {
                    x if x == VK_LEFT => Some("back"),
                    x if x == VK_RIGHT => Some("forward"),
                    x if x == VK_HOME => Some("go_home"),
                    0x44 => Some("focus_omnibox"), // Alt+D
                    _ => None,
                }
            } else if ctrl && shift && !alt {
                match vk_u16 {
                    0x4E => Some("new_private_window"),            // Ctrl+Shift+N
                    0x57 => Some("close_window"),                  // Ctrl+Shift+W
                    0x54 => Some("reopen_closed_tab"),             // Ctrl+Shift+T
                    0x41 => Some("tab_search"),                    // Ctrl+Shift+A
                    0x52 => Some("hard_reload"),                   // Ctrl+Shift+R
                    0x49 | 0x4A | 0x43 => Some("open_devtools"),   // Ctrl+Shift+I / J / C
                    0x4F => Some("open_bookmarks"),                // Ctrl+Shift+O
                    0x42 => Some("toggle_bookmarks_bar"),          // Ctrl+Shift+B
                    0x59 => Some("ext_open_popup"),                // Ctrl+Shift+Y
                    0x4C => Some("ext_autofill_login"),            // Ctrl+Shift+L
                    x if x == VK_DELETE => Some("open_clear_browsing_data"),
                    x if x == VK_TAB => Some("prev_tab"),
                    x if x == VK_PRIOR => Some("move_tab_prev"),   // Ctrl+Shift+PageUp
                    x if x == VK_NEXT => Some("move_tab_next"),    // Ctrl+Shift+PageDown
                    x if x == VK_OEM_PLUS || x == VK_ADD => Some("zoom_in"), // AZERTY Ctrl++
                    _ => None,
                }
            } else if ctrl && !shift && !alt {
                match vk_u16 {
                    0x4E => Some("new_window"),          // Ctrl+N
                    0x54 => Some("new_tab"),             // Ctrl+T
                    0x57 => Some("close_tab"),           // Ctrl+W
                    x if x == VK_F4 => Some("close_tab"), // Ctrl+F4
                    0x4C => Some("focus_omnibox"),       // Ctrl+L
                    0x52 => Some("reload"),              // Ctrl+R
                    x if x == VK_F5 => Some("hard_reload"),
                    0x42 => Some("toggle_sidebar"),      // Ctrl+B
                    0x44 => Some("bookmark_current"),    // Ctrl+D
                    0x48 => Some("open_history"),        // Ctrl+H
                    0x4A => Some("open_downloads"),      // Ctrl+J
                    0x4D => Some("toggle_mute_tab"),     // Ctrl+M
                    0x50 => Some("print_page"),          // Ctrl+P
                    0x55 => Some("view_source"),         // Ctrl+U
                    x if x == VK_TAB || x == VK_NEXT => Some("next_tab"),
                    x if x == VK_PRIOR => Some("prev_tab"),
                    x if x == 0x31 || x == VK_NUMPAD1 => Some("tab_1"),
                    x if x == 0x32 || x == VK_NUMPAD2 => Some("tab_2"),
                    x if x == 0x33 || x == VK_NUMPAD3 => Some("tab_3"),
                    x if x == 0x34 || x == VK_NUMPAD4 => Some("tab_4"),
                    x if x == 0x35 || x == VK_NUMPAD5 => Some("tab_5"),
                    x if x == 0x36 || x == VK_NUMPAD6 => Some("tab_6"),
                    x if x == 0x37 || x == VK_NUMPAD7 => Some("tab_7"),
                    x if x == 0x38 || x == VK_NUMPAD8 => Some("tab_8"),
                    x if x == 0x39 || x == VK_NUMPAD9 => Some("tab_last"),
                    x if x == 0x30 || x == VK_NUMPAD0 => Some("zoom_reset"),
                    x if x == VK_OEM_PLUS || x == VK_ADD => Some("zoom_in"),
                    x if x == VK_OEM_MINUS || x == VK_SUBTRACT => Some("zoom_out"),
                    x if x == VK_OEM_COMMA => Some("open_settings"),
                    _ => None,
                }
            } else {
                None
            };

            if let Some(act) = action {
                let _ = unsafe { args.SetHandled(true) };
                on_event(AcceleratorEvent::BuiltIn(act));
            }
            Ok(())
        }));

        let mut token = 0i64;
        unsafe { controller.add_AcceleratorKeyPressed(&handler, &mut token) }
            .map_err(|e| format!("add_AcceleratorKeyPressed failed: {e}"))
    }

    pub fn apply_profile_com_settings(
        host_webview: &WebView,
        settings: &BrowserSettings,
        system_dark: bool,
    ) {
        let wv = host_webview.webview();
        unsafe {
            let Ok(wv13) = wv.cast::<ICoreWebView2_13>() else {
                return;
            };
            let Ok(profile) = wv13.Profile() else {
                return;
            };

            let scheme = match settings.web_color_scheme {
                ThemePreference::Light => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
                ThemePreference::Dark => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
                ThemePreference::System => match settings.theme {
                    ThemePreference::Light => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
                    ThemePreference::Dark => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
                    ThemePreference::System => {
                        if system_dark {
                            COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK
                        } else {
                            COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO
                        }
                    }
                },
            };
            let _ = profile.SetPreferredColorScheme(scheme);

            if let Ok(p3) = profile.cast::<ICoreWebView2Profile3>() {
                let level = match settings.tracking_prevention {
                    TrackingPreventionLevel::None => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
                    TrackingPreventionLevel::Basic => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
                    TrackingPreventionLevel::Balanced => {
                        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED
                    }
                    TrackingPreventionLevel::Strict => {
                        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT
                    }
                };
                let _ = p3.SetPreferredTrackingPreventionLevel(level);
            }

            if let Ok(p6) = profile.cast::<ICoreWebView2Profile6>() {
                let _ = p6.SetIsGeneralAutofillEnabled(settings.enable_native_autofill);
                let _ = p6.SetIsPasswordAutosaveEnabled(settings.enable_native_password_save);
            }
        }
    }

    pub fn clear_browsing_data_com<F>(
        host_webview: &WebView,
        cookies: bool,
        cache: bool,
        site_storage: bool,
        autofill: bool,
        range: ClearHistoryRange,
        on_done: F,
    ) -> Result<bool, String>
    where
        F: FnOnce(Result<(), String>) + 'static,
    {
        let mut kinds = COREWEBVIEW2_BROWSING_DATA_KINDS(0);
        if cookies {
            kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES;
        }
        if cache {
            kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE;
            kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_CACHE_STORAGE;
        }
        if site_storage {
            kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE;
        }
        if autofill {
            kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL;
            kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE;
        }

        if kinds.0 == 0 {
            return Ok(false);
        }

        let wv = host_webview.webview();
        unsafe {
            let profile2: ICoreWebView2Profile2 = wv
                .cast::<ICoreWebView2_13>()
                .map_err(|e| format!("ICoreWebView2_13 non disponible : {e}"))?
                .Profile()
                .map_err(|e| format!("Profil WebView2 inaccessible : {e}"))?
                .cast()
                .map_err(|e| format!("ICoreWebView2Profile2 non disponible : {e}"))?;

            let mut cb_opt = Some(on_done);
            let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |hr| {
                if let Some(cb) = cb_opt.take() {
                    match hr {
                        Ok(()) => cb(Ok(())),
                        Err(e) => cb(Err(format!("Échec nettoyage WebView2 : {e}"))),
                    }
                }
                Ok(())
            }));

            match range {
                ClearHistoryRange::All => {
                    profile2
                        .ClearBrowsingData(kinds, &handler)
                        .map_err(|e| format!("ClearBrowsingData a échoué : {e}"))?;
                }
                ClearHistoryRange::LastHour
                | ClearHistoryRange::Last24Hours
                | ClearHistoryRange::Last7Days => {
                    let now_secs = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_secs_f64())
                        .unwrap_or(0.0);
                    let window_secs = match range {
                        ClearHistoryRange::LastHour => 3_600.0,
                        ClearHistoryRange::Last24Hours => 86_400.0,
                        ClearHistoryRange::Last7Days => 7.0 * 86_400.0,
                        ClearHistoryRange::All => 0.0,
                    };
                    let start_secs = (now_secs - window_secs).max(0.0);
                    profile2
                        .ClearBrowsingDataInTimeRange(kinds, start_secs, now_secs + 60.0, &handler)
                        .map_err(|e| format!("ClearBrowsingDataInTimeRange a échoué : {e}"))?;
                }
            }
        }

        Ok(true)
    }

    pub fn inject_cookies_com(
        host_webview: &WebView,
        cookies: &[ImportedCookie],
    ) -> Result<(usize, usize), String> {
        let wv = host_webview.webview();
        let manager = unsafe {
            if let Ok(wv2) = wv.cast::<ICoreWebView2_2>() {
                wv2.CookieManager()
                    .map_err(|e| format!("CookieManager WebView2 inaccessible : {e}"))?
            } else {
                wv.cast::<ICoreWebView2_13>()
                    .map_err(|e| format!("ICoreWebView2_13 non disponible : {e}"))?
                    .Profile()
                    .map_err(|e| format!("Profil WebView2 inaccessible : {e}"))?
                    .cast::<ICoreWebView2Profile5>()
                    .map_err(|e| format!("ICoreWebView2Profile5 non disponible : {e}"))?
                    .CookieManager()
                    .map_err(|e| format!("CookieManager du profil inaccessible : {e}"))?
            }
        };

        let mut imported = 0usize;
        let mut failed = 0usize;

        for c in cookies {
            if c.name.contains('\0')
                || c.value.contains('\0')
                || c.host.contains('\0')
                || c.path.contains('\0')
            {
                failed += 1;
                continue;
            }
            let h_name = HSTRING::from(&c.name);
            let h_value = HSTRING::from(&c.value);
            let h_domain = HSTRING::from(&c.host);
            let h_path = HSTRING::from(&c.path);

            let res = unsafe {
                let cookie = manager.CreateCookie(
                    PCWSTR(h_name.as_ptr()),
                    PCWSTR(h_value.as_ptr()),
                    PCWSTR(h_domain.as_ptr()),
                    PCWSTR(h_path.as_ptr()),
                );
                match cookie {
                    Ok(ck) => {
                        if let Some(exp) = c.expires_unix_secs {
                            let _ = ck.SetExpires(exp);
                        }
                        let _ = ck.SetIsSecure(c.is_secure);
                        let _ = ck.SetIsHttpOnly(c.is_http_only);
                        let same_site = match c.same_site {
                            CookieSameSite::Strict => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_STRICT,
                            CookieSameSite::Lax => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX,
                            CookieSameSite::None => {
                                if c.is_secure {
                                    COREWEBVIEW2_COOKIE_SAME_SITE_KIND_NONE
                                } else {
                                    COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX
                                }
                            }
                        };
                        let _ = ck.SetSameSite(same_site);
                        manager.AddOrUpdateCookie(&ck)
                    }
                    Err(e) => Err(e),
                }
            };

            if res.is_ok() {
                imported += 1;
            } else {
                failed += 1;
            }
        }

        Ok((imported, failed))
    }

    pub fn runtime_version_com() -> String {
        unsafe {
            let mut ptr = PWSTR::null();
            if GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut ptr).is_ok() {
                let s = take_pwstr(ptr);
                if !s.trim().is_empty() {
                    return s;
                }
            }
        }
        "WebView2 système".to_string()
    }
}
