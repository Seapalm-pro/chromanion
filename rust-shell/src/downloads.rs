use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use wry::WebView;

const MAX_DOWNLOAD_HISTORY: usize = 200;
const SPEED_WINDOW: Duration = Duration::from_secs(3);
const SPEED_MAX_SAMPLES: usize = 32;
const SPEED_EMA_PREV_WEIGHT: f64 = 0.65;
const SPEED_EMA_NEW_WEIGHT: f64 = 0.35;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    InProgress,
    Paused,
    Completed,
    Canceled,
    Interrupted,
}

impl DownloadStatus {
    pub fn is_active(self) -> bool {
        matches!(self, Self::InProgress | Self::Paused)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadItem {
    pub id: u64,
    pub url: String,
    pub filename: String,
    pub file_path: String,
    #[serde(default)]
    pub mime_type: String,
    #[serde(default)]
    pub bytes_received: u64,
    #[serde(default)]
    pub total_bytes: Option<u64>,
    pub status: DownloadStatus,
    #[serde(default)]
    pub started_at: u64,
    #[serde(default)]
    pub completed_at: Option<u64>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(skip)]
    pub is_private: bool,
    #[serde(skip)]
    pub speed_bps: Option<u64>,
    #[serde(skip)]
    pub eta_secs: Option<u64>,
    #[serde(skip)]
    pub can_resume: bool,
}

#[derive(Debug, Clone)]
pub enum DownloadNativeEvent {
    Started {
        id: u64,
        url: String,
        file_path: String,
        mime_type: String,
        total_bytes: Option<u64>,
    },
    Progress {
        id: u64,
        bytes_received: u64,
        total_bytes: Option<u64>,
    },
    Paused {
        id: u64,
        bytes_received: u64,
        total_bytes: Option<u64>,
        can_resume: bool,
    },
    Resumed {
        id: u64,
        bytes_received: u64,
        total_bytes: Option<u64>,
    },
    Finished {
        id: u64,
        status: DownloadStatus,
        file_path: Option<String>,
        bytes_received: u64,
        total_bytes: Option<u64>,
        error: Option<String>,
        can_resume: bool,
    },
}

#[derive(Debug, Clone)]
struct DownloadSpeedTracker {
    samples: VecDeque<(Instant, u64)>,
    smoothed_bps: Option<f64>,
}

impl DownloadSpeedTracker {
    fn new(now: Instant, initial_bytes: u64) -> Self {
        let mut samples = VecDeque::with_capacity(SPEED_MAX_SAMPLES);
        samples.push_back((now, initial_bytes));
        Self {
            samples,
            smoothed_bps: None,
        }
    }

    fn reset(&mut self, now: Instant, bytes_received: u64) {
        self.samples.clear();
        self.samples.push_back((now, bytes_received));
        self.smoothed_bps = None;
    }

    fn sample(
        &mut self,
        now: Instant,
        bytes_received: u64,
        total_bytes: Option<u64>,
    ) -> (Option<u64>, Option<u64>) {
        // If the transfer restarted from a lower byte offset (e.g. non-Range server), reset baseline.
        if let Some(&(_, last_b)) = self.samples.back() {
            if bytes_received < last_b {
                self.reset(now, bytes_received);
                return (None, None);
            }
        }

        // Prune samples older than SPEED_WINDOW while retaining one baseline sample at the window edge.
        while self.samples.len() >= 2 {
            if let Some(&(second_t, _)) = self.samples.get(1) {
                if now.saturating_duration_since(second_t) >= SPEED_WINDOW {
                    self.samples.pop_front();
                    continue;
                }
            }
            break;
        }

        let should_push = match self.samples.back() {
            None => true,
            Some(&(last_t, last_b)) => {
                now.saturating_duration_since(last_t) >= Duration::from_millis(60)
                    || bytes_received != last_b
            }
        };
        if should_push {
            if self.samples.len() >= SPEED_MAX_SAMPLES {
                self.samples.pop_front();
            }
            self.samples.push_back((now, bytes_received));
        }

        let Some(&(first_t, first_b)) = self.samples.front() else {
            return (None, None);
        };
        let dt = now.saturating_duration_since(first_t).as_secs_f64();
        let delta = bytes_received.saturating_sub(first_b);

        if dt >= 0.05 && delta > 0 {
            let window_bps = (delta as f64) / dt;
            let smoothed = match self.smoothed_bps {
                Some(prev) => prev * SPEED_EMA_PREV_WEIGHT + window_bps * SPEED_EMA_NEW_WEIGHT,
                None => window_bps,
            };
            self.smoothed_bps = Some(smoothed);
            let speed_u64 = smoothed.round().max(1.0) as u64;
            let eta = compute_eta_secs(bytes_received, total_bytes, smoothed);
            (Some(speed_u64), eta)
        } else if let Some(prev) = self.smoothed_bps {
            if dt >= SPEED_WINDOW.as_secs_f64() && delta == 0 {
                (Some(0), None)
            } else {
                let speed_u64 = prev.round().max(0.0) as u64;
                let eta = compute_eta_secs(bytes_received, total_bytes, prev);
                (Some(speed_u64), eta)
            }
        } else {
            (None, None)
        }
    }
}

fn compute_eta_secs(
    bytes_received: u64,
    total_bytes: Option<u64>,
    speed_bps: f64,
) -> Option<u64> {
    let total = total_bytes?;
    if total == 0 {
        return None;
    }
    if bytes_received >= total {
        return Some(0);
    }
    if !speed_bps.is_finite() || speed_bps < 1.0 {
        return None;
    }
    let remaining = (total - bytes_received) as f64;
    Some((remaining / speed_bps).ceil().max(1.0) as u64)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadManager {
    pub next_id: u64,
    pub items: Vec<DownloadItem>,
    #[serde(skip)]
    speed_trackers: HashMap<u64, DownloadSpeedTracker>,
}

impl Default for DownloadManager {
    fn default() -> Self {
        Self {
            next_id: 1,
            items: Vec::new(),
            speed_trackers: HashMap::new(),
        }
    }
}

impl DownloadManager {
    pub fn load_or_default(path: &Path) -> Self {
        let mut mgr = fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<DownloadManager>(&raw).ok())
            .unwrap_or_default();

        let mut max_id = mgr.next_id.max(1);
        for item in &mut mgr.items {
            max_id = max_id.max(item.id + 1);
            item.speed_bps = None;
            item.eta_secs = None;
            item.can_resume = false;
            // Any download left active (in-progress or paused) when the browser closed is now interrupted.
            if item.status.is_active() {
                item.status = DownloadStatus::Interrupted;
                if item.error.is_none() {
                    item.error = Some("Interrompu à la fermeture".to_string());
                }
            }
        }
        mgr.next_id = max_id;
        mgr
    }

    pub fn save_to_disk(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let persisted = DownloadManager {
            next_id: self.next_id,
            items: self
                .items
                .iter()
                .filter(|d| !d.is_private)
                .cloned()
                .collect(),
            speed_trackers: HashMap::new(),
        };
        let json = serde_json::to_string_pretty(&persisted)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn record_started(
        &mut self,
        id: u64,
        url: String,
        file_path: String,
        mime_type: String,
        total_bytes: Option<u64>,
        is_private: bool,
    ) {
        self.next_id = self.next_id.max(id + 1);
        let filename = Path::new(&file_path)
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| "telechargement".to_string());

        let item = DownloadItem {
            id,
            url,
            filename,
            file_path,
            mime_type,
            bytes_received: 0,
            total_bytes,
            status: DownloadStatus::InProgress,
            started_at: unix_now_secs(),
            completed_at: None,
            error: None,
            is_private,
            speed_bps: None,
            eta_secs: None,
            can_resume: false,
        };
        self.items.insert(0, item);
        self.speed_trackers
            .insert(id, DownloadSpeedTracker::new(Instant::now(), 0));
        if self.items.len() > MAX_DOWNLOAD_HISTORY {
            let removed = self.items.split_off(MAX_DOWNLOAD_HISTORY);
            for old in removed {
                self.speed_trackers.remove(&old.id);
            }
        }
    }

    /// Resets an existing interrupted/canceled download in-place for a fresh relaunch
    /// (moving it to the top of the list so the user sees it immediately without duplicate dead rows).
    pub fn restart_existing(
        &mut self,
        id: u64,
        file_path: String,
        total_bytes: Option<u64>,
    ) -> bool {
        let Some(pos) = self.items.iter().position(|d| d.id == id) else {
            return false;
        };
        let mut item = self.items.remove(pos);
        if !file_path.trim().is_empty() {
            if let Some(name) = Path::new(&file_path)
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|s| !s.trim().is_empty())
            {
                item.filename = name.to_string();
            }
            item.file_path = file_path;
        }
        let partial_existing = fs::metadata(partial_download_path(Path::new(&item.file_path)))
            .ok()
            .map(|m| m.len())
            .unwrap_or(0);
        item.bytes_received = partial_existing;
        if total_bytes.is_some() {
            item.total_bytes = total_bytes;
        }
        item.status = DownloadStatus::InProgress;
        item.started_at = unix_now_secs();
        item.completed_at = None;
        item.error = None;
        item.speed_bps = None;
        item.eta_secs = None;
        item.can_resume = false;
        self.items.insert(0, item);
        self.speed_trackers.insert(
            id,
            DownloadSpeedTracker::new(Instant::now(), partial_existing),
        );
        true
    }

