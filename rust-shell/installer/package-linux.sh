#!/usr/bin/env bash
set -euo pipefail

# Packages Chromanion Windows x64 artifacts on Linux CI runners:
#   - ChromanionPortable-<version>-x64.zip
#   - SHA256SUMS.txt
#   - latest.json
#   - Winget manifests (Seapalm.Chromanion, schema 1.9.0) + winget-manifests-<version>.zip
#
# Expects:
#   rust-shell/target/release/chromanion-shell.exe
#   rust-shell/dist/ChromanionSetup-<version>-x64.exe

VERSION="${1:?Usage: package-linux.sh <version> <repo> [release_notes_path]}"
REPO="${2:-Seapalm-pro/chromanion}"
RELEASE_NOTES_PATH="${3:-}"

CLEAN_VERSION="${VERSION#v}"
CLEAN_VERSION="${CLEAN_VERSION#V}"
TAG="v${CLEAN_VERSION}"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RUST_SHELL_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
DIST_DIR="${RUST_SHELL_DIR}/dist"
EXE_PATH="${RUST_SHELL_DIR}/target/release/chromanion-shell.exe"
INSTALLER_NAME="ChromanionSetup-${CLEAN_VERSION}-x64.exe"
INSTALLER_PATH="${DIST_DIR}/${INSTALLER_NAME}"
PORTABLE_NAME="ChromanionPortable-${CLEAN_VERSION}-x64.zip"
PORTABLE_PATH="${DIST_DIR}/${PORTABLE_NAME}"

if [[ ! -f "${EXE_PATH}" ]]; then
  echo "ERROR: release binary not found at ${EXE_PATH}" >&2
  exit 1
fi
if [[ ! -f "${INSTALLER_PATH}" ]]; then
  echo "ERROR: Inno Setup installer not found at ${INSTALLER_PATH}" >&2
  exit 1
fi

mkdir -p "${DIST_DIR}"

# 1. Portable ZIP
STAGE_DIR="${DIST_DIR}/_portable_stage"
rm -rf "${STAGE_DIR}" "${PORTABLE_PATH}"
mkdir -p "${STAGE_DIR}"
cp "${EXE_PATH}" "${STAGE_DIR}/chromanion-shell.exe"
if [[ -f "${RUST_SHELL_DIR}/assets/chromanion.ico" ]]; then
  cp "${RUST_SHELL_DIR}/assets/chromanion.ico" "${STAGE_DIR}/chromanion.ico"
fi
cat > "${STAGE_DIR}/README-PORTABLE.txt" <<EOF
Chromanion Portable v${CLEAN_VERSION} (Windows x64)
==============================================
Double-cliquez sur chromanion-shell.exe pour lancer Chromanion.
Vos données sont stockées dans %LOCALAPPDATA%\ChromanionShell
(ou dans un dossier personnalisé via CHROMANION_SHELL_DATA_DIR).

Pour une intégration complète à Windows (navigateur par défaut, .html, .pdf)
et des mises à jour automatiques silencieuses, utilisez plutôt :
  ${INSTALLER_NAME}
EOF

