use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use ureq::ResponseExt;
use wry::WebView;

const MAX_ORIGIN_ENTRIES: usize = 1000;
const MAX_MEMORY_CACHE_ENTRIES: usize = 256;
const MAX_FAVICON_BYTES: usize = 512 * 1024;
const MAX_HTML_SNIFF_BYTES: usize = 128 * 1024;
const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// Detects a safe, supported favicon image format from magic bytes and returns its MIME type.
/// Accepts PNG, ICO, WebP, JPEG, GIF, and sanitized SVG (rejecting `<script>` and inline JS).
pub fn detect_favicon_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() < 4 || bytes.len() > MAX_FAVICON_BYTES {
        return None;
    }
    if bytes.len() >= PNG_SIGNATURE.len() && &bytes[..PNG_SIGNATURE.len()] == PNG_SIGNATURE {
        return Some("image/png");
    }
    // ICO (00 00 01 00) or CUR (00 00 02 00) with at least 1 directory entry
    if bytes.len() >= 22
        && bytes[0] == 0
        && bytes[1] == 0
        && (bytes[2] == 1 || bytes[2] == 2)
        && bytes[3] == 0
        && (bytes[4] != 0 || bytes[5] != 0)
    {
        return Some("image/x-icon");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.len() >= 12 && bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.len() >= 12 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        return Some("image/gif");
    }
    // Safe SVG check (strip optional UTF-8 BOM & leading whitespace)
    if let Ok(text) = std::str::from_utf8(bytes) {
        let trimmed = text.trim_start_matches('\u{feff}').trim_start();
        let prefix_len = trimmed.len().min(512);
        let head = trimmed[..prefix_len].to_ascii_lowercase();
        if (head.starts_with("<svg") || head.starts_with("<?xml")) && head.contains("<svg") {
            let lower = trimmed.to_ascii_lowercase();
            let unsafe_svg = lower.contains("<script")
                || lower.contains("javascript:")
                || lower.contains("<foreignobject")
                || lower.contains("onload=")
                || lower.contains("onerror=")
                || lower.contains("onclick=");
            if !unsafe_svg && lower.contains("</svg>") {
                return Some("image/svg+xml");
            }
        }
    }
    None
}

fn is_valid_favicon_bytes(bytes: &[u8]) -> bool {
    detect_favicon_mime(bytes).is_some()
}

/// Builds prioritized lookup origin candidates for `raw_url`:
/// exact origin first, then toggled `www.` variant, then `https`/`http` counterparts.
pub fn origin_lookup_candidates(raw_url: &str) -> Vec<String> {
    let Some(exact) = extract_origin(raw_url) else {
        return Vec::new();
    };
    let mut out = vec![exact.clone()];
    let Some((scheme, host_port)) = exact.split_once("://") else {
        return out;
    };
    let toggled_host = if let Some(bare) = host_port.strip_prefix("www.") {
        Some(bare.to_string())
    } else if !host_port.starts_with("localhost")
        && !host_port.starts_with('[')
        && !host_port
            .split(':')
            .next()
            .unwrap_or("")
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'.')
    {
        Some(format!("www.{host_port}"))
    } else {
        None
    };

    if let Some(alt_host) = &toggled_host {
        let alt = format!("{scheme}://{alt_host}");
        if !out.contains(&alt) {
            out.push(alt);
        }
    }
    let alt_scheme = if scheme == "https" { "http" } else { "https" };
    let alt_s = format!("{alt_scheme}://{host_port}");
    if !out.contains(&alt_s) {
        out.push(alt_s);
    }
    if let Some(alt_host) = &toggled_host {
        let alt_both = format!("{alt_scheme}://{alt_host}");
        if !out.contains(&alt_both) {
            out.push(alt_both);
        }
    }
    out
}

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
    is_valid_favicon_bytes(bytes)
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct FaviconIndexFile {
    origins: HashMap<String, String>,
}

#[derive(Serialize)]
struct FaviconIndexFileRef<'a> {
    origins: &'a HashMap<String, String>,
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
    known_disk_keys: HashSet<String>,
    cache: HashMap<String, Vec<u8>>,
    private_origin_to_key: HashMap<String, String>,
    private_cache: HashMap<String, Vec<u8>>,
}

