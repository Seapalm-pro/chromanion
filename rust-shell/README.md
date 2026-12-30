# Chromanion Shell (`rust-shell/`)

Code source du navigateur **Chromanion**, construit en Rust (`tao` + `wry` / Microsoft Edge WebView2) pour Windows x64.

## Démarrage rapide

```powershell
# Compiler en release (~2 Mo)
cargo build --release

# Lancer le navigateur
.\target\release\chromanion-shell.exe

# Lancer avec un profil isolé (développement)
$env:CHROMANION_SHELL_DATA_DIR = "$env:TEMP\chromanion-dev"
.\target\release\chromanion-shell.exe
```

## Validation et tests

Tous les scripts `tests/verify-*.mjs` activent par défaut `CHROMANION_SHELL_HEADLESS=1` (mode silencieux sans fenêtre ; utilisez `CHROMANION_SHELL_HEADLESS=0` pour le débogage visuel).

```powershell
# Tests unitaires Rust
cargo test

# Suite de vérification principale
node tests/verify-deferred.mjs
node tests/verify-unfocused-startup.mjs
node tests/verify-memory-saver.mjs
node tests/verify-extension-bridge.mjs
node tests/verify-adblock.mjs
node tests/verify-os-integration.mjs
```

## Variables d'environnement utiles

| Variable | Effet |
| --- | --- |
| `CHROMANION_SHELL_DATA_DIR` | Utilise un dossier de profil personnalisé à la place de `%LOCALAPPDATA%\ChromanionShell`. |
| `CHROMANION_SHELL_HEADLESS=1` | Lance le shell sans fenêtre visible (équivalent à `--headless`). |
| `CHROMANION_SHELL_START_MINIMIZED=1` | Démarre réduit sans focus (équivalent à `--start-minimized`). |
| `CHROMANION_SHELL_LOAD_EXTENSION` | Charge une extension locale décompressée au démarrage. |
| `CHROMANION_SHELL_INSTALL_STORE` | Télécharge et charge une extension du Chrome Web Store par ID au démarrage. |
| `CHROMANION_SHELL_MEMORY_TIMEOUT_SECS` | Surcharge le délai de mise en veille des onglets (utile en test). |
| `CHROMANION_SHELL_SWEEP_MS` | Surcharge l'intervalle de balayage de l'économiseur mémoire. |

## Organisation du code

- [`build.rs`](build.rs) : assemble `src/ui/shell/` vers `$OUT_DIR/shell.html`, injecte les métadonnées de build et embarque `assets/chromanion.ico`.
- [`src/main.rs`](src/main.rs) : point d'entrée délégant au runtime.
- [`src/state.rs`](src/state.rs) : modèle pur Rust (espaces, onglets `Deferred`/`Loading`/`Loaded`/`Internal`, persistance atomique JSON, économiseur mémoire).
- [`src/runtime/`](src/runtime/) : boucle `tao`, gestion multi-fenêtres et multi-WebView, cycle de vie des onglets, glisser-déposer, overlays, IPC et RPC d'extensions.
- [`src/extensions/`](src/extensions/) : registre, téléchargement CRX3, serveur loopback HTTP/SSE, shim `chrome.*` et chargeur COM `ICoreWebView2Profile7`.
- [`src/adblock.rs`](src/adblock.rs) : bloqueur de publicités et traqueurs natif Rust (crate `adblock`).
- [`src/os_integration.rs`](src/os_integration.rs) : arguments CLI, instance unique (Mutex + Named Pipe) et enregistrement Windows.
- [`src/ui/shell/`](src/ui/shell/) : interface modulaire du navigateur (`styles/`, `markup/`, `scripts/`).
- [`installer/`](installer/) : installateur Inno Setup 6, archive portable et manifestes Winget ([guide dédié](installer/README.md)).
