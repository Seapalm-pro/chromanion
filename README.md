# Chromanion

> **Nouvelle architecture active (Shell Rust + WebView2) :** Chromanion a basculé du fork Chromium (archivé ci-dessous, trop lourd à maintenir) vers un **shell Rust léger (~2 Mo)** dans [`rust-shell/`](rust-shell/) avec espaces, chargement au premier affichage (y compris 0 chargement sans focus au démarrage), économiseur de mémoire automatique, page `chromanion://settings` et pont natif d'extensions Chrome MV3 (validé avec Bitwarden).
>
> - Guide & lancement : [`rust-shell/README.md`](rust-shell/README.md)
> - Décisions d'architecture, invariants & chantiers parallèles : [`docs/ARCHITECTURE-RUST-SHELL.md`](docs/ARCHITECTURE-RUST-SHELL.md)
> - Consignes pour les agents : [`AGENTS.md`](AGENTS.md)

---

## Archive : ancien prototype basé sur un fork Chromium

Navigateur Windows x64 basé sur Chromium. La [conception](docs/superpowers/specs/2026-11-24-chromanion-design.md) et le [plan d’implémentation](docs/superpowers/plans/2026-11-24-chromanion-v1.md) décrivent les espaces à session partagée, les onglets chargés à la demande et les dispositions haut, gauche et droite.

Les [résultats de validation Windows](docs/validation-windows.md) couvrent le chargement des onglets, le parcours réel du Store et les mesures face à Chromium.

## Utilisation

Le bouton **Espaces** de la barre d’onglets permet de créer un espace, de le renommer et de retrouver ses onglets. Lors de la première création, les onglets ordinaires déjà ouverts sont réunis dans **Espace principal**. Le menu contextuel d’un onglet permet de le déplacer vers le groupe correspondant à l’espace voulu. Tous les espaces du même profil partagent les connexions aux sites, y compris entre fenêtres.

Le sélecteur se présente comme une liste déroulante : une pastille avec l’icône de l’espace actif, son nom et un chevron. Dans la barre latérale, il occupe toute la largeur à côté du bouton de repli. Repliée, la barre garde l’icône seule. Dans le menu, l’espace affiché est coché et chaque entrée indique son nombre d’onglets. **Personnaliser l’espace…** ouvre un éditeur qui applique immédiatement le nom, l’une des neuf couleurs et l’icône : 143 pictogrammes Windows (Segoe Fluent Icons) dessinés dans la couleur de l’espace, 96 emoji, n’importe quel autre emoji saisi ou choisi avec Windows + . dans le champ **Autre emoji**, ou une image PNG importée. Le panneau liste les onglets de l’espace sans en-tête de groupe, et les espaces n’apparaissent pas dans la barre de favoris. L’icône est enregistrée en tête du nom du groupe d’onglets sous-jacent, ce qui la fait suivre la session. Une image importée est réduite à 64 px et conservée dans les préférences du profil.

Fermer le dernier onglet de l’espace affiché ne supprime pas l’espace : un nouvel onglet le remplace. **Supprimer l’espace…**, dans le menu du sélecteur, le supprime après confirmation et ferme ses onglets.

Chromanion n’utilise qu’un profil, sans compte Google : pas de bouton de profil, de sélecteur de profils, de mode invité ni de connexion ou de synchronisation. La navigation privée reste disponible. Les fonctions d’IA de Google (Gemini, « Aidez-moi à écrire », Google Lens, mode IA, recherche dans l’historique par IA), les fonctions d’achat (suivi des prix, réductions, module panier) et les bulles d’aide ou de promotion sont désactivées. Ces fonctions ne peuvent pas être réactivées depuis `chrome://flags`. L’interface dit « Chromanion » partout où Chromium disait « Chromium » : le nom est remplacé à la compilation dans toutes les langues, sauf dans les mentions légales (« The Chromium Authors », licences). Google reste le moteur de recherche par défaut. La navigation sécurisée reste active sans le nom de Google ; la traduction Google, le correcteur orthographique en ligne, la barre Google de la page Nouvel onglet et les raccourcis Google Wallet et Compte Google sont retirés.

Par défaut, les onglets sont dans une barre latérale à gauche. Dans **Paramètres → Apparence**, choisir la barre du haut ou la barre latérale. En mode latéral, **Afficher les onglets à droite** permet de changer de côté. Le bouton en haut à gauche du panneau le réduit à une colonne d’icônes, fenêtre par fenêtre. Avec **Développer automatiquement les onglets au passage du pointeur**, la barre repliée se déplie tant que la souris la survole. L’apparence par défaut suit Windows. Le réglage de démarrage permet de choisir entre la reprise de session, un nouvel onglet et des pages définies.

