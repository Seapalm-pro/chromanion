//! Core browser runtime state, event types, and modular orchestration submodules.

mod assets;
mod devtools_flow;
mod event_loop;
mod extensions_host;
mod extensions_rpc;
mod ipc_handlers;
mod media_hub;
mod overlays;
mod quick_peek;
mod screenshot_flow;
mod services;
mod site_inspector;
mod tab_drag;
mod tabs_lifecycle;
mod task_manager;
mod ui_state;
mod win32_helpers;
mod window_geometry;
mod window_manager;

pub(crate) use event_loop::run;

use crate::{adblock, devtools, downloads, favicons, places, search_suggest, state, theme};
use assets::*;
use extensions_rpc::{find_bookmark_node, parse_css_color_rgba};
use quick_peek::QuickPeekInstance;
use win32_helpers::*;
use window_geometry::*;

use crate::adblock::{
    apply_cosmetic_css_to_webview, attach_webview2_adblock_handler,
    build_adblock_document_init_script, download_and_rebuild_lists, rebuild_engine_local,
    sync_webview2_adblock_config_script, AdblockConfig, AdblockEngineBuildResult, AdblockRuntime,
};
use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use crate::context_menu::{
    attach_webview2_context_menu_handler, ContextMenuAction, ContextMenuSharedState,
    ContextWorkspaceInfo, ExtContextMenuItem, ExtensionMenuSnapshot, WindowMenuState,
};
use crate::devtools::{
    build_devtools_frontend_url, build_devtools_init_script, copy_text_to_clipboard,
    physical_point_to_css, query_tab_cdp_target_id, DevToolsOpenIntent, DevToolsPanel,
};
use crate::downloads::{
    attach_webview2_download_handler, can_resume_native_download, cancel_native_download,
    effective_downloads_dir, forget_native_download, get_webview2_cookie_header_for_url,
    has_test_save_as_override, open_file_in_os, open_folder_in_os, pause_native_download,
    pick_save_download_path, resolve_pending_save_as, resolve_unique_download_path,
    resume_native_download, reveal_in_folder, start_rust_http_download, DownloadManager,
    DownloadNativeEvent, DownloadStatus,
};
use crate::extensions::{
    bridge::{ExtensionBridge, ExtensionRpcRequest, ExtensionRpcResponse},
    extract_store_id, is_chrome_web_store_url, parse_shortcut_chord,
    webview2_loader::{
        add_extension_to_webview2, remove_extension_from_webview2,
        set_extension_enabled_in_webview2,
    },
    ExtensionManager, InstalledExtension, StoreUpdateOutcome,
};
use crate::favicons::{
    attach_webview2_favicon_handler, fetch_favicon_for_url, request_webview2_favicon, FaviconStore,
};
use crate::find_in_page::{
    fallback_js_start, fallback_js_step, fallback_js_stop, FindMatchState, FindQueryOptions,
    NativeFindSession,
};
use crate::importer::{
    discover_browser_profiles, extract_profile_data, inspect_custom_profile, BrowserKind,
    DetectedProfile, ExtractedBrowserData, ImportOptions, ImportReport,
};
use crate::ipc::{
    FromContent, FromUi, TaskKind, TaskManagerEntry, TaskManagerSnapshot, UiActionMenuItem,
    UiDevTools, UiPendingPasswordSave, UiScreenshotStatus, UiSidePanel, UiSnapshot,
};
use crate::media::{
    attach_webview2_audio_changed_handler, execute_media_control_with_user_gesture,
    query_tab_media_state, resolve_pip_shortcut_target, sanitize_artwork_url,
    sort_media_hub_items, MediaControlAction, MediaControlOutcome, MediaHubItem, MediaHubSnapshot,
    PipCandidate, PipDecision, TabMediaState,
};
use crate::os_integration::{
    acquire_single_instance_or_forward, init_windows_app_id, query_os_registration_status,
    register_current_exe_in_hkcu, unregister_from_hkcu, ExternalLaunchRequest, LaunchArgs,
    OsRegistrationStatus, SingleInstanceGuard, SingleInstanceOutcome,
};
#[cfg(target_os = "windows")]
use crate::os_integration::bring_hwnd_to_foreground;
use crate::passwords::{
    generate_password, normalize_credential_url, scan_webview2_logins, summarize_webview2_logins,
    PasswordStore, SubmissionStatus, WebView2LoginRecord,
};
use crate::places::{AutocompleteFilters, ClearHistoryRange, OpenTabCandidate, PlacesStore};
use crate::resources::{
    capture_webview_preview, collect_process_tree_snapshot, is_webview_playing_audio,
    measure_browser_ram, query_all_webview_processes, query_renderer_process_ram,
    terminate_child_process, CpuSampler, OsProcessInfo, RendererRamInfo, ResourceSnapshot,
    WebViewProcessInfo, WebViewProcessKind,
};
use crate::screenshot::{
    apply_logical_viewport_crop, build_screenshot_filename, capture_full_page_png,
    capture_full_page_png_with_crop, capture_page_pdf, capture_visible_png, copy_png_to_clipboard,
    crop_png_normalized, encode_png_to_pdf, pick_save_screenshot_path, png_dimensions,
    ScreenshotAction, ScreenshotFormat, ScreenshotMode, ScreenshotRegion,
};
use crate::search_suggest::{
    default_search_keywords, extract_bare_host, match_keyword_hints, normalize_keyword_token,
    normalize_search_keyword, parse_keyword_query, resolve_suggest_endpoint,
    should_fetch_live_suggestions, site_home_url_for_template, LiveSuggestWorker, SuggestRequest,
    SuggestResult, SuggestionCache, MAX_SEARCH_KEYWORDS,
};
use crate::shortcuts::{
    build_browser_shortcut_map, reset_custom_browser_shortcut, set_custom_browser_shortcut,
    BrowserShortcutMap,
};
use serde_json::{json, Value};
use crate::site_info::{
    attach_webview2_permission_handler, build_site_permission_items, delete_webview2_cookie,
    delete_webview2_cookies_batch, extract_site_origin, get_webview2_cookies_for_url,
    get_webview2_non_default_permissions, inspect_tab_security, normalize_site_domain,
    set_webview2_permission_state, PermissionDecision, SiteCookieInfo, SiteInspectorSnapshot,
    SitePermissionKind, SitePermissionsStore, SiteSecurityInfo,
};
use crate::state::{
    build_search_url, default_data_dir, is_internal_url, normalize_accent_mode,
    normalize_domain_pattern, normalize_home_url, normalize_newtab_greeting,
    normalize_newtab_wallpaper_color, normalize_newtab_wallpaper_gallery,
    normalize_newtab_wallpaper_preset, normalize_split_col3_ratios, normalize_split_ratio,
    normalize_startup_urls, resolve_address_with_keywords, search_engine_display_name,
    step_zoom_percent, upgrade_url_https_if_needed, BrowserSettings, DevToolsDockSide, LayoutMode,
    NewTabTilesSource, NewTabWallpaperMode, SessionState, SplitLayoutKind, SplitViewState,
    StateMutation, Tab, TabLoadState, ThemePreference, WorkspaceDisplayMode, BOOKMARKS_URL,
    DEFAULT_SEARCH_TEMPLATE, HISTORY_URL, NEWTAB_URL, PASSWORDS_URL, TASKS_URL,
};
use crate::tab_drag_ghost::{GhostAction, GhostAppearance, TabDragGhost};
use crate::updater::{
    check_for_updates, current_app_version, download_release_installer, launch_installer_for_update,
    releases_page_url, AppUpdaterState, UpdateCheckOutcome, UpdateDownloadResult, UpdaterPhase,
};
use crate::webview_settings::{
    apply_profile_privacy_settings, apply_reputation_checking_setting, apply_tab_webview_settings,
    apply_tab_zoom, attach_devtools_accelerator_handler, attach_webview2_accelerator_handler,
    clear_webview2_browsing_data, inject_cookies_into_webview2, open_default_apps_settings,
    open_webview_devtools, print_webview, set_webview_muted, webview2_runtime_version,
    AcceleratorEvent, ExtShortcutMap,
};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, RwLock};
use std::time::{Duration, Instant};
use tao::{
    dpi::{LogicalSize, PhysicalPosition},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    window::{Theme as TaoTheme, Window, WindowBuilder, WindowId as TaoWindowId},
};
#[cfg(target_os = "windows")]
use tao::{
    dpi::PhysicalSize,
    platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows},
    window::Icon,
};
use wry::{
    dpi::{LogicalPosition as WryLogicalPosition, LogicalSize as WryLogicalSize},
    http::{header::CONTENT_TYPE, Response},
    NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder,
};

