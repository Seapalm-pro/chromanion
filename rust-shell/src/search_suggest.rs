use crate::state::{build_search_url, percent_encode_query, search_engine_display_name, DEFAULT_SEARCH_TEMPLATE};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub const MAX_SEARCH_KEYWORDS: usize = 40;
pub const MAX_LIVE_SUGGESTIONS: usize = 6;
const SUGGEST_CACHE_MAX_ENTRIES: usize = 64;
const SUGGEST_CACHE_TTL_SECS: u64 = 60;
const SUGGEST_MAX_BODY_BYTES: u64 = 64 * 1024;
const DEFAULT_SUGGEST_DEBOUNCE_MS: u64 = 140;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchKeyword {
    pub keyword: String,
    pub name: String,
    pub url_template: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggest_url: Option<String>,
}

/// Built-in site search keywords (`@yt`, `@gh`, `@w`, etc.) available out of the box.
pub fn default_search_keywords() -> Vec<SearchKeyword> {
    vec![
        SearchKeyword {
            keyword: "@yt".to_string(),
            name: "YouTube".to_string(),
            url_template: "https://www.youtube.com/results?search_query={}".to_string(),
            suggest_url: Some(
                "https://suggestqueries.google.com/complete/search?client=firefox&ds=yt&hl=fr&q={}"
                    .to_string(),
            ),
        },
        SearchKeyword {
            keyword: "@gh".to_string(),
            name: "GitHub".to_string(),
            url_template: "https://github.com/search?q={}".to_string(),
            suggest_url: None,
        },
        SearchKeyword {
            keyword: "@w".to_string(),
            name: "Wikipédia".to_string(),
            url_template: "https://fr.wikipedia.org/w/index.php?search={}".to_string(),
            suggest_url: Some(
                "https://fr.wikipedia.org/w/api.php?action=opensearch&format=json&limit=6&search={}"
                    .to_string(),
            ),
        },
        SearchKeyword {
            keyword: "@mdn".to_string(),
            name: "MDN Web Docs".to_string(),
            url_template: "https://developer.mozilla.org/fr/search?q={}".to_string(),
            suggest_url: None,
        },
        SearchKeyword {
            keyword: "@rd".to_string(),
            name: "Reddit".to_string(),
            url_template: "https://www.reddit.com/search/?q={}".to_string(),
            suggest_url: None,
        },
        SearchKeyword {
            keyword: "@g".to_string(),
            name: "Google".to_string(),
            url_template: "https://www.google.com/search?q={}".to_string(),
            suggest_url: Some(
                "https://suggestqueries.google.com/complete/search?client=firefox&hl=fr&q={}"
                    .to_string(),
            ),
        },
        SearchKeyword {
            keyword: "@ddg".to_string(),
            name: "DuckDuckGo".to_string(),
            url_template: "https://duckduckgo.com/?q={}".to_string(),
            suggest_url: Some("https://duckduckgo.com/ac/?q={}&type=list".to_string()),
        },
        SearchKeyword {
            keyword: "@rs".to_string(),
            name: "Crates.io".to_string(),
            url_template: "https://crates.io/search?q={}".to_string(),
            suggest_url: None,
        },
    ]
}

/// Normalizes a site search keyword to lowercase `@<token>` (`[a-z0-9_-]`, 1..=20 chars after `@`).
pub fn normalize_keyword_token(raw: &str) -> Option<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    let bare = trimmed.trim_start_matches('@');
    if bare.is_empty() || bare.len() > 20 {
        return None;
    }
    if !bare
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    {
        return None;
    }
    Some(format!("@{bare}"))
}

/// Normalizes a search or suggest URL template (`http://` or `https://`), converting Chrome/Firefox
/// `%s` placeholders to `{}` and verifying `{}` is present.
pub fn normalize_search_url_template(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return None;
    }
    let normalized = if trimmed.contains("{}") {
        trimmed.to_string()
    } else if trimmed.contains("%s") {
        trimmed.replace("%s", "{}")
    } else {
        return None;
    };
    Some(normalized)
}

