use std::path::Path;
use wry::WebView;

#[cfg(target_os = "windows")]
use std::sync::Arc;
#[cfg(target_os = "windows")]
use webview2_com::{
    take_pwstr,
    Microsoft::Web::WebView2::Win32::{ICoreWebView2Profile7, ICoreWebView2_13},
    BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler,
    ProfileAddBrowserExtensionCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler,
};
#[cfg(target_os = "windows")]
use windows::core::{Interface, HSTRING, PWSTR};
#[cfg(target_os = "windows")]
use wry::WebViewExtWindows;

/// Loads an unpacked extension folder into the active WebView2 profile and invokes `on_loaded`
/// with `(wv2_extension_id, wv2_extension_name)` once WebView2 finishes registering it.
#[cfg(target_os = "windows")]
pub fn add_extension_to_webview2<F>(
    host_webview: &WebView,
    extension_dir: &Path,
    on_loaded: F,
) -> Result<(), String>
where
    F: FnOnce(Result<(String, String), String>) + 'static,
{
    let wv = host_webview.webview();
    unsafe {
        let profile = wv
            .cast::<ICoreWebView2_13>()
            .map_err(|e| format!("ICoreWebView2_13 cast failed: {e}"))?
            .Profile()
            .map_err(|e| format!("Profile() failed: {e}"))?
            .cast::<ICoreWebView2Profile7>()
            .map_err(|e| format!("ICoreWebView2Profile7 cast failed: {e}"))?;

        let path_hs = HSTRING::from(extension_dir);
        let mut cb_opt = Some(on_loaded);
        let handler = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(
            move |hr, ext_opt| {
                if let Some(cb) = cb_opt.take() {
                    if let Err(err) = hr {
                        cb(Err(format!("AddBrowserExtension failed: {err}")));
                    } else if let Some(ext) = ext_opt {
                        let mut id_ptr = PWSTR::null();
                        let mut name_ptr = PWSTR::null();
                        let _ = ext.Id(&mut id_ptr);
                        let _ = ext.Name(&mut name_ptr);
                        let id = take_pwstr(id_ptr);
                        let name = take_pwstr(name_ptr);
                        cb(Ok((id, name)));
                    } else {
                        cb(Err("Le moteur n'a renvoyé aucune référence d'extension".into()));
                    }
                }
                Ok(())
            },
        ));

        profile
            .AddBrowserExtension(&path_hs, &handler)
            .map_err(|e| format!("AddBrowserExtension call failed: {e}"))?;
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn add_extension_to_webview2<F>(
    _host_webview: &WebView,
    _extension_dir: &Path,
    on_loaded: F,
) -> Result<(), String>
where
    F: FnOnce(Result<(String, String), String>) + 'static,
{
    on_loaded(Err("Les extensions ne sont prises en charge que sous Windows".into()));
    Ok(())
}

/// Removes an installed extension from the WebView2 profile by its WebView2 extension ID.
#[cfg(target_os = "windows")]
pub fn remove_extension_from_webview2(host_webview: &WebView, target_wv2_id: &str) -> Result<(), String> {
    let wv = host_webview.webview();
    let target = Arc::new(target_wv2_id.to_string());
    unsafe {
        let profile = wv
            .cast::<ICoreWebView2_13>()
            .map_err(|e| format!("ICoreWebView2_13 cast failed: {e}"))?
            .Profile()
            .map_err(|e| format!("Profile() failed: {e}"))?
            .cast::<ICoreWebView2Profile7>()
            .map_err(|e| format!("ICoreWebView2Profile7 cast failed: {e}"))?;

        let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(
            move |hr, list_opt| {
                if hr.is_err() {
                    return Ok(());
                }
                let Some(list) = list_opt else { return Ok(()); };
                let mut count = 0u32;
                if list.Count(&mut count).is_err() {
                    return Ok(());
                }
                for i in 0..count {
                    if let Ok(ext) = list.GetValueAtIndex(i) {
                        let mut id_ptr = PWSTR::null();
                        let _ = ext.Id(&mut id_ptr);
                        let id = take_pwstr(id_ptr);
                        if id.eq_ignore_ascii_case(&target) {
                            let rm_handler = BrowserExtensionRemoveCompletedHandler::create(Box::new(|_| Ok(())));
                            let _ = ext.Remove(&rm_handler);
                            break;
                        }
                    }
                }
                Ok(())
            },
        ));

        profile
            .GetBrowserExtensions(&handler)
            .map_err(|e| format!("GetBrowserExtensions failed: {e}"))?;
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn remove_extension_from_webview2(_host_webview: &WebView, _target_wv2_id: &str) -> Result<(), String> {
    Ok(())
}

/// Enables or disables an installed extension in the WebView2 profile.
#[cfg(target_os = "windows")]
pub fn set_extension_enabled_in_webview2(
    host_webview: &WebView,
    target_wv2_id: &str,
    enabled: bool,
) -> Result<(), String> {
    let wv = host_webview.webview();
    let target = Arc::new(target_wv2_id.to_string());
    unsafe {
        let profile = wv
            .cast::<ICoreWebView2_13>()
            .map_err(|e| format!("ICoreWebView2_13 cast failed: {e}"))?
            .Profile()
            .map_err(|e| format!("Profile() failed: {e}"))?
            .cast::<ICoreWebView2Profile7>()
            .map_err(|e| format!("ICoreWebView2Profile7 cast failed: {e}"))?;

        let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(
            move |hr, list_opt| {
                if hr.is_err() {
                    return Ok(());
                }
                let Some(list) = list_opt else { return Ok(()); };
                let mut count = 0u32;
                if list.Count(&mut count).is_err() {
                    return Ok(());
                }
                for i in 0..count {
                    if let Ok(ext) = list.GetValueAtIndex(i) {
                        let mut id_ptr = PWSTR::null();
                        let _ = ext.Id(&mut id_ptr);
                        let id = take_pwstr(id_ptr);
                        if id.eq_ignore_ascii_case(&target) {
                            let en_handler = BrowserExtensionEnableCompletedHandler::create(Box::new(|_| Ok(())));
                            let _ = ext.Enable(enabled, &en_handler);
                            break;
                        }
                    }
                }
                Ok(())
            },
        ));

        profile
            .GetBrowserExtensions(&handler)
            .map_err(|e| format!("GetBrowserExtensions failed: {e}"))?;
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn set_extension_enabled_in_webview2(
    _host_webview: &WebView,
    _target_wv2_id: &str,
    _enabled: bool,
) -> Result<(), String> {
    Ok(())
}
