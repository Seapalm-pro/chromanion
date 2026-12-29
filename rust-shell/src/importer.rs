//! Direct browser data importer for Chromanion (Windows).
//!
//! Supports Google Chrome, Mozilla Firefox, Opera GX (plus Chromium siblings
//! Edge, Brave and Opera when detected, or any custom profile folder).
//!
//! Imports:
//! - Bookmarks (preserving folder names and mapping bookmarks bar / toolbar)
//! - Browsing history (preserving visit counts, titles and timestamps)
//! - Cookies (Firefox plaintext `cookies.sqlite` + Chromium DPAPI / AES-256-GCM `v10`/`v11`,
//!   with honest detection & reporting of Chrome 127+ `v20` App-Bound cookies)
//! - Open tabs (Chromium/Opera GX SNSS `Sessions/Session_*` + Firefox `recovery.jsonlz4`
//!   `mozLz40\0`, preserving pinned state and always opening as `Deferred` in Chromanion)
//! - Download history & optional default search engine

use crate::downloads::DownloadStatus;
use crate::places::DEFAULT_BOOKMARK_FOLDER;
use base64::Engine as _;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Microseconds between Windows/WebKit epoch (1601-01-01) and Unix epoch (1970-01-01).
const WEBKIT_EPOCH_OFFSET_US: i64 = 11_644_473_600_000_000;
const MAX_IMPORT_HISTORY: usize = 5_000;
const MAX_IMPORT_COOKIES: usize = 10_000;
const MAX_IMPORT_PASSWORDS: usize = 5_000;
const MAX_IMPORT_TABS: usize = 250;
const MAX_IMPORT_DOWNLOADS: usize = 200;
const MAX_MOZLZ4_OUTPUT: usize = 64 * 1024 * 1024;

static SNAPSHOT_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserKind {
    Chrome,
    Firefox,
    OperaGx,
    Edge,
    Brave,
    Opera,
}

