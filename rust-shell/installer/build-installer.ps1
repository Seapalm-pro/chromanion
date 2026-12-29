<#
.SYNOPSIS
    Compile Chromanion (release), génère l'installateur Inno Setup, l'archive portable,
    SHA256SUMS.txt, latest.json et (optionnellement) les manifestes Winget.
.DESCRIPTION
    Utilisable aussi bien en local qu'en CI (GitHub Actions).
    Supporte la surcharge de version (-Version), la signature Authenticode optionnelle
    (-SignCertPath / -SignCertPassword) et la génération des manifestes Winget (-GenerateWinget).
#>
[CmdletBinding()]
param(
    [switch]$SkipCargoBuild,
    [switch]$SkipPortable,
    [switch]$GenerateWinget,
    [string]$Version = "",
    [string]$Repo = "Seapalm-pro/chromanion",
    [string]$ReleaseNotesPath = "",
    [string]$SignCertPath = "",
    [string]$SignCertPassword = "",
    [string]$TimestampUrl = "http://timestamp.digicert.com"
)

$ErrorActionPreference = "Stop"

$InstallerDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RustShellDir = Split-Path -Parent $InstallerDir
$CargoToml = Join-Path $RustShellDir "Cargo.toml"
$IssScript = Join-Path $InstallerDir "chromanion.iss"

if (-not (Test-Path $CargoToml)) {
    throw "Cargo.toml introuvable : $CargoToml"
}

if ([string]::IsNullOrWhiteSpace($Version)) {
    $versionMatch = Select-String -Path $CargoToml -Pattern '^\s*version\s*=\s*"([^"]+)"' | Select-Object -First 1
    if (-not $versionMatch) {
        throw "Impossible de lire la version dans $CargoToml"
    }
    $AppVersion = $versionMatch.Matches[0].Groups[1].Value.Trim()
} else {
    $AppVersion = $Version.Trim().TrimStart('v', 'V')
}

# Build numeric 4-part version (a.b.c.d) required by Inno Setup VersionInfoVersion
$coreVer = ($AppVersion -split '[-+]')[0]
$verParts = @($coreVer -split '\.')
while ($verParts.Count -lt 4) { $verParts += "0" }
$AppVersionNumeric = ($verParts[0..3] -join '.')

Write-Host "[chromanion] Version : $AppVersion (numérique : $AppVersionNumeric)" -ForegroundColor Cyan

function Invoke-CodeSign {
    param([string]$TargetPath)
    if ([string]::IsNullOrWhiteSpace($SignCertPath)) { return }
    if (-not (Test-Path $SignCertPath)) {
        throw "Certificat Authenticode introuvable : $SignCertPath"
    }
    $signtool = Get-Command signtool -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -ErrorAction SilentlyContinue
    if (-not $signtool) {
        $kitsRoot = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin"
        if (Test-Path $kitsRoot) {
            $signtool = Get-ChildItem -Path $kitsRoot -Recurse -Filter "signtool.exe" -ErrorAction SilentlyContinue |
                Where-Object { $_.FullName -match '\\x64\\' } |
                Sort-Object FullName -Descending |
                Select-Object -First 1 -ExpandProperty FullName
        }
    }
    if (-not $signtool) {
        throw "signtool.exe introuvable pour la signature Authenticode."
    }
    Write-Host "[chromanion] Signature Authenticode de $(Split-Path -Leaf $TargetPath)..." -ForegroundColor Cyan
    $signArgs = @("sign", "/fd", "SHA256", "/f", $SignCertPath, "/tr", $TimestampUrl, "/td", "SHA256")
    if (-not [string]::IsNullOrWhiteSpace($SignCertPassword)) {
        $signArgs += @("/p", $SignCertPassword)
    }
    $signArgs += $TargetPath
    & $signtool @signArgs
    if ($LASTEXITCODE -ne 0) {
        throw "signtool a échoué (code $LASTEXITCODE) sur $TargetPath"
    }
}

if (-not $SkipCargoBuild) {
    Write-Host "[chromanion] Compilation release (cargo build --release)..." -ForegroundColor Cyan
    Push-Location $RustShellDir
    try {
        $env:CHROMANION_APP_VERSION = $AppVersion
        $env:CHROMANION_UPDATE_REPO = $Repo
        cargo build --release
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release a échoué (code $LASTEXITCODE)"
        }
    } finally {
        Pop-Location
    }
}

$ExePath = Join-Path $RustShellDir "target\release\chromanion-shell.exe"
if (-not (Test-Path $ExePath)) {
    throw "Binaire release introuvable : $ExePath"
}

Invoke-CodeSign -TargetPath $ExePath

