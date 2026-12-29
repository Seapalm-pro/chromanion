use crate::state::resolve_address;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const APP_USER_MODEL_ID: &str = "Chromanion.Browser";
pub const REGISTERED_APP_NAME: &str = "Chromanion";
pub const PROGID_HTML: &str = "ChromanionHTML";
pub const PROGID_URL: &str = "ChromanionURL";
pub const PROGID_PDF: &str = "ChromanionPDF";

pub const FILE_ASSOCIATIONS: &[(&str, &str)] = &[
    (".htm", PROGID_HTML),
    (".html", PROGID_HTML),
    (".shtml", PROGID_HTML),
    (".xhtml", PROGID_HTML),
    (".xht", PROGID_HTML),
    (".mht", PROGID_HTML),
    (".mhtml", PROGID_HTML),
    (".pdf", PROGID_PDF),
    (".svg", PROGID_HTML),
    (".webp", PROGID_HTML),
];

pub const URL_ASSOCIATIONS: &[(&str, &str)] = &[
    ("http", PROGID_URL),
    ("https", PROGID_URL),
    ("ftp", PROGID_URL),
];

/// Parsed command-line launch options for `chromanion-shell.exe`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchArgs {
    pub private: bool,
    pub start_minimized: bool,
    pub headless: bool,
    pub new_window: bool,
    pub register_os: bool,
    pub unregister_os: bool,
    pub disable_single_instance: bool,
    /// Resolved URLs (`https://...`, `file:///...`, `chromanion://...`, etc.) passed on the CLI.
    pub urls: Vec<String>,
}

/// Payload serialized over the single-instance Named Pipe when a second process launches.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExternalLaunchRequest {
    #[serde(default = "default_ipc_version")]
    pub version: u32,
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub private: bool,
    #[serde(default)]
    pub new_window: bool,
    #[serde(default)]
    pub start_minimized: bool,
    #[serde(default = "default_true")]
    pub activate: bool,
}

fn default_ipc_version() -> u32 {
    1
}

fn default_true() -> bool {
    true
}

/// Status of Chromanion's Windows OS registration and default browser associations.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct OsRegistrationStatus {
    /// True if Chromanion is registered in HKCU or HKLM `RegisteredApplications`.
    pub is_registered: bool,
    /// Scope where Chromanion is registered: `"user"`, `"machine"`, or `"none"`.
    pub registration_scope: &'static str,
    /// True if both `http` and `https` UserChoice ProgIds currently point to Chromanion.
    pub is_default_browser: bool,
    /// True if `.pdf` UserChoice ProgId points to Chromanion.
    pub is_default_pdf: bool,
    /// True if `.html` UserChoice ProgId points to Chromanion.
    pub is_default_html: bool,
}

impl LaunchArgs {
    pub fn from_env(search_template: &str) -> Self {
        let raw_args: Vec<String> = std::env::args().skip(1).collect();
        let cwd = std::env::current_dir().ok();
        let mut parsed = Self::parse_from_iter(raw_args, cwd.as_deref(), search_template);

        if env_flag("CHROMANION_SHELL_PRIVATE") {
            parsed.private = true;
        }
        if env_flag("CHROMANION_SHELL_START_MINIMIZED") {
            parsed.start_minimized = true;
        }
        if env_flag("CHROMANION_SHELL_HEADLESS") {
            parsed.headless = true;
        }
        if env_flag("CHROMANION_SHELL_DISABLE_SINGLE_INSTANCE") {
            parsed.disable_single_instance = true;
        }
        parsed
    }

    pub fn parse_from_iter<I, S>(args: I, cwd: Option<&Path>, search_template: &str) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut out = Self::default();
        let mut positional_only = false;

        for raw in args {
            let arg = raw.as_ref();
            if !positional_only {
                match arg {
                    "--" => {
                        positional_only = true;
                        continue;
                    }
                    "--private" | "--incognito" | "-private" => {
                        out.private = true;
                        continue;
                    }
                    "--start-minimized" => {
                        out.start_minimized = true;
                        continue;
                    }
                    "--headless" => {
                        out.headless = true;
                        continue;
                    }
                    "--new-window" => {
                        out.new_window = true;
                        continue;
                    }
                    "--register-os" | "--register-default-browser" => {
                        out.register_os = true;
                        continue;
                    }
                    "--unregister-os" | "--unregister-default-browser" => {
                        out.unregister_os = true;
                        continue;
                    }
                    "--no-single-instance" => {
                        out.disable_single_instance = true;
                        continue;
                    }
                    other if other.starts_with("--") => {
                        // Ignore unknown long switches (e.g. OS/Chromium compatibility flags)
                        // unless passed after `--`.
                        continue;
                    }
                    _ => {}
                }
            }

            if let Some(resolved) = resolve_cli_target(arg, cwd, search_template) {
                if out.urls.len() < 64 {
                    out.urls.push(resolved);
                }
            }
        }

        out
    }

    pub fn to_external_launch_request(&self) -> ExternalLaunchRequest {
        ExternalLaunchRequest {
            version: 1,
            urls: self.urls.clone(),
            private: self.private,
            new_window: self.new_window,
            start_minimized: self.start_minimized,
            activate: !self.start_minimized,
        }
    }
}

