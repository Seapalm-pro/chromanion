use crate::adblock::{AdblockRuntime, UiAdblockStatus};
use crate::downloads::{DownloadItem, DownloadStatus};
use crate::extensions::{extract_store_listing_id, InstalledExtension};
use crate::favicons::FaviconStore;
use crate::importer::{BrowserKind, ImportOptions, ImportReport};
use crate::os_integration::OsRegistrationStatus;
use crate::passwords::{
    detect_external_password_manager_name, AutofillProfile, PasswordStore, UiPasswordMatch,
    UiPasswordSummary, UiWebView2PasswordSummary,
};
use crate::places::{Bookmark, ClearHistoryRange, HistoryEntry, PlacesStore};
use crate::resources::ResourceSnapshot;
use crate::screenshot::ScreenshotRegion;
use crate::shortcuts::{
    build_ui_browser_shortcuts, parse_shortcut_chord, ShortcutChord, UiBrowserShortcut,
};
use crate::site_info::{
    PermissionDecision, SitePermissionDomainSummary, SitePermissionKind, SitePermissionsStore,
};
use crate::state::{
    BrowserSettings, CloseTabFocus, DevToolsDockSide, LayoutMode, NewTabHeaderMode,
    NewTabLayoutAlign, NewTabPosition, NewTabTileStyle, NewTabTilesSource, NewTabWallpaperMode,
    SessionState, SplitDropAction, SplitLayoutKind, StartupBehavior, TabLoadState, ThemePreference,
    TrackingPreventionLevel, UiDensity, WorkspaceDisplayMode,
};
use crate::updater::{current_app_version, current_build_info, UiBuildInfo, UiUpdateState};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Instant;

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum FromUi {
    Ready,
    Navigate {
        input: String,
    },
    Back,
    Forward,
    Reload,
    HardReload,
    ReloadTab {
        tab_id: u64,
    },
    GoHome {
        #[serde(default)]
        background: bool,
    },
    NewTab {
        url: Option<String>,
        background: Option<bool>,
    },
    ActivateTab {
        tab_id: u64,
    },
    CloseTab {
        tab_id: u64,
    },
    DuplicateTab {
        tab_id: u64,
    },
    ToggleMuteTab {
        tab_id: u64,
    },
    CloseOtherTabs {
        tab_id: u64,
    },
    CloseTabsToRight {
        tab_id: u64,
    },
    ReopenClosedTab,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleFullscreen,
    PrintPage,
    #[serde(rename = "open_devtools", alias = "open_dev_tools")]
    OpenDevTools {
        #[serde(default)]
        panel: Option<String>,
        #[serde(default)]
        picker: bool,
        #[serde(default)]
        toggle: Option<bool>,
    },
    #[serde(rename = "close_devtools", alias = "close_dev_tools")]
    CloseDevTools,
    #[serde(rename = "set_devtools_dock", alias = "set_dev_tools_dock")]
    SetDevToolsDock {
        side: DevToolsDockSide,
    },
    #[serde(rename = "undock_devtools", alias = "undock_dev_tools")]
    UndockDevTools,
    #[serde(rename = "resize_devtools", alias = "resize_dev_tools")]
    ResizeDevTools {
        size: f64,
        #[serde(default)]
        commit: bool,
    },
    #[serde(rename = "devtools_start_picker", alias = "dev_tools_start_picker")]
    DevToolsStartPicker,
    #[serde(rename = "devtools_toggle_device", alias = "dev_tools_toggle_device")]
    DevToolsToggleDevice,
    #[serde(rename = "devtools_set_device", alias = "dev_tools_set_device")]
    DevToolsSetDevice {
        active: bool,
        preset: String,
        #[serde(default)]
        landscape: bool,
    },
    ViewPageSource,
    OpenTabSearch,
    OpenCommandPalette {
        #[serde(default)]
        mode: Option<String>,
    },
    OpenFindBar,
    CloseFindBar,
    FindBarReady,
    FindInPageQuery {
        query: String,
        #[serde(default)]
        case_sensitive: bool,
        #[serde(default)]
        whole_word: bool,
    },
    FindInPageNext,
    FindInPagePrev,
    InternalFindResult {
        tab_id: u64,
        seq: u64,
        active_match: u32,
        match_count: u32,
    },
    ShowTabHoverPreview {
        tab_id: u64,
        anchor_x: f64,
        anchor_y: f64,
        anchor_w: f64,
        anchor_h: f64,
    },
    HideTabHoverPreview,
    SetSidebarHoverExpanded {
        expanded: bool,
    },
    SetTabComfortPrefs {
        show_tab_hover_preview: bool,
        sidebar_auto_expand_on_hover: bool,
    },
    CreateTabGroup {
        tab_id: u64,
        title: String,
        color: String,
    },
    UpdateTabGroup {
        group_id: u64,
        title: String,
        color: String,
    },
    ToggleTabGroupCollapsed {
        group_id: u64,
    },
    AddTabToGroup {
        tab_id: u64,
        group_id: u64,
    },
    RemoveTabFromGroup {
        tab_id: u64,
    },
    UngroupTabGroup {
        group_id: u64,
    },
    CloseTabGroup {
        group_id: u64,
    },
    UnloadTabGroup {
        group_id: u64,
    },
    NewTabInGroup {
        group_id: u64,
        #[serde(default)]
        url: Option<String>,
        #[serde(default)]
        background: bool,
    },
    AllowBlockedPopup,
    AllowBlockedPopupForDomain,
    ToggleSiteInfo {
        #[serde(default)]
        anchor_x: Option<f64>,
        #[serde(default)]
        anchor_y: Option<f64>,
        #[serde(default)]
        initial_tab: Option<String>,
    },
    CloseSiteInfo {
        #[serde(default)]
        from_blur: bool,
    },
    SiteInfoReady,
    ResizeSiteInfo {
        height: f64,
    },
    RefreshSiteInfo,
    SetSitePermission {
        domain: String,
        #[serde(default)]
        origin: Option<String>,
        kind: SitePermissionKind,
        decision: PermissionDecision,
    },
    ClearSitePermissions {
        domain: String,
        #[serde(default)]
        origin: Option<String>,
    },
    ClearAllSitePermissions,
    DeleteSiteCookie {
        name: String,
        domain: String,
        path: String,
    },
    ClearSiteCookies,
    ForceCloseWindow,
    UnloadTab {
        tab_id: u64,
    },
    UnloadOtherTabs,
    TogglePinTab {
        tab_id: u64,
    },
    ReorderTab {
        tab_id: u64,
        target_index: usize,
        #[serde(default)]
        target_group_id: Option<Option<u64>>,
    },
    MoveTabToWorkspace {
        tab_id: u64,
        workspace_id: u64,
    },
    MoveTabToWindow {
        tab_id: u64,
        target_window_id: u64,
    },
    MoveTabToNewWindow {
        tab_id: u64,
    },
    TabDragStart {
        tab_id: u64,
    },
    TabDragMove {
        tab_id: u64,
        #[serde(default)]
        detached: bool,
        #[serde(default)]
        screen_x: Option<f64>,
        #[serde(default)]
        screen_y: Option<f64>,
    },
    TabDragEnd {
        tab_id: u64,
        #[serde(default)]
        handled_locally: bool,
        #[serde(default)]
        cancelled: bool,
        #[serde(default)]
        detached: bool,
        #[serde(default)]
        screen_x: Option<f64>,
        #[serde(default)]
        screen_y: Option<f64>,
    },
    TabDragTargetHint {
        #[serde(default)]
        workspace_id: Option<u64>,
        #[serde(default)]
        target_index: Option<usize>,
        #[serde(default)]
        target_group_id: Option<Option<u64>>,
    },
    OpenUrlInPrivate {
        url: String,
    },
    NewWindow {
        #[serde(default)]
        private: bool,
        url: Option<String>,
    },
    CloseWindow,
    MinimizeWindow,
    ToggleMaximizeWindow,
    StartWindowDrag,
    StartWindowResize {
        direction: String,
    },
    OpenWindowSystemMenu,
    ToggleAppMenu,
    CloseAppMenu {
        #[serde(default)]
        from_blur: bool,
    },
    AppMenuReady,
    ResizeAppMenu {
        height: f64,
    },
    FocusWindow {
        window_id: u64,
    },
    SwitchWorkspace {
        workspace_id: u64,
    },
    CreateWorkspace {
        name: String,
        icon: String,
        color: String,
    },
    UpdateWorkspace {
        workspace_id: u64,
        name: String,
        icon: String,
        color: String,
    },
    DeleteWorkspace {
        workspace_id: u64,
    },
    SetLayout {
        layout: LayoutMode,
    },
    SetWorkspaceDisplay {
        display: WorkspaceDisplayMode,
    },
    ToggleSidebarCollapsed,
    SetTheme {
        theme: ThemePreference,
    },
    SetStartup {
        startup: StartupBehavior,
    },
    SetMemorySaver {
        enabled: bool,
        timeout_secs: u64,
        max_loaded_tabs: usize,
        protect_pinned: bool,
        protect_audible: bool,
    },
    SetSearchEngine {
        template: String,
    },
    SetUiDensity {
        density: UiDensity,
    },
    SetAccentMode {
        mode: String,
    },
    SetDefaultZoom {
        percent: u16,
    },
    SetNewTabPrefs {
        show_search: bool,
        show_shortcuts: bool,
        show_recent: bool,
        show_status: bool,
    },
    SetNewTabCustomization {
        #[serde(default)]
        show_search: Option<bool>,
        #[serde(default)]
        show_shortcuts: Option<bool>,
        #[serde(default)]
        show_recent: Option<bool>,
        #[serde(default)]
        show_status: Option<bool>,
        #[serde(default)]
        wallpaper_mode: Option<NewTabWallpaperMode>,
        #[serde(default)]
        wallpaper_preset: Option<String>,
        #[serde(default)]
        wallpaper_gallery: Option<String>,
        #[serde(default)]
        wallpaper_color: Option<String>,
        #[serde(default)]
        wallpaper_dim: Option<u8>,
        #[serde(default)]
        wallpaper_blur: Option<u8>,
        #[serde(default)]
        tiles_source: Option<NewTabTilesSource>,
        #[serde(default)]
        tile_style: Option<NewTabTileStyle>,
        #[serde(default)]
        tile_columns: Option<u8>,
        #[serde(default)]
        header_mode: Option<NewTabHeaderMode>,
        #[serde(default)]
        clock_24h: Option<bool>,
        #[serde(default)]
        greeting: Option<String>,
        #[serde(default)]
        layout_align: Option<NewTabLayoutAlign>,
    },
    SetNewTabWallpaperImage {
        data_base64: String,
    },
    RemoveNewTabWallpaperImage,
    AddNewTabTile {
        title: String,
        url: String,
        #[serde(default)]
        icon: Option<String>,
        #[serde(default)]
        color: Option<String>,
    },
    UpdateNewTabTile {
        id: u64,
        title: String,
        url: String,
        #[serde(default)]
        icon: Option<String>,
        #[serde(default)]
        color: Option<String>,
    },
    RemoveNewTabTile {
        id: u64,
    },
    ReorderNewTabTile {
        id: u64,
        target_index: usize,
    },
    ImportBookmarksToNewTabTiles,
    RefreshNewTabTileFavicons {
        #[serde(default)]
        url: Option<String>,
        #[serde(default)]
        force: bool,
    },
    ResetNewTabTiles,
    ResetNewTabCustomization,
    SetStartupUrls {
        urls: Vec<String>,
    },
    SetNewTabPosition {
        position: NewTabPosition,
    },
    AddMemoryExcludedDomain {
        domain: String,
    },
    RemoveMemoryExcludedDomain {
        domain: String,
    },
    SetAdblockSettings {
        enabled: bool,
        easylist: bool,
        easyprivacy: bool,
        #[serde(default = "default_ipc_true")]
        ublock_filters: bool,
        liste_fr: bool,
        auto_update: bool,
    },
    ToggleAdblockForDomain {
        domain: String,
        #[serde(default)]
        reload_active: bool,
    },
    AddAdblockWhitelistDomain {
        domain: String,
    },
    RemoveAdblockWhitelistDomain {
        domain: String,
    },
    UpdateAdblockLists,
    SetPrivacySettings {
        tracking_prevention: TrackingPreventionLevel,
        #[serde(default = "default_ipc_true")]
        smartscreen_enabled: bool,
        record_history: bool,
        enable_native_autofill: bool,
        enable_native_password_save: bool,
        show_link_status_bar: bool,
        enable_devtools: bool,
        enable_pinch_zoom: bool,
        #[serde(default)]
        https_only_mode: bool,
        #[serde(default)]
        block_popups: bool,
        #[serde(default = "default_ipc_true")]
        enable_javascript: bool,
        #[serde(default = "default_ipc_true")]
        enable_swipe_navigation: bool,
        #[serde(default)]
        clear_on_exit_history: bool,
        #[serde(default)]
        clear_on_exit_cookies: bool,
        #[serde(default)]
        clear_on_exit_cache: bool,
    },
    SetToolbarPrefs {
        show_home_button: bool,
        home_url: String,
        show_full_url: bool,
        web_color_scheme: ThemePreference,
    },
    SetTabBehaviorPrefs {
        new_tab_position: NewTabPosition,
        close_tab_focus: CloseTabFocus,
        double_click_close_tab: bool,
        confirm_close_multiple_tabs: bool,
        auto_open_downloads: bool,
    },
    SetAutocompletePrefs {
        bookmarks: bool,
        history: bool,
        open_tabs: bool,
        #[serde(default = "default_ipc_true")]
        search_suggestions: bool,
    },
    AddSearchKeyword {
        keyword: String,
        name: String,
        url_template: String,
        #[serde(default)]
        suggest_url: Option<String>,
    },
    RemoveSearchKeyword {
        keyword: String,
    },
    ResetSearchKeywords,
    ExportBookmarksHtml,
    ImportBookmarksHtml {
        html: String,
    },
    ScanBrowserProfiles,
    ImportFromBrowser {
        profile_id: String,
        #[serde(default)]
        custom_browser: Option<BrowserKind>,
        #[serde(default)]
        custom_path: Option<String>,
        options: ImportOptions,
    },
    ExportSettingsJson,
    ImportSettingsJson {
        json: String,
    },
    OpenDefaultAppsSettings,
    RegisterOsAssociations,
    UnregisterOsAssociations,
    ClearBrowsingData {
        range: ClearHistoryRange,
        clear_history: bool,
        clear_downloads: bool,
        clear_favicons: bool,
        clear_cookies: bool,
        clear_cache: bool,
        clear_site_storage: bool,
        clear_autofill: bool,
    },
    OpenDataDir,
    ResetSettings,
    OpenSettings {
        section: Option<String>,
    },
    OpenBookmarks,
    OpenHistory,
    SetShowBookmarksBar {
        show: bool,
    },
    AddBookmark {
        url: String,
        title: String,
        folder: Option<String>,
    },
    UpdateBookmark {
        id: u64,
        title: String,
        url: String,
        folder: String,
    },
    RemoveBookmark {
        id: u64,
    },
    RemoveBookmarkByUrl {
        url: String,
    },
    CreateBookmarkFolder {
        name: String,
    },
    RenameBookmarkFolder {
        old_name: String,
        new_name: String,
    },
    DeleteBookmarkFolder {
        name: String,
        #[serde(default)]
        delete_bookmarks: bool,
    },
    MoveBookmark {
        id: u64,
        folder: String,
        #[serde(default)]
        target_id: Option<u64>,
        #[serde(default)]
        place_after: bool,
    },
    MoveBookmarksToFolder {
        ids: Vec<u64>,
        folder: String,
    },
    RemoveBookmarks {
        ids: Vec<u64>,
    },
    RestoreBookmarks {
        bookmarks: Vec<Bookmark>,
    },
    OpenBookmarksBatch {
        urls: Vec<String>,
        #[serde(default = "default_ipc_true")]
        background: bool,
    },
    QueryAutocomplete {
        query: String,
    },
    QueryHistory {
        query: String,
        limit: Option<usize>,
    },
    DeleteHistoryEntry {
        id: u64,
    },
    ClearHistory {
        range: ClearHistoryRange,
    },
    SetOverlayOpen {
        open: bool,
    },
    NextTab,
    PrevTab,
    ActivateTabIndex {
        index: usize,
    },
    MoveActiveTab {
        delta: isize,
    },
    OpenClearBrowsingData,
    ExtOpenPopup,
    ExtAutofillLogin,
    // Chrome Extensions Bridge commands
    InstallExtensionStore {
        input: String,
    },
    InstallExtensionLocal {
        path: String,
    },
    ToggleExtension {
        key: String,
        enabled: bool,
    },
    SetExtensionPinned {
        key: String,
        pinned: bool,
    },
    SetExtensionAllowInPrivate {
        key: String,
        allowed: bool,
    },
    SetExtensionCommandShortcut {
        key: String,
        command: String,
        shortcut: String,
    },
    ResetExtensionCommandShortcut {
        key: String,
        command: String,
    },
    SetShortcutCapture {
        active: bool,
    },
    SetBrowserShortcut {
        action: String,
        shortcut: String,
    },
    ResetBrowserShortcut {
        action: String,
    },
    ResetAllBrowserShortcuts,
    RemoveExtension {
        key: String,
    },
    ClickExtensionAction {
        key: String,
    },
    OpenExtensionSidePanel {
        key: String,
    },
    CloseSidePanel,
    ResizeSidePanel {
        width: f64,
        #[serde(default)]
        commit: bool,
    },
    OpenExtensionOptions {
        key: String,
    },
    CloseExtensionPopup,
    CheckExtensionUpdates,
    SetAutoUpdateExtensions {
        enabled: bool,
    },
    TriggerExtensionActionContextMenu {
        key: String,
        menu_item_id: String,
    },
    // Split View (Vue scindée) commands
    ToggleSplitView,
    SetSplitLayout {
        layout: SplitLayoutKind,
    },
    SplitWithTab {
        tab_id: u64,
    },
    SplitWithNewTab {
        #[serde(default)]
        tab_id: Option<u64>,
        #[serde(default)]
        url: Option<String>,
    },
    DropTabInSplit {
        tab_id: u64,
        action: SplitDropAction,
    },
    ReplaceSplitPane {
        pane_index: usize,
        tab_id: u64,
    },
    DetachSplitPane {
        pane_index: usize,
    },
    SetSplitDropOverlay {
        active: bool,
    },
    CloseSplitView {
        #[serde(default)]
        keep_pane_index: Option<usize>,
    },
    SwapSplitPanes {
        #[serde(default)]
        pane_a: Option<usize>,
        #[serde(default)]
        pane_b: Option<usize>,
    },
    ResizeSplitView {
        #[serde(default)]
        col_ratio: Option<f64>,
        #[serde(default)]
        col_ratio_2: Option<f64>,
        #[serde(default)]
        row_ratio: Option<f64>,
        #[serde(default)]
        commit: bool,
    },
    FocusSplitPane {
        pane_index: usize,
    },
    NavigatePane {
        tab_id: u64,
        input: String,
    },
    // Downloads Manager commands
    OpenDownloads,
    PauseDownload {
        download_id: u64,
    },
    ResumeDownload {
        download_id: u64,
    },
    RetryDownload {
        download_id: u64,
    },
    CancelDownload {
        download_id: u64,
    },
    OpenDownloadFile {
        download_id: u64,
    },
    RevealDownloadInFolder {
        download_id: u64,
    },
    RemoveDownload {
        download_id: u64,
    },
    ClearFinishedDownloads,
    OpenDownloadsFolder,
    SetDownloadDir {
        path: String,
    },
    SetDownloadAskSaveAs {
        ask: bool,
    },
    // Password Manager & Autofill UI (chromanion://passwords)
    OpenPasswords {
        #[serde(default)]
        section: Option<String>,
    },
    AddPassword {
        url: String,
        #[serde(default)]
        title: String,
        username: String,
        password: String,
        #[serde(default)]
        notes: String,
    },
    UpdatePassword {
        id: u64,
        url: String,
        #[serde(default)]
        title: String,
        username: String,
        #[serde(default)]
        password: Option<String>,
        #[serde(default)]
        notes: String,
    },
    DeletePassword {
        id: u64,
    },
    RevealPassword {
        id: u64,
        #[serde(default)]
        action: String,
    },
    RevealWebView2Password {
        key: String,
        #[serde(default)]
        action: String,
    },
    RefreshWebView2Passwords,
    ImportWebView2Passwords {
        #[serde(default)]
        key: Option<String>,
    },
    ExportPasswordsCsv {
        #[serde(default = "default_ipc_true")]
        include_webview2: bool,
    },
    ImportPasswordsCsv {
        csv: String,
    },
    GeneratePassword {
        #[serde(default)]
        length: Option<usize>,
        #[serde(default)]
        uppercase: Option<bool>,
        #[serde(default)]
        lowercase: Option<bool>,
        #[serde(default)]
        digits: Option<bool>,
        #[serde(default)]
        symbols: Option<bool>,
    },
    AddAutofillProfile {
        #[serde(default)]
        label: String,
        #[serde(default)]
        full_name: String,
        #[serde(default)]
        email: String,
        #[serde(default)]
        phone: String,
        #[serde(default)]
        organization: String,
        #[serde(default)]
        street: String,
        #[serde(default)]
        city: String,
        #[serde(default)]
        postal_code: String,
        #[serde(default)]
        country: String,
    },
    UpdateAutofillProfile {
        id: u64,
        #[serde(default)]
        label: String,
        #[serde(default)]
        full_name: String,
        #[serde(default)]
        email: String,
        #[serde(default)]
        phone: String,
        #[serde(default)]
        organization: String,
        #[serde(default)]
        street: String,
        #[serde(default)]
        city: String,
        #[serde(default)]
        postal_code: String,
        #[serde(default)]
        country: String,
    },
    DeleteAutofillProfile {
        id: u64,
    },
    AddNeverSaveDomain {
        domain: String,
    },
    RemoveNeverSaveDomain {
        domain: String,
    },
    AutofillActiveTab {
        password_id: u64,
    },
    AutofillProfileActiveTab {
        profile_id: u64,
    },
    SavePendingPassword {
        #[serde(default)]
        username: Option<String>,
    },
    DismissPendingPassword {
        #[serde(default)]
        never_for_domain: bool,
    },
    // Task Manager (chromanion://tasks — Shift+Esc)
    OpenTaskManager,
    RefreshTaskManager,
    EndTask {
        kind: TaskKind,
        #[serde(default)]
        pid: Option<u32>,
        #[serde(default)]
        tab_id: Option<u64>,
        #[serde(default)]
        ext_key: Option<String>,
    },
    // Built-in Screenshot Tool (Ctrl+Shift+X)
    OpenScreenshotTool {
        #[serde(default)]
        mode: Option<String>,
    },
    CloseScreenshotTool,
    ScreenshotOverlayReady,
    RequestFullPageScreenshotPreview,
    ExecuteScreenshot {
        mode: String,
        #[serde(default)]
        format: Option<String>,
        #[serde(default)]
        action: Option<String>,
        #[serde(default)]
        region: Option<ScreenshotRegion>,
    },
    // Global Media Controller & Picture-in-Picture (PiP)
    ToggleMediaHub {
        #[serde(default)]
        anchor_x: Option<f64>,
        #[serde(default)]
        anchor_y: Option<f64>,
    },
    CloseMediaHub {
        #[serde(default)]
        from_blur: bool,
    },
    MediaHubReady,
    ResizeMediaHub {
        height: f64,
    },
    MediaControl {
        tab_id: u64,
        action: String,
        #[serde(default)]
        value: Option<f64>,
    },
    TogglePip {
        #[serde(default)]
        tab_id: Option<u64>,
    },
    FocusMediaTab {
        tab_id: u64,
    },
    PauseAllMedia,
    // Native Self-Updater (GitHub Releases + Inno Setup)
    CheckAppUpdates,
    DownloadAppUpdate,
    InstallAppUpdate,
    SetAppUpdatePrefs {
        auto_check: bool,
        auto_download: bool,
    },
    OpenReleaseNotes,
    OpenAbout,
    // Quick Peek (Aperçu Éclair) ephemeral modal overlay
    OpenQuickPeek {
        url: String,
    },
    CloseQuickPeek,
    QuickPeekBack,
    QuickPeekForward,
    QuickPeekReload,
    PromoteQuickPeekToTab {
        #[serde(default)]
        background: bool,
    },
    PromoteQuickPeekToSplit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    Tab,
    Extension,
    Subprocess,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskManagerEntry {
    pub id: String,
    pub kind: TaskKind,
    pub title: String,
    pub subtitle: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    pub ram_kb: u64,
    pub cpu_percent: f64,
    pub shared_process: bool,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ext_key: Option<String>,
    pub is_active: bool,
    pub is_audible: bool,
    pub is_pinned: bool,
    pub is_deferred: bool,
    pub is_protected: bool,
    pub can_terminate: bool,
    pub terminate_label: String,
    pub can_focus: bool,
    pub can_enable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskManagerSnapshot {
    pub total_ram_mb: u64,
    pub total_cpu_percent: f64,
    pub process_count: usize,
    pub loaded_tabs_count: usize,
    pub deferred_tabs_count: usize,
    pub extensions_count: usize,
    pub active_extensions_count: usize,
    pub subprocesses_count: usize,
    pub logical_cpus: usize,
    pub entries: Vec<TaskManagerEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,
    pub updated_at_ms: u64,
}

fn default_ipc_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum FromContent {
    OpenBackgroundLink { url: String },
    OpenLink { url: String, disposition: String },
    QuickPeekLink { url: String },
    Shortcut { action: String },
    FocusTab,
    StoreSync { url: String },
    StoreInstall { ext_id: String },
    StoreRemove { ext_id: String },
    FindResult {
        seq: u64,
        active_match: u32,
        match_count: u32,
    },
    PasswordSubmitted {
        url: String,
        #[serde(default)]
        title: String,
        #[serde(default)]
        username: String,
        password: String,
    },
    AdblockScriptletBlocked {
        #[serde(default)]
        host: String,
        #[serde(default)]
        kind: String,
        #[serde(default = "default_one_u64")]
        count: u64,
    },
    MediaState {
        #[serde(default)]
        has_media: bool,
        #[serde(default)]
        has_video: bool,
        #[serde(default)]
        is_playing: bool,
        #[serde(default)]
        in_pip: bool,
        #[serde(default)]
        can_pip: bool,
        #[serde(default)]
        title: String,
        #[serde(default)]
        artist: String,
        #[serde(default)]
        album: String,
        #[serde(default)]
        artwork_url: String,
        #[serde(default)]
        current_time: f64,
        #[serde(default)]
        duration: f64,
        #[serde(default)]
        is_live: bool,
        #[serde(default)]
        can_seek: bool,
        #[serde(default)]
        can_prev: bool,
        #[serde(default)]
        can_next: bool,
    },
}

fn default_one_u64() -> u64 {
    1
}

#[derive(Debug, Clone, Serialize)]
pub struct UiPendingPasswordSave {
    pub tab_id: u64,
    pub origin: String,
    pub domain: String,
    pub url: String,
    pub title: String,
    pub username: String,
    pub is_update: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub existing_id: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct UiTabGroup {
    pub id: u64,
    pub title: String,
    pub color: String,
    pub collapsed: bool,
}

#[derive(Debug, Serialize)]
pub struct UiTab {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub pinned: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub favicon_key: Option<String>,
    pub load_state: TabLoadState,
    pub is_audible: bool,
    pub is_muted: bool,
    pub in_pip: bool,
    pub zoom_percent: Option<u16>,
    pub auto_unloaded: bool,
    pub sleep_in_secs: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ram_mb: Option<u64>,
    pub ram_shared: bool,
    pub blocked_count: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct UiSplitView {
    pub layout: SplitLayoutKind,
    pub pane_tab_ids: Vec<u64>,
    pub active_pane_index: usize,
    pub col_ratio: f64,
    pub col_ratio_2: f64,
    pub row_ratio: f64,
    pub panes_internal: Vec<bool>,
}

#[derive(Debug, Serialize)]
pub struct UiWorkspace {
    pub id: u64,
    pub name: String,
    pub icon: String,
    pub color: String,
    pub active_tab_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub split_tab_ids: Vec<u64>,
    pub tab_groups: Vec<UiTabGroup>,
    pub tabs: Vec<UiTab>,
}

#[derive(Debug, Serialize)]
pub struct UiWindowSummary {
    pub id: u64,
    pub is_private: bool,
    pub is_current: bool,
    pub active_title: String,
    pub tab_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct UiExtensionCommand {
    pub name: String,
    pub description: String,
    pub shortcut: String,
    pub default_shortcut: String,
    pub is_custom: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct UiActionMenuItem {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UiSidePanel {
    pub ext_key: String,
    pub title: String,
    pub has_icon: bool,
    pub width: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct UiDevTools {
    pub dock_side: DevToolsDockSide,
    pub width: f64,
    pub height: f64,
    pub tab_id: u64,
    pub target_title: String,
    pub target_url: String,
    pub visible: bool,
    pub device_mode: bool,
    pub device_preset: String,
    pub device_landscape: bool,
}

#[derive(Debug, Serialize)]
pub struct UiExtension {
    pub key: String,
    pub wv2_id: Option<String>,
    pub name: String,
    pub version: String,
    pub description: String,
    pub enabled: bool,
    pub pinned: bool,
    pub allow_in_private: bool,
    pub has_icon: bool,
    pub has_popup: bool,
    pub has_side_panel: bool,
    pub has_options: bool,
    pub badge_text: String,
    pub badge_color: String,
    pub title: String,
    pub source: String,
    pub permissions: Vec<String>,
    pub commands: Vec<UiExtensionCommand>,
    pub action_menu_items: Vec<UiActionMenuItem>,
    pub last_updated_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct UiScreenshotStatus {
    pub seq: u64,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub download_id: Option<u64>,
    pub is_error: bool,
}

#[derive(Debug, Serialize)]
pub struct UiDownload {
    pub id: u64,
    pub url: String,
    pub filename: String,
    pub file_path: String,
    pub mime_type: String,
    pub bytes_received: u64,
    pub total_bytes: Option<u64>,
    pub status: DownloadStatus,
    pub started_at: u64,
    pub completed_at: Option<u64>,
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed_bps: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eta_secs: Option<u64>,
    pub can_resume: bool,
}

#[derive(Debug, Serialize)]
pub struct UiSnapshot {
    pub window_id: u64,
    pub is_private: bool,
    pub is_maximized: bool,
    pub is_fullscreen: bool,
    pub is_focused: bool,
    pub sidebar_hover_expanded: bool,
    pub app_menu_open: bool,
    pub site_info_open: bool,
    pub media_hub_open: bool,
    pub media_count: usize,
    pub media_playing_count: usize,
    pub media_pip_count: usize,
    pub active_tab_has_video: bool,
    pub active_tab_in_pip: bool,
    pub find_bar_open: bool,
    pub screenshot_open: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshot_status: Option<UiScreenshotStatus>,
    pub active_site_permissions_count: usize,
    pub site_permissions_domains: Vec<SitePermissionDomainSummary>,
    pub active_zoom_percent: u16,
    pub can_reopen_closed_tab: bool,
    pub recently_closed_count: usize,
    pub blocked_popup_url: Option<String>,
    pub window_count: usize,
    pub private_window_count: usize,
    pub windows: Vec<UiWindowSummary>,
    pub workspaces: Vec<UiWorkspace>,
    pub active_workspace_id: u64,
    pub active_tab_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_split: Option<UiSplitView>,
    pub active_url: String,
    pub active_title: String,
    pub active_is_internal: bool,
    pub settings: BrowserSettings,
    pub effective_theme: &'static str,
    pub total_tabs: usize,
    pub loaded_tabs: usize,
    pub deferred_tabs: usize,
    pub extensions: Vec<UiExtension>,
    pub active_popup_ext: Option<String>,
    pub active_side_panel: Option<UiSidePanel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_devtools: Option<UiDevTools>,
    pub store_listing_id: Option<String>,
    pub installing_store_ids: Vec<String>,
    pub ext_status: Option<String>,
    pub ext_update_checking: bool,
    pub last_ext_update_check: u64,
    pub downloads: Vec<UiDownload>,
    pub active_downloads: usize,
    pub effective_download_dir: String,
    pub download_status: Option<String>,
    pub awaiting_focus: bool,
    pub auto_unloaded_count: usize,
    pub ram_mb: u64,
    pub process_count: usize,
    pub active_is_bookmarked: bool,
    pub bookmarks: Vec<Bookmark>,
    pub bookmark_folders: Vec<String>,
    pub recent_history: Vec<HistoryEntry>,
    pub history_count: usize,
    pub favicon_cache_count: usize,
    pub data_dir: String,
    pub app_version: String,
    pub build_info: UiBuildInfo,
    pub app_update: UiUpdateState,
    pub webview2_version: String,
    pub settings_status: Option<String>,
    pub newtab_has_custom_wallpaper: bool,
    pub newtab_wallpaper_version: u64,
    pub newtab_status: Option<String>,
    pub import_in_progress: bool,
    pub last_import_report: Option<ImportReport>,
    pub os_registration: OsRegistrationStatus,
    pub site_favicons: HashMap<String, String>,
    pub passwords: Vec<UiPasswordSummary>,
    pub webview2_passwords: Vec<UiWebView2PasswordSummary>,
    pub webview2_never_save_domains: Vec<String>,
    pub autofill_profiles: Vec<AutofillProfile>,
    pub never_save_domains: Vec<String>,
    pub password_status: Option<String>,
    pub active_tab_password_matches: Vec<UiPasswordMatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_password_save: Option<UiPendingPasswordSave>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_password_manager: Option<String>,
    pub adblock: UiAdblockStatus,
    pub active_tab_blocked_count: u64,
    pub active_domain_adblock_whitelisted: bool,
    pub browser_shortcuts: Vec<UiBrowserShortcut>,
}

impl UiSnapshot {
    #[allow(clippy::too_many_arguments)]
    pub fn from_window(
        session: &SessionState,
        places: &PlacesStore,
        passwords: &PasswordStore,
        webview2_passwords: &[UiWebView2PasswordSummary],
        webview2_never_save_domains: &[String],
        password_status: Option<&str>,
        pending_password_save: Option<UiPendingPasswordSave>,
        favicons: &FaviconStore,
        win_id: u64,
        system_dark: bool,
        extensions: &[InstalledExtension],
        ext_has_side_panel: &HashMap<String, bool>,
        ext_action_menus: &HashMap<String, Vec<UiActionMenuItem>>,
        private_wv2_ids: &HashMap<String, String>,
        installing_store_ids: &[String],
        active_popup_ext: Option<&str>,
        active_side_panel: Option<UiSidePanel>,
        active_devtools: Option<UiDevTools>,
        ext_status: Option<&str>,
        ext_update_checking: bool,
        last_ext_update_check: u64,
        downloads: &[DownloadItem],
        effective_download_dir: &str,
        download_status: Option<&str>,
        data_dir: &str,
        webview2_version: &str,
        settings_status: Option<&str>,
        newtab_has_custom_wallpaper: bool,
        newtab_wallpaper_version: u64,
        newtab_status: Option<&str>,
        import_in_progress: bool,
        last_import_report: Option<ImportReport>,
        os_registration: OsRegistrationStatus,
        awaiting_focus: bool,
        is_maximized: bool,
        is_fullscreen: bool,
        is_focused: bool,
        sidebar_hover_expanded: bool,
        app_menu_open: bool,
        site_info_open: bool,
        media_hub_open: bool,
        media_count: usize,
        media_playing_count: usize,
        media_pip_count: usize,
        active_tab_has_video: bool,
        active_tab_in_pip: bool,
        find_bar_open: bool,
        screenshot_open: bool,
        screenshot_status: Option<UiScreenshotStatus>,
        site_permissions: &SitePermissionsStore,
        recently_closed_count: usize,
        blocked_popup_url: Option<&str>,
        auto_unloaded_count: usize,
        resources: ResourceSnapshot,
        tab_ram_map: &HashMap<u64, (u64, bool)>,
        adblock: &AdblockRuntime,
        adblock_updating: bool,
        adblock_status: Option<&str>,
        app_update: UiUpdateState,
    ) -> Option<Self> {
        let win = session.window(win_id)?;
        let now = Instant::now();
        let effective_theme = if win.is_private {
            "dark"
        } else {
            match session.settings.theme {
                ThemePreference::System => {
                    if system_dark {
                        "dark"
                    } else {
                        "light"
                    }
                }
                ThemePreference::Dark => "dark",
                ThemePreference::Light => "light",
            }
        };

        let active_tab = win.active_tab();
        let active_tab_id = active_tab.map(|t| t.id);
        let active_url = active_tab.map(|t| t.url.clone()).unwrap_or_default();
        let active_title = active_tab
            .map(|t| t.display_title())
            .unwrap_or_else(|| "Chromanion".to_string());
        let active_is_internal = active_tab.map(|t| t.is_internal()).unwrap_or(true);
        let active_zoom_percent = active_tab
            .map(|t| session.effective_tab_zoom(t))
            .unwrap_or(session.settings.default_zoom_percent);
        let (total_tabs, loaded_tabs, deferred_tabs) = win.tab_counts();
        let tab_blocked_map = adblock.tab_blocked_counts_snapshot();
        let active_tab_blocked_count = active_tab_id
            .and_then(|tid| tab_blocked_map.get(&tid).copied())
            .unwrap_or(0);
        let active_domain_adblock_whitelisted =
            !active_is_internal && adblock.is_url_whitelisted(&active_url);

        let store_listing_id = if !win.is_private {
            extract_store_listing_id(&active_url)
        } else {
            None
        };

        let workspaces = win
            .workspaces
            .iter()
            .map(|ws| UiWorkspace {
                id: ws.id,
                name: ws.name.clone(),
                icon: ws.icon.clone(),
                color: ws.color.clone(),
                active_tab_id: ws.active_tab_id,
                split_tab_ids: ws
                    .split_view
                    .as_ref()
                    .filter(|sv| {
                        sv.pane_tab_ids.len() >= 2
                            && sv
                                .pane_tab_ids
                                .iter()
                                .all(|&tid| ws.tabs.iter().any(|t| t.id == tid))
                    })
                    .map(|sv| sv.pane_tab_ids.clone())
                    .unwrap_or_default(),
                tab_groups: ws
                    .tab_groups
                    .iter()
                    .map(|g| UiTabGroup {
                        id: g.id,
                        title: g.title.clone(),
                        color: g.color.clone(),
                        collapsed: g.collapsed,
                    })
                    .collect(),
                tabs: ws
                    .tabs
                    .iter()
                    .map(|t| {
                        let favicon_key = if t.is_internal() {
                            None
                        } else {
                            t.favicon_key
                                .as_deref()
                                .filter(|k| favicons.has_key(k, win.is_private))
                                .map(|k| k.to_string())
                                .or_else(|| favicons.lookup_key_for_url(&t.url, win.is_private))
                        };
                        let (ram_mb, ram_shared) = if matches!(
                            t.load_state,
                            TabLoadState::Loaded | TabLoadState::Loading
                        ) {
                            match tab_ram_map.get(&t.id).copied() {
                                Some((mb, shared)) => (Some(mb), shared),
                                None => (None, false),
                            }
                        } else {
                            (None, false)
                        };
                        UiTab {
                            id: t.id,
                            url: t.url.clone(),
                            title: t.display_title(),
                            pinned: t.pinned,
                            group_id: t.group_id,
                            favicon_key,
                            load_state: t.load_state,
                            is_audible: t.is_audible,
                            is_muted: t.is_muted,
                            in_pip: t.in_pip,
                            zoom_percent: t.zoom_percent,
                            auto_unloaded: t.auto_unloaded,
                            sleep_in_secs: win.seconds_until_sleep(&session.settings, t, now),
                            ram_mb,
                            ram_shared,
                            blocked_count: tab_blocked_map.get(&t.id).copied().unwrap_or(0),
                        }
                    })
                    .collect(),
            })
            .collect();

        // In private windows, expose ONLY extensions explicitly allowed in private browsing
        // (defaults to empty, keeping extensions disabled in InPrivate unless opted in).
        let ui_extensions: Vec<UiExtension> = extensions
            .iter()
            .filter(|e| !win.is_private || (e.enabled && e.allow_in_private))
            .map(|e| {
                let effective_wv2_id = if win.is_private {
                    private_wv2_ids.get(&e.key).cloned()
                } else {
                    e.wv2_id.clone()
                };
                let has_side_panel = ext_has_side_panel
                    .get(&e.key)
                    .copied()
                    .unwrap_or_else(|| e.default_side_panel.is_some());
                UiExtension {
                    key: e.key.clone(),
                    wv2_id: effective_wv2_id,
                    name: e.name.clone(),
                    version: e.version.clone(),
                    description: e.description.clone(),
                    enabled: e.enabled,
                    pinned: e.pinned,
                    allow_in_private: e.allow_in_private,
                    has_icon: e.icon_path.is_some(),
                    has_popup: e.effective_popup().is_some(),
                    has_side_panel,
                    has_options: e.options_page.is_some(),
                    badge_text: e.badge_text.clone(),
                    badge_color: e.badge_color.clone(),
                    title: e.display_title().to_string(),
                    source: e.source.clone(),
                    permissions: e.permissions.clone(),
                    commands: e
                        .commands
                        .iter()
                        .map(|c| UiExtensionCommand {
                            name: c.name.clone(),
                            description: c.description.clone(),
                            shortcut: c.effective_shortcut().to_string(),
                            default_shortcut: c.default_shortcut.clone(),
                            is_custom: c.is_custom(),
                        })
                        .collect(),
                    action_menu_items: ext_action_menus
                        .get(&e.key)
                        .cloned()
                        .unwrap_or_default(),
                    last_updated_at: e.last_updated_at,
                }
            })
            .collect();

        // List open windows (normal windows see all windows for switching, and tab moves only show same-mode).
        // Private windows only expose private windows in their switcher so normal titles are never leaked.
        let windows = session
            .windows
            .iter()
            .filter(|w| !win.is_private || w.is_private)
            .map(|w| UiWindowSummary {
                id: w.id,
                is_private: w.is_private,
                is_current: w.id == win.id,
                active_title: w
                    .active_tab()
                    .map(|t| t.display_title())
                    .unwrap_or_else(|| "Chromanion".to_string()),
                tab_count: w.workspaces.iter().map(|ws| ws.tabs.len()).sum(),
            })
            .collect();

        let active_is_bookmarked = !active_is_internal && places.is_bookmarked(&active_url);
        let active_site_permissions_count = if active_is_internal {
            0
        } else {
            site_permissions.active_override_count_for_url(&active_url)
        };
        let site_permissions_domains = if win.is_private {
            Vec::new()
        } else {
            site_permissions.list_domains()
        };

        // Normal windows hide ephemeral private-window downloads; private windows see session downloads.
        let visible_downloads: Vec<&DownloadItem> = downloads
            .iter()
            .filter(|d| win.is_private || !d.is_private)
            .collect();
        let active_downloads = visible_downloads
            .iter()
            .filter(|d| d.status.is_active())
            .count();
        let ui_downloads = visible_downloads
            .into_iter()
            .map(|d| UiDownload {
                id: d.id,
                url: d.url.clone(),
                filename: d.filename.clone(),
                file_path: d.file_path.clone(),
                mime_type: d.mime_type.clone(),
                bytes_received: d.bytes_received,
                total_bytes: d.total_bytes,
                status: d.status,
                started_at: d.started_at,
                completed_at: d.completed_at,
                error: d.error.clone(),
                speed_bps: d.speed_bps,
                eta_secs: d.eta_secs,
                can_resume: d.can_resume,
            })
            .collect();

        let mut ext_chord_owners: HashMap<ShortcutChord, String> = HashMap::new();
        for ext in extensions {
            if !ext.enabled || (win.is_private && !ext.allow_in_private) {
                continue;
            }
            for cmd in &ext.commands {
                if let Some(chord) = parse_shortcut_chord(cmd.effective_shortcut()) {
                    ext_chord_owners
                        .entry(chord)
                        .or_insert_with(|| ext.name.clone());
                }
            }
        }
        let browser_shortcuts =
            build_ui_browser_shortcuts(&session.settings.custom_shortcuts, &ext_chord_owners);

        let recent_history = if win.is_private {
            Vec::new()
        } else {
            places.recent_history(6)
        };
        let default_shortcuts = [
            "https://www.wikipedia.org",
            "https://github.com",
            "https://www.rust-lang.org",
            "https://developer.mozilla.org",
        ];
        let site_favicons = favicons.build_site_map(
            places
                .bookmarks
                .iter()
                .map(|b| b.url.as_str())
                .chain(
                    session
                        .settings
                        .newtab_tiles
                        .iter()
                        .map(|t| t.url.as_str()),
                )
                .chain(recent_history.iter().map(|h| h.url.as_str()))
                .chain(passwords.entries.iter().map(|p| p.url.as_str()))
                .chain(webview2_passwords.iter().map(|p| p.url.as_str()))
                .chain(default_shortcuts.into_iter()),
            win.is_private,
        );

        let active_tab_password_matches = if active_is_internal {
            Vec::new()
        } else {
            passwords.matching_entries_for_url(&active_url)
        };
        let external_password_manager = detect_external_password_manager_name(
            extensions
                .iter()
                .map(|e| (e.key.as_str(), e.name.as_str(), e.enabled)),
        );

        let active_split = win.active_split().map(|sv| {
            let active_pane_index = win.active_split_pane_index().unwrap_or(0);
            let panes_internal: Vec<bool> = sv
                .pane_tab_ids
                .iter()
                .map(|&tid| {
                    win.find_tab(tid)
                        .map(|(_, t)| t.is_internal())
                        .unwrap_or(true)
                })
                .collect();
            UiSplitView {
                layout: sv.layout,
                pane_tab_ids: sv.pane_tab_ids.clone(),
                active_pane_index,
                col_ratio: sv.col_ratio,
                col_ratio_2: sv.col_ratio_2,
                row_ratio: sv.row_ratio,
                panes_internal,
            }
        });

        Some(Self {
            window_id: win.id,
            is_private: win.is_private,
            is_maximized,
            is_fullscreen,
            is_focused,
            sidebar_hover_expanded,
            app_menu_open,
            site_info_open,
            media_hub_open,
            media_count,
            media_playing_count,
            media_pip_count,
            active_tab_has_video,
            active_tab_in_pip,
            find_bar_open,
            screenshot_open,
            screenshot_status,
            active_site_permissions_count,
            site_permissions_domains,
            active_zoom_percent,
            can_reopen_closed_tab: !win.is_private && recently_closed_count > 0,
            recently_closed_count: if win.is_private { 0 } else { recently_closed_count },
            blocked_popup_url: blocked_popup_url.map(|s| s.to_string()),
            window_count: session.windows.len(),
            private_window_count: session.private_window_count(),
            windows,
            workspaces,
            active_workspace_id: win.active_workspace_id,
            active_tab_id,
            active_split,
            active_url,
            active_title,
            active_is_internal,
            settings: session.settings.clone(),
            effective_theme,
            total_tabs,
            loaded_tabs,
            deferred_tabs,
            extensions: ui_extensions,
            active_popup_ext: active_popup_ext.map(|s| s.to_string()),
            active_side_panel,
            active_devtools,
            store_listing_id,
            installing_store_ids: if win.is_private {
                Vec::new()
            } else {
                installing_store_ids.to_vec()
            },
            ext_status: if win.is_private {
                None
            } else {
                ext_status.map(|s| s.to_string())
            },
            ext_update_checking: !win.is_private && ext_update_checking,
            last_ext_update_check: if win.is_private {
                0
            } else {
                last_ext_update_check
            },
            downloads: ui_downloads,
            active_downloads,
            effective_download_dir: effective_download_dir.to_string(),
            download_status: download_status.map(|s| s.to_string()),
            awaiting_focus,
            auto_unloaded_count,
            ram_mb: resources.total_ram_mb,
            process_count: resources.process_count,
            active_is_bookmarked,
            bookmarks: places.bookmarks.clone(),
            bookmark_folders: places.all_folders(),
            recent_history,
            history_count: places.history.len(),
            favicon_cache_count: favicons.cached_origin_count(),
            data_dir: data_dir.to_string(),
            app_version: current_app_version(),
            build_info: current_build_info(),
            app_update,
            webview2_version: webview2_version.to_string(),
            settings_status: settings_status.map(|s| s.to_string()),
            newtab_has_custom_wallpaper: !win.is_private && newtab_has_custom_wallpaper,
            newtab_wallpaper_version: if win.is_private {
                0
            } else {
                newtab_wallpaper_version
            },
            newtab_status: if win.is_private {
                None
            } else {
                newtab_status.map(|s| s.to_string())
            },
            import_in_progress,
            last_import_report: if win.is_private {
                None
            } else {
                last_import_report
            },
            os_registration,
            site_favicons,
            passwords: passwords.ui_summaries(),
            webview2_passwords: webview2_passwords.to_vec(),
            webview2_never_save_domains: webview2_never_save_domains.to_vec(),
            autofill_profiles: passwords.autofill_profiles.clone(),
            never_save_domains: passwords.never_save_domains.clone(),
            password_status: password_status.map(|s| s.to_string()),
            active_tab_password_matches,
            pending_password_save,
            external_password_manager,
            adblock: adblock.ui_status(adblock_updating, adblock_status),
            active_tab_blocked_count,
            active_domain_adblock_whitelisted,
            browser_shortcuts,
        })
    }
}
