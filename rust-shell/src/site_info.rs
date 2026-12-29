use crate::adblock::SiteAdblockInfo;
use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, RwLock};
use wry::WebView;

/// Permissions manageable per domain in the Site Inspector & Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SitePermissionKind {
    Camera,
    Microphone,
    Geolocation,
    Notifications,
    Clipboard,
    Popups,
}

impl SitePermissionKind {
    pub const ALL: &'static [SitePermissionKind] = &[
        SitePermissionKind::Camera,
        SitePermissionKind::Microphone,
        SitePermissionKind::Geolocation,
        SitePermissionKind::Notifications,
        SitePermissionKind::Clipboard,
        SitePermissionKind::Popups,
    ];

    pub const WEBVIEW2_KINDS: &'static [SitePermissionKind] = &[
        SitePermissionKind::Camera,
        SitePermissionKind::Microphone,
        SitePermissionKind::Geolocation,
        SitePermissionKind::Notifications,
        SitePermissionKind::Clipboard,
    ];

    pub fn is_webview2_native(self) -> bool {
        !matches!(self, SitePermissionKind::Popups)
    }
}

/// Decision for a permission on a specific domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionDecision {
    #[default]
    Default,
    Allow,
    Deny,
}

impl PermissionDecision {
    pub fn is_default(&self) -> bool {
        matches!(self, PermissionDecision::Default)
    }
}

/// Per-domain stored permission overrides.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainPermissions {
    #[serde(default, skip_serializing_if = "PermissionDecision::is_default")]
    pub camera: PermissionDecision,
    #[serde(default, skip_serializing_if = "PermissionDecision::is_default")]
    pub microphone: PermissionDecision,
    #[serde(default, skip_serializing_if = "PermissionDecision::is_default")]
    pub geolocation: PermissionDecision,
    #[serde(default, skip_serializing_if = "PermissionDecision::is_default")]
    pub notifications: PermissionDecision,
    #[serde(default, skip_serializing_if = "PermissionDecision::is_default")]
    pub clipboard: PermissionDecision,
    #[serde(default, skip_serializing_if = "PermissionDecision::is_default")]
    pub popups: PermissionDecision,
}

impl DomainPermissions {
    pub fn get(&self, kind: SitePermissionKind) -> PermissionDecision {
        match kind {
            SitePermissionKind::Camera => self.camera,
            SitePermissionKind::Microphone => self.microphone,
            SitePermissionKind::Geolocation => self.geolocation,
            SitePermissionKind::Notifications => self.notifications,
            SitePermissionKind::Clipboard => self.clipboard,
            SitePermissionKind::Popups => self.popups,
        }
    }

    pub fn set(&mut self, kind: SitePermissionKind, decision: PermissionDecision) -> bool {
        let slot = match kind {
            SitePermissionKind::Camera => &mut self.camera,
            SitePermissionKind::Microphone => &mut self.microphone,
            SitePermissionKind::Geolocation => &mut self.geolocation,
            SitePermissionKind::Notifications => &mut self.notifications,
            SitePermissionKind::Clipboard => &mut self.clipboard,
            SitePermissionKind::Popups => &mut self.popups,
        };
        if *slot == decision {
            return false;
        }
        *slot = decision;
        true
    }

    pub fn is_all_default(&self) -> bool {
        self.camera.is_default()
            && self.microphone.is_default()
            && self.geolocation.is_default()
            && self.notifications.is_default()
            && self.clipboard.is_default()
            && self.popups.is_default()
    }

    pub fn active_override_count(&self) -> usize {
        SitePermissionKind::ALL
            .iter()
            .filter(|&&k| !self.get(k).is_default())
            .count()
    }
}

/// Persisted store of per-domain permissions (`site-permissions.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SitePermissionsStore {
    #[serde(default)]
    pub domains: BTreeMap<String, DomainPermissions>,
}

/// Summary of one domain's overrides, sent to `chromanion://settings#privacy`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SitePermissionDomainSummary {
    pub domain: String,
    pub permissions: DomainPermissions,
}

/// Extracts a normalized domain/host key from an `http://` or `https://` URL or bare host.
/// Returns `None` for internal URLs (`chromanion://`, `about:`, `data:`, `file://`, etc.).
pub fn normalize_site_domain(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else if lower.contains("://")
        || lower.starts_with("about:")
        || lower.starts_with("data:")
        || lower.starts_with("javascript:")
        || lower.starts_with("blob:")
        || lower.starts_with("file:")
    {
        return None;
    } else {
        lower.as_str()
    };

    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    if host_port.is_empty() {
        return None;
    }

    let host = if host_port.starts_with('[') {
        let end = host_port.find(']')?;
        &host_port[..=end]
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    };

    let cleaned = host.trim_matches('.');
    if cleaned.is_empty() || cleaned.len() > 253 {
        return None;
    }
    if cleaned.starts_with('[') && cleaned.ends_with(']') {
        let inner = &cleaned[1..cleaned.len() - 1];
        if inner.is_empty()
            || !inner
                .bytes()
                .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
        {
            return None;
        }
        return Some(cleaned.to_string());
    }
    if !cleaned
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.')
    {
        return None;
    }
    if cleaned.contains("..") || cleaned.starts_with('-') || cleaned.ends_with('-') {
        return None;
    }
    Some(cleaned.to_string())
}

/// Extracts `scheme://host[:port]` origin from an `http://` or `https://` URL.
pub fn extract_site_origin(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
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

    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    if host_port.is_empty() {
        return None;
    }

    let (host, port_opt) = if host_port.starts_with('[') {
        let end = host_port.find(']')?;
        let h = host_port[..=end].to_ascii_lowercase();
        let after = &host_port[end + 1..];
        let p = after.strip_prefix(':');
        (h, p)
    } else if let Some((h, p)) = host_port.rsplit_once(':') {
        (h.to_ascii_lowercase(), Some(p))
    } else {
        (host_port.to_ascii_lowercase(), None)
    };

    let host_clean = host.trim_matches('.');
    if host_clean.is_empty() {
        return None;
    }

    let port_clean = port_opt.and_then(|p| {
        if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) {
            let is_default = (scheme == "https" && p == "443") || (scheme == "http" && p == "80");
            if is_default {
                None
            } else {
                Some(p)
            }
        } else {
            None
        }
    });

    if let Some(port) = port_clean {
        Some(format!("{scheme}://{host_clean}:{port}"))
    } else {
        Some(format!("{scheme}://{host_clean}"))
    }
}

