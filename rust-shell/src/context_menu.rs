use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};
use wry::WebView;

/// Primary WebView2 target kind for a right-click gesture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextTargetKind {
    Page,
    Image,
    SelectedText,
    Audio,
    Video,
}

impl ContextTargetKind {
    pub fn media_type_str(self) -> Option<&'static str> {
        match self {
            ContextTargetKind::Image => Some("image"),
            ContextTargetKind::Video => Some("video"),
            ContextTargetKind::Audio => Some("audio"),
            ContextTargetKind::Page | ContextTargetKind::SelectedText => None,
        }
    }
}

/// Snapshot of the right-clicked DOM target extracted from `ICoreWebView2ContextMenuTarget`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextMenuTargetInfo {
    pub kind: ContextTargetKind,
    pub is_editable: bool,
    pub is_main_frame: bool,
    pub page_url: String,
    pub frame_url: Option<String>,
    pub link_url: Option<String>,
    pub link_text: Option<String>,
    pub src_url: Option<String>,
    pub selection_text: Option<String>,
}

impl ContextMenuTargetInfo {
    pub fn has_selection(&self) -> bool {
        self.selection_text
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false)
    }

    pub fn document_url(&self) -> &str {
        self.frame_url
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(self.page_url.as_str())
    }

    pub fn target_url(&self) -> Option<&str> {
        self.link_url
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| self.src_url.as_deref().filter(|s| !s.is_empty()))
    }

    /// Builds the official Chrome `chrome.contextMenus.OnClickData` JSON object.
    pub fn to_chrome_on_click_data(
        &self,
        menu_item_id: Value,
        parent_menu_item_id: Option<Value>,
        was_checked: Option<bool>,
        checked: Option<bool>,
    ) -> Value {
        let mut obj = serde_json::Map::new();
        obj.insert("menuItemId".to_string(), menu_item_id);
        if let Some(parent) = parent_menu_item_id {
            obj.insert("parentMenuItemId".to_string(), parent);
        }
        if let Some(media) = self.kind.media_type_str() {
            obj.insert("mediaType".to_string(), json!(media));
        }
        if let Some(ref link) = self.link_url {
            if !link.is_empty() {
                obj.insert("linkUrl".to_string(), json!(link));
            }
        }
        if let Some(ref src) = self.src_url {
            if !src.is_empty() {
                obj.insert("srcUrl".to_string(), json!(src));
            }
        }
        if !self.page_url.is_empty() {
            obj.insert("pageUrl".to_string(), json!(self.page_url));
        }
        if let Some(ref frame) = self.frame_url {
            if !frame.is_empty() {
                obj.insert("frameUrl".to_string(), json!(frame));
            }
        } else if !self.page_url.is_empty() {
            obj.insert("frameUrl".to_string(), json!(self.page_url));
        }
        obj.insert("frameId".to_string(), json!(if self.is_main_frame { 0 } else { 1 }));
        if let Some(ref sel) = self.selection_text {
            if !sel.is_empty() {
                obj.insert("selectionText".to_string(), json!(sel));
            }
        }
        obj.insert("editable".to_string(), json!(self.is_editable));
        if let Some(wc) = was_checked {
            obj.insert("wasChecked".to_string(), json!(wc));
        }
        if let Some(c) = checked {
            obj.insert("checked".to_string(), json!(c));
        }
        Value::Object(obj)
    }
}

/// Chrome `chrome.contextMenus.ItemType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtMenuItemType {
    Normal,
    Checkbox,
    Radio,
    Separator,
}

impl ExtMenuItemType {
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.unwrap_or("normal").to_ascii_lowercase().as_str() {
            "checkbox" => Self::Checkbox,
            "radio" => Self::Radio,
            "separator" => Self::Separator,
            _ => Self::Normal,
        }
    }
}

/// Typed representation of a `chrome.contextMenus` item registered by an extension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtContextMenuItem {
    pub id: String,
    pub id_is_numeric: bool,
    pub parent_id: Option<String>,
    pub title: String,
    pub item_type: ExtMenuItemType,
    pub contexts: Vec<String>,
    pub checked: bool,
    pub enabled: bool,
    pub visible: bool,
    pub document_url_patterns: Option<Vec<String>>,
    pub target_url_patterns: Option<Vec<String>>,
}

fn value_to_menu_id(val: &Value) -> Option<(String, bool)> {
    if let Some(s) = val.as_str() {
        if !s.is_empty() {
            return Some((s.to_string(), false));
        }
    } else if let Some(n) = val.as_i64() {
        return Some((n.to_string(), true));
    } else if let Some(n) = val.as_u64() {
        return Some((n.to_string(), true));
    }
    None
}

fn parse_string_list(val: Option<&Value>) -> Option<Vec<String>> {
    let arr = val?.as_array()?;
    let items: Vec<String> = arr
        .iter()
        .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .collect();
    Some(items)
}

impl ExtContextMenuItem {
    pub fn from_create_props(val: &Value) -> Option<Self> {
        let obj = val.as_object()?;
        let (id, id_is_numeric) = obj.get("id").and_then(value_to_menu_id)?;
        let parent_id = obj
            .get("parentId")
            .and_then(value_to_menu_id)
            .map(|(p, _)| p);
        let item_type = ExtMenuItemType::parse(obj.get("type").and_then(|v| v.as_str()));
        let title = obj
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let contexts = parse_string_list(obj.get("contexts"))
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| vec!["page".to_string()]);
        let checked = obj.get("checked").and_then(|v| v.as_bool()).unwrap_or(false);
        let enabled = obj.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
        let visible = obj.get("visible").and_then(|v| v.as_bool()).unwrap_or(true);
        let document_url_patterns = parse_string_list(obj.get("documentUrlPatterns"));
        let target_url_patterns = parse_string_list(obj.get("targetUrlPatterns"));

