<#
.SYNOPSIS
    Compile Chromanion (release) et génère l'installateur Windows Inno Setup.
.DESCRIPTION
    Lit automatiquement la version dans rust-shell\Cargo.toml, compile
    chromanion-shell.exe en mode release puis invoque Inno Setup (ISCC.exe)
    pour produire rust-shell\dist\ChromanionSetup-<version>-x64.exe.
#>
[CmdletBinding()]
param(
    [switch]$SkipCargoBuild
)

$ErrorActionPreference = "Stop"

$InstallerDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RustShellDir = Split-Path -Parent $InstallerDir
$CargoToml = Join-Path $RustShellDir "Cargo.toml"
$IssScript = Join-Path $InstallerDir "chromanion.iss"

if (-not (Test-Path $CargoToml)) {
    throw "Cargo.toml introuvable : $CargoToml"
}

$versionMatch = Select-String -Path $CargoToml -Pattern '^\s*version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $versionMatch) {
    throw "Impossible de lire la version dans $CargoToml"
}
$AppVersion = $versionMatch.Matches[0].Groups[1].Value
Write-Host "[chromanion] Version détectée : $AppVersion" -ForegroundColor Cyan

if (-not $SkipCargoBuild) {
    Write-Host "[chromanion] Compilation release (cargo build --release)..." -ForegroundColor Cyan
    Push-Location $RustShellDir
    try {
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
& $Iscc "/DAppVersion=$AppVersion" $IssScript
if ($LASTEXITCODE -ne 0) {
    throw "ISCC.exe a échoué (code $LASTEXITCODE)"
}

$OutputExe = Join-Path $DistDir "ChromanionSetup-$AppVersion-x64.exe"
Write-Host "[chromanion] Installateur généré : $OutputExe" -ForegroundColor Green
