use crate::search_suggest::{
    default_search_keywords, normalize_search_keywords, resolve_keyword_address, SearchKeyword,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const NEWTAB_URL: &str = "chromanion://newtab";
pub const SETTINGS_URL: &str = "chromanion://settings";
pub const EXTENSIONS_URL: &str = "chromanion://extensions";
pub const BOOKMARKS_URL: &str = "chromanion://bookmarks";
pub const HISTORY_URL: &str = "chromanion://history";
pub const DOWNLOADS_URL: &str = "chromanion://downloads";
pub const PASSWORDS_URL: &str = "chromanion://passwords";
pub const TASKS_URL: &str = "chromanion://tasks";
pub const ABOUT_URL: &str = "chromanion://about";
pub const DEFAULT_SEARCH_TEMPLATE: &str = "https://www.google.com/search?q={}";
pub const DEFAULT_MEMORY_SAVER_TIMEOUT_SECS: u64 = 1800; // 30 minutes (Chromanion spec)

pub const WORKSPACE_COLORS: &[&str] = &[
    "blue", "indigo", "purple", "fuchsia", "pink", "rose", "red", "orange", "amber", "yellow",
    "lime", "green", "emerald", "teal", "cyan", "slate",
];

pub const NEWTAB_WALLPAPER_PRESETS: &[&str] = &[
    "aurora",
    "ocean",
    "slate",
    "dusk",
    "forest",
    "amber",
    "cobalt",
    "mist",
    "quartz",
    "midnight",
];

pub const NEWTAB_WALLPAPER_GALLERY: &[&str] = &[
    "alpine",
    "forest",
    "dunes",
    "fjord",
    "cosmos",
    "alabaster",
];

pub const MAX_NEWTAB_TILES: usize = 24;

pub fn normalize_newtab_wallpaper_preset(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    if NEWTAB_WALLPAPER_PRESETS.contains(&lower.as_str()) {
        lower
    } else {
        "aurora".to_string()
    }
}

pub fn normalize_newtab_wallpaper_gallery(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    if NEWTAB_WALLPAPER_GALLERY.contains(&lower.as_str()) {
        lower
    } else {
        "alpine".to_string()
    }
}

pub fn normalize_newtab_wallpaper_color(raw: &str) -> Option<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    let hex = trimmed.strip_prefix('#')?;
    if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(format!("#{hex}"));
    }
    if hex.len() == 3 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        let mut expanded = String::with_capacity(7);
        expanded.push('#');
        for ch in hex.chars() {
            expanded.push(ch);
            expanded.push(ch);
        }
        return Some(expanded);
    }
    None
}

pub fn normalize_newtab_tile_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("javascript:")
        || lower.starts_with("data:")
        || lower.starts_with("vbscript:")
    {
        return None;
    }
    if lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("chromanion://")
    {
        return Some(trimmed.to_string());
    }
    if !trimmed.chars().any(char::is_whitespace) && trimmed.contains('.') {
        return Some(format!("https://{trimmed}"));
    }
    None
}

pub fn normalize_newtab_tile_icon(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("svg:") {
        let id = trimmed.strip_prefix("svg:")?.trim();
        if id.is_empty()
            || id.len() > 24
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return None;
        }
        return Some(format!("svg:{id}"));
    }
    Some(trimmed.chars().take(8).collect())
}

pub fn normalize_newtab_greeting(raw: &str) -> String {
    raw.trim().chars().take(60).collect()
}

pub fn default_newtab_starter_tiles() -> Vec<NewTabTile> {
    vec![
        NewTabTile {
            id: 1,
            title: "Wikipedia".to_string(),
            url: "https://www.wikipedia.org".to_string(),
            icon: None,
            color: None,
        },
        NewTabTile {
            id: 2,
            title: "GitHub".to_string(),
            url: "https://github.com".to_string(),
            icon: None,
            color: None,
        },
        NewTabTile {
            id: 3,
            title: "Rust".to_string(),
            url: "https://www.rust-lang.org".to_string(),
            icon: None,
            color: None,
        },
        NewTabTile {
            id: 4,
            title: "MDN Web Docs".to_string(),
            url: "https://developer.mozilla.org".to_string(),
            icon: None,
            color: None,
        },
    ]
}

/// Validates a workspace color: either a known named preset in `WORKSPACE_COLORS`
/// or a CSS hex color (`#rrggbb` or `#rgb`, normalized to lowercase `#rrggbb`).
pub fn normalize_workspace_color(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if WORKSPACE_COLORS.contains(&lower.as_str()) {
        return Some(lower);
    }
    if let Some(hex) = lower.strip_prefix('#') {
        if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(format!("#{hex}"));
        }
        if hex.len() == 3 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            let mut expanded = String::with_capacity(7);
            expanded.push('#');
            for ch in hex.chars() {
                expanded.push(ch);
                expanded.push(ch);
            }
            return Some(expanded);
        }
    }
    None
}

fn sanitize_workspace_icon(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(32).collect())
}

/// Validates an accent color preference: `"workspace"` (follow active workspace)
/// or any valid workspace color / CSS hex (`#rrggbb`).
pub fn normalize_accent_mode(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("workspace") {
        return Some("workspace".to_string());
    }
    normalize_workspace_color(trimmed)
}

/// Normalizes a domain pattern for the memory-saver exclusion list.
/// Accepts bare hosts (`mail.google.com`), wildcard forms (`*.slack.com`),
/// or full URLs (`https://calendar.google.com/calendar/u/0`).
pub fn normalize_domain_pattern(raw: &str) -> Option<String> {
    let mut s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
    {
        s = rest.to_string();
    }
    if let Some(idx) = s.find(['/', '?', '#']) {
        s.truncate(idx);
    }
    if let Some(at) = s.rfind('@') {
        s = s[at + 1..].to_string();
    }
    if !s.starts_with('[') {
        if let Some((host, port)) = s.rsplit_once(':') {
            if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) {
                s = host.to_string();
            }
        }
    }
    while let Some(rest) = s.strip_prefix("*.") {
        s = rest.to_string();
    }
    let cleaned = s.trim_matches('.').to_string();
    if cleaned.is_empty() || cleaned.len() > 253 {
        return None;
    }
    if cleaned != "localhost" && !cleaned.contains('.') {
        return None;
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
    Some(cleaned)
}

/// Returns `true` if `url`'s host matches any excluded domain (exact match or subdomain).
pub fn is_url_excluded_from_memory_saver(url: &str, excluded_domains: &[String]) -> bool {
    if excluded_domains.is_empty() {
        return false;
    }
    let Some(host) = normalize_domain_pattern(url) else {
        return false;
    };
    excluded_domains.iter().any(|pat| {
        let p = pat.as_str();
        host == p
            || (host.len() > p.len()
                && host.ends_with(p)
                && host.as_bytes()[host.len() - p.len() - 1] == b'.')
    })
}

/// Normalizes a configured home page URL. Empty or invalid values fall back to `chromanion://newtab`.
pub fn normalize_home_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(NEWTAB_URL) {
        return NEWTAB_URL.to_string();
    }
    if trimmed.starts_with("https://")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("chromanion://")
        || trimmed.starts_with("file://")
    {
        return trimmed.to_string();
    }
    if !trimmed.chars().any(char::is_whitespace) && trimmed.contains('.') {
        return format!("https://{trimmed}");
    }
    NEWTAB_URL.to_string()
}

/// Returns `true` if `host` is a local or private network address that should never be forced to HTTPS.
pub fn is_local_or_private_host(host: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    let bare = h.trim_start_matches('[').trim_end_matches(']');
    if bare == "localhost"
        || bare == "127.0.0.1"
        || bare == "::1"
        || bare.ends_with(".localhost")
        || bare.ends_with(".local")
        || bare.ends_with(".internal")
    {
        return true;
    }
    if bare.starts_with("127.") || bare.starts_with("10.") || bare.starts_with("192.168.") {
        return true;
    }
    if let Some(rest) = bare.strip_prefix("172.") {
        if let Some(oct2) = rest.split('.').next().and_then(|p| p.parse::<u8>().ok()) {
            if (16..=31).contains(&oct2) {
                return true;
            }
        }
    }
    false
}

