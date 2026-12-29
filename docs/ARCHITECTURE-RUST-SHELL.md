# Chromanion — Architecture Shell Rust (Décision & Référence)

> **Statut : ACTIF (source de vérité unique).**
> **Décision d'architecture (2026-12-27) :** le fork complet de Chromium (`chromium/`) est **abandonné** (compilation, taille de distribution et maintenance trop lourdes pour un projet indépendant). Tout le développement actif de Chromanion se fait exclusivement dans [`rust-shell/`](../rust-shell/).

---

## 1. Vision & choix techniques actés

| Décision | Choix retenu | Raison |
| --- | --- | --- |
| **Socle applicatif** | **Shell Rust (`tao 0.38` + `wry 0.58`) + WebView2 système** | Binaire ~2 Mo, compilation en quelques secondes, 100 % de compatibilité web (banques, YouTube, Netflix, WebAuthn/Passkeys Windows 11), zéro dépendance externe à distribuer sur Windows 11. |
| **Fork Chromium (`chromium/`)** | **Abandonné / archivé** | Trop lourd (~150 Mo, builds C++ massifs, rebase de 22 patches à chaque release). Ne plus modifier ni recompiler `chromium/`. |
| **Gecko / Firefox** | **Écarté** | Pas d'équivalent léger de WebView2 sur Windows desktop (`GeckoView` est Android uniquement). |
| **Extensions Chrome (MV3)** | **Chargement natif WebView2 + Pont Rust `chrome.*`** | `ICoreWebView2Profile7::AddBrowserExtension` + téléchargement CRX3 depuis le Chrome Web Store + shim JS (`chromanion-shim.js`) relié à un serveur loopback Rust (`127.0.0.1:0` + SSE) mappant `chrome.tabs`, `chrome.tabGroups`, `chrome.windows`, `chrome.action`, `chrome.commands`, `chrome.contextMenus`, `chrome.sessions`. **Validé en conditions réelles avec Bitwarden v2026.11.2.** |
| **Passkeys** | **Natif Windows 11 + WebView2 WebAuthn** | Délégation directe à Sécurité Windows / fournisseurs OS (Windows Hello, Bitwarden Desktop, 1Password…) sans CLI ni dépendance tierce imposée. |
| **Un seul `WebContext`** | **Obligatoire (`User Data` unique)** | Deux `WebContext` doublent l'intégralité des processus Chromium (+6 processus, +280 Mo RAM). Tout partage `User Data` (shell UI, onglets, popups d'extensions). |

---

## 2. Invariants non négociables (à préserver sur chaque changement)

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
   - 9 couleurs, icône/emoji libre, mémorisation du dernier onglet actif par espace, déplacement d'onglet sans rechargement ni réveil d'un onglet différé.
   - Fermer le dernier onglet d'un espace conserve l'espace ouvert avec un `chromanion://newtab`.
   - Mappés directement vers `chrome.tabGroups` pour les extensions.
5. **Interface, dispositions & page Paramètres**
   - 3 dispositions commutables à chaud sans recharger la page active : **Gauche** (défaut, repliable), **Droite**, **Haut**.
   - Thème synchronisé avec Windows (`AppsUseLightTheme` + `WindowEvent::ThemeChanged`), surchargeable en Clair / Sombre.
   - Page interne dédiée `chromanion://settings` (`#resources`, `#appearance`, `#startup`, `#extensions`, `#shortcuts`) et `chromanion://extensions`, rendue directement dans le shell (0 WebView supplémentaire).

---

## 3. Pièges techniques déjà résolus (ne pas régresser !)