#[cfg(target_os = "windows")]
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment;
#[cfg(target_os = "windows")]
use wry::{MemoryUsageLevel, WebViewBuilderExtWindows, WebViewExtWindows};


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinkDisposition {
    Default,
    BackgroundTab,
    ForegroundTab,
    NewWindow,
}


enum UserEvent {
    UiMessage {
        win_id: u64,
        body: String,
    },
    ContentMessage {
        tab_id: u64,
        body: String,
    },
    TabAccelerator {
        tab_id: u64,
        event: AcceleratorEvent,
    },
    ContextMenuAction {
        tab_id: u64,
        action: ContextMenuAction,
    },
    WindowAccelerator {
        win_id: u64,
        event: AcceleratorEvent,
    },
    TabTitleChanged {
        tab_id: u64,
        title: String,
    },
    TabAudioChanged {
        tab_id: u64,
        playing: bool,
    },
    MediaControlCompleted {
        win_id: u64,
        tab_id: u64,
        action: MediaControlAction,
        outcome: MediaControlOutcome,
    },
    MediaHubRefreshTick,
    TabFaviconChanged {
        tab_id: u64,
        favicon_uri: String,
        png_bytes: Vec<u8>,
    },
    TabPreviewCaptured {
        tab_id: u64,
        bytes: Vec<u8>,
    },
    RendererRamUpdated {
        infos: Vec<RendererRamInfo>,
    },
    SiteFaviconFetched {
        origins: Vec<String>,
        favicon_uri: String,
        bytes: Vec<u8>,
    },
    SiteFaviconBatchDone {
        fetched: usize,
        announce: bool,
    },
    SearchSuggestionsFetched(SuggestResult),
    TabNavigation {
        tab_id: u64,
        url: String,
    },
    TabPageLoad {
        tab_id: u64,
        started: bool,
        url: String,
    },
    TabNewWindow {
        source_tab_id: u64,
        url: String,
        disposition: LinkDisposition,
        user_modifier: bool,
    },
    PopupNewWindow {
        win_id: u64,
        url: String,
    },
    SidePanelNewWindow {
        win_id: u64,
        url: String,
    },
    ExtensionRpc {
        req: ExtensionRpcRequest,
        reply_tx: mpsc::Sender<ExtensionRpcResponse>,
    },
    ExtensionStaged {
        requested_id: Option<String>,
        result: Result<InstalledExtension, String>,
    },
    ExtensionLoadedInWebView2 {
        key: String,
        result: Result<(String, String), String>,
        from_install: bool,
    },
    ExtensionLoadedInPrivateWebView2 {
        key: String,
        result: Result<(String, String), String>,
    },
    ExtensionUpdatesChecked {
        manual: bool,
        checked: usize,
        result: Result<Vec<StoreUpdateOutcome>, String>,
    },
    DownloadEvent {
        is_private: bool,
        event: DownloadNativeEvent,
    },
    DownloadSaveAsResolved {
        token: u64,
        selected_path: Option<PathBuf>,
    },
    DownloadRetrySaveAsResolved {
        win_id: u64,
        download_id: u64,
        selected_path: Option<PathBuf>,
    },
    DownloadRetryReady {
        download_id: u64,
        is_private: bool,
        url: String,
        dest_path: PathBuf,
        cookie_header: Option<String>,
    },
    BrowsingDataCleared {
        summary: String,
    },
    BrowserProfilesScanned {
        win_id: u64,
        profiles: Vec<DetectedProfile>,
    },
    BrowserImportFinished {
        win_id: u64,
        profile: DetectedProfile,
        options: ImportOptions,
        extracted: ExtractedBrowserData,
    },
    ExternalLaunch(ExternalLaunchRequest),
    ExitClearComplete {
        win_id: u64,
    },
    SiteSecurityLoaded {
        win_id: u64,
        url: String,
        info: SiteSecurityInfo,
    },
    SiteCookiesLoaded {
        win_id: u64,
        url: String,
        cookies: Vec<SiteCookieInfo>,
    },
    SiteProfilePermissionsLoaded {
        win_id: u64,
        entries: Vec<(SitePermissionKind, String, PermissionDecision)>,
    },
    DevToolsTargetResolved {
        win_id: u64,
        tab_id: u64,
        req_seq: u64,
        target_id: Option<String>,
        panel: DevToolsPanel,
        inspect_css: Option<(i32, i32)>,
        start_picker: bool,
    },
    DevToolsMessage {
        win_id: u64,
        body: String,
    },
    DevToolsAccelerator {
        win_id: u64,
        action: &'static str,
    },
    DevToolsOpenUrl {
        win_id: u64,
        url: String,
    },
    FindResultsUpdated {
        win_id: u64,
        tab_id: u64,
        seq: u64,
        state: FindMatchState,
    },
    ScreenshotBackdropCaptured {
        win_id: u64,
        seq: u64,
        tab_id: u64,
        is_internal: bool,
        initial_mode: ScreenshotMode,
        crop_logical: Option<(f64, f64, f64, f64, f64, f64)>,
        dpi_scale: f64,
        result: Result<Vec<u8>, String>,
    },
    ScreenshotFullPageCaptured {
        win_id: u64,
        seq: u64,
        tab_id: u64,
        result: Result<Vec<u8>, String>,
    },
    ScreenshotDirectCaptured {
        win_id: u64,
        seq: u64,
        tab_id: u64,
        mode: ScreenshotMode,
        format: ScreenshotFormat,
        action: ScreenshotAction,
        region: Option<ScreenshotRegion>,
        crop_logical: Option<(f64, f64, f64, f64, f64, f64)>,
        dpi_scale: f64,
        page_url: String,
        page_title: String,
        is_raw_pdf: bool,
        result: Result<Vec<u8>, String>,
    },
    ScreenshotSaveAsResolved {
        win_id: u64,
        format: ScreenshotFormat,
        bytes: Vec<u8>,
        target_path: Option<PathBuf>,
        page_url: String,
    },
    BrowserRamUpdated {
        snapshot: ResourceSnapshot,
    },
    TaskManagerProcessesCollected {
        target_win_id: Option<u64>,
        wv_procs: Vec<WebViewProcessInfo>,
        os_procs: Vec<OsProcessInfo>,
    },
    DelayedTaskManagerRefresh {
        target_win_id: Option<u64>,
    },
    AdblockBlocked {
        tab_id: u64,
    },
    AdblockCountersFlush,
    AdblockScriptIdRegistered {
        tab_id: u64,
        script_id: String,
    },
    AdblockEngineBuilt {
        result: AdblockEngineBuildResult,
        from_update: bool,
    },
    AppUpdateChecked {
        manual: bool,
        result: Result<UpdateCheckOutcome, String>,
    },
    AppUpdateDownloadProgress {
        bytes: u64,
        total: Option<u64>,
    },
    AppUpdateDownloaded {
        result: Result<UpdateDownloadResult, String>,
    },
    PersistenceFlushTick,
    MemorySaverTick,
    QuickPeekContentMessage {
        win_id: u64,
        seq: u64,
        body: String,
    },
    QuickPeekTitleChanged {
        win_id: u64,
        seq: u64,
        title: String,
    },
    QuickPeekNavigation {
        win_id: u64,
        seq: u64,
        url: String,
    },
    QuickPeekPageLoad {
        win_id: u64,
        seq: u64,
        started: bool,
        url: String,
    },
    QuickPeekFaviconChanged {
        win_id: u64,
        seq: u64,
        favicon_uri: String,
        png_bytes: Vec<u8>,
    },
    QuickPeekNewWindow {
        win_id: u64,
        seq: u64,
        url: String,
        disposition: LinkDisposition,
    },
}

