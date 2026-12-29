# Chromanion — Packaging, Installateur, Auto-Update & Winget

## 1. Compiler l'installateur en local

Prérequis : [Inno Setup 6](https://jrsoftware.org/isinfo.php) (`winget install JRSoftware.InnoSetup`).

```powershell
powershell -ExecutionPolicy Bypass -File rust-shell\installer\build-installer.ps1 -GenerateWinget
```

Artefacts générés dans `rust-shell\dist\` :
- `ChromanionSetup-<version>-x64.exe` : installateur Windows Inno Setup 6 (mode utilisateur sans UAC ou administrateur, enregistrement `http`/`https`/`.html`/`.pdf`, support `/SILENT /RELAUNCH` pour le self-updater).
- `ChromanionPortable-<version>-x64.zip` : archive portable autonome.
- `SHA256SUMS.txt` : empreintes SHA-256 vérifiées par le self-updater.
- `latest.json` : métadonnées de release consommables par le navigateur.
- `winget\Seapalm.Chromanion\<version>\*.yaml` : manifestes Winget (schéma 1.9.0).

## 2. Déploiement automatique au `push` sur `main`

Le workflow [`.github/workflows/release.yml`](../../.github/workflows/release.yml) se déclenche automatiquement à chaque push sur `main` (ou manuellement via *Actions → Release Chromanion*) :

1. Calcule automatiquement la prochaine version SemVer :
   - Utilise `version` dans `rust-shell/Cargo.toml` si ce tag n'existe pas encore (ex. passage manuel à `0.2.0`).
   - Sinon incrémente automatiquement le patch à partir du dernier tag `v<major>.<minor>.*` (ex. `0.1.1`, `0.1.2`, `0.1.3`…).
2. Lance `cargo test`, compile `chromanion-shell.exe` avec la version embarquée (`CHROMANION_APP_VERSION`), puis génère l'installateur, le `.zip` portable, `SHA256SUMS.txt`, `latest.json` et `winget-manifests-<version>.zip`.
3. Crée le tag `v<version>` et publie la **GitHub Release** correspondante.
4. Le **self-updater intégré à Chromanion** (`rust-shell/src/updater.rs`) interroge automatiquement `https://api.github.com/repos/Seapalm-pro/chromanion/releases/latest`, vérifie le SHA-256 de l'installateur et propose la mise à jour en 1 clic (« Installer et redémarrer »).

## 3. Secrets GitHub optionnels (Confiance OS & Winget)

Dans **Settings → Secrets and variables → Actions** du dépôt GitHub :

| Secret | Usage |
| --- | --- |
| `WINDOWS_CERT_PFX_BASE64` | Certificat Authenticode `.pfx` encodé en Base64 pour signer `chromanion-shell.exe` et `ChromanionSetup-*-x64.exe` (élimine les alertes Windows SmartScreen). |
| `WINDOWS_CERT_PASSWORD` | Mot de passe du certificat `.pfx`. |
| `WINGET_GITHUB_TOKEN` | PAT GitHub (scope `public_repo`) pour ouvrir automatiquement une PR de mise à jour sur `microsoft/winget-pkgs` via `wingetcreate` à chaque release. |
