# Chromanion — Référence technique (`rust-shell/`)

Référence interne d'architecture, d'invariants et de points de vigilance WebView2 pour le développement de Chromanion dans [`rust-shell/`](../rust-shell/).

---

## 1. Socle technique

| Composant | Implémentation | Raison |
| --- | --- | --- |
| **Shell applicatif** | **Rust (`tao 0.38` + `wry 0.58`) + WebView2 système** | Binaire ~2 Mo, compilation rapide, compatibilité web complète (vidéo, banques, WebAuthn/Passkeys Windows 11), aucune dépendance moteur supplémentaire à distribuer sur Windows 11. |
| **Extensions Chrome (MV3)** | **Chargement natif WebView2 + Pont Rust `chrome.*`** | `ICoreWebView2Profile7::AddBrowserExtension` + téléchargement CRX3 depuis le Chrome Web Store + shim JS (`chromanion-shim.js`) relié à un serveur loopback Rust (`127.0.0.1:0` + SSE) mappant `chrome.tabs`, `chrome.tabGroups`, `chrome.windows`, `chrome.action`, `chrome.commands`, `chrome.contextMenus`, `chrome.sessions`, `chrome.sidePanel`. Validé avec Bitwarden. |
| **Bloqueur de pubs & trackers** | **Rust natif (`adblock` crate + `WebResourceRequested`)** | Filtrage réseau EasyList / EasyPrivacy / Liste FR directement en Rust avec cache binaire `engine.dat`, compteur par onglet et liste blanche par domaine. |
| **Passkeys** | **Natif Windows 11 + WebView2 WebAuthn** | Délégation directe à Sécurité Windows et aux fournisseurs OS (Windows Hello, Bitwarden Desktop, 1Password…) sans dépendance tierce. |
| **Un seul `WebContext`** | **Obligatoire (`User Data` unique)** | Deux `WebContext` doublent l'intégralité des processus WebView2 (+6 processus, +280 Mo RAM). Tout partage `User Data` (shell UI, onglets, popups d'extensions). |

---

## 2. Invariants non négociables

1. **Chargement strictement à la demande (Deferred Loading)**
   - À la restauration de session, tous les onglets externes démarrent à `TabLoadState::Deferred` (aucune WebView créée).
   - Seul l'onglet actif visible crée une WebView ; tous les autres restent à **0 processus, 0 requête HTTP, 0 JS, 0 RAM** jusqu'au premier affichage.
   - `Ctrl+clic` et clic milieu sur un lien créent un onglet d'arrière-plan **`Deferred`**.
2. **Zéro chargement au démarrage sans focus**
   - Si la fenêtre démarre réduite (`--start-minimized` / `CHROMANION_SHELL_START_MINIMIZED=1`) ou sans le focus Windows (`!window.is_focused()`), **même l'onglet actif** reste `Deferred` (0 requête HTTP globale) jusqu'au premier `WindowEvent::Focused(true)` sur fenêtre visible.
3. **Économiseur de mémoire automatique (actif par défaut : 30 min)**
   - Balayage périodique (5 s) détruisant la WebView des onglets d'arrière-plan inactifs au-delà du délai configuré, et/ou selon le plafond LRU optionnel (`max_loaded_tabs`).
   - **Protections obligatoires** : onglet actif visible, onglets épinglés (`protect_pinned_tabs`), onglets audio détectés nativement via `ICoreWebView2_8::IsDocumentPlayingAudio` (`protect_audible_tabs`).
   - Onglets chargés masqués passés en `MemoryUsageLevel::Low`.
4. **Espaces (`Workspaces`) à session partagée**
   - Cookies, connexions et extensions partagés via l'unique `WebContext` (`%LOCALAPPDATA%\ChromanionShell\User Data`).
   - Couleurs et icône/emoji personnalisables, mémorisation du dernier onglet actif par espace, déplacement d'onglet sans rechargement ni réveil d'un onglet différé.
   - Fermer le dernier onglet d'un espace conserve l'espace ouvert avec un `chromanion://newtab`.
   - Mappés directement vers `chrome.tabGroups` pour les extensions.
5. **Interface, dispositions & pages internes**
   - 3 dispositions commutables à chaud sans recharger la page active : **Gauche** (défaut, repliable), **Droite**, **Haut**.
   - Thème synchronisé avec Windows (`AppsUseLightTheme` + `WindowEvent::ThemeChanged`), surchargeable en Clair / Sombre.
   - Pages internes rendues directement dans le shell (0 WebView supplémentaire) : `chromanion://newtab`, `chromanion://settings`, `chromanion://extensions`, `chromanion://bookmarks`, `chromanion://history`, `chromanion://downloads`, `chromanion://passwords`, `chromanion://tasks`, `chromanion://about`.

---

## 3. Pièges techniques WebView2 déjà résolus (ne pas régresser)

- **Noms de fichiers `_` interdits par WebView2** : tout fichier/dossier racine commençant par `_` dans une extension décompressée (hors `_locales` et `_platform_specific`) provoque `0x80070005` (`E_ACCESSDENIED`) dans `AddBrowserExtension`.
  - Toujours nommer le shim `chromanion-shim.js` et le wrapper `chromanion-sw.js` (jamais `__...`).
  - Toujours ignorer `_metadata/` lors de l'extraction d'un `.crx`.