impl SitePermissionsStore {
    pub fn load(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut parsed: Self = serde_json::from_str(&raw).unwrap_or_default();
        // Normalize & prune any empty or invalid entries on load.
        let mut cleaned = BTreeMap::new();
        for (k, v) in std::mem::take(&mut parsed.domains) {
            if !v.is_all_default() {
                if let Some(norm) = normalize_site_domain(&k) {
                    cleaned.insert(norm, v);
                }
            }
        }
        parsed.domains = cleaned;
        parsed
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn get(&self, domain: &str, kind: SitePermissionKind) -> PermissionDecision {
        let Some(norm) = normalize_site_domain(domain) else {
            return PermissionDecision::Default;
        };
        self.domains
            .get(&norm)
            .map(|d| d.get(kind))
            .unwrap_or(PermissionDecision::Default)
    }

    pub fn get_domain(&self, domain: &str) -> DomainPermissions {
        let Some(norm) = normalize_site_domain(domain) else {
            return DomainPermissions::default();
        };
        self.domains.get(&norm).cloned().unwrap_or_default()
    }

    pub fn set(
        &mut self,
        domain: &str,
        kind: SitePermissionKind,
        decision: PermissionDecision,
    ) -> bool {
        let Some(norm) = normalize_site_domain(domain) else {
            return false;
        };
        let entry = self.domains.entry(norm.clone()).or_default();
        let changed = entry.set(kind, decision);
        if entry.is_all_default() {
            self.domains.remove(&norm);
        }
        changed
    }

    pub fn clear_domain(&mut self, domain: &str) -> bool {
        let Some(norm) = normalize_site_domain(domain) else {
            return false;
        };
        self.domains.remove(&norm).is_some()
    }

    pub fn clear_all(&mut self) -> bool {
        if self.domains.is_empty() {
            return false;
        }
        self.domains.clear();
        true
    }

    /// Evaluates whether a pop-up initiated by `source_url` should be blocked,
    /// taking per-domain exceptions (`Allow` / `Deny`) into account over `global_block_popups`.
    pub fn should_block_popup(&self, source_url: &str, global_block_popups: bool) -> bool {
        match self.get(source_url, SitePermissionKind::Popups) {
            PermissionDecision::Allow => false,
            PermissionDecision::Deny => true,
            PermissionDecision::Default => global_block_popups,
        }
    }

    pub fn active_override_count_for_url(&self, url: &str) -> usize {
        let Some(norm) = normalize_site_domain(url) else {
            return 0;
        };
        self.domains
            .get(&norm)
            .map(|d| d.active_override_count())
            .unwrap_or(0)
    }

    pub fn list_domains(&self) -> Vec<SitePermissionDomainSummary> {
        self.domains
            .iter()
            .filter(|(_, p)| !p.is_all_default())
            .map(|(d, p)| SitePermissionDomainSummary {
                domain: d.clone(),
                permissions: p.clone(),
            })
            .collect()
    }
}

/// Cookie returned by WebView2 `ICoreWebView2CookieManager::GetCookies`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteCookieInfo {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub expires_unix_secs: Option<f64>,
    pub is_session: bool,
    pub is_http_only: bool,
    pub is_secure: bool,
    pub same_site: String,
}

/// One certificate in the TLS chain (leaf -> intermediate -> root).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CertificateChainItem {
    pub subject: String,
    pub issuer: String,
    pub organization: Option<String>,
    pub not_before: Option<i64>,
    pub not_after: Option<i64>,
    pub serial_hex: Option<String>,
    pub sha256_fingerprint: Option<String>,
    pub san_dns: Vec<String>,
    pub key_algorithm: Option<String>,
    pub signature_algorithm: Option<String>,
}

/// Security / TLS / X.509 details for the currently inspected tab.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SiteSecurityInfo {
    pub scheme: String,
    pub security_state: String,
    pub protocol: Option<String>,
    pub cipher: Option<String>,
    pub key_exchange: Option<String>,
    pub subject_name: Option<String>,
    pub issuer: Option<String>,
    pub organization: Option<String>,
    pub valid_from: Option<i64>,
    pub valid_to: Option<i64>,
    pub serial_hex: Option<String>,
    pub sha256_fingerprint: Option<String>,
    pub san_dns: Vec<String>,
    pub key_algorithm: Option<String>,
    pub signature_algorithm: Option<String>,
    pub certificate_error: Option<String>,
    pub has_weak_signature: bool,
    pub modern_ssl: bool,
    pub chain: Vec<CertificateChainItem>,
    pub leaf_pem: Option<String>,
    pub loading: bool,
}

impl SiteSecurityInfo {
    pub fn initial_for_url(url: &str, is_internal: bool) -> Self {
        if is_internal || url.to_ascii_lowercase().starts_with("chromanion://") {
            return Self {
                scheme: "chromanion".to_string(),
                security_state: "internal".to_string(),
                loading: false,
                ..Default::default()
            };
        }
        let lower = url.to_ascii_lowercase();
        if lower.starts_with("https://") {
            Self {
                scheme: "https".to_string(),
                security_state: "secure".to_string(),
                loading: true,
                ..Default::default()
            }
        } else if lower.starts_with("http://") {
            Self {
                scheme: "http".to_string(),
                security_state: "insecure".to_string(),
                loading: false,
                ..Default::default()
            }
        } else if lower.starts_with("file://") {
            Self {
                scheme: "file".to_string(),
                security_state: "neutral".to_string(),
                loading: false,
                ..Default::default()
            }
        } else {
            Self {
                scheme: "other".to_string(),
                security_state: "neutral".to_string(),
                loading: false,
                ..Default::default()
            }
        }
    }
}

/// One permission row shown inside the Site Inspector.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SitePermissionItem {
    pub kind: SitePermissionKind,
    pub state: PermissionDecision,
    pub webview_profile_state: Option<PermissionDecision>,
    pub effective_state: PermissionDecision,
}

/// Full snapshot rendered by `src/ui/site-info.html`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteInspectorSnapshot {
    pub url: String,
    pub origin: Option<String>,
    pub domain: Option<String>,
    pub is_internal: bool,
    pub is_private: bool,
    pub effective_theme: String,
    pub accent_color: String,
    pub global_block_popups: bool,
    pub blocked_popup_url: Option<String>,
    pub security: SiteSecurityInfo,
    pub cookies: Vec<SiteCookieInfo>,
    pub cookies_loading: bool,
    pub permissions: Vec<SitePermissionItem>,
    pub adblock: SiteAdblockInfo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_tab: Option<String>,
    pub status_message: Option<String>,
}

/// Builds the merged permission rows combining Chromanion's domain store and any native
/// WebView2 profile non-default settings for the current origin.
pub fn build_site_permission_items(
    store: &SitePermissionsStore,
    domain: Option<&str>,
    profile_states: &[(SitePermissionKind, PermissionDecision)],
) -> Vec<SitePermissionItem> {
    let stored = domain.map(|d| store.get_domain(d)).unwrap_or_default();
    SitePermissionKind::ALL
        .iter()
        .map(|&kind| {
            let state = stored.get(kind);
            let webview_profile_state = if kind.is_webview2_native() {
                profile_states
                    .iter()
                    .find(|(k, _)| *k == kind)
                    .map(|(_, s)| *s)
                    .filter(|s| !s.is_default())
            } else {
                None
            };
            let effective_state = if !state.is_default() {
                state
            } else {
                webview_profile_state.unwrap_or(PermissionDecision::Default)
            };
            SitePermissionItem {
                kind,
                state,
                webview_profile_state,
                effective_state,
            }
        })
        .collect()
}

/// Formats a DER-encoded X.509 certificate as standard PEM (`-----BEGIN CERTIFICATE-----`).
pub fn der_to_pem(der: &[u8]) -> String {
    let b64 = BASE64_STANDARD.encode(der);
    let mut out = String::with_capacity(b64.len() + 80);
    out.push_str("-----BEGIN CERTIFICATE-----\n");
    for chunk in b64.as_bytes().chunks(64) {
        if let Ok(s) = std::str::from_utf8(chunk) {
            out.push_str(s);
            out.push('\n');
        }
    }
    out.push_str("-----END CERTIFICATE-----");
    out
}

