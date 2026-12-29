# Chromanion pour ordinateur

## Objectif

Organiser ses onglets par activité dans une même fenêtre, choisir leur position et retrouver son travail au redémarrage. Le nombre de pages qui démarrent doit dépendre de celles que la personne affiche, même si elle conserve des dizaines d’onglets. La première cible proposée est Windows x64.

## Base technique

Partir du navigateur Chromium sur une révision stable identifiée, avec un nom et un dossier de données propres à Chromanion. Conserver les composants natifs pour la navigation, les extensions, les paramètres et les onglets. Limiter les modifications aux espaces, à la disposition et au chargement à la demande pour faciliter l’intégration des correctifs de Chromium. Une application Electron demanderait de reconstruire une partie du navigateur et son API d’extensions couvre seulement une partie de celle de Chrome. [Documentation Electron](https://www.electronjs.org/docs/latest/api/extensions/)

## Espaces et session

Un espace regroupe des onglets au sein du même profil. Les espaces partagent les cookies, les connexions aux sites et les extensions. Chaque espace mémorise son nom, l’ordre de ses onglets et le dernier onglet affiché. L’utilisateur peut créer et renommer un espace, déplacer un onglet vers un autre espace et revenir à sa page en un geste. Déplacer un onglet conserve son historique et son état de chargement. La fermeture du navigateur et la récupération après incident doivent restaurer l’appartenance aux espaces avec les données de session natives. La navigation privée conserve les règles de confidentialité de Chromium.

## Premier affichage d’un onglet

Pour la V1, la proposition est de rattacher les espaces à leur fenêtre et de partager le profil entre fenêtres. Lors d’une restauration à plusieurs fenêtres, seule la fenêtre initialement au premier plan démarre sa page. Les autres attendent leur première activation. Tester aussi la restauration d’une fenêtre réduite.

- Au redémarrage, reconstruire la liste depuis les données locales. Dans la fenêtre affichée, seul l’onglet effectivement présenté peut démarrer. Le dernier onglet mémorisé de chaque autre espace attend que cet espace soit affiché.
- Un lien web ordinaire ouvert en arrière-plan, notamment au clic milieu ou avec Ctrl+clic sous Windows, crée immédiatement une entrée sélectionnable. Conserver la destination et le contexte de navigation nécessaire jusqu’au premier affichage. Pour une page jamais visitée, l’adresse peut servir de libellé et une icône générique suffit. Pour une page restaurée, réutiliser le titre et l’icône déjà en cache.
- Avant affichage, aucune navigation, exécution de script de la page ni requête au site pour rafraîchir une icône ou produire un aperçu. Survoler, réordonner, épingler, déplacer ou fermer un onglet en attente conserve cette propriété. Elle s’applique aussi aux onglets de l’espace courant. Les activités indépendantes d’une extension ou d’un site déjà ouvert relèvent du fonctionnement du profil partagé.
- Le premier affichage, au clavier ou à la souris, déclenche la navigation une fois. Lors d’un changement d’espace, seule la page qui devient visible peut ainsi démarrer. Une page déjà ouverte garde le comportement habituel de Chromium lorsqu’elle quitte l’écran, notamment pour une lecture audio ou un formulaire. Le changement d’espace ne commande aucun rechargement.
- Si une extension crée un onglet web inactif ou modifie l’URL d’un onglet encore en attente, la dernière destination demandée attend elle aussi le premier affichage. Vérifier ce parcours avec une extension de test qui crée, modifie puis active un onglet et contrôler les requêtes sur les deux destinations.
- Garder les entrées en attente hors des chemins de préchargement et de restauration automatique du navigateur. Examiner ces chemins sur la révision retenue et conserver les contrôles natifs de sécurité et de confirmation de renvoi de formulaire. Vérifier que les extensions peuvent identifier, activer et fermer ces onglets via les API natives. [Restauration des onglets Chromium](https://chromium.googlesource.com/chromium/src.git/%2B/HEAD/chrome/browser/ui/browser_tabrestore.cc) · [Chargement des onglets en arrière-plan](https://chromium.googlesource.com/chromium/src/%2B/37af22b8100dacbcbd9468100e7f2359149e5f6f/chrome/browser/sessions/tab_loader.cc)

## Interface et réglages

L’interface suit automatiquement le thème clair ou sombre de Windows dès la première fenêtre et lors d’un changement à chaud. La barre d’onglets, le sélecteur d’espace, les menus et les paramètres utilisent les couleurs sémantiques de Chromium. Garder une surface sobre, des icônes natives et un seul sélecteur portant le nom de l’espace actif. La sélection et le focus clavier doivent rester distinguables en clair, en sombre et avec un thème Windows à contraste élevé. Une bascule de thème conserve le focus, le texte saisi et l’état des onglets en attente.

Un sélecteur d’espace reste accessible dans les trois dispositions. Le choix haut, gauche ou droite est enregistré dans le profil. Changer de position conserve le même onglet, le focus et le contenu saisi. Utiliser les vues d’onglets natives et vérifier les interactions au clavier, les noms accessibles et le déplacement d’onglets dans chaque disposition. Exposer les réglages d’apparence, de recherche, de démarrage, de téléchargements, de confidentialité et d’autorisations des sites.

## Ordre de réalisation et critères de passage

1. **Socle et extensions.** Construire et lancer Chromanion avec son profil propre. Tester sur le vrai Chrome Web Store l’installation d’une extension Manifest V3, le consentement aux permissions, son fonctionnement après redémarrage et sa désinstallation.
2. **Chargement au premier affichage.** Utiliser un serveur local et vingt URL de test distinctes sans ressources externes. Restaurer vingt onglets répartis entre trois espaces. Le serveur doit observer une seule navigation de document au démarrage et zéro requête attribuable aux dix-neuf autres pages, y compris après la fin des tâches de fond. Changer d’espace doit ajouter uniquement la navigation de la page affichée. Ouvrir un lien en arrière-plan, le survoler, le déplacer puis le fermer doit laisser le compteur de cette destination à zéro. Répéter avec sélection au clavier et vérifier une seule navigation. Contrôler aussi l’absence d’exécution de script avant l’affichage. Cette preuve doit passer avant la finition de l’interface.
3. **Espaces persistants.** Vérifier la création, le déplacement, la récupération après interruption et le partage d’une connexion entre deux espaces. Vérifier qu’un brouillon de formulaire reste intact en changeant d’espace puis en revenant.
4. **Disposition et réglages.** Tester les trois positions ainsi que leur persistance au redémarrage. Vérifier une installation depuis le Store avec les onglets verticaux et plusieurs espaces.
5. **Légèreté et maintenance.** Sur la même machine et avec les mêmes pages, comparer démarrage à froid, mémoire totale des processus et CPU au repos avec le Chromium de référence. Mesurer séparément vingt onglets restaurés dont un seul visité, puis vingt onglets effectivement visités. Avant diffusion, éprouver une mise à niveau de Chromium avec conservation des espaces, du profil et des extensions, et prévoir la livraison des correctifs de sécurité.

La compatibilité effective avec le Store, les performances et le comportement de restauration seront établis sur un binaire compilé. Les mesures initiales serviront à fixer un budget de régression reproductible.