/// Normalizes and validates a single `SearchKeyword`, inferring a known live suggest endpoint
/// when `suggest_url` is omitted.
pub fn normalize_search_keyword(
    raw_keyword: &str,
    raw_name: &str,
    raw_url_template: &str,
    raw_suggest_url: Option<&str>,
) -> Option<SearchKeyword> {
    let keyword = normalize_keyword_token(raw_keyword)?;
    let url_template = normalize_search_url_template(raw_url_template)?;
    let name = {
        let t = raw_name.trim();
        if t.is_empty() {
            search_engine_display_name(&url_template)
        } else {
            t.chars().take(40).collect()
        }
    };
    let suggest_url = raw_suggest_url
        .and_then(|s| {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                normalize_search_url_template(trimmed)
            }
        })
        .or_else(|| infer_suggest_endpoint_for_template(&url_template));

    Some(SearchKeyword {
        keyword,
        name,
        url_template,
        suggest_url,
    })
}

/// Cleans and deduplicates a list of site search keywords (capped at `MAX_SEARCH_KEYWORDS`).
pub fn normalize_search_keywords(items: Vec<SearchKeyword>) -> Vec<SearchKeyword> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        if let Some(clean) = normalize_search_keyword(
            &item.keyword,
            &item.name,
            &item.url_template,
            item.suggest_url.as_deref(),
        ) {
            if seen.insert(clean.keyword.clone()) {
                out.push(clean);
                if out.len() >= MAX_SEARCH_KEYWORDS {
                    break;
                }
            }
        }
    }
    out
}

/// Extracts `scheme://host[:port]/` from a search URL template (used for site root navigation
/// when a keyword is submitted without a query, and for favicon lookups).
pub fn site_home_url_for_template(url_template: &str) -> String {
    let trimmed = url_template.trim();
    if let Some((scheme, rest)) = trimmed.split_once("://") {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        if !authority.is_empty() {
            return format!("{scheme}://{authority}/");
        }
    }
    trimmed.to_string()
}

/// Extracts bare lowercase hostname (without `www.`) from a URL or template.
pub fn extract_bare_host(url: &str) -> Option<String> {
    let lower = url.trim().to_ascii_lowercase();
    let rest = lower.split_once("://").map(|(_, r)| r).unwrap_or(&lower);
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
    let bare = host.strip_prefix("www.").unwrap_or(host);
    if bare.is_empty() {
        None
    } else {
        Some(bare.to_string())
    }
}

/// Parses an omnibox input for an active site keyword prefix followed by whitespace
/// (e.g. `"@yt rust async"` -> `Some((YouTube, "rust async"))`, `"@gh "` -> `Some((GitHub, ""))`).
pub fn parse_keyword_query<'a>(
    input: &'a str,
    keywords: &'a [SearchKeyword],
) -> Option<(&'a SearchKeyword, &'a str)> {
    let trimmed_start = input.trim_start();
    if !trimmed_start.starts_with('@') {
        return None;
    }
    let split_idx = trimmed_start.find(char::is_whitespace)?;
    let token = &trimmed_start[..split_idx];
    let rest = trimmed_start[split_idx..].trim();
    let kw = keywords
        .iter()
        .find(|k| k.keyword.eq_ignore_ascii_case(token))?;
    Some((kw, rest))
}

/// Finds an exact keyword match for a single `@token` (e.g. `"@yt"`).
pub fn find_exact_keyword<'a>(
    input: &str,
    keywords: &'a [SearchKeyword],
) -> Option<&'a SearchKeyword> {
    let trimmed = input.trim();
    if !trimmed.starts_with('@') || trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    keywords
        .iter()
        .find(|k| k.keyword.eq_ignore_ascii_case(trimmed))
}

