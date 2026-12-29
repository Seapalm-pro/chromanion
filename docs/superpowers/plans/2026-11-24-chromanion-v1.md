# Plan d’implémentation de Chromanion V1

> Pour l’exécution, suivre `executing-plans` en session ou `subagent-driven-development` par lot. Cocher les étapes après vérification.

Le [compte rendu Windows](../../validation-windows.md) indique les scénarios réellement exécutés, les versions comparées et les résultats. Les preuves réseau utilisent un serveur local et le binaire exporté. Les tests de modèle et d’interface utilisent les lanceurs natifs de Chromium.

**Objectif.** Livrer un navigateur Windows x64 dans lequel on peut garder plusieurs espaces ouverts tout en choisissant exactement quand une page démarre.

**Architecture.** Partir d’une révision stable du navigateur Chromium. Étendre sa gestion native des onglets et des sessions. Un espace appartient à une fenêtre du profil partagé. La présentation de la barre d’onglets et le thème peuvent changer indépendamment des pages.

**Technologies.** C++, Chromium Views, WebUI pour les réglages existants, GN, depot_tools, tests navigateur Chromium et serveur HTTP local de test.

**Spécification.** [Conception validée](../specs/2026-11-24-chromanion-design.md)

## Contraintes communes

- Windows x64, profil Chromanion distinct, installation d’extensions depuis leur fiche publique sur le Chrome Web Store.
- Trois positions pour les onglets : haut, gauche, droite. Apparence native, sobre, synchronisée avec le thème de Windows au démarrage et à chaud.
- Cookies et extensions partagés entre espaces du même profil. Navigation privée éphémère. Un onglet web en attente ne contacte pas sa destination avant son premier affichage.

## Points à éprouver

La restauration d’une fenêtre réduite relève du lot 2, une URL remplacée par une extension du lot 2, une interruption pendant un déplacement du lot 3, la restauration d’une ancienne session du lot 3 et une bascule clair/sombre pendant la saisie du lot 4.

## Organisation des fichiers

Dans ce dépôt, prévoir `chromium/revision.txt` (SHA amont), `chromium/args.gn` (configuration x64) et `chromium/patches/` (une série ordonnée de correctifs). Documenter dans le README la synchronisation, l’application des correctifs et la compilation à partir d’un checkout Chromium séparé. Chaque correctif embarque le code et les tests associés. Ce choix permet de reconstruire le fork tout en gardant ce dépôt léger.

Les chemins qui suivent sont relatifs aux sources Chromium. Repérer sur le SHA retenu les cibles GN et les implémentations réellement actives : restauration dans `chrome/browser/sessions/`, navigation et vues dans `chrome/browser/ui/`, extensions dans `chrome/browser/extensions/api/tabs/`, réglages dans `chrome/browser/resources/settings/`. Enregistrer les chemins précis dans les correctifs du premier lot qui les utilise.

## 1. Obtenir un navigateur identifiable et installer une extension du Store