impl FaviconStore {
    pub fn load(data_dir: &Path) -> Self {
        let dir = data_dir.join("favicons");
        let index_path = dir.join("index.json");
        let mut known_disk_keys = HashSet::new();
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    if let Some(stem) = name.strip_suffix(".png") {
                        if is_valid_favicon_key(stem) {
                            known_disk_keys.insert(stem.to_string());
                        }
                    }
                }
            }
        }

        let mut origin_to_key = fs::read_to_string(&index_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<FaviconIndexFile>(&raw).ok())
            .map(|f| f.origins)
            .unwrap_or_default();

        // Keep only valid keys whose PNG file still exists on disk (O(1) lookup via known_disk_keys).
        origin_to_key.retain(|_, key| is_valid_favicon_key(key) && known_disk_keys.contains(key));

        Self {
            dir,
            index_path,
            origin_to_key,
            known_disk_keys,
            cache: HashMap::new(),
            private_origin_to_key: HashMap::new(),
            private_cache: HashMap::new(),
        }
    }

    pub fn store_for_origins(
        &mut self,
        origins: &[String],
        favicon_uri: &str,
        bytes: Vec<u8>,
        is_private: bool,
    ) -> Option<String> {
        if !is_valid_favicon_bytes(&bytes) {
            return None;
        }
        let clean_origins: Vec<String> = origins
            .iter()
            .filter_map(|u| extract_origin(u))
            .collect();
        let trimmed_uri = favicon_uri.trim();
        let seed = if !trimmed_uri.is_empty() {
            trimmed_uri
        } else {
            clean_origins.first()?.as_str()
        };
        let key = favicon_key_for_seed(seed);

        if is_private {
            if self.private_cache.len() >= MAX_MEMORY_CACHE_ENTRIES
                && !self.private_cache.contains_key(&key)
            {
                self.private_cache.clear();
            }
            self.private_cache.insert(key.clone(), bytes);
            for org in clean_origins {
                self.private_origin_to_key.insert(org, key.clone());
            }
            return Some(key);
        }

        if let Err(err) = fs::create_dir_all(&self.dir) {
            eprintln!("[chromanion] failed to create favicons dir: {err}");
        } else {
            let file_path = self.dir.join(format!("{key}.png"));
            let exists_on_disk = self.known_disk_keys.contains(&key);
            let need_write = match self.cache.get(&key) {
                Some(prev) => prev.as_slice() != bytes.as_slice() || !exists_on_disk,
                None => !exists_on_disk
                    || fs::read(&file_path)
                        .map(|existing| existing != bytes)
                        .unwrap_or(true),
            };
            if need_write {
                let tmp = self.dir.join(format!("{key}.png.tmp"));
                if fs::write(&tmp, &bytes).is_ok() && fs::rename(&tmp, &file_path).is_ok() {
                    self.known_disk_keys.insert(key.clone());
                }
            } else {
                self.known_disk_keys.insert(key.clone());
            }
        }

        if self.cache.len() >= MAX_MEMORY_CACHE_ENTRIES && !self.cache.contains_key(&key) {
            self.cache.clear();
        }
        self.cache.insert(key.clone(), bytes);

        let mut index_dirty = false;
        for org in clean_origins {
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
                index_dirty = true;
            }
        }
        if index_dirty {
            self.save_index();
        }

        Some(key)
    }

    pub fn store(
        &mut self,
        page_url: &str,
        favicon_uri: &str,
        png_bytes: Vec<u8>,
        is_private: bool,
    ) -> Option<String> {
        let origins = extract_origin(page_url).into_iter().collect::<Vec<_>>();
        self.store_for_origins(&origins, favicon_uri, png_bytes, is_private)
    }

    pub fn has_key(&self, key: &str, include_private: bool) -> bool {
        if !is_valid_favicon_key(key) {
            return false;
        }
        if include_private && self.private_cache.contains_key(key) {
            return true;
        }
        self.cache.contains_key(key) || self.known_disk_keys.contains(key)
    }

    pub fn read_favicon(&self, key: &str, include_private: bool) -> Option<(&'static str, Vec<u8>)> {
        let bytes = self.read_png(key, include_private)?;
        let mime = detect_favicon_mime(&bytes)?;
        Some((mime, bytes))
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
        if !self.known_disk_keys.contains(key) {
            return None;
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
        let candidates = origin_lookup_candidates(url);
        for origin in &candidates {
            if include_private {
                if let Some(key) = self.private_origin_to_key.get(origin) {
                    if self.has_key(key, true) {
                        return Some(key.clone());
                    }
                }
            }
            if let Some(key) = self.origin_to_key.get(origin) {
                if self.has_key(key, include_private) {
                    return Some(key.clone());
                }
            }
        }
        None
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
        self.known_disk_keys.clear();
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
        let payload = FaviconIndexFileRef {
            origins: &self.origin_to_key,
        };
        if let Ok(json) = serde_json::to_vec(&payload) {
            let tmp = self.index_path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &self.index_path);
            }
        }
    }
}

