use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};
use wry::WebView;

const MAX_DOWNLOAD_HISTORY: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    InProgress,
    Completed,
    Canceled,
    Interrupted,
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
    Finished {
        id: u64,
        status: DownloadStatus,
        file_path: Option<String>,
        bytes_received: u64,
        total_bytes: Option<u64>,
        error: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadManager {
    pub next_id: u64,
    pub items: Vec<DownloadItem>,
}

impl Default for DownloadManager {
    fn default() -> Self {
        Self {
            next_id: 1,
            items: Vec::new(),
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
            // Any download left in-progress when the browser closed is now interrupted.
            if item.status == DownloadStatus::InProgress {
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
        };
        self.items.insert(0, item);
        if self.items.len() > MAX_DOWNLOAD_HISTORY {
            self.items.truncate(MAX_DOWNLOAD_HISTORY);
        }
    }

    pub fn update_progress(
        &mut self,
        id: u64,
        bytes_received: u64,
        total_bytes: Option<u64>,
    ) -> bool {
        let Some(item) = self.items.iter_mut().find(|d| d.id == id) else {
            return false;
        };
        if item.status != DownloadStatus::InProgress {
            return false;
        }
        let changed = item.bytes_received != bytes_received
            || (total_bytes.is_some() && item.total_bytes != total_bytes);
        item.bytes_received = bytes_received;
        if total_bytes.is_some() {
            item.total_bytes = total_bytes;
        }
        changed
    }

    pub fn mark_finished(
        &mut self,
        id: u64,
        status: DownloadStatus,
        file_path: Option<String>,
        bytes_received: u64,
        total_bytes: Option<u64>,
        error: Option<String>,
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
        true
    }

    pub fn find(&self, id: u64) -> Option<&DownloadItem> {
        self.items.iter().find(|d| d.id == id)
    }

    pub fn remove_item(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|d| d.id != id);
        self.items.len() != before
    }

    pub fn clear_finished(&mut self) -> usize {
        let before = self.items.len();
        self.items
            .retain(|d| d.status == DownloadStatus::InProgress);
        before.saturating_sub(self.items.len())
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
        self.items
            .iter()
            .filter(|d| d.status == DownloadStatus::InProgress)
            .count()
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

#[cfg(target_os = "windows")]
mod native {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::time::{Duration, Instant};
    use webview2_com::{
        take_pwstr, BytesReceivedChangedEventHandler, DownloadStartingEventHandler,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2DownloadOperation, ICoreWebView2_4,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FAILED,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FORBIDDEN,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED, COREWEBVIEW2_DOWNLOAD_STATE,
            COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS,
        },
        StateChangedEventHandler,
    };
    use windows::core::{Interface, HSTRING, PWSTR};
    use wry::WebViewExtWindows;

    thread_local! {
        static ACTIVE_DOWNLOADS: RefCell<HashMap<u64, ICoreWebView2DownloadOperation>> =
            RefCell::new(HashMap::new());
    }

    fn format_interrupt_reason(reason: COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON) -> String {
        match reason {
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED => "Annulé".to_string(),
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

    pub fn attach_webview2_download_handler<F>(
        webview: &WebView,
        download_dir: Arc<RwLock<PathBuf>>,
        next_download_id: Arc<AtomicU64>,
        on_event: F,
    ) -> Result<(), String>
    where
        F: Fn(DownloadNativeEvent) + Send + Sync + 'static,
    {
        let on_event = Arc::new(on_event);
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
                        .unwrap_or("telechargement");

                    let target_dir = download_dir
                        .read()
                        .map(|d| d.clone())
                        .unwrap_or_else(|_| default_downloads_dir());

                    let dest_path = resolve_unique_download_path(&target_dir, suggested_name);
                    let dest_str = dest_path.to_string_lossy().to_string();

                    let dest_hs = HSTRING::from(dest_path.as_os_str());
                    args.SetResultFilePath(&dest_hs)?;
                    // Suppress WebView2's built-in Edge download UI so Chromanion manages it.
                    args.SetHandled(true)?;

                    let mut raw_total = -1i64;
                    let _ = op.TotalBytesToReceive(&mut raw_total);
                    let total_bytes = if raw_total > 0 {
                        Some(raw_total as u64)
                    } else {
                        None
                    };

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

                    // Track completion / cancellation / interruption
                    let state_cb = Arc::clone(&on_event);
                    let mut state_token = 0i64;
                    let _ = op.add_StateChanged(
                        &StateChangedEventHandler::create(Box::new(move |op_opt, _| {
                            let Some(op) = op_opt else {
                                return Ok(());
                            };
                            let mut st = COREWEBVIEW2_DOWNLOAD_STATE::default();
                            op.State(&mut st)?;
                            if st == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                                return Ok(());
                            }

                            ACTIVE_DOWNLOADS.with(|map| {
                                map.borrow_mut().remove(&dl_id);
                            });

                            let mut received = 0i64;
                            let mut total = -1i64;
                            let _ = op.BytesReceived(&mut received);
                            let _ = op.TotalBytesToReceive(&mut total);
                            let recv_u64 = received.max(0) as u64;
                            let total_opt = if total > 0 { Some(total as u64) } else { None };

                            let final_path = {
                                let mut ptr = PWSTR::null();
                                if op.ResultFilePath(&mut ptr).is_ok() {
                                    let s = take_pwstr(ptr);
                                    if s.is_empty() { None } else { Some(s) }
                                } else {
                                    None
                                }
                            };

                            let (status, error) = if st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                                (DownloadStatus::Completed, None)
                            } else {
                                let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
                                let _ = op.InterruptReason(&mut reason);
                                if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                                    (DownloadStatus::Canceled, Some("Annulé".to_string()))
                                } else {
                                    (
                                        DownloadStatus::Interrupted,
                                        Some(format_interrupt_reason(reason)),
                                    )
                                }
                            };

                            state_cb(DownloadNativeEvent::Finished {
                                id: dl_id,
                                status,
                                file_path: final_path,
                                bytes_received: recv_u64,
                                total_bytes: total_opt,
                                error,
                            });
                            Ok(())
                        })),
                        &mut state_token,
                    );

                    Ok(())
                })),
                &mut token,
            )
            .map_err(|e| format!("add_DownloadStarting failed: {e}"))?;
        }

        Ok(())
    }

    pub fn cancel_native_download(id: u64) -> bool {
        ACTIVE_DOWNLOADS.with(|map| {
            if let Some(op) = map.borrow().get(&id) {
                unsafe { op.Cancel().is_ok() }
            } else {
                false
            }
        })
    }
}