    pub fn update_progress(
        &mut self,
        id: u64,
        bytes_received: u64,
        total_bytes: Option<u64>,
    ) -> Option<(u64, Option<u64>, Option<u64>, Option<u64>)> {
        self.update_progress_at(id, bytes_received, total_bytes, Instant::now())
    }

    pub fn update_progress_at(
        &mut self,
        id: u64,
        bytes_received: u64,
        total_bytes: Option<u64>,
        now: Instant,
    ) -> Option<(u64, Option<u64>, Option<u64>, Option<u64>)> {
        let item = self.items.iter_mut().find(|d| d.id == id)?;
        if item.status != DownloadStatus::InProgress {
            return None;
        }
        let effective_total = total_bytes.or(item.total_bytes);
        let tracker = self
            .speed_trackers
            .entry(id)
            .or_insert_with(|| DownloadSpeedTracker::new(now, item.bytes_received));
        let (speed_bps, eta_secs) = tracker.sample(now, bytes_received, effective_total);

        let changed = item.bytes_received != bytes_received
            || (total_bytes.is_some() && item.total_bytes != total_bytes)
            || item.speed_bps != speed_bps
            || item.eta_secs != eta_secs;

        item.bytes_received = bytes_received;
        if total_bytes.is_some() {
            item.total_bytes = total_bytes;
        }
        item.speed_bps = speed_bps;
        item.eta_secs = eta_secs;

        if changed {
            Some((item.bytes_received, item.total_bytes, speed_bps, eta_secs))
        } else {
            None
        }
    }

    pub fn mark_paused(
        &mut self,
        id: u64,
        bytes_received: u64,
        total_bytes: Option<u64>,
        can_resume: bool,
    ) -> bool {
        let Some(item) = self.items.iter_mut().find(|d| d.id == id) else {
            return false;
        };
        if !matches!(
            item.status,
            DownloadStatus::InProgress | DownloadStatus::Paused
        ) {
            return false;
        }
        item.status = DownloadStatus::Paused;
        item.bytes_received = bytes_received.max(item.bytes_received);
        if total_bytes.is_some() {
            item.total_bytes = total_bytes;
        }
        item.speed_bps = None;
        item.eta_secs = None;
        item.can_resume = can_resume;
        item.error = None;
        self.speed_trackers.remove(&id);
        true
    }

    pub fn mark_resumed(
        &mut self,
        id: u64,
        bytes_received: u64,
        total_bytes: Option<u64>,
    ) -> bool {
        self.mark_resumed_at(id, bytes_received, total_bytes, Instant::now())
    }

    pub fn mark_resumed_at(
        &mut self,
        id: u64,
        bytes_received: u64,
        total_bytes: Option<u64>,
        now: Instant,
    ) -> bool {
        let Some(item) = self.items.iter_mut().find(|d| d.id == id) else {
            return false;
        };
        if matches!(
            item.status,
            DownloadStatus::Completed | DownloadStatus::Canceled
        ) {
            return false;
        }
        let was_active = item.status == DownloadStatus::InProgress;
        item.status = DownloadStatus::InProgress;
        if bytes_received > 0 {
            item.bytes_received = bytes_received;
        }
        if total_bytes.is_some() {
            item.total_bytes = total_bytes;
        }
        item.completed_at = None;
        item.error = None;
        item.speed_bps = None;
        item.eta_secs = None;
        item.can_resume = false;
        if !was_active {
            self.speed_trackers
                .insert(id, DownloadSpeedTracker::new(now, item.bytes_received));
        }
        !was_active
    }

    #[allow(clippy::too_many_arguments)]
    pub fn mark_finished(
        &mut self,
        id: u64,
        status: DownloadStatus,
        file_path: Option<String>,
        bytes_received: u64,
        total_bytes: Option<u64>,
        error: Option<String>,
        can_resume: bool,
    ) -> bool {
        let Some(item) = self.items.iter_mut().find(|d| d.id == id) else {
            return false;
        };
        if let Some(fp) = file_path {
            if !fp.trim().is_empty() {
                if let Some(name) = Path::new(&fp).file_name().and_then(|n| n.to_str()) {
                    item.filename = name.to_string();
                }
                item.file_path = fp;
            }
        }
        let disk_size = if status == DownloadStatus::Completed {
            fs::metadata(&item.file_path).ok().map(|m| m.len())
        } else {
            None
        };
        let effective_bytes = disk_size.unwrap_or(bytes_received).max(item.bytes_received);
        item.bytes_received = effective_bytes;
        if status == DownloadStatus::Completed {
            item.total_bytes = Some(effective_bytes);
        } else if total_bytes.is_some() {
            item.total_bytes = total_bytes;
        }
        item.status = status;
        item.completed_at = Some(unix_now_secs());
        item.error = error;
        item.speed_bps = None;
        item.eta_secs = None;
        item.can_resume = status == DownloadStatus::Interrupted && can_resume;
        self.speed_trackers.remove(&id);
        true
    }

    pub fn find(&self, id: u64) -> Option<&DownloadItem> {
        self.items.iter().find(|d| d.id == id)
    }

    pub fn remove_item(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|d| d.id != id);
        self.speed_trackers.remove(&id);
        self.items.len() != before
    }

    pub fn clear_finished(&mut self) -> Vec<u64> {
        let mut removed = Vec::new();
        self.items.retain(|d| {
            if d.status.is_active() {
                true
            } else {
                removed.push(d.id);
                false
            }
        });
        for id in &removed {
            self.speed_trackers.remove(id);
        }
        removed
    }

    /// Merges historical download records imported from another browser, deduplicating
    /// by `(url, file_path)` and keeping the newest entries first.
    pub fn merge_imported_downloads(
        &mut self,
        imported: &[crate::importer::ImportedDownload],
    ) -> usize {
        if imported.is_empty() {
            return 0;
        }
        let mut seen: std::collections::HashSet<(String, String)> = self
            .items
            .iter()
            .map(|d| (d.url.to_ascii_lowercase(), d.file_path.to_ascii_lowercase()))
            .collect();
        let mut added = 0usize;

        for rec in imported {
            let key = (
                rec.url.to_ascii_lowercase(),
                rec.file_path.to_ascii_lowercase(),
            );
            if !seen.insert(key) {
                continue;
            }
            let id = self.next_id.max(1);
            self.next_id = id + 1;
            let bytes = if rec.status == DownloadStatus::Completed {
                rec.total_bytes.unwrap_or(0)
            } else {
                0
            };
            self.items.push(DownloadItem {
                id,
                url: rec.url.clone(),
                filename: rec.filename.clone(),
                file_path: rec.file_path.clone(),
                mime_type: rec.mime_type.clone(),
                bytes_received: bytes,
                total_bytes: rec.total_bytes,
                status: rec.status,
                started_at: rec.started_at,
                completed_at: rec.completed_at,
                error: None,
                is_private: false,
                speed_bps: None,
                eta_secs: None,
                can_resume: false,
            });
            added += 1;
        }

        if added > 0 {
            self.items.sort_by(|a, b| b.started_at.cmp(&a.started_at));
            if self.items.len() > MAX_DOWNLOAD_HISTORY {
                self.items.truncate(MAX_DOWNLOAD_HISTORY);
            }
        }
        added
    }

    #[cfg(test)]
    pub fn active_count(&self) -> usize {
        self.items.iter().filter(|d| d.status.is_active()).count()
    }
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn default_downloads_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("CHROMANION_SHELL_DOWNLOADS_DIR") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("Downloads");
        }
    }
    PathBuf::from("Downloads")
}

pub fn effective_downloads_dir(configured: &str) -> PathBuf {
    let trimmed = configured.trim().trim_matches('"');
    if !trimmed.is_empty() {
        PathBuf::from(trimmed)
    } else {
        default_downloads_dir()
    }
}