$IsccCandidates = @(
    (Get-Command iscc -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -ErrorAction SilentlyContinue),
    (Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6\ISCC.exe"),
    (Join-Path $env:ProgramFiles "Inno Setup 6\ISCC.exe"),
    (Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe")
) | Where-Object { $_ -and (Test-Path $_) }

$Iscc = $IsccCandidates | Select-Object -First 1
if (-not $Iscc) {
    Write-Error @"
Inno Setup 6 (ISCC.exe) n'est pas installé sur cette machine.
Installez-le puis relancez ce script :
    winget install JRSoftware.InnoSetup
"@
    exit 1
}

$DistDir = Join-Path $RustShellDir "dist"
New-Item -ItemType Directory -Force -Path $DistDir | Out-Null

Write-Host "[chromanion] Compilation de l'installateur avec $Iscc..." -ForegroundColor Cyan
& $Iscc "/DAppVersion=$AppVersion" "/DAppVersionNumeric=$AppVersionNumeric" $IssScript
if ($LASTEXITCODE -ne 0) {
    throw "ISCC.exe a échoué (code $LASTEXITCODE)"
}

$InstallerName = "ChromanionSetup-$AppVersion-x64.exe"
$OutputExe = Join-Path $DistDir $InstallerName
if (-not (Test-Path $OutputExe)) {
    throw "Installateur attendu introuvable : $OutputExe"
}

Invoke-CodeSign -TargetPath $OutputExe

$ChecksumTargets = @($OutputExe)

# Archive portable (.zip)
$PortableName = "ChromanionPortable-$AppVersion-x64.zip"
$PortableZip = Join-Path $DistDir $PortableName
if (-not $SkipPortable) {
    $StageDir = Join-Path $DistDir "_portable_stage"
    if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
    New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
    Copy-Item $ExePath (Join-Path $StageDir "chromanion-shell.exe")
    $IcoPath = Join-Path $RustShellDir "assets\chromanion.ico"
    if (Test-Path $IcoPath) {
        Copy-Item $IcoPath (Join-Path $StageDir "chromanion.ico")
    }
    $PortableReadme = @"
Chromanion Portable v$AppVersion (Windows x64)
==============================================
Double-cliquez sur chromanion-shell.exe pour lancer Chromanion.
Vos données sont stockées dans %LOCALAPPDATA%\ChromanionShell
(ou dans un dossier personnalisé via CHROMANION_SHELL_DATA_DIR).

Pour une intégration complète à Windows (navigateur par défaut, .html, .pdf)
et des mises à jour automatiques silencieuses, utilisez plutôt :
  $InstallerName
"@
    Set-Content -Path (Join-Path $StageDir "README-PORTABLE.txt") -Value $PortableReadme -Encoding UTF8
    if (Test-Path $PortableZip) { Remove-Item -Force $PortableZip }
    Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $PortableZip -CompressionLevel Optimal
    Remove-Item -Recurse -Force $StageDir
    $ChecksumTargets += $PortableZip
    Write-Host "[chromanion] Archive portable générée : $PortableZip" -ForegroundColor Green
}

# SHA256SUMS.txt
$SumsLines = @()
$HashByName = @{}
foreach ($file in $ChecksumTargets) {
    $leaf = Split-Path -Leaf $file
    $hash = (Get-FileHash -Path $file -Algorithm SHA256).Hash.ToLowerInvariant()
    $HashByName[$leaf] = $hash
    $SumsLines += "$hash  $leaf"
}
$SumsPath = Join-Path $DistDir "SHA256SUMS.txt"
[System.IO.File]::WriteAllText($SumsPath, ($SumsLines -join "`n") + "`n", (New-Object System.Text.UTF8Encoding($false)))
Write-Host "[chromanion] Empreintes SHA-256 écrites : $SumsPath" -ForegroundColor Green

# latest.json manifest (consommable par le self-updater ou un miroir)
$TagName = "v$AppVersion"
$Notes = ""
if (-not [string]::IsNullOrWhiteSpace($ReleaseNotesPath) -and (Test-Path $ReleaseNotesPath)) {
    $Notes = Get-Content -Path $ReleaseNotesPath -Raw -Encoding UTF8
}
$InstallerItem = Get-Item $OutputExe
$LatestObj = [ordered]@{
    version      = $AppVersion
    tag_name     = $TagName
    published_at = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    release_url  = "https://github.com/$Repo/releases/tag/$TagName"
    notes        = $Notes
    installer    = [ordered]@{
        name   = $InstallerName
        url    = "https://github.com/$Repo/releases/download/$TagName/$InstallerName"
        size   = $InstallerItem.Length
        sha256 = $HashByName[$InstallerName]
    }
}
if (-not $SkipPortable -and (Test-Path $PortableZip)) {
    $PortableItem = Get-Item $PortableZip
    $LatestObj["portable"] = [ordered]@{
        name   = $PortableName
        url    = "https://github.com/$Repo/releases/download/$TagName/$PortableName"
        size   = $PortableItem.Length
        sha256 = $HashByName[$PortableName]
    }
}
$LatestPath = Join-Path $DistDir "latest.json"
$LatestJson = $LatestObj | ConvertTo-Json -Depth 5
[System.IO.File]::WriteAllText($LatestPath, $LatestJson + "`n", (New-Object System.Text.UTF8Encoding($false)))
Write-Host "[chromanion] Manifeste latest.json écrit : $LatestPath" -ForegroundColor Green

if ($GenerateWinget) {
    $WingetScript = Join-Path $InstallerDir "generate-winget-manifests.ps1"
    if (Test-Path $WingetScript) {
        $WingetOutDir = Join-Path $DistDir "winget\Seapalm.Chromanion\$AppVersion"
        & $WingetScript `
            -Version $AppVersion `
            -InstallerUrl "https://github.com/$Repo/releases/download/$TagName/$InstallerName" `
            -InstallerSha256 $HashByName[$InstallerName] `
            -Repo $Repo `
            -OutputDir $WingetOutDir
    }
}

Write-Host "[chromanion] Installateur généré : $OutputExe" -ForegroundColor Green