/// Resolves an icon `href` found inside HTML against a base page URL.
pub fn resolve_icon_href(base_url: &str, href: &str) -> Option<String> {
    let raw = href.trim();
    if raw.is_empty()
        || raw.starts_with("data:")
        || raw.starts_with("javascript:")
        || raw.starts_with('#')
    {
        return None;
    }
    if raw.starts_with("https://") || raw.starts_with("http://") {
        return Some(raw.to_string());
    }
    let origin = extract_origin(base_url)?;
    let scheme = origin.split_once("://").map(|(s, _)| s).unwrap_or("https");
    if let Some(rest) = raw.strip_prefix("//") {
        return Some(format!("{scheme}://{rest}"));
    }
    if raw.starts_with('/') {
        return Some(format!("{origin}{raw}"));
    }
    // Relative path against base_url directory
    let base_no_q = base_url.split(['?', '#']).next().unwrap_or(base_url);
    let prefix = if let Some(after_scheme) = base_no_q.find("://") {
        let rest = &base_no_q[after_scheme + 3..];
        if let Some(slash) = rest.rfind('/') {
            &base_no_q[..after_scheme + 3 + slash + 1]
        } else {
            return Some(format!("{origin}/{raw}"));
        }
    } else {
        return Some(format!("{origin}/{raw}"));
    };
    Some(format!("{prefix}{raw}"))
}

fn parse_html_attr<'a>(tag: &'a str, attr: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{attr}=");
    let mut offset = 0usize;
    while let Some(pos) = lower[offset..].find(&needle) {
        let abs = offset + pos;
        let prev_ok = abs == 0
            || matches!(
                lower.as_bytes()[abs - 1],
                b' ' | b'\t' | b'\r' | b'\n' | b'<'
            );
        if prev_ok {
            let val_start = abs + needle.len();
            let rest = &tag[val_start..];
            let trimmed = rest.trim_start();
            if let Some(q) = trimmed.chars().next() {
                if q == '"' || q == '\'' {
                    let inner = &trimmed[1..];
                    if let Some(end) = inner.find(q) {
                        return Some(inner[..end].replace("&amp;", "&"));
                    }
                } else {
                    let end = trimmed
                        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
                        .unwrap_or(trimmed.len());
                    return Some(trimmed[..end].replace("&amp;", "&"));
                }
            }
        }
        offset = abs + needle.len();
    }
    None
}