pub fn sanitize_filename(raw: &str) -> String {
    let leaf = Path::new(raw)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(raw);
    let cleaned: String = leaf
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "telechargement".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn partial_download_path(dest: &Path) -> PathBuf {
    let mut os = dest.as_os_str().to_os_string();
    os.push(".crdownload");
    PathBuf::from(os)
}

/// Computes a non-colliding file path inside `dir` (creating `dir` if needed).
/// If `report.pdf` exists, returns `report (1).pdf`, `report (2).pdf`, etc.
pub fn resolve_unique_download_path(dir: &Path, suggested_name: &str) -> PathBuf {
    let _ = fs::create_dir_all(dir);
    let safe_name = sanitize_filename(suggested_name);
    let candidate = dir.join(&safe_name);
    if !candidate.exists() {
        return candidate;
    }

    let p = Path::new(&safe_name);
    let stem = p
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&safe_name);
    let ext = p.extension().and_then(|e| e.to_str());

    for n in 1..=9999u32 {
        let numbered = match ext {
            Some(e) if !e.is_empty() => format!("{stem} ({n}).{e}"),
            _ => format!("{stem} ({n})"),
        };
        let next = dir.join(numbered);
        if !next.exists() {
            return next;
        }
    }

    dir.join(format!("{stem}-{}", unix_now_secs()))
}

/// Optional automated test override for « Demander où enregistrer chaque fichier »:
/// `CHROMANION_SHELL_TEST_SAVE_AS` accepts one or more `|`-separated entries, where each entry
/// is either `"cancel"` (simulates clicking Cancel) or an absolute destination file path.
static TEST_SAVE_AS_COUNTER: AtomicUsize = AtomicUsize::new(0);

pub fn has_test_save_as_override() -> bool {
    std::env::var("CHROMANION_SHELL_TEST_SAVE_AS")
        .ok()
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
}

pub fn next_test_save_as_override() -> Option<Option<PathBuf>> {
    let raw = std::env::var("CHROMANION_SHELL_TEST_SAVE_AS").ok()?;
    let parts: Vec<&str> = raw
        .split('|')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }
    let idx = TEST_SAVE_AS_COUNTER.fetch_add(1, Ordering::Relaxed);
    let entry = parts.get(idx).or_else(|| parts.last()).copied()?;
    if entry.eq_ignore_ascii_case("cancel") {
        Some(None)
    } else {
        Some(Some(PathBuf::from(entry)))
    }
}

/// Opens a native Windows « Enregistrer sous » dialog so the user chooses where to save a download.
#[cfg(target_os = "windows")]
pub fn pick_save_download_path(
    owner_hwnd: isize,
    default_dir: &Path,
    suggested_name: &str,
) -> Option<PathBuf> {
    if let Some(override_res) = next_test_save_as_override() {
        return override_res;
    }

    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };

    let _ = fs::create_dir_all(default_dir);
    let safe_name = sanitize_filename(suggested_name);
    let ext_opt: Option<String> = Path::new(&safe_name)
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| !e.is_empty() && e.len() <= 12 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
        .map(|e| e.to_ascii_lowercase());

    let filter: Vec<u16> = if let Some(ref ext) = ext_opt {
        let upper = ext.to_ascii_uppercase();
        format!("Fichiers {upper} (*.{ext})\0*.{ext}\0Tous les fichiers (*.*)\0*.*\0\0")
            .encode_utf16()
            .collect()
    } else {
        "Tous les fichiers (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect()
    };

    let def_ext: Option<Vec<u16>> = ext_opt
        .as_ref()
        .map(|e| format!("{e}\0").encode_utf16().collect());
    let init_dir: Vec<u16> = default_dir
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let title: Vec<u16> = "Enregistrer le téléchargement sous\0".encode_utf16().collect();

    let mut file_buf = vec![0u16; 4096];
    let name_wide: Vec<u16> = safe_name.encode_utf16().collect();
    let copy_len = name_wide.len().min(file_buf.len() - 1);
    file_buf[..copy_len].copy_from_slice(&name_wide[..copy_len]);

    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner_hwnd as HWND;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = file_buf.len() as u32;
    ofn.lpstrInitialDir = init_dir.as_ptr();
    ofn.lpstrTitle = title.as_ptr();
    ofn.lpstrDefExt = def_ext
        .as_ref()
        .map(|v| v.as_ptr())
        .unwrap_or(std::ptr::null());
    ofn.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

    let ok = unsafe { GetSaveFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let nul = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
    let selected = String::from_utf16_lossy(&file_buf[..nul]);
    if selected.trim().is_empty() {
        None
    } else {
        Some(PathBuf::from(selected))
    }
}

#[cfg(not(target_os = "windows"))]
pub fn pick_save_download_path(
    _owner_hwnd: isize,
    _default_dir: &Path,
    _suggested_name: &str,
) -> Option<PathBuf> {
    next_test_save_as_override().flatten()
}

#[cfg(target_os = "windows")]
pub fn open_file_in_os(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if !p.exists() {
        return Err("Le fichier n'existe plus sur le disque.".to_string());
    }
    std::process::Command::new("explorer.exe")
        .arg(p)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Impossible d'ouvrir le fichier : {e}"))
}

#[cfg(not(target_os = "windows"))]
pub fn open_file_in_os(_path: &str) -> Result<(), String> {
    Err("Non supporté sur cette plateforme".to_string())
}

#[cfg(target_os = "windows")]
pub fn reveal_in_folder(path: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    let p = Path::new(path);
    if p.exists() {
        let safe = path.replace('"', "");
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{safe}\""))
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Impossible d'ouvrir l'Explorateur : {e}"))
    } else if let Some(parent) = p.parent().filter(|d| d.exists()) {
        open_folder_in_os(parent)
    } else {
        Err("Fichier et dossier parent introuvables.".to_string())
    }
}

#[cfg(not(target_os = "windows"))]
pub fn reveal_in_folder(_path: &str) -> Result<(), String> {
    Err("Non supporté sur cette plateforme".to_string())
}

#[cfg(target_os = "windows")]
pub fn open_folder_in_os(dir: &Path) -> Result<(), String> {
    let _ = fs::create_dir_all(dir);
    std::process::Command::new("explorer.exe")
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Impossible d'ouvrir le dossier : {e}"))
}

#[cfg(not(target_os = "windows"))]
pub fn open_folder_in_os(_dir: &Path) -> Result<(), String> {
    Err("Non supporté sur cette plateforme".to_string())
}

// ============================================================================
// Rust Native HTTP Streaming Downloader (used for Retry / Relaunch with full
// pause, HTTP Range resume, cancel, progress, speed & ETA without spawning tabs)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RustDlMode {
    Running,
    Paused,
    Canceled,
}

struct RustDownloadControl {
    mode: Mutex<RustDlMode>,
    cv: Condvar,
}

impl RustDownloadControl {
    fn new() -> Self {
        Self {
            mode: Mutex::new(RustDlMode::Running),
            cv: Condvar::new(),
        }
    }

    fn current(&self) -> RustDlMode {
        self.mode
            .lock()
            .map(|g| *g)
            .unwrap_or(RustDlMode::Canceled)
    }

    fn set_paused(&self) -> bool {
        let Ok(mut g) = self.mode.lock() else {
            return false;
        };
        if *g == RustDlMode::Running {
            *g = RustDlMode::Paused;
            self.cv.notify_all();
            true
        } else {
            false
        }
    }

    fn set_running(&self) -> bool {
        let Ok(mut g) = self.mode.lock() else {
            return false;
        };
        if *g == RustDlMode::Paused {
            *g = RustDlMode::Running;
            self.cv.notify_all();
            true
        } else {
            false
        }
    }

    fn set_canceled(&self) -> bool {
        let Ok(mut g) = self.mode.lock() else {
            return false;
        };
        if *g != RustDlMode::Canceled {
            *g = RustDlMode::Canceled;
            self.cv.notify_all();
            true
        } else {
            false
        }
    }

    /// Blocks while paused; returns `true` when resumed or `false` if canceled.
    fn wait_while_paused(&self) -> bool {
        let Ok(mut g) = self.mode.lock() else {
            return false;
        };
        while *g == RustDlMode::Paused {
            match self.cv.wait(g) {
                Ok(next) => g = next,
                Err(_) => return false,
            }
        }
        *g == RustDlMode::Running
    }
}

fn rust_downloads_registry() -> &'static Mutex<HashMap<u64, Arc<RustDownloadControl>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, Arc<RustDownloadControl>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn build_download_http_agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .user_agent("Chromanion/0.1 (Windows NT 10.0; Win64; x64)")
        .build()
        .new_agent()
}

fn parse_content_range_total(header_val: &str) -> Option<u64> {
    // Format: "bytes 1024-4095/4096" or "bytes 0-100/*"
    let (_, total_part) = header_val.rsplit_once('/')?;
    let trimmed = total_part.trim();
    if trimmed == "*" {
        None
    } else {
        trimmed.parse::<u64>().ok()
    }
}