        Some(Self {
            id,
            id_is_numeric,
            parent_id,
            title,
            item_type,
            contexts,
            checked,
            enabled,
            visible,
            document_url_patterns,
            target_url_patterns,
        })
    }

    pub fn apply_update_props(&mut self, props: &Value) {
        let Some(obj) = props.as_object() else {
            return;
        };
        if let Some(t) = obj.get("type").and_then(|v| v.as_str()) {
            self.item_type = ExtMenuItemType::parse(Some(t));
        }
        if let Some(title) = obj.get("title").and_then(|v| v.as_str()) {
            self.title = title.to_string();
        }
        if let Some(parent_val) = obj.get("parentId") {
            if parent_val.is_null() {
                self.parent_id = None;
            } else if let Some((p, _)) = value_to_menu_id(parent_val) {
                if p != self.id {
                    self.parent_id = Some(p);
                }
            }
        }
        if let Some(contexts) = parse_string_list(obj.get("contexts")) {
            if !contexts.is_empty() {
                self.contexts = contexts;
            }
        }
        if let Some(checked) = obj.get("checked").and_then(|v| v.as_bool()) {
            self.checked = checked;
        }
        if let Some(enabled) = obj.get("enabled").and_then(|v| v.as_bool()) {
            self.enabled = enabled;
        }
        if let Some(visible) = obj.get("visible").and_then(|v| v.as_bool()) {
            self.visible = visible;
        }
        if obj.contains_key("documentUrlPatterns") {
            self.document_url_patterns = parse_string_list(obj.get("documentUrlPatterns"));
        }
        if obj.contains_key("targetUrlPatterns") {
            self.target_url_patterns = parse_string_list(obj.get("targetUrlPatterns"));
        }
    }

    pub fn id_json(&self) -> Value {
        if self.id_is_numeric {
            if let Ok(n) = self.id.parse::<i64>() {
                return json!(n);
            }
        }
        json!(self.id)
    }

    /// Removes `target_id` and all of its descendant menu items (matching Chrome `contextMenus.remove`).
    pub fn remove_with_descendants(items: &mut Vec<ExtContextMenuItem>, target_id: &str) {
        let mut to_remove: HashSet<String> = HashSet::new();
        to_remove.insert(target_id.to_string());
        loop {
            let before = to_remove.len();
            for item in items.iter() {
                if let Some(ref pid) = item.parent_id {
                    if to_remove.contains(pid) {
                        to_remove.insert(item.id.clone());
                    }
                }
            }
            if to_remove.len() == before {
                break;
            }
        }
        items.retain(|it| !to_remove.contains(&it.id));
    }

    /// Updates checkbox/radio state when an extension menu item is clicked.
    /// Returns `(id_json, parent_id_json, was_checked, checked)` if the item exists.
    pub fn apply_click_state(
        items: &mut [ExtContextMenuItem],
        target_id: &str,
    ) -> Option<(Value, Option<Value>, Option<bool>, Option<bool>)> {
        let idx = items.iter().position(|it| it.id == target_id)?;
        let id_json = items[idx].id_json();
        let parent_id = items[idx].parent_id.clone();
        let parent_id_json = parent_id.as_ref().map(|pid| {
            items
                .iter()
                .find(|it| it.id == *pid)
                .map(|p| p.id_json())
                .unwrap_or_else(|| json!(pid))
        });

        match items[idx].item_type {
            ExtMenuItemType::Checkbox => {
                let was = items[idx].checked;
                items[idx].checked = !was;
                Some((id_json, parent_id_json, Some(was), Some(!was)))
            }
            ExtMenuItemType::Radio => {
                let was = items[idx].checked;
                // Radio groups are contiguous radio items sharing the same `parent_id`
                let sibling_indices: Vec<usize> = items
                    .iter()
                    .enumerate()
                    .filter(|(_, it)| it.parent_id == parent_id)
                    .map(|(i, _)| i)
                    .collect();
                if let Some(pos_in_sibs) = sibling_indices.iter().position(|&i| i == idx) {
                    // Walk backwards while contiguous Radio
                    let mut start = pos_in_sibs;
                    while start > 0
                        && items[sibling_indices[start - 1]].item_type == ExtMenuItemType::Radio
                    {
                        start -= 1;
                    }
                    // Walk forwards while contiguous Radio
                    let mut end = pos_in_sibs;
                    while end + 1 < sibling_indices.len()
                        && items[sibling_indices[end + 1]].item_type == ExtMenuItemType::Radio
                    {
                        end += 1;
                    }
                    for &si in &sibling_indices[start..=end] {
                        items[si].checked = si == idx;
                    }
                } else {
                    items[idx].checked = true;
                }
                Some((id_json, parent_id_json, Some(was), Some(true)))
            }
            ExtMenuItemType::Normal | ExtMenuItemType::Separator => {
                Some((id_json, parent_id_json, None, None))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextWorkspaceInfo {
    pub id: u64,
    pub name: String,
    pub icon: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, Default)]
pub struct WindowMenuState {
    pub is_private: bool,
    pub workspaces: Vec<ContextWorkspaceInfo>,
}

#[derive(Debug, Clone)]
pub struct ExtensionMenuSnapshot {
    pub ext_key: String,
    pub ext_name: String,
    pub icon_png: Option<Vec<u8>>,
    pub allow_in_private: bool,
    pub items: Vec<ExtContextMenuItem>,
}

/// Shared state read synchronously inside WebView2's `ContextMenuRequested` handler.
#[derive(Debug, Clone, Default)]
pub struct ContextMenuSharedState {
    pub search_engine_name: String,
    pub windows: HashMap<u64, WindowMenuState>,
    pub tab_locations: HashMap<u64, (u64, u64)>,
    pub bookmarked_urls: HashSet<String>,
    pub extensions: Vec<ExtensionMenuSnapshot>,
}

/// Action dispatched back to the main `tao` event loop when the user clicks a custom menu item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextMenuAction {
    OpenLinkInNewTab {
        url: String,
        background: bool,
    },
    OpenLinkInQuickPeek {
        url: String,
    },
    OpenLinkInSplitView {
        url: String,
    },
    OpenLinkInWorkspace {
        url: String,
        workspace_id: u64,
    },
    OpenLinkInNewWorkspace {
        url: String,
    },
    OpenLinkInNewWindow {
        url: String,
    },
    OpenLinkInPrivateWindow {
        url: String,
    },
    SearchSelection {
        query: String,
    },
    OpenSelectionUrl {
        url: String,
    },
    OpenMediaInNewTab {
        url: String,
    },
    ToggleVideoPip,
    ToggleBookmarkPage {
        url: String,
    },
    BookmarkLink {
        url: String,
        title: String,
    },
    InspectElement {
        x: i32,
        y: i32,
    },
    OpenScreenshotTool,
    ExtensionItemClicked {
        ext_key: String,
        menu_item_id: String,
        target: ContextMenuTargetInfo,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannedItemKind {
    Command { action: ContextMenuAction },
    Checkbox { checked: bool, action: ContextMenuAction },
    Radio { checked: bool, action: ContextMenuAction },
    Submenu { children: Vec<PlannedMenuItem> },
    Separator,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedMenuItem {
    pub label: String,
    pub enabled: bool,
    pub icon_png: Option<Vec<u8>>,
    pub kind: PlannedItemKind,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContextMenuPlan {
    /// Items inserted at the top of the native WebView2 menu (links, media, search selection).
    pub top_items: Vec<PlannedMenuItem>,
    /// Items inserted before DevTools / View Source (page bookmark/private + extension menus).
    pub bottom_items: Vec<PlannedMenuItem>,
}

fn is_web_url(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

fn is_media_openable_url(url: &str) -> bool {
    is_web_url(url) || url.starts_with("data:") || url.starts_with("blob:")
}

/// Escapes `&` into `&&` so Windows/WebView2 doesn't interpret dynamic text as a mnemonic key.
pub fn escape_menu_mnemonic(raw: &str) -> String {
    raw.replace('&', "&&")
}

/// Collapses whitespace/newlines and truncates long snippets for menu labels.
pub fn format_snippet(raw: &str, max_chars: usize) -> String {
    let mut collapsed = String::with_capacity(raw.len().min(max_chars + 8));
    let mut prev_space = true;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                collapsed.push(' ');
                prev_space = true;
            }
        } else {
            collapsed.push(ch);
            prev_space = false;
        }
    }
    let trimmed = collapsed.trim();
    let count = trimmed.chars().count();
    if count <= max_chars {
        trimmed.to_string()
    } else {
        let cut: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{}…", cut.trim_end())
    }
}

/// Replaces `%s` placeholders in `chrome.contextMenus` item titles with the formatted selection.
pub fn format_extension_title(title: &str, selection: Option<&str>) -> String {
    let formatted = if title.contains("%s") {
        let replacement = selection
            .map(|s| format_snippet(s, 32))
            .unwrap_or_default();
        title.replace("%s", &replacement)
    } else {
        title.to_string()
    };
    escape_menu_mnemonic(&formatted)
}

/// Checks if a selected text snippet looks like a directly navigable URL (like Chrome's "Go to ...").
pub fn looks_like_navigable_url(selection: &str) -> Option<String> {
    let trimmed = selection.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 || trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let rest = trimmed.split_once("://").map(|(_, r)| r).unwrap_or("");
        if rest.contains('.') || rest.starts_with("localhost") {
            return Some(trimmed.to_string());
        }
        return None;
    }
    let host = trimmed
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') || !host.contains('.') {
        return None;
    }
    if !host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
    {
        return None;
    }
    let lower_host = host.to_ascii_lowercase();
    if lower_host.starts_with("www.") {
        return Some(format!("https://{trimmed}"));
    }
    let tld = lower_host.rsplit('.').next().unwrap_or("");
    const COMMON_TLDS: &[&str] = &[
        "com", "org", "net", "fr", "io", "dev", "app", "edu", "gov", "co", "eu", "uk", "de",
        "es", "it", "ca", "ch", "be", "nl", "ai", "gg", "me", "tv", "info", "xyz", "tech",
        "cloud", "site", "online", "shop", "store", "wiki", "news", "blog",
    ];
    if COMMON_TLDS.contains(&tld) {
        return Some(format!("https://{trimmed}"));
    }
    None
}

/// Matches a URL against a Chrome extension match pattern (`<all_urls>`, `*://*.example.com/*`, etc.).
pub fn matches_url_pattern(pattern: &str, url: &str) -> bool {
    let pat = pattern.trim();
    if pat.is_empty() || url.is_empty() {
        return false;
    }
    if pat == "<all_urls>" {
        return url.starts_with("http://")
            || url.starts_with("https://")
            || url.starts_with("file://")
            || url.starts_with("ftp://")
            || url.starts_with("urn:");
    }
    let Some((pat_scheme, pat_rest)) = pat.split_once("://") else {
        return false;
    };
    let Some((url_scheme, url_rest)) = url.split_once("://") else {
        return false;
    };
    let url_scheme_low = url_scheme.to_ascii_lowercase();
    let pat_scheme_low = pat_scheme.to_ascii_lowercase();
    let scheme_ok = if pat_scheme_low == "*" {
        url_scheme_low == "http" || url_scheme_low == "https"
    } else {
        pat_scheme_low == url_scheme_low
    };
    if !scheme_ok {
        return false;
    }

    let (pat_host, pat_path) = match pat_rest.find('/') {
        Some(idx) => (&pat_rest[..idx], &pat_rest[idx..]),
        None => (pat_rest, "/*"),
    };
    let (url_authority, url_path) = match url_rest.find('/') {
        Some(idx) => (&url_rest[..idx], &url_rest[idx..]),
        None => (url_rest, "/"),
    };
    let url_host = url_authority
        .rsplit('@')
        .next()
        .unwrap_or(url_authority)
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();

    let pat_host_low = pat_host.to_ascii_lowercase();
    let host_ok = if pat_host_low.is_empty() && pat_scheme_low == "file" {
        true
    } else if pat_host_low == "*" {
        !url_host.is_empty()
    } else if let Some(suffix) = pat_host_low.strip_prefix("*.") {
        url_host == suffix || url_host.ends_with(&format!(".{suffix}"))
    } else {
        url_host == pat_host_low
    };
    if !host_ok {
        return false;
    }

    // Strip fragment from URL path for Chrome match patterns
    let url_path_no_frag = url_path.split('#').next().unwrap_or(url_path);
    wildcard_match(pat_path, url_path_no_frag)
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_pi, mut star_ti) = (None, 0usize);

    while ti < t.len() {
        if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            pi += 1;
            star_ti = ti;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Evaluates whether a `chrome.contextMenus` item's `contexts` list matches the clicked target.
pub fn matches_contexts(contexts: &[String], target: &ContextMenuTargetInfo) -> bool {
    let has_link = target.link_url.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
    let has_selection = target.has_selection();
    let is_editable = target.is_editable;
    let is_image = target.kind == ContextTargetKind::Image;
    let is_video = target.kind == ContextTargetKind::Video;
    let is_audio = target.kind == ContextTargetKind::Audio;
    let is_frame = !target.is_main_frame;
    let is_plain_page =
        !has_link && !has_selection && !is_editable && !is_image && !is_video && !is_audio && !is_frame;

    for raw in contexts {
        match raw.to_ascii_lowercase().as_str() {
            "all" => return true,
            "page" if is_plain_page => return true,
            "frame" if is_frame => return true,
            "selection" if has_selection => return true,
            "link" if has_link => return true,
            "editable" if is_editable => return true,
            "image" if is_image => return true,
            "video" if is_video => return true,
            "audio" if is_audio => return true,
            // Toolbar-only contexts (`action`, `browser_action`, `page_action`, `launcher`) never match page clicks
            _ => {}
        }
    }
    false
}

fn item_matches_url_filters(item: &ExtContextMenuItem, target: &ContextMenuTargetInfo) -> bool {
    if let Some(ref doc_pats) = item.document_url_patterns {
        if !doc_pats.is_empty() {
            let doc_url = target.document_url();
            if !doc_pats.iter().any(|p| matches_url_pattern(p, doc_url)) {
                return false;
            }
        }
    }
    if let Some(ref target_pats) = item.target_url_patterns {
        if !target_pats.is_empty() {
            let Some(t_url) = target.target_url() else {
                return false;
            };
            if !target_pats.iter().any(|p| matches_url_pattern(p, t_url)) {
                return false;
            }
        }
    }
    true
}

fn clean_separators(items: Vec<PlannedMenuItem>) -> Vec<PlannedMenuItem> {
    let mut out: Vec<PlannedMenuItem> = Vec::with_capacity(items.len());
    for item in items {
        let is_sep = matches!(item.kind, PlannedItemKind::Separator);
        if is_sep {
            if out.is_empty() || matches!(out.last().map(|x| &x.kind), Some(PlannedItemKind::Separator)) {
                continue;
            }
        }
        out.push(item);
    }
    while matches!(out.last().map(|x| &x.kind), Some(PlannedItemKind::Separator)) {
        out.pop();
    }
    out
}

fn build_extension_subtree(
    ext: &ExtensionMenuSnapshot,
    parent_id: Option<&str>,
    target: &ContextMenuTargetInfo,
    depth: usize,
) -> Vec<PlannedMenuItem> {
    if depth > 6 {
        return Vec::new();
    }
    let mut result = Vec::new();

    for item in &ext.items {
        if item.parent_id.as_deref() != parent_id || !item.visible {
            continue;
        }
        if item.item_type == ExtMenuItemType::Separator {
            if matches_contexts(&item.contexts, target) && item_matches_url_filters(item, target) {
                result.push(PlannedMenuItem {
                    label: String::new(),
                    enabled: true,
                    icon_png: None,
                    kind: PlannedItemKind::Separator,
                });
            }
            continue;
        }

        let children = build_extension_subtree(ext, Some(item.id.as_str()), target, depth + 1);
        let has_children = !children.is_empty();
        let has_declared_children = ext
            .items
            .iter()
            .any(|other| other.parent_id.as_deref() == Some(item.id.as_str()));

        let self_matches =
            matches_contexts(&item.contexts, target) && item_matches_url_filters(item, target);

        if has_children {
            // Keep parent folder whenever at least one child matched (as long as document URL filter allows it)
            if item_matches_url_filters(item, target) {
                let label = format_extension_title(&item.title, target.selection_text.as_deref());
                result.push(PlannedMenuItem {
                    label: if label.is_empty() {
                        escape_menu_mnemonic(&ext.ext_name)
                    } else {
                        label
                    },
                    enabled: item.enabled,
                    icon_png: None,
                    kind: PlannedItemKind::Submenu { children },
                });
            }
        } else if !has_declared_children && self_matches {
            let label = format_extension_title(&item.title, target.selection_text.as_deref());
            if label.is_empty() {
                continue;
            }
            let action = ContextMenuAction::ExtensionItemClicked {
                ext_key: ext.ext_key.clone(),
                menu_item_id: item.id.clone(),
                target: target.clone(),
            };
            let kind = match item.item_type {
                ExtMenuItemType::Checkbox => PlannedItemKind::Checkbox {
                    checked: item.checked,
                    action,
                },
                ExtMenuItemType::Radio => PlannedItemKind::Radio {
                    checked: item.checked,
                    action,
                },
                ExtMenuItemType::Normal | ExtMenuItemType::Separator => {
                    PlannedItemKind::Command { action }
                }
            };
            result.push(PlannedMenuItem {
                label,
                enabled: item.enabled,
                icon_png: None,
                kind,
            });
        }
    }

    clean_separators(result)
}

fn build_extension_top_item(
    ext: &ExtensionMenuSnapshot,
    target: &ContextMenuTargetInfo,
) -> Option<PlannedMenuItem> {
    let mut roots = build_extension_subtree(ext, None, target, 0);
    if roots.is_empty() {
        return None;
    }
    let ext_label = escape_menu_mnemonic(&ext.ext_name);
    if roots.len() == 1 {
        let mut sole = roots.remove(0);
        match &sole.kind {
            PlannedItemKind::Submenu { .. } => {
                // Avoid double-nesting `Bitwarden > Bitwarden > ...` when the sole root is already named after the extension
                if sole.label.eq_ignore_ascii_case(&ext_label)
                    || sole
                        .label
                        .to_ascii_lowercase()
                        .contains(&ext_label.to_ascii_lowercase())
                {
                    sole.icon_png = ext.icon_png.clone();
                    return Some(sole);
                }
                return Some(PlannedMenuItem {
                    label: ext_label,
                    enabled: true,
                    icon_png: ext.icon_png.clone(),
                    kind: PlannedItemKind::Submenu {
                        children: vec![sole],
                    },
                });
            }
            _ => {
                sole.icon_png = ext.icon_png.clone();
                return Some(sole);
            }
        }
    }

    Some(PlannedMenuItem {
        label: ext_label,
        enabled: true,
        icon_png: ext.icon_png.clone(),
        kind: PlannedItemKind::Submenu { children: roots },
    })
}

/// Computes the complete Chromanion + `chrome.contextMenus` menu plan for a right-click target.
pub fn build_custom_menu_plan(
    shared: &ContextMenuSharedState,
    tab_id: u64,
    target: &ContextMenuTargetInfo,
) -> ContextMenuPlan {
    let mut plan = ContextMenuPlan::default();

    let (win_state, current_ws_id) = shared
        .tab_locations
        .get(&tab_id)
        .and_then(|&(wid, ws_id)| shared.windows.get(&wid).map(|w| (w, Some(ws_id))))
        .map(|(w, ws)| (Some(w), ws))
        .unwrap_or((None, None));
    let is_private = win_state.map(|w| w.is_private).unwrap_or(false);

    // 1. Link actions at the very top of the menu
    if let Some(link_url) = target.link_url.as_deref().filter(|u| is_web_url(u)) {
        plan.top_items.push(PlannedMenuItem {
            label: "Ouvrir le lien dans un nouvel onglet".to_string(),
            enabled: true,
            icon_png: None,
            kind: PlannedItemKind::Command {
                action: ContextMenuAction::OpenLinkInNewTab {
                    url: link_url.to_string(),
                    background: true,
                },
            },
        });
        plan.top_items.push(PlannedMenuItem {
            label: "Aperçu Éclair (Alt+clic)".to_string(),
            enabled: true,
            icon_png: None,
            kind: PlannedItemKind::Command {
                action: ContextMenuAction::OpenLinkInQuickPeek {
                    url: link_url.to_string(),
                },
            },
        });
        plan.top_items.push(PlannedMenuItem {
            label: "Ouvrir le lien dans la vue scindée".to_string(),
            enabled: true,
            icon_png: None,
            kind: PlannedItemKind::Command {
                action: ContextMenuAction::OpenLinkInSplitView {
                    url: link_url.to_string(),
                },
            },
        });

        // "Ouvrir le lien dans un espace" (normal windows only)
        if !is_private {
            if let Some(ws_list) = win_state.map(|w| &w.workspaces) {
                let mut ws_children: Vec<PlannedMenuItem> = Vec::new();
                for ws in ws_list {
                    if Some(ws.id) == current_ws_id {
                        continue;
                    }
                    let label = if ws.icon.trim().is_empty() {
                        escape_menu_mnemonic(&ws.name)
                    } else {
                        format!("{} {}", ws.icon.trim(), escape_menu_mnemonic(&ws.name))
                    };
                    ws_children.push(PlannedMenuItem {
                        label,
                        enabled: true,
                        icon_png: None,
                        kind: PlannedItemKind::Command {
                            action: ContextMenuAction::OpenLinkInWorkspace {
                                url: link_url.to_string(),
                                workspace_id: ws.id,
                            },
                        },
                    });
                }
                if !ws_children.is_empty() {
                    ws_children.push(PlannedMenuItem {
                        label: String::new(),
                        enabled: true,
                        icon_png: None,
                        kind: PlannedItemKind::Separator,
                    });
                }
                ws_children.push(PlannedMenuItem {
                    label: "＋ Nouvel espace".to_string(),
                    enabled: true,
                    icon_png: None,
                    kind: PlannedItemKind::Command {
                        action: ContextMenuAction::OpenLinkInNewWorkspace {
                            url: link_url.to_string(),
                        },
                    },
                });
                plan.top_items.push(PlannedMenuItem {
                    label: "Ouvrir le lien dans un espace".to_string(),
                    enabled: true,
                    icon_png: None,
                    kind: PlannedItemKind::Submenu {
                        children: ws_children,
                    },
                });
            }
        }

        if is_private {
            plan.top_items.push(PlannedMenuItem {
                label: "Ouvrir le lien dans une nouvelle fenêtre privée".to_string(),
                enabled: true,
                icon_png: None,
                kind: PlannedItemKind::Command {
                    action: ContextMenuAction::OpenLinkInPrivateWindow {
                        url: link_url.to_string(),
                    },
                },
            });
        } else {
            plan.top_items.push(PlannedMenuItem {
                label: "Ouvrir le lien dans une nouvelle fenêtre".to_string(),
                enabled: true,
                icon_png: None,
                kind: PlannedItemKind::Command {
                    action: ContextMenuAction::OpenLinkInNewWindow {
                        url: link_url.to_string(),
                    },
                },
            });
            plan.top_items.push(PlannedMenuItem {
                label: "Ouvrir le lien dans une fenêtre privée".to_string(),
                enabled: true,
                icon_png: None,
                kind: PlannedItemKind::Command {
                    action: ContextMenuAction::OpenLinkInPrivateWindow {
                        url: link_url.to_string(),
                    },
                },
            });
        }

        let link_title = target
            .link_text
            .as_deref()
            .map(|s| format_snippet(s, 80))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| link_url.to_string());
        plan.top_items.push(PlannedMenuItem {
            label: "Ajouter le lien aux favoris".to_string(),
            enabled: true,
            icon_png: None,
            kind: PlannedItemKind::Command {
                action: ContextMenuAction::BookmarkLink {
                    url: link_url.to_string(),
                    title: link_title,
                },
            },
        });
    }

    // 2. Media actions (image / video / audio)
    if let Some(src_url) = target.src_url.as_deref().filter(|u| is_media_openable_url(u)) {
        let media_label = match target.kind {
            ContextTargetKind::Image => Some("Ouvrir l’image dans un nouvel onglet"),
            ContextTargetKind::Video => Some("Ouvrir la vidéo dans un nouvel onglet"),
            ContextTargetKind::Audio => Some("Ouvrir l’audio dans un nouvel onglet"),
            _ => None,
        };
        if let Some(lbl) = media_label {
            if !plan.top_items.is_empty() {
                plan.top_items.push(PlannedMenuItem {
                    label: String::new(),
                    enabled: true,
                    icon_png: None,
                    kind: PlannedItemKind::Separator,
                });
            }
            plan.top_items.push(PlannedMenuItem {
                label: lbl.to_string(),
                enabled: true,
                icon_png: None,
                kind: PlannedItemKind::Command {
                    action: ContextMenuAction::OpenMediaInNewTab {
                        url: src_url.to_string(),
                    },
                },
            });
        }
    }
    if target.kind == ContextTargetKind::Video {
        plan.top_items.push(PlannedMenuItem {
            label: "Image dans l’image (Picture-in-Picture)".to_string(),
            enabled: true,
            icon_png: None,
            kind: PlannedItemKind::Command {
                action: ContextMenuAction::ToggleVideoPip,
            },
        });
    }

    // 3. Text selection actions ("Rechercher « … » avec [Moteur]" + optional "Accéder à « … »")
    if let Some(sel) = target.selection_text.as_deref().filter(|s| !s.trim().is_empty()) {
        if !plan.top_items.is_empty() {
            plan.top_items.push(PlannedMenuItem {
                label: String::new(),
                enabled: true,
                icon_png: None,
                kind: PlannedItemKind::Separator,
            });
        }
        let engine_name = if shared.search_engine_name.trim().is_empty() {
            "Google"
        } else {
            shared.search_engine_name.as_str()
        };
        let snippet = escape_menu_mnemonic(&format_snippet(sel, 32));
        plan.top_items.push(PlannedMenuItem {
            label: format!(
                "Rechercher « {} » avec {}",
                snippet,
                escape_menu_mnemonic(engine_name)
            ),
            enabled: true,
            icon_png: None,
            kind: PlannedItemKind::Command {
                action: ContextMenuAction::SearchSelection {
                    query: sel.trim().to_string(),
                },
            },
        });
        if let Some(nav_url) = looks_like_navigable_url(sel) {
            plan.top_items.push(PlannedMenuItem {
                label: format!("Accéder à « {} »", snippet),
                enabled: true,
                icon_png: None,
                kind: PlannedItemKind::Command {
                    action: ContextMenuAction::OpenSelectionUrl { url: nav_url },
                },
            });
        }
    }

    // 4. Page-level Chromanion actions (when clicking on plain page body, not a link/selection/editable)
    let is_plain_page = target.kind == ContextTargetKind::Page
        && target.link_url.is_none()
        && !target.has_selection()
        && !target.is_editable;
    if is_plain_page && is_web_url(&target.page_url) {
        let is_bookmarked = shared.bookmarked_urls.contains(&target.page_url);
        plan.bottom_items.push(PlannedMenuItem {
            label: if is_bookmarked {
                "Retirer cette page des favoris".to_string()
            } else {
                "Ajouter cette page aux favoris".to_string()
            },
            enabled: true,
            icon_png: None,
            kind: PlannedItemKind::Command {
                action: ContextMenuAction::ToggleBookmarkPage {
                    url: target.page_url.clone(),
                },
            },
        });
        if !is_private {
            plan.bottom_items.push(PlannedMenuItem {
                label: "Ouvrir cette page dans une fenêtre privée".to_string(),
                enabled: true,
                icon_png: None,
                kind: PlannedItemKind::Command {
                    action: ContextMenuAction::OpenLinkInPrivateWindow {
                        url: target.page_url.clone(),
                    },
                },
            });
        }
        plan.bottom_items.push(PlannedMenuItem {
            label: "Capture d’écran…".to_string(),
            enabled: true,
            icon_png: None,
            kind: PlannedItemKind::Command {
                action: ContextMenuAction::OpenScreenshotTool,
            },
        });
    }

    // 5. Chrome Extensions (`chrome.contextMenus`) — in InPrivate windows, only extensions
    // explicitly authorized via `allow_in_private` are included.
    if !shared.extensions.is_empty() {
        let mut ext_items: Vec<PlannedMenuItem> = Vec::new();
        for ext in &shared.extensions {
            if is_private && !ext.allow_in_private {
                continue;
            }
            if let Some(item) = build_extension_top_item(ext, target) {
                ext_items.push(item);
            }
        }
        if !ext_items.is_empty() {
            if !plan.bottom_items.is_empty() {
                plan.bottom_items.push(PlannedMenuItem {
                    label: String::new(),
                    enabled: true,
                    icon_png: None,
                    kind: PlannedItemKind::Separator,
                });
            }
            plan.bottom_items.extend(ext_items);
        }
    }

    plan.top_items = clean_separators(plan.top_items);
    plan.bottom_items = clean_separators(plan.bottom_items);
    plan
}

/// Attaches the native WebView2 `ContextMenuRequested` handler to a content tab WebView.
pub fn attach_webview2_context_menu_handler<F>(
    webview: &WebView,
    tab_id: u64,
    shared: Arc<RwLock<ContextMenuSharedState>>,
    on_action: F,
) -> Result<(), String>
where
    F: Fn(ContextMenuAction) + Send + Sync + 'static,
{
    #[cfg(target_os = "windows")]
    {
        native::attach_context_menu_com(webview, tab_id, shared, Arc::new(on_action))
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (webview, tab_id, shared, on_action);
        Ok(())
    }
}

#[cfg(target_os = "windows")]
mod native {
    use super::*;
    use webview2_com::{
        take_pwstr, ContextMenuRequestedEventHandler, CustomItemSelectedEventHandler,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2ContextMenuItem, ICoreWebView2ContextMenuItemCollection,
            ICoreWebView2ContextMenuTarget, ICoreWebView2Environment9, ICoreWebView2_11,
            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_CHECK_BOX,
            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_RADIO,
            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU,
            COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_AUDIO,
            COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE,
            COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_PAGE,
            COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_SELECTED_TEXT,
            COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO,
        },
    };
    use windows::core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR};
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::Com::{
        IStream, STREAM_SEEK_SET, StructuredStorage::CreateStreamOnHGlobal,
    };
    use wry::WebViewExtWindows;

    /// Built-in Edge/WebView2 menu item names we strip to replace with Chromanion's clean actions.
    const STRIPPED_BUILTIN_NAMES: &[&str] = &[
        "openLinkInNewWindow",
        "openImageInNewWindow",
        "share",
        "webCapture",
        "webSelect",
        "smartActions",
        "searchTheWeb",
        "define",
        "readAloud",
        "translate",
        "createQrCode",
        "magnifyImage",
        "visualSearch",
        "addToCollections",
        "sidebarSearch",
        "askCopilot",
        "copilot",
        "other",
    ];

    fn read_target_info(target: &ICoreWebView2ContextMenuTarget) -> ContextMenuTargetInfo {
        unsafe {
            let mut raw_kind = COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_PAGE;
            let _ = target.Kind(&mut raw_kind);
            let kind = match raw_kind {
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE => ContextTargetKind::Image,
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_SELECTED_TEXT => {
                    ContextTargetKind::SelectedText
                }
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_AUDIO => ContextTargetKind::Audio,
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO => ContextTargetKind::Video,
                _ => ContextTargetKind::Page,
            };

            let mut editable = BOOL(0);
            let _ = target.IsEditable(&mut editable);
            let mut main_frame = BOOL(1);
            let _ = target.IsRequestedForMainFrame(&mut main_frame);

            let read_pwstr = |f: unsafe fn(&ICoreWebView2ContextMenuTarget, *mut PWSTR) -> windows::core::Result<()>| -> String {
                let mut ptr = PWSTR::null();
                if f(target, &mut ptr).is_ok() {
                    take_pwstr(ptr)
                } else {
                    String::new()
                }
            };

            let page_url = read_pwstr(ICoreWebView2ContextMenuTarget::PageUri);
            let frame_raw = read_pwstr(ICoreWebView2ContextMenuTarget::FrameUri);
            let frame_url = if !main_frame.as_bool() && !frame_raw.is_empty() {
                Some(frame_raw)
            } else {
                None
            };

            let mut has_link = BOOL(0);
            let _ = target.HasLinkUri(&mut has_link);
            let link_url = if has_link.as_bool() {
                let s = read_pwstr(ICoreWebView2ContextMenuTarget::LinkUri);
                (!s.is_empty()).then_some(s)
            } else {
                None
            };

            let mut has_link_text = BOOL(0);
            let _ = target.HasLinkText(&mut has_link_text);
            let link_text = if has_link_text.as_bool() {
                let s = read_pwstr(ICoreWebView2ContextMenuTarget::LinkText);
                (!s.is_empty()).then_some(s)
            } else {
                None
            };

            let mut has_src = BOOL(0);
            let _ = target.HasSourceUri(&mut has_src);
            let src_url = if has_src.as_bool() {
                let s = read_pwstr(ICoreWebView2ContextMenuTarget::SourceUri);
                (!s.is_empty()).then_some(s)
            } else {
                None
            };

            let mut has_sel = BOOL(0);
            let _ = target.HasSelection(&mut has_sel);
            let selection_text = if has_sel.as_bool() {
                let s = read_pwstr(ICoreWebView2ContextMenuTarget::SelectionText);
                (!s.is_empty()).then_some(s)
            } else {
                None
            };

            ContextMenuTargetInfo {
                kind,
                is_editable: editable.as_bool(),
                is_main_frame: main_frame.as_bool(),
                page_url,
                frame_url,
                link_url,
                link_text,
                src_url,
                selection_text,
            }
        }
    }

    fn bytes_to_istream(bytes: &[u8]) -> Option<IStream> {
        if bytes.is_empty() || bytes.len() > u32::MAX as usize {
            return None;
        }
        unsafe {
            let stream = CreateStreamOnHGlobal(HGLOBAL(std::ptr::null_mut()), true).ok()?;
            let mut written = 0u32;
            stream
                .Write(
                    bytes.as_ptr() as *const core::ffi::c_void,
                    bytes.len() as u32,
                    Some(&mut written),
                )
                .ok()
                .ok()?;
            stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
            Some(stream)
        }
    }

    fn item_name(item: &ICoreWebView2ContextMenuItem) -> String {
        unsafe {
            let mut ptr = PWSTR::null();
            if item.Name(&mut ptr).is_ok() {
                take_pwstr(ptr)
            } else {
                String::new()
            }
        }
    }

    fn item_is_separator(item: &ICoreWebView2ContextMenuItem) -> bool {
        unsafe {
            let mut kind = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND(0);
            item.Kind(&mut kind).is_ok()
                && kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR
        }
    }

    fn strip_builtin_clutter(items: &ICoreWebView2ContextMenuItemCollection) {
        unsafe {
            let mut count = 0u32;
            if items.Count(&mut count).is_err() {
                return;
            }
            for i in (0..count).rev() {
                if let Ok(item) = items.GetValueAtIndex(i) {
                    let name = item_name(&item);
                    if STRIPPED_BUILTIN_NAMES
                        .iter()
                        .any(|s| s.eq_ignore_ascii_case(&name))
                    {
                        let _ = items.RemoveValueAtIndex(i);
                    }
                }
            }
            cleanup_native_separators(items);
        }
    }

    fn cleanup_native_separators(items: &ICoreWebView2ContextMenuItemCollection) {
        unsafe {
            let mut count = 0u32;
            if items.Count(&mut count).is_err() || count == 0 {
                return;
            }
            // Remove consecutive separators
            let mut prev_sep = false;
            let mut i = 0u32;
            while i < count {
                let is_sep = items
                    .GetValueAtIndex(i)
                    .map(|it| item_is_separator(&it))
                    .unwrap_or(false);
                if is_sep && (i == 0 || prev_sep) {
                    let _ = items.RemoveValueAtIndex(i);
                    count -= 1;
                    continue;
                }
                prev_sep = is_sep;
                i += 1;
            }
            // Remove trailing separators
            while count > 0 {
                let is_sep = items
                    .GetValueAtIndex(count - 1)
                    .map(|it| item_is_separator(&it))
                    .unwrap_or(false);
                if is_sep {
                    let _ = items.RemoveValueAtIndex(count - 1);
                    count -= 1;
                } else {
                    break;
                }
            }
        }
    }

    fn create_native_separator(
        env9: &ICoreWebView2Environment9,
    ) -> Option<ICoreWebView2ContextMenuItem> {
        let empty = HSTRING::from("");
        unsafe {
            env9.CreateContextMenuItem(
                PCWSTR(empty.as_ptr()),
                None::<&IStream>,
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
            )
            .ok()
        }
    }

    fn create_native_item(
        env9: &ICoreWebView2Environment9,
        planned: &PlannedMenuItem,
        on_action: &Arc<dyn Fn(ContextMenuAction) + Send + Sync>,
    ) -> Option<ICoreWebView2ContextMenuItem> {
        let icon_stream = planned.icon_png.as_deref().and_then(bytes_to_istream);
        let label = HSTRING::from(&planned.label);
        let kind = match &planned.kind {
            PlannedItemKind::Command { .. } => COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
            PlannedItemKind::Checkbox { .. } => COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_CHECK_BOX,
            PlannedItemKind::Radio { .. } => COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_RADIO,
            PlannedItemKind::Submenu { .. } => COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU,
            PlannedItemKind::Separator => COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
        };

        let item = unsafe {
            env9.CreateContextMenuItem(PCWSTR(label.as_ptr()), icon_stream.as_ref(), kind)
                .ok()?
        };

        unsafe {
            if !planned.enabled {
                let _ = item.SetIsEnabled(false);
            }
            match &planned.kind {
                PlannedItemKind::Command { action } => {
                    attach_item_click(&item, action.clone(), Arc::clone(on_action));
                }
                PlannedItemKind::Checkbox { checked, action } => {
                    let _ = item.SetIsChecked(*checked);
                    attach_item_click(&item, action.clone(), Arc::clone(on_action));
                }
                PlannedItemKind::Radio { checked, action } => {
                    let _ = item.SetIsChecked(*checked);
                    attach_item_click(&item, action.clone(), Arc::clone(on_action));
                }
                PlannedItemKind::Submenu { children } => {
                    if let Ok(col) = item.Children() {
                        let mut idx = 0u32;
                        for child in children {
                            if let Some(native_child) = create_native_item(env9, child, on_action) {
                                if col.InsertValueAtIndex(idx, &native_child).is_ok() {
                                    idx += 1;
                                }
                            }
                        }
                    }
                }
                PlannedItemKind::Separator => {}
            }
        }
        Some(item)
    }

    unsafe fn attach_item_click(
        item: &ICoreWebView2ContextMenuItem,
        action: ContextMenuAction,
        on_action: Arc<dyn Fn(ContextMenuAction) + Send + Sync>,
    ) {
        let handler = CustomItemSelectedEventHandler::create(Box::new(move |_sender, _args| {
            on_action(action.clone());
            Ok(())
        }));
        let mut token = 0i64;
        let _ = unsafe { item.add_CustomItemSelected(&handler, &mut token) };
    }

    /// Finds the insertion index right before `"viewSource"` or `"inspectElement"` so DevTools
    /// items remain anchored cleanly at the bottom of the menu (just like Chrome).
    fn find_bottom_insertion_index(items: &ICoreWebView2ContextMenuItemCollection) -> u32 {
        unsafe {
            let mut count = 0u32;
            if items.Count(&mut count).is_err() {
                return 0;
            }
            for i in 0..count {
                if let Ok(it) = items.GetValueAtIndex(i) {
                    let name = item_name(&it);
                    if name.eq_ignore_ascii_case("viewSource")
                        || name.eq_ignore_ascii_case("inspectElement")
                    {
                        return i;
                    }
                }
            }
            count
        }
    }

    /// Replaces WebView2's built-in `"inspectElement"` menu item (which would open a detached
    /// standalone OS window) with Chromanion's own `"Inspecter"` item wired to our docked DevTools
    /// panel at the exact right-clicked `(x, y)` coordinates.
    fn replace_builtin_inspect_item(
        env9: &ICoreWebView2Environment9,
        items: &ICoreWebView2ContextMenuItemCollection,
        click_x: i32,
        click_y: i32,
        on_action: &Arc<dyn Fn(ContextMenuAction) + Send + Sync>,
    ) {
        unsafe {
            let mut count = 0u32;
            if items.Count(&mut count).is_err() {
                return;
            }
            for i in (0..count).rev() {
                let Ok(it) = items.GetValueAtIndex(i) else {
                    continue;
                };
                if !item_name(&it).eq_ignore_ascii_case("inspectElement") {
                    continue;
                }
                let planned = PlannedMenuItem {
                    label: "Inspecter".to_string(),
                    enabled: true,
                    icon_png: None,
                    kind: PlannedItemKind::Command {
                        action: ContextMenuAction::InspectElement {
                            x: click_x,
                            y: click_y,
                        },
                    },
                };
                if let Some(replacement) = create_native_item(env9, &planned, on_action) {
                    let _ = items.RemoveValueAtIndex(i);
                    let _ = items.InsertValueAtIndex(i, &replacement);
                }
            }
        }
    }

    pub fn attach_context_menu_com(
        webview: &WebView,
        tab_id: u64,
        shared: Arc<RwLock<ContextMenuSharedState>>,
        on_action: Arc<dyn Fn(ContextMenuAction) + Send + Sync>,
    ) -> Result<(), String> {
        let wv = webview.webview();
        let wv11: ICoreWebView2_11 = wv
            .cast()
            .map_err(|e| format!("ICoreWebView2_11 non disponible : {e}"))?;
        let env9: ICoreWebView2Environment9 = webview
            .environment()
            .cast()
            .map_err(|e| format!("ICoreWebView2Environment9 non disponible : {e}"))?;

        let handler = ContextMenuRequestedEventHandler::create(Box::new(move |_sender, args_opt| {
            let Some(args) = args_opt else {
                return Ok(());
            };
            unsafe {
                let Ok(items) = args.MenuItems() else {
                    return Ok(());
                };
                let Ok(target_com) = args.ContextMenuTarget() else {
                    return Ok(());
                };
                let target = read_target_info(&target_com);
                let mut click_loc = windows::Win32::Foundation::POINT::default();
                let _ = args.Location(&mut click_loc);
                let plan = {
                    let Ok(guard) = shared.read() else {
                        return Ok(());
                    };
                    build_custom_menu_plan(&guard, tab_id, &target)
                };

                strip_builtin_clutter(&items);
                replace_builtin_inspect_item(&env9, &items, click_loc.x, click_loc.y, &on_action);

                // Insert top items at index 0
                if !plan.top_items.is_empty() {
                    let mut existing_count = 0u32;
                    let _ = items.Count(&mut existing_count);
                    let mut insert_idx = 0u32;
                    for planned in &plan.top_items {
                        if let Some(native_it) = create_native_item(&env9, planned, &on_action) {
                            if items.InsertValueAtIndex(insert_idx, &native_it).is_ok() {
                                insert_idx += 1;
                            }
                        }
                    }
                    if insert_idx > 0 && existing_count > 0 {
                        if let Some(sep) = create_native_separator(&env9) {
                            let _ = items.InsertValueAtIndex(insert_idx, &sep);
                        }
                    }
                }

                // Insert bottom items (page bookmark/private + extension menus) before ViewSource/Inspect
                if !plan.bottom_items.is_empty() {
                    let mut insert_idx = find_bottom_insertion_index(&items);
                    let mut count_before = 0u32;
                    let _ = items.Count(&mut count_before);
                    let had_items_after = insert_idx < count_before;

                    if insert_idx > 0 {
                        if let Some(sep) = create_native_separator(&env9) {
                            if items.InsertValueAtIndex(insert_idx, &sep).is_ok() {
                                insert_idx += 1;
                            }
                        }
                    }
                    let start_idx = insert_idx;
                    for planned in &plan.bottom_items {
                        if let Some(native_it) = create_native_item(&env9, planned, &on_action) {
                            if items.InsertValueAtIndex(insert_idx, &native_it).is_ok() {
                                insert_idx += 1;
                            }
                        }
                    }
                    if insert_idx > start_idx && had_items_after {
                        if let Some(sep) = create_native_separator(&env9) {
                            let _ = items.InsertValueAtIndex(insert_idx, &sep);
                        }
                    }
                }

                cleanup_native_separators(&items);
            }
            Ok(())
        }));

        let mut token = 0i64;
        unsafe { wv11.add_ContextMenuRequested(&handler, &mut token) }
            .map_err(|e| format!("add_ContextMenuRequested failed: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_target() -> ContextMenuTargetInfo {
        ContextMenuTargetInfo {
            kind: ContextTargetKind::Page,
            is_editable: false,
            is_main_frame: true,
            page_url: "https://news.example.com/article/42".to_string(),
            frame_url: None,
            link_url: None,
            link_text: None,
            src_url: None,
            selection_text: None,
        }
    }

    fn sample_shared() -> ContextMenuSharedState {
        let mut windows = HashMap::new();
        windows.insert(
            1,
            WindowMenuState {
                is_private: false,
                workspaces: vec![
                    ContextWorkspaceInfo {
                        id: 10,
                        name: "Principal".to_string(),
                        icon: "🏠".to_string(),
                        is_active: true,
                    },
                    ContextWorkspaceInfo {
                        id: 20,
                        name: "Travail & Code".to_string(),
                        icon: "💼".to_string(),
                        is_active: false,
                    },
                ],
            },
        );
        windows.insert(
            2,
            WindowMenuState {
                is_private: true,
                workspaces: vec![ContextWorkspaceInfo {
                    id: 30,
                    name: "Navigation privée".to_string(),
                    icon: "🕶️".to_string(),
                    is_active: true,
                }],
            },
        );
        let mut tab_locations = HashMap::new();
        tab_locations.insert(100, (1, 10));
        tab_locations.insert(200, (2, 30));

        ContextMenuSharedState {
            search_engine_name: "DuckDuckGo".to_string(),
            windows,
            tab_locations,
            bookmarked_urls: HashSet::new(),
            extensions: Vec::new(),
        }
    }

    #[test]
    fn url_pattern_matching_follows_chrome_spec() {
        assert!(matches_url_pattern("<all_urls>", "https://example.com/foo"));
        assert!(matches_url_pattern("<all_urls>", "http://localhost:8080/"));
        assert!(!matches_url_pattern("<all_urls>", "chromanion://settings"));

        assert!(matches_url_pattern("*://*.example.com/*", "https://example.com/a/b"));
        assert!(matches_url_pattern("*://*.example.com/*", "http://sub.example.com/x"));
        assert!(!matches_url_pattern("*://*.example.com/*", "https://notexample.com/x"));

        assert!(matches_url_pattern("https://github.com/*/issues*", "https://github.com/rust-lang/issues/123"));
        assert!(!matches_url_pattern("https://github.com/*/issues*", "http://github.com/rust-lang/issues/123"));
    }

    #[test]
    fn context_matching_respects_page_link_selection_editable_and_action_exclusion() {
        let page = sample_target();
        assert!(matches_contexts(&["page".into()], &page));
        assert!(matches_contexts(&["all".into()], &page));
        assert!(!matches_contexts(&["link".into()], &page));
        assert!(!matches_contexts(&["action".into()], &page));

        let mut link = sample_target();
        link.link_url = Some("https://rust-lang.org".into());
        assert!(matches_contexts(&["link".into()], &link));
        assert!(matches_contexts(&["all".into()], &link));
        assert!(!matches_contexts(&["page".into()], &link));

        let mut sel = sample_target();
        sel.kind = ContextTargetKind::SelectedText;
        sel.selection_text = Some("Chromanion browser".into());
        assert!(matches_contexts(&["selection".into()], &sel));
        assert!(!matches_contexts(&["page".into()], &sel));

        let mut edit = sample_target();
        edit.is_editable = true;
        assert!(matches_contexts(&["editable".into()], &edit));
        assert!(!matches_contexts(&["page".into()], &edit));
    }

    #[test]
    fn link_plan_includes_workspaces_private_and_escapes_ampersands() {
        let shared = sample_shared();
        let mut target = sample_target();
        target.link_url = Some("https://rust-lang.org".into());
        target.link_text = Some("Rust".into());

        let plan = build_custom_menu_plan(&shared, 100, &target);
        let labels: Vec<&str> = plan.top_items.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"Ouvrir le lien dans un nouvel onglet"));
        assert!(labels.contains(&"Ouvrir le lien dans un espace"));
        assert!(labels.contains(&"Ouvrir le lien dans une nouvelle fenêtre"));
        assert!(labels.contains(&"Ouvrir le lien dans une fenêtre privée"));

        let ws_menu = plan
            .top_items
            .iter()
            .find(|i| i.label == "Ouvrir le lien dans un espace")
            .unwrap();
        match &ws_menu.kind {
            PlannedItemKind::Submenu { children } => {
                assert_eq!(children[0].label, "💼 Travail && Code");
                assert!(children.iter().any(|c| c.label == "＋ Nouvel espace"));
            }
            _ => panic!("Expected submenu for workspaces"),
        }
    }

    #[test]
    fn selection_plan_uses_active_search_engine_and_detects_urls() {
        let shared = sample_shared();
        let mut target = sample_target();
        target.kind = ContextTargetKind::SelectedText;
        target.selection_text = Some("rust-lang.org/learn".into());

        let plan = build_custom_menu_plan(&shared, 100, &target);
        assert_eq!(
            plan.top_items[0].label,
            "Rechercher « rust-lang.org/learn » avec DuckDuckGo"
        );
        assert_eq!(plan.top_items[1].label, "Accéder à « rust-lang.org/learn »");
        assert_eq!(
            plan.top_items[1].kind,
            PlannedItemKind::Command {
                action: ContextMenuAction::OpenSelectionUrl {
                    url: "https://rust-lang.org/learn".into()
                }
            }
        );

        // Plain code filename like `main.rs` should NOT show "Accéder à"
        assert!(looks_like_navigable_url("main.rs").is_none());
        assert!(looks_like_navigable_url("www.example.test").is_some());
    }

    #[test]
    fn extension_menu_tree_supports_bitwarden_root_percent_s_and_private_hiding() {
        let mut shared = sample_shared();
        shared.extensions.push(ExtensionMenuSnapshot {
            ext_key: "bitwarden".into(),
            ext_name: "Bitwarden".into(),
            icon_png: None,
            allow_in_private: false,
            items: vec![
                ExtContextMenuItem::from_create_props(&json!({
                    "id": "root",
                    "title": "Bitwarden",
                    "contexts": ["all"]
                }))
                .unwrap(),
                ExtContextMenuItem::from_create_props(&json!({
                    "id": "autofill",
                    "parentId": "root",
                    "title": "Auto-fill login",
                    "contexts": ["editable"]
                }))
                .unwrap(),
                ExtContextMenuItem::from_create_props(&json!({
                    "id": "search_vault",
                    "parentId": "root",
                    "title": "Search \"%s\" in vault",
                    "contexts": ["selection"]
                }))
                .unwrap(),
            ],
        });

        let mut target = sample_target();
        target.kind = ContextTargetKind::SelectedText;
        target.selection_text = Some("my-bank & co".into());

        // Normal window: single root named "Bitwarden" is NOT double-nested
        let plan = build_custom_menu_plan(&shared, 100, &target);
        assert_eq!(plan.bottom_items.len(), 1);
        assert_eq!(plan.bottom_items[0].label, "Bitwarden");
        match &plan.bottom_items[0].kind {
            PlannedItemKind::Submenu { children } => {
                assert_eq!(children.len(), 1);
                assert_eq!(children[0].label, "Search \"my-bank && co\" in vault");
            }
            _ => panic!("Expected Bitwarden submenu"),
        }

        // Private window: extensions without allow_in_private are hidden
        let priv_plan = build_custom_menu_plan(&shared, 200, &target);
        assert!(priv_plan.bottom_items.is_empty());

        // Private window: once explicitly allowed, extension items appear in private context menu
        shared.extensions[0].allow_in_private = true;
        let priv_allowed_plan = build_custom_menu_plan(&shared, 200, &target);
        assert_eq!(priv_allowed_plan.bottom_items.len(), 1);
        assert_eq!(priv_allowed_plan.bottom_items[0].label, "Bitwarden");
    }

    #[test]
    fn checkbox_radio_and_recursive_remove_work() {
        let mut items = vec![
            ExtContextMenuItem::from_create_props(&json!({
                "id": "parent",
                "title": "Parent",
                "contexts": ["all"]
            }))
            .unwrap(),
            ExtContextMenuItem::from_create_props(&json!({
                "id": "chk",
                "parentId": "parent",
                "type": "checkbox",
                "title": "Enabled",
                "checked": false,
                "contexts": ["all"]
            }))
            .unwrap(),
            ExtContextMenuItem::from_create_props(&json!({
                "id": "r1",
                "parentId": "parent",
                "type": "radio",
                "title": "Mode A",
                "checked": true,
                "contexts": ["all"]
            }))
            .unwrap(),
            ExtContextMenuItem::from_create_props(&json!({
                "id": "r2",
                "parentId": "parent",
                "type": "radio",
                "title": "Mode B",
                "checked": false,
                "contexts": ["all"]
            }))
            .unwrap(),
        ];

        let (_, _, was, now) = ExtContextMenuItem::apply_click_state(&mut items, "chk").unwrap();
        assert_eq!((was, now), (Some(false), Some(true)));
        assert!(items[1].checked);

        let (_, _, was_r, now_r) = ExtContextMenuItem::apply_click_state(&mut items, "r2").unwrap();
        assert_eq!((was_r, now_r), (Some(false), Some(true)));
        assert!(!items[2].checked);
        assert!(items[3].checked);

        ExtContextMenuItem::remove_with_descendants(&mut items, "parent");
        assert!(items.is_empty());
    }
}