/// Matches configured site keywords when the user is typing `@` or `@<prefix>` (without spaces).
pub fn match_keyword_hints<'a>(
    input: &str,
    keywords: &'a [SearchKeyword],
    limit: usize,
) -> Vec<&'a SearchKeyword> {
    let trimmed = input.trim();
    if !trimmed.starts_with('@') || trimmed.chars().any(char::is_whitespace) {
        return Vec::new();
    }
    let query_lower = trimmed.to_ascii_lowercase();
    let bare_query = query_lower.trim_start_matches('@');

    let mut exact = Vec::new();
    let mut prefix = Vec::new();
    let mut name_match = Vec::new();

    for kw in keywords {
        let k_lower = kw.keyword.to_ascii_lowercase();
        if bare_query.is_empty() {
            prefix.push(kw);
        } else if k_lower == query_lower {
            exact.push(kw);
        } else if k_lower.starts_with(&query_lower) {
            prefix.push(kw);
        } else if kw.name.to_ascii_lowercase().contains(bare_query) {
            name_match.push(kw);
        }
    }

    exact
        .into_iter()
        .chain(prefix)
        .chain(name_match)
        .take(limit)
        .collect()
}

/// Resolves an input string taking configured `@keyword` site search shortcuts into account.
/// Returns `Some(resolved_url)` if a site keyword matched, or `None` to fall back to standard
/// `resolve_address`.
pub fn resolve_keyword_address(input: &str, keywords: &[SearchKeyword]) -> Option<String> {
    if let Some((kw, term)) = parse_keyword_query(input, keywords) {
        if term.is_empty() {
            return Some(site_home_url_for_template(&kw.url_template));
        }
        return Some(build_search_url(term, &kw.url_template));
    }
    if let Some(kw) = find_exact_keyword(input, keywords) {
        return Some(site_home_url_for_template(&kw.url_template));
    }
    None
}

/// Infers the OpenSearch / JSON live suggest endpoint for a known search URL template.
pub fn infer_suggest_endpoint_for_template(search_template: &str) -> Option<String> {
    let trimmed = search_template.trim();
    let effective = if trimmed.contains("{}") {
        trimmed
    } else {
        DEFAULT_SEARCH_TEMPLATE
    };
    let bare = extract_bare_host(effective)?;

    if bare == "youtube.com" || bare.ends_with(".youtube.com") || bare == "youtu.be" {
        return Some(
            "https://suggestqueries.google.com/complete/search?client=firefox&ds=yt&hl=fr&q={}"
                .to_string(),
        );
    }
    if bare == "google.com" || bare.starts_with("google.") || bare.ends_with(".google.com") {
        return Some(
            "https://suggestqueries.google.com/complete/search?client=firefox&hl=fr&q={}"
                .to_string(),
        );
    }
    if bare == "duckduckgo.com" || bare.ends_with(".duckduckgo.com") {
        return Some("https://duckduckgo.com/ac/?q={}&type=list".to_string());
    }
    if bare == "qwant.com" || bare.ends_with(".qwant.com") {
        return Some("https://api.qwant.com/v3/suggest?q={}&locale=fr_FR".to_string());
    }
    if bare == "search.brave.com" || bare == "brave.com" || bare.ends_with(".brave.com") {
        return Some("https://search.brave.com/api/suggest?q={}".to_string());
    }
    if bare == "ecosia.org" || bare.ends_with(".ecosia.org") {
        return Some("https://ac.ecosia.org/autocomplete?q={}&type=list".to_string());
    }
    if bare == "bing.com" || bare.ends_with(".bing.com") {
        return Some("https://api.bing.com/osjson.aspx?query={}".to_string());
    }
    if bare == "startpage.com" || bare.ends_with(".startpage.com") {
        return Some("https://www.startpage.com/osuggestions?q={}".to_string());
    }
    if bare == "kagi.com" || bare.ends_with(".kagi.com") {
        return Some("https://kagi.com/api/autosuggest?q={}".to_string());
    }
    if bare == "yahoo.com" || bare.ends_with(".yahoo.com") {
        return Some("https://search.yahoo.com/sugg/ff?output=fxjson&command={}".to_string());
    }
    if bare.ends_with(".wikipedia.org") || bare == "wikipedia.org" {
        let host = if bare == "wikipedia.org" {
            "fr.wikipedia.org"
        } else {
            bare.as_str()
        };
        return Some(format!(
            "https://{host}/w/api.php?action=opensearch&format=json&limit=6&search={{}}"
        ));
    }

    None
}

