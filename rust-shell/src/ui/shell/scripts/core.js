  const COLORS = [
    { id: "blue", label: "Bleu", css: "var(--ws-blue)", hexLight: "#2563eb", hexDark: "#60a5fa" },
    { id: "indigo", label: "Indigo", css: "var(--ws-indigo)", hexLight: "#4f46e5", hexDark: "#818cf8" },
    { id: "purple", label: "Violet", css: "var(--ws-purple)", hexLight: "#7c3aed", hexDark: "#a78bfa" },
    { id: "fuchsia", label: "Fuchsia", css: "var(--ws-fuchsia)", hexLight: "#c026d3", hexDark: "#e879f9" },
    { id: "pink", label: "Rose", css: "var(--ws-pink)", hexLight: "#db2777", hexDark: "#f472b6" },
    { id: "rose", label: "Framboise", css: "var(--ws-rose)", hexLight: "#e11d48", hexDark: "#fb7185" },
    { id: "red", label: "Rouge", css: "var(--ws-red)", hexLight: "#dc2626", hexDark: "#f87171" },
    { id: "orange", label: "Orange", css: "var(--ws-orange)", hexLight: "#ea580c", hexDark: "#fb923c" },
    { id: "amber", label: "Ambre", css: "var(--ws-amber)", hexLight: "#d97706", hexDark: "#f59e0b" },
    { id: "yellow", label: "Jaune", css: "var(--ws-yellow)", hexLight: "#eab308", hexDark: "#fde047" },
    { id: "lime", label: "Citron vert", css: "var(--ws-lime)", hexLight: "#65a30d", hexDark: "#a3e635" },
    { id: "green", label: "Vert", css: "var(--ws-green)", hexLight: "#16a34a", hexDark: "#4ade80" },
    { id: "emerald", label: "Émeraude", css: "var(--ws-emerald)", hexLight: "#059669", hexDark: "#10b981" },
    { id: "teal", label: "Sarcelle", css: "var(--ws-teal)", hexLight: "#0d9488", hexDark: "#14b8a6" },
    { id: "cyan", label: "Cyan", css: "var(--ws-cyan)", hexLight: "#0284c7", hexDark: "#38bdf8" },
    { id: "slate", label: "Ardoise", css: "var(--ws-slate)", hexLight: "#64748b", hexDark: "#94a3b8" },
  ];

  // Crisp vector workspace icons (Opera GX / Arc style), persisted as "svg:<id>"
  const WS_SVG_ICONS = [
    { id: "globe", label: "Web / Général", tags: "web internet globe monde principal", path: '<circle cx="12" cy="12" r="9"/><path d="M3.6 9h16.8M3.6 15h16.8"/><path d="M11.5 3a17 17 0 0 0 0 18M12.5 3a17 17 0 0 1 0 18"/>' },
    { id: "home", label: "Maison / Perso", tags: "maison home perso personnel accueil", path: '<path d="m3 10 9-7 9 7"/><path d="M5 10v9a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-9"/><path d="M9 20v-6h6v6"/>' },
    { id: "briefcase", label: "Travail / Pro", tags: "travail work bureau pro entreprise", path: '<rect x="3" y="7" width="18" height="13" rx="2"/><path d="M8 7V5a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/><path d="M3 12h18"/>' },
    { id: "code", label: "Code / Dev", tags: "code dev programmation developpement html", path: '<polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/><line x1="14" y1="4" x2="10" y2="20"/>' },
    { id: "terminal", label: "Terminal / CLI", tags: "terminal shell console cli bash", path: '<rect x="3" y="4" width="18" height="16" rx="2"/><polyline points="7 10 10 13 7 16"/><line x1="12" y1="16" x2="17" y2="16"/>' },
    { id: "cpu", label: "Tech / IA", tags: "cpu processeur tech ia hardware systeme", path: '<rect x="4" y="4" width="16" height="16" rx="2"/><rect x="9" y="9" width="6" height="6"/><path d="M15 2v2M15 20v2M2 15h2M2 9h2M20 15h2M20 9h2M9 2v2M9 20v2"/>' },
    { id: "database", label: "Données / Serveur", tags: "base donnees database sql serveur data", path: '<ellipse cx="12" cy="5" rx="8" ry="3"/><path d="M4 5v14c0 1.66 3.58 3 8 3s8-1.34 8-3V5"/><path d="M4 12c0 1.66 3.58 3 8 3s8-1.34 8-3"/>' },
    { id: "cloud", label: "Cloud", tags: "cloud nuage synchro drive stockage", path: '<path d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z"/>' },
    { id: "gamepad", label: "Gaming / Jeux", tags: "jeu jeux gaming manette opera gx play", path: '<rect x="2" y="6" width="20" height="12" rx="4"/><path d="M6 12h4M8 10v4"/><circle cx="15.5" cy="11" r=".8" fill="currentColor"/><circle cx="17.5" cy="13" r=".8" fill="currentColor"/>' },
    { id: "headphones", label: "Audio / Podcast", tags: "audio casque ecouteurs podcast son", path: '<path d="M3 14v3a2 2 0 0 0 2 2h1a2 2 0 0 0 2-2v-3a2 2 0 0 0-2-2H3Z"/><path d="M21 14v3a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3Z"/><path d="M3 14a9 9 0 0 1 18 0"/>' },
    { id: "music", label: "Musique", tags: "musique music spotify chanson note", path: '<path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/>' },
    { id: "film", label: "Vidéo / Cinéma", tags: "video film cinema streaming youtube netflix", path: '<rect x="2" y="4" width="20" height="16" rx="2"/><path d="M7 4v16M17 4v16M2 9h5M2 15h5M17 9h5M17 15h5"/>' },
    { id: "tv", label: "TV / Stream", tags: "tv twitch stream ecran live", path: '<rect x="2" y="7" width="20" height="13" rx="2"/><polyline points="17 2 12 7 7 2"/>' },
    { id: "camera", label: "Photo / Médias", tags: "photo camera image media", path: '<path d="M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.5-3Z"/><circle cx="12" cy="13" r="3"/>' },
    { id: "palette", label: "Design / Art", tags: "design art couleur creation ui ux", path: '<circle cx="13.5" cy="6.5" r=".5" fill="currentColor"/><circle cx="17.5" cy="10.5" r=".5" fill="currentColor"/><circle cx="8.5" cy="7.5" r=".5" fill="currentColor"/><circle cx="6.5" cy="12.5" r=".5" fill="currentColor"/><path d="M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.93 0 1.65-.75 1.65-1.69 0-.44-.18-.84-.44-1.13-.29-.29-.44-.65-.44-1.13a1.64 1.64 0 0 1 1.67-1.67h2c3.05 0 5.55-2.5 5.55-5.55C21.97 6.01 17.46 2 12 2Z"/>' },
    { id: "pen", label: "Notes / Écriture", tags: "notes ecriture stylo blog redacteur", path: '<path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"/>' },
    { id: "book", label: "Lecture / Docs", tags: "livre lecture docs documentation wiki", path: '<path d="M4 19.5v-15A2.5 2.5 0 0 1 6.5 2H20v20H6.5a2.5 2.5 0 0 1 0-5H20"/>' },
    { id: "graduation", label: "Études / Cours", tags: "etudes ecole universite cours apprendre formation", path: '<path d="m22 10-10-5-10 5 10 5 10-5Z"/><path d="M6 12v5c0 1.7 2.7 3 6 3s6-1.3 6-3v-5"/>' },
    { id: "flask", label: "Labo / Recherche", tags: "labo recherche science test experience", path: '<path d="M10 2v7.31l-5.3 8.83A2 2 0 0 0 6.4 21h11.2a2 2 0 0 0 1.7-2.86L14 9.31V2"/><path d="M8.5 2h7"/><path d="M7 16h10"/>' },
    { id: "brain", label: "Idées / IA", tags: "cerveau brain idees ia reflexion", path: '<path d="M9.5 2a3.5 3.5 0 0 0-3.2 4.9A3.5 3.5 0 0 0 4 10.2a3.5 3.5 0 0 0 1.8 6.3A3.5 3.5 0 0 0 12 19V4.5A2.5 2.5 0 0 0 9.5 2Z"/><path d="M14.5 2a3.5 3.5 0 0 1 3.2 4.9 3.5 3.5 0 0 1 2.3 3.3 3.5 3.5 0 0 1-1.8 6.3A3.5 3.5 0 0 1 12 19V4.5A2.5 2.5 0 0 1 14.5 2Z"/>' },
    { id: "rocket", label: "Projet / Lancement", tags: "fusee rocket projet startup lancement", path: '<path d="M4.5 16.5c-1.5 1.26-2 5-2 5s3.74-.5 5-2c.71-.84.7-2.13-.09-2.91a2.18 2.18 0 0 0-2.91-.09Z"/><path d="m12 15-3-3a22 22 0 0 1 2-3.95A12.88 12.88 0 0 1 22 2c0 2.72-.78 7.5-6 11a22.35 22.35 0 0 1-4 2Z"/><path d="M9 12H4s.55-3.03 2-4c1.62-1.08 5 0 5 0"/><path d="M12 15v5s3.03-.55 4-2c1.08-1.62 0-5 0-5"/>' },
    { id: "bolt", label: "Rapide / Énergie", tags: "eclair rapide energie productivite focus", path: '<polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/>' },
    { id: "flame", label: "Tendance / Hot", tags: "flamme feu tendance urgent focus", path: '<path d="M12 22c4.5 0 7-3.2 7-7.2 0-3.3-2.2-6-4-7.8 0 2-1.2 3.2-2.5 3.2.5-3.2-.5-6.2-3-8.2 0 3.2-2.5 5.2-3.5 7.5-.7 1.6-1 3.3-1 5.3C5 18.8 7.5 22 12 22Z"/>' },
    { id: "sparkle", label: "IA / Magie", tags: "etoiles magie ia assistant favori", path: '<path d="M12 3v4M12 17v4M3 12h4M17 12h4M5.6 5.6l2.8 2.8M15.6 15.6l2.8 2.8M18.4 5.6l-2.8 2.8M8.4 15.6l-2.8 2.8"/>' },
    { id: "heart", label: "Favoris / Santé", tags: "coeur amour favori sante bien-etre", path: '<path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z"/>' },
    { id: "star", label: "Étoile / Important", tags: "etoile star important favori top", path: '<polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/>' },
    { id: "trophy", label: "Sport / Objectifs", tags: "trophee sport victoire objectifs", path: '<path d="M6 9H4.5a2.5 2.5 0 0 1 0-5H6"/><path d="M18 9h1.5a2.5 2.5 0 0 0 0-5H18"/><path d="M4 22h16"/><path d="M10 14.66V17c0 .55-.47.98-.97 1.21C7.85 18.75 7 20.24 7 22"/><path d="M14 14.66V17c0 .55.47.98.97 1.21C16.15 18.75 17 20.24 17 22"/><path d="M18 2H6v7a6 6 0 0 0 12 0V2Z"/>' },
    { id: "cart", label: "Shopping / Achats", tags: "shopping achats panier boutique magasin", path: '<circle cx="8" cy="21" r="1"/><circle cx="19" cy="21" r="1"/><path d="M2.05 2.05h2l2.66 12.42a2 2 0 0 0 2 1.58h9.78a2 2 0 0 0 1.95-1.57l1.65-7.43H5.12"/>' },
    { id: "wallet", label: "Banque / Finances", tags: "banque argent finances portefeuille budget crypto", path: '<path d="M19 7V4a1 1 0 0 0-1-1H5a2 2 0 0 0 0 4h15a1 1 0 0 1 1 1v4h-3a2 2 0 0 0 0 4h3a1 1 0 0 0 1-1v-2a1 1 0 0 0-1-1"/><path d="M3 5v14a2 2 0 0 0 2 2h15a1 1 0 0 0 1-1v-4"/>' },
    { id: "chart", label: "Stats / Bourse", tags: "graphique stats analytics bourse finance", path: '<path d="M3 3v18h18"/><path d="m19 9-5 5-4-4-3 3"/>' },
    { id: "mail", label: "Messagerie / Mail", tags: "mail email courrier boite reception", path: '<rect x="2" y="4" width="20" height="16" rx="2"/><path d="m22 7-10 6L2 7"/>' },
    { id: "chat", label: "Social / Chat", tags: "chat social messages discord reseaux", path: '<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>' },
    { id: "calendar", label: "Agenda / Planning", tags: "calendrier agenda planning date taches", path: '<rect x="3" y="4" width="18" height="18" rx="2"/><path d="M16 2v4M8 2v4M3 10h18"/>' },
    { id: "folder", label: "Dossiers / Fichiers", tags: "dossier fichiers archives documents", path: '<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>' },
    { id: "lock", label: "Sécurité / Coffre", tags: "securite cadenas mot de passe prive coffre", path: '<rect x="4" y="11" width="16" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>' },
    { id: "shield", label: "Admin / Protection", tags: "bouclier admin protection vpn", path: '<path d="M12 2 4 5v6c0 5.5 3.4 9.7 8 11 4.6-1.3 8-5.5 8-11V5l-8-3Z"/>' },
    { id: "plane", label: "Voyage", tags: "voyage avion vacances vol", path: '<path d="M17.8 19.2 16 11l3.5-3.5C21 6 21.5 4 21 3c-1-.5-3 0-4.5 1.5L13 8 4.8 6.2c-.5-.1-.9.1-1.1.5l-.3.5c-.2.5-.1 1 .3 1.3L9 12l-2 3H4l-1 1 3 2 2 3 1-1v-3l3-2 3.5 5.3c.3.4.8.5 1.3.3l.5-.2c.4-.3.6-.7.5-1.2Z"/>' },
    { id: "compass", label: "Explorer / Découverte", tags: "boussole explorer decouverte veille", path: '<circle cx="12" cy="12" r="9"/><polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76"/>' },
    { id: "coffee", label: "Pause / Détente", tags: "cafe pause detente lecture matin", path: '<path d="M10 2v2M14 2v2"/><path d="M16 8a1 1 0 0 1 1 1v8a4 4 0 0 1-4 4H7a4 4 0 0 1-4-4V9a1 1 0 0 1 1-1h14a4 4 0 1 1 0 8h-1"/>' },
    { id: "leaf", label: "Nature / Écolo", tags: "feuille nature plante vert jardin", path: '<path d="M11 20A7 7 0 0 1 9.8 6.1C15.5 5 17 4.48 19 2c1 2 2 4.18 2 8 0 5.5-4.78 10-10 10Z"/><path d="M2 21c0-3 1.85-5.36 5.08-6C9.5 14.52 12 13 13 12"/>' },
    { id: "wrench", label: "Outils / Config", tags: "outils cle config bricolage maintenance", path: '<path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76Z"/>' },
    { id: "dumbbell", label: "Sport / Fitness", tags: "sport fitness musculation sante gym", path: '<path d="m6.5 6.5 11 11"/><path d="m21 21-1-1"/><path d="m3 3 1 1"/><path d="m18 22 4-4"/><path d="m2 6 4-4"/><path d="m3 10 7-7"/><path d="m14 21 7-7"/>' },
  ];

  const WS_SVG_MAP = Object.fromEntries(WS_SVG_ICONS.map(i => [i.id, i.path]));

  const WS_EMOJI_CATEGORIES = [
    {
      id: "general",
      label: "Général",
      items: [
        { v: "🌐", tags: "web globe monde internet" },
        { v: "🏠", tags: "maison home perso" },
        { v: "💼", tags: "travail bureau pro" },
        { v: "⚡", tags: "eclair rapide energie" },
        { v: "🔥", tags: "feu flamme tendance" },
        { v: "✨", tags: "etoiles magie ia" },
        { v: "⭐", tags: "etoile favori" },
        { v: "❤️", tags: "coeur amour favori" },
        { v: "🎯", tags: "cible objectif focus" },
        { v: "📌", tags: "epingle pin note" },
        { v: "🗂️", tags: "dossier classement" },
        { v: "📁", tags: "dossier fichier" },
        { v: "🔍", tags: "recherche loupe" },
        { v: "🧭", tags: "boussole explorer" },
        { v: "🛡️", tags: "bouclier securite" },
        { v: "🔒", tags: "cadenas prive securite" },
        { v: "🔑", tags: "cle mot de passe" },
        { v: "💡", tags: "ampoule idee" },
        { v: "🔔", tags: "cloche alerte notif" },
        { v: "🏷️", tags: "etiquette tag" },
        { v: "🧩", tags: "puzzle extension" },
        { v: "⚙️", tags: "engrenage parametres" },
        { v: "🛠️", tags: "outils maintenance" },
        { v: "💎", tags: "diamant premium" },
      ],
    },
    {
      id: "work",
      label: "Travail & Tech",
      items: [
        { v: "💻", tags: "ordinateur code dev laptop" },
        { v: "🖥️", tags: "ecran pc bureau" },
        { v: "⌨️", tags: "clavier dev ecrire" },
        { v: "📱", tags: "telephone mobile app" },
        { v: "🧪", tags: "labo test science" },
        { v: "🔬", tags: "microscope recherche" },
        { v: "🧠", tags: "cerveau ia reflexion" },
        { v: "📊", tags: "graphique stats data" },
        { v: "📈", tags: "bourse finance hausse" },
        { v: "💰", tags: "argent finance budget" },
        { v: "💳", tags: "carte banque paiement" },
        { v: "🏦", tags: "banque administration" },
        { v: "📝", tags: "notes bloc-notes ecrire" },
        { v: "📋", tags: "taches liste todo" },
        { v: "📅", tags: "calendrier agenda" },
        { v: "📧", tags: "mail email courrier" },
        { v: "💬", tags: "chat message social" },
        { v: "📞", tags: "appel contact" },
        { v: "🚀", tags: "fusee projet startup" },
        { v: "🛰️", tags: "satellite reseau" },
        { v: "🤖", tags: "robot ia bot" },
        { v: "🗄️", tags: "archive serveur" },
        { v: "📡", tags: "antenne veille flux" },
        { v: "🎓", tags: "etudes diplome cours" },
      ],
    },
    {
      id: "fun",
      label: "Loisirs & Créa",
      items: [
        { v: "🎮", tags: "jeu gaming manette" },
        { v: "🕹️", tags: "arcade retro jeu" },
        { v: "🎲", tags: "de jeu societe" },
        { v: "🎵", tags: "musique note" },
        { v: "🎧", tags: "casque audio podcast" },
        { v: "🎸", tags: "guitare rock musique" },
        { v: "🎬", tags: "cinema film video" },
        { v: "📺", tags: "tv serie streaming" },
        { v: "📷", tags: "photo camera" },
        { v: "🎨", tags: "design art peinture" },
        { v: "✏️", tags: "crayon dessin" },
        { v: "🖌️", tags: "pinceau illustration" },
        { v: "📚", tags: "livres lecture docs" },
        { v: "📖", tags: "livre ouvert lire" },
        { v: "📰", tags: "journal actualites news" },
        { v: "🎭", tags: "theatre culture" },
        { v: "⚽", tags: "football sport" },
        { v: "🏀", tags: "basket sport" },
        { v: "🏋️", tags: "musculation fitness sport" },
        { v: "🚴", tags: "velo cyclisme sport" },
        { v: "🏆", tags: "trophee competition" },
        { v: "🥇", tags: "medaille victoire" },
        { v: "🎉", tags: "fete evenement" },
        { v: "🍿", tags: "popcorn cinema soiree" },
      ],
    },
    {
      id: "life",
      label: "Vie & Monde",
      items: [
        { v: "🛒", tags: "shopping panier courses" },
        { v: "🛍️", tags: "achats boutique mode" },
        { v: "✈️", tags: "avion voyage vacances" },
        { v: "🌍", tags: "terre monde voyage" },
        { v: "🗺️", tags: "carte itineraire" },
        { v: "🏖️", tags: "plage vacances ete" },
        { v: "🏔️", tags: "montagne randonnee" },
        { v: "🚗", tags: "voiture auto trajet" },
        { v: "🚆", tags: "train transport" },
        { v: "☕", tags: "cafe pause matin" },
        { v: "🍕", tags: "pizza repas cuisine" },
        { v: "🍔", tags: "burger resto" },
        { v: "🌿", tags: "nature plante vert" },
        { v: "🌱", tags: "pousse jardin croissance" },
        { v: "🌸", tags: "fleur printemps" },
        { v: "☀️", tags: "soleil jour" },
        { v: "🌙", tags: "lune nuit veille" },
        { v: "🌈", tags: "arc-en-ciel couleur" },
        { v: "🐶", tags: "chien animal" },
        { v: "🐱", tags: "chat animal" },
        { v: "🦊", tags: "renard animal" },
        { v: "🦉", tags: "hibou nuit sagesse" },
        { v: "🍀", tags: "trefle chance" },
        { v: "🏡", tags: "maison jardin immobilier" },
      ],
    },
  ];

  const EMOJIS = WS_EMOJI_CATEGORIES[0].items.map(i => i.v);

  // Uniform SVG icon system (1.65px stroke, 24x24 viewBox) — zero emojis in UI chrome
  const SVG_PATHS = {
    plus: '<path d="M12 5v14M5 12h14"/>',
    x: '<path d="M18 6 6 18M6 6l12 12"/>',
    check: '<path d="M20 6 9 17l-5-5"/>',
    search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/>',
    star: '<polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/>',
    starFilled: '<polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2" fill="currentColor"/>',
    clock: '<circle cx="12" cy="12" r="9"/><polyline points="12 7 12 12 15.5 14"/>',
    download: '<path d="M12 3v12"/><path d="m7 10 5 5 5-5"/><path d="M5 20h14"/>',
    puzzle: '<path d="M19.439 7.85c-.049.322.059.648.289.878l1.568 1.568c.47.47.706 1.087.706 1.704s-.235 1.233-.706 1.704l-1.611 1.611a.98.98 0 0 1-.837.276c-.47-.07-.802-.48-.968-.925a2.501 2.501 0 1 0-3.214 3.214c.446.166.855.497.925.968a.979.979 0 0 1-.276.837l-1.61 1.61a2.404 2.404 0 0 1-1.705.707 2.402 2.402 0 0 1-1.704-.706l-1.568-1.568a1.026 1.026 0 0 0-.877-.29c-.493.074-.84.504-1.02.968a2.5 2.5 0 1 1-3.237-3.237c.464-.18.894-.527.967-1.02a1.026 1.026 0 0 0-.289-.877l-1.568-1.568A2.402 2.402 0 0 1 1.998 12c0-.617.236-1.234.706-1.704L4.23 8.77c.24-.24.581-.353.917-.303.515.077.877.528 1.073 1.01a2.5 2.5 0 1 0 3.259-3.259c-.482-.196-.933-.558-1.01-1.073-.05-.336.062-.676.303-.917l1.525-1.525A2.402 2.402 0 0 1 12 1.998c.617 0 1.234.236 1.704.706l1.568 1.568c.23.23.556.338.877.29.493-.074.84-.504 1.02-.968a2.5 2.5 0 1 1 3.237 3.237c-.464.18-.894.527-.967 1.02Z"/>',
    settings: '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.85 1 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z"/>',
    moon: '<path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/>',
    volume: '<polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/>',
    pin: '<path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>',
    trash: '<path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>',
    edit: '<path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"/>',
    folder: '<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>',
    globe: '<circle cx="12" cy="12" r="9"/><path d="M3.6 9h16.8M3.6 15h16.8"/><path d="M11.5 3a17 17 0 0 0 0 18M12.5 3a17 17 0 0 1 0 18"/>',
    arrowUpRight: '<path d="M7 17 17 7"/><path d="M7 7h10v10"/>',
    arrowRight: '<path d="M5 12h14"/><path d="m13 6 6 6-6 6"/>',
    cornerDownRight: '<polyline points="15 10 20 15 15 20"/><path d="M4 4v7a4 4 0 0 0 4 4h12"/>',
    window: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18"/>',
    shield: '<path d="M12 2 4 5v6c0 5.5 3.4 9.7 8 11 4.6-1.3 8-5.5 8-11V5l-8-3Z"/>',
    cpu: '<rect x="4" y="4" width="16" height="16" rx="2"/><rect x="9" y="9" width="6" height="6"/><path d="M15 2v2M15 20v2M2 15h2M2 9h2M20 15h2M20 9h2M9 2v2M9 20v2"/>',
    palette: '<circle cx="13.5" cy="6.5" r=".5" fill="currentColor"/><circle cx="17.5" cy="10.5" r=".5" fill="currentColor"/><circle cx="8.5" cy="7.5" r=".5" fill="currentColor"/><circle cx="6.5" cy="12.5" r=".5" fill="currentColor"/><path d="M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.93 0 1.65-.75 1.65-1.69 0-.44-.18-.84-.44-1.13-.29-.29-.44-.65-.44-1.13a1.64 1.64 0 0 1 1.67-1.67h2c3.05 0 5.55-2.5 5.55-5.55C21.97 6.01 17.46 2 12 2Z"/>',
    compass: '<circle cx="12" cy="12" r="9"/><polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76"/>',
    keyboard: '<rect x="2" y="5" width="20" height="14" rx="2"/><path d="M6 9h.01M10 9h.01M14 9h.01M18 9h.01M8 13h.01M12 13h.01M16 13h.01M7 16h10"/>',
    dots: '<circle cx="12" cy="5" r="1.4" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.4" fill="currentColor" stroke="none"/><circle cx="12" cy="19" r="1.4" fill="currentColor" stroke="none"/>',
    layers: '<rect x="3" y="5" width="14" height="12" rx="2"/><path d="M7 9h14v10a2 2 0 0 1-2 2H9a2 2 0 0 1-2-2V9Z"/>',
    info: '<circle cx="12" cy="12" r="9"/><path d="M12 16v-4"/><path d="M12 8h.01"/>',
    sparkle: '<path d="M12 3v4M12 17v4M3 12h4M17 12h4M5.6 5.6l2.8 2.8M15.6 15.6l2.8 2.8M18.4 5.6l-2.8 2.8M8.4 15.6l-2.8 2.8"/>',
    layout: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16"/>',
    splitView: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M12 4v16"/>',
    swapHoriz: '<path d="m7 16-4-4 4-4"/><path d="M3 12h18"/><path d="m17 8 4 4-4 4"/>',
    panelRight: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M15 4v16"/>',
    lock: '<rect x="4" y="11" width="16" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>',
    sliders: '<line x1="4" y1="21" x2="4" y2="14"/><line x1="4" y1="10" x2="4" y2="3"/><line x1="12" y1="21" x2="12" y2="12"/><line x1="12" y1="8" x2="12" y2="3"/><line x1="20" y1="21" x2="20" y2="16"/><line x1="20" y1="12" x2="20" y2="3"/><line x1="2" y1="14" x2="6" y2="14"/><line x1="10" y1="8" x2="14" y2="8"/><line x1="18" y1="16" x2="22" y2="16"/>',
    hardDrive: '<line x1="22" y1="12" x2="2" y2="12"/><path d="M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"/><line x1="6" y1="16" x2="6.01" y2="16"/><line x1="10" y1="16" x2="10.01" y2="16"/>',
    rotateCcw: '<path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5"/>',
    externalLink: '<path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/><polyline points="15 3 21 3 21 9"/><line x1="10" y1="14" x2="21" y2="3"/>',
    home: '<path d="m3 10 9-7 9 7v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><polyline points="9 22 9 12 15 12 15 22"/>',
    volumeX: '<polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><line x1="22" y1="9" x2="16" y2="15"/><line x1="16" y1="9" x2="22" y2="15"/>',
    copy: '<rect x="9" y="9" width="13" height="13" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>',
    refresh: '<path d="M21 12a9 9 0 1 1-2.64-6.36"/><path d="M21 3v6h-6"/>',
    printer: '<polyline points="6 9 6 2 18 2 18 9"/><path d="M6 18H4a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2"/><rect x="6" y="14" width="12" height="8"/>',
    camera: '<path d="M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.5-3z"/><circle cx="12" cy="13" r="3"/>',
    code: '<polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/>',
    maximize: '<path d="M8 3H5a2 2 0 0 0-2 2v3m18 0V5a2 2 0 0 0-2-2h-3m0 18h3a2 2 0 0 0 2-2v-3M3 16v3a2 2 0 0 0 2 2h3"/>',
    upload: '<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/>',
    image: '<rect x="3" y="3" width="18" height="18" rx="2"/><circle cx="9" cy="9" r="2"/><path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21"/>',
    grid: '<rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/>',
    list: '<line x1="8" y1="6" x2="21" y2="6"/><line x1="8" y1="12" x2="21" y2="12"/><line x1="8" y1="18" x2="21" y2="18"/><line x1="3" y1="6" x2="3.01" y2="6"/><line x1="3" y1="12" x2="3.01" y2="12"/><line x1="3" y1="18" x2="3.01" y2="18"/>',
    folderPlus: '<path d="M12 10v6"/><path d="M9 13h6"/><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>',
    grip: '<circle cx="9" cy="6" r="1.15" fill="currentColor" stroke="none"/><circle cx="15" cy="6" r="1.15" fill="currentColor" stroke="none"/><circle cx="9" cy="12" r="1.15" fill="currentColor" stroke="none"/><circle cx="15" cy="12" r="1.15" fill="currentColor" stroke="none"/><circle cx="9" cy="18" r="1.15" fill="currentColor" stroke="none"/><circle cx="15" cy="18" r="1.15" fill="currentColor" stroke="none"/>',
    sort: '<path d="m3 8 4-4 4 4"/><path d="M7 4v16"/><path d="m21 16-4 4-4-4"/><path d="M17 20V4"/>',
    moreH: '<circle cx="5" cy="12" r="1.4" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.4" fill="currentColor" stroke="none"/><circle cx="19" cy="12" r="1.4" fill="currentColor" stroke="none"/>',
    folderMove: '<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/><path d="M12 10v6"/><path d="m15 13-3 3-3-3"/>',
    chevronRight: '<path d="m9 18 6-6-6-6"/>',
    command: '<path d="M18 3a3 3 0 0 0-3 3v12a3 3 0 0 0 3 3 3 3 0 0 0 3-3 3 3 0 0 0-3-3H6a3 3 0 0 0-3 3 3 3 0 0 0 3 3 3 3 0 0 0 3-3V6a3 3 0 0 0-3-3 3 3 0 0 0-3 3 3 3 0 0 0 3 3h12a3 3 0 0 0 3-3 3 3 0 0 0-3-3z"/>',
    key: '<circle cx="7.5" cy="15.5" r="4.5"/><path d="m21 2-9.6 9.6"/><path d="m15.5 7.5 3 3L22 7l-3-3"/>',
    eye: '<path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7-10-7-10-7Z"/><circle cx="12" cy="12" r="3"/>',
    eyeOff: '<path d="M9.88 9.88a3 3 0 1 0 4.24 4.24"/><path d="M10.73 5.08A10.43 10.43 0 0 1 12 5c7 0 10 7 10 7a13.16 13.16 0 0 1-1.67 2.68"/><path d="M6.61 6.61A13.526 13.526 0 0 0 2 12s3 7 10 7a9.74 9.74 0 0 0 5.39-1.61"/><line x1="2" y1="2" x2="22" y2="22"/>',
    user: '<path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/>',
    mail: '<rect x="2" y="4" width="20" height="16" rx="2"/><path d="m22 7-10 6L2 7"/>',
    phone: '<path d="M22 16.92v3a2 2 0 0 1-2.18 2 19.79 19.79 0 0 1-8.63-3.07 19.5 19.5 0 0 1-6-6 19.79 19.79 0 0 1-3.07-8.67A2 2 0 0 1 4.11 2h3a2 2 0 0 1 2 1.72 12.84 12.84 0 0 0 .7 2.81 2 2 0 0 1-.45 2.11L8.09 9.91a16 16 0 0 0 6 6l1.27-1.27a2 2 0 0 1 2.11-.45 12.84 12.84 0 0 0 2.81.7A2 2 0 0 1 22 16.92z"/>',
    mapPin: '<path d="M20 10c0 6-8 12-8 12s-8-6-8-12a8 8 0 0 1 16 0Z"/><circle cx="12" cy="10" r="3"/>',
    alertTriangle: '<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3Z"/><line x1="12" y1="9" x2="12" y2="13"/><line x1="12" y1="17" x2="12.01" y2="17"/>',
    shieldCheck: '<path d="M12 2 4 5v6c0 5.5 3.4 9.7 8 11 4.6-1.3 8-5.5 8-11V5l-8-3Z"/><path d="m9 12 2 2 4-4"/>',
    activity: '<polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/>',
    pause: '<rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/>',
    play: '<polygon points="6 4 20 12 6 20 6 4"/>',
    music: '<path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/>',
    pip: '<rect x="2" y="4" width="20" height="16" rx="2"/><rect x="11" y="11" width="9" height="7" rx="1.2" fill="currentColor" stroke="none"/>',
  };

  function iconSvg(name, cls = "") {
    const p = SVG_PATHS[name] || SVG_PATHS.globe;
    return `<svg class="icon${cls ? " " + cls : ""}" viewBox="0 0 24 24" aria-hidden="true">${p}</svg>`;
  }

  let browserLogoUid = 0;

  function browserKindFromLabel(label) {
    const l = String(label || "").toLowerCase();
    if (l.includes("opera gx")) return "opera_gx";
    if (l.includes("opera")) return "opera";
    if (l.includes("firefox")) return "firefox";
    if (l.includes("edge")) return "edge";
    if (l.includes("brave")) return "brave";
    return "chrome";
  }

  function browserDisplayLabel(kind) {
    return ({
      chrome: "Google Chrome",
      firefox: "Mozilla Firefox",
      opera_gx: "Opera GX",
      edge: "Microsoft Edge",
      brave: "Brave",
      opera: "Opera",
    }[kind] || "Navigateur");
  }

  function browserWorkspaceLabel(kind) {
    return ({
      chrome: "Import Chrome",
      firefox: "Import Firefox",
      opera_gx: "Import Opera GX",
      edge: "Import Edge",
      brave: "Import Brave",
      opera: "Import Opera",
    }[kind] || "Import");
  }

  // Authentic multi-color vector brand marks (offline, zero external requests)
  function browserLogoSvg(kind, size = 24) {
    const uid = `bl${++browserLogoUid}`;
    const s = Number(size) || 24;
    if (kind === "chrome") {
      return `<svg width="${s}" height="${s}" viewBox="0 0 48 48" aria-hidden="true" style="display:block;flex-shrink:0">
        <defs>
          <linearGradient id="${uid}b" x1="16" y1="16" x2="32" y2="32" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#4285F4"/>
            <stop offset="100%" stop-color="#1A73E8"/>
          </linearGradient>
          <linearGradient id="${uid}r" x1="6" y1="4" x2="43" y2="20" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#EA4335"/>
            <stop offset="100%" stop-color="#D93025"/>
          </linearGradient>
          <linearGradient id="${uid}y" x1="36" y1="14" x2="22" y2="46" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#FCC934"/>
            <stop offset="100%" stop-color="#F9AB00"/>
          </linearGradient>
          <linearGradient id="${uid}g" x1="6" y1="14" x2="26" y2="45" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#34A853"/>
            <stop offset="100%" stop-color="#1E8E3E"/>
          </linearGradient>
        </defs>
        <path d="M5.54 12.03A22 22 0 0 1 43.6 14H24a10 10 0 0 0-8.66 15Z" fill="url(#${uid}r)"/>
        <path d="M43.6 14A22 22 0 0 1 22.86 45.97L32.66 29A10 10 0 0 0 24 14Z" fill="url(#${uid}y)"/>
        <path d="M22.86 45.97A22 22 0 0 1 5.54 12.03L15.34 29A10 10 0 0 0 32.66 29Z" fill="url(#${uid}g)"/>
        <circle cx="24" cy="24" r="10.2" fill="#FFFFFF"/>
        <circle cx="24" cy="24" r="8.1" fill="url(#${uid}b)"/>
      </svg>`;
    }
    if (kind === "firefox") {
      return `<svg width="${s}" height="${s}" viewBox="0 0 48 48" aria-hidden="true" style="display:block;flex-shrink:0">
        <defs>
          <radialGradient id="${uid}gl" cx="62%" cy="32%" r="68%">
            <stop offset="0%" stop-color="#30E6FF"/>
            <stop offset="45%" stop-color="#2067F5"/>
            <stop offset="100%" stop-color="#311B92"/>
          </radialGradient>
          <linearGradient id="${uid}fx1" x1="40" y1="6" x2="8" y2="42" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#FFF066"/>
            <stop offset="32%" stop-color="#FFA41B"/>
            <stop offset="68%" stop-color="#FF4F5E"/>
            <stop offset="100%" stop-color="#B5007F"/>
          </linearGradient>
          <linearGradient id="${uid}fx2" x1="42" y1="14" x2="14" y2="44" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#FFE15A"/>
            <stop offset="55%" stop-color="#FF7A1A"/>
            <stop offset="100%" stop-color="#E61E54"/>
          </linearGradient>
        </defs>
        <circle cx="24.5" cy="25" r="13.5" fill="url(#${uid}gl)"/>
        <path d="M41.8 17.6c-1-2.5-3.1-5.1-5.4-6.4 1.5 2.4 2.3 5 2.2 7.5-.1 1.6-.6 3.2-1.5 4.5-1.7-3.4-4.7-5.6-8.4-6.2-1.3-.2-2.7-.1-3.9.4-1.3-1.4-2.1-3.3-2-5.4.1-2.4 1.2-4.6 3.1-6.1-3.7.3-7.3 2-9.8 4.8-.9-1.7-.9-3.9-.2-5.8-4.5 2.3-8.1 6.3-9.8 11.1-1.9 5.5-1.3 11.8 1.9 16.9C11.4 42.3 17.6 45.8 24.4 45.8c10.7 0 19.6-8.3 20.1-19.1.2-3.2-.5-6.4-2.7-9.1ZM25.2 35.8c-5.9.2-10.8-4.4-10.9-10.2-.1-3.4 1.5-6.5 4.1-8.5-.4 2.1.3 4.4 2 5.9 1.6 1.4 3.9 1.8 6 1.3-1.5 1.8-1.4 4.5.3 6.2 1.7 1.7 4.5 1.9 6.6.6-1.7 2.8-4.7 4.6-8.1 4.7Z" fill="url(#${uid}fx1)"/>
        <path d="M41.8 17.6c-.8-1.9-2.2-3.9-3.9-5.3 1.4 3.4 1.2 7.6-.8 11.1-2.1 3.7-5.9 6.4-10.3 6.9 3.6 1.2 7.8.4 10.7-2.2 2.9-2.6 4.7-6.5 4.3-10.5Z" fill="url(#${uid}fx2)"/>
      </svg>`;
    }
    if (kind === "opera_gx") {
      return `<svg width="${s}" height="${s}" viewBox="0 0 48 48" aria-hidden="true" style="display:block;flex-shrink:0">
        <defs>
          <linearGradient id="${uid}gx1" x1="8" y1="4" x2="36" y2="44" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#FF3366"/>
            <stop offset="50%" stop-color="#FA1E4E"/>
            <stop offset="100%" stop-color="#A80B34"/>
          </linearGradient>
          <linearGradient id="${uid}gx2" x1="28" y1="6" x2="28" y2="42" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#7A0727"/>
            <stop offset="48%" stop-color="#FA1E4E"/>
            <stop offset="100%" stop-color="#FF477E"/>
          </linearGradient>
          <linearGradient id="${uid}gx3" x1="24" y1="9" x2="24" y2="39" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#FF5C8D"/>
            <stop offset="100%" stop-color="#C91042"/>
          </linearGradient>
        </defs>
        <path d="M24 3C12.3 3 3.5 12.2 3.5 24S12.3 45 24 45c5.4 0 10.3-2 13.9-5.4-2.5 1.5-5.3 2.3-8.4 2.3-4.9 0-9.3-2.4-12.1-6.2-2.2-2.9-3.6-6.9-3.7-11.2v-.9c.1-4.3 1.5-8.3 3.7-11.2 2.8-3.8 7.2-6.2 12.1-6.2 3.1 0 5.9.8 8.4 2.3C34.3 5 29.4 3 24 3Z" fill="url(#${uid}gx1)"/>
        <path d="M17.4 12.3c2.3-2.6 5.4-4.2 8.9-4.2 7.5 0 13.7 7.1 13.7 15.9s-6.2 15.9-13.7 15.9c-3.5 0-6.6-1.6-8.9-4.2 2.8 3.8 7.2 6.2 12.1 6.2 3.1 0 5.9-.8 8.4-2.3 4.1-3.8 6.6-9.4 6.6-15.6s-2.5-11.8-6.6-15.6C35.4 6.9 32.6 6.1 29.5 6.1c-4.9 0-9.3 2.4-12.1 6.2Z" fill="url(#${uid}gx2)"/>
        <ellipse cx="25.2" cy="24" rx="7.6" ry="12.6" fill="none" stroke="url(#${uid}gx3)" stroke-width="1.9" opacity="0.9"/>
      </svg>`;
    }
    if (kind === "edge") {
      return `<svg width="${s}" height="${s}" viewBox="0 0 48 48" aria-hidden="true" style="display:block;flex-shrink:0">
        <defs>
          <linearGradient id="${uid}e1" x1="8" y1="30" x2="40" y2="38" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#0C59A4"/>
            <stop offset="100%" stop-color="#114A8B"/>
          </linearGradient>
          <radialGradient id="${uid}e2" cx="25%" cy="30%" r="72%">
            <stop offset="0%" stop-color="#35C1F1"/>
            <stop offset="60%" stop-color="#1B9DE2"/>
            <stop offset="100%" stop-color="#0078D4"/>
          </radialGradient>
          <linearGradient id="${uid}e3" x1="12" y1="6" x2="42" y2="28" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#42E88E"/>
            <stop offset="55%" stop-color="#35C1F1"/>
            <stop offset="100%" stop-color="#1B9DE2"/>
          </linearGradient>
        </defs>
        <path d="M42.2 33.4c-3.5 6.8-10.5 11.4-18.6 11.4-8.3 0-15.4-4.8-18.8-11.8 3.2 3.1 7.6 5 12.6 5 5.4 0 9.4-1.7 12.1-3.3 2.5-1.5 6.4-2.8 12.7-1.3Z" fill="url(#${uid}e1)"/>
        <path d="M23.6 3.2C12.2 3.2 3 12.4 3 23.8c0 5.9 2.5 11.2 6.5 15-2-2.6-3.1-5.8-3.1-9.3 0-8.4 6.7-15.2 15.1-15.2 5.4 0 9.2 2.8 10.6 6.2-2.2-1.8-5.1-2.8-8.2-2.8-5.6 0-10.1 4.2-10.1 9.5 0 5.3 4.3 9.7 10.2 9.7 3.1 0 5.8-.9 8.1-2.4-2.8 3.4-7.1 5.4-11.9 5.4-8.6 0-15.4-6.7-15.4-15.4 0-10.2 8.2-18.8 18.8-21.3Z" fill="url(#${uid}e2)"/>
        <path d="M24 3.2c11.4 0 20.6 9.1 20.6 20.4 0 4.5-1.5 8.1-4.8 10.4-3.1 2.2-7.4 2.4-11.3.9-2.8-1.1-4.4-3.4-4.4-6 0-3.2 2.4-5.7 5.7-5.7 2.2 0 4.2 1 5.3 2.4.7-1.2 1.1-2.6 1.1-4.1 0-6.5-5.3-11.8-12.2-11.8-6.4 0-11.9 4.3-13.5 10.2C12 10.4 17.5 3.2 24 3.2Z" fill="url(#${uid}e3)"/>
      </svg>`;
    }
    if (kind === "brave") {
      return `<svg width="${s}" height="${s}" viewBox="0 0 48 48" aria-hidden="true" style="display:block;flex-shrink:0">
        <defs>
          <linearGradient id="${uid}br" x1="8" y1="6" x2="40" y2="44" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#FF7624"/>
            <stop offset="50%" stop-color="#FB542B"/>
            <stop offset="100%" stop-color="#D92027"/>
          </linearGradient>
        </defs>
        <path d="M38.5 11.2 35.4 6.5l-5.6 1.4L24 5.5l-5.8 2.4-5.6-1.4-3.1 4.7-3 5.2 2.7 13.7 4.2 8.6L24 44.5l10.6-5.8 4.2-8.6 2.7-13.7-3-5.2Z" fill="url(#${uid}br)"/>
        <path d="M24 12.6 14.8 15.2l-2 5.4 4.8 2.2-1.8 3.6 3.5 4.8-3.4 1.6L24 37.8l8.1-5-3.4-1.6 3.5-4.8-1.8-3.6 4.8-2.2-2-5.4L24 12.6Zm0 4.1 5.1 1.6-1.9 2.4h-6.4l-1.9-2.4L24 16.7Zm-2.6 11.9L24 27.2l2.6 1.4-2.6 3.2-2.6-3.2Z" fill="#FFFFFF"/>
      </svg>`;
    }
    // Classic Opera
    return `<svg width="${s}" height="${s}" viewBox="0 0 48 48" aria-hidden="true" style="display:block;flex-shrink:0">
      <defs>
        <linearGradient id="${uid}op1" x1="12" y1="4" x2="30" y2="44" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#FF1B2D"/>
          <stop offset="65%" stop-color="#D4081A"/>
          <stop offset="100%" stop-color="#A70014"/>
        </linearGradient>
        <linearGradient id="${uid}op2" x1="28" y1="7" x2="28" y2="41" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#9C0000"/>
          <stop offset="50%" stop-color="#FF4B4B"/>
          <stop offset="100%" stop-color="#FF1B2D"/>
        </linearGradient>
      </defs>
      <path d="M24 3C12.3 3 3.5 12.2 3.5 24S12.3 45 24 45c5.4 0 10.3-2 13.9-5.4-2.5 1.5-5.3 2.3-8.4 2.3-4.9 0-9.3-2.4-12.1-6.2-2.2-2.9-3.6-6.9-3.7-11.2v-.9c.1-4.3 1.5-8.3 3.7-11.2 2.8-3.8 7.2-6.2 12.1-6.2 3.1 0 5.9.8 8.4 2.3C34.3 5 29.4 3 24 3Z" fill="url(#${uid}op1)"/>
      <path d="M17.4 12.3c2.3-2.6 5.4-4.2 8.9-4.2 7.5 0 13.7 7.1 13.7 15.9s-6.2 15.9-13.7 15.9c-3.5 0-6.6-1.6-8.9-4.2 2.8 3.8 7.2 6.2 12.1 6.2 3.1 0 5.9-.8 8.4-2.3 4.1-3.8 6.6-9.4 6.6-15.6s-2.5-11.8-6.6-15.6C35.4 6.9 32.6 6.1 29.5 6.1c-4.9 0-9.3 2.4-12.1 6.2Z" fill="url(#${uid}op2)"/>
    </svg>`;
  }

  let state = null;
  let inlineWsOpen = false;
  let activeModal = null;
  let modalCloseTimer = null;
  let omniboxCloseTimer = null;
  let themeTransitionTimer = null;

  // Motion & keyed reconciliation state
  const prefersReducedMotion = () =>
    !!(window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches);

  let lastEffectiveTheme = null;
  let lastActiveWorkspaceId = null;
  let lastActiveTabId = null;
  let lastActiveViewKey = null;
  let lastActiveBookmarkedUrl = null;
  let lastActiveWasBookmarked = false;
  let lastRenderedWsId = null;
  let lastRenderedTabIds = new Set();
  let lastRenderedTabLayout = null;
  let lastRenderedTabOrderKey = "";
  let lastBookmarksBarSig = "";
  let lastExtStripSig = "";
  let lastInlineWsSig = "";
  let lastSettingsSection = null;
  let lastSettingsStructSig = "";
  let lastNewTabSig = "";
  let lastNtDrawerSig = "";
  let ntDrawerOpen = false;
  let ntDrawerTab = "bg";
  let ntClockTimer = null;
  let ntRangeSendTimer = null;
  let ntDragTileId = null;
  let ntPendingOpenDrawer = false;
  let ntAutoFetchedFavicons = false;

  // Keyed DOM maps (prevent full teardown so CSS transitions & FLIP work smoothly)
  const tabDataById = new Map();
  const sbTabNodes = new Map();
  const sbGroupNodes = new Map();
  const pinnedTabNodes = new Map();
  const topTabNodes = new Map();
  const topGroupNodes = new Map();
  const wsRailNodes = new Map();

  // Tab comfort state: collapsed sidebar hover auto-expand + rich hover preview debounce
  let sidebarHoverExpanded = false;
  let sidebarHoverEnterTimer = null;
  let sidebarHoverLeaveTimer = null;
  let tabPreviewTimer = null;
  let tabPreviewActiveId = null;

  // Toolbar hairline loading progress state
  let progressPhase = "idle"; // "idle" | "loading" | "finishing"
  let progressValue = 0;
  let progressTabId = null;
  let progressTrickleTimer = null;
  let progressResetTimer = null;

  function triggerThemeTransition() {
    if (prefersReducedMotion()) return;
    const html = document.documentElement;
    html.classList.add("theme-transitioning");
    clearTimeout(themeTransitionTimer);
    themeTransitionTimer = setTimeout(() => {
      html.classList.remove("theme-transitioning");
    }, 260);
  }

  function pulseSectionEnter(el) {
    if (!el || prefersReducedMotion()) return;
    el.classList.remove("section-entering");
    void el.offsetWidth;
    el.classList.add("section-entering");
    clearTimeout(el.__secTimer);
    el.__secTimer = setTimeout(() => el.classList.remove("section-entering"), 210);
  }

  function pulseViewEnter(el) {
    if (!el || prefersReducedMotion()) return;
    el.classList.remove("view-entering");
    void el.offsetWidth;
    el.classList.add("view-entering");
    clearTimeout(el.__viewTimer);
    el.__viewTimer = setTimeout(() => el.classList.remove("view-entering"), 260);
  }

  function setProgressVisual(val) {
    const bar = document.getElementById("toolbar-progress-bar");
    if (bar) bar.style.transform = `scaleX(${Math.max(0, Math.min(1, val))})`;
  }

  function syncToolbarProgress(activeTab) {
    const wrap = document.getElementById("toolbar-progress");
    const reloadBtn = document.getElementById("btn-reload");
    if (!wrap) return;
    const isLoading = !!(activeTab && activeTab.load_state === "loading");
    const isLoaded = !!(activeTab && activeTab.load_state === "loaded");
    const curId = activeTab ? activeTab.id : null;

    if (reloadBtn) {
      reloadBtn.classList.toggle("loading-spin", isLoading);
    }

    if (isLoading) {
      clearTimeout(progressResetTimer);
      if (progressPhase !== "loading" || progressTabId !== curId) {
        progressPhase = "loading";
        progressTabId = curId;
        progressValue = 0.14;
        wrap.classList.remove("finishing");
        wrap.classList.add("active");
        setProgressVisual(progressValue);
        clearInterval(progressTrickleTimer);
        progressTrickleTimer = setInterval(() => {
          if (progressPhase !== "loading") {
            clearInterval(progressTrickleTimer);
            return;
          }
          progressValue = Math.min(0.88, progressValue + (0.9 - progressValue) * 0.22);
          setProgressVisual(progressValue);
        }, 260);
      }
      return;
    }

    clearInterval(progressTrickleTimer);
    if (progressPhase === "loading" && isLoaded && progressTabId === curId) {
      progressPhase = "finishing";
      progressValue = 1;
      wrap.classList.remove("active");
      wrap.classList.add("finishing");
      setProgressVisual(1);
      clearTimeout(progressResetTimer);
      progressResetTimer = setTimeout(() => {
        progressPhase = "idle";
        progressValue = 0;
        wrap.classList.remove("finishing", "active");
        setProgressVisual(0);
      }, 390);
    } else if (progressPhase !== "idle" && (progressTabId !== curId || !isLoaded)) {
      clearTimeout(progressResetTimer);
      progressPhase = "idle";
      progressValue = 0;
      progressTabId = curId;
      wrap.classList.remove("finishing", "active");
      setProgressVisual(0);
    }
  }

  function updateTopTabsOverflow() {
    const track = document.getElementById("top-tabs-track");
    const scroller = document.getElementById("top-tabs-scroll");
    if (!track || !scroller || scroller.offsetParent === null) return;

    // Compute oscillation-free compaction tier from available track width & visible items
    const trackW = track.clientWidth;
    const newTabBtn = document.getElementById("top-new-tab-btn");
    const reservedW = (newTabBtn ? newTabBtn.offsetWidth : 30) + 44 + 8;
    const availW = Math.max(0, trackW - reservedW);
    let fixedW = 0;
    let unpinnedCount = 0;
    for (const child of scroller.children) {
      if (child.id === "top-tab-indicator") continue;
      if (child.classList.contains("group-collapsed-hidden")) continue;
      if (child.classList.contains("top-tab")) {
        if (child.classList.contains("pinned")) {
          fixedW += 38;
        } else {
          unpinnedCount++;
        }
      } else if (child.classList.contains("top-group-chip")) {
        fixedW += 76;
      }
    }
    const effectiveTabW = unpinnedCount > 0
      ? Math.min(210, (availW - fixedW - Math.max(0, unpinnedCount - 1) * 2) / unpinnedCount)
      : 210;
    const compactTier = effectiveTabW >= 112
      ? "none"
      : effectiveTabW >= 72
        ? "compact"
        : effectiveTabW >= 48
          ? "tight"
          : "icon";
    if (scroller.dataset.compact !== compactTier) {
      scroller.dataset.compact = compactTier;
    }

    const overflowing = scroller.scrollWidth - scroller.clientWidth > 1;
    track.classList.toggle("is-overflowing", overflowing);
    scroller.classList.toggle("is-overflowing", overflowing);
    if (overflowing) {
      const fadeL = scroller.scrollLeft > 2 ? "14px" : "0px";
      const fadeR = (scroller.scrollLeft + scroller.clientWidth) < (scroller.scrollWidth - 2) ? "14px" : "0px";
      scroller.style.setProperty("--fade-left", fadeL);
      scroller.style.setProperty("--fade-right", fadeR);
    } else {
      scroller.style.removeProperty("--fade-left");
      scroller.style.removeProperty("--fade-right");
    }
  }

  function updateSlidingIndicators() {
    // 1. Sidebar tabs rail indicator
    const sbList = document.getElementById("sidebar-tabs");
    const sbInd = document.getElementById("sidebar-tab-indicator");
    if (sbList && sbInd) {
      const activeRow = sbList.querySelector(".tab-row.active");
      if (activeRow && sbList.offsetParent !== null) {
        sbList.classList.add("has-sliding-indicator");
        const y = activeRow.offsetTop + Math.round((activeRow.offsetHeight - 18) / 2);
        sbInd.style.transform = `translate3d(0, ${y}px, 0)`;
        sbInd.style.opacity = "1";
      } else {
        sbInd.style.opacity = "0";
      }
    }

    // 2. Top strip tab indicator (pure GPU transform: translate3d + scaleX)
    const topScroll = document.getElementById("top-tabs-scroll");
    const topInd = document.getElementById("top-tab-indicator");
    if (topScroll && topInd) {
      updateTopTabsOverflow();
      const activeTop = topScroll.querySelector(".top-tab.active");
      if (activeTop && topScroll.offsetParent !== null) {
        const wTab = activeTop.offsetWidth;
        const inset = (activeTop.classList.contains("pinned") || wTab < 60) ? 5 : 10;
        const x = activeTop.offsetLeft + inset;
        const w = Math.max(8, wTab - inset * 2);
        topInd.style.transform = `translate3d(${x}px, 0, 0) scaleX(${(w / 100).toFixed(4)})`;
        topInd.style.opacity = "1";
      } else {
        topInd.style.opacity = "0";
      }
    }

    // 3. Opera GX workspace rail indicator
    const railList = document.getElementById("ws-rail-list");
    const railInd = document.getElementById("ws-rail-indicator");
    if (railList && railInd) {
      const activeWsBtn = railList.querySelector(".ws-rail-btn.active");
      if (activeWsBtn && railList.offsetParent !== null) {
        railList.classList.add("has-sliding-indicator");
        const y = activeWsBtn.offsetTop + Math.round((activeWsBtn.offsetHeight - 20) / 2);
        const itemColor = activeWsBtn.style.getPropertyValue("--item-color") || "var(--accent)";
        railInd.style.background = itemColor;
        railInd.style.transform = `translate3d(0, ${y}px, 0)`;
        railInd.style.opacity = "1";
      } else {
        railInd.style.opacity = "0";
      }
    }
  }

  let indicatorRaf = 0;
  function scheduleIndicatorsUpdate() {
    if (indicatorRaf) cancelAnimationFrame(indicatorRaf);
    indicatorRaf = requestAnimationFrame(() => {
      indicatorRaf = 0;
      updateSlidingIndicators();
    });
  }

  // Omnibox autocomplete state
  let omniboxOpen = false;
  let acSuggestions = [];
  let acLiveSuggestions = [];
  let acKeywordHints = [];
  let acActiveKeyword = null;
  let acSearchEngineName = "Google";
  let acLivePending = false;
  let acSiteFavicons = {};
  let acSelectedIdx = -1;
  let acRawInput = "";
  let acLastQuery = null;
  let acUserNavigated = false;
  let acLastInputWasDelete = false;
  let acInlineActive = false;

  // Bookmarks, History & Downloads view state
  let bmSelectedFolder = "__all__";
  let bmSearchQuery = "";
  let bmViewMode = (() => {
    try { return localStorage.getItem("chromanion_bm_view") === "grid" ? "grid" : "list"; } catch (_) { return "list"; }
  })();
  let bmSortMode = (() => {
    try {
      const v = localStorage.getItem("chromanion_bm_sort");
      return ["manual", "recent", "title", "domain"].includes(v) ? v : "manual";
    } catch (_) { return "manual"; }
  })();
  let bmSelectedIds = new Set();
  let bmLastSelectedId = null;
  let bmKbActiveId = null;
  let bmComposerOpen = false;
  let bmComposerDraft = { url: "", title: "", folder: "Barre de favoris", error: "" };
  let bmEditingId = null;
  let bmEditDraft = { title: "", url: "", folder: "Barre de favoris", error: "" };
  let bmFolderAddOpen = false;
  let bmRenamingFolder = null;
  let bmDragIds = null;
  let bmMenuOpen = false;
  let bmToastTimer = null;
  let lastScreenshotStatusSeq = 0;
  let screenshotToastTimer = null;
  let bmLastVisibleIds = [];
  let bmLastRenderSig = "";
  let bmForceRerender = false;
  let historySearchQuery = "";
  let historyRangeFilter = "all";
  let historyData = { query: "", items: [], total: 0 };
  let historyPageActive = false;
  let historyQueryTimer = null;
  let downloadsFilter = "all";
  let downloadsSearchQuery = "";

  // Password Manager & Autofill UI state (secrets stay ephemeral & auto-clear after 30s)
  let pwSection = "credentials";
  let pwLastHashUrl = "";
  let pwLastRenderSig = "";
  let pwSearchQuery = "";
  let pwFilter = "all"; // "all" | "vault" | "webview2" | "alerts"
  let pwExportIncludeWv2 = true;
  let pwNeverDomainDraft = "";
  const revealedPasswords = new Map(); // key ("vault:1" or "webview2:...") -> { value, timer }
  function clearAllRevealedPasswords() {
    revealedPasswords.forEach(entry => { if (entry && entry.timer) clearTimeout(entry.timer); });
    revealedPasswords.clear();
  }
  function setRevealedPassword(rk, value) {
    const prev = revealedPasswords.get(rk);
    if (prev && prev.timer) clearTimeout(prev.timer);
    const timer = setTimeout(() => {
      revealedPasswords.delete(rk);
      if (state && (state.active_url || "").toLowerCase().startsWith("chromanion://passwords")) {
        renderPasswordsPage();
      }
    }, 30000);
    revealedPasswords.set(rk, { value, timer });
  }
  function hideRevealedPassword(rk) {
    const prev = revealedPasswords.get(rk);
    if (prev && prev.timer) clearTimeout(prev.timer);
    revealedPasswords.delete(rk);
  }
  function copyTextToClipboard(text, toastLabel) {
    const val = String(text ?? "");
    const done = () => { if (toastLabel) showBmToast(toastLabel); };
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      navigator.clipboard.writeText(val).then(done).catch(() => {
        fallbackCopyText(val);
        done();
      });
    } else {
      fallbackCopyText(val);
      done();
    }
  }
  function fallbackCopyText(text) {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.style.cssText = "position:fixed;left:-9999px;top:0;opacity:0;";
    document.body.appendChild(ta);
    ta.select();
    try { document.execCommand("copy"); } catch (_) {}
    ta.remove();
  }
  function estimateClientPasswordStrength(pw) {
    const s = String(pw || "");
    if (!s) return { level: "none", label: "", bars: 0 };
    if (s.length < 8) return { level: "weak", label: "Faible", bars: 1 };
    let classes = 0;
    if (/[a-z]/.test(s)) classes++;
    if (/[A-Z]/.test(s)) classes++;
    if (/[0-9]/.test(s)) classes++;
    if (/[^a-zA-Z0-9]/.test(s)) classes++;
    if ((s.length >= 12 && classes >= 3) || (s.length >= 16 && classes >= 2)) {
      return { level: "strong", label: "Robuste", bars: 3 };
    }
    if ((s.length >= 10 && classes >= 2) || (s.length >= 8 && classes >= 3)) {
      return { level: "fair", label: "Moyen", bars: 2 };
    }
    return { level: "weak", label: "Faible", bars: 1 };
  }

  let settingsSection = "resources";
  let lastSettingsUrl = "";
  let settingsSearchQuery = "";
  let settingsSearchSelectedIdx = 0;
  let shortcutSearchQuery = "";
  let shortcutFilterModifiedOnly = false;
  let extSearchQuery = "";
  let pendingHighlightSettingId = null;
  let forceSettingsRerender = false;
  let dismissedSettingsStatus = null;
  let dismissedExtStatus = null;
  let confirmClearData = false;
  let confirmResetSettings = false;
  let browserProfiles = [];
  let browserProfilesLoaded = false;
  let browserProfilesScanning = false;
  let selectedImportProfileId = null;
  let importCustomOpen = false;
  let importCustomBrowser = "chrome";
  let importCustomPath = "";
  const importDraft = {
    bookmarks: true,
    history: true,
    cookies: true,
    passwords: true,
    open_tabs: true,
    tabs_in_new_workspace: true,
    downloads: true,
    search_engine: false,
  };
  const clearDataDraft = {
    range: "last_24_hours",
    clear_history: true,
    clear_downloads: false,
    clear_favicons: false,
    clear_cookies: false,
    clear_cache: true,
    clear_site_storage: false,
    clear_autofill: false,
  };
  const settingsDrafts = {
    customMinutes: "",
    searchTemplate: "",
    storeInput: "",
    localInput: "",
    downloadDir: null,
    excludedDomain: "",
    startupUrlInput: "",
    kwToken: "",
    kwName: "",
    kwUrl: "",
  };

  // Tab drag & drop state (pointer-driven for intra-window reorder + cross-window detach/dock)
  let dragTabId = null;
  let dragTabPinned = false;
  let dragFromIndex = -1;
  let dragPointerId = null;
  let dragSourceEl = null;
  let dragDetached = false;
  let dragLastMoveSentAt = 0;
  let pendingTabDrag = null;
  let suppressTabClickUntil = 0;
  let externalDragActive = false;
  let externalDragLastHintSig = "";
  let pendingSnapshot = null;
  let wsHoverExpandTimer = null;

  function send(payload) {
    if (window.ipc && typeof window.ipc.postMessage === "function") {
      window.ipc.postMessage(JSON.stringify(payload));
    }
  }

  function escapeHtml(str) {
    return String(str || "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function highlightMatch(text, query) {
    const raw = String(text || "");
    const tokens = String(query || "")
      .trim()
      .split(/\s+/)
      .filter(Boolean)
      .sort((a, b) => b.length - a.length);
    if (tokens.length === 0) return escapeHtml(raw);
    const escapedTokens = tokens.map(t => t.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
    const re = new RegExp(`(${escapedTokens.join("|")})`, "gi");
    return raw.split(re).map((part, idx) =>
      idx % 2 === 1 ? `<mark class="ac-mark">${escapeHtml(part)}</mark>` : escapeHtml(part)
    ).join("");
  }

  function cleanDisplayUrl(url) {
    return String(url || "").replace(/^https?:\/\//i, "").replace(/\/$/, "");
  }

  function urlHostLetter(url, fallback) {
    try {
      const host = new URL(url).hostname.replace(/^www\./, "");
      if (host) return host[0].toUpperCase();
    } catch (_) {}
    return (fallback || "·").trim()[0]?.toUpperCase() || "·";
  }

  function urlOriginKey(url) {
    try {
      const u = new URL(String(url || "").trim());
      if (u.protocol !== "http:" && u.protocol !== "https:") return null;
      return u.origin.toLowerCase();
    } catch (_) {
      return null;
    }
  }

  function lookupSiteFavicon(url, extraMap = null) {
    const origin = urlOriginKey(url);
    if (!origin) return null;
    const candidates = [origin];
    const m = origin.match(/^(https?):\/\/(.+)$/);
    if (m) {
      const scheme = m[1];
      const host = m[2];
      const altHost = host.startsWith("www.") ? host.slice(4) : `www.${host}`;
      const altScheme = scheme === "https" ? "http" : "https";
      candidates.push(`${scheme}://${altHost}`, `${altScheme}://${host}`, `${altScheme}://${altHost}`);
    }
    for (const c of candidates) {
      if (extraMap && extraMap[c]) return extraMap[c];
      if (state && state.site_favicons && state.site_favicons[c]) {
        return state.site_favicons[c];
      }
    }
    return null;
  }

  function renderTileBadge(el, url, label, icon, color) {
    el.innerHTML = "";
    el.classList.remove("has-favicon", "has-tint");
    el.style.removeProperty("--tile-color");
    if (color) {
      el.classList.add("has-tint");
      el.style.setProperty("--tile-color", colorVar(color));
    }
    if (icon && String(icon).startsWith("svg:")) {
      renderWorkspaceIcon(el, icon, "icon-sm");
    } else if (icon) {
      el.textContent = icon;
    } else {
      applyFaviconToBadge(el, lookupSiteFavicon(url), urlHostLetter(url, label));
    }
  }

  function suggestTitleFromUrl(rawUrl) {
    const cleaned = String(rawUrl || "").trim();
    if (!cleaned) return "";
    try {
      const withScheme = /^[a-z]+:\/\//i.test(cleaned) ? cleaned : `https://${cleaned}`;
      const u = new URL(withScheme);
      const host = u.hostname.replace(/^www\./i, "");
      const parts = host.split(".").filter(Boolean);
      const core = parts.length >= 2 ? parts[parts.length - 2] : (parts[0] || host);
      if (!core) return host;
      return core.charAt(0).toUpperCase() + core.slice(1);
    } catch (_) {
      return "";
    }
  }

  function applyFaviconToBadge(el, faviconKey, fallbackText) {
    const fb = document.createElement("span");
    fb.className = "badge-fallback";
    fb.textContent = fallbackText;
    el.appendChild(fb);
    if (faviconKey) {
      const img = document.createElement("img");
      img.className = "favicon-img";
      img.src = `/favicon/${encodeURIComponent(faviconKey)}`;
      img.alt = "";
      img.decoding = "async";
      img.draggable = false;
      img.addEventListener("error", () => {
        img.remove();
        el.classList.remove("has-favicon");
      });
      el.classList.add("has-favicon");
      el.appendChild(img);
    }
  }

  function looksLikeUrl(input) {
    const t = String(input || "").trim();
    if (!t) return false;
    if (/^(https?:\/\/|file:\/\/|chromanion:\/\/|about:)/i.test(t)) return true;
    if (/\s/.test(t)) return false;
    const low = t.toLowerCase();
    if (low.startsWith("localhost") || low.startsWith("127.0.0.1") || low.startsWith("[::1]")) return true;
    return t.includes(".") && !t.startsWith(".") && !t.endsWith(".");
  }

  function isRecordableUrl(url) {
    return /^https?:\/\/|^file:\/\//i.test(String(url || "").trim());
  }

  function isValidHexColor(val) {
    return /^#[0-9a-fA-F]{6}$/.test(String(val || "").trim());
  }

  function normalizeHexInput(val) {
    const t = String(val || "").trim();
    if (/^#[0-9a-fA-F]{6}$/.test(t)) return t.toLowerCase();
    if (/^#[0-9a-fA-F]{3}$/.test(t)) {
      return "#" + t[1] + t[1] + t[2] + t[2] + t[3] + t[3];
    }
    return null;
  }

  function colorVar(colorId) {
    const raw = String(colorId || "").trim();
    const hex = normalizeHexInput(raw);
    if (hex) return hex;
    return `var(--ws-${COLORS.some(c => c.id === raw) ? raw : "blue"})`;
  }

  function resolveColorToHex(colorId) {
    const hex = normalizeHexInput(colorId);
    if (hex) return hex;
    const isDark = document.documentElement.dataset.theme === "dark" || document.documentElement.dataset.private === "true";
    const found = COLORS.find(c => c.id === colorId) || COLORS[0];
    return isDark ? found.hexDark : found.hexLight;
  }

  const WS_BUILT_IN_ICONS = new Set([
    ...WS_SVG_ICONS.map(i => `svg:${i.id}`),
    ...WS_EMOJI_CATEGORIES.flatMap(c => c.items.map(it => it.v)),
  ]);
  const graphemeSegmenter = typeof Intl !== "undefined" && Intl.Segmenter
    ? new Intl.Segmenter("fr", { granularity: "grapheme" })
    : null;

  function splitGraphemes(str) {
    if (!str) return [];
    if (graphemeSegmenter) {
      return Array.from(graphemeSegmenter.segment(str), s => s.segment);
    }
    return Array.from(str);
  }

  function normalizeWorkspaceIconDisplay(iconVal) {
    const raw = String(iconVal || "🌐").trim();
    if (!raw) return { text: "🌐", isText: false };
    const segs = splitGraphemes(raw);
    const firstEmoji = segs.find(g => /\p{Extended_Pictographic}/u.test(g));
    if (firstEmoji) {
      return { text: firstEmoji, isText: false };
    }
    const short = segs.slice(0, 2).join("").trim();
    if (!short) return { text: "🌐", isText: false };
    const isAsciiText = /^[a-zA-Z0-9._-]+$/.test(short);
    return { text: isAsciiText ? short.toUpperCase() : short, isText: isAsciiText };
  }

  function renderWorkspaceIcon(el, iconVal, sizeClass = "") {
    if (!el) return;
    const raw = String(iconVal || "🌐").trim();
    if (raw.startsWith("svg:")) {
      const id = raw.slice(4);
      const path = WS_SVG_MAP[id] || WS_SVG_MAP.globe;
      el.classList.remove("ws-glyph-text");
      el.innerHTML = `<svg class="icon${sizeClass ? " " + sizeClass : ""}" viewBox="0 0 24 24" aria-hidden="true">${path}</svg>`;
    } else {
      const norm = normalizeWorkspaceIconDisplay(raw);
      el.classList.toggle("ws-glyph-text", norm.isText);
      el.textContent = norm.text;
    }
  }

  function activeWorkspace() {
    if (!state) return null;
    return state.workspaces.find(w => w.id === state.active_workspace_id) || state.workspaces[0] || null;
  }

  function badgeContentKey(tab) {
    if (tab.load_state === "internal") {
      const u = (tab.url || "").toLowerCase();
      if (u.startsWith("chromanion://settings") || u.startsWith("chromanion://extensions")) return "svg:settings";
      if (u.startsWith("chromanion://bookmarks")) return "svg:star";
      if (u.startsWith("chromanion://history")) return "svg:clock";
      if (u.startsWith("chromanion://downloads")) return "svg:download";
      if (u.startsWith("chromanion://passwords")) return "svg:key";
      if (u.startsWith("chromanion://tasks")) return "svg:activity";
      if (u.startsWith("chromanion://about")) return "svg:info";
      return "svg:compass";
    }
    const favKey = tab.favicon_key || lookupSiteFavicon(tab.url) || "";
    return `ext:${favKey}|${urlHostLetter(tab.url, tab.title)}`;
  }

  function updateTabBadge(badge, tab) {
    const key = badgeContentKey(tab);
    if (badge.dataset.glyphKey !== key) {
      badge.dataset.glyphKey = key;
      badge.classList.remove("has-favicon");
      badge.innerHTML = "";
      if (key.startsWith("svg:")) {
        badge.innerHTML = iconSvg(key.slice(4), "icon-xs");
      } else {
        const favKey = tab.favicon_key || lookupSiteFavicon(tab.url);
        applyFaviconToBadge(badge, favKey, urlHostLetter(tab.url, tab.title));
      }
      const sdot = document.createElement("span");
      sdot.className = `state-dot ${tab.load_state}`;
      badge.appendChild(sdot);
      return;
    }
    const sdot = badge.querySelector(".state-dot");
    if (sdot) {
      const nextCls = `state-dot ${tab.load_state}`;
      if (sdot.className !== nextCls) sdot.className = nextCls;
    }
  }

  function createTabBadge(tab) {
    const badge = document.createElement("span");
    badge.className = "tab-badge";
    updateTabBadge(badge, tab);
    return badge;
  }

  function createToggleSwitch(checked, onChange, settingKey = null) {
    const lbl = document.createElement("label");
    lbl.className = "toggle";
    const cb = document.createElement("input");
    cb.type = "checkbox";
    cb.checked = !!checked;
    if (settingKey) cb.dataset.settingToggle = settingKey;
    cb.addEventListener("change", () => onChange(cb.checked));
    const track = document.createElement("span");
    track.className = "toggle-track";
    lbl.append(cb, track);
    return lbl;
  }

  /* ================= CHROME LINK DISPOSITION HELPER ================= */
  function linkDispositionFromEvent(e) {
    if (!e) return "current";
    if (e.type === "auxclick" || e.button === 1) {
      return e.shiftKey ? "foreground_tab" : "background_tab";
    }
    const hasCtrl = !!(e.ctrlKey || e.metaKey);
    const hasShift = !!e.shiftKey;
    if (hasCtrl && hasShift) return "foreground_tab";
    if (hasCtrl) return "background_tab";
    if (hasShift) return "new_window";
    return "current";
  }

  function openUrlWithDisposition(url, disposition, openTabId = null) {
    if (!url) return;
    if (disposition === "current" && openTabId != null) {
      send({ cmd: "activate_tab", tab_id: openTabId });
      return;
    }
    if (disposition === "new_window") {
      send({ cmd: "new_window", private: !!(state && state.is_private), url });
      return;
    }
    if (disposition === "foreground_tab") {
      send({ cmd: "new_tab", url, background: false });
      return;
    }
    if (disposition === "background_tab") {
      send({ cmd: "new_tab", url, background: true });
      return;
    }
    send({ cmd: "navigate", input: url });
  }

