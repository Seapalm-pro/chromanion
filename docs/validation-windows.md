# Validation de Chromanion sous Windows

Essais du 24 novembre 2026 avec Chromanion et Chromium **158.0.8127.89**, construits sur la même machine Windows x64 à partir de la révision `1de57fa19722fa6d6841d4f596c394d015580656` et des mêmes [options GN](../chromium/args.gn). La distribution locale de Chromanion est un dossier autonome d’environ **601 Mio**. La copie versionnée testée est `C:\chromanion\releases\158.0.8127.89\chrome.exe`. Les mises à jour se font par reconstruction.

## Onglets et espaces

- **Restauration.** Vingt pages locales non cachables sont réparties dans trois espaces. Dix secondes après la relance, le serveur a reçu la navigation, le script et l’icône de la seule page affichée. Les dix-neuf autres n’ont envoyé aucune requête. La sélection d’une deuxième page a entraîné exactement une navigation supplémentaire. Sur le même scénario, Chromium de référence a chargé dix-neuf documents en dix secondes.
- **Session partagée.** Après relance, le test a retrouvé les noms des espaces, l’ordre de leurs onglets et l’icône locale d’un onglet dormant. Le serveur a reçu dans un autre espace le cookie HTTP-only posé avant la fermeture.
- **Ouverture en arrière-plan.** Le clic milieu, Ctrl+clic et une extension Manifest V3 ont créé des onglets en attente. L’extension a aussi déplacé, épinglé, remplacé et fermé des onglets. Une destination remplacée ou fermée avant sélection n’a reçu aucune requête.
- **Plusieurs fenêtres.** La fenêtre inactive a attendu son activation. Un second test a réduit une vraie fenêtre Windows, relancé le navigateur, fermé la fenêtre avant de la visiter, puis l’a rouverte depuis l’historique. Sa page a conservé `history.state` et a navigué une seule fois.
- **Interruption.** Après l’arrêt forcé du processus de test immédiatement après un déplacement entre espaces, l’onglet est revenu en un seul exemplaire dans un espace existant. Le contrôle couvre aussi le déplacement du dernier onglet d’un espace. Sa page est restée en attente jusqu’à la sélection. Le dernier déplacement peut encore être en cours d’écriture au moment de l’arrêt.

## Interface, profil et extensions

Les tests natifs vérifient la sélection du dernier onglet visité, le renommage depuis le sélecteur visible, la conservation de la saisie et du focus, ainsi que le changement de position. Six captures du navigateur rendu couvrent le haut, la gauche et la droite en clair et en sombre. Le test de thème envoie les changements par le fournisseur de préférences système de test de Chromium. Le réglage global de Windows est resté celui de l’utilisateur. Le test WebUI a aussi vérifié la préférence droite après un redémarrage.

Un lancement avec un dossier local Windows temporaire a créé `Chromanion\User Data` à côté d’un dossier témoin `Chromium`. Le parcours du **vrai Chrome Web Store** a utilisé un profil isolé. Après consentement dans la boîte native, le Store et le gestionnaire d’extensions ont reconnu **Dark Reader 4.9.135** (`eimadpbcbfnmbkopoojfekhnkhdbieeh`). Après relance, l’extension était toujours activée et a appliqué son thème à une page de test. La désinstallation a été confirmée sur une copie distincte et l’absence de l’extension a été vérifiée dans son gestionnaire.

Le contrôle visuel couvre les six combinaisons clair/sombre et haut/gauche/droite. Le contraste élevé de Windows, le parcours complet au lecteur d’écran et la continuité d’une lecture audio pendant une bascule d’espace restent à vérifier sur poste.

## Allègement et icônes d’espace

Le scénario `--lightweight` a vérifié que la section **Vous et Google** ne propose plus de profil, de connexion ni de synchronisation, et que les fonctions d’IA et d’achat de Google sont désactivées au démarrage. Les captures natives montrent la barre d’outils sans bouton de profil. Le test `ChromanionVisualTest.WorkspaceSelectorIcons` capture le sélecteur avec un emoji en haut et dans la barre latérale repliée, ainsi que son menu : espaces en tête, espace affiché coché, nombre d’onglets par espace. Les douze scénarios de chargement à la demande, d’espaces et d’apparence passent toujours après ces changements.

## Mise à jour

Le test a ouvert le même profil successivement avec les exécutables Chromanion **158.0.8127.88** puis **158.0.8127.89**. Il a été joué avec un profil créé sur la première version, puis avec une copie du profil contenant Dark Reader. Dans ce second cas, l’installation initiale de l’extension avait été faite en `.89`, avant copie puis passage par la `.88`. Le contrôle porte sur les espaces, l’ordre des onglets, le cookie, la barre à droite, les requêtes et l’état de l’extension. La [procédure de reconstruction et de mise à jour](../README.md#intégrer-une-version-corrective-de-chromium) donne les commandes.

## Mesures de ressources

AMD Ryzen 7 7800X3D, 16 processeurs logiques, 31,1 Gio de RAM, Windows 11 build 26300. Chaque mesure porte sur cinq nouveaux processus navigateur, avec le cache Windows disponible, sans compilation concurrente. Le scénario `--measure` utilise vingt petites pages de même origine servies en boucle locale, en mode headless. Le chronomètre s’arrête après deux rappels de rendu de la page affichée. La mémoire est la somme des octets privés des processus du navigateur. Le CPU est mesuré sur trois secondes après huit secondes sans requête et exprimé en pourcentage d’un cœur.

| Médiane de cinq relances | Chromanion | Chromium de référence |
| --- | ---: | ---: |
| Première page affichée | 509 ms | 423 ms |
| Pages chargées spontanément | 1 / 20 | 20 / 20 |
| Mémoire après restauration | 302 Mio | 783 Mio |
| CPU après restauration | 2,31 % | 3,24 % |
| Mémoire après visite des vingt pages | 809 Mio | 817 Mio |
| CPU après visite des vingt pages | 4,44 % | 1,44 % |

Le chargement différé économise **481 Mio** sur cette restauration. Après visite des vingt pages, les empreintes mémoire se rapprochent. Les valeurs de CPU varient selon les relances.

Pour les prochaines compilations sur cette machine, conserver le critère strict d’une page chargée sur vingt. Les maxima observés arrondis au palier supérieur donnent des seuils d’enquête pour la médiane de cinq essais de **525 ms** au démarrage, **310 Mio** après restauration et **825 Mio** après visite des vingt pages. Répéter la comparaison avec le binaire amont si l’un de ces seuils est dépassé. Les mesures individuelles sont enregistrées dans [les résultats bruts](mesures-windows.json).