/// Returns the effective suggest endpoint template, honoring optional
/// `CHROMANION_SHELL_SUGGEST_ENDPOINT` override (useful for offline tests or custom setups)
/// whenever the target engine/keyword actually supports live suggestions.
pub fn resolve_suggest_endpoint(
    explicit_suggest: Option<&str>,
    search_template: &str,
    engine_tag: &str,
) -> Option<String> {
    let base = explicit_suggest
        .and_then(normalize_search_url_template)
        .or_else(|| infer_suggest_endpoint_for_template(search_template))?;

    if let Ok(override_tpl) = std::env::var("CHROMANION_SHELL_SUGGEST_ENDPOINT") {
        let trimmed = override_tpl.trim();
        if !trimmed.is_empty() {
            let with_engine = trimmed.replace("{engine}", &percent_encode_query(engine_tag));
            if let Some(norm) = normalize_search_url_template(&with_engine) {
                return Some(norm);
            }
        }
    }
    Some(base)
}

/// Returns `true` only when `term` is safe and meaningful to send to a live search suggest API.
/// Rejects URLs, domains, local/LAN hosts, file paths, credentials/emails, and 1-char noise.
pub fn should_fetch_live_suggestions(term: &str) -> bool {
    let trimmed = term.trim();
    let char_count = trimmed.chars().count();
    if char_count < 2 || trimmed.len() > 200 {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();

    // Never leak URLs or browser internal schemes
    const BLOCKED_SCHEMES: &[&str] = &[
        "http://",
        "https://",
        "file://",
        "ftp://",
        "about:",
        "chromanion://",
        "chrome://",
        "edge://",
        "data:",
        "javascript:",
        "view-source:",
        "mailto:",
    ];
    if BLOCKED_SCHEMES.iter().any(|s| lower.starts_with(s)) {
        return false;
    }

    // Never leak Windows drive or UNC file paths
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return false;
    }
    if trimmed.starts_with("\\\\") || trimmed.starts_with("//") {
        return false;
    }

    // Never leak credentials or emails (e.g. user:pass@host or alice@domain.com)
    if trimmed.contains('@') {
        return false;
    }

    // Single-token inputs that look like hostnames, IP addresses, or paths
    if !trimmed.chars().any(char::is_whitespace) {
        if lower == "localhost"
            || lower.starts_with("localhost:")
            || lower.starts_with("localhost/")
            || lower.starts_with("127.0.0.1")
            || lower.starts_with("[::1]")
        {
            return false;
        }
        if trimmed.contains('/') || trimmed.contains('\\') {
            return false;
        }
        // Looks like a domain (e.g. example.com, docs.rs, 192.168.1.1)
        if trimmed.contains('.') && !trimmed.starts_with('.') && !trimmed.ends_with('.') {
            return false;
        }
    }

    true
}

