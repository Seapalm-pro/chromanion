# Chromanion Shell (Rust + WebView2 + Pont d'extensions Chrome)

Navigateur léger en **Shell Rust (`tao` + `wry` / Edge WebView2)** basé sur les spécifications de [Chromanion](../docs/superpowers/specs/2026-11-24-chromanion-design.md), avec **pont natif d'extensions Chrome Manifest V3**.

## Fonctionnalités incluses

- **Espaces (`Workspaces`) à session partagée**
  - Création, renommage, personnalisation (9 couleurs + icône/emoji libre), suppression et bascule instantanée entre espaces.
  - Mémorisation du dernier onglet actif par espace et déplacement d'onglets sans rechargement.
  - Tous les espaces partagent un unique `WebContext` (`%LOCALAPPDATA%\ChromanionShell\User Data`), donc les cookies et connexions sont partagés entre espaces.
- **Chargement au premier affichage (Deferred Loading)**
  - Au redémarrage, **seul l'onglet visible actif** instancie une WebView. Tous les autres onglets restent à l'état `Deferred` (**0 WebView, 0 requête réseau, 0 JS, 0 RAM**) jusqu'au premier clic.
  - **Ctrl+clic** et **clic milieu** ouvrent un onglet d'arrière-plan en attente.
  - Les onglets chargés masqués passent automatiquement en `MemoryUsageLevel::Low` et peuvent être mis en veille manuellement (destruction de la WebView).
- **Pont natif d'extensions Chrome (WebView2 + Mapping API `chrome.*` → Rust)**
  - Chargement direct dans le profil WebView2 (`ICoreWebView2Profile7::AddBrowserExtension`).
  - Installation en 1 clic depuis une **fiche Chrome Web Store** (bouton « 🧩 Ajouter à Chromanion » automatique dans la barre d'adresse), par URL/ID (téléchargement CRX3 + extraction sécurisée) ou depuis un **dossier local décompressé**.
  - **Injection automatique d'un pont `chromanion-shim.js`** dans les Service Workers et pages d'extension (popup/options) relié à un serveur loopback Rust sécurisé par jeton de session (`127.0.0.1:<port>` + SSE) :
    - `chrome.tabs` (`query`, `get`, `create`, `update`, `remove`, `reload`, `group`, `goBack`, `goForward`, `sendMessage` avec correspondance d'IDs natifs WebView2, événements `onCreated`/`onUpdated`/`onActivated`/`onRemoved`)
    - `chrome.windows` (`getCurrent`, `getLastFocused`, `getAll`, `create`, `update`)
    - `chrome.tabGroups` (mappé directement sur les **Espaces** Chromanion !)
    - `chrome.action` / `chrome.browserAction` (`setBadgeText`, `setBadgeBackgroundColor`, `setTitle`, `setPopup`, `openPopup`, `onClicked` → reflétés en direct dans la barre d'outils Chromanion)
    - `chrome.contextMenus`, `chrome.sessions`, `chrome.notifications`
  - **Icônes d'extensions + badges en direct** dans la barre d'outils, avec **WebView popup flottante** (`chrome-extension://<id>/<popup>`) partageant le même `WebContext` que les onglets.
- **3 dispositions d'onglets + thème Windows**
  - **Gauche** (par défaut, repliable via `Ctrl+B`), **Droite** et **Haut**, commutables à chaud.
  - Suivi automatique du thème clair/sombre Windows.

## Lancer / Compiler / Tester

```powershell
cd rust-shell

# Lancer le binaire release optimisé (~2 Mo)
.\target\release\chromanion-shell.exe

# Compiler en release
cargo build --release

# Tests unitaires Rust
cargo test

# Test réseau réel : chargement différé (0 requête sur onglets inactifs)
node tests/verify-deferred.mjs

# Test réseau réel : 0 onglet chargé au démarrage si fenêtre réduite / non focalisée
node tests/verify-unfocused-startup.mjs

# Test réel : mise en veille automatique après inactivité + réveil au clic
node tests/verify-memory-saver.mjs

# Test réel MV3 : Service Worker Chrome exécutant chrome.tabs / tabGroups / action / windows
node tests/verify-extension-bridge.mjs
```

Voir aussi [`docs/ARCHITECTURE-RUST-SHELL.md`](../docs/ARCHITECTURE-RUST-SHELL.md) pour la référence complète d'architecture, les invariants et les chantiers parallèles.

## Architecture

- [`src/state.rs`](src/state.rs) : modèle pur Rust (espaces, onglets, cycle `Deferred`/`Loading`/`Loaded`, persistance atomique JSON).
- [`src/extensions/mod.rs`](src/extensions/mod.rs) : registre, téléchargeur CRX3 Chrome Web Store, extracteur ZIP sécurisé, injection du shim dans les Service Workers & pages HTML.
- [`src/extensions/bridge.rs`](src/extensions/bridge.rs) : serveur loopback HTTP/1.1 + SSE (`127.0.0.1:0`, jeton aléatoire par session) reliant les extensions au cœur Rust.
- [`src/extensions/shim.js`](src/extensions/shim.js) : couche de mapping des APIs `chrome.*` vers Chromanion tout en conservant les APIs WebView2 natives (`storage`, `runtime`, `declarativeNetRequest`, `cookies`, `scripting`…).
- [`src/extensions/webview2_loader.rs`](src/extensions/webview2_loader.rs) : appels COM `ICoreWebView2Profile7` (`AddBrowserExtension`, `GetBrowserExtensions`, `Enable`, `Remove`).
- [`src/main.rs`](src/main.rs) : fenêtre `tao`, gestionnaire multi-WebView `wry`, WebView popup d'extensions, traitement RPC Chrome API.
- [`src/ui/shell.html`](src/ui/shell.html) : interface Chromanion (espaces, onglets, barre d'extensions, gestionnaire d'extensions, paramètres, Nouvel onglet).