impl BrowserKind {
    pub fn label(self) -> &'static str {
        match self {
            BrowserKind::Chrome => "Google Chrome",
            BrowserKind::Firefox => "Mozilla Firefox",
            BrowserKind::OperaGx => "Opera GX",
            BrowserKind::Edge => "Microsoft Edge",
            BrowserKind::Brave => "Brave",
            BrowserKind::Opera => "Opera",
        }
    }

    pub fn workspace_name(self) -> &'static str {
        match self {
            BrowserKind::Chrome => "Import Chrome",
            BrowserKind::Firefox => "Import Firefox",
            BrowserKind::OperaGx => "Import Opera GX",
            BrowserKind::Edge => "Import Edge",
            BrowserKind::Brave => "Import Brave",
            BrowserKind::Opera => "Import Opera",
        }
    }

    pub fn workspace_color(self) -> &'static str {
        match self {
            BrowserKind::Chrome => "blue",
            BrowserKind::Firefox => "orange",
            BrowserKind::OperaGx => "rose",
            BrowserKind::Edge => "cyan",
            BrowserKind::Brave => "amber",
            BrowserKind::Opera => "red",
        }
    }

    pub fn workspace_icon(self) -> &'static str {
        match self {
            BrowserKind::Chrome => "svg:globe",
            BrowserKind::Firefox => "svg:flame",
            BrowserKind::OperaGx => "svg:gamepad",
            BrowserKind::Edge => "svg:compass",
            BrowserKind::Brave => "svg:shield",
            BrowserKind::Opera => "svg:globe",
        }
    }

    pub fn is_firefox(self) -> bool {
        matches!(self, BrowserKind::Firefox)
    }

    fn id_prefix(self) -> &'static str {
        match self {
            BrowserKind::Chrome => "chrome",
            BrowserKind::Firefox => "firefox",
            BrowserKind::OperaGx => "opera_gx",
            BrowserKind::Edge => "edge",
            BrowserKind::Brave => "brave",
            BrowserKind::Opera => "opera",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedProfile {
    pub id: String,
    pub browser: BrowserKind,
    pub browser_label: String,
    pub profile_name: String,
    pub profile_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_state_path: Option<String>,
    pub has_bookmarks: bool,
    pub has_history: bool,
    pub has_cookies: bool,
    #[serde(default)]
    pub cookies_locked: bool,
    #[serde(default)]
    pub has_passwords: bool,
    #[serde(default)]
    pub passwords_locked: bool,
    pub has_open_tabs: bool,
    pub has_downloads: bool,
    pub has_search_engine: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportOptions {
    pub bookmarks: bool,
    pub history: bool,
    pub cookies: bool,
    #[serde(default)]
    pub passwords: bool,
    pub open_tabs: bool,
    #[serde(default = "default_true")]
    pub tabs_in_new_workspace: bool,
    #[serde(default)]
    pub downloads: bool,
    #[serde(default)]
    pub search_engine: bool,
}

fn default_true() -> bool {
    true
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            bookmarks: true,
            history: true,
            cookies: true,
            passwords: true,
            open_tabs: true,
            tabs_in_new_workspace: true,
            downloads: true,
            search_engine: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedBookmark {
    pub url: String,
    pub title: String,
    pub folder: String,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedHistoryEntry {
    pub url: String,
    pub title: String,
    pub visit_count: u32,
    pub last_visited_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CookieSameSite {
    None,
    Lax,
    Strict,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportedCookie {
    pub host: String,
    pub name: String,
    pub value: String,
    pub path: String,
    pub expires_unix_secs: Option<f64>,
    pub is_secure: bool,
    pub is_http_only: bool,
    pub same_site: CookieSameSite,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedTab {
    pub url: String,
    pub title: String,
    pub pinned: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedDownload {
    pub url: String,
    pub filename: String,
    pub file_path: String,
    pub mime_type: String,
    pub total_bytes: Option<u64>,
    pub status: DownloadStatus,
    pub started_at: u64,
    pub completed_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedPassword {
    pub url: String,
    pub title: String,
    pub username: String,
    pub password: String,
    pub notes: String,
    pub created_at_ms: u64,
    pub last_used_ms: Option<u64>,
}

#[derive(Debug, Clone, Default)]
pub struct ExtractedBrowserData {
    pub bookmarks: Vec<ImportedBookmark>,
    pub history: Vec<ImportedHistoryEntry>,
    pub cookies: Vec<ImportedCookie>,
    pub cookies_locked: bool,
    pub cookies_skipped_app_bound: usize,
    pub cookies_skipped_unreadable: usize,
    pub passwords: Vec<ImportedPassword>,
    pub passwords_locked: bool,
    pub passwords_skipped_app_bound: usize,
    pub passwords_skipped_unreadable: usize,
    pub never_save_domains: Vec<String>,
    pub open_tabs: Vec<ImportedTab>,
    pub downloads: Vec<ImportedDownload>,
    pub search_engine_template: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ImportReport {
    pub browser_label: String,
    pub profile_name: String,
    pub bookmarks_imported: usize,
    pub history_imported: usize,
    #[serde(default)]
    pub cookies_requested: bool,
    #[serde(default)]
    pub cookies_locked: bool,
    pub cookies_imported: usize,
    pub cookies_skipped_app_bound: usize,
    pub cookies_failed: usize,
    #[serde(default)]
    pub passwords_requested: bool,
    #[serde(default)]
    pub passwords_locked: bool,
    #[serde(default)]
    pub passwords_imported: usize,
    #[serde(default)]
    pub passwords_updated: usize,
    #[serde(default)]
    pub passwords_skipped_app_bound: usize,
    #[serde(default)]
    pub passwords_failed: usize,
    pub tabs_imported: usize,
    pub workspace_created: Option<String>,
    pub downloads_imported: usize,
    pub search_engine_updated: bool,
    pub warnings: Vec<String>,
}

impl ImportReport {
    pub fn summary_line(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.bookmarks_imported > 0 {
            parts.push(format!("{} favori(s)", self.bookmarks_imported));
        }
        if self.history_imported > 0 {
            parts.push(format!("{} historique", self.history_imported));
        }
        if self.cookies_imported > 0 {
            parts.push(format!("{} cookie(s)", self.cookies_imported));
        }
        if self.passwords_imported > 0 || self.passwords_updated > 0 {
            let total_pw = self.passwords_imported + self.passwords_updated;
            parts.push(format!("{total_pw} mot(s) de passe"));
        }
        if self.tabs_imported > 0 {
            parts.push(format!("{} onglet(s) différé(s)", self.tabs_imported));
        }
        if self.downloads_imported > 0 {
            parts.push(format!("{} téléchargement(s)", self.downloads_imported));
        }
        if self.search_engine_updated {
            parts.push("moteur de recherche".to_string());
        }
        if parts.is_empty() {
            format!(
                "Import {} ({}) terminé : aucune nouvelle donnée trouvée.",
                self.browser_label, self.profile_name
            )
        } else {
            format!(
                "Import {} ({}) terminé : {}.",
                self.browser_label,
                self.profile_name,
                parts.join(" · ")
            )
        }
    }
}

// =============================================================================
// 1. PROFILE DISCOVERY
// =============================================================================

/// Discovers installed Chrome, Firefox, Opera GX (and Edge, Brave, Opera)
/// profiles on the current Windows user account.
///
/// Honors optional `CHROMANION_IMPORT_LOCALAPPDATA` / `CHROMANION_IMPORT_APPDATA`
/// overrides for isolated automated testing.
pub fn discover_browser_profiles() -> Vec<DetectedProfile> {
    let local_appdata = std::env::var_os("CHROMANION_IMPORT_LOCALAPPDATA")
        .or_else(|| std::env::var_os("LOCALAPPDATA"))
        .map(PathBuf::from);
    let roaming_appdata = std::env::var_os("CHROMANION_IMPORT_APPDATA")
        .or_else(|| std::env::var_os("APPDATA"))
        .map(PathBuf::from);

    discover_browser_profiles_from_roots(local_appdata.as_deref(), roaming_appdata.as_deref())
}

pub fn discover_browser_profiles_from_roots(
    local_appdata: Option<&Path>,
    roaming_appdata: Option<&Path>,
) -> Vec<DetectedProfile> {
    let mut out = Vec::new();

    // 1. Google Chrome (primary)
    if let Some(local) = local_appdata {
        let chrome_root = local.join("Google").join("Chrome").join("User Data");
        out.extend(discover_chromium_user_data(BrowserKind::Chrome, &chrome_root));
    }

    // 2. Mozilla Firefox (primary)
    if let Some(roaming) = roaming_appdata {
        let ff_root = roaming.join("Mozilla").join("Firefox");
        out.extend(discover_firefox_profiles(&ff_root));
    }

    // 3. Opera GX (primary)
    if let Some(roaming) = roaming_appdata {
        let opera_gx_root = roaming.join("Opera Software").join("Opera GX Stable");
        out.extend(discover_opera_profiles(BrowserKind::OperaGx, &opera_gx_root));
    }

    // 4. Chromium siblings (Edge, Brave, Opera) if installed
    if let Some(local) = local_appdata {
        let edge_root = local.join("Microsoft").join("Edge").join("User Data");
        out.extend(discover_chromium_user_data(BrowserKind::Edge, &edge_root));

        let brave_root = local
            .join("BraveSoftware")
            .join("Brave-Browser")
            .join("User Data");
        out.extend(discover_chromium_user_data(BrowserKind::Brave, &brave_root));
    }
    if let Some(roaming) = roaming_appdata {
        let opera_root = roaming.join("Opera Software").join("Opera Stable");
        out.extend(discover_opera_profiles(BrowserKind::Opera, &opera_root));
    }

    out
}

/// Builds a `DetectedProfile` for a user-supplied custom profile directory.
pub fn inspect_custom_profile(
    browser: BrowserKind,
    profile_dir: &Path,
) -> Result<DetectedProfile, String> {
    if !profile_dir.is_dir() {
        return Err(format!(
            "Le dossier de profil est introuvable : {}",
            profile_dir.display()
        ));
    }

    if browser.is_firefox() {
        let name = profile_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Profil personnalisé")
            .to_string();
        let det = build_firefox_detected(profile_dir, &name);
        if !det.has_bookmarks
            && !det.has_history
            && !det.has_cookies
            && !det.has_passwords
            && !det.has_open_tabs
        {
            return Err(
                "Ce dossier ne semble pas contenir de données Firefox (places.sqlite, cookies.sqlite, logins.json ou session)."
                    .to_string(),
            );
        }
        Ok(det)
    } else {
        // Resolve Local State either inside profile_dir (Opera GX) or its parent (Chrome/Edge/Brave)
        let local_state = if profile_dir.join("Local State").is_file() {
            Some(profile_dir.join("Local State"))
        } else {
            profile_dir
                .parent()
                .map(|p| p.join("Local State"))
                .filter(|p| p.is_file())
        };
        let name = profile_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Profil personnalisé")
            .to_string();
        let det = build_chromium_detected(browser, profile_dir, &name, local_state.as_deref());
        if !det.has_bookmarks
            && !det.has_history
            && !det.has_cookies
            && !det.has_passwords
            && !det.has_open_tabs
        {
            return Err(
                "Ce dossier ne semble pas contenir de données Chromium/Opera (Bookmarks, History, Cookies, Login Data ou Sessions)."
                    .to_string(),
            );
        }
        Ok(det)
    }
}

fn discover_chromium_user_data(browser: BrowserKind, user_data_dir: &Path) -> Vec<DetectedProfile> {
    if !user_data_dir.is_dir() {
        return Vec::new();
    }

    let local_state_path = user_data_dir.join("Local State");
    let local_state_opt = local_state_path.is_file().then_some(local_state_path.clone());
    let mut profile_names: BTreeMap<String, String> = BTreeMap::new();

    if let Ok(raw) = fs::read_to_string(&local_state_path) {
        if let Ok(json) = serde_json::from_str::<Value>(&raw) {
            if let Some(cache) = json
                .get("profile")
                .and_then(|p| p.get("info_cache"))
                .and_then(|c| c.as_object())
            {
                for (dir_name, info) in cache {
                    let display = info
                        .get("name")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| {
                            info.get("shortcut_name")
                                .and_then(|v| v.as_str())
                                .filter(|s| !s.trim().is_empty())
                        })
                        .unwrap_or(dir_name.as_str());
                    profile_names.insert(dir_name.clone(), display.to_string());
                }
            }
        }
    }

    let mut candidate_dirs: Vec<(String, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    // Prioritize Default first, then Local State profiles, then directory scan fallback
    if user_data_dir.join("Default").is_dir() {
        let label = profile_names
            .get("Default")
            .cloned()
            .unwrap_or_else(|| "Default".to_string());
        candidate_dirs.push(("Default".to_string(), label));
        seen.insert("default".to_string());
    }

    for (dir_name, display) in &profile_names {
        let key = dir_name.to_ascii_lowercase();
        if seen.insert(key) && user_data_dir.join(dir_name).is_dir() {
            candidate_dirs.push((dir_name.clone(), display.clone()));
        }
    }

    if let Ok(entries) = fs::read_dir(user_data_dir) {
        let mut extra: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                if !e.path().is_dir() {
                    return None;
                }
                let name = e.file_name().to_string_lossy().to_string();
                if name == "Default" || name.starts_with("Profile ") {
                    Some(name)
                } else {
                    None
                }
            })
            .collect();
        extra.sort();
        for dir_name in extra {
            let key = dir_name.to_ascii_lowercase();
            if seen.insert(key) {
                candidate_dirs.push((dir_name.clone(), dir_name));
            }
        }
    }

    let mut profiles = Vec::new();
    for (dir_name, display) in candidate_dirs {
        let pdir = user_data_dir.join(&dir_name);
        let det = build_chromium_detected(browser, &pdir, &display, local_state_opt.as_deref());
        if det.has_bookmarks
            || det.has_history
            || det.has_cookies
            || det.has_passwords
            || det.has_open_tabs
        {
            profiles.push(det);
        }
    }
    profiles
}

fn discover_opera_profiles(browser: BrowserKind, root_dir: &Path) -> Vec<DetectedProfile> {
    if !root_dir.is_dir() {
        return Vec::new();
    }

    let mut profiles = Vec::new();
    let local_state = root_dir.join("Local State");
    let local_state_opt = local_state.is_file().then_some(local_state);

    // Opera GX / Opera normally store Bookmarks, History, Network\Cookies, Sessions directly in root_dir
    let main_profile = build_chromium_detected(
        browser,
        root_dir,
        "Profil principal",
        local_state_opt.as_deref(),
    );
    if main_profile.has_bookmarks
        || main_profile.has_history
        || main_profile.has_cookies
        || main_profile.has_passwords
        || main_profile.has_open_tabs
    {
        profiles.push(main_profile);
    }

    // Some Opera GX installs also use Default or _side_profiles/<id>
    let default_sub = root_dir.join("Default");
    if default_sub.is_dir() {
        let det = build_chromium_detected(
            browser,
            &default_sub,
            "Default",
            local_state_opt.as_deref(),
        );
        if det.has_bookmarks
            || det.has_history
            || det.has_cookies
            || det.has_passwords
            || det.has_open_tabs
        {
            profiles.push(det);
        }
    }

    let side_profiles = root_dir.join("_side_profiles");
    if let Ok(entries) = fs::read_dir(&side_profiles) {
        let mut dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for dir in dirs {
            let side_local_state = dir.join("Local State");
            let ls = if side_local_state.is_file() {
                Some(side_local_state)
            } else {
                local_state_opt.clone()
            };
            let folder_name = dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Profil")
                .to_string();
            let display = read_opera_side_profile_name(&dir).unwrap_or(folder_name);
            let det = build_chromium_detected(browser, &dir, &display, ls.as_deref());
            if det.has_bookmarks
                || det.has_history
                || det.has_cookies
                || det.has_passwords
                || det.has_open_tabs
            {
                profiles.push(det);
            }
        }
    }

    profiles
}

fn read_opera_side_profile_name(profile_dir: &Path) -> Option<String> {
    let raw = fs::read_to_string(profile_dir.join("Preferences")).ok()?;
    let json: Value = serde_json::from_str(&raw).ok()?;
    json.get("profile")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn build_chromium_detected(
    browser: BrowserKind,
    profile_dir: &Path,
    display_name: &str,
    local_state: Option<&Path>,
) -> DetectedProfile {
    let has_bookmarks = profile_dir.join("Bookmarks").is_file();
    let has_history = profile_dir.join("History").is_file();
    let cookies_path = find_chromium_cookies_path(profile_dir);
    let has_cookies = cookies_path.is_some();
    let cookies_locked = cookies_path
        .as_deref()
        .is_some_and(is_file_exclusively_locked);
    let login_paths = find_chromium_login_data_paths(profile_dir);
    let has_passwords = !login_paths.is_empty();
    let passwords_locked = has_passwords
        && login_paths
            .iter()
            .any(|p| is_file_exclusively_locked(p));
    let has_open_tabs = find_chromium_session_files(profile_dir)
        .first()
        .is_some();
    let has_downloads = has_history;
    let has_search_engine = profile_dir.join("Preferences").is_file();

    let id = format!(
        "{}:{}",
        browser.id_prefix(),
        profile_dir.to_string_lossy().to_ascii_lowercase()
    );

    DetectedProfile {
        id,
        browser,
        browser_label: browser.label().to_string(),
        profile_name: display_name.to_string(),
        profile_path: profile_dir.to_string_lossy().to_string(),
        local_state_path: local_state.map(|p| p.to_string_lossy().to_string()),
        has_bookmarks,
        has_history,
        has_cookies,
        cookies_locked,
        has_passwords,
        passwords_locked,
        has_open_tabs,
        has_downloads,
        has_search_engine,
    }
}

fn discover_firefox_profiles(firefox_root: &Path) -> Vec<DetectedProfile> {
    if !firefox_root.is_dir() {
        return Vec::new();
    }

    let mut found: Vec<(PathBuf, String, bool)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    // Parse profiles.ini
    let ini_path = firefox_root.join("profiles.ini");
    if let Ok(raw) = fs::read_to_string(&ini_path) {
        let mut cur_name: Option<String> = None;
        let mut cur_path: Option<String> = None;
        let mut cur_relative = true;
        let mut cur_default = false;
        let mut in_profile_section = false;

        let flush = |in_sec: bool,
                     name: &mut Option<String>,
                     path: &mut Option<String>,
                     rel: &mut bool,
                     is_def: &mut bool,
                     found: &mut Vec<(PathBuf, String, bool)>,
                     seen: &mut HashSet<String>| {
            if in_sec {
                if let Some(p_str) = path.take() {
                    let resolved = if *rel {
                        firefox_root.join(p_str.replace('/', std::path::MAIN_SEPARATOR_STR))
                    } else {
                        PathBuf::from(&p_str)
                    };
                    if resolved.is_dir() {
                        let key = resolved.to_string_lossy().to_ascii_lowercase();
                        if seen.insert(key) {
                            let label = name.take().unwrap_or_else(|| {
                                resolved
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("default")
                                    .to_string()
                            });
                            found.push((resolved, label, *is_def));
                        }
                    }
                }
            }
            *name = None;
            *path = None;
            *rel = true;
            *is_def = false;
        };

        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
                continue;
            }
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                flush(
                    in_profile_section,
                    &mut cur_name,
                    &mut cur_path,
                    &mut cur_relative,
                    &mut cur_default,
                    &mut found,
                    &mut seen,
                );
                let sec = &trimmed[1..trimmed.len() - 1];
                in_profile_section = sec.starts_with("Profile");
                continue;
            }
            if !in_profile_section {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                let key = k.trim();
                let val = v.trim();
                if key.eq_ignore_ascii_case("Name") {
                    cur_name = Some(val.to_string());
                } else if key.eq_ignore_ascii_case("Path") {
                    cur_path = Some(val.to_string());
                } else if key.eq_ignore_ascii_case("IsRelative") {
                    cur_relative = val != "0";
                } else if key.eq_ignore_ascii_case("Default") {
                    cur_default = val == "1";
                }
            }
        }
        flush(
            in_profile_section,
            &mut cur_name,
            &mut cur_path,
            &mut cur_relative,
            &mut cur_default,
            &mut found,
            &mut seen,
        );
    }

    // Fallback: scan Profiles/* directly in case profiles.ini is missing or partial
    let profiles_dir = firefox_root.join("Profiles");
    if let Ok(entries) = fs::read_dir(&profiles_dir) {
        let mut dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for dir in dirs {
            let key = dir.to_string_lossy().to_ascii_lowercase();
            if seen.insert(key) {
                let label = dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Profil Firefox")
                    .to_string();
                let is_def = label.contains("default-release");
                found.push((dir, label, is_def));
            }
        }
    }

    // Put default profile(s) first
    found.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));

    let mut out = Vec::new();
    for (dir, label, _) in found {
        let det = build_firefox_detected(&dir, &label);
        if det.has_bookmarks
            || det.has_history
            || det.has_cookies
            || det.has_passwords
            || det.has_open_tabs
        {
            out.push(det);
        }
    }
    out
}

fn build_firefox_detected(profile_dir: &Path, display_name: &str) -> DetectedProfile {
    let has_places = profile_dir.join("places.sqlite").is_file();
    let cookies_path = profile_dir.join("cookies.sqlite");
    let has_cookies = cookies_path.is_file();
    let cookies_locked = has_cookies && is_file_exclusively_locked(&cookies_path);
    let logins_path = profile_dir.join("logins.json");
    let key4_path = profile_dir.join("key4.db");
    let has_passwords = logins_path.is_file() && key4_path.is_file();
    let passwords_locked = has_passwords && is_file_exclusively_locked(&key4_path);
    let has_open_tabs = find_firefox_session_file(profile_dir).is_some();

    let id = format!(
        "firefox:{}",
        profile_dir.to_string_lossy().to_ascii_lowercase()
    );

    DetectedProfile {
        id,
        browser: BrowserKind::Firefox,
        browser_label: BrowserKind::Firefox.label().to_string(),
        profile_name: display_name.to_string(),
        profile_path: profile_dir.to_string_lossy().to_string(),
        local_state_path: None,
        has_bookmarks: has_places,
        has_history: has_places,
        has_cookies,
        cookies_locked,
        has_passwords,
        passwords_locked,
        has_open_tabs,
        has_downloads: has_places,
        has_search_engine: false,
    }
}

// =============================================================================
// 2. EXTRACTION ENTRYPOINT (SAFE TO RUN ON BACKGROUND THREAD)
// =============================================================================

pub fn extract_profile_data(
    profile: &DetectedProfile,
    options: &ImportOptions,
) -> ExtractedBrowserData {
    let mut data = ExtractedBrowserData::default();

    let profile_dir = Path::new(&profile.profile_path);
    if !profile_dir.is_dir() {
        data.warnings.push(format!(
            "Dossier de profil introuvable : {}",
            profile_dir.display()
        ));
        return data;
    }

    if profile.browser.is_firefox() {
        extract_firefox_profile(profile_dir, &profile.browser_label, options, &mut data);
    } else {
        let local_state = profile
            .local_state_path
            .as_deref()
            .map(PathBuf::from)
            .or_else(|| {
                let direct = profile_dir.join("Local State");
                if direct.is_file() {
                    Some(direct)
                } else {
                    profile_dir
                        .parent()
                        .map(|p| p.join("Local State"))
                        .filter(|p| p.is_file())
                }
            });
        extract_chromium_profile(
            profile_dir,
            local_state.as_deref(),
            &profile.browser_label,
            options,
            &mut data,
        );
    }

    data
}

// =============================================================================
// 3. CHROMIUM / CHROME / OPERA GX EXTRACTOR
// =============================================================================

fn extract_chromium_profile(
    profile_dir: &Path,
    local_state_path: Option<&Path>,
    browser_label: &str,
    options: &ImportOptions,
    out: &mut ExtractedBrowserData,
) {
    if options.bookmarks {
        let bm_path = profile_dir.join("Bookmarks");
        if bm_path.is_file() {
            match extract_chromium_bookmarks(&bm_path) {
                Ok(items) => out.bookmarks = items,
                Err(e) => out.warnings.push(format!("Favoris : {e}")),
            }
        }
    }

    if options.history || options.downloads {
        let hist_path = profile_dir.join("History");
        if hist_path.is_file() {
            match open_sqlite_snapshot(&hist_path) {
                Ok(snap) => {
                    if options.history {
                        match query_chromium_history(&snap.conn) {
                            Ok(items) => out.history = items,
                            Err(e) => out.warnings.push(format!("Historique : {e}")),
                        }
                    }
                    if options.downloads {
                        match query_chromium_downloads(&snap.conn) {
                            Ok(items) => out.downloads = items,
                            Err(e) => out.warnings.push(format!("Téléchargements : {e}")),
                        }
                    }
                }
                Err(e) => out.warnings.push(format!("Historique/Téléchargements : {e}")),
            }
        }
    }

    if options.cookies {
        if let Some(cookies_path) = find_chromium_cookies_path(profile_dir) {
            if is_file_exclusively_locked(&cookies_path) {
                out.cookies_locked = true;
                out.warnings.push(format!(
                    "Sessions/cookies non importés : {browser_label} est actuellement ouvert et verrouille sa base de cookies sous Windows. Fermez complètement {browser_label} (y compris dans la zone de notification), puis relancez l'import des cookies."
                ));
            } else {
                let mut key_error: Option<String> = None;
                let aes_key = match local_state_path {
                    Some(ls) => match load_chromium_dpapi_key(ls) {
                        Ok(k) => Some(k),
                        Err(e) => {
                            key_error = Some(e);
                            None
                        }
                    },
                    None => None,
                };
                match extract_chromium_cookies(&cookies_path, aes_key.as_deref()) {
                    Ok(res) => {
                        out.cookies = res.cookies;
                        out.cookies_skipped_app_bound = res.skipped_app_bound;
                        out.cookies_skipped_unreadable = res.skipped_unreadable;
                        if res.skipped_app_bound > 0 {
                            out.warnings.push(format!(
                                "{} cookie(s) protégé(s) par le chiffrement applicatif (App-Bound v20) n'ont pas pu être déchiffrés (restriction de sécurité Windows).",
                                res.skipped_app_bound
                            ));
                        }
                        if res.skipped_unreadable > 0 {
                            if let Some(err) = key_error {
                                out.warnings.push(format!(
                                    "{} cookie(s) chiffré(s) ignoré(s) : clé de déchiffrement inaccessible ({err}).",
                                    res.skipped_unreadable
                                ));
                            } else {
                                out.warnings.push(format!(
                                    "{} cookie(s) illisible(s) ou chiffré(s) avec une clé incompatible ont été ignorés.",
                                    res.skipped_unreadable
                                ));
                            }
                        }
                    }
                    Err(e) => {
                        if e.contains("verrouillé") {
                            out.cookies_locked = true;
                            out.warnings.push(format!(
                                "Sessions/cookies non importés : {browser_label} est actuellement ouvert et verrouille sa base de cookies sous Windows. Fermez complètement {browser_label} (y compris dans la zone de notification), puis relancez l'import des cookies."
                            ));
                        } else {
                            out.warnings.push(format!("Cookies : {e}"));
                        }
                    }
                }
            }
        }
    }

    if options.passwords {
        let login_paths = find_chromium_login_data_paths(profile_dir);
        if !login_paths.is_empty() {
            let mut key_error: Option<String> = None;
            let aes_key = match local_state_path {
                Some(ls) => match load_chromium_dpapi_key(ls) {
                    Ok(k) => Some(k),
                    Err(e) => {
                        key_error = Some(e);
                        None
                    }
                },
                None => None,
            };
            let mut seen_pw: HashSet<(String, String)> = HashSet::new();
            let mut seen_never: HashSet<String> = HashSet::new();
            let mut any_locked = false;

            for lp in &login_paths {
                if is_file_exclusively_locked(lp) {
                    any_locked = true;
                    continue;
                }
                match extract_chromium_passwords_db(lp, aes_key.as_deref()) {
                    Ok(res) => {
                        out.passwords_skipped_app_bound += res.skipped_app_bound;
                        out.passwords_skipped_unreadable += res.skipped_unreadable;
                        for pw in res.passwords {
                            let dedup = (
                                pw.url.to_ascii_lowercase(),
                                pw.username.to_ascii_lowercase(),
                            );
                            if seen_pw.insert(dedup) && out.passwords.len() < MAX_IMPORT_PASSWORDS {
                                out.passwords.push(pw);
                            }
                        }
                        for dom in res.never_save_domains {
                            if seen_never.insert(dom.clone()) {
                                out.never_save_domains.push(dom);
                            }
                        }
                    }
                    Err(e) => {
                        if e.contains("verrouillé") {
                            any_locked = true;
                        } else {
                            out.warnings.push(format!("Mots de passe : {e}"));
                        }
                    }
                }
            }

            if any_locked {
                out.passwords_locked = true;
                out.warnings.push(format!(
                    "Mots de passe partiellement ou non importés : {browser_label} verrouille sa base Login Data sous Windows. Fermez complètement {browser_label}, puis relancez l'import (ou exportez un fichier CSV depuis {browser_label})."
                ));
            }
            if out.passwords_skipped_app_bound > 0 {
                out.warnings.push(format!(
                    "{} mot(s) de passe protégé(s) par le chiffrement applicatif (App-Bound v20) n'ont pas pu être déchiffrés. Exportez un fichier CSV depuis {browser_label} et importez-le dans chromanion://passwords.",
                    out.passwords_skipped_app_bound
                ));
            }
            if out.passwords_skipped_unreadable > 0 {
                if let Some(err) = key_error {
                    out.warnings.push(format!(
                        "{} mot(s) de passe ignoré(s) : clé de déchiffrement inaccessible ({err}).",
                        out.passwords_skipped_unreadable
                    ));
                } else {
                    out.warnings.push(format!(
                        "{} mot(s) de passe illisible(s) ou chiffré(s) avec une clé incompatible ont été ignorés.",
                        out.passwords_skipped_unreadable
                    ));
                }
            }
        }
    }

    if options.open_tabs {
        match extract_chromium_open_tabs(profile_dir) {
            Ok(tabs) => out.open_tabs = tabs,
            Err(e) => out.warnings.push(format!("Onglets ouverts : {e}")),
        }
    }

    if options.search_engine {
        let prefs_path = profile_dir.join("Preferences");
        if prefs_path.is_file() {
            out.search_engine_template = extract_chromium_search_engine(&prefs_path);
        }
    }
}

fn find_chromium_cookies_path(profile_dir: &Path) -> Option<PathBuf> {
    let modern = profile_dir.join("Network").join("Cookies");
    if modern.is_file() {
        return Some(modern);
    }
    let legacy = profile_dir.join("Cookies");
    if legacy.is_file() {
        return Some(legacy);
    }
    None
}

fn find_chromium_login_data_paths(profile_dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for name in ["Login Data", "Login Data For Account"] {
        let p = profile_dir.join(name);
        if p.is_file() {
            out.push(p);
        }
    }
    out
}

#[derive(Default)]
struct ChromiumPasswordExtract {
    passwords: Vec<ImportedPassword>,
    never_save_domains: Vec<String>,
    skipped_app_bound: usize,
    skipped_unreadable: usize,
}

fn extract_chromium_passwords_db(
    db_path: &Path,
    aes_key: Option<&[u8]>,
) -> Result<ChromiumPasswordExtract, String> {
    let snap = open_sqlite_snapshot(db_path)?;
    let mut stmt = snap
        .conn
        .prepare(
            "SELECT origin_url, action_url, username_value, password_value, date_created, date_last_used, blacklisted_by_user \
             FROM logins \
             ORDER BY date_last_used DESC, date_created DESC \
             LIMIT ?1",
        )
        .map_err(|e| format!("requête SQLite Login Data invalide ({e})"))?;

    let rows = stmt
        .query_map([MAX_IMPORT_PASSWORDS as i64], |row| {
            Ok((
                row.get::<_, String>(0).unwrap_or_default(),
                row.get::<_, String>(1).unwrap_or_default(),
                row.get::<_, String>(2).unwrap_or_default(),
                row.get::<_, Vec<u8>>(3).unwrap_or_default(),
                row.get::<_, i64>(4).unwrap_or(0),
                row.get::<_, i64>(5).unwrap_or(0),
                row.get::<_, i64>(6).unwrap_or(0),
            ))
        })
        .map_err(|e| format!("lecture Login Data impossible ({e})"))?;

    let mut out = ChromiumPasswordExtract::default();
    let mut seen_never = HashSet::new();

    for item in rows.flatten() {
        let (origin_url, action_url, username, encrypted, date_created, date_last_used, blacklisted) =
            item;
        let raw_url = if !origin_url.trim().is_empty() {
            origin_url.trim()
        } else {
            action_url.trim()
        };
        if !is_importable_http_url(raw_url) {
            continue;
        }
        if blacklisted != 0 {
            if let Some(host) = extract_url_host(raw_url) {
                if seen_never.insert(host.clone()) {
                    out.never_save_domains.push(host);
                }
            }
            continue;
        }
        if encrypted.is_empty() {
            continue;
        }

        let password = if encrypted.starts_with(b"v20") {
            out.skipped_app_bound += 1;
            continue;
        } else if (encrypted.starts_with(b"v10") || encrypted.starts_with(b"v11"))
            && encrypted.len() >= 3 + 12 + 16
        {
            let Some(key) = aes_key else {
                out.skipped_unreadable += 1;
                continue;
            };
            let nonce = &encrypted[3..15];
            let ct_and_tag = &encrypted[15..];
            let tag_start = ct_and_tag.len() - 16;
            match win_crypto::aes_gcm_decrypt(
                key,
                nonce,
                &ct_and_tag[..tag_start],
                &ct_and_tag[tag_start..],
            )
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            {
                Some(pw) if !pw.is_empty() => pw,
                _ => {
                    out.skipped_unreadable += 1;
                    continue;
                }
            }
        } else {
            match win_crypto::dpapi_unprotect(&encrypted)
                .ok()
                .and_then(|b| String::from_utf8(b).ok())
            {
                Some(pw) if !pw.is_empty() => pw,
                _ => {
                    out.skipped_unreadable += 1;
                    continue;
                }
            }
        };

        let title = extract_url_host(raw_url).unwrap_or_else(|| raw_url.to_string());
        let created_at_ms = webkit_us_to_unix_ms(date_created);
        let last_used_ms = if date_last_used > 0 {
            Some(webkit_us_to_unix_ms(date_last_used))
        } else {
            None
        };
        out.passwords.push(ImportedPassword {
            url: raw_url.to_string(),
            title,
            username: username.trim().to_string(),
            password,
            notes: String::new(),
            created_at_ms,
            last_used_ms,
        });
    }

    Ok(out)
}

fn extract_url_host(url: &str) -> Option<String> {
    let rest = url
        .trim()
        .strip_prefix("https://")
        .or_else(|| url.trim().strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if host_port.starts_with('[') {
        host_port
            .find(']')
            .map(|i| &host_port[..=i])
            .unwrap_or(host_port)
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    };
    let clean = host.trim().to_ascii_lowercase();
    if clean.is_empty() {
        None
    } else {
        Some(clean)
    }
}

fn extract_chromium_bookmarks(path: &Path) -> Result<Vec<ImportedBookmark>, String> {
    let raw = read_file_shared_string(path)
        .map_err(|e| format!("impossible de lire Bookmarks ({e})"))?;
    let json: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("JSON Bookmarks invalide ({e})"))?;

    let mut out = Vec::new();
    let Some(roots) = json.get("roots").and_then(|r| r.as_object()) else {
        return Ok(out);
    };

    if let Some(bar) = roots.get("bookmark_bar") {
        walk_chromium_bookmark_node(bar, DEFAULT_BOOKMARK_FOLDER, true, &mut out);
    }
    if let Some(other) = roots.get("other") {
        walk_chromium_bookmark_node(other, "Autres favoris", true, &mut out);
    }
    if let Some(synced) = roots.get("synced") {
        walk_chromium_bookmark_node(synced, "Favoris mobiles", true, &mut out);
    }
    // Opera / Opera GX custom roots (Speed Dial, custom bookmark roots — skip trash!)
    if let Some(custom) = roots.get("custom_root").and_then(|c| c.as_object()) {
        for (key, node) in custom {
            let lower = key.to_ascii_lowercase();
            if lower.contains("trash") || lower.contains("deleted") {
                continue;
            }
            let root_folder = if lower.contains("speeddial") || lower.contains("speed_dial") {
                "Speed Dial"
            } else if lower.contains("userroot") {
                DEFAULT_BOOKMARK_FOLDER
            } else {
                "Favoris Opera"
            };
            walk_chromium_bookmark_node(node, root_folder, true, &mut out);
        }
    }

    Ok(out)
}

fn walk_chromium_bookmark_node(
    node: &Value,
    current_folder: &str,
    is_root: bool,
    out: &mut Vec<ImportedBookmark>,
) {
    let node_type = node.get("type").and_then(|t| t.as_str()).unwrap_or("");
    if node_type == "url" {
        let url = node
            .get("url")
            .and_then(|u| u.as_str())
            .unwrap_or("")
            .trim();
        if !is_importable_http_url(url) {
            return;
        }
        let title = node
            .get("name")
            .and_then(|n| n.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let created_at_ms = node
            .get("date_added")
            .and_then(|d| {
                d.as_str()
                    .and_then(|s| s.parse::<i64>().ok())
                    .or_else(|| d.as_i64())
            })
            .map(webkit_us_to_unix_ms)
            .filter(|&ms| ms > 0)
            .unwrap_or_else(now_ms);

        out.push(ImportedBookmark {
            url: url.to_string(),
            title,
            folder: current_folder.to_string(),
            created_at_ms,
        });
        return;
    }

    let next_folder = if is_root {
        current_folder.to_string()
    } else {
        let name = node
            .get("name")
            .and_then(|n| n.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        match name {
            Some(n) if current_folder == DEFAULT_BOOKMARK_FOLDER => n.to_string(),
            Some(n) => format!("{current_folder} / {n}"),
            None => current_folder.to_string(),
        }
    };

    if let Some(children) = node.get("children").and_then(|c| c.as_array()) {
        for child in children {
            walk_chromium_bookmark_node(child, &next_folder, false, out);
        }
    }
}

fn query_chromium_history(conn: &Connection) -> Result<Vec<ImportedHistoryEntry>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT url, COALESCE(title, ''), visit_count, last_visit_time \
             FROM urls \
             WHERE hidden = 0 AND visit_count > 0 \
             ORDER BY last_visit_time DESC \
             LIMIT ?1",
        )
        .map_err(|e| format!("table urls illisible ({e})"))?;

    let rows = stmt
        .query_map([MAX_IMPORT_HISTORY as i64], |row| {
            let url: String = row.get(0)?;
            let title: String = row.get(1)?;
            let visit_count: i64 = row.get(2)?;
            let last_visit_time: i64 = row.get(3)?;
            Ok((url, title, visit_count, last_visit_time))
        })
        .map_err(|e| format!("lecture urls échouée ({e})"))?;

    let mut out = Vec::new();
    for row in rows.flatten() {
        let (url, title, visit_count, last_visit_time) = row;
        let clean_url = url.trim();
        if !is_importable_http_url(clean_url) {
            continue;
        }
        let ts = webkit_us_to_unix_ms(last_visit_time);
        out.push(ImportedHistoryEntry {
            url: clean_url.to_string(),
            title: title.trim().to_string(),
            visit_count: visit_count.clamp(1, u32::MAX as i64) as u32,
            last_visited_ms: if ts > 0 { ts } else { now_ms() },
        });
    }
    Ok(out)
}

fn query_chromium_downloads(conn: &Connection) -> Result<Vec<ImportedDownload>, String> {
    let mut stmt = match conn.prepare(
        "SELECT d.target_path, d.tab_url, COALESCE(u.url, d.tab_url, ''), \
                d.total_bytes, d.state, d.start_time, d.end_time, COALESCE(d.mime_type, '') \
         FROM downloads d \
         LEFT JOIN downloads_url_chains u ON u.id = d.id AND u.chain_index = 0 \
         ORDER BY d.start_time DESC \
         LIMIT ?1",
    ) {
        Ok(s) => s,
        Err(_) => return Ok(Vec::new()),
    };

    let rows = stmt
        .query_map([MAX_IMPORT_DOWNLOADS as i64], |row| {
            let target_path: String = row.get(0)?;
            let tab_url: String = row.get(1)?;
            let chain_url: String = row.get(2)?;
            let total_bytes: i64 = row.get(3)?;
            let state: i64 = row.get(4)?;
            let start_time: i64 = row.get(5)?;
            let end_time: i64 = row.get(6)?;
            let mime_type: String = row.get(7)?;
            Ok((
                target_path,
                tab_url,
                chain_url,
                total_bytes,
                state,
                start_time,
                end_time,
                mime_type,
            ))
        })
        .map_err(|e| format!("lecture downloads échouée ({e})"))?;

    let mut out = Vec::new();
    for row in rows.flatten() {
        let (target_path, tab_url, chain_url, total_bytes, state, start_time, end_time, mime_type) =
            row;
        let url = if !chain_url.trim().is_empty() {
            chain_url.trim().to_string()
        } else {
            tab_url.trim().to_string()
        };
        if !is_importable_http_url(&url) || target_path.trim().is_empty() {
            continue;
        }
        let filename = Path::new(&target_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("téléchargement")
            .to_string();
        // Chromium download states: 1 = COMPLETE, 2 = CANCELLED, 3 = INTERRUPTED
        let status = match state {
            1 => DownloadStatus::Completed,
            2 => DownloadStatus::Canceled,
            _ => DownloadStatus::Interrupted,
        };
        let started_at = webkit_us_to_unix_secs(start_time);
        let completed_at = if end_time > 0 && status == DownloadStatus::Completed {
            Some(webkit_us_to_unix_secs(end_time))
        } else {
            None
        };
        out.push(ImportedDownload {
            url,
            filename,
            file_path: target_path,
            mime_type,
            total_bytes: (total_bytes > 0).then_some(total_bytes as u64),
            status,
            started_at,
            completed_at,
        });
    }
    Ok(out)
}

struct ChromiumCookieExtraction {
    cookies: Vec<ImportedCookie>,
    skipped_app_bound: usize,
    skipped_unreadable: usize,
}

fn load_chromium_dpapi_key(local_state_path: &Path) -> Result<Vec<u8>, String> {
    let raw = read_file_shared_string(local_state_path)
        .map_err(|e| format!("Local State illisible ({e})"))?;
    let json: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Local State JSON invalide ({e})"))?;
    let enc_b64 = json
        .get("os_crypt")
        .and_then(|o| o.get("encrypted_key"))
        .and_then(|k| k.as_str())
        .ok_or_else(|| "os_crypt.encrypted_key absent de Local State".to_string())?;
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(enc_b64.trim())
        .map_err(|e| format!("base64 encrypted_key invalide ({e})"))?;
    let dpapi_blob = decoded
        .strip_prefix(b"DPAPI")
        .ok_or_else(|| "préfixe DPAPI manquant dans encrypted_key".to_string())?;
    win_crypto::dpapi_unprotect(dpapi_blob)
}

fn extract_chromium_cookies(
    cookies_path: &Path,
    aes_key: Option<&[u8]>,
) -> Result<ChromiumCookieExtraction, String> {
    let snap = open_sqlite_snapshot(cookies_path)?;

    // Check DB schema meta version (Chromium >= 24 prepends SHA256(host_key) to decrypted cookie value)
    let db_version: i64 = snap
        .conn
        .query_row("SELECT value FROM meta WHERE key = 'version'", [], |row| {
            let v: rusqlite::types::Value = row.get(0)?;
            Ok(match v {
                rusqlite::types::Value::Integer(i) => i,
                rusqlite::types::Value::Text(s) => s.parse::<i64>().unwrap_or(0),
                _ => 0,
            })
        })
        .unwrap_or(0);

    // Check if the Chromium table supports CHIPS partitioned cookies (`top_frame_site_key`)
    let has_top_frame_site_key = sqlite_table_has_column(&snap.conn, "cookies", "top_frame_site_key");

    let now_secs = now_unix_secs_f64();
    let now_webkit_us = (now_secs as i64)
        .saturating_mul(1_000_000)
        .saturating_add(WEBKIT_EPOCH_OFFSET_US);

    // Filter out expired cookies and third-party partitioned CHIPS cookies directly in SQL
    // so they neither consume MAX_IMPORT_COOKIES nor overwrite first-party session cookies.
    let sql = if has_top_frame_site_key {
        "SELECT host_key, name, COALESCE(value, ''), encrypted_value, \
                COALESCE(path, '/'), expires_utc, is_secure, is_httponly, samesite, has_expires \
         FROM cookies \
         WHERE (has_expires = 0 OR expires_utc = 0 OR expires_utc > ?1) \
           AND COALESCE(top_frame_site_key, '') = '' \
         ORDER BY last_access_utc DESC \
         LIMIT ?2"
    } else {
        "SELECT host_key, name, COALESCE(value, ''), encrypted_value, \
                COALESCE(path, '/'), expires_utc, is_secure, is_httponly, samesite, has_expires \
         FROM cookies \
         WHERE (has_expires = 0 OR expires_utc = 0 OR expires_utc > ?1) \
         ORDER BY last_access_utc DESC \
         LIMIT ?2"
    };

    let mut stmt = snap
        .conn
        .prepare(sql)
        .map_err(|e| format!("table cookies illisible ({e})"))?;

    let mut result = ChromiumCookieExtraction {
        cookies: Vec::new(),
        skipped_app_bound: 0,
        skipped_unreadable: 0,
    };
    let mut seen_keys: HashSet<(String, String, String)> = HashSet::new();

    let rows = stmt
        .query_map(
            rusqlite::params![now_webkit_us, MAX_IMPORT_COOKIES as i64],
            |row| {
                let host: String = row.get(0)?;
                let name: String = row.get(1)?;
                let value: String = row.get(2)?;
                let encrypted: Vec<u8> = row.get(3).unwrap_or_default();
                let path: String = row.get(4)?;
                let expires_utc: i64 = row.get(5)?;
                let is_secure: i64 = row.get(6)?;
                let is_httponly: i64 = row.get(7)?;
                let samesite: i64 = row.get(8)?;
                let has_expires: i64 = row.get(9)?;
                Ok((
                    host,
                    name,
                    value,
                    encrypted,
                    path,
                    expires_utc,
                    is_secure,
                    is_httponly,
                    samesite,
                    has_expires,
                ))
            },
        )
        .map_err(|e| format!("lecture cookies échouée ({e})"))?;

    for row in rows.flatten() {
        let (
            host,
            name,
            plain_value,
            encrypted,
            path,
            expires_utc,
            is_secure,
            is_httponly,
            samesite,
            has_expires,
        ) = row;

        let host_clean = host.trim();
        let name_clean = name.trim();
        if host_clean.is_empty() || name_clean.is_empty() {
            continue;
        }
        let norm_path = if path.trim().is_empty() {
            "/".to_string()
        } else {
            path
        };

        let expires_unix_secs = if has_expires != 0 && expires_utc > 0 {
            let secs = webkit_us_to_unix_secs_f64(expires_utc);
            if secs <= now_secs {
                continue; // skip expired cookies
            }
            Some(secs)
        } else {
            None
        };

        // Keep the most recently accessed cookie for each (host, name, path) so older
        // duplicates never overwrite fresher sessions during WebView2 AddOrUpdateCookie.
        let dedup_key = (
            host_clean.to_ascii_lowercase(),
            name_clean.to_string(),
            norm_path.clone(),
        );
        if !seen_keys.insert(dedup_key) {
            continue;
        }

        let resolved_value = if !plain_value.is_empty() {
            plain_value
        } else if encrypted.is_empty() {
            String::new()
        } else if encrypted.starts_with(b"v20") {
            // Chrome 127+ App-Bound Encryption — never attempt to bypass OS elevation security
            result.skipped_app_bound += 1;
            continue;
        } else if encrypted.starts_with(b"v10") || encrypted.starts_with(b"v11") {
            let Some(key) = aes_key else {
                result.skipped_unreadable += 1;
                continue;
            };
            match decrypt_chromium_v10_cookie(key, &encrypted, host_clean, db_version) {
                Ok(val) => val,
                Err(_) => {
                    result.skipped_unreadable += 1;
                    continue;
                }
            }
        } else {
            // Legacy Chromium DPAPI-only cookie value
            match win_crypto::dpapi_unprotect(&encrypted)
                .ok()
                .and_then(|bytes| String::from_utf8(bytes).ok())
            {
                Some(val) => val,
                None => {
                    result.skipped_unreadable += 1;
                    continue;
                }
            }
        };

        // Chromium samesite: -1 unspecified (treat as Lax), 0 None, 1 Lax, 2 Strict
        let same_site = match samesite {
            0 => CookieSameSite::None,
            2 => CookieSameSite::Strict,
            _ => CookieSameSite::Lax,
        };

        result.cookies.push(ImportedCookie {
            host: host_clean.to_string(),
            name: name_clean.to_string(),
            value: resolved_value,
            path: norm_path,
            expires_unix_secs,
            is_secure: is_secure != 0,
            is_http_only: is_httponly != 0,
            same_site,
        });
    }

    Ok(result)
}

fn decrypt_chromium_v10_cookie(
    key: &[u8],
    encrypted: &[u8],
    host_key: &str,
    db_version: i64,
) -> Result<String, String> {
    // Format: "v10" (3 bytes) + nonce (12 bytes) + ciphertext + tag (16 bytes)
    if encrypted.len() < 3 + 12 + 16 {
        return Err("cookie v10 tronqué".to_string());
    }
    let nonce = &encrypted[3..15];
    let ct_and_tag = &encrypted[15..];
    let tag_start = ct_and_tag.len() - 16;
    let ciphertext = &ct_and_tag[..tag_start];
    let tag = &ct_and_tag[tag_start..];

    let plaintext = win_crypto::aes_gcm_decrypt(key, nonce, ciphertext, tag)?;

    // Chromium DB version >= 24 prepends 32-byte SHA-256(host_key) to the cookie value
    let value_bytes = if db_version >= 24 && plaintext.len() >= 32 {
        if let Ok(expected_hash) = win_crypto::sha256(host_key.as_bytes()) {
            if plaintext[..32] == expected_hash[..] {
                &plaintext[32..]
            } else {
                &plaintext[..]
            }
        } else {
            &plaintext[..]
        }
    } else {
        &plaintext[..]
    };

    String::from_utf8(value_bytes.to_vec())
        .map_err(|_| "valeur de cookie non UTF-8".to_string())
}

fn find_chromium_session_files(profile_dir: &Path) -> Vec<PathBuf> {
    let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    let sessions_dir = profile_dir.join("Sessions");
    if let Ok(entries) = fs::read_dir(&sessions_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("Session_") {
                let mtime = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(UNIX_EPOCH);
                candidates.push((mtime, path));
            }
        }
    }
    // Sort newest first
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));

    let mut out: Vec<PathBuf> = candidates.into_iter().map(|(_, p)| p).collect();
    for legacy in ["Current Session", "Last Session"] {
        let p = profile_dir.join(legacy);
        if p.is_file() {
            out.push(p);
        }
    }
    out
}

fn extract_chromium_open_tabs(profile_dir: &Path) -> Result<Vec<ImportedTab>, String> {
    let files = find_chromium_session_files(profile_dir);
    for file in files {
        let Ok(bytes) = read_file_shared_bytes(&file) else {
            continue;
        };
        let tabs = parse_snss_session(&bytes);
        if !tabs.is_empty() {
            return Ok(tabs);
        }
    }
    Ok(Vec::new())
}

/// Parses a Chromium / Opera GX SNSS binary session file (`Sessions/Session_*`).
pub fn parse_snss_session(bytes: &[u8]) -> Vec<ImportedTab> {
    if bytes.len() < 8 || &bytes[0..4] != b"SNSS" {
        return Vec::new();
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if version != 1 && version != 3 {
        return Vec::new();
    }

    #[derive(Default)]
    struct SnssTab {
        window_id: Option<i32>,
        index_in_window: i32,
        selected_nav: Option<i32>,
        pinned: bool,
        closed: bool,
        navigations: BTreeMap<i32, (String, String)>,
    }

    let mut tabs: HashMap<i32, SnssTab> = HashMap::new();
    let mut closed_windows: HashSet<i32> = HashSet::new();

    let mut pos = 8usize;
    while pos + 2 <= bytes.len() {
        let size = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]) as usize;
        pos += 2;
        if size == 0 || pos + size > bytes.len() {
            break;
        }
        let cmd_id = bytes[pos];
        let payload = &bytes[pos + 1..pos + size];
        pos += size;

        match cmd_id {
            // kCommandSetTabWindow: window_id (i32), tab_id (i32)
            0 if payload.len() >= 8 => {
                let window_id = read_i32_le(payload, 0);
                let tab_id = read_i32_le(payload, 4);
                let entry = tabs.entry(tab_id).or_default();
                entry.window_id = Some(window_id);
                entry.closed = false;
            }
            // kCommandSetTabIndexInWindow: tab_id (i32), index (i32)
            2 if payload.len() >= 8 => {
                let tab_id = read_i32_le(payload, 0);
                let index = read_i32_le(payload, 4);
                tabs.entry(tab_id).or_default().index_in_window = index;
            }
            // kCommandUpdateTabNavigation: Pickle(tab_id, index, url, title, ...)
            6 => {
                if let Some((tab_id, nav_idx, url, title)) = parse_snss_navigation_pickle(payload) {
                    let entry = tabs.entry(tab_id).or_default();
                    entry.navigations.insert(nav_idx, (url, title));
                }
            }
            // kCommandSetSelectedNavigationIndex: tab_id (i32), index (i32)
            7 if payload.len() >= 8 => {
                let tab_id = read_i32_le(payload, 0);
                let index = read_i32_le(payload, 4);
                tabs.entry(tab_id).or_default().selected_nav = Some(index);
            }
            // kCommandSetPinnedState: tab_id (i32), pinned (u8)
            12 if payload.len() >= 5 => {
                let tab_id = read_i32_le(payload, 0);
                let pinned = payload[4] != 0;
                tabs.entry(tab_id).or_default().pinned = pinned;
            }
            // kCommandTabClosed: tab_id (i32), close_time (i64)
            16 if payload.len() >= 4 => {
                let tab_id = read_i32_le(payload, 0);
                tabs.entry(tab_id).or_default().closed = true;
            }
            // kCommandWindowClosed: window_id (i32), close_time (i64)
            17 if payload.len() >= 4 => {
                let window_id = read_i32_le(payload, 0);
                closed_windows.insert(window_id);
            }
            _ => {}
        }
    }

    let mut ordered: Vec<(i32, i32, i32, ImportedTab)> = Vec::new();
    for (tab_id, t) in tabs {
        if t.closed {
            continue;
        }
        if let Some(wid) = t.window_id {
            if closed_windows.contains(&wid) {
                continue;
            }
        }
        let nav = t
            .selected_nav
            .and_then(|idx| t.navigations.get(&idx))
            .or_else(|| t.navigations.values().next_back());
        let Some((url, title)) = nav else {
            continue;
        };
        if !is_importable_http_url(url) {
            continue;
        }
        ordered.push((
            t.window_id.unwrap_or(0),
            t.index_in_window,
            tab_id,
            ImportedTab {
                url: url.clone(),
                title: title.clone(),
                pinned: t.pinned,
            },
        ));
    }

    ordered.sort_by_key(|(wid, idx, tid, _)| (*wid, *idx, *tid));

    let mut seen_urls: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for (_, _, _, tab) in ordered {
        if out.len() >= MAX_IMPORT_TABS {
            break;
        }
        let key = tab.url.to_ascii_lowercase();
        if seen_urls.insert(key) {
            out.push(tab);
        }
    }
    out
}

fn parse_snss_navigation_pickle(payload: &[u8]) -> Option<(i32, i32, String, String)> {
    // Chromium base::Pickle starts with 4-byte payload_size
    if payload.len() < 4 + 8 {
        return None;
    }
    let pickle_size = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
    let end = (4 + pickle_size).min(payload.len());
    let data = &payload[4..end];
    let mut cur = 0usize;

    if cur + 8 > data.len() {
        return None;
    }
    let tab_id = read_i32_le(data, cur);
    cur += 4;
    let nav_index = read_i32_le(data, cur);
    cur += 4;

    // virtual_url: Pickle UTF-8 string (u32 byte length, bytes, padded to 4-byte boundary)
    if cur + 4 > data.len() {
        return None;
    }
    let url_len = read_u32_le(data, cur) as usize;
    cur += 4;
    if url_len > 32_768 || cur + url_len > data.len() {
        return None;
    }
    let url = String::from_utf8_lossy(&data[cur..cur + url_len])
        .trim()
        .to_string();
    cur += align4(url_len);

    // title: Pickle UTF-16LE string16 (u32 char count, char_count * 2 bytes, padded to 4)
    let title = if cur + 4 <= data.len() {
        let char_count = read_u32_le(data, cur) as usize;
        cur += 4;
        let byte_len = char_count.saturating_mul(2);
        if char_count <= 4_096 && cur + byte_len <= data.len() {
            let utf16: Vec<u16> = data[cur..cur + byte_len]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&utf16).trim().to_string()
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    Some((tab_id, nav_index, url, title))
}

fn extract_chromium_search_engine(prefs_path: &Path) -> Option<String> {
    let raw = read_file_shared_string(prefs_path).ok()?;
    let json: Value = serde_json::from_str(&raw).ok()?;
    let url = json
        .get("default_search_provider_data")
        .and_then(|d| d.get("template_url_data"))
        .and_then(|t| t.get("url"))
        .and_then(|u| u.as_str())?
        .trim();

    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return None;
    }
    if url.contains("{searchTerms}") {
        // Normalize Chromium search template to Chromanion's `{}` placeholder
        let mut cleaned = url.replace("{searchTerms}", "{}");
        // Strip optional Chromium template macros like `{google:RLZ}` or `{inputEncoding}`
        cleaned = strip_chromium_search_macros(&cleaned);
        if cleaned.contains("{}") {
            return Some(cleaned);
        }
    }
    None
}

fn strip_chromium_search_macros(template: &str) -> String {
    let mut out = String::with_capacity(template.len());
    let bytes = template.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'}' {
                out.push_str("{}");
                i += 2;
                continue;
            }
            if let Some(close_rel) = template[i + 1..].find('}') {
                i = i + 1 + close_rel + 1;
                continue;
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    // Remove leftover empty query parameters like `&ie=` or `?&`
    out.replace("?&", "?").replace("&&", "&")
}

// =============================================================================
// 4. MOZILLA FIREFOX EXTRACTOR
// =============================================================================

fn extract_firefox_profile(
    profile_dir: &Path,
    browser_label: &str,
    options: &ImportOptions,
    out: &mut ExtractedBrowserData,
) {
    if options.bookmarks || options.history || options.downloads {
        let places_path = profile_dir.join("places.sqlite");
        if places_path.is_file() {
            match open_sqlite_snapshot(&places_path) {
                Ok(snap) => {
                    if options.bookmarks {
                        match query_firefox_bookmarks(&snap.conn) {
                            Ok(items) => out.bookmarks = items,
                            Err(e) => out.warnings.push(format!("Favoris Firefox : {e}")),
                        }
                    }
                    if options.history {
                        match query_firefox_history(&snap.conn) {
                            Ok(items) => out.history = items,
                            Err(e) => out.warnings.push(format!("Historique Firefox : {e}")),
                        }
                    }
                    if options.downloads {
                        match query_firefox_downloads(&snap.conn) {
                            Ok(items) => out.downloads = items,
                            Err(e) => out.warnings.push(format!("Téléchargements Firefox : {e}")),
                        }
                    }
                }
                Err(e) => out
                    .warnings
                    .push(format!("Base Firefox places.sqlite : {e}")),
            }
        }
    }

    if options.cookies {
        let cookies_path = profile_dir.join("cookies.sqlite");
        if cookies_path.is_file() {
            if is_file_exclusively_locked(&cookies_path) {
                out.cookies_locked = true;
                out.warnings.push(format!(
                    "Sessions/cookies non importés : {browser_label} est actuellement ouvert et verrouille sa base de cookies. Fermez complètement {browser_label}, puis relancez l'import des cookies."
                ));
            } else {
                match extract_firefox_cookies(&cookies_path) {
                    Ok(items) => out.cookies = items,
                    Err(e) => {
                        if e.contains("verrouillé") {
                            out.cookies_locked = true;
                        }
                        out.warnings.push(format!("Cookies Firefox : {e}"));
                    }
                }
            }
        }
    }

    if options.passwords {
        let logins_path = profile_dir.join("logins.json");
        let key4_path = profile_dir.join("key4.db");
        if logins_path.is_file() && key4_path.is_file() {
            if is_file_exclusively_locked(&key4_path) {
                out.passwords_locked = true;
                out.warnings.push(format!(
                    "Mots de passe non importés : {browser_label} verrouille key4.db. Fermez complètement {browser_label}, puis relancez l'import."
                ));
            } else {
                match extract_firefox_passwords(&key4_path, &logins_path) {
                    Ok(res) => {
                        out.passwords = res.passwords;
                        out.passwords_skipped_unreadable = res.skipped_unreadable;
                        out.never_save_domains = res.never_save_domains;
                        if let Some(w) = res.warning {
                            out.warnings.push(w);
                        }
                    }
                    Err(e) => {
                        if e.contains("verrouillé") {
                            out.passwords_locked = true;
                        }
                        out.warnings.push(format!("Mots de passe Firefox : {e}"));
                    }
                }
            }
        }
    }

    if options.open_tabs {
        if let Some(session_path) = find_firefox_session_file(profile_dir) {
            match extract_firefox_open_tabs(&session_path) {
                Ok(tabs) => out.open_tabs = tabs,
                Err(e) => out.warnings.push(format!("Onglets Firefox : {e}")),
            }
        }
    }
}

#[derive(Default)]
struct FirefoxPasswordExtract {
    passwords: Vec<ImportedPassword>,
    never_save_domains: Vec<String>,
    skipped_unreadable: usize,
    warning: Option<String>,
}

fn extract_firefox_passwords(
    key4_path: &Path,
    logins_path: &Path,
) -> Result<FirefoxPasswordExtract, String> {
    let raw_json = read_file_shared_string(logins_path)
        .map_err(|e| format!("impossible de lire logins.json ({e})"))?;
    let json: Value = serde_json::from_str(&raw_json)
        .map_err(|e| format!("logins.json invalide ({e})"))?;

    let mut out = FirefoxPasswordExtract::default();
    if let Some(disabled) = json.get("disabledHosts").and_then(Value::as_array) {
        let mut seen = HashSet::new();
        for h in disabled {
            if let Some(s) = h.as_str() {
                if let Some(host) = extract_url_host(s) {
                    if seen.insert(host.clone()) {
                        out.never_save_domains.push(host);
                    }
                }
            }
        }
    }

    let logins_arr = json
        .get("logins")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if logins_arr.is_empty() {
        return Ok(out);
    }

    let snap = open_sqlite_snapshot(key4_path)?;
    let (global_salt, check_blob): (Vec<u8>, Vec<u8>) = snap
        .conn
        .query_row(
            "SELECT item1, item2 FROM metadata WHERE id = 'password' LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|e| format!("métadonnées key4.db illisibles ({e})"))?;

    // Verify empty Primary Password (standard default Firefox profile)
    let check_plain = decrypt_firefox_nss_pbe(&global_salt, b"", &check_blob).unwrap_or_default();
    if check_plain != b"password-check" {
        out.skipped_unreadable = logins_arr.len();
        out.warning = Some(
            "Mot de passe principal Firefox actif : déchiffrement direct impossible sans ce mot de passe. Exportez vos mots de passe en CSV depuis Firefox et importez le fichier dans chromanion://passwords."
                .to_string(),
        );
        return Ok(out);
    }

    // Extract the 24-byte 3DES master key from nssPrivate
    const CKA_ID_PRIMARY: &[u8] = &[
        0xf8, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x01,
    ];
    let mut stmt = snap
        .conn
        .prepare("SELECT a11, a102 FROM nssPrivate WHERE a11 IS NOT NULL")
        .map_err(|e| format!("table nssPrivate illisible ({e})"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, Vec<u8>>(0).unwrap_or_default(),
                row.get::<_, Vec<u8>>(1).unwrap_or_default(),
            ))
        })
        .map_err(|e| format!("lecture nssPrivate impossible ({e})"))?;

    let mut fallback_key: Option<Vec<u8>> = None;
    let mut primary_key: Option<Vec<u8>> = None;
    for (a11, a102) in rows.flatten() {
        if let Ok(decrypted) = decrypt_firefox_nss_pbe(&global_salt, b"", &a11) {
            if decrypted.len() >= 24 {
                let k24 = decrypted[..24].to_vec();
                if a102 == CKA_ID_PRIMARY {
                    primary_key = Some(k24);
                    break;
                }
                if fallback_key.is_none() {
                    fallback_key = Some(k24);
                }
            }
        }
    }
    let Some(des3_key) = primary_key.or(fallback_key) else {
        out.skipped_unreadable = logins_arr.len();
        out.warning = Some("Clé de déchiffrement NSS introuvable dans key4.db.".to_string());
        return Ok(out);
    };

    for entry in logins_arr.iter().take(MAX_IMPORT_PASSWORDS) {
        let raw_url = entry
            .get("hostname")
            .and_then(Value::as_str)
            .or_else(|| entry.get("formSubmitURL").and_then(Value::as_str))
            .unwrap_or("")
            .trim();
        if !is_importable_http_url(raw_url) {
            continue;
        }
        let enc_user = entry
            .get("encryptedUsername")
            .and_then(Value::as_str)
            .unwrap_or("");
        let enc_pass = entry
            .get("encryptedPassword")
            .and_then(Value::as_str)
            .unwrap_or("");
        if enc_pass.is_empty() {
            continue;
        }
        let Ok(password) = decrypt_firefox_login_field(&des3_key, enc_pass) else {
            out.skipped_unreadable += 1;
            continue;
        };
        if password.is_empty() {
            continue;
        }
        let username = if enc_user.is_empty() {
            String::new()
        } else {
            decrypt_firefox_login_field(&des3_key, enc_user).unwrap_or_default()
        };
        let created_at_ms = entry
            .get("timeCreated")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let last_used_ms = entry
            .get("timeLastUsed")
            .and_then(Value::as_u64)
            .filter(|&v| v > 0);
        let title = extract_url_host(raw_url).unwrap_or_else(|| raw_url.to_string());
        out.passwords.push(ImportedPassword {
            url: raw_url.to_string(),
            title,
            username: username.trim().to_string(),
            password,
            notes: String::new(),
            created_at_ms,
            last_used_ms,
        });
    }

    if out.skipped_unreadable > 0 {
        out.warning = Some(format!(
            "{} identifiant(s) Firefox n'ont pas pu être déchiffrés.",
            out.skipped_unreadable
        ));
    }
    Ok(out)
}

/// Minimal ASN.1 DER element reader for Firefox NSS `key4.db` and `logins.json`.
fn der_read_tlv(input: &[u8]) -> Result<(u8, &[u8], &[u8]), String> {
    if input.len() < 2 {
        return Err("ASN.1 DER tronqué".to_string());
    }
    let tag = input[0];
    let len_byte = input[1];
    let (len, header_len) = if (len_byte & 0x80) == 0 {
        (len_byte as usize, 2usize)
    } else {
        let num_octets = (len_byte & 0x7f) as usize;
        if num_octets == 0 || num_octets > 4 || input.len() < 2 + num_octets {
            return Err("longueur ASN.1 DER invalide".to_string());
        }
        let mut l = 0usize;
        for &b in &input[2..2 + num_octets] {
            l = (l << 8) | (b as usize);
        }
        (l, 2 + num_octets)
    };
    if input.len() < header_len + len {
        return Err("contenu ASN.1 DER tronqué".to_string());
    }
    Ok((tag, &input[header_len..header_len + len], &input[header_len + len..]))
}

fn der_read_uint(bytes: &[u8]) -> Result<u64, String> {
    if bytes.is_empty() || bytes.len() > 8 {
        return Err("entier ASN.1 invalide".to_string());
    }
    let mut v = 0u64;
    for &b in bytes {
        v = (v << 8) | (b as u64);
    }
    Ok(v)
}

fn pkcs7_unpad(data: &[u8], block_size: usize) -> Result<Vec<u8>, String> {
    if data.is_empty() || data.len() % block_size != 0 {
        return Err("taille bloc PKCS#7 invalide".to_string());
    }
    let pad = *data.last().unwrap() as usize;
    if pad == 0 || pad > block_size || pad > data.len() {
        return Err("padding PKCS#7 invalide".to_string());
    }
    if !data[data.len() - pad..].iter().all(|&b| b as usize == pad) {
        return Err("octets PKCS#7 incohérents".to_string());
    }
    Ok(data[..data.len() - pad].to_vec())
}

/// Decrypts a Firefox NSS `key4.db` PBE blob (supports modern PBES2/PBKDF2-SHA256+AES-256-CBC
/// and legacy Mozilla SHA-1 PBE+3DES-CBC).
fn decrypt_firefox_nss_pbe(
    global_salt: &[u8],
    master_password: &[u8],
    der_blob: &[u8],
) -> Result<Vec<u8>, String> {
    const OID_PBES2: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05, 0x0d];
    const OID_NSS_PBE_SHA1_3DES: &[u8] =
        &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x0c, 0x05, 0x01, 0x03];

    let (t0, seq_body, _) = der_read_tlv(der_blob)?;
    if t0 != 0x30 {
        return Err("enveloppe PBE non SEQUENCE".to_string());
    }
    let (t_alg, alg_body, rest) = der_read_tlv(seq_body)?;
    if t_alg != 0x30 {
        return Err("algorithme PBE non SEQUENCE".to_string());
    }
    let (t_ct, ciphertext, _) = der_read_tlv(rest)?;
    if t_ct != 0x04 {
        return Err("ciphertext PBE non OCTET STRING".to_string());
    }
    let (t_oid, alg_oid, alg_params) = der_read_tlv(alg_body)?;
    if t_oid != 0x06 {
        return Err("OID algorithme PBE manquant".to_string());
    }

    let mut hp_input = Vec::with_capacity(global_salt.len() + master_password.len());
    hp_input.extend_from_slice(global_salt);
    hp_input.extend_from_slice(master_password);
    let hp = win_crypto::sha1(&hp_input)?;

    if alg_oid == OID_PBES2 {
        // SEQUENCE { SEQUENCE { pbkdf2Oid, SEQUENCE { salt, iters, keyLen, prf? } }, SEQUENCE { aes256CbcOid, iv } }
        let (t_p2, p2_body, _) = der_read_tlv(alg_params)?;
        if t_p2 != 0x30 {
            return Err("paramètres PBES2 invalides".to_string());
        }
        let (t_kdf, kdf_body, p2_rest) = der_read_tlv(p2_body)?;
        if t_kdf != 0x30 {
            return Err("KDF PBES2 invalide".to_string());
        }
        let (_, _kdf_oid, kdf_params_wrap) = der_read_tlv(kdf_body)?;
        let (t_kp, kp_body, _) = der_read_tlv(kdf_params_wrap)?;
        if t_kp != 0x30 {
            return Err("paramètres PBKDF2 invalides".to_string());
        }
        let (t_salt, entry_salt, kp_r1) = der_read_tlv(kp_body)?;
        if t_salt != 0x04 {
            return Err("salt PBKDF2 manquant".to_string());
        }
        let (t_iter, iter_bytes, kp_r2) = der_read_tlv(kp_r1)?;
        if t_iter != 0x02 {
            return Err("itérations PBKDF2 manquantes".to_string());
        }
        let iterations = der_read_uint(iter_bytes)?;
        let key_len = if !kp_r2.is_empty() {
            if let Ok((0x02, kl_bytes, _)) = der_read_tlv(kp_r2) {
                der_read_uint(kl_bytes).unwrap_or(32) as usize
            } else {
                32
            }
        } else {
            32
        };

        let (t_enc, enc_body, _) = der_read_tlv(p2_rest)?;
        if t_enc != 0x30 {
            return Err("schéma chiffrement PBES2 invalide".to_string());
        }
        let (_, _enc_oid, enc_iv_tlv) = der_read_tlv(enc_body)?;
        let (t_iv, raw_iv, _) = der_read_tlv(enc_iv_tlv)?;
        if t_iv != 0x04 {
            return Err("IV AES-CBC manquant".to_string());
        }
        let iv = if raw_iv.len() == 16 {
            raw_iv.to_vec()
        } else if raw_iv.len() == 14 {
            // Firefox NSS prepends DER OCTET STRING tag+len (0x04, 0x0e) to its 14-byte IV
            let mut full = Vec::with_capacity(16);
            full.push(0x04);
            full.push(0x0e);
            full.extend_from_slice(raw_iv);
            full
        } else {
            return Err("longueur IV AES-CBC inattendue".to_string());
        };

        let derived = win_crypto::pbkdf2_hmac_sha256(&hp, entry_salt, iterations, key_len)?;
        let padded = win_crypto::aes_cbc_decrypt(&derived, &iv, ciphertext)?;
        pkcs7_unpad(&padded, 16)
    } else if alg_oid == OID_NSS_PBE_SHA1_3DES {
        // Legacy NSS PBE (SHA-1 + 3DES-CBC)
        let (t_p, p_body, _) = der_read_tlv(alg_params)?;
        if t_p != 0x30 {
            return Err("paramètres PBE 3DES invalides".to_string());
        }
        let (t_salt, entry_salt, _) = der_read_tlv(p_body)?;
        if t_salt != 0x04 {
            return Err("salt PBE 3DES manquant".to_string());
        }
        let mut pes = vec![0u8; 20];
        let copy_len = entry_salt.len().min(20);
        pes[..copy_len].copy_from_slice(&entry_salt[..copy_len]);

        let mut chp_in = Vec::with_capacity(hp.len() + entry_salt.len());
        chp_in.extend_from_slice(&hp);
        chp_in.extend_from_slice(entry_salt);
        let chp = win_crypto::sha1(&chp_in)?;

        let mut k1_in = Vec::with_capacity(pes.len() + entry_salt.len());
        k1_in.extend_from_slice(&pes);
        k1_in.extend_from_slice(entry_salt);
        let k1 = win_crypto::hmac_sha1(&chp, &k1_in)?;
        let tk = win_crypto::hmac_sha1(&chp, &pes)?;
        let mut k2_in = Vec::with_capacity(tk.len() + entry_salt.len());
        k2_in.extend_from_slice(&tk);
        k2_in.extend_from_slice(entry_salt);
        let k2 = win_crypto::hmac_sha1(&chp, &k2_in)?;

        let mut combined = [0u8; 40];
        combined[..20].copy_from_slice(&k1);
        combined[20..].copy_from_slice(&k2);
        let padded = win_crypto::des3_cbc_decrypt(&combined[..24], &combined[32..40], ciphertext)?;
        pkcs7_unpad(&padded, 8)
    } else {
        Err("algorithme PBE Firefox non pris en charge".to_string())
    }
}