/// Parses live suggestions from OpenSearch JSON (`["q", ["s1", ...]]`),
/// DuckDuckGo object arrays (`[{"phrase": "s1"}]`), Qwant v3 (`{"data":{"items":[{"value":"s1"}]}}`),
/// or plain JSON string arrays (`["s1", "s2"]`).
pub fn parse_suggest_response(body: &str, original_query: &str, max_items: usize) -> Vec<String> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(body) else {
        return Vec::new();
    };
    let mut raw_candidates: Vec<String> = Vec::new();

    match &val {
        serde_json::Value::Array(arr) => {
            // 1. OpenSearch JSON: ["query", ["s1", "s2", ...], ...]
            if arr.len() >= 2 {
                if let Some(suggestions_arr) = arr[1].as_array() {
                    for item in suggestions_arr {
                        if let Some(s) = item.as_str() {
                            raw_candidates.push(s.to_string());
                        }
                    }
                }
            }
            // 2. Fallback: array of objects `[{"phrase": "..."}]` or plain string array `["s1", ...]`
            if raw_candidates.is_empty() {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        raw_candidates.push(s.to_string());
                    } else if let Some(s) = item
                        .get("phrase")
                        .or_else(|| item.get("value"))
                        .or_else(|| item.get("suggestion"))
                        .and_then(|v| v.as_str())
                    {
                        raw_candidates.push(s.to_string());
                    }
                }
            }
        }
        serde_json::Value::Object(obj) => {
            // 3. Qwant v3: {"data": {"items": [{"value": "..."}]}}
            if let Some(items) = obj
                .get("data")
                .and_then(|d| d.get("items"))
                .and_then(|i| i.as_array())
            {
                for item in items {
                    if let Some(s) = item
                        .get("value")
                        .or_else(|| item.get("phrase"))
                        .and_then(|v| v.as_str())
                    {
                        raw_candidates.push(s.to_string());
                    }
                }
            } else if let Some(items) = obj.get("suggestions").and_then(|i| i.as_array()) {
                for item in items {
                    if let Some(s) = item.as_str() {
                        raw_candidates.push(s.to_string());
                    }
                }
            }
        }
        _ => {}
    }

    let orig_lower = original_query.trim().to_ascii_lowercase();
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    for cand in raw_candidates {
        let clean = cand.split_whitespace().collect::<Vec<_>>().join(" ");
        if clean.is_empty() || clean.chars().count() > 160 {
            continue;
        }
        let lower = clean.to_ascii_lowercase();
        if lower == orig_lower || !seen.insert(lower) {
            continue;
        }
        out.push(clean);
        if out.len() >= max_items {
            break;
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct SuggestRequest {
    pub win_id: u64,
    pub seq: u64,
    pub raw_query: String,
    pub search_term: String,
    pub engine_name: String,
    pub keyword: Option<String>,
    pub url_template: String,
    pub suggest_endpoint: String,
}

#[derive(Debug, Clone)]
pub struct SuggestResult {
    pub win_id: u64,
    pub seq: u64,
    pub raw_query: String,
    pub engine_name: String,
    pub keyword: Option<String>,
    pub url_template: String,
    pub suggest_endpoint: String,
    pub search_term: String,
    pub suggestions: Vec<String>,
}

/// Small in-memory TTL cache for live search suggestions (avoids re-hitting the network when
/// backspacing or re-typing recent prefixes).
#[derive(Debug, Default)]
pub struct SuggestionCache {
    entries: HashMap<(String, String), (Instant, Vec<String>)>,
}

impl SuggestionCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&mut self, endpoint: &str, term: &str) -> Option<Vec<String>> {
        let key = (endpoint.to_string(), term.trim().to_ascii_lowercase());
        let now = Instant::now();
        if let Some((ts, items)) = self.entries.get(&key) {
            if now.duration_since(*ts) <= Duration::from_secs(SUGGEST_CACHE_TTL_SECS) {
                return Some(items.clone());
            }
        }
        self.entries.remove(&key);
        None
    }

    pub fn insert(&mut self, endpoint: &str, term: &str, suggestions: Vec<String>) {
        let now = Instant::now();
        let ttl = Duration::from_secs(SUGGEST_CACHE_TTL_SECS);
        self.entries
            .retain(|_, (ts, _)| now.duration_since(*ts) <= ttl);
        if self.entries.len() >= SUGGEST_CACHE_MAX_ENTRIES {
            if let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(_, (ts, _))| *ts)
                .map(|(k, _)| k.clone())
            {
                self.entries.remove(&oldest_key);
            }
        }
        let key = (endpoint.to_string(), term.trim().to_ascii_lowercase());
        self.entries.insert(key, (now, suggestions));
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

struct WorkerSlot {
    pending: Option<(Instant, SuggestRequest)>,
    shutdown: bool,
}

/// Single long-lived background worker that debounces live search suggestion requests,
/// reuses one `ureq::Agent` (`NativeTls` + `PlatformVerifier`), and delivers results via callback.
pub struct LiveSuggestWorker {
    slot: Arc<(Mutex<WorkerSlot>, Condvar)>,
}

impl LiveSuggestWorker {
    pub fn spawn<F>(on_result: F) -> Self
    where
        F: Fn(SuggestResult) + Send + 'static,
    {
        let slot = Arc::new((
            Mutex::new(WorkerSlot {
                pending: None,
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let worker_slot = Arc::clone(&slot);
        let debounce_ms = std::env::var("CHROMANION_SHELL_SUGGEST_DEBOUNCE_MS")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map(|ms| ms.min(2000))
            .unwrap_or(DEFAULT_SUGGEST_DEBOUNCE_MS);
        let debounce = Duration::from_millis(debounce_ms);

        let _ = std::thread::Builder::new()
            .name("chromanion-suggest".to_string())
            .spawn(move || {
                let agent = build_suggest_http_agent();
                loop {
                    let req = {
                        let (lock, cvar) = &*worker_slot;
                        let mut guard = match lock.lock() {
                            Ok(g) => g,
                            Err(_) => return,
                        };
                        loop {
                            if guard.shutdown {
                                return;
                            }
                            match &guard.pending {
                                None => {
                                    guard = match cvar.wait(guard) {
                                        Ok(g) => g,
                                        Err(_) => return,
                                    };
                                }
                                Some((due_at, _)) => {
                                    let now = Instant::now();
                                    if now >= *due_at {
                                        let (_, job) = guard.pending.take().unwrap();
                                        break job;
                                    }
                                    let wait = due_at.saturating_duration_since(now);
                                    let (g, _) = match cvar.wait_timeout(guard, wait) {
                                        Ok(pair) => pair,
                                        Err(_) => return,
                                    };
                                    guard = g;
                                }
                            }
                        }
                    };

                    let suggestions = fetch_live_suggestions(
                        &agent,
                        &req.suggest_endpoint,
                        &req.search_term,
                        MAX_LIVE_SUGGESTIONS,
                    );

                    // Drop stale results if a newer request already superseded this one while in flight
                    let is_superseded = {
                        let (lock, _) = &*worker_slot;
                        lock.lock()
                            .ok()
                            .and_then(|g| g.pending.as_ref().map(|(_, p)| p.win_id == req.win_id && p.seq > req.seq))
                            .unwrap_or(false)
                    };
                    if is_superseded {
                        continue;
                    }

                    on_result(SuggestResult {
                        win_id: req.win_id,
                        seq: req.seq,
                        raw_query: req.raw_query,
                        engine_name: req.engine_name,
                        keyword: req.keyword,
                        url_template: req.url_template,
                        suggest_endpoint: req.suggest_endpoint,
                        search_term: req.search_term,
                        suggestions,
                    });
                }
            });

        // Keep `debounce` bound cleanly via enqueue; store debounce in helper below.
        let _ = debounce;
        Self { slot }
    }

    pub fn schedule(&self, req: SuggestRequest) {
        let debounce_ms = std::env::var("CHROMANION_SHELL_SUGGEST_DEBOUNCE_MS")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map(|ms| ms.min(2000))
            .unwrap_or(DEFAULT_SUGGEST_DEBOUNCE_MS);
        let due_at = Instant::now() + Duration::from_millis(debounce_ms);
        let (lock, cvar) = &*self.slot;
        if let Ok(mut guard) = lock.lock() {
            guard.pending = Some((due_at, req));
            cvar.notify_one();
        }
    }

    pub fn cancel_window(&self, win_id: u64) {
        let (lock, _) = &*self.slot;
        if let Ok(mut guard) = lock.lock() {
            if guard
                .pending
                .as_ref()
                .map(|(_, req)| req.win_id == win_id)
                .unwrap_or(false)
            {
                guard.pending = None;
            }
        }
    }
}

impl Drop for LiveSuggestWorker {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.slot;
        if let Ok(mut guard) = lock.lock() {
            guard.shutdown = true;
            guard.pending = None;
            cvar.notify_one();
        }
    }
}

fn build_suggest_http_agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_millis(2500)))
        .http_status_as_error(false)
        .build()
        .new_agent()
}

pub fn fetch_live_suggestions(
    agent: &ureq::Agent,
    suggest_endpoint_template: &str,
    search_term: &str,
    max_items: usize,
) -> Vec<String> {
    let encoded = percent_encode_query(search_term.trim());
    let url = suggest_endpoint_template.replace("{}", &encoded);
    const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/135.0.0.0 Safari/537.36";

    let Ok(mut resp) = agent
        .get(&url)
        .header("User-Agent", UA)
        .header("Accept", "application/json, text/plain, */*")
        .header("Accept-Language", "fr-FR,fr;q=0.9,en;q=0.8")
        .call()
    else {
        return Vec::new();
    };

    if resp.status().as_u16() != 200 {
        return Vec::new();
    }

    let mut bytes = Vec::new();
    let reader = resp.body_mut().as_reader();
    if reader.take(SUGGEST_MAX_BODY_BYTES).read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    let body = String::from_utf8_lossy(&bytes);
    parse_suggest_response(&body, search_term, max_items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_keywords_include_yt_gh_w_and_normalize_cleanly() {
        let defaults = default_search_keywords();
        assert!(defaults.iter().any(|k| k.keyword == "@yt" && k.suggest_url.is_some()));
        assert!(defaults.iter().any(|k| k.keyword == "@gh"));
        assert!(defaults.iter().any(|k| k.keyword == "@w" && k.suggest_url.is_some()));

        let custom = normalize_search_keyword(
            "NPM",
            "npm",
            "https://www.npmjs.com/search?q=%s",
            None,
        )
        .expect("valid custom keyword");
        assert_eq!(custom.keyword, "@npm");
        assert_eq!(custom.url_template, "https://www.npmjs.com/search?q={}");
        assert!(custom.suggest_url.is_none());

        // Auto-infers Wikipedia suggest endpoint for English Wikipedia
        let enw = normalize_search_keyword(
            "@enw",
            "Wikipedia EN",
            "https://en.wikipedia.org/w/index.php?search=%s",
            None,
        )
        .expect("valid enw keyword");
        assert_eq!(
            enw.suggest_url.as_deref(),
            Some("https://en.wikipedia.org/w/api.php?action=opensearch&format=json&limit=6&search={}")
        );

        // Rejects unsafe schemes or missing placeholder
        assert!(normalize_search_keyword("@bad", "Bad", "javascript:alert({})", None).is_none());
        assert!(normalize_search_keyword("@bad", "Bad", "https://example.com/search", None).is_none());
        assert!(normalize_search_keyword("bad space", "Bad", "https://example.com/?q={}", None).is_none());
    }

    #[test]
    fn keyword_parsing_matching_and_resolution_work() {
        let keywords = default_search_keywords();

        let (kw, term) = parse_keyword_query("@yt rust webview", &keywords).expect("parse @yt");
        assert_eq!(kw.keyword, "@yt");
        assert_eq!(term, "rust webview");

        let (kw2, term2) = parse_keyword_query("@GH   tauri-apps/wry ", &keywords).expect("case-insensitive @gh");
        assert_eq!(kw2.keyword, "@gh");
        assert_eq!(term2, "tauri-apps/wry");

        // Typing "@g" without space must NOT trigger "@g" query yet (user may be typing "@gh")
        assert!(parse_keyword_query("@g", &keywords).is_none());
        let hints = match_keyword_hints("@g", &keywords, 8);
        assert_eq!(hints[0].keyword, "@g");
        assert!(hints.iter().any(|k| k.keyword == "@gh"));

        // Typing "@" lists all keywords
        assert_eq!(match_keyword_hints("@", &keywords, 20).len(), keywords.len());

        // Full resolution
        assert_eq!(
            resolve_keyword_address("@yt rust async", &keywords).as_deref(),
            Some("https://www.youtube.com/results?search_query=rust+async")
        );
        assert_eq!(
            resolve_keyword_address("@w Rust", &keywords).as_deref(),
            Some("https://fr.wikipedia.org/w/index.php?search=Rust")
        );
        assert_eq!(
            resolve_keyword_address("@gh", &keywords).as_deref(),
            Some("https://github.com/")
        );
        assert!(resolve_keyword_address("rust async", &keywords).is_none());
    }

    #[test]
    fn live_suggestion_eligibility_filters_urls_paths_and_credentials() {
        assert!(should_fetch_live_suggestions("rust webview2"));
        assert!(should_fetch_live_suggestions("météo paris"));
        assert!(should_fetch_live_suggestions("ru"));

        assert!(!should_fetch_live_suggestions("r")); // too short
        assert!(!should_fetch_live_suggestions("https://github.com/rust"));
        assert!(!should_fetch_live_suggestions("http://example.com"));
        assert!(!should_fetch_live_suggestions("chromanion://settings"));
        assert!(!should_fetch_live_suggestions("github.com"));
        assert!(!should_fetch_live_suggestions("localhost:3000"));
        assert!(!should_fetch_live_suggestions("127.0.0.1:8080"));
        assert!(!should_fetch_live_suggestions("C:\\Users\\Alex\\doc.txt"));
        assert!(!should_fetch_live_suggestions("alice@example.com"));
        assert!(!should_fetch_live_suggestions("user:pass@host.local"));
    }

    #[test]
    fn parse_suggest_response_supports_opensearch_ddg_and_qwant() {
        // OpenSearch JSON (Google, DuckDuckGo type=list, Brave, Wikipedia, YouTube, Bing)
        let google = r#"["rust",["rust","rust lang","rust book","Rust Lang","rustlings"]]"#;
        assert_eq!(
            parse_suggest_response(google, "rust", 6),
            vec!["rust lang", "rust book", "rustlings"]
        );

        // DuckDuckGo object array
        let ddg = r#"[{"phrase":"chromanion"},{"phrase":"chromium"},{"phrase":"chrome"}]"#;
        assert_eq!(
            parse_suggest_response(ddg, "chrom", 2),
            vec!["chromanion", "chromium"]
        );

        // Qwant v3
        let qwant = r#"{"status":"success","data":{"items":[{"value":"paris meteo"},{"value":"paris jo"}]}}"#;
        assert_eq!(
            parse_suggest_response(qwant, "paris", 5),
            vec!["paris meteo", "paris jo"]
        );

        // Invalid JSON degrades gracefully
        assert!(parse_suggest_response("not json", "test", 5).is_empty());
    }

    #[test]
    fn infer_suggest_endpoint_covers_major_engines() {
        assert!(infer_suggest_endpoint_for_template("https://www.google.com/search?q={}").is_some());
        assert!(infer_suggest_endpoint_for_template("https://duckduckgo.com/?q={}").is_some());
        assert!(infer_suggest_endpoint_for_template("https://www.qwant.com/?q={}").is_some());
        assert!(infer_suggest_endpoint_for_template("https://search.brave.com/search?q={}").is_some());
        assert!(infer_suggest_endpoint_for_template("https://www.ecosia.org/search?q={}").is_some());
        assert!(infer_suggest_endpoint_for_template("https://www.startpage.com/do/dsearch?query={}").is_some());
        assert!(infer_suggest_endpoint_for_template("https://kagi.com/search?q={}").is_some());
        assert!(infer_suggest_endpoint_for_template("https://fr.wikipedia.org/w/index.php?search={}").is_some());
        assert!(infer_suggest_endpoint_for_template("https://www.youtube.com/results?search_query={}").is_some());
        assert!(infer_suggest_endpoint_for_template("https://github.com/search?q={}").is_none());
    }

    #[test]
    fn suggestion_cache_returns_hits_and_bounds_size() {
        let mut cache = SuggestionCache::new();
        assert!(cache.get("https://ep/?q={}", "rust").is_none());
        cache.insert("https://ep/?q={}", "Rust", vec!["rust lang".to_string()]);
        assert_eq!(
            cache.get("https://ep/?q={}", "rust"),
            Some(vec!["rust lang".to_string()])
        );
        cache.clear();
        assert!(cache.get("https://ep/?q={}", "rust").is_none());
    }
}