- **Noms de fichiers `_` interdits par WebView2/Chromium** : tout fichier/dossier racine commençant par `_` dans une extension décompressée (hors `_locales` et `_platform_specific`) provoque `0x80070005` (`E_ACCESSDENIED`) dans `AddBrowserExtension`.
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
| [`rust-shell/Cargo.toml`](../rust-shell/Cargo.toml) | Dépendances (`tao`, `wry`, `serde`, `serde_json`, `ureq` native-tls, `zip`, `windows`, `windows-sys`, `webview2-com`). |
| [`rust-shell/src/state.rs`](../rust-shell/src/state.rs) | Modèle pur Rust sans GUI : espaces, onglets, cycle `Deferred`/`Loading`/`Loaded`/`Internal`, persistance JSON atomique (`session.json`), algorithme de mise en veille auto (timeout + LRU + protections), résolution d'URL, pages internes (`chromanion://newtab`, `chromanion://settings`, `chromanion://extensions`). |
| [`rust-shell/src/ipc.rs`](../rust-shell/src/ipc.rs) | Contrats JSON typés `FromUi`, `FromContent`, `UiSnapshot`, `UiTab`, `UiWorkspace`, `UiExtension`. |
| [`rust-shell/src/adblock.rs`](../rust-shell/src/adblock.rs) | Bloqueur de pubs & trackers natif en Rust (crate `adblock`, EasyList / EasyPrivacy / Liste FR) via WebView2 `WebResourceRequested`, cache binaire `engine.dat`, compteur par onglet et liste blanche par domaine. |
| [`rust-shell/src/resources.rs`](../rust-shell/src/resources.rs) | Détection audio native WebView2 (`ICoreWebView2_8::IsDocumentPlayingAudio`) et mesure RAM de l'arbre de processus Windows (`CreateToolhelp32Snapshot` + `K32GetProcessMemoryInfo`). |
| [`rust-shell/src/theme.rs`](../rust-shell/src/theme.rs) | Lecture du thème Windows (`HKCU\...\Personalize\AppsUseLightTheme`). |
| [`rust-shell/src/os_integration.rs`](../rust-shell/src/os_integration.rs) | Intégration OS Windows : parsing CLI (URLs + fichiers `.html`/`.pdf`), instance unique par profil (Mutex + Named Pipe local avec `AllowSetForegroundWindow`), enregistrement `RegisteredApplications` / `StartMenuInternet` / `ProgIDs` (`http`, `https`, `.html`, `.pdf`). |
| [`rust-shell/installer/chromanion.iss`](../rust-shell/installer/chromanion.iss) | Installateur Windows Inno Setup 6 (+ script `installer/build-installer.ps1`) inscrivant `http`, `https`, `.html`, `.pdf` dans le registre Windows (`HKA`). |
| [`rust-shell/src/extensions/mod.rs`](../rust-shell/src/extensions/mod.rs) | Registre (`extensions.json`), téléchargeur CRX3 Chrome Web Store, extraction ZIP sécurisée, résolution i18n, patching manifest/SW/HTML/CSP/`exclude_matches`, service d'icônes. |
| [`rust-shell/src/extensions/bridge.rs`](../rust-shell/src/extensions/bridge.rs) | Serveur loopback HTTP/1.1 + SSE (`127.0.0.1:0`, jeton aléatoire par session `X-Chromanion-Token`). |
| [`rust-shell/src/extensions/shim.js`](../rust-shell/src/extensions/shim.js) | Shim `chrome.*` injecté dans les SW et pages d'extension (`tabs`, `tabGroups`, `windows`, `action`, `commands`, `contextMenus`, `sessions`, `notifications`, stubs `sidePanel`/`idle`/`privacy`, sync d'IDs WebView2). |
| [`rust-shell/src/extensions/webview2_loader.rs`](../rust-shell/src/extensions/webview2_loader.rs) | Appels COM Windows `ICoreWebView2Profile7` (`AddBrowserExtension`, `GetBrowserExtensions`, `Enable`, `Remove`). |
| [`rust-shell/build.rs`](../rust-shell/build.rs) | Assemblage au build de `src/ui/shell/` (`@include` vérifiés + détection des fichiers orphelins) vers `$OUT_DIR/shell.html` et intégration de l'icône Windows `.ico`. |
| [`rust-shell/src/main.rs`](../rust-shell/src/main.rs) | Point d'entrée minimal (~27 lignes) déclarant les modules et lançant `runtime::run()`. |
| [`rust-shell/src/runtime/`](../rust-shell/src/runtime/) | Orchestration modulaire du runtime : `mod.rs` (types `BrowserRuntime`, `WindowInstance`, `UserEvent`), `event_loop.rs` (démarrage + boucle `tao`), `window_manager.rs`, `window_geometry.rs`, `win32_helpers.rs`, `assets.rs`, `ui_state.rs`, `tabs_lifecycle.rs`, `tab_drag.rs`, `overlays.rs`, `screenshot_flow.rs`, `site_inspector.rs`, `devtools_flow.rs`, `task_manager.rs`, `services.rs`, `extensions_host.rs`, `extensions_rpc/` (`mod.rs`, `apis.rs`), `ipc_handlers/` (`mod.rs`, `ui_tabs_windows.rs`, `ui_settings_privacy.rs`, `ui_places_downloads_passwords.rs`, `ui_tools_extensions.rs`, `content_and_shortcuts.rs`). |
| [`rust-shell/src/ui/shell/`](../rust-shell/src/ui/shell/) | Interface modulaire assemblée par `build.rs` à partir de `index.html` : 12 feuilles CSS ordonnées (`styles/`), 3 fragments HTML (`markup/`) et 20 scripts JS thématiques (`scripts/`). |
| [`rust-shell/src/ui/content-init.js`](../rust-shell/src/ui/content-init.js) | Script injecté dans les onglets web (détection clics/modificateurs, formulaires mots de passe, Chrome Web Store sync), inclus via `include_str!`. |