/// Decrypts a base64-encoded `encryptedUsername` / `encryptedPassword` field from Firefox `logins.json`.
fn decrypt_firefox_login_field(des3_key: &[u8], b64_field: &str) -> Result<String, String> {
    let der = base64::engine::general_purpose::STANDARD
        .decode(b64_field.trim())
        .map_err(|e| format!("base64 logins.json invalide ({e})"))?;
    let (t0, seq_body, _) = der_read_tlv(&der)?;
    if t0 != 0x30 {
        return Err("champ login Firefox non SEQUENCE".to_string());
    }
    let (t_id, _key_id, r1) = der_read_tlv(seq_body)?;
    if t_id != 0x04 {
        return Err("keyId Firefox manquant".to_string());
    }
    let (t_alg, alg_body, r2) = der_read_tlv(r1)?;
    if t_alg != 0x30 {
        return Err("AlgorithmIdentifier Firefox manquant".to_string());
    }
    let (_, _oid, iv_tlv) = der_read_tlv(alg_body)?;
    let (t_iv, iv, _) = der_read_tlv(iv_tlv)?;
    if t_iv != 0x04 || iv.len() != 8 {
        return Err("IV 3DES Firefox invalide".to_string());
    }
    let (t_ct, ct, _) = der_read_tlv(r2)?;
    if t_ct != 0x04 {
        return Err("ciphertext login Firefox manquant".to_string());
    }
    let padded = win_crypto::des3_cbc_decrypt(des3_key, iv, ct)?;
    let plain = pkcs7_unpad(&padded, 8)?;
    String::from_utf8(plain).map_err(|_| "texte login Firefox non UTF-8".to_string())
}

