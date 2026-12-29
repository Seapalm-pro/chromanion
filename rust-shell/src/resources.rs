use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::time::Instant;
use wry::WebView;

#[derive(Debug, Clone, Copy, Default)]
pub struct ResourceSnapshot {
    pub total_ram_mb: u64,
    pub process_count: usize,
}

#[derive(Debug, Clone)]
pub struct RendererRamInfo {
    pub pid: u32,
    pub ram_mb: u64,
    pub frame_sources: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WebViewProcessKind {
    Host,
    Browser,
    Gpu,
    Utility,
    Renderer,
    Plugin,
    SandboxHelper,
    Other,
}

impl WebViewProcessKind {
    pub fn label_fr(self) -> &'static str {
        match self {
            WebViewProcessKind::Host => "Chromanion (Processus principal)",
            WebViewProcessKind::Browser => "Moteur WebView2 (Navigateur)",
            WebViewProcessKind::Gpu => "Processus GPU",
            WebViewProcessKind::Utility => "Service utilitaire",
            WebViewProcessKind::Renderer => "Processus de rendu",
            WebViewProcessKind::Plugin => "Plugin / Broker",
            WebViewProcessKind::SandboxHelper => "Assistant Sandbox",
            WebViewProcessKind::Other => "Sous-processus",
        }
    }

    pub fn badge_fr(self) -> &'static str {
        match self {
            WebViewProcessKind::Host => "Hôte",
            WebViewProcessKind::Browser => "Navigateur",
            WebViewProcessKind::Gpu => "GPU",
            WebViewProcessKind::Utility => "Utilitaire",
            WebViewProcessKind::Renderer => "Rendu",
            WebViewProcessKind::Plugin => "Plugin",
            WebViewProcessKind::SandboxHelper => "Sandbox",
            WebViewProcessKind::Other => "Système",
        }
    }
}

#[derive(Debug, Clone)]
pub struct WebViewProcessInfo {
    pub pid: u32,
    pub kind: WebViewProcessKind,
    pub ram_bytes: u64,
    pub frame_sources: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct OsProcessInfo {
    pub pid: u32,
    pub parent_pid: u32,
    pub exe_name: String,
    pub ram_bytes: u64,
    pub cpu_time_100ns: Option<u64>,
}

/// Tracks per-PID cumulative kernel+user CPU time between snapshots to compute
/// normalized per-process CPU usage percentage (`0.0..=100.0` across logical cores).
#[derive(Debug)]
pub struct CpuSampler {
    prev_samples: HashMap<u32, (u64, Instant)>,
    logical_cpus: usize,
}

impl Default for CpuSampler {
    fn default() -> Self {
        Self::new()
    }
}

impl CpuSampler {
    pub fn new() -> Self {
        let logical_cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .max(1);
        Self {
            prev_samples: HashMap::new(),
            logical_cpus,
        }
    }

    #[cfg(test)]
    pub fn with_logical_cpus(logical_cpus: usize) -> Self {
        Self {
            prev_samples: HashMap::new(),
            logical_cpus: logical_cpus.max(1),
        }
    }

    pub fn logical_cpus(&self) -> usize {
        self.logical_cpus
    }

    pub fn sample_cpu_percent(
        &mut self,
        pid: u32,
        cpu_time_100ns: Option<u64>,
        now: Instant,
    ) -> f64 {
        let Some(cur_100ns) = cpu_time_100ns else {
            return 0.0;
        };
        let pct = if let Some(&(prev_100ns, prev_at)) = self.prev_samples.get(&pid) {
            let elapsed_ns = now.saturating_duration_since(prev_at).as_nanos();
            let elapsed_100ns = (elapsed_ns / 100) as f64;
            if elapsed_100ns >= 100_000.0 {
                // >= 10 ms elapsed
                let delta_100ns = cur_100ns.saturating_sub(prev_100ns) as f64;
                let raw = (delta_100ns / (elapsed_100ns * self.logical_cpus as f64)) * 100.0;
                ((raw.clamp(0.0, 100.0)) * 10.0).round() / 10.0
            } else {
                0.0
            }
        } else {
            0.0
        };
        self.prev_samples.insert(pid, (cur_100ns, now));
        pct
    }

