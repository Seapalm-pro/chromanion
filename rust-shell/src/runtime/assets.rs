//! Embedded UI bundles, built-in/custom New Tab wallpapers, and shared WebView2 environment helpers.

use super::*;

pub(in crate::runtime) const OVERLAY_WEBVIEW_IDLE_EVICT_SECS: u64 = 180;
pub(in crate::runtime) const PERSISTENCE_DEBOUNCE_MS: u64 = 400;
pub(in crate::runtime) const ADBLOCK_COUNTERS_DEBOUNCE_MS: u64 = 250;

#[cfg(target_os = "windows")]
pub(in crate::runtime) fn apply_shared_webview2_env<'a>(
    builder: WebViewBuilder<'a>,
    env: Option<&ICoreWebView2Environment>,
) -> WebViewBuilder<'a> {
    let builder = builder
        .with_browser_extensions_enabled(true)
        .with_additional_browser_args(webview2_browser_args());
    if let Some(shared) = env {
        builder.with_environment(shared.clone())
    } else {
        builder
    }
}

pub(in crate::runtime) const SHELL_HTML: &str = include_str!(concat!(env!("OUT_DIR"), "/shell.html"));
pub(in crate::runtime) const APP_MENU_HTML: &str = include_str!("../ui/app-menu.html");
pub(in crate::runtime) const SITE_INFO_HTML: &str = include_str!("../ui/site-info.html");
pub(in crate::runtime) const MEDIA_HUB_HTML: &str = include_str!("../ui/media-hub.html");
pub(in crate::runtime) const TAB_PREVIEW_HTML: &str = include_str!("../ui/tab-preview.html");
pub(in crate::runtime) const FIND_BAR_HTML: &str = include_str!("../ui/find-bar.html");
pub(in crate::runtime) const SCREENSHOT_OVERLAY_HTML: &str = include_str!("../ui/screenshot-overlay.html");
pub(in crate::runtime) const LOGO_PNG: &[u8] = include_bytes!("../../assets/chromanion-128.png");

pub(in crate::runtime) const NEWTAB_WALLPAPER_MAX_BYTES: usize = 12 * 1024 * 1024;
pub(in crate::runtime) const BUILTIN_WALLPAPERS: &[(&str, &[u8])] = &[
    ("alpine", include_bytes!("../../assets/wallpapers/alpine.webp")),
    ("forest", include_bytes!("../../assets/wallpapers/forest.webp")),
    ("dunes", include_bytes!("../../assets/wallpapers/dunes.webp")),
    ("fjord", include_bytes!("../../assets/wallpapers/fjord.webp")),
    ("cosmos", include_bytes!("../../assets/wallpapers/cosmos.webp")),
    ("alabaster", include_bytes!("../../assets/wallpapers/alabaster.webp")),
];
pub(in crate::runtime) const NEWTAB_WALLPAPER_EXTS: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("webp", "image/webp"),
    ("gif", "image/gif"),
    ("avif", "image/avif"),
];

pub(in crate::runtime) fn detect_wallpaper_image_format(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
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

pub(in crate::runtime) fn remove_custom_wallpaper_file(data_dir: &std::path::Path) {
    for (ext, _) in NEWTAB_WALLPAPER_EXTS {
        let p = data_dir.join(format!("newtab-wallpaper.{ext}"));
        if p.exists() {
            let _ = std::fs::remove_file(p);
        }
    }
}

pub(in crate::runtime) fn save_custom_wallpaper_file(data_dir: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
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

pub(in crate::runtime) fn read_custom_wallpaper_file(data_dir: &std::path::Path) -> Option<(&'static str, Vec<u8>)> {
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

pub(in crate::runtime) fn has_custom_wallpaper_file(data_dir: &std::path::Path) -> bool {
    NEWTAB_WALLPAPER_EXTS
        .iter()
        .any(|(ext, _)| data_dir.join(format!("newtab-wallpaper.{ext}")).is_file())
}

pub(in crate::runtime) const CONTENT_INIT_SCRIPT: &str = include_str!("../ui/content-init.js");


#[cfg(target_os = "windows")]
pub(in crate::runtime) const WEBVIEW2_LIGHTWEIGHT_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,BackForwardCache,Translate,OptimizationHints,MediaRouter --disable-background-networking --renderer-process-limit=8";

#[cfg(target_os = "windows")]
static CDP_PORT: std::sync::OnceLock<Option<u16>> = std::sync::OnceLock::new();
#[cfg(target_os = "windows")]
static WEBVIEW2_BROWSER_ARGS: std::sync::OnceLock<String> = std::sync::OnceLock::new();

#[cfg(target_os = "windows")]
pub(in crate::runtime) fn cdp_port() -> Option<u16> {
    *CDP_PORT.get_or_init(devtools::allocate_cdp_port)
}

#[cfg(not(target_os = "windows"))]
pub(in crate::runtime) fn cdp_port() -> Option<u16> {
    None
}

#[cfg(target_os = "windows")]
pub(in crate::runtime) fn webview2_browser_args() -> &'static str {
    WEBVIEW2_BROWSER_ARGS
        .get_or_init(|| {
            devtools::build_webview2_browser_args(WEBVIEW2_LIGHTWEIGHT_ARGS, cdp_port())
        })
        .as_str()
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

    #[test]
    fn shell_ui_and_content_script_assembled_cleanly() {
        assert!(SHELL_HTML.starts_with("<!DOCTYPE html>"));
        assert!(SHELL_HTML.contains("<style>"));
        assert!(SHELL_HTML.contains("</style>"));
        assert!(SHELL_HTML.contains("<div id=\"shell\">"));
        assert!(SHELL_HTML.contains("function renderSettingsPage("));
        assert!(SHELL_HTML.contains("function renderModal("));
        assert!(SHELL_HTML.contains("send({ cmd: \"ready\" });"));
        assert!(!SHELL_HTML.contains("@include "), "unresolved @include directive in assembled shell.html");

        assert!(CONTENT_INIT_SCRIPT.contains("window.__chromanionHooked"));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn webview2_lightweight_args_keeps_smartscreen_enabled() {
        assert!(!WEBVIEW2_LIGHTWEIGHT_ARGS.contains("msSmartScreenProtection"));
    }
}
