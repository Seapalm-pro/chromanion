//! Native self-updater for Chromanion backed by GitHub Releases & Inno Setup.
//!
//! Design & invariants:
//! - Zero network requests before the first focused window (enforced by caller).
//! - Uses `ureq` with `TlsProvider::NativeTls` + `RootCerts::PlatformVerifier`.
//! - Downloads installers into `<data_dir>/updates/` as `.part`, verifies SHA-256
//!   integrity, and atomically renames to the final `.exe`.
//! - Supports both the standard GitHub Releases API (`/releases/latest`) and a
//!   lightweight `latest.json` manifest, plus `CHROMANION_UPDATER_API_URL` for
//!   deterministic local testing or enterprise mirrors.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Default GitHub repository (`owner/repo`) embedded at build time.
pub const DEFAULT_UPDATE_REPO: &str = env!("CHROMANION_UPDATE_REPO");

/// Interval between automatic background update checks (6 hours).
pub const AUTO_CHECK_INTERVAL_SECS: u64 = 6 * 3600;

/// Minimum cooldown before re-checking on a fresh browser startup (2 minutes),
/// preventing rapid restart loops from exhausting GitHub API rate limits.
pub const STARTUP_CHECK_COOLDOWN_SECS: u64 = 2 * 60;

/// Backoff before retrying an automatic check after a transient network/API error (15 minutes).
pub const ERROR_RETRY_INTERVAL_SECS: u64 = 15 * 60;

/// Minimum cooldown between automatic checks triggered by opening `chromanion://about` (60 seconds).
pub const ABOUT_CHECK_COOLDOWN_SECS: u64 = 60;

/// Maximum accepted installer size (512 MiB) to protect against malformed responses.
const MAX_INSTALLER_BYTES: u64 = 512 * 1024 * 1024;

/// Maximum release notes length forwarded to the UI.
const MAX_RELEASE_NOTES_CHARS: usize = 3500;

/// Trusted GitHub hosts for installer downloads when no custom API override is configured.
const TRUSTED_GITHUB_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "github-releases.githubusercontent.com",
];

/// Returns the active Chromanion version (build-time `CHROMANION_VERSION`, optionally
/// overridden in automated tests via `CHROMANION_UPDATER_CURRENT_VERSION`).
pub fn current_app_version() -> String {
    if let Ok(raw) = std::env::var("CHROMANION_UPDATER_CURRENT_VERSION") {
        let trimmed = raw.trim().trim_start_matches(['v', 'V']);
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    env!("CHROMANION_VERSION").to_string()
}

/// Returns the GitHub Releases API endpoint used to check for updates.
pub fn resolve_api_endpoint() -> String {
    if let Ok(custom) = std::env::var("CHROMANION_UPDATER_API_URL") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    format!(
        "https://api.github.com/repos/{}/releases/latest",
        DEFAULT_UPDATE_REPO
    )
}

/// Returns the public GitHub Releases page URL for the configured repository.
pub fn releases_page_url() -> String {
    format!("https://github.com/{}/releases", DEFAULT_UPDATE_REPO)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdaterPhase {
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    ReadyToInstall,
    Installing,
    Error,
}

impl Default for UpdaterPhase {
    fn default() -> Self {
        Self::Idle
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag_name: String,
    pub published_at: Option<String>,
    pub release_url: String,
    pub notes: String,
    pub installer_name: String,
    pub installer_url: String,
    pub installer_size: Option<u64>,
    pub expected_sha256: Option<String>,
}

/// Persisted updater state stored in `<data_dir>/updater.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdaterMeta {
    #[serde(default)]
    pub last_check_at: u64,
    #[serde(default)]
    pub skipped_version: Option<String>,
    #[serde(default)]
    pub downloaded_version: Option<String>,
    #[serde(default)]
    pub downloaded_path: Option<String>,
    #[serde(default)]
    pub downloaded_sha256: Option<String>,
    #[serde(default)]
    pub last_release: Option<ReleaseInfo>,
}

impl UpdaterMeta {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Impossible de créer le dossier updater : {e}"))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Échec sérialisation updater.json : {e}"))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(|e| format!("Échec écriture updater.json.tmp : {e}"))?;
        if fs::rename(&tmp, path).is_err() {
            let _ = fs::remove_file(path);
            fs::rename(&tmp, path).map_err(|e| format!("Échec remplacement updater.json : {e}"))?;
        }
        Ok(())
    }
}

/// Build, runtime, and environment details exposed to `chromanion://about` and Settings.
#[derive(Debug, Clone, Serialize)]
pub struct UiBuildInfo {
    pub version: String,
    pub channel: String,
    pub build_date: String,
    pub build_timestamp: u64,
    pub git_commit: String,
    pub git_branch: String,
    pub target: String,
    pub architecture: String,
    pub profile: String,
    pub rustc_version: String,
    pub os_version: String,
    pub exe_path: String,
    pub install_scope: String,
    pub repo: String,
    pub repo_url: String,
    pub releases_url: String,
}

fn cached_os_version() -> &'static str {
    static OS_VER: OnceLock<String> = OnceLock::new();
    OS_VER.get_or_init(detect_os_version).as_str()
}

fn cached_exe_path() -> &'static str {
    static EXE_PATH: OnceLock<String> = OnceLock::new();
    EXE_PATH
        .get_or_init(|| {
            std::env::current_exe()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default()
        })
        .as_str()
}

fn cached_install_scope() -> &'static str {
    static SCOPE: OnceLock<&'static str> = OnceLock::new();
    *SCOPE.get_or_init(|| detect_install_scope().as_str())
}

fn detect_channel_for_version(version: &str) -> &'static str {
    let lower = version.to_ascii_lowercase();
    if lower.contains("-nightly") || lower.contains("-dev") {
        "Nightly"
    } else if lower.contains("-alpha") {
        "Alpha"
    } else if lower.contains("-beta") {
        "Bêta"
    } else if lower.contains("-rc") {
        "Release Candidate"
    } else if lower.contains('-') {
        "Préversion"
    } else {
        "Stable"
    }
}

fn friendly_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "64 bits (x64)",
        "aarch64" => "64 bits (ARM64)",
        "x86" => "32 bits (x86)",
        other => other,
    }
}