fn format_ureq_error(err: &ureq::Error) -> String {
    let msg = err.to_string().to_ascii_lowercase();
    if msg.contains("timeout") || msg.contains("timed out") {
        "Délai réseau dépassé".to_string()
    } else if msg.contains("dns") || msg.contains("connect") || msg.contains("refused") {
        "Erreur réseau".to_string()
    } else {
        "Téléchargement interrompu".to_string()
    }
}

fn pause_rust_download(id: u64) -> bool {
    rust_downloads_registry()
        .lock()
        .ok()
        .and_then(|map| map.get(&id).cloned())
        .map(|ctrl| ctrl.set_paused())
        .unwrap_or(false)
}

fn resume_rust_download(id: u64) -> bool {
    rust_downloads_registry()
        .lock()
        .ok()
        .and_then(|map| map.get(&id).cloned())
        .map(|ctrl| ctrl.set_running())
        .unwrap_or(false)
}

fn can_resume_rust_download(id: u64) -> bool {
    rust_downloads_registry()
        .lock()
        .ok()
        .and_then(|map| map.get(&id).cloned())
        .map(|ctrl| ctrl.current() == RustDlMode::Paused)
        .unwrap_or(false)
}

fn cancel_rust_download(id: u64) -> bool {
    rust_downloads_registry()
        .lock()
        .ok()
        .and_then(|map| map.get(&id).cloned())
        .map(|ctrl| ctrl.set_canceled())
        .unwrap_or(false)
}

fn forget_rust_download(id: u64) {
    if let Ok(mut map) = rust_downloads_registry().lock() {
        if let Some(ctrl) = map.remove(&id) {
            ctrl.set_canceled();
        }
    }
}

/// Launches a background streaming HTTP(S) download in pure Rust (`ureq` + NativeTls +
/// PlatformVerifier), writing to `<dest>.crdownload` with full HTTP Range resume,
/// live pause/resume, cancel, and throttled progress callbacks.
pub fn start_rust_http_download<F>(
    id: u64,
    url: String,
    dest_path: PathBuf,
    cookie_header: Option<String>,
    on_event: F,
) where
    F: Fn(DownloadNativeEvent) + Send + Sync + 'static,
{
    let ctrl = Arc::new(RustDownloadControl::new());
    if let Ok(mut map) = rust_downloads_registry().lock() {
        if let Some(prev) = map.insert(id, Arc::clone(&ctrl)) {
            prev.set_canceled();
        }
    }

    let ctrl_cleanup = Arc::clone(&ctrl);
    let on_event = Arc::new(on_event);
    let _ = std::thread::Builder::new()
        .name(format!("chromanion-dl-{id}"))
        .spawn(move || {
            run_rust_http_download_worker(id, url, dest_path, cookie_header, ctrl, on_event);
            if let Ok(mut map) = rust_downloads_registry().lock() {
                if map
                    .get(&id)
                    .map(|existing| Arc::ptr_eq(existing, &ctrl_cleanup))
                    .unwrap_or(false)
                {
                    map.remove(&id);
                }
            }
        });
}

fn run_rust_http_download_worker<F>(
    id: u64,
    url: String,
    dest_path: PathBuf,
    cookie_header: Option<String>,
    ctrl: Arc<RustDownloadControl>,
    on_event: Arc<F>,
) where
    F: Fn(DownloadNativeEvent) + Send + Sync + 'static,
{
    if let Some(parent) = dest_path.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            on_event(DownloadNativeEvent::Finished {
                id,
                status: DownloadStatus::Interrupted,
                file_path: Some(dest_path.to_string_lossy().to_string()),
                bytes_received: 0,
                total_bytes: None,
                error: Some(format!("Impossible de créer le dossier : {e}")),
                can_resume: false,
            });
            return;
        }
    }

    let part_path = partial_download_path(&dest_path);
    let mut bytes_received = fs::metadata(&part_path).ok().map(|m| m.len()).unwrap_or(0);
    let mut total_bytes: Option<u64> = None;
    let mut range_retried_zero = false;
    let agent = build_download_http_agent();

    loop {
        match ctrl.current() {
            RustDlMode::Canceled => {
                let _ = fs::remove_file(&part_path);
                on_event(DownloadNativeEvent::Finished {
                    id,
                    status: DownloadStatus::Canceled,
                    file_path: Some(dest_path.to_string_lossy().to_string()),
                    bytes_received,
                    total_bytes,
                    error: Some("Annulé".to_string()),
                    can_resume: false,
                });
                return;
            }
            RustDlMode::Paused => {
                on_event(DownloadNativeEvent::Paused {
                    id,
                    bytes_received,
                    total_bytes,
                    can_resume: true,
                });
                if !ctrl.wait_while_paused() {
                    let _ = fs::remove_file(&part_path);
                    on_event(DownloadNativeEvent::Finished {
                        id,
                        status: DownloadStatus::Canceled,
                        file_path: Some(dest_path.to_string_lossy().to_string()),
                        bytes_received,
                        total_bytes,
                        error: Some("Annulé".to_string()),
                        can_resume: false,
                    });
                    return;
                }
                on_event(DownloadNativeEvent::Resumed {
                    id,
                    bytes_received,
                    total_bytes,
                });
                continue;
            }
            RustDlMode::Running => {}
        }

        let mut req = agent.get(&url);
        if let Some(ref cookie) = cookie_header {
            if !cookie.is_empty() {
                req = req.header("Cookie", cookie);
            }
        }
        let requested_range = bytes_received > 0;
        if requested_range {
            req = req.header("Range", &format!("bytes={bytes_received}-"));
        }

        let resp = match req.call() {
            Ok(r) => r,
            Err(err) => {
                on_event(DownloadNativeEvent::Finished {
                    id,
                    status: DownloadStatus::Interrupted,
                    file_path: Some(dest_path.to_string_lossy().to_string()),
                    bytes_received,
                    total_bytes,
                    error: Some(format_ureq_error(&err)),
                    can_resume: false,
                });
                return;
            }
        };

        let status_code = resp.status().as_u16();
        if status_code == 416 && requested_range && !range_retried_zero {
            // Partial file no longer valid against server resource -> retry once from byte 0.
            range_retried_zero = true;
            bytes_received = 0;
            let _ = fs::remove_file(&part_path);
            continue;
        }

        if status_code != 200 && status_code != 206 {
            let err_msg = match status_code {
                401 | 403 => "Accès refusé par le serveur".to_string(),
                404 => "Fichier introuvable (HTTP 404)".to_string(),
                500..=599 => format!("Erreur serveur (HTTP {status_code})"),
                _ => format!("Erreur HTTP {status_code}"),
            };
            on_event(DownloadNativeEvent::Finished {
                id,
                status: DownloadStatus::Interrupted,
                file_path: Some(dest_path.to_string_lossy().to_string()),
                bytes_received,
                total_bytes,
                error: Some(err_msg),
                can_resume: false,
            });
            return;
        }

        let content_length = resp
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok());

        let append_mode = if status_code == 206 && requested_range {
            if let Some(cr) = resp
                .headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
            {
                if let Some(cr_total) = parse_content_range_total(cr) {
                    total_bytes = Some(cr_total);
                }
            }
            if total_bytes.is_none() {
                total_bytes = content_length.map(|cl| bytes_received.saturating_add(cl));
            }
            true
        } else {
            bytes_received = 0;
            total_bytes = content_length;
            false
        };

        let mut file = {
            let open_res = if append_mode {
                OpenOptions::new()
                    .create(true)
                    .write(true)
                    .open(&part_path)
                    .and_then(|mut f| {
                        f.seek(SeekFrom::Start(bytes_received))?;
                        f.set_len(bytes_received)?;
                        Ok(f)
                    })
            } else {
                OpenOptions::new()
                    .create(true)
                    .write(true)
                    .truncate(true)
                    .open(&part_path)
            };
            match open_res {
                Ok(f) => f,
                Err(e) => {
                    on_event(DownloadNativeEvent::Finished {
                        id,
                        status: DownloadStatus::Interrupted,
                        file_path: Some(dest_path.to_string_lossy().to_string()),
                        bytes_received,
                        total_bytes,
                        error: Some(format!("Accès au fichier refusé ({e})")),
                        can_resume: false,
                    });
                    return;
                }
            }
        };

        on_event(DownloadNativeEvent::Progress {
            id,
            bytes_received,
            total_bytes,
        });

        let mut reader = resp.into_body().into_reader();
        let mut buf = [0u8; 32 * 1024];
        let mut last_emit = Instant::now();

        loop {
            match ctrl.current() {
                RustDlMode::Canceled => {
                    drop(file);
                    let _ = fs::remove_file(&part_path);
                    on_event(DownloadNativeEvent::Finished {
                        id,
                        status: DownloadStatus::Canceled,
                        file_path: Some(dest_path.to_string_lossy().to_string()),
                        bytes_received,
                        total_bytes,
                        error: Some("Annulé".to_string()),
                        can_resume: false,
                    });
                    return;
                }
                RustDlMode::Paused => {
                    let _ = file.flush();
                    drop(file);
                    drop(reader);
                    break;
                }
                RustDlMode::Running => {}
            }

            match reader.read(&mut buf) {
                Ok(0) => {
                    let _ = file.flush();
                    drop(file);
                    // Verify completeness if Content-Length was known.
                    if let Some(expected) = total_bytes {
                        if bytes_received < expected {
                            on_event(DownloadNativeEvent::Finished {
                                id,
                                status: DownloadStatus::Interrupted,
                                file_path: Some(dest_path.to_string_lossy().to_string()),
                                bytes_received,
                                total_bytes,
                                error: Some("Connexion interrompue avant la fin".to_string()),
                                can_resume: false,
                            });
                            return;
                        }
                    }
                    // Atomically finalize .crdownload -> dest_path
                    if dest_path.exists() {
                        let _ = fs::remove_file(&dest_path);
                    }
                    if let Err(e) = fs::rename(&part_path, &dest_path) {
                        // Cross-device or transient lock fallback: copy then delete
                        if let Err(copy_err) = fs::copy(&part_path, &dest_path) {
                            on_event(DownloadNativeEvent::Finished {
                                id,
                                status: DownloadStatus::Interrupted,
                                file_path: Some(dest_path.to_string_lossy().to_string()),
                                bytes_received,
                                total_bytes,
                                error: Some(format!(
                                    "Impossible de finaliser le fichier : {e} / {copy_err}"
                                )),
                                can_resume: false,
                            });
                            return;
                        }
                        let _ = fs::remove_file(&part_path);
                    }
                    on_event(DownloadNativeEvent::Finished {
                        id,
                        status: DownloadStatus::Completed,
                        file_path: Some(dest_path.to_string_lossy().to_string()),
                        bytes_received,
                        total_bytes: Some(bytes_received),
                        error: None,
                        can_resume: false,
                    });
                    return;
                }
                Ok(n) => {
                    if let Err(e) = file.write_all(&buf[..n]) {
                        drop(file);
                        on_event(DownloadNativeEvent::Finished {
                            id,
                            status: DownloadStatus::Interrupted,
                            file_path: Some(dest_path.to_string_lossy().to_string()),
                            bytes_received,
                            total_bytes,
                            error: Some(format!("Erreur d'écriture disque : {e}")),
                            can_resume: false,
                        });
                        return;
                    }
                    bytes_received = bytes_received.saturating_add(n as u64);
                    let done_bytes = total_bytes.map(|t| bytes_received >= t).unwrap_or(false);
                    if done_bytes || last_emit.elapsed() >= Duration::from_millis(120) {
                        last_emit = Instant::now();
                        on_event(DownloadNativeEvent::Progress {
                            id,
                            bytes_received,
                            total_bytes,
                        });
                    }
                }
                Err(io_err) => {
                    let _ = file.flush();
                    drop(file);
                    if ctrl.current() == RustDlMode::Canceled {
                        let _ = fs::remove_file(&part_path);
                        on_event(DownloadNativeEvent::Finished {
                            id,
                            status: DownloadStatus::Canceled,
                            file_path: Some(dest_path.to_string_lossy().to_string()),
                            bytes_received,
                            total_bytes,
                            error: Some("Annulé".to_string()),
                            can_resume: false,
                        });
                        return;
                    }
                    let msg = if io_err.kind() == std::io::ErrorKind::TimedOut {
                        "Délai réseau dépassé".to_string()
                    } else {
                        "Erreur réseau".to_string()
                    };
                    on_event(DownloadNativeEvent::Finished {
                        id,
                        status: DownloadStatus::Interrupted,
                        file_path: Some(dest_path.to_string_lossy().to_string()),
                        bytes_received,
                        total_bytes,
                        error: Some(msg),
                        can_resume: false,
                    });
                    return;
                }
            }
        }
    }
}

