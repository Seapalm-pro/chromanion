; Chromanion — Installateur Windows (Inno Setup 6)
; Enregistre Chromanion comme navigateur Windows officiel (RegisteredApplications,
; Clients\StartMenuInternet, ProgIDs http/https/.html/.pdf, OpenWithProgids, App Paths)
; et supporte la mise à jour silencieuse avec relance automatique (/SILENT /RELAUNCH).
;
; Compilation :
;   powershell -ExecutionPolicy Bypass -File rust-shell\installer\build-installer.ps1
; ou directement :
;   iscc /DAppVersion=0.1.0 /DAppVersionNumeric=0.1.0.0 rust-shell\installer\chromanion.iss

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

#ifndef AppVersionNumeric
  #define AppVersionNumeric "0.1.0.0"
#endif

#define AppName "Chromanion"
#define AppPublisher "Seapalm"
#define AppPublisherURL "https://github.com/Seapalm-pro/chromanion"
#define AppSupportURL "https://github.com/Seapalm-pro/chromanion/issues"
#define AppUpdatesURL "https://github.com/Seapalm-pro/chromanion/releases"
#define AppExeName "chromanion-shell.exe"
#define AppUserModelId "Chromanion.Browser"
#define AppDescription "Navigateur web léger avec espaces de travail, chargement différé et extensions Chrome."
#define ProgIdHtml "ChromanionHTML"
#define ProgIdUrl "ChromanionURL"
#define ProgIdPdf "ChromanionPDF"