/// Upgrades an external `http://` URL to `https://` when HTTPS-Only mode is active,
/// exempting localhost, `.local`, and private LAN addresses.
pub fn upgrade_url_https_if_needed(url: &str, https_only: bool) -> String {
    if !https_only {
        return url.to_string();
    }
    let Some(rest) = url.strip_prefix("http://") else {
        return url.to_string();
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if host_port.starts_with('[') {
        host_port
            .find(']')
            .map(|i| &host_port[..=i])
            .unwrap_or(host_port)
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    };
    if host.is_empty() || is_local_or_private_host(host) {
        return url.to_string();
    }
    format!("https://{rest}")
}

pub const ZOOM_STEPS: &[u16] = &[50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300];

/// Steps a zoom percentage up (`delta > 0`) or down (`delta < 0`) along standard browser zoom stops.
pub fn step_zoom_percent(current: u16, delta: i32) -> u16 {
    if delta > 0 {
        ZOOM_STEPS
            .iter()
            .copied()
            .find(|&z| z > current)
            .unwrap_or(*ZOOM_STEPS.last().unwrap())
    } else if delta < 0 {
        ZOOM_STEPS
            .iter()
            .rev()
            .copied()
            .find(|&z| z < current)
            .unwrap_or(*ZOOM_STEPS.first().unwrap())
    } else {
        current.clamp(50, 300)
    }
}

/// Cleans and deduplicates configured startup page URLs (max 20).
pub fn normalize_startup_urls(raw_urls: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for raw in raw_urls {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resolved = if trimmed.starts_with("http://")
            || trimmed.starts_with("https://")
            || trimmed.starts_with("chromanion://")
            || trimmed.starts_with("file://")
        {
            trimmed.to_string()
        } else if !trimmed.chars().any(char::is_whitespace) && trimmed.contains('.') {
            format!("https://{trimmed}")
        } else {
            continue;
        };
        if !out
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(&resolved))
        {
            out.push(resolved);
            if out.len() >= 20 {
                break;
            }
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LayoutMode {
    #[default]
    Left,
    Right,
    Top,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceDisplayMode {
    #[default]
    Selector,
    Sidebar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StartupBehavior {
    #[default]
    RestoreSession,
    NewTab,
    SpecificPages,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiDensity {
    Compact,
    #[default]
    Default,
    Comfortable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NewTabPosition {
    #[default]
    AtEnd,
    NextToActive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CloseTabFocus {
    #[default]
    Adjacent,
    LastActive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TrackingPreventionLevel {
    None,
    Basic,
    #[default]
    Balanced,
    Strict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NewTabWallpaperMode {
    #[default]
    None,
    Solid,
    Gradient,
    Gallery,
    CustomImage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NewTabTileStyle {
    #[default]
    Compact,
    Cards,
    Icons,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NewTabTilesSource {
    #[default]
    Auto,
    Custom,
    Bookmarks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NewTabHeaderMode {
    #[default]
    Brand,
    Clock,
    Minimal,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NewTabLayoutAlign {
    #[default]
    Center,
    Top,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewTabTile {
    pub id: u64,
    pub title: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TabLoadState {
    #[default]
    Deferred,
    Loading,
    Loaded,
    Internal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabGroup {
    pub id: u64,
    pub title: String,
    #[serde(default = "default_workspace_color")]
    pub color: String,
    #[serde(default)]
    pub collapsed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tab {
    pub id: u64,
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favicon_key: Option<String>,
    #[serde(skip)]
    pub favicon_url: Option<String>,
    #[serde(skip)]
    pub load_state: TabLoadState,
    #[serde(skip)]
    pub last_active_at: Option<Instant>,
    #[serde(skip)]
    pub is_audible: bool,
    #[serde(skip)]
    pub is_muted: bool,
    #[serde(skip)]
    pub in_pip: bool,
    #[serde(skip)]
    pub zoom_percent: Option<u16>,
    #[serde(skip)]
    pub auto_unloaded: bool,
}

impl Tab {
    pub fn new_internal(id: u64) -> Self {
        Self {
            id,
            url: NEWTAB_URL.to_string(),
            title: "Nouvel onglet".to_string(),
            pinned: false,
            group_id: None,
            favicon_key: None,
            favicon_url: None,
            load_state: TabLoadState::Internal,
            last_active_at: Some(Instant::now()),
            is_audible: false,
            is_muted: false,
            in_pip: false,
            zoom_percent: None,
            auto_unloaded: false,
        }
    }

    pub fn from_url(id: u64, url: String, background: bool) -> Self {
        let normalized_url = if url.trim().is_empty() {
            NEWTAB_URL.to_string()
        } else {
            url
        };
        let internal = is_internal_url(&normalized_url);
        let initial_title = if internal {
            internal_page_title(&normalized_url).to_string()
        } else {
            normalized_url
                .strip_prefix("https://")
                .or_else(|| normalized_url.strip_prefix("http://"))
                .unwrap_or(&normalized_url)
                .trim_end_matches('/')
                .to_string()
        };
        Self {
            id,
            url: normalized_url,
            title: initial_title,
            pinned: false,
            group_id: None,
            favicon_key: None,
            favicon_url: None,
            load_state: if internal {
                TabLoadState::Internal
            } else {
                TabLoadState::Deferred
            },
            last_active_at: if background {
                None
            } else {
                Some(Instant::now())
            },
            is_audible: false,
            is_muted: false,
            in_pip: false,
            zoom_percent: None,
            auto_unloaded: false,
        }
    }

    pub fn is_internal(&self) -> bool {
        is_internal_url(&self.url)
    }

    pub fn display_title(&self) -> String {
        if !self.title.trim().is_empty() {
            return self.title.clone();
        }
        if self.is_internal() {
            return internal_page_title(&self.url).to_string();
        }
        self.url
            .strip_prefix("https://")
            .or_else(|| self.url.strip_prefix("http://"))
            .unwrap_or(&self.url)
            .trim_end_matches('/')
            .to_string()
    }
}

pub const SPLIT_RATIO_MIN: f64 = 0.20;
pub const SPLIT_RATIO_MAX: f64 = 0.80;
pub const SPLIT_COL3_MIN_GAP: f64 = 0.16;

pub fn default_split_ratio() -> f64 {
    0.5
}

pub fn default_split_col_ratio_2() -> f64 {
    0.6667
}

pub fn normalize_split_ratio(ratio: f64) -> f64 {
    if !ratio.is_finite() {
        return default_split_ratio();
    }
    ratio.clamp(SPLIT_RATIO_MIN, SPLIT_RATIO_MAX)
}

pub fn normalize_split_col3_ratios(r1: f64, r2: f64) -> (f64, f64) {
    let a = if r1.is_finite() {
        r1.clamp(0.18, 0.64)
    } else {
        1.0 / 3.0
    };
    let b = if r2.is_finite() {
        r2.clamp((a + SPLIT_COL3_MIN_GAP).min(0.82), 0.84)
    } else {
        (2.0 / 3.0_f64).max(a + SPLIT_COL3_MIN_GAP)
    };
    (a, b)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitPane {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitEdge {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SplitLayoutKind {
    #[default]
    Columns2,
    Rows2,
    Columns3,
    LeftMainRightStack,
    RightMainLeftStack,
    Grid4,
}

impl SplitLayoutKind {
    pub fn pane_count(self) -> usize {
        match self {
            SplitLayoutKind::Columns2 | SplitLayoutKind::Rows2 => 2,
            SplitLayoutKind::Columns3
            | SplitLayoutKind::LeftMainRightStack
            | SplitLayoutKind::RightMainLeftStack => 3,
            SplitLayoutKind::Grid4 => 4,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SplitDropAction {
    ReplacePane {
        pane_index: usize,
    },
    Edge {
        edge: SplitEdge,
        #[serde(default)]
        target_pane: Option<usize>,
    },
    TemplateSlot {
        layout: SplitLayoutKind,
        slot_index: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SplitViewState {
    pub layout: SplitLayoutKind,
    pub pane_tab_ids: Vec<u64>,
    pub col_ratio: f64,
    pub col_ratio_2: f64,
    pub row_ratio: f64,
}

impl SplitViewState {
    pub fn new(layout: SplitLayoutKind, pane_tab_ids: Vec<u64>) -> Self {
        let (col_ratio, col_ratio_2) = match layout {
            SplitLayoutKind::Columns3 => (1.0 / 3.0, 2.0 / 3.0),
            _ => (0.5, 2.0 / 3.0),
        };
        Self {
            layout,
            pane_tab_ids,
            col_ratio,
            col_ratio_2,
            row_ratio: 0.5,
        }
    }

    pub fn contains_tab(&self, tab_id: u64) -> bool {
        self.pane_tab_ids.contains(&tab_id)
    }

    pub fn pane_index_of(&self, tab_id: u64) -> Option<usize> {
        self.pane_tab_ids.iter().position(|&id| id == tab_id)
    }

    pub fn normalize_ratios(&mut self) {
        if self.layout == SplitLayoutKind::Columns3 {
            let (r1, r2) = normalize_split_col3_ratios(self.col_ratio, self.col_ratio_2);
            self.col_ratio = r1;
            self.col_ratio_2 = r2;
        } else {
            self.col_ratio = normalize_split_ratio(self.col_ratio);
            self.col_ratio_2 = default_split_col_ratio_2();
        }
        self.row_ratio = normalize_split_ratio(self.row_ratio);
    }

    /// Gracefully removes `tab_id` from this layout, stepping down the grid topology
    /// (4 -> 3 -> 2 -> None) while preserving spatial continuity.
    pub fn remove_tab(mut self, tab_id: u64) -> Option<Self> {
        let Some(pos) = self.pane_index_of(tab_id) else {
            return Some(self);
        };
        match self.layout {
            SplitLayoutKind::Columns2 | SplitLayoutKind::Rows2 => None,
            SplitLayoutKind::Columns3 => {
                self.pane_tab_ids.remove(pos);
                if self.pane_tab_ids.len() < 2 {
                    return None;
                }
                self.layout = SplitLayoutKind::Columns2;
                self.col_ratio = 0.5;
                Some(self)
            }
            SplitLayoutKind::LeftMainRightStack => {
                if self.pane_tab_ids.len() < 3 {
                    return None;
                }
                if pos == 0 {
                    self.pane_tab_ids = vec![self.pane_tab_ids[1], self.pane_tab_ids[2]];
                    self.layout = SplitLayoutKind::Rows2;
                } else {
                    let other_right = if pos == 1 {
                        self.pane_tab_ids[2]
                    } else {
                        self.pane_tab_ids[1]
                    };
                    self.pane_tab_ids = vec![self.pane_tab_ids[0], other_right];
                    self.layout = SplitLayoutKind::Columns2;
                }
                Some(self)
            }
            SplitLayoutKind::RightMainLeftStack => {
                if self.pane_tab_ids.len() < 3 {
                    return None;
                }
                if pos == 2 {
                    self.pane_tab_ids = vec![self.pane_tab_ids[0], self.pane_tab_ids[1]];
                    self.layout = SplitLayoutKind::Rows2;
                } else {
                    let other_left = if pos == 0 {
                        self.pane_tab_ids[1]
                    } else {
                        self.pane_tab_ids[0]
                    };
                    self.pane_tab_ids = vec![other_left, self.pane_tab_ids[2]];
                    self.layout = SplitLayoutKind::Columns2;
                }
                Some(self)
            }
            SplitLayoutKind::Grid4 => {
                if self.pane_tab_ids.len() < 4 {
                    return None;
                }
                match pos {
                    0 => {
                        self.pane_tab_ids =
                            vec![self.pane_tab_ids[2], self.pane_tab_ids[1], self.pane_tab_ids[3]];
                        self.layout = SplitLayoutKind::LeftMainRightStack;
                    }
                    2 => {
                        self.pane_tab_ids =
                            vec![self.pane_tab_ids[0], self.pane_tab_ids[1], self.pane_tab_ids[3]];
                        self.layout = SplitLayoutKind::LeftMainRightStack;
                    }
                    1 => {
                        self.pane_tab_ids =
                            vec![self.pane_tab_ids[0], self.pane_tab_ids[2], self.pane_tab_ids[3]];
                        self.layout = SplitLayoutKind::RightMainLeftStack;
                    }
                    _ => {
                        self.pane_tab_ids =
                            vec![self.pane_tab_ids[0], self.pane_tab_ids[2], self.pane_tab_ids[1]];
                        self.layout = SplitLayoutKind::RightMainLeftStack;
                    }
                }
                Some(self)
            }
        }
    }
}

impl<'de> Deserialize<'de> for SplitViewState {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct RawSplitView {
            #[serde(default)]
            layout: Option<SplitLayoutKind>,
            #[serde(default)]
            pane_tab_ids: Option<Vec<u64>>,
            #[serde(default)]
            col_ratio: Option<f64>,
            #[serde(default)]
            col_ratio_2: Option<f64>,
            #[serde(default)]
            row_ratio: Option<f64>,
            #[serde(default)]
            left_tab_id: Option<u64>,
            #[serde(default)]
            right_tab_id: Option<u64>,
            #[serde(default)]
            ratio: Option<f64>,
        }

        let raw = RawSplitView::deserialize(deserializer)?;
        let pane_tab_ids = if let Some(ids) = raw.pane_tab_ids {
            ids
        } else if let (Some(l), Some(r)) = (raw.left_tab_id, raw.right_tab_id) {
            vec![l, r]
        } else {
            Vec::new()
        };
        let layout = raw.layout.unwrap_or(match pane_tab_ids.len() {
            4 => SplitLayoutKind::Grid4,
            3 => SplitLayoutKind::Columns3,
            _ => SplitLayoutKind::Columns2,
        });
        let col_ratio = raw
            .col_ratio
            .or(raw.ratio)
            .unwrap_or_else(|| if layout == SplitLayoutKind::Columns3 { 1.0 / 3.0 } else { 0.5 });
        let col_ratio_2 = raw
            .col_ratio_2
            .unwrap_or_else(default_split_col_ratio_2);
        let row_ratio = raw.row_ratio.unwrap_or_else(default_split_ratio);

        let mut sv = SplitViewState {
            layout,
            pane_tab_ids,
            col_ratio,
            col_ratio_2,
            row_ratio,
        };
        sv.normalize_ratios();
        Ok(sv)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: u64,
    pub name: String,
    #[serde(default = "default_workspace_icon")]
    pub icon: String,
    #[serde(default = "default_workspace_color")]
    pub color: String,
    pub tabs: Vec<Tab>,
    pub active_tab_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split_view: Option<SplitViewState>,
    #[serde(default)]
    pub tab_groups: Vec<TabGroup>,
}

impl Workspace {
    /// Enforces tab group invariants within this workspace:
    /// - Pinned tabs never belong to a group.
    /// - Dangling `group_id`s are cleared.
    /// - Tabs sharing a `group_id` are kept contiguous in their order of first appearance.
    /// - Empty tab groups are pruned automatically.
    pub fn normalize_tab_groups(&mut self) {
        let valid_ids: std::collections::HashSet<u64> =
            self.tab_groups.iter().map(|g| g.id).collect();
        for tab in &mut self.tabs {
            if tab.pinned {
                tab.group_id = None;
            } else if let Some(gid) = tab.group_id {
                if !valid_ids.contains(&gid) {
                    tab.group_id = None;
                }
            }
        }

        let mut pinned = Vec::new();
        let mut unpinned = Vec::new();
        for tab in self.tabs.drain(..) {
            if tab.pinned {
                pinned.push(tab);
            } else {
                unpinned.push(tab);
            }
        }

        let mut ordered_unpinned = Vec::with_capacity(unpinned.len());
        let mut emitted_groups = std::collections::HashSet::new();
        let mut taken = vec![false; unpinned.len()];

        for i in 0..unpinned.len() {
            if taken[i] {
                continue;
            }
            if let Some(gid) = unpinned[i].group_id {
                if emitted_groups.insert(gid) {
                    for j in i..unpinned.len() {
                        if !taken[j] && unpinned[j].group_id == Some(gid) {
                            taken[j] = true;
                            ordered_unpinned.push(unpinned[j].clone());
                        }
                    }
                }
            } else {
                taken[i] = true;
                ordered_unpinned.push(unpinned[i].clone());
            }
        }

        self.tabs = pinned;
        self.tabs.extend(ordered_unpinned);

        let used_groups: std::collections::HashSet<u64> =
            self.tabs.iter().filter_map(|t| t.group_id).collect();
        self.tab_groups.retain(|g| used_groups.contains(&g.id));
    }

    pub fn ensure_group_expanded_for_tab(&mut self, tab_id: u64) {
        let gid = self
            .tabs
            .iter()
            .find(|t| t.id == tab_id)
            .and_then(|t| t.group_id);
        if let Some(gid) = gid {
            if let Some(g) = self.tab_groups.iter_mut().find(|g| g.id == gid) {
                g.collapsed = false;
            }
        }
    }
    /// Ensures `split_view` references distinct valid tabs belonging to this workspace,
    /// gracefully stepping down layout size if some tabs were removed.
    /// Returns `true` if `split_view` changed or was cleared.
    pub fn sanitize_split_view(&mut self) -> bool {
        let Some(mut sv) = self.split_view.take() else {
            return false;
        };
        let orig_len = sv.pane_tab_ids.len();
        let orig_layout = sv.layout;
        let mut seen = std::collections::HashSet::new();
        let mut removed_ids = Vec::new();
        for &tid in &sv.pane_tab_ids {
            if !self.tabs.iter().any(|t| t.id == tid) || !seen.insert(tid) {
                removed_ids.push(tid);
            }
        }
        if !removed_ids.is_empty() {
            let mut cur = Some(sv);
            for rid in removed_ids {
                if let Some(s) = cur {
                    cur = s.remove_tab(rid);
                }
            }
            let Some(mut next_sv) = cur else {
                return true;
            };
            let mut uniq = Vec::new();
            for tid in next_sv.pane_tab_ids {
                if self.tabs.iter().any(|t| t.id == tid) && !uniq.contains(&tid) {
                    uniq.push(tid);
                }
            }
            if uniq.len() < 2 {
                return true;
            }
            next_sv.pane_tab_ids = uniq;
            if next_sv.pane_tab_ids.len() != next_sv.layout.pane_count() {
                next_sv.layout = match next_sv.pane_tab_ids.len() {
                    4 => SplitLayoutKind::Grid4,
                    3 => SplitLayoutKind::Columns3,
                    _ => {
                        next_sv.pane_tab_ids.truncate(2);
                        SplitLayoutKind::Columns2
                    }
                };
            }
            next_sv.normalize_ratios();
            self.split_view = Some(next_sv);
            return true;
        }
        if sv.pane_tab_ids.len() < 2 {
            return true;
        }
        let target_count = sv.layout.pane_count();
        if sv.pane_tab_ids.len() > target_count {
            sv.pane_tab_ids.truncate(target_count);
        } else if sv.pane_tab_ids.len() < target_count {
            sv.layout = match sv.pane_tab_ids.len() {
                3 => SplitLayoutKind::Columns3,
                _ => SplitLayoutKind::Columns2,
            };
        }
        sv.normalize_ratios();
        let changed = sv.pane_tab_ids.len() != orig_len || sv.layout != orig_layout;
        self.split_view = Some(sv);
        changed
    }

    /// Returns the split view ONLY when currently displayed (all pane tabs valid and
    /// `active_tab_id` is one of the panes).
    pub fn active_split(&self) -> Option<&SplitViewState> {
        let sv = self.split_view.as_ref()?;
        if sv.pane_tab_ids.len() < 2 || sv.pane_tab_ids.len() != sv.layout.pane_count() {
            return None;
        }
        let aid = self.active_tab_id?;
        if !sv.pane_tab_ids.contains(&aid) {
            return None;
        }
        let mut seen = std::collections::HashSet::new();
        for &tid in &sv.pane_tab_ids {
            if !seen.insert(tid) || !self.tabs.iter().any(|t| t.id == tid) {
                return None;
            }
        }
        Some(sv)
    }
}

fn default_workspace_icon() -> String {
    "🌐".to_string()
}

fn default_workspace_color() -> String {
    "blue".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserSettings {
    #[serde(default)]
    pub layout: LayoutMode,
    #[serde(default)]
    pub workspace_display: WorkspaceDisplayMode,
    #[serde(default)]
    pub sidebar_collapsed: bool,
    #[serde(default = "default_true")]
    pub sidebar_auto_expand_on_hover: bool,
    #[serde(default = "default_true")]
    pub show_tab_hover_preview: bool,
    #[serde(default)]
    pub theme: ThemePreference,
    #[serde(default)]
    pub ui_density: UiDensity,
    #[serde(default = "default_accent_mode")]
    pub accent_mode: String,
    #[serde(default = "default_zoom_percent")]
    pub default_zoom_percent: u16,
    #[serde(default = "default_true")]
    pub newtab_show_search: bool,
    #[serde(default = "default_true")]
    pub newtab_show_shortcuts: bool,
    #[serde(default = "default_true")]
    pub newtab_show_recent: bool,
    #[serde(default = "default_true")]
    pub newtab_show_status: bool,
    // New Tab Page rich customization (wallpaper, tiles, header, layout)
    #[serde(default)]
    pub newtab_wallpaper_mode: NewTabWallpaperMode,
    #[serde(default = "default_newtab_wallpaper_preset")]
    pub newtab_wallpaper_preset: String,
    #[serde(default = "default_newtab_wallpaper_gallery")]
    pub newtab_wallpaper_gallery: String,
    #[serde(default = "default_newtab_wallpaper_color")]
    pub newtab_wallpaper_color: String,
    #[serde(default = "default_newtab_wallpaper_dim")]
    pub newtab_wallpaper_dim: u8,
    #[serde(default)]
    pub newtab_wallpaper_blur: u8,
    #[serde(default)]
    pub newtab_tiles_source: NewTabTilesSource,
    #[serde(default)]
    pub newtab_tile_style: NewTabTileStyle,
    #[serde(default = "default_newtab_tile_columns")]
    pub newtab_tile_columns: u8,
    #[serde(default)]
    pub newtab_tiles: Vec<NewTabTile>,
    #[serde(default)]
    pub newtab_header_mode: NewTabHeaderMode,
    #[serde(default = "default_true")]
    pub newtab_clock_24h: bool,
    #[serde(default)]
    pub newtab_greeting: String,
    #[serde(default)]
    pub newtab_layout_align: NewTabLayoutAlign,
    #[serde(default)]
    pub startup: StartupBehavior,
    #[serde(default)]
    pub startup_urls: Vec<String>,
    #[serde(default)]
    pub new_tab_position: NewTabPosition,
    #[serde(default = "default_search_template")]
    pub search_engine_url: String,
    #[serde(default = "default_true")]
    pub memory_saver_enabled: bool,
    #[serde(default = "default_memory_saver_timeout")]
    pub memory_saver_timeout_secs: u64,
    #[serde(default)]
    pub max_loaded_tabs: usize,
    #[serde(default = "default_true")]
    pub protect_pinned_tabs: bool,
    #[serde(default = "default_true")]
    pub protect_audible_tabs: bool,
    #[serde(default)]
    pub memory_saver_excluded_domains: Vec<String>,
    #[serde(default)]
    pub show_bookmarks_bar: bool,
    #[serde(default)]
    pub download_dir: String,
    #[serde(default)]
    pub download_ask_save_as: bool,
    #[serde(default)]
    pub tracking_prevention: TrackingPreventionLevel,
    #[serde(default = "default_true")]
    pub record_history: bool,
    #[serde(default = "default_true")]
    pub enable_native_autofill: bool,
    #[serde(default = "default_true")]
    pub enable_native_password_save: bool,
    #[serde(default = "default_true")]
    pub show_link_status_bar: bool,
    #[serde(default = "default_true")]
    pub enable_devtools: bool,
    #[serde(default)]
    pub devtools_dock_side: DevToolsDockSide,
    #[serde(default = "default_devtools_width")]
    pub devtools_width: f64,
    #[serde(default = "default_devtools_height")]
    pub devtools_height: f64,
    #[serde(default = "default_true")]
    pub enable_pinch_zoom: bool,
    // Toolbar, appearance & web content options
    #[serde(default)]
    pub show_home_button: bool,
    #[serde(default = "default_home_url")]
    pub home_url: String,
    #[serde(default)]
    pub show_full_url: bool,
    #[serde(default)]
    pub web_color_scheme: ThemePreference,
    // Tab behavior, omnibox & downloads options
    #[serde(default)]
    pub close_tab_focus: CloseTabFocus,
    #[serde(default)]
    pub double_click_close_tab: bool,
    #[serde(default)]
    pub confirm_close_multiple_tabs: bool,
    #[serde(default)]
    pub auto_open_downloads: bool,
    #[serde(default = "default_true")]
    pub autocomplete_bookmarks: bool,
    #[serde(default = "default_true")]
    pub autocomplete_history: bool,
    #[serde(default = "default_true")]
    pub autocomplete_open_tabs: bool,
    #[serde(default = "default_true")]
    pub autocomplete_search_suggestions: bool,
    #[serde(default = "default_search_keywords")]
    pub search_keywords: Vec<SearchKeyword>,
    // Security, engine & auto-cleanup options
    #[serde(default = "default_true")]
    pub smartscreen_enabled: bool,
    #[serde(default)]
    pub https_only_mode: bool,
    #[serde(default)]
    pub block_popups: bool,
    #[serde(default = "default_true")]
    pub enable_javascript: bool,
    #[serde(default = "default_true")]
    pub enable_swipe_navigation: bool,
    #[serde(default)]
    pub clear_on_exit_history: bool,
    #[serde(default)]
    pub clear_on_exit_cookies: bool,
    #[serde(default)]
    pub clear_on_exit_cache: bool,
    #[serde(default = "default_true")]
    pub auto_update_extensions: bool,
    // Native self-updater (GitHub Releases + Inno Setup)
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default = "default_true")]
    pub auto_download_updates: bool,
    // Native Rust Ad & Tracker Blocker (EasyList / EasyPrivacy / Liste FR)
    #[serde(default = "default_true")]
    pub adblock_enabled: bool,
    #[serde(default = "default_true")]
    pub adblock_easylist: bool,
    #[serde(default = "default_true")]
    pub adblock_easyprivacy: bool,
    #[serde(default = "default_true")]
    pub adblock_ublock_filters: bool,
    #[serde(default)]
    pub adblock_liste_fr: bool,
    #[serde(default = "default_true")]
    pub adblock_auto_update: bool,
    #[serde(default)]
    pub adblock_whitelisted_domains: Vec<String>,
    /// User-customized native browser keyboard shortcuts (`action_id` -> canonical chord or `""` when unbound).
    #[serde(default)]
    pub custom_shortcuts: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DevToolsDockSide {
    Right,
    Bottom,
    Left,
}

impl Default for DevToolsDockSide {
    fn default() -> Self {
        Self::Right
    }
}

fn default_devtools_width() -> f64 {
    540.0
}

fn default_devtools_height() -> f64 {
    340.0
}

fn default_true() -> bool {
    true
}

fn default_home_url() -> String {
    NEWTAB_URL.to_string()
}

fn default_accent_mode() -> String {
    "workspace".to_string()
}

fn default_zoom_percent() -> u16 {
    100
}

fn default_memory_saver_timeout() -> u64 {
    DEFAULT_MEMORY_SAVER_TIMEOUT_SECS
}

fn default_search_template() -> String {
    DEFAULT_SEARCH_TEMPLATE.to_string()
}

fn default_newtab_wallpaper_preset() -> String {
    "aurora".to_string()
}

fn default_newtab_wallpaper_gallery() -> String {
    "alpine".to_string()
}

fn default_newtab_wallpaper_color() -> String {
    "#1e293b".to_string()
}

fn default_newtab_wallpaper_dim() -> u8 {
    24
}

fn default_newtab_tile_columns() -> u8 {
    4
}

impl Default for BrowserSettings {
    fn default() -> Self {
        Self {
            layout: LayoutMode::Left,
            workspace_display: WorkspaceDisplayMode::Selector,
            sidebar_collapsed: false,
            sidebar_auto_expand_on_hover: true,
            show_tab_hover_preview: true,
            theme: ThemePreference::System,
            ui_density: UiDensity::Default,
            accent_mode: default_accent_mode(),
            default_zoom_percent: default_zoom_percent(),
            newtab_show_search: true,
            newtab_show_shortcuts: true,
            newtab_show_recent: true,
            newtab_show_status: true,
            newtab_wallpaper_mode: NewTabWallpaperMode::None,
            newtab_wallpaper_preset: default_newtab_wallpaper_preset(),
            newtab_wallpaper_gallery: default_newtab_wallpaper_gallery(),
            newtab_wallpaper_color: default_newtab_wallpaper_color(),
            newtab_wallpaper_dim: default_newtab_wallpaper_dim(),
            newtab_wallpaper_blur: 0,
            newtab_tiles_source: NewTabTilesSource::Auto,
            newtab_tile_style: NewTabTileStyle::Compact,
            newtab_tile_columns: default_newtab_tile_columns(),
            newtab_tiles: Vec::new(),
            newtab_header_mode: NewTabHeaderMode::Brand,
            newtab_clock_24h: true,
            newtab_greeting: String::new(),
            newtab_layout_align: NewTabLayoutAlign::Center,
            startup: StartupBehavior::RestoreSession,
            startup_urls: Vec::new(),
            new_tab_position: NewTabPosition::AtEnd,
            search_engine_url: DEFAULT_SEARCH_TEMPLATE.to_string(),
            memory_saver_enabled: true,
            memory_saver_timeout_secs: DEFAULT_MEMORY_SAVER_TIMEOUT_SECS,
            max_loaded_tabs: 0,
            protect_pinned_tabs: true,
            protect_audible_tabs: true,
            memory_saver_excluded_domains: Vec::new(),
            show_bookmarks_bar: false,
            download_dir: String::new(),
            download_ask_save_as: false,
            tracking_prevention: TrackingPreventionLevel::Balanced,
            record_history: true,
            enable_native_autofill: true,
            enable_native_password_save: true,
            show_link_status_bar: true,
            enable_devtools: true,
            devtools_dock_side: DevToolsDockSide::Right,
            devtools_width: default_devtools_width(),
            devtools_height: default_devtools_height(),
            enable_pinch_zoom: true,
            show_home_button: false,
            home_url: default_home_url(),
            show_full_url: false,
            web_color_scheme: ThemePreference::System,
            close_tab_focus: CloseTabFocus::Adjacent,
            double_click_close_tab: false,
            confirm_close_multiple_tabs: false,
            auto_open_downloads: false,
            autocomplete_bookmarks: true,
            autocomplete_history: true,
            autocomplete_open_tabs: true,
            autocomplete_search_suggestions: true,
            search_keywords: default_search_keywords(),
            smartscreen_enabled: true,
            https_only_mode: false,
            block_popups: false,
            enable_javascript: true,
            enable_swipe_navigation: true,
            clear_on_exit_history: false,
            clear_on_exit_cookies: false,
            clear_on_exit_cache: false,
            auto_update_extensions: true,
            auto_check_updates: true,
            auto_download_updates: true,
            adblock_enabled: true,
            adblock_easylist: true,
            adblock_easyprivacy: true,
            adblock_ublock_filters: true,
            adblock_liste_fr: false,
            adblock_auto_update: true,
            adblock_whitelisted_domains: Vec::new(),
            custom_shortcuts: std::collections::BTreeMap::new(),
        }
    }
}

impl BrowserSettings {
    pub fn normalize(&mut self) {
        self.default_zoom_percent = self.default_zoom_percent.clamp(50, 200);
        if !self.devtools_width.is_finite() {
            self.devtools_width = default_devtools_width();
        }
        self.devtools_width = self.devtools_width.clamp(280.0, 1200.0);
        if !self.devtools_height.is_finite() {
            self.devtools_height = default_devtools_height();
        }
        self.devtools_height = self.devtools_height.clamp(180.0, 900.0);
        self.accent_mode = normalize_accent_mode(&self.accent_mode)
            .unwrap_or_else(default_accent_mode);
        self.home_url = normalize_home_url(&self.home_url);
        let mut clean_domains = Vec::new();
        for raw in std::mem::take(&mut self.memory_saver_excluded_domains) {
            if let Some(d) = normalize_domain_pattern(&raw) {
                if !clean_domains.contains(&d) {
                    clean_domains.push(d);
                }
            }
        }
        self.memory_saver_excluded_domains = clean_domains;
        let mut clean_adblock_wl = Vec::new();
        for raw in std::mem::take(&mut self.adblock_whitelisted_domains) {
            if let Some(d) = normalize_domain_pattern(&raw)
                .or_else(|| crate::site_info::normalize_site_domain(&raw))
            {
                if !clean_adblock_wl.contains(&d) {
                    clean_adblock_wl.push(d);
                    if clean_adblock_wl.len() >= 500 {
                        break;
                    }
                }
            }
        }
        self.adblock_whitelisted_domains = clean_adblock_wl;
        crate::shortcuts::normalize_custom_shortcuts(&mut self.custom_shortcuts);
        self.startup_urls = normalize_startup_urls(std::mem::take(&mut self.startup_urls));
        self.search_keywords =
            normalize_search_keywords(std::mem::take(&mut self.search_keywords));

        // New Tab customization normalization
        self.newtab_wallpaper_preset =
            normalize_newtab_wallpaper_preset(&self.newtab_wallpaper_preset);
        self.newtab_wallpaper_gallery =
            normalize_newtab_wallpaper_gallery(&self.newtab_wallpaper_gallery);
        self.newtab_wallpaper_color =
            normalize_newtab_wallpaper_color(&self.newtab_wallpaper_color)
                .unwrap_or_else(default_newtab_wallpaper_color);
        self.newtab_wallpaper_dim = self.newtab_wallpaper_dim.min(80);
        self.newtab_wallpaper_blur = self.newtab_wallpaper_blur.min(24);
        self.newtab_tile_columns = self.newtab_tile_columns.clamp(3, 6);
        self.newtab_greeting = normalize_newtab_greeting(&self.newtab_greeting);

        let mut clean_tiles = Vec::new();
        let mut max_id = 0u64;
        for mut tile in std::mem::take(&mut self.newtab_tiles) {
            let Some(url) = normalize_newtab_tile_url(&tile.url) else {
                continue;
            };
            tile.url = url;
            let trimmed_title = tile.title.trim();
            tile.title = if trimmed_title.is_empty() {
                tile.url
                    .strip_prefix("https://")
                    .or_else(|| tile.url.strip_prefix("http://"))
                    .unwrap_or(&tile.url)
                    .trim_end_matches('/')
                    .chars()
                    .take(60)
                    .collect()
            } else {
                trimmed_title.chars().take(60).collect()
            };
            tile.icon = normalize_newtab_tile_icon(tile.icon.as_deref());
            tile.color = tile
                .color
                .as_deref()
                .and_then(normalize_workspace_color);
            if tile.id == 0 || clean_tiles.iter().any(|t: &NewTabTile| t.id == tile.id) {
                max_id = max_id.saturating_add(1);
                tile.id = max_id;
            } else if tile.id > max_id {
                max_id = tile.id;
            }
            clean_tiles.push(tile);
            if clean_tiles.len() >= MAX_NEWTAB_TILES {
                break;
            }
        }
        self.newtab_tiles = clean_tiles;
    }

    fn next_newtab_tile_id(&self) -> u64 {
        self.newtab_tiles
            .iter()
            .map(|t| t.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
    }

    /// Materializes the current starter tiles (or provided bookmarks) into `newtab_tiles`
    /// the first time a user switches to custom tiles from `Auto` with an empty list.
    pub fn ensure_custom_tiles_seeded(&mut self, fallback_bookmarks: &[(String, String)]) {
        if self.newtab_tiles_source == NewTabTilesSource::Custom || !self.newtab_tiles.is_empty() {
            return;
        }
        if !fallback_bookmarks.is_empty() {
            self.import_bookmarks_to_newtab_tiles(fallback_bookmarks);
        } else {
            self.newtab_tiles = default_newtab_starter_tiles();
            self.newtab_tiles_source = NewTabTilesSource::Custom;
        }
    }

    pub fn add_newtab_tile(
        &mut self,
        title: String,
        url: String,
        icon: Option<String>,
        color: Option<String>,
    ) -> Option<u64> {
        if self.newtab_tiles.len() >= MAX_NEWTAB_TILES {
            return None;
        }
        let clean_url = normalize_newtab_tile_url(&url)?;
        let clean_title = {
            let t = title.trim();
            if t.is_empty() {
                clean_url
                    .strip_prefix("https://")
                    .or_else(|| clean_url.strip_prefix("http://"))
                    .unwrap_or(&clean_url)
                    .trim_end_matches('/')
                    .chars()
                    .take(60)
                    .collect()
            } else {
                t.chars().take(60).collect()
            }
        };
        let id = self.next_newtab_tile_id();
        self.newtab_tiles.push(NewTabTile {
            id,
            title: clean_title,
            url: clean_url,
            icon: normalize_newtab_tile_icon(icon.as_deref()),
            color: color.as_deref().and_then(normalize_workspace_color),
        });
        self.newtab_tiles_source = NewTabTilesSource::Custom;
        Some(id)
    }

    pub fn update_newtab_tile(
        &mut self,
        id: u64,
        title: String,
        url: String,
        icon: Option<String>,
        color: Option<String>,
    ) -> bool {
        let Some(clean_url) = normalize_newtab_tile_url(&url) else {
            return false;
        };
        let Some(tile) = self.newtab_tiles.iter_mut().find(|t| t.id == id) else {
            return false;
        };
        let t = title.trim();
        tile.title = if t.is_empty() {
            clean_url
                .strip_prefix("https://")
                .or_else(|| clean_url.strip_prefix("http://"))
                .unwrap_or(&clean_url)
                .trim_end_matches('/')
                .chars()
                .take(60)
                .collect()
        } else {
            t.chars().take(60).collect()
        };
        tile.url = clean_url;
        tile.icon = normalize_newtab_tile_icon(icon.as_deref());
        tile.color = color.as_deref().and_then(normalize_workspace_color);
        self.newtab_tiles_source = NewTabTilesSource::Custom;
        true
    }

    pub fn remove_newtab_tile(&mut self, id: u64) -> bool {
        let before = self.newtab_tiles.len();
        self.newtab_tiles.retain(|t| t.id != id);
        if self.newtab_tiles.len() != before {
            self.newtab_tiles_source = NewTabTilesSource::Custom;
            true
        } else {
            false
        }
    }

    pub fn reorder_newtab_tile(&mut self, id: u64, target_index: usize) -> bool {
        let Some(from_idx) = self.newtab_tiles.iter().position(|t| t.id == id) else {
            return false;
        };
        let max_idx = self.newtab_tiles.len().saturating_sub(1);
        let to_idx = target_index.min(max_idx);
        if from_idx == to_idx {
            return false;
        }
        let tile = self.newtab_tiles.remove(from_idx);
        self.newtab_tiles.insert(to_idx, tile);
        self.newtab_tiles_source = NewTabTilesSource::Custom;
        true
    }

    pub fn import_bookmarks_to_newtab_tiles(&mut self, bookmarks: &[(String, String)]) -> usize {
        let mut added = 0usize;
        for (title, url) in bookmarks {
            if self.newtab_tiles.len() >= MAX_NEWTAB_TILES {
                break;
            }
            let Some(clean_url) = normalize_newtab_tile_url(url) else {
                continue;
            };
            if self
                .newtab_tiles
                .iter()
                .any(|t| t.url.eq_ignore_ascii_case(&clean_url))
            {
                continue;
            }
            let id = self.next_newtab_tile_id();
            let clean_title = {
                let t = title.trim();
                if t.is_empty() {
                    clean_url
                        .strip_prefix("https://")
                        .or_else(|| clean_url.strip_prefix("http://"))
                        .unwrap_or(&clean_url)
                        .trim_end_matches('/')
                        .chars()
                        .take(60)
                        .collect()
                } else {
                    t.chars().take(60).collect()
                }
            };
            self.newtab_tiles.push(NewTabTile {
                id,
                title: clean_title,
                url: clean_url,
                icon: None,
                color: None,
            });
            added += 1;
        }
        self.newtab_tiles_source = NewTabTilesSource::Custom;
        added
    }

    pub fn reset_newtab_tiles(&mut self) {
        self.newtab_tiles = default_newtab_starter_tiles();
        self.newtab_tiles_source = NewTabTilesSource::Custom;
    }

    pub fn reset_newtab_customization(&mut self) {
        self.newtab_show_search = true;
        self.newtab_show_shortcuts = true;
        self.newtab_show_recent = true;
        self.newtab_show_status = true;
        self.newtab_wallpaper_mode = NewTabWallpaperMode::None;
        self.newtab_wallpaper_preset = default_newtab_wallpaper_preset();
        self.newtab_wallpaper_gallery = default_newtab_wallpaper_gallery();
        self.newtab_wallpaper_color = default_newtab_wallpaper_color();
        self.newtab_wallpaper_dim = default_newtab_wallpaper_dim();
        self.newtab_wallpaper_blur = 0;
        self.newtab_tiles_source = NewTabTilesSource::Auto;
        self.newtab_tile_style = NewTabTileStyle::Compact;
        self.newtab_tile_columns = default_newtab_tile_columns();
        self.newtab_tiles.clear();
        self.newtab_header_mode = NewTabHeaderMode::Brand;
        self.newtab_clock_24h = true;
        self.newtab_greeting.clear();
        self.newtab_layout_align = NewTabLayoutAlign::Center;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowState {
    pub id: u64,
    /// Ephemeral incognito window (`with_incognito(true)`). Never persisted to `session.json`.
    #[serde(skip)]
    pub is_private: bool,
    pub workspaces: Vec<Workspace>,
    pub active_workspace_id: u64,
}

impl WindowState {
    pub fn active_workspace(&self) -> Option<&Workspace> {
        self.workspaces
            .iter()
            .find(|w| w.id == self.active_workspace_id)
    }

    pub fn active_workspace_mut(&mut self) -> Option<&mut Workspace> {
        let id = self.active_workspace_id;
        self.workspaces.iter_mut().find(|w| w.id == id)
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        let ws = self.active_workspace()?;
        let tid = ws.active_tab_id?;
        ws.tabs.iter().find(|t| t.id == tid)
    }

    pub fn active_tab_id(&self) -> Option<u64> {
        self.active_workspace().and_then(|w| w.active_tab_id)
    }

    pub fn active_split(&self) -> Option<&SplitViewState> {
        self.active_workspace().and_then(|w| w.active_split())
    }

    pub fn active_split_pane_index(&self) -> Option<usize> {
        let sv = self.active_split()?;
        let aid = self.active_tab_id()?;
        sv.pane_index_of(aid)
    }

    /// Returns all currently visible tab IDs in this window (1 tab normally, or all 2..=4
    /// panes when a split view is currently displayed in the active workspace).
    pub fn visible_tab_ids(&self) -> Vec<u64> {
        if let Some(sv) = self.active_split() {
            sv.pane_tab_ids.clone()
        } else if let Some(aid) = self.active_tab_id() {
            vec![aid]
        } else {
            Vec::new()
        }
    }

    pub fn is_tab_visible(&self, tab_id: u64) -> bool {
        if let Some(sv) = self.active_split() {
            sv.contains_tab(tab_id)
        } else {
            self.active_tab_id() == Some(tab_id)
        }
    }

    pub fn find_tab(&self, tab_id: u64) -> Option<(u64, &Tab)> {
        for ws in &self.workspaces {
            if let Some(tab) = ws.tabs.iter().find(|t| t.id == tab_id) {
                return Some((ws.id, tab));
            }
        }
        None
    }

    pub fn find_tab_mut(&mut self, tab_id: u64) -> Option<(u64, &mut Tab)> {
        for ws in &mut self.workspaces {
            let ws_id = ws.id;
            if let Some(tab) = ws.tabs.iter_mut().find(|t| t.id == tab_id) {
                return Some((ws_id, tab));
            }
        }
        None
    }

    pub fn tab_counts(&self) -> (usize, usize, usize) {
        let mut total = 0;
        let mut loaded = 0;
        let mut deferred = 0;
        for ws in &self.workspaces {
            for tab in &ws.tabs {
                total += 1;
                match tab.load_state {
                    TabLoadState::Loaded | TabLoadState::Loading => loaded += 1,
                    TabLoadState::Deferred => deferred += 1,
                    TabLoadState::Internal => {}
                }
            }
        }
        (total, loaded, deferred)
    }

    pub fn stamp_active_tab_now(&mut self) {
        let visible = self.visible_tab_ids();
        let now = Instant::now();
        for tid in visible {
            if let Some((_, tab)) = self.find_tab_mut(tid) {
                tab.last_active_at = Some(now);
                tab.auto_unloaded = false;
            }
        }
    }

    pub fn seconds_until_sleep(
        &self,
        settings: &BrowserSettings,
        tab: &Tab,
        now: Instant,
    ) -> Option<u64> {
        if !settings.memory_saver_enabled || settings.memory_saver_timeout_secs == 0 {
            return None;
        }
        if self.is_tab_visible(tab.id) || tab.is_internal() {
            return None;
        }
        if !matches!(tab.load_state, TabLoadState::Loaded | TabLoadState::Loading) {
            return None;
        }
        if (settings.protect_pinned_tabs && tab.pinned)
            || (settings.protect_audible_tabs && tab.is_audible)
            || tab.in_pip
            || is_url_excluded_from_memory_saver(&tab.url, &settings.memory_saver_excluded_domains)
        {
            return None;
        }
        let last = tab.last_active_at.unwrap_or(now);
        let elapsed = now.saturating_duration_since(last).as_secs();
        Some(settings.memory_saver_timeout_secs.saturating_sub(elapsed))
    }
}

/// Legacy single-window `session.json` schema (v1) kept for seamless backward-compatible loading.
#[derive(Debug, Deserialize)]
struct LegacyBrowserState {
    next_id: u64,
    workspaces: Vec<Workspace>,
    active_workspace_id: u64,
    #[serde(default)]
    settings: BrowserSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionState {
    pub next_id: u64,
    pub active_window_id: u64,
    pub windows: Vec<WindowState>,
    #[serde(default)]
    pub settings: BrowserSettings,
}

#[derive(Debug, Serialize)]
struct PersistedSession<'a> {
    next_id: u64,
    active_window_id: u64,
    windows: Vec<&'a WindowState>,
    settings: &'a BrowserSettings,
}

#[derive(Debug, Clone, Default)]
pub struct StateMutation {
    /// Tab IDs whose WebViews must be destroyed (closed, deleted workspace, or moved across windows).
    pub destroy_webviews: Vec<u64>,
    /// Tab IDs whose WebViews should be unloaded (memory saver) without removing the tab.
    pub unload_webviews: Vec<u64>,
    /// Whether the active tab changed or needs ensuring/navigation.
    pub active_tab_changed: bool,
    /// Whether the persisted normal session should be saved to disk.
    pub dirty: bool,
}

#[derive(Debug, Clone)]
pub struct TabWindowMoveResult {
    pub src_win_id: u64,
    pub dst_win_id: u64,
    pub dst_ws_id: u64,
    pub dst_index: usize,
    pub src_window_emptied: bool,
    pub mutation: StateMutation,
}

impl SessionState {
    pub fn new_default() -> Self {
        let mut session = Self {
            next_id: 1,
            active_window_id: 0,
            windows: Vec::new(),
            settings: BrowserSettings::default(),
        };
        let (win_id, _) = session.create_window(false, Vec::new());
        session.active_window_id = win_id;
        session
    }

    /// Starts directly in private mode (`--private` / `--incognito`): reads user `settings`
    /// from `session.json` if available, without restoring or overwriting normal windows.
    pub fn new_private_with_settings_from(path: &Path) -> Self {
        let settings = fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|val| val.get("settings").cloned())
            .and_then(|s| serde_json::from_value::<BrowserSettings>(s).ok())
            .unwrap_or_default();

        let mut session = Self {
            next_id: 1,
            active_window_id: 0,
            windows: Vec::new(),
            settings,
        };
        let (win_id, _) = session.create_window(true, Vec::new());
        session.active_window_id = win_id;
        session
    }

    pub fn load_or_default(path: &Path) -> Self {
        let raw = match fs::read_to_string(path) {
            Ok(r) => r,
            Err(_) => return Self::new_default(),
        };

        let parsed: Option<SessionState> = serde_json::from_str::<serde_json::Value>(&raw)
            .ok()
            .and_then(|val| {
                if val.get("windows").is_some() {
                    serde_json::from_value::<SessionState>(val).ok()
                } else {
                    serde_json::from_value::<LegacyBrowserState>(val)
                        .ok()
                        .map(|legacy| {
                            // Ensure window ID 1 does not collide with workspace/tab IDs from v1.
                            let win_id = 1;
                            SessionState {
                                next_id: legacy.next_id.max(2),
                                active_window_id: win_id,
                                windows: vec![WindowState {
                                    id: win_id,
                                    is_private: false,
                                    workspaces: legacy.workspaces,
                                    active_workspace_id: legacy.active_workspace_id,
                                }],
                                settings: legacy.settings,
                            }
                        })
                }
            });

        let mut state = match parsed {
            Some(s) => s,
            None => return Self::new_default(),
        };

        state.normalize_after_load();

        // Honor startup behavior while keeping ALL restored/opened external tabs strictly Deferred.
        match state.settings.startup {
            StartupBehavior::RestoreSession => {}
            StartupBehavior::NewTab => {
                let win_id = state.active_window_id;
                if let Some(ws_id) = state.window(win_id).map(|w| w.active_workspace_id) {
                    let _ = state.open_tab(win_id, ws_id, NEWTAB_URL.to_string(), false);
                }
            }
            StartupBehavior::SpecificPages => {
                let urls = state.settings.startup_urls.clone();
                let win_id = state.active_window_id;
                if let Some(ws_id) = state.window(win_id).map(|w| w.active_workspace_id) {
                    if urls.is_empty() {
                        let _ = state.open_tab(win_id, ws_id, NEWTAB_URL.to_string(), false);
                    } else {
                        for (i, u) in urls.into_iter().enumerate() {
                            // First page becomes active (still Deferred until focused), others stay Deferred in background.
                            let _ = state.open_tab(win_id, ws_id, u, i > 0);
                        }
                    }
                }
            }
        }

        state
    }

    /// Ensures structural invariants across all windows and resets all external tabs to `Deferred`
    /// so zero background requests fire on session restore.
    pub fn normalize_after_load(&mut self) {
        self.settings.normalize();
        if self.windows.is_empty() {
            *self = Self::new_default();
            return;
        }

        let mut max_id = self.next_id.max(1);
        let mut seen_win_ids = std::collections::HashSet::new();

        for win in &mut self.windows {
            if win.id == 0 || !seen_win_ids.insert(win.id) {
                win.id = max_id;
                max_id += 1;
                seen_win_ids.insert(win.id);
            }
            max_id = max_id.max(win.id + 1);
            for ws in &mut win.workspaces {
                max_id = max_id.max(ws.id + 1);
                ws.color = normalize_workspace_color(&ws.color)
                    .unwrap_or_else(default_workspace_color);
                ws.icon = sanitize_workspace_icon(&ws.icon)
                    .unwrap_or_else(default_workspace_icon);
                if ws.name.trim().is_empty() {
                    ws.name = "Espace".to_string();
                }
                let mut seen_group_ids = std::collections::HashSet::new();
                for (gi, g) in ws.tab_groups.iter_mut().enumerate() {
                    if g.id == 0 || !seen_group_ids.insert(g.id) {
                        g.id = max_id;
                        max_id += 1;
                        seen_group_ids.insert(g.id);
                    }
                    max_id = max_id.max(g.id + 1);
                    g.color = normalize_workspace_color(&g.color)
                        .unwrap_or_else(|| WORKSPACE_COLORS[gi % WORKSPACE_COLORS.len()].to_string());
                    let trimmed = g.title.trim();
                    g.title = if trimmed.is_empty() {
                        format!("Groupe {}", gi + 1)
                    } else {
                        trimmed.chars().take(48).collect()
                    };
                }
                for tab in &mut ws.tabs {
                    max_id = max_id.max(tab.id + 1);
                    tab.load_state = if tab.is_internal() {
                        TabLoadState::Internal
                    } else {
                        TabLoadState::Deferred
                    };
                    tab.last_active_at = None;
                    tab.is_audible = false;
                    tab.is_muted = false;
                    tab.in_pip = false;
                    tab.zoom_percent = None;
                    tab.auto_unloaded = false;
                }
                ws.normalize_tab_groups();
            }
        }
        self.next_id = max_id;

        for w_idx in 0..self.windows.len() {
            if self.windows[w_idx].workspaces.is_empty() {
                let ws_id = self.alloc_id();
                let tab_id = self.alloc_id();
                self.windows[w_idx].workspaces.push(Workspace {
                    id: ws_id,
                    name: "Espace principal".to_string(),
                    icon: "🌐".to_string(),
                    color: "blue".to_string(),
                    tabs: vec![Tab::new_internal(tab_id)],
                    active_tab_id: Some(tab_id),
                    split_view: None,
                    tab_groups: Vec::new(),
                });
                self.windows[w_idx].active_workspace_id = ws_id;
            } else {
                let ws_len = self.windows[w_idx].workspaces.len();
                for idx in 0..ws_len {
                    if self.windows[w_idx].workspaces[idx].tabs.is_empty() {
                        let tab_id = self.alloc_id();
                        self.windows[w_idx].workspaces[idx]
                            .tabs
                            .push(Tab::new_internal(tab_id));
                        self.windows[w_idx].workspaces[idx].active_tab_id = Some(tab_id);
                        self.windows[w_idx].workspaces[idx].split_view = None;
                    } else {
                        let active_valid = self.windows[w_idx].workspaces[idx]
                            .active_tab_id
                            .map(|aid| {
                                self.windows[w_idx].workspaces[idx]
                                    .tabs
                                    .iter()
                                    .any(|t| t.id == aid)
                            })
                            .unwrap_or(false);
                        if !active_valid {
                            let first_id = self.windows[w_idx].workspaces[idx].tabs[0].id;
                            self.windows[w_idx].workspaces[idx].active_tab_id = Some(first_id);
                        }
                        self.windows[w_idx].workspaces[idx].sanitize_split_view();
                    }
                }
                let active_ws = self.windows[w_idx].active_workspace_id;
                if !self.windows[w_idx]
                    .workspaces
                    .iter()
                    .any(|w| w.id == active_ws)
                {
                    self.windows[w_idx].active_workspace_id = self.windows[w_idx].workspaces[0].id;
                }
            }
        }

        if !self.windows.iter().any(|w| w.id == self.active_window_id) {
            self.active_window_id = self.windows[0].id;
        }
    }

    /// Saves ONLY non-private windows to `session.json`.
    /// When zero normal windows exist (e.g. private-only run), leaves `session.json` untouched.
    pub fn save_to_disk(&self, path: &Path) -> std::io::Result<()> {
        let normal_windows: Vec<&WindowState> =
            self.windows.iter().filter(|w| !w.is_private).collect();
        if normal_windows.is_empty() {
            return Ok(());
        }

        let active_window_id = if normal_windows.iter().any(|w| w.id == self.active_window_id) {
            self.active_window_id
        } else {
            normal_windows[0].id
        };

        let payload = PersistedSession {
            next_id: self.next_id,
            active_window_id,
            windows: normal_windows,
            settings: &self.settings,
        };

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec(&payload)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        id
    }

    pub fn window(&self, win_id: u64) -> Option<&WindowState> {
        self.windows.iter().find(|w| w.id == win_id)
    }

    pub fn window_mut(&mut self, win_id: u64) -> Option<&mut WindowState> {
        self.windows.iter_mut().find(|w| w.id == win_id)
    }

    pub fn is_window_private(&self, win_id: u64) -> bool {
        self.window(win_id).map(|w| w.is_private).unwrap_or(false)
    }

    pub fn normal_window_count(&self) -> usize {
        self.windows.iter().filter(|w| !w.is_private).count()
    }

    pub fn private_window_count(&self) -> usize {
        self.windows.iter().filter(|w| w.is_private).count()
    }

    pub fn find_tab(&self, tab_id: u64) -> Option<(u64, u64, &Tab)> {
        for win in &self.windows {
            if let Some((ws_id, tab)) = win.find_tab(tab_id) {
                return Some((win.id, ws_id, tab));
            }
        }
        None
    }

    pub fn find_tab_mut(&mut self, tab_id: u64) -> Option<(u64, u64, &mut Tab)> {
        for win in &mut self.windows {
            let win_id = win.id;
            if let Some((ws_id, tab)) = win.find_tab_mut(tab_id) {
                return Some((win_id, ws_id, tab));
            }
        }
        None
    }

    pub fn find_workspace_window(&self, workspace_id: u64) -> Option<u64> {
        self.windows
            .iter()
            .find(|w| w.workspaces.iter().any(|ws| ws.id == workspace_id))
            .map(|w| w.id)
    }

    /// Creates a new normal or ephemeral private window.
    /// When `initial_urls` is empty, creates a single `chromanion://newtab`.
    /// When multiple URLs are given, the first is active and the rest stay strictly `Deferred`.
    pub fn create_window(&mut self, is_private: bool, initial_urls: Vec<String>) -> (u64, StateMutation) {
        let win_id = self.alloc_id();
        let ws_id = self.alloc_id();

        let tabs: Vec<Tab> = if initial_urls.is_empty() {
            vec![Tab::new_internal(self.alloc_id())]
        } else {
            initial_urls
                .into_iter()
                .enumerate()
                .map(|(i, u)| {
                    let tid = self.alloc_id();
                    Tab::from_url(tid, u, i > 0)
                })
                .collect()
        };
        let active_tab_id = tabs.first().map(|t| t.id);

        let ws = if is_private {
            Workspace {
                id: ws_id,
                name: "Navigation privée".to_string(),
                icon: "🕵️".to_string(),
                color: "purple".to_string(),
                tabs,
                active_tab_id,
                split_view: None,
                tab_groups: Vec::new(),
            }
        } else {
            Workspace {
                id: ws_id,
                name: "Espace principal".to_string(),
                icon: "🌐".to_string(),
                color: "blue".to_string(),
                tabs,
                active_tab_id,
                split_view: None,
                tab_groups: Vec::new(),
            }
        };

        self.windows.push(WindowState {
            id: win_id,
            is_private,
            workspaces: vec![ws],
            active_workspace_id: ws_id,
        });

        (
            win_id,
            StateMutation {
                active_tab_changed: true,
                dirty: !is_private,
                ..Default::default()
            },
        )
    }

    /// Removes a window from the session and returns `(was_private, mutation_with_destroyed_tabs)`.
    pub fn close_window(&mut self, win_id: u64) -> Option<(bool, StateMutation)> {
        let pos = self.windows.iter().position(|w| w.id == win_id)?;
        let removed = self.windows.remove(pos);
        let was_private = removed.is_private;
        let destroy_webviews: Vec<u64> = removed
            .workspaces
            .into_iter()
            .flat_map(|ws| ws.tabs.into_iter().map(|t| t.id))
            .collect();

        if self.active_window_id == win_id {
            self.active_window_id = self
                .windows
                .iter()
                .find(|w| !w.is_private)
                .or_else(|| self.windows.first())
                .map(|w| w.id)
                .unwrap_or(0);
        }

        Some((
            was_private,
            StateMutation {
                destroy_webviews,
                active_tab_changed: false,
                dirty: !was_private,
                ..Default::default()
            },
        ))
    }

    pub fn create_workspace(
        &mut self,
        win_id: u64,
        name: String,
        icon: String,
        color: String,
    ) -> StateMutation {
        let Some(ws_count) = self.window(win_id).map(|w| w.workspaces.len()) else {
            return StateMutation::default();
        };
        let is_private = self.is_window_private(win_id);
        let ws_id = self.alloc_id();
        let tab_id = self.alloc_id();

        let clean_name = if name.trim().is_empty() {
            format!("Espace {}", ws_count + 1)
        } else {
            name.trim().to_string()
        };
        let clean_icon = sanitize_workspace_icon(&icon)
            .unwrap_or_else(default_workspace_icon);
        let clean_color = normalize_workspace_color(&color)
            .unwrap_or_else(|| WORKSPACE_COLORS[ws_count % WORKSPACE_COLORS.len()].to_string());

        if let Some(win) = self.window_mut(win_id) {
            win.stamp_active_tab_now();
            win.workspaces.push(Workspace {
                id: ws_id,
                name: clean_name,
                icon: clean_icon,
                color: clean_color,
                tabs: vec![Tab::new_internal(tab_id)],
                active_tab_id: Some(tab_id),
                split_view: None,
                tab_groups: Vec::new(),
            });
            win.active_workspace_id = ws_id;
        }

        StateMutation {
            active_tab_changed: true,
            dirty: !is_private,
            ..Default::default()
        }
    }

    /// Creates a new workspace pre-populated with a single tab navigating to `url`
    /// (used by the native right-click menu "Ouvrir le lien dans un espace → Nouvel espace").
    pub fn create_workspace_with_url(
        &mut self,
        win_id: u64,
        url: String,
    ) -> Option<(u64, u64, String, String, StateMutation)> {
        let ws_count = self.window(win_id)?.workspaces.len();
        let is_private = self.is_window_private(win_id);
        let ws_id = self.alloc_id();
        let tab_id = self.alloc_id();

        let clean_name = format!("Espace {}", ws_count + 1);
        let clean_icon = default_workspace_icon();
        let clean_color = WORKSPACE_COLORS[ws_count % WORKSPACE_COLORS.len()].to_string();

        if let Some(win) = self.window_mut(win_id) {
            win.stamp_active_tab_now();
            win.workspaces.push(Workspace {
                id: ws_id,
                name: clean_name.clone(),
                icon: clean_icon,
                color: clean_color.clone(),
                tabs: vec![Tab::from_url(tab_id, url, false)],
                active_tab_id: Some(tab_id),
                split_view: None,
                tab_groups: Vec::new(),
            });
            win.active_workspace_id = ws_id;
        }

        Some((
            ws_id,
            tab_id,
            clean_name,
            clean_color,
            StateMutation {
                active_tab_changed: true,
                dirty: !is_private,
                ..Default::default()
            },
        ))
    }
    /// (zero WebViews, zero HTTP requests, zero RAM until individually activated).
    ///
    /// When `new_workspace` is `Some((name, icon, color))`, creates a dedicated background
    /// workspace holding the imported tabs without switching away from the active page.
    /// Otherwise appends the deferred tabs to the window's active workspace.
    pub fn import_deferred_tabs(
        &mut self,
        win_id: u64,
        tabs: &[crate::importer::ImportedTab],
        new_workspace: Option<(String, String, String)>,
    ) -> (usize, Option<String>, StateMutation) {
        if tabs.is_empty() || self.window(win_id).is_none() {
            return (0, None, StateMutation::default());
        }
        let is_private = self.is_window_private(win_id);

        // Build all imported tabs as strictly Deferred (background = true)
        let mut built_tabs: Vec<Tab> = Vec::with_capacity(tabs.len());
        for src in tabs {
            let clean_url = src.url.trim();
            if !(clean_url.starts_with("https://") || clean_url.starts_with("http://")) {
                continue;
            }
            let tab_id = self.alloc_id();
            let mut tab = Tab::from_url(tab_id, clean_url.to_string(), true);
            if !src.title.trim().is_empty() {
                tab.title = src.title.trim().to_string();
            }
            tab.pinned = src.pinned;
            tab.load_state = TabLoadState::Deferred;
            built_tabs.push(tab);
        }

        if built_tabs.is_empty() {
            return (0, None, StateMutation::default());
        }

        // Keep pinned tabs first, preserving relative order
        built_tabs.sort_by_key(|t| !t.pinned);
        let imported_count = built_tabs.len();

        let created_ws_name = if let Some((base_name, icon, color)) = new_workspace {
            let ws_id = self.alloc_id();
            let ws_count = self.window(win_id).map(|w| w.workspaces.len()).unwrap_or(0);
            let existing_names: Vec<String> = self
                .window(win_id)
                .map(|w| w.workspaces.iter().map(|ws| ws.name.clone()).collect())
                .unwrap_or_default();
            let mut candidate = base_name.trim().to_string();
            if candidate.is_empty() {
                candidate = format!("Import {}", ws_count + 1);
            }
            let mut final_name = candidate.clone();
            let mut suffix = 2usize;
            while existing_names
                .iter()
                .any(|n| n.eq_ignore_ascii_case(&final_name))
            {
                final_name = format!("{candidate} ({suffix})");
                suffix += 1;
            }

            let clean_icon = sanitize_workspace_icon(&icon).unwrap_or_else(default_workspace_icon);
            let clean_color = normalize_workspace_color(&color)
                .unwrap_or_else(|| WORKSPACE_COLORS[ws_count % WORKSPACE_COLORS.len()].to_string());
            let first_tab_id = built_tabs.first().map(|t| t.id);

            if let Some(win) = self.window_mut(win_id) {
                win.workspaces.push(Workspace {
                    id: ws_id,
                    name: final_name.clone(),
                    icon: clean_icon,
                    color: clean_color,
                    tabs: built_tabs,
                    active_tab_id: first_tab_id,
                    split_view: None,
                    tab_groups: Vec::new(),
                });
            }
            Some(final_name)
        } else {
            if let Some(win) = self.window_mut(win_id) {
                if let Some(ws) = win.active_workspace_mut() {
                    let mut pinned_new: Vec<Tab> = Vec::new();
                    let mut normal_new: Vec<Tab> = Vec::new();
                    for t in built_tabs {
                        if t.pinned {
                            pinned_new.push(t);
                        } else {
                            normal_new.push(t);
                        }
                    }
                    let pinned_insert_at = ws.tabs.iter().take_while(|t| t.pinned).count();
                    for (offset, t) in pinned_new.into_iter().enumerate() {
                        ws.tabs.insert(pinned_insert_at + offset, t);
                    }
                    ws.tabs.extend(normal_new);
                }
            }
            None
        };

        (
            imported_count,
            created_ws_name,
            StateMutation {
                dirty: !is_private,
                ..Default::default()
            },
        )
    }

    pub fn update_workspace(
        &mut self,
        win_id: u64,
        workspace_id: u64,
        name: String,
        icon: String,
        color: String,
    ) -> StateMutation {
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return StateMutation::default();
        };
        let Some(ws) = win.workspaces.iter_mut().find(|w| w.id == workspace_id) else {
            return StateMutation::default();
        };
        if !name.trim().is_empty() {
            ws.name = name.trim().to_string();
        }
        if let Some(clean_icon) = sanitize_workspace_icon(&icon) {
            ws.icon = clean_icon;
        }
        if let Some(clean_color) = normalize_workspace_color(&color) {
            ws.color = clean_color;
        }
        StateMutation {
            dirty: !is_private,
            ..Default::default()
        }
    }

    pub fn delete_workspace(&mut self, win_id: u64, workspace_id: u64) -> StateMutation {
        let is_private = self.is_window_private(win_id);
        let needs_replacement = {
            let Some(win) = self.window(win_id) else {
                return StateMutation::default();
            };
            if !win.workspaces.iter().any(|w| w.id == workspace_id) {
                return StateMutation::default();
            }
            win.workspaces.len() == 1
        };

        let replacement_ids = if needs_replacement {
            Some((self.alloc_id(), self.alloc_id()))
        } else {
            None
        };

        let Some(win) = self.window_mut(win_id) else {
            return StateMutation::default();
        };
        let Some(pos) = win.workspaces.iter().position(|w| w.id == workspace_id) else {
            return StateMutation::default();
        };
        let removed = win.workspaces.remove(pos);
        let destroy_webviews: Vec<u64> = removed.tabs.into_iter().map(|t| t.id).collect();

        if let Some((ws_id, tab_id)) = replacement_ids {
            win.workspaces.push(Workspace {
                id: ws_id,
                name: if is_private {
                    "Navigation privée".to_string()
                } else {
                    "Espace principal".to_string()
                },
                icon: if is_private {
                    "🕵️".to_string()
                } else {
                    "🌐".to_string()
                },
                color: if is_private {
                    "purple".to_string()
                } else {
                    "blue".to_string()
                },
                tabs: vec![Tab::new_internal(tab_id)],
                active_tab_id: Some(tab_id),
                split_view: None,
                tab_groups: Vec::new(),
            });
            win.active_workspace_id = ws_id;
        } else if win.active_workspace_id == workspace_id {
            let next_idx = pos.min(win.workspaces.len() - 1);
            win.active_workspace_id = win.workspaces[next_idx].id;
        }

        StateMutation {
            destroy_webviews,
            active_tab_changed: true,
            dirty: !is_private,
            ..Default::default()
        }
    }

    pub fn switch_workspace(&mut self, win_id: u64, workspace_id: u64) -> StateMutation {
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return StateMutation::default();
        };
        if win.active_workspace_id == workspace_id {
            return StateMutation::default();
        }
        if !win.workspaces.iter().any(|w| w.id == workspace_id) {
            return StateMutation::default();
        }
        win.stamp_active_tab_now();
        win.active_workspace_id = workspace_id;
        win.stamp_active_tab_now();
        StateMutation {
            active_tab_changed: true,
            dirty: !is_private,
            ..Default::default()
        }
    }

    /// Opens a tab at the end of the specified window & workspace.
    /// When `background` is true, the tab stays `Deferred` with ZERO network requests
    /// until the user activates it for the first time.
    pub fn open_tab(
        &mut self,
        win_id: u64,
        workspace_id: u64,
        url: String,
        background: bool,
    ) -> (u64, StateMutation) {
        self.open_tab_internal(win_id, workspace_id, None, url, background)
    }

    /// Opens a tab directly after `after_tab_id` (e.g. Ctrl+click or `target="_blank"`
    /// from an existing page), clamped past any pinned tabs.
    pub fn open_tab_after(
        &mut self,
        win_id: u64,
        workspace_id: u64,
        after_tab_id: u64,
        url: String,
        background: bool,
    ) -> (u64, StateMutation) {
        self.open_tab_internal(win_id, workspace_id, Some(after_tab_id), url, background)
    }

    fn open_tab_internal(
        &mut self,
        win_id: u64,
        workspace_id: u64,
        after_tab_id: Option<u64>,
        url: String,
        background: bool,
    ) -> (u64, StateMutation) {
        let is_private = self.is_window_private(win_id);
        if !background {
            if let Some(win) = self.window_mut(win_id) {
                win.stamp_active_tab_now();
            }
        }
        let tab_id = self.alloc_id();
        let mut tab = Tab::from_url(tab_id, url, background);
        let new_tab_position = self.settings.new_tab_position;

        if let Some(win) = self.window_mut(win_id) {
            if let Some(ws) = win.workspaces.iter_mut().find(|w| w.id == workspace_id) {
                let effective_anchor = after_tab_id.or_else(|| {
                    if new_tab_position == NewTabPosition::NextToActive {
                        ws.active_tab_id
                    } else {
                        None
                    }
                });
                if let Some(anchor_id) = effective_anchor {
                    let inherited_group = after_tab_id.and_then(|aid| {
                        ws.tabs
                            .iter()
                            .find(|t| t.id == aid && !t.pinned)
                            .and_then(|t| t.group_id)
                    });
                    if inherited_group.is_some() {
                        tab.group_id = inherited_group;
                    }
                    let pinned_count = ws.tabs.iter().take_while(|t| t.pinned).count();
                    let insert_pos = ws
                        .tabs
                        .iter()
                        .position(|t| t.id == anchor_id)
                        .map(|p| (p + 1).max(pinned_count))
                        .unwrap_or(ws.tabs.len());
                    ws.tabs.insert(insert_pos, tab);
                    if !background && inherited_group.is_some() {
                        ws.ensure_group_expanded_for_tab(tab_id);
                    }
                    ws.normalize_tab_groups();
                } else {
                    ws.tabs.push(tab);
                }
                if !background {
                    ws.active_tab_id = Some(tab_id);
                }
            }
            if !background {
                win.active_workspace_id = workspace_id;
            }
        }

        (
            tab_id,
            StateMutation {
                active_tab_changed: !background,
                dirty: !is_private,
                ..Default::default()
            },
        )
    }

    pub fn activate_tab(&mut self, tab_id: u64) -> (Option<u64>, StateMutation) {
        let Some((win_id, _, _)) = self.find_tab(tab_id) else {
            return (None, StateMutation::default());
        };
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return (None, StateMutation::default());
        };
        win.stamp_active_tab_now();
        let mut target_ws = None;
        for ws in &mut win.workspaces {
            if let Some(tab) = ws.tabs.iter_mut().find(|t| t.id == tab_id) {
                tab.last_active_at = Some(Instant::now());
                tab.auto_unloaded = false;
                ws.active_tab_id = Some(tab_id);
                ws.ensure_group_expanded_for_tab(tab_id);
                target_ws = Some(ws.id);
                break;
            }
        }
        let Some(ws_id) = target_ws else {
            return (None, StateMutation::default());
        };
        win.active_workspace_id = ws_id;
        (
            Some(win_id),
            StateMutation {
                active_tab_changed: true,
                dirty: !is_private,
                ..Default::default()
            },
        )
    }

    pub fn close_tab(&mut self, tab_id: u64) -> (Option<u64>, StateMutation) {
        let Some((win_id, ws_id, _)) = self.find_tab(tab_id) else {
            return (None, StateMutation::default());
        };
        let is_private = self.is_window_private(win_id);
        let becomes_empty = self
            .window(win_id)
            .and_then(|w| w.workspaces.iter().find(|ws| ws.id == ws_id))
            .map(|ws| ws.tabs.len() <= 1)
            .unwrap_or(false);
        let replacement_id = if becomes_empty {
            Some(self.alloc_id())
        } else {
            None
        };

        let focus_mode = self.settings.close_tab_focus;
        let Some(win) = self.window_mut(win_id) else {
            return (None, StateMutation::default());
        };
        let Some(wi) = win.workspaces.iter().position(|ws| ws.id == ws_id) else {
            return (None, StateMutation::default());
        };
        let Some(ti) = win.workspaces[wi].tabs.iter().position(|t| t.id == tab_id) else {
            return (None, StateMutation::default());
        };

        let was_active = win.workspaces[wi].active_tab_id == Some(tab_id);
        let was_in_displayed_split = win.workspaces[wi]
            .active_split()
            .map(|sv| sv.contains_tab(tab_id))
            .unwrap_or(false);
        let split_companion_id = win.workspaces[wi].split_view.as_ref().and_then(|sv| {
            let pos = sv.pane_index_of(tab_id)?;
            let fallback_idx = if pos > 0 { pos - 1 } else { 1 };
            sv.pane_tab_ids.get(fallback_idx).copied()
        });
        win.workspaces[wi].tabs.remove(ti);
        if let Some(sv) = win.workspaces[wi].split_view.take() {
            win.workspaces[wi].split_view = sv.remove_tab(tab_id);
            win.workspaces[wi].sanitize_split_view();
        }

        // Spec: closing the last tab of a workspace keeps the workspace alive with a new tab.
        if let Some(rep_id) = replacement_id {
            win.workspaces[wi].tabs.push(Tab::new_internal(rep_id));
            win.workspaces[wi].active_tab_id = Some(rep_id);
        } else if was_active {
            let companion_idx = split_companion_id.and_then(|cid| {
                win.workspaces[wi].tabs.iter().position(|t| t.id == cid)
            });
            let next_idx = if let Some(cidx) = companion_idx {
                cidx
            } else if focus_mode == CloseTabFocus::LastActive {
                win.workspaces[wi]
                    .tabs
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, t)| t.last_active_at.map(|ts| (idx, ts)))
                    .max_by_key(|(_, ts)| *ts)
                    .map(|(idx, _)| idx)
                    .unwrap_or_else(|| ti.min(win.workspaces[wi].tabs.len() - 1))
            } else {
                ti.min(win.workspaces[wi].tabs.len() - 1)
            };
            let next_id = win.workspaces[wi].tabs[next_idx].id;
            win.workspaces[wi].active_tab_id = Some(next_id);
            win.workspaces[wi].tabs[next_idx].last_active_at = Some(Instant::now());
            win.workspaces[wi].tabs[next_idx].auto_unloaded = false;
            win.workspaces[wi].ensure_group_expanded_for_tab(next_id);
        }
        win.workspaces[wi].normalize_tab_groups();

        let affected_active_ws = win.workspaces[wi].id == win.active_workspace_id;

        (
            Some(win_id),
            StateMutation {
                destroy_webviews: vec![tab_id],
                active_tab_changed: (was_active || was_in_displayed_split) && affected_active_ws,
                dirty: !is_private,
                ..Default::default()
            },
        )
    }

    /// Duplicates `tab_id` right next to it (clamped past pinned tabs) and activates the duplicate.
    /// Returns `(Some((win_id, new_tab_id)), mutation)`.
    pub fn duplicate_tab(&mut self, tab_id: u64) -> (Option<(u64, u64)>, StateMutation) {
        let Some((win_id, ws_id, url)) = self
            .find_tab(tab_id)
            .map(|(w, ws, t)| (w, ws, t.url.clone()))
        else {
            return (None, StateMutation::default());
        };
        let (new_id, mutation) = self.open_tab_after(win_id, ws_id, tab_id, url, false);
        (Some((win_id, new_id)), mutation)
    }

    /// Closes all unpinned tabs in the same workspace except `keep_tab_id`.
    /// Returns `(win_id, closed_external_records, mutation)`.
    pub fn close_other_tabs(
        &mut self,
        keep_tab_id: u64,
    ) -> (Option<u64>, Vec<(String, String)>, StateMutation) {
        let Some((win_id, ws_id, _)) = self.find_tab(keep_tab_id) else {
            return (None, Vec::new(), StateMutation::default());
        };
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return (None, Vec::new(), StateMutation::default());
        };
        let Some(ws) = win.workspaces.iter_mut().find(|w| w.id == ws_id) else {
            return (Some(win_id), Vec::new(), StateMutation::default());
        };

        let mut destroy_webviews = Vec::new();
        let mut closed_records = Vec::new();
        let prev_active = ws.active_tab_id;
        ws.tabs.retain(|t| {
            if t.id == keep_tab_id || t.pinned {
                true
            } else {
                destroy_webviews.push(t.id);
                if !t.is_internal() {
                    closed_records.push((t.url.clone(), t.display_title()));
                }
                false
            }
        });

        if destroy_webviews.is_empty() {
            return (Some(win_id), Vec::new(), StateMutation::default());
        }

        let active_missing = prev_active
            .map(|aid| !ws.tabs.iter().any(|t| t.id == aid))
            .unwrap_or(true);
        let split_cleared = ws.sanitize_split_view();
        if active_missing {
            ws.active_tab_id = Some(keep_tab_id);
            if let Some(tab) = ws.tabs.iter_mut().find(|t| t.id == keep_tab_id) {
                tab.last_active_at = Some(Instant::now());
                tab.auto_unloaded = false;
            }
            ws.ensure_group_expanded_for_tab(keep_tab_id);
        }
        ws.normalize_tab_groups();
        let affected_active_ws = ws.id == win.active_workspace_id;

        (
            Some(win_id),
            closed_records,
            StateMutation {
                destroy_webviews,
                active_tab_changed: (active_missing || split_cleared) && affected_active_ws,
                dirty: !is_private,
                ..Default::default()
            },
        )
    }

    /// Closes all unpinned tabs positioned after `anchor_tab_id` in the same workspace.
    /// Returns `(win_id, closed_external_records, mutation)`.
    pub fn close_tabs_to_right(
        &mut self,
        anchor_tab_id: u64,
    ) -> (Option<u64>, Vec<(String, String)>, StateMutation) {
        let Some((win_id, ws_id, _)) = self.find_tab(anchor_tab_id) else {
            return (None, Vec::new(), StateMutation::default());
        };
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return (None, Vec::new(), StateMutation::default());
        };
        let Some(ws) = win.workspaces.iter_mut().find(|w| w.id == ws_id) else {
            return (Some(win_id), Vec::new(), StateMutation::default());
        };
        let Some(anchor_pos) = ws.tabs.iter().position(|t| t.id == anchor_tab_id) else {
            return (Some(win_id), Vec::new(), StateMutation::default());
        };

        let mut destroy_webviews = Vec::new();
        let mut closed_records = Vec::new();
        let prev_active = ws.active_tab_id;
        let mut idx = 0usize;
        ws.tabs.retain(|t| {
            let cur = idx;
            idx += 1;
            if cur <= anchor_pos || t.pinned {
                true
            } else {
                destroy_webviews.push(t.id);
                if !t.is_internal() {
                    closed_records.push((t.url.clone(), t.display_title()));
                }
                false
            }
        });

        if destroy_webviews.is_empty() {
            return (Some(win_id), Vec::new(), StateMutation::default());
        }

        let active_missing = prev_active
            .map(|aid| !ws.tabs.iter().any(|t| t.id == aid))
            .unwrap_or(true);
        let split_cleared = ws.sanitize_split_view();
        if active_missing {
            ws.active_tab_id = Some(anchor_tab_id);
            if let Some(tab) = ws.tabs.iter_mut().find(|t| t.id == anchor_tab_id) {
                tab.last_active_at = Some(Instant::now());
                tab.auto_unloaded = false;
            }
            ws.ensure_group_expanded_for_tab(anchor_tab_id);
        }
        ws.normalize_tab_groups();
        let affected_active_ws = ws.id == win.active_workspace_id;

        (
            Some(win_id),
            closed_records,
            StateMutation {
                destroy_webviews,
                active_tab_changed: (active_missing || split_cleared) && affected_active_ws,
                dirty: !is_private,
                ..Default::default()
            },
        )
    }

    pub fn set_tab_muted(&mut self, tab_id: u64, muted: bool) -> Option<(u64, bool)> {
        let (win_id, _, tab) = self.find_tab_mut(tab_id)?;
        if tab.is_muted != muted {
            tab.is_muted = muted;
            return Some((win_id, true));
        }
        Some((win_id, false))
    }

    pub fn set_tab_zoom(&mut self, tab_id: u64, zoom: Option<u16>) -> Option<(u64, u16)> {
        let default_zoom = self.settings.default_zoom_percent;
        let clamped = zoom.map(|z| z.clamp(50, 300));
        let normalized = clamped.filter(|&z| z != default_zoom);
        let (win_id, _, tab) = self.find_tab_mut(tab_id)?;
        tab.zoom_percent = normalized;
        Some((win_id, normalized.unwrap_or(default_zoom)))
    }

    pub fn effective_tab_zoom(&self, tab: &Tab) -> u16 {
        tab.zoom_percent
            .unwrap_or(self.settings.default_zoom_percent)
            .clamp(50, 300)
    }

    pub fn unload_tab(&mut self, tab_id: u64) -> (Option<u64>, StateMutation) {
        let Some((win_id, _, _)) = self.find_tab(tab_id) else {
            return (None, StateMutation::default());
        };
        // Never unload any currently visible tab (active tab or either pane of an active split view).
        if self
            .window(win_id)
            .map(|w| w.is_tab_visible(tab_id))
            .unwrap_or(false)
        {
            return (Some(win_id), StateMutation::default());
        }
        let Some((_, _, tab)) = self.find_tab_mut(tab_id) else {
            return (None, StateMutation::default());
        };
        if tab.is_internal() || tab.load_state == TabLoadState::Deferred {
            return (Some(win_id), StateMutation::default());
        }
        tab.load_state = TabLoadState::Deferred;
        tab.is_audible = false;
        tab.in_pip = false;
        tab.auto_unloaded = false;
        (
            Some(win_id),
            StateMutation {
                unload_webviews: vec![tab_id],
                dirty: false,
                ..Default::default()
            },
        )
    }

    /// Force-terminates a loaded tab's WebView from the Task Manager, freeing its memory
    /// and returning it to `Deferred` (reloaded on demand when revisited). If the tab was
    /// displayed alongside another pane in Split View, detaches it from the split so it
    /// does not immediately respawn.
    pub fn terminate_tab_process(&mut self, tab_id: u64) -> (Option<u64>, StateMutation) {
        let Some((win_id, ws_id, _)) = self.find_tab(tab_id) else {
            return (None, StateMutation::default());
        };
        let mut detached_from_split = false;
        if let Some(win) = self.window_mut(win_id) {
            if let Some(ws) = win.workspaces.iter_mut().find(|w| w.id == ws_id) {
                if let Some(sv) = ws.split_view.take() {
                    if sv.contains_tab(tab_id) {
                        ws.split_view = sv.remove_tab(tab_id);
                        detached_from_split = true;
                    } else {
                        ws.split_view = Some(sv);
                    }
                }
            }
        }
        let Some((_, _, tab)) = self.find_tab_mut(tab_id) else {
            return (None, StateMutation::default());
        };
        if tab.is_internal() || tab.load_state == TabLoadState::Deferred {
            return (Some(win_id), StateMutation::default());
        }
        tab.load_state = TabLoadState::Deferred;
        tab.is_audible = false;
        tab.in_pip = false;
        tab.auto_unloaded = false;
        (
            Some(win_id),
            StateMutation {
                unload_webviews: vec![tab_id],
                active_tab_changed: detached_from_split,
                dirty: false,
                ..Default::default()
            },
        )
    }

    pub fn unload_other_tabs(&mut self, win_id: u64) -> StateMutation {
        let protect_pinned = self.settings.protect_pinned_tabs;
        let protect_audible = self.settings.protect_audible_tabs;
        let excluded_domains = self.settings.memory_saver_excluded_domains.clone();
        let Some(win) = self.window_mut(win_id) else {
            return StateMutation::default();
        };
        let visible_ids = win.visible_tab_ids();
        let mut unloaded = Vec::new();
        for ws in &mut win.workspaces {
            for tab in &mut ws.tabs {
                if visible_ids.contains(&tab.id) || tab.is_internal() {
                    continue;
                }
                if (protect_pinned && tab.pinned)
                    || (protect_audible && tab.is_audible)
                    || tab.in_pip
                    || is_url_excluded_from_memory_saver(&tab.url, &excluded_domains)
                {
                    continue;
                }
                if tab.load_state != TabLoadState::Deferred {
                    tab.load_state = TabLoadState::Deferred;
                    tab.is_audible = false;
                    tab.in_pip = false;
                    tab.auto_unloaded = false;
                    unloaded.push(tab.id);
                }
            }
        }
        StateMutation {
            unload_webviews: unloaded,
            dirty: false,
            ..Default::default()
        }
    }

    pub fn set_tab_audible(&mut self, tab_id: u64, audible: bool) -> Option<(u64, bool)> {
        let (win_id, _, tab) = self.find_tab_mut(tab_id)?;
        if tab.is_audible != audible {
            tab.is_audible = audible;
            if !audible {
                tab.last_active_at = Some(Instant::now());
            }
            return Some((win_id, true));
        }
        Some((win_id, false))
    }

    pub fn set_tab_in_pip(&mut self, tab_id: u64, in_pip: bool) -> Option<(u64, bool)> {
        let (win_id, _, tab) = self.find_tab_mut(tab_id)?;
        if tab.in_pip != in_pip {
            tab.in_pip = in_pip;
            if !in_pip {
                tab.last_active_at = Some(Instant::now());
            }
            return Some((win_id, true));
        }
        Some((win_id, false))
    }

    /// Automatic Memory Saver sweep across ALL windows:
    /// 1) Unloads eligible background tabs idle for >= `memory_saver_timeout_secs`.
    /// 2) If `max_loaded_tabs > 0`, unloads oldest eligible background tabs (LRU) globally until within cap.
    /// Never unloads any window's active tab, internal tabs, or protected pinned/audible tabs.
    /// Returns `(win_id, tab_id)` pairs that were unloaded.
    pub fn collect_tabs_to_auto_unload(&mut self, now: Instant) -> Vec<(u64, u64)> {
        if !self.settings.memory_saver_enabled {
            return Vec::new();
        }

        let timeout = Duration::from_secs(self.settings.memory_saver_timeout_secs);
        let protect_pinned = self.settings.protect_pinned_tabs;
        let protect_audible = self.settings.protect_audible_tabs;
        let excluded_domains = self.settings.memory_saver_excluded_domains.clone();
        let max_loaded = self.settings.max_loaded_tabs;

        let mut unloaded = Vec::new();

        // Pass 1: Inactivity timeout across all windows
        if timeout.as_secs() > 0 {
            for win in &mut self.windows {
                let visible_ids = win.visible_tab_ids();
                for ws in &mut win.workspaces {
                    for tab in &mut ws.tabs {
                        if visible_ids.contains(&tab.id) || tab.is_internal() {
                            continue;
                        }
                        if !matches!(tab.load_state, TabLoadState::Loaded | TabLoadState::Loading) {
                            continue;
                        }
                        if (protect_pinned && tab.pinned)
                            || (protect_audible && tab.is_audible)
                            || tab.in_pip
                            || is_url_excluded_from_memory_saver(&tab.url, &excluded_domains)
                        {
                            continue;
                        }
                        let last = tab.last_active_at.get_or_insert(now);
                        if now.saturating_duration_since(*last) >= timeout {
                            tab.load_state = TabLoadState::Deferred;
                            tab.is_audible = false;
                            tab.in_pip = false;
                            tab.auto_unloaded = true;
                            unloaded.push((win.id, tab.id));
                        }
                    }
                }
            }
        }

        // Pass 2: Global LRU cap on loaded WebViews across all windows
        if max_loaded > 0 {
            let mut total_loaded = 0usize;
            let mut candidates: Vec<(u64, u64, Instant)> = Vec::new();

            for win in &self.windows {
                let visible_ids = win.visible_tab_ids();
                for ws in &win.workspaces {
                    for tab in &ws.tabs {
                        if !matches!(tab.load_state, TabLoadState::Loaded | TabLoadState::Loading) {
                            continue;
                        }
                        total_loaded += 1;
                        if visible_ids.contains(&tab.id) || tab.is_internal() {
                            continue;
                        }
                        if (protect_pinned && tab.pinned)
                            || (protect_audible && tab.is_audible)
                            || tab.in_pip
                            || is_url_excluded_from_memory_saver(&tab.url, &excluded_domains)
                        {
                            continue;
                        }
                        candidates.push((win.id, tab.id, tab.last_active_at.unwrap_or(now)));
                    }
                }
            }

            if total_loaded > max_loaded {
                candidates.sort_by_key(|(_, _, ts)| *ts);
                let excess = total_loaded - max_loaded;
                for (wid, tid, _) in candidates.into_iter().take(excess) {
                    if let Some((_, _, tab)) = self.find_tab_mut(tid) {
                        tab.load_state = TabLoadState::Deferred;
                        tab.is_audible = false;
                        tab.in_pip = false;
                        tab.auto_unloaded = true;
                        unloaded.push((wid, tid));
                    }
                }
            }
        }

        unloaded
    }

    pub fn toggle_pin_tab(&mut self, tab_id: u64) -> (Option<u64>, StateMutation) {
        let Some((win_id, _, _)) = self.find_tab(tab_id) else {
            return (None, StateMutation::default());
        };
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return (None, StateMutation::default());
        };
        for ws in &mut win.workspaces {
            if let Some(pos) = ws.tabs.iter().position(|t| t.id == tab_id) {
                let mut tab = ws.tabs.remove(pos);
                tab.pinned = !tab.pinned;
                if tab.pinned {
                    tab.group_id = None;
                }
                let pinned_count = ws.tabs.iter().take_while(|t| t.pinned).count();
                ws.tabs.insert(pinned_count, tab);
                ws.normalize_tab_groups();
                return (
                    Some(win_id),
                    StateMutation {
                        dirty: !is_private,
                        ..Default::default()
                    },
                );
            }
        }
        (None, StateMutation::default())
    }

    /// Reorders a tab within its current workspace while preserving its ID, WebView,
    /// deferred load state, and pinned/unpinned section boundaries.
    pub fn reorder_tab(&mut self, tab_id: u64, target_index: usize) -> (Option<u64>, StateMutation) {
        self.reorder_tab_with_group(tab_id, target_index, None)
    }

    /// Reorders a tab within its current workspace, optionally assigning/clearing its sub-group
    /// (`target_group_id = Some(Some(gid))` joins group `gid`, `Some(None)` ungroups, `None` infers from neighbors).
    pub fn reorder_tab_with_group(
        &mut self,
        tab_id: u64,
        target_index: usize,
        target_group_id: Option<Option<u64>>,
    ) -> (Option<u64>, StateMutation) {
        let Some((win_id, ws_id, _)) = self.find_tab(tab_id) else {
            return (None, StateMutation::default());
        };
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return (None, StateMutation::default());
        };
        let Some(ws) = win.workspaces.iter_mut().find(|w| w.id == ws_id) else {
            return (Some(win_id), StateMutation::default());
        };
        let Some(from_idx) = ws.tabs.iter().position(|t| t.id == tab_id) else {
            return (Some(win_id), StateMutation::default());
        };
        let len = ws.tabs.len();
        if len <= 1 && target_group_id.is_none() {
            return (Some(win_id), StateMutation::default());
        }
        let is_pinned = ws.tabs[from_idx].pinned;
        let pinned_count = ws.tabs.iter().take_while(|t| t.pinned).count();
        let clamped = if is_pinned {
            target_index.min(pinned_count.saturating_sub(1))
        } else {
            target_index.clamp(pinned_count, len.saturating_sub(1))
        };
        let prev_group = ws.tabs[from_idx].group_id;
        if from_idx == clamped && target_group_id.is_none() {
            return (Some(win_id), StateMutation::default());
        }
        let mut tab = ws.tabs.remove(from_idx);
        ws.tabs.insert(clamped, tab.clone());
        let inserted = &mut ws.tabs[clamped];

        if !is_pinned {
            if let Some(explicit_gid) = target_group_id {
                let valid = explicit_gid
                    .filter(|gid| ws.tab_groups.iter().any(|g| g.id == *gid));
                inserted.group_id = valid;
            } else {
                let left_gid = clamped
                    .checked_sub(1)
                    .and_then(|i| ws.tabs.get(i))
                    .and_then(|t| if t.pinned { None } else { t.group_id });
                let right_gid = ws
                    .tabs
                    .get(clamped + 1)
                    .and_then(|t| if t.pinned { None } else { t.group_id });
                if let Some(cur_gid) = prev_group {
                    let has_other_members = ws
                        .tabs
                        .iter()
                        .enumerate()
                        .any(|(i, t)| i != clamped && t.group_id == Some(cur_gid));
                    if has_other_members && left_gid != Some(cur_gid) && right_gid != Some(cur_gid)
                    {
                        if left_gid.is_some() && left_gid == right_gid {
                            tab.group_id = left_gid;
                        } else {
                            tab.group_id = None;
                        }
                        ws.tabs[clamped].group_id = tab.group_id;
                    }
                } else if left_gid.is_some() && left_gid == right_gid {
                    ws.tabs[clamped].group_id = left_gid;
                }
            }
        }
        ws.normalize_tab_groups();
        (
            Some(win_id),
            StateMutation {
                active_tab_changed: false,
                dirty: !is_private,
                ..Default::default()
            },
        )
    }

    // ==================== Sub-groups of tabs inside a workspace ====================

    /// Creates a new tab sub-group inside the tab's workspace and assigns `tab_id` to it.
    /// Pinned tabs cannot be grouped. Returns `(Some((win_id, group_id)), mutation)`.
    pub fn create_tab_group(
        &mut self,
        tab_id: u64,
        title: String,
        color: String,
    ) -> (Option<(u64, u64)>, StateMutation) {
        let Some((win_id, ws_id, is_pinned)) =
            self.find_tab(tab_id).map(|(w, ws, t)| (w, ws, t.pinned))
        else {
            return (None, StateMutation::default());
        };
        if is_pinned {
            return (None, StateMutation::default());
        }
        let is_private = self.is_window_private(win_id);
        let group_count = self
            .window(win_id)
            .and_then(|w| w.workspaces.iter().find(|ws| ws.id == ws_id))
            .map(|ws| ws.tab_groups.len())
            .unwrap_or(0);
        let group_id = self.alloc_id();
        let clean_title = {
            let trimmed = title.trim();
            if trimmed.is_empty() {
                format!("Groupe {}", group_count + 1)
            } else {
                trimmed.chars().take(48).collect()
            }
        };
        let clean_color = normalize_workspace_color(&color).unwrap_or_else(|| {
            WORKSPACE_COLORS[(group_count + 2) % WORKSPACE_COLORS.len()].to_string()
        });

        if let Some(win) = self.window_mut(win_id) {
            if let Some(ws) = win.workspaces.iter_mut().find(|w| w.id == ws_id) {
                ws.tab_groups.push(TabGroup {
                    id: group_id,
                    title: clean_title,
                    color: clean_color,
                    collapsed: false,
                });
                if let Some(tab) = ws.tabs.iter_mut().find(|t| t.id == tab_id) {
                    tab.group_id = Some(group_id);
                }
                ws.normalize_tab_groups();
            }
        }

        (
            Some((win_id, group_id)),
            StateMutation {
                active_tab_changed: false,
                dirty: !is_private,
                ..Default::default()
            },
        )
    }

    pub fn update_tab_group(
        &mut self,
        win_id: u64,
        group_id: u64,
        title: String,
        color: String,
    ) -> StateMutation {
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return StateMutation::default();
        };
        for ws in &mut win.workspaces {
            if let Some(group) = ws.tab_groups.iter_mut().find(|g| g.id == group_id) {
                let trimmed = title.trim();
                if !trimmed.is_empty() {
                    group.title = trimmed.chars().take(48).collect();
                }
                if let Some(c) = normalize_workspace_color(&color) {
                    group.color = c;
                }
                return StateMutation {
                    dirty: !is_private,
                    ..Default::default()
                };
            }
        }
        StateMutation::default()
    }

    pub fn toggle_tab_group_collapsed(&mut self, win_id: u64, group_id: u64) -> StateMutation {
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return StateMutation::default();
        };
        for ws in &mut win.workspaces {
            if let Some(group) = ws.tab_groups.iter_mut().find(|g| g.id == group_id) {
                group.collapsed = !group.collapsed;
                return StateMutation {
                    dirty: !is_private,
                    ..Default::default()
                };
            }
        }
        StateMutation::default()
    }

    pub fn add_tab_to_group(&mut self, tab_id: u64, group_id: u64) -> (Option<u64>, StateMutation) {
        let Some((win_id, ws_id, is_pinned)) =
            self.find_tab(tab_id).map(|(w, ws, t)| (w, ws, t.pinned))
        else {
            return (None, StateMutation::default());
        };
        if is_pinned {
            return (Some(win_id), StateMutation::default());
        }
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return (None, StateMutation::default());
        };
        let Some(ws) = win.workspaces.iter_mut().find(|w| w.id == ws_id) else {
            return (Some(win_id), StateMutation::default());
        };
        if !ws.tab_groups.iter().any(|g| g.id == group_id) {
            return (Some(win_id), StateMutation::default());
        }
        let Some(pos) = ws.tabs.iter().position(|t| t.id == tab_id) else {
            return (Some(win_id), StateMutation::default());
        };
        if ws.tabs[pos].group_id == Some(group_id) {
            return (Some(win_id), StateMutation::default());
        }
        let mut tab = ws.tabs.remove(pos);
        tab.group_id = Some(group_id);
        let insert_at = ws
            .tabs
            .iter()
            .rposition(|t| t.group_id == Some(group_id))
            .map(|p| p + 1)
            .unwrap_or(pos.min(ws.tabs.len()));
        ws.tabs.insert(insert_at, tab);
        if ws.active_tab_id == Some(tab_id) {
            ws.ensure_group_expanded_for_tab(tab_id);
        }
        ws.normalize_tab_groups();
        (
            Some(win_id),
            StateMutation {
                dirty: !is_private,
                ..Default::default()
            },
        )
    }

    pub fn remove_tab_from_group(&mut self, tab_id: u64) -> (Option<u64>, StateMutation) {
        let Some((win_id, ws_id, _)) = self.find_tab(tab_id) else {
            return (None, StateMutation::default());
        };
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return (None, StateMutation::default());
        };
        let Some(ws) = win.workspaces.iter_mut().find(|w| w.id == ws_id) else {
            return (Some(win_id), StateMutation::default());
        };
        let Some(pos) = ws.tabs.iter().position(|t| t.id == tab_id) else {
            return (Some(win_id), StateMutation::default());
        };
        let Some(old_gid) = ws.tabs[pos].group_id else {
            return (Some(win_id), StateMutation::default());
        };
        let mut tab = ws.tabs.remove(pos);
        tab.group_id = None;
        let after_group = ws
            .tabs
            .iter()
            .rposition(|t| t.group_id == Some(old_gid))
            .map(|p| p + 1)
            .unwrap_or(pos.min(ws.tabs.len()));
        ws.tabs.insert(after_group, tab);
        ws.normalize_tab_groups();
        (
            Some(win_id),
            StateMutation {
                dirty: !is_private,
                ..Default::default()
            },
        )
    }

    pub fn ungroup_tab_group(&mut self, win_id: u64, group_id: u64) -> StateMutation {
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return StateMutation::default();
        };
        for ws in &mut win.workspaces {
            if ws.tab_groups.iter().any(|g| g.id == group_id) {
                for tab in &mut ws.tabs {
                    if tab.group_id == Some(group_id) {
                        tab.group_id = None;
                    }
                }
                ws.tab_groups.retain(|g| g.id != group_id);
                return StateMutation {
                    dirty: !is_private,
                    ..Default::default()
                };
            }
        }
        StateMutation::default()
    }

    /// Closes all tabs belonging to `group_id` and removes the group.
    /// Keeps the workspace alive with a fresh `chromanion://newtab` if all tabs were in the group.
    pub fn close_tab_group(
        &mut self,
        win_id: u64,
        group_id: u64,
    ) -> (Vec<(String, String)>, StateMutation) {
        let is_private = self.is_window_private(win_id);
        let target_info = self.window(win_id).and_then(|w| {
            w.workspaces.iter().enumerate().find_map(|(wi, ws)| {
                if ws.tab_groups.iter().any(|g| g.id == group_id) {
                    let remaining = ws
                        .tabs
                        .iter()
                        .filter(|t| t.group_id != Some(group_id))
                        .count();
                    Some((wi, remaining == 0))
                } else {
                    None
                }
            })
        });
        let Some((wi, becomes_empty)) = target_info else {
            return (Vec::new(), StateMutation::default());
        };
        let replacement_id = if becomes_empty {
            Some(self.alloc_id())
        } else {
            None
        };
        let Some(win) = self.window_mut(win_id) else {
            return (Vec::new(), StateMutation::default());
        };
        let ws = &mut win.workspaces[wi];
        let prev_active = ws.active_tab_id;
        let first_removed_idx = ws
            .tabs
            .iter()
            .position(|t| t.group_id == Some(group_id))
            .unwrap_or(0);
        let mut destroy_webviews = Vec::new();
        let mut closed_records = Vec::new();
        ws.tabs.retain(|t| {
            if t.group_id == Some(group_id) {
                destroy_webviews.push(t.id);
                if !t.is_internal() {
                    closed_records.push((t.url.clone(), t.display_title()));
                }
                false
            } else {
                true
            }
        });
        ws.tab_groups.retain(|g| g.id != group_id);
        let split_cleared = ws.sanitize_split_view();

        let mut active_changed = split_cleared;
        if let Some(rep_id) = replacement_id {
            ws.tabs.push(Tab::new_internal(rep_id));
            ws.active_tab_id = Some(rep_id);
            active_changed = true;
        } else if prev_active
            .map(|aid| !ws.tabs.iter().any(|t| t.id == aid))
            .unwrap_or(true)
        {
            let next_idx = first_removed_idx.min(ws.tabs.len() - 1);
            let next_id = ws.tabs[next_idx].id;
            ws.active_tab_id = Some(next_id);
            ws.tabs[next_idx].last_active_at = Some(Instant::now());
            ws.tabs[next_idx].auto_unloaded = false;
            ws.ensure_group_expanded_for_tab(next_id);
            active_changed = true;
        }
        let affected_active_ws = ws.id == win.active_workspace_id;

        (
            closed_records,
            StateMutation {
                destroy_webviews,
                active_tab_changed: active_changed && affected_active_ws,
                dirty: !is_private,
                ..Default::default()
            },
        )
    }

    /// Unloads all non-active loaded tabs in `group_id` to free RAM while keeping the group intact.
    pub fn unload_tab_group(&mut self, win_id: u64, group_id: u64) -> StateMutation {
        let Some(win) = self.window_mut(win_id) else {
            return StateMutation::default();
        };
        let active_id = win.active_tab_id();
        let mut unloaded = Vec::new();
        for ws in &mut win.workspaces {
            if ws.tab_groups.iter().any(|g| g.id == group_id) {
                let split_visible: Vec<u64> = ws
                    .active_split()
                    .map(|sv| sv.pane_tab_ids.clone())
                    .unwrap_or_default();
                for tab in &mut ws.tabs {
                    let is_visible_split = split_visible.contains(&tab.id);
                    if tab.group_id == Some(group_id)
                        && Some(tab.id) != active_id
                        && !is_visible_split
                        && !tab.is_internal()
                        && tab.load_state != TabLoadState::Deferred
                    {
                        tab.load_state = TabLoadState::Deferred;
                        tab.is_audible = false;
                        tab.auto_unloaded = false;
                        unloaded.push(tab.id);
                    }
                }
                break;
            }
        }
        StateMutation {
            unload_webviews: unloaded,
            dirty: false,
            ..Default::default()
        }
    }

    /// Opens a new tab directly at the end of `group_id` inside its workspace.
    pub fn new_tab_in_group(
        &mut self,
        win_id: u64,
        group_id: u64,
        url: Option<String>,
        background: bool,
    ) -> Option<(u64, StateMutation)> {
        let ws_id = self.window(win_id)?.workspaces.iter().find_map(|ws| {
            ws.tab_groups
                .iter()
                .any(|g| g.id == group_id)
                .then_some(ws.id)
        })?;
        let is_private = self.is_window_private(win_id);
        if !background {
            if let Some(win) = self.window_mut(win_id) {
                win.stamp_active_tab_now();
            }
        }
        let tab_id = self.alloc_id();
        let mut tab = match url {
            Some(u) if !u.trim().is_empty() => Tab::from_url(tab_id, u, background),
            _ => Tab::new_internal(tab_id),
        };
        tab.group_id = Some(group_id);

        if let Some(win) = self.window_mut(win_id) {
            if let Some(ws) = win.workspaces.iter_mut().find(|w| w.id == ws_id) {
                let insert_pos = ws
                    .tabs
                    .iter()
                    .rposition(|t| t.group_id == Some(group_id))
                    .map(|p| p + 1)
                    .unwrap_or(ws.tabs.len());
                ws.tabs.insert(insert_pos, tab);
                if !background {
                    ws.active_tab_id = Some(tab_id);
                    ws.ensure_group_expanded_for_tab(tab_id);
                }
                ws.normalize_tab_groups();
            }
            if !background {
                win.active_workspace_id = ws_id;
            }
        }

        Some((
            tab_id,
            StateMutation {
                active_tab_changed: !background,
                dirty: !is_private,
                ..Default::default()
            },
        ))
    }

    /// Moves a tab to another workspace within the same window while preserving its ID,
    /// WebView, and load state.
    pub fn move_tab_to_workspace(
        &mut self,
        tab_id: u64,
        target_ws_id: u64,
    ) -> (Option<u64>, StateMutation) {
        self.move_tab_to_workspace_at(tab_id, target_ws_id, None)
    }

    /// Moves a tab to another workspace at an optional index while preserving pinned boundaries,
    /// its ID, WebView, and deferred load state.
    pub fn move_tab_to_workspace_at(
        &mut self,
        tab_id: u64,
        target_ws_id: u64,
        target_index: Option<usize>,
    ) -> (Option<u64>, StateMutation) {
        let Some((win_id, src_ws_id, _)) = self.find_tab(tab_id) else {
            return (None, StateMutation::default());
        };
        if src_ws_id == target_ws_id {
            return (Some(win_id), StateMutation::default());
        }
        let target_exists = self
            .window(win_id)
            .map(|w| w.workspaces.iter().any(|ws| ws.id == target_ws_id))
            .unwrap_or(false);
        if !target_exists {
            return (Some(win_id), StateMutation::default());
        }
        let is_private = self.is_window_private(win_id);
        let becomes_empty = self
            .window(win_id)
            .and_then(|w| w.workspaces.iter().find(|ws| ws.id == src_ws_id))
            .map(|ws| ws.tabs.len() <= 1)
            .unwrap_or(false);
        let replacement_id = if becomes_empty {
            Some(self.alloc_id())
        } else {
            None
        };

        let Some(win) = self.window_mut(win_id) else {
            return (None, StateMutation::default());
        };
        let Some(wi) = win.workspaces.iter().position(|ws| ws.id == src_ws_id) else {
            return (None, StateMutation::default());
        };
        let Some(ti) = win.workspaces[wi].tabs.iter().position(|t| t.id == tab_id) else {
            return (None, StateMutation::default());
        };

        let was_active = win.workspaces[wi].active_tab_id == Some(tab_id);
        let src_is_active_ws = win.workspaces[wi].id == win.active_workspace_id;
        let was_in_displayed_split = win.workspaces[wi]
            .active_split()
            .map(|sv| sv.contains_tab(tab_id))
            .unwrap_or(false);
        let mut tab = win.workspaces[wi].tabs.remove(ti);
        tab.group_id = None;
        win.workspaces[wi].sanitize_split_view();

        if let Some(rep_id) = replacement_id {
            win.workspaces[wi].tabs.push(Tab::new_internal(rep_id));
            win.workspaces[wi].active_tab_id = Some(rep_id);
        } else if was_active {
            let next_idx = ti.min(win.workspaces[wi].tabs.len() - 1);
            let next_id = win.workspaces[wi].tabs[next_idx].id;
            win.workspaces[wi].active_tab_id = Some(next_id);
            win.workspaces[wi].tabs[next_idx].last_active_at = Some(Instant::now());
            win.workspaces[wi].tabs[next_idx].auto_unloaded = false;
            win.workspaces[wi].ensure_group_expanded_for_tab(next_id);
        }
        win.workspaces[wi].normalize_tab_groups();

        if let Some(dst) = win.workspaces.iter_mut().find(|w| w.id == target_ws_id) {
            let pinned_count = dst.tabs.iter().take_while(|t| t.pinned).count();
            let insert_at = if tab.pinned {
                target_index
                    .map(|idx| idx.min(pinned_count))
                    .unwrap_or(pinned_count)
            } else {
                target_index
                    .map(|idx| idx.clamp(pinned_count, dst.tabs.len()))
                    .unwrap_or(dst.tabs.len())
            };
            dst.tabs.insert(insert_at, tab);
        }

        (
            Some(win_id),
            StateMutation {
                active_tab_changed: (was_active || was_in_displayed_split) && src_is_active_ws,
                dirty: !is_private,
                ..Default::default()
            },
        )
    }

    /// Returns `true` if `tab_id` is the only tab in a single-workspace window.
    pub fn is_sole_tab_in_window(&self, tab_id: u64) -> bool {
        let Some((win_id, _, _)) = self.find_tab(tab_id) else {
            return false;
        };
        self.window(win_id)
            .map(|w| w.workspaces.len() == 1 && w.workspaces[0].tabs.len() == 1)
            .unwrap_or(false)
    }

    /// Moves a tab to another open window of the SAME privacy mode (normal↔normal or private↔private),
    /// optionally targeting a specific workspace, insertion index, and tab sub-group.
    ///
    /// When `close_empty_source` is `true` and the source window only contained this single tab in
    /// a single workspace, `src_window_emptied` is returned as `true` without creating a replacement
    /// `newtab` so the caller can close the now-empty source window cleanly.
    pub fn move_tab_to_window_at(
        &mut self,
        tab_id: u64,
        target_win_id: u64,
        target_ws_id: Option<u64>,
        target_index: Option<usize>,
        target_group_id: Option<Option<u64>>,
        close_empty_source: bool,
    ) -> Option<TabWindowMoveResult> {
        let (src_win_id, src_ws_id, _) = self.find_tab(tab_id)?;
        if src_win_id == target_win_id {
            return None;
        }
        let src_private = self.is_window_private(src_win_id);
        let dst_private = self.window(target_win_id)?.is_private;
        // Strict isolation: never move tabs between normal and private windows.
        if src_private != dst_private {
            return None;
        }

        let (ws_becomes_empty, src_is_single_ws) = self
            .window(src_win_id)
            .map(|w| {
                let single_ws = w.workspaces.len() <= 1;
                let ws_empty = w
                    .workspaces
                    .iter()
                    .find(|ws| ws.id == src_ws_id)
                    .map(|ws| ws.tabs.len() <= 1)
                    .unwrap_or(false);
                (ws_empty, single_ws)
            })
            .unwrap_or((false, false));

        let src_window_emptied = close_empty_source && ws_becomes_empty && src_is_single_ws;
        let replacement_id = if ws_becomes_empty && !src_window_emptied {
            Some(self.alloc_id())
        } else {
            None
        };

        let mut moved_tab = {
            let src_win = self.window_mut(src_win_id)?;
            let wi = src_win.workspaces.iter().position(|ws| ws.id == src_ws_id)?;
            let ti = src_win.workspaces[wi]
                .tabs
                .iter()
                .position(|t| t.id == tab_id)?;
            let was_active = src_win.workspaces[wi].active_tab_id == Some(tab_id);
            let mut tab = src_win.workspaces[wi].tabs.remove(ti);
            tab.group_id = None;
            src_win.workspaces[wi].sanitize_split_view();

            if let Some(rep_id) = replacement_id {
                src_win.workspaces[wi].tabs.push(Tab::new_internal(rep_id));
                src_win.workspaces[wi].active_tab_id = Some(rep_id);
            } else if src_window_emptied {
                src_win.workspaces[wi].active_tab_id = None;
            } else if was_active {
                let next_idx = ti.min(src_win.workspaces[wi].tabs.len() - 1);
                let next_id = src_win.workspaces[wi].tabs[next_idx].id;
                src_win.workspaces[wi].active_tab_id = Some(next_id);
                src_win.workspaces[wi].tabs[next_idx].last_active_at = Some(Instant::now());
                src_win.workspaces[wi].tabs[next_idx].auto_unloaded = false;
                src_win.workspaces[wi].ensure_group_expanded_for_tab(next_id);
            }
            src_win.workspaces[wi].normalize_tab_groups();
            tab
        };

        // Reset load_state by default; runtime may live-reparent the WebView and restore Loaded/Loading.
        if !moved_tab.is_internal() {
            moved_tab.load_state = TabLoadState::Deferred;
        }
        moved_tab.is_audible = false;
        moved_tab.auto_unloaded = false;
        moved_tab.last_active_at = Some(Instant::now());

        let (dst_ws_id, dst_index) = {
            let dst_win = self.window_mut(target_win_id)?;
            dst_win.stamp_active_tab_now();
            let wi = target_ws_id
                .and_then(|wid| dst_win.workspaces.iter().position(|ws| ws.id == wid))
                .or_else(|| {
                    dst_win
                        .workspaces
                        .iter()
                        .position(|ws| ws.id == dst_win.active_workspace_id)
                })
                .unwrap_or(0);
            let dst_ws_id = dst_win.workspaces[wi].id;
            dst_win.active_workspace_id = dst_ws_id;

            let dst_ws = &mut dst_win.workspaces[wi];
            let pinned_count = dst_ws.tabs.iter().take_while(|t| t.pinned).count();
            let insert_idx = if moved_tab.pinned {
                target_index.unwrap_or(pinned_count).min(pinned_count)
            } else {
                target_index
                    .unwrap_or(dst_ws.tabs.len())
                    .clamp(pinned_count, dst_ws.tabs.len())
            };

            if !moved_tab.pinned {
                if let Some(explicit_gid) = target_group_id {
                    moved_tab.group_id =
                        explicit_gid.filter(|gid| dst_ws.tab_groups.iter().any(|g| g.id == *gid));
                }
            }

            dst_ws.tabs.insert(insert_idx, moved_tab);
            dst_ws.active_tab_id = Some(tab_id);
            dst_ws.ensure_group_expanded_for_tab(tab_id);
            dst_ws.normalize_tab_groups();
            (dst_ws_id, insert_idx)
        };

        Some(TabWindowMoveResult {
            src_win_id,
            dst_win_id: target_win_id,
            dst_ws_id,
            dst_index,
            src_window_emptied,
            mutation: StateMutation {
                destroy_webviews: vec![tab_id],
                active_tab_changed: true,
                dirty: !src_private,
                ..Default::default()
            },
        })
    }

    /// Moves a tab to another open window of the SAME privacy mode (normal↔normal or private↔private).
    /// Destroys its old child WebView (bound to the source window's HWND) and activates it in the target window.
    pub fn move_tab_to_window(
        &mut self,
        tab_id: u64,
        target_win_id: u64,
    ) -> Option<(u64, StateMutation)> {
        self.move_tab_to_window_at(tab_id, target_win_id, None, None, None, false)
            .map(|r| (r.src_win_id, r.mutation))
    }

    /// Detaches a tab into a freshly created window of the same privacy mode.
    /// Returns `(src_win_id, new_win_id, mutation)`.
    pub fn move_tab_to_new_window(&mut self, tab_id: u64) -> Option<(u64, u64, StateMutation)> {
        let (src_win_id, src_ws_id, _) = self.find_tab(tab_id)?;
        let is_private = self.is_window_private(src_win_id);

        let becomes_empty = self
            .window(src_win_id)
            .and_then(|w| w.workspaces.iter().find(|ws| ws.id == src_ws_id))
            .map(|ws| ws.tabs.len() <= 1)
            .unwrap_or(false);
        let replacement_id = if becomes_empty {
            Some(self.alloc_id())
        } else {
            None
        };
        let new_win_id = self.alloc_id();
        let new_ws_id = self.alloc_id();

        let mut moved_tab = {
            let src_win = self.window_mut(src_win_id)?;
            let wi = src_win.workspaces.iter().position(|ws| ws.id == src_ws_id)?;
            let ti = src_win.workspaces[wi]
                .tabs
                .iter()
                .position(|t| t.id == tab_id)?;
            let was_active = src_win.workspaces[wi].active_tab_id == Some(tab_id);
            let mut tab = src_win.workspaces[wi].tabs.remove(ti);
            tab.group_id = None;
            src_win.workspaces[wi].sanitize_split_view();

            if let Some(rep_id) = replacement_id {
                src_win.workspaces[wi].tabs.push(Tab::new_internal(rep_id));
                src_win.workspaces[wi].active_tab_id = Some(rep_id);
            } else if was_active {
                let next_idx = ti.min(src_win.workspaces[wi].tabs.len() - 1);
                let next_id = src_win.workspaces[wi].tabs[next_idx].id;
                src_win.workspaces[wi].active_tab_id = Some(next_id);
                src_win.workspaces[wi].tabs[next_idx].last_active_at = Some(Instant::now());
                src_win.workspaces[wi].tabs[next_idx].auto_unloaded = false;
                src_win.workspaces[wi].ensure_group_expanded_for_tab(next_id);
            }
            src_win.workspaces[wi].normalize_tab_groups();
            tab
        };

        if !moved_tab.is_internal() {
            moved_tab.load_state = TabLoadState::Deferred;
        }
        moved_tab.is_audible = false;
        moved_tab.auto_unloaded = false;
        moved_tab.last_active_at = Some(Instant::now());

        let ws = Workspace {
            id: new_ws_id,
            name: if is_private {
                "Navigation privée".to_string()
            } else {
                "Espace principal".to_string()
            },
            icon: if is_private {
                "🕵️".to_string()
            } else {
                "🌐".to_string()
            },
            color: if is_private {
                "purple".to_string()
            } else {
                "blue".to_string()
            },
            tabs: vec![moved_tab],
            active_tab_id: Some(tab_id),
            split_view: None,
            tab_groups: Vec::new(),
        };
        self.windows.push(WindowState {
            id: new_win_id,
            is_private,
            workspaces: vec![ws],
            active_workspace_id: new_ws_id,
        });

        Some((
            src_win_id,
            new_win_id,
            StateMutation {
                destroy_webviews: vec![tab_id],
                active_tab_changed: true,
                dirty: !is_private,
                ..Default::default()
            },
        ))
    }

    pub fn cycle_tab(&mut self, win_id: u64, delta: isize) -> StateMutation {
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return StateMutation::default();
        };
        win.stamp_active_tab_now();
        let Some(ws) = win.active_workspace_mut() else {
            return StateMutation::default();
        };
        if ws.tabs.len() <= 1 {
            return StateMutation::default();
        }
        let current = ws
            .active_tab_id
            .and_then(|aid| ws.tabs.iter().position(|t| t.id == aid))
            .unwrap_or(0);
        let len = ws.tabs.len() as isize;
        let next = ((current as isize + delta).rem_euclid(len)) as usize;
        let next_id = ws.tabs[next].id;
        ws.active_tab_id = Some(next_id);
        ws.tabs[next].last_active_at = Some(Instant::now());
        ws.tabs[next].auto_unloaded = false;
        ws.ensure_group_expanded_for_tab(next_id);
        StateMutation {
            active_tab_changed: true,
            dirty: !is_private,
            ..Default::default()
        }
    }

    pub fn activate_tab_index(&mut self, win_id: u64, index: usize) -> StateMutation {
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return StateMutation::default();
        };
        win.stamp_active_tab_now();
        let Some(ws) = win.active_workspace_mut() else {
            return StateMutation::default();
        };
        if ws.tabs.is_empty() {
            return StateMutation::default();
        }
        // Chrome behavior: Ctrl+9 (index >= 8) always jumps to the LAST tab;
        // Ctrl+1..8 jump to that exact tab if it exists (no-op otherwise).
        let target_idx = if index >= 8 {
            Some(ws.tabs.len() - 1)
        } else if index < ws.tabs.len() {
            Some(index)
        } else {
            None
        };
        if let Some(i) = target_idx {
            let tid = ws.tabs[i].id;
            if ws.active_tab_id != Some(tid) {
                ws.active_tab_id = Some(tid);
                ws.tabs[i].last_active_at = Some(Instant::now());
                ws.tabs[i].auto_unloaded = false;
                ws.ensure_group_expanded_for_tab(tid);
                return StateMutation {
                    active_tab_changed: true,
                    dirty: !is_private,
                    ..Default::default()
                };
            }
        }
        StateMutation::default()
    }

    /// Moves the active tab left (`delta < 0`) or right (`delta > 0`) within its pinned/unpinned group
    /// (Chrome `Ctrl+Shift+PageUp` / `Ctrl+Shift+PageDown`).
    pub fn move_active_tab_by(&mut self, win_id: u64, delta: isize) -> StateMutation {
        let target = self
            .window(win_id)
            .and_then(|win| win.active_workspace())
            .and_then(|ws| {
                let aid = ws.active_tab_id?;
                let idx = ws.tabs.iter().position(|t| t.id == aid)?;
                let next = (idx as isize + delta).clamp(0, ws.tabs.len().saturating_sub(1) as isize)
                    as usize;
                (next != idx).then_some((aid, next))
            });
        if let Some((tab_id, target_idx)) = target {
            let (_, m) = self.reorder_tab(tab_id, target_idx);
            return m;
        }
        StateMutation::default()
    }

    /// Opens an internal Chromanion page (e.g. `chromanion://settings#resources`) or focuses
    /// an already-open tab of the same internal page in the window's active workspace.
    pub fn open_or_focus_internal_page(&mut self, win_id: u64, url: &str) -> StateMutation {
        let base_prefix = url.split('#').next().unwrap_or(url);
        let existing_id = self
            .window(win_id)
            .and_then(|win| win.active_workspace())
            .and_then(|ws| {
                ws.tabs
                    .iter()
                    .find(|t| {
                        t.url
                            .split('#')
                            .next()
                            .unwrap_or(&t.url)
                            .eq_ignore_ascii_case(base_prefix)
                    })
                    .map(|t| t.id)
            });
        if let Some(tid) = existing_id {
            self.update_tab_url(tid, url.to_string());
            let (_, m) = self.activate_tab(tid);
            return m;
        }
        let Some(ws_id) = self.window(win_id).map(|w| w.active_workspace_id) else {
            return StateMutation::default();
        };
        let (_, mutation) = self.open_tab(win_id, ws_id, url.to_string(), false);
        mutation
    }

    pub fn update_tab_url(&mut self, tab_id: u64, new_url: String) -> Option<(u64, bool)> {
        let (win_id, _, tab) = self.find_tab_mut(tab_id)?;
        if tab.url != new_url {
            let origin_changed = crate::favicons::extract_origin(&tab.url)
                != crate::favicons::extract_origin(&new_url);
            tab.url = new_url;
            if tab.is_internal() {
                tab.load_state = TabLoadState::Internal;
                tab.title = internal_page_title(&tab.url).to_string();
                tab.favicon_key = None;
                tab.favicon_url = None;
            } else if origin_changed {
                tab.favicon_key = None;
                tab.favicon_url = None;
            }
            return Some((win_id, true));
        }
        Some((win_id, false))
    }

    pub fn update_tab_favicon(
        &mut self,
        tab_id: u64,
        favicon_key: Option<String>,
        favicon_url: Option<String>,
    ) -> Option<(u64, bool)> {
        let (win_id, _, tab) = self.find_tab_mut(tab_id)?;
        if tab.is_internal() {
            return Some((win_id, false));
        }
        let changed = tab.favicon_key != favicon_key || tab.favicon_url != favicon_url;
        if changed {
            tab.favicon_key = favicon_key;
            tab.favicon_url = favicon_url;
        }
        Some((win_id, changed))
    }

    pub fn update_tab_title(&mut self, tab_id: u64, new_title: String) -> Option<(u64, bool)> {
        let clean = new_title.trim().to_string();
        if clean.is_empty() {
            return None;
        }
        let (win_id, _, tab) = self.find_tab_mut(tab_id)?;
        if tab.title != clean {
            tab.title = clean;
            return Some((win_id, true));
        }
        Some((win_id, false))
    }

    pub fn set_tab_load_state(
        &mut self,
        tab_id: u64,
        load_state: TabLoadState,
    ) -> Option<(u64, bool)> {
        let (win_id, _, tab) = self.find_tab_mut(tab_id)?;
        if tab.load_state != load_state {
            tab.load_state = load_state;
            return Some((win_id, true));
        }
        Some((win_id, false))
    }

    // ==================== SPLIT VIEW (VUE SCINDÉE) ====================

    fn fill_split_slots(
        &mut self,
        win_id: u64,
        ws_id: u64,
        mut seed_ids: Vec<u64>,
        needed: usize,
    ) -> (Vec<u64>, Vec<u64>) {
        let ws_tab_ids: Vec<u64> = self
            .window(win_id)
            .and_then(|w| w.workspaces.iter().find(|ws| ws.id == ws_id))
            .map(|ws| ws.tabs.iter().map(|t| t.id).collect())
            .unwrap_or_default();

        let mut chosen: Vec<u64> = Vec::with_capacity(needed);
        for tid in seed_ids.drain(..) {
            if ws_tab_ids.contains(&tid) && !chosen.contains(&tid) {
                chosen.push(tid);
                if chosen.len() == needed {
                    return (chosen, Vec::new());
                }
            }
        }

        if !chosen.is_empty() {
            let anchor_idx = ws_tab_ids
                .iter()
                .position(|&id| id == chosen[0])
                .unwrap_or(0);
            for &tid in ws_tab_ids.iter().skip(anchor_idx + 1) {
                if !chosen.contains(&tid) {
                    chosen.push(tid);
                    if chosen.len() == needed {
                        return (chosen, Vec::new());
                    }
                }
            }
            for &tid in ws_tab_ids.iter().take(anchor_idx).rev() {
                if !chosen.contains(&tid) {
                    chosen.push(tid);
                    if chosen.len() == needed {
                        return (chosen, Vec::new());
                    }
                }
            }
        }

        let mut created_ids = Vec::new();
        while chosen.len() < needed {
            let anchor = *chosen.last().unwrap_or(&0);
            let (new_id, _) = if anchor > 0 {
                self.open_tab_after(win_id, ws_id, anchor, NEWTAB_URL.to_string(), true)
            } else {
                self.open_tab(win_id, ws_id, NEWTAB_URL.to_string(), true)
            };
            chosen.push(new_id);
            created_ids.push(new_id);
        }
        (chosen, created_ids)
    }

    /// Applies any Split View template (`Columns2`, `Rows2`, `Columns3`, `LeftMainRightStack`,
    /// `RightMainLeftStack`, `Grid4`) to the active workspace of `win_id`.
    /// Smartly reuses currently split tabs and adjacent open tabs before creating new tabs.
    /// Returns `(newly_created_tab_ids, mutation)`.
    pub fn set_split_layout(
        &mut self,
        win_id: u64,
        layout: SplitLayoutKind,
    ) -> (Vec<u64>, StateMutation) {
        let Some((ws_id, seeds, active_id)) = self.window(win_id).and_then(|w| {
            let ws = w.active_workspace()?;
            let aid = ws.active_tab_id?;
            let mut s = Vec::new();
            if let Some(sv) = ws.active_split() {
                s.extend(sv.pane_tab_ids.iter().copied());
            } else {
                s.push(aid);
            }
            Some((ws.id, s, aid))
        }) else {
            return (Vec::new(), StateMutation::default());
        };

        let is_private = self.is_window_private(win_id);
        let needed = layout.pane_count();
        let (pane_ids, created_ids) = self.fill_split_slots(win_id, ws_id, seeds, needed);
        let focus_id = if let Some(&new_tid) = created_ids.first() {
            new_tid
        } else if pane_ids.contains(&active_id) {
            active_id
        } else {
            pane_ids[0]
        };

        if let Some(win) = self.window_mut(win_id) {
            win.stamp_active_tab_now();
            win.active_workspace_id = ws_id;
            if let Some(ws) = win.workspaces.iter_mut().find(|w| w.id == ws_id) {
                let mut sv = SplitViewState::new(layout, pane_ids);
                if let Some(prev) = ws.split_view.as_ref() {
                    if layout != SplitLayoutKind::Columns3 && prev.layout != SplitLayoutKind::Columns3 {
                        sv.col_ratio = prev.col_ratio;
                    }
                    sv.row_ratio = prev.row_ratio;
                    sv.normalize_ratios();
                }
                ws.split_view = Some(sv);
                ws.active_tab_id = Some(focus_id);
            }
            win.stamp_active_tab_now();
        }

        (
            created_ids,
            StateMutation {
                active_tab_changed: true,
                dirty: !is_private,
                ..Default::default()
            },
        )
    }

    /// Toggles Split View on `win_id`:
    /// - If currently displaying a split view, exits split view cleanly (keeping all tabs open).
    /// - Otherwise applies `Columns2` (reusing adjacent tab if available, or creating a new tab).
    pub fn toggle_split_view(&mut self, win_id: u64) -> (Vec<u64>, StateMutation) {
        let currently_split = self
            .window(win_id)
            .and_then(|w| w.active_split())
            .is_some();
        if currently_split {
            return (Vec::new(), self.close_split_view(win_id, None));
        }
        self.set_split_layout(win_id, SplitLayoutKind::Columns2)
    }

    /// Splits `anchor_tab_id` (placed in pane 0) with a newly created tab in pane 1
    /// (`url` or `chromanion://newtab`), focusing the new pane.
    pub fn split_tab_with_new_tab(
        &mut self,
        win_id: u64,
        anchor_tab_id: u64,
        url: Option<String>,
    ) -> (Option<u64>, StateMutation) {
        let Some((found_win, ws_id, _)) = self.find_tab(anchor_tab_id) else {
            return (None, StateMutation::default());
        };
        if found_win != win_id {
            return (None, StateMutation::default());
        }
        let is_private = self.is_window_private(win_id);
        let target_url = url.unwrap_or_else(|| NEWTAB_URL.to_string());
        let (new_tab_id, _) =
            self.open_tab_after(win_id, ws_id, anchor_tab_id, target_url, false);
        if let Some(win) = self.window_mut(win_id) {
            win.active_workspace_id = ws_id;
            if let Some(ws) = win.workspaces.iter_mut().find(|w| w.id == ws_id) {
                let mut sv =
                    SplitViewState::new(SplitLayoutKind::Columns2, vec![anchor_tab_id, new_tab_id]);
                if let Some(prev) = ws.split_view.as_ref() {
                    if prev.layout != SplitLayoutKind::Columns3 {
                        sv.col_ratio = prev.col_ratio;
                    }
                    sv.normalize_ratios();
                }
                ws.split_view = Some(sv);
                ws.active_tab_id = Some(new_tab_id);
            }
            win.stamp_active_tab_now();
        }
        (
            Some(new_tab_id),
            StateMutation {
                active_tab_changed: true,
                dirty: !is_private,
                ..Default::default()
            },
        )
    }

    /// Pairs two existing distinct tabs belonging to the same workspace of `win_id` side by side.
    pub fn split_tabs(
        &mut self,
        win_id: u64,
        left_tab_id: u64,
        right_tab_id: u64,
        focus: SplitPane,
    ) -> StateMutation {
        if left_tab_id == right_tab_id {
            return StateMutation::default();
        }
        let Some((w1, ws1, _)) = self.find_tab(left_tab_id) else {
            return StateMutation::default();
        };
        let Some((w2, ws2, _)) = self.find_tab(right_tab_id) else {
            return StateMutation::default();
        };
        if w1 != win_id || w2 != win_id || ws1 != ws2 {
            return StateMutation::default();
        }
        let is_private = self.is_window_private(win_id);
        if let Some(win) = self.window_mut(win_id) {
            win.stamp_active_tab_now();
            win.active_workspace_id = ws1;
            if let Some(ws) = win.workspaces.iter_mut().find(|w| w.id == ws1) {
                let mut sv =
                    SplitViewState::new(SplitLayoutKind::Columns2, vec![left_tab_id, right_tab_id]);
                if let Some(prev) = ws.split_view.as_ref() {
                    if prev.layout != SplitLayoutKind::Columns3 {
                        sv.col_ratio = prev.col_ratio;
                    }
                    sv.normalize_ratios();
                }
                ws.split_view = Some(sv);
                ws.active_tab_id = Some(match focus {
                    SplitPane::Left => left_tab_id,
                    SplitPane::Right => right_tab_id,
                });
            }
            win.stamp_active_tab_now();
        }
        StateMutation {
            active_tab_changed: true,
            dirty: !is_private,
            ..Default::default()
        }
    }

    /// Pairs the window's active tab with `other_tab_id` (or expands an active 2/3-pane split
    /// cleanly to include `other_tab_id`).
    pub fn split_with_active(
        &mut self,
        win_id: u64,
        other_tab_id: u64,
    ) -> (Option<u64>, StateMutation) {
        let Some((other_win, other_ws, _)) = self.find_tab(other_tab_id) else {
            return (None, StateMutation::default());
        };
        if other_win != win_id {
            return (None, StateMutation::default());
        }
        let existing_split = self
            .window(win_id)
            .and_then(|w| w.workspaces.iter().find(|ws| ws.id == other_ws))
            .and_then(|ws| ws.active_split().cloned());
        if let Some(sv) = existing_split {
            if !sv.contains_tab(other_tab_id) && sv.pane_tab_ids.len() < 4 {
                let (_, mut_res) = self.drop_tab_in_split(
                    win_id,
                    other_tab_id,
                    SplitDropAction::Edge {
                        edge: SplitEdge::Right,
                        target_pane: Some(sv.pane_tab_ids.len() - 1),
                    },
                );
                return (None, mut_res);
            }
        }
        let active_in_ws = self
            .window(win_id)
            .and_then(|w| w.workspaces.iter().find(|ws| ws.id == other_ws))
            .and_then(|ws| ws.active_tab_id);
        match active_in_ws {
            Some(aid) if aid != other_tab_id => {
                (None, self.split_tabs(win_id, aid, other_tab_id, SplitPane::Right))
            }
            _ => self.split_tab_with_new_tab(win_id, other_tab_id, None),
        }
    }

    /// Handles drag-and-drop of `tab_id` onto a split drop zone, existing pane, or Snap Bar slot.
    pub fn drop_tab_in_split(
        &mut self,
        win_id: u64,
        tab_id: u64,
        action: SplitDropAction,
    ) -> (Vec<u64>, StateMutation) {
        let Some((tab_win, tab_ws, _)) = self.find_tab(tab_id) else {
            return (Vec::new(), StateMutation::default());
        };
        let Some(active_ws_id) = self.window(win_id).map(|w| w.active_workspace_id) else {
            return (Vec::new(), StateMutation::default());
        };
        if tab_win != win_id || tab_ws != active_ws_id {
            return (Vec::new(), StateMutation::default());
        }
        let is_private = self.is_window_private(win_id);
        let cur_active = self.window(win_id).and_then(|w| w.active_tab_id());
        let cur_split = self.window(win_id).and_then(|w| w.active_split().cloned());

        match action {
            SplitDropAction::TemplateSlot { layout, slot_index } => {
                let needed = layout.pane_count();
                let clamped_slot = slot_index.min(needed - 1);
                let mut seeds: Vec<u64> = Vec::new();
                if let Some(sv) = cur_split {
                    for id in sv.pane_tab_ids {
                        if id != tab_id {
                            seeds.push(id);
                        }
                    }
                } else if let Some(aid) = cur_active {
                    if aid != tab_id {
                        seeds.push(aid);
                    }
                }
                let (mut others, created_ids) =
                    self.fill_split_slots(win_id, active_ws_id, seeds, needed - 1);
                others.retain(|&id| id != tab_id);
                let mut extra_created = created_ids;
                while others.len() < needed - 1 {
                    let (nid, _) =
                        self.open_tab(win_id, active_ws_id, NEWTAB_URL.to_string(), true);
                    others.push(nid);
                    extra_created.push(nid);
                }
                let mut final_panes = Vec::with_capacity(needed);
                let mut other_iter = others.into_iter();
                for idx in 0..needed {
                    if idx == clamped_slot {
                        final_panes.push(tab_id);
                    } else if let Some(oid) = other_iter.next() {
                        final_panes.push(oid);
                    }
                }
                if let Some(win) = self.window_mut(win_id) {
                    win.stamp_active_tab_now();
                    if let Some(ws) = win.active_workspace_mut() {
                        ws.split_view = Some(SplitViewState::new(layout, final_panes));
                        ws.active_tab_id = Some(tab_id);
                    }
                    win.stamp_active_tab_now();
                }
                (
                    extra_created,
                    StateMutation {
                        active_tab_changed: true,
                        dirty: !is_private,
                        ..Default::default()
                    },
                )
            }
            SplitDropAction::ReplacePane { pane_index } => {
                let Some(mut sv) = cur_split else {
                    return (Vec::new(), StateMutation::default());
                };
                if pane_index >= sv.pane_tab_ids.len() {
                    return (Vec::new(), StateMutation::default());
                }
                if let Some(existing_idx) = sv.pane_index_of(tab_id) {
                    if existing_idx != pane_index {
                        sv.pane_tab_ids.swap(existing_idx, pane_index);
                    }
                } else {
                    sv.pane_tab_ids[pane_index] = tab_id;
                }
                if let Some(win) = self.window_mut(win_id) {
                    win.stamp_active_tab_now();
                    if let Some(ws) = win.active_workspace_mut() {
                        ws.split_view = Some(sv);
                        ws.active_tab_id = Some(tab_id);
                    }
                    win.stamp_active_tab_now();
                }
                (
                    Vec::new(),
                    StateMutation {
                        active_tab_changed: true,
                        dirty: !is_private,
                        ..Default::default()
                    },
                )
            }
            SplitDropAction::Edge { edge, target_pane } => {
                let Some(sv) = cur_split else {
                    let Some(aid) = cur_active else {
                        return (Vec::new(), StateMutation::default());
                    };
                    let (partner_id, created_ids) = if aid == tab_id {
                        let (ids, created) =
                            self.fill_split_slots(win_id, active_ws_id, vec![tab_id], 2);
                        (ids[1], created)
                    } else {
                        (aid, Vec::new())
                    };
                    let (layout, panes) = match edge {
                        SplitEdge::Left => (SplitLayoutKind::Columns2, vec![tab_id, partner_id]),
                        SplitEdge::Right => (SplitLayoutKind::Columns2, vec![partner_id, tab_id]),
                        SplitEdge::Top => (SplitLayoutKind::Rows2, vec![tab_id, partner_id]),
                        SplitEdge::Bottom => (SplitLayoutKind::Rows2, vec![partner_id, tab_id]),
                    };
                    if let Some(win) = self.window_mut(win_id) {
                        win.stamp_active_tab_now();
                        if let Some(ws) = win.active_workspace_mut() {
                            ws.split_view = Some(SplitViewState::new(layout, panes));
                            ws.active_tab_id = Some(tab_id);
                        }
                        win.stamp_active_tab_now();
                    }
                    return (
                        created_ids,
                        StateMutation {
                            active_tab_changed: true,
                            dirty: !is_private,
                            ..Default::default()
                        },
                    );
                };

                if let Some(old_idx) = sv.pane_index_of(tab_id) {
                    if let Some(tp) = target_pane {
                        if tp < sv.pane_tab_ids.len() && tp != old_idx {
                            return self.drop_tab_in_split(
                                win_id,
                                tab_id,
                                SplitDropAction::ReplacePane { pane_index: tp },
                            );
                        }
                    }
                    if sv.pane_tab_ids.len() == 2 {
                        let other = sv.pane_tab_ids[1 - old_idx];
                        let (layout, panes) = match edge {
                            SplitEdge::Left => (SplitLayoutKind::Columns2, vec![tab_id, other]),
                            SplitEdge::Right => (SplitLayoutKind::Columns2, vec![other, tab_id]),
                            SplitEdge::Top => (SplitLayoutKind::Rows2, vec![tab_id, other]),
                            SplitEdge::Bottom => (SplitLayoutKind::Rows2, vec![other, tab_id]),
                        };
                        if let Some(win) = self.window_mut(win_id) {
                            if let Some(ws) = win.active_workspace_mut() {
                                ws.split_view = Some(SplitViewState::new(layout, panes));
                                ws.active_tab_id = Some(tab_id);
                            }
                        }
                        return (
                            Vec::new(),
                            StateMutation {
                                active_tab_changed: true,
                                dirty: !is_private,
                                ..Default::default()
                            },
                        );
                    }
                    return (Vec::new(), StateMutation::default());
                }

                let next_sv = match sv.layout {
                    SplitLayoutKind::Columns2 => {
                        let (a, b) = (sv.pane_tab_ids[0], sv.pane_tab_ids[1]);
                        let tp = target_pane.unwrap_or(1).min(1);
                        match (tp, edge) {
                            (0, SplitEdge::Left) => {
                                SplitViewState::new(SplitLayoutKind::Columns3, vec![tab_id, a, b])
                            }
                            (1, SplitEdge::Right) => {
                                SplitViewState::new(SplitLayoutKind::Columns3, vec![a, b, tab_id])
                            }
                            (0, SplitEdge::Right) | (1, SplitEdge::Left) => {
                                SplitViewState::new(SplitLayoutKind::Columns3, vec![a, tab_id, b])
                            }
                            (1, SplitEdge::Top) => SplitViewState::new(
                                SplitLayoutKind::LeftMainRightStack,
                                vec![a, tab_id, b],
                            ),
                            (1, SplitEdge::Bottom) => SplitViewState::new(
                                SplitLayoutKind::LeftMainRightStack,
                                vec![a, b, tab_id],
                            ),
                            (0, SplitEdge::Top) => SplitViewState::new(
                                SplitLayoutKind::RightMainLeftStack,
                                vec![tab_id, a, b],
                            ),
                            (0, SplitEdge::Bottom) => SplitViewState::new(
                                SplitLayoutKind::RightMainLeftStack,
                                vec![a, tab_id, b],
                            ),
                            _ => SplitViewState::new(SplitLayoutKind::Columns3, vec![a, b, tab_id]),
                        }
                    }
                    SplitLayoutKind::Rows2 => {
                        let (t, b) = (sv.pane_tab_ids[0], sv.pane_tab_ids[1]);
                        match edge {
                            SplitEdge::Left => SplitViewState::new(
                                SplitLayoutKind::LeftMainRightStack,
                                vec![tab_id, t, b],
                            ),
                            SplitEdge::Right => SplitViewState::new(
                                SplitLayoutKind::RightMainLeftStack,
                                vec![t, b, tab_id],
                            ),
                            SplitEdge::Top => SplitViewState::new(
                                SplitLayoutKind::LeftMainRightStack,
                                vec![t, tab_id, b],
                            ),
                            SplitEdge::Bottom => SplitViewState::new(
                                SplitLayoutKind::RightMainLeftStack,
                                vec![t, b, tab_id],
                            ),
                        }
                    }
                    SplitLayoutKind::LeftMainRightStack => {
                        let (l, tr, br) = (sv.pane_tab_ids[0], sv.pane_tab_ids[1], sv.pane_tab_ids[2]);
                        match edge {
                            SplitEdge::Top => {
                                SplitViewState::new(SplitLayoutKind::Grid4, vec![tab_id, tr, l, br])
                            }
                            _ => {
                                SplitViewState::new(SplitLayoutKind::Grid4, vec![l, tr, tab_id, br])
                            }
                        }
                    }
                    SplitLayoutKind::RightMainLeftStack => {
                        let (tl, bl, r) = (sv.pane_tab_ids[0], sv.pane_tab_ids[1], sv.pane_tab_ids[2]);
                        match edge {
                            SplitEdge::Top => {
                                SplitViewState::new(SplitLayoutKind::Grid4, vec![tl, tab_id, bl, r])
                            }
                            _ => {
                                SplitViewState::new(SplitLayoutKind::Grid4, vec![tl, r, bl, tab_id])
                            }
                        }
                    }
                    SplitLayoutKind::Columns3 => {
                        let (a, b, c) = (sv.pane_tab_ids[0], sv.pane_tab_ids[1], sv.pane_tab_ids[2]);
                        SplitViewState::new(SplitLayoutKind::Grid4, vec![a, b, c, tab_id])
                    }
                    SplitLayoutKind::Grid4 => {
                        let mut next = sv.clone();
                        let idx = target_pane.unwrap_or(3).min(3);
                        next.pane_tab_ids[idx] = tab_id;
                        next
                    }
                };

                if let Some(win) = self.window_mut(win_id) {
                    win.stamp_active_tab_now();
                    if let Some(ws) = win.active_workspace_mut() {
                        ws.split_view = Some(next_sv);
                        ws.active_tab_id = Some(tab_id);
                    }
                    win.stamp_active_tab_now();
                }
                (
                    Vec::new(),
                    StateMutation {
                        active_tab_changed: true,
                        dirty: !is_private,
                        ..Default::default()
                    },
                )
            }
        }
    }

    pub fn replace_split_pane_with_tab(
        &mut self,
        win_id: u64,
        pane_index: usize,
        tab_id: u64,
    ) -> StateMutation {
        self.drop_tab_in_split(win_id, tab_id, SplitDropAction::ReplacePane { pane_index })
            .1
    }

    pub fn detach_pane_from_split(&mut self, win_id: u64, pane_index: usize) -> StateMutation {
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return StateMutation::default();
        };
        let Some(ws) = win.active_workspace_mut() else {
            return StateMutation::default();
        };
        let Some(sv) = ws.split_view.take() else {
            return StateMutation::default();
        };
        let Some(&removed_id) = sv.pane_tab_ids.get(pane_index) else {
            ws.split_view = Some(sv);
            return StateMutation::default();
        };
        let next_sv = sv.remove_tab(removed_id);
        if ws.active_tab_id == Some(removed_id) {
            if let Some(ref s) = next_sv {
                if let Some(&first) = s.pane_tab_ids.first() {
                    ws.active_tab_id = Some(first);
                }
            }
        }
        ws.split_view = next_sv;
        win.stamp_active_tab_now();
        StateMutation {
            active_tab_changed: true,
            dirty: !is_private,
            ..Default::default()
        }
    }

    pub fn close_split_view(
        &mut self,
        win_id: u64,
        keep_pane_index: Option<usize>,
    ) -> StateMutation {
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return StateMutation::default();
        };
        let Some(ws) = win.active_workspace_mut() else {
            return StateMutation::default();
        };
        let Some(sv) = ws.split_view.take() else {
            return StateMutation::default();
        };
        if let Some(idx) = keep_pane_index {
            if let Some(&target) = sv.pane_tab_ids.get(idx) {
                if ws.tabs.iter().any(|t| t.id == target) {
                    ws.active_tab_id = Some(target);
                }
            }
        }
        win.stamp_active_tab_now();
        StateMutation {
            active_tab_changed: true,
            dirty: !is_private,
            ..Default::default()
        }
    }

    pub fn swap_split_panes(
        &mut self,
        win_id: u64,
        pane_a: Option<usize>,
        pane_b: Option<usize>,
    ) -> StateMutation {
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return StateMutation::default();
        };
        let Some(ws) = win.active_workspace_mut() else {
            return StateMutation::default();
        };
        if ws.active_split().is_none() {
            return StateMutation::default();
        }
        if let Some(sv) = ws.split_view.as_mut() {
            let n = sv.pane_tab_ids.len();
            if n < 2 {
                return StateMutation::default();
            }
            match (pane_a, pane_b) {
                (Some(a), Some(b)) if a < n && b < n && a != b => {
                    sv.pane_tab_ids.swap(a, b);
                }
                _ if n == 2 => {
                    sv.pane_tab_ids.swap(0, 1);
                }
                _ => {
                    sv.pane_tab_ids.rotate_right(1);
                }
            }
        }
        StateMutation {
            active_tab_changed: true,
            dirty: !is_private,
            ..Default::default()
        }
    }

    pub fn set_split_ratios(
        &mut self,
        win_id: u64,
        col_ratio: Option<f64>,
        col_ratio_2: Option<f64>,
        row_ratio: Option<f64>,
    ) -> bool {
        let Some(win) = self.window_mut(win_id) else {
            return false;
        };
        let Some(ws) = win.active_workspace_mut() else {
            return false;
        };
        if ws.active_split().is_none() {
            return false;
        }
        let Some(sv) = ws.split_view.as_mut() else {
            return false;
        };
        if let Some(c1) = col_ratio {
            sv.col_ratio = c1;
        }
        if let Some(c2) = col_ratio_2 {
            sv.col_ratio_2 = c2;
        }
        if let Some(r) = row_ratio {
            sv.row_ratio = r;
        }
        sv.normalize_ratios();
        true
    }

    pub fn focus_split_pane_index(
        &mut self,
        win_id: u64,
        pane_index: usize,
    ) -> (bool, StateMutation) {
        let is_private = self.is_window_private(win_id);
        let Some(win) = self.window_mut(win_id) else {
            return (false, StateMutation::default());
        };
        let Some(sv) = win.active_split().cloned() else {
            return (false, StateMutation::default());
        };
        let Some(&target_id) = sv.pane_tab_ids.get(pane_index) else {
            return (false, StateMutation::default());
        };
        if win.active_tab_id() == Some(target_id) {
            return (false, StateMutation::default());
        }
        if let Some(ws) = win.active_workspace_mut() {
            ws.active_tab_id = Some(target_id);
        }
        win.stamp_active_tab_now();
        (
            true,
            StateMutation {
                active_tab_changed: true,
                dirty: !is_private,
                ..Default::default()
            },
        )
    }
}

pub fn is_internal_url(url: &str) -> bool {
    let trimmed = url.trim().to_ascii_lowercase();
    trimmed.is_empty()
        || trimmed == NEWTAB_URL
        || trimmed == "about:blank"
        || trimmed.starts_with(SETTINGS_URL)
        || trimmed.starts_with(EXTENSIONS_URL)
        || trimmed.starts_with(BOOKMARKS_URL)
        || trimmed.starts_with(HISTORY_URL)
        || trimmed.starts_with(DOWNLOADS_URL)
        || trimmed.starts_with(PASSWORDS_URL)
        || trimmed.starts_with(TASKS_URL)
        || trimmed.starts_with(ABOUT_URL)
}

pub fn internal_page_title(url: &str) -> &'static str {
    let lower = url.trim().to_ascii_lowercase();
    if lower.starts_with(SETTINGS_URL) {
        "Paramètres"
    } else if lower.starts_with(EXTENSIONS_URL) {
        "Extensions"
    } else if lower.starts_with(BOOKMARKS_URL) {
        "Favoris"
    } else if lower.starts_with(HISTORY_URL) {
        "Historique"
    } else if lower.starts_with(DOWNLOADS_URL) {
        "Téléchargements"
    } else if lower.starts_with(PASSWORDS_URL) {
        "Mots de passe"
    } else if lower.starts_with(TASKS_URL) {
        "Gestionnaire de tâches"
    } else if lower.starts_with(ABOUT_URL) {
        "À propos"
    } else {
        "Nouvel onglet"
    }
}

/// Converts user input from the address bar into a valid URL or search URL,
/// honoring configured `@keyword` site search shortcuts first.
pub fn resolve_address_with_keywords(
    input: &str,
    search_template: &str,
    keywords: &[SearchKeyword],
) -> String {
    if let Some(url) = resolve_keyword_address(input, keywords) {
        return url;
    }
    resolve_address(input, search_template)
}

/// Converts user input from the address bar into a valid URL or search URL.
pub fn resolve_address(input: &str, search_template: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(NEWTAB_URL) {
        return NEWTAB_URL.to_string();
    }

    if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("file://")
        || trimmed.starts_with("about:")
        || trimmed.starts_with("chromanion://")
    {
        let lower = trimmed.to_ascii_lowercase();
        if lower == "chromanion://task-manager" || lower == "chromanion://taskmanager" {
            return TASKS_URL.to_string();
        }
        if lower == "chromanion://version" || lower == "about:chromanion" {
            return ABOUT_URL.to_string();
        }
        return trimmed.to_string();
    }

    let has_whitespace = trimmed.chars().any(char::is_whitespace);
    if !has_whitespace {
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("localhost")
            || lower.starts_with("127.0.0.1")
            || lower.starts_with("[::1]")
        {
            return format!("http://{trimmed}");
        }
        if trimmed.contains('.') && !trimmed.starts_with('.') && !trimmed.ends_with('.') {
            return format!("https://{trimmed}");
        }
    }

    build_search_url(trimmed, search_template)
}

/// Always builds a search URL using the configured search engine template (even if the query
/// contains dots or URL-like text, e.g. from right-click "Search with ...").
pub fn build_search_url(query: &str, search_template: &str) -> String {
    let encoded = percent_encode_query(query.trim());
    let template = if search_template.contains("{}") {
        search_template
    } else {
        DEFAULT_SEARCH_TEMPLATE
    };
    template.replace("{}", &encoded)
}

/// Returns a clean human-readable display name for the configured search engine template
/// (e.g. `"Google"`, `"DuckDuckGo"`, `"Qwant"`, `"Startpage"`, `"Brave"`, `"Ecosia"`, or host).
pub fn search_engine_display_name(search_template: &str) -> String {
    let trimmed = search_template.trim();
    let effective = if trimmed.contains("{}") {
        trimmed
    } else {
        DEFAULT_SEARCH_TEMPLATE
    };
    let lower = effective.to_ascii_lowercase();
    let host = lower
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(lower.as_str())
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    let bare = host.strip_prefix("www.").unwrap_or(host);

    if bare == "google.com" || bare.starts_with("google.") || bare.ends_with(".google.com") {
        return "Google".to_string();
    }
    if bare == "duckduckgo.com" || bare.ends_with(".duckduckgo.com") {
        return "DuckDuckGo".to_string();
    }
    if bare == "qwant.com" || bare.ends_with(".qwant.com") {
        return "Qwant".to_string();
    }
    if bare == "startpage.com" || bare.ends_with(".startpage.com") {
        return "Startpage".to_string();
    }
    if bare == "search.brave.com" || bare == "brave.com" || bare.ends_with(".brave.com") {
        return "Brave".to_string();
    }
    if bare == "ecosia.org" || bare.ends_with(".ecosia.org") {
        return "Ecosia".to_string();
    }
    if bare == "bing.com" || bare.ends_with(".bing.com") {
        return "Bing".to_string();
    }
    if bare == "kagi.com" || bare.ends_with(".kagi.com") {
        return "Kagi".to_string();
    }
    if bare == "perplexity.ai" || bare.ends_with(".perplexity.ai") {
        return "Perplexity".to_string();
    }
    if bare == "yahoo.com" || bare.ends_with(".yahoo.com") {
        return "Yahoo".to_string();
    }
    if bare.contains("wikipedia.org") {
        return "Wikipédia".to_string();
    }
    if bare == "yandex.com" || bare == "yandex.ru" || bare.ends_with(".yandex.com") {
        return "Yandex".to_string();
    }

    if !bare.is_empty() {
        let mut chars = bare.chars();
        if let Some(first) = chars.next() {
            return format!("{}{}", first.to_uppercase(), chars.as_str());
        }
    }
    "Google".to_string()
}

pub(crate) fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}

pub fn default_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("CHROMANION_SHELL_DATA_DIR") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        if !local_app_data.trim().is_empty() {
            return PathBuf::from(local_app_data).join("ChromanionShell");
        }
    }
    if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        return PathBuf::from(home).join(".chromanion-shell");
    }
    PathBuf::from(".chromanion-shell")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_test_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "chromanion_shell_test_{}_{}_{}",
            tag,
            std::process::id(),
            nanos
        ))
    }

    #[test]
    fn resolve_address_handles_urls_and_searches() {
        assert_eq!(
            resolve_address("example.com", DEFAULT_SEARCH_TEMPLATE),
            "https://example.com"
        );
        assert_eq!(
            resolve_address("localhost:3000/test", DEFAULT_SEARCH_TEMPLATE),
            "http://localhost:3000/test"
        );
        assert_eq!(
            resolve_address("https://rust-lang.org", DEFAULT_SEARCH_TEMPLATE),
            "https://rust-lang.org"
        );
        assert_eq!(
            resolve_address("chromanion://newtab", DEFAULT_SEARCH_TEMPLATE),
            NEWTAB_URL
        );
        assert_eq!(
            resolve_address("rust browser wry", DEFAULT_SEARCH_TEMPLATE),
            "https://www.google.com/search?q=rust+browser+wry"
        );
    }

    #[test]
    fn restored_tabs_always_start_deferred() {
        let mut state = SessionState::new_default();
        let w1 = state.active_window_id;
        let ws = state.window(w1).unwrap().active_workspace_id;
        let (t1, _) = state.open_tab(w1, ws, "https://example.com/1".into(), false);
        let (t2, _) = state.open_tab(w1, ws, "https://example.com/2".into(), true);
        state.set_tab_load_state(t1, TabLoadState::Loaded);
        state.set_tab_load_state(t2, TabLoadState::Loaded);

        let dir = unique_test_dir("restore");
        let path = dir.join("session.json");
        state.save_to_disk(&path).unwrap();

        let restored = SessionState::load_or_default(&path);
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(restored.find_tab(t1).unwrap().2.load_state, TabLoadState::Deferred);
        assert_eq!(restored.find_tab(t2).unwrap().2.load_state, TabLoadState::Deferred);
    }

    #[test]
    fn legacy_v1_session_migrates_cleanly() {
        let dir = unique_test_dir("v1_migrate");
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("session.json");
        let v1 = r#"{
          "next_id": 20,
          "active_workspace_id": 1,
          "settings": { "layout": "right" },
          "workspaces": [
            {
              "id": 1,
              "name": "Espace principal",
              "icon": "🌐",
              "color": "blue",
              "active_tab_id": 10,
              "tabs": [
                { "id": 10, "url": "https://example.com/a", "title": "A", "pinned": false },
                { "id": 11, "url": "https://example.com/b", "title": "B", "pinned": false }
              ]
            }
          ]
        }"#;
        fs::write(&path, v1).unwrap();

        let restored = SessionState::load_or_default(&path);
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(restored.windows.len(), 1);
        assert!(!restored.windows[0].is_private);
        assert_eq!(restored.settings.layout, LayoutMode::Right);
        assert_eq!(restored.find_tab(10).unwrap().2.load_state, TabLoadState::Deferred);
        assert_eq!(restored.find_tab(11).unwrap().2.load_state, TabLoadState::Deferred);
    }

    #[test]
    fn private_windows_are_never_persisted() {
        let mut state = SessionState::new_default();
        let w1 = state.active_window_id;
        let ws1 = state.window(w1).unwrap().active_workspace_id;
        let (normal_tab, _) = state.open_tab(w1, ws1, "https://normal.example".into(), false);

        let (priv_win, m) = state.create_window(true, vec!["https://secret.example".into()]);
        assert!(!m.dirty);
        assert!(state.is_window_private(priv_win));

        let dir = unique_test_dir("private_no_persist");
        let path = dir.join("session.json");
        state.save_to_disk(&path).unwrap();

        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("secret.example"));
        assert!(raw.contains("normal.example"));

        let restored = SessionState::load_or_default(&path);
        assert_eq!(restored.windows.len(), 1);
        assert!(!restored.windows[0].is_private);
        assert!(restored.find_tab(normal_tab).is_some());

        // Closing the normal window and saving with only a private window open must NOT overwrite session.json!
        state.close_window(w1);
        assert_eq!(state.normal_window_count(), 0);
        assert_eq!(state.private_window_count(), 1);
        state.save_to_disk(&path).unwrap();
        let restored_after = SessionState::load_or_default(&path);
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(restored_after.windows.len(), 1);
        assert!(restored_after.find_tab(normal_tab).is_some());
    }

    #[test]
    fn multi_window_save_restore_and_tab_move_respects_privacy() {
        let mut state = SessionState::new_default();
        let w1 = state.active_window_id;
        let ws1 = state.window(w1).unwrap().active_workspace_id;
        let (t1, _) = state.open_tab(w1, ws1, "https://one.example".into(), false);
        let (w2, _) = state.create_window(false, vec!["https://two.example".into()]);
        let (w_priv, _) = state.create_window(true, vec!["https://priv.example".into()]);

        // Cross-privacy tab moves MUST be rejected
        assert!(state.move_tab_to_window(t1, w_priv).is_none());

        // Normal -> normal move succeeds and marks old WebView for destruction
        let (src, mut_move) = state.move_tab_to_window(t1, w2).unwrap();
        assert_eq!(src, w1);
        assert_eq!(mut_move.destroy_webviews, vec![t1]);
        assert_eq!(state.find_tab(t1).unwrap().0, w2);

        // Save and restore both normal windows (excluding private window)
        let dir = unique_test_dir("multiwin");
        let path = dir.join("session.json");
        state.save_to_disk(&path).unwrap();
        let restored = SessionState::load_or_default(&path);
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(restored.windows.len(), 2);
        assert_eq!(restored.find_tab(t1).unwrap().0, w2);
        assert_eq!(restored.find_tab(t1).unwrap().2.load_state, TabLoadState::Deferred);
    }

    #[test]
    fn closing_last_tab_keeps_workspace_open() {
        let mut state = SessionState::new_default();
        let w1 = state.active_window_id;
        let ws_id = state.window(w1).unwrap().active_workspace_id;
        let only_tab = state.window(w1).unwrap().active_tab_id().unwrap();
        let (_, m) = state.close_tab(only_tab);
        assert_eq!(m.destroy_webviews, vec![only_tab]);
        let win = state.window(w1).unwrap();
        assert_eq!(win.workspaces.len(), 1);
        assert_eq!(win.workspaces[0].id, ws_id);
        assert_eq!(win.workspaces[0].tabs.len(), 1);
        assert_ne!(win.workspaces[0].tabs[0].id, only_tab);
        assert_eq!(win.workspaces[0].tabs[0].url, NEWTAB_URL);
    }

    #[test]
    fn moving_tab_preserves_id_and_deferred_state() {
        let mut state = SessionState::new_default();
        let w1 = state.active_window_id;
        let ws1 = state.window(w1).unwrap().active_workspace_id;
        let (bg_tab, _) = state.open_tab(w1, ws1, "https://example.org/lazy".into(), true);
        state.create_workspace(w1, "Travail".into(), "💼".into(), "purple".into());
        let ws2 = state.window(w1).unwrap().active_workspace_id;

        state.move_tab_to_workspace(bg_tab, ws2);
        let (_, found_ws, tab) = state.find_tab(bg_tab).unwrap();
        assert_eq!(found_ws, ws2);
        assert_eq!(tab.load_state, TabLoadState::Deferred);
    }

    #[test]
    fn memory_saver_unloads_idle_tabs_and_protects_active_pinned_audible() {
        let mut state = SessionState::new_default();
        state.settings.memory_saver_enabled = true;
        state.settings.memory_saver_timeout_secs = 60;
        let w1 = state.active_window_id;
        let ws = state.window(w1).unwrap().active_workspace_id;

        let (t_idle, _) = state.open_tab(w1, ws, "https://example.com/idle".into(), false);
        let (t_pinned, _) = state.open_tab(w1, ws, "https://example.com/pinned".into(), false);
        state.toggle_pin_tab(t_pinned);
        let (t_audio, _) = state.open_tab(w1, ws, "https://example.com/audio".into(), false);
        let (t_active, _) = state.open_tab(w1, ws, "https://example.com/active".into(), false);

        // Second window's active tab must also be protected
        let (w2, _) = state.create_window(false, vec!["https://example.com/w2-active".into()]);
        let t_w2_active = state.window(w2).unwrap().active_tab_id().unwrap();

        let now = Instant::now();
        let old = now - Duration::from_secs(120);
        for tid in [t_idle, t_pinned, t_audio, t_active, t_w2_active] {
            let (_, _, tab) = state.find_tab_mut(tid).unwrap();
            tab.load_state = TabLoadState::Loaded;
            tab.last_active_at = Some(old);
        }
        state.find_tab_mut(t_audio).unwrap().2.is_audible = true;

        let unloaded = state.collect_tabs_to_auto_unload(now);
        assert_eq!(unloaded, vec![(w1, t_idle)]);
        assert_eq!(state.find_tab(t_idle).unwrap().2.load_state, TabLoadState::Deferred);
        assert!(state.find_tab(t_idle).unwrap().2.auto_unloaded);
        assert_eq!(state.find_tab(t_pinned).unwrap().2.load_state, TabLoadState::Loaded);
        assert_eq!(state.find_tab(t_audio).unwrap().2.load_state, TabLoadState::Loaded);
        assert_eq!(state.find_tab(t_active).unwrap().2.load_state, TabLoadState::Loaded);
        assert_eq!(state.find_tab(t_w2_active).unwrap().2.load_state, TabLoadState::Loaded);
    }

    #[test]
    fn memory_saver_enforces_lru_max_loaded_tabs() {
        let mut state = SessionState::new_default();
        state.settings.memory_saver_enabled = true;
        state.settings.memory_saver_timeout_secs = 3600;
        state.settings.max_loaded_tabs = 2;
        let w1 = state.active_window_id;
        let ws = state.window(w1).unwrap().active_workspace_id;

        let (t1, _) = state.open_tab(w1, ws, "https://example.com/1".into(), false);
        let (t2, _) = state.open_tab(w1, ws, "https://example.com/2".into(), false);
        let (t3, _) = state.open_tab(w1, ws, "https://example.com/3".into(), false);

        let now = Instant::now();
        state.find_tab_mut(t1).unwrap().2.load_state = TabLoadState::Loaded;
        state.find_tab_mut(t1).unwrap().2.last_active_at = Some(now - Duration::from_secs(30));
        state.find_tab_mut(t2).unwrap().2.load_state = TabLoadState::Loaded;
        state.find_tab_mut(t2).unwrap().2.last_active_at = Some(now - Duration::from_secs(10));
        state.find_tab_mut(t3).unwrap().2.load_state = TabLoadState::Loaded;
        state.find_tab_mut(t3).unwrap().2.last_active_at = Some(now);

        let unloaded = state.collect_tabs_to_auto_unload(now);
        assert_eq!(unloaded, vec![(w1, t1)]);
        assert_eq!(state.find_tab(t1).unwrap().2.load_state, TabLoadState::Deferred);
        assert_eq!(state.find_tab(t2).unwrap().2.load_state, TabLoadState::Loaded);
        assert_eq!(state.find_tab(t3).unwrap().2.load_state, TabLoadState::Loaded);
    }

    #[test]
    fn reorder_tab_respects_pinned_boundaries_and_preserves_deferred_state() {
        let mut state = SessionState::new_default();
        let w1 = state.active_window_id;
        let ws = state.window(w1).unwrap().active_workspace_id;
        let t0 = state.window(w1).unwrap().active_tab_id().unwrap();
        let (t1, _) = state.open_tab(w1, ws, "https://example.com/1".into(), true);
        let (t2, _) = state.open_tab(w1, ws, "https://example.com/2".into(), true);
        let (t3, _) = state.open_tab(w1, ws, "https://example.com/3".into(), true);

        // Pin t2 -> moves to index 0
        state.toggle_pin_tab(t2);
        let ids = |s: &SessionState| -> Vec<u64> {
            s.window(w1)
                .unwrap()
                .active_workspace()
                .unwrap()
                .tabs
                .iter()
                .map(|t| t.id)
                .collect()
        };
        assert_eq!(ids(&state), vec![t2, t0, t1, t3]);

        // Reordering unpinned t1 to index 0 clamps to index 1 (after pinned t2)
        let (wid, m) = state.reorder_tab(t1, 0);
        assert_eq!(wid, Some(w1));
        assert!(m.dirty);
        assert!(!m.active_tab_changed);
        assert_eq!(ids(&state), vec![t2, t1, t0, t3]);
        assert_eq!(
            state.find_tab(t1).unwrap().2.load_state,
            TabLoadState::Deferred
        );

        // Reordering unpinned t1 forward to the end
        let (_, m2) = state.reorder_tab(t1, 99);
        assert!(m2.dirty);
        assert_eq!(ids(&state), vec![t2, t0, t3, t1]);

        // Reordering pinned t2 beyond pinned zone is a no-op
        let (_, m3) = state.reorder_tab(t2, 3);
        assert!(!m3.dirty);
        assert_eq!(ids(&state), vec![t2, t0, t3, t1]);
    }

    #[test]
    fn open_tab_appends_to_end_and_open_tab_after_respects_pinned_boundary() {
        let mut state = SessionState::new_default();
        let w1 = state.active_window_id;
        let ws = state.window(w1).unwrap().active_workspace_id;
        let t0 = state.window(w1).unwrap().active_tab_id().unwrap();
        let (t1, _) = state.open_tab(w1, ws, "https://example.com/1".into(), false);
        let (t2, _) = state.open_tab(w1, ws, "https://example.com/2".into(), false);

        // Activate first tab, then open a new tab: must append at the very end, not after t0
        state.activate_tab(t0);
        let (t_new, _) = state.open_tab(w1, ws, NEWTAB_URL.into(), false);
        let ids = |s: &SessionState| -> Vec<u64> {
            s.window(w1)
                .unwrap()
                .active_workspace()
                .unwrap()
                .tabs
                .iter()
                .map(|t| t.id)
                .collect()
        };
        assert_eq!(ids(&state), vec![t0, t1, t2, t_new]);
        assert_eq!(state.window(w1).unwrap().active_tab_id(), Some(t_new));

        // Pin t0 and t1; opening a link after pinned t0 must clamp past all pinned tabs
        state.toggle_pin_tab(t0);
        state.toggle_pin_tab(t1);
        let (t_child, _) = state.open_tab_after(w1, ws, t0, "https://example.com/child".into(), true);
        assert_eq!(ids(&state), vec![t0, t1, t_child, t2, t_new]);
        assert_eq!(
            state.find_tab(t_child).unwrap().2.load_state,
            TabLoadState::Deferred
        );
    }

    #[test]
    fn downloads_url_is_recognized_as_internal() {
        assert!(is_internal_url(DOWNLOADS_URL));
        assert_eq!(internal_page_title(DOWNLOADS_URL), "Téléchargements");
        assert_eq!(
            resolve_address(DOWNLOADS_URL, DEFAULT_SEARCH_TEMPLATE),
            DOWNLOADS_URL
        );
    }

    #[test]
    fn passwords_url_is_recognized_as_internal() {
        assert!(is_internal_url(PASSWORDS_URL));
        assert!(is_internal_url("chromanion://passwords#autofill"));
        assert_eq!(internal_page_title(PASSWORDS_URL), "Mots de passe");
        assert_eq!(
            resolve_address(PASSWORDS_URL, DEFAULT_SEARCH_TEMPLATE),
            PASSWORDS_URL
        );
    }

    #[test]
    fn tasks_url_is_recognized_as_internal() {
        assert!(is_internal_url(TASKS_URL));
        assert_eq!(internal_page_title(TASKS_URL), "Gestionnaire de tâches");
        assert_eq!(
            resolve_address(TASKS_URL, DEFAULT_SEARCH_TEMPLATE),
            TASKS_URL
        );
        assert_eq!(
            resolve_address("chromanion://task-manager", DEFAULT_SEARCH_TEMPLATE),
            TASKS_URL
        );
        assert_eq!(
            resolve_address("chromanion://taskmanager", DEFAULT_SEARCH_TEMPLATE),
            TASKS_URL
        );
    }

    #[test]
    fn about_url_is_recognized_as_internal() {
        assert!(is_internal_url(ABOUT_URL));
        assert!(is_internal_url("chromanion://about#build"));
        assert_eq!(internal_page_title(ABOUT_URL), "À propos");
        assert_eq!(
            resolve_address(ABOUT_URL, DEFAULT_SEARCH_TEMPLATE),
            ABOUT_URL
        );
        assert_eq!(
            resolve_address("chromanion://version", DEFAULT_SEARCH_TEMPLATE),
            ABOUT_URL
        );
        assert_eq!(
            resolve_address("about:chromanion", DEFAULT_SEARCH_TEMPLATE),
            ABOUT_URL
        );
    }

    #[test]
    fn workspace_display_defaults_to_selector_and_persists_sidebar() {
        let mut state = SessionState::new_default();
        assert_eq!(
            state.settings.workspace_display,
            WorkspaceDisplayMode::Selector
        );

        state.settings.layout = LayoutMode::Top;
        state.settings.workspace_display = WorkspaceDisplayMode::Sidebar;

        let dir = unique_test_dir("ws_display");
        let path = dir.join("session.json");
        state.save_to_disk(&path).unwrap();

        let restored = SessionState::load_or_default(&path);
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(restored.settings.layout, LayoutMode::Top);
        assert_eq!(
            restored.settings.workspace_display,
            WorkspaceDisplayMode::Sidebar
        );
    }

    #[test]
    fn workspace_colors_accept_presets_and_hex_colorpicker_values() {
        assert_eq!(
            normalize_workspace_color("indigo"),
            Some("indigo".to_string())
        );
        assert_eq!(
            normalize_workspace_color("#FF3366"),
            Some("#ff3366".to_string())
        );
        assert_eq!(
            normalize_workspace_color("#0fA"),
            Some("#00ffaa".to_string())
        );
        assert_eq!(normalize_workspace_color("javascript:alert(1)"), None);
        assert_eq!(normalize_workspace_color("#12345"), None);
        assert_eq!(normalize_workspace_color("#zzzzzz"), None);

        let mut state = SessionState::new_default();
        let w1 = state.active_window_id;
        state.create_workspace(
            w1,
            "Gaming".into(),
            "svg:gamepad".into(),
            "#E11D48".into(),
        );
        let ws_id = state.window(w1).unwrap().active_workspace_id;
        let ws = state.window(w1).unwrap().active_workspace().unwrap();
        assert_eq!(ws.icon, "svg:gamepad");
        assert_eq!(ws.color, "#e11d48");

        // Invalid color on update must keep previous valid color
        state.update_workspace(
            w1,
            ws_id,
            "Gaming Pro".into(),
            "svg:rocket".into(),
            "not-a-color".into(),
        );
        let ws_after = state.window(w1).unwrap().active_workspace().unwrap();
        assert_eq!(ws_after.name, "Gaming Pro");
        assert_eq!(ws_after.icon, "svg:rocket");
        assert_eq!(ws_after.color, "#e11d48");

        let dir = unique_test_dir("ws_hex_icon");
        let path = dir.join("session.json");
        state.save_to_disk(&path).unwrap();
        let restored = SessionState::load_or_default(&path);
        let _ = fs::remove_dir_all(&dir);

        let rws = restored.window(w1).unwrap().active_workspace().unwrap();
        assert_eq!(rws.icon, "svg:rocket");
        assert_eq!(rws.color, "#e11d48");
    }

    #[test]
    fn memory_saver_excluded_domains_protect_exact_and_subdomains() {
        assert_eq!(
            normalize_domain_pattern("https://Mail.Google.com/mail/u/0#inbox"),
            Some("mail.google.com".to_string())
        );
        assert_eq!(
            normalize_domain_pattern("*.Slack.com:443"),
            Some("slack.com".to_string())
        );
        assert_eq!(normalize_domain_pattern("not a host"), None);

        let excluded = vec!["slack.com".to_string(), "mail.google.com".to_string()];
        assert!(is_url_excluded_from_memory_saver(
            "https://app.slack.com/client/T1",
            &excluded
        ));
        assert!(is_url_excluded_from_memory_saver(
            "https://mail.google.com/mail",
            &excluded
        ));
        assert!(!is_url_excluded_from_memory_saver(
            "https://notslack.com/home",
            &excluded
        ));
        assert!(!is_url_excluded_from_memory_saver(
            "https://google.com/search?q=hi",
            &excluded
        ));

        let mut state = SessionState::new_default();
        state.settings.memory_saver_enabled = true;
        state.settings.memory_saver_timeout_secs = 60;
        state.settings.memory_saver_excluded_domains = excluded;
        let w1 = state.active_window_id;
        let ws = state.window(w1).unwrap().active_workspace_id;

        let (t_excl, _) = state.open_tab(w1, ws, "https://app.slack.com/client".into(), false);
        let (t_norm, _) = state.open_tab(w1, ws, "https://example.com/idle".into(), false);
        let (t_active, _) = state.open_tab(w1, ws, "https://example.com/active".into(), false);

        let now = Instant::now();
        let old = now - Duration::from_secs(180);
        for tid in [t_excl, t_norm, t_active] {
            let (_, _, tab) = state.find_tab_mut(tid).unwrap();
            tab.load_state = TabLoadState::Loaded;
            tab.last_active_at = Some(old);
        }

        let unloaded = state.collect_tabs_to_auto_unload(now);
        assert_eq!(unloaded, vec![(w1, t_norm)]);
        assert_eq!(
            state.find_tab(t_excl).unwrap().2.load_state,
            TabLoadState::Loaded
        );
        assert_eq!(
            state.find_tab(t_norm).unwrap().2.load_state,
            TabLoadState::Deferred
        );
    }

    #[test]
    fn new_tab_position_and_specific_startup_pages_keep_deferred_invariant() {
        let mut state = SessionState::new_default();
        let w1 = state.active_window_id;
        let ws = state.window(w1).unwrap().active_workspace_id;
        let t0 = state.window(w1).unwrap().active_tab_id().unwrap();
        let (t1, _) = state.open_tab(w1, ws, "https://one.example".into(), true);
        // Default AtEnd puts t1 at idx 1; switching to NextToActive places t2 directly after active t0.
        state.settings.new_tab_position = NewTabPosition::NextToActive;
        let (t2, _) = state.open_tab(w1, ws, "https://two.example".into(), true);
        let tab_ids: Vec<u64> = state
            .window(w1)
            .unwrap()
            .active_workspace()
            .unwrap()
            .tabs
            .iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(tab_ids, vec![t0, t2, t1]);

        // Configure SpecificPages startup + enriched settings and verify persistence & Deferred invariant
        state.settings.startup = StartupBehavior::SpecificPages;
        state.settings.startup_urls = normalize_startup_urls(vec![
            "wikipedia.org".into(),
            "https://github.com".into(),
            "https://github.com".into(),
        ]);
        state.settings.ui_density = UiDensity::Compact;
        state.settings.accent_mode = "emerald".into();
        state.settings.default_zoom_percent = 125;
        assert!(state.settings.smartscreen_enabled);
        state.settings.tracking_prevention = TrackingPreventionLevel::Strict;
        state.settings.smartscreen_enabled = false;
        state.settings.enable_native_password_save = false;

        let dir = unique_test_dir("enriched_settings");
        let path = dir.join("session.json");
        state.save_to_disk(&path).unwrap();
        let restored = SessionState::load_or_default(&path);
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(restored.settings.ui_density, UiDensity::Compact);
        assert_eq!(restored.settings.accent_mode, "emerald");
        assert_eq!(restored.settings.default_zoom_percent, 125);
        assert_eq!(
            restored.settings.tracking_prevention,
            TrackingPreventionLevel::Strict
        );
        assert!(!restored.settings.smartscreen_enabled);
        assert!(!restored.settings.enable_native_password_save);
        assert_eq!(
            restored.settings.startup_urls,
            vec!["https://wikipedia.org", "https://github.com"]
        );

        let rwin = restored.window(restored.active_window_id).unwrap();
        let active = rwin.active_tab().unwrap();
        assert_eq!(active.url, "https://wikipedia.org");
        // Strictly deferred until window receives focus!
        assert_eq!(active.load_state, TabLoadState::Deferred);
        for ws in &rwin.workspaces {
            for tab in &ws.tabs {
                if !tab.is_internal() {
                    assert_eq!(tab.load_state, TabLoadState::Deferred);
                }
            }
        }
    }

    #[test]
    fn https_only_upgrade_and_zoom_steps_work_correctly() {
        assert_eq!(
            upgrade_url_https_if_needed("http://example.com/path?a=1", true),
            "https://example.com/path?a=1"
        );
        assert_eq!(
            upgrade_url_https_if_needed("http://example.com/path", false),
            "http://example.com/path"
        );
        // Local & private addresses must NEVER be forced to HTTPS
        assert_eq!(
            upgrade_url_https_if_needed("http://127.0.0.1:8080/page", true),
            "http://127.0.0.1:8080/page"
        );
        assert_eq!(
            upgrade_url_https_if_needed("http://localhost:3000", true),
            "http://localhost:3000"
        );
        assert_eq!(
            upgrade_url_https_if_needed("http://192.168.1.10/admin", true),
            "http://192.168.1.10/admin"
        );
        assert_eq!(
            upgrade_url_https_if_needed("http://printer.local/status", true),
            "http://printer.local/status"
        );

        assert_eq!(step_zoom_percent(100, 1), 110);
        assert_eq!(step_zoom_percent(100, -1), 90);
        assert_eq!(step_zoom_percent(300, 1), 300);
        assert_eq!(step_zoom_percent(50, -1), 50);
        assert_eq!(normalize_home_url("wikipedia.org"), "https://wikipedia.org");
        assert_eq!(normalize_home_url(""), NEWTAB_URL);
    }

    #[test]
    fn duplicate_close_other_close_right_and_last_active_focus() {
        let mut state = SessionState::new_default();
        let w1 = state.active_window_id;
        let ws = state.window(w1).unwrap().active_workspace_id;
        let t0 = state.window(w1).unwrap().active_tab_id().unwrap();
        let (t1, _) = state.open_tab(w1, ws, "https://one.example".into(), false);
        let (t2, _) = state.open_tab(w1, ws, "https://two.example".into(), false);
        let (t3, _) = state.open_tab(w1, ws, "https://three.example".into(), false);
        state.toggle_pin_tab(t0);

        // Duplicate t1 -> placed directly after t1 and becomes active
        let (dup_info, dup_m) = state.duplicate_tab(t1);
        let (_, dup_id) = dup_info.unwrap();
        assert!(dup_m.active_tab_changed);
        assert_eq!(state.find_tab(dup_id).unwrap().2.url, "https://one.example");

        // Close tabs to right of dup_id -> closes t2 and t3, preserves pinned t0 and t1/dup_id
        let (_, closed_r, m_r) = state.close_tabs_to_right(dup_id);
        assert_eq!(m_r.destroy_webviews, vec![t2, t3]);
        assert_eq!(closed_r.len(), 2);

        // Close other tabs keeping t1 -> closes dup_id, preserves pinned t0 and t1
        let (_, closed_o, m_o) = state.close_other_tabs(t1);
        assert_eq!(m_o.destroy_webviews, vec![dup_id]);
        assert_eq!(closed_o.len(), 1);
        assert_eq!(state.window(w1).unwrap().active_tab_id(), Some(t1));

        // CloseTabFocus::LastActive returns to the most recently active remaining tab
        state.settings.close_tab_focus = CloseTabFocus::LastActive;
        let (ta, _) = state.open_tab(w1, ws, "https://a.example".into(), false);
        let (tb, _) = state.open_tab(w1, ws, "https://b.example".into(), false);
        let now = Instant::now();
        state.find_tab_mut(t0).unwrap().2.last_active_at = Some(now - Duration::from_secs(60));
        state.find_tab_mut(t1).unwrap().2.last_active_at = Some(now - Duration::from_secs(5));
        state.find_tab_mut(ta).unwrap().2.last_active_at = Some(now - Duration::from_secs(30));
        state.find_tab_mut(tb).unwrap().2.last_active_at = Some(now);
        state.close_tab(tb);
        assert_eq!(state.window(w1).unwrap().active_tab_id(), Some(t1));
    }

    #[test]
    fn activate_tab_index_and_move_active_tab_match_chrome_shortcuts() {
        let mut state = SessionState::new_default();
        let w1 = state.active_window_id;
        let ws = state.window(w1).unwrap().active_workspace_id;
        let t0 = state.window(w1).unwrap().active_tab_id().unwrap();
        let mut ids = vec![t0];
        for i in 1..=10 {
            let (tid, _) = state.open_tab(w1, ws, format!("https://tab{i}.example"), true);
            ids.push(tid);
        }

        // Ctrl+9 (index 8) always jumps to the LAST tab (index 10 here)
        let m9 = state.activate_tab_index(w1, 8);
        assert!(m9.active_tab_changed);
        assert_eq!(state.window(w1).unwrap().active_tab_id(), Some(ids[10]));

        // Ctrl+2 (index 1) jumps to second tab
        let m2 = state.activate_tab_index(w1, 1);
        assert!(m2.active_tab_changed);
        assert_eq!(state.window(w1).unwrap().active_tab_id(), Some(ids[1]));

        // Ctrl+Shift+PageDown moves active tab right by 1
        let m_right = state.move_active_tab_by(w1, 1);
        assert!(m_right.dirty);
        let order: Vec<u64> = state
            .window(w1)
            .unwrap()
            .active_workspace()
            .unwrap()
            .tabs
            .iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(order[2], ids[1]);

        // Ctrl+Shift+PageUp moves active tab back left by 1
        let _ = state.move_active_tab_by(w1, -1);
        let order2: Vec<u64> = state
            .window(w1)
            .unwrap()
            .active_workspace()
            .unwrap()
            .tabs
            .iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(order2[1], ids[1]);

        // Out-of-range Ctrl+7 on a 3-tab workspace is a no-op (Chrome behavior)
        let mut small = SessionState::new_default();
        let sw = small.active_window_id;
        let sws = small.window(sw).unwrap().active_workspace_id;
        let st0 = small.window(sw).unwrap().active_tab_id().unwrap();
        let _ = small.open_tab(sw, sws, "https://a.example".into(), true);
        let m_oob = small.activate_tab_index(sw, 6);
        assert!(!m_oob.active_tab_changed);
        assert_eq!(small.window(sw).unwrap().active_tab_id(), Some(st0));
    }

    #[test]
    fn newtab_customization_normalization_tiles_and_compat() {
        // Legacy JSON without any newtab_* wallpaper/tile fields must deserialize cleanly with defaults.
        let legacy: BrowserSettings = serde_json::from_str(r#"{"newtab_show_search":false}"#).unwrap();
        assert!(!legacy.newtab_show_search);
        assert_eq!(legacy.newtab_wallpaper_mode, NewTabWallpaperMode::None);
        assert_eq!(legacy.newtab_wallpaper_preset, "aurora");
        assert_eq!(legacy.newtab_wallpaper_gallery, "alpine");
        assert_eq!(legacy.newtab_wallpaper_dim, 24);
        assert_eq!(legacy.newtab_tile_columns, 4);
        assert_eq!(legacy.newtab_tiles_source, NewTabTilesSource::Auto);
        assert_eq!(legacy.newtab_tile_style, NewTabTileStyle::Compact);
        assert_eq!(legacy.newtab_header_mode, NewTabHeaderMode::Brand);
        assert!(legacy.newtab_clock_24h);

        // Normalization clamps & validates wallpaper + tiles
        let mut s = BrowserSettings::default();
        s.newtab_wallpaper_preset = "not-a-preset".to_string();
        s.newtab_wallpaper_gallery = "unknown-photo".to_string();
        s.newtab_wallpaper_color = "#abc".to_string();
        s.newtab_wallpaper_dim = 120;
        s.newtab_wallpaper_blur = 99;
        s.newtab_tile_columns = 9;
        s.newtab_greeting = "   Bonjour Alex   ".to_string();
        s.newtab_tiles = vec![
            NewTabTile {
                id: 0,
                title: "Bad".into(),
                url: "javascript:alert(1)".into(),
                icon: None,
                color: None,
            },
            NewTabTile {
                id: 0,
                title: "   ".into(),
                url: "example.com".into(),
                icon: Some("  🚀  ".into()),
                color: Some("#f0f".into()),
            },
        ];
        s.normalize();
        assert_eq!(s.newtab_wallpaper_preset, "aurora");
        assert_eq!(s.newtab_wallpaper_gallery, "alpine");
        assert_eq!(s.newtab_wallpaper_color, "#aabbcc");
        assert_eq!(s.newtab_wallpaper_dim, 80);
        assert_eq!(s.newtab_wallpaper_blur, 24);
        assert_eq!(s.newtab_tile_columns, 6);
        assert_eq!(s.newtab_greeting, "Bonjour Alex");
        assert_eq!(s.newtab_tiles.len(), 1);
        assert_eq!(s.newtab_tiles[0].url, "https://example.com");
        assert_eq!(s.newtab_tiles[0].title, "example.com");
        assert_eq!(s.newtab_tiles[0].icon.as_deref(), Some("🚀"));
        assert_eq!(s.newtab_tiles[0].color.as_deref(), Some("#ff00ff"));
        assert!(s.newtab_tiles[0].id > 0);

        // Tile CRUD + reorder + bookmark import + reset
        let id_a = s
            .add_newtab_tile("GitHub".into(), "github.com".into(), Some("⚡".into()), Some("blue".into()))
            .unwrap();
        let id_b = s
            .add_newtab_tile("Docs".into(), "https://docs.rs".into(), None, None)
            .unwrap();
        assert_eq!(s.newtab_tiles_source, NewTabTilesSource::Custom);
        assert!(s.add_newtab_tile("XSS".into(), "javascript:void(0)".into(), None, None).is_none());
        assert!(s.update_newtab_tile(id_a, "GitHub Pro".into(), "https://github.com/trending".into(), None, Some("#123456".into())));
        assert_eq!(s.newtab_tiles.iter().find(|t| t.id == id_a).unwrap().title, "GitHub Pro");
        assert!(s.reorder_newtab_tile(id_b, 0));
        assert_eq!(s.newtab_tiles[0].id, id_b);
        assert!(s.remove_newtab_tile(id_a));
        assert!(s.newtab_tiles.iter().all(|t| t.id != id_a));

        let imported = s.import_bookmarks_to_newtab_tiles(&[
            ("Docs Dup".into(), "https://docs.rs".into()),
            ("Rust".into(), "https://www.rust-lang.org".into()),
        ]);
        assert_eq!(imported, 1);

        s.reset_newtab_customization();
        assert_eq!(s.newtab_wallpaper_mode, NewTabWallpaperMode::None);
        assert_eq!(s.newtab_tiles_source, NewTabTilesSource::Auto);
        assert!(s.newtab_tiles.is_empty());
        assert!(s.newtab_greeting.is_empty());
    }

    #[test]
    fn search_engine_display_name_and_build_search_url_work() {
        assert_eq!(
            search_engine_display_name("https://www.google.com/search?q={}"),
            "Google"
        );
        assert_eq!(
            search_engine_display_name("https://duckduckgo.com/?q={}"),
            "DuckDuckGo"
        );
        assert_eq!(
            search_engine_display_name("https://www.qwant.com/?q={}"),
            "Qwant"
        );
        assert_eq!(
            search_engine_display_name("https://search.brave.com/search?q={}"),
            "Brave"
        );
        assert_eq!(
            search_engine_display_name("https://searx.example.org/search?q={}"),
            "Searx.example.org"
        );
        assert_eq!(
            build_search_url("rust-lang.org", "https://duckduckgo.com/?q={}"),
            "https://duckduckgo.com/?q=rust-lang.org"
        );
        assert_eq!(
            build_search_url("hello world", "https://www.qwant.com/?q={}"),
            "https://www.qwant.com/?q=hello+world"
        );
    }

    #[test]
    fn create_workspace_with_url_opens_link_directly_without_empty_newtab() {
        let mut state = SessionState::new_default();
        let win_id = state.active_window_id;
        let (ws_id, tab_id, name, _color, mutation) = state
            .create_workspace_with_url(win_id, "https://rust-lang.org".to_string())
            .unwrap();
        assert!(mutation.active_tab_changed);
        assert_eq!(name, "Espace 2");
        let win = state.window(win_id).unwrap();
        assert_eq!(win.active_workspace_id, ws_id);
        let ws = win.workspaces.iter().find(|w| w.id == ws_id).unwrap();
        assert_eq!(ws.tabs.len(), 1);
        assert_eq!(ws.tabs[0].id, tab_id);
        assert_eq!(ws.tabs[0].url, "https://rust-lang.org");
    }

    #[test]
    fn tab_groups_lifecycle_contiguity_pinning_and_persistence() {
        let mut state = SessionState::new_default();
        let w1 = state.active_window_id;
        let ws_id = state.window(w1).unwrap().active_workspace_id;

        // Open 3 external deferred tabs
        let (t1, _) = state.open_tab(w1, ws_id, "https://a.example".into(), true);
        let (t2, _) = state.open_tab(w1, ws_id, "https://b.example".into(), true);
        let (t3, _) = state.open_tab(w1, ws_id, "https://c.example".into(), true);

        // Create sub-group on t1
        let (created, m) = state.create_tab_group(t1, "Recherche".into(), "emerald".into());
        assert!(m.dirty);
        let (gw, g1) = created.unwrap();
        assert_eq!(gw, w1);

        // Add t3 (non-adjacent) -> should become contiguous right after t1!
        let (_, m_add) = state.add_tab_to_group(t3, g1);
        assert!(m_add.dirty);
        let ws = state.window(w1).unwrap().active_workspace().unwrap();
        let p1 = ws.tabs.iter().position(|t| t.id == t1).unwrap();
        let p3 = ws.tabs.iter().position(|t| t.id == t3).unwrap();
        assert_eq!(p3, p1 + 1);
        assert_eq!(ws.tabs[p1].group_id, Some(g1));
        assert_eq!(ws.tabs[p3].group_id, Some(g1));

        // Opening a child link after t1 inherits group g1 and stays Deferred when background
        let (t4, _) = state.open_tab_after(w1, ws_id, t1, "https://child.example".into(), true);
        assert_eq!(state.find_tab(t4).unwrap().2.group_id, Some(g1));
        assert_eq!(state.find_tab(t4).unwrap().2.load_state, TabLoadState::Deferred);

        // Toggle collapsed & verify activating a tab inside uncollapses the group
        let _ = state.toggle_tab_group_collapsed(w1, g1);
        assert!(state.window(w1).unwrap().active_workspace().unwrap().tab_groups[0].collapsed);
        let _ = state.activate_tab(t3);
        assert!(!state.window(w1).unwrap().active_workspace().unwrap().tab_groups[0].collapsed);

        // Pinning a grouped tab removes it from its group
        let _ = state.toggle_pin_tab(t1);
        assert!(state.find_tab(t1).unwrap().2.pinned);
        assert_eq!(state.find_tab(t1).unwrap().2.group_id, None);
        // Trying to group a pinned tab is rejected
        assert!(state.create_tab_group(t1, "Nope".into(), "red".into()).0.is_none());

        // Rename/recolor group
        let _ = state.update_tab_group(w1, g1, "Docs Rust".into(), "amber".into());
        let grp = &state.window(w1).unwrap().active_workspace().unwrap().tab_groups[0];
        assert_eq!(grp.title, "Docs Rust");
        assert_eq!(grp.color, "amber");

        // New tab directly inside group
        let (t5, m_new) = state.new_tab_in_group(w1, g1, Some("https://docs.rs".into()), true).unwrap();
        assert!(m_new.dirty);
        assert_eq!(state.find_tab(t5).unwrap().2.group_id, Some(g1));
        assert_eq!(state.find_tab(t5).unwrap().2.load_state, TabLoadState::Deferred);

        // Persistence round-trip preserves groups and keeps external tabs Deferred
        let tmp = std::env::temp_dir().join(format!(
            "chromanion-groups-test-{}.json",
            std::process::id()
        ));
        state.save_to_disk(&tmp).unwrap();
        let reloaded = SessionState::load_or_default(&tmp);
        let _ = fs::remove_file(&tmp);
        let rws = reloaded.window(w1).unwrap().active_workspace().unwrap();
        assert_eq!(rws.tab_groups.len(), 1);
        assert_eq!(rws.tab_groups[0].title, "Docs Rust");
        assert_eq!(rws.tab_groups[0].color, "amber");
        assert!(rws.tabs.iter().filter(|t| !t.is_internal()).all(|t| t.load_state == TabLoadState::Deferred));

        // Ungroup leaves tabs open and removes group
        let _ = state.ungroup_tab_group(w1, g1);
        let ws_after = state.window(w1).unwrap().active_workspace().unwrap();
        assert!(ws_after.tab_groups.is_empty());
        assert!(ws_after.tabs.iter().all(|t| t.group_id.is_none()));

        // Close tab group destroys its tabs & removes the group
        let (Some((_, g2)), _) = state.create_tab_group(t2, "Temp".into(), "rose".into()) else {
            panic!("group creation failed");
        };
        let (closed, m_close) = state.close_tab_group(w1, g2);
        assert_eq!(m_close.destroy_webviews, vec![t2]);
        assert_eq!(closed.len(), 1);
        assert!(state.window(w1).unwrap().active_workspace().unwrap().tab_groups.is_empty());
    }

    #[test]
    fn tab_comfort_settings_default_true_on_legacy_json() {
        let legacy: BrowserSettings = serde_json::from_str(r#"{"sidebar_collapsed":true}"#).unwrap();
        assert!(legacy.sidebar_collapsed);
        assert!(legacy.sidebar_auto_expand_on_hover);
        assert!(legacy.show_tab_hover_preview);
    }

    #[test]
    fn split_view_lifecycle_templates_drag_drop_and_stepdown() {
        let mut state = SessionState::new_default();
        let w1 = state.active_window_id;
        let ws = state.window(w1).unwrap().active_workspace_id;
        let (t1, _) = state.open_tab(w1, ws, "https://example.com/1".into(), false);
        let (t2, _) = state.open_tab(w1, ws, "https://example.com/2".into(), true);
        let (t3, _) = state.open_tab(w1, ws, "https://example.com/3".into(), true);
        let (t4, _) = state.open_tab(w1, ws, "https://example.com/4".into(), true);

        // Toggle split view smartly reuses adjacent open tab t2 (no unneeded blank tab!)
        let (created, m_toggle) = state.toggle_split_view(w1);
        assert!(created.is_empty());
        assert!(m_toggle.active_tab_changed);
        let sv = state.window(w1).unwrap().active_split().unwrap().clone();
        assert_eq!(sv.layout, SplitLayoutKind::Columns2);
        assert_eq!(sv.pane_tab_ids, vec![t1, t2]);
        assert_eq!(state.window(w1).unwrap().visible_tab_ids(), vec![t1, t2]);

        // Focus pane 1
        let (changed, m_focus) = state.focus_split_pane_index(w1, 1);
        assert!(changed);
        assert!(m_focus.active_tab_changed);
        assert_eq!(state.window(w1).unwrap().active_tab_id(), Some(t2));
        assert_eq!(state.window(w1).unwrap().active_split_pane_index(), Some(1));

        // Ratio clamping & NaN rejection
        assert!(state.set_split_ratios(w1, Some(0.05), None, None));
        assert_eq!(state.window(w1).unwrap().active_split().unwrap().col_ratio, SPLIT_RATIO_MIN);
        assert!(state.set_split_ratios(w1, Some(0.95), None, None));
        assert_eq!(state.window(w1).unwrap().active_split().unwrap().col_ratio, SPLIT_RATIO_MAX);
        assert!(state.set_split_ratios(w1, Some(f64::NAN), None, Some(0.62)));
        assert_eq!(state.window(w1).unwrap().active_split().unwrap().col_ratio, 0.5);
        assert_eq!(state.window(w1).unwrap().active_split().unwrap().row_ratio, 0.62);

        // Swap panes 0 and 1
        let m_swap = state.swap_split_panes(w1, None, None);
        assert!(m_swap.active_tab_changed);
        assert_eq!(state.window(w1).unwrap().active_split().unwrap().pane_tab_ids, vec![t2, t1]);

        // Drag t3 onto bottom edge of right pane (pane 1) -> upgrades Columns2 to LeftMainRightStack!
        let (_, m_drop3) = state.drop_tab_in_split(
            w1,
            t3,
            SplitDropAction::Edge {
                edge: SplitEdge::Bottom,
                target_pane: Some(1),
            },
        );
        assert!(m_drop3.active_tab_changed);
        let sv3 = state.window(w1).unwrap().active_split().unwrap().clone();
        assert_eq!(sv3.layout, SplitLayoutKind::LeftMainRightStack);
        assert_eq!(sv3.pane_tab_ids, vec![t2, t1, t3]);

        // Drag t4 onto bottom edge -> upgrades 3-pane to 2x2 Grid4!
        let (_, m_drop4) = state.drop_tab_in_split(
            w1,
            t4,
            SplitDropAction::Edge {
                edge: SplitEdge::Bottom,
                target_pane: Some(0),
            },
        );
        assert!(m_drop4.active_tab_changed);
        let sv4 = state.window(w1).unwrap().active_split().unwrap().clone();
        assert_eq!(sv4.layout, SplitLayoutKind::Grid4);
        assert_eq!(sv4.pane_tab_ids, vec![t2, t1, t4, t3]);
        assert_eq!(state.window(w1).unwrap().visible_tab_ids(), vec![t2, t1, t4, t3]);

        // Dragging an already-split pane onto another pane swaps them cleanly
        let _ = state.drop_tab_in_split(w1, t4, SplitDropAction::ReplacePane { pane_index: 1 });
        assert_eq!(
            state.window(w1).unwrap().active_split().unwrap().pane_tab_ids,
            vec![t2, t4, t1, t3]
        );

        // Closing top-right pane (t4, index 1) steps down Grid4 -> RightMainLeftStack preserving TL, BL, BR!
        let (_, m_close) = state.close_tab(t4);
        assert!(m_close.active_tab_changed);
        let sv_after = state.window(w1).unwrap().active_split().unwrap().clone();
        assert_eq!(sv_after.layout, SplitLayoutKind::RightMainLeftStack);
        assert_eq!(sv_after.pane_tab_ids, vec![t2, t1, t3]);

        // Switching to Columns3 template keeps all 3 tabs
        let (created_c3, _) = state.set_split_layout(w1, SplitLayoutKind::Columns3);
        assert!(created_c3.is_empty());
        assert_eq!(
            state.window(w1).unwrap().active_split().unwrap().layout,
            SplitLayoutKind::Columns3
        );

        // Exiting split view keeps all 3 tabs open and focuses chosen pane
        let m_unsplit = state.close_split_view(w1, Some(2));
        assert!(m_unsplit.active_tab_changed);
        assert!(state.window(w1).unwrap().active_split().is_none());
        assert_eq!(state.window(w1).unwrap().active_tab_id(), Some(t3));
        assert!(state.find_tab(t1).is_some());
        assert!(state.find_tab(t2).is_some());
        assert!(state.find_tab(t3).is_some());

        // Legacy v1 SplitViewState JSON deserializes cleanly into Columns2
        let legacy_sv: SplitViewState =
            serde_json::from_str(r#"{"left_tab_id":10,"right_tab_id":11,"ratio":0.42}"#).unwrap();
        assert_eq!(legacy_sv.layout, SplitLayoutKind::Columns2);
        assert_eq!(legacy_sv.pane_tab_ids, vec![10, 11]);
        assert!((legacy_sv.col_ratio - 0.42).abs() < 1e-6);
    }

    #[test]
    fn split_view_protects_all_visible_grid_panes_from_memory_saver_and_persists_deferred() {
        let mut state = SessionState::new_default();
        let w1 = state.active_window_id;
        let ws = state.window(w1).unwrap().active_workspace_id;
        state.settings.memory_saver_enabled = true;
        state.settings.memory_saver_timeout_secs = 60;
        state.settings.max_loaded_tabs = 4;

        let (t1, _) = state.open_tab(w1, ws, "https://example.com/a".into(), false);
        let (t2, _) = state.open_tab(w1, ws, "https://example.com/b".into(), true);
        let (t3, _) = state.open_tab(w1, ws, "https://example.com/c".into(), true);
        let (t4, _) = state.open_tab(w1, ws, "https://example.com/d".into(), true);
        let (t5, _) = state.open_tab(w1, ws, "https://example.com/e".into(), true);

        let (created, _) = state.set_split_layout(w1, SplitLayoutKind::Grid4);
        assert!(created.is_empty());
        assert!(state.set_split_ratios(w1, Some(0.38), None, Some(0.62)));

        let now = Instant::now();
        let old = now - Duration::from_secs(600);
        for tid in [t1, t2, t3, t4, t5] {
            let t = state.find_tab_mut(tid).unwrap().2;
            t.load_state = TabLoadState::Loaded;
            t.last_active_at = Some(old);
        }

        // None of the 4 visible grid panes can be manually unloaded
        for tid in [t1, t2, t3, t4] {
            assert!(state.unload_tab(tid).1.unload_webviews.is_empty());
        }

        // Automatic memory saver must unload ONLY background tab t5, protecting all 4 grid panes!
        let unloaded = state.collect_tabs_to_auto_unload(now);
        assert_eq!(unloaded, vec![(w1, t5)]);
        for tid in [t1, t2, t3, t4] {
            assert_eq!(state.find_tab(tid).unwrap().2.load_state, TabLoadState::Loaded);
        }
        assert_eq!(state.find_tab(t5).unwrap().2.load_state, TabLoadState::Deferred);

        // Session round-trip persists Grid4 layout & ratios while resetting ALL external tabs to Deferred
        let dir = unique_test_dir("split_grid_persist");
        let path = dir.join("session.json");
        state.save_to_disk(&path).unwrap();
        let restored = SessionState::load_or_default(&path);
        let _ = fs::remove_dir_all(&dir);

        let rwin = restored.window(w1).unwrap();
        let rsv = rwin.active_split().expect("grid4 split view must persist");
        assert_eq!(rsv.layout, SplitLayoutKind::Grid4);
        assert_eq!(rsv.pane_tab_ids, vec![t1, t2, t3, t4]);
        assert!((rsv.col_ratio - 0.38).abs() < 1e-6);
        assert!((rsv.row_ratio - 0.62).abs() < 1e-6);
        for tid in [t1, t2, t3, t4, t5] {
            assert_eq!(restored.find_tab(tid).unwrap().2.load_state, TabLoadState::Deferred);
        }
    }

    #[test]
    fn cross_window_drag_move_index_group_pinned_and_auto_close_empty_source() {
        let mut state = SessionState::new_default();
        let w1 = state.active_window_id;
        let ws1 = state.window(w1).unwrap().active_workspace_id;
        let only_default = state.window(w1).unwrap().active_tab_id().unwrap();
        assert!(state.is_sole_tab_in_window(only_default));

        let (t_pin, _) = state.open_tab(w1, ws1, "https://pin.example".into(), false);
        let _ = state.toggle_pin_tab(t_pin);
        let (t_norm, _) = state.open_tab(w1, ws1, "https://norm.example".into(), false);
        assert!(!state.is_sole_tab_in_window(t_norm));

        // Create second window with a pinned tab, two normal tabs, a tab group, and a second workspace
        let (w2, _) = state.create_window(
            false,
            vec!["https://w2-a.example".into(), "https://w2-b.example".into()],
        );
        let w2_ws1 = state.window(w2).unwrap().active_workspace_id;
        let w2_t0 = state.window(w2).unwrap().workspaces[0].tabs[0].id;
        let w2_t1 = state.window(w2).unwrap().workspaces[0].tabs[1].id;
        let _ = state.toggle_pin_tab(w2_t0);
        let (grp_opt, _) = state.create_tab_group(w2_t1, "Travail".into(), "blue".into());
        let (_, grp_id) = grp_opt.unwrap();
        let _ = state.create_workspace(w2, "Perso".into(), "🏠".into(), "green".into());
        let w2_ws2 = state.window(w2).unwrap().active_workspace_id;
        let _ = state.switch_workspace(w2, w2_ws1);

        // Moving an unpinned tab to index 0 MUST clamp after pinned tabs (index 1) and join group if requested
        let res = state
            .move_tab_to_window_at(t_norm, w2, None, Some(0), Some(Some(grp_id)), true)
            .unwrap();
        assert_eq!(res.src_win_id, w1);
        assert_eq!(res.dst_win_id, w2);
        assert_eq!(res.dst_ws_id, w2_ws1);
        assert_eq!(res.dst_index, 1);
        assert!(!res.src_window_emptied);
        let moved = state.find_tab(t_norm).unwrap().2;
        assert_eq!(moved.group_id, Some(grp_id));

        // Moving a pinned tab with huge index MUST clamp inside pinned prefix (index 1, after w2_t0)
        let res_pin = state
            .move_tab_to_window_at(t_pin, w2, Some(w2_ws1), Some(99), None, true)
            .unwrap();
        assert_eq!(res_pin.dst_index, 1);
        assert!(state.window(w2).unwrap().workspaces[0].tabs[0].pinned);
        assert!(state.window(w2).unwrap().workspaces[0].tabs[1].pinned);
        assert_eq!(state.window(w2).unwrap().workspaces[0].tabs[1].id, t_pin);

        // Now w1 only has `only_default` in its sole workspace -> moving it with close_empty_source=true
        // into w2's second workspace marks `src_window_emptied = true` and switches w2 to w2_ws2!
        assert!(state.is_sole_tab_in_window(only_default));
        let res_last = state
            .move_tab_to_window_at(only_default, w2, Some(w2_ws2), Some(0), None, true)
            .unwrap();
        assert!(res_last.src_window_emptied);
        assert_eq!(res_last.dst_ws_id, w2_ws2);
        assert_eq!(state.window(w2).unwrap().active_workspace_id, w2_ws2);
        assert!(state.window(w1).unwrap().workspaces[0].tabs.is_empty());
    }

    #[test]
    fn memory_saver_protects_picture_in_picture_tabs_even_when_muted() {
        let mut state = SessionState::new_default();
        state.settings.memory_saver_enabled = true;
        state.settings.memory_saver_timeout_secs = 60;
        state.settings.max_loaded_tabs = 2;
        state.settings.protect_audible_tabs = true;

        let w1 = state.active_window_id;
        let ws = state.window(w1).unwrap().active_workspace_id;
        let (t_pip, _) = state.open_tab(w1, ws, "https://video.example/pip".into(), true);
        let (t_idle, _) = state.open_tab(w1, ws, "https://idle.example/page".into(), true);
        let (t_active, _) = state.open_tab(w1, ws, "https://active.example/work".into(), false);

        let now = Instant::now();
        let old = now - Duration::from_secs(600);
        for tid in [t_pip, t_idle, t_active] {
            let tab = state.find_tab_mut(tid).unwrap().2;
            tab.load_state = TabLoadState::Loaded;
            tab.last_active_at = Some(old);
        }
        // Tab is in PiP and muted (inaudible) -> must STILL be protected from auto-unload!
        state.set_tab_in_pip(t_pip, true);
        state.set_tab_muted(t_pip, true);
        state.set_tab_audible(t_pip, false);

        let win = state.window(w1).unwrap();
        let pip_tab = win.find_tab(t_pip).unwrap().1;
        assert_eq!(win.seconds_until_sleep(&state.settings, pip_tab, now), None);

        let unloaded = state.collect_tabs_to_auto_unload(now);
        assert_eq!(unloaded, vec![(w1, t_idle)]);
        assert_eq!(
            state.find_tab(t_pip).unwrap().2.load_state,
            TabLoadState::Loaded
        );
        assert!(state.find_tab(t_pip).unwrap().2.in_pip);
    }
}