if command -v zip >/dev/null 2>&1; then
  (cd "${STAGE_DIR}" && zip -q -9 "${PORTABLE_PATH}" ./*)
else
  python3 - "${STAGE_DIR}" "${PORTABLE_PATH}" <<'PY'
import os, sys, zipfile
src, dst = sys.argv[1], sys.argv[2]
with zipfile.ZipFile(dst, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
    for root, _, files in os.walk(src):
        for f in sorted(files):
            full = os.path.join(root, f)
            zf.write(full, os.path.relpath(full, src))
PY
fi
rm -rf "${STAGE_DIR}"

# 2. SHA256SUMS.txt
INSTALLER_SHA="$(sha256sum "${INSTALLER_PATH}" | awk '{print tolower($1)}')"
PORTABLE_SHA="$(sha256sum "${PORTABLE_PATH}" | awk '{print tolower($1)}')"
INSTALLER_SIZE="$(stat -c%s "${INSTALLER_PATH}")"
PORTABLE_SIZE="$(stat -c%s "${PORTABLE_PATH}")"

cat > "${DIST_DIR}/SHA256SUMS.txt" <<EOF
${INSTALLER_SHA}  ${INSTALLER_NAME}
${PORTABLE_SHA}  ${PORTABLE_NAME}
EOF

# 3. latest.json
PUBLISHED_AT="$(date -u +"%Y-%m-%dT%H:%M:%SZ")"
RELEASE_DATE="$(date -u +"%Y-%m-%d")"
INSTALLER_URL="https://github.com/${REPO}/releases/download/${TAG}/${INSTALLER_NAME}"
PORTABLE_URL="https://github.com/${REPO}/releases/download/${TAG}/${PORTABLE_NAME}"
RELEASE_URL="https://github.com/${REPO}/releases/tag/${TAG}"

python3 - "${DIST_DIR}/latest.json" "${CLEAN_VERSION}" "${TAG}" "${PUBLISHED_AT}" "${RELEASE_URL}" "${RELEASE_NOTES_PATH}" "${INSTALLER_NAME}" "${INSTALLER_URL}" "${INSTALLER_SIZE}" "${INSTALLER_SHA}" "${PORTABLE_NAME}" "${PORTABLE_URL}" "${PORTABLE_SIZE}" "${PORTABLE_SHA}" <<'PY'
import json, os, sys
(
    out_path, version, tag, published_at, release_url, notes_path,
    inst_name, inst_url, inst_size, inst_sha,
    port_name, port_url, port_size, port_sha
) = sys.argv[1:15]
notes = ""
if notes_path and os.path.isfile(notes_path):
    with open(notes_path, "r", encoding="utf-8") as f:
        notes = f.read()
obj = {
    "version": version,
    "tag_name": tag,
    "published_at": published_at,
    "release_url": release_url,
    "notes": notes,
    "installer": {
        "name": inst_name,
        "url": inst_url,
        "size": int(inst_size),
        "sha256": inst_sha,
    },
    "portable": {
        "name": port_name,
        "url": port_url,
        "size": int(port_size),
        "sha256": port_sha,
    },
}
with open(out_path, "w", encoding="utf-8", newline="\n") as f:
    json.dump(obj, f, ensure_ascii=False, indent=2)
    f.write("\n")
PY

# 4. Winget manifests (schema 1.9.0) + zip
PKG_ID="Seapalm.Chromanion"
SHA_UPPER="$(echo "${INSTALLER_SHA}" | tr '[:lower:]' '[:upper:]')"
WINGET_DIR="${DIST_DIR}/winget/${PKG_ID}/${CLEAN_VERSION}"
WINGET_ZIP="${DIST_DIR}/winget-manifests-${CLEAN_VERSION}.zip"
rm -rf "${WINGET_DIR}" "${WINGET_ZIP}"
mkdir -p "${WINGET_DIR}"

cat > "${WINGET_DIR}/${PKG_ID}.yaml" <<EOF
# Created using Chromanion release pipeline
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.version.1.9.0.schema.json

PackageIdentifier: ${PKG_ID}
PackageVersion: ${CLEAN_VERSION}
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.9.0
EOF

cat > "${WINGET_DIR}/${PKG_ID}.installer.yaml" <<EOF
# Created using Chromanion release pipeline
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.installer.1.9.0.schema.json

PackageIdentifier: ${PKG_ID}
PackageVersion: ${CLEAN_VERSION}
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
  DisplayVersion: ${CLEAN_VERSION}
  ProductCode: '{8E5F7B4A-2D31-4C9E-B17A-6C4A1F9D8B2E}_is1'
  InstallerType: inno
ReleaseDate: ${RELEASE_DATE}
Installers:
- Architecture: x64
  Scope: user
  InstallerUrl: ${INSTALLER_URL}
  InstallerSha256: ${SHA_UPPER}
  InstallerSwitches:
    Silent: /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER
    SilentWithProgress: /SILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER
- Architecture: x64
  Scope: machine
  InstallerUrl: ${INSTALLER_URL}
  InstallerSha256: ${SHA_UPPER}
  InstallerSwitches:
    Silent: /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /ALLUSERS
    SilentWithProgress: /SILENT /SUPPRESSMSGBOXES /NORESTART /ALLUSERS
ManifestType: installer
ManifestVersion: 1.9.0
EOF

cat > "${WINGET_DIR}/${PKG_ID}.locale.en-US.yaml" <<EOF
# Created using Chromanion release pipeline
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.defaultLocale.1.9.0.schema.json

PackageIdentifier: ${PKG_ID}
PackageVersion: ${CLEAN_VERSION}
PackageLocale: en-US
Publisher: Seapalm
PublisherUrl: https://github.com/${REPO}
PublisherSupportUrl: https://github.com/${REPO}/issues
Author: Seapalm
PackageName: Chromanion
PackageUrl: https://github.com/${REPO}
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
ReleaseNotesUrl: ${RELEASE_URL}
ManifestType: defaultLocale
ManifestVersion: 1.9.0
EOF

cat > "${WINGET_DIR}/${PKG_ID}.locale.fr-FR.yaml" <<EOF
# Created using Chromanion release pipeline
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.locale.1.9.0.schema.json

PackageIdentifier: ${PKG_ID}
PackageVersion: ${CLEAN_VERSION}
PackageLocale: fr-FR
Publisher: Seapalm
PublisherUrl: https://github.com/${REPO}
PublisherSupportUrl: https://github.com/${REPO}/issues
Author: Seapalm
PackageName: Chromanion
PackageUrl: https://github.com/${REPO}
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
ReleaseNotesUrl: ${RELEASE_URL}
ManifestType: locale
ManifestVersion: 1.9.0
EOF

if command -v zip >/dev/null 2>&1; then
  (cd "${WINGET_DIR}" && zip -q -9 "${WINGET_ZIP}" ./*)
else
  python3 - "${WINGET_DIR}" "${WINGET_ZIP}" <<'PY'
import os, sys, zipfile
src, dst = sys.argv[1], sys.argv[2]
with zipfile.ZipFile(dst, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
    for root, _, files in os.walk(src):
        for f in sorted(files):
            full = os.path.join(root, f)
            zf.write(full, os.path.relpath(full, src))
PY
fi

echo "[chromanion] Packaged v${CLEAN_VERSION}:"
ls -lh "${INSTALLER_PATH}" "${PORTABLE_PATH}" "${DIST_DIR}/SHA256SUMS.txt" "${DIST_DIR}/latest.json" "${WINGET_ZIP}"