#[cfg(not(target_os = "windows"))]
mod native {
    use super::*;

    pub fn attach_webview2_download_handler<F>(
        _webview: &WebView,
        _download_dir: Arc<RwLock<PathBuf>>,
        _next_download_id: Arc<AtomicU64>,
        _on_event: F,
    ) -> Result<(), String>
    where
        F: Fn(DownloadNativeEvent) + Send + Sync + 'static,
    {
        Ok(())
    }

    pub fn cancel_native_download(_id: u64) -> bool {
        false
    }
}

pub use native::{attach_webview2_download_handler, cancel_native_download};

#[cfg(test)]
mod tests {
    use super::*;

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
    fn download_manager_lifecycle_and_recovery() {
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
        assert_eq!(mgr.active_count(), 2);

        assert!(mgr.update_progress(1, 2048, Some(4096)));
        assert!(mgr.mark_finished(
            1,
            DownloadStatus::Completed,
            None,
            4096,
            Some(4096),
            None
        ));
        assert_eq!(mgr.active_count(), 1);
        mgr.save_to_disk(&store_path).unwrap();

        // Reload simulates browser restart: item 2 (still in progress) must recover as Interrupted.
        let mut reloaded = DownloadManager::load_or_default(&store_path);
        assert_eq!(reloaded.items.len(), 2);
        assert_eq!(reloaded.find(1).unwrap().status, DownloadStatus::Completed);
        assert_eq!(reloaded.find(1).unwrap().bytes_received, 4096);
        assert_eq!(reloaded.find(2).unwrap().status, DownloadStatus::Interrupted);
        assert_eq!(reloaded.active_count(), 0);

        let cleared = reloaded.clear_finished();
        assert_eq!(cleared, 2);
        assert!(reloaded.items.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