fn query_firefox_bookmarks(conn: &Connection) -> Result<Vec<ImportedBookmark>, String> {
    // Load folder hierarchy (type = 2)
    struct FfFolder {
        parent: i64,
        title: String,
        guid: String,
    }
    let mut folders: HashMap<i64, FfFolder> = HashMap::new();
    if let Ok(mut fstmt) = conn.prepare(
        "SELECT id, parent, COALESCE(title, ''), COALESCE(guid, '') \
         FROM moz_bookmarks WHERE type = 2",
    ) {
        if let Ok(rows) = fstmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                FfFolder {
                    parent: row.get::<_, i64>(1).unwrap_or(0),
                    title: row.get(2)?,
                    guid: row.get(3)?,
                },
            ))
        }) {
            for (id, folder) in rows.flatten() {
                folders.insert(id, folder);
            }
        }
    }

    let resolve_folder = |start_parent: i64| -> String {
        let mut chain: Vec<String> = Vec::new();
        let mut cur = start_parent;
        let mut guard = 0;
        let mut mapped_root: Option<&str> = None;
        while guard < 16 {
            guard += 1;
            let Some(f) = folders.get(&cur) else {
                break;
            };
            match f.guid.as_str() {
                "root________" => break,
                "toolbar_____" => {
                    mapped_root = Some(DEFAULT_BOOKMARK_FOLDER);
                    break;
                }
                "menu________" => {
                    mapped_root = Some("Menu des favoris");
                    break;
                }
                "unfiled_____" => {
                    mapped_root = Some("Autres favoris");
                    break;
                }
                "mobile______" => {
                    mapped_root = Some("Favoris mobiles");
                    break;
                }
                _ => {
                    let t = f.title.trim();
                    if !t.is_empty() {
                        chain.push(t.to_string());
                    }
                    if f.parent == cur || f.parent <= 0 {
                        break;
                    }
                    cur = f.parent;
                }
            }
        }
        chain.reverse();
        if chain.is_empty() {
            mapped_root.unwrap_or(DEFAULT_BOOKMARK_FOLDER).to_string()
        } else {
            match mapped_root {
                Some(r) if r != DEFAULT_BOOKMARK_FOLDER => format!("{r} / {}", chain.join(" / ")),
                _ => chain.join(" / "),
            }
        }
    };

    let mut stmt = conn
        .prepare(
            "SELECT p.url, COALESCE(b.title, p.title, ''), b.parent, COALESCE(b.dateAdded, 0) \
             FROM moz_bookmarks b \
             JOIN moz_places p ON b.fk = p.id \
             WHERE b.type = 1 \
             ORDER BY b.parent, b.position",
        )
        .map_err(|e| format!("table moz_bookmarks illisible ({e})"))?;

    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })
        .map_err(|e| format!("lecture moz_bookmarks échouée ({e})"))?;

    let mut out = Vec::new();
    for row in rows.flatten() {
        let (url, title, parent_id, date_added_us) = row;
        let clean_url = url.trim();
        if !is_importable_http_url(clean_url) {
            continue;
        }
        let created_at_ms = if date_added_us > 0 {
            (date_added_us / 1_000) as u64
        } else {
            now_ms()
        };
        out.push(ImportedBookmark {
            url: clean_url.to_string(),
            title: title.trim().to_string(),
            folder: resolve_folder(parent_id),
            created_at_ms,
        });
    }
    Ok(out)
}