/// Maps common X.509 signature & public-key OIDs to readable labels.
pub fn friendly_oid_name(oid: &str) -> String {
    match oid {
        "1.2.840.113549.1.1.1" => "RSA".to_string(),
        "1.2.840.113549.1.1.5" => "SHA-1 avec RSA".to_string(),
        "1.2.840.113549.1.1.11" => "SHA-256 avec RSA".to_string(),
        "1.2.840.113549.1.1.12" => "SHA-384 avec RSA".to_string(),
        "1.2.840.113549.1.1.13" => "SHA-512 avec RSA".to_string(),
        "1.2.840.113549.1.1.10" => "RSASSA-PSS".to_string(),
        "1.2.840.10045.2.1" => "ECDSA (ECC)".to_string(),
        "1.2.840.10045.4.3.2" => "SHA-256 avec ECDSA".to_string(),
        "1.2.840.10045.4.3.3" => "SHA-384 avec ECDSA".to_string(),
        "1.2.840.10045.4.3.4" => "SHA-512 avec ECDSA".to_string(),
        "1.3.101.112" => "Ed25519".to_string(),
        other => other.to_string(),
    }
}

/// Parses a `Security.visibleSecurityStateChanged` CDP JSON payload into `SiteSecurityInfo`.
pub fn parse_cdp_security_state(url: &str, json_str: &str) -> Option<SiteSecurityInfo> {
    let root: serde_json::Value = serde_json::from_str(json_str).ok()?;
    let vs = root.get("visibleSecurityState").unwrap_or(&root);
    let state_str = vs
        .get("securityState")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");

    let mut info = SiteSecurityInfo::initial_for_url(url, false);
    info.loading = false;
    info.security_state = match state_str {
        "secure" => "secure".to_string(),
        "insecure" => "insecure".to_string(),
        "insecure-broken" => "insecure_broken".to_string(),
        "neutral" | "info" => {
            if info.scheme == "http" {
                "insecure".to_string()
            } else {
                "neutral".to_string()
            }
        }
        other => other.to_string(),
    };

    if let Some(cs) = vs.get("certificateSecurityState") {
        info.protocol = cs
            .get("protocol")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from);
        info.cipher = cs
            .get("cipher")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from);
        let kex_group = cs
            .get("keyExchangeGroup")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty());
        let kex = cs
            .get("keyExchange")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty());
        info.key_exchange = kex_group.or(kex).map(String::from);
        info.subject_name = cs
            .get("subjectName")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from);
        info.issuer = cs
            .get("issuer")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from);
        info.valid_from = cs.get("validFrom").and_then(|v| v.as_f64()).map(|n| n as i64);
        info.valid_to = cs.get("validTo").and_then(|v| v.as_f64()).map(|n| n as i64);
        info.certificate_error = cs
            .get("certificateNetworkError")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from);
        info.has_weak_signature = cs
            .get("certificateHasWeakSignature")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
            || cs
                .get("certificateHasSha1Signature")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
        info.modern_ssl = cs
            .get("modernSSL")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        if let Some(certs) = cs.get("certificate").and_then(|v| v.as_array()) {
            let mut chain = Vec::new();
            for (idx, item) in certs.iter().enumerate() {
                let Some(b64) = item.as_str() else {
                    continue;
                };
                let Ok(der) = BASE64_STANDARD.decode(b64.trim()) else {
                    continue;
                };
                if idx == 0 {
                    info.leaf_pem = Some(der_to_pem(&der));
                }
                if let Some(parsed) = parse_x509_der(&der) {
                    if idx == 0 {
                        if info.subject_name.is_none() && !parsed.subject.is_empty() {
                            info.subject_name = Some(parsed.subject.clone());
                        }
                        if info.issuer.is_none() && !parsed.issuer.is_empty() {
                            info.issuer = Some(parsed.issuer.clone());
                        }
                        info.organization = parsed.organization.clone();
                        if info.valid_from.is_none() {
                            info.valid_from = parsed.not_before;
                        }
                        if info.valid_to.is_none() {
                            info.valid_to = parsed.not_after;
                        }
                        info.serial_hex = parsed.serial_hex.clone();
                        info.sha256_fingerprint = parsed.sha256_fingerprint.clone();
                        info.san_dns = parsed.san_dns.clone();
                        info.key_algorithm = parsed.key_algorithm.clone();
                        info.signature_algorithm = parsed.signature_algorithm.clone();
                    }
                    chain.push(parsed);
                }
            }
            info.chain = chain;
        }
    }

    Some(info)
}

/// Parses a DER-encoded X.509 certificate using Windows CryptoAPI (`crypt32.dll`).
pub fn parse_x509_der(der: &[u8]) -> Option<CertificateChainItem> {
    #[cfg(target_os = "windows")]
    {
        native::parse_x509_der_windows(der)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = der;
        None
    }
}

/// Attaches the unified WebView2 `PermissionRequested` handler on a content tab WebView.
/// Enforces per-domain permissions from `store` synchronously and preserves headless
/// multiple-downloads approval for automated tests.
pub fn attach_webview2_permission_handler(
    webview: &WebView,
    store: Arc<RwLock<SitePermissionsStore>>,
    headless: bool,
) {
    #[cfg(target_os = "windows")]
    native::attach_permission_handler_com(webview, store, headless);

    #[cfg(not(target_os = "windows"))]
    let _ = (webview, store, headless);
}