fn env_flag(key: &str) -> bool {
    std::env::var(key)
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Resolves a single CLI positional argument into a navigable browser URL.
/// Supports:
/// - Explicit URLs (`https://...`, `http://...`, `file:///...`, `chromanion://...`, `about:...`, `ftp://...`, `view-source:...`)
/// - Existing local files (`.html`, `.htm`, `.pdf`, `.svg`, `.webp`, etc.), relative or absolute, converted to canonical `file:///...`
/// - Windows absolute drive (`C:\...`, `C:/...`) or UNC (`\\server\share\...`) paths even before I/O
/// - Bare domains / hostnames / search queries via `resolve_address`
pub fn resolve_cli_target(raw: &str, cwd: Option<&Path>, search_template: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches('"').trim();
    if trimmed.is_empty() {
        return None;
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("file://")
        || lower.starts_with("chromanion://")
        || lower.starts_with("about:")
        || lower.starts_with("ftp://")
        || lower.starts_with("view-source:")
        || lower.starts_with("data:")
    {
        return Some(trimmed.to_string());
    }

    // Check if the argument refers to an existing local file (relative to caller's cwd or absolute).
    let candidate_path = {
        let p = PathBuf::from(trimmed);
        if p.is_absolute() {
            p
        } else if let Some(base) = cwd {
            base.join(p)
        } else {
            p
        }
    };
    if candidate_path.is_file() {
        if let Some(url) = path_to_file_url(&candidate_path) {
            return Some(url);
        }
    }

    // Explicit Windows drive path (`C:\...` or `C:/...`), UNC path (`\\server\share\...`),
    // or explicit relative path (`.\file.html`, `..\doc.pdf`, `./index.html`).
    if looks_like_filesystem_path(trimmed) {
        if let Some(url) = path_to_file_url(&candidate_path) {
            return Some(url);
        }
    }

    Some(resolve_address(trimmed, search_template))
}

fn looks_like_filesystem_path(s: &str) -> bool {
    let bytes = s.as_bytes();
    // Windows drive letter: C:\ or C:/
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        return true;
    }
    // UNC path: \\server\share
    if s.starts_with("\\\\") {
        return true;
    }
    // Explicit relative path prefix
    if s.starts_with(".\\") || s.starts_with("..\\") || s.starts_with("./") || s.starts_with("../") {
        return true;
    }
    // Unix absolute path
    if s.starts_with('/') {
        return true;
    }
    false
}

/// Converts a local or UNC filesystem path into a properly percent-encoded `file://` URL.
pub fn path_to_file_url(path: &Path) -> Option<String> {
    let resolved = if path.exists() {
        std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    } else {
        path.to_path_buf()
    };

    let raw = resolved.to_string_lossy();
    // Strip Windows extended-length verbatim prefixes produced by std::fs::canonicalize:
    // `\\?\UNC\server\share\file` -> `\\server\share\file`
    // `\\?\C:\dir\file` -> `C:\dir\file`
    let cleaned = if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        raw.into_owned()
    };

    if let Some(unc_rest) = cleaned.strip_prefix(r"\\") {
        let mut parts = unc_rest.split(['\\', '/']).filter(|p| !p.is_empty());
        let host = parts.next()?;
        let mut url = format!("file://{host}");
        for seg in parts {
            url.push('/');
            url.push_str(&percent_encode_file_segment(seg));
        }
        return Some(url);
    }

    let normalized = cleaned.replace('\\', "/");
    let mut url = String::with_capacity(normalized.len() + 16);
    url.push_str("file:///");

    let mut first = true;
    for seg in normalized.split('/') {
        if first && seg.is_empty() {
            first = false;
            continue;
        }
        if !first {
            url.push('/');
        }
        // Preserve Windows drive designator like `C:` without encoding `:`
        if first && seg.len() == 2 && seg.as_bytes()[0].is_ascii_alphabetic() && seg.as_bytes()[1] == b':' {
            url.push_str(seg);
        } else {
            url.push_str(&percent_encode_file_segment(seg));
        }
        first = false;
    }

    Some(url)
}

fn percent_encode_file_segment(seg: &str) -> String {
    let mut out = String::with_capacity(seg.len());
    for b in seg.bytes() {
        match b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'~'
            | b'!'
            | b'$'
            | b'&'
            | b'\''
            | b'('
            | b')'
            | b'+'
            | b','
            | b';'
            | b'='
            | b'@' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Computes a deterministic 64-bit FNV-1a profile key from `data_dir` so that
/// separate profiles (and isolated test suites) never collide on Mutex/Pipe names,
/// while launches targeting the same profile share a single instance.
pub fn profile_instance_key(data_dir: &Path) -> String {
    let canonical = std::fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
    let raw = canonical.to_string_lossy();
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    let normalized = stripped
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();

    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in normalized.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

pub fn single_instance_mutex_name(data_dir: &Path) -> String {
    format!("Local\\ChromanionShell.SingleInstance.{}", profile_instance_key(data_dir))
}

pub fn single_instance_pipe_name(data_dir: &Path) -> String {
    format!("\\\\.\\pipe\\ChromanionShell.IPC.{}", profile_instance_key(data_dir))
}

/// Sets the Windows explicit AppUserModelID for proper taskbar grouping and Default Apps matching.
pub fn init_windows_app_id() {
    #[cfg(target_os = "windows")]
    win_impl::set_app_user_model_id();
}

/// Guard holding the OS single-instance mutex handle for the lifetime of the primary process.
pub struct SingleInstanceGuard {
    pipe_name: String,
    #[cfg(target_os = "windows")]
    mutex_handle: isize,
}

impl SingleInstanceGuard {
    /// Starts the background Named Pipe server thread that forwards secondary launches
    /// into the primary process via `on_launch`.
    pub fn start_ipc_server<F>(&self, on_launch: F)
    where
        F: Fn(ExternalLaunchRequest) -> bool + Send + 'static,
    {
        #[cfg(target_os = "windows")]
        win_impl::spawn_pipe_server(self.pipe_name.clone(), on_launch);

        #[cfg(not(target_os = "windows"))]
        let _ = on_launch;
    }
}

#[cfg(target_os = "windows")]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if self.mutex_handle != 0 {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(
                    self.mutex_handle as windows_sys::Win32::Foundation::HANDLE,
                );
            }
            self.mutex_handle = 0;
        }
    }
}

