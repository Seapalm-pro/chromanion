<#
.SYNOPSIS
    Génère les 4 manifestes Winget (schéma 1.9.0) pour Seapalm.Chromanion.
.DESCRIPTION
    Produit les fichiers conformes au dépôt microsoft/winget-pkgs :
      - Seapalm.Chromanion.yaml
      - Seapalm.Chromanion.installer.yaml
      - Seapalm.Chromanion.locale.en-US.yaml
      - Seapalm.Chromanion.locale.fr-FR.yaml
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Version,

    [Parameter(Mandatory = $true)]
    [string]$InstallerUrl,

    [Parameter(Mandatory = $true)]
    [string]$InstallerSha256,

    [string]$PackageIdentifier = "Seapalm.Chromanion",
    [string]$Repo = "Seapalm-pro/chromanion",
    [string]$ReleaseDate = "",
    [string]$OutputDir = ""
)

$ErrorActionPreference = "Stop"

$CleanVersion = $Version.Trim().TrimStart('v', 'V')
$ShaUpper = $InstallerSha256.Trim().ToUpperInvariant()
if ($ShaUpper -notmatch '^[0-9A-F]{64}$') {
    throw "InstallerSha256 invalide (64 caractères hexadécimaux attendus) : $InstallerSha256"
}

if ([string]::IsNullOrWhiteSpace($ReleaseDate)) {
    $ReleaseDate = (Get-Date).ToUniversalTime().ToString("yyyy-MM-dd")
}

if ([string]::IsNullOrWhiteSpace($OutputDir)) {
    $InstallerDir = Split-Path -Parent $MyInvocation.MyCommand.Path
    $OutputDir = Join-Path $InstallerDir "winget\$PackageIdentifier\$CleanVersion"
}

New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null

$Utf8NoBom = New-Object System.Text.UTF8Encoding($false)
$ReleaseTag = "v$CleanVersion"
$ReleaseNotesUrl = "https://github.com/$Repo/releases/tag/$ReleaseTag"
$RepoUrl = "https://github.com/$Repo"
$ProductCode = "{8E5F7B4A-2D31-4C9E-B17A-6C4A1F9D8B2E}_is1"

# 1. Version manifest
$VersionYaml = @"
# Created using Chromanion release pipeline
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.version.1.9.0.schema.json

PackageIdentifier: $PackageIdentifier
PackageVersion: $CleanVersion
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.9.0
"@

# 2. Installer manifest (dual scope: user + machine via Inno Setup PrivilegesRequiredOverridesAllowed)
$InstallerYaml = @"
# Created using Chromanion release pipeline
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.installer.1.9.0.schema.json

PackageIdentifier: $PackageIdentifier
PackageVersion: $CleanVersion
Platform:
- Windows.Desktop
MinimumOSVersion: 10.0.19041.0
InstallerType: inno
UpgradeBehavior: install
Protocols:
- http
- https
FileExtensions:
- htm
- html
- mht
- mhtml
- pdf
- shtml
- svg
- webp
- xhtml
AppsAndFeaturesEntries:
- DisplayName: Chromanion
  Publisher: Seapalm
  DisplayVersion: $CleanVersion
  ProductCode: '$ProductCode'
  InstallerType: inno
ReleaseDate: $ReleaseDate
Installers:
- Architecture: x64
  Scope: user
  InstallerUrl: $InstallerUrl
  InstallerSha256: $ShaUpper
  InstallerSwitches:
    Silent: /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER
    SilentWithProgress: /SILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER
- Architecture: x64
  Scope: machine
  InstallerUrl: $InstallerUrl
  InstallerSha256: $ShaUpper
  InstallerSwitches:
    Silent: /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /ALLUSERS
    SilentWithProgress: /SILENT /SUPPRESSMSGBOXES /NORESTART /ALLUSERS
ManifestType: installer
ManifestVersion: 1.9.0
"@

# 3. Default locale (en-US)
$LocaleEnYaml = @"
# Created using Chromanion release pipeline
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.defaultLocale.1.9.0.schema.json

PackageIdentifier: $PackageIdentifier
PackageVersion: $CleanVersion
PackageLocale: en-US
Publisher: Seapalm
PublisherUrl: $RepoUrl
PublisherSupportUrl: $RepoUrl/issues
Author: Seapalm
PackageName: Chromanion
PackageUrl: $RepoUrl
License: MIT
ShortDescription: Lightweight Windows browser with workspaces, strict deferred tab loading, built-in Rust adblocker, and Chrome MV3 extension support.
Description: |-
  Chromanion is a lightweight Windows web browser built with Rust, tao, wry, and system WebView2.
  It features shared-session workspaces, strict deferred loading (zero RAM and zero requests for inactive tabs),
  automatic memory saver, built-in Rust ad & tracker blocking, split view, and native Chrome MV3 extension support.
Moniker: chromanion
Tags:
- browser
- web-browser
- lightweight
- rust
- webview2
- workspaces
- adblocker
ReleaseNotesUrl: $ReleaseNotesUrl
ManifestType: defaultLocale
ManifestVersion: 1.9.0
"@

# 4. French locale (fr-FR)
$LocaleFrYaml = @"
# Created using Chromanion release pipeline
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.locale.1.9.0.schema.json

PackageIdentifier: $PackageIdentifier
PackageVersion: $CleanVersion
PackageLocale: fr-FR
Publisher: Seapalm
PublisherUrl: $RepoUrl
PublisherSupportUrl: $RepoUrl/issues
Author: Seapalm
PackageName: Chromanion
PackageUrl: $RepoUrl
License: MIT
ShortDescription: Navigateur Windows léger avec espaces de travail, chargement différé strict, bloqueur de pubs natif en Rust et extensions Chrome MV3.
Description: |-
  Chromanion est un navigateur web Windows léger développé en Rust (tao + wry / WebView2 système).
  Il propose des espaces de travail à session partagée, un chargement différé strict des onglets inactifs,
  un économiseur de mémoire automatique, un bloqueur de publicités natif en Rust, la vue scindée et un pont d'extensions Chrome MV3.
Tags:
- navigateur
- web
- leger
- rust
- webview2
- espaces
- bloqueur-de-pub
ReleaseNotesUrl: $ReleaseNotesUrl
ManifestType: locale
ManifestVersion: 1.9.0
"@

[System.IO.File]::WriteAllText((Join-Path $OutputDir "$PackageIdentifier.yaml"), $VersionYaml + "`n", $Utf8NoBom)
[System.IO.File]::WriteAllText((Join-Path $OutputDir "$PackageIdentifier.installer.yaml"), $InstallerYaml + "`n", $Utf8NoBom)
[System.IO.File]::WriteAllText((Join-Path $OutputDir "$PackageIdentifier.locale.en-US.yaml"), $LocaleEnYaml + "`n", $Utf8NoBom)
[System.IO.File]::WriteAllText((Join-Path $OutputDir "$PackageIdentifier.locale.fr-FR.yaml"), $LocaleFrYaml + "`n", $Utf8NoBom)

Write-Host "[chromanion] Manifestes Winget générés dans : $OutputDir" -ForegroundColor Green