#[cfg(target_os = "windows")]
fn read_hklm_reg_sz(subkey: &str, value_name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ,
    };

    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let val_w: Vec<u16> = value_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let mut reg_type: u32 = 0;
        let mut byte_len: u32 = 0;
        let st = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            std::ptr::null_mut(),
            &mut byte_len,
        );
        if st != 0 || reg_type != REG_SZ || byte_len == 0 || byte_len > 4096 {
            RegCloseKey(hkey);
            return None;
        }
        let mut buf: Vec<u16> = vec![0u16; (byte_len as usize + 1) / 2];
        let st2 = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            buf.as_mut_ptr() as *mut u8,
            &mut byte_len,
        );
        RegCloseKey(hkey);
        if st2 != 0 {
            return None;
        }
        let nul = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..nul]).trim().to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
}

#[cfg(target_os = "windows")]
fn read_hklm_reg_dword(subkey: &str, value_name: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
        REG_DWORD,
    };

    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let val_w: Vec<u16> = value_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let mut reg_type: u32 = 0;
        let mut data: u32 = 0;
        let mut byte_len: u32 = std::mem::size_of::<u32>() as u32;
        let st = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            &mut data as *mut u32 as *mut u8,
            &mut byte_len,
        );
        RegCloseKey(hkey);
        if st == 0 && reg_type == REG_DWORD {
            Some(data)
        } else {
            None
        }
    }
}

#[cfg(target_os = "windows")]
fn detect_os_version() -> String {
    const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let mut product =
        read_hklm_reg_sz(KEY, "ProductName").unwrap_or_else(|| "Windows".to_string());
    let display_ver = read_hklm_reg_sz(KEY, "DisplayVersion")
        .or_else(|| read_hklm_reg_sz(KEY, "ReleaseId"));
    let build_str = read_hklm_reg_sz(KEY, "CurrentBuildNumber")
        .or_else(|| read_hklm_reg_sz(KEY, "CurrentBuild"));
    let ubr = read_hklm_reg_dword(KEY, "UBR");

    if let Some(build_num) = build_str.as_deref().and_then(|s| s.parse::<u32>().ok()) {
        if build_num >= 22000 && product.contains("Windows 10") {
            product = product.replacen("Windows 10", "Windows 11", 1);
        }
    }

    let mut out = product;
    if let Some(dv) = display_ver {
        out.push(' ');
        out.push_str(&dv);
    }
    if let Some(b) = build_str {
        if let Some(u) = ubr {
            out.push_str(&format!(" (Build {b}.{u})"));
        } else {
            out.push_str(&format!(" (Build {b})"));
        }
    }
    out
}

#[cfg(not(target_os = "windows"))]
fn detect_os_version() -> String {
    format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH)
}

/// Returns build, version, and host metadata for `chromanion://about`.
pub fn current_build_info() -> UiBuildInfo {
    let version = current_app_version();
    let channel = detect_channel_for_version(&version).to_string();
    let build_timestamp = env!("CHROMANION_BUILD_TIMESTAMP")
        .parse::<u64>()
        .unwrap_or(0);
    UiBuildInfo {
        version,
        channel,
        build_date: env!("CHROMANION_BUILD_DATE").to_string(),
        build_timestamp,
        git_commit: env!("CHROMANION_GIT_COMMIT").to_string(),
        git_branch: env!("CHROMANION_GIT_BRANCH").to_string(),
        target: env!("CHROMANION_TARGET_TRIPLE").to_string(),
        architecture: friendly_arch().to_string(),
        profile: env!("CHROMANION_BUILD_PROFILE").to_string(),
        rustc_version: env!("CHROMANION_RUSTC_VERSION").to_string(),
        os_version: cached_os_version().to_string(),
        exe_path: cached_exe_path().to_string(),
        install_scope: cached_install_scope().to_string(),
        repo: DEFAULT_UPDATE_REPO.to_string(),
        repo_url: format!("https://github.com/{DEFAULT_UPDATE_REPO}"),
        releases_url: releases_page_url(),
    }
}

/// Snapshot sent to the shell UI & app menu inside `UiSnapshot`.
#[derive(Debug, Clone, Serialize)]
pub struct UiUpdateState {
    pub current_version: String,
    pub phase: UpdaterPhase,
    pub repo: String,
    pub releases_url: String,
    pub last_check_at: u64,
    pub available_version: Option<String>,
    pub release_url: Option<String>,
    pub release_notes: Option<String>,
    pub published_at: Option<String>,
    pub installer_name: Option<String>,
    pub bytes_downloaded: u64,
    pub total_bytes: Option<u64>,
    pub downloaded_path: Option<String>,
    pub status_message: Option<String>,
    pub error_message: Option<String>,
    pub install_scope: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallScope {
    CurrentUser,
    AllUsers,
    Portable,
}

impl InstallScope {
    pub fn as_str(self) -> &'static str {
        match self {
            InstallScope::CurrentUser => "user",
            InstallScope::AllUsers => "machine",
            InstallScope::Portable => "portable",
        }
    }
}

/// Runtime state for the in-app updater held by `BrowserRuntime`.
#[derive(Debug, Clone)]
pub struct AppUpdaterState {
    pub phase: UpdaterPhase,
    pub meta: UpdaterMeta,
    pub meta_path: PathBuf,
    pub updates_dir: PathBuf,
    pub available_release: Option<ReleaseInfo>,
    pub bytes_downloaded: u64,
    pub total_bytes: Option<u64>,
    pub downloaded_installer: Option<PathBuf>,
    pub status_message: Option<String>,
    pub error_message: Option<String>,
    pub install_scope: InstallScope,
    pub check_in_flight: bool,
    pub download_in_flight: bool,
    /// Whether a check has succeeded at least once during the current process lifetime.
    pub session_checked: bool,
    /// Unix timestamp of the most recent failed check attempt (runtime-only backoff).
    pub last_error_at: Option<u64>,
    /// Prevents automatic download retry loops within the same session after an error.
    pub download_failed_this_session: bool,
}

impl AppUpdaterState {
    pub fn load(data_dir: &Path) -> Self {
        let current = current_app_version();
        Self::load_for_version(data_dir, &current)
    }