/// Outcome of attempting to acquire the profile's single-instance lock.
pub enum SingleInstanceOutcome {
    /// We are the primary instance; keep `guard` alive until exit.
    Primary(SingleInstanceGuard),
    /// Another primary instance was already running and received our launch request.
    ForwardedToPrimary,
}

/// Acquires the single-instance Windows Mutex for `data_dir`, or if another primary
/// instance is already alive, forwards `request` to it over its Named Pipe.
pub fn acquire_single_instance_or_forward(
    data_dir: &Path,
    request: &ExternalLaunchRequest,
) -> SingleInstanceOutcome {
    #[cfg(target_os = "windows")]
    {
        win_impl::acquire_or_forward(data_dir, request)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = request;
        SingleInstanceOutcome::Primary(SingleInstanceGuard {
            pipe_name: single_instance_pipe_name(data_dir),
        })
    }
}

/// Registers Chromanion in `HKCU` (`RegisteredApplications`, `StartMenuInternet`, `ProgIDs`,
/// `OpenWithProgids`, `App Paths`, `Applications\chromanion-shell.exe`) for the current executable
/// and notifies Windows Shell immediately.
pub fn register_current_exe_in_hkcu() -> Result<PathBuf, String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("Impossible de déterminer le chemin de l'exécutable : {e}"))?;
    register_exe_in_hkcu(&exe)?;
    Ok(exe)
}

/// Registers a specific executable path in `HKCU` under `Software\...`.
pub fn register_exe_in_hkcu(exe_path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        win_impl::register_in_hkcu_at(exe_path, "Software", true)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = exe_path;
        Err("Enregistrement OS supporté uniquement sur Windows.".to_string())
    }
}

/// Removes Chromanion's `HKCU` OS registration cleanly and notifies Windows Shell.
pub fn unregister_from_hkcu() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        win_impl::unregister_in_hkcu_at("Software", true)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Désenregistrement OS supporté uniquement sur Windows.".to_string())
    }
}

/// Queries whether Chromanion is registered in Windows and whether it is currently the default browser.
pub fn query_os_registration_status() -> OsRegistrationStatus {
    #[cfg(target_os = "windows")]
    {
        win_impl::query_status("Software")
    }
    #[cfg(not(target_os = "windows"))]
    {
        OsRegistrationStatus::default()
    }
}

/// Ensures Chromanion is registered in Windows `HKCU` (if not already registered per-machine or per-user
/// for the current executable) and opens Windows Settings directly to Chromanion's Default Apps entry.
pub fn register_and_open_default_apps() -> Result<OsRegistrationStatus, String> {
    #[cfg(target_os = "windows")]
    {
        let mut status = win_impl::query_status("Software");
        if status.registration_scope != "machine" {
            // Keep per-user registration fresh with the current exe path so Windows always lists Chromanion.
            let _ = register_current_exe_in_hkcu();
            status = win_impl::query_status("Software");
        }

        let uri = match status.registration_scope {
            "user" => format!("ms-settings:defaultapps?registeredAppUser={REGISTERED_APP_NAME}"),
            "machine" => {
                format!("ms-settings:defaultapps?registeredAppMachine={REGISTERED_APP_NAME}")
            }
            _ => "ms-settings:defaultapps".to_string(),
        };

        std::process::Command::new("explorer.exe")
            .arg(&uri)
            .spawn()
            .map_err(|e| format!("Impossible d'ouvrir les paramètres Windows : {e}"))?;

        Ok(status)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Non supporté sur cette plateforme.".to_string())
    }
}