    pub fn retain_pids(&mut self, live_pids: &HashSet<u32>) {
        self.prev_samples.retain(|pid, _| live_pids.contains(pid));
    }
}

const MAX_PREVIEW_BYTES: usize = 768 * 1024;

/// Checks via native WebView2 (`ICoreWebView2_8::IsDocumentPlayingAudio`) whether
/// the tab is currently playing audio (YouTube, Spotify, WebAudio, HTML5 media).
#[cfg(target_os = "windows")]
pub fn is_webview_playing_audio(webview: &WebView) -> bool {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
    use windows::core::{Interface, BOOL};
    use wry::WebViewExtWindows;

    let wv = webview.webview();
    unsafe {
        let Ok(wv8) = wv.cast::<ICoreWebView2_8>() else {
            return false;
        };
        let mut playing = BOOL(0);
        if wv8.IsDocumentPlayingAudio(&mut playing).is_ok() {
            playing.as_bool()
        } else {
            false
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn is_webview_playing_audio(_webview: &WebView) -> bool {
    false
}

#[cfg(target_os = "windows")]
fn measure_process_ram_bytes(pid: u32) -> u64 {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
    };

    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid);
        if handle.is_null() {
            return 0;
        }
        let mut pmc: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let ok = K32GetProcessMemoryInfo(
            handle,
            &mut pmc as *mut PROCESS_MEMORY_COUNTERS_EX as *mut _,
            pmc.cb,
        );
        CloseHandle(handle);
        if ok != 0 {
            if pmc.PrivateUsage > 0 {
                pmc.PrivateUsage as u64
            } else {
                pmc.WorkingSetSize as u64
            }
        } else {
            0
        }
    }
}

#[cfg(target_os = "windows")]
fn filetime_to_u64(ft: windows_sys::Win32::Foundation::FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

#[cfg(target_os = "windows")]
fn measure_process_cpu_time_100ns(pid: u32) -> Option<u64> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut creation: FILETIME = std::mem::zeroed();
        let mut exit: FILETIME = std::mem::zeroed();
        let mut kernel: FILETIME = std::mem::zeroed();
        let mut user: FILETIME = std::mem::zeroed();
        let ok = GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user);
        CloseHandle(handle);
        if ok != 0 {
            Some(filetime_to_u64(kernel).saturating_add(filetime_to_u64(user)))
        } else {
            None
        }
    }
}

/// Collects detailed OS process telemetry (PID, parent PID, exe name, private RAM bytes,
/// and cumulative kernel+user CPU time in 100ns ticks) for this browser process and all
/// its descendant processes.
#[cfg(target_os = "windows")]
pub fn collect_process_tree_snapshot() -> Vec<OsProcessInfo> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let root_pid = std::process::id();
    let mut children_map: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut meta_map: HashMap<u32, (u32, String)> = HashMap::new();

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap != INVALID_HANDLE_VALUE {
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    let nul = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let exe_name = String::from_utf16_lossy(&entry.szExeFile[..nul]);
                    children_map
                        .entry(entry.th32ParentProcessID)
                        .or_default()
                        .push(entry.th32ProcessID);
                    meta_map.insert(entry.th32ProcessID, (entry.th32ParentProcessID, exe_name));
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
    }

    let mut visited = HashSet::new();
    let mut order = Vec::new();
    let mut stack = vec![root_pid];
    while let Some(pid) = stack.pop() {
        if visited.insert(pid) {
            order.push(pid);
            if let Some(kids) = children_map.get(&pid) {
                stack.extend(kids.iter().copied());
            }
        }
    }

    let mut out = Vec::with_capacity(order.len());
    for pid in order {
        let (parent_pid, exe_name) = meta_map
            .get(&pid)
            .cloned()
            .unwrap_or_else(|| (0, "process.exe".to_string()));
        let ram_bytes = measure_process_ram_bytes(pid);
        let cpu_time_100ns = measure_process_cpu_time_100ns(pid);
        out.push(OsProcessInfo {
            pid,
            parent_pid,
            exe_name,
            ram_bytes,
            cpu_time_100ns,
        });
    }
    out
}

#[cfg(not(target_os = "windows"))]
pub fn collect_process_tree_snapshot() -> Vec<OsProcessInfo> {
    Vec::new()
}

