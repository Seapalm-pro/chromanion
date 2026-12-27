use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use wry::WebView;

const MAX_ORIGIN_ENTRIES: usize = 1000;
const MAX_MEMORY_CACHE_ENTRIES: usize = 256;
const MAX_FAVICON_BYTES: usize = 512 * 1024;
const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// Extracts normalized `scheme://host[:port]` for `http://` and `https://` URLs,
/// stripping default ports (`:80` for http, `:443` for https).
pub fn extract_origin(raw_url: &str) -> Option<String> {
    let trimmed = raw_url.trim();
    let (scheme, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        ("https", r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        ("http", r)
    } else if trimmed.len() >= 8 && trimmed[..8].eq_ignore_ascii_case("https://") {
        ("https", &trimmed[8..])
    } else if trimmed.len() >= 7 && trimmed[..7].eq_ignore_ascii_case("http://") {
        ("http", &trimmed[7..])
    } else {
        return None;
    };

    let authority_end = rest
        .find(|c| matches!(c, '/' | '?' | '#'))
        .unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return None;
    }
    // Strip optional userinfo (`user:pass@host`)
    let host_port = authority.rsplit('@').next().unwrap_or(authority).trim();
    if host_port.is_empty() {
        return None;
    }

    let lower = host_port.to_ascii_lowercase();
    let normalized = if scheme == "https" {
        lower.strip_suffix(":443").unwrap_or(&lower)
    } else {
        lower.strip_suffix(":80").unwrap_or(&lower)
    };
    if normalized.is_empty() {
        return None;
    }
    Some(format!("{scheme}://{normalized}"))
}