fn query_firefox_history(conn: &Connection) -> Result<Vec<ImportedHistoryEntry>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT url, COALESCE(title, ''), visit_count, COALESCE(last_visit_date, 0) \
             FROM moz_places \
             WHERE hidden = 0 AND visit_count > 0 AND last_visit_date IS NOT NULL \
             ORDER BY last_visit_date DESC \
             LIMIT ?1",
        )
        .map_err(|e| format!("table moz_places illisible ({e})"))?;

    let rows = stmt
        .query_map([MAX_IMPORT_HISTORY as i64], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })
        .map_err(|e| format!("lecture moz_places échouée ({e})"))?;

    let mut out = Vec::new();
    for row in rows.flatten() {
        let (url, title, visit_count, last_visit_us) = row;
        let clean_url = url.trim();
        if !is_importable_http_url(clean_url) {
            continue;
        }
        let ts_ms = if last_visit_us > 0 {
            (last_visit_us / 1_000) as u64
        } else {
            now_ms()
        };
        out.push(ImportedHistoryEntry {
            url: clean_url.to_string(),
            title: title.trim().to_string(),
            visit_count: visit_count.clamp(1, u32::MAX as i64) as u32,
            last_visited_ms: ts_ms,
        });
    }
    Ok(out)
}

fn query_firefox_downloads(conn: &Connection) -> Result<Vec<ImportedDownload>, String> {
    let mut stmt = match conn.prepare(
        "SELECT p.url, a_dest.content, COALESCE(a_meta.content, ''), COALESCE(a_dest.dateAdded, 0) \
         FROM moz_annos a_dest \
         JOIN moz_anno_attributes attr_dest ON a_dest.anno_attribute_id = attr_dest.id \
         JOIN moz_places p ON a_dest.place_id = p.id \
         LEFT JOIN moz_anno_attributes attr_meta ON attr_meta.name = 'downloads/metaData' \
         LEFT JOIN moz_annos a_meta ON a_meta.place_id = a_dest.place_id AND a_meta.anno_attribute_id = attr_meta.id \
         WHERE attr_dest.name = 'downloads/destinationFileURI' \
         ORDER BY a_dest.dateAdded DESC \
         LIMIT ?1",
    ) {
        Ok(s) => s,
        Err(_) => return Ok(Vec::new()),
    };

    let rows = stmt
        .query_map([MAX_IMPORT_DOWNLOADS as i64], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })
        .map_err(|e| format!("lecture téléchargements Firefox échouée ({e})"))?;

    let mut out = Vec::new();
    for row in rows.flatten() {
        let (url, dest_uri, meta_json, date_us) = row;
        let clean_url = url.trim();
        if !is_importable_http_url(clean_url) {
            continue;
        }
        let file_path = file_uri_to_windows_path(&dest_uri);
        if file_path.is_empty() {
            continue;
        }
        let filename = Path::new(&file_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("téléchargement")
            .to_string();

        let meta: Option<Value> = serde_json::from_str(&meta_json).ok();
        let total_bytes = meta
            .as_ref()
            .and_then(|m| m.get("fileSize"))
            .and_then(|v| v.as_u64())
            .filter(|&n| n > 0);
        let state = meta
            .as_ref()
            .and_then(|m| m.get("state"))
            .and_then(|v| v.as_i64())
            .unwrap_or(1);
        let status = match state {
            1 => DownloadStatus::Completed,
            3 => DownloadStatus::Canceled,
            _ => DownloadStatus::Interrupted,
        };
        let started_at = if date_us > 0 {
            (date_us / 1_000_000) as u64
        } else {
            now_unix_secs_f64() as u64
        };
        let completed_at = meta
            .as_ref()
            .and_then(|m| m.get("endTime"))
            .and_then(|v| v.as_u64())
            .map(|ms| ms / 1000)
            .or((status == DownloadStatus::Completed).then_some(started_at));

        out.push(ImportedDownload {
            url: clean_url.to_string(),
            filename,
            file_path,
            mime_type: String::new(),
            total_bytes,
            status,
            started_at,
            completed_at,
        });
    }
    Ok(out)
}

fn extract_firefox_cookies(cookies_path: &Path) -> Result<Vec<ImportedCookie>, String> {
    let snap = open_sqlite_snapshot(cookies_path)?;
    let has_origin_attrs =
        sqlite_table_has_column(&snap.conn, "moz_cookies", "originAttributes");
    let now_secs = now_unix_secs_f64();
    let now_secs_i64 = now_secs as i64;
    let now_ms_i64 = now_secs_i64.saturating_mul(1_000);

    let sql = if has_origin_attrs {
        "SELECT host, name, COALESCE(value, ''), COALESCE(path, '/'), \
                COALESCE(expiry, 0), isSecure, isHttpOnly, COALESCE(sameSite, 0) \
         FROM moz_cookies \
         WHERE COALESCE(originAttributes, '') = '' \
           AND (COALESCE(expiry, 0) = 0 \
                OR (expiry < 100000000000 AND expiry > ?1) \
                OR (expiry >= 100000000000 AND expiry > ?2)) \
         ORDER BY lastAccessed DESC \
         LIMIT ?3"
    } else {
        "SELECT host, name, COALESCE(value, ''), COALESCE(path, '/'), \
                COALESCE(expiry, 0), isSecure, isHttpOnly, COALESCE(sameSite, 0) \
         FROM moz_cookies \
         WHERE (COALESCE(expiry, 0) = 0 \
                OR (expiry < 100000000000 AND expiry > ?1) \
                OR (expiry >= 100000000000 AND expiry > ?2)) \
         ORDER BY lastAccessed DESC \
         LIMIT ?3"
    };

    let mut stmt = snap
        .conn
        .prepare(sql)
        .map_err(|e| format!("table moz_cookies illisible ({e})"))?;

    let rows = stmt
        .query_map(
            rusqlite::params![now_secs_i64, now_ms_i64, MAX_IMPORT_COOKIES as i64],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, i64>(7)?,
                ))
            },
        )
        .map_err(|e| format!("lecture moz_cookies échouée ({e})"))?;

    let mut out = Vec::new();
    let mut seen_keys: HashSet<(String, String, String)> = HashSet::new();
    for row in rows.flatten() {
        let (host, name, value, path, expiry_raw, is_secure, is_httponly, samesite) = row;
        let host_clean = host.trim();
        let name_clean = name.trim();
        if host_clean.is_empty() || name_clean.is_empty() {
            continue;
        }
        let norm_path = if path.trim().is_empty() {
            "/".to_string()
        } else {
            path
        };
        let expires_unix_secs = if expiry_raw > 0 {
            // Firefox stores seconds (or milliseconds in some versions if > 10^11)
            let secs = if expiry_raw > 100_000_000_000 {
                (expiry_raw as f64) / 1000.0
            } else {
                expiry_raw as f64
            };
            if secs <= now_secs {
                continue;
            }
            Some(secs)
        } else {
            None
        };

        let dedup_key = (
            host_clean.to_ascii_lowercase(),
            name_clean.to_string(),
            norm_path.clone(),
        );
        if !seen_keys.insert(dedup_key) {
            continue;
        }

        let same_site = match samesite {
            2 => CookieSameSite::Strict,
            1 => CookieSameSite::Lax,
            _ => CookieSameSite::None,
        };

        out.push(ImportedCookie {
            host: host_clean.to_string(),
            name: name_clean.to_string(),
            value,
            path: norm_path,
            expires_unix_secs,
            is_secure: is_secure != 0,
            is_http_only: is_httponly != 0,
            same_site,
        });
    }
    Ok(out)
}

fn find_firefox_session_file(profile_dir: &Path) -> Option<PathBuf> {
    let candidates = [
        profile_dir.join("sessionstore-backups").join("recovery.jsonlz4"),
        profile_dir.join("sessionstore.jsonlz4"),
        profile_dir.join("sessionstore-backups").join("recovery.baklz4"),
        profile_dir.join("sessionstore-backups").join("previous.jsonlz4"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

fn extract_firefox_open_tabs(session_path: &Path) -> Result<Vec<ImportedTab>, String> {
    let raw = read_file_shared_bytes(session_path)
        .map_err(|e| format!("fichier de session Firefox illisible ({e})"))?;
    let json_bytes = decompress_mozlz4(&raw)?;
    let json: Value = serde_json::from_slice(&json_bytes)
        .map_err(|e| format!("sessionstore JSON invalide ({e})"))?;

    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    if let Some(windows) = json.get("windows").and_then(|w| w.as_array()) {
        for win in windows {
            let Some(tabs) = win.get("tabs").and_then(|t| t.as_array()) else {
                continue;
            };
            for tab in tabs {
                if out.len() >= MAX_IMPORT_TABS {
                    break;
                }
                let Some(entries) = tab.get("entries").and_then(|e| e.as_array()) else {
                    continue;
                };
                if entries.is_empty() {
                    continue;
                }
                // Firefox `index` is 1-based
                let idx = tab
                    .get("index")
                    .and_then(|i| i.as_u64())
                    .and_then(|i| i.checked_sub(1))
                    .map(|i| (i as usize).min(entries.len() - 1))
                    .unwrap_or(entries.len() - 1);
                let entry = &entries[idx];
                let url = entry
                    .get("url")
                    .and_then(|u| u.as_str())
                    .unwrap_or("")
                    .trim();
                if !is_importable_http_url(url) {
                    continue;
                }
                let title = entry
                    .get("title")
                    .and_then(|t| t.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let pinned = tab.get("pinned").and_then(|p| p.as_bool()).unwrap_or(false);
                if seen.insert(url.to_ascii_lowercase()) {
                    out.push(ImportedTab {
                        url: url.to_string(),
                        title,
                        pinned,
                    });
                }
            }
        }
    }

    Ok(out)
}

/// Decompresses Mozilla's `mozLz40\0` container format (8-byte magic + 4-byte LE uncompressed
/// size + raw LZ4 block stream) in pure safe Rust.
pub fn decompress_mozlz4(input: &[u8]) -> Result<Vec<u8>, String> {
    if input.len() < 12 || &input[..8] != b"mozLz40\0" {
        return Err("en-tête mozLz40 invalide".to_string());
    }
    let expected_len = u32::from_le_bytes([input[8], input[9], input[10], input[11]]) as usize;
    if expected_len > MAX_MOZLZ4_OUTPUT {
        return Err("fichier mozLz4 trop volumineux".to_string());
    }
    let src = &input[12..];
    let mut dst = Vec::with_capacity(expected_len);
    let mut ip = 0usize;

    while ip < src.len() {
        let token = src[ip];
        ip += 1;

        let mut lit_len = (token >> 4) as usize;
        if lit_len == 15 {
            loop {
                let Some(&b) = src.get(ip) else {
                    return Err("flux LZ4 tronqué (littéraux)".to_string());
                };
                ip += 1;
                lit_len = lit_len
                    .checked_add(b as usize)
                    .ok_or_else(|| "dépassement LZ4".to_string())?;
                if b < 255 {
                    break;
                }
            }
        }
        if ip.checked_add(lit_len).map_or(true, |end| end > src.len()) {
            return Err("flux LZ4 hors limites (littéraux)".to_string());
        }
        if dst.len() + lit_len > MAX_MOZLZ4_OUTPUT {
            return Err("sortie LZ4 trop volumineuse".to_string());
        }
        dst.extend_from_slice(&src[ip..ip + lit_len]);
        ip += lit_len;

        if ip >= src.len() {
            break;
        }
        if ip + 2 > src.len() {
            return Err("flux LZ4 tronqué (offset)".to_string());
        }
        let offset = u16::from_le_bytes([src[ip], src[ip + 1]]) as usize;
        ip += 2;
        if offset == 0 || offset > dst.len() {
            return Err("offset LZ4 invalide".to_string());
        }

        let mut match_len = (token & 0x0F) as usize + 4;
        if (token & 0x0F) == 15 {
            loop {
                let Some(&b) = src.get(ip) else {
                    return Err("flux LZ4 tronqué (match)".to_string());
                };
                ip += 1;
                match_len = match_len
                    .checked_add(b as usize)
                    .ok_or_else(|| "dépassement LZ4".to_string())?;
                if b < 255 {
                    break;
                }
            }
        }
        if dst.len() + match_len > MAX_MOZLZ4_OUTPUT {
            return Err("sortie LZ4 trop volumineuse".to_string());
        }
        for _ in 0..match_len {
            let b = dst[dst.len() - offset];
            dst.push(b);
        }
    }

    Ok(dst)
}

// =============================================================================
// 5. SAFE READ-ONLY SQLITE SNAPSHOT & SHARED FILE READS
// =============================================================================

struct SqliteSnapshot {
    conn: Connection,
    temp_dir: PathBuf,
}

impl Drop for SqliteSnapshot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.temp_dir);
    }
}

fn open_sqlite_snapshot(source_db: &Path) -> Result<SqliteSnapshot, String> {
    let seq = SNAPSHOT_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp_dir = std::env::temp_dir().join(format!(
        "chromanion-import-{}-{seq}",
        std::process::id()
    ));
    fs::create_dir_all(&temp_dir)
        .map_err(|e| format!("dossier temporaire impossible ({e})"))?;

    let db_name = source_db
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("db.sqlite");
    let dest_db = temp_dir.join(db_name);

    if let Err(err) = copy_file_shared(source_db, &dest_db) {
        let _ = fs::remove_dir_all(&temp_dir);
        if is_sharing_violation(&err) {
            return Err(
                "fichier verrouillé par le navigateur source (fermez-le puis réessayez)"
                    .to_string(),
            );
        }
        return Err(format!("copie temporaire impossible ({err})"));
    }

    // Copy SQLite WAL / SHM sidecar files if present so recent uncommitted transactions are visible
    for suffix in ["-wal", "-shm"] {
        let mut sidecar_os = source_db.as_os_str().to_os_string();
        sidecar_os.push(suffix);
        let sidecar_src = PathBuf::from(sidecar_os);
        if sidecar_src.is_file() {
            let mut dest_os = dest_db.as_os_str().to_os_string();
            dest_os.push(suffix);
            let _ = copy_file_shared(&sidecar_src, &PathBuf::from(dest_os));
        }
    }

    let conn = Connection::open_with_flags(
        &dest_db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| {
        let _ = fs::remove_dir_all(&temp_dir);
        format!("ouverture SQLite impossible ({e})")
    })?;

    Ok(SqliteSnapshot { conn, temp_dir })
}

fn copy_file_shared(src: &Path, dst: &Path) -> std::io::Result<()> {
    let mut reader = open_file_shared(src)?;
    let mut writer = fs::File::create(dst)?;
    std::io::copy(&mut reader, &mut writer)?;
    Ok(())
}

fn read_file_shared_bytes(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut f = open_file_shared(path)?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)?;
    Ok(buf)
}

fn read_file_shared_string(path: &Path) -> std::io::Result<String> {
    let bytes = read_file_shared_bytes(path)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn open_file_shared(path: &Path) -> std::io::Result<fs::File> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE
        const SHARE_ALL: u32 = 0x0000_0001 | 0x0000_0002 | 0x0000_0004;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(SHARE_ALL)
            .open(path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        fs::File::open(path)
    }
}

fn sqlite_table_has_column(conn: &Connection, table: &str, column: &str) -> bool {
    let query = format!("PRAGMA table_info({table})");
    let Ok(mut stmt) = conn.prepare(&query) else {
        return false;
    };
    let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(1)) else {
        return false;
    };
    rows.flatten().any(|col| col.eq_ignore_ascii_case(column))
}