- **Service Worker dans un sous-dossier** : placer `chromanion-sw.js` dans le **même sous-dossier** que le `service_worker` d'origine en important `/chromanion-shim.js` et `./<fichier>`, afin de préserver les imports ES relatifs.
- **CSP `extension_pages`** : ne modifier `connect-src` que si le manifeste d'origine définit déjà un `connect-src`. Ne jamais injecter un `connect-src` restrictif quand il est absent (sinon les WebSockets `wss://` comme la synchro temps réel Bitwarden sont bloqués).
- **Exclusion de l'UI interne des extensions** : injecter `"*://chromanion-ui.localhost/*"` dans `content_scripts[*].exclude_matches` de chaque extension (au staging ET dans `refresh_all_shims` au démarrage) pour que l'unique `WebContext` ne subisse jamais d'injection de scripts dans l'interface Chromanion.
- **Arguments WebView2 cohérents** : tous les `WebViewBuilder` partageant `web_context` (`shell_webview`, onglets, popups) **doivent** recevoir strictement les mêmes `with_browser_extensions_enabled(true)` et `with_additional_browser_args(WEBVIEW2_LIGHTWEIGHT_ARGS)`.
- **`ureq 3` + `native-tls` sur Windows** : toujours configurer explicitement `TlsProvider::NativeTls` **et** `RootCerts::PlatformVerifier` (sinon `ureq` exige `rustls` ou échoue sur la chaîne de certificats).
- **IDs d'onglets natifs WebView2 ↔ IDs Rust** : les content scripts envoient `sender.tab.id` (ID interne WebView2) au Service Worker, qui rappelle `chrome.tabs.get(id)` / `chrome.tabs.sendMessage(id, ...)`. `shim.js` maintient la bijection `rustToNativeTab` / `nativeToRustTab` via `origTabs.query` et le tap `chrome.runtime.onMessage`.

---

## 4. Cartographie du code (`rust-shell/`)