    pub fn load_for_version(data_dir: &Path, current: &str) -> Self {
        let meta_path = data_dir.join("updater.json");
        let updates_dir = data_dir.join("updates");
        let mut meta = UpdaterMeta::load(&meta_path);
        let install_scope = detect_install_scope();

        let mut phase = UpdaterPhase::Idle;
        let mut available_release = None;
        let mut downloaded_installer = None;
        let mut status_message = None;
        let mut meta_dirty = false;

        // Clean up any stale installers for versions <= current, or restore ReadyToInstall if valid.
        if let (Some(dl_ver), Some(dl_path_str)) = (
            meta.downloaded_version.clone(),
            meta.downloaded_path.clone(),
        ) {
            let dl_path = PathBuf::from(&dl_path_str);
            if is_newer_version(current, &dl_ver) && dl_path.is_file() {
                let sha_ok = match meta.downloaded_sha256.as_deref() {
                    Some(expected) => verify_file_sha256(&dl_path, expected).is_ok(),
                    None => true,
                };
                if sha_ok {
                    phase = UpdaterPhase::ReadyToInstall;
                    downloaded_installer = Some(dl_path);
                    available_release = meta.last_release.clone().filter(|r| r.version == dl_ver);
                    status_message = Some(format!(
                        "Mise à jour v{dl_ver} prête — redémarrez pour l'installer."
                    ));
                } else {
                    let _ = fs::remove_file(&dl_path);
                    meta.downloaded_version = None;
                    meta.downloaded_path = None;
                    meta.downloaded_sha256 = None;
                    meta_dirty = true;
                }
            } else {
                if dl_path.is_file() {
                    let _ = fs::remove_file(&dl_path);
                }
                meta.downloaded_version = None;
                meta.downloaded_path = None;
                meta.downloaded_sha256 = None;
                meta_dirty = true;
            }
        }

        // Restore a previously discovered newer release if not yet downloaded, or prune stale metadata.
        if phase != UpdaterPhase::ReadyToInstall {
            if let Some(rel) = meta.last_release.clone() {
                if is_newer_version(current, &rel.version) {
                    phase = UpdaterPhase::Available;
                    status_message = Some(format!(
                        "Nouvelle version disponible : Chromanion v{}.",
                        rel.version
                    ));
                    available_release = Some(rel);
                } else {
                    meta.last_release = None;
                    meta_dirty = true;
                }
            }
        }

        if meta_dirty {
            let _ = meta.save(&meta_path);
        }

        // Also clean orphaned `.part` files left by an interrupted run.
        if let Ok(entries) = fs::read_dir(&updates_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("part"))
                    .unwrap_or(false)
                {
                    let _ = fs::remove_file(path);
                }
            }
        }

        Self {
            phase,
            meta,
            meta_path,
            updates_dir,
            available_release,
            bytes_downloaded: 0,
            total_bytes: None,
            downloaded_installer,
            status_message,
            error_message: None,
            install_scope,
            check_in_flight: false,
            download_in_flight: false,
            session_checked: false,
            last_error_at: None,
            download_failed_this_session: false,
        }
    }

    pub fn needs_auto_check(&self) -> bool {
        self.needs_auto_check_at(unix_now_secs())
    }

    pub fn needs_auto_check_at(&self, now: u64) -> bool {
        if self.check_in_flight
            || self.download_in_flight
            || matches!(
                self.phase,
                UpdaterPhase::ReadyToInstall | UpdaterPhase::Installing
            )
        {
            return false;
        }
        if let Some(err_ts) = self.last_error_at {
            if now.saturating_sub(err_ts) < ERROR_RETRY_INTERVAL_SECS {
                return false;
            }
        }
        if !self.session_checked {
            return self.meta.last_check_at == 0
                || now.saturating_sub(self.meta.last_check_at) >= STARTUP_CHECK_COOLDOWN_SECS;
        }
        now.saturating_sub(self.meta.last_check_at) >= AUTO_CHECK_INTERVAL_SECS
    }

    pub fn needs_about_check(&self) -> bool {
        self.needs_about_check_at(unix_now_secs())
    }

    pub fn needs_about_check_at(&self, now: u64) -> bool {
        if self.check_in_flight
            || self.download_in_flight
            || matches!(
                self.phase,
                UpdaterPhase::ReadyToInstall | UpdaterPhase::Installing
            )
        {
            return false;
        }
        if let Some(err_ts) = self.last_error_at {
            if now.saturating_sub(err_ts) < ABOUT_CHECK_COOLDOWN_SECS {
                return false;
            }
        }
        self.meta.last_check_at == 0
            || now.saturating_sub(self.meta.last_check_at) >= ABOUT_CHECK_COOLDOWN_SECS
    }

    pub fn save_meta(&self) {
        if let Err(err) = self.meta.save(&self.meta_path) {
            eprintln!("[chromanion-updater] {err}");
        }
    }

    pub fn to_ui_state(&self) -> UiUpdateState {
        let rel = self.available_release.as_ref();
        UiUpdateState {
            current_version: current_app_version(),
            phase: self.phase,
            repo: DEFAULT_UPDATE_REPO.to_string(),
            releases_url: releases_page_url(),
            last_check_at: self.meta.last_check_at,
            available_version: rel
                .map(|r| r.version.clone())
                .or_else(|| self.meta.downloaded_version.clone()),
            release_url: rel.map(|r| r.release_url.clone()),
            release_notes: rel.map(|r| r.notes.clone()).filter(|s| !s.is_empty()),
            published_at: rel.and_then(|r| r.published_at.clone()),
            installer_name: rel.map(|r| r.installer_name.clone()),
            bytes_downloaded: self.bytes_downloaded,
            total_bytes: self.total_bytes.or_else(|| rel.and_then(|r| r.installer_size)),
            downloaded_path: self
                .downloaded_installer
                .as_ref()
                .map(|p| p.to_string_lossy().to_string()),
            status_message: self.status_message.clone(),
            error_message: self.error_message.clone(),
            install_scope: self.install_scope.as_str().to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum UpdateCheckOutcome {
    UpToDate,
    UpdateAvailable(ReleaseInfo),
    NoReleaseYet,
}

#[derive(Debug, Clone)]
pub struct UpdateDownloadResult {
    pub version: String,
    pub installer_path: PathBuf,
    pub sha256: String,
    pub bytes: u64,
}

/// Checks GitHub Releases (or a configured `CHROMANION_UPDATER_API_URL`) for a newer version.
pub fn check_for_updates(current_version: &str) -> Result<UpdateCheckOutcome, String> {
    let endpoint = resolve_api_endpoint();
    let custom_api = std::env::var("CHROMANION_UPDATER_API_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let agent = build_http_agent(20);

    let mut req = agent
        .get(&endpoint)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Ok(tok) = std::env::var("CHROMANION_GITHUB_TOKEN") {
        let trimmed = tok.trim();
        if !trimmed.is_empty() {
            req = req.header("Authorization", &format!("Bearer {trimmed}"));
        }
    }

    let mut resp = match req.call() {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(404)) => return Ok(UpdateCheckOutcome::NoReleaseYet),
        Err(ureq::Error::StatusCode(403)) => {
            return Err(
                "Limite de requêtes GitHub API atteinte. Réessayez dans quelques minutes."
                    .to_string(),
            );
        }
        Err(err) => {
            return Err(format!("Impossible de joindre le serveur de mises à jour : {err}"));
        }
    };

    let body = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("Lecture de la réponse de mise à jour impossible : {e}"))?;

    let json: Value = serde_json::from_str(&body)
        .map_err(|e| format!("Réponse JSON de mise à jour invalide : {e}"))?;

    let mut release = parse_release_payload(&json, custom_api.as_deref())?;

    // If expected SHA-256 wasn't embedded directly in the JSON payload or asset digest,
    // attempt to resolve it from a companion `SHA256SUMS.txt` or `latest.json` release asset.
    if release.expected_sha256.is_none() {
        if let Some(sums_url) = find_asset_url(&json, &["SHA256SUMS.txt", "sha256sums.txt"]) {
            if is_allowed_download_url(&sums_url, custom_api.as_deref()) {
                if let Ok(sums_text) = fetch_small_text(&agent, &sums_url) {
                    release.expected_sha256 =
                        parse_sha256sums_for_file(&sums_text, &release.installer_name);
                }
            }
        }
    }
    if release.expected_sha256.is_none() {
        if let Some(manifest_url) = find_asset_url(&json, &["latest.json"]) {
            if is_allowed_download_url(&manifest_url, custom_api.as_deref()) {
                if let Ok(manifest_text) = fetch_small_text(&agent, &manifest_url) {
                    if let Ok(mjson) = serde_json::from_str::<Value>(&manifest_text) {
                        if let Some(sha) = extract_sha256_from_latest_json(&mjson) {
                            release.expected_sha256 = Some(sha);
                        }
                    }
                }
            }
        }
    }

    if is_newer_version(current_version, &release.version) {
        Ok(UpdateCheckOutcome::UpdateAvailable(release))
    } else {
        Ok(UpdateCheckOutcome::UpToDate)
    }
}

/// Downloads the release installer into `updates_dir`, verifies its SHA-256 digest if available,
/// and reports progress via `on_progress(bytes_downloaded, total_bytes)`.
pub fn download_release_installer<F>(
    release: &ReleaseInfo,
    updates_dir: &Path,
    mut on_progress: F,
) -> Result<UpdateDownloadResult, String>
where
    F: FnMut(u64, Option<u64>),
{
    let custom_api = std::env::var("CHROMANION_UPDATER_API_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if !is_allowed_download_url(&release.installer_url, custom_api.as_deref()) {
        return Err(format!(
            "URL de téléchargement refusée pour des raisons de sécurité : {}",
            release.installer_url
        ));
    }

    let safe_name = sanitize_installer_filename(&release.installer_name)?;
    fs::create_dir_all(updates_dir)
        .map_err(|e| format!("Impossible de créer le dossier des mises à jour : {e}"))?;

    let final_path = updates_dir.join(&safe_name);
    let part_path = updates_dir.join(format!("{safe_name}.part"));

    // Reuse an already-downloaded verified installer if present on disk.
    if final_path.is_file() {
        if let Some(expected) = release.expected_sha256.as_deref() {
            if let Ok(actual) = compute_file_sha256(&final_path) {
                if actual.eq_ignore_ascii_case(expected) {
                    let size = fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
                    on_progress(size, Some(size));
                    return Ok(UpdateDownloadResult {
                        version: release.version.clone(),
                        installer_path: final_path,
                        sha256: actual,
                        bytes: size,
                    });
                }
            }
        }
    }

    let agent = build_http_agent(300);
    let resp = agent
        .get(&release.installer_url)
        .header("Accept", "application/octet-stream")
        .call()
        .map_err(|e| format!("Échec du téléchargement de l'installateur : {e}"))?;

    let content_len = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .or(release.installer_size);

    if let Some(len) = content_len {
        if len > MAX_INSTALLER_BYTES {
            return Err("Taille de l'installateur supérieure à la limite autorisée.".to_string());
        }
    }

    let mut reader = resp.into_body().into_reader();
    let mut file = File::create(&part_path)
        .map_err(|e| format!("Impossible de créer le fichier temporaire : {e}"))?;

    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let mut last_reported: u64 = 0;

    on_progress(0, content_len);

    loop {
        let n = reader.read(&mut buf).map_err(|e| {
            let _ = fs::remove_file(&part_path);
            format!("Erreur réseau pendant le téléchargement : {e}")
        })?;
        if n == 0 {
            break;
        }
        downloaded = downloaded.saturating_add(n as u64);
        if downloaded > MAX_INSTALLER_BYTES {
            drop(file);
            let _ = fs::remove_file(&part_path);
            return Err("Téléchargement interrompu : fichier trop volumineux.".to_string());
        }
        file.write_all(&buf[..n]).map_err(|e| {
            let _ = fs::remove_file(&part_path);
            format!("Erreur d'écriture disque : {e}")
        })?;
        hasher.update(&buf[..n]);

        if downloaded.saturating_sub(last_reported) >= 128 * 1024 {
            last_reported = downloaded;
            on_progress(downloaded, content_len);
        }
    }

    file.flush().map_err(|e| {
        let _ = fs::remove_file(&part_path);
        format!("Erreur de finalisation du fichier : {e}")
    })?;
    drop(file);

    if downloaded == 0 {
        let _ = fs::remove_file(&part_path);
        return Err("L'installateur téléchargé est vide.".to_string());
    }

    let actual_sha = hasher.finalize_hex();
    if let Some(expected) = release.expected_sha256.as_deref() {
        if !actual_sha.eq_ignore_ascii_case(expected.trim()) {
            let _ = fs::remove_file(&part_path);
            return Err(format!(
                "Vérification d'intégrité SHA-256 échouée (attendu {}, reçu {}). Fichier supprimé.",
                &expected[..expected.len().min(12)],
                &actual_sha[..12]
            ));
        }
    }

    if fs::rename(&part_path, &final_path).is_err() {
        let _ = fs::remove_file(&final_path);
        fs::rename(&part_path, &final_path)
            .map_err(|e| format!("Impossible de finaliser l'installateur téléchargé : {e}"))?;
    }

    on_progress(downloaded, Some(downloaded));

    Ok(UpdateDownloadResult {
        version: release.version.clone(),
        installer_path: final_path,
        sha256: actual_sha,
        bytes: downloaded,
    })
}

/// Detects whether the current executable is installed per-user, system-wide, or running portable/dev.
pub fn detect_install_scope() -> InstallScope {
    let Ok(exe) = std::env::current_exe() else {
        return InstallScope::Portable;
    };
    detect_install_scope_for_path(&exe)
}

pub fn detect_install_scope_for_path(exe: &Path) -> InstallScope {
    let lower = exe.to_string_lossy().to_ascii_lowercase();
    if lower.contains("\\program files\\") || lower.contains("\\program files (x86)\\") {
        return InstallScope::AllUsers;
    }
    if lower.contains("\\appdata\\local\\programs\\")
        || lower.contains("\\appdata\\local\\chromanion\\")
    {
        return InstallScope::CurrentUser;
    }
    InstallScope::Portable
}

/// Builds the Inno Setup command-line arguments for a smooth self-update.
pub fn build_inno_update_args(scope: InstallScope, current_exe: Option<&Path>) -> Vec<String> {
    let mut args = vec![
        "/SILENT".to_string(),
        "/SUPPRESSMSGBOXES".to_string(),
        "/NORESTART".to_string(),
        "/CLOSEAPPLICATIONS".to_string(),
        "/FORCECLOSEAPPLICATIONS".to_string(),
        "/RESTARTAPPLICATIONS".to_string(),
        "/RELAUNCH".to_string(),
    ];
    match scope {
        InstallScope::AllUsers => {
            args.push("/ALLUSERS".to_string());
            if let Some(dir) = current_exe.and_then(|p| p.parent()) {
                args.push(format!("/DIR={}", dir.display()));
            }
        }
        InstallScope::CurrentUser => {
            args.push("/CURRENTUSER".to_string());
            if let Some(dir) = current_exe.and_then(|p| p.parent()) {
                args.push(format!("/DIR={}", dir.display()));
            }
        }
        InstallScope::Portable => {
            // Installing from a portable/dev build: default to per-user Inno install cleanly.
            args.push("/CURRENTUSER".to_string());
        }
    }
    args
}

/// Launches the verified installer executable to apply the update.
/// In automated test runs (`CHROMANION_UPDATER_TEST_SKIP_LAUNCH=1`), writes a receipt JSON
/// instead of spawning a real installer.
pub fn launch_installer_for_update(
    installer_path: &Path,
    expected_sha256: Option<&str>,
    scope: InstallScope,
    updates_dir: &Path,
) -> Result<(), String> {
    if !installer_path.is_file() {
        return Err("L'installateur téléchargé est introuvable sur le disque.".to_string());
    }
    if let Some(expected) = expected_sha256 {
        verify_file_sha256(installer_path, expected)?;
    }

    let current_exe = std::env::current_exe().ok();
    let args = build_inno_update_args(scope, current_exe.as_deref());

    if std::env::var("CHROMANION_UPDATER_TEST_SKIP_LAUNCH")
        .ok()
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        let receipt = serde_json::json!({
            "installer_path": installer_path.to_string_lossy(),
            "args": args,
            "scope": scope.as_str(),
            "timestamp": unix_now_secs(),
        });
        let _ = fs::create_dir_all(updates_dir);
        let _ = fs::write(
            updates_dir.join("last-install-launch.json"),
            serde_json::to_string_pretty(&receipt).unwrap_or_default(),
        );
        return Ok(());
    }

    Command::new(installer_path)
        .args(&args)
        .spawn()
        .map_err(|e| format!("Impossible de lancer l'installateur Chromanion : {e}"))?;

    Ok(())
}