/// Updates a native WebView2 profile permission (`ICoreWebView2Profile4::SetPermissionState`)
/// for a given `origin` (`https://example.com`).
pub fn set_webview2_permission_state<F>(
    host_webview: &WebView,
    kind: SitePermissionKind,
    origin: &str,
    decision: PermissionDecision,
    on_done: F,
) -> Result<(), String>
where
    F: FnOnce(Result<(), String>) + 'static,
{
    if !kind.is_webview2_native() {
        on_done(Ok(()));
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    {
        native::set_permission_state_com(host_webview, kind, origin, decision, on_done)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (host_webview, kind, origin, decision);
        on_done(Ok(()));
        Ok(())
    }
}

/// Reads all non-default permission settings stored natively in the WebView2 profile
/// (`ICoreWebView2Profile4::GetNonDefaultPermissionSettings`).
pub fn get_webview2_non_default_permissions<F>(
    host_webview: &WebView,
    on_done: F,
) -> Result<(), String>
where
    F: FnOnce(Result<Vec<(SitePermissionKind, String, PermissionDecision)>, String>) + 'static,
{
    #[cfg(target_os = "windows")]
    {
        native::get_non_default_permissions_com(host_webview, on_done)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = host_webview;
        on_done(Ok(Vec::new()));
        Ok(())
    }
}

/// Reads all cookies applicable to `url` from WebView2's `ICoreWebView2CookieManager`.
pub fn get_webview2_cookies_for_url<F>(
    host_webview: &WebView,
    url: &str,
    on_done: F,
) -> Result<(), String>
where
    F: FnOnce(Result<Vec<SiteCookieInfo>, String>) + 'static,
{
    #[cfg(target_os = "windows")]
    {
        native::get_cookies_for_url_com(host_webview, url, on_done)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (host_webview, url);
        on_done(Ok(Vec::new()));
        Ok(())
    }
}

/// Deletes one specific cookie `(name, domain, path)` from WebView2's `ICoreWebView2CookieManager`.
pub fn delete_webview2_cookie(
    host_webview: &WebView,
    name: &str,
    domain: &str,
    path: &str,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        native::delete_cookie_com(host_webview, name, domain, path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (host_webview, name, domain, path);
        Ok(())
    }
}

/// Deletes a batch of `(name, domain, path)` cookies for the current site.
pub fn delete_webview2_cookies_batch(
    host_webview: &WebView,
    cookies: &[(String, String, String)],
) -> Result<usize, String> {
    #[cfg(target_os = "windows")]
    {
        native::delete_cookies_batch_com(host_webview, cookies)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (host_webview, cookies);
        Ok(0)
    }
}

/// Inspects the live TLS/certificate security state of a loaded tab WebView via Chromium DevTools
/// Protocol (`Security.enable` -> `Security.visibleSecurityStateChanged` -> `Security.disable`),
/// with automatic X.509 DER parsing via Windows CryptoAPI.
pub fn inspect_tab_security<F>(tab_webview: &WebView, url: &str, on_done: F) -> Result<(), String>
where
    F: FnOnce(SiteSecurityInfo) + 'static,
{
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("https://") {
        on_done(SiteSecurityInfo::initial_for_url(
            url,
            lower.starts_with("chromanion://"),
        ));
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    {
        native::inspect_tab_security_cdp(tab_webview, url, on_done)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = tab_webview;
        let mut info = SiteSecurityInfo::initial_for_url(url, false);
        info.loading = false;
        on_done(info);
        Ok(())
    }
}

#[cfg(target_os = "windows")]
mod native {
    use super::*;
    use std::cell::RefCell;
    use std::ffi::CStr;
    use std::rc::Rc;
    use webview2_com::{
        take_pwstr, CallDevToolsProtocolMethodCompletedHandler,
        DevToolsProtocolEventReceivedEventHandler, GetCookiesCompletedHandler,
        GetNonDefaultPermissionSettingsCompletedHandler, PermissionRequestedEventHandler,
        SetPermissionStateCompletedHandler,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2CookieManager, ICoreWebView2Profile4, ICoreWebView2Profile5,
            ICoreWebView2_13, ICoreWebView2_2, COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX,
            COREWEBVIEW2_COOKIE_SAME_SITE_KIND_NONE, COREWEBVIEW2_COOKIE_SAME_SITE_KIND_STRICT,
            COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_CAMERA,
            COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ, COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION,
            COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
            COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS,
            COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS, COREWEBVIEW2_PERMISSION_STATE,
            COREWEBVIEW2_PERMISSION_STATE_ALLOW, COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
            COREWEBVIEW2_PERMISSION_STATE_DENY,
        },
    };
    use windows::core::{Interface, BOOL, HSTRING, PCWSTR, PWSTR};
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::Security::Cryptography::{
        szOID_SUBJECT_ALT_NAME2, CertCreateCertificateContext, CertFindExtension,
        CertFreeCertificateContext, CertGetCertificateContextProperty, CertGetNameStringW,
        CryptDecodeObjectEx, CERT_ALT_NAME_INFO, CERT_CONTEXT, CERT_NAME_ATTR_TYPE,
        CERT_NAME_ISSUER_FLAG, CERT_NAME_SIMPLE_DISPLAY_TYPE, CERT_SHA256_HASH_PROP_ID,
        PKCS_7_ASN_ENCODING, X509_ALTERNATE_NAME, X509_ASN_ENCODING,
    };
    const CERT_ALT_NAME_DNS_NAME: u32 = 3;
    const CERT_ALT_NAME_IP_ADDRESS: u32 = 8;
    use wry::WebViewExtWindows;

    fn map_kind_to_wv2(kind: SitePermissionKind) -> Option<COREWEBVIEW2_PERMISSION_KIND> {
        match kind {
            SitePermissionKind::Camera => Some(COREWEBVIEW2_PERMISSION_KIND_CAMERA),
            SitePermissionKind::Microphone => Some(COREWEBVIEW2_PERMISSION_KIND_MICROPHONE),
            SitePermissionKind::Geolocation => Some(COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION),
            SitePermissionKind::Notifications => Some(COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS),
            SitePermissionKind::Clipboard => Some(COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ),
            SitePermissionKind::Popups => None,
        }
    }

    fn map_kind_from_wv2(kind: COREWEBVIEW2_PERMISSION_KIND) -> Option<SitePermissionKind> {
        match kind {
            k if k == COREWEBVIEW2_PERMISSION_KIND_CAMERA => Some(SitePermissionKind::Camera),
            k if k == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => {
                Some(SitePermissionKind::Microphone)
            }
            k if k == COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => {
                Some(SitePermissionKind::Geolocation)
            }
            k if k == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => {
                Some(SitePermissionKind::Notifications)
            }
            k if k == COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => {
                Some(SitePermissionKind::Clipboard)
            }
            _ => None,
        }
    }

    fn map_state_to_wv2(decision: PermissionDecision) -> COREWEBVIEW2_PERMISSION_STATE {
        match decision {
            PermissionDecision::Allow => COREWEBVIEW2_PERMISSION_STATE_ALLOW,
            PermissionDecision::Deny => COREWEBVIEW2_PERMISSION_STATE_DENY,
            PermissionDecision::Default => COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
        }
    }

    fn map_state_from_wv2(state: COREWEBVIEW2_PERMISSION_STATE) -> PermissionDecision {
        match state {
            s if s == COREWEBVIEW2_PERMISSION_STATE_ALLOW => PermissionDecision::Allow,
            s if s == COREWEBVIEW2_PERMISSION_STATE_DENY => PermissionDecision::Deny,
            _ => PermissionDecision::Default,
        }
    }

    fn get_cookie_manager(host_webview: &WebView) -> Result<ICoreWebView2CookieManager, String> {
        let wv = host_webview.webview();
        unsafe {
            if let Ok(wv2) = wv.cast::<ICoreWebView2_2>() {
                wv2.CookieManager()
                    .map_err(|e| format!("CookieManager WebView2 inaccessible : {e}"))
            } else {
                wv.cast::<ICoreWebView2_13>()
                    .map_err(|e| format!("ICoreWebView2_13 non disponible : {e}"))?
                    .Profile()
                    .map_err(|e| format!("Profil WebView2 inaccessible : {e}"))?
                    .cast::<ICoreWebView2Profile5>()
                    .map_err(|e| format!("ICoreWebView2Profile5 non disponible : {e}"))?
                    .CookieManager()
                    .map_err(|e| format!("CookieManager du profil inaccessible : {e}"))
            }
        }
    }

    pub fn attach_permission_handler_com(
        webview: &WebView,
        store: Arc<RwLock<SitePermissionsStore>>,
        headless: bool,
    ) {
        let wv = webview.webview();
        unsafe {
            let mut token = 0i64;
            let _ = wv.add_PermissionRequested(
                &PermissionRequestedEventHandler::create(Box::new(move |_, args_opt| {
                    let Some(args) = args_opt else {
                        return Ok(());
                    };
                    let mut kind = COREWEBVIEW2_PERMISSION_KIND(0);
                    if args.PermissionKind(&mut kind).is_err() {
                        return Ok(());
                    }
                    if headless
                        && kind == COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS
                    {
                        let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW);
                        return Ok(());
                    }
                    let Some(site_kind) = map_kind_from_wv2(kind) else {
                        return Ok(());
                    };
                    let mut uri_ptr = PWSTR::null();
                    if args.Uri(&mut uri_ptr).is_err() {
                        return Ok(());
                    }
                    let uri = take_pwstr(uri_ptr);
                    let decision = store
                        .read()
                        .ok()
                        .map(|guard| guard.get(&uri, site_kind))
                        .unwrap_or(PermissionDecision::Default);
                    match decision {
                        PermissionDecision::Allow => {
                            let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW);
                        }
                        PermissionDecision::Deny => {
                            let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                        }
                        PermissionDecision::Default => {}
                    }
                    Ok(())
                })),
                &mut token,
            );
        }
    }

    pub fn set_permission_state_com<F>(
        host_webview: &WebView,
        kind: SitePermissionKind,
        origin: &str,
        decision: PermissionDecision,
        on_done: F,
    ) -> Result<(), String>
    where
        F: FnOnce(Result<(), String>) + 'static,
    {
        let Some(wv2_kind) = map_kind_to_wv2(kind) else {
            on_done(Ok(()));
            return Ok(());
        };
        let wv = host_webview.webview();
        unsafe {
            let profile4: ICoreWebView2Profile4 = wv
                .cast::<ICoreWebView2_13>()
                .map_err(|e| format!("ICoreWebView2_13 non disponible : {e}"))?
                .Profile()
                .map_err(|e| format!("Profil WebView2 inaccessible : {e}"))?
                .cast()
                .map_err(|e| format!("ICoreWebView2Profile4 non disponible : {e}"))?;

            let h_origin = HSTRING::from(origin);
            let mut cb_opt = Some(on_done);
            let handler = SetPermissionStateCompletedHandler::create(Box::new(move |hr| {
                if let Some(cb) = cb_opt.take() {
                    match hr {
                        Ok(()) => cb(Ok(())),
                        Err(e) => cb(Err(format!("SetPermissionState a échoué : {e}"))),
                    }
                }
                Ok(())
            }));

            profile4
                .SetPermissionState(
                    wv2_kind,
                    PCWSTR(h_origin.as_ptr()),
                    map_state_to_wv2(decision),
                    &handler,
                )
                .map_err(|e| format!("SetPermissionState COM error : {e}"))?;
        }
        Ok(())
    }

    pub fn get_non_default_permissions_com<F>(
        host_webview: &WebView,
        on_done: F,
    ) -> Result<(), String>
    where
        F: FnOnce(Result<Vec<(SitePermissionKind, String, PermissionDecision)>, String>) + 'static,
    {
        let wv = host_webview.webview();
        unsafe {
            let profile4: ICoreWebView2Profile4 = wv
                .cast::<ICoreWebView2_13>()
                .map_err(|e| format!("ICoreWebView2_13 non disponible : {e}"))?
                .Profile()
                .map_err(|e| format!("Profil WebView2 inaccessible : {e}"))?
                .cast()
                .map_err(|e| format!("ICoreWebView2Profile4 non disponible : {e}"))?;

            let mut cb_opt = Some(on_done);
            let handler = GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(
                move |hr, list_opt| {
                    let Some(cb) = cb_opt.take() else {
                        return Ok(());
                    };
                    if let Err(e) = hr {
                        cb(Err(format!(
                            "GetNonDefaultPermissionSettings a échoué : {e}"
                        )));
                        return Ok(());
                    }
                    let mut out = Vec::new();
                    if let Some(list) = list_opt {
                        let mut count = 0u32;
                        if list.Count(&mut count).is_ok() {
                            for idx in 0..count {
                                if let Ok(item) = list.GetValueAtIndex(idx) {
                                    let mut k = COREWEBVIEW2_PERMISSION_KIND(0);
                                    let mut s = COREWEBVIEW2_PERMISSION_STATE_DEFAULT;
                                    let mut orig_ptr = PWSTR::null();
                                    if item.PermissionKind(&mut k).is_ok()
                                        && item.PermissionState(&mut s).is_ok()
                                        && item.PermissionOrigin(&mut orig_ptr).is_ok()
                                    {
                                        let origin = take_pwstr(orig_ptr);
                                        if let Some(site_kind) = map_kind_from_wv2(k) {
                                            let dec = map_state_from_wv2(s);
                                            if !dec.is_default() {
                                                out.push((site_kind, origin, dec));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    cb(Ok(out));
                    Ok(())
                },
            ));

            profile4
                .GetNonDefaultPermissionSettings(&handler)
                .map_err(|e| format!("GetNonDefaultPermissionSettings COM error : {e}"))?;
        }
        Ok(())
    }

    pub fn get_cookies_for_url_com<F>(
        host_webview: &WebView,
        url: &str,
        on_done: F,
    ) -> Result<(), String>
    where
        F: FnOnce(Result<Vec<SiteCookieInfo>, String>) + 'static,
    {
        let manager = get_cookie_manager(host_webview)?;
        let h_uri = HSTRING::from(url);
        let mut cb_opt = Some(on_done);

        unsafe {
            let handler = GetCookiesCompletedHandler::create(Box::new(move |hr, list_opt| {
                let Some(cb) = cb_opt.take() else {
                    return Ok(());
                };
                if let Err(e) = hr {
                    cb(Err(format!("GetCookies a échoué : {e}")));
                    return Ok(());
                }
                let mut cookies = Vec::new();
                if let Some(list) = list_opt {
                    let mut count = 0u32;
                    if list.Count(&mut count).is_ok() {
                        for idx in 0..count {
                            if let Ok(ck) = list.GetValueAtIndex(idx) {
                                let mut name_p = PWSTR::null();
                                let mut val_p = PWSTR::null();
                                let mut dom_p = PWSTR::null();
                                let mut path_p = PWSTR::null();
                                let _ = ck.Name(&mut name_p);
                                let _ = ck.Value(&mut val_p);
                                let _ = ck.Domain(&mut dom_p);
                                let _ = ck.Path(&mut path_p);
                                let name = take_pwstr(name_p);
                                let value = take_pwstr(val_p);
                                let domain = take_pwstr(dom_p);
                                let path = take_pwstr(path_p);

                                let mut is_session = BOOL(0);
                                let _ = ck.IsSession(&mut is_session);
                                let mut expires = 0.0f64;
                                let _ = ck.Expires(&mut expires);
                                let mut is_http_only = BOOL(0);
                                let _ = ck.IsHttpOnly(&mut is_http_only);
                                let mut is_secure = BOOL(0);
                                let _ = ck.IsSecure(&mut is_secure);
                                let mut same_site_raw = COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX;
                                let _ = ck.SameSite(&mut same_site_raw);
                                let same_site = match same_site_raw {
                                    x if x == COREWEBVIEW2_COOKIE_SAME_SITE_KIND_STRICT => {
                                        "Strict".to_string()
                                    }
                                    x if x == COREWEBVIEW2_COOKIE_SAME_SITE_KIND_NONE => {
                                        "None".to_string()
                                    }
                                    _ => "Lax".to_string(),
                                };
                                let session = is_session.as_bool() || expires <= 0.0;
                                cookies.push(SiteCookieInfo {
                                    name,
                                    value,
                                    domain,
                                    path,
                                    expires_unix_secs: if session { None } else { Some(expires) },
                                    is_session: session,
                                    is_http_only: is_http_only.as_bool(),
                                    is_secure: is_secure.as_bool(),
                                    same_site,
                                });
                            }
                        }
                    }
                }
                cookies.sort_by(|a, b| {
                    a.name
                        .to_ascii_lowercase()
                        .cmp(&b.name.to_ascii_lowercase())
                        .then_with(|| a.domain.cmp(&b.domain))
                });
                cb(Ok(cookies));
                Ok(())
            }));

            manager
                .GetCookies(PCWSTR(h_uri.as_ptr()), &handler)
                .map_err(|e| format!("GetCookies COM error : {e}"))?;
        }
        Ok(())
    }

    pub fn delete_cookie_com(
        host_webview: &WebView,
        name: &str,
        domain: &str,
        path: &str,
    ) -> Result<(), String> {
        let manager = get_cookie_manager(host_webview)?;
        let h_name = HSTRING::from(name);
        let h_domain = HSTRING::from(domain);
        let h_path = HSTRING::from(path);
        unsafe {
            manager
                .DeleteCookiesWithDomainAndPath(
                    PCWSTR(h_name.as_ptr()),
                    PCWSTR(h_domain.as_ptr()),
                    PCWSTR(h_path.as_ptr()),
                )
                .map_err(|e| format!("Suppression du cookie échouée : {e}"))
        }
    }

    pub fn delete_cookies_batch_com(
        host_webview: &WebView,
        cookies: &[(String, String, String)],
    ) -> Result<usize, String> {
        let manager = get_cookie_manager(host_webview)?;
        let mut deleted = 0usize;
        for (name, domain, path) in cookies {
            let h_name = HSTRING::from(name.as_str());
            let h_domain = HSTRING::from(domain.as_str());
            let h_path = HSTRING::from(path.as_str());
            if unsafe {
                manager.DeleteCookiesWithDomainAndPath(
                    PCWSTR(h_name.as_ptr()),
                    PCWSTR(h_domain.as_ptr()),
                    PCWSTR(h_path.as_ptr()),
                )
            }
            .is_ok()
            {
                deleted += 1;
            }
        }
        Ok(deleted)
    }

    pub fn inspect_tab_security_cdp<F>(
        tab_webview: &WebView,
        url: &str,
        on_done: F,
    ) -> Result<(), String>
    where
        F: FnOnce(SiteSecurityInfo) + 'static,
    {
        let wv = tab_webview.webview();
        let url_owned = url.to_string();
        let event_name = HSTRING::from("Security.visibleSecurityStateChanged");

        unsafe {
            let receiver = wv
                .GetDevToolsProtocolEventReceiver(PCWSTR(event_name.as_ptr()))
                .map_err(|e| format!("GetDevToolsProtocolEventReceiver failed : {e}"))?;

            let token_slot: Rc<RefCell<i64>> = Rc::new(RefCell::new(0));
            let cb_slot: Rc<RefCell<Option<Box<dyn FnOnce(SiteSecurityInfo)>>>> =
                Rc::new(RefCell::new(Some(Box::new(on_done))));
            let receiver_for_cb = receiver.clone();
            let wv_for_cb = wv.clone();
            let token_for_cb = Rc::clone(&token_slot);
            let cb_for_event = Rc::clone(&cb_slot);
            let url_for_event = url_owned.clone();

            let event_handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(
                move |_wv_opt, args_opt| {
                    let Some(cb) = cb_for_event.borrow_mut().take() else {
                        return Ok(());
                    };
                    let token_val = *token_for_cb.borrow();
                    if token_val != 0 {
                        let _ = receiver_for_cb.remove_DevToolsProtocolEventReceived(token_val);
                    }
                    let disable_method = HSTRING::from("Security.disable");
                    let empty_params = HSTRING::from("{}");
                    let noop = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
                        move |_hr, _json| Ok(()),
                    ));
                    let _ = wv_for_cb.CallDevToolsProtocolMethod(
                        PCWSTR(disable_method.as_ptr()),
                        PCWSTR(empty_params.as_ptr()),
                        &noop,
                    );

                    let parsed = args_opt
                        .and_then(|args| {
                            let mut json_ptr = PWSTR::null();
                            args.ParameterObjectAsJson(&mut json_ptr)
                                .ok()
                                .map(|()| take_pwstr(json_ptr))
                        })
                        .and_then(|json_str| parse_cdp_security_state(&url_for_event, &json_str));

                    let mut info = parsed.unwrap_or_else(|| {
                        let mut fallback = SiteSecurityInfo::initial_for_url(&url_for_event, false);
                        fallback.loading = false;
                        fallback
                    });
                    info.loading = false;
                    cb(info);
                    Ok(())
                },
            ));

            let mut token = 0i64;
            receiver
                .add_DevToolsProtocolEventReceived(&event_handler, &mut token)
                .map_err(|e| format!("add_DevToolsProtocolEventReceived failed : {e}"))?;
            *token_slot.borrow_mut() = token;

            let enable_method = HSTRING::from("Security.enable");
            let empty_params = HSTRING::from("{}");
            let receiver_for_err = receiver.clone();
            let token_for_err = Rc::clone(&token_slot);
            let cb_for_err = Rc::clone(&cb_slot);
            let url_for_err = url_owned;

            let enable_cb = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
                move |hr, _result_json| {
                    if hr.is_err() {
                        if let Some(cb) = cb_for_err.borrow_mut().take() {
                            let t = *token_for_err.borrow();
                            if t != 0 {
                                let _ = receiver_for_err.remove_DevToolsProtocolEventReceived(t);
                            }
                            let mut fallback =
                                SiteSecurityInfo::initial_for_url(&url_for_err, false);
                            fallback.loading = false;
                            cb(fallback);
                        }
                    }
                    Ok(())
                },
            ));

            wv.CallDevToolsProtocolMethod(
                PCWSTR(enable_method.as_ptr()),
                PCWSTR(empty_params.as_ptr()),
                &enable_cb,
            )
            .map_err(|e| format!("CallDevToolsProtocolMethod(Security.enable) failed : {e}"))?;
        }
        Ok(())
    }

    fn filetime_to_unix_secs(ft: FILETIME) -> Option<i64> {
        let ticks = ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
        // 1601-01-01 to 1970-01-01 in 100ns ticks
        const EPOCH_DIFF_TICKS: u64 = 116_444_736_000_000_000;
        if ticks < EPOCH_DIFF_TICKS {
            return None;
        }
        Some(((ticks - EPOCH_DIFF_TICKS) / 10_000_000) as i64)
    }

    fn read_cert_name_string(
        ctx: *const CERT_CONTEXT,
        dw_type: u32,
        dw_flags: u32,
        oid: Option<&'static [u8]>,
    ) -> Option<String> {
        let pv_type_para = oid
            .map(|b| b.as_ptr() as *const core::ffi::c_void)
            .unwrap_or(core::ptr::null());
        unsafe {
            let needed = CertGetNameStringW(
                ctx,
                dw_type,
                dw_flags,
                pv_type_para,
                core::ptr::null_mut(),
                0,
            );
            if needed <= 1 {
                return None;
            }
            let mut buf = vec![0u16; needed as usize];
            let written = CertGetNameStringW(
                ctx,
                dw_type,
                dw_flags,
                pv_type_para,
                buf.as_mut_ptr(),
                needed,
            );
            if written <= 1 {
                return None;
            }
            let len = (written as usize).saturating_sub(1).min(buf.len());
            let s = String::from_utf16_lossy(&buf[..len]).trim().to_string();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        }
    }

    fn read_wide_ptr(ptr: *const u16) -> Option<String> {
        if ptr.is_null() {
            return None;
        }
        unsafe {
            let mut len = 0usize;
            while *ptr.add(len) != 0 && len < 1024 {
                len += 1;
            }
            if len == 0 {
                return None;
            }
            let slice = core::slice::from_raw_parts(ptr, len);
            let s = String::from_utf16_lossy(slice).trim().to_string();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        }
    }

    fn read_cstr_ptr(ptr: *const u8) -> Option<String> {
        if ptr.is_null() {
            return None;
        }
        unsafe {
            CStr::from_ptr(ptr as *const i8)
                .to_str()
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        }
    }

    pub fn parse_x509_der_windows(der: &[u8]) -> Option<CertificateChainItem> {
        if der.is_empty() || der.len() > 256 * 1024 {
            return None;
        }
        unsafe {
            let ctx = CertCreateCertificateContext(
                X509_ASN_ENCODING | PKCS_7_ASN_ENCODING,
                der.as_ptr(),
                der.len() as u32,
            );
            if ctx.is_null() {
                return None;
            }

            let subject =
                read_cert_name_string(ctx, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, None)
                    .unwrap_or_default();
            let issuer = read_cert_name_string(
                ctx,
                CERT_NAME_SIMPLE_DISPLAY_TYPE,
                CERT_NAME_ISSUER_FLAG,
                None,
            )
            .unwrap_or_default();
            // OID 2.5.4.10 = Organization (O)
            let organization =
                read_cert_name_string(ctx, CERT_NAME_ATTR_TYPE, 0, Some(b"2.5.4.10\0"));

            // SHA-256 fingerprint via Windows CryptoAPI
            let mut sha256_len = 0u32;
            let sha256_fingerprint = if CertGetCertificateContextProperty(
                ctx,
                CERT_SHA256_HASH_PROP_ID,
                core::ptr::null_mut(),
                &mut sha256_len,
            ) != 0
                && sha256_len > 0
                && sha256_len <= 64
            {
                let mut hash = vec![0u8; sha256_len as usize];
                if CertGetCertificateContextProperty(
                    ctx,
                    CERT_SHA256_HASH_PROP_ID,
                    hash.as_mut_ptr() as *mut core::ffi::c_void,
                    &mut sha256_len,
                ) != 0
                {
                    hash.truncate(sha256_len as usize);
                    Some(
                        hash.iter()
                            .map(|b| format!("{b:02X}"))
                            .collect::<Vec<_>>()
                            .join(":"),
                    )
                } else {
                    None
                }
            } else {
                None
            };

            let mut not_before = None;
            let mut not_after = None;
            let mut serial_hex = None;
            let mut key_algorithm = None;
            let mut signature_algorithm = None;
            let mut san_dns = Vec::new();

            let info_ptr = (*ctx).pCertInfo;
            if !info_ptr.is_null() {
                let ci = &*info_ptr;
                not_before = filetime_to_unix_secs(ci.NotBefore);
                not_after = filetime_to_unix_secs(ci.NotAfter);

                // Serial number in Windows CERT_INFO is stored little-endian -> reverse to standard big-endian hex
                if ci.SerialNumber.cbData > 0
                    && ci.SerialNumber.cbData <= 64
                    && !ci.SerialNumber.pbData.is_null()
                {
                    let bytes = core::slice::from_raw_parts(
                        ci.SerialNumber.pbData,
                        ci.SerialNumber.cbData as usize,
                    );
                    serial_hex = Some(
                        bytes
                            .iter()
                            .rev()
                            .map(|b| format!("{b:02X}"))
                            .collect::<Vec<_>>()
                            .join(":"),
                    );
                }

                if let Some(oid) = read_cstr_ptr(ci.SignatureAlgorithm.pszObjId) {
                    signature_algorithm = Some(friendly_oid_name(&oid));
                }
                if let Some(oid) = read_cstr_ptr(ci.SubjectPublicKeyInfo.Algorithm.pszObjId) {
                    key_algorithm = Some(friendly_oid_name(&oid));
                }

                // Extract Subject Alternative Names (DNS & IP) via two-pass CryptDecodeObjectEx
                if ci.cExtension > 0 && !ci.rgExtension.is_null() {
                    let ext_ptr = CertFindExtension(
                        szOID_SUBJECT_ALT_NAME2,
                        ci.cExtension,
                        ci.rgExtension,
                    );
                    if !ext_ptr.is_null() {
                        let ext = &*ext_ptr;
                        if ext.Value.cbData > 0 && !ext.Value.pbData.is_null() {
                            let mut decoded_len = 0u32;
                            if CryptDecodeObjectEx(
                                X509_ASN_ENCODING | PKCS_7_ASN_ENCODING,
                                X509_ALTERNATE_NAME,
                                ext.Value.pbData,
                                ext.Value.cbData,
                                0,
                                core::ptr::null(),
                                core::ptr::null_mut(),
                                &mut decoded_len,
                            ) != 0
                                && decoded_len as usize >= core::mem::size_of::<CERT_ALT_NAME_INFO>()
                                && decoded_len <= 128 * 1024
                            {
                                let mut buf = vec![0u8; decoded_len as usize];
                                if CryptDecodeObjectEx(
                                    X509_ASN_ENCODING | PKCS_7_ASN_ENCODING,
                                    X509_ALTERNATE_NAME,
                                    ext.Value.pbData,
                                    ext.Value.cbData,
                                    0,
                                    core::ptr::null(),
                                    buf.as_mut_ptr() as *mut core::ffi::c_void,
                                    &mut decoded_len,
                                ) != 0
                                {
                                    let alt_info = &*(buf.as_ptr() as *const CERT_ALT_NAME_INFO);
                                    if alt_info.cAltEntry > 0 && !alt_info.rgAltEntry.is_null() {
                                        let count = (alt_info.cAltEntry as usize).min(64);
                                        let entries =
                                            core::slice::from_raw_parts(alt_info.rgAltEntry, count);
                                        for entry in entries {
                                            if entry.dwAltNameChoice == CERT_ALT_NAME_DNS_NAME {
                                                if let Some(dns) =
                                                    read_wide_ptr(entry.Anonymous.pwszDNSName)
                                                {
                                                    if !san_dns.contains(&dns) {
                                                        san_dns.push(dns);
                                                    }
                                                }
                                            } else if entry.dwAltNameChoice
                                                == CERT_ALT_NAME_IP_ADDRESS
                                            {
                                                let blob = entry.Anonymous.IPAddress;
                                                if !blob.pbData.is_null() {
                                                    let bytes = core::slice::from_raw_parts(
                                                        blob.pbData,
                                                        blob.cbData as usize,
                                                    );
                                                    let ip_str = if bytes.len() == 4 {
                                                        Some(format!(
                                                            "{}.{}.{}.{}",
                                                            bytes[0], bytes[1], bytes[2], bytes[3]
                                                        ))
                                                    } else {
                                                        None
                                                    };
                                                    if let Some(ip) = ip_str {
                                                        if !san_dns.contains(&ip) {
                                                            san_dns.push(ip);
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            let _ = CertFreeCertificateContext(ctx);
            Some(CertificateChainItem {
                subject,
                issuer,
                organization,
                not_before,
                not_after,
                serial_hex,
                sha256_fingerprint,
                san_dns,
                key_algorithm,
                signature_algorithm,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_site_domain_handles_http_https_ports_ipv4_ipv6_and_rejects_internal() {
        assert_eq!(
            normalize_site_domain("https://GitHub.com/owner/repo?q=1").as_deref(),
            Some("github.com")
        );
        assert_eq!(
            normalize_site_domain("http://127.0.0.1:8080/test").as_deref(),
            Some("127.0.0.1")
        );
        assert_eq!(
            normalize_site_domain("http://localhost:3000/").as_deref(),
            Some("localhost")
        );
        assert_eq!(
            normalize_site_domain("http://[::1]:8443/app").as_deref(),
            Some("[::1]")
        );
        assert_eq!(normalize_site_domain("chromanion://settings"), None);
        assert_eq!(normalize_site_domain("about:blank"), None);
        assert_eq!(normalize_site_domain("file:///C:/test.html"), None);
    }

    #[test]
    fn extract_site_origin_preserves_non_default_ports() {
        assert_eq!(
            extract_site_origin("https://example.com:443/path").as_deref(),
            Some("https://example.com")
        );
        assert_eq!(
            extract_site_origin("https://example.com:8443/path").as_deref(),
            Some("https://example.com:8443")
        );
        assert_eq!(
            extract_site_origin("http://127.0.0.1:51234/page").as_deref(),
            Some("http://127.0.0.1:51234")
        );
        assert_eq!(extract_site_origin("chromanion://newtab"), None);
    }

    #[test]
    fn permissions_store_sets_prunes_and_evaluates_popup_exceptions() {
        let mut store = SitePermissionsStore::default();
        assert!(store.should_block_popup("https://example.com/a", true));
        assert!(!store.should_block_popup("https://example.com/a", false));

        // Exception: allow pop-ups on example.com even when global block_popups is ON
        assert!(store.set(
            "https://example.com/page",
            SitePermissionKind::Popups,
            PermissionDecision::Allow
        ));
        assert!(!store.should_block_popup("https://example.com/other", true));
        assert!(store.should_block_popup("https://other.com/page", true));

        // Explicit deny blocks even when global block_popups is OFF
        assert!(store.set(
            "ads.test",
            SitePermissionKind::Popups,
            PermissionDecision::Deny
        ));
        assert!(store.should_block_popup("https://ads.test/", false));

        // Setting back to Default prunes the domain entry completely
        assert!(store.set(
            "example.com",
            SitePermissionKind::Popups,
            PermissionDecision::Default
        ));
        assert!(!store.domains.contains_key("example.com"));
        assert!(store.should_block_popup("https://example.com/other", true));
    }

    #[test]
    fn permissions_store_persists_atomically_and_reloads() {
        let dir = std::env::temp_dir().join(format!(
            "chromanion-perm-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("site-permissions.json");

        let mut store = SitePermissionsStore::default();
        store.set(
            "https://meet.example.org/room",
            SitePermissionKind::Camera,
            PermissionDecision::Allow,
        );
        store.set(
            "https://meet.example.org/room",
            SitePermissionKind::Microphone,
            PermissionDecision::Allow,
        );
        store.set(
            "https://news.example.org/",
            SitePermissionKind::Notifications,
            PermissionDecision::Deny,
        );
        store.set(
            "https://app.example.org/",
            SitePermissionKind::Popups,
            PermissionDecision::Allow,
        );
        store.save(&path).expect("save site-permissions.json");

        let reloaded = SitePermissionsStore::load(&path);
        assert_eq!(
            reloaded.get("meet.example.org", SitePermissionKind::Camera),
            PermissionDecision::Allow
        );
        assert_eq!(
            reloaded.get("meet.example.org", SitePermissionKind::Microphone),
            PermissionDecision::Allow
        );
        assert_eq!(
            reloaded.get("news.example.org", SitePermissionKind::Notifications),
            PermissionDecision::Deny
        );
        assert_eq!(
            reloaded.get("app.example.org", SitePermissionKind::Popups),
            PermissionDecision::Allow
        );
        assert_eq!(reloaded.list_domains().len(), 3);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_cdp_security_state_extracts_tls_fields() {
        let payload = r#"{
            "visibleSecurityState": {
                "securityState": "secure",
                "certificateSecurityState": {
                    "protocol": "TLS 1.3",
                    "keyExchange": "",
                    "keyExchangeGroup": "X25519",
                    "cipher": "AES_128_GCM",
                    "subjectName": "example.com",
                    "issuer": "Let's Encrypt E6",
                    "validFrom": 1735689600,
                    "validTo": 1743465600,
                    "modernSSL": true,
                    "certificate": []
                }
            }
        }"#;
        let info = parse_cdp_security_state("https://example.com/", payload).unwrap();
        assert_eq!(info.security_state, "secure");
        assert_eq!(info.protocol.as_deref(), Some("TLS 1.3"));
        assert_eq!(info.cipher.as_deref(), Some("AES_128_GCM"));
        assert_eq!(info.key_exchange.as_deref(), Some("X25519"));
        assert_eq!(info.subject_name.as_deref(), Some("example.com"));
        assert_eq!(info.issuer.as_deref(), Some("Let's Encrypt E6"));
        assert!(info.modern_ssl);
        assert!(!info.loading);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn parse_x509_der_extracts_subject_issuer_sans_and_sha256() {
        let b64 = "MIIDFDCCAfygAwIBAgIJAI/I8DcmYyn4MA0GCSqGSIb3DQEBCwUAMDMxGzAZBgNVBAoTEkNocm9tYW5pb24gVGVzdCBDQTEUMBIGA1UEAxMLZXhhbXBsZS5jb20wHhcNMjYxMjI3MTgwMjAxWhcNMjcxMjI4MTgwMjAxWjAzMRswGQYDVQQKExJDaHJvbWFuaW9uIFRlc3QgQ0ExFDASBgNVBAMTC2V4YW1wbGUuY29tMIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAxhQbr4AE12LzJET6zNjUTpew2Th3bUqSFPCbmsCaOnBgXzfqpw4Z9jvo1WTBgKsbux9rpd9G2CeGr5/0PldCFGO30oTd5rhRyxoDTT3YH3ydA3cezsXf1O30VSyNtfOnmw2MBayPGDB4i8x5cPVjeVoFbW2lvWUL+QAffa0jJGoJa7RRMGTtt/5HXMoVdkznyd+Eh4O1Nwoa9hYqQAaxUAiV/cG3F1+41XKPpq15wnmjSWQyCENHmBwYEGHln62ezYzMQX404LO3x/pMjpLvyGDyXd650I+WrmyPjgQMDeA+ZmtkIwXnXcapTupswzu3pDFRvOKHmcJnle7nBIIjKQIDAQABoyswKTAnBgNVHREEIDAeggtleGFtcGxlLmNvbYIPd3d3LmV4YW1wbGUuY29tMA0GCSqGSIb3DQEBCwUAA4IBAQCis+61QUFWa01UUGFAB3wjGWIBSl0KvE31nSsVmnRPzujUJnlBw4aa83UybznMDwrAlPPILB8rBUcxWiGcZNDDqp76NbtWKsll3z0aIGR9jtkfBqBOnidi2W7N9OOR2BG2/uyuNiJ+R7rtBL6XWqox0/ZV3c3lPaB4lgAGcZy2ElExFXdrO+V22V60jrli/EP3+MJgLV01hUJEQSl1QfI2GxdfKHvO2bqVF+EAKQi/Ohg5wd/6wfFJGu/SXqePCg45wOUvGINpigo+OAedtFUGezJ4txO+jZHUxPnT+1FKTjo1HwxMNANdJVCFnxTW5CCaN2dTg2ZhoFbuGePRvDY/";
        let der = BASE64_STANDARD.decode(b64).expect("decode test cert");
        let parsed = parse_x509_der(&der).expect("parse X.509 DER via Windows CryptoAPI");
        assert_eq!(parsed.subject, "example.com");
        assert_eq!(parsed.issuer, "example.com");
        assert_eq!(parsed.organization.as_deref(), Some("Chromanion Test CA"));
        assert!(parsed.not_before.is_some());
        assert!(parsed.not_after.is_some());
        assert!(parsed.not_after.unwrap() > parsed.not_before.unwrap());
        assert!(parsed.serial_hex.as_deref().unwrap_or("").contains(':'));
        let fp = parsed.sha256_fingerprint.as_deref().unwrap_or("");
        assert_eq!(fp.split(':').count(), 32, "expected 32 SHA-256 hex octets, got {fp}");
        assert_eq!(parsed.signature_algorithm.as_deref(), Some("SHA-256 avec RSA"));
        assert_eq!(parsed.key_algorithm.as_deref(), Some("RSA"));
        assert!(parsed.san_dns.contains(&"example.com".to_string()));
        assert!(parsed.san_dns.contains(&"www.example.com".to_string()));

        let pem = der_to_pem(&der);
        assert!(pem.starts_with("-----BEGIN CERTIFICATE-----\n"));
        assert!(pem.ends_with("\n-----END CERTIFICATE-----"));
    }
}