/// Extracts prioritized icon URLs from HTML `<link rel="...icon...">` tags.
pub fn extract_html_icon_urls(html: &str, base_url: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut scored: Vec<(i32, String)> = Vec::new();
    let mut cursor = 0usize;
    while let Some(pos) = lower[cursor..].find("<link") {
        let start = cursor + pos;
        let Some(rel_end) = lower[start..].find('>') else {
            break;
        };
        let end = start + rel_end + 1;
        cursor = end;
        let tag = &html[start..end];
        let Some(rel_raw) = parse_html_attr(tag, "rel") else {
            continue;
        };
        let rel = rel_raw.to_ascii_lowercase();
        let is_icon = rel.split_whitespace().any(|tok| {
            tok == "icon" || tok == "apple-touch-icon" || tok == "apple-touch-icon-precomposed"
        });
        if !is_icon {
            continue;
        }
        let Some(href_raw) = parse_html_attr(tag, "href") else {
            continue;
        };
        let Some(resolved) = resolve_icon_href(base_url, &href_raw) else {
            continue;
        };
        let mut score = if rel.contains("apple-touch-icon") {
            90
        } else {
            70
        };
        let lower_href = resolved.to_ascii_lowercase();
        if lower_href.ends_with(".png") || lower_href.contains(".png?") {
            score += 20;
        } else if lower_href.ends_with(".svg") || lower_href.contains(".svg?") {
            score += 18;
        } else if lower_href.ends_with(".webp") {
            score += 15;
        } else if lower_href.ends_with(".ico") {
            score += 5;
        }
        if let Some(sizes) = parse_html_attr(tag, "sizes") {
            if let Some(dim) = sizes
                .split(|c: char| !c.is_ascii_digit())
                .filter_map(|p| p.parse::<i32>().ok())
                .max()
            {
                if (32..=192).contains(&dim) {
                    score += 25;
                } else if dim > 192 {
                    score += 10;
                }
            }
        }
        if !scored.iter().any(|(_, u)| u == &resolved) {
            scored.push((score, resolved));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().map(|(_, u)| u).collect()
}

fn read_limited_body(mut reader: impl std::io::Read, limit: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    while out.len() < limit {
        let want = (limit - out.len()).min(buf.len());
        match reader.read(&mut buf[..want]) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(_) => break,
        }
    }
    out
}

/// Actively fetches a site's favicon directly from the target website (never called on startup;
/// only invoked on explicit user tile actions). Returns `(origins_to_map, icon_url, bytes)`.
pub fn fetch_favicon_for_url(raw_url: &str) -> Option<(Vec<String>, String, Vec<u8>)> {
    let orig_origin = extract_origin(raw_url)?;
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(std::time::Duration::from_secs(6)))
        .http_status_as_error(false)
        .build()
        .new_agent();

    const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/135.0.0.0 Safari/537.36";

    let mut origins = vec![orig_origin.clone()];
    let mut candidates: Vec<String> = Vec::new();
    let mut final_origin = orig_origin.clone();

    // 1. Fetch page HTML (first 128 KB) to follow redirects and discover <link rel="icon"> tags.
    if let Ok(mut resp) = agent.get(raw_url).header("User-Agent", UA).call() {
        let final_url = resp.get_uri().to_string();
        if let Some(fo) = extract_origin(&final_url) {
            if !origins.contains(&fo) {
                origins.push(fo.clone());
            }
            final_origin = fo;
        }
        let status = resp.status().as_u16();
        let is_html = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .map(|ct| ct.to_ascii_lowercase().contains("text/html"))
            .unwrap_or(true);
        if (200..400).contains(&status) && is_html {
            let body_bytes = read_limited_body(resp.body_mut().as_reader(), MAX_HTML_SNIFF_BYTES);
            let html = String::from_utf8_lossy(&body_bytes);
            for icon_url in extract_html_icon_urls(&html, &final_url) {
                if !candidates.contains(&icon_url) {
                    candidates.push(icon_url);
                }
            }
        }
    }

    // 2. Append standard well-known fallback paths (including www. / apex counterparts)
    for alt_origin in origin_lookup_candidates(&final_origin)
        .into_iter()
        .chain(origin_lookup_candidates(&orig_origin))
    {
        for suffix in ["/apple-touch-icon.png", "/favicon.ico"] {
            let fallback = format!("{alt_origin}{suffix}");
            if !candidates.contains(&fallback) {
                candidates.push(fallback);
            }
        }
    }

    // 3. Try top candidates and accept the first valid image
    for icon_url in candidates.into_iter().take(8) {
        let Ok(mut resp) = agent.get(&icon_url).header("User-Agent", UA).call() else {
            continue;
        };
        if !(200..300).contains(&resp.status().as_u16()) {
            continue;
        }
        let bytes = read_limited_body(resp.body_mut().as_reader(), MAX_FAVICON_BYTES);
        if detect_favicon_mime(&bytes).is_some() {
            return Some((origins, icon_url, bytes));
        }
    }

    None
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
        let mut reloaded = FaviconStore::load(&tmp);
        let key = reloaded
            .lookup_key_for_url("https://example.com/any", false)
            .expect("persisted origin key");
        assert!(reloaded.has_key(&key, false));
        assert_eq!(reloaded.read_png(&key, false).as_deref(), Some(png.as_slice()));
        assert!(reloaded
            .lookup_key_for_url("https://secret.example/x", true)
            .is_none());

        // Clearing removes in-memory known_disk_keys as well
        reloaded.clear_all();
        assert!(!reloaded.has_key(&key, false));
        assert!(reloaded.read_png(&key, false).is_none());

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
        assert!(detect_favicon_mime(b"<svg><script>alert(1)</script></svg>").is_none());
        assert_eq!(
            detect_favicon_mime(b"<svg viewBox=\"0 0 24 24\"><circle cx=\"12\" cy=\"12\" r=\"10\"/></svg>"),
            Some("image/svg+xml")
        );
        let mut ico = vec![0u8; 22];
        ico[2] = 1;
        ico[4] = 1;
        assert_eq!(detect_favicon_mime(&ico), Some("image/x-icon"));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn favicon_lookup_matches_www_and_html_icon_extraction_works() {
        let tmp = std::env::temp_dir().join(format!(
            "chromanion-favicon-www-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let png = sample_png();
        let mut store = FaviconStore::load(&tmp);
        let key = store
            .store("https://www.youtube.com/watch?v=1", "https://www.youtube.com/favicon.ico", png, false)
            .unwrap();
        // Apex domain without www must resolve the cached www favicon
        assert_eq!(
            store.lookup_key_for_url("https://youtube.com", false),
            Some(key.clone())
        );
        assert_eq!(
            store.read_favicon(&key, false).map(|(m, _)| m),
            Some("image/png")
        );
        let _ = fs::remove_dir_all(&tmp);

        let html = r#"
          <html><head>
            <link rel="shortcut icon" href="/favicon.ico">
            <link rel="icon" type="image/png" sizes="64x64" href="/assets/icon-64.png">
            <link rel="apple-touch-icon" sizes="180x180" href="//cdn.example.com/apple.png">
          </head></html>
        "#;
        let urls = extract_html_icon_urls(html, "https://example.com/app/");
        assert_eq!(urls[0], "https://cdn.example.com/apple.png");
        assert_eq!(urls[1], "https://example.com/assets/icon-64.png");
        assert_eq!(urls[2], "https://example.com/favicon.ico");
    }
}