[Setup]
AppId={{8E5F7B4A-2D31-4C9E-B17A-6C4A1F9D8B2E}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppPublisherURL}
AppSupportURL={#AppSupportURL}
AppUpdatesURL={#AppUpdatesURL}
AppComments={#AppDescription}
VersionInfoVersion={#AppVersionNumeric}
VersionInfoCompany={#AppPublisher}
VersionInfoDescription={#AppDescription}
VersionInfoProductName={#AppName}
VersionInfoProductTextVersion={#AppVersion}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Installation par utilisateur par défaut (sans UAC), avec choix administrateur possible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\dist
OutputBaseFilename=ChromanionSetup-{#AppVersion}-x64
SetupIconFile=..\assets\chromanion.ico
UninstallDisplayIcon={app}\{#AppExeName},0
UninstallDisplayName={#AppName}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
CloseApplications=yes
CloseApplicationsFilter={#AppExeName}
RestartApplications=yes

[Languages]
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
french.CreateDesktopIcon=Créer un raccourci sur le Bureau
french.OpenDefaultAppsAfterInstall=Ouvrir les paramètres Windows « Applications par défaut » pour définir Chromanion
french.LaunchAfterInstall=Lancer Chromanion
french.WebView2Missing=Microsoft Edge WebView2 Runtime n'est pas détecté sur cet ordinateur. Chromanion nécessite WebView2 (préinstallé sur Windows 11). Souhaitez-vous continuer l'installation quand même ?
english.CreateDesktopIcon=Create a Desktop shortcut
english.OpenDefaultAppsAfterInstall=Open Windows Default Apps settings to set Chromanion as default
english.LaunchAfterInstall=Launch Chromanion
english.WebView2Missing=Microsoft Edge WebView2 Runtime was not detected on this PC. Chromanion requires WebView2 (preinstalled on Windows 11). Do you want to continue installation anyway?

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\{#AppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\chromanion.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\{#AppExeName}"; AppUserModelID: "{#AppUserModelId}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\{#AppExeName}"; AppUserModelID: "{#AppUserModelId}"; Tasks: desktopicon

[Registry]
; ============================================================================
; 1. ProgIDs (HTML, URL http/https, PDF) — utilise HKA (HKCU ou HKLM selon le mode)
; ============================================================================
Root: HKA; Subkey: "Software\Classes\{#ProgIdHtml}"; ValueType: string; ValueName: ""; ValueData: "Chromanion HTML Document"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\{#ProgIdHtml}"; ValueType: string; ValueName: "FriendlyTypeName"; ValueData: "Chromanion HTML Document"
Root: HKA; Subkey: "Software\Classes\{#ProgIdHtml}"; ValueType: string; ValueName: "AppUserModelId"; ValueData: "{#AppUserModelId}"
Root: HKA; Subkey: "Software\Classes\{#ProgIdHtml}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName},0"
Root: HKA; Subkey: "Software\Classes\{#ProgIdHtml}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" -- ""%1"""

Root: HKA; Subkey: "Software\Classes\{#ProgIdUrl}"; ValueType: string; ValueName: ""; ValueData: "Chromanion URL"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\{#ProgIdUrl}"; ValueType: string; ValueName: "FriendlyTypeName"; ValueData: "Chromanion URL"
Root: HKA; Subkey: "Software\Classes\{#ProgIdUrl}"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\{#ProgIdUrl}"; ValueType: string; ValueName: "AppUserModelId"; ValueData: "{#AppUserModelId}"
Root: HKA; Subkey: "Software\Classes\{#ProgIdUrl}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName},0"
Root: HKA; Subkey: "Software\Classes\{#ProgIdUrl}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" -- ""%1"""

Root: HKA; Subkey: "Software\Classes\{#ProgIdPdf}"; ValueType: string; ValueName: ""; ValueData: "Chromanion PDF Document"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\{#ProgIdPdf}"; ValueType: string; ValueName: "FriendlyTypeName"; ValueData: "Chromanion PDF Document"
Root: HKA; Subkey: "Software\Classes\{#ProgIdPdf}"; ValueType: string; ValueName: "AppUserModelId"; ValueData: "{#AppUserModelId}"
Root: HKA; Subkey: "Software\Classes\{#ProgIdPdf}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName},0"
Root: HKA; Subkey: "Software\Classes\{#ProgIdPdf}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" -- ""%1"""

; ============================================================================
; 2. OpenWithProgids pour .html, .htm, .pdf et formats web courants
; ============================================================================
Root: HKA; Subkey: "Software\Classes\.htm\OpenWithProgids"; ValueType: string; ValueName: "{#ProgIdHtml}"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.html\OpenWithProgids"; ValueType: string; ValueName: "{#ProgIdHtml}"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.shtml\OpenWithProgids"; ValueType: string; ValueName: "{#ProgIdHtml}"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.xhtml\OpenWithProgids"; ValueType: string; ValueName: "{#ProgIdHtml}"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.xht\OpenWithProgids"; ValueType: string; ValueName: "{#ProgIdHtml}"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mht\OpenWithProgids"; ValueType: string; ValueName: "{#ProgIdHtml}"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mhtml\OpenWithProgids"; ValueType: string; ValueName: "{#ProgIdHtml}"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "{#ProgIdPdf}"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.svg\OpenWithProgids"; ValueType: string; ValueName: "{#ProgIdHtml}"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.webp\OpenWithProgids"; ValueType: string; ValueName: "{#ProgIdHtml}"; ValueData: ""; Flags: uninsdeletevalue

; ============================================================================
; 3. Applications\chromanion-shell.exe & App Paths
; ============================================================================
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "{#AppName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName},0"
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" -- ""%1"""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}\SupportedTypes"; ValueType: string; ValueName: ".htm"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}\SupportedTypes"; ValueType: string; ValueName: ".html"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}\SupportedTypes"; ValueType: string; ValueName: ".shtml"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}\SupportedTypes"; ValueType: string; ValueName: ".xhtml"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}\SupportedTypes"; ValueType: string; ValueName: ".xht"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}\SupportedTypes"; ValueType: string; ValueName: ".mht"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}\SupportedTypes"; ValueType: string; ValueName: ".mhtml"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}\SupportedTypes"; ValueType: string; ValueName: ".pdf"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}\SupportedTypes"; ValueType: string; ValueName: ".svg"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}\SupportedTypes"; ValueType: string; ValueName: ".webp"; ValueData: ""

Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#AppExeName}"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#AppExeName}"; ValueType: string; ValueName: "Path"; ValueData: "{app}"

; ============================================================================
; 4. Clients\StartMenuInternet\Chromanion & Capabilities + RegisteredApplications
; ============================================================================
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}"; ValueType: string; ValueName: ""; ValueData: "{#AppName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName},0"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"""
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\InstallInfo"; ValueType: string; ValueName: "ReinstallCommand"; ValueData: """{app}\{#AppExeName}"" --register-os"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\InstallInfo"; ValueType: string; ValueName: "ShowIconsCommand"; ValueData: """{app}\{#AppExeName}"" --register-os"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\InstallInfo"; ValueType: string; ValueName: "HideIconsCommand"; ValueData: """{app}\{#AppExeName}"" --unregister-os"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\InstallInfo"; ValueType: dword; ValueName: "IconsVisible"; ValueData: 1

Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#AppName}"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "{#AppDescription}"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: "{app}\{#AppExeName},0"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities\Startmenu"; ValueType: string; ValueName: "StartMenuInternet"; ValueData: "{#AppName}"

Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities\URLAssociations"; ValueType: string; ValueName: "http"; ValueData: "{#ProgIdUrl}"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities\URLAssociations"; ValueType: string; ValueName: "https"; ValueData: "{#ProgIdUrl}"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities\URLAssociations"; ValueType: string; ValueName: "ftp"; ValueData: "{#ProgIdUrl}"

Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".htm"; ValueData: "{#ProgIdHtml}"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".html"; ValueData: "{#ProgIdHtml}"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".shtml"; ValueData: "{#ProgIdHtml}"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".xhtml"; ValueData: "{#ProgIdHtml}"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".xht"; ValueData: "{#ProgIdHtml}"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mht"; ValueData: "{#ProgIdHtml}"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mhtml"; ValueData: "{#ProgIdHtml}"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "{#ProgIdPdf}"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".svg"; ValueData: "{#ProgIdHtml}"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".webp"; ValueData: "{#ProgIdHtml}"

Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#AppName}"; ValueData: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities"; Flags: uninsdeletevalue

[Run]
; Lancement interactif (hors mode silencieux)
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchAfterInstall}"; Flags: nowait postinstall skipifsilent
; Relance automatique lors d'une mise à jour silencieuse déclenchée par Chromanion (/SILENT /RELAUNCH)
Filename: "{app}\{#AppExeName}"; Flags: nowait postinstall; Check: ShouldRelaunchAfterSilentUpdate
Filename: "explorer.exe"; Parameters: "ms-settings:defaultapps?registeredAppUser={#AppName}"; Description: "{cm:OpenDefaultAppsAfterInstall}"; Flags: nowait postinstall skipifsilent unchecked; Check: not IsAdminInstallMode
Filename: "explorer.exe"; Parameters: "ms-settings:defaultapps?registeredAppMachine={#AppName}"; Description: "{cm:OpenDefaultAppsAfterInstall}"; Flags: nowait postinstall skipifsilent unchecked; Check: IsAdminInstallMode

[Code]
function HasCmdLineParam(const Param: String): Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
  begin
    if CompareText(ParamStr(I), Param) = 0 then
    begin
      Result := True;
      Exit;
    end;
  end;
end;

function ShouldRelaunchAfterSilentUpdate(): Boolean;
begin
  Result := WizardSilent and HasCmdLineParam('/RELAUNCH');
end;

function IsWebView2Installed(): Boolean;
var
  Ver: String;
begin
  Result :=
    RegQueryStringValue(HKLM64, 'SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Ver) or
    RegQueryStringValue(HKLM32, 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Ver) or
    RegQueryStringValue(HKCU, 'Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Ver);
end;

function InitializeSetup(): Boolean;
begin
  Result := True;
  if not WizardSilent and not IsWebView2Installed() then
  begin
    if MsgBox(ExpandConstant('{cm:WebView2Missing}'), mbConfirmation, MB_YESNO) = IDNO then
      Result := False;
  end;
end;