#[derive(Debug, Clone)]
struct ClosedTabRecord {
    url: String,
    title: String,
    closed_at: u64,
}

#[derive(Debug, Clone, Default)]
struct ActionTabOverride {
    badge_text: Option<String>,
    badge_color: Option<String>,
    title: Option<String>,
    popup: Option<String>,
    enabled: Option<bool>,
}

#[derive(Debug, Clone, Default)]
struct SidePanelTabOptions {
    path: Option<String>,
    enabled: Option<bool>,
}

#[derive(Debug, Clone, Default)]
struct SidePanelExtState {
    open_panel_on_action_click: bool,
    default_path: Option<String>,
    default_enabled: Option<bool>,
    tab_overrides: HashMap<u64, SidePanelTabOptions>,
}

struct SidePanelInstance {
    ext_key: String,
    url: String,
    width: f64,
    webview: WebView,
}

struct DevToolsInstance {
    webview: WebView,
    attached_tab_id: u64,
    target_id: String,
    panel: DevToolsPanel,
    visible: bool,
    device_mode: bool,
    device_preset: String,
    device_landscape: bool,
    pending_inspect_css: Option<(i32, i32)>,
    pending_start_picker: bool,
}

struct PendingPasswordSave {
    tab_id: u64,
    origin: String,
    domain: String,
    url: String,
    title: String,
    username: String,
    password: String,
    is_update: bool,
    existing_id: Option<u64>,
}

