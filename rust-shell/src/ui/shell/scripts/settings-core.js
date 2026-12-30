  /* ================= SETTINGS PAGE ================= */
  const SETTINGS_SECTIONS = [
    { id: "resources", label: "Ressources & Mémoire", icon: "cpu" },
    { id: "appearance", label: "Apparence & Nouvel onglet", icon: "palette" },
    { id: "startup", label: "Navigation & Démarrage", icon: "compass" },
    { id: "privacy", label: "Confidentialité & Moteur", icon: "shield" },
    { id: "extensions", label: "Extensions", icon: "puzzle" },
    { id: "shortcuts", label: "Raccourcis clavier", icon: "keyboard" },
    { id: "import", label: "Importer des données", icon: "upload" },
    { id: "system", label: "Profil & Système", icon: "hardDrive" },
  ];

  const SETTINGS_CATALOG = [
    // Ressources & Mémoire
    { id: "memory_saver_enabled", section: "resources", title: "Économiseur de mémoire automatique", hint: "Met en veille les onglets d'arrière-plan inactifs pour libérer la RAM.", keywords: "ram memoire veille economiseur decharger inactif" },
    { id: "memory_timeout", section: "resources", title: "Délai d'inactivité avant mise en veille", hint: "Durée en minutes avant de décharger un onglet masqué.", keywords: "delai minute timeout veille auto" },
    { id: "memory_lru", section: "resources", title: "Plafond d'onglets actifs en mémoire (LRU)", hint: "Limite le nombre maximal de WebViews gardées actives simultanément.", keywords: "plafond limite lru onglets actifs memoire" },
    { id: "protect_pinned", section: "resources", title: "Protéger les onglets épinglés", hint: "Empêche la mise en veille automatique des onglets épinglés.", keywords: "epingles pin proteger veille" },
    { id: "protect_audible", section: "resources", title: "Protéger les onglets audio", hint: "Détection native Windows de la lecture audio ou vidéo.", keywords: "audio son musique video youtube spotify proteger" },
    { id: "excluded_domains", section: "resources", title: "Sites exclus de la mise en veille", hint: "Liste de domaines toujours conservés en mémoire (ex. mail, messagerie).", keywords: "domaines exclus whitelist sites exceptions mail slack veille" },
    { id: "sleep_now", section: "resources", title: "Libérer la mémoire maintenant", hint: "Met immédiatement en veille tous les onglets externes d'arrière-plan.", keywords: "liberer ram nettoyer maintenant veille" },
    // Apparence & Nouvel onglet
    { id: "layout", section: "appearance", title: "Position des onglets", hint: "Barre latérale gauche, droite ou bande supérieure.", keywords: "disposition layout gauche droite haut onglets barre" },
    { id: "workspace_display", section: "appearance", title: "Affichage des espaces", hint: "Sélecteur compact ou barre latérale d'icônes façon Opera GX.", keywords: "espaces workspaces rail icones opera selecteur" },
    { id: "sidebar_collapsed", section: "appearance", title: "Barre latérale compacte", hint: "Réduit la barre latérale à une colonne d'icônes (Ctrl+B).", keywords: "compact replier reduire sidebar barre" },
    { id: "sidebar_auto_expand_on_hover", section: "appearance", title: "Déplier la barre latérale au survol", hint: "Déplie automatiquement la barre compacte lorsque le curseur passe dessus.", keywords: "deplier survol hover barre laterale repliee compact auto" },
    { id: "show_tab_hover_preview", section: "appearance", title: "Aperçu enrichi des onglets au survol", hint: "Affiche une carte avec aperçu visuel, adresse URL et consommation RAM.", keywords: "apercu infobulle tooltip survol onglet ram url preview" },
    { id: "ui_density", section: "appearance", title: "Densité de l'interface", hint: "Compact, standard ou confortable pour les onglets et les listes.", keywords: "densite taille espacement compact confortable" },
    { id: "theme", section: "appearance", title: "Thème de l'interface", hint: "Synchronisé avec Windows ou forcé en Clair / Sombre.", keywords: "theme sombre clair dark light systeme windows" },
    { id: "web_color_scheme", section: "appearance", title: "Thème préféré des sites web", hint: "Indique aux pages web si vous préférez leur mode clair ou sombre.", keywords: "sites web dark mode sombre clair couleur preferee pages" },
    { id: "accent_mode", section: "appearance", title: "Couleur d'accentuation", hint: "Suit la couleur de l'espace actif ou applique une teinte fixe.", keywords: "couleur accent teinte personnalisation espace" },
    { id: "show_home_button", section: "appearance", title: "Bouton Accueil dans la barre d'outils", hint: "Affiche un bouton Accueil configurable à côté du bouton Actualiser.", keywords: "accueil home bouton barre outils page" },
    { id: "show_full_url", section: "appearance", title: "Afficher l'URL complète", hint: "Affiche toujours https:// et l'adresse complète dans la barre d'adresse.", keywords: "url complete https protocole adresse barre" },
    { id: "show_bookmarks_bar", section: "appearance", title: "Barre de favoris", hint: "Afficher la barre de favoris sous la barre d'adresse (Ctrl+Shift+B).", keywords: "favoris barre bookmarks" },
    { id: "default_zoom", section: "appearance", title: "Zoom par défaut des pages web", hint: "Facteur de zoom appliqué aux pages chargées (75 % à 150 %).", keywords: "zoom grossissement texte taille page lisibilite" },
    { id: "newtab_prefs", section: "appearance", title: "Personnalisation du Nouvel onglet", hint: "Fond d'écran, dégradés, image locale, tuiles personnalisées, horloge et blocs visibles.", keywords: "nouvel onglet newtab accueil recherche raccourcis recent fond ecran wallpaper degrade image tuiles horloge" },
    // Navigation & Démarrage
    { id: "startup", section: "startup", title: "Au démarrage", hint: "Reprendre la session, ouvrir un Nouvel onglet ou des pages spécifiques.", keywords: "demarrage startup session reprendre pages specifiques accueil" },
    { id: "new_tab_position", section: "startup", title: "Position des nouveaux onglets", hint: "Ouvrir à la fin de l'espace ou juste à côté de l'onglet actif.", keywords: "nouvel onglet position ouvrir cote fin" },
    { id: "close_tab_focus", section: "startup", title: "Onglet activé après fermeture", hint: "Basculer sur l'onglet voisin ou revenir au dernier onglet utilisé.", keywords: "fermeture onglet focus voisin dernier utilise" },
    { id: "double_click_close_tab", section: "startup", title: "Double-clic pour fermer un onglet", hint: "Permet de fermer rapidement un onglet par un double-clic.", keywords: "double clic fermer onglet souris" },
    { id: "confirm_close_multiple_tabs", section: "startup", title: "Confirmer avant de fermer plusieurs onglets", hint: "Demande confirmation lors de la fermeture d'une fenêtre contenant plusieurs onglets.", keywords: "confirmer fermeture fenetre plusieurs onglets securite" },
    { id: "autocomplete_prefs", section: "startup", title: "Suggestions de la barre d'adresse", hint: "Suggestions de recherche en direct, favoris, historique et onglets ouverts.", keywords: "autocompletion suggestions direct live recherche barre adresse omnibox favoris historique" },
    { id: "search_keywords", section: "startup", title: "Raccourcis de recherche par site (@mots-clés)", hint: "Rechercher directement sur YouTube (@yt), GitHub (@gh), Wikipédia (@w) ou vos sites personnalisés.", keywords: "raccourcis recherche site mots-cles keywords @yt @gh @w youtube github wikipedia omnibox" },
    { id: "search_engine", section: "startup", title: "Moteur de recherche", hint: "Google, DuckDuckGo, Qwant, Startpage, Brave, Ecosia, Kagi, Perplexity ou URL personnalisée.", keywords: "moteur recherche google duckduckgo qwant brave ecosia kagi perplexity" },
    { id: "download_dir", section: "startup", title: "Dossier et comportement des téléchargements", hint: "Destination par défaut, demande d'emplacement et ouverture automatique du panneau Téléchargements.", keywords: "telechargements dossier downloads enregistrer ouvrir auto" },
    { id: "download_ask_save_as", section: "startup", title: "Demander où enregistrer chaque fichier", hint: "Ouvre la boîte « Enregistrer sous » avant chaque nouveau téléchargement.", keywords: "telechargements demander enregistrer sous emplacement chaque fichier dialogue" },
    // Confidentialité & Moteur
    { id: "adblock_enabled", section: "privacy", title: "Bloqueur de pubs & trackers natif (Rust)", hint: "Filtrage réseau EasyList / EasyPrivacy / Liste FR natif sans extension MV3.", keywords: "adblock pub publicite tracker easylist easyprivacy bloqueur ublock bouclier" },
    { id: "adblock_whitelist", section: "privacy", title: "Liste blanche par domaine (bloqueur)", hint: "Domaines autorisés où le bloqueur natif est automatiquement mis en pause.", keywords: "whitelist liste blanche exception domaine adblock pub" },
    { id: "tracking_prevention", section: "privacy", title: "Protection contre le pistage", hint: "Niveau natif WebView2 : Désactivée, Basique, Équilibrée ou Stricte.", keywords: "pistage trackers cookies confidentialite securite anti-pistage" },
    { id: "smartscreen_enabled", section: "privacy", title: "Protection SmartScreen (anti-phishing & malwares)", hint: "Vérifie la réputation des sites web et téléchargements dangereux via Microsoft Defender SmartScreen.", keywords: "smartscreen phishing malware securite protection reputation sites dangereux telechargements defender" },
    { id: "https_only_mode", section: "privacy", title: "Mode HTTPS uniquement", hint: "Met automatiquement à niveau les adresses http:// vers https:// (hors réseau local).", keywords: "https securite chiffrement ssl upgrade http" },
    { id: "block_popups", section: "privacy", title: "Bloquer les fenêtres pop-up", hint: "Empêche l'ouverture automatique d'onglets pop-up (avec exceptions par domaine).", keywords: "popup fenetres bloquer publicite bloqueur exception" },
    { id: "site_permissions", section: "privacy", title: "Permissions par domaine", hint: "Caméra, micro, géolocalisation, notifications, presse-papiers et exceptions pop-up par site.", keywords: "permissions site domaine camera micro geolocalisation notifications presse-papiers popup cadenas certificat cookies" },
    { id: "record_history", section: "privacy", title: "Enregistrement de l'historique local", hint: "Mémorise les pages visitées pour l'autocomplétion et l'historique.", keywords: "historique navigation enregistrer traces confidentialite" },
    { id: "enable_javascript", section: "privacy", title: "JavaScript sur les pages web", hint: "Autorise ou bloque l'exécution de scripts dans les onglets web.", keywords: "javascript scripts js securite moteur" },
    { id: "enable_swipe_navigation", section: "privacy", title: "Navigation par balayage (pavé tactile)", hint: "Geste à deux doigts gauche/droite pour Précédent / Suivant.", keywords: "balayage swipe geste pave tactile touchpad precedent suivant" },
    { id: "native_autofill", section: "privacy", title: "Saisie automatique des formulaires", hint: "Active ou coupe le remplissage automatique intégré à WebView2.", keywords: "saisie automatique autofill formulaires" },
    { id: "native_password_save", section: "privacy", title: "Enregistrement natif des mots de passe", hint: "À désactiver si vous utilisez Bitwarden ou un gestionnaire externe.", keywords: "mots de passe password bitwarden gestionnaire autofill chromanion://passwords" },
    { id: "password_manager_page", section: "privacy", title: "Gestionnaire de mots de passe (chromanion://passwords)", hint: "Consulter, éditer, générer, importer et exporter vos identifiants et profils de saisie auto.", keywords: "mots de passe passwords coffre identifiants csv export import saisie auto autofill dpapi" },
    { id: "link_status_bar", section: "privacy", title: "Barre d'état des liens au survol", hint: "Affiche l'URL cible en bas de la page au survol d'un lien.", keywords: "liens survol barre etat url" },
    { id: "devtools", section: "privacy", title: "Outils de développement (DevTools)", hint: "Autorise l'inspecteur F12 et le menu Inspecter.", keywords: "devtools f12 inspecteur developpeur debug" },
    { id: "pinch_zoom", section: "privacy", title: "Zoom par pincement (pavé tactile)", hint: "Autorise le zoom fluide à deux doigts sur les pages web.", keywords: "pincement pinch zoom touchpad pave tactile" },
    { id: "clear_on_exit", section: "privacy", title: "Effacer automatiquement à la fermeture", hint: "Supprime l'historique, les cookies ou le cache lorsque la dernière fenêtre se ferme.", keywords: "fermeture quitter effacer automatique cookies cache historique" },
    { id: "clear_browsing_data", section: "privacy", title: "Effacer les données de navigation", hint: "Supprimer historique, cookies, cache, stockage local, favicons et téléchargements.", keywords: "effacer supprimer nettoyer cookies cache historique donnees confidentialite" },
    // Extensions
    { id: "ext_store", section: "extensions", title: "Installer depuis le catalogue en ligne", hint: "Installer une extension depuis la boutique en ligne (Bitwarden, uBlock Lite, Dark Reader…).", keywords: "extensions catalogue boutique web store chrome installer bitwarden ublock" },
    { id: "ext_local", section: "extensions", title: "Charger une extension locale", hint: "Charge un dossier décompressé contenant manifest.json.", keywords: "extension locale manifest developpeur dossier" },
    // Raccourcis clavier
    { id: "shortcuts_list", section: "shortcuts", title: "Raccourcis clavier personnalisables", hint: "Modifier, désactiver ou réinitialiser les raccourcis clavier natifs de Chromanion.", keywords: "raccourcis clavier touches ctrl alt shortcuts personnaliser modifier reinitialiser keybindings" },
    // Importer des données
    { id: "browser_import", section: "import", title: "Importer depuis un autre navigateur", hint: "Importer directement favoris, historique, cookies, onglets et téléchargements depuis Chrome, Firefox ou Opera GX.", keywords: "importer navigateur chrome firefox opera gx edge brave cookies historique favoris onglets migration profil" },
    // Profil & Système
    { id: "app_updates", section: "system", title: "Mises à jour automatiques de Chromanion", hint: "Vérifie GitHub Releases, télécharge l'installateur vérifié SHA-256 et met à jour Chromanion.", keywords: "mise a jour update version github release telecharger installer auto updater" },
    { id: "default_browser", section: "system", title: "Navigateur par défaut Windows", hint: "Ouvre les paramètres Windows « Applications par défaut ».", keywords: "navigateur defaut windows applications par defaut association" },
    { id: "bookmarks_portability", section: "system", title: "Importer / Exporter les favoris (HTML)", hint: "Compatible avec Chrome, Edge, Firefox, Brave et Opera.", keywords: "importer exporter favoris bookmarks html chrome edge firefox" },
    { id: "settings_portability", section: "system", title: "Sauvegarder / Restaurer les paramètres (JSON)", hint: "Exporte ou importe la configuration complète de Chromanion.", keywords: "sauvegarder restaurer exporter importer parametres json backup" },
    { id: "profile_dir", section: "system", title: "Dossier du profil local", hint: "Emplacement de session.json, favoris, historique et cache WebView2.", keywords: "profil dossier explorateur donnees appdata" },
    { id: "reset_settings", section: "system", title: "Réinitialiser les paramètres", hint: "Restaure tous les réglages par défaut sans supprimer vos onglets ni favoris.", keywords: "reinitialiser reset defaut restaurer" },
    { id: "about_chromanion", section: "system", title: "À propos de Chromanion", hint: "Version de l'application, WebView2 Runtime et architecture.", keywords: "version webview2 apropos systeme architecture" },
  ];

  const SEARCH_ENGINE_PRESETS = [
    { label: "Google", tpl: "https://www.google.com/search?q={}" },
    { label: "DuckDuckGo", tpl: "https://duckduckgo.com/?q={}" },
    { label: "Qwant", tpl: "https://www.qwant.com/?q={}" },
    { label: "Startpage", tpl: "https://www.startpage.com/do/dsearch?query={}" },
    { label: "Brave", tpl: "https://search.brave.com/search?q={}" },
    { label: "Ecosia", tpl: "https://www.ecosia.org/search?q={}" },
    { label: "Kagi", tpl: "https://kagi.com/search?q={}" },
    { label: "Perplexity", tpl: "https://www.perplexity.ai/search?q={}" },
  ];

  const FIXED_SHORTCUT_GROUPS = [
    {
      title: "Raccourcis fixes, souris & barre d'adresse",
      items: [
        ["Aller à l'onglet 1..8", "Ctrl+1..8"],
        ["Aller au dernier onglet", "Ctrl+9"],
        ["Ouvrir un lien en arrière-plan (veille)", "Ctrl+clic / Clic milieu"],
        ["Ouvrir un lien au premier plan", "Ctrl+Shift+clic"],
        ["Ouvrir un lien dans une nouvelle fenêtre", "Shift+clic"],
        ["Fermer un onglet à la souris", "Clic milieu sur l'onglet"],
        ["Ouvrir l'adresse dans un nouvel onglet", "Alt+Entrée"],
        ["Compléter l'adresse en www.….com", "Ctrl+Entrée"],
      ],
    },
  ];

  function triggerBookmarksHtmlImport() {
    const inp = document.createElement("input");
    inp.type = "file";
    inp.accept = ".html,.htm,text/html";
    inp.addEventListener("change", () => {
      const f = inp.files && inp.files[0];
      if (!f) return;
      const reader = new FileReader();
      reader.onload = () => {
        if (typeof reader.result === "string") {
          send({ cmd: "import_bookmarks_html", html: reader.result });
        }
      };
      reader.readAsText(f, "utf-8");
    });
    inp.click();
  }

  function triggerSettingsJsonImport() {
    const inp = document.createElement("input");
    inp.type = "file";
    inp.accept = ".json,application/json";
    inp.addEventListener("change", () => {
      const f = inp.files && inp.files[0];
      if (!f) return;
      const reader = new FileReader();
      reader.onload = () => {
        if (typeof reader.result === "string") {
          send({ cmd: "import_settings_json", json: reader.result });
        }
      };
      reader.readAsText(f, "utf-8");
    });
    inp.click();
  }

  function isUrlDomainExcluded(url, excluded) {
    if (!url || !Array.isArray(excluded) || excluded.length === 0) return false;
    try {
      const host = new URL(url).hostname.toLowerCase();
      return excluded.some(d => host === d || host.endsWith("." + d));
    } catch (_) {
      return false;
    }
  }

  function extractHostFromUrl(url) {
    try {
      const u = new URL(url);
      if (u.protocol === "http:" || u.protocol === "https:") return u.hostname.toLowerCase();
    } catch (_) {}
    return "";
  }

  function syncSettingsSectionFromUrl(urlLower) {
    if (urlLower === lastSettingsUrl) return;
    lastSettingsUrl = urlLower;
    if (urlLower.startsWith("chromanion://extensions")) {
      settingsSection = "extensions";
      return;
    }
    const hash = urlLower.split("#")[1] || "";
    if (SETTINGS_SECTIONS.some(s => s.id === hash)) {
      settingsSection = hash;
    }
  }

  function collectSettingsSearchMatches(rawQuery) {
    const q = String(rawQuery || "").trim();
    if (!q) return [];
    const tokens = q.toLowerCase().split(/\s+/).filter(Boolean);
    const secTitleMap = Object.fromEntries(SETTINGS_SECTIONS.map(s => [s.id, s.label]));
    return SETTINGS_CATALOG.filter(entry => {
      const hay = `${entry.title} ${entry.hint} ${entry.keywords} ${secTitleMap[entry.section] || ""}`.toLowerCase();
      return tokens.every(tok => hay.includes(tok));
    });
  }

  function jumpToSetting(sectionId, settingId) {
    settingsSearchQuery = "";
    settingsSearchSelectedIdx = 0;
    const input = document.getElementById("settings-search-input");
    const clearBtn = document.getElementById("settings-search-clear");
    if (input) input.value = "";
    if (clearBtn) clearBtn.classList.remove("visible");
    settingsSection = sectionId;
    pendingHighlightSettingId = settingId || null;
    lastSettingsStructSig = "";
    forceSettingsRerender = true;
    renderSettingsPage(true);
  }

  function renderSettingsNav() {
    const nav = document.getElementById("settings-nav");
    if (!nav) return;
    const syncNavCounts = () => {
      if (!state) return;
      const counts = {
        resources: state.loaded_tabs > 0 ? String(state.loaded_tabs) : "",
        extensions: (state.extensions || []).length > 0 ? String((state.extensions || []).length) : "",
      };
      nav.querySelectorAll(".page-nav-item").forEach(b => {
        const isSearching = settingsSearchQuery.trim().length > 0;
        b.classList.toggle("active", !isSearching && b.dataset.section === settingsSection);
        const badge = b.querySelector(".nav-count");
        if (badge) {
          const val = counts[b.dataset.section] || "";
          badge.textContent = val;
          badge.style.display = val ? "" : "none";
        }
      });
    };
    if (nav.dataset.initialized === "1") {
      syncNavCounts();
      return;
    }
    nav.dataset.initialized = "1";
    nav.innerHTML = `
      <div class="page-nav-head">
        <img src="/logo.png" alt="Chromanion" />
        <span>Paramètres</span>
      </div>
    `;

    const searchWrap = document.createElement("div");
    searchWrap.className = "settings-nav-search";
    searchWrap.innerHTML = iconSvg("search", "icon-xs");
    const searchInput = document.createElement("input");
    searchInput.id = "settings-search-input";
    searchInput.type = "text";
    searchInput.placeholder = "Rechercher… (/)";
    searchInput.setAttribute("aria-label", "Rechercher un paramètre");
    searchInput.value = settingsSearchQuery;

    const clearBtn = document.createElement("button");
    clearBtn.id = "settings-search-clear";
    clearBtn.type = "button";
    clearBtn.className = "settings-nav-search-clear" + (settingsSearchQuery ? " visible" : "");
    clearBtn.title = "Effacer la recherche";
    clearBtn.setAttribute("aria-label", "Effacer la recherche");
    clearBtn.innerHTML = iconSvg("x", "icon-xs");

    const onQueryChange = (val) => {
      settingsSearchQuery = val;
      settingsSearchSelectedIdx = 0;
      clearBtn.classList.toggle("visible", val.trim().length > 0);
      lastSettingsStructSig = "";
      renderSettingsNav();
      renderSettingsPage(false);
    };
    searchInput.addEventListener("input", () => onQueryChange(searchInput.value));
    searchInput.addEventListener("keydown", (e) => {
      if (e.key === "Escape" && searchInput.value) {
        e.stopPropagation();
        searchInput.value = "";
        onQueryChange("");
        return;
      }
      if (!settingsSearchQuery.trim()) return;
      const matches = collectSettingsSearchMatches(settingsSearchQuery);
      if (matches.length === 0) return;
      if (e.key === "ArrowDown") {
        e.preventDefault();
        settingsSearchSelectedIdx = (settingsSearchSelectedIdx + 1) % matches.length;
        const rows = document.querySelectorAll("#settings-container .search-hit-row");
        rows.forEach((r, i) => r.classList.toggle("selected", i === settingsSearchSelectedIdx));
        if (rows[settingsSearchSelectedIdx]) rows[settingsSearchSelectedIdx].scrollIntoView({ block: "nearest" });
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        settingsSearchSelectedIdx = settingsSearchSelectedIdx <= 0 ? matches.length - 1 : settingsSearchSelectedIdx - 1;
        const rows = document.querySelectorAll("#settings-container .search-hit-row");
        rows.forEach((r, i) => r.classList.toggle("selected", i === settingsSearchSelectedIdx));
        if (rows[settingsSearchSelectedIdx]) rows[settingsSearchSelectedIdx].scrollIntoView({ block: "nearest" });
      } else if (e.key === "Enter") {
        e.preventDefault();
        const chosen = matches[settingsSearchSelectedIdx] || matches[0];
        if (chosen) {
          searchInput.blur();
          jumpToSetting(chosen.section, chosen.id);
        }
      }
    });
    clearBtn.addEventListener("click", () => {
      searchInput.value = "";
      onQueryChange("");
      searchInput.focus();
    });

    searchWrap.append(searchInput, clearBtn);
    nav.appendChild(searchWrap);

    SETTINGS_SECTIONS.forEach(item => {
      const b = document.createElement("button");
      b.className = "page-nav-item" + (settingsSection === item.id ? " active" : "");
      b.dataset.section = item.id;
      const hasCountSlot = item.id === "resources" || item.id === "extensions";
      b.innerHTML = `${iconSvg(item.icon, "icon-sm")}<span>${item.label}</span>${hasCountSlot ? '<span class="nav-count" style="display:none"></span>' : ""}`;
      b.addEventListener("click", () => {
        stopShortcutCapture(true);
        if (settingsSearchQuery.trim()) {
          settingsSearchQuery = "";
          settingsSearchSelectedIdx = 0;
          searchInput.value = "";
          clearBtn.classList.remove("visible");
        }
        confirmClearData = false;
        confirmResetSettings = false;
        if (settingsSection !== item.id || lastSettingsSection === "__search__") {
          settingsSection = item.id;
          lastSettingsStructSig = "";
          renderSettingsPage(true);
        }
      });
      nav.appendChild(b);
    });
    syncNavCounts();
  }

  function settingsStructuralSignature() {
    if (!state) return "";
    if (settingsSearchQuery.trim()) {
      return `search|${settingsSearchQuery.trim().toLowerCase()}`;
    }
    const s = state.settings;
    if (settingsSection === "resources") {
      const loadedSig = state.workspaces
        .flatMap(w => w.tabs
          .filter(t => t.load_state === "loaded" || t.load_state === "loading")
          .map(t => `${w.id}:${t.id}:${t.title}:${t.load_state}:${t.is_audible}:${t.pinned}:${t.sleep_in_secs ?? ""}`))
        .join("|");
      const exclSig = (s.memory_saver_excluded_domains || []).join(",");
      return `res|en:${s.memory_saver_enabled}|to:${s.memory_saver_timeout_secs}|def:${state.deferred_tabs}|active:${state.active_tab_id}|excl:${exclSig}|st:${state.settings_status || ""}|tabs:${loadedSig}`;
    }
    if (settingsSection === "appearance") {
      return `app|isTop:${s.layout === "top"}|acc:${s.accent_mode || "workspace"}|zoom:${s.default_zoom_percent || 100}|den:${s.ui_density || "default"}|hb:${!!s.show_home_button}|hu:${s.home_url || ""}|wcs:${s.web_color_scheme || "system"}|nt:${s.newtab_wallpaper_mode || "none"}:${s.newtab_wallpaper_preset || ""}:${s.newtab_wallpaper_gallery || ""}:${s.newtab_wallpaper_color || ""}:${s.newtab_tile_style || "compact"}:${s.newtab_header_mode || "brand"}`;
    }
    if (settingsSection === "startup") {
      const urlsSig = (s.startup_urls || []).join(",");
      const kwSig = (s.search_keywords || []).map(k => `${k.keyword}:${k.name}:${k.url_template}`).join("|");
      return `start|st:${s.startup}|urls:${urlsSig}|ntp:${s.new_tab_position || "at_end"}|ctf:${s.close_tab_focus || "adjacent"}|se:${s.search_engine_url}|dd:${s.download_dir || ""}|edd:${state.effective_download_dir || ""}|ask:${!!s.download_ask_save_as}|kw:${kwSig}|msg:${state.settings_status || ""}`;
    }
    if (settingsSection === "privacy") {
      const ab = state.adblock || {};
      const abWl = (s.adblock_whitelisted_domains || []).join(",");
      const abLists = (ab.lists || []).map(l => `${l.id}:${l.enabled}:${l.downloaded}:${l.rule_count}:${l.updated_at}:${l.last_error || ""}`).join("|");
      return `priv|ab:${!!s.adblock_enabled}:${!!s.adblock_easylist}:${!!s.adblock_easyprivacy}:${s.adblock_ublock_filters !== false}:${!!s.adblock_liste_fr}:${s.adblock_auto_update !== false}:${!!ab.updating}:${ab.active_rule_count || 0}:${ab.total_blocked_session || 0}:${ab.total_blocked_lifetime || 0}:${ab.status_message || ""}:${abWl}:${abLists}|tp:${s.tracking_prevention || "balanced"}|hc:${state.history_count || 0}|fc:${state.favicon_cache_count || 0}|dc:${(state.downloads || []).length}|cc:${confirmClearData}|msg:${state.settings_status || ""}|cd:${JSON.stringify(clearDataDraft)}`;
    }
    if (settingsSection === "extensions") {
      const exSig = (state.extensions || [])
        .map(e => `${e.key}:${e.version}:${e.wv2_id || ""}:${e.has_popup}:${e.has_side_panel}:${e.has_options}:${e.has_icon}:${e.pinned}:${e.allow_in_private}:${e.name}:${(e.permissions || []).length}:${(e.commands || []).map(c => `${c.name}=${c.shortcut}`).join(",")}`)
        .join("|");
      const recSig = recordingShortcut && recordingShortcut.kind === "ext"
        ? `${recordingShortcut.key}:${recordingShortcut.command}:${shortcutCaptureHint}`
        : "";
      return `ext|st:${state.ext_status || ""}|dis:${dismissedExtStatus || ""}|chk:${!!state.ext_update_checking}|lu:${state.last_ext_update_check || 0}|au:${s.auto_update_extensions !== false}|rec:${recSig}|${exSig}`;
    }
    if (settingsSection === "shortcuts") {
      const bsSig = (state.browser_shortcuts || [])
        .map(b => `${b.action}=${b.shortcut}:${b.is_custom ? 1 : 0}:${b.shadowed_by_extension || ""}:${(b.active_aliases || []).join(",")}`)
        .join("|");
      const recSig = recordingShortcut && recordingShortcut.kind === "browser"
        ? `${recordingShortcut.action}:${shortcutCaptureHint}`
        : "";
      const extCmdCount = (state.extensions || []).reduce((acc, e) => acc + ((e.commands || []).length), 0);
      return `shortcuts|q:${shortcutSearchQuery}|mod:${shortcutFilterModifiedOnly ? 1 : 0}|rec:${recSig}|st:${state.settings_status || ""}|dis:${dismissedSettingsStatus || ""}|ec:${extCmdCount}|${bsSig}`;
    }
    if (settingsSection === "import") {
      const repSig = state.last_import_report
        ? `${state.last_import_report.browser_label}:${state.last_import_report.bookmarks_imported}:${state.last_import_report.history_imported}:${state.last_import_report.cookies_imported}:${state.last_import_report.cookies_locked ? 1 : 0}:${state.last_import_report.cookies_failed || 0}:${state.last_import_report.cookies_skipped_app_bound || 0}:${state.last_import_report.passwords_imported || 0}:${state.last_import_report.passwords_updated || 0}:${state.last_import_report.passwords_locked ? 1 : 0}:${state.last_import_report.passwords_skipped_app_bound || 0}:${state.last_import_report.tabs_imported}:${state.last_import_report.downloads_imported}:${(state.last_import_report.warnings || []).length}`
        : "";
      const bpSig = browserProfiles.map(p => `${p.id}:${p.cookies_locked ? 1 : 0}:${p.has_passwords ? 1 : 0}:${p.passwords_locked ? 1 : 0}`).join(",");
      return `imp|run:${!!state.import_in_progress}|rep:${repSig}|bp:${bpSig}|bpl:${browserProfilesLoaded}|bps:${browserProfilesScanning}|sel:${selectedImportProfileId || ""}|cust:${importCustomOpen}|cb:${importCustomBrowser}|opt:${JSON.stringify(importDraft)}|msg:${state.settings_status || ""}`;
    }
    if (settingsSection === "system") {
      const upd = state.app_update || {};
      const updSig = `${upd.phase || ""}:${upd.available_version || ""}:${upd.bytes_downloaded || 0}:${upd.total_bytes || 0}:${upd.last_check_at || 0}:${upd.status_message || ""}:${upd.error_message || ""}:${s.auto_check_updates !== false}:${s.auto_download_updates !== false}`;
      return `sys|upd:${updSig}|dir:${state.data_dir || ""}|wv2:${state.webview2_version || ""}|bm:${(state.bookmarks || []).length}|hc:${state.history_count || 0}|fc:${state.favicon_cache_count || 0}|ec:${(state.extensions || []).length}|cr:${confirmResetSettings}|msg:${state.settings_status || ""}`;
    }
    return settingsSection;
  }

  function syncSettingsLiveInPlace(container) {
    if (!container || !state) return;
    const s = state.settings;
    const kpiRam = container.querySelector("[data-kpi='ram']");
    if (kpiRam) kpiRam.textContent = `${state.ram_mb} Mo`;
    const kpiProc = container.querySelector("[data-kpi='proc']");
    if (kpiProc) kpiProc.textContent = `${state.process_count} processus`;
    const kpiLoaded = container.querySelector("[data-kpi='loaded']");
    if (kpiLoaded) kpiLoaded.textContent = String(state.loaded_tabs);
    const kpiDef = container.querySelector("[data-kpi='deferred']");
    if (kpiDef) kpiDef.textContent = String(state.deferred_tabs);
    const kpiAuto = container.querySelector("[data-kpi='auto']");
    if (kpiAuto) kpiAuto.textContent = String(state.auto_unloaded_count);

    // Sync toggle switches smoothly in place (preserves thumb glide transition!)
    const toggleValues = {
      memory_saver_enabled: !!s.memory_saver_enabled,
      protect_pinned_tabs: !!s.protect_pinned_tabs,
      protect_audible_tabs: !!s.protect_audible_tabs,
      sidebar_collapsed: !!s.sidebar_collapsed,
      sidebar_auto_expand_on_hover: s.sidebar_auto_expand_on_hover !== false,
      show_tab_hover_preview: s.show_tab_hover_preview !== false,
      show_bookmarks_bar: !!s.show_bookmarks_bar,
      show_home_button: !!s.show_home_button,
      show_full_url: !!s.show_full_url,
      newtab_show_search: s.newtab_show_search !== false,
      newtab_show_shortcuts: s.newtab_show_shortcuts !== false,
      newtab_show_recent: s.newtab_show_recent !== false,
      newtab_show_status: s.newtab_show_status !== false,
      double_click_close_tab: !!s.double_click_close_tab,
      confirm_close_multiple_tabs: !!s.confirm_close_multiple_tabs,
      auto_open_downloads: !!s.auto_open_downloads,
      download_ask_save_as: !!s.download_ask_save_as,
      autocomplete_bookmarks: s.autocomplete_bookmarks !== false,
      autocomplete_history: s.autocomplete_history !== false,
      autocomplete_open_tabs: s.autocomplete_open_tabs !== false,
      autocomplete_search_suggestions: s.autocomplete_search_suggestions !== false,
      smartscreen_enabled: s.smartscreen_enabled !== false,
      https_only_mode: !!s.https_only_mode,
      block_popups: !!s.block_popups,
      record_history: s.record_history !== false,
      enable_javascript: s.enable_javascript !== false,
      enable_swipe_navigation: s.enable_swipe_navigation !== false,
      enable_native_autofill: s.enable_native_autofill !== false,
      enable_native_password_save: s.enable_native_password_save !== false,
      show_link_status_bar: s.show_link_status_bar !== false,
      enable_devtools: s.enable_devtools !== false,
      enable_pinch_zoom: s.enable_pinch_zoom !== false,
      clear_on_exit_history: !!s.clear_on_exit_history,
      clear_on_exit_cookies: !!s.clear_on_exit_cookies,
      clear_on_exit_cache: !!s.clear_on_exit_cache,
      auto_update_extensions: s.auto_update_extensions !== false,
    };
    (state.extensions || []).forEach(ext => {
      toggleValues[`ext:${ext.key}`] = !!ext.enabled;
      toggleValues[`ext-priv:${ext.key}`] = !!ext.allow_in_private;
    });
    container.querySelectorAll("input[data-setting-toggle]").forEach(cb => {
      const k = cb.dataset.settingToggle;
      if (k in toggleValues && cb.checked !== toggleValues[k]) {
        cb.checked = toggleValues[k];
      }
    });

    // Sync segmented controls in place
    const segValues = {
      timeout_secs: String(s.memory_saver_timeout_secs),
      max_loaded_tabs: String(s.max_loaded_tabs),
      layout: String(s.layout),
      workspace_display: String(s.workspace_display || "selector"),
      ui_density: String(s.ui_density || "default"),
      theme: String(s.theme),
      web_color_scheme: String(s.web_color_scheme || "system"),
      default_zoom_percent: String(s.default_zoom_percent || 100),
      startup: String(s.startup),
      new_tab_position: String(s.new_tab_position || "at_end"),
      close_tab_focus: String(s.close_tab_focus || "adjacent"),
      tracking_prevention: String(s.tracking_prevention || "balanced"),
    };
    container.querySelectorAll("[data-seg-group]").forEach(groupEl => {
      const g = groupEl.dataset.segGroup;
      if (!(g in segValues)) return;
      const cur = segValues[g];
      groupEl.querySelectorAll(".seg-btn").forEach(btn => {
        btn.classList.toggle("active", btn.dataset.segVal === cur);
      });
    });
  }

  function applyPendingSettingHighlight(container) {
    if (!pendingHighlightSettingId) return;
    const targetId = pendingHighlightSettingId;
    pendingHighlightSettingId = null;
    requestAnimationFrame(() => {
      const target = container.querySelector(`[data-setting-id="${targetId}"]`);
      if (!target) return;
      target.scrollIntoView({ behavior: prefersReducedMotion() ? "auto" : "smooth", block: "center" });
      target.classList.remove("setting-flash");
      void target.offsetWidth;
      target.classList.add("setting-flash");
      setTimeout(() => target.classList.remove("setting-flash"), 1300);
    });
  }


  const pushMemSettings = (patch) => {
    send({
      cmd: "set_memory_saver",
      enabled: patch.enabled ?? state.settings.memory_saver_enabled,
      timeout_secs: patch.timeout_secs ?? state.settings.memory_saver_timeout_secs,
      max_loaded_tabs: patch.max_loaded_tabs ?? state.settings.max_loaded_tabs,
      protect_pinned: patch.protect_pinned ?? state.settings.protect_pinned_tabs,
      protect_audible: patch.protect_audible ?? state.settings.protect_audible_tabs,
    });
  };

  const pushNewTabPrefs = (patch) => {
    const s = state.settings;
    send({
      cmd: "set_new_tab_prefs",
      show_search: patch.show_search ?? (s.newtab_show_search !== false),
      show_shortcuts: patch.show_shortcuts ?? (s.newtab_show_shortcuts !== false),
      show_recent: patch.show_recent ?? (s.newtab_show_recent !== false),
      show_status: patch.show_status ?? (s.newtab_show_status !== false),
    });
  };

  const pushToolbarPrefs = (patch) => {
    const s = state.settings;
    send({
      cmd: "set_toolbar_prefs",
      show_home_button: patch.show_home_button ?? !!s.show_home_button,
      home_url: patch.home_url ?? (s.home_url || "chromanion://newtab"),
      show_full_url: patch.show_full_url ?? !!s.show_full_url,
      web_color_scheme: patch.web_color_scheme ?? (s.web_color_scheme || "system"),
    });
  };

  const pushTabBehaviorPrefs = (patch) => {
    const s = state.settings;
    send({
      cmd: "set_tab_behavior_prefs",
      new_tab_position: patch.new_tab_position ?? (s.new_tab_position || "at_end"),
      close_tab_focus: patch.close_tab_focus ?? (s.close_tab_focus || "adjacent"),
      double_click_close_tab: patch.double_click_close_tab ?? !!s.double_click_close_tab,
      confirm_close_multiple_tabs: patch.confirm_close_multiple_tabs ?? !!s.confirm_close_multiple_tabs,
      auto_open_downloads: patch.auto_open_downloads ?? !!s.auto_open_downloads,
    });
  };

  const pushAutocompletePrefs = (patch) => {
    const s = state.settings;
    send({
      cmd: "set_autocomplete_prefs",
      bookmarks: patch.bookmarks ?? (s.autocomplete_bookmarks !== false),
      history: patch.history ?? (s.autocomplete_history !== false),
      open_tabs: patch.open_tabs ?? (s.autocomplete_open_tabs !== false),
      search_suggestions: patch.search_suggestions ?? (s.autocomplete_search_suggestions !== false),
    });
  };

  const pushAdblockSettings = (patch) => {
    const s = state.settings;
    send({
      cmd: "set_adblock_settings",
      enabled: patch.enabled ?? (s.adblock_enabled !== false),
      easylist: patch.easylist ?? (s.adblock_easylist !== false),
      easyprivacy: patch.easyprivacy ?? (s.adblock_easyprivacy !== false),
      ublock_filters: patch.ublock_filters ?? (s.adblock_ublock_filters !== false),
      liste_fr: patch.liste_fr ?? !!s.adblock_liste_fr,
      auto_update: patch.auto_update ?? (s.adblock_auto_update !== false),
    });
  };

  const pushPrivacySettings = (patch) => {
    const s = state.settings;
    send({
      cmd: "set_privacy_settings",
      tracking_prevention: patch.tracking_prevention ?? (s.tracking_prevention || "balanced"),
      smartscreen_enabled: patch.smartscreen_enabled ?? (s.smartscreen_enabled !== false),
      record_history: patch.record_history ?? (s.record_history !== false),
      enable_native_autofill: patch.enable_native_autofill ?? (s.enable_native_autofill !== false),
      enable_native_password_save: patch.enable_native_password_save ?? (s.enable_native_password_save !== false),
      show_link_status_bar: patch.show_link_status_bar ?? (s.show_link_status_bar !== false),
      enable_devtools: patch.enable_devtools ?? (s.enable_devtools !== false),
      enable_pinch_zoom: patch.enable_pinch_zoom ?? (s.enable_pinch_zoom !== false),
      https_only_mode: patch.https_only_mode ?? !!s.https_only_mode,
      block_popups: patch.block_popups ?? !!s.block_popups,
      enable_javascript: patch.enable_javascript ?? (s.enable_javascript !== false),
      enable_swipe_navigation: patch.enable_swipe_navigation ?? (s.enable_swipe_navigation !== false),
      clear_on_exit_history: patch.clear_on_exit_history ?? !!s.clear_on_exit_history,
      clear_on_exit_cookies: patch.clear_on_exit_cookies ?? !!s.clear_on_exit_cookies,
      clear_on_exit_cache: patch.clear_on_exit_cache ?? !!s.clear_on_exit_cache,
    });
  };

  const appendSettingsStatus = (container) => {
    if (!state.settings_status) {
      dismissedSettingsStatus = null;
      return;
    }
    if (dismissedSettingsStatus === state.settings_status) return;
    const b = document.createElement("div");
    b.className = "status-banner";
    b.innerHTML = `${iconSvg("info", "icon-sm")}<div>${escapeHtml(state.settings_status)}</div>`;
    const closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "status-banner-close";
    closeBtn.title = "Masquer cette notification";
    closeBtn.setAttribute("aria-label", "Fermer");
    closeBtn.innerHTML = iconSvg("x", "icon-xs");
    closeBtn.addEventListener("click", () => {
      dismissedSettingsStatus = state.settings_status;
      b.remove();
    });
    b.appendChild(closeBtn);
    container.appendChild(b);
  };

  function renderSettingsPage(animateSection = false) {
    renderSettingsNav();

    const container = document.getElementById("settings-container");
    const activeEl = document.activeElement;
    if (
      !forceSettingsRerender &&
      activeEl &&
      container.contains(activeEl) &&
      (activeEl.tagName === "INPUT" || activeEl.tagName === "TEXTAREA") &&
      activeEl.id !== "settings-search-input"
    ) {
      syncSettingsLiveInPlace(container);
      return;
    }

    const wasForced = forceSettingsRerender;
    forceSettingsRerender = false;

    const structSig = settingsStructuralSignature();
    const isSearching = settingsSearchQuery.trim().length > 0;
    const effectiveSection = isSearching ? "__search__" : settingsSection;
    if (!wasForced && effectiveSection === lastSettingsSection && structSig === lastSettingsStructSig && container.childElementCount > 0) {
      syncSettingsLiveInPlace(container);
      return;
    }

    const sectionChanged = lastSettingsSection !== null && lastSettingsSection !== effectiveSection;
    lastSettingsSection = effectiveSection;
    lastSettingsStructSig = structSig;

    container.innerHTML = "";
    if (animateSection || sectionChanged) {
      pulseSectionEnter(container);
    }

    // Global settings search results view
    if (isSearching) {
      const q = settingsSearchQuery.trim();
      const secTitleMap = Object.fromEntries(SETTINGS_SECTIONS.map(s => [s.id, s.label]));
      const matches = collectSettingsSearchMatches(q);
      if (settingsSearchSelectedIdx >= matches.length) settingsSearchSelectedIdx = 0;

      const head = document.createElement("div");
      head.className = "page-header";
      head.innerHTML = `
        <h1 class="page-title">Résultats pour « ${escapeHtml(q)} »</h1>
        <p class="page-sub num">${matches.length} paramètre${matches.length > 1 ? "s" : ""} trouvé${matches.length > 1 ? "s" : ""} dans l'ensemble des sections · Entrée pour ouvrir.</p>
      `;
      container.appendChild(head);

      const group = document.createElement("div");
      group.className = "pref-group";

      if (matches.length === 0) {
        const empty = document.createElement("div");
        empty.className = "empty-state";
        empty.innerHTML = `
          ${iconSvg("search")}
          <div>Aucun paramètre correspondant</div>
          <div class="empty-state-sub">Essayez un autre mot-clé comme « veille », « zoom », « pistage », « favoris » ou « moteur ».</div>
        `;
        group.appendChild(empty);
      } else {
        matches.forEach((entry, idx) => {
          const row = document.createElement("div");
          row.className = "search-hit-row" + (idx === settingsSearchSelectedIdx ? " selected" : "");
          row.tabIndex = 0;
          row.innerHTML = `
            <div class="pref-row-copy">
              <div class="pref-row-label">${highlightMatch(entry.title, q)}</div>
              <div class="pref-row-hint">${highlightMatch(entry.hint, q)}</div>
            </div>
            <span class="search-hit-section">${escapeHtml(secTitleMap[entry.section] || entry.section)}</span>
          `;
          row.addEventListener("mouseenter", () => {
            settingsSearchSelectedIdx = idx;
            group.querySelectorAll(".search-hit-row").forEach((r, i) => r.classList.toggle("selected", i === idx));
          });
          row.addEventListener("click", () => jumpToSetting(entry.section, entry.id));
          row.addEventListener("keydown", (e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              jumpToSetting(entry.section, entry.id);
            }
          });
          group.appendChild(row);
        });
      }
      container.appendChild(group);
      return;
    }

    if (settingsSection === "resources") {
      renderSettingsResourcesSection(container);
      return;
    }
    if (settingsSection === "appearance") {
      renderSettingsAppearanceSection(container);
      return;
    }
    if (settingsSection === "startup") {
      renderSettingsStartupSection(container);
      return;
    }
    if (settingsSection === "privacy") {
      renderSettingsPrivacySection(container);
      return;
    }
    if (settingsSection === "extensions") {
      renderSettingsExtensionsSection(container);
      return;
    }
    if (settingsSection === "shortcuts") {
      renderSettingsShortcutsSection(container);
      return;
    }
    if (settingsSection === "import") {
      renderSettingsImportSection(container);
      return;
    }
    if (settingsSection === "system") {
      renderSettingsSystemSection(container);
    }
  }
