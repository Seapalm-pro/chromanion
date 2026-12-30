//! Exhaustive `FromUi` IPC dispatcher routing commands to domain-focused handlers.

mod content_and_shortcuts;
mod ui_places_downloads_passwords;
mod ui_settings_privacy;
mod ui_tabs_windows;
mod ui_tools_extensions;

use super::*;

impl BrowserRuntime {
    pub(crate) fn handle_ui_command(
        &mut self,
        win_id: u64,
        cmd: FromUi,
        elwt: &EventLoopWindowTarget<UserEvent>,
    ) -> bool {
        if !self.windows.contains_key(&win_id) {
            return false;
        }
        match cmd {
            cmd @ (FromUi::Ready
            | FromUi::Navigate { .. }
            | FromUi::Back
            | FromUi::Forward
            | FromUi::Reload
            | FromUi::HardReload
            | FromUi::ReloadTab { .. }
            | FromUi::GoHome { .. }
            | FromUi::NewTab { .. }
            | FromUi::ActivateTab { .. }
            | FromUi::CloseTab { .. }
            | FromUi::DuplicateTab { .. }
            | FromUi::ToggleMuteTab { .. }
            | FromUi::CloseOtherTabs { .. }
            | FromUi::CloseTabsToRight { .. }
            | FromUi::ReopenClosedTab
            | FromUi::ZoomIn
            | FromUi::ZoomOut
            | FromUi::ZoomReset
            | FromUi::ToggleFullscreen
            | FromUi::PrintPage
            | FromUi::CreateTabGroup { .. }
            | FromUi::UpdateTabGroup { .. }
            | FromUi::ToggleTabGroupCollapsed { .. }
            | FromUi::AddTabToGroup { .. }
            | FromUi::RemoveTabFromGroup { .. }
            | FromUi::UngroupTabGroup { .. }
            | FromUi::CloseTabGroup { .. }
            | FromUi::UnloadTabGroup { .. }
            | FromUi::NewTabInGroup { .. }
            | FromUi::ForceCloseWindow
            | FromUi::UnloadTab { .. }
            | FromUi::UnloadOtherTabs
            | FromUi::TogglePinTab { .. }
            | FromUi::ReorderTab { .. }
            | FromUi::MoveTabToWorkspace { .. }
            | FromUi::MoveTabToWindow { .. }
            | FromUi::MoveTabToNewWindow { .. }
            | FromUi::TabDragStart { .. }
            | FromUi::TabDragMove { .. }
            | FromUi::TabDragTargetHint { .. }
            | FromUi::TabDragEnd { .. }
            | FromUi::OpenUrlInPrivate { .. }
            | FromUi::NewWindow { .. }
            | FromUi::CloseWindow
            | FromUi::MinimizeWindow
            | FromUi::ToggleMaximizeWindow
            | FromUi::StartWindowDrag
            | FromUi::StartWindowResize { .. }
            | FromUi::OpenWindowSystemMenu
            | FromUi::FocusWindow { .. }
            | FromUi::SwitchWorkspace { .. }
            | FromUi::CreateWorkspace { .. }
            | FromUi::UpdateWorkspace { .. }
            | FromUi::DeleteWorkspace { .. }
            | FromUi::NextTab
            | FromUi::PrevTab
            | FromUi::ActivateTabIndex { .. }
            | FromUi::MoveActiveTab { .. }
            | FromUi::ToggleSplitView
            | FromUi::SetSplitLayout { .. }
            | FromUi::SplitWithTab { .. }
            | FromUi::SplitWithNewTab { .. }
            | FromUi::DropTabInSplit { .. }
            | FromUi::ReplaceSplitPane { .. }
            | FromUi::DetachSplitPane { .. }
            | FromUi::SetSplitDropOverlay { .. }
            | FromUi::CloseSplitView { .. }
            | FromUi::SwapSplitPanes { .. }
            | FromUi::ResizeSplitView { .. }
            | FromUi::FocusSplitPane { .. }
            | FromUi::NavigatePane { .. }) => {
                self.handle_ui_tabs_windows(win_id, cmd, elwt)
            }
            cmd @ (FromUi::SetLayout { .. }
            | FromUi::SetWorkspaceDisplay { .. }
            | FromUi::ToggleSidebarCollapsed
            | FromUi::SetTheme { .. }
            | FromUi::SetStartup { .. }
            | FromUi::SetMemorySaver { .. }
            | FromUi::SetSearchEngine { .. }
            | FromUi::SetUiDensity { .. }
            | FromUi::SetAccentMode { .. }
            | FromUi::SetDefaultZoom { .. }
            | FromUi::SetNewTabPrefs { .. }
            | FromUi::SetNewTabCustomization { .. }
            | FromUi::SetNewTabWallpaperImage { .. }
            | FromUi::RemoveNewTabWallpaperImage
            | FromUi::AddNewTabTile { .. }
            | FromUi::UpdateNewTabTile { .. }
            | FromUi::RemoveNewTabTile { .. }
            | FromUi::ReorderNewTabTile { .. }
            | FromUi::ImportBookmarksToNewTabTiles
            | FromUi::RefreshNewTabTileFavicons { .. }
            | FromUi::ResetNewTabTiles
            | FromUi::ResetNewTabCustomization
            | FromUi::SetStartupUrls { .. }
            | FromUi::SetNewTabPosition { .. }
            | FromUi::AddMemoryExcludedDomain { .. }
            | FromUi::RemoveMemoryExcludedDomain { .. }
            | FromUi::SetAdblockSettings { .. }
            | FromUi::ToggleAdblockForDomain { .. }
            | FromUi::AddAdblockWhitelistDomain { .. }
            | FromUi::RemoveAdblockWhitelistDomain { .. }
            | FromUi::UpdateAdblockLists
            | FromUi::SetPrivacySettings { .. }
            | FromUi::SetToolbarPrefs { .. }
            | FromUi::SetTabBehaviorPrefs { .. }
            | FromUi::SetAutocompletePrefs { .. }
            | FromUi::AddSearchKeyword { .. }
            | FromUi::RemoveSearchKeyword { .. }
            | FromUi::ResetSearchKeywords
            | FromUi::ExportBookmarksHtml
            | FromUi::ImportBookmarksHtml { .. }
            | FromUi::ScanBrowserProfiles
            | FromUi::ImportFromBrowser { .. }
            | FromUi::ExportSettingsJson
            | FromUi::ImportSettingsJson { .. }
            | FromUi::OpenDefaultAppsSettings
            | FromUi::RegisterOsAssociations
            | FromUi::UnregisterOsAssociations
            | FromUi::ClearBrowsingData { .. }
            | FromUi::OpenDataDir
            | FromUi::ResetSettings
            | FromUi::OpenSettings { .. }
            | FromUi::OpenClearBrowsingData
            | FromUi::SetDownloadDir { .. }
            | FromUi::SetDownloadAskSaveAs { .. }
            | FromUi::SetBrowserShortcut { .. }
            | FromUi::ResetBrowserShortcut { .. }
            | FromUi::ResetAllBrowserShortcuts
            | FromUi::CheckAppUpdates
            | FromUi::DownloadAppUpdate
            | FromUi::InstallAppUpdate
            | FromUi::SetAppUpdatePrefs { .. }
            | FromUi::OpenReleaseNotes
            | FromUi::OpenAbout) => {
                self.handle_ui_settings_privacy(win_id, cmd)
            }
            cmd @ (FromUi::OpenBookmarks
            | FromUi::OpenHistory
            | FromUi::SetShowBookmarksBar { .. }
            | FromUi::AddBookmark { .. }
            | FromUi::UpdateBookmark { .. }
            | FromUi::RemoveBookmark { .. }
            | FromUi::RemoveBookmarkByUrl { .. }
            | FromUi::CreateBookmarkFolder { .. }
            | FromUi::RenameBookmarkFolder { .. }
            | FromUi::DeleteBookmarkFolder { .. }
            | FromUi::MoveBookmark { .. }
            | FromUi::MoveBookmarksToFolder { .. }
            | FromUi::RemoveBookmarks { .. }
            | FromUi::RestoreBookmarks { .. }
            | FromUi::OpenBookmarksBatch { .. }
            | FromUi::QueryAutocomplete { .. }
            | FromUi::QueryHistory { .. }
            | FromUi::DeleteHistoryEntry { .. }
            | FromUi::ClearHistory { .. }
            | FromUi::OpenDownloads
            | FromUi::PauseDownload { .. }
            | FromUi::ResumeDownload { .. }
            | FromUi::RetryDownload { .. }
            | FromUi::CancelDownload { .. }
            | FromUi::OpenDownloadFile { .. }
            | FromUi::RevealDownloadInFolder { .. }
            | FromUi::RemoveDownload { .. }
            | FromUi::ClearFinishedDownloads
            | FromUi::OpenDownloadsFolder
            | FromUi::OpenPasswords { .. }
            | FromUi::AddPassword { .. }
            | FromUi::UpdatePassword { .. }
            | FromUi::DeletePassword { .. }
            | FromUi::RevealPassword { .. }
            | FromUi::RevealWebView2Password { .. }
            | FromUi::RefreshWebView2Passwords
            | FromUi::ImportWebView2Passwords { .. }
            | FromUi::ExportPasswordsCsv { .. }
            | FromUi::ImportPasswordsCsv { .. }
            | FromUi::GeneratePassword { .. }
            | FromUi::AddAutofillProfile { .. }
            | FromUi::UpdateAutofillProfile { .. }
            | FromUi::DeleteAutofillProfile { .. }
            | FromUi::AddNeverSaveDomain { .. }
            | FromUi::RemoveNeverSaveDomain { .. }
            | FromUi::AutofillActiveTab { .. }
            | FromUi::AutofillProfileActiveTab { .. }
            | FromUi::SavePendingPassword { .. }
            | FromUi::DismissPendingPassword { .. }) => {
                self.handle_ui_places_downloads_passwords(win_id, cmd)
            }
            cmd @ (FromUi::OpenDevTools { .. }
            | FromUi::CloseDevTools
            | FromUi::SetDevToolsDock { .. }
            | FromUi::UndockDevTools
            | FromUi::ResizeDevTools { .. }
            | FromUi::DevToolsStartPicker
            | FromUi::DevToolsToggleDevice
            | FromUi::DevToolsSetDevice { .. }
            | FromUi::ViewPageSource
            | FromUi::OpenTabSearch
            | FromUi::OpenCommandPalette { .. }
            | FromUi::ShowTabHoverPreview { .. }
            | FromUi::HideTabHoverPreview
            | FromUi::SetSidebarHoverExpanded { .. }
            | FromUi::SetTabComfortPrefs { .. }
            | FromUi::AllowBlockedPopup
            | FromUi::AllowBlockedPopupForDomain
            | FromUi::ToggleSiteInfo { .. }
            | FromUi::OpenFindBar
            | FromUi::CloseFindBar
            | FromUi::FindBarReady
            | FromUi::FindInPageQuery { .. }
            | FromUi::FindInPageNext
            | FromUi::FindInPagePrev
            | FromUi::OpenScreenshotTool { .. }
            | FromUi::CloseScreenshotTool
            | FromUi::ScreenshotOverlayReady
            | FromUi::RequestFullPageScreenshotPreview
            | FromUi::ExecuteScreenshot { .. }
            | FromUi::ToggleMediaHub { .. }
            | FromUi::CloseMediaHub { .. }
            | FromUi::MediaHubReady
            | FromUi::ResizeMediaHub { .. }
            | FromUi::MediaControl { .. }
            | FromUi::TogglePip { .. }
            | FromUi::FocusMediaTab { .. }
            | FromUi::PauseAllMedia
            | FromUi::InternalFindResult { .. }
            | FromUi::CloseSiteInfo { .. }
            | FromUi::SiteInfoReady
            | FromUi::ResizeSiteInfo { .. }
            | FromUi::RefreshSiteInfo
            | FromUi::SetSitePermission { .. }
            | FromUi::ClearSitePermissions { .. }
            | FromUi::ClearAllSitePermissions
            | FromUi::DeleteSiteCookie { .. }
            | FromUi::ClearSiteCookies
            | FromUi::ToggleAppMenu
            | FromUi::CloseAppMenu { .. }
            | FromUi::AppMenuReady
            | FromUi::ResizeAppMenu { .. }
            | FromUi::SetOverlayOpen { .. }
            | FromUi::ExtOpenPopup
            | FromUi::ExtAutofillLogin
            | FromUi::InstallExtensionStore { .. }
            | FromUi::InstallExtensionLocal { .. }
            | FromUi::ToggleExtension { .. }
            | FromUi::SetExtensionPinned { .. }
            | FromUi::SetExtensionAllowInPrivate { .. }
            | FromUi::SetExtensionCommandShortcut { .. }
            | FromUi::ResetExtensionCommandShortcut { .. }
            | FromUi::SetShortcutCapture { .. }
            | FromUi::RemoveExtension { .. }
            | FromUi::ClickExtensionAction { .. }
            | FromUi::OpenExtensionSidePanel { .. }
            | FromUi::CloseSidePanel
            | FromUi::ResizeSidePanel { .. }
            | FromUi::OpenExtensionOptions { .. }
            | FromUi::CloseExtensionPopup
            | FromUi::CheckExtensionUpdates
            | FromUi::SetAutoUpdateExtensions { .. }
            | FromUi::TriggerExtensionActionContextMenu { .. }
            | FromUi::OpenTaskManager
            | FromUi::RefreshTaskManager
            | FromUi::EndTask { .. }
            | FromUi::OpenQuickPeek { .. }
            | FromUi::CloseQuickPeek
            | FromUi::QuickPeekBack
            | FromUi::QuickPeekForward
            | FromUi::QuickPeekReload
            | FromUi::PromoteQuickPeekToTab { .. }
            | FromUi::PromoteQuickPeekToSplit) => {
                self.handle_ui_tools_extensions(win_id, cmd, elwt)
            }
        }
    }
}