struct WindowInstance {
    tao_id: TaoWindowId,
    is_private: bool,
    window: Window,
    shell_webview: WebView,
    menu_webview: Option<WebView>,
    menu_open: bool,
    menu_height: f64,
    menu_opened_at: Option<Instant>,
    menu_blur_closed_at: Option<Instant>,
    menu_closed_at: Option<Instant>,
    site_info_webview: Option<WebView>,
    site_info_open: bool,
    site_info_height: f64,
    site_info_anchor_x: Option<f64>,
    site_info_anchor_y: Option<f64>,
    site_info_opened_at: Option<Instant>,
    site_info_blur_closed_at: Option<Instant>,
    site_info_closed_at: Option<Instant>,
    site_info_security: Option<(String, SiteSecurityInfo)>,
    site_info_cookies: Option<(String, Vec<SiteCookieInfo>)>,
    site_info_cookies_loading: bool,
    site_info_profile_perms: Vec<(SitePermissionKind, String, PermissionDecision)>,
    site_info_status: Option<String>,
    site_info_initial_tab: Option<String>,
    media_hub_webview: Option<WebView>,
    media_hub_open: bool,
    media_hub_height: f64,
    media_hub_anchor_x: Option<f64>,
    media_hub_anchor_y: Option<f64>,
    media_hub_opened_at: Option<Instant>,
    media_hub_blur_closed_at: Option<Instant>,
    media_hub_closed_at: Option<Instant>,
    media_hub_status: Option<String>,
    tab_preview_webview: Option<WebView>,
    tab_preview_open: bool,
    tab_preview_tab_id: Option<u64>,
    tab_preview_anchor: Option<(f64, f64, f64, f64)>,
    tab_preview_closed_at: Option<Instant>,
    find_bar_webview: Option<WebView>,
    find_bar_open: bool,
    find_bar_tab_id: Option<u64>,
    find_bar_closed_at: Option<Instant>,
    find_bar_query: String,
    find_bar_case_sensitive: bool,
    find_bar_whole_word: bool,
    find_bar_active_match: u32,
    find_bar_match_count: u32,
    find_bar_pending: bool,
    find_bar_seq: u64,
    tab_find_sessions: HashMap<u64, NativeFindSession>,
    tab_find_fallback_used: HashSet<u64>,
    screenshot_webview: Option<WebView>,
    screenshot_open: bool,
    screenshot_tab_id: Option<u64>,
    screenshot_is_internal: bool,
    screenshot_mode: ScreenshotMode,
    screenshot_closed_at: Option<Instant>,
    screenshot_req_seq: u64,
    screenshot_backdrop_seq: u64,
    screenshot_backdrop_dims: (u32, u32),
    screenshot_backdrop_dpi: f64,
    screenshot_backdrop_bytes: Arc<RwLock<Vec<u8>>>,
    screenshot_fullpage_seq: u64,
    screenshot_fullpage_loading: bool,
    screenshot_fullpage_dims: (u32, u32),
    screenshot_fullpage_error: Option<String>,
    screenshot_fullpage_bytes: Arc<RwLock<Vec<u8>>>,
    screenshot_busy: bool,
    screenshot_status: Option<UiScreenshotStatus>,
    screenshot_status_seq: u64,
    quick_peek: Option<QuickPeekInstance>,
    quick_peek_seq: u64,
    sidebar_hover_expanded: bool,
    private_site_permissions: Option<Arc<RwLock<SitePermissionsStore>>>,
    popup_webview: Option<(String, WebView)>,
    popup_size: (f64, f64),
    side_panel: Option<SidePanelInstance>,
    devtools: Option<DevToolsInstance>,
    devtools_req_seq: u64,
    autocomplete_seq: u64,
    tab_webviews: HashMap<u64, WebView>,
    overlay_open: bool,
    split_drop_overlay_open: bool,
    window_focused: bool,
    window_minimized: bool,
    window_maximized: bool,
    window_fullscreen: bool,
    blocked_popup_url: Option<String>,
    pending_password_save: Option<PendingPasswordSave>,
    /// Remains `false` if this window started minimized or unfocused (including background
    /// restored windows); zero tabs load in this window until it actually receives focus.
    has_ever_focused: bool,
}