/// Safely terminates a descendant child process of Chromanion (e.g. a WebView2 renderer,
/// GPU, or utility subprocess). Never terminates the main Chromanion host process, any
/// PID in `protected_pids`, or any OS process outside Chromanion's process tree.
#[cfg(target_os = "windows")]
pub fn terminate_child_process(pid: u32, protected_pids: &[u32]) -> Result<(), String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};

    let host_pid = std::process::id();
    if pid == 0 || pid == host_pid || protected_pids.contains(&pid) {
        return Err("Ce processus système est protégé et ne peut pas être terminé.".to_string());
    }

    let tree = collect_process_tree_snapshot();
    if !tree.iter().any(|p| p.pid == pid && p.pid != host_pid) {
        return Err(format!(
            "Le processus PID {pid} n'appartient pas à l'arbre Chromanion ou est déjà arrêté."
        ));
    }

    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if handle.is_null() {
            return Err(format!(
                "Impossible d'ouvrir le processus PID {pid} (accès refusé ou déjà terminé)."
            ));
        }
        let ok = TerminateProcess(handle, 1);
        CloseHandle(handle);
        if ok != 0 {
            Ok(())
        } else {
            Err(format!("Échec de l'arrêt du processus PID {pid}."))
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn terminate_child_process(_pid: u32, _protected_pids: &[u32]) -> Result<(), String> {
    Err("L'arrêt de sous-processus n'est pris en charge que sous Windows.".to_string())
}

/// Sums the private/working-set RAM usage (in MiB) of this browser process and all its
/// descendant processes (including all WebView2 renderer/GPU/network helper processes).
#[cfg(target_os = "windows")]
pub fn measure_browser_ram() -> ResourceSnapshot {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let root_pid = std::process::id();
    let mut children_map: HashMap<u32, Vec<u32>> = HashMap::new();

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap != INVALID_HANDLE_VALUE {
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    children_map
                        .entry(entry.th32ParentProcessID)
                        .or_default()
                        .push(entry.th32ProcessID);
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
    }

    // BFS from root_pid to collect Chromanion + all WebView2 child processes
    let mut pids = HashSet::new();
    let mut stack = vec![root_pid];
    while let Some(pid) = stack.pop() {
        if pids.insert(pid) {
            if let Some(kids) = children_map.get(&pid) {
                stack.extend(kids.iter().copied());
            }
        }
    }

    let mut total_bytes: u64 = 0;
    for &pid in &pids {
        total_bytes = total_bytes.saturating_add(measure_process_ram_bytes(pid));
    }

    ResourceSnapshot {
        total_ram_mb: total_bytes / (1024 * 1024),
        process_count: pids.len(),
    }
}

#[cfg(not(target_os = "windows"))]
pub fn measure_browser_ram() -> ResourceSnapshot {
    ResourceSnapshot::default()
}

/// Queries ALL WebView2 processes (Browser, Renderer, GPU, Utility, Plugin, SandboxHelper)
/// and their associated frame URLs asynchronously via
/// `ICoreWebView2Environment13::GetProcessExtendedInfos`.
#[cfg(target_os = "windows")]
pub fn query_all_webview_processes<F>(host_webview: &WebView, on_done: F)
where
    F: FnOnce(Vec<WebViewProcessInfo>) + 'static,
{
    use std::cell::RefCell;
    use std::rc::Rc;
    use webview2_com::{
        take_pwstr, GetProcessExtendedInfosCompletedHandler,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2Environment13, COREWEBVIEW2_PROCESS_KIND_BROWSER,
            COREWEBVIEW2_PROCESS_KIND_GPU, COREWEBVIEW2_PROCESS_KIND_PPAPI_BROKER,
            COREWEBVIEW2_PROCESS_KIND_PPAPI_PLUGIN, COREWEBVIEW2_PROCESS_KIND_RENDERER,
            COREWEBVIEW2_PROCESS_KIND_SANDBOX_HELPER, COREWEBVIEW2_PROCESS_KIND_UTILITY,
        },
    };
    use windows::core::{Interface, BOOL, PWSTR};
    use wry::WebViewExtWindows;

    let env = host_webview.environment();
    let Ok(env13) = env.cast::<ICoreWebView2Environment13>() else {
        on_done(Vec::new());
        return;
    };

    let cb = Rc::new(RefCell::new(Some(on_done)));
    let cb_for_handler = Rc::clone(&cb);
    let handler = GetProcessExtendedInfosCompletedHandler::create(Box::new(move |hr, coll_opt| {
        let mut results = Vec::new();
        if hr.is_ok() {
            if let Some(coll) = coll_opt {
                unsafe {
                    let mut count = 0u32;
                    if coll.Count(&mut count).is_ok() {
                        for i in 0..count {
                            let Ok(ext_info) = coll.GetValueAtIndex(i) else {
                                continue;
                            };
                            let Ok(proc_info) = ext_info.ProcessInfo() else {
                                continue;
                            };
                            let mut raw_kind = COREWEBVIEW2_PROCESS_KIND_RENDERER;
                            if proc_info.Kind(&mut raw_kind).is_err() {
                                continue;
                            }
                            let kind = match raw_kind {
                                k if k == COREWEBVIEW2_PROCESS_KIND_BROWSER => {
                                    WebViewProcessKind::Browser
                                }
                                k if k == COREWEBVIEW2_PROCESS_KIND_RENDERER => {
                                    WebViewProcessKind::Renderer
                                }
                                k if k == COREWEBVIEW2_PROCESS_KIND_GPU => WebViewProcessKind::Gpu,
                                k if k == COREWEBVIEW2_PROCESS_KIND_UTILITY => {
                                    WebViewProcessKind::Utility
                                }
                                k if k == COREWEBVIEW2_PROCESS_KIND_PPAPI_PLUGIN
                                    || k == COREWEBVIEW2_PROCESS_KIND_PPAPI_BROKER =>
                                {
                                    WebViewProcessKind::Plugin
                                }
                                k if k == COREWEBVIEW2_PROCESS_KIND_SANDBOX_HELPER => {
                                    WebViewProcessKind::SandboxHelper
                                }
                                _ => WebViewProcessKind::Other,
                            };

                            let mut pid_i32 = 0i32;
                            if proc_info.ProcessId(&mut pid_i32).is_err() || pid_i32 <= 0 {
                                continue;
                            }
                            let pid = pid_i32 as u32;
                            let ram_bytes = measure_process_ram_bytes(pid);

                            let mut sources = Vec::new();
                            if kind == WebViewProcessKind::Renderer {
                                if let Ok(frames) = ext_info.AssociatedFrameInfos() {
                                    if let Ok(iter) = frames.GetIterator() {
                                        loop {
                                            let mut has_cur = BOOL(0);
                                            if iter.HasCurrent(&mut has_cur).is_err()
                                                || !has_cur.as_bool()
                                            {
                                                break;
                                            }
                                            if let Ok(frame) = iter.GetCurrent() {
                                                let mut ptr = PWSTR::null();
                                                if frame.Source(&mut ptr).is_ok() {
                                                    let s = take_pwstr(ptr);
                                                    if !s.is_empty() && !sources.contains(&s) {
                                                        sources.push(s);
                                                    }
                                                }
                                            }
                                            let mut moved = BOOL(0);
                                            if iter.MoveNext(&mut moved).is_err()
                                                || !moved.as_bool()
                                            {
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                            results.push(WebViewProcessInfo {
                                pid,
                                kind,
                                ram_bytes,
                                frame_sources: sources,
                            });
                        }
                    }
                }
            }
        }
        if let Some(f) = cb_for_handler.borrow_mut().take() {
            f(results);
        }
        Ok(())
    }));

    if unsafe { env13.GetProcessExtendedInfos(&handler) }.is_err() {
        if let Some(f) = cb.borrow_mut().take() {
            f(Vec::new());
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn query_all_webview_processes<F>(_host_webview: &WebView, on_done: F)
where
    F: FnOnce(Vec<WebViewProcessInfo>) + 'static,
{
    on_done(Vec::new());
}

/// Queries WebView2 renderer processes and their associated frame URLs asynchronously via
/// `ICoreWebView2Environment13::GetProcessExtendedInfos`, pairing each renderer PID with
/// its live Windows private RAM usage in MiB.
pub fn query_renderer_process_ram<F>(host_webview: &WebView, on_done: F)
where
    F: FnOnce(Vec<RendererRamInfo>) + 'static,
{
    query_all_webview_processes(host_webview, move |procs| {
        let renderers = procs
            .into_iter()
            .filter(|p| p.kind == WebViewProcessKind::Renderer)
            .map(|p| RendererRamInfo {
                pid: p.pid,
                ram_mb: (p.ram_bytes + 512 * 1024) / (1024 * 1024),
                frame_sources: p.frame_sources,
            })
            .collect();
        on_done(renderers);
    });
}

/// Captures a live JPEG preview screenshot of a loaded WebView asynchronously via
/// `ICoreWebView2::CapturePreview`.
#[cfg(target_os = "windows")]
pub fn capture_webview_preview<F>(webview: &WebView, on_done: F)
where
    F: FnOnce(Vec<u8>) + 'static,
{
    use std::cell::RefCell;
    use std::rc::Rc;
    use webview2_com::{
        CapturePreviewCompletedHandler,
        Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG,
    };
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::Com::{
        IStream, StructuredStorage::CreateStreamOnHGlobal, STREAM_SEEK_SET,
    };
    use wry::WebViewExtWindows;

    let stream: IStream =
        match unsafe { CreateStreamOnHGlobal(HGLOBAL(std::ptr::null_mut()), true) } {
            Ok(s) => s,
            Err(_) => {
                on_done(Vec::new());
                return;
            }
        };

    let cb = Rc::new(RefCell::new(Some(on_done)));
    let cb_for_handler = Rc::clone(&cb);
    let stream_for_cb = stream.clone();
    let handler = CapturePreviewCompletedHandler::create(Box::new(move |hr| {
        let mut out = Vec::new();
        if hr.is_ok() {
            unsafe {
                let mut new_pos = 0u64;
                if stream_for_cb
                    .Seek(0, STREAM_SEEK_SET, Some(&mut new_pos))
                    .is_ok()
                {
                    let mut buf = [0u8; 8192];
                    loop {
                        let mut read_bytes: u32 = 0;
                        let rhr = stream_for_cb.Read(
                            buf.as_mut_ptr() as *mut core::ffi::c_void,
                            buf.len() as u32,
                            Some(&mut read_bytes),
                        );
                        if rhr.is_err() || read_bytes == 0 {
                            break;
                        }
                        let n = (read_bytes as usize).min(buf.len());
                        if out.len().saturating_add(n) > MAX_PREVIEW_BYTES {
                            out.clear();
                            break;
                        }
                        out.extend_from_slice(&buf[..n]);
                    }
                }
            }
        }
        if let Some(f) = cb_for_handler.borrow_mut().take() {
            f(out);
        }
        Ok(())
    }));

    let wv = webview.webview();
    if unsafe {
        wv.CapturePreview(
            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG,
            &stream,
            &handler,
        )
    }
    .is_err()
    {
        if let Some(f) = cb.borrow_mut().take() {
            f(Vec::new());
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn capture_webview_preview<F>(_webview: &WebView, on_done: F)
where
    F: FnOnce(Vec<u8>) + 'static,
{
    on_done(Vec::new());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn cpu_sampler_computes_normalized_percentage_and_retains_live_pids() {
        let mut sampler = CpuSampler::with_logical_cpus(4);
        let t0 = Instant::now();
        // First observation establishes baseline => 0.0%
        assert_eq!(sampler.sample_cpu_percent(100, Some(10_000_000), t0), 0.0);

        // After 1 second (10_000_000 ticks of 100ns), 1 full core used out of 4 => 25.0%
        let t1 = t0 + Duration::from_secs(1);
        assert_eq!(sampler.sample_cpu_percent(100, Some(20_000_000), t1), 25.0);

        // Half a core over 2 seconds on 4 CPUs => 12.5%
        let t2 = t1 + Duration::from_secs(2);
        assert_eq!(sampler.sample_cpu_percent(100, Some(30_000_000), t2), 12.5);

        // Retain removes departed PIDs
        let mut live = HashSet::new();
        live.insert(200);
        sampler.retain_pids(&live);
        assert_eq!(sampler.sample_cpu_percent(100, Some(40_000_000), t2), 0.0);
    }

    #[test]
    fn terminate_child_process_blocks_self_protected_and_unrelated_pids() {
        let host_pid = std::process::id();
        assert!(terminate_child_process(0, &[]).is_err());
        assert!(terminate_child_process(host_pid, &[]).is_err());
        assert!(terminate_child_process(999_999, &[999_999]).is_err());
        // System PID 4 is never a descendant of the test process
        assert!(terminate_child_process(4, &[]).is_err());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn process_tree_snapshot_includes_current_process() {
        let tree = collect_process_tree_snapshot();
        let host_pid = std::process::id();
        let host = tree.iter().find(|p| p.pid == host_pid);
        assert!(host.is_some(), "current process must be present in tree snapshot");
        assert!(host.unwrap().ram_bytes > 0);
    }
}
