use crate::places::ClearHistoryRange;
use crate::state::{BrowserSettings, ThemePreference, TrackingPreventionLevel};
use wry::WebView;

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

/// Opens Windows Default Apps settings so the user can configure Chromanion as default browser.
pub fn open_default_apps_settings() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer.exe")
            .arg("ms-settings:defaultapps")
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Impossible d'ouvrir les paramètres Windows : {e}"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Non supporté sur cette plateforme.".to_string())
    }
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
        take_pwstr, ClearBrowsingDataCompletedHandler,
        Microsoft::Web::WebView2::Win32::{
            GetAvailableCoreWebView2BrowserVersionString, ICoreWebView2Profile2,
            ICoreWebView2Profile3, ICoreWebView2Profile6, ICoreWebView2Settings4,
            ICoreWebView2Settings5, ICoreWebView2Settings6, ICoreWebView2_13, ICoreWebView2_16,
            ICoreWebView2_8, COREWEBVIEW2_BROWSING_DATA_KINDS,
            COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE,
            COREWEBVIEW2_BROWSING_DATA_KINDS_CACHE_STORAGE,
            COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES,
            COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE,
            COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL,
            COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE,
            COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO, COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
            COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT, COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER,
            COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
            COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
            COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
            COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
        },
    };
    use windows::core::{Interface, PCWSTR, PWSTR};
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