// ============================================================================
// Parsing, SemVer comparison & URL validation
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub build_num: u64,
    pub prerelease: Option<String>,
}

impl SemVer {
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim().trim_start_matches(['v', 'V']);
        if trimmed.is_empty() {
            return None;
        }
        // Strip +build metadata
        let no_meta = trimmed.split('+').next().unwrap_or(trimmed);
        let (core, prerelease) = match no_meta.split_once('-') {
            Some((c, pre)) if !pre.is_empty() => (c, Some(pre.to_string())),
            _ => (no_meta, None),
        };
        let parts: Vec<&str> = core.split('.').collect();
        if parts.is_empty() || parts.len() > 4 {
            return None;
        }
        let major = parts[0].parse::<u64>().ok()?;
        let minor = parts.get(1).map(|s| s.parse::<u64>().ok()).unwrap_or(Some(0))?;
        let patch = parts.get(2).map(|s| s.parse::<u64>().ok()).unwrap_or(Some(0))?;
        let build_num = parts.get(3).map(|s| s.parse::<u64>().ok()).unwrap_or(Some(0))?;
        Some(Self {
            major,
            minor,
            patch,
            build_num,
            prerelease,
        })
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch, self.build_num)
            .cmp(&(other.major, other.minor, other.patch, other.build_num))
            .then_with(|| match (&self.prerelease, &other.prerelease) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater, // final > prerelease
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => compare_prerelease(a, b),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let mut ia = a.split('.');
    let mut ib = b.split('.');
    loop {
        match (ia.next(), ib.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(pa), Some(pb)) => {
                let ord = match (pa.parse::<u64>(), pb.parse::<u64>()) {
                    (Ok(na), Ok(nb)) => na.cmp(&nb),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => pa.cmp(pb),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

/// Returns `true` strictly if `candidate` represents a newer version than `current`.
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (SemVer::parse(current), SemVer::parse(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

/// Parses either a GitHub Releases API JSON object or a Chromanion `latest.json` object.
pub fn parse_release_payload(
    json: &Value,
    custom_api_url: Option<&str>,
) -> Result<ReleaseInfo, String> {
    // Format 1: Chromanion `latest.json` manifest
    if let Some(inst) = json.get("installer").and_then(|v| v.as_object()) {
        let raw_ver = json
            .get("version")
            .and_then(|v| v.as_str())
            .or_else(|| json.get("tag_name").and_then(|v| v.as_str()))
            .ok_or_else(|| "Champ version manquant dans latest.json.".to_string())?;
        let version = raw_ver.trim().trim_start_matches(['v', 'V']).to_string();
        if SemVer::parse(&version).is_none() {
            return Err(format!("Version SemVer invalide : {raw_ver}"));
        }
        let tag_name = json
            .get("tag_name")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("v{version}"));
        let installer_url = inst
            .get("url")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "URL d'installateur manquante dans latest.json.".to_string())?
            .to_string();
        if !is_allowed_download_url(&installer_url, custom_api_url) {
            return Err(format!("URL d'installateur non autorisée : {installer_url}"));
        }
        let installer_name = inst
            .get("name")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("ChromanionSetup-{version}-x64.exe"));
        let _ = sanitize_installer_filename(&installer_name)?;
        let installer_size = inst.get("size").and_then(|v| v.as_u64());
        let expected_sha256 = inst
            .get("sha256")
            .and_then(|v| v.as_str())
            .and_then(normalize_sha256_hex);
        let release_url = json
            .get("release_url")
            .or_else(|| json.get("html_url"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(releases_page_url);
        let notes = truncate_notes(json.get("notes").and_then(|v| v.as_str()).unwrap_or(""));
        let published_at = json
            .get("published_at")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        return Ok(ReleaseInfo {
            version,
            tag_name,
            published_at,
            release_url,
            notes,
            installer_name,
            installer_url,
            installer_size,
            expected_sha256,
        });
    }

    // Format 2: GitHub Releases API `/releases/latest`
    if json.get("draft").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Err("La dernière release est encore en brouillon.".to_string());
    }
    let tag_name = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Champ tag_name absent dans la réponse GitHub Releases.".to_string())?
        .trim()
        .to_string();
    let version = tag_name.trim_start_matches(['v', 'V']).to_string();
    if SemVer::parse(&version).is_none() {
        return Err(format!("Tag de release non SemVer : {tag_name}"));
    }

    let assets = json
        .get("assets")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Aucun fichier (asset) trouvé dans la release GitHub.".to_string())?;

    // Prefer `ChromanionSetup-*-x64.exe`, fallback to any `*Setup*.exe` or `*.exe`.
    let chosen = assets
        .iter()
        .find(|a| {
            a.get("name")
                .and_then(|v| v.as_str())
                .map(|n| {
                    let l = n.to_ascii_lowercase();
                    l.starts_with("chromanionsetup-") && l.ends_with("-x64.exe")
                })
                .unwrap_or(false)
        })
        .or_else(|| {
            assets.iter().find(|a| {
                a.get("name")
                    .and_then(|v| v.as_str())
                    .map(|n| {
                        let l = n.to_ascii_lowercase();
                        l.contains("setup") && l.ends_with(".exe")
                    })
                    .unwrap_or(false)
            })
        })
        .or_else(|| {
            assets.iter().find(|a| {
                a.get("name")
                    .and_then(|v| v.as_str())
                    .map(|n| n.to_ascii_lowercase().ends_with(".exe"))
                    .unwrap_or(false)
            })
        })
        .ok_or_else(|| {
            format!("Aucun installateur Windows (.exe) trouvé dans la release {tag_name}.")
        })?;

    let installer_name = chosen
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Nom d'asset installateur manquant.".to_string())?
        .to_string();
    let _ = sanitize_installer_filename(&installer_name)?;

    let installer_url = chosen
        .get("browser_download_url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Lien browser_download_url manquant sur l'installateur.".to_string())?
        .to_string();
    if !is_allowed_download_url(&installer_url, custom_api_url) {
        return Err(format!("URL d'installateur non autorisée : {installer_url}"));
    }

    let installer_size = chosen.get("size").and_then(|v| v.as_u64());
    // GitHub Releases API natively includes `digest: "sha256:<hex>"` on assets.
    let expected_sha256 = chosen
        .get("digest")
        .and_then(|v| v.as_str())
        .and_then(|d| d.strip_prefix("sha256:").or(Some(d)))
        .and_then(normalize_sha256_hex);

    let release_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(releases_page_url);
    let published_at = json
        .get("published_at")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let notes = truncate_notes(json.get("body").and_then(|v| v.as_str()).unwrap_or(""));

    Ok(ReleaseInfo {
        version,
        tag_name,
        published_at,
        release_url,
        notes,
        installer_name,
        installer_url,
        installer_size,
        expected_sha256,
    })
}

fn find_asset_url(json: &Value, names: &[&str]) -> Option<String> {
    let assets = json.get("assets")?.as_array()?;
    for asset in assets {
        let name = asset.get("name")?.as_str()?;
        if names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            if let Some(url) = asset.get("browser_download_url").and_then(|v| v.as_str()) {
                return Some(url.to_string());
            }
        }
    }
    None
}

fn extract_sha256_from_latest_json(json: &Value) -> Option<String> {
    json.get("installer")
        .and_then(|i| i.get("sha256"))
        .and_then(|v| v.as_str())
        .and_then(normalize_sha256_hex)
}

/// Parses a standard `SHA256SUMS.txt` (`<hex>  <filename>` or `<hex> *<filename>`)
/// and returns the normalized lowercase SHA-256 hex digest matching `target_filename`.
pub fn parse_sha256sums_for_file(text: &str, target_filename: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let rest = trimmed[hash.len()..].trim();
        let fname = rest.trim_start_matches('*').trim();
        let basename = fname.rsplit(['/', '\\']).next().unwrap_or(fname);
        if basename.eq_ignore_ascii_case(target_filename) {
            if let Some(valid) = normalize_sha256_hex(hash) {
                return Some(valid);
            }
        }
    }
    None
}

fn normalize_sha256_hex(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_start_matches("sha256:").trim();
    if trimmed.len() == 64 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(trimmed.to_ascii_lowercase())
    } else {
        None
    }
}

fn sanitize_installer_filename(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || trimmed.contains(':')
        || !trimmed.to_ascii_lowercase().ends_with(".exe")
    {
        return Err(format!("Nom de fichier d'installateur invalide : {name}"));
    }
    Ok(trimmed.to_string())
}

/// Validates that an installer or checksum download URL points to a trusted GitHub HTTPS host
/// (or to the exact origin of `CHROMANION_UPDATER_API_URL` when explicitly overridden).
pub fn is_allowed_download_url(url: &str, custom_api_url: Option<&str>) -> bool {
    let trimmed = url.trim();
    if let Some((scheme, authority)) = split_url_origin(trimmed) {
        if scheme.eq_ignore_ascii_case("https") {
            let host = authority
                .split(':')
                .next()
                .unwrap_or(authority)
                .to_ascii_lowercase();
            if TRUSTED_GITHUB_HOSTS
                .iter()
                .any(|&h| host == h || host.ends_with(&format!(".{h}")))
            {
                return true;
            }
        }
        if let Some(api) = custom_api_url {
            if let Some((api_scheme, api_auth)) = split_url_origin(api.trim()) {
                if scheme.eq_ignore_ascii_case(api_scheme)
                    && authority.eq_ignore_ascii_case(api_auth)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn split_url_origin(url: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    Some((scheme, authority))
}

fn truncate_notes(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.chars().count() <= MAX_RELEASE_NOTES_CHARS {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(MAX_RELEASE_NOTES_CHARS).collect();
    out.push('…');
    out
}

fn build_http_agent(timeout_secs: u64) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(timeout_secs)))
        .user_agent(format!(
            "Chromanion/{} (Windows NT 10.0; Win64; x64)",
            current_app_version()
        ))
        .build()
        .new_agent()
}

fn fetch_small_text(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    let mut resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("Échec téléchargement {url} : {e}"))?;
    resp.body_mut()
        .read_to_string()
        .map_err(|e| format!("Erreur lecture {url} : {e}"))
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ============================================================================
// Pure-Rust FIPS 180-4 SHA-256 (zero extra Cargo dependencies)
// ============================================================================

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_bits: u64,
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_bits: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_bits = self.total_bits.wrapping_add((data.len() as u64).wrapping_mul(8));
        if self.buf_len > 0 {
            let need = 64 - self.buf_len;
            let take = need.min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let block: [u8; 64] = data[..64].try_into().unwrap();
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    pub fn finalize(mut self) -> [u8; 32] {
        let total_bits = self.total_bits;
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..64] {
                *b = 0;
            }
            let block = self.buf;
            self.compress(&block);
            self.buf_len = 0;
        }
        for b in &mut self.buf[self.buf_len..56] {
            *b = 0;
        }
        self.buf[56..64].copy_from_slice(&total_bits.to_be_bytes());
        let block = self.buf;
        self.compress(&block);

        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    pub fn finalize_hex(self) -> String {
        let digest = self.finalize();
        let mut s = String::with_capacity(64);
        for b in digest {
            use std::fmt::Write as _;
            let _ = write!(&mut s, "{b:02x}");
        }
        s
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }
}

pub fn compute_file_sha256(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("Ouverture impossible : {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Lecture impossible : {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize_hex())
}

pub fn verify_file_sha256(path: &Path, expected_hex: &str) -> Result<(), String> {
    let actual = compute_file_sha256(path)?;
    if actual.eq_ignore_ascii_case(expected_hex.trim()) {
        Ok(())
    } else {
        Err(format!(
            "Empreinte SHA-256 invalide pour {} (attendu {}, reçu {}).",
            path.display(),
            expected_hex.trim(),
            actual
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_ordering_handles_standard_and_prerelease() {
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.1.9", "0.1.10"));
        assert!(is_newer_version("0.2.0-rc.1", "0.2.0"));
        assert!(is_newer_version("0.2.0-beta.2", "0.2.0-beta.10"));
        assert!(!is_newer_version("0.1.5", "0.1.5"));
        assert!(!is_newer_version("0.2.0", "0.1.99"));
        assert!(!is_newer_version("0.2.0", "0.2.0-rc.1"));
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        let empty = Sha256::new().finalize_hex();
        assert_eq!(
            empty,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        let mut h = Sha256::new();
        h.update(b"abc");
        assert_eq!(
            h.finalize_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn parses_github_release_payload_and_sha256sums() {
        let payload = serde_json::json!({
            "tag_name": "v0.1.4",
            "html_url": "https://github.com/Seapalm-pro/chromanion/releases/tag/v0.1.4",
            "published_at": "2026-12-29T20:00:00Z",
            "body": "## Nouveautés\n- Self-updater",
            "draft": false,
            "assets": [
                {
                    "name": "ChromanionSetup-0.1.4-x64.exe",
                    "browser_download_url": "https://github.com/Seapalm-pro/chromanion/releases/download/v0.1.4/ChromanionSetup-0.1.4-x64.exe",
                    "size": 1234567,
                    "digest": "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
                },
                {
                    "name": "SHA256SUMS.txt",
                    "browser_download_url": "https://github.com/Seapalm-pro/chromanion/releases/download/v0.1.4/SHA256SUMS.txt",
                    "size": 120
                }
            ]
        });
        let rel = parse_release_payload(&payload, None).expect("should parse GitHub release");
        assert_eq!(rel.version, "0.1.4");
        assert_eq!(rel.installer_name, "ChromanionSetup-0.1.4-x64.exe");
        assert_eq!(
            rel.expected_sha256.as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );

        let sums = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  ChromanionPortable-0.1.4-x64.zip\n\
                    bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb *ChromanionSetup-0.1.4-x64.exe\n";
        assert_eq!(
            parse_sha256sums_for_file(sums, "ChromanionSetup-0.1.4-x64.exe").as_deref(),
            Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
        );
    }

    #[test]
    fn parses_latest_json_manifest_and_validates_url_policy() {
        let payload = serde_json::json!({
            "version": "0.1.9",
            "tag_name": "v0.1.9",
            "release_url": "https://github.com/Seapalm-pro/chromanion/releases/tag/v0.1.9",
            "notes": "Correctifs divers",
            "installer": {
                "name": "ChromanionSetup-0.1.9-x64.exe",
                "url": "http://127.0.0.1:45555/ChromanionSetup-0.1.9-x64.exe",
                "size": 9999,
                "sha256": "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
            }
        });
        // Rejected without matching custom API origin
        assert!(parse_release_payload(&payload, None).is_err());
        // Accepted with matching local test API origin
        let rel = parse_release_payload(&payload, Some("http://127.0.0.1:45555/latest.json"))
            .expect("should allow matching custom origin");
        assert_eq!(rel.version, "0.1.9");
        assert!(!is_allowed_download_url("https://evil.example.com/setup.exe", None));
        assert!(is_allowed_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset/foo.exe",
            None
        ));
    }

    #[test]
    fn detects_install_scope_and_builds_inno_args() {
        let user_exe = PathBuf::from(r"C:\Users\Alex\AppData\Local\Programs\Chromanion\chromanion-shell.exe");
        assert_eq!(detect_install_scope_for_path(&user_exe), InstallScope::CurrentUser);
        let args = build_inno_update_args(InstallScope::CurrentUser, Some(&user_exe));
        assert!(args.contains(&"/SILENT".to_string()));
        assert!(args.contains(&"/RELAUNCH".to_string()));
        assert!(args.contains(&"/CURRENTUSER".to_string()));
        assert!(args.iter().any(|a| a.starts_with("/DIR=")));

        let sys_exe = PathBuf::from(r"C:\Program Files\Chromanion\chromanion-shell.exe");
        assert_eq!(detect_install_scope_for_path(&sys_exe), InstallScope::AllUsers);

        let dev_exe = PathBuf::from(r"C:\Users\Alex\Documents\GitHub\chromanion\rust-shell\target\release\chromanion-shell.exe");
        assert_eq!(detect_install_scope_for_path(&dev_exe), InstallScope::Portable);
    }

    #[test]
    fn build_info_exposes_version_date_and_channel() {
        let info = current_build_info();
        assert!(!info.version.is_empty());
        assert!(!info.build_date.is_empty());
        assert!(info.build_date.contains('-'));
        assert!(!info.git_commit.is_empty());
        assert!(!info.os_version.is_empty());
        assert_eq!(detect_channel_for_version("0.2.0"), "Stable");
        assert_eq!(detect_channel_for_version("0.2.0-beta.1"), "Bêta");
        assert_eq!(detect_channel_for_version("0.2.0-rc.2"), "Release Candidate");
    }

    #[test]
    fn startup_auto_check_runs_once_per_session_respecting_cooldown_and_error_backoff() {
        let dir = std::env::temp_dir().join(format!(
            "chromanion-upd-unit-sched-{}",
            unix_now_secs()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let mut st = AppUpdaterState::load_for_version(&dir, "0.1.0");
        let t0 = 1_800_000_000u64;

        // Fresh profile (last_check_at == 0): must check immediately on startup.
        assert!(st.needs_auto_check_at(t0));

        // Restarted 30 seconds after a previous check: within 2-minute startup cooldown.
        st.meta.last_check_at = t0 - 30;
        assert!(!st.needs_auto_check_at(t0));

        // Restarted 10 minutes after a previous check (well under 6h): MUST check on fresh startup!
        st.meta.last_check_at = t0 - 600;
        assert!(st.needs_auto_check_at(t0));

        // Once this session has already succeeded, wait the full 6h interval.
        st.session_checked = true;
        st.meta.last_check_at = t0 - 600;
        assert!(!st.needs_auto_check_at(t0));
        assert!(st.needs_auto_check_at(t0 - 600 + AUTO_CHECK_INTERVAL_SECS));

        // After a transient error, back off for ERROR_RETRY_INTERVAL_SECS (15 min), not 6h.
        st.session_checked = false;
        st.last_error_at = Some(t0);
        assert!(!st.needs_auto_check_at(t0 + 60));
        assert!(st.needs_auto_check_at(t0 + ERROR_RETRY_INTERVAL_SECS));

        // Opening chromanion://about respects its short 60s cooldown.
        st.last_error_at = None;
        st.meta.last_check_at = t0 - 30;
        assert!(!st.needs_about_check_at(t0));
        assert!(st.needs_about_check_at(t0 + ABOUT_CHECK_COOLDOWN_SECS));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_restores_available_release_and_prunes_stale_release() {
        let dir = std::env::temp_dir().join(format!(
            "chromanion-upd-unit-load-{}",
            unix_now_secs()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let rel = ReleaseInfo {
            version: "0.2.0".to_string(),
            tag_name: "v0.2.0".to_string(),
            published_at: Some("2026-12-30T10:00:00Z".to_string()),
            release_url: "https://github.com/Seapalm-pro/chromanion/releases/tag/v0.2.0".to_string(),
            notes: "Notes".to_string(),
            installer_name: "ChromanionSetup-0.2.0-x64.exe".to_string(),
            installer_url: "https://github.com/Seapalm-pro/chromanion/releases/download/v0.2.0/ChromanionSetup-0.2.0-x64.exe".to_string(),
            installer_size: Some(1024),
            expected_sha256: None,
        };
        let meta = UpdaterMeta {
            last_check_at: 1_800_000_000,
            last_release: Some(rel),
            ..Default::default()
        };
        meta.save(&dir.join("updater.json")).unwrap();

        // Older current version -> restores UpdaterPhase::Available immediately.
        let restored = AppUpdaterState::load_for_version(&dir, "0.1.0");
        assert_eq!(restored.phase, UpdaterPhase::Available);
        assert_eq!(
            restored.available_release.as_ref().map(|r| r.version.as_str()),
            Some("0.2.0")
        );

        // Once updated to 0.2.0 -> stale last_release is cleared and phase stays Idle.
        let upgraded = AppUpdaterState::load_for_version(&dir, "0.2.0");
        assert_eq!(upgraded.phase, UpdaterPhase::Idle);
        assert!(upgraded.available_release.is_none());
        assert!(upgraded.meta.last_release.is_none());

        let _ = fs::remove_dir_all(&dir);
    }
}
