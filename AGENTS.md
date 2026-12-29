# Instructions pour les agents — Chromanion

## Règle n°1 : Direction du projet
- **Le projet actif est exclusivement [`rust-shell/`](rust-shell/)** (navigateur Windows léger en **Rust + `tao` + `wry`/WebView2 + pont natif d'extensions Chrome MV3**).
- **Ne plus travailler sur `chromium/`** : le fork Chromium est **abandonné et archivé** (trop lourd). Ne modifier ni recompiler `chromium/` sauf demande explicite de l'utilisateur.
- Avant toute modification importante, lire [`docs/ARCHITECTURE-RUST-SHELL.md`](docs/ARCHITECTURE-RUST-SHELL.md) qui contient l'architecture complète, la cartographie des fichiers, les pièges WebView2 déjà résolus et la liste des chantiers parallélisables.

## Invariants obligatoires à ne jamais casser
1. **Un seul `WebContext` (`User Data`)** partagé par `shell_webview`, les onglets et les popups d'extensions (ne jamais recréer de second `WebContext`, sous peine de doubler processus et RAM).
2. **Chargement différé strict** : au démarrage, seul l'onglet actif charge ; les autres restent `Deferred` (0 requête, 0 RAM).
3. **Zéro chargement sans focus au démarrage** : si la fenêtre démarre réduite ou non focalisée, **aucun** onglet (pas même l'onglet actif) ne doit charger avant le premier focus.
4. **Économiseur de mémoire automatique** : 30 min par défaut, plafond LRU optionnel, protection native des onglets actifs, épinglés et audio (`ICoreWebView2_8::IsDocumentPlayingAudio`), réglable dans la page interne `chromanion://settings`.
5. **Extensions Chrome MV3 (validé avec Bitwarden)** :
   - Aucun fichier racine commençant par `_` dans les extensions stagées (utiliser `chromanion-shim.js` / `chromanion-sw.js` et ignorer `_metadata/`).
   - Toujours exclure `*://chromanion-ui.localhost/*` des `content_scripts`.
   - Ne jamais ajouter de `connect-src` CSP restrictif si le manifeste n'en avait pas.
   - Conserver `TlsProvider::NativeTls` + `RootCerts::PlatformVerifier` dans `ureq`.

## Validation obligatoire après chaque modification (`rust-shell/`)
```powershell
cd rust-shell
cargo test
cargo build --release
node tests/verify-deferred.mjs
node tests/verify-unfocused-startup.mjs
node tests/verify-memory-saver.mjs
node tests/verify-extension-bridge.mjs
```
Les 9 tests unitaires (ou plus) et les 4 scripts temps réel doivent passer sans erreur.
- **Mode silencieux obligatoire pour les tests** : tous les scripts `tests/verify-*.mjs` activent par défaut `CHROMANION_SHELL_HEADLESS=1` (équivalent de `--headless`) afin de ne jamais afficher de fenêtre ni voler le focus sur le poste de l'utilisateur. Pour tout nouveau script de test lançant `chromanion-shell.exe`, toujours passer `--headless` ou `CHROMANION_SHELL_HEADLESS=1` (surchargeable ponctuellement avec `CHROMANION_SHELL_HEADLESS=0` pour du débogage visuel manuel).

## Convention Git et commits obligatoires
- **Commiter après chaque modification validée** : ne pas laisser de changements terminés non commités.
- **Gitmoji + Conventional Commits en français** : `<gitmoji> <type>: <verbe à l'infinitif en minuscule> <description concise>` (une ligne, sans point final).
  - Correspondances Gitmoji principales :
    - `✨ feat:` nouvelle fonctionnalité
    - `🐛 fix:` correction de bug
    - `📝 docs:` documentation
    - `✅ test:` ajout ou mise à jour de tests
    - `📦 build:` build, dépendances, packaging
    - `♻️ refactor:` refactorisation
    - `⚡ perf:` performance / optimisation mémoire
    - `💄 feat:` / `💄 style:` interface et design UI
    - `🔒 fix:` sécurité / confidentialité
    - `🔧 chore:` configuration, outillage, maintenance
    - `🔥 chore:` suppression de code ou de fichiers
  - Exemples : `✨ feat: conserver un seul sélecteur d’espaces`, `🐛 fix: préserver les onglets pendant la récupération`, `📝 docs: consigner les essais Windows`.
- Faire des commits atomiques en ne mettant en scène que les fichiers modifiés pour la tâche (jamais de fichiers temporaires ni de dossiers de build comme `rust-shell/target/`).
- Lancer la validation `rust-shell/` avant de commiter toute modification du navigateur.
