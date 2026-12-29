//! Native Rust Ad & Tracker Blocker powered by Brave's `adblock` crate
//! (EasyList / EasyPrivacy / uBlock Filters + Quick Fixes / Liste FR) with:
//! 1. Network-layer blocking via WebView2 `ICoreWebView2::add_WebResourceRequested`.
//! 2. Domain-specific Cosmetic CSS filtering via `Engine::url_cosmetic_resources`.
//! 3. Document-start YouTube native video ad pruner (`ytInitialPlayerResponse`,
//!    `ytInitialData`, `/youtubei/v1/player`, `/youtubei/v1/ad_break`, `JSON.parse`,
//!    SSAI `.ad-showing` auto-skip & anti-adblock dialog dismissal).
//!
//! Design invariants:
//! - Zero MV3 extension overhead, single shared `Arc<Engine>` across all tabs.
//! - Zero network requests at startup (built-in baselines + FlatBuffers `engine.dat` cache).
//! - Background HTTPS updates use `ureq` with `TlsProvider::NativeTls` + `RootCerts::PlatformVerifier`
//!   and never run before first window focus or in headless test mode.

use crate::site_info::normalize_site_domain;
use crate::state::normalize_domain_pattern;
use adblock::lists::{FilterFormat, FilterSet, ParseOptions, RuleTypes};
use adblock::request::Request as AdblockRequest;
use adblock::Engine;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use wry::WebView;

const ADBLOCK_ENGINE_SCHEMA_VERSION: u32 = 3;
const MAX_LIST_DOWNLOAD_BYTES: u64 = 16 * 1024 * 1024;
const MAX_RECENT_BLOCKED_PER_TAB: usize = 30;
const MAX_COSMETIC_SELECTORS_PER_PAGE: usize = 3000;
pub const ADBLOCK_AUTO_UPDATE_INTERVAL_SECS: u64 = 24 * 3600;

/// Supported built-in filter list subscriptions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterListId {
    EasyList,
    EasyPrivacy,
    UblockFilters,
    ListeFr,
}

impl FilterListId {
    pub const ALL: &'static [FilterListId] = &[
        FilterListId::EasyList,
        FilterListId::EasyPrivacy,
        FilterListId::UblockFilters,
        FilterListId::ListeFr,
    ];

    pub fn key(self) -> &'static str {
        match self {
            FilterListId::EasyList => "easylist",
            FilterListId::EasyPrivacy => "easyprivacy",
            FilterListId::UblockFilters => "ublock_filters",
            FilterListId::ListeFr => "liste_fr",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FilterListId::EasyList => "EasyList",
            FilterListId::EasyPrivacy => "EasyPrivacy",
            FilterListId::UblockFilters => "uBlock Filters & Quick Fixes",
            FilterListId::ListeFr => "Liste FR",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            FilterListId::EasyList => "Publicités web, bannières, scripts et cadres publicitaires.",
            FilterListId::EasyPrivacy => "Trackers, télémétrie, analytics et pixels de suivi.",
            FilterListId::UblockFilters => {
                "Filtres uBlock Origin + correctifs rapides (YouTube, pubs vidéo, anti-adblock)."
            }
            FilterListId::ListeFr => "Publicités francophones (complément EasyList).",
        }
    }

    /// Returns groups of mirror URLs to fetch & concatenate for this subscription.
    /// Each inner slice is tried in order (primary -> fallback mirror).
    pub fn fetch_groups(self) -> &'static [&'static [&'static str]] {
        match self {
            FilterListId::EasyList => &[&["https://easylist.to/easylist/easylist.txt"]],
            FilterListId::EasyPrivacy => &[&["https://easylist.to/easylist/easyprivacy.txt"]],
            FilterListId::UblockFilters => &[
                &[
                    "https://ublockorigin.github.io/uAssets/filters/filters.txt",
                    "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters.txt",
                ],
                &[
                    "https://ublockorigin.github.io/uAssets/filters/quick-fixes.txt",
                    "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/quick-fixes.txt",
                ],
            ],
            FilterListId::ListeFr => &[&["https://easylist-downloads.adblockplus.org/liste_fr.txt"]],
        }
    }

    pub fn filename(self) -> &'static str {
        match self {
            FilterListId::EasyList => "easylist.txt",
            FilterListId::EasyPrivacy => "easyprivacy.txt",
            FilterListId::UblockFilters => "ublock_filters.txt",
            FilterListId::ListeFr => "liste_fr.txt",
        }
    }

    pub fn builtin_baseline(self) -> &'static str {
        match self {
            FilterListId::EasyList => BUILTIN_EASYLIST_BASELINE,
            FilterListId::EasyPrivacy => BUILTIN_EASYPRIVACY_BASELINE,
            FilterListId::UblockFilters => BUILTIN_UBLOCK_BASELINE,
            FilterListId::ListeFr => BUILTIN_LISTE_FR_BASELINE,
        }
    }
}

/// Curated EasyList baseline active immediately out of the box (offline or prior to first list sync).
const BUILTIN_EASYLIST_BASELINE: &str = r#"[Adblock Plus 2.0]
! Title: Chromanion EasyList Baseline
||doubleclick.net^
||googleads.g.doubleclick.net^
||static.doubleclick.net^
||ad.doubleclick.net^
||pubads.g.doubleclick.net^
||securepubads.g.doubleclick.net^
||googlesyndication.com^
||ade.googlesyndication.com^
||googleadservices.com^
||pagead2.googleadservices.com^
||adservice.google.com^
||adservice.google.fr^
||pagead2.googlesyndication.com^
||tpc.googlesyndication.com^
||fundingchoicesmessages.google.com^
||adnxs.com^
||ads.yahoo.com^
||amazon-adsystem.com^
||taboola.com^
||outbrain.com^
||criteo.com^
||criteo.net^
||pubmatic.com^
||rubiconproject.com^
||openx.net^
||casalemedia.com^
||moatads.com^
||adsrvr.org^
||smartadserver.com^
||teads.tv^
||mgid.com^
||revcontent.com^
||popads.net^
||popcash.net^
||propellerads.com^
||adroll.com^
||media.net^
||serving-sys.com^
||2mdn.net^
||s0.2mdn.net^
||adform.net^
||adcolony.com^
||applovin.com^
||unityads.unity3d.com^
||advertising.com^
||bidswitch.net^
||sharethrough.com^
||triplelift.com^
||indexww.com^
||33across.com^
||lijit.com^
||yieldmo.com^
||zemanta.com^
||adblade.com^
||adsterra.com^
||exoclick.com^
||juicyads.com^
||trafficjunky.net^
||carbonads.net^
||buysellads.com^
||flashtalking.com^
||innovid.com^
||sizmek.com^
||spotxchange.com^
||springserve.com^
||imasdk.googleapis.com^
/pagead/js/adsbygoogle.js
/pagead/adview
/ads/banner
/adserver/
/adscripts/
-advertisement-
-ad-banner-
_ad_banner.
/banner_ads/
/sponsor-ads/
||ads.*^$third-party
##ins.adsbygoogle
##.adsbygoogle
"#;