// ============================================================================
// WebView2 Native COM Download Integration (Windows)
// ============================================================================

#[cfg(target_os = "windows")]
mod native {
    use super::*;
    use std::cell::RefCell;
    use webview2_com::{
        take_pwstr, BytesReceivedChangedEventHandler, DownloadStartingEventHandler,
        GetCookiesCompletedHandler,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2Deferral, ICoreWebView2DownloadOperation,
            ICoreWebView2DownloadStartingEventArgs, ICoreWebView2_2, ICoreWebView2_4,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FAILED,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FORBIDDEN,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED, COREWEBVIEW2_DOWNLOAD_STATE,
            COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS,
        },
        StateChangedEventHandler,
    };
    use windows::core::{Interface, BOOL, HSTRING, PWSTR};
    use wry::WebViewExtWindows;

    struct PendingSaveAs {
        args: ICoreWebView2DownloadStartingEventArgs,
        deferral: ICoreWebView2Deferral,
        op: ICoreWebView2DownloadOperation,
        uri: String,
        mime_type: String,
        total_bytes: Option<u64>,
        next_download_id: Arc<AtomicU64>,
        on_event: Arc<dyn Fn(DownloadNativeEvent) + Send + Sync>,
    }

    static NEXT_SAVE_AS_TOKEN: AtomicU64 = AtomicU64::new(1);

    thread_local! {
        static ACTIVE_DOWNLOADS: RefCell<HashMap<u64, ICoreWebView2DownloadOperation>> =
            RefCell::new(HashMap::new());
        static PENDING_SAVE_AS: RefCell<HashMap<u64, PendingSaveAs>> =
            RefCell::new(HashMap::new());
    }

    fn format_interrupt_reason(reason: COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON) -> String {
        match reason {
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED => "Annulé".to_string(),
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED => "En pause".to_string(),
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED => {
                "Erreur réseau".to_string()
            }
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT => {
                "Délai réseau dépassé".to_string()
            }
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED => {
                "Accès au fichier refusé".to_string()
            }
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => {
                "Espace disque insuffisant".to_string()
            }
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FORBIDDEN => {
                "Accès refusé par le serveur".to_string()
            }
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FAILED => {
                "Erreur serveur".to_string()
            }
            _ => "Téléchargement interrompu".to_string(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn finalize_webview2_download_start(
        args: &ICoreWebView2DownloadStartingEventArgs,
        op: ICoreWebView2DownloadOperation,
        uri: String,
        mime_type: String,
        total_bytes: Option<u64>,
        dest_path: PathBuf,
        next_download_id: &AtomicU64,
        on_event: Arc<dyn Fn(DownloadNativeEvent) + Send + Sync>,
    ) -> windows::core::Result<()> {
        unsafe {
            if let Some(parent) = dest_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let dest_str = dest_path.to_string_lossy().to_string();
            let dest_hs = HSTRING::from(dest_path.as_os_str());
            args.SetResultFilePath(&dest_hs)?;
            args.SetHandled(true)?;

            let dl_id = next_download_id.fetch_add(1, Ordering::Relaxed);
            ACTIVE_DOWNLOADS.with(|map| {
                map.borrow_mut().insert(dl_id, op.clone());
            });

            on_event(DownloadNativeEvent::Started {
                id: dl_id,
                url: uri,
                file_path: dest_str,
                mime_type,
                total_bytes,
            });

            // Track live bytes progress (throttled to ~120ms to avoid IPC floods)
            let progress_cb = Arc::clone(&on_event);
            let mut last_emit = Instant::now() - Duration::from_secs(1);
            let mut bytes_token = 0i64;
            let _ = op.add_BytesReceivedChanged(
                &BytesReceivedChangedEventHandler::create(Box::new(move |op_opt, _| {
                    let Some(op) = op_opt else {
                        return Ok(());
                    };
                    let mut received = 0i64;
                    let mut total = -1i64;
                    let _ = op.BytesReceived(&mut received);
                    let _ = op.TotalBytesToReceive(&mut total);
                    let recv_u64 = received.max(0) as u64;
                    let total_opt = if total > 0 { Some(total as u64) } else { None };
                    let done_bytes = total_opt.map(|t| recv_u64 >= t).unwrap_or(false);
                    if done_bytes || last_emit.elapsed() >= Duration::from_millis(120) {
                        last_emit = Instant::now();
                        progress_cb(DownloadNativeEvent::Progress {
                            id: dl_id,
                            bytes_received: recv_u64,
                            total_bytes: total_opt,
                        });
                    }
                    Ok(())
                })),
                &mut bytes_token,
            );

            // Track pause / resume / completion / cancellation / interruption
            let state_cb = Arc::clone(&on_event);
            let mut state_token = 0i64;
            let _ = op.add_StateChanged(
                &StateChangedEventHandler::create(Box::new(move |op_opt, _| {
                    let Some(op) = op_opt else {
                        return Ok(());
                    };
                    let mut st = COREWEBVIEW2_DOWNLOAD_STATE::default();
                    op.State(&mut st)?;

                    let mut received = 0i64;
                    let mut total = -1i64;
                    let _ = op.BytesReceived(&mut received);
                    let _ = op.TotalBytesToReceive(&mut total);
                    let recv_u64 = received.max(0) as u64;
                    let total_opt = if total > 0 { Some(total as u64) } else { None };

                    if st == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                        state_cb(DownloadNativeEvent::Resumed {
                            id: dl_id,
                            bytes_received: recv_u64,
                            total_bytes: total_opt,
                        });
                        return Ok(());
                    }

                    let mut raw_can_resume = BOOL(0);
                    let _ = op.CanResume(&mut raw_can_resume);
                    let can_resume = raw_can_resume.as_bool();

                    if st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                        ACTIVE_DOWNLOADS.with(|map| {
                            map.borrow_mut().remove(&dl_id);
                        });
                        let final_path = {
                            let mut ptr = PWSTR::null();
                            if op.ResultFilePath(&mut ptr).is_ok() {
                                let s = take_pwstr(ptr);
                                if s.is_empty() { None } else { Some(s) }
                            } else {
                                None
                            }
                        };
                        state_cb(DownloadNativeEvent::Finished {
                            id: dl_id,
                            status: DownloadStatus::Completed,
                            file_path: final_path,
                            bytes_received: recv_u64,
                            total_bytes: total_opt,
                            error: None,
                            can_resume: false,
                        });
                        return Ok(());
                    }

                    // State == INTERRUPTED (includes USER_PAUSED, USER_CANCELED, and real errors)
                    let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
                    let _ = op.InterruptReason(&mut reason);

                    if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED {
                        // Keep COM handle in ACTIVE_DOWNLOADS so Resume() and Cancel() work!
                        state_cb(DownloadNativeEvent::Paused {
                            id: dl_id,
                            bytes_received: recv_u64,
                            total_bytes: total_opt,
                            can_resume,
                        });
                        return Ok(());
                    }

                    let final_path = {
                        let mut ptr = PWSTR::null();
                        if op.ResultFilePath(&mut ptr).is_ok() {
                            let s = take_pwstr(ptr);
                            if s.is_empty() { None } else { Some(s) }
                        } else {
                            None
                        }
                    };

                    if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                        ACTIVE_DOWNLOADS.with(|map| {
                            map.borrow_mut().remove(&dl_id);
                        });
                        state_cb(DownloadNativeEvent::Finished {
                            id: dl_id,
                            status: DownloadStatus::Canceled,
                            file_path: final_path,
                            bytes_received: recv_u64,
                            total_bytes: total_opt,
                            error: Some("Annulé".to_string()),
                            can_resume: false,
                        });
                    } else {
                        if !can_resume {
                            ACTIVE_DOWNLOADS.with(|map| {
                                map.borrow_mut().remove(&dl_id);
                            });
                        }
                        state_cb(DownloadNativeEvent::Finished {
                            id: dl_id,
                            status: DownloadStatus::Interrupted,
                            file_path: final_path,
                            bytes_received: recv_u64,
                            total_bytes: total_opt,
                            error: Some(format_interrupt_reason(reason)),
                            can_resume,
                        });
                    }
                    Ok(())
                })),
                &mut state_token,
            );

            Ok(())
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn attach_webview2_download_handler<F, S>(
        webview: &WebView,
        owner_hwnd: isize,
        download_dir: Arc<RwLock<PathBuf>>,
        ask_save_as: Arc<AtomicBool>,
        headless: bool,
        next_download_id: Arc<AtomicU64>,
        on_event: F,
        on_save_as_resolved: S,
    ) -> Result<(), String>
    where
        F: Fn(DownloadNativeEvent) + Send + Sync + 'static,
        S: Fn(u64, Option<PathBuf>) + Send + Sync + 'static,
    {
        let on_event: Arc<dyn Fn(DownloadNativeEvent) + Send + Sync> = Arc::new(on_event);
        let on_save_as_resolved = Arc::new(on_save_as_resolved);
        let wv = webview.webview();

        unsafe {
            let wv4: ICoreWebView2_4 = wv
                .cast()
                .map_err(|e| format!("ICoreWebView2_4 cast failed: {e}"))?;

            let mut token = 0i64;
            wv4.add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(move |_, args_opt| {
                    let Some(args) = args_opt else {
                        return Ok(());
                    };
                    let op = args.DownloadOperation()?;

                    let uri = {
                        let mut ptr = PWSTR::null();
                        let _ = op.Uri(&mut ptr);
                        take_pwstr(ptr)
                    };

                    let mime_type = {
                        let mut ptr = PWSTR::null();
                        if op.MimeType(&mut ptr).is_ok() {
                            take_pwstr(ptr)
                        } else {
                            String::new()
                        }
                    };

                    let suggested_path = {
                        let mut ptr = PWSTR::null();
                        let _ = args.ResultFilePath(&mut ptr);
                        take_pwstr(ptr)
                    };

                    let suggested_name = Path::new(&suggested_path)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or("telechargement")
                        .to_string();

                    let target_dir = download_dir
                        .read()
                        .map(|d| d.clone())
                        .unwrap_or_else(|_| default_downloads_dir());

                    let mut raw_total = -1i64;
                    let _ = op.TotalBytesToReceive(&mut raw_total);
                    let total_bytes = if raw_total > 0 {
                        Some(raw_total as u64)
                    } else {
                        None
                    };

                    let should_ask = ask_save_as.load(Ordering::Relaxed)
                        && (!headless || has_test_save_as_override());

                    if should_ask {
                        if let Ok(deferral) = args.GetDeferral() {
                            let _ = args.SetHandled(true);
                            let save_token = NEXT_SAVE_AS_TOKEN.fetch_add(1, Ordering::Relaxed);
                            PENDING_SAVE_AS.with(|map| {
                                map.borrow_mut().insert(
                                    save_token,
                                    PendingSaveAs {
                                        args: args.clone(),
                                        deferral,
                                        op,
                                        uri,
                                        mime_type,
                                        total_bytes,
                                        next_download_id: Arc::clone(&next_download_id),
                                        on_event: Arc::clone(&on_event),
                                    },
                                );
                            });

                            let resolve_cb = Arc::clone(&on_save_as_resolved);
                            let _ = std::thread::Builder::new()
                                .name(format!("chromanion-save-as-{save_token}"))
                                .spawn(move || {
                                    let chosen = pick_save_download_path(
                                        owner_hwnd,
                                        &target_dir,
                                        &suggested_name,
                                    );
                                    resolve_cb(save_token, chosen);
                                });
                            return Ok(());
                        }
                    }

                    let dest_path = resolve_unique_download_path(&target_dir, &suggested_name);
                    finalize_webview2_download_start(
                        &args,
                        op,
                        uri,
                        mime_type,
                        total_bytes,
                        dest_path,
                        &next_download_id,
                        Arc::clone(&on_event),
                    )
                })),
                &mut token,
            )
            .map_err(|e| format!("add_DownloadStarting failed: {e}"))?;
        }

        Ok(())
    }

    pub fn resolve_pending_save_as(token: u64, selected_path: Option<PathBuf>) {
        let pending = PENDING_SAVE_AS.with(|map| map.borrow_mut().remove(&token));
        let Some(p) = pending else {
            return;
        };

        unsafe {
            match selected_path {
                Some(dest_path) => {
                    let res = finalize_webview2_download_start(
                        &p.args,
                        p.op,
                        p.uri,
                        p.mime_type,
                        p.total_bytes,
                        dest_path,
                        &p.next_download_id,
                        p.on_event,
                    );
                    if res.is_err() {
                        let _ = p.args.SetCancel(true);
                    }
                }
                None => {
                    let _ = p.args.SetCancel(true);
                }
            }
            let _ = p.deferral.Complete();
        }
    }

    pub fn pause_native_download(id: u64) -> bool {
        let wv2_ok = ACTIVE_DOWNLOADS.with(|map| {
            if let Some(op) = map.borrow().get(&id) {
                unsafe { op.Pause().is_ok() }
            } else {
                false
            }
        });
        if wv2_ok {
            true
        } else {
            pause_rust_download(id)
        }
    }

    pub fn resume_native_download(id: u64) -> bool {
        let wv2_ok = ACTIVE_DOWNLOADS.with(|map| {
            if let Some(op) = map.borrow().get(&id) {
                unsafe {
                    let mut can = BOOL(0);
                    if op.CanResume(&mut can).is_ok() && can.as_bool() {
                        op.Resume().is_ok()
                    } else {
                        false
                    }
                }
            } else {
                false
            }
        });
        if wv2_ok {
            true
        } else {
            resume_rust_download(id)
        }
    }

    pub fn can_resume_native_download(id: u64) -> bool {
        let wv2_can = ACTIVE_DOWNLOADS.with(|map| {
            if let Some(op) = map.borrow().get(&id) {
                unsafe {
                    let mut can = BOOL(0);
                    op.CanResume(&mut can).is_ok() && can.as_bool()
                }
            } else {
                false
            }
        });
        wv2_can || can_resume_rust_download(id)
    }

    pub fn cancel_native_download(id: u64) -> bool {
        let wv2_ok = ACTIVE_DOWNLOADS.with(|map| {
            if let Some(op) = map.borrow().get(&id) {
                unsafe { op.Cancel().is_ok() }
            } else {
                false
            }
        });
        if wv2_ok {
            true
        } else {
            cancel_rust_download(id)
        }
    }

    pub fn forget_native_download(id: u64) {
        ACTIVE_DOWNLOADS.with(|map| {
            map.borrow_mut().remove(&id);
        });
        forget_rust_download(id);
    }

    /// Reads cookies applicable to `url` from WebView2's `ICoreWebView2CookieManager`
    /// and invokes `on_done` with a formatted HTTP `Cookie` header (or `None`).
    pub fn get_webview2_cookie_header_for_url<F>(
        host_webview: &WebView,
        url: &str,
        on_done: F,
    ) where
        F: FnOnce(Option<String>) + 'static,
    {
        let wv = host_webview.webview();
        let manager = unsafe {
            wv.cast::<ICoreWebView2_2>()
                .ok()
                .and_then(|wv2| wv2.CookieManager().ok())
        };
        let Some(manager) = manager else {
            on_done(None);
            return;
        };

        let h_uri = HSTRING::from(url);
        let mut cb_opt = Some(on_done);
        unsafe {
            let handler = GetCookiesCompletedHandler::create(Box::new(move |hr, list_opt| {
                let Some(cb) = cb_opt.take() else {
                    return Ok(());
                };
                if hr.is_err() {
                    cb(None);
                    return Ok(());
                }
                let mut pairs = Vec::new();
                if let Some(list) = list_opt {
                    let mut count = 0u32;
                    if list.Count(&mut count).is_ok() {
                        for idx in 0..count {
                            if let Ok(ck) = list.GetValueAtIndex(idx) {
                                let mut name_p = PWSTR::null();
                                let mut val_p = PWSTR::null();
                                let _ = ck.Name(&mut name_p);
                                let _ = ck.Value(&mut val_p);
                                let name = take_pwstr(name_p);
                                let val = take_pwstr(val_p);
                                if !name.is_empty() {
                                    pairs.push(format!("{name}={val}"));
                                }
                            }
                        }
                    }
                }
                if pairs.is_empty() {
                    cb(None);
                } else {
                    cb(Some(pairs.join("; ")));
                }
                Ok(())
            }));
            if manager.GetCookies(&h_uri, &handler).is_err() {
                // Handler wasn't invoked if GetCookies returned Err synchronously.
                // Note: cb_opt was moved into handler, so the caller should handle timeout/fallback if needed.
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod native {
    use super::*;

    #[allow(clippy::too_many_arguments)]
    pub fn attach_webview2_download_handler<F, S>(
        _webview: &WebView,
        _owner_hwnd: isize,
        _download_dir: Arc<RwLock<PathBuf>>,
        _ask_save_as: Arc<AtomicBool>,
        _headless: bool,
        _next_download_id: Arc<AtomicU64>,
        _on_event: F,
        _on_save_as_resolved: S,
    ) -> Result<(), String>
    where
        F: Fn(DownloadNativeEvent) + Send + Sync + 'static,
        S: Fn(u64, Option<PathBuf>) + Send + Sync + 'static,
    {
        Ok(())
    }

    pub fn resolve_pending_save_as(_token: u64, _selected_path: Option<PathBuf>) {}

    pub fn pause_native_download(id: u64) -> bool {
        pause_rust_download(id)
    }

    pub fn resume_native_download(id: u64) -> bool {
        resume_rust_download(id)
    }

    pub fn can_resume_native_download(id: u64) -> bool {
        can_resume_rust_download(id)
    }

    pub fn cancel_native_download(id: u64) -> bool {
        cancel_rust_download(id)
    }

    pub fn forget_native_download(id: u64) {
        forget_rust_download(id);
    }

    pub fn get_webview2_cookie_header_for_url<F>(
        _host_webview: &WebView,
        _url: &str,
        on_done: F,
    ) where
        F: FnOnce(Option<String>) + 'static,
    {
        on_done(None);
    }
}

pub use native::{
    attach_webview2_download_handler, can_resume_native_download, cancel_native_download,
    forget_native_download, get_webview2_cookie_header_for_url, pause_native_download,
    resolve_pending_save_as, resume_native_download,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::mpsc;

    #[test]
    fn sanitize_and_deduplicate_download_paths() {
        assert_eq!(sanitize_filename("hello:world?.pdf"), "hello_world_.pdf");
        assert_eq!(sanitize_filename("../secret/doc.txt"), "doc.txt");
        assert_eq!(sanitize_filename("..."), "telechargement");

        let dir = std::env::temp_dir().join(format!(
            "chromanion_dl_dedup_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let p0 = resolve_unique_download_path(&dir, "report.pdf");
        assert_eq!(p0.file_name().unwrap().to_str().unwrap(), "report.pdf");
        fs::write(&p0, b"a").unwrap();

        let p1 = resolve_unique_download_path(&dir, "report.pdf");
        assert_eq!(p1.file_name().unwrap().to_str().unwrap(), "report (1).pdf");
        fs::write(&p1, b"b").unwrap();

        let p2 = resolve_unique_download_path(&dir, "report.pdf");
        assert_eq!(p2.file_name().unwrap().to_str().unwrap(), "report (2).pdf");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn download_manager_lifecycle_pause_resume_and_recovery() {
        let dir = std::env::temp_dir().join(format!(
            "chromanion_dl_mgr_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let store_path = dir.join("downloads.json");
        let file1 = dir.join("sample.bin");
        fs::write(&file1, vec![0u8; 4096]).unwrap();

        let mut mgr = DownloadManager::default();
        mgr.record_started(
            1,
            "https://example.com/sample.bin".into(),
            file1.to_string_lossy().into(),
            "application/octet-stream".into(),
            Some(4096),
            false,
        );
        mgr.record_started(
            2,
            "https://example.com/unfinished.iso".into(),
            dir.join("unfinished.iso").to_string_lossy().into(),
            "application/octet-stream".into(),
            Some(10_000),
            false,
        );
        mgr.record_started(
            3,
            "https://example.com/paused.zip".into(),
            dir.join("paused.zip").to_string_lossy().into(),
            "application/zip".into(),
            Some(20_000),
            false,
        );
        assert_eq!(mgr.active_count(), 3);

        // Pause item 3 -> remains active, clears speed/ETA, keeps can_resume=true.
        assert!(mgr.mark_paused(3, 5_000, Some(20_000), true));
        let item3 = mgr.find(3).unwrap();
        assert_eq!(item3.status, DownloadStatus::Paused);
        assert!(item3.can_resume);
        assert_eq!(item3.speed_bps, None);
        assert_eq!(item3.eta_secs, None);
        assert_eq!(mgr.active_count(), 3);

        assert!(mgr.update_progress(1, 2048, Some(4096)).is_some());
        assert!(mgr.mark_finished(
            1,
            DownloadStatus::Completed,
            None,
            4096,
            Some(4096),
            None,
            false
        ));
        assert_eq!(mgr.active_count(), 2);

        // clear_finished must keep both InProgress (2) and Paused (3).
        let cleared_mid = mgr.clear_finished();
        assert_eq!(cleared_mid, vec![1]);
        assert_eq!(mgr.items.len(), 2);

        // Re-add item 1 completed for persistence check.
        mgr.record_started(
            1,
            "https://example.com/sample.bin".into(),
            file1.to_string_lossy().into(),
            "application/octet-stream".into(),
            Some(4096),
            false,
        );
        mgr.mark_finished(
            1,
            DownloadStatus::Completed,
            None,
            4096,
            Some(4096),
            None,
            false,
        );
        mgr.save_to_disk(&store_path).unwrap();

        // Reload simulates browser restart: items 2 (InProgress) and 3 (Paused) recover as Interrupted.
        let mut reloaded = DownloadManager::load_or_default(&store_path);
        assert_eq!(reloaded.items.len(), 3);
        assert_eq!(reloaded.find(1).unwrap().status, DownloadStatus::Completed);
        assert_eq!(reloaded.find(1).unwrap().bytes_received, 4096);
        assert_eq!(reloaded.find(2).unwrap().status, DownloadStatus::Interrupted);
        assert!(!reloaded.find(2).unwrap().can_resume);
        assert_eq!(reloaded.find(3).unwrap().status, DownloadStatus::Interrupted);
        assert!(!reloaded.find(3).unwrap().can_resume);
        assert_eq!(reloaded.active_count(), 0);

        // Relaunching item 2 resets it in-place and moves it to index 0.
        assert!(reloaded.restart_existing(2, dir.join("unfinished.iso").to_string_lossy().into(), Some(10_000)));
        assert_eq!(reloaded.items[0].id, 2);
        assert_eq!(reloaded.items[0].status, DownloadStatus::InProgress);
        assert_eq!(reloaded.items[0].error, None);
        assert_eq!(reloaded.active_count(), 1);

        // Mark finished and clear all.
        reloaded.mark_finished(2, DownloadStatus::Canceled, None, 0, Some(10_000), Some("Annulé".into()), false);
        let cleared = reloaded.clear_finished();
        assert_eq!(cleared.len(), 3);
        assert!(reloaded.items.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn speed_and_eta_tracking_with_pause_reset() {
        let mut mgr = DownloadManager::default();
        let t0 = Instant::now();
        mgr.record_started(
            10,
            "https://example.com/big.iso".into(),
            "C:\\temp\\big.iso".into(),
            "application/octet-stream".into(),
            Some(10_000_000), // 10 MB
            false,
        );
        // Pin tracker start to exact deterministic `t0`
        mgr.speed_trackers
            .insert(10, DownloadSpeedTracker::new(t0, 0));

        // After 1 second, 2 MB downloaded => 2 MB/s, remaining 8 MB => ETA 4s
        let (_, _, speed1, eta1) = mgr
            .update_progress_at(10, 2_000_000, Some(10_000_000), t0 + Duration::from_secs(1))
            .expect("progress changed");
        assert_eq!(speed1, Some(2_000_000));
        assert_eq!(eta1, Some(4));

        // Pause at 2 MB -> clears speed and ETA
        assert!(mgr.mark_paused(10, 2_000_000, Some(10_000_000), true));
        assert_eq!(mgr.find(10).unwrap().speed_bps, None);
        assert_eq!(mgr.find(10).unwrap().eta_secs, None);

        // Resume 60 seconds later -> baseline resets so next 1s of 4 MB/s reads 4 MB/s (not 4MB/61s!)
        let t_resume = t0 + Duration::from_secs(60);
        assert!(mgr.mark_resumed_at(10, 2_000_000, Some(10_000_000), t_resume));
        let (_, _, speed2, eta2) = mgr
            .update_progress_at(
                10,
                6_000_000,
                Some(10_000_000),
                t_resume + Duration::from_secs(1),
            )
            .expect("progress after resume");
        assert_eq!(speed2, Some(4_000_000));
        assert_eq!(eta2, Some(1)); // remaining 4 MB at 4 MB/s = 1s

        // Unknown total_bytes -> speed present, ETA None
        mgr.record_started(
            11,
            "https://example.com/stream.bin".into(),
            "C:\\temp\\stream.bin".into(),
            "application/octet-stream".into(),
            None,
            false,
        );
        mgr.speed_trackers
            .insert(11, DownloadSpeedTracker::new(t0, 0));
        let (_, _, speed_u, eta_u) = mgr
            .update_progress_at(11, 500_000, None, t0 + Duration::from_secs(1))
            .expect("progress unknown total");
        assert_eq!(speed_u, Some(500_000));
        assert_eq!(eta_u, None);
    }

    #[test]
    fn rust_http_download_supports_pause_range_resume_and_retry_after_drop() {
        let payload: Vec<u8> = (0..(128 * 1024)).map(|i| ((i * 31 + 7) % 251) as u8).collect();
        let payload_server = payload.clone();
        let drop_first_request = Arc::new(AtomicBool::new(true));
        let drop_flag = Arc::clone(&drop_first_request);

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local test server");
        let port = listener.local_addr().unwrap().port();

        let server_handle = std::thread::spawn(move || {
            for stream in listener.incoming().flatten().take(4) {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request_line = String::new();
                if reader.read_line(&mut request_line).is_err() {
                    continue;
                }
                let mut range_start: usize = 0;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    let lower = line.to_ascii_lowercase();
                    if let Some(rest) = lower.strip_prefix("range: bytes=") {
                        if let Some((start_s, _)) = rest.trim().split_once('-') {
                            range_start = start_s.parse().unwrap_or(0);
                        }
                    }
                }

                let mut stream = stream;
                let total = payload_server.len();
                let is_partial = range_start > 0 && range_start < total;
                let body = &payload_server[range_start..];
                let headers = if is_partial {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        body.len(),
                        range_start,
                        total - 1,
                        total
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                };
                if stream.write_all(headers.as_bytes()).is_err() {
                    continue;
                }

                // First request deliberately drops connection halfway to test interruption + Range retry!
                if drop_flag.swap(false, Ordering::AcqRel) {
                    let half = body.len() / 2;
                    let _ = stream.write_all(&body[..half]);
                    let _ = stream.flush();
                    continue;
                }

                // Subsequent requests stream in small chunks so pause/resume can also be tested cleanly.
                for chunk in body.chunks(4096) {
                    if stream.write_all(chunk).is_err() {
                        break;
                    }
                    let _ = stream.flush();
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        });

        let dir = std::env::temp_dir().join(format!(
            "chromanion_dl_http_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("payload.bin");
        let url = format!("http://127.0.0.1:{port}/payload.bin");

        // Attempt 1: server drops halfway -> must finish as Interrupted with partial .crdownload kept.
        let (tx1, rx1) = mpsc::channel();
        start_rust_http_download(501, url.clone(), dest.clone(), None, move |ev| {
            let _ = tx1.send(ev);
        });
        let mut interrupted = false;
        while let Ok(ev) = rx1.recv_timeout(Duration::from_secs(5)) {
            if let DownloadNativeEvent::Finished { status, bytes_received, .. } = ev {
                assert_eq!(status, DownloadStatus::Interrupted);
                assert!(bytes_received > 0 && bytes_received < payload.len() as u64);
                interrupted = true;
                break;
            }
        }
        assert!(interrupted, "first attempt should be interrupted mid-stream");
        assert!(partial_download_path(&dest).exists());

        // Attempt 2 (retry): resumes via HTTP Range from .crdownload, then pauses & resumes mid-flight!
        let (tx2, rx2) = mpsc::channel();
        start_rust_http_download(501, url, dest.clone(), None, move |ev| {
            let _ = tx2.send(ev);
        });

        let mut sent_pause = false;
        let mut saw_paused = false;
        let mut saw_resumed = false;
        let mut completed = false;
        let deadline = Instant::now() + Duration::from_secs(8);

        while Instant::now() < deadline {
            match rx2.recv_timeout(Duration::from_millis(500)) {
                Ok(DownloadNativeEvent::Progress { bytes_received, .. }) => {
                    if !sent_pause
                        && bytes_received >= (payload.len() as u64 / 2)
                        && bytes_received < payload.len() as u64
                    {
                        sent_pause = true;
                        assert!(pause_native_download(501));
                    }
                }
                Ok(DownloadNativeEvent::Paused { can_resume, .. }) => {
                    saw_paused = true;
                    assert!(can_resume);
                    assert!(can_resume_native_download(501));
                    assert!(resume_native_download(501));
                }
                Ok(DownloadNativeEvent::Resumed { .. }) => {
                    saw_resumed = true;
                }
                Ok(DownloadNativeEvent::Finished { status, bytes_received, .. }) => {
                    assert_eq!(status, DownloadStatus::Completed);
                    assert_eq!(bytes_received, payload.len() as u64);
                    completed = true;
                    break;
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }

        assert!(saw_paused, "expected Paused event");
        assert!(saw_resumed, "expected Resumed event");
        assert!(completed, "expected Completed event after pause/resume");
        assert!(!partial_download_path(&dest).exists());
        assert_eq!(fs::read(&dest).unwrap(), payload);

        let _ = fs::remove_dir_all(&dir);
        drop(server_handle);
    }
}