/// Forces a Windows window to restore from minimized state and come to the foreground cleanly.
#[cfg(target_os = "windows")]
pub fn bring_hwnd_to_foreground(hwnd: isize) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    if hwnd == 0 {
        return;
    }
    unsafe {
        let h = hwnd as HWND;
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        }
        SetForegroundWindow(h);
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use std::ptr::{null, null_mut};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, ERROR_BROKEN_PIPE, ERROR_FILE_NOT_FOUND,
        ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE,
        INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FlushFileBuffers, ReadFile, WriteFile, FILE_ATTRIBUTE_NORMAL, OPEN_EXISTING,
        PIPE_ACCESS_DUPLEX,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
        WaitNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
        PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW,
        RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ,
        KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::Shell::{
        SHChangeNotify, SetCurrentProcessExplicitAppUserModelID, SHCNE_ASSOCCHANGED, SHCNF_IDLIST,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn set_app_user_model_id() {
        let wide = to_wide(APP_USER_MODEL_ID);
        unsafe {
            let _ = SetCurrentProcessExplicitAppUserModelID(wide.as_ptr());
        }
    }

    pub fn acquire_or_forward(
        data_dir: &Path,
        request: &ExternalLaunchRequest,
    ) -> SingleInstanceOutcome {
        let mutex_name = single_instance_mutex_name(data_dir);
        let pipe_name = single_instance_pipe_name(data_dir);
        let mutex_wide = to_wide(&mutex_name);

        let handle = unsafe { CreateMutexW(null(), 0, mutex_wide.as_ptr()) };
        if handle.is_null() {
            // Fallback: if CreateMutexW somehow failed, do not block startup.
            return SingleInstanceOutcome::Primary(SingleInstanceGuard {
                pipe_name,
                mutex_handle: 0,
            });
        }

        let err = unsafe { GetLastError() };
        if err != ERROR_ALREADY_EXISTS {
            return SingleInstanceOutcome::Primary(SingleInstanceGuard {
                pipe_name,
                mutex_handle: handle as isize,
            });
        }

        // Another primary instance is already running for this profile.
        unsafe {
            CloseHandle(handle);
        }

        if send_request_to_primary(&pipe_name, request) {
            return SingleInstanceOutcome::ForwardedToPrimary;
        }

        // Edge case: primary may have exited right as we checked; try once more to acquire mutex.
        let retry_handle = unsafe { CreateMutexW(null(), 0, mutex_wide.as_ptr()) };
        if !retry_handle.is_null() && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
            return SingleInstanceOutcome::Primary(SingleInstanceGuard {
                pipe_name,
                mutex_handle: retry_handle as isize,
            });
        }
        if !retry_handle.is_null() {
            unsafe {
                CloseHandle(retry_handle);
            }
        }

        eprintln!(
            "[chromanion] single-instance pipe unreachable while another instance holds mutex; exiting to protect User Data."
        );
        SingleInstanceOutcome::ForwardedToPrimary
    }

    fn send_request_to_primary(pipe_name: &str, request: &ExternalLaunchRequest) -> bool {
        let payload = match serde_json::to_string(request) {
            Ok(mut s) => {
                s.push('\n');
                s.into_bytes()
            }
            Err(_) => return false,
        };

        let pipe_wide = to_wide(pipe_name);
        let deadline = Instant::now() + Duration::from_secs(4);

        let pipe: HANDLE = loop {
            let h = unsafe {
                CreateFileW(
                    pipe_wide.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    null(),
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    null_mut(),
                )
            };

            if h != INVALID_HANDLE_VALUE {
                break h;
            }

            let err = unsafe { GetLastError() };
            if Instant::now() >= deadline {
                return false;
            }

            if err == ERROR_PIPE_BUSY {
                unsafe {
                    WaitNamedPipeW(pipe_wide.as_ptr(), 250);
                }
            } else if err == ERROR_FILE_NOT_FOUND {
                // Primary process just started and is initializing its pipe server thread.
                std::thread::sleep(Duration::from_millis(60));
            } else {
                std::thread::sleep(Duration::from_millis(60));
            }
        };

        // Allow the primary process to steal foreground focus cleanly from this launching process.
        if request.activate {
            let mut server_pid: u32 = 0;
            unsafe {
                if GetNamedPipeServerProcessId(pipe, &mut server_pid) != 0 && server_pid != 0 {
                    let _ = AllowSetForegroundWindow(server_pid);
                }
            }
        }

        let mut total_written = 0usize;
        let mut write_ok = true;
        while total_written < payload.len() {
            let mut written: u32 = 0;
            let remaining = &payload[total_written..];
            let ok = unsafe {
                WriteFile(
                    pipe,
                    remaining.as_ptr(),
                    remaining.len() as u32,
                    &mut written,
                    null_mut(),
                )
            };
            if ok == 0 || written == 0 {
                write_ok = false;
                break;
            }
            total_written += written as usize;
        }

        if write_ok {
            unsafe {
                FlushFileBuffers(pipe);
            }
            // Wait for brief acknowledgment ("OK\n") from primary so the request is guaranteed queued.
            let mut ack = [0u8; 16];
            let mut read: u32 = 0;
            unsafe {
                let _ = ReadFile(pipe, ack.as_mut_ptr(), ack.len() as u32, &mut read, null_mut());
            }
        }

        unsafe {
            CloseHandle(pipe);
        }
        write_ok
    }

    pub fn spawn_pipe_server<F>(pipe_name: String, on_launch: F)
    where
        F: Fn(ExternalLaunchRequest) -> bool + Send + 'static,
    {
        std::thread::Builder::new()
            .name("chromanion-single-instance-ipc".into())
            .spawn(move || {
                let pipe_wide = to_wide(&pipe_name);
                const MAX_MSG_BYTES: usize = 64 * 1024;

                loop {
                    let pipe = unsafe {
                        CreateNamedPipeW(
                            pipe_wide.as_ptr(),
                            PIPE_ACCESS_DUPLEX,
                            PIPE_TYPE_BYTE
                                | PIPE_READMODE_BYTE
                                | PIPE_WAIT
                                | PIPE_REJECT_REMOTE_CLIENTS,
                            PIPE_UNLIMITED_INSTANCES,
                            4096,
                            65536,
                            0,
                            null(),
                        )
                    };

                    if pipe == INVALID_HANDLE_VALUE {
                        std::thread::sleep(Duration::from_millis(200));
                        continue;
                    }

                    let connected = unsafe {
                        let ok = ConnectNamedPipe(pipe, null_mut());
                        ok != 0 || GetLastError() == ERROR_PIPE_CONNECTED
                    };

                    if connected {
                        let mut buf = Vec::with_capacity(512);
                        let mut chunk = [0u8; 1024];
                        loop {
                            let mut bytes_read: u32 = 0;
                            let ok = unsafe {
                                ReadFile(
                                    pipe,
                                    chunk.as_mut_ptr(),
                                    chunk.len() as u32,
                                    &mut bytes_read,
                                    null_mut(),
                                )
                            };
                            if ok == 0 {
                                let err = unsafe { GetLastError() };
                                if err == ERROR_BROKEN_PIPE {
                                    break;
                                }
                                break;
                            }
                            if bytes_read == 0 {
                                break;
                            }
                            let slice = &chunk[..bytes_read as usize];
                            if let Some(nl) = slice.iter().position(|&b| b == b'\n') {
                                buf.extend_from_slice(&slice[..nl]);
                                break;
                            }
                            buf.extend_from_slice(slice);
                            if buf.len() >= MAX_MSG_BYTES {
                                break;
                            }
                        }

                        let mut keep_running = true;
                        if let Ok(text) = std::str::from_utf8(&buf) {
                            let trimmed = text.trim();
                            if !trimmed.is_empty() {
                                match serde_json::from_str::<ExternalLaunchRequest>(trimmed) {
                                    Ok(mut req) => {
                                        req.urls.truncate(64);
                                        keep_running = on_launch(req);
                                    }
                                    Err(e) => {
                                        eprintln!("[chromanion-ipc] invalid launch payload: {e}");
                                    }
                                }
                            }
                        }

                        let ack = b"OK\n";
                        let mut written: u32 = 0;
                        unsafe {
                            let _ = WriteFile(
                                pipe,
                                ack.as_ptr(),
                                ack.len() as u32,
                                &mut written,
                                null_mut(),
                            );
                            FlushFileBuffers(pipe);
                            DisconnectNamedPipe(pipe);
                            CloseHandle(pipe);
                        }

                        if !keep_running {
                            break;
                        }
                    } else {
                        unsafe {
                            CloseHandle(pipe);
                        }
                    }
                }
            })
            .ok();
    }

    fn set_reg_sz(root: HKEY, subkey: &str, name: Option<&str>, value: &str) -> Result<(), String> {
        let subkey_w = to_wide(subkey);
        let name_w = name.map(to_wide);
        let value_w = to_wide(value);

        unsafe {
            let mut hkey: HKEY = null_mut();
            let status = RegCreateKeyExW(
                root,
                subkey_w.as_ptr(),
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                null(),
                &mut hkey,
                null_mut(),
            );
            if status != 0 {
                return Err(format!("RegCreateKeyExW({subkey}) failed: code {status}"));
            }
            let byte_len = (value_w.len() * std::mem::size_of::<u16>()) as u32;
            let set_status = RegSetValueExW(
                hkey,
                name_w.as_ref().map_or(null(), |v| v.as_ptr()),
                0,
                REG_SZ,
                value_w.as_ptr() as *const u8,
                byte_len,
            );
            RegCloseKey(hkey);
            if set_status != 0 {
                return Err(format!("RegSetValueExW({subkey}) failed: code {set_status}"));
            }
        }
        Ok(())
    }

    fn set_reg_dword(root: HKEY, subkey: &str, name: &str, value: u32) -> Result<(), String> {
        let subkey_w = to_wide(subkey);
        let name_w = to_wide(name);

        unsafe {
            let mut hkey: HKEY = null_mut();
            let status = RegCreateKeyExW(
                root,
                subkey_w.as_ptr(),
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                null(),
                &mut hkey,
                null_mut(),
            );
            if status != 0 {
                return Err(format!("RegCreateKeyExW({subkey}) failed: code {status}"));
            }
            let set_status = RegSetValueExW(
                hkey,
                name_w.as_ptr(),
                0,
                REG_DWORD,
                &value as *const u32 as *const u8,
                std::mem::size_of::<u32>() as u32,
            );
            RegCloseKey(hkey);
            if set_status != 0 {
                return Err(format!("RegSetValueExW({subkey}) failed: code {set_status}"));
            }
        }
        Ok(())
    }

    fn query_reg_sz(root: HKEY, subkey: &str, name: Option<&str>) -> Option<String> {
        let subkey_w = to_wide(subkey);
        let name_w = name.map(to_wide);

        unsafe {
            let mut hkey: HKEY = null_mut();
            if RegOpenKeyExW(root, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
                return None;
            }
            let mut size: u32 = 0;
            let name_ptr = name_w.as_ref().map_or(null(), |v| v.as_ptr());
            let q1 = RegQueryValueExW(hkey, name_ptr, null_mut(), null_mut(), null_mut(), &mut size);
            if q1 != 0 || size == 0 {
                RegCloseKey(hkey);
                return None;
            }
            let mut buf = vec![0u16; (size as usize).div_ceil(2)];
            let mut ty: u32 = 0;
            let q2 = RegQueryValueExW(
                hkey,
                name_ptr,
                null_mut(),
                &mut ty,
                buf.as_mut_ptr() as *mut u8,
                &mut size,
            );
            RegCloseKey(hkey);
            if q2 != 0 {
                return None;
            }
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..len]))
        }
    }

    fn delete_reg_tree(root: HKEY, subkey: &str) {
        let subkey_w = to_wide(subkey);
        unsafe {
            let _ = RegDeleteTreeW(root, subkey_w.as_ptr());
        }
    }

    fn delete_reg_value(root: HKEY, subkey: &str, name: &str) {
        let subkey_w = to_wide(subkey);
        let name_w = to_wide(name);
        unsafe {
            let mut hkey: HKEY = null_mut();
            if RegOpenKeyExW(root, subkey_w.as_ptr(), 0, KEY_WRITE, &mut hkey) == 0 {
                let _ = RegDeleteValueW(hkey, name_w.as_ptr());
                RegCloseKey(hkey);
            }
        }
    }

    pub fn notify_shell_associations_changed() {
        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null());
        }
    }

    /// Registers Chromanion under `HKCU\<base_prefix>\...` (`base_prefix` is `"Software"` in production
    /// and a temporary subkey in unit tests).
    pub fn register_in_hkcu_at(
        exe_path: &Path,
        base_prefix: &str,
        notify_shell: bool,
    ) -> Result<(), String> {
        let exe_str = exe_path.to_string_lossy().to_string();
        let exe_dir = exe_path
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let exe_name = exe_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "chromanion-shell.exe".to_string());
        let icon_str = format!("{exe_str},0");
        let open_cmd = format!("\"{exe_str}\" -- \"%1\"");
        let launch_cmd = format!("\"{exe_str}\"");
        let reg_cmd = format!("\"{exe_str}\" --register-os");
        let unreg_cmd = format!("\"{exe_str}\" --unregister-os");

        // 1. ProgIDs under <base_prefix>\Classes\<ProgId>
        let progids: &[(&str, &str, bool)] = &[
            (PROGID_HTML, "Chromanion HTML Document", false),
            (PROGID_URL, "Chromanion URL", true),
            (PROGID_PDF, "Chromanion PDF Document", false),
        ];
        for &(progid, friendly, is_url_protocol) in progids {
            let key = format!("{base_prefix}\\Classes\\{progid}");
            set_reg_sz(HKEY_CURRENT_USER, &key, None, friendly)?;
            set_reg_sz(HKEY_CURRENT_USER, &key, Some("FriendlyTypeName"), friendly)?;
            set_reg_sz(HKEY_CURRENT_USER, &key, Some("AppUserModelId"), APP_USER_MODEL_ID)?;
            if is_url_protocol {
                set_reg_sz(HKEY_CURRENT_USER, &key, Some("URL Protocol"), "")?;
            }
            set_reg_sz(HKEY_CURRENT_USER, &format!("{key}\\DefaultIcon"), None, &icon_str)?;
            set_reg_sz(
                HKEY_CURRENT_USER,
                &format!("{key}\\shell\\open\\command"),
                None,
                &open_cmd,
            )?;
        }

        // 2. OpenWithProgids for supported file extensions
        for &(ext, progid) in FILE_ASSOCIATIONS {
            let owp = format!("{base_prefix}\\Classes\\{ext}\\OpenWithProgids");
            set_reg_sz(HKEY_CURRENT_USER, &owp, Some(progid), "")?;
        }

        // 3. Applications\<exe_name> & App Paths
        let app_key = format!("{base_prefix}\\Classes\\Applications\\{exe_name}");
        set_reg_sz(HKEY_CURRENT_USER, &app_key, Some("FriendlyAppName"), REGISTERED_APP_NAME)?;
        set_reg_sz(HKEY_CURRENT_USER, &format!("{app_key}\\DefaultIcon"), None, &icon_str)?;
        set_reg_sz(
            HKEY_CURRENT_USER,
            &format!("{app_key}\\shell\\open\\command"),
            None,
            &open_cmd,
        )?;
        let supported_key = format!("{app_key}\\SupportedTypes");
        for &(ext, _) in FILE_ASSOCIATIONS {
            set_reg_sz(HKEY_CURRENT_USER, &supported_key, Some(ext), "")?;
        }

        let app_paths = format!("{base_prefix}\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{exe_name}");
        set_reg_sz(HKEY_CURRENT_USER, &app_paths, None, &exe_str)?;
        set_reg_sz(HKEY_CURRENT_USER, &app_paths, Some("Path"), &exe_dir)?;

        // 4. Clients\StartMenuInternet\Chromanion + Capabilities
        let client_root = format!("{base_prefix}\\Clients\\StartMenuInternet\\{REGISTERED_APP_NAME}");
        let caps = format!("{client_root}\\Capabilities");
        set_reg_sz(HKEY_CURRENT_USER, &client_root, None, REGISTERED_APP_NAME)?;
        set_reg_sz(HKEY_CURRENT_USER, &format!("{client_root}\\DefaultIcon"), None, &icon_str)?;
        set_reg_sz(
            HKEY_CURRENT_USER,
            &format!("{client_root}\\shell\\open\\command"),
            None,
            &launch_cmd,
        )?;

        let install_info = format!("{client_root}\\InstallInfo");
        set_reg_sz(HKEY_CURRENT_USER, &install_info, Some("ReinstallCommand"), &reg_cmd)?;
        set_reg_sz(HKEY_CURRENT_USER, &install_info, Some("ShowIconsCommand"), &reg_cmd)?;
        set_reg_sz(HKEY_CURRENT_USER, &install_info, Some("HideIconsCommand"), &unreg_cmd)?;
        set_reg_dword(HKEY_CURRENT_USER, &install_info, "IconsVisible", 1)?;

        set_reg_sz(HKEY_CURRENT_USER, &caps, Some("ApplicationName"), REGISTERED_APP_NAME)?;
        set_reg_sz(
            HKEY_CURRENT_USER,
            &caps,
            Some("ApplicationDescription"),
            "Navigateur web léger avec espaces de travail, chargement différé et extensions Chrome.",
        )?;
        set_reg_sz(HKEY_CURRENT_USER, &caps, Some("ApplicationIcon"), &icon_str)?;
        set_reg_sz(
            HKEY_CURRENT_USER,
            &format!("{caps}\\Startmenu"),
            Some("StartMenuInternet"),
            REGISTERED_APP_NAME,
        )?;

        let file_assoc_key = format!("{caps}\\FileAssociations");
        for &(ext, progid) in FILE_ASSOCIATIONS {
            set_reg_sz(HKEY_CURRENT_USER, &file_assoc_key, Some(ext), progid)?;
        }

        let url_assoc_key = format!("{caps}\\URLAssociations");
        for &(scheme, progid) in URL_ASSOCIATIONS {
            set_reg_sz(HKEY_CURRENT_USER, &url_assoc_key, Some(scheme), progid)?;
        }

        // 5. RegisteredApplications -> Capabilities path
        set_reg_sz(
            HKEY_CURRENT_USER,
            &format!("{base_prefix}\\RegisteredApplications"),
            Some(REGISTERED_APP_NAME),
            &caps,
        )?;

        if notify_shell {
            notify_shell_associations_changed();
        }
        Ok(())
    }

    pub fn unregister_in_hkcu_at(base_prefix: &str, notify_shell: bool) -> Result<(), String> {
        delete_reg_value(
            HKEY_CURRENT_USER,
            &format!("{base_prefix}\\RegisteredApplications"),
            REGISTERED_APP_NAME,
        );
        delete_reg_tree(
            HKEY_CURRENT_USER,
            &format!("{base_prefix}\\Clients\\StartMenuInternet\\{REGISTERED_APP_NAME}"),
        );
        for progid in [PROGID_HTML, PROGID_URL, PROGID_PDF] {
            delete_reg_tree(HKEY_CURRENT_USER, &format!("{base_prefix}\\Classes\\{progid}"));
        }
        for &(ext, progid) in FILE_ASSOCIATIONS {
            delete_reg_value(
                HKEY_CURRENT_USER,
                &format!("{base_prefix}\\Classes\\{ext}\\OpenWithProgids"),
                progid,
            );
        }
        delete_reg_tree(
            HKEY_CURRENT_USER,
            &format!("{base_prefix}\\Classes\\Applications\\chromanion-shell.exe"),
        );
        delete_reg_tree(
            HKEY_CURRENT_USER,
            &format!("{base_prefix}\\Microsoft\\Windows\\CurrentVersion\\App Paths\\chromanion-shell.exe"),
        );

        if notify_shell {
            notify_shell_associations_changed();
        }
        Ok(())
    }

    pub fn query_status(base_prefix: &str) -> OsRegistrationStatus {
        let reg_apps_key = format!("{base_prefix}\\RegisteredApplications");
        let in_hkcu = query_reg_sz(HKEY_CURRENT_USER, &reg_apps_key, Some(REGISTERED_APP_NAME))
            .is_some();
        let in_hklm = if base_prefix == "Software" {
            query_reg_sz(HKEY_LOCAL_MACHINE, &reg_apps_key, Some(REGISTERED_APP_NAME)).is_some()
        } else {
            false
        };

        let (is_registered, registration_scope) = if in_hkcu {
            (true, "user")
        } else if in_hklm {
            (true, "machine")
        } else {
            (false, "none")
        };

        let http_progid = query_reg_sz(
            HKEY_CURRENT_USER,
            "Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\http\\UserChoice",
            Some("ProgId"),
        );
        let https_progid = query_reg_sz(
            HKEY_CURRENT_USER,
            "Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\https\\UserChoice",
            Some("ProgId"),
        );
        let html_progid = query_reg_sz(
            HKEY_CURRENT_USER,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.html\\UserChoice",
            Some("ProgId"),
        );
        let pdf_progid = query_reg_sz(
            HKEY_CURRENT_USER,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.pdf\\UserChoice",
            Some("ProgId"),
        );

        let matches_chromanion = |p: Option<String>| {
            p.map(|v| v.starts_with("Chromanion")).unwrap_or(false)
        };

        let is_default_browser =
            matches_chromanion(http_progid) && matches_chromanion(https_progid);
        let is_default_html = matches_chromanion(html_progid);
        let is_default_pdf = matches_chromanion(pdf_progid);

        OsRegistrationStatus {
            is_registered,
            registration_scope,
            is_default_browser,
            is_default_pdf,
            is_default_html,
        }
    }

    #[cfg(test)]
    pub fn test_register_and_cleanup_in_isolated_subkey() {
        let unique = format!(
            "Software\\ChromanionOsRegTest_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let fake_exe = PathBuf::from(r"C:\Program Files\Chromanion\chromanion-shell.exe");

        register_in_hkcu_at(&fake_exe, &unique, false).expect("register_in_hkcu_at should succeed");

        let caps_val = query_reg_sz(
            HKEY_CURRENT_USER,
            &format!("{unique}\\RegisteredApplications"),
            Some(REGISTERED_APP_NAME),
        );
        assert_eq!(
            caps_val.as_deref(),
            Some(format!("{unique}\\Clients\\StartMenuInternet\\Chromanion\\Capabilities").as_str())
        );

        let http_assoc = query_reg_sz(
            HKEY_CURRENT_USER,
            &format!("{unique}\\Clients\\StartMenuInternet\\Chromanion\\Capabilities\\URLAssociations"),
            Some("https"),
        );
        assert_eq!(http_assoc.as_deref(), Some(PROGID_URL));

        let pdf_assoc = query_reg_sz(
            HKEY_CURRENT_USER,
            &format!("{unique}\\Clients\\StartMenuInternet\\Chromanion\\Capabilities\\FileAssociations"),
            Some(".pdf"),
        );
        assert_eq!(pdf_assoc.as_deref(), Some(PROGID_PDF));

        let html_assoc = query_reg_sz(
            HKEY_CURRENT_USER,
            &format!("{unique}\\Clients\\StartMenuInternet\\Chromanion\\Capabilities\\FileAssociations"),
            Some(".html"),
        );
        assert_eq!(html_assoc.as_deref(), Some(PROGID_HTML));

        let open_cmd = query_reg_sz(
            HKEY_CURRENT_USER,
            &format!("{unique}\\Classes\\{PROGID_URL}\\shell\\open\\command"),
            None,
        );
        assert_eq!(
            open_cmd.as_deref(),
            Some("\"C:\\Program Files\\Chromanion\\chromanion-shell.exe\" -- \"%1\"")
        );

        let status = query_status(&unique);
        assert!(status.is_registered);
        assert_eq!(status.registration_scope, "user");

        unregister_in_hkcu_at(&unique, false).expect("unregister should succeed");
        let after = query_status(&unique);
        assert!(!after.is_registered);

        // Clean up the isolated test root key completely
        delete_reg_tree(HKEY_CURRENT_USER, &unique);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::DEFAULT_SEARCH_TEMPLATE;

    #[test]
    fn cli_parsing_flags_urls_and_double_dash() {
        let args = [
            "--private",
            "--start-minimized",
            "--unknown-flag",
            "https://example.com/hello?a=1",
            "chromanion://settings",
            "--",
            "--looks-like-flag.html",
        ];
        let parsed = LaunchArgs::parse_from_iter(args, None, DEFAULT_SEARCH_TEMPLATE);
        assert!(parsed.private);
        assert!(parsed.start_minimized);
        assert!(!parsed.headless);
        assert_eq!(parsed.urls.len(), 3);
        assert_eq!(parsed.urls[0], "https://example.com/hello?a=1");
        assert_eq!(parsed.urls[1], "chromanion://settings");
        // After `--`, not treated as flag
        assert!(parsed.urls[2].contains("--looks-like-flag.html"));
    }

    #[test]
    fn cli_resolves_local_html_and_pdf_files_to_file_urls() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("chromanion-cli-test-{unique}"));
        std::fs::create_dir_all(&dir).unwrap();

        let html_file = dir.join("rapport #1 (final).html");
        let pdf_file = dir.join("document.pdf");
        std::fs::write(&html_file, "<html><body>ok</body></html>").unwrap();
        std::fs::write(&pdf_file, b"%PDF-1.4\n").unwrap();

        // Relative filename resolved against caller cwd
        let parsed = LaunchArgs::parse_from_iter(
            ["rapport #1 (final).html", pdf_file.to_str().unwrap()],
            Some(&dir),
            DEFAULT_SEARCH_TEMPLATE,
        );
        assert_eq!(parsed.urls.len(), 2);
        assert!(parsed.urls[0].starts_with("file:///"));
        assert!(parsed.urls[0].contains("rapport%20%231%20(final).html"));
        assert!(parsed.urls[1].starts_with("file:///"));
        assert!(parsed.urls[1].ends_with("/document.pdf"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn path_to_file_url_handles_windows_and_unc_paths() {
        let u1 = path_to_file_url(Path::new(r"C:\Users\Alex\My Docs\a b#c.pdf")).unwrap();
        assert_eq!(u1, "file:///C:/Users/Alex/My%20Docs/a%20b%23c.pdf");

        let u2 = path_to_file_url(Path::new(r"\\fileserver\shared\index.html")).unwrap();
        assert_eq!(u2, "file://fileserver/shared/index.html");
    }

    #[test]
    fn profile_instance_key_is_case_insensitive_and_distinct() {
        let k1 = profile_instance_key(Path::new(r"C:\Users\Alex\AppData\Local\ChromanionShell"));
        let k2 = profile_instance_key(Path::new(r"c:/users/alex/appdata/local/chromanionshell/"));
        let k3 = profile_instance_key(Path::new(r"C:\Users\Alex\AppData\Local\ChromanionOther"));
        assert_eq!(k1, k2);
        assert_ne!(k1, k3);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_registry_registration_roundtrip_isolated() {
        win_impl::test_register_and_cleanup_in_isolated_subkey();
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn single_instance_named_pipe_roundtrip() {
        use std::sync::mpsc;

        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let fake_dir = std::env::temp_dir().join(format!("chromanion-pipe-ut-{unique}"));

        let initial_req = ExternalLaunchRequest {
            version: 1,
            urls: vec![],
            private: false,
            new_window: false,
            start_minimized: false,
            activate: false,
        };

        let guard = match acquire_single_instance_or_forward(&fake_dir, &initial_req) {
            SingleInstanceOutcome::Primary(g) => g,
            SingleInstanceOutcome::ForwardedToPrimary => {
                panic!("First acquisition on unique profile should be Primary");
            }
        };

        let (tx, rx) = mpsc::channel();
        guard.start_ipc_server(move |req| {
            let _ = tx.send(req);
            false // stop server after receiving one message
        });

        // Secondary launch targeting the same profile must forward via Named Pipe
        let second_req = ExternalLaunchRequest {
            version: 1,
            urls: vec![
                "https://example.com/from-discord".to_string(),
                "file:///C:/docs/spec.pdf".to_string(),
            ],
            private: false,
            new_window: false,
            start_minimized: false,
            activate: false,
        };
        let outcome = acquire_single_instance_or_forward(&fake_dir, &second_req);
        assert!(matches!(outcome, SingleInstanceOutcome::ForwardedToPrimary));

        let received = rx
            .recv_timeout(std::time::Duration::from_secs(3))
            .expect("Primary should receive forwarded request via Named Pipe");
        assert_eq!(received, second_req);
    }
}