fn is_file_exclusively_locked(path: &Path) -> bool {
    match open_file_shared(path) {
        Ok(_) => false,
        Err(err) => is_sharing_violation(&err),
    }
}

fn is_sharing_violation(err: &std::io::Error) -> bool {
    matches!(err.raw_os_error(), Some(32) | Some(33))
}

// =============================================================================
// 6. WINDOWS DPAPI + CNG AES-256-GCM + SHA-256
// =============================================================================

#[cfg(target_os = "windows")]
mod win_crypto {
    use std::ffi::c_void;
    use std::ptr;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        BCryptCloseAlgorithmProvider, BCryptDecrypt, BCryptDeriveKeyPBKDF2, BCryptDestroyKey,
        BCryptGenerateSymmetricKey, BCryptHash, BCryptOpenAlgorithmProvider, BCryptSetProperty,
        CryptUnprotectData, BCRYPT_3DES_ALGORITHM, BCRYPT_AES_ALGORITHM, BCRYPT_ALG_HANDLE,
        BCRYPT_ALG_HANDLE_HMAC_FLAG, BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO,
        BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION, BCRYPT_CHAINING_MODE,
        BCRYPT_CHAIN_MODE_CBC, BCRYPT_CHAIN_MODE_GCM, BCRYPT_KEY_HANDLE, BCRYPT_SHA1_ALGORITHM,
        BCRYPT_SHA256_ALGORITHM, CRYPT_INTEGER_BLOB,
    };

    pub fn dpapi_unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
        if data.is_empty() {
            return Ok(Vec::new());
        }
        unsafe {
            let input = CRYPT_INTEGER_BLOB {
                cbData: data.len() as u32,
                pbData: data.as_ptr() as *mut u8,
            };
            let mut output = CRYPT_INTEGER_BLOB {
                cbData: 0,
                pbData: ptr::null_mut(),
            };
            let ok = CryptUnprotectData(
                &input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                0,
                &mut output,
            );
            if ok == 0 {
                return Err("CryptUnprotectData a échoué".to_string());
            }
            let slice = if output.pbData.is_null() || output.cbData == 0 {
                Vec::new()
            } else {
                std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec()
            };
            if !output.pbData.is_null() {
                LocalFree(output.pbData as *mut c_void);
            }
            Ok(slice)
        }
    }

    pub fn aes_gcm_decrypt(
        key: &[u8],
        nonce: &[u8],
        ciphertext: &[u8],
        tag: &[u8],
    ) -> Result<Vec<u8>, String> {
        unsafe {
            let mut alg: BCRYPT_ALG_HANDLE = ptr::null_mut();
            let status =
                BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_AES_ALGORITHM, ptr::null(), 0);
            if status != 0 {
                return Err(format!("BCryptOpenAlgorithmProvider(AES) failed: {status:#x}"));
            }

            // "ChainingModeGCM\0" = 16 UTF-16 code units = 32 bytes
            let gcm_mode_bytes = 16 * 2;
            let status = BCryptSetProperty(
                alg,
                BCRYPT_CHAINING_MODE,
                BCRYPT_CHAIN_MODE_GCM as *const u8,
                gcm_mode_bytes,
                0,
            );
            if status != 0 {
                BCryptCloseAlgorithmProvider(alg, 0);
                return Err(format!("BCryptSetProperty(GCM) failed: {status:#x}"));
            }

            let mut hkey: BCRYPT_KEY_HANDLE = ptr::null_mut();
            let status = BCryptGenerateSymmetricKey(
                alg,
                &mut hkey,
                ptr::null_mut(),
                0,
                key.as_ptr(),
                key.len() as u32,
                0,
            );
            if status != 0 {
                BCryptCloseAlgorithmProvider(alg, 0);
                return Err(format!("BCryptGenerateSymmetricKey failed: {status:#x}"));
            }

            let mut auth_info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
                cbSize: std::mem::size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
                dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
                pbNonce: nonce.as_ptr() as *mut u8,
                cbNonce: nonce.len() as u32,
                pbTag: tag.as_ptr() as *mut u8,
                cbTag: tag.len() as u32,
                ..Default::default()
            };

            let mut plaintext = vec![0u8; ciphertext.len()];
            let mut written: u32 = 0;
            let status = BCryptDecrypt(
                hkey,
                ciphertext.as_ptr(),
                ciphertext.len() as u32,
                (&mut auth_info as *mut BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO) as *const c_void,
                ptr::null_mut(),
                0,
                plaintext.as_mut_ptr(),
                plaintext.len() as u32,
                &mut written,
                0,
            );

            BCryptDestroyKey(hkey);
            BCryptCloseAlgorithmProvider(alg, 0);

            if status != 0 {
                return Err(format!("BCryptDecrypt(GCM) failed: {status:#x}"));
            }
            plaintext.truncate(written as usize);
            Ok(plaintext)
        }
    }

    pub fn sha256(data: &[u8]) -> Result<[u8; 32], String> {
        unsafe {
            let mut alg: BCRYPT_ALG_HANDLE = ptr::null_mut();
            let status =
                BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_SHA256_ALGORITHM, ptr::null(), 0);
            if status != 0 {
                return Err(format!(
                    "BCryptOpenAlgorithmProvider(SHA256) failed: {status:#x}"
                ));
            }
            let mut hash = [0u8; 32];
            let status = BCryptHash(
                alg,
                ptr::null_mut(),
                0,
                data.as_ptr() as *mut u8,
                data.len() as u32,
                hash.as_mut_ptr(),
                hash.len() as u32,
            );
            BCryptCloseAlgorithmProvider(alg, 0);
            if status != 0 {
                return Err(format!("BCryptHash(SHA256) failed: {status:#x}"));
            }
            Ok(hash)
        }
    }

    pub fn sha1(data: &[u8]) -> Result<[u8; 20], String> {
        unsafe {
            let mut alg: BCRYPT_ALG_HANDLE = ptr::null_mut();
            let status =
                BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_SHA1_ALGORITHM, ptr::null(), 0);
            if status != 0 {
                return Err(format!("BCryptOpenAlgorithmProvider(SHA1) failed: {status:#x}"));
            }
            let mut hash = [0u8; 20];
            let status = BCryptHash(
                alg,
                ptr::null_mut(),
                0,
                data.as_ptr() as *mut u8,
                data.len() as u32,
                hash.as_mut_ptr(),
                hash.len() as u32,
            );
            BCryptCloseAlgorithmProvider(alg, 0);
            if status != 0 {
                return Err(format!("BCryptHash(SHA1) failed: {status:#x}"));
            }
            Ok(hash)
        }
    }

    pub fn hmac_sha1(key: &[u8], data: &[u8]) -> Result<[u8; 20], String> {
        unsafe {
            let mut alg: BCRYPT_ALG_HANDLE = ptr::null_mut();
            let status = BCryptOpenAlgorithmProvider(
                &mut alg,
                BCRYPT_SHA1_ALGORITHM,
                ptr::null(),
                BCRYPT_ALG_HANDLE_HMAC_FLAG,
            );
            if status != 0 {
                return Err(format!("BCryptOpenAlgorithmProvider(HMAC-SHA1) failed: {status:#x}"));
            }
            let mut mac = [0u8; 20];
            let status = BCryptHash(
                alg,
                key.as_ptr() as *mut u8,
                key.len() as u32,
                data.as_ptr() as *mut u8,
                data.len() as u32,
                mac.as_mut_ptr(),
                mac.len() as u32,
            );
            BCryptCloseAlgorithmProvider(alg, 0);
            if status != 0 {
                return Err(format!("BCryptHash(HMAC-SHA1) failed: {status:#x}"));
            }
            Ok(mac)
        }
    }

    pub fn pbkdf2_hmac_sha256(
        password: &[u8],
        salt: &[u8],
        iterations: u64,
        out_len: usize,
    ) -> Result<Vec<u8>, String> {
        unsafe {
            let mut alg: BCRYPT_ALG_HANDLE = ptr::null_mut();
            let status = BCryptOpenAlgorithmProvider(
                &mut alg,
                BCRYPT_SHA256_ALGORITHM,
                ptr::null(),
                BCRYPT_ALG_HANDLE_HMAC_FLAG,
            );
            if status != 0 {
                return Err(format!("BCryptOpenAlgorithmProvider(PBKDF2) failed: {status:#x}"));
            }
            let mut out = vec![0u8; out_len];
            let status = BCryptDeriveKeyPBKDF2(
                alg,
                password.as_ptr(),
                password.len() as u32,
                salt.as_ptr(),
                salt.len() as u32,
                iterations,
                out.as_mut_ptr(),
                out.len() as u32,
                0,
            );
            BCryptCloseAlgorithmProvider(alg, 0);
            if status != 0 {
                return Err(format!("BCryptDeriveKeyPBKDF2 failed: {status:#x}"));
            }
            Ok(out)
        }
    }

    fn cbc_decrypt(
        alg_id: windows_sys::core::PCWSTR,
        key: &[u8],
        iv: &[u8],
        ciphertext: &[u8],
    ) -> Result<Vec<u8>, String> {
        unsafe {
            let mut alg: BCRYPT_ALG_HANDLE = ptr::null_mut();
            let status = BCryptOpenAlgorithmProvider(&mut alg, alg_id, ptr::null(), 0);
            if status != 0 {
                return Err(format!("BCryptOpenAlgorithmProvider(CBC) failed: {status:#x}"));
            }
            let status = BCryptSetProperty(
                alg,
                BCRYPT_CHAINING_MODE,
                BCRYPT_CHAIN_MODE_CBC as *const u8,
                32,
                0,
            );
            if status != 0 {
                BCryptCloseAlgorithmProvider(alg, 0);
                return Err(format!("BCryptSetProperty(CBC) failed: {status:#x}"));
            }
            let mut hkey: BCRYPT_KEY_HANDLE = ptr::null_mut();
            let status = BCryptGenerateSymmetricKey(
                alg,
                &mut hkey,
                ptr::null_mut(),
                0,
                key.as_ptr(),
                key.len() as u32,
                0,
            );
            if status != 0 {
                BCryptCloseAlgorithmProvider(alg, 0);
                return Err(format!("BCryptGenerateSymmetricKey(CBC) failed: {status:#x}"));
            }
            let mut iv_mut = iv.to_vec();
            let mut plaintext = vec![0u8; ciphertext.len()];
            let mut written: u32 = 0;
            let status = BCryptDecrypt(
                hkey,
                ciphertext.as_ptr(),
                ciphertext.len() as u32,
                ptr::null(),
                iv_mut.as_mut_ptr(),
                iv_mut.len() as u32,
                plaintext.as_mut_ptr(),
                plaintext.len() as u32,
                &mut written,
                0,
            );
            BCryptDestroyKey(hkey);
            BCryptCloseAlgorithmProvider(alg, 0);
            if status != 0 {
                return Err(format!("BCryptDecrypt(CBC) failed: {status:#x}"));
            }
            plaintext.truncate(written as usize);
            Ok(plaintext)
        }
    }

    pub fn aes_cbc_decrypt(key: &[u8], iv: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        cbc_decrypt(BCRYPT_AES_ALGORITHM, key, iv, ciphertext)
    }

    pub fn des3_cbc_decrypt(key: &[u8], iv: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        cbc_decrypt(BCRYPT_3DES_ALGORITHM, key, iv, ciphertext)
    }

    #[cfg(test)]
    fn cbc_encrypt(
        alg_id: windows_sys::core::PCWSTR,
        key: &[u8],
        iv: &[u8],
        plaintext: &[u8],
    ) -> Result<Vec<u8>, String> {
        use windows_sys::Win32::Security::Cryptography::BCryptEncrypt;
        unsafe {
            let mut alg: BCRYPT_ALG_HANDLE = ptr::null_mut();
            let status = BCryptOpenAlgorithmProvider(&mut alg, alg_id, ptr::null(), 0);
            if status != 0 {
                return Err(format!("BCryptOpenAlgorithmProvider(CBC enc) failed: {status:#x}"));
            }
            let status = BCryptSetProperty(
                alg,
                BCRYPT_CHAINING_MODE,
                BCRYPT_CHAIN_MODE_CBC as *const u8,
                32,
                0,
            );
            if status != 0 {
                BCryptCloseAlgorithmProvider(alg, 0);
                return Err(format!("BCryptSetProperty(CBC enc) failed: {status:#x}"));
            }
            let mut hkey: BCRYPT_KEY_HANDLE = ptr::null_mut();
            let status = BCryptGenerateSymmetricKey(
                alg,
                &mut hkey,
                ptr::null_mut(),
                0,
                key.as_ptr(),
                key.len() as u32,
                0,
            );
            if status != 0 {
                BCryptCloseAlgorithmProvider(alg, 0);
                return Err(format!("BCryptGenerateSymmetricKey(CBC enc) failed: {status:#x}"));
            }
            let mut iv_mut = iv.to_vec();
            let mut out = vec![0u8; plaintext.len()];
            let mut written: u32 = 0;
            let status = BCryptEncrypt(
                hkey,
                plaintext.as_ptr(),
                plaintext.len() as u32,
                ptr::null(),
                iv_mut.as_mut_ptr(),
                iv_mut.len() as u32,
                out.as_mut_ptr(),
                out.len() as u32,
                &mut written,
                0,
            );
            BCryptDestroyKey(hkey);
            BCryptCloseAlgorithmProvider(alg, 0);
            if status != 0 {
                return Err(format!("BCryptEncrypt(CBC) failed: {status:#x}"));
            }
            out.truncate(written as usize);
            Ok(out)
        }
    }

    #[cfg(test)]
    pub fn aes_cbc_encrypt(key: &[u8], iv: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, String> {
        cbc_encrypt(BCRYPT_AES_ALGORITHM, key, iv, plaintext)
    }

    #[cfg(test)]
    pub fn des3_cbc_encrypt(key: &[u8], iv: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, String> {
        cbc_encrypt(BCRYPT_3DES_ALGORITHM, key, iv, plaintext)
    }

    #[cfg(test)]
    pub fn dpapi_protect(data: &[u8]) -> Result<Vec<u8>, String> {
        use windows_sys::Win32::Security::Cryptography::CryptProtectData;
        unsafe {
            let input = CRYPT_INTEGER_BLOB {
                cbData: data.len() as u32,
                pbData: data.as_ptr() as *mut u8,
            };
            let mut output = CRYPT_INTEGER_BLOB {
                cbData: 0,
                pbData: ptr::null_mut(),
            };
            let ok = CryptProtectData(
                &input,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                0,
                &mut output,
            );
            if ok == 0 {
                return Err("CryptProtectData failed".to_string());
            }
            let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
            if !output.pbData.is_null() {
                LocalFree(output.pbData as *mut c_void);
            }
            Ok(slice)
        }
    }

    #[cfg(test)]
    pub fn aes_gcm_encrypt(
        key: &[u8],
        nonce: &[u8],
        plaintext: &[u8],
    ) -> Result<(Vec<u8>, [u8; 16]), String> {
        use windows_sys::Win32::Security::Cryptography::BCryptEncrypt;
        unsafe {
            let mut alg: BCRYPT_ALG_HANDLE = ptr::null_mut();
            let status =
                BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_AES_ALGORITHM, ptr::null(), 0);
            if status != 0 {
                return Err(format!("BCryptOpenAlgorithmProvider failed: {status:#x}"));
            }
            let status = BCryptSetProperty(
                alg,
                BCRYPT_CHAINING_MODE,
                BCRYPT_CHAIN_MODE_GCM as *const u8,
                32,
                0,
            );
            if status != 0 {
                BCryptCloseAlgorithmProvider(alg, 0);
                return Err(format!("BCryptSetProperty failed: {status:#x}"));
            }
            let mut hkey: BCRYPT_KEY_HANDLE = ptr::null_mut();
            let status = BCryptGenerateSymmetricKey(
                alg,
                &mut hkey,
                ptr::null_mut(),
                0,
                key.as_ptr(),
                key.len() as u32,
                0,
            );
            if status != 0 {
                BCryptCloseAlgorithmProvider(alg, 0);
                return Err(format!("BCryptGenerateSymmetricKey failed: {status:#x}"));
            }
            let mut tag = [0u8; 16];
            let mut auth_info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
                cbSize: std::mem::size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
                dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
                pbNonce: nonce.as_ptr() as *mut u8,
                cbNonce: nonce.len() as u32,
                pbTag: tag.as_mut_ptr(),
                cbTag: tag.len() as u32,
                ..Default::default()
            };
            let mut ciphertext = vec![0u8; plaintext.len()];
            let mut written: u32 = 0;
            let status = BCryptEncrypt(
                hkey,
                plaintext.as_ptr(),
                plaintext.len() as u32,
                (&mut auth_info as *mut BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO) as *const c_void,
                ptr::null_mut(),
                0,
                ciphertext.as_mut_ptr(),
                ciphertext.len() as u32,
                &mut written,
                0,
            );
            BCryptDestroyKey(hkey);
            BCryptCloseAlgorithmProvider(alg, 0);
            if status != 0 {
                return Err(format!("BCryptEncrypt failed: {status:#x}"));
            }
            ciphertext.truncate(written as usize);
            Ok((ciphertext, tag))
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod win_crypto {
    pub fn dpapi_unprotect(_data: &[u8]) -> Result<Vec<u8>, String> {
        Err("DPAPI non disponible hors Windows".to_string())
    }
    pub fn aes_gcm_decrypt(
        _key: &[u8],
        _nonce: &[u8],
        _ciphertext: &[u8],
        _tag: &[u8],
    ) -> Result<Vec<u8>, String> {
        Err("CNG non disponible hors Windows".to_string())
    }
    pub fn sha256(_data: &[u8]) -> Result<[u8; 32], String> {
        Err("CNG non disponible hors Windows".to_string())
    }
    pub fn sha1(_data: &[u8]) -> Result<[u8; 20], String> {
        Err("CNG non disponible hors Windows".to_string())
    }
    pub fn hmac_sha1(_key: &[u8], _data: &[u8]) -> Result<[u8; 20], String> {
        Err("CNG non disponible hors Windows".to_string())
    }
    pub fn pbkdf2_hmac_sha256(
        _password: &[u8],
        _salt: &[u8],
        _iterations: u64,
        _out_len: usize,
    ) -> Result<Vec<u8>, String> {
        Err("CNG non disponible hors Windows".to_string())
    }
    pub fn aes_cbc_decrypt(_key: &[u8], _iv: &[u8], _ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        Err("CNG non disponible hors Windows".to_string())
    }
    pub fn des3_cbc_decrypt(
        _key: &[u8],
        _iv: &[u8],
        _ciphertext: &[u8],
    ) -> Result<Vec<u8>, String> {
        Err("CNG non disponible hors Windows".to_string())
    }
}

// =============================================================================
// 7. HELPERS
// =============================================================================

fn is_importable_http_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with("https://") || trimmed.starts_with("http://")
}

fn webkit_us_to_unix_ms(webkit_us: i64) -> u64 {
    if webkit_us <= WEBKIT_EPOCH_OFFSET_US {
        return 0;
    }
    ((webkit_us - WEBKIT_EPOCH_OFFSET_US) / 1_000) as u64
}

fn webkit_us_to_unix_secs(webkit_us: i64) -> u64 {
    if webkit_us <= WEBKIT_EPOCH_OFFSET_US {
        return 0;
    }
    ((webkit_us - WEBKIT_EPOCH_OFFSET_US) / 1_000_000) as u64
}

fn webkit_us_to_unix_secs_f64(webkit_us: i64) -> f64 {
    if webkit_us <= WEBKIT_EPOCH_OFFSET_US {
        return 0.0;
    }
    ((webkit_us - WEBKIT_EPOCH_OFFSET_US) as f64) / 1_000_000.0
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn now_unix_secs_f64() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn read_i32_le(buf: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes([
        buf[offset],
        buf[offset + 1],
        buf[offset + 2],
        buf[offset + 3],
    ])
}

fn read_u32_le(buf: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        buf[offset],
        buf[offset + 1],
        buf[offset + 2],
        buf[offset + 3],
    ])
}

