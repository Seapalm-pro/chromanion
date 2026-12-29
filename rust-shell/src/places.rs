use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_BOOKMARK_FOLDER: &str = "Barre de favoris";
pub const OTHER_BOOKMARKS_FOLDER: &str = "Autres favoris";
pub const MAX_HISTORY_ENTRIES: usize = 5000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Bookmark {
    pub id: u64,
    pub url: String,
    pub title: String,
    #[serde(default = "default_folder")]
    pub folder: String,
    #[serde(default)]
    pub created_at_ms: u64,
}

fn default_folder() -> String {
    DEFAULT_BOOKMARK_FOLDER.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistoryEntry {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub visit_count: u32,
    pub last_visited_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClearHistoryRange {
    LastHour,
    #[serde(alias = "last_24_hours")]
    Last24Hours,
    #[serde(alias = "last_7_days")]
    Last7Days,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutocompleteFilters {
    pub bookmarks: bool,
    pub history: bool,
    pub open_tabs: bool,
}

impl Default for AutocompleteFilters {
    fn default() -> Self {
        Self {
            bookmarks: true,
            history: true,
            open_tabs: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionKind {
    Bookmark,
    History,
    OpenTab,
}

#[derive(Debug, Clone, Serialize)]
pub struct AutocompleteSuggestion {
    pub kind: SuggestionKind,
    pub url: String,
    pub title: String,
    pub score: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    pub visit_count: u32,
    pub is_bookmarked: bool,
}

#[derive(Debug, Clone)]
pub struct OpenTabCandidate {
    pub tab_id: u64,
    pub url: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BookmarksFile {
    next_id: u64,
    items: Vec<Bookmark>,
    #[serde(default)]
    folders: Vec<String>,
}

#[derive(Serialize)]
struct BookmarksFileRef<'a> {
    next_id: u64,
    items: &'a [Bookmark],
    folders: &'a [String],
}

impl Default for BookmarksFile {
    fn default() -> Self {
        Self {
            next_id: 1,
            items: Vec::new(),
            folders: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HistoryFile {
    next_id: u64,
    items: Vec<HistoryEntry>,
}

#[derive(Serialize)]
struct HistoryFileRef<'a> {
    next_id: u64,
    items: &'a [HistoryEntry],
}

impl Default for HistoryFile {
    fn default() -> Self {
        Self {
            next_id: 1,
            items: Vec::new(),
        }
    }
}

/// Manages local persistent bookmarks (`bookmarks.json`) and browsing history (`history.json`)
/// along with fast frecency-based autocomplete ranking.
#[derive(Debug, Clone, Default)]
pub struct PlacesStore {
    next_bookmark_id: u64,
    pub bookmarks: Vec<Bookmark>,
    pub bookmark_folders: Vec<String>,
    next_history_id: u64,
    pub history: Vec<HistoryEntry>,
}

impl PlacesStore {
    pub fn load_or_default(bookmarks_path: &Path, history_path: &Path) -> Self {
        let bm_file = fs::read_to_string(bookmarks_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<BookmarksFile>(&raw).ok())
            .unwrap_or_default();

        let hist_file = fs::read_to_string(history_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<HistoryFile>(&raw).ok())
            .unwrap_or_default();

        let mut store = Self {
            next_bookmark_id: bm_file.next_id.max(1),
            bookmarks: bm_file.items,
            bookmark_folders: bm_file.folders,
            next_history_id: hist_file.next_id.max(1),
            history: hist_file.items,
        };
        store.normalize();
        store
    }

    fn normalize(&mut self) {
        let mut max_bm = self.next_bookmark_id.max(1);
        for bm in &mut self.bookmarks {
            max_bm = max_bm.max(bm.id + 1);
            if bm.folder.trim().is_empty() {
                bm.folder = default_folder();
            } else {
                bm.folder = bm.folder.trim().to_string();
            }
        }
        self.next_bookmark_id = max_bm;

        let mut custom_folders: Vec<String> = Vec::new();
        for f in self
            .bookmark_folders
            .iter()
            .chain(self.bookmarks.iter().map(|b| &b.folder))
        {
            let trimmed = f.trim();
            if trimmed.is_empty()
                || trimmed == DEFAULT_BOOKMARK_FOLDER
                || trimmed == OTHER_BOOKMARKS_FOLDER
            {
                continue;
            }
            if !custom_folders.iter().any(|existing| existing == trimmed) {
                custom_folders.push(trimmed.to_string());
            }
        }
        self.bookmark_folders = custom_folders;

        let mut max_h = self.next_history_id.max(1);
        for h in &mut self.history {
            max_h = max_h.max(h.id + 1);
            if h.visit_count == 0 {
                h.visit_count = 1;
            }
        }
        self.next_history_id = max_h;
        self.history
            .sort_by(|a, b| b.last_visited_ms.cmp(&a.last_visited_ms));
        if self.history.len() > MAX_HISTORY_ENTRIES {
            self.history.truncate(MAX_HISTORY_ENTRIES);
        }
    }

    pub fn save_bookmarks(&self, path: &Path) -> std::io::Result<()> {
        let data = BookmarksFileRef {
            next_id: self.next_bookmark_id,
            items: &self.bookmarks,
            folders: &self.bookmark_folders,
        };
        atomic_write_json_compact(path, &data)
    }

    pub fn save_history(&self, path: &Path) -> std::io::Result<()> {
        let data = HistoryFileRef {
            next_id: self.next_history_id,
            items: &self.history,
        };
        atomic_write_json_compact(path, &data)
    }

    fn alloc_bookmark_id(&mut self) -> u64 {
        let id = self.next_bookmark_id.max(1);
        self.next_bookmark_id = id + 1;
        id
    }

    fn alloc_history_id(&mut self) -> u64 {
        let id = self.next_history_id.max(1);
        self.next_history_id = id + 1;
        id
    }

    fn register_folder_if_custom(&mut self, folder: &str) {
        let trimmed = folder.trim();
        if trimmed.is_empty()
            || trimmed == DEFAULT_BOOKMARK_FOLDER
            || trimmed == OTHER_BOOKMARKS_FOLDER
        {
            return;
        }
        if !self.bookmark_folders.iter().any(|f| f == trimmed) {
            self.bookmark_folders.push(trimmed.to_string());
        }
    }

    pub fn all_folders(&self) -> Vec<String> {
        let mut out = vec![
            DEFAULT_BOOKMARK_FOLDER.to_string(),
            OTHER_BOOKMARKS_FOLDER.to_string(),
        ];
        for f in &self.bookmark_folders {
            let trimmed = f.trim();
            if !trimmed.is_empty() && !out.iter().any(|existing| existing == trimmed) {
                out.push(trimmed.to_string());
            }
        }
        for bm in &self.bookmarks {
            let trimmed = bm.folder.trim();
            if !trimmed.is_empty() && !out.iter().any(|existing| existing == trimmed) {
                out.push(trimmed.to_string());
            }
        }
        out
    }

    pub fn create_bookmark_folder(&mut self, name: String) -> Option<String> {
        let clean = name.trim().to_string();
        if clean.is_empty() {
            return None;
        }
        if clean == DEFAULT_BOOKMARK_FOLDER || clean == OTHER_BOOKMARKS_FOLDER {
            return Some(clean);
        }
        if !self.bookmark_folders.iter().any(|f| f == &clean) {
            self.bookmark_folders.push(clean.clone());
        }
        Some(clean)
    }

    pub fn rename_bookmark_folder(&mut self, old_name: &str, new_name: String) -> bool {
        let old_clean = old_name.trim();
        let new_clean = new_name.trim().to_string();
        if old_clean.is_empty()
            || new_clean.is_empty()
            || old_clean == new_clean
            || old_clean == DEFAULT_BOOKMARK_FOLDER
            || old_clean == OTHER_BOOKMARKS_FOLDER
        {
            return false;
        }
        let had_folder = self.bookmark_folders.iter().any(|f| f == old_clean)
            || self.bookmarks.iter().any(|b| b.folder == old_clean);
        if !had_folder {
            return false;
        }
        for bm in &mut self.bookmarks {
            if bm.folder == old_clean {
                bm.folder = new_clean.clone();
            }
        }
        if let Some(pos) = self.bookmark_folders.iter().position(|f| f == old_clean) {
            if new_clean == DEFAULT_BOOKMARK_FOLDER
                || new_clean == OTHER_BOOKMARKS_FOLDER
                || self.bookmark_folders.iter().any(|f| f == &new_clean)
            {
                self.bookmark_folders.remove(pos);
            } else {
                self.bookmark_folders[pos] = new_clean;
            }
        } else {
            self.register_folder_if_custom(&new_clean);
        }
        true
    }

    pub fn delete_bookmark_folder(&mut self, name: &str, delete_bookmarks: bool) -> bool {
        let clean = name.trim();
        if clean.is_empty()
            || clean == DEFAULT_BOOKMARK_FOLDER
            || clean == OTHER_BOOKMARKS_FOLDER
        {
            return false;
        }
        let existed_in_list = self.bookmark_folders.iter().any(|f| f == clean);
        let had_items = self.bookmarks.iter().any(|b| b.folder == clean);
        if !existed_in_list && !had_items {
            return false;
        }
        self.bookmark_folders.retain(|f| f != clean);
        if delete_bookmarks {
            self.bookmarks.retain(|b| b.folder != clean);
        } else {
            for bm in &mut self.bookmarks {
                if bm.folder == clean {
                    bm.folder = OTHER_BOOKMARKS_FOLDER.to_string();
                }
            }
        }
        true
    }

    pub fn move_bookmark(
        &mut self,
        id: u64,
        target_folder: String,
        target_id: Option<u64>,
        place_after: bool,
    ) -> bool {
        let Some(src_pos) = self.bookmarks.iter().position(|b| b.id == id) else {
            return false;
        };
        let clean_folder = if target_folder.trim().is_empty() {
            default_folder()
        } else {
            target_folder.trim().to_string()
        };
        self.register_folder_if_custom(&clean_folder);

        if target_id == Some(id) {
            self.bookmarks[src_pos].folder = clean_folder;
            return true;
        }

        let mut item = self.bookmarks.remove(src_pos);
        item.folder = clean_folder;

        if let Some(tid) = target_id {
            if let Some(tpos) = self.bookmarks.iter().position(|b| b.id == tid) {
                let insert_at = if place_after { tpos + 1 } else { tpos };
                self.bookmarks.insert(insert_at, item);
                return true;
            }
        }

        self.bookmarks.push(item);
        true
    }

    pub fn move_bookmarks_to_folder(&mut self, ids: &[u64], folder: String) -> usize {
        if ids.is_empty() {
            return 0;
        }
        let clean_folder = if folder.trim().is_empty() {
            default_folder()
        } else {
            folder.trim().to_string()
        };
        self.register_folder_if_custom(&clean_folder);
        let id_set: HashSet<u64> = ids.iter().copied().collect();
        let mut moved = 0usize;
        for bm in &mut self.bookmarks {
            if id_set.contains(&bm.id) && bm.folder != clean_folder {
                bm.folder = clean_folder.clone();
                moved += 1;
            }
        }
        moved
    }

    pub fn remove_bookmarks(&mut self, ids: &[u64]) -> usize {
        if ids.is_empty() {
            return 0;
        }
        let id_set: HashSet<u64> = ids.iter().copied().collect();
        let before = self.bookmarks.len();
        self.bookmarks.retain(|b| !id_set.contains(&b.id));
        before.saturating_sub(self.bookmarks.len())
    }

    pub fn restore_bookmarks(&mut self, items: Vec<Bookmark>) -> usize {
        if items.is_empty() {
            return 0;
        }
        let mut restored = 0usize;
        for mut item in items {
            let clean_url = item.url.trim().to_string();
            if !is_recordable_url(&clean_url) {
                continue;
            }
            if self
                .bookmarks
                .iter()
                .any(|b| normalized_url_eq(&b.url, &clean_url))
            {
                continue;
            }
            item.url = clean_url.clone();
            item.title = clean_title_or_host(&item.title, &clean_url);
            item.folder = if item.folder.trim().is_empty() {
                default_folder()
            } else {
                item.folder.trim().to_string()
            };
            self.register_folder_if_custom(&item.folder);
            if item.id == 0 || self.bookmarks.iter().any(|b| b.id == item.id) {
                item.id = self.alloc_bookmark_id();
            } else {
                self.next_bookmark_id = self.next_bookmark_id.max(item.id + 1);
            }
            if item.created_at_ms == 0 {
                item.created_at_ms = now_ms();
            }
            self.bookmarks.push(item);
            restored += 1;
        }
        restored
    }

    // ==================== BOOKMARKS ====================

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.find_bookmark_by_url(url).is_some()
    }

    pub fn find_bookmark_by_url(&self, url: &str) -> Option<&Bookmark> {
        let stripped = strip_normalized_url(url);
        if stripped.is_empty() {
            return None;
        }
        self.bookmarks
            .iter()
            .find(|b| strip_normalized_url(&b.url).eq_ignore_ascii_case(stripped))
    }

    pub fn add_or_update_bookmark(
        &mut self,
        url: String,
        title: String,
        folder: Option<String>,
    ) -> Option<Bookmark> {
        let clean_url = url.trim().to_string();
        if !is_recordable_url(&clean_url) {
            return None;
        }
        let clean_title = clean_title_or_host(&title, &clean_url);
        let clean_folder = folder
            .map(|f| f.trim().to_string())
            .filter(|f| !f.is_empty())
            .unwrap_or_else(default_folder);
        self.register_folder_if_custom(&clean_folder);

        if let Some(existing) = self
            .bookmarks
            .iter_mut()
            .find(|b| normalized_url_eq(&b.url, &clean_url))
        {
            existing.url = clean_url;
            existing.title = clean_title;
            existing.folder = clean_folder;
            return Some(existing.clone());
        }

        let bm = Bookmark {
            id: self.alloc_bookmark_id(),
            url: clean_url,
            title: clean_title,
            folder: clean_folder,
            created_at_ms: now_ms(),
        };
        self.bookmarks.push(bm.clone());
        Some(bm)
    }

    pub fn update_bookmark(
        &mut self,
        id: u64,
        title: String,
        url: String,
        folder: String,
    ) -> bool {
        let clean_url = url.trim().to_string();
        if !is_recordable_url(&clean_url) {
            return false;
        }
        let clean_folder = if folder.trim().is_empty() {
            default_folder()
        } else {
            folder.trim().to_string()
        };
        self.register_folder_if_custom(&clean_folder);
        let Some(bm) = self.bookmarks.iter_mut().find(|b| b.id == id) else {
            return false;
        };
        bm.url = clean_url.clone();
        bm.title = clean_title_or_host(&title, &clean_url);
        bm.folder = clean_folder;
        true
    }

    pub fn remove_bookmark(&mut self, id: u64) -> bool {
        let before = self.bookmarks.len();
        self.bookmarks.retain(|b| b.id != id);
        self.bookmarks.len() != before
    }

    pub fn remove_bookmark_by_url(&mut self, url: &str) -> bool {
        let stripped = strip_normalized_url(url);
        if stripped.is_empty() {
            return false;
        }
        let before = self.bookmarks.len();
        self.bookmarks
            .retain(|b| !strip_normalized_url(&b.url).eq_ignore_ascii_case(stripped));
        self.bookmarks.len() != before
    }

    /// Batch-merges bookmarks imported from another browser, deduplicating by normalized URL
    /// while preserving original creation timestamps when available.
    pub fn merge_imported_bookmarks(
        &mut self,
        items: &[crate::importer::ImportedBookmark],
    ) -> usize {
        if items.is_empty() {
            return 0;
        }
        let mut existing_idx: std::collections::HashMap<String, usize> = self
            .bookmarks
            .iter()
            .enumerate()
            .map(|(i, b)| (normalize_url_key(&b.url), i))
            .collect();

        let mut imported = 0usize;
        for item in items {
            let clean_url = item.url.trim();
            if !is_recordable_url(clean_url) {
                continue;
            }
            let key = normalize_url_key(clean_url);
            if key.is_empty() {
                continue;
            }
            let clean_title = clean_title_or_host(&item.title, clean_url);
            let clean_folder = if item.folder.trim().is_empty() {
                default_folder()
            } else {
                item.folder.trim().to_string()
            };

            if let Some(&idx) = existing_idx.get(&key) {
                let existing = &mut self.bookmarks[idx];
                if existing.title.trim().is_empty()
                    || looks_like_raw_url(&existing.title, &existing.url)
                {
                    existing.title = clean_title;
                }
            } else {
                self.register_folder_if_custom(&clean_folder);
                let bm = Bookmark {
                    id: self.alloc_bookmark_id(),
                    url: clean_url.to_string(),
                    title: clean_title,
                    folder: clean_folder,
                    created_at_ms: if item.created_at_ms > 0 {
                        item.created_at_ms
                    } else {
                        now_ms()
                    },
                };
                let idx = self.bookmarks.len();
                self.bookmarks.push(bm);
                existing_idx.insert(key, idx);
                imported += 1;
            }
        }
        imported
    }

    /// Batch-merges browsing history imported from another browser, deduplicating by
    /// normalized URL, keeping the highest visit count / latest timestamp, and capping
    /// to `MAX_HISTORY_ENTRIES`.
    pub fn merge_imported_history(
        &mut self,
        items: &[crate::importer::ImportedHistoryEntry],
    ) -> usize {
        if items.is_empty() {
            return 0;
        }
        let mut existing_idx: std::collections::HashMap<String, usize> = self
            .history
            .iter()
            .enumerate()
            .map(|(i, h)| (normalize_url_key(&h.url), i))
            .collect();

        let mut imported = 0usize;
        for item in items {
            let clean_url = item.url.trim();
            if !is_recordable_url(clean_url) {
                continue;
            }
            let key = normalize_url_key(clean_url);
            if key.is_empty() {
                continue;
            }
            let clean_title = clean_title_or_host(&item.title, clean_url);
            let ts = if item.last_visited_ms > 0 {
                item.last_visited_ms
            } else {
                now_ms()
            };
            let visits = item.visit_count.max(1);

            if let Some(&idx) = existing_idx.get(&key) {
                let existing = &mut self.history[idx];
                existing.last_visited_ms = existing.last_visited_ms.max(ts);
                existing.visit_count = existing.visit_count.max(visits);
                if (existing.title.trim().is_empty()
                    || looks_like_raw_url(&existing.title, &existing.url))
                    && !looks_like_raw_url(&clean_title, clean_url)
                {
                    existing.title = clean_title;
                }
            } else {
                let entry = HistoryEntry {
                    id: self.alloc_history_id(),
                    url: clean_url.to_string(),
                    title: clean_title,
                    visit_count: visits,
                    last_visited_ms: ts,
                };
                let idx = self.history.len();
                self.history.push(entry);
                existing_idx.insert(key, idx);
                imported += 1;
            }
        }

        self.history
            .sort_by(|a, b| b.last_visited_ms.cmp(&a.last_visited_ms));
        if self.history.len() > MAX_HISTORY_ENTRIES {
            self.history.truncate(MAX_HISTORY_ENTRIES);
        }
        imported
    }

    // ==================== HISTORY ====================

    /// Records a visit to `url` at `now_ms`. Deduplicates by normalized URL,
    /// increments `visit_count`, updates `last_visited_ms`, and preserves/improves title.
    pub fn record_visit(&mut self, url: &str, title: &str) -> bool {
        self.record_visit_at(url, title, now_ms())
    }

    pub fn record_visit_at(&mut self, url: &str, title: &str, timestamp_ms: u64) -> bool {
        let clean_url = url.trim();
        if !is_recordable_url(clean_url) {
            return false;
        }
        let stripped = strip_normalized_url(clean_url);
        let candidate_title = title.trim();

        if let Some(pos) = self
            .history
            .iter()
            .position(|h| strip_normalized_url(&h.url).eq_ignore_ascii_case(stripped))
        {
            let within_dedup_window =
                timestamp_ms.saturating_sub(self.history[pos].last_visited_ms) < 5_000;
            let next_title: Option<String> =
                if !candidate_title.is_empty() && !looks_like_raw_url(candidate_title, clean_url) {
                    if self.history[pos].title != candidate_title {
                        Some(candidate_title.to_string())
                    } else {
                        None
                    }
                } else if self.history[pos].title.trim().is_empty() {
                    Some(clean_title_or_host(candidate_title, clean_url))
                } else {
                    None
                };

            // Avoid redundant history dirtying & Vec shifting when an identical rapid event
            // arrives for the most recent entry (e.g. PageLoad::Started + PageLoad::Finished).
            if pos == 0
                && within_dedup_window
                && next_title.is_none()
                && self.history[0].url == clean_url
            {
                return false;
            }

            let mut entry = self.history.remove(pos);
            entry.url = clean_url.to_string();
            // Avoid counting rapid duplicate events (e.g., navigation + load finished) within 5 seconds
            if !within_dedup_window {
                entry.visit_count = entry.visit_count.saturating_add(1);
            }
            entry.last_visited_ms = entry.last_visited_ms.max(timestamp_ms);
            if let Some(t) = next_title {
                entry.title = t;
            }
            self.history.insert(0, entry);
            return true;
        }

        let entry = HistoryEntry {
            id: self.alloc_history_id(),
            url: clean_url.to_string(),
            title: clean_title_or_host(candidate_title, clean_url),
            visit_count: 1,
            last_visited_ms: timestamp_ms,
        };
        self.history.insert(0, entry);
        if self.history.len() > MAX_HISTORY_ENTRIES {
            self.history.truncate(MAX_HISTORY_ENTRIES);
        }
        true
    }

    /// Updates the title of an existing history entry when `document.title` resolves
    /// shortly after navigation without artificially bumping `visit_count`.
    pub fn update_history_title(&mut self, url: &str, title: &str) -> bool {
        let clean_title = title.trim();
        if clean_title.is_empty() || !is_recordable_url(url) {
            return false;
        }
        let stripped = strip_normalized_url(url);
        if let Some(entry) = self
            .history
            .iter_mut()
            .find(|h| strip_normalized_url(&h.url).eq_ignore_ascii_case(stripped))
        {
            if entry.title != clean_title {
                entry.title = clean_title.to_string();
                return true;
            }
        }
        false
    }

    pub fn delete_history_entry(&mut self, id: u64) -> bool {
        let before = self.history.len();
        self.history.retain(|h| h.id != id);
        self.history.len() != before
    }

    pub fn clear_history(&mut self, range: ClearHistoryRange) -> usize {
        self.clear_history_at(range, now_ms())
    }

    pub fn clear_history_at(&mut self, range: ClearHistoryRange, current_ms: u64) -> usize {
        let before = self.history.len();
        match range {
            ClearHistoryRange::All => self.history.clear(),
            ClearHistoryRange::LastHour => {
                let cutoff = current_ms.saturating_sub(3_600_000);
                self.history.retain(|h| h.last_visited_ms < cutoff);
            }
            ClearHistoryRange::Last24Hours => {
                let cutoff = current_ms.saturating_sub(86_400_000);
                self.history.retain(|h| h.last_visited_ms < cutoff);
            }
            ClearHistoryRange::Last7Days => {
                let cutoff = current_ms.saturating_sub(7 * 86_400_000);
                self.history.retain(|h| h.last_visited_ms < cutoff);
            }
        }
        before.saturating_sub(self.history.len())
    }

    pub fn recent_history(&self, limit: usize) -> Vec<HistoryEntry> {
        self.history.iter().take(limit).cloned().collect()
    }

    pub fn search_history(&self, query: &str, limit: usize) -> Vec<HistoryEntry> {
        let tokens = tokenize_query(query);
        if tokens.is_empty() {
            return self.history.iter().take(limit).cloned().collect();
        }
        self.history
            .iter()
            .filter(|h| matches_all_tokens(&h.title, &h.url, &tokens))
            .take(limit)
            .cloned()
            .collect()
    }

    // ==================== AUTOCOMPLETE ====================

    /// Produces ranked omnibox suggestions combining bookmarks, history (frecency),
    /// and open tabs. Deduplicates by normalized URL while preferring open-tab switch
    /// or bookmark metadata.
    #[allow(dead_code)]
    pub fn autocomplete(
        &self,
        query: &str,
        open_tabs: &[OpenTabCandidate],
        limit: usize,
    ) -> Vec<AutocompleteSuggestion> {
        self.autocomplete_filtered(
            query,
            open_tabs,
            limit,
            AutocompleteFilters::default(),
            now_ms(),
        )
    }

    pub fn autocomplete_with_filters(
        &self,
        query: &str,
        open_tabs: &[OpenTabCandidate],
        limit: usize,
        filters: AutocompleteFilters,
    ) -> Vec<AutocompleteSuggestion> {
        self.autocomplete_filtered(query, open_tabs, limit, filters, now_ms())
    }

    #[allow(dead_code)]
    pub fn autocomplete_at(
        &self,
        query: &str,
        open_tabs: &[OpenTabCandidate],
        limit: usize,
        current_ms: u64,
    ) -> Vec<AutocompleteSuggestion> {
        self.autocomplete_filtered(
            query,
            open_tabs,
            limit,
            AutocompleteFilters::default(),
            current_ms,
        )
    }

    pub fn autocomplete_filtered(
        &self,
        query: &str,
        open_tabs: &[OpenTabCandidate],
        limit: usize,
        filters: AutocompleteFilters,
        current_ms: u64,
    ) -> Vec<AutocompleteSuggestion> {
        let tokens = tokenize_query(query);
        let raw_lower = query.trim().to_ascii_lowercase();
        let mut results: Vec<AutocompleteSuggestion> = Vec::new();
        let mut seen_urls: HashSet<String> = HashSet::new();

        // When query is empty (user just focused omnibox), show top bookmarks + most recent history
        if tokens.is_empty() {
            if filters.bookmarks {
                for bm in self.bookmarks.iter().take(4) {
                    let key = normalize_url_key(&bm.url);
                    if seen_urls.insert(key.clone()) {
                        let visit_count = self
                            .history
                            .iter()
                            .find(|h| normalize_url_key(&h.url) == key)
                            .map(|h| h.visit_count)
                            .unwrap_or(0);
                        results.push(AutocompleteSuggestion {
                            kind: SuggestionKind::Bookmark,
                            url: bm.url.clone(),
                            title: bm.title.clone(),
                            score: 2000 + (visit_count as i64) * 10,
                            tab_id: None,
                            folder: Some(bm.folder.clone()),
                            visit_count,
                            is_bookmarked: true,
                        });
                    }
                }
            }

            if filters.history {
                for h in self.history.iter() {
                    if results.len() >= limit {
                        break;
                    }
                    let key = normalize_url_key(&h.url);
                    if seen_urls.insert(key) {
                        results.push(AutocompleteSuggestion {
                            kind: SuggestionKind::History,
                            url: h.url.clone(),
                            title: h.title.clone(),
                            score: 1000
                                + recency_bonus(h.last_visited_ms, current_ms)
                                + (h.visit_count as i64) * 5,
                            tab_id: None,
                            folder: None,
                            visit_count: h.visit_count,
                            is_bookmarked: false,
                        });
                    }
                }
            }
            return results;
        }

        // Build scored candidates from Bookmarks, History, and Open Tabs
        let mut scored: Vec<(String, AutocompleteSuggestion)> = Vec::new();
        let bookmarked_keys: HashSet<String> = self
            .bookmarks
            .iter()
            .map(|b| normalize_url_key(&b.url))
            .collect();
        let mut history_by_key: Option<HashMap<String, &HistoryEntry>> = None;

        if filters.bookmarks {
            for bm in &self.bookmarks {
                if let Some(match_score) = score_match(&bm.title, &bm.url, &raw_lower, &tokens) {
                    let key = normalize_url_key(&bm.url);
                    let hist = history_by_key
                        .get_or_insert_with(|| {
                            let mut map = HashMap::with_capacity(self.history.len());
                            for h in &self.history {
                                map.entry(normalize_url_key(&h.url)).or_insert(h);
                            }
                            map
                        })
                        .get(&key);
                    let visit_count = hist.map(|h| h.visit_count).unwrap_or(0);
                    let recency = hist
                        .map(|h| recency_bonus(h.last_visited_ms, current_ms))
                        .unwrap_or(0);
                    // Bookmarks get a generous relevance boost
                    let total = match_score + 450 + recency + (visit_count.min(50) as i64) * 8;
                    scored.push((
                        key,
                        AutocompleteSuggestion {
                            kind: SuggestionKind::Bookmark,
                            url: bm.url.clone(),
                            title: bm.title.clone(),
                            score: total,
                            tab_id: None,
                            folder: Some(bm.folder.clone()),
                            visit_count,
                            is_bookmarked: true,
                        },
                    ));
                }
            }
        }

        if filters.history {
            for h in &self.history {
                if let Some(match_score) = score_match(&h.title, &h.url, &raw_lower, &tokens) {
                    let key = normalize_url_key(&h.url);
                    let recency = recency_bonus(h.last_visited_ms, current_ms);
                    let freq = ((h.visit_count as f64).ln_1p() * 90.0) as i64;
                    let total = match_score + recency + freq;
                    let is_bm = bookmarked_keys.contains(&key);
                    scored.push((
                        key,
                        AutocompleteSuggestion {
                            kind: SuggestionKind::History,
                            url: h.url.clone(),
                            title: h.title.clone(),
                            score: total,
                            tab_id: None,
                            folder: None,
                            visit_count: h.visit_count,
                            is_bookmarked: is_bm,
                        },
                    ));
                }
            }
        }

        if filters.open_tabs {
            for tab in open_tabs {
                if !is_recordable_url(&tab.url) {
                    continue;
                }
                if let Some(match_score) = score_match(&tab.title, &tab.url, &raw_lower, &tokens) {
                    let key = normalize_url_key(&tab.url);
                    let is_bm = bookmarked_keys.contains(&key);
                    let total = match_score + 320;
                    scored.push((
                        key,
                        AutocompleteSuggestion {
                            kind: SuggestionKind::OpenTab,
                            url: tab.url.clone(),
                            title: tab.title.clone(),
                            score: total,
                            tab_id: Some(tab.tab_id),
                            folder: None,
                            visit_count: 0,
                            is_bookmarked: is_bm,
                        },
                    ));
                }
            }
        }

        // Sort highest score first
        scored.sort_by(|a, b| b.1.score.cmp(&a.1.score));

        for (key, suggestion) in scored {
            if results.len() >= limit {
                break;
            }
            if seen_urls.insert(key) {
                results.push(suggestion);
            }
        }

        results
    }

    // ==================== NETSCAPE BOOKMARKS HTML IMPORT / EXPORT ====================

    /// Exports all bookmarks in standard Netscape Bookmark HTML format
    /// (compatible with Chrome, Edge, Firefox, Brave, Opera).
    pub fn export_bookmarks_html(&self) -> String {
        let mut out = String::from(
            "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n\
             <!-- This is an automatically generated file by Chromanion. -->\n\
             <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n\
             <TITLE>Favoris Chromanion</TITLE>\n\
             <H1>Favoris Chromanion</H1>\n\
             <DL><p>\n",
        );

        let mut folders: Vec<String> = Vec::new();
        for bm in &self.bookmarks {
            let f = if bm.folder.trim().is_empty() {
                DEFAULT_BOOKMARK_FOLDER.to_string()
            } else {
                bm.folder.clone()
            };
            if !folders.contains(&f) {
                folders.push(f);
            }
        }

        for folder in folders {
            let is_bar = folder.eq_ignore_ascii_case(DEFAULT_BOOKMARK_FOLDER);
            let bar_attr = if is_bar {
                " PERSONAL_TOOLBAR_FOLDER=\"true\""
            } else {
                ""
            };
            out.push_str(&format!(
                "    <DT><H3{bar_attr}>{}</H3>\n    <DL><p>\n",
                escape_html(&folder)
            ));
            for bm in &self.bookmarks {
                let f = if bm.folder.trim().is_empty() {
                    DEFAULT_BOOKMARK_FOLDER
                } else {
                    bm.folder.as_str()
                };
                if f == folder {
                    let add_date = bm.created_at_ms / 1000;
                    out.push_str(&format!(
                        "        <DT><A HREF=\"{}\" ADD_DATE=\"{}\">{}</A>\n",
                        escape_html(&bm.url),
                        add_date,
                        escape_html(&bm.title)
                    ));
                }
            }
            out.push_str("    </DL><p>\n");
        }

        out.push_str("</DL><p>\n");
        out
    }

    /// Imports bookmarks from standard Netscape Bookmark HTML (Chrome/Edge/Firefox/Brave exports).
    /// Returns the number of imported/updated bookmarks.
    pub fn import_bookmarks_html(&mut self, html: &str) -> usize {
        let mut imported = 0usize;
        let mut folder_stack: Vec<String> = Vec::new();
        let mut pending_folder: Option<String> = None;

        let mut cursor = html;
        while let Some(lt) = cursor.find('<') {
            cursor = &cursor[lt + 1..];
            let Some(gt) = cursor.find('>') else {
                break;
            };
            let tag_raw = &cursor[..gt];
            let after_tag = &cursor[gt + 1..];
            let tag_trim = tag_raw.trim();
            let tag_upper = tag_trim.to_ascii_uppercase();

            if tag_upper.starts_with("H3")
                && (tag_upper.len() == 2
                    || tag_upper.as_bytes()[2].is_ascii_whitespace())
            {
                if let Some(end_idx) = find_closing_tag_ci(after_tag, "h3") {
                    let raw_name = unescape_html(after_tag[..end_idx].trim());
                    if !raw_name.is_empty() {
                        let mapped = if tag_upper.contains("PERSONAL_TOOLBAR_FOLDER=\"TRUE\"")
                            || raw_name.eq_ignore_ascii_case("Bookmarks bar")
                            || raw_name.eq_ignore_ascii_case("Bookmarks Toolbar")
                            || raw_name.eq_ignore_ascii_case("Favorites bar")
                            || raw_name.eq_ignore_ascii_case("Barre de favoris")
                        {
                            DEFAULT_BOOKMARK_FOLDER.to_string()
                        } else {
                            raw_name
                        };
                        pending_folder = Some(mapped);
                    }
                }
            } else if tag_upper == "DL" || tag_upper.starts_with("DL ") {
                if let Some(f) = pending_folder.take() {
                    folder_stack.push(f);
                } else if !folder_stack.is_empty() {
                    let cur = folder_stack.last().cloned().unwrap();
                    folder_stack.push(cur);
                }
            } else if tag_upper.starts_with("/DL") {
                folder_stack.pop();
            } else if tag_upper.starts_with("A ") || tag_upper.starts_with("A\t") {
                if let Some(href) = extract_html_attr(tag_trim, "href") {
                    let url = unescape_html(href.trim());
                    let title = find_closing_tag_ci(after_tag, "a")
                        .map(|end_idx| unescape_html(after_tag[..end_idx].trim()))
                        .unwrap_or_default();
                    let folder = folder_stack
                        .last()
                        .cloned()
                        .unwrap_or_else(|| DEFAULT_BOOKMARK_FOLDER.to_string());
                    if self.add_or_update_bookmark(url, title, Some(folder)).is_some() {
                        imported += 1;
                    }
                }
            }

            cursor = after_tag;
        }

        imported
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn unescape_html(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn find_closing_tag_ci(haystack: &str, tag_name: &str) -> Option<usize> {
    let lower = haystack.to_ascii_lowercase();
    let needle = format!("</{tag_name}");
    lower.find(&needle)
}

fn extract_html_attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{attr}=");
    let pos = lower.find(&needle)?;
    let rest = &tag[pos + needle.len()..].trim_start();
    if let Some(quoted) = rest.strip_prefix('"') {
        let end = quoted.find('"')?;
        Some(&quoted[..end])
    } else if let Some(quoted) = rest.strip_prefix('\'') {
        let end = quoted.find('\'')?;
        Some(&quoted[..end])
    } else {
        let end = rest
            .find(|c: char| c.is_ascii_whitespace())
            .unwrap_or(rest.len());
        Some(&rest[..end])
    }
}

pub fn is_recordable_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    if !(lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("file://")) {
        return false;
    }
    if lower.contains("chromanion-ui.localhost") {
        return false;
    }
    true
}

pub fn normalize_url_key(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    // Strip trailing slash only when there is no query/fragment
    strip_normalized_url(trimmed).to_ascii_lowercase()
}

#[inline]
fn strip_normalized_url(url: &str) -> &str {
    let trimmed = url.trim();
    if !trimmed.contains('?') && !trimmed.contains('#') {
        trimmed.trim_end_matches('/')
    } else {
        trimmed
    }
}

#[inline]
fn normalized_url_eq(a: &str, b: &str) -> bool {
    strip_normalized_url(a).eq_ignore_ascii_case(strip_normalized_url(b))
}

fn clean_title_or_host(title: &str, url: &str) -> String {
    let trimmed = title.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    strip_scheme(url).trim_end_matches('/').to_string()
}

fn looks_like_raw_url(title: &str, url: &str) -> bool {
    let t = strip_scheme(title).trim_end_matches('/');
    let u = strip_scheme(url).trim_end_matches('/');
    t.eq_ignore_ascii_case(u)
}

fn strip_scheme(url: &str) -> &str {
    url.strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url)
}

fn strip_scheme_and_www(url: &str) -> &str {
    let s = strip_scheme(url);
    s.strip_prefix("www.").unwrap_or(s)
}

fn tokenize_query(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn matches_all_tokens(title: &str, url: &str, tokens: &[String]) -> bool {
    let title_l = title.to_ascii_lowercase();
    let url_l = url.to_ascii_lowercase();
    tokens
        .iter()
        .all(|tok| title_l.contains(tok) || url_l.contains(tok))
}

fn score_match(title: &str, url: &str, raw_lower: &str, tokens: &[String]) -> Option<i64> {
    let title_l = title.to_ascii_lowercase();
    let url_l = url.to_ascii_lowercase();
    let host_and_path = strip_scheme_and_www(&url_l);
    let host = host_and_path.split('/').next().unwrap_or(host_and_path);

    if !tokens
        .iter()
        .all(|tok| title_l.contains(tok) || url_l.contains(tok))
    {
        return None;
    }

    let mut score: i64 = 100;

    // Strongest match: host starts with query (e.g. "git" -> "github.com")
    if host.starts_with(raw_lower) {
        score += 900;
        // Prefer root pages when typing a domain prefix
        if !host_and_path.contains('/') || host_and_path.ends_with('/') {
            score += 180;
        }
    } else if host_and_path.starts_with(raw_lower) {
        score += 750;
    } else if title_l.starts_with(raw_lower) {
        score += 700;
    } else if host.contains(raw_lower) {
        score += 500;
    } else if title_l.contains(raw_lower) {
        score += 420;
    } else if url_l.contains(raw_lower) {
        score += 280;
    }

    // Bonus for word-boundary token matches in title or host
    for tok in tokens {
        if host.starts_with(tok) {
            score += 140;
        } else if title_l.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(tok)) {
            score += 90;
        }
    }

    // Slightly favor shorter, cleaner URLs on ties
    score -= (url.len().min(120) as i64) / 3;
    Some(score)
}

fn recency_bonus(last_visited_ms: u64, current_ms: u64) -> i64 {
    let age_secs = current_ms.saturating_sub(last_visited_ms) / 1000;
    if age_secs < 3_600 {
        300 // Last hour
    } else if age_secs < 86_400 {
        220 // Last 24h
    } else if age_secs < 7 * 86_400 {
        130 // Last week
    } else if age_secs < 30 * 86_400 {
        60 // Last month
    } else {
        10
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn atomic_write_json_compact<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec(value)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmarks_crud_and_persistence_roundtrip() {
        let dir = std::env::temp_dir().join("chromanion_places_test_bm");
        let _ = fs::remove_dir_all(&dir);
        let bm_path = dir.join("bookmarks.json");
        let hist_path = dir.join("history.json");

        let mut store = PlacesStore::load_or_default(&bm_path, &hist_path);
        assert!(!store.is_bookmarked("https://rust-lang.org"));

        let added = store
            .add_or_update_bookmark(
                "https://www.rust-lang.org/".into(),
                "Rust Programming Language".into(),
                None,
            )
            .unwrap();
        assert_eq!(added.folder, DEFAULT_BOOKMARK_FOLDER);
        assert!(store.is_bookmarked("https://www.rust-lang.org"));
        assert!(store.is_bookmarked("https://www.rust-lang.org/"));

        // Duplicate normalized URL updates in place instead of creating duplicate
        store.add_or_update_bookmark(
            "https://www.rust-lang.org".into(),
            "Rust Lang".into(),
            Some("Dev".into()),
        );
        assert_eq!(store.bookmarks.len(), 1);
        assert_eq!(store.bookmarks[0].title, "Rust Lang");
        assert_eq!(store.bookmarks[0].folder, "Dev");

        // Internal URLs are rejected
        assert!(store
            .add_or_update_bookmark("chromanion://settings".into(), "Paramètres".into(), None)
            .is_none());

        store.save_bookmarks(&bm_path).unwrap();

        let reloaded = PlacesStore::load_or_default(&bm_path, &hist_path);
        assert_eq!(reloaded.bookmarks.len(), 1);
        assert_eq!(reloaded.bookmarks[0].title, "Rust Lang");
        assert_eq!(reloaded.bookmarks[0].folder, "Dev");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_records_visits_deduplicates_and_clears_ranges() {
        let dir = std::env::temp_dir().join("chromanion_places_test_hist");
        let _ = fs::remove_dir_all(&dir);
        let bm_path = dir.join("bookmarks.json");
        let hist_path = dir.join("history.json");

        let mut store = PlacesStore::load_or_default(&bm_path, &hist_path);
        let t0 = 1_700_000_000_000u64;

        // Visit 1
        assert!(store.record_visit_at("https://github.com/rust-lang/rust", "github.com/rust-lang/rust", t0));
        // Rapid duplicate within 2s (e.g. PageLoad::Finished after Navigation) does not double count
        assert!(store.record_visit_at("https://github.com/rust-lang/rust", "GitHub - rust-lang/rust", t0 + 2_000));
        // Exact same rapid event again with unchanged title/url is a no-op (avoids redundant disk save)
        assert!(!store.record_visit_at("https://github.com/rust-lang/rust", "GitHub - rust-lang/rust", t0 + 2_500));
        assert_eq!(store.history.len(), 1);
        assert_eq!(store.history[0].visit_count, 1);
        assert_eq!(store.history[0].title, "GitHub - rust-lang/rust");

        // Revisit 2 minutes later increments visit_count
        assert!(store.record_visit_at("https://github.com/rust-lang/rust/", "", t0 + 120_000));
        assert_eq!(store.history.len(), 1);
        assert_eq!(store.history[0].visit_count, 2);
        // Existing good title is preserved when revisit has empty title
        assert_eq!(store.history[0].title, "GitHub - rust-lang/rust");

        // Add an older visit (3 hours ago)
        assert!(store.record_visit_at("https://example.org", "Example Domain", t0 - 3 * 3_600_000));
        assert_eq!(store.history.len(), 2);

        // Save and reload
        store.save_history(&hist_path).unwrap();
        let mut reloaded = PlacesStore::load_or_default(&bm_path, &hist_path);
        assert_eq!(reloaded.history.len(), 2);
        assert_eq!(reloaded.history[0].url, "https://github.com/rust-lang/rust/");

        // Clear last hour removes GitHub but keeps Example (3h old)
        let removed = reloaded.clear_history_at(ClearHistoryRange::LastHour, t0 + 180_000);
        assert_eq!(removed, 1);
        assert_eq!(reloaded.history.len(), 1);
        assert_eq!(reloaded.history[0].url, "https://example.org");

        // Internal URLs ignored
        assert!(!reloaded.record_visit_at("chromanion://newtab", "Nouvel onglet", t0));
        assert!(!reloaded.record_visit_at("about:blank", "", t0));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn autocomplete_ranks_bookmarks_frecency_and_open_tabs() {
        let mut store = PlacesStore::default();
        let now = 1_700_000_000_000u64;

        store.add_or_update_bookmark(
            "https://github.com".into(),
            "GitHub".into(),
            Some(DEFAULT_BOOKMARK_FOLDER.into()),
        );
        store.record_visit_at("https://github.com/notifications", "Notifications · GitHub", now - 60_000);
        store.record_visit_at("https://docs.rs/wry", "wry - Rust Docs", now - 30_000);
        store.record_visit_at("https://old.example.com/git-guide", "Old Git Guide", now - 40 * 86_400_000);

        let open_tabs = vec![OpenTabCandidate {
            tab_id: 42,
            url: "https://gitlab.com/dashboard".into(),
            title: "GitLab Dashboard".into(),
        }];

        let res = store.autocomplete_at("git", &open_tabs, 8, now);
        assert!(!res.is_empty());
        // Bookmarked root domain github.com should rank #1
        assert_eq!(res[0].url, "https://github.com");
        assert_eq!(res[0].kind, SuggestionKind::Bookmark);
        // Open tab GitLab should be present with tab_id = Some(42)
        let gitlab = res.iter().find(|r| r.url == "https://gitlab.com/dashboard").unwrap();
        assert_eq!(gitlab.kind, SuggestionKind::OpenTab);
        assert_eq!(gitlab.tab_id, Some(42));

        // Empty query returns bookmarks + recent history
        let empty_res = store.autocomplete_at("", &open_tabs, 6, now);
        assert!(!empty_res.is_empty());
        assert_eq!(empty_res[0].kind, SuggestionKind::Bookmark);
    }

    #[test]
    fn clear_history_range_serde_names_match_ui() {
        assert_eq!(
            serde_json::from_str::<ClearHistoryRange>("\"last_hour\"").unwrap(),
            ClearHistoryRange::LastHour
        );
        assert_eq!(
            serde_json::from_str::<ClearHistoryRange>("\"last24_hours\"").unwrap(),
            ClearHistoryRange::Last24Hours
        );
        assert_eq!(
            serde_json::from_str::<ClearHistoryRange>("\"last7_days\"").unwrap(),
            ClearHistoryRange::Last7Days
        );
        assert_eq!(
            serde_json::from_str::<ClearHistoryRange>("\"all\"").unwrap(),
            ClearHistoryRange::All
        );
    }

    #[test]
    fn bookmarks_update_and_remove_by_id_and_url() {
        let mut store = PlacesStore::default();
        let bm1 = store
            .add_or_update_bookmark("https://docs.rs/wry".into(), "wry docs".into(), None)
            .unwrap();
        let bm2 = store
            .add_or_update_bookmark(
                "https://crates.io/crates/tao/".into(),
                "tao crate".into(),
                Some("Rust".into()),
            )
            .unwrap();

        assert!(store.update_bookmark(
            bm1.id,
            "WRY Documentation".into(),
            "https://docs.rs/wry/latest".into(),
            "Docs".into()
        ));
        assert_eq!(store.bookmarks[0].title, "WRY Documentation");
        assert_eq!(store.bookmarks[0].folder, "Docs");
        // Reject updating to an internal URL
        assert!(!store.update_bookmark(
            bm1.id,
            "Bad".into(),
            "chromanion://settings".into(),
            "Docs".into()
        ));

        assert!(store.remove_bookmark_by_url("https://crates.io/crates/tao"));
        assert_eq!(store.bookmarks.len(), 1);
        assert!(!store.is_bookmarked("https://crates.io/crates/tao/"));

        assert!(store.remove_bookmark(bm1.id));
        assert!(store.bookmarks.is_empty());
        assert!(!store.remove_bookmark(bm2.id));
    }

    #[test]
    fn history_search_title_update_delete_and_all_clear_ranges() {
        let mut store = PlacesStore::default();
        let now = 1_700_000_000_000u64;
        let hour = 3_600_000u64;
        let day = 86_400_000u64;

        store.record_visit_at("https://a.example/recent", "Recent Page", now - 10 * 60_000);
        store.record_visit_at("https://b.example/today", "Rust Guide", now - 6 * hour);
        store.record_visit_at("https://c.example/week", "WebView2 Rust", now - 3 * day);
        store.record_visit_at("https://d.example/old", "Archive Page", now - 20 * day);

        // Title update keeps visit_count unchanged
        assert!(store.update_history_title("https://a.example/recent", "Updated Recent Title"));
        let recent = store
            .history
            .iter()
            .find(|h| h.url == "https://a.example/recent")
            .unwrap();
        assert_eq!(recent.title, "Updated Recent Title");
        assert_eq!(recent.visit_count, 1);

        // Multi-token search (case-insensitive across title + URL)
        let rust_hits = store.search_history("rust webview2", 20);
        assert_eq!(rust_hits.len(), 1);
        assert_eq!(rust_hits[0].url, "https://c.example/week");

        // Delete single entry
        let id_to_delete = recent.id;
        assert!(store.delete_history_entry(id_to_delete));
        assert_eq!(store.history.len(), 3);

        // Clear Last24Hours removes b.example (6h old), keeps c (3d) and d (20d)
        assert_eq!(store.clear_history_at(ClearHistoryRange::Last24Hours, now), 1);
        assert_eq!(store.history.len(), 2);

        // Clear Last7Days removes c.example (3d old), keeps d (20d)
        assert_eq!(store.clear_history_at(ClearHistoryRange::Last7Days, now), 1);
        assert_eq!(store.history.len(), 1);
        assert_eq!(store.history[0].url, "https://d.example/old");

        // Clear All empties history
        assert_eq!(store.clear_history_at(ClearHistoryRange::All, now), 1);
        assert!(store.history.is_empty());
    }

    #[test]
    fn autocomplete_deduplicates_across_sources_and_ignores_internal_urls() {
        let mut store = PlacesStore::default();
        let now = 1_700_000_000_000u64;

        store.add_or_update_bookmark("https://github.com/".into(), "GitHub".into(), None);
        store.record_visit_at("https://github.com", "GitHub · Home", now - 10_000);
        let open_tabs = vec![OpenTabCandidate {
            tab_id: 7,
            url: "https://github.com/".into(),
            title: "GitHub".into(),
        }];

        let res = store.autocomplete_at("github", &open_tabs, 8, now);
        assert_eq!(res.len(), 1, "Normalized URL must be deduplicated across bookmark/history/tab");

        assert!(!is_recordable_url("chromanion://bookmarks"));
        assert!(!is_recordable_url("chromanion://history"));
        assert!(!is_recordable_url("http://chromanion-ui.localhost/index.html"));
        assert!(!is_recordable_url("chrome-extension://abc/popup.html"));
        assert!(!is_recordable_url("about:blank"));
        assert!(is_recordable_url("https://example.com"));
        assert!(is_recordable_url("file:///C:/test.html"));
    }

    #[test]
    fn bookmarks_html_export_and_import_roundtrip() {
        let mut src = PlacesStore::default();
        src.add_or_update_bookmark(
            "https://github.com/rust-lang/rust".into(),
            "Rust & Cargo".into(),
            Some(DEFAULT_BOOKMARK_FOLDER.into()),
        );
        src.add_or_update_bookmark(
            "https://docs.rs/wry".into(),
            "WRY Docs".into(),
            Some("Développement".into()),
        );

        let html = src.export_bookmarks_html();
        assert!(html.contains("NETSCAPE-Bookmark-file-1"));
        assert!(html.contains("Rust &amp; Cargo"));
        assert!(html.contains("Développement"));

        let mut dst = PlacesStore::default();
        let count = dst.import_bookmarks_html(&html);
        assert_eq!(count, 2);
        assert_eq!(dst.bookmarks.len(), 2);
        assert!(dst
            .bookmarks
            .iter()
            .any(|b| b.title == "Rust & Cargo" && b.folder == DEFAULT_BOOKMARK_FOLDER));
        assert!(dst
            .bookmarks
            .iter()
            .any(|b| b.url == "https://docs.rs/wry" && b.folder == "Développement"));

        // Verify autocomplete filters
        let filtered = dst.autocomplete_filtered(
            "rust",
            &[],
            8,
            AutocompleteFilters {
                bookmarks: false,
                history: false,
                open_tabs: false,
            },
            1_700_000_000_000,
        );
        assert!(filtered.is_empty());
    }

    #[test]
    fn bookmark_folders_reorder_batch_and_undo_restore() {
        let mut store = PlacesStore::default();
        assert_eq!(
            store.create_bookmark_folder("  Lecture  ".into()),
            Some("Lecture".into())
        );
        assert!(store.all_folders().contains(&"Lecture".to_string()));

        let b1 = store
            .add_or_update_bookmark("https://a.example".into(), "Alpha".into(), None)
            .unwrap();
        let b2 = store
            .add_or_update_bookmark("https://b.example".into(), "Beta".into(), None)
            .unwrap();
        let b3 = store
            .add_or_update_bookmark("https://c.example".into(), "Gamma".into(), Some("Lecture".into()))
            .unwrap();

        // Reorder b3 before b1 into default folder
        assert!(store.move_bookmark(b3.id, DEFAULT_BOOKMARK_FOLDER.into(), Some(b1.id), false));
        let ids: Vec<u64> = store.bookmarks.iter().map(|b| b.id).collect();
        assert_eq!(ids, vec![b3.id, b1.id, b2.id]);
        assert_eq!(store.bookmarks[0].folder, DEFAULT_BOOKMARK_FOLDER);

        // Batch move b1 and b2 into Lecture, then rename Lecture -> Veille
        assert_eq!(
            store.move_bookmarks_to_folder(&[b1.id, b2.id], "Lecture".into()),
            2
        );
        assert!(store.rename_bookmark_folder("Lecture", "Veille".into()));
        assert!(!store.all_folders().contains(&"Lecture".to_string()));
        assert!(store.all_folders().contains(&"Veille".to_string()));
        assert_eq!(
            store.bookmarks.iter().filter(|b| b.folder == "Veille").count(),
            2
        );

        // Protected folders cannot be renamed or deleted
        assert!(!store.rename_bookmark_folder(DEFAULT_BOOKMARK_FOLDER, "Autre".into()));
        assert!(!store.delete_bookmark_folder(OTHER_BOOKMARKS_FOLDER, false));

        // Safe delete moves contained bookmarks to Autres favoris
        assert!(store.delete_bookmark_folder("Veille", false));
        assert!(!store.all_folders().contains(&"Veille".to_string()));
        assert_eq!(
            store
                .bookmarks
                .iter()
                .filter(|b| b.folder == OTHER_BOOKMARKS_FOLDER)
                .count(),
            2
        );

        // Batch remove + restore undo
        let snapshot: Vec<Bookmark> = store
            .bookmarks
            .iter()
            .filter(|b| b.id == b1.id || b.id == b2.id)
            .cloned()
            .collect();
        assert_eq!(store.remove_bookmarks(&[b1.id, b2.id]), 2);
        assert_eq!(store.bookmarks.len(), 1);
        assert_eq!(store.restore_bookmarks(snapshot), 2);
        assert_eq!(store.bookmarks.len(), 3);
    }
}