| Fichier | Responsabilité |
| --- | --- |
| [`rust-shell/Cargo.toml`](../rust-shell/Cargo.toml) | Dépendances (`tao`, `wry`, `serde`, `serde_json`, `rusqlite`, `ureq` native-tls, `zip`, `adblock`, `windows`, `windows-sys`, `webview2-com`). |
| [`rust-shell/build.rs`](../rust-shell/build.rs) | Assemblage au build de `src/ui/shell/` (`@include` vérifiés + détection des fichiers orphelins) vers `$OUT_DIR/shell.html`, métadonnées de build et intégration de l'icône Windows `.ico`. |
| [`rust-shell/src/main.rs`](../rust-shell/src/main.rs) | Point d'entrée minimal déclarant les modules et lançant `runtime::run()`. |
| [`rust-shell/src/state.rs`](../rust-shell/src/state.rs) | Modèle pur Rust sans GUI : espaces, onglets, cycle `Deferred`/`Loading`/`Loaded`/`Internal`, persistance JSON atomique (`session.json`), algorithme de mise en veille auto, résolution d'URL et pages internes. |
| [`rust-shell/src/ipc.rs`](../rust-shell/src/ipc.rs) | Contrats JSON typés `FromUi`, `FromContent`, `UiSnapshot`, `UiTab`, `UiWorkspace`, `UiExtension`. |
| [`rust-shell/src/adblock.rs`](../rust-shell/src/adblock.rs) | Bloqueur de pubs & trackers natif en Rust (crate `adblock`, EasyList / EasyPrivacy / Liste FR) via WebView2 `WebResourceRequested`, cache binaire `engine.dat`, compteur par onglet et liste blanche par domaine. |
| [`rust-shell/src/resources.rs`](../rust-shell/src/resources.rs) | Détection audio native WebView2 (`ICoreWebView2_8::IsDocumentPlayingAudio`) et mesure RAM de l'arbre de processus Windows (`CreateToolhelp32Snapshot` + `K32GetProcessMemoryInfo`). |
| [`rust-shell/src/theme.rs`](../rust-shell/src/theme.rs) | Lecture du thème Windows (`HKCU\...\Personalize\AppsUseLightTheme`). |
| [`rust-shell/src/os_integration.rs`](../rust-shell/src/os_integration.rs) | Intégration OS Windows : parsing CLI (URLs + fichiers `.html`/`.pdf`), instance unique par profil (Mutex + Named Pipe local avec `AllowSetForegroundWindow`), enregistrement `RegisteredApplications` / `StartMenuInternet` / `ProgIDs`. |
| [`rust-shell/src/updater.rs`](../rust-shell/src/updater.rs) | Self-updater GitHub Releases avec vérification SHA-256 et relance silencieuse de l'installateur. |
| [`rust-shell/src/places.rs`](../rust-shell/src/places.rs) | Favoris, historique et autocomplétion omnibox. |
| [`rust-shell/src/downloads.rs`](../rust-shell/src/downloads.rs) | Gestionnaire de téléchargements et persistance. |
| [`rust-shell/src/passwords.rs`](../rust-shell/src/passwords.rs) | Coffre local de mots de passe chiffré via Windows DPAPI et profils de saisie automatique. |
| [`rust-shell/src/importer.rs`](../rust-shell/src/importer.rs) | Import direct depuis Chrome, Firefox et Opera GX. |
| [`rust-shell/src/shortcuts.rs`](../rust-shell/src/shortcuts.rs) | Normalisation, validation et gestion des raccourcis clavier personnalisables. |
| [`rust-shell/src/extensions/mod.rs`](../rust-shell/src/extensions/mod.rs) | Registre (`extensions.json`), téléchargeur CRX3 Chrome Web Store, extraction ZIP sécurisée, résolution i18n, patching manifest/SW/HTML/CSP/`exclude_matches`, service d'icônes. |
| [`rust-shell/src/extensions/bridge.rs`](../rust-shell/src/extensions/bridge.rs) | Serveur loopback HTTP/1.1 + SSE (`127.0.0.1:0`, jeton aléatoire par session `X-Chromanion-Token`). |
| [`rust-shell/src/extensions/shim.js`](../rust-shell/src/extensions/shim.js) | Shim `chrome.*` injecté dans les SW et pages d'extension (`tabs`, `tabGroups`, `windows`, `action`, `commands`, `contextMenus`, `sessions`, `notifications`, `sidePanel`, sync d'IDs WebView2). |
| [`rust-shell/src/extensions/webview2_loader.rs`](../rust-shell/src/extensions/webview2_loader.rs) | Appels COM Windows `ICoreWebView2Profile7` (`AddBrowserExtension`, `GetBrowserExtensions`, `Enable`, `Remove`). |
| [`rust-shell/src/runtime/`](../rust-shell/src/runtime/) | Orchestration modulaire du runtime : `event_loop.rs`, `window_manager.rs`, `window_geometry.rs`, `win32_helpers.rs`, `assets.rs`, `ui_state.rs`, `tabs_lifecycle.rs`, `tab_drag.rs`, `overlays.rs`, `screenshot_flow.rs`, `site_inspector.rs`, `devtools_flow.rs`, `task_manager.rs`, `services.rs`, `extensions_host.rs`, `extensions_rpc/`, `ipc_handlers/`. |
| [`rust-shell/src/ui/shell/`](../rust-shell/src/ui/shell/) | Interface modulaire assemblée par `build.rs` à partir de `index.html` (`styles/`, `markup/`, `scripts/`). |
| [`rust-shell/src/ui/content-init.js`](../rust-shell/src/ui/content-init.js) | Script injecté dans les onglets web (clics/modificateurs, formulaires mots de passe, bouton Chrome Web Store). |
| [`rust-shell/installer/chromanion.iss`](../rust-shell/installer/chromanion.iss) | Installateur Windows Inno Setup 6 (+ scripts `build-installer.ps1`, `package-linux.sh`, `generate-winget-manifests.ps1`). |

---

## 5. Commandes de build et de validation

À exécuter depuis `rust-shell/` avant toute livraison :

```powershell
# 1. Tests unitaires Rust
cargo test

# 2. Build release optimisé (~2 Mo)
cargo build --release

# 3. Suite principale de tests temps réel sur le binaire release
node tests/verify-deferred.mjs          # 1 actif chargé, 4 différés = 0 requête
node tests/verify-unfocused-startup.mjs # démarrage réduit/sans focus = 0 requête globale
node tests/verify-memory-saver.mjs      # mise en veille auto après délai + réveil propre
node tests/verify-extension-bridge.mjs  # Service Worker MV3 réel via pont chrome.*
node tests/verify-os-integration.mjs    # arguments CLI (URL/.html/.pdf) + instance unique Named Pipe
node tests/verify-adblock.mjs           # bloqueur natif Rust (EasyList/EasyPrivacy, cache engine.dat, liste blanche)
```

Variables d'environnement utiles en test/dev :
- `CHROMANION_SHELL_DATA_DIR=<dir>` : profil isolé (évite de toucher `%LOCALAPPDATA%\ChromanionShell`).
- `CHROMANION_SHELL_HEADLESS=1` (ou flag `--headless`) : mode test silencieux (fenêtre masquée hors barre des tâches, zéro vol de focus ; activé par défaut dans tous les scripts `tests/verify-*.mjs`, surchargeable avec `CHROMANION_SHELL_HEADLESS=0`).
- `CHROMANION_SHELL_START_MINIMIZED=1` (ou flag `--start-minimized`) : démarrage réduit sans focus.
- `CHROMANION_SHELL_LOAD_EXTENSION=<dir>` : charge une extension locale décompressée au démarrage.
- `CHROMANION_SHELL_INSTALL_STORE=<id>` : télécharge et charge une extension du Chrome Web Store au démarrage.
- `CHROMANION_SHELL_MEMORY_TIMEOUT_SECS=<n>` / `CHROMANION_SHELL_SWEEP_MS=<ms>` : accélère les tests d'économiseur mémoire.