fn align4(n: usize) -> usize {
    (n + 3) & !3
}

fn file_uri_to_windows_path(uri: &str) -> String {
    let trimmed = uri.trim();
    let stripped = if let Some(rest) = trimmed.strip_prefix("file:///") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("file://") {
        rest
    } else {
        trimmed
    };
    percent_decode(stripped).replace('/', "\\")
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

// =============================================================================
// 8. UNIT TESTS (CHROME, FIREFOX, OPERA GX, SNSS, MOZL4, DPAPI+AES-GCM)
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn make_temp_test_dir(tag: &str) -> PathBuf {
        let seq = SNAPSHOT_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "chromanion-importer-test-{tag}-{}-{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn encode_mozlz4_uncompressed_literals(payload: &[u8]) -> Vec<u8> {
        // Valid raw LZ4 block consisting solely of literals (works for any payload length)
        let mut out = Vec::new();
        out.extend_from_slice(b"mozLz40\0");
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        if payload.len() < 15 {
            out.push(((payload.len() as u8) << 4) | 0);
        } else {
            out.push(0xF0);
            let mut rem = payload.len() - 15;
            while rem >= 255 {
                out.push(255);
                rem -= 255;
            }
            out.push(rem as u8);
        }
        out.extend_from_slice(payload);
        out
    }

    fn build_snss_fixture() -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"SNSS");
        buf.extend_from_slice(&3u32.to_le_bytes());

        let push_cmd = |buf: &mut Vec<u8>, id: u8, payload: &[u8]| {
            let size = (payload.len() + 1) as u16;
            buf.extend_from_slice(&size.to_le_bytes());
            buf.push(id);
            buf.extend_from_slice(payload);
        };

        let make_nav_pickle = |tab_id: i32, index: i32, url: &str, title: &str| -> Vec<u8> {
            let mut body = Vec::new();
            body.extend_from_slice(&tab_id.to_le_bytes());
            body.extend_from_slice(&index.to_le_bytes());
            let url_bytes = url.as_bytes();
            body.extend_from_slice(&(url_bytes.len() as u32).to_le_bytes());
            body.extend_from_slice(url_bytes);
            while body.len() % 4 != 0 {
                body.push(0);
            }
            let title_u16: Vec<u16> = title.encode_utf16().collect();
            body.extend_from_slice(&(title_u16.len() as u32).to_le_bytes());
            for ch in title_u16 {
                body.extend_from_slice(&ch.to_le_bytes());
            }
            while body.len() % 4 != 0 {
                body.push(0);
            }
            let mut full = Vec::new();
            full.extend_from_slice(&(body.len() as u32).to_le_bytes());
            full.extend_from_slice(&body);
            full
        };

        // Tab 10: pinned, 2 nav entries, selected index = 1 -> https://github.com/rust-lang
        let mut p = Vec::new();
        p.extend_from_slice(&1i32.to_le_bytes());
        p.extend_from_slice(&10i32.to_le_bytes());
        push_cmd(&mut buf, 0, &p);
        push_cmd(
            &mut buf,
            6,
            &make_nav_pickle(10, 0, "https://example.com/old", "Old"),
        );
        push_cmd(
            &mut buf,
            6,
            &make_nav_pickle(10, 1, "https://github.com/rust-lang", "Rust GitHub"),
        );
        let mut sel = Vec::new();
        sel.extend_from_slice(&10i32.to_le_bytes());
        sel.extend_from_slice(&1i32.to_le_bytes());
        push_cmd(&mut buf, 7, &sel);
        let mut pin = Vec::new();
        pin.extend_from_slice(&10i32.to_le_bytes());
        pin.push(1);
        push_cmd(&mut buf, 12, &pin);

        // Tab 11: open unpinned -> https://www.rust-lang.org/
        let mut p2 = Vec::new();
        p2.extend_from_slice(&1i32.to_le_bytes());
        p2.extend_from_slice(&11i32.to_le_bytes());
        push_cmd(&mut buf, 0, &p2);
        let mut idx2 = Vec::new();
        idx2.extend_from_slice(&11i32.to_le_bytes());
        idx2.extend_from_slice(&1i32.to_le_bytes());
        push_cmd(&mut buf, 2, &idx2);
        push_cmd(
            &mut buf,
            6,
            &make_nav_pickle(11, 0, "https://www.rust-lang.org/", "Rust Lang"),
        );

        // Tab 12: closed -> must NOT be returned
        let mut p3 = Vec::new();
        p3.extend_from_slice(&1i32.to_le_bytes());
        p3.extend_from_slice(&12i32.to_le_bytes());
        push_cmd(&mut buf, 0, &p3);
        push_cmd(
            &mut buf,
            6,
            &make_nav_pickle(12, 0, "https://closed.example.com/", "Closed"),
        );
        push_cmd(&mut buf, 16, &12i32.to_le_bytes());

        buf
    }

    #[test]
    fn snss_parser_extracts_open_pinned_tabs_and_skips_closed() {
        let snss = build_snss_fixture();
        let tabs = parse_snss_session(&snss);
        assert_eq!(tabs.len(), 2);
        assert_eq!(tabs[0].url, "https://github.com/rust-lang");
        assert_eq!(tabs[0].title, "Rust GitHub");
        assert!(tabs[0].pinned);
        assert_eq!(tabs[1].url, "https://www.rust-lang.org/");
        assert!(!tabs[1].pinned);
    }

    #[test]
    fn mozlz4_decompression_handles_literals_and_backreferences() {
        // Test pure literals
        let json = r#"{"windows":[{"tabs":[{"entries":[{"url":"https://mozilla.org","title":"Mozilla"}],"index":1,"pinned":true}]}]}"#;
        let encoded = encode_mozlz4_uncompressed_literals(json.as_bytes());
        let decoded = decompress_mozlz4(&encoded).unwrap();
        assert_eq!(decoded, json.as_bytes());

        // Test LZ4 backreference: "ABCD" followed by match of length 6 at offset 4 -> "ABCDABCDAB"
        let mut lz4 = Vec::new();
        lz4.extend_from_slice(b"mozLz40\0");
        lz4.extend_from_slice(&10u32.to_le_bytes());
        // token: 4 literals, match_len = 2 + 4 = 6
        lz4.push((4 << 4) | 2);
        lz4.extend_from_slice(b"ABCD");
        lz4.extend_from_slice(&4u16.to_le_bytes());
        let dec2 = decompress_mozlz4(&lz4).unwrap();
        assert_eq!(dec2, b"ABCDABCDAB");
    }

    #[test]
    fn firefox_full_profile_discovery_and_extraction() {
        let root = make_temp_test_dir("firefox");
        let ff_base = root.join("Mozilla").join("Firefox");
        let prof_dir = ff_base.join("Profiles").join("abc123.default-release");
        fs::create_dir_all(prof_dir.join("sessionstore-backups")).unwrap();

        fs::write(
            ff_base.join("profiles.ini"),
            "[Profile0]\nName=default-release\nIsRelative=1\nPath=Profiles/abc123.default-release\nDefault=1\n",
        )
        .unwrap();

        // places.sqlite
        {
            let conn = Connection::open(prof_dir.join("places.sqlite")).unwrap();
            conn.execute_batch(
                "CREATE TABLE moz_places (id INTEGER PRIMARY KEY, url TEXT, title TEXT, visit_count INTEGER, hidden INTEGER, last_visit_date INTEGER);
                 CREATE TABLE moz_bookmarks (id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER, parent INTEGER, position INTEGER, title TEXT, dateAdded INTEGER, guid TEXT);
                 INSERT INTO moz_places VALUES (1, 'https://www.mozilla.org/', 'Mozilla', 12, 0, 1760000000000000);
                 INSERT INTO moz_places VALUES (2, 'https://crates.io/', 'Crates.io', 5, 0, 1760000500000000);
                 INSERT INTO moz_bookmarks VALUES (1, 2, NULL, 0, 0, '', 0, 'root________');
                 INSERT INTO moz_bookmarks VALUES (2, 2, NULL, 1, 0, 'Barre personnelle', 0, 'toolbar_____');
                 INSERT INTO moz_bookmarks VALUES (3, 2, NULL, 2, 0, 'Dev', 0, 'devfolder___');
                 INSERT INTO moz_bookmarks VALUES (4, 1, 1, 2, 0, 'Mozilla Home', 1760000000000000, 'bm1_________');
                 INSERT INTO moz_bookmarks VALUES (5, 1, 2, 3, 0, 'Rust Crates', 1760000500000000, 'bm2_________');",
            )
            .unwrap();
        }

        // cookies.sqlite (future expiry)
        {
            let conn = Connection::open(prof_dir.join("cookies.sqlite")).unwrap();
            let future_expiry = (now_unix_secs_f64() as i64) + 86_400;
            conn.execute_batch(&format!(
                "CREATE TABLE moz_cookies (id INTEGER PRIMARY KEY, host TEXT, name TEXT, value TEXT, path TEXT, expiry INTEGER, isSecure INTEGER, isHttpOnly INTEGER, sameSite INTEGER, lastAccessed INTEGER);
                 INSERT INTO moz_cookies VALUES (1, '.example.org', 'ff_session', 'token123', '/', {future_expiry}, 1, 1, 1, 1760000000000000);
                 INSERT INTO moz_cookies VALUES (2, '.expired.org', 'old', 'nope', '/', 1000, 0, 0, 0, 1000);"
            ))
            .unwrap();
        }

        // recovery.jsonlz4
        let session_json = r#"{
            "windows": [{
                "tabs": [
                    {
                        "entries": [
                            {"url": "https://old.example.org", "title": "Old"},
                            {"url": "https://docs.rs/", "title": "Docs.rs"}
                        ],
                        "index": 2,
                        "pinned": true
                    },
                    {
                        "entries": [{"url": "about:preferences", "title": "Settings"}],
                        "index": 1,
                        "pinned": false
                    }
                ]
            }]
        }"#;
        fs::write(
            prof_dir.join("sessionstore-backups").join("recovery.jsonlz4"),
            encode_mozlz4_uncompressed_literals(session_json.as_bytes()),
        )
        .unwrap();

        let profiles = discover_browser_profiles_from_roots(None, Some(&root));
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].browser, BrowserKind::Firefox);
        assert!(profiles[0].has_bookmarks);
        assert!(profiles[0].has_cookies);
        assert!(profiles[0].has_open_tabs);

        let extracted = extract_profile_data(&profiles[0], &ImportOptions::default());
        assert_eq!(extracted.bookmarks.len(), 2);
        assert_eq!(extracted.bookmarks[0].folder, DEFAULT_BOOKMARK_FOLDER);
        assert_eq!(extracted.bookmarks[1].folder, "Dev");
        assert_eq!(extracted.history.len(), 2);
        assert_eq!(extracted.cookies.len(), 1);
        assert_eq!(extracted.cookies[0].name, "ff_session");
        assert_eq!(extracted.cookies[0].value, "token123");
        assert_eq!(extracted.open_tabs.len(), 1);
        assert_eq!(extracted.open_tabs[0].url, "https://docs.rs/");
        assert!(extracted.open_tabs[0].pinned);

        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn chrome_and_opera_gx_discovery_dpapi_cookies_bookmarks_history_tabs() {
        let local_root = make_temp_test_dir("chrome-local");
        let roaming_root = make_temp_test_dir("operagx-roaming");

        // --- Setup Chrome with real DPAPI + AES-256-GCM v10 cookie (DB v24 SHA256 prefix) + v20 cookie ---
        let chrome_ud = local_root.join("Google").join("Chrome").join("User Data");
        let chrome_def = chrome_ud.join("Default");
        fs::create_dir_all(chrome_def.join("Network")).unwrap();
        fs::create_dir_all(chrome_def.join("Sessions")).unwrap();

        let aes_key = [0x42u8; 32];
        let dpapi_encrypted = win_crypto::dpapi_protect(&aes_key).unwrap();
        let mut with_prefix = b"DPAPI".to_vec();
        with_prefix.extend_from_slice(&dpapi_encrypted);
        let enc_key_b64 = base64::engine::general_purpose::STANDARD.encode(&with_prefix);

        fs::write(
            chrome_ud.join("Local State"),
            serde_json::json!({
                "os_crypt": { "encrypted_key": enc_key_b64 },
                "profile": { "info_cache": { "Default": { "name": "Travail" } } }
            })
            .to_string(),
        )
        .unwrap();

        fs::write(
            chrome_def.join("Bookmarks"),
            serde_json::json!({
                "roots": {
                    "bookmark_bar": {
                        "type": "folder",
                        "children": [
                            { "type": "url", "name": "GitHub", "url": "https://github.com/", "date_added": "13380000000000000" }
                        ]
                    }
                }
            })
            .to_string(),
        )
        .unwrap();

        fs::write(
            chrome_def.join("Preferences"),
            serde_json::json!({
                "default_search_provider_data": {
                    "template_url_data": {
                        "url": "https://duckduckgo.com/?q={searchTerms}"
                    }
                }
            })
            .to_string(),
        )
        .unwrap();

        // Chrome History SQLite
        {
            let conn = Connection::open(chrome_def.join("History")).unwrap();
            conn.execute_batch(
                "CREATE TABLE urls (id INTEGER PRIMARY KEY, url TEXT, title TEXT, visit_count INTEGER, hidden INTEGER, last_visit_time INTEGER);
                 CREATE TABLE downloads (id INTEGER PRIMARY KEY, target_path TEXT, tab_url TEXT, total_bytes INTEGER, state INTEGER, start_time INTEGER, end_time INTEGER, mime_type TEXT);
                 CREATE TABLE downloads_url_chains (id INTEGER, chain_index INTEGER, url TEXT);
                 INSERT INTO urls VALUES (1, 'https://www.rust-lang.org/', 'Rust', 7, 0, 13400000000000000);
                 INSERT INTO downloads VALUES (1, 'C:\\Downloads\\installer.exe', 'https://example.com', 1024, 1, 13400000000000000, 13400000005000000, 'application/octet-stream');
                 INSERT INTO downloads_url_chains VALUES (1, 0, 'https://example.com/installer.exe');",
            )
            .unwrap();
        }

        // Chrome Network/Cookies SQLite (DB version 24 with SHA256(host_key) prefix)
        {
            let conn = Connection::open(chrome_def.join("Network").join("Cookies")).unwrap();
            let future_webkit =
                ((now_unix_secs_f64() as i64) + 86_400) * 1_000_000 + WEBKIT_EPOCH_OFFSET_US;
            let host = ".example.com";
            let hash = win_crypto::sha256(host.as_bytes()).unwrap();
            let mut plain = hash.to_vec();
            plain.extend_from_slice(b"secret_cookie_val");
            let nonce = [0x11u8; 12];
            let (ct, tag) = win_crypto::aes_gcm_encrypt(&aes_key, &nonce, &plain).unwrap();
            let mut v10_blob = b"v10".to_vec();
            v10_blob.extend_from_slice(&nonce);
            v10_blob.extend_from_slice(&ct);
            v10_blob.extend_from_slice(&tag);

            let v20_blob = b"v20_app_bound_opaque_payload_1234567890".to_vec();

            conn.execute_batch(
                "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT);
                 INSERT INTO meta VALUES ('version', '24');
                 CREATE TABLE cookies (host_key TEXT, name TEXT, value TEXT, encrypted_value BLOB, path TEXT, expires_utc INTEGER, is_secure INTEGER, is_httponly INTEGER, samesite INTEGER, has_expires INTEGER, last_access_utc INTEGER);",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO cookies VALUES (?1, ?2, '', ?3, '/', ?4, 1, 1, 1, 1, ?4)",
                rusqlite::params![host, "sid", v10_blob, future_webkit],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO cookies VALUES (?1, ?2, '', ?3, '/', ?4, 1, 1, 1, 1, ?4)",
                rusqlite::params![host, "appbound_sid", v20_blob, future_webkit],
            )
            .unwrap();
        }

        // Chrome SNSS Session
        fs::write(
            chrome_def.join("Sessions").join("Session_13400000000000000"),
            build_snss_fixture(),
        )
        .unwrap();

        // --- Setup Opera GX (root profile with Speed Dial + trash exclusion) ---
        let opera_gx_dir = roaming_root.join("Opera Software").join("Opera GX Stable");
        fs::create_dir_all(&opera_gx_dir).unwrap();
        fs::write(
            opera_gx_dir.join("Bookmarks"),
            serde_json::json!({
                "roots": {
                    "custom_root": {
                        "speedDial": {
                            "type": "folder",
                            "children": [
                                { "type": "url", "name": "Twitch", "url": "https://www.twitch.tv/", "date_added": "13380000000000000" }
                            ]
                        },
                        "trash": {
                            "type": "folder",
                            "children": [
                                { "type": "url", "name": "Deleted", "url": "https://deleted.example.com/" }
                            ]
                        }
                    }
                }
            })
            .to_string(),
        )
        .unwrap();

        let profiles =
            discover_browser_profiles_from_roots(Some(&local_root), Some(&roaming_root));
        assert_eq!(profiles.len(), 2);
        assert_eq!(profiles[0].browser, BrowserKind::Chrome);
        assert_eq!(profiles[0].profile_name, "Travail");
        assert_eq!(profiles[1].browser, BrowserKind::OperaGx);

        let chrome_opts = ImportOptions {
            search_engine: true,
            ..ImportOptions::default()
        };
        let chrome_data = extract_profile_data(&profiles[0], &chrome_opts);
        assert_eq!(chrome_data.bookmarks.len(), 1);
        assert_eq!(chrome_data.history.len(), 1);
        assert_eq!(chrome_data.downloads.len(), 1);
        assert_eq!(chrome_data.cookies.len(), 1);
        assert_eq!(chrome_data.cookies[0].name, "sid");
        assert_eq!(chrome_data.cookies[0].value, "secret_cookie_val");
        assert_eq!(chrome_data.cookies_skipped_app_bound, 1);
        assert_eq!(chrome_data.open_tabs.len(), 2);
        assert_eq!(
            chrome_data.search_engine_template.as_deref(),
            Some("https://duckduckgo.com/?q={}")
        );

        let gx_data = extract_profile_data(&profiles[1], &ImportOptions::default());
        assert_eq!(gx_data.bookmarks.len(), 1);
        assert_eq!(gx_data.bookmarks[0].url, "https://www.twitch.tv/");
        assert_eq!(gx_data.bookmarks[0].folder, "Speed Dial");

        let _ = fs::remove_dir_all(&local_root);
        let _ = fs::remove_dir_all(&roaming_root);
    }

    #[test]
    fn merge_imported_places_downloads_and_deferred_tabs_preserves_invariants() {
        use crate::downloads::DownloadManager;
        use crate::places::PlacesStore;
        use crate::state::{SessionState, TabLoadState};

        let mut places = PlacesStore::default();
        let added_bm = places.merge_imported_bookmarks(&[
            ImportedBookmark {
                url: "https://github.com/".to_string(),
                title: "GitHub".to_string(),
                folder: DEFAULT_BOOKMARK_FOLDER.to_string(),
                created_at_ms: 1_700_000_000_000,
            },
            ImportedBookmark {
                url: "https://github.com".to_string(), // duplicate normalized URL
                title: "GitHub Dup".to_string(),
                folder: "Dev".to_string(),
                created_at_ms: 1_700_000_001_000,
            },
        ]);
        assert_eq!(added_bm, 1);
        assert_eq!(places.bookmarks.len(), 1);

        let added_hist = places.merge_imported_history(&[
            ImportedHistoryEntry {
                url: "https://www.rust-lang.org/".to_string(),
                title: "Rust".to_string(),
                visit_count: 10,
                last_visited_ms: 1_700_000_050_000,
            },
            ImportedHistoryEntry {
                url: "https://docs.rs/".to_string(),
                title: "Docs.rs".to_string(),
                visit_count: 3,
                last_visited_ms: 1_700_000_090_000,
            },
        ]);
        assert_eq!(added_hist, 2);
        assert_eq!(places.history[0].url, "https://docs.rs/"); // newest first

        let mut dl = DownloadManager::default();
        let added_dl = dl.merge_imported_downloads(&[ImportedDownload {
            url: "https://example.com/app.zip".to_string(),
            filename: "app.zip".to_string(),
            file_path: "C:\\Users\\Test\\Downloads\\app.zip".to_string(),
            mime_type: "application/zip".to_string(),
            total_bytes: Some(4096),
            status: DownloadStatus::Completed,
            started_at: 1_700_000_000,
            completed_at: Some(1_700_000_005),
        }]);
        assert_eq!(added_dl, 1);
        assert_eq!(dl.items.len(), 1);

        let mut session = SessionState::new_default();
        let win_id = session.active_window_id;
        let orig_ws_id = session.window(win_id).unwrap().active_workspace_id;

        let (tab_count, ws_name, mutation) = session.import_deferred_tabs(
            win_id,
            &[
                ImportedTab {
                    url: "https://example.com/a".to_string(),
                    title: "Tab A".to_string(),
                    pinned: false,
                },
                ImportedTab {
                    url: "https://example.com/b".to_string(),
                    title: "Pinned B".to_string(),
                    pinned: true,
                },
            ],
            Some((
                "Import Chrome".to_string(),
                "svg:globe".to_string(),
                "blue".to_string(),
            )),
        );
        assert_eq!(tab_count, 2);
        assert_eq!(ws_name.as_deref(), Some("Import Chrome"));
        assert!(mutation.dirty);
        // Must NOT switch away from active workspace!
        assert_eq!(
            session.window(win_id).unwrap().active_workspace_id,
            orig_ws_id
        );
        let imported_ws = session
            .window(win_id)
            .unwrap()
            .workspaces
            .iter()
            .find(|w| w.name == "Import Chrome")
            .expect("Import Chrome workspace created");
        assert_eq!(imported_ws.tabs.len(), 2);
        assert!(imported_ws.tabs[0].pinned); // pinned sorted first
        assert!(imported_ws
            .tabs
            .iter()
            .all(|t| t.load_state == TabLoadState::Deferred));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn opera_gx_default_profile_locked_cookies_detected_and_chips_dedup() {
        use std::os::windows::fs::OpenOptionsExt;

        let roaming_root = make_temp_test_dir("operagx-lock");
        let gx_root = roaming_root.join("Opera Software").join("Opera GX Stable");
        let gx_def = gx_root.join("Default");
        fs::create_dir_all(gx_def.join("Network")).unwrap();

        let aes_key = [0x55u8; 32];
        let dpapi_encrypted = win_crypto::dpapi_protect(&aes_key).unwrap();
        let mut with_prefix = b"DPAPI".to_vec();
        with_prefix.extend_from_slice(&dpapi_encrypted);
        let enc_key_b64 = base64::engine::general_purpose::STANDARD.encode(&with_prefix);

        fs::write(
            gx_root.join("Local State"),
            serde_json::json!({ "os_crypt": { "encrypted_key": enc_key_b64 } }).to_string(),
        )
        .unwrap();

        let cookies_path = gx_def.join("Network").join("Cookies");
        let encrypt_v24 = |host: &str, val: &[u8], nonce_byte: u8| -> Vec<u8> {
            let hash = win_crypto::sha256(host.as_bytes()).unwrap();
            let mut plain = hash.to_vec();
            plain.extend_from_slice(val);
            let nonce = [nonce_byte; 12];
            let (ct, tag) = win_crypto::aes_gcm_encrypt(&aes_key, &nonce, &plain).unwrap();
            let mut blob = b"v10".to_vec();
            blob.extend_from_slice(&nonce);
            blob.extend_from_slice(&ct);
            blob.extend_from_slice(&tag);
            blob
        };

        {
            let conn = Connection::open(&cookies_path).unwrap();
            let now_wk = (now_unix_secs_f64() as i64) * 1_000_000 + WEBKIT_EPOCH_OFFSET_US;
            let future_wk = now_wk + 86_400 * 1_000_000;
            let expired_wk = now_wk - 3_600 * 1_000_000;

            conn.execute_batch(
                "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT);
                 INSERT INTO meta VALUES ('version', '24');
                 CREATE TABLE cookies (
                     host_key TEXT,
                     top_frame_site_key TEXT,
                     name TEXT,
                     value TEXT,
                     encrypted_value BLOB,
                     path TEXT,
                     expires_utc INTEGER,
                     is_secure INTEGER,
                     is_httponly INTEGER,
                     samesite INTEGER,
                     has_expires INTEGER,
                     last_access_utc INTEGER
                 );",
            )
            .unwrap();

            // Fresh first-party cookie (last_access = 500)
            conn.execute(
                "INSERT INTO cookies VALUES (?1, '', ?2, '', ?3, '/', ?4, 1, 1, 1, 1, 500)",
                rusqlite::params![".example.com", "sid", encrypt_v24(".example.com", b"fresh_session", 0x01), future_wk],
            )
            .unwrap();
            // Stale duplicate of same (host, name, path) (last_access = 100) -> must NOT overwrite fresh_session
            conn.execute(
                "INSERT INTO cookies VALUES (?1, '', ?2, '', ?3, '/', ?4, 1, 1, 1, 1, 100)",
                rusqlite::params![".example.com", "sid", encrypt_v24(".example.com", b"stale_session", 0x02), future_wk],
            )
            .unwrap();
            // Partitioned CHIPS third-party cookie (even newer last_access = 900) -> must be skipped
            conn.execute(
                "INSERT INTO cookies VALUES (?1, 'https://embedder.test', ?2, '', ?3, '/', ?4, 1, 1, 0, 1, 900)",
                rusqlite::params![".example.com", "sid", encrypt_v24(".example.com", b"chips_val", 0x03), future_wk],
            )
            .unwrap();
            // Session cookie (has_expires = 0, expires_utc = 0) -> must be kept
            conn.execute(
                "INSERT INTO cookies VALUES (?1, '', ?2, '', ?3, '/', 0, 1, 1, 1, 0, 400)",
                rusqlite::params!["app.example.com", "sess_only", encrypt_v24("app.example.com", b"live_sess", 0x04)],
            )
            .unwrap();
            // Expired cookie -> must be filtered out in SQL
            conn.execute(
                "INSERT INTO cookies VALUES (?1, '', ?2, '', ?3, '/', ?4, 1, 0, 1, 1, 300)",
                rusqlite::params![".example.com", "old_ck", encrypt_v24(".example.com", b"expired", 0x05), expired_wk],
            )
            .unwrap();
        }

        // Hold an exclusive Windows lock on Cookies (simulating running Opera GX)
        let lock_file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&cookies_path)
            .unwrap();

        let locked_profiles = discover_browser_profiles_from_roots(None, Some(&roaming_root));
        assert_eq!(locked_profiles.len(), 1);
        assert_eq!(locked_profiles[0].browser, BrowserKind::OperaGx);
        assert_eq!(locked_profiles[0].profile_name, "Default");
        assert!(locked_profiles[0].has_cookies);
        assert!(locked_profiles[0].cookies_locked);

        let locked_data = extract_profile_data(&locked_profiles[0], &ImportOptions::default());
        assert!(locked_data.cookies_locked);
        assert!(locked_data.cookies.is_empty());
        assert!(locked_data
            .warnings
            .iter()
            .any(|w| w.contains("Opera GX") && w.contains("verrouille")));

        // Release lock (simulating closing Opera GX)
        drop(lock_file);

        let unlocked_profiles = discover_browser_profiles_from_roots(None, Some(&roaming_root));
        assert_eq!(unlocked_profiles.len(), 1);
        assert!(!unlocked_profiles[0].cookies_locked);

        let data = extract_profile_data(&unlocked_profiles[0], &ImportOptions::default());
        assert!(!data.cookies_locked);
        assert_eq!(data.cookies.len(), 2);
        let sid = data.cookies.iter().find(|c| c.name == "sid").unwrap();
        assert_eq!(sid.value, "fresh_session");
        assert!(sid.expires_unix_secs.is_some());
        let sess = data.cookies.iter().find(|c| c.name == "sess_only").unwrap();
        assert_eq!(sess.value, "live_sess");
        assert!(sess.expires_unix_secs.is_none());

        let _ = fs::remove_dir_all(&roaming_root);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn chromium_and_firefox_password_import_extracts_and_reports_v20() {
        fn der_tlv(tag: u8, body: &[u8]) -> Vec<u8> {
            let mut out = vec![tag];
            if body.len() < 128 {
                out.push(body.len() as u8);
            } else {
                out.push(0x82);
                out.push(((body.len() >> 8) & 0xff) as u8);
                out.push((body.len() & 0xff) as u8);
            }
            out.extend_from_slice(body);
            out
        }
        fn pkcs7_pad(data: &[u8], block: usize) -> Vec<u8> {
            let pad = block - (data.len() % block);
            let mut out = data.to_vec();
            out.extend(std::iter::repeat_n(pad as u8, pad));
            out
        }

        // --- 1. Chromium (Chrome) Login Data + Login Data For Account ---
        let local_root = std::env::temp_dir().join(format!(
            "chromanion-pw-imp-chrome-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&local_root);
        let chrome_ud = local_root.join("Google").join("Chrome").join("User Data");
        let chrome_def = chrome_ud.join("Default");
        fs::create_dir_all(&chrome_def).unwrap();

        let aes_key = [0x5Au8; 32];
        let protected_key = win_crypto::dpapi_protect(&aes_key).unwrap();
        let mut with_prefix = b"DPAPI".to_vec();
        with_prefix.extend_from_slice(&protected_key);
        let local_state = serde_json::json!({
            "os_crypt": {
                "encrypted_key": base64::engine::general_purpose::STANDARD.encode(with_prefix),
            }
        });
        fs::write(chrome_ud.join("Local State"), local_state.to_string()).unwrap();

        let enc_v10 = |plain: &[u8], n: u8| -> Vec<u8> {
            let nonce = [n; 12];
            let (ct, tag) = win_crypto::aes_gcm_encrypt(&aes_key, &nonce, plain).unwrap();
            let mut blob = b"v10".to_vec();
            blob.extend_from_slice(&nonce);
            blob.extend_from_slice(&ct);
            blob.extend_from_slice(&tag);
            blob
        };

        {
            let conn = Connection::open(chrome_def.join("Login Data")).unwrap();
            conn.execute_batch(
                "CREATE TABLE logins (
                    origin_url TEXT NOT NULL,
                    action_url TEXT,
                    username_value TEXT,
                    password_value BLOB,
                    date_created INTEGER NOT NULL,
                    date_last_used INTEGER NOT NULL,
                    blacklisted_by_user INTEGER NOT NULL
                );",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO logins VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)",
                rusqlite::params![
                    "https://github.com/login",
                    "https://github.com/session",
                    "alex@example.com",
                    enc_v10(b"ChromeSecret!2026", 0x11),
                    WEBKIT_EPOCH_OFFSET_US + 1_700_000_000_000_000i64,
                    WEBKIT_EPOCH_OFFSET_US + 1_700_000_100_000_000i64,
                ],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO logins VALUES (?1, '', ?2, ?3, 0, 0, 0)",
                rusqlite::params![
                    "https://appbound.example.com/",
                    "locked-user",
                    b"v20012345678901234567890123456789012".to_vec(),
                ],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO logins VALUES (?1, '', '', ?2, 0, 0, 1)",
                rusqlite::params!["https://never-chrome.example.com/", Vec::<u8>::new()],
            )
            .unwrap();
        }
        {
            let conn = Connection::open(chrome_def.join("Login Data For Account")).unwrap();
            conn.execute_batch(
                "CREATE TABLE logins (
                    origin_url TEXT NOT NULL,
                    action_url TEXT,
                    username_value TEXT,
                    password_value BLOB,
                    date_created INTEGER NOT NULL,
                    date_last_used INTEGER NOT NULL,
                    blacklisted_by_user INTEGER NOT NULL
                );",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO logins VALUES (?1, '', ?2, ?3, 0, 0, 0)",
                rusqlite::params![
                    "https://gitlab.com/users/sign_in",
                    "alex-gl",
                    enc_v10(b"SyncedAcctPass#77", 0x22),
                ],
            )
            .unwrap();
        }

        let chrome_profiles = discover_browser_profiles_from_roots(Some(&local_root), None);
        assert_eq!(chrome_profiles.len(), 1);
        assert!(chrome_profiles[0].has_passwords);
        assert!(!chrome_profiles[0].passwords_locked);

        let chrome_opts = ImportOptions {
            bookmarks: false,
            history: false,
            cookies: false,
            passwords: true,
            open_tabs: false,
            tabs_in_new_workspace: false,
            downloads: false,
            search_engine: false,
        };
        let chrome_data = extract_profile_data(&chrome_profiles[0], &chrome_opts);
        assert_eq!(chrome_data.passwords.len(), 2);
        assert_eq!(chrome_data.passwords_skipped_app_bound, 1);
        assert!(chrome_data
            .passwords
            .iter()
            .any(|p| p.username == "alex@example.com" && p.password == "ChromeSecret!2026"));
        assert!(chrome_data
            .passwords
            .iter()
            .any(|p| p.username == "alex-gl" && p.password == "SyncedAcctPass#77"));
        assert_eq!(chrome_data.never_save_domains, vec!["never-chrome.example.com"]);
        let _ = fs::remove_dir_all(&local_root);

        // --- 2. Firefox (PBES2 PBKDF2-HMAC-SHA256 + AES-256-CBC key4.db + 3DES logins.json) ---
        let ff_dir = std::env::temp_dir().join(format!(
            "chromanion-pw-imp-ff-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&ff_dir);
        fs::create_dir_all(&ff_dir).unwrap();

        let global_salt = [0x13u8; 20];
        let hp = win_crypto::sha1(&global_salt).unwrap();
        let des3_master = [0x37u8; 24];

        let build_pbes2_blob = |plaintext: &[u8], salt_byte: u8, iv_byte: u8| -> Vec<u8> {
            let entry_salt = [salt_byte; 32];
            let iv14 = [iv_byte; 14];
            let mut full_iv = vec![0x04u8, 0x0eu8];
            full_iv.extend_from_slice(&iv14);
            let derived = win_crypto::pbkdf2_hmac_sha256(&hp, &entry_salt, 10, 32).unwrap();
            let ct = win_crypto::aes_cbc_encrypt(&derived, &full_iv, &pkcs7_pad(plaintext, 16))
                .unwrap();

            let oid_pbes2 = der_tlv(0x06, &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05, 0x0d]);
            let oid_pbkdf2 = der_tlv(0x06, &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05, 0x0c]);
            let oid_aes256 = der_tlv(0x06, &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x01, 0x2a]);
            let mut kp = Vec::new();
            kp.extend_from_slice(&der_tlv(0x04, &entry_salt));
            kp.extend_from_slice(&der_tlv(0x02, &[10]));
            kp.extend_from_slice(&der_tlv(0x02, &[32]));
            let mut kdf_seq = Vec::new();
            kdf_seq.extend_from_slice(&oid_pbkdf2);
            kdf_seq.extend_from_slice(&der_tlv(0x30, &kp));
            let mut enc_seq = Vec::new();
            enc_seq.extend_from_slice(&oid_aes256);
            enc_seq.extend_from_slice(&der_tlv(0x04, &iv14));
            let mut p2_params = Vec::new();
            p2_params.extend_from_slice(&der_tlv(0x30, &kdf_seq));
            p2_params.extend_from_slice(&der_tlv(0x30, &enc_seq));
            let mut alg_id = Vec::new();
            alg_id.extend_from_slice(&oid_pbes2);
            alg_id.extend_from_slice(&der_tlv(0x30, &p2_params));
            let mut outer = Vec::new();
            outer.extend_from_slice(&der_tlv(0x30, &alg_id));
            outer.extend_from_slice(&der_tlv(0x04, &ct));
            der_tlv(0x30, &outer)
        };

        {
            let conn = Connection::open(ff_dir.join("key4.db")).unwrap();
            conn.execute_batch(
                "CREATE TABLE metadata (id TEXT, item1 BLOB, item2 BLOB);
                 CREATE TABLE nssPrivate (a11 BLOB, a102 BLOB);",
            )
            .unwrap();
            let check_blob = build_pbes2_blob(b"password-check", 0x41, 0x51);
            let key_blob = build_pbes2_blob(&des3_master, 0x42, 0x52);
            let cka_id: Vec<u8> = vec![
                0xf8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1,
            ];
            conn.execute(
                "INSERT INTO metadata VALUES ('password', ?1, ?2)",
                rusqlite::params![global_salt.to_vec(), check_blob],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO nssPrivate VALUES (?1, ?2)",
                rusqlite::params![key_blob, cka_id],
            )
            .unwrap();
        }

        let enc_ff_field = |text: &str, iv_byte: u8| -> String {
            let iv8 = [iv_byte; 8];
            let ct = win_crypto::des3_cbc_encrypt(
                &des3_master,
                &iv8,
                &pkcs7_pad(text.as_bytes(), 8),
            )
            .unwrap();
            let key_id = der_tlv(0x04, &[0xf8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
            let oid_3des = der_tlv(0x06, &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x03, 0x07]);
            let mut alg = Vec::new();
            alg.extend_from_slice(&oid_3des);
            alg.extend_from_slice(&der_tlv(0x04, &iv8));
            let mut body = Vec::new();
            body.extend_from_slice(&key_id);
            body.extend_from_slice(&der_tlv(0x30, &alg));
            body.extend_from_slice(&der_tlv(0x04, &ct));
            base64::engine::general_purpose::STANDARD.encode(der_tlv(0x30, &body))
        };

        let logins_json = serde_json::json!({
            "logins": [
                {
                    "hostname": "https://mozilla.org",
                    "formSubmitURL": "https://mozilla.org/login",
                    "encryptedUsername": enc_ff_field("ff-user@example.org", 0x61),
                    "encryptedPassword": enc_ff_field("FirefoxVault!42", 0x62),
                    "timeCreated": 1700000000000u64,
                    "timeLastUsed": 1700000050000u64
                }
            ],
            "disabledHosts": ["https://bank.mozilla.test"]
        });
        fs::write(ff_dir.join("logins.json"), logins_json.to_string()).unwrap();

        let ff_det = inspect_custom_profile(BrowserKind::Firefox, &ff_dir).unwrap();
        assert!(ff_det.has_passwords);
        let ff_data = extract_profile_data(&ff_det, &chrome_opts);
        assert_eq!(ff_data.passwords.len(), 1);
        assert_eq!(ff_data.passwords[0].username, "ff-user@example.org");
        assert_eq!(ff_data.passwords[0].password, "FirefoxVault!42");
        assert_eq!(ff_data.never_save_domains, vec!["bank.mozilla.test"]);

        let _ = fs::remove_dir_all(&ff_dir);
    }
}