/// Computes a deterministic 16-char lowercase hex key (FNV-1a 64-bit) safe for filenames and URLs.
pub fn favicon_key_for_seed(seed: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in seed.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

pub fn is_valid_favicon_key(key: &str) -> bool {
    key.len() == 16 && key.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_valid_png(bytes: &[u8]) -> bool {
    bytes.len() >= PNG_SIGNATURE.len()
        && bytes.len() <= MAX_FAVICON_BYTES
        && &bytes[..PNG_SIGNATURE.len()] == PNG_SIGNATURE
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct FaviconIndexFile {
    origins: HashMap<String, String>,
}

/// Local PNG favicon cache backed by `<data_dir>/favicons/`.
///
/// - Normal windows persist icons to disk so deferred tabs, bookmarks, history, and
///   autocomplete display favicons immediately with ZERO extra HTTP requests.
/// - Private windows store captured icons strictly in memory (`private_*`) and purge
///   them when the last private window closes.
pub struct FaviconStore {
    dir: PathBuf,
    index_path: PathBuf,
    origin_to_key: HashMap<String, String>,
    cache: HashMap<String, Vec<u8>>,
    private_origin_to_key: HashMap<String, String>,
    private_cache: HashMap<String, Vec<u8>>,
}

impl FaviconStore {
    pub fn load(data_dir: &Path) -> Self {
        let dir = data_dir.join("favicons");
        let index_path = dir.join("index.json");
        let mut origin_to_key = fs::read_to_string(&index_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<FaviconIndexFile>(&raw).ok())
            .map(|f| f.origins)
            .unwrap_or_default();

        // Keep only valid keys whose PNG file still exists on disk.
        origin_to_key.retain(|_, key| {
            is_valid_favicon_key(key) && dir.join(format!("{key}.png")).is_file()
        });

        Self {
            dir,
            index_path,
            origin_to_key,
            cache: HashMap::new(),
            private_origin_to_key: HashMap::new(),
            private_cache: HashMap::new(),
        }
    }

    pub fn store(
        &mut self,
        page_url: &str,
        favicon_uri: &str,
        png_bytes: Vec<u8>,
        is_private: bool,
    ) -> Option<String> {
        if !is_valid_png(&png_bytes) {
            return None;
        }
        let origin = extract_origin(page_url);
        let trimmed_uri = favicon_uri.trim();
        let seed = if !trimmed_uri.is_empty() {
            trimmed_uri
        } else {
            origin.as_deref()?
        };
        let key = favicon_key_for_seed(seed);

        if is_private {
            if self.private_cache.len() >= MAX_MEMORY_CACHE_ENTRIES
                && !self.private_cache.contains_key(&key)
            {
                self.private_cache.clear();
            }
            self.private_cache.insert(key.clone(), png_bytes);
            if let Some(org) = origin {
                self.private_origin_to_key.insert(org, key.clone());
            }
            return Some(key);
        }

        if let Err(err) = fs::create_dir_all(&self.dir) {
            eprintln!("[chromanion] failed to create favicons dir: {err}");
        } else {
            let file_path = self.dir.join(format!("{key}.png"));
            let need_write = match self.cache.get(&key) {
                Some(prev) => prev.as_slice() != png_bytes.as_slice() || !file_path.exists(),
                None => {
                    fs::read(&file_path)
                        .map(|existing| existing != png_bytes)
                        .unwrap_or(true)
                }
            };
            if need_write {
                let tmp = self.dir.join(format!("{key}.png.tmp"));
                if fs::write(&tmp, &png_bytes).is_ok() {
                    let _ = fs::rename(&tmp, &file_path);
                }
            }
        }

        if self.cache.len() >= MAX_MEMORY_CACHE_ENTRIES && !self.cache.contains_key(&key) {
            self.cache.clear();
        }
        self.cache.insert(key.clone(), png_bytes);

        if let Some(org) = origin {
            let changed = self.origin_to_key.get(&org).map(|k| k.as_str()) != Some(&key);
            if changed {
                if self.origin_to_key.len() >= MAX_ORIGIN_ENTRIES
                    && !self.origin_to_key.contains_key(&org)
                {
                    if let Some(evict) = self.origin_to_key.keys().next().cloned() {
                        self.origin_to_key.remove(&evict);
                    }
                }
                self.origin_to_key.insert(org, key.clone());
                self.save_index();
            }
        }

        Some(key)
    }

    pub fn has_key(&self, key: &str, include_private: bool) -> bool {
        if !is_valid_favicon_key(key) {
            return false;
        }
        if include_private && self.private_cache.contains_key(key) {
            return true;
        }
        self.cache.contains_key(key) || self.dir.join(format!("{key}.png")).is_file()
    }

    pub fn read_png(&self, key: &str, include_private: bool) -> Option<Vec<u8>> {
        if !is_valid_favicon_key(key) {
            return None;
        }
        if include_private {
            if let Some(bytes) = self.private_cache.get(key) {
                return Some(bytes.clone());
            }
        }
        if let Some(bytes) = self.cache.get(key) {
            return Some(bytes.clone());
        }
        let path = self.dir.join(format!("{key}.png"));
        let bytes = fs::read(path).ok()?;
        if is_valid_png(&bytes) {
            Some(bytes)
        } else {
            None
        }
    }

    pub fn lookup_key_for_url(&self, url: &str, include_private: bool) -> Option<String> {
        let origin = extract_origin(url)?;
        if include_private {
            if let Some(key) = self.private_origin_to_key.get(&origin) {
                if self.has_key(key, true) {
                    return Some(key.clone());
                }
            }
        }
        let key = self.origin_to_key.get(&origin)?;
        if self.has_key(key, include_private) {
            Some(key.clone())
        } else {
            None
        }
    }

    pub fn build_site_map<'a>(
        &self,
        urls: impl IntoIterator<Item = &'a str>,
        include_private: bool,
    ) -> HashMap<String, String> {
        let mut out = HashMap::new();
        for url in urls {
            if let Some(origin) = extract_origin(url) {
                if out.contains_key(&origin) {
                    continue;
                }
                if let Some(key) = self.lookup_key_for_url(url, include_private) {
                    out.insert(origin, key);
                }
            }
        }
        out
    }

    pub fn clear_private(&mut self) {
        self.private_cache.clear();
        self.private_origin_to_key.clear();
    }

    pub fn cached_origin_count(&self) -> usize {
        self.origin_to_key.len()
    }

    /// Clears all persisted and in-memory normal & private favicons from disk and RAM.
    pub fn clear_all(&mut self) -> usize {
        let count = self.origin_to_key.len().max(self.cache.len());
        self.origin_to_key.clear();
        self.cache.clear();
        self.private_origin_to_key.clear();
        self.private_cache.clear();
        if self.dir.exists() {
            let _ = fs::remove_dir_all(&self.dir);
        }
        count
    }

    fn save_index(&self) {
        let _ = fs::create_dir_all(&self.dir);
        let payload = FaviconIndexFile {
            origins: self.origin_to_key.clone(),
        };
        if let Ok(json) = serde_json::to_string_pretty(&payload) {
            let tmp = self.index_path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &self.index_path);
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod native {
    use super::*;
    use std::sync::Arc;
    use webview2_com::{
        take_pwstr, FaviconChangedEventHandler, GetFaviconCompletedHandler,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_15, COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
        },
    };
    use windows::core::{Interface, PWSTR};
    use windows::Win32::System::Com::IStream;
    use wry::WebViewExtWindows;

    unsafe fn read_istream_all(stream: &IStream) -> Vec<u8> {
        let mut out = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            let mut read_bytes: u32 = 0;
            let hr = unsafe {
                stream.Read(
                    buf.as_mut_ptr() as *mut core::ffi::c_void,
                    buf.len() as u32,
                    Some(&mut read_bytes),
                )
            };
            if hr.is_err() || read_bytes == 0 {
                break;
            }
            let n = (read_bytes as usize).min(buf.len());
            if out.len().saturating_add(n) > MAX_FAVICON_BYTES {
                out.clear();
                break;
            }
            out.extend_from_slice(&buf[..n]);
        }
        out
    }

    unsafe fn fetch_from_wv15<F>(wv15: &ICoreWebView2_15, on_favicon: Arc<F>)
    where
        F: Fn(String, Vec<u8>) + Send + Sync + 'static,
    {
        let favicon_uri = {
            let mut ptr = PWSTR::null();
            if unsafe { wv15.FaviconUri(&mut ptr) }.is_ok() {
                take_pwstr(ptr)
            } else {
                String::new()
            }
        };

        if favicon_uri.trim().is_empty() {
            on_favicon(String::new(), Vec::new());
            return;
        }

        let uri_for_cb = favicon_uri.clone();
        let cb = Arc::clone(&on_favicon);
        let handler = GetFaviconCompletedHandler::create(Box::new(move |hr, stream_opt| {
            let bytes = if hr.is_ok() {
                if let Some(stream) = stream_opt {
                    unsafe { read_istream_all(&stream) }
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };
            cb(uri_for_cb.clone(), bytes);
            Ok(())
        }));

        let _ = unsafe { wv15.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &handler) };
    }

    /// Attaches a native `ICoreWebView2_15::FaviconChanged` listener that fetches the
    /// rasterized PNG stream directly from WebView2 (0 extra HTTP requests, works with
    /// `.ico`, `.svg`, `.png`, `.webp`, authenticated intranets, and `data:` URIs).
    pub fn attach_webview2_favicon_handler<F>(webview: &WebView, on_favicon: F) -> Result<(), String>
    where
        F: Fn(String, Vec<u8>) + Send + Sync + 'static,
    {
        let on_favicon = Arc::new(on_favicon);
        let wv = webview.webview();

        unsafe {
            let wv15: ICoreWebView2_15 = wv
                .cast()
                .map_err(|e| format!("ICoreWebView2_15 cast failed: {e}"))?;

            let cb_event = Arc::clone(&on_favicon);
            let mut token = 0i64;
            wv15.add_FaviconChanged(
                &FaviconChangedEventHandler::create(Box::new(move |sender_opt, _| {
                    if let Some(sender) = sender_opt {
                        if let Ok(sender15) = sender.cast::<ICoreWebView2_15>() {
                            fetch_from_wv15(&sender15, Arc::clone(&cb_event));
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|e| format!("add_FaviconChanged failed: {e}"))?;
        }

        Ok(())
    }

    /// Performs a one-shot `ICoreWebView2_15::GetFavicon` query on an existing tab WebView.
    pub fn request_webview2_favicon<F>(webview: &WebView, on_favicon: F) -> Result<(), String>
    where
        F: Fn(String, Vec<u8>) + Send + Sync + 'static,
    {
        let on_favicon = Arc::new(on_favicon);
        let wv = webview.webview();

        unsafe {
            let wv15: ICoreWebView2_15 = wv
                .cast()
                .map_err(|e| format!("ICoreWebView2_15 cast failed: {e}"))?;
            fetch_from_wv15(&wv15, on_favicon);
        }

        Ok(())
    }
}

#[cfg(target_os = "windows")]
pub use native::{attach_webview2_favicon_handler, request_webview2_favicon};

#[cfg(not(target_os = "windows"))]
pub fn attach_webview2_favicon_handler<F>(
    _webview: &WebView,
    _on_favicon: F,
) -> Result<(), String>
where
    F: Fn(String, Vec<u8>) + Send + Sync + 'static,
{
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn request_webview2_favicon<F>(_webview: &WebView, _on_favicon: F) -> Result<(), String>
where
    F: Fn(String, Vec<u8>) + Send + Sync + 'static,
{
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_png() -> Vec<u8> {
        let mut v = PNG_SIGNATURE.to_vec();
        v.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R']);
        v
    }

    #[test]
    fn extract_origin_normalizes_scheme_host_and_default_ports() {
        assert_eq!(
            extract_origin("https://GitHub.com:443/alex/chromanion?tab=1#top"),
            Some("https://github.com".to_string())
        );
        assert_eq!(
            extract_origin("http://127.0.0.1:8080/page-1"),
            Some("http://127.0.0.1:8080".to_string())
        );
        assert_eq!(
            extract_origin("http://Example.org:80/"),
            Some("http://example.org".to_string())
        );
        assert_eq!(extract_origin("chromanion://settings"), None);
        assert_eq!(extract_origin("about:blank"), None);
    }

    #[test]
    fn favicon_store_persists_normal_and_isolates_private() {
        let tmp = std::env::temp_dir().join(format!(
            "chromanion-favicon-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&tmp);

        let png = sample_png();
        {
            let mut store = FaviconStore::load(&tmp);
            let k_pub = store
                .store(
                    "https://example.com/docs",
                    "https://example.com/favicon.ico",
                    png.clone(),
                    false,
                )
                .expect("normal png stored");
            assert!(is_valid_favicon_key(&k_pub));
            assert_eq!(store.read_png(&k_pub, false).as_deref(), Some(png.as_slice()));
            assert_eq!(
                store.lookup_key_for_url("https://example.com/other", false),
                Some(k_pub.clone())
            );

            // Private icon stays memory-only and hidden from normal windows
            let k_priv = store
                .store(
                    "https://secret.example/page",
                    "https://secret.example/icon.png",
                    png.clone(),
                    true,
                )
                .expect("private png stored");
            assert!(store.read_png(&k_priv, false).is_none());
            assert!(store.read_png(&k_priv, true).is_some());
            assert!(store
                .lookup_key_for_url("https://secret.example/x", false)
                .is_none());
            assert_eq!(
                store.lookup_key_for_url("https://secret.example/x", true),
                Some(k_priv.clone())
            );

            store.clear_private();
            assert!(store.read_png(&k_priv, true).is_none());
        }

        // Reload from disk: normal icon persists, private icon never touched disk
        let reloaded = FaviconStore::load(&tmp);
        let key = reloaded
            .lookup_key_for_url("https://example.com/any", false)
            .expect("persisted origin key");
        assert_eq!(reloaded.read_png(&key, false).as_deref(), Some(png.as_slice()));
        assert!(reloaded
            .lookup_key_for_url("https://secret.example/x", true)
            .is_none());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn favicon_store_rejects_invalid_bytes() {
        let tmp = std::env::temp_dir().join("chromanion-favicon-invalid-test");
        let mut store = FaviconStore::load(&tmp);
        assert!(store
            .store("https://example.com", "", b"not a png".to_vec(), false)
            .is_none());
        assert!(store
            .store("https://example.com", "", Vec::new(), false)
            .is_none());
        let _ = fs::remove_dir_all(&tmp);
    }
}