/// Curated EasyPrivacy baseline active immediately out of the box (offline or prior to first list sync).
const BUILTIN_EASYPRIVACY_BASELINE: &str = r#"[Adblock Plus 2.0]
! Title: Chromanion EasyPrivacy Baseline
||google-analytics.com^
||ssl.google-analytics.com^
||www.google-analytics.com^
||analytics.google.com^
||googletagmanager.com^
||stats.g.doubleclick.net^
||connect.facebook.net/*/fbevents.js
||pixel.facebook.com^
||tr.facebook.com^
||scorecardresearch.com^
||sb.scorecardresearch.com^
||quantserve.com^
||pixel.quantserve.com^
||hotjar.com^
||static.hotjar.com^
||script.hotjar.com^
||mixpanel.com^
||api-js.mixpanel.com^
||cdn.mxpnl.com^
||api.segment.io^
||cdn.segment.com^
||amplitude.com^
||api.amplitude.com^
||cdn.amplitude.com^
||clarity.ms^
||bat.bing.com^
||analytics.tiktok.com^
||ct.pinterest.com^
||px.ads.linkedin.com^
||snap.licdn.com^
||analytics.twitter.com^
||static.ads-twitter.com^
||t.co/i/adsct
||newrelic.com^
||js-agent.newrelic.com^
||bam.nr-data.net^
||fullstory.com^
||edge.fullstory.com^
||mouseflow.com^
||crazyegg.com^
||chartbeat.net^
||static.chartbeat.com^
||omtrdc.net^
||2o7.net^
||demdex.net^
||krxd.net^
||bluekai.com^
||exelator.com^
||matomo.cloud^
||plausible.io/api/event
||heapanalytics.com^
||kissmetrics.com^
||parsely.com^
||p1.parsely.com^
||branch.io^
||app.link/
||adjust.com^
||appsflyer.com^
||kochava.com^
||singular.net^
||onesignal.com/sdks/
||optimizely.com^
||logx.optimizely.com^
||events.data.microsoft.com^
||browser.events.data.msn.com^
||telemetry.mozilla.org^
||play.google.com/log^
/tracking/pixel
/telemetry/collect
/analytics/beacon
/beacon/track
"#;

/// Curated uBlock Origin baseline targeting YouTube ad beacons & slots WITHOUT breaking
/// YouTube PoToken (`jnn-pa.googleapis.com`) or `googlevideo.com` video playback streams.
const BUILTIN_UBLOCK_BASELINE: &str = r#"[Adblock Plus 2.0]
! Title: Chromanion uBlock & YouTube Baseline
! Always allow YouTube BotGuard / PoToken attestation required for video playback
@@||jnn-pa.googleapis.com^
||youtube.com/api/stats/ads^
||youtube.com/pagead/^
||youtube.com/ptracking^
||youtube.com/get_midroll_info^
||youtube.com/youtubei/v1/player/ad_break^
||m.youtube.com/api/stats/ads^
||m.youtube.com/pagead/^
||m.youtube.com/ptracking^
||youtube-nocookie.com/api/stats/ads^
||youtube-nocookie.com/pagead/^
||googlevideo.com/ptracking^
youtube.com##ytd-ad-slot-renderer
youtube.com##ytd-in-feed-ad-layout-renderer
youtube.com##ytd-banner-promo-renderer
youtube.com##ytd-statement-banner-renderer
youtube.com##ytd-promoted-sparkles-web-renderer
youtube.com##ytd-promoted-sparkles-text-search-renderer
youtube.com##ytd-promoted-video-renderer
youtube.com##ytd-display-ad-renderer
youtube.com##ytd-companion-slot-renderer
youtube.com##ytd-action-companion-ad-renderer
youtube.com##ytd-merch-shelf-renderer
youtube.com###masthead-ad
youtube.com###player-ads
youtube.com##.ytp-ad-module
youtube.com##.ytp-ad-overlay-container
youtube.com##.ytp-ad-text-overlay
youtube.com##.video-ads
youtube.com##ad-slot-renderer
youtube.com##ytm-promoted-sparkles-web-renderer
"#;

/// Curated French ads baseline when Liste FR is enabled before first list download.
const BUILTIN_LISTE_FR_BASELINE: &str = r#"[Adblock Plus 2.0]
! Title: Chromanion Liste FR Baseline
||regie.lemonde.fr^
||pub.lefigaro.fr^
||ads.leboncoin.fr^
||smart.leparisien.fr^
||ad.20minutes.fr^
||pub.20minutes.fr^
||static.criteo.net^
||gum.criteo.com^
||sdk.privacy-center.org^
||cdn.privacy-mgmt.com^
||cmp.quantcast.com^
||choice.quantcast.com^
||tag.aticdn.net^
||logs.xiti.com^
||xiti.com^
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdblockConfig {
    pub enabled: bool,
    pub easylist: bool,
    pub easyprivacy: bool,
    pub ublock_filters: bool,
    pub liste_fr: bool,
}

impl Default for AdblockConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            easylist: true,
            easyprivacy: true,
            ublock_filters: true,
            liste_fr: false,
        }
    }
}

impl AdblockConfig {
    pub fn is_list_enabled(&self, id: FilterListId) -> bool {
        match id {
            FilterListId::EasyList => self.easylist,
            FilterListId::EasyPrivacy => self.easyprivacy,
            FilterListId::UblockFilters => self.ublock_filters,
            FilterListId::ListeFr => self.liste_fr,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FilterListMeta {
    #[serde(default)]
    pub downloaded: bool,
    #[serde(default)]
    pub rule_count: usize,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AdblockMeta {
    #[serde(default)]
    pub easylist: FilterListMeta,
    #[serde(default)]
    pub easyprivacy: FilterListMeta,
    #[serde(default)]
    pub ublock_filters: FilterListMeta,
    #[serde(default)]
    pub liste_fr: FilterListMeta,
    #[serde(default)]
    pub total_blocked_lifetime: u64,
    #[serde(default)]
    pub last_update_attempt: u64,
}

impl AdblockMeta {
    pub fn list_meta(&self, id: FilterListId) -> &FilterListMeta {
        match id {
            FilterListId::EasyList => &self.easylist,
            FilterListId::EasyPrivacy => &self.easyprivacy,
            FilterListId::UblockFilters => &self.ublock_filters,
            FilterListId::ListeFr => &self.liste_fr,
        }
    }

    pub fn list_meta_mut(&mut self, id: FilterListId) -> &mut FilterListMeta {
        match id {
            FilterListId::EasyList => &mut self.easylist,
            FilterListId::EasyPrivacy => &mut self.easyprivacy,
            FilterListId::UblockFilters => &mut self.ublock_filters,
            FilterListId::ListeFr => &mut self.liste_fr,
        }
    }

    pub fn latest_update_ts(&self) -> u64 {
        self.easylist
            .updated_at
            .max(self.easyprivacy.updated_at)
            .max(self.ublock_filters.updated_at)
            .max(self.liste_fr.updated_at)
    }

    pub fn load(adblock_dir: &Path) -> Self {
        let path = adblock_dir.join("meta.json");
        fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, adblock_dir: &Path) -> std::io::Result<()> {
        fs::create_dir_all(adblock_dir)?;
        let path = adblock_dir.join("meta.json");
        let tmp = adblock_dir.join("meta.json.tmp");
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(&tmp, json)?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockedRequestEntry {
    pub url: String,
    pub host: String,
    pub resource_type: String,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Default)]
struct TabAdblockState {
    blocked_count: u64,
    current_url: String,
    recent: VecDeque<BlockedRequestEntry>,
}

/// UI summary of one filter list for `chromanion://settings#privacy`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiAdblockListStatus {
    pub id: FilterListId,
    pub label: String,
    pub description: String,
    pub enabled: bool,
    pub downloaded: bool,
    pub rule_count: usize,
    pub updated_at: u64,
    pub last_error: Option<String>,
}

/// UI snapshot of global adblocker status (`UiSnapshot.adblock`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiAdblockStatus {
    pub enabled: bool,
    pub active_rule_count: usize,
    pub using_downloaded_lists: bool,
    pub total_blocked_session: u64,
    pub total_blocked_lifetime: u64,
    pub updating: bool,
    pub last_updated_at: u64,
    pub status_message: Option<String>,
    pub lists: Vec<UiAdblockListStatus>,
}

/// Per-site adblock summary embedded in `SiteInspectorSnapshot`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SiteAdblockInfo {
    pub global_enabled: bool,
    pub domain_whitelisted: bool,
    pub matched_whitelist_entry: Option<String>,
    pub blocked_count: u64,
    pub total_blocked_lifetime: u64,
    pub recent_blocked: Vec<BlockedRequestEntry>,
}

/// Result of a background filter-list update or local rebuild.
pub struct AdblockEngineBuildResult {
    pub engine: Arc<Engine>,
    pub meta: AdblockMeta,
    pub active_rule_count: usize,
    pub using_downloaded_lists: bool,
    pub summary: String,
    pub downloaded_any: bool,
}

impl std::fmt::Debug for AdblockEngineBuildResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdblockEngineBuildResult")
            .field("active_rule_count", &self.active_rule_count)
            .field("using_downloaded_lists", &self.using_downloaded_lists)
            .field("summary", &self.summary)
            .field("downloaded_any", &self.downloaded_any)
            .finish()
    }
}

/// Shared, thread-safe adblock runtime accessed by WebView2 `WebResourceRequested` callbacks
/// and the main browser event loop.
pub struct AdblockRuntime {
    adblock_dir: PathBuf,
    enabled: AtomicBool,
    config: RwLock<AdblockConfig>,
    engine: RwLock<Arc<Engine>>,
    whitelisted_domains: RwLock<Vec<String>>,
    tab_stats: RwLock<HashMap<u64, TabAdblockState>>,
    total_blocked_session: AtomicU64,
    total_blocked_lifetime: AtomicU64,
    active_rule_count: AtomicUsize,
    using_downloaded_lists: AtomicBool,
    meta: RwLock<AdblockMeta>,
    notify_pending: AtomicBool,
}

impl AdblockRuntime {
    /// Initializes the native adblocker synchronously from disk cache (`engine.dat`) or
    /// cached `.txt` lists / built-in baselines. Performs ZERO network I/O.
    pub fn initialize(
        data_dir: &Path,
        config: AdblockConfig,
        whitelisted_domains: &[String],
    ) -> Arc<Self> {
        let adblock_dir = data_dir.join("adblock");
        let mut meta = AdblockMeta::load(&adblock_dir);
        let (engine, active_rule_count, using_downloaded) =
            load_or_build_engine(&adblock_dir, config, &mut meta, false);
        let lifetime = meta.total_blocked_lifetime;
        let clean_wl = normalize_whitelist_domains(whitelisted_domains);

        Arc::new(Self {
            adblock_dir,
            enabled: AtomicBool::new(config.enabled),
            config: RwLock::new(config),
            engine: RwLock::new(Arc::new(engine)),
            whitelisted_domains: RwLock::new(clean_wl),
            tab_stats: RwLock::new(HashMap::new()),
            total_blocked_session: AtomicU64::new(0),
            total_blocked_lifetime: AtomicU64::new(lifetime),
            active_rule_count: AtomicUsize::new(active_rule_count),
            using_downloaded_lists: AtomicBool::new(using_downloaded),
            meta: RwLock::new(meta),
            notify_pending: AtomicBool::new(false),
        })
    }

    pub fn adblock_dir(&self) -> &Path {
        &self.adblock_dir
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn config(&self) -> AdblockConfig {
        self.config.read().map(|g| *g).unwrap_or_default()
    }

    pub fn whitelisted_domains_snapshot(&self) -> Vec<String> {
        self.whitelisted_domains
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
        if let Ok(mut cfg) = self.config.write() {
            cfg.enabled = enabled;
        }
    }

    pub fn set_config(&self, config: AdblockConfig) -> bool {
        self.enabled.store(config.enabled, Ordering::Relaxed);
        if let Ok(mut guard) = self.config.write() {
            let changed = guard.easylist != config.easylist
                || guard.easyprivacy != config.easyprivacy
                || guard.ublock_filters != config.ublock_filters
                || guard.liste_fr != config.liste_fr;
            *guard = config;
            changed
        } else {
            false
        }
    }

    pub fn set_whitelisted_domains(&self, domains: &[String]) {
        let clean = normalize_whitelist_domains(domains);
        if let Ok(mut guard) = self.whitelisted_domains.write() {
            *guard = clean;
        }
    }

    /// Returns the matching whitelist entry if `url_or_host` is covered by the domain whitelist.
    pub fn matched_whitelist_entry(&self, url_or_host: &str) -> Option<String> {
        let host = normalize_domain_pattern(url_or_host)
            .or_else(|| normalize_site_domain(url_or_host))?;
        let guard = self.whitelisted_domains.read().ok()?;
        find_matching_whitelist_domain(&host, &guard).map(str::to_string)
    }

    pub fn is_url_whitelisted(&self, url_or_host: &str) -> bool {
        self.matched_whitelist_entry(url_or_host).is_some()
    }

    /// Hot-swaps the compiled filter engine and metadata after a background build/update.
    pub fn apply_built_engine(&self, result: AdblockEngineBuildResult) {
        if let Ok(mut eng) = self.engine.write() {
            *eng = result.engine;
        }
        self.active_rule_count
            .store(result.active_rule_count, Ordering::Relaxed);
        self.using_downloaded_lists
            .store(result.using_downloaded_lists, Ordering::Relaxed);
        if let Ok(mut m) = self.meta.write() {
            let cur_lifetime = self.total_blocked_lifetime.load(Ordering::Relaxed);
            let mut next_meta = result.meta;
            next_meta.total_blocked_lifetime = next_meta.total_blocked_lifetime.max(cur_lifetime);
            *m = next_meta;
            let _ = m.save(&self.adblock_dir);
        }
    }

    /// Persists the latest lifetime blocked counter to `meta.json`.
    pub fn flush_meta(&self) {
        let lifetime = self.total_blocked_lifetime.load(Ordering::Relaxed);
        if let Ok(mut m) = self.meta.write() {
            if m.total_blocked_lifetime != lifetime {
                m.total_blocked_lifetime = lifetime;
                let _ = m.save(&self.adblock_dir);
            }
        }
    }

    /// Evaluates whether a network request should be blocked.
    /// Does NOT mutate stats (use `record_blocked` when actually blocking).
    pub fn should_block_request(
        &self,
        request_url: &str,
        source_url: &str,
        resource_type: &str,
        method: &str,
    ) -> bool {
        if !self.is_enabled() {
            return false;
        }
        if is_exempt_internal_url(request_url) || is_exempt_internal_url(source_url) {
            return false;
        }
        if self.is_url_whitelisted(source_url) {
            return false;
        }
        let Ok(req) = AdblockRequest::new(request_url, source_url, resource_type, method) else {
            return false;
        };
        let engine = match self.engine.read() {
            Ok(guard) => Arc::clone(&guard),
            Err(_) => return false,
        };
        engine.check_network_request(&req).should_block()
    }

    /// Returns a compact domain-specific CSS hiding stylesheet from the compiled filter engine
    /// (`Engine::url_cosmetic_resources`), or `None` when adblock is disabled, the URL is internal
    /// or whitelisted, or no cosmetic hiding rules apply.
    pub fn cosmetic_css_for_url(&self, url: &str) -> Option<String> {
        if !self.is_enabled() || is_exempt_internal_url(url) || self.is_url_whitelisted(url) {
            return None;
        }
        let lower = url.trim().to_ascii_lowercase();
        if !(lower.starts_with("https://") || lower.starts_with("http://")) {
            return None;
        }
        let engine = self.engine.read().ok().map(|g| Arc::clone(&g))?;
        let res = engine.url_cosmetic_resources(url);
        if res.hide_selectors.is_empty() {
            return None;
        }
        let mut selectors: Vec<&str> = res
            .hide_selectors
            .iter()
            .map(String::as_str)
            .filter(|s| {
                let t = s.trim();
                !t.is_empty() && t.len() <= 300 && !t.contains('{') && !t.contains('}')
            })
            .take(MAX_COSMETIC_SELECTORS_PER_PAGE)
            .collect();
        if selectors.is_empty() {
            return None;
        }
        selectors.sort_unstable();
        let mut css = String::with_capacity(selectors.len() * 24);
        for chunk in selectors.chunks(64) {
            css.push_str(&chunk.join(","));
            css.push_str("{display:none!important;}\n");
        }
        Some(css)
    }

    /// Records a blocked network request for `tab_id`. Returns `true` if the caller should send
    /// a coalesced UI update notification.
    pub fn record_blocked(
        &self,
        tab_id: u64,
        request_url: &str,
        resource_type: &str,
    ) -> bool {
        self.record_blocked_batch(tab_id, request_url, None, resource_type, 1)
    }

    /// Records one or more ads neutralized by a native document-start scriptlet (e.g. YouTube
    /// `ytInitialPlayerResponse` / `/youtubei/v1/player` video ad pruning or SSAI ad skip).
    pub fn record_scriptlet_blocked(
        &self,
        tab_id: u64,
        host: &str,
        kind: &str,
        count: u64,
    ) -> bool {
        let safe_count = count.clamp(1, 32);
        let clean_host = normalize_site_domain(host)
            .unwrap_or_else(|| host.trim().chars().take(60).collect());
        let label_url = format!("https://{clean_host}/#{kind}");
        self.record_blocked_batch(tab_id, &label_url, Some(clean_host), kind, safe_count)
    }

    fn record_blocked_batch(
        &self,
        tab_id: u64,
        request_url: &str,
        host_override: Option<String>,
        resource_type: &str,
        count: u64,
    ) -> bool {
        self.total_blocked_session
            .fetch_add(count, Ordering::Relaxed);
        self.total_blocked_lifetime
            .fetch_add(count, Ordering::Relaxed);

        let host = host_override.unwrap_or_else(|| extract_host_display(request_url));
        let entry = BlockedRequestEntry {
            url: request_url.chars().take(240).collect(),
            host,
            resource_type: resource_type.chars().take(24).collect(),
            timestamp: unix_now_secs(),
        };

        if let Ok(mut map) = self.tab_stats.write() {
            let st = map.entry(tab_id).or_default();
            st.blocked_count = st.blocked_count.saturating_add(count);
            st.recent.push_front(entry);
            while st.recent.len() > MAX_RECENT_BLOCKED_PER_TAB {
                st.recent.pop_back();
            }
        }

        // Coalesce UI notifications during bursts of blocked subresources.
        self.notify_pending
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
    }

    /// Clears the pending notification latch when the main loop processes `UserEvent::AdblockBlocked`.
    pub fn take_notify_pending(&self) {
        self.notify_pending.store(false, Ordering::Release);
    }

    /// Updates the current top-level URL tracked for `tab_id`.
    pub fn set_tab_url(&self, tab_id: u64, url: &str) {
        if let Ok(mut map) = self.tab_stats.write() {
            let st = map.entry(tab_id).or_default();
            st.current_url = url.to_string();
        }
    }

    pub fn tab_current_url(&self, tab_id: u64) -> Option<String> {
        self.tab_stats
            .read()
            .ok()
            .and_then(|map| map.get(&tab_id).map(|s| s.current_url.clone()))
            .filter(|u| !u.is_empty())
    }

    /// Resets per-tab blocked stats (called on top-level navigation or reload).
    pub fn reset_tab_stats(&self, tab_id: u64, next_url: Option<&str>) {
        if let Ok(mut map) = self.tab_stats.write() {
            let st = map.entry(tab_id).or_default();
            st.blocked_count = 0;
            st.recent.clear();
            if let Some(u) = next_url {
                st.current_url = u.to_string();
            }
        }
    }

    /// Removes per-tab stats completely (called when a tab is closed or unloaded).
    pub fn remove_tab_stats(&self, tab_id: u64) {
        if let Ok(mut map) = self.tab_stats.write() {
            map.remove(&tab_id);
        }
    }

    #[cfg(test)]
    pub fn tab_blocked_count(&self, tab_id: u64) -> u64 {
        self.tab_stats
            .read()
            .ok()
            .and_then(|map| map.get(&tab_id).map(|s| s.blocked_count))
            .unwrap_or(0)
    }

    pub fn tab_blocked_counts_snapshot(&self) -> HashMap<u64, u64> {
        self.tab_stats
            .read()
            .map(|map| {
                map.iter()
                    .filter(|(_, s)| s.blocked_count > 0)
                    .map(|(&tid, s)| (tid, s.blocked_count))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn site_info_for_tab(&self, tab_id: u64, url: &str) -> SiteAdblockInfo {
        let matched_entry = self.matched_whitelist_entry(url);
        let (blocked_count, recent_blocked) = self
            .tab_stats
            .read()
            .ok()
            .and_then(|map| {
                map.get(&tab_id)
                    .map(|s| (s.blocked_count, s.recent.iter().cloned().collect()))
            })
            .unwrap_or((0, Vec::new()));

        SiteAdblockInfo {
            global_enabled: self.is_enabled(),
            domain_whitelisted: matched_entry.is_some(),
            matched_whitelist_entry: matched_entry,
            blocked_count,
            total_blocked_lifetime: self.total_blocked_lifetime.load(Ordering::Relaxed),
            recent_blocked,
        }
    }

    pub fn ui_status(&self, updating: bool, status_message: Option<&str>) -> UiAdblockStatus {
        let cfg = self.config();
        let meta = self.meta.read().map(|g| g.clone()).unwrap_or_default();
        let lists = FilterListId::ALL
            .iter()
            .map(|&id| {
                let lm = meta.list_meta(id);
                let enabled = cfg.is_list_enabled(id);
                let rule_count = if lm.downloaded && lm.rule_count > 0 {
                    lm.rule_count
                } else {
                    count_filter_rules(id.builtin_baseline())
                };
                UiAdblockListStatus {
                    id,
                    label: id.label().to_string(),
                    description: id.description().to_string(),
                    enabled,
                    downloaded: lm.downloaded,
                    rule_count,
                    updated_at: lm.updated_at,
                    last_error: lm.last_error.clone(),
                }
            })
            .collect();

        UiAdblockStatus {
            enabled: cfg.enabled,
            active_rule_count: self.active_rule_count.load(Ordering::Relaxed),
            using_downloaded_lists: self.using_downloaded_lists.load(Ordering::Relaxed),
            total_blocked_session: self.total_blocked_session.load(Ordering::Relaxed),
            total_blocked_lifetime: self.total_blocked_lifetime.load(Ordering::Relaxed),
            updating,
            last_updated_at: meta.latest_update_ts(),
            status_message: status_message.map(str::to_string),
            lists,
        }
    }

    /// Returns `true` when at least one enabled list has never been downloaded or is older
    /// than `ADBLOCK_AUTO_UPDATE_INTERVAL_SECS`.
    pub fn needs_auto_update(&self) -> bool {
        let cfg = self.config();
        if !cfg.enabled {
            return false;
        }
        let Ok(meta) = self.meta.read() else {
            return false;
        };
        let now = unix_now_secs();
        let recently_attempted = now.saturating_sub(meta.last_update_attempt) < 3600;
        for &id in FilterListId::ALL {
            if !cfg.is_list_enabled(id) {
                continue;
            }
            let lm = meta.list_meta(id);
            // Newly enabled list that has never been tried yet should sync immediately even if
            // other lists were updated within the last hour.
            if !lm.downloaded && lm.last_error.is_none() {
                return true;
            }
            if !recently_attempted
                && (!lm.downloaded
                    || now.saturating_sub(lm.updated_at) >= ADBLOCK_AUTO_UPDATE_INTERVAL_SECS)
            {
                return true;
            }
        }
        false
    }
}

/// Builds the document-start initialization script injected on every content tab.
/// Runs synchronously BEFORE page `<script>` tags so YouTube's `ytInitialPlayerResponse`,
/// `ytInitialData`, `fetch`, `XMLHttpRequest`, and `JSON.parse` ad pods are stripped cleanly
/// at millisecond 0 (like Brave Shields / uBlock Origin), while touching ZERO non-YouTube pages.
pub fn build_adblock_document_init_script(
    enabled: bool,
    whitelisted_domains: &[String],
) -> String {
    let cfg_json = serde_json::json!({
        "enabled": enabled,
        "whitelist": normalize_whitelist_domains(whitelisted_domains),
    });
    format!(
        "window.__chromanionAdblockCfg = {cfg_json};\n{YOUTUBE_ADBLOCK_INIT_SCRIPT}"
    )
}

/// Builds a lightweight document-start override script that updates `window.__chromanionAdblockCfg`
/// on already-open tabs whenever the user toggles adblock or changes the domain whitelist.
pub fn build_adblock_cfg_update_script(enabled: bool, whitelisted_domains: &[String]) -> String {
    let cfg_json = serde_json::json!({
        "enabled": enabled,
        "whitelist": normalize_whitelist_domains(whitelisted_domains),
    });
    format!(
        "window.__chromanionAdblockCfg = {cfg_json};\nif (typeof window.__chromanionAdblockSyncStyle === 'function') {{ window.__chromanionAdblockSyncStyle(); }}"
    )
}

/// Document-start YouTube native video ad pruner (Brave Shields / uBlock stealth architecture).
/// - Completely inert on non-YouTube hosts.
/// - Uses `Proxy` + `Function.prototype.toString` masking so all hooked APIs return authentic
///   `[native code]` signatures (invisible to YouTube BotGuard / PoToken integrity checks).
/// - Leaves `window.fetch`, `XMLHttpRequest`, `Promise.prototype.then`, `JSON.stringify`, and
///   `ytcfg` 100% untouched — hooks ONLY `JSON.parse`, `Response.prototype.json`, `setTimeout(17000)`,
///   and a self-cleaning one-shot `ytInitialPlayerResponse` data trap on watch/shorts/embed pages.
const YOUTUBE_ADBLOCK_INIT_SCRIPT: &str = r##"
(() => {
  if (window.__chromanionAdblockYtInstalled) return;
  window.__chromanionAdblockYtInstalled = true;

  const host = (location && location.hostname ? location.hostname : "").toLowerCase();
  const isYoutube =
    host === "youtube.com" ||
    host.endsWith(".youtube.com") ||
    host === "youtube-nocookie.com" ||
    host.endsWith(".youtube-nocookie.com");
  if (!isYoutube) return;

  function computeActive() {
    const cfg = window.__chromanionAdblockCfg;
    if (!cfg || cfg.enabled === false) return false;
    const wl = Array.isArray(cfg.whitelist) ? cfg.whitelist : [];
    for (let i = 0; i < wl.length; i++) {
      const p = String(wl[i] || "").toLowerCase();
      if (!p) continue;
      if (host === p || (host.length > p.length && host.endsWith("." + p))) {
        return false;
      }
    }
    return true;
  }

  let activeFlag = computeActive();

  // Stealth Proxy wrapper preserving authentic `[native code]` toString() signatures
  const origFnToString = Function.prototype.toString;
  const nativeToStringMap = new WeakMap();
  try {
    const toStringProxy = new Proxy(origFnToString, {
      apply(target, thisArg, args) {
        if (thisArg && nativeToStringMap.has(thisArg)) {
          return nativeToStringMap.get(thisArg);
        }
        return Reflect.apply(target, thisArg, args);
      },
    });
    nativeToStringMap.set(toStringProxy, origFnToString.call(origFnToString));
    Function.prototype.toString = toStringProxy;
  } catch (_) {}

  function stealthWrap(origFn, applyTrap) {
    const proxy = new Proxy(origFn, { apply: applyTrap });
    try {
      nativeToStringMap.set(proxy, origFnToString.call(origFn));
    } catch (_) {}
    return proxy;
  }

  let lastReportTs = 0;
  function reportBlocked(kind, count) {
    const n = Math.max(1, Math.min(32, Number(count) || 1));
    const now = Date.now();
    if ((kind === "video-ad-skip" || kind === "anti-delay") && now - lastReportTs < 1500) return;
    lastReportTs = now;
    const msg = JSON.stringify({
      cmd: "adblock_scriptlet_blocked",
      host: host || "youtube.com",
      kind: String(kind || "video-ad"),
      count: n,
    });
    try {
      if (window.ipc && typeof window.ipc.postMessage === "function") {
        window.ipc.postMessage(msg);
      } else if (window.chrome && window.chrome.webview && typeof window.chrome.webview.postMessage === "function") {
        window.chrome.webview.postMessage(msg);
      }
    } catch (_) {}
  }

  // 1. Synchronous document-start cosmetic CSS for YouTube ad slots & banners (0 ms native C++ hiding)
  const YT_AD_CSS = [
    "ytd-ad-slot-renderer",
    "ytd-in-feed-ad-layout-renderer",
    "ytd-banner-promo-renderer",
    "ytd-statement-banner-renderer",
    "ytd-promoted-sparkles-web-renderer",
    "ytd-promoted-sparkles-text-search-renderer",
    "ytd-promoted-video-renderer",
    "ytd-display-ad-renderer",
    "ytd-companion-slot-renderer",
    "ytd-action-companion-ad-renderer",
    "ytd-video-masthead-ad-v3-renderer",
    "ytd-primetime-promo-renderer",
    "ytm-promoted-sparkles-web-renderer",
    "ad-slot-renderer",
    "#masthead-ad",
    "#player-ads",
    ".ytp-ad-module",
    ".ytp-ad-overlay-container",
    ".ytp-ad-text-overlay",
    ".ytp-ad-player-overlay-instream-info",
    ".video-ads",
    "tp-yt-paper-dialog:has(ytd-enforcement-message-view-model)",
    "ytd-popup-container:has(ytd-enforcement-message-view-model)"
  ].join(",") + "{display:none!important;}";

  function syncEarlyStyle() {
    activeFlag = computeActive();
    const id = "__chromanion-adblock-yt-style";
    const existing = document.getElementById(id);
    if (!activeFlag) {
      if (existing) existing.remove();
      return;
    }
    if (!existing) {
      const target = document.head || document.documentElement;
      if (target) {
        const st = document.createElement("style");
        st.id = id;
        st.textContent = YT_AD_CSS;
        target.appendChild(st);
      }
    }
  }
  window.__chromanionAdblockSyncStyle = syncEarlyStyle;

  if (document.documentElement) {
    syncEarlyStyle();
  } else {
    document.addEventListener("readystatechange", syncEarlyStyle, { once: true });
  }
  document.addEventListener("DOMContentLoaded", syncEarlyStyle, { once: true });

  // 2. Ultra-fast O(1) player ad-pod pruner (handles single responses, get_watch arrays & resolve_url prefetch)
  function prunePlayerObject(obj) {
    if (!obj || typeof obj !== "object") return 0;
    let removed = 0;

    if (Array.isArray(obj)) {
      const len = Math.min(obj.length, 8);
      for (let i = 0; i < len; i++) {
        const el = obj[i];
        if (el && typeof el === "object") {
          removed += prunePlayerObject(el);
        }
      }
      return removed;
    }

    if (Array.isArray(obj.adPlacements)) {
      if (obj.adPlacements.length > 0) removed += obj.adPlacements.length;
      delete obj.adPlacements;
    }
    if (Array.isArray(obj.playerAds)) {
      if (obj.playerAds.length > 0) removed += obj.playerAds.length;
      delete obj.playerAds;
    }
    if (Array.isArray(obj.adSlots)) {
      if (obj.adSlots.length > 0) removed += obj.adSlots.length;
      delete obj.adSlots;
    }
    if ("adBreakHeartbeatParams" in obj) {
      delete obj.adBreakHeartbeatParams;
    }
    if (
      obj.auxiliaryUi &&
      obj.auxiliaryUi.messageRenderers &&
      obj.auxiliaryUi.messageRenderers.bkaEnforcementMessageViewModel
    ) {
      delete obj.auxiliaryUi.messageRenderers.bkaEnforcementMessageViewModel;
      removed += 1;
    }
    if (obj.playerResponse && typeof obj.playerResponse === "object") {
      removed += prunePlayerObject(obj.playerResponse);
    }
    if (obj.bootstrapPlayerResponse && typeof obj.bootstrapPlayerResponse === "object") {
      removed += prunePlayerObject(obj.bootstrapPlayerResponse);
    }
    const prefetch =
      obj.endpoint &&
      obj.endpoint.watchEndpoint &&
      obj.endpoint.watchEndpoint.unserializedPrefetchData &&
      obj.endpoint.watchEndpoint.unserializedPrefetchData.playerResponse;
    if (prefetch && typeof prefetch === "object") {
      removed += prunePlayerObject(prefetch);
    }
    return removed;
  }

  // 3. Self-cleaning one-shot trap on window.ytInitialPlayerResponse (ONLY on video pages, never homepage)
  const pathname = (location && location.pathname) || "/";
  const isVideoPage =
    pathname.startsWith("/watch") ||
    pathname.startsWith("/shorts") ||
    pathname.startsWith("/embed") ||
    pathname.startsWith("/live");

  if (isVideoPage) {
    if (window.ytInitialPlayerResponse && typeof window.ytInitialPlayerResponse === "object") {
      if (activeFlag) {
        const n = prunePlayerObject(window.ytInitialPlayerResponse);
        if (n > 0) reportBlocked("video-ad", n);
      }
    } else {
      try {
        Object.defineProperty(window, "ytInitialPlayerResponse", {
          configurable: true,
          enumerable: true,
          get() { return undefined; },
          set(val) {
            if (val && typeof val === "object" && activeFlag) {
              const n = prunePlayerObject(val);
              if (n > 0) reportBlocked("video-ad", n);
            }
            // Immediately restore a genuine plain data property so no accessor remains on window
            Object.defineProperty(window, "ytInitialPlayerResponse", {
              value: val,
              writable: true,
              enumerable: true,
              configurable: true,
            });
          },
        });
      } catch (_) {}
    }
  }

  // 4. Stealth Proxy on JSON.parse (catches get_watch chunks, XHR JSON, ytplayer.config)
  try {
    JSON.parse = stealthWrap(JSON.parse, (target, thisArg, args) => {
      const res = Reflect.apply(target, thisArg, args);
      const text = args[0];
      if (
        activeFlag &&
        res &&
        typeof res === "object" &&
        typeof text === "string" &&
        text.length >= 64 &&
        (text.indexOf("adPlacements") !== -1 ||
          text.indexOf("playerAds") !== -1 ||
          text.indexOf("adSlots") !== -1)
      ) {
        const pCount = prunePlayerObject(res);
        if (pCount > 0) reportBlocked("video-ad", pCount);
      }
      return res;
    });
  } catch (_) {}

  // 5. Stealth Proxy on Response.prototype.json (leaves window.fetch & Response 100% untouched!)
  const YT_PLAYER_API_RE = /\/youtubei\/v1\/(player|get_watch|navigation\/resolve_url|reel\/reel_item_watch)(\?|$)/i;
  try {
    if (typeof Response !== "undefined" && Response.prototype && typeof Response.prototype.json === "function") {
      Response.prototype.json = stealthWrap(Response.prototype.json, (target, thisArg, args) => {
        const promise = Reflect.apply(target, thisArg, args);
        if (!activeFlag) return promise;
        const url = thisArg && typeof thisArg.url === "string" ? thisArg.url : "";
        if (url && !YT_PLAYER_API_RE.test(url)) return promise;
        return promise.then((parsed) => {
          if (activeFlag && parsed && typeof parsed === "object") {
            const pCount = prunePlayerObject(parsed);
            if (pCount > 0) reportBlocked("video-ad", pCount);
          }
          return parsed;
        });
      });
    }
  } catch (_) {}

  // 6. Stealth Proxy on setTimeout ONLY for YouTube's 17s anti-adblock timer (nano-stb)
  try {
    window.setTimeout = stealthWrap(window.setTimeout, (target, thisArg, args) => {
      if (
        activeFlag &&
        args[1] === 17000 &&
        typeof args[0] === "function" &&
        origFnToString.call(args[0]).indexOf("[native code]") !== -1
      ) {
        const nextArgs = args.slice();
        nextArgs[1] = 17;
        reportBlocked("anti-delay", 1);
        return Reflect.apply(target, thisArg, nextArgs);
      }
      return Reflect.apply(target, thisArg, args);
    });
  } catch (_) {}

  // 7. Stealth Proxy on Promise.prototype.then to neutralize YouTube's `onAbnormalityDetected` throttle
  try {
    Promise.prototype.then = stealthWrap(Promise.prototype.then, (target, thisArg, args) => {
      if (
        activeFlag &&
        typeof args[0] === "function" &&
        origFnToString.call(args[0]).indexOf("onAbnormalityDetected") !== -1
      ) {
        const nextArgs = args.slice();
        nextArgs[0] = () => {};
        return Reflect.apply(target, thisArg, nextArgs);
      }
      return Reflect.apply(target, thisArg, args);
    });
  } catch (_) {}

  // 8. Stealth Proxy on JSON.stringify + uBlock `0.00 s / 0x0` black-screen delay recovery
  // Active ONLY when YouTube holds a video in a 0.00s / 0x0 server-side ad-penalty stall!
  let fallbackTokens = [];
  let activeFallbackToken = "";
  let stickyFallbackToken = "";
  let stallTicks = 0;
  let lastStallVideoId = "";
  let baseClientUa = null;

  try {
    JSON.stringify = stealthWrap(JSON.stringify, (target, thisArg, args) => {
      const value = args[0];
      if (activeFlag && activeFallbackToken && value && typeof value === "object") {
        try {
          if (value.context && value.context.client) {
            const isWatchReq = !!(
              value.attestationRequest ||
              (value.playbackContext && value.playbackContext.contentPlaybackContext)
            );
            const graftUrl =
              (value.context.client.mainAppWebInfo && value.context.client.mainAppWebInfo.graftUrl) || "";
            const isListOrShorts =
              graftUrl.indexOf("&list=") !== -1 || graftUrl.indexOf("/shorts/") !== -1;

            if (isWatchReq && !value.captionsRequested && !value.settingItemIds && !isListOrShorts) {
              if (activeFallbackToken === "channel" && value.context.client.clientName === "WEB") {
                value.context.client.clientScreen = "CHANNEL";
              } else if (activeFallbackToken === "oaeb") {
                value.params = "oAEBogYBLg";
              } else if (activeFallbackToken === "eafg") {
                value.params = "eAFgAQ";
              }
              if (
                value.attestationRequest &&
                value.playbackContext &&
                value.playbackContext.contentPlaybackContext &&
                typeof value.playbackContext.contentPlaybackContext.referer === "string" &&
                !value.playbackContext.contentPlaybackContext.referer.endsWith("#reloadxhr")
              ) {
                value.playbackContext.contentPlaybackContext.referer += "#reloadxhr";
              }
            } else if (
              value.createCommentParams &&
              typeof value.context.client.userAgent === "string"
            ) {
              value.context.client.userAgent = value.context.client.userAgent.replace(
                /; (channel|oaeb|eafg)\b/g,
                ""
              );
            }
          }
        } catch (_) {}
      }
      return Reflect.apply(target, thisArg, args);
    });
  } catch (_) {}

  function applyClientUaToken(tok) {
    try {
      const client =
        window.ytcfg &&
        window.ytcfg.data_ &&
        window.ytcfg.data_.INNERTUBE_CONTEXT &&
        window.ytcfg.data_.INNERTUBE_CONTEXT.client;
      if (!client || typeof client.userAgent !== "string") return;
      if (baseClientUa === null) baseClientUa = client.userAgent;
      if (!tok) {
        client.userAgent = baseClientUa;
        return;
      }
      const m = baseClientUa.match(/Mozilla\/5\.0 \([^)]+/);
      client.userAgent = m ? baseClientUa.replace(m[0], m[0] + "; " + tok) : baseClientUa;
    } catch (_) {}
  }

  function resetStallRecovery() {
    const allTokens = location.pathname.startsWith("/embed/")
      ? ["channel", "eafg"]
      : ["channel", "oaeb", "eafg"];
    stallTicks = 0;
    if (stickyFallbackToken && allTokens.indexOf(stickyFallbackToken) !== -1 && !location.search.includes("&list=")) {
      activeFallbackToken = stickyFallbackToken;
      fallbackTokens = allTokens.filter((t) => t !== stickyFallbackToken);
      applyClientUaToken(activeFallbackToken);
    } else {
      activeFallbackToken = "";
      fallbackTokens = allTokens.slice();
      applyClientUaToken("");
    }
  }

  function isPremiumUser() {
    try {
      const logo =
        window.ytInitialData &&
        window.ytInitialData.topbar &&
        window.ytInitialData.topbar.desktopTopbarRenderer &&
        window.ytInitialData.topbar.desktopTopbarRenderer.logo &&
        window.ytInitialData.topbar.desktopTopbarRenderer.logo.topbarLogoRenderer &&
        window.ytInitialData.topbar.desktopTopbarRenderer.logo.topbarLogoRenderer.iconImage &&
        window.ytInitialData.topbar.desktopTopbarRenderer.logo.topbarLogoRenderer.iconImage.iconType;
      if (logo === "YOUTUBE_PREMIUM_LOGO") return true;
      const mh = document.getElementById("masthead");
      if (mh && mh.getAttribute("logo-type") === "YOUTUBE_PREMIUM_LOGO") return true;
    } catch (_) {}
    return false;
  }

  function checkVideoStallRecovery() {
    if (!activeFlag || isPremiumUser()) return;
    if (!(location.href.includes("/watch?") || location.href.includes("/embed/"))) return;
    const player = observedPlayer || document.getElementById("movie_player");
    if (!player || typeof player.getPlayerResponse !== "function") return;
    try {
      const video = player.querySelector("video.html5-main-video") || player.querySelector("video");
      // Once the video is already playing smoothly, skip all checks (zero overhead)
      if (video && video.readyState >= 3 && video.currentTime > 0.25 && !video.paused) {
        stallTicks = 0;
        return;
      }

      const resp = player.getPlayerResponse();
      const videoId = resp && resp.videoDetails && resp.videoDetails.videoId;
      if (!videoId) return;
      if (videoId !== lastStallVideoId) {
        lastStallVideoId = videoId;
        resetStallRecovery();
      }

      const stats = player.getStatsForNerds && player.getStatsForNerds();
      const stateObj = player.getPlayerStateObject && player.getPlayerStateObject();
      const isBuffering = !!(stateObj && stateObj.isBuffering);
      const isZeroStall =
        isBuffering &&
        stats &&
        stats.buffer_health_seconds === "0.00 s" &&
        stats.resolution === "0x0";

      const isUnplayableAdblock =
        resp &&
        resp.playabilityStatus &&
        resp.playabilityStatus.status === "UNPLAYABLE" &&
        resp.playabilityStatus.errorScreen &&
        JSON.stringify(resp.playabilityStatus.errorScreen).indexOf("support.google.com/youtube/answer/3037019") !== -1;

      if (isZeroStall || isUnplayableAdblock) {
        stallTicks += isUnplayableAdblock ? 2 : 1;
        if (stallTicks >= 2 && fallbackTokens.length > 0 && typeof player.loadVideoById === "function") {
          activeFallbackToken = fallbackTokens.shift();
          stickyFallbackToken = activeFallbackToken;
          stallTicks = 0;
          applyClientUaToken(activeFallbackToken);
          const watchFlexy = document.querySelector("ytd-watch-flexy[player-unavailable]");
          if (watchFlexy) {
            try { watchFlexy.removeAttribute("player-unavailable"); } catch (_) {}
          }
          const sp = new URLSearchParams(location.search);
          const startSecs =
            (resp.playerConfig && resp.playerConfig.playbackStartConfig && resp.playerConfig.playbackStartConfig.startSeconds) ||
            parseInt(sp.get("t") || "0", 10) ||
            0;
          reportBlocked("anti-delay", 1);
          player.loadVideoById(videoId, startSecs);
        }
      } else {
        stallTicks = 0;
      }
    } catch (_) {}
  }

  // 9. Lightweight single-element #movie_player class observer (SSAI fallback + enforcement dialog)
  let savedPlayerState = null;
  let observedPlayer = null;
  let playerObserver = null;

  function checkPlayerAd(player) {
    if (!player || !activeFlag) return;
    const video = player.querySelector("video.html5-main-video") || player.querySelector("video");
    if (!video) return;

    const isClassAd =
      player.classList.contains("ad-showing") || player.classList.contains("ad-interrupting");
    const isSsapAd = (() => {
      try {
        const dbg = player.getStatsForNerds && player.getStatsForNerds();
        return !!(dbg && typeof dbg.debug_info === "string" && dbg.debug_info.startsWith("SSAP, AD"));
      } catch (_) {
        return false;
      }
    })();

    const adShowing = isClassAd || isSsapAd;
    if (adShowing && video.readyState >= 2) {
      if (!savedPlayerState) {
        savedPlayerState = {
          muted: video.muted,
          playbackRate: video.playbackRate || 1,
        };
      }
      video.muted = true;
      if (Number.isFinite(video.duration) && video.duration > 0.5 && video.currentTime < video.duration - 0.15) {
        try {
          if (typeof player.seekTo === "function" && isSsapAd) {
            player.seekTo(video.duration);
          } else {
            video.currentTime = video.duration - 0.05;
          }
        } catch (_) {}
      }
      try { if (video.playbackRate < 8) video.playbackRate = 8; } catch (_) {}
      const skipBtn = player.querySelector(
        ".ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-ad-skip-button-slot button"
      );
      if (skipBtn && typeof skipBtn.click === "function") {
        try { skipBtn.click(); } catch (_) {}
      }
      reportBlocked("video-ad-skip", 1);
    } else if (!adShowing && savedPlayerState) {
      try {
        video.muted = savedPlayerState.muted;
        video.playbackRate = savedPlayerState.playbackRate;
      } catch (_) {}
      savedPlayerState = null;
    }
  }

  function bindPlayerObserver() {
    if (!activeFlag) return;
    const player = document.getElementById("movie_player");
    if (!player) return;
    if (player !== observedPlayer) {
      if (playerObserver) playerObserver.disconnect();
      observedPlayer = player;
      playerObserver = new MutationObserver(() => checkPlayerAd(player));
      playerObserver.observe(player, { attributes: true, attributeFilter: ["class"] });
    }
    checkPlayerAd(player);
  }

  function dismissEnforcementIfPresent() {
    if (!activeFlag) return;
    const enforcement = document.querySelector("ytd-enforcement-message-view-model");
    if (!enforcement) return;
    const dialog = enforcement.closest("tp-yt-paper-dialog") || enforcement;
    try { dialog.remove(); } catch (_) {}
    const backdrop = document.querySelector("tp-yt-iron-overlay-backdrop.opened");
    if (backdrop) {
      try { backdrop.remove(); } catch (_) {}
    }
    const video = document.querySelector("#movie_player video.html5-main-video");
    if (video && video.paused) {
      try { video.play().catch(() => {}); } catch (_) {}
    }
  }

  function startLightweightHooks() {
    syncEarlyStyle();
    resetStallRecovery();
    bindPlayerObserver();
    window.addEventListener("yt-player-updated", () => {
      bindPlayerObserver();
      checkVideoStallRecovery();
    });
    window.addEventListener("yt-navigate-finish", () => {
      syncEarlyStyle();
      resetStallRecovery();
      bindPlayerObserver();
    });
    setInterval(() => {
      if (!activeFlag) return;
      if (!observedPlayer || !observedPlayer.isConnected) {
        bindPlayerObserver();
      }
      checkVideoStallRecovery();
      dismissEnforcementIfPresent();
    }, 450);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", startLightweightHooks, { once: true });
  } else {
    startLightweightHooks();
  }
})();
"##;

/// Injects or removes the domain-specific cosmetic hiding stylesheet on a live tab WebView.
pub fn apply_cosmetic_css_to_webview(webview: &WebView, css: Option<&str>) {
    let script = match css {
        Some(c) if !c.is_empty() => {
            let Ok(css_json) = serde_json::to_string(c) else {
                return;
            };
            format!(
                r#"(() => {{
  const id = "__chromanion-adblock-cosmetic";
  let el = document.getElementById(id);
  if (!el) {{
    const parent = document.head || document.documentElement;
    if (!parent) return;
    el = document.createElement("style");
    el.id = id;
    parent.appendChild(el);
  }}
  const css = {css_json};
  if (el.textContent !== css) el.textContent = css;
}})();"#
            )
        }
        _ => r#"(() => {
  const el = document.getElementById("__chromanion-adblock-cosmetic");
  if (el) el.remove();
})();"#
            .to_string(),
    };
    let _ = webview.evaluate_script(&script);
}

/// Updates the document-start adblock config override script on an existing WebView2 tab
/// (removes any previous override script ID and registers a fresh one for subsequent navigations/reloads,
/// and also applies the updated config immediately to the current document).
pub fn sync_webview2_adblock_config_script<F>(
    webview: &WebView,
    prev_script_id: Option<String>,
    enabled: bool,
    whitelisted_domains: &[String],
    on_registered: F,
) where
    F: FnOnce(String) + 'static,
{
    let script = build_adblock_cfg_update_script(enabled, whitelisted_domains);
    // Apply immediately to the live document (updates active status before any reload).
    let _ = webview.evaluate_script(&script);

    #[cfg(target_os = "windows")]
    {
        native::replace_document_created_script(webview, prev_script_id, &script, on_registered);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (prev_script_id, on_registered);
    }
}

/// Rebuilds the compiled `Engine` locally from cached `.txt` files (or baselines) on a worker thread.
pub fn rebuild_engine_local(adblock_dir: &Path, config: AdblockConfig) -> AdblockEngineBuildResult {
    let mut meta = AdblockMeta::load(adblock_dir);
    let (engine, active_rule_count, using_downloaded) =
        load_or_build_engine(adblock_dir, config, &mut meta, true);
    let summary = format!(
        "Moteur de filtrage prêt ({} règles actives).",
        active_rule_count
    );
    AdblockEngineBuildResult {
        engine: Arc::new(engine),
        meta,
        active_rule_count,
        using_downloaded_lists: using_downloaded,
        summary,
        downloaded_any: false,
    }
}

/// Downloads enabled EasyList / EasyPrivacy / uBlock Filters / Liste FR lists over HTTPS
/// (`NativeTls` + `PlatformVerifier`), writes them atomically to `<data_dir>/adblock/`,
/// compiles a fresh `Engine` (network + cosmetic), and caches `engine.dat`.
pub fn download_and_rebuild_lists(
    adblock_dir: &Path,
    config: AdblockConfig,
) -> AdblockEngineBuildResult {
    let _ = fs::create_dir_all(adblock_dir);
    let mut meta = AdblockMeta::load(adblock_dir);
    let now = unix_now_secs();
    meta.last_update_attempt = now;

    let agent = build_http_agent(25);
    let mut updated_names: Vec<&'static str> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    for &id in FilterListId::ALL {
        if !config.is_list_enabled(id) {
            continue;
        }
        match fetch_subscription_text(&agent, id) {
            Ok(text) => {
                let rule_count = count_filter_rules(&text);
                let target = adblock_dir.join(id.filename());
                let tmp = adblock_dir.join(format!("{}.tmp", id.filename()));
                if let Err(err) =
                    fs::write(&tmp, text.as_bytes()).and_then(|_| fs::rename(&tmp, &target))
                {
                    let _ = fs::remove_file(&tmp);
                    let msg = format!("{}: erreur d'écriture ({err})", id.label());
                    meta.list_meta_mut(id).last_error = Some(msg.clone());
                    errors.push(msg);
                } else {
                    let lm = meta.list_meta_mut(id);
                    lm.downloaded = true;
                    lm.rule_count = rule_count;
                    lm.updated_at = now;
                    lm.last_error = None;
                    updated_names.push(id.label());
                }
            }
            Err(err) => {
                meta.list_meta_mut(id).last_error = Some(err.clone());
                errors.push(format!("{}: {err}", id.label()));
            }
        }
    }

    let (engine, active_rule_count, using_downloaded) =
        load_or_build_engine(adblock_dir, config, &mut meta, true);
    let _ = meta.save(adblock_dir);

    let summary = if !updated_names.is_empty() && errors.is_empty() {
        format!(
            "Listes mises à jour ({}) · {} règles actives (réseau + cosmétiques).",
            updated_names.join(", "),
            active_rule_count
        )
    } else if !updated_names.is_empty() {
        format!(
            "Mise à jour partielle ({}) · {} erreur(s) · {} règles actives.",
            updated_names.join(", "),
            errors.len(),
            active_rule_count
        )
    } else if !errors.is_empty() {
        format!(
            "Échec de mise à jour des listes ({}). Les règles locales restent actives ({} règles).",
            errors.join(" ; "),
            active_rule_count
        )
    } else {
        format!(
            "Aucune liste activée ({} règles actives).",
            active_rule_count
        )
    };

    AdblockEngineBuildResult {
        engine: Arc::new(engine),
        meta,
        active_rule_count,
        using_downloaded_lists: using_downloaded,
        summary,
        downloaded_any: !updated_names.is_empty(),
    }
}

fn fetch_subscription_text(agent: &ureq::Agent, id: FilterListId) -> Result<String, String> {
    let groups = id.fetch_groups();
    let mut parts: Vec<String> = Vec::with_capacity(groups.len());
    let mut last_err = String::new();

    for mirrors in groups {
        let mut fetched_group: Option<String> = None;
        for &url in *mirrors {
            match fetch_filter_list(agent, url) {
                Ok(txt) => {
                    fetched_group = Some(txt);
                    break;
                }
                Err(e) => {
                    last_err = e;
                }
            }
        }
        if let Some(txt) = fetched_group {
            parts.push(txt);
        }
    }

    if parts.is_empty() {
        return Err(if last_err.is_empty() {
            "téléchargement impossible".to_string()
        } else {
            last_err
        });
    }
    Ok(parts.join("\n"))
}

fn load_or_build_engine(
    adblock_dir: &Path,
    config: AdblockConfig,
    meta: &mut AdblockMeta,
    force_rebuild: bool,
) -> (Engine, usize, bool) {
    let custom_file = adblock_dir.join("custom.txt");
    let env_rules_path = std::env::var("CHROMANION_SHELL_ADBLOCK_RULES_FILE")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);

    let mut using_downloaded = false;
    let mut active_rule_count = 0usize;

    for &id in FilterListId::ALL {
        if !config.is_list_enabled(id) {
            continue;
        }
        let path = adblock_dir.join(id.filename());
        if path.is_file() {
            using_downloaded = true;
            let cached_cnt = meta.list_meta(id).rule_count;
            if cached_cnt > 0 {
                active_rule_count += cached_cnt;
            } else if let Ok(txt) = fs::read_to_string(&path) {
                let cnt = count_filter_rules(&txt);
                meta.list_meta_mut(id).downloaded = true;
                meta.list_meta_mut(id).rule_count = cnt;
                active_rule_count += cnt;
            }
        } else {
            meta.list_meta_mut(id).downloaded = false;
            active_rule_count += count_filter_rules(id.builtin_baseline());
        }
    }

    let custom_text = fs::read_to_string(&custom_file).ok();
    if let Some(ref txt) = custom_text {
        active_rule_count += count_filter_rules(txt);
    }

    let env_rules_text = env_rules_path
        .as_deref()
        .and_then(|p| fs::read_to_string(p).ok());
    if let Some(ref txt) = env_rules_text {
        active_rule_count += count_filter_rules(txt);
    }

    let fingerprint = compute_cache_fingerprint(
        adblock_dir,
        config,
        &custom_file,
        env_rules_path.as_deref(),
    );
    let cache_dat = adblock_dir.join("engine.dat");
    let cache_fp = adblock_dir.join("engine.fingerprint");

    // Fast path: deserialize precompiled FlatBuffers engine from disk (~5-15 ms).
    if !force_rebuild {
        if let (Ok(saved_fp), Ok(bytes)) = (fs::read_to_string(&cache_fp), fs::read(&cache_dat)) {
            if saved_fp.trim() == fingerprint && !bytes.is_empty() {
                let mut engine = Engine::default();
                if engine.deserialize(&bytes).is_ok() {
                    return (engine, active_rule_count, using_downloaded);
                }
            }
        }
    }

    // Build FilterSet with both network AND cosmetic rules (single shared Engine across all tabs).
    let parse_opts = ParseOptions {
        format: FilterFormat::Standard,
        rule_types: RuleTypes::All,
        ..ParseOptions::default()
    };
    let mut filter_set = FilterSet::new(false);

    for &id in FilterListId::ALL {
        if !config.is_list_enabled(id) {
            continue;
        }
        let path = adblock_dir.join(id.filename());
        let text = fs::read_to_string(&path)
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| id.builtin_baseline().to_string());
        filter_set.add_filter_list(text, parse_opts);
    }

    // Always preserve critical playback attestation endpoints (e.g. YouTube PoToken)
    // so third-party filter lists can never silently break video playback.
    filter_set.add_filter_list("@@||jnn-pa.googleapis.com^\n".to_string(), parse_opts);

    if let Some(txt) = custom_text {
        if !txt.trim().is_empty() {
            filter_set.add_filter_list(txt, parse_opts);
        }
    }
    if let Some(txt) = env_rules_text {
        if !txt.trim().is_empty() {
            filter_set.add_filter_list(txt, parse_opts);
        }
    }

    let engine = Engine::new_with_filter_set(filter_set);

    // Persist compiled engine cache atomically for fast subsequent startups.
    if fs::create_dir_all(adblock_dir).is_ok() {
        let serialized = engine.serialize();
        if !serialized.is_empty() {
            let tmp_dat = adblock_dir.join("engine.dat.tmp");
            let tmp_fp = adblock_dir.join("engine.fingerprint.tmp");
            if fs::write(&tmp_dat, &serialized).is_ok() && fs::rename(&tmp_dat, &cache_dat).is_ok()
            {
                let _ = fs::write(&tmp_fp, &fingerprint);
                let _ = fs::rename(&tmp_fp, &cache_fp);
            } else {
                let _ = fs::remove_file(&tmp_dat);
            }
        }
    }

    (engine, active_rule_count, using_downloaded)
}

fn compute_cache_fingerprint(
    adblock_dir: &Path,
    config: AdblockConfig,
    custom_file: &Path,
    env_rules_path: Option<&Path>,
) -> String {
    let mut h = DefaultHasher::new();
    ADBLOCK_ENGINE_SCHEMA_VERSION.hash(&mut h);
    config.easylist.hash(&mut h);
    config.easyprivacy.hash(&mut h);
    config.ublock_filters.hash(&mut h);
    config.liste_fr.hash(&mut h);
    for &id in FilterListId::ALL {
        if config.is_list_enabled(id) {
            id.key().hash(&mut h);
            hash_file_stat(&adblock_dir.join(id.filename()), &mut h);
        }
    }
    hash_file_stat(custom_file, &mut h);
    if let Some(p) = env_rules_path {
        p.to_string_lossy().hash(&mut h);
        hash_file_stat(p, &mut h);
    }
    format!("{:016x}", h.finish())
}

fn hash_file_stat(path: &Path, h: &mut DefaultHasher) {
    match fs::metadata(path) {
        Ok(m) if m.is_file() => {
            true.hash(h);
            m.len().hash(h);
            if let Ok(modified) = m.modified() {
                if let Ok(dur) = modified.duration_since(UNIX_EPOCH) {
                    dur.as_secs().hash(h);
                    dur.subsec_nanos().hash(h);
                }
            }
        }
        _ => {
            false.hash(h);
        }
    }
}

fn build_http_agent(timeout_secs: u64) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(timeout_secs)))
        .user_agent("Chromanion/0.1 (Windows NT 10.0; Win64; x64)")
        .build()
        .new_agent()
}

fn fetch_filter_list(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("requête réseau échouée ({e})"))?;

    let mut body = Vec::new();
    resp.into_body()
        .into_reader()
        .take(MAX_LIST_DOWNLOAD_BYTES + 1)
        .read_to_end(&mut body)
        .map_err(|e| format!("lecture impossible ({e})"))?;

    if body.len() as u64 > MAX_LIST_DOWNLOAD_BYTES {
        return Err("liste trop volumineuse (> 16 Mo)".to_string());
    }
    let text = String::from_utf8(body).map_err(|_| "encodage UTF-8 invalide".to_string())?;
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    if trimmed.is_empty() {
        return Err("réponse vide".to_string());
    }
    let head_lower = trimmed
        .chars()
        .take(120)
        .collect::<String>()
        .to_ascii_lowercase();
    if head_lower.starts_with("<!doctype html") || head_lower.starts_with("<html") {
        return Err("réponse HTML inattendue au lieu d'une liste de filtres".to_string());
    }
    if count_filter_rules(trimmed) < 10 {
        return Err("fichier de filtres insuffisant ou invalide".to_string());
    }
    Ok(text)
}

/// Counts effective filter lines (network + cosmetic, excluding comments and headers).
pub fn count_filter_rules(text: &str) -> usize {
    text.lines()
        .filter(|line| {
            let l = line.trim();
            !l.is_empty() && !l.starts_with('!') && !l.starts_with('[')
        })
        .count()
}

pub fn normalize_whitelist_domains(raw_domains: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in raw_domains {
        if let Some(norm) = normalize_domain_pattern(raw).or_else(|| normalize_site_domain(raw)) {
            if !out.contains(&norm) {
                out.push(norm);
                if out.len() >= 500 {
                    break;
                }
            }
        }
    }
    out
}

/// Returns the matching entry in `whitelisted_domains` for `host` (exact match or parent domain).
pub fn find_matching_whitelist_domain<'a>(
    host: &str,
    whitelisted_domains: &'a [String],
) -> Option<&'a str> {
    let h = host.trim().to_ascii_lowercase();
    if h.is_empty() {
        return None;
    }
    whitelisted_domains.iter().find_map(|pat| {
        let p = pat.as_str();
        if h == p
            || (h.len() > p.len()
                && h.ends_with(p)
                && h.as_bytes()[h.len() - p.len() - 1] == b'.')
        {
            Some(p)
        } else {
            None
        }
    })
}

/// Ultra-fast sub-microsecond allowlist for high-volume clean streaming & static CDN URLs
/// (YouTube video/audio chunks, thumbnails, avatars, player assets, PoToken attestation).
/// Avoids unnecessary cross-process COM calls & 150k-rule filter matching on every media chunk.
fn is_fast_allow_media_url(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    let Some(rest) = rest else {
        return false;
    };
    let (host_port, path_and_query) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let host = host_port.split(':').next().unwrap_or(host_port);

    if host.eq_ignore_ascii_case("jnn-pa.googleapis.com")
        || host.eq_ignore_ascii_case("i.ytimg.com")
        || host.eq_ignore_ascii_case("i9.ytimg.com")
        || host.eq_ignore_ascii_case("s.ytimg.com")
        || host.eq_ignore_ascii_case("yt3.ggpht.com")
        || host.eq_ignore_ascii_case("yt4.ggpht.com")
        || host.eq_ignore_ascii_case("yt3.googleusercontent.com")
        || host.eq_ignore_ascii_case("www.gstatic.com")
        || host.eq_ignore_ascii_case("ssl.gstatic.com")
        || host.eq_ignore_ascii_case("fonts.gstatic.com")
        || host.eq_ignore_ascii_case("fonts.googleapis.com")
    {
        return true;
    }

    // YouTube video & audio streaming chunks (*.googlevideo.com/videoplayback)
    if host.len() > 16
        && host[host.len() - 16..].eq_ignore_ascii_case(".googlevideo.com")
        && path_and_query.starts_with("/videoplayback")
    {
        return true;
    }

    // YouTube HTML5 player JS/CSS chunks, core watch/player APIs & player health pings
    // (never /ad_break, /pagead/, or /api/stats/ads!)
    if host.eq_ignore_ascii_case("www.youtube.com") || host.eq_ignore_ascii_case("m.youtube.com") {
        if path_and_query.starts_with("/s/player/")
            || path_and_query.starts_with("/generate_204")
            || path_and_query.starts_with("/api/stats/qoe")
            || path_and_query.starts_with("/api/stats/playback")
            || path_and_query.starts_with("/api/stats/watchtime")
            || path_and_query.starts_with("/ptracking")
            || path_and_query.starts_with("/youtubei/v1/get_watch")
            || path_and_query.starts_with("/youtubei/v1/next")
            || path_and_query.starts_with("/youtubei/v1/browse")
            || (path_and_query.starts_with("/youtubei/v1/player")
                && !path_and_query.starts_with("/youtubei/v1/player/ad_break"))
        {
            return true;
        }
    }

    false
}

fn is_exempt_internal_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    if lower.starts_with("chromanion://")
        || lower.starts_with("chrome-extension://")
        || lower.starts_with("about:")
        || lower.starts_with("data:")
        || lower.starts_with("blob:")
        || lower.starts_with("file:")
    {
        return true;
    }
    if let Some(host) = normalize_site_domain(&lower) {
        if host == "chromanion-ui.localhost" {
            return true;
        }
    }
    false
}

fn extract_host_display(url: &str) -> String {
    normalize_site_domain(url).unwrap_or_else(|| url.chars().take(60).collect())
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Attaches a native WebView2 `WebResourceRequested` interceptor to a content tab WebView.
/// Intercepts `http://*`, `https://*`, `ws://*`, and `wss://*` requests and blocks matched
/// ads and trackers directly in Rust before they leave WebView2.
pub fn attach_webview2_adblock_handler<F>(
    webview: &WebView,
    tab_id: u64,
    runtime: Arc<AdblockRuntime>,
    on_blocked: F,
) -> Result<(), String>
where
    F: Fn(u64) + 'static,
{
    #[cfg(target_os = "windows")]
    {
        native::attach_adblock_com(webview, tab_id, runtime, on_blocked)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (webview, tab_id, runtime, on_blocked);
        Ok(())
    }
}

#[cfg(target_os = "windows")]
mod native {
    use super::*;
    use webview2_com::{
        take_pwstr, AddScriptToExecuteOnDocumentCreatedCompletedHandler,
        WebResourceRequestedEventHandler,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2, ICoreWebView2_2, COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MANIFEST,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_OTHER,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SIGNED_EXCHANGE,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_TEXT_TRACK,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
        },
    };
    use windows::core::{Interface, HSTRING, PWSTR};
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
    use windows::Win32::System::Com::{IStream, STREAM_SEEK_SET};
    use wry::WebViewExtWindows;

    fn create_mem_stream(bytes: &[u8]) -> Option<IStream> {
        unsafe {
            let stream = CreateStreamOnHGlobal(HGLOBAL(std::ptr::null_mut()), true).ok()?;
            let mut written = 0u32;
            stream
                .Write(
                    bytes.as_ptr() as *const std::ffi::c_void,
                    bytes.len() as u32,
                    Some(&mut written),
                )
                .ok()
                .ok()?;
            let _ = stream.Seek(0, STREAM_SEEK_SET, None);
            Some(stream)
        }
    }

    pub fn replace_document_created_script<F>(
        webview: &WebView,
        prev_script_id: Option<String>,
        script: &str,
        on_registered: F,
    ) where
        F: FnOnce(String) + 'static,
    {
        let wv = webview.webview();
        if let Some(old_id) = prev_script_id {
            if !old_id.is_empty() {
                let _ = unsafe { wv.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old_id)) };
            }
        }
        let mut cb_opt = Some(on_registered);
        let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(
            move |err_code, id| {
                if err_code.is_ok() && !id.is_empty() {
                    if let Some(cb) = cb_opt.take() {
                        cb(id);
                    }
                }
                Ok(())
            },
        ));
        let _ = unsafe { wv.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script), &handler) };
    }

    fn map_resource_context(
        ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
        is_subdocument: bool,
    ) -> &'static str {
        if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
            if is_subdocument {
                "subdocument"
            } else {
                "document"
            }
        } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET {
            "stylesheet"
        } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE {
            "image"
        } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA {
            "media"
        } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT {
            "font"
        } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT {
            "script"
        } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST {
            "xmlhttprequest"
        } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH {
            "fetch"
        } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING {
            "ping"
        } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET {
            "websocket"
        } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT {
            "csp_report"
        } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_TEXT_TRACK
            || ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE
            || ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MANIFEST
            || ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SIGNED_EXCHANGE
            || ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_OTHER
            || ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL
        {
            "other"
        } else {
            "other"
        }
    }

    fn read_header(
        headers: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2HttpRequestHeaders,
        name: &str,
    ) -> Option<String> {
        let mut pw = PWSTR::null();
        if unsafe { headers.GetHeader(&HSTRING::from(name), &mut pw) }.is_ok() {
            let val = take_pwstr(pw);
            if !val.is_empty() {
                return Some(val);
            }
        }
        None
    }

    fn read_webview_source(wv: &ICoreWebView2) -> Option<String> {
        let mut pw = PWSTR::null();
        if unsafe { wv.Source(&mut pw) }.is_ok() {
            let val = take_pwstr(pw);
            if !val.is_empty() && val != "about:blank" {
                return Some(val);
            }
        }
        None
    }

    pub fn attach_adblock_com<F>(
        webview: &WebView,
        tab_id: u64,
        runtime: Arc<AdblockRuntime>,
        on_blocked: F,
    ) -> Result<(), String>
    where
        F: Fn(u64) + 'static,
    {
        let wv = webview.webview();
        let wv2: ICoreWebView2_2 = wv
            .cast()
            .map_err(|e| format!("ICoreWebView2_2 indisponible : {e}"))?;
        let env = unsafe { wv2.Environment() }
            .map_err(|e| format!("ICoreWebView2Environment indisponible : {e}"))?;

        // Register one clean ALL-context filter per network scheme (only 4 COM calls at tab
        // creation; WebView2's `AddWebResourceRequestedFilter` does not reliably stack multiple
        // per-context filters for the same URI string across all runtimes). Non-ad contexts
        // (MEDIA, FONT, TEXT_TRACK, MANIFEST) are short-circuited on the very first line of the
        // handler before touching `req.Uri()` or the filter engine.
        for pattern in ["http://*", "https://*", "ws://*", "wss://*"] {
            unsafe {
                wv.AddWebResourceRequestedFilter(
                    &HSTRING::from(pattern),
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                )
            }
            .map_err(|e| format!("AddWebResourceRequestedFilter({pattern}) a échoué : {e}"))?;
        }

        let handler = WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {
            // Ultra-fast lock-free bypass when adblocker is disabled globally.
            if !runtime.is_enabled() {
                return Ok(());
            }
            let Some(args) = args else {
                return Ok(());
            };

            // Short-circuit video/audio streams, fonts, subtitles, and manifests BEFORE touching
            // `args.Request()` or `req.Uri()` COM getters.
            let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_OTHER;
            let _ = unsafe { args.ResourceContext(&mut ctx) };
            if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA
                || ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT
                || ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_TEXT_TRACK
                || ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MANIFEST
            {
                return Ok(());
            }

            let Ok(req) = (unsafe { args.Request() }) else {
                return Ok(());
            };

            let mut uri_pw = PWSTR::null();
            if unsafe { req.Uri(&mut uri_pw) }.is_err() {
                return Ok(());
            }
            let request_uri = take_pwstr(uri_pw);
            if request_uri.is_empty()
                || is_exempt_internal_url(&request_uri)
                || is_fast_allow_media_url(&request_uri)
            {
                return Ok(());
            }

            // Distinguish top-level main document navigations (never blocked) from embedded iframes
            // (`subdocument`, which can be blocked when matching ad/tracker rules).
            // Only query `req.Headers()` when actually needed to minimize cross-process COM roundtrips.
            let mut is_subdocument = false;
            let mut cached_referer: Option<String> = None;
            if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                let headers = unsafe { req.Headers() }.ok();
                let sec_fetch_dest = headers
                    .as_ref()
                    .and_then(|h| read_header(h, "Sec-Fetch-Dest"))
                    .map(|s| s.to_ascii_lowercase());
                match sec_fetch_dest.as_deref() {
                    Some("iframe") | Some("frame") | Some("embed") | Some("object") => {
                        is_subdocument = true;
                        cached_referer = headers.as_ref().and_then(|h| read_header(h, "Referer"));
                    }
                    _ => {
                        // Top-level navigation: update tracked page URL and always allow.
                        runtime.set_tab_url(tab_id, &request_uri);
                        return Ok(());
                    }
                }
            }

            // Use in-process tracked tab URL first (~20 ns) instead of a cross-process `wv.Source()`
            // COM call on every subresource; fall back to `wv.Source()` / `Referer` only if empty.
            let source_url = runtime
                .tab_current_url(tab_id)
                .or_else(|| sender.as_ref().and_then(read_webview_source))
                .or(cached_referer)
                .unwrap_or_else(|| request_uri.clone());

            let resource_type = map_resource_context(ctx, is_subdocument);

            // Standard static subresources are always GET; skip `req.Method()` COM call for them.
            let method = if matches!(
                ctx,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE
                    | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT
                    | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET
                    | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT
                    | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA
            ) {
                "GET".to_string()
            } else {
                let mut method_pw = PWSTR::null();
                if unsafe { req.Method(&mut method_pw) }.is_ok() {
                    let m = take_pwstr(method_pw);
                    if m.is_empty() {
                        "GET".to_string()
                    } else {
                        m
                    }
                } else {
                    "GET".to_string()
                }
            };

            if runtime.should_block_request(&request_uri, &source_url, resource_type, &method) {
                // Return clean instant no-op responses so sites (especially YouTube's player)
                // never stall in exponential-backoff retry loops on HTTP 403 errors.
                let is_json_ad_endpoint = (resource_type == "xmlhttprequest"
                    || resource_type == "fetch")
                    && (request_uri.contains("/ad_break")
                        || request_uri.contains("/get_midroll_info")
                        || request_uri.contains("/youtubei/"));

                let (body_stream, status_code, reason, resp_headers) = if is_subdocument {
                    (
                        None,
                        200,
                        "OK",
                        "Content-Type: text/html; charset=utf-8\r\nX-Blocked-By: Chromanion-Adblock\r\nCache-Control: no-store",
                    )
                } else if resource_type == "script" {
                    (
                        None,
                        200,
                        "OK",
                        "Content-Type: application/javascript; charset=utf-8\r\nX-Blocked-By: Chromanion-Adblock\r\nCache-Control: no-store",
                    )
                } else if is_json_ad_endpoint {
                    (
                        create_mem_stream(b"{}"),
                        200,
                        "OK",
                        "Content-Type: application/json; charset=utf-8\r\nX-Blocked-By: Chromanion-Adblock\r\nCache-Control: no-store",
                    )
                } else {
                    (
                        None,
                        204,
                        "No Content",
                        "X-Blocked-By: Chromanion-Adblock\r\nCache-Control: no-store",
                    )
                };

                if let Ok(resp) = unsafe {
                    env.CreateWebResourceResponse(
                        body_stream.as_ref(),
                        status_code,
                        &HSTRING::from(reason),
                        &HSTRING::from(resp_headers),
                    )
                } {
                    let _ = unsafe { args.SetResponse(&resp) };
                    if runtime.record_blocked(tab_id, &request_uri, resource_type) {
                        on_blocked(tab_id);
                    }
                }
            }

            Ok(())
        }));

        let mut token = 0i64;
        unsafe { wv.add_WebResourceRequested(&handler, &mut token) }
            .map_err(|e| format!("add_WebResourceRequested a échoué : {e}"))?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    fn temp_test_dir(prefix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("chromanion-{prefix}-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn baseline_blocks_easylist_easyprivacy_and_youtube_ads_while_allowing_video_streams() {
        let dir = temp_test_dir("adblock-basic");
        let rt = AdblockRuntime::initialize(&dir, AdblockConfig::default(), &[]);

        // EasyList ad network script
        assert!(rt.should_block_request(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://example.com/article",
            "script",
            "GET"
        ));
        // EasyPrivacy tracker
        assert!(rt.should_block_request(
            "https://www.google-analytics.com/analytics.js",
            "https://example.com/article",
            "script",
            "GET"
        ));
        // YouTube ad endpoints & ad playback markers
        assert!(rt.should_block_request(
            "https://www.youtube.com/api/stats/ads?ad_event=1",
            "https://www.youtube.com/watch?v=abc123",
            "xmlhttprequest",
            "GET"
        ));
        assert!(rt.should_block_request(
            "https://www.youtube.com/pagead/adview?ai=123",
            "https://www.youtube.com/watch?v=abc123",
            "image",
            "GET"
        ));
        assert!(rt.should_block_request(
            "https://www.youtube.com/youtubei/v1/player/ad_break?prettyPrint=false",
            "https://www.youtube.com/watch?v=abc123",
            "fetch",
            "POST"
        ));
        // Critical YouTube playback endpoints (PoToken, video streams, player API) MUST NEVER be blocked!
        assert!(!rt.should_block_request(
            "https://jnn-pa.googleapis.com/$rpc/google.internal.waa.v1.Waa/Create",
            "https://www.youtube.com/watch?v=abc123",
            "xmlhttprequest",
            "POST"
        ));
        assert!(!rt.should_block_request(
            "https://rr1---sn-abc.googlevideo.com/videoplayback?expire=1&ctier=L&id=video123&mime=video/mp4",
            "https://www.youtube.com/watch?v=abc123",
            "xmlhttprequest",
            "GET"
        ));
        assert!(!rt.should_block_request(
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
            "https://www.youtube.com/watch?v=abc123",
            "fetch",
            "POST"
        ));
        assert!(!rt.should_block_request(
            "https://www.youtube.com/youtubei/v1/log_event?alt=json",
            "https://www.youtube.com/watch?v=abc123",
            "fetch",
            "POST"
        ));
        // Fast-allow streaming/CDN bypass checks
        assert!(is_fast_allow_media_url(
            "https://rr2---sn-4g5e6nsz.googlevideo.com/videoplayback?expire=1&id=abc"
        ));
        assert!(is_fast_allow_media_url(
            "https://jnn-pa.googleapis.com/$rpc/google.internal.waa.v1.Waa/Create"
        ));
        assert!(is_fast_allow_media_url(
            "https://www.youtube.com/s/player/abcdef12/player_ias.vflset/fr_FR/base.js"
        ));
        assert!(is_fast_allow_media_url("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg"));
        assert!(!is_fast_allow_media_url("https://www.youtube.com/pagead/adview"));
        assert!(!is_fast_allow_media_url("https://rr1---sn-abc.googlevideo.com/ptracking?a=1"));
        assert!(!is_fast_allow_media_url("https://doubleclick.net/ad.js"));
        // Path-based EasyList & EasyPrivacy rules
        assert!(rt.should_block_request(
            "http://127.0.0.1:8080/ads/banner.js",
            "http://127.0.0.1:8080/page",
            "script",
            "GET"
        ));
        assert!(rt.should_block_request(
            "http://127.0.0.1:8080/tracking/pixel.gif",
            "http://127.0.0.1:8080/page",
            "image",
            "GET"
        ));
        // Legitimate first-party resources must NOT be blocked
        assert!(!rt.should_block_request(
            "https://example.com/assets/app.js",
            "https://example.com/article",
            "script",
            "GET"
        ));
        assert!(!rt.should_block_request(
            "http://127.0.0.1:8080/script-1.js",
            "http://127.0.0.1:8080/page-1",
            "script",
            "GET"
        ));
        // Internal Chromanion UI is always exempt
        assert!(!rt.should_block_request(
            "https://doubleclick.net/pixel.gif",
            "http://chromanion-ui.localhost/index.html",
            "image",
            "GET"
        ));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cosmetic_css_targets_youtube_and_respects_whitelist_and_toggle() {
        let dir = temp_test_dir("adblock-cosmetic");
        let rt = AdblockRuntime::initialize(&dir, AdblockConfig::default(), &[]);

        let yt_css = rt
            .cosmetic_css_for_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
            .expect("YouTube cosmetic CSS should be generated");
        assert!(yt_css.contains("ytd-ad-slot-renderer"));
        assert!(yt_css.contains("display:none!important"));

        // Whitelisting youtube.com disables cosmetic CSS on www.youtube.com
        rt.set_whitelisted_domains(&["youtube.com".to_string()]);
        assert!(rt
            .cosmetic_css_for_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
            .is_none());

        // Removing whitelist restores it; global disable removes it
        rt.set_whitelisted_domains(&[]);
        assert!(rt
            .cosmetic_css_for_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
            .is_some());
        rt.set_enabled(false);
        assert!(rt
            .cosmetic_css_for_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
            .is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn domain_whitelist_bypasses_blocking_for_exact_and_subdomains() {
        let dir = temp_test_dir("adblock-wl");
        let rt = AdblockRuntime::initialize(
            &dir,
            AdblockConfig::default(),
            &[
                "https://Example.COM/path".to_string(),
                "*.local.test".to_string(),
            ],
        );

        assert!(rt.is_url_whitelisted("https://example.com/news"));
        assert!(rt.is_url_whitelisted("https://www.example.com/news"));
        assert!(rt.is_url_whitelisted("http://sub.local.test:8080/"));
        assert!(!rt.is_url_whitelisted("https://notexample.com/"));

        assert!(rt.should_block_request(
            "https://doubleclick.net/ad.js",
            "https://other-site.org/",
            "script",
            "GET"
        ));
        assert!(!rt.should_block_request(
            "https://doubleclick.net/ad.js",
            "https://example.com/",
            "script",
            "GET"
        ));
        assert!(!rt.should_block_request(
            "https://doubleclick.net/ad.js",
            "https://news.example.com/story",
            "script",
            "GET"
        ));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn per_tab_counter_scriptlet_counts_and_engine_cache_roundtrip() {
        let dir = temp_test_dir("adblock-cache");
        {
            let rt = AdblockRuntime::initialize(&dir, AdblockConfig::default(), &[]);
            assert!(dir.join("adblock").join("engine.dat").is_file());
            assert!(dir.join("adblock").join("engine.fingerprint").is_file());

            assert_eq!(rt.tab_blocked_count(10), 0);
            assert!(rt.record_blocked(10, "https://doubleclick.net/ad.js", "script"));
            assert!(!rt.record_blocked(10, "https://google-analytics.com/g.js", "script"));
            rt.take_notify_pending();
            assert!(rt.record_scriptlet_blocked(10, "www.youtube.com", "video-ad", 2));
            rt.take_notify_pending();
            assert!(rt.record_blocked(20, "https://taboola.com/feed.js", "script"));

            assert_eq!(rt.tab_blocked_count(10), 4);
            assert_eq!(rt.tab_blocked_count(20), 1);

            rt.reset_tab_stats(10, Some("https://example.org/"));
            assert_eq!(rt.tab_blocked_count(10), 0);
            assert_eq!(rt.tab_blocked_count(20), 1);

            rt.flush_meta();
        }

        let rt2 = AdblockRuntime::initialize(&dir, AdblockConfig::default(), &[]);
        let st = rt2.ui_status(false, None);
        assert_eq!(st.total_blocked_lifetime, 5);
        assert!(st.active_rule_count > 80);
        assert!(rt2.should_block_request(
            "https://doubleclick.net/ad.js",
            "https://example.com/",
            "script",
            "GET"
        ));

        rt2.set_enabled(false);
        assert!(!rt2.should_block_request(
            "https://doubleclick.net/ad.js",
            "https://example.com/",
            "script",
            "GET"
        ));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn toggling_individual_lists_rebuilds_engine_cleanly() {
        let dir = temp_test_dir("adblock-lists");
        let cfg = AdblockConfig {
            enabled: true,
            easylist: true,
            easyprivacy: false,
            ublock_filters: false,
            liste_fr: false,
        };
        let rt = AdblockRuntime::initialize(&dir, cfg, &[]);
        assert!(rt.should_block_request(
            "https://doubleclick.net/ad.js",
            "https://example.com/",
            "script",
            "GET"
        ));
        assert!(!rt.should_block_request(
            "https://www.google-analytics.com/analytics.js",
            "https://example.com/",
            "script",
            "GET"
        ));
        assert!(!rt.should_block_request(
            "https://www.youtube.com/api/stats/ads?a=1",
            "https://www.youtube.com/watch?v=1",
            "xmlhttprequest",
            "GET"
        ));

        let _ = fs::remove_dir_all(&dir);
    }
}