#[derive(Debug, Clone, Default)]
struct TabDragTargetHintState {
    workspace_id: Option<u64>,
    target_index: Option<usize>,
    target_group_id: Option<Option<u64>>,
}

struct ActiveTabDrag {
    tab_id: u64,
    src_win_id: u64,
    is_private: bool,
    pinned: bool,
    title: String,
    sole_tab: bool,
    hovered_win_id: Option<u64>,
    target_hint: TabDragTargetHintState,
}

#[derive(Debug, Clone, Copy)]
enum WindowSpawnPos {
    Default,
    CascadeFrom(i32, i32),
    ExactPhysical(i32, i32),
}

struct BrowserRuntime {
    proxy: EventLoopProxy<UserEvent>,
    #[cfg(target_os = "windows")]
    app_icon_small: Option<Icon>,
    #[cfg(target_os = "windows")]
    app_icon_big: Option<Icon>,
    /// Single unified WebView2 context shared by ALL windows (normal & InPrivate),
    /// tabs, and extension popups (avoids spawning a second Chromium process tree!).
    web_context: WebContext,
    #[cfg(target_os = "windows")]
    shared_webview2_env: Option<ICoreWebView2Environment>,
    windows: HashMap<u64, WindowInstance>,
    tao_to_win: HashMap<TaoWindowId, u64>,
    last_focused_window_id: Option<u64>,
    session: SessionState,
    places: PlacesStore,
    passwords: PasswordStore,
    passwords_path: PathBuf,
    webview2_logins: Vec<WebView2LoginRecord>,
    webview2_never_save_domains: Vec<String>,
    password_status: Option<String>,
    session_path: PathBuf,
    bookmarks_path: PathBuf,
    history_path: PathBuf,
    site_permissions: Arc<RwLock<SitePermissionsStore>>,
    site_permissions_path: PathBuf,
    adblock: Arc<AdblockRuntime>,
    adblock_updating: bool,
    adblock_status: Option<String>,
    tab_adblock_script_ids: HashMap<u64, String>,
    downloads: DownloadManager,
    downloads_path: PathBuf,
    download_dir_shared: Arc<RwLock<PathBuf>>,
    download_ask_save_as_shared: Arc<AtomicBool>,
    next_download_id: Arc<AtomicU64>,
    download_status: Option<String>,
    settings_status: Option<String>,
    newtab_wallpaper_version: u64,
    newtab_status: Option<String>,
    detected_profiles: Vec<DetectedProfile>,
    import_in_progress: bool,
    last_import_report: Option<ImportReport>,
    os_registration: OsRegistrationStatus,
    updater: AppUpdaterState,
    _single_instance_guard: Option<SingleInstanceGuard>,
    webview2_version: String,
    data_dir: PathBuf,
    system_dark: bool,
    auto_unloaded_count: usize,
    resources: ResourceSnapshot,
    ram_measure_in_flight: Arc<AtomicBool>,
    cpu_sampler: CpuSampler,
    task_manager_refresh_in_flight: Arc<AtomicBool>,
    task_manager_status: Option<String>,
    last_wv_processes: Vec<WebViewProcessInfo>,
    history_dirty: AtomicBool,
    session_dirty: AtomicBool,
    persistence_flush_scheduled: bool,
    last_context_menu_hash: AtomicU64,
    pending_ui_windows: RefCell<HashSet<u64>>,
    tab_ram_map: HashMap<u64, (u64, bool)>,
    tab_media: HashMap<u64, TabMediaState>,
    media_hub_refresh_scheduled: bool,
    tab_previews: Arc<RwLock<HashMap<u64, (u64, Instant, Vec<u8>)>>>,
    tab_preview_seq: u64,
    bridge: ExtensionBridge,
    ext_manager: Arc<RwLock<ExtensionManager>>,
    favicons: Arc<RwLock<FaviconStore>>,
    ext_status: Option<String>,
    installing_extensions: HashSet<String>,
    ext_install_errors: HashMap<String, String>,
    extensions_loaded_in_wv2: bool,
    private_ext_wv2_ids: HashMap<String, String>,
    ext_update_checking: bool,
    startup_instant: Instant,
    recently_closed: VecDeque<ClosedTabRecord>,
    context_menus: HashMap<String, Vec<ExtContextMenuItem>>,
    context_menu_shared: Arc<RwLock<ContextMenuSharedState>>,
    ext_menu_icon_cache: RwLock<HashMap<String, Option<Vec<u8>>>>,
    browser_shortcuts: BrowserShortcutMap,
    ext_shortcuts: ExtShortcutMap,
    shortcut_capture_active: Arc<AtomicBool>,
    side_panel_states: HashMap<String, SidePanelExtState>,
    action_tab_overrides: HashMap<(String, u64), ActionTabOverride>,
    suggest_worker: LiveSuggestWorker,
    suggest_cache: SuggestionCache,
    active_tab_drag: Option<ActiveTabDrag>,
    tab_drag_ghost: TabDragGhost,
    headless: bool,
}