Pour installer une extension, ouvrir sa fiche sur le **Chrome Web Store** et utiliser **Ajouter à Chromanion…** dans le bandeau du navigateur. Chromanion récupère le manifeste auprès du Store, vérifie les règles du profil et présente la boîte de dialogue de permissions de Chromium. L’extension installée se gère dans `chrome://extensions`.

Pour économiser la mémoire, l’économiseur de mémoire est actif et agressif par défaut : un onglet d’arrière-plan est déchargé après 30 minutes. La page **Paramètres → Ressources** ajoute trois limites désactivées par défaut :

- **Limiteur de RAM** : au-delà de la limite en Go, les onglets d’arrière-plan les moins récemment utilisés sont déchargés. Les onglets visibles, actifs, épinglés ou qui jouent du son sont protégés ; la **limite stricte** n’attend pas qu’un onglet soit caché depuis 10 minutes.
- **Limiteur de processeur** : au-delà du pourcentage choisi, les onglets cachés les plus actifs sont gelés jusqu’à ce que l’usage redescende. L’onglet affiché n’est jamais ralenti.
- **Limiteur de réseau** : plafonne le débit de téléchargement et d’envoi de tout le navigateur.

La page affiche aussi la mémoire, le processeur et le débit utilisés, ainsi que les cinq onglets les plus gourmands, avec un bouton pour les fermer.

**Paramètres → Vous et Chromanion → Importer des favoris et des paramètres** propose chaque profil de **Google Chrome** installé : historique, favoris, mots de passe et extensions du Chrome Web Store. Fermer Chrome avant l’import. Chrome chiffre désormais la plupart des mots de passe avec une clé liée à son propre exécutable (« v20 ») qu’aucun autre programme ne peut lire : le bilan de l’import indique combien n’ont pas pu être repris et ouvre l’import CSV. Les exporter depuis Chrome (**Paramètres → Mots de passe → Exporter**), puis importer le fichier. Chaque extension demande la confirmation habituelle de ses autorisations.

Pour ouvrir les fichiers `.html` ou les liens avec Chromanion, l’installer avec l’installateur (voir plus bas) puis le choisir dans **Paramètres Windows → Applications → Applications par défaut**. Windows refuse de retenir un navigateur qui n’est pas installé, comme la version compilée dans `out\Chromanion`.

## Compiler sur Windows