---

## 5. Commandes de build et de validation obligatoires

À exécuter depuis `rust-shell/` avant toute livraison :

```powershell
# 1. Tests unitaires Rust (9 tests)
cargo test

# 2. Build release optimisé (~2 Mo)
cargo build --release

# 3. Suite complète de tests temps réel sur le binaire release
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

---

## 6. Chantiers parallélisables (pour lancer plusieurs agents sans conflits)

Les chantiers ci-dessous sont découpés pour minimiser les chevauchements de fichiers :

1. **Favoris & Historique (module dédié `src/history.rs` + `src/bookmarks.rs`)**
   - Stockage JSON/SQLite local dans `%LOCALAPPDATA%\ChromanionShell\`, autocomplétion dans la barre d'adresse, section dédiée dans `chromanion://settings` et mapping `chrome.bookmarks` / `chrome.history` dans le pont d'extensions.
2. **Gestionnaire de téléchargements (`src/downloads.rs` + `wry::with_download_started_handler` / `with_download_completed_handler`)**
   - Suivi des téléchargements en cours/terminés, panneau ou barre compacte, ouverture du dossier, dossier de téléchargement configurable dans `chromanion://settings`.
3. **Glisser-déposer d'onglets & UX barre d'onglets (`src/ui/shell.html` + `reorder_tab` dans `src/state.rs`)**
   - Réordonner les onglets à la souris dans les 3 dispositions, glisser un onglet sur un espace, survol d'onglet replié (`Développer automatiquement au survol`), recherche rapide d'onglets (`Ctrl+Shift+A` / palette de commandes).
4. **Navigation privée & Multi-fenêtres (`src/main.rs` + `src/state.rs`)**
   - Fenêtre privée éphémère (`with_incognito(true)`), ouverture de plusieurs fenêtres partageant le profil (en respectant la règle : seule la fenêtre au premier plan démarre son onglet actif à la restauration).
5. **Bloqueur de pubs/trackers natif Rust (`src/adblock.rs` + crate `adblock` / WebView2 `WebResourceRequested`)**
   - Filtrage réseau natif EasyList/EasyPrivacy en Rust (plus léger qu'une extension JS), compteur par onglet, liste blanche par domaine dans `chromanion://settings`.
6. **Packaging Windows & Branding (`rust-shell/build.rs` + installateur)**
   - Icône `.ico` embarquée dans `chromanion-shell.exe` + icône de fenêtre `tao`, association d'URL `http`/`https` et fichiers `.html`, installateur Windows (WiX / Inno Setup / NSIS).
7. **Extension du pont Chrome API (`src/extensions/shim.js` + `src/main.rs`)**
   - Enrichir les redirections selon les extensions réelles testées : `chrome.contextMenus` relié au menu clic droit WebView2, `chrome.storage.sync` fallback, `chrome.commands` configurable, meilleur support des popups redimensionnables.
