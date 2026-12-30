<p align="center">
  <img src="rust-shell/assets/chromanion-128.png" alt="Logo Chromanion" width="84" height="84" />
</p>

<h1 align="center">Chromanion</h1>

<p align="center">
  Navigateur web léger pour Windows conçu en <strong>Rust</strong> (<code>tao</code> + <code>wry</code> / WebView2), centré sur la maîtrise de la mémoire, les espaces de travail et la compatibilité avec les extensions Chrome Manifest V3.
</p>

---

## Pourquoi Chromanion ?

Chromanion repose sur un shell natif Rust (~2 Mo) s'appuyant sur le runtime système **Microsoft Edge WebView2**. Vous profitez de la compatibilité web moderne (vidéo, banques, Passkeys Windows) sans embarquer un second moteur de navigateur ni de compte obligatoire.

## Fonctionnalités

### Performance et mémoire
- **Chargement strictement à la demande** : au démarrage, seul l'onglet actif charge. Les onglets restaurés et ceux ouverts en arrière-plan (`Ctrl+clic`, clic milieu) restent en attente (**0 requête réseau, 0 RAM**) jusqu'à leur premier affichage.
- **Démarrage silencieux sans focus** : si la fenêtre s'ouvre réduite ou en arrière-plan, aucun onglet ne charge avant le premier focus.
- **Économiseur de mémoire automatique** : mise en veille des onglets inactifs après 30 minutes par défaut, plafond LRU optionnel et protection automatique de l'onglet actif, des onglets épinglés et des onglets lisant de l'audio (détection Windows native).
- **Gestionnaire de tâches intégré** (`chromanion://tasks`) pour suivre la mémoire utilisée par fenêtre et par onglet.

### Espaces de travail et navigation
- **Espaces (`Workspaces`) à session partagée** : organisez vos onglets par contexte avec nom, couleur et icône/emoji, tout en partageant connexions et cookies.
- **Dispositions flexibles** : barre latérale gauche (par défaut, repliable avec `Ctrl+B`), barre latérale droite ou barre supérieure, commutables à chaud sans recharger les pages ; affichage des espaces en sélecteur compact ou en rail d'icônes.
- **Outils de productivité** : vue scindée (Split View), Aperçu Éclair modal, glisser-déposer et détachement d'onglets, palette de commandes, recherche dans la page et raccourcis clavier personnalisables.
- **Nouvel onglet personnalisable** : fonds d'écran intégrés ou locaux, raccourcis rapides et horloge.

### Extensions Chrome (Manifest V3)
- **Support natif + pont Rust `chrome.*`** : installation en un clic depuis le Chrome Web Store ou depuis un dossier local décompressé.
- **Intégration barre d'outils** : icônes, badges en temps réel, menus contextuels et popups d'extensions (testé notamment avec Bitwarden).

### Confidentialité, outils et intégration Windows
- **Bloqueur de publicités et traqueurs natif en Rust** (EasyList, EasyPrivacy, Liste FR) avec compteur par onglet et liste blanche par domaine.
- **Sécurité et confidentialité** : protection contre le pistage, Microsoft Defender SmartScreen configurable, mode HTTPS uniquement, navigation privée, inspecteur de site et effacement automatique à la fermeture.
- **Gestion complète** : favoris, historique, téléchargements, gestionnaire local de mots de passe chiffré (`chromanion://passwords`), capture d'écran intégrée, DevTools, hub média / Picture-in-Picture et import direct depuis Chrome, Firefox ou Opera GX.
- **Intégration Windows native** : suivi automatique du thème système clair/sombre, Passkeys Windows, navigateur par défaut (`http`, `https`, `.html`, `.pdf`) et mises à jour automatiques vérifiées par SHA-256 via GitHub Releases.

## Installation (Windows x64)

**Prérequis :** Windows 10 ou Windows 11 (x64) avec Microsoft Edge WebView2 Runtime (préinstallé sur Windows 11).

Téléchargez la dernière version depuis la page [GitHub Releases](https://github.com/Seapalm-pro/chromanion/releases) :
- **Installateur Windows (recommandé)** : `ChromanionSetup-<version>-x64.exe` — installation utilisateur sans UAC (ou administrateur), association comme navigateur par défaut et mises à jour automatiques.
- **Version portable** : `ChromanionPortable-<version>-x64.zip` — décompressez et lancez `chromanion-shell.exe`.

## Pages internes

| Adresse | Description |
| --- | --- |
| `chromanion://newtab` | Page Nouvel onglet personnalisable |
| `chromanion://settings` | Paramètres (mémoire, apparence, confidentialité, raccourcis, import, mises à jour) |
| `chromanion://extensions` | Gestion et installation des extensions Chrome MV3 |
| `chromanion://bookmarks` | Gestionnaire de favoris |
| `chromanion://history` | Historique de navigation |
| `chromanion://downloads` | Gestionnaire de téléchargements |
| `chromanion://passwords` | Gestionnaire local de mots de passe et saisie automatique |
| `chromanion://tasks` | Gestionnaire de tâches et suivi mémoire |
| `chromanion://about` | Version, métadonnées de compilation et runtime WebView2 |

## Compiler depuis les sources

**Prérequis :**
- [Rust](https://www.rust-lang.org/tools/install) (toolchain `x86_64-pc-windows-msvc`, Rust 1.92+)
- [Node.js 22+](https://nodejs.org/) (pour les tests d'intégration)

```powershell
cd rust-shell

# Compiler le binaire optimisé
cargo build --release

# Lancer Chromanion
.\target\release\chromanion-shell.exe
```

### Exécuter les tests

Les scripts de vérification tournent en mode silencieux par défaut (`CHROMANION_SHELL_HEADLESS=1`, sans afficher de fenêtre).

```powershell
cd rust-shell

# Tests unitaires Rust
cargo test

# Tests d'intégration sur le binaire release
node tests/verify-deferred.mjs
node tests/verify-unfocused-startup.mjs
node tests/verify-memory-saver.mjs
node tests/verify-extension-bridge.mjs
node tests/verify-adblock.mjs
node tests/verify-os-integration.mjs
```

### Générer l'installateur Windows

Voir [`rust-shell/installer/README.md`](rust-shell/installer/README.md) pour compiler l'installateur Inno Setup 6, l'archive portable et les manifestes Winget.

## Structure du dépôt

```text
rust-shell/
├── src/                # Cœur Rust, runtime multi-WebView, pont d'extensions, bloqueur de pubs
│   ├── runtime/        # Boucle d'événements, fenêtres, cycle de vie des onglets, IPC
│   ├── extensions/     # Chargeur WebView2, pont HTTP/SSE et shim chrome.*
│   └── ui/             # Interface du shell assemblée à la compilation (HTML/CSS/JS)
├── assets/             # Icônes et ressources embarquées
├── installer/          # Script Inno Setup 6 et packaging release/Winget
└── tests/              # Suite de tests d'intégration temps réel
```