La base est Chromium **158.0.8127.89**. Le SHA exact est dans [revision.txt](chromium/revision.txt). Prévoir Visual Studio Build Tools 2026 avec MSVC x64, MFC/ATL, le Windows SDK 10.0.28000.2270 et ses Debugging Tools. [Prérequis de la révision épinglée](https://chromium.googlesource.com/chromium/src/+/1de57fa19722fa6d6841d4f596c394d015580656/docs/windows_build_instructions.md)

Depuis le dépôt Chromanion, ouvrir PowerShell et préparer un dossier de travail dédié. Les variables d’environnement ci-dessous s’appliquent à ce terminal. Pour la première installation :

```powershell
$repo = (Get-Location).Path
$checkout = 'C:\chromanion'
$revision = (Get-Content -Raw "$repo\chromium\revision.txt").Trim()
$env:DEPOT_TOOLS_WIN_TOOLCHAIN = '0'
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$env:vs2026_install = & $vswhere -latest -products '*' -version '[18.0,19.0)' -requires Microsoft.VisualStudio.Component.VC.ATLMFC Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $env:vs2026_install) { throw 'Build Tools 2026 avec C++ x64 et MFC/ATL requis' }
$env:Path = "$checkout\tools\depot_tools;$env:Path"
New-Item -ItemType Directory -Force "$checkout\tools" | Out-Null
git clone https://chromium.googlesource.com/chromium/tools/depot_tools.git "$checkout\tools\depot_tools"
Set-Location $checkout
gclient config --name=src --unmanaged https://chromium.googlesource.com/chromium/src.git
gclient sync --no-history --revision "src@$revision"
if ($LASTEXITCODE) { throw 'Échec de la synchronisation Chromium' }
Set-Location "$checkout\src"
if ((git rev-parse HEAD) -ne $revision) { throw 'Révision Chromium inattendue' }
```

Pour construire la référence à comparer, avant d’appliquer les correctifs :

```powershell
New-Item -ItemType Directory -Force out\Reference | Out-Null
Copy-Item "$repo\chromium\args.gn" out\Reference\args.gn
gn gen out\Reference
if ($LASTEXITCODE) { throw 'Échec de génération de la référence' }
autoninja -C out\Reference chrome
if ($LASTEXITCODE) { throw 'Échec de compilation de la référence' }
```

Sur les sources propres au SHA épinglé, appliquer la série une fois, puis construire Chromanion :

```powershell
& "$repo\chromium\apply.ps1" -Source "$checkout\src"
New-Item -ItemType Directory -Force out\Chromanion | Out-Null
Copy-Item "$repo\chromium\args.gn" out\Chromanion\args.gn
gn gen out\Chromanion
if ($LASTEXITCODE) { throw 'Échec de génération de Chromanion' }
autoninja -C out\Chromanion chrome
if ($LASTEXITCODE) { throw 'Échec de compilation de Chromanion' }
.\out\Chromanion\chrome.exe
```

Dans `chrome://version`, le chemin de profil par défaut attendu sur Windows se trouve sous `%LOCALAPPDATA%\Chromanion\User Data`. Le premier essai du Store se fait sur ce profil en ouvrant une fiche publique, en acceptant les permissions, puis en vérifiant l’action de l’extension avant et après redémarrage et sa désinstallation.

Pour obtenir un dossier prêt à lancer, exécuter la commande suivante avec une destination neuve. Le script utilise le manifeste de distribution Windows de Chromium et applique l’autorisation de lecture et d’exécution des sous-processus isolés au dossier exporté.

```powershell
& "$repo\chromium\export.ps1" -Source "$checkout\src" -Destination "$checkout\app"
```

Pour partager Chromanion, construire l’installateur Windows de Chromium. Il installe le navigateur pour l’utilisateur courant dans `%LOCALAPPDATA%\Chromanion\Application`, crée les raccourcis et l’entrée **Applications installées** permettant la désinstallation :

```powershell
autoninja -C out\Chromanion mini_installer
Copy-Item out\Chromanion\mini_installer.exe "$checkout\releases\Chromanion-$((Get-Item out\Chromanion\chrome.exe).VersionInfo.ProductVersion)-installer.exe"
```

L’installateur n’est pas signé : Windows SmartScreen affiche « Éditeur inconnu » au premier lancement (**Informations complémentaires → Exécuter quand même**). Les mises à jour se font en réinstallant une version plus récente.

## Vérifier le premier affichage

Depuis le dépôt Chromanion, ces tests Node.js (22 ou supérieur) ouvrent le binaire indiqué dans un profil temporaire. Un serveur HTTP sur la boucle locale enregistre les navigations, les requêtes des scripts et les icônes.

```powershell
node tests/restore-on-display.mjs C:\chromanion\src\out\Chromanion\chrome.exe
node tests/restore-on-display.mjs C:\chromanion\src\out\Chromanion\chrome.exe --background-link
node tests/restore-on-display.mjs C:\chromanion\src\out\Chromanion\chrome.exe --ctrl-click
node tests/restore-on-display.mjs C:\chromanion\src\out\Chromanion\chrome.exe --pending-restart
node tests/restore-on-display.mjs C:\chromanion\src\out\Chromanion\chrome.exe --extension
node tests/restore-on-display.mjs C:\chromanion\src\out\Chromanion\chrome.exe --two-windows
node tests/restore-on-display.mjs C:\chromanion\src\out\Chromanion\chrome.exe --minimized-restore
node tests/restore-on-display.mjs C:\chromanion\src\out\Chromanion\chrome.exe --crash-move
node tests/restore-on-display.mjs C:\chromanion\src\out\Chromanion\chrome.exe --crash-last-member
node tests/restore-on-display.mjs C:\chromanion\src\out\Chromanion\chrome.exe --default-startup
node tests/restore-on-display.mjs C:\chromanion\src\out\Chromanion\chrome.exe --workspace-restore
node tests/restore-on-display.mjs C:\chromanion\src\out\Chromanion\chrome.exe --appearance
node tests/restore-on-display.mjs C:\chromanion\src\out\Chromanion\chrome.exe --lightweight
node tests/restore-on-display.mjs C:\chromanion\src\out\Chromanion\chrome.exe --resources
```

Le premier test prépare vingt onglets, ferme le navigateur proprement, restaure sa session puis sélectionne un deuxième onglet. Le deuxième ouvre un lien au clic milieu et vérifie que la première requête arrive lors de sa sélection. Le troisième répète ce scénario avec un redémarrage avant la sélection. Le quatrième vérifie les API de création, modification, fermeture et activation d’onglets depuis une extension Manifest V3. Le cinquième restaure deux fenêtres en comptant les requêtes de la fenêtre inactive.

`--default-startup` contrôle le démarrage avec les préférences par défaut. `--workspace-restore` répartit les vingt pages dans trois espaces nommés, vérifie leur ordre après relance et contrôle le partage d’un cookie entre deux espaces.

`--appearance` utilise les contrôles de la page Apparence, bascule entre les trois dispositions et vérifie leur persistance sans réveiller la page laissée en arrière-plan.

`--lightweight` vérifie que la section **Vous et Google** des paramètres ne propose plus de profil ni de compte et que les fonctions d’IA et d’achat de Google sont désactivées au démarrage.

`--resources` ouvre **Paramètres → Ressources**, attend les mesures en direct et vérifie qu’aucune page des paramètres ne mentionne « Chromium ». Avec `CHROMANION_QA_IMAGE_DIR`, il en enregistre une capture.

`--minimized-restore` ouvre deux fenêtres Windows. Il réduit la seconde, relance le navigateur, ferme cette fenêtre avant de la visiter et la rouvre depuis l’historique. Il vérifie la conservation de `history.state` et compte les requêtes de sa page.

`--crash-move` déplace un onglet jamais visité entre deux espaces puis interrompt le processus du navigateur de test. Après récupération, il vérifie que l’onglet existe une seule fois dans un espace valide et attend toujours sa première sélection. La variante `--crash-last-member` déplace le dernier onglet de l’espace d’origine.

Pour comparer deux binaires sur une machine au repos, utiliser le même script avec `--measure`. Il effectue cinq relances avec le cache OS disponible sur vingt pages de même origine locale. Le démarrage est chronométré jusqu’à la réponse de la page active après deux rappels de rendu. Après huit secondes sans requête, le test mesure le CPU pendant trois secondes et relève la mémoire privée cumulée en Mio. L’échantillon est repris si une page contacte le serveur pendant ces trois secondes. Le JSON contient les valeurs individuelles et les médianes après restauration, puis après visite des vingt onglets.

Les tests C++ utilisent les lanceurs natifs de Chromium. Depuis le répertoire `src` du checkout préparé :

```powershell
autoninja -C out\Chromanion chrome/test:chromanion_tab_tests chrome/test:chromanion_browser_tests
.\out\Chromanion\chromanion_tab_tests.exe --gtest_filter=TabStripModelTest.WorkspaceReturnsToLastVisitedPage:ChromanionStoreTest.*
.\out\Chromanion\chromanion_browser_tests.exe --gtest_filter=ChromanionWorkspaceFeatureOffTest.*:VerticalTabStripRegionViewTest.PositionChangesKeepPageAndInput:VerticalTabStripRegionViewTest.WorkspaceRenameUsesVisibleAnchor:VerticalTabStripRegionViewTest.WorkspaceIconLivesInTitle:BrowserWidgetColorProviderTest.SystemAppearancePreservesInput --test-launcher-jobs=1
```

Pour capturer les six dispositions natives et le sélecteur d’espaces avec son menu, définir `CHROMANION_QA_IMAGE_DIR` sur un dossier de sortie et lancer `chromanion_browser_tests.exe --gtest_filter=ChromanionVisualTest.* --enable-pixel-output-in-tests`.

Les icônes de Chromanion sont produites à partir de [chromium/branding/chromanion.png](chromium/branding/chromanion.png). Après modification de l’image, exécuter `python chromium\branding\icons.py C:\chromanion\src` (Pillow requis), puis régénérer le correctif du logo.

## Intégrer une version corrective de Chromium

Relever le SHA de la version stable Windows dans [ChromiumDash](https://chromiumdash.appspot.com/releases?platform=Windows). Dans une branche de mise à jour de ce dépôt, modifier `chromium/revision.txt` et synchroniser un checkout dédié à ce SHA. Exécuter `chromium/apply.ps1 -Source <checkout> -Check`, adapter les correctifs dont le contexte a changé, puis construire le binaire avec les mêmes arguments GN.

Pour tester la migration, fermer la version précédente et copier son **profil de test**. Ouvrir la copie avec le nouveau binaire et `--user-data-dir=<copie>`. Contrôler les noms et l’ordre des espaces, le dernier onglet sélectionné, le côté de la barre et l’action d’une extension déjà installée. Rejouer les scénarios de chargement à la demande avant de distribuer le nouveau binaire. Une installation locale de développement reçoit ses correctifs en reconstruisant Chromanion à la révision validée.

Le scénario `node tests/restore-on-display.mjs <ancien-exe> --upgrade <nouvel-exe>` effectue cette répétition avec un profil neuf. Ajouter le chemin d’un profil de test fermé et l’identifiant d’une extension du Store pour vérifier aussi sa persistance. Le scénario travaille alors sur une copie temporaire.