- [x] Choisir la révision correspondant à une version stable Windows x64, enregistrer son SHA et vérifier les prérequis de cette révision. Construire la référence amont avec `gn gen out/Reference` puis `autoninja -C out/Reference chrome`. Conserver les mêmes options de compilation pour la comparaison finale. [Guide de compilation Windows](https://chromium.googlesource.com/chromium/src/+/main/docs/windows_build_instructions.md)
- [ ] Préparer le premier correctif pour le nom du produit et le chemin de profil Windows. Depuis un checkout propre au SHA épinglé, appliquer la série, générer `out/Chromanion` avec les arguments enregistrés et construire la cible `chrome`. Lancer normalement et vérifier dans `chrome://version` que le profil par défaut appartient à Chromanion. Vérifier la coexistence avec un profil Chromium témoin.
- [x] Depuis le vrai Store, installer une extension Manifest V3 avec une action observable sur une page. Vérifier les permissions, exercer l’action, redémarrer avec le même profil, exercer de nouveau l’action puis désinstaller. Consigner version du navigateur, identifiant de l’extension et résultat. Si le parcours échoue, identifier l’étape exacte avant d’engager le travail d’interface. Livrable : premier binaire et procédure reproductible.

## 2. Différer la navigation jusqu’au premier affichage

- [ ] Créer la suite `ChromanionDeferredTabBrowserTest` dans `chrome/browser/ui/tabs/chromanion_deferred_tab_browsertest.cc`. Avec vingt URL uniques, pages non cachables, balises de script et compteurs de requêtes par destination, vérifier `documents_visités == 1` et `requêtes_des_19_autres == 0` après restauration. Avancer les délais du chargeur de fond. Vérifier la régression sur la référence.
- [x] Raccorder la restauration, les ouvertures en arrière-plan et la première activation au cycle de navigation natif. Conserver l’identité de l’onglet, son historique et le contexte de navigation requis. Utiliser le titre et l’icône du cache local ou l’adresse et une icône générique. Écarter les destinations en attente du préchargement, y compris celui des aperçus. Préserver les confirmations natives de renvoi de formulaire.
- [ ] Tester Ctrl+clic et clic milieu, puis survol, épinglage, déplacement et fermeture. Le serveur doit compter zéro requête pour la destination fermée. Pour un autre onglet, sélectionner au clavier puis revenir dessus : une seule navigation. Restaurer deux fenêtres dont une réduite : la seconde destination attend l’activation réelle de sa fenêtre.
- [ ] Tester une extension qui fait `tabs.create({active:false})`, remplace la destination par `tabs.update`, puis active l’onglet. Contrôler l’ID stable, zéro requête pour l’ancienne destination et une navigation vers la nouvelle au premier affichage. Tester la fermeture par l’extension avant activation. Construire `browser_tests` et lancer `out/Chromanion/browser_tests.exe --gtest_filter=ChromanionDeferredTabBrowserTest.*`. Livrable : correctif avec tous ces tests au vert.

## 3. Conserver les espaces et leurs onglets par fenêtre

- [ ] Écrire `ChromanionWorkspaceBrowserTest` dans `chrome/browser/ui/tabs/chromanion_workspace_browsertest.cc`. Créer trois espaces, y répartir vingt onglets, donner un nom à chacun et choisir un onglet actif par espace. Vérifier les noms, l’ordre et les sélections après redémarrage. Vérifier qu’une ancienne session sans espaces retrouve tous ses onglets dans un espace initial.
- [x] Ajouter au modèle de fenêtre les identifiants stables des espaces, leur nom, l’espace courant et les sélections mémorisées. Associer chaque onglet natif à un espace et conserver ces associations avec les données de session. Proposer les commandes créer, renommer, sélectionner et déplacer. Au changement d’espace, présenter directement sa sélection mémorisée pour éviter toute activation intermédiaire.
- [ ] Rejouer la preuve réseau du lot 2 avec les trois espaces réels. Au premier changement d’espace, une seule nouvelle page démarre. Tester le cookie partagé, le brouillon et la lecture audio en cours pendant un aller-retour. Interrompre et restaurer pendant un déplacement : l’onglet doit exister une seule fois, dans un espace valide. Vérifier la disparition des données privées à la fermeture de la dernière fenêtre privée.
- [x] Exécuter les deux suites navigateur. Livrable : correctif de session qui conserve la preuve de chargement différé.

## 4. Présenter les trois dispositions dans le thème système

- [ ] Écrire `ChromanionAppearanceBrowserTest` dans `chrome/browser/ui/views/tabs/chromanion_appearance_browsertest.cc`. Vérifier les préférences de position au redémarrage. Préparer un champ en cours de saisie et un onglet en attente : changer de disposition ou de thème doit préserver le texte, le focus, l’onglet actif et le compteur réseau.
- [x] Intégrer un seul sélecteur d’espace avec le nom actif : en tête de la barre horizontale ou en haut de la colonne latérale. Réutiliser les vues Chromium pour l’ordre, le déplacement et le focus des onglets. Ajouter la position droite si la révision épinglée le nécessite. Exposer le choix de position dans Apparence et vérifier l’accès aux réglages natifs de recherche, démarrage, téléchargements, confidentialité et permissions.
- [x] Utiliser les couleurs sémantiques et les contrôles natifs pour la fenêtre, les menus et le sélecteur. Suivre la préférence d’applications de Windows dès la première peinture et lors de ses changements. Utiliser le libellé, la forme de sélection et l’anneau de focus pour distinguer l’espace courant, l’onglet actif et la cible clavier. Garder la bascule d’espace immédiate.
- [ ] Exécuter la suite puis vérifier visuellement haut, gauche et droite en clair et en sombre. Basculer le thème Windows avec la fenêtre ouverte, contrôler les menus, les paramètres, le contraste élevé et les noms accessibles au clavier. Refaire le parcours réel du Store avec les onglets verticaux et plusieurs espaces. Livrable : interface utilisable dans les six combinaisons.

## 5. Mesurer la légèreté et éprouver une mise à jour

- [x] Sur la même machine, avec des profils de test équivalents et les mêmes pages locales, comparer les deux binaires du lot 1, en reconstruisant Chromanion avec tous les correctifs. Mesurer le démarrage jusqu’à la première page utilisable, la mémoire privée de l’ensemble des processus et le CPU au repos. Consigner les conditions, la médiane de cinq lancements et les valeurs pour un onglet visité sur vingt, puis vingt sur vingt.
- [x] Réappliquer les correctifs sur la révision stable corrective suivante et construire le navigateur. Ouvrir une copie du profil V1, rejouer les trois suites, vérifier les espaces, la position, l’extension installée et le premier affichage. Documenter la procédure et les résultats dans le README avant toute diffusion. Livrable : mesures de référence, budget de régression fondé sur les mesures et procédure de livraison d’un correctif de sécurité.
