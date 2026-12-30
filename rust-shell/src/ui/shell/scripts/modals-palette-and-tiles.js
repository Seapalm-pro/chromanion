  function renderPaletteAndFeatureModal(card, header, addMenuRow) {
    if (activeModal.type === "command_palette" || activeModal.type === "tab_search") {
      let currentMode = activeModal.type === "tab_search" ? "tabs" : (activeModal.mode || "all");
      const MODES = [
        { id: "all", label: "Tout", prefix: "" },
        { id: "commands", label: "Commandes", prefix: ">" },
        { id: "tabs", label: "Onglets", prefix: "@" },
        { id: "spaces", label: "Espaces & groupes", prefix: "#" },
        { id: "bookmarks", label: "Favoris & historique", prefix: "*" },
      ];

      const head = document.createElement("div");
      head.className = "cmd-head";
      const ico = document.createElement("span");
      ico.className = "cmd-head-ico";
      ico.innerHTML = iconSvg("search", "icon-sm");
      const input = document.createElement("input");
      input.className = "cmd-input";
      input.type = "text";
      input.autocomplete = "off";
      input.spellcheck = false;
      input.placeholder = "Rechercher un onglet, une commande (>), un espace (#), un favori (*) ou une URL…";
      input.value = activeModal.query || "";
      const escTag = document.createElement("span");
      escTag.className = "cmd-esc";
      escTag.textContent = "Échap";
      head.append(ico, input, escTag);
      card.appendChild(head);

      const filtersBar = document.createElement("div");
      filtersBar.className = "cmd-filters";
      const pillButtons = new Map();
      MODES.forEach(m => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = "cmd-filter-pill" + (m.id === currentMode ? " active" : "");
        b.innerHTML = `<span>${escapeHtml(m.label)}</span>${m.prefix ? `<span class="cmd-filter-prefix">${escapeHtml(m.prefix)}</span>` : ""}`;
        b.addEventListener("click", () => {
          currentMode = m.id;
          activeModal.mode = currentMode;
          const v = input.value;
          if (/^[>@#*]/.test(v)) input.value = v.slice(1).trimStart();
          syncModePills();
          selectedIdx = 0;
          renderList();
          input.focus();
        });
        pillButtons.set(m.id, b);
        filtersBar.appendChild(b);
      });
      card.appendChild(filtersBar);

      const listEl = document.createElement("div");
      listEl.className = "cmd-list";
      card.appendChild(listEl);

      const foot = document.createElement("div");
      foot.className = "cmd-foot";
      foot.innerHTML = `
        <div class="cmd-foot-keys">
          <span><kbd>↑</kbd><kbd>↓</kbd> naviguer</span>
          <span><kbd>↵</kbd> exécuter</span>
          <span><kbd>Ctrl+↵</kbd> nouvel onglet</span>
          <span><kbd>Tab</kbd> filtrer</span>
        </div>
        <span id="cmd-count-lbl"></span>
      `;
      card.appendChild(foot);

      let selectedIdx = 0;
      let flatItems = [];

      const syncModePills = () => {
        const raw = input.value || "";
        let eff = currentMode;
        if (raw.startsWith(">")) eff = "commands";
        else if (raw.startsWith("@")) eff = "tabs";
        else if (raw.startsWith("#")) eff = "spaces";
        else if (raw.startsWith("*")) eff = "bookmarks";
        pillButtons.forEach((btn, id) => btn.classList.toggle("active", id === eff));
        return eff;
      };

      const buildCommands = () => {
        const curWs = activeWorkspace();
        const activeTab = curWs ? curWs.tabs.find(t => t.id === state.active_tab_id) : null;
        const s = state.settings || {};
        const sc = (action, fb = "") => getBrowserShortcutDisplay(action, fb);
        const cmds = [
          { title: "Nouvel onglet", meta: "Ouvrir un nouvel onglet dans l'espace actif", icon: "plus", kbd: sc("new_tab", "Ctrl+T"), kw: "new tab creer", run: () => send({ cmd: "new_tab" }) },
          { title: "Replier / déplier la barre latérale", meta: s.sidebar_collapsed ? "Déplier la barre latérale" : "Passer en barre compacte", icon: "layout", kbd: sc("toggle_sidebar", "Ctrl+B"), kw: "sidebar barre laterale compact", run: () => send({ cmd: "toggle_sidebar_collapsed" }) },
          { title: "Nouvel espace de travail", meta: "Créer un nouvel espace coloré", icon: "sparkle", kw: "workspace espace creer", run: () => openModal({ type: "ws_create" }) },
          { title: "Activer / quitter la vue scindée", meta: "Afficher deux onglets côte à côte", icon: "splitView", kbd: sc("toggle_split_view", "Ctrl+Shift+S"), kw: "split view scindee cote", run: () => send({ cmd: "toggle_split_view" }) },
          { title: "Mettre en veille les autres onglets", meta: "Libérer la RAM des onglets d'arrière-plan", icon: "moon", kbd: sc("unload_other_tabs"), kw: "veille ram memoire economiseur sleep", run: () => send({ cmd: "unload_other_tabs" }) },
          { title: "Nouvelle fenêtre", meta: "Ouvrir une nouvelle fenêtre Chromanion", icon: "window", kbd: sc("new_window", "Ctrl+N"), kw: "window fenetre", run: () => send({ cmd: "new_window", private: false }) },
          { title: "Nouvelle fenêtre privée (InPrivate)", meta: "Session isolée sans historique ni traces", icon: "shield", kbd: sc("new_private_window", "Ctrl+Shift+N"), kw: "prive incognito inprivate", run: () => send({ cmd: "new_window", private: true }) },
          { title: "Ouvrir les Favoris", meta: "Gestionnaire de favoris et dossiers", icon: "star", kbd: sc("open_bookmarks", "Ctrl+Shift+O"), kw: "bookmarks favoris", run: () => send({ cmd: "open_bookmarks" }) },
          { title: s.show_bookmarks_bar ? "Masquer la barre de favoris" : "Afficher la barre de favoris", meta: "Basculer la barre de favoris sous la barre d'adresse", icon: "star", kbd: sc("toggle_bookmarks_bar", "Ctrl+Shift+B"), kw: "bookmarks bar favoris", run: () => send({ cmd: "set_show_bookmarks_bar", show: !s.show_bookmarks_bar }) },
          { title: "Ouvrir l'Historique", meta: "Pages visitées récemment", icon: "clock", kbd: sc("open_history", "Ctrl+H"), kw: "history historique", run: () => send({ cmd: "open_history" }) },
          { title: "Ouvrir les Téléchargements", meta: "Fichiers téléchargés", icon: "download", kbd: sc("open_downloads", "Ctrl+J"), kw: "downloads telechargements", run: () => send({ cmd: "open_downloads" }) },
          { title: "Ouvrir les Mots de passe & Saisie auto", meta: "Coffre chiffré DPAPI, générateur, profils et export CSV", icon: "key", kbd: sc("open_passwords"), kw: "passwords mots de passe saisie auto autofill coffre identifiants csv", run: () => send({ cmd: "open_passwords" }) },
          { title: "Ouvrir le Gestionnaire de tâches", meta: "CPU et RAM des onglets, extensions et sous-processus", icon: "activity", kbd: sc("open_task_manager", "Shift+Esc"), kw: "task manager gestionnaire taches processus cpu ram memoire terminer shift+esc", run: () => send({ cmd: "open_task_manager" }) },
          { title: "Ouvrir les Paramètres", meta: "Mémoire, apparence, confidentialité, raccourcis", icon: "settings", kbd: sc("open_settings", "Ctrl+,"), kw: "settings parametres reglages", run: () => send({ cmd: "open_settings", section: "resources" }) },
          { title: "À propos de Chromanion", meta: `Version v${state.app_version || "0.1.0"}, date de compilation, révision Git et mises à jour`, icon: "info", kw: "about a propos version date compilation build commit webview2 mise a jour", run: () => send({ cmd: "open_about" }) },
          { title: "Personnaliser les raccourcis clavier", meta: "Modifier ou réinitialiser les raccourcis de Chromanion", icon: "keyboard", kw: "shortcuts raccourcis clavier touches personnaliser keybindings", run: () => send({ cmd: "open_settings", section: "shortcuts" }) },
          { title: "Effacer les données de navigation", meta: "Historique, cookies, cache et stockage local", icon: "trash", kbd: sc("open_clear_browsing_data", "Ctrl+Shift+Suppr"), kw: "clear supprimer cookies cache", run: () => send({ cmd: "open_clear_browsing_data" }) },
          { title: "Basculer en plein écran", meta: "Mode plein écran", icon: "maximize", kbd: sc("toggle_fullscreen", "F11"), kw: "fullscreen plein ecran", run: () => send({ cmd: "toggle_fullscreen" }) },
          { title: "Outils de développement (DevTools)", meta: "Ouvrir l'inspecteur intégré", icon: "code", kbd: sc("open_devtools", "F12"), kw: "devtools inspecteur console", run: () => send({ cmd: "open_devtools", toggle: true }) },
          { title: "Rechercher dans la page", meta: "Barre de recherche (pages web et pages chromanion://)", icon: "search", kbd: sc("find_in_page", "Ctrl+F"), kw: "find rechercher chercher texte page ctrl+f", run: () => send({ cmd: "open_find_bar" }) },
          { title: "Capture d'écran (zone, visible, page complète)", meta: "Ouvrir l'outil de capture intégré (PNG, PDF, presse-papiers)", icon: "camera", kbd: sc("open_screenshot", "Ctrl+Shift+X"), kw: "screenshot capture ecran zone png pdf clipboard copier", run: () => send({ cmd: "open_screenshot_tool" }) },
          { title: "Médias en cours (contrôleur global)", meta: "Contrôler lecture, pause, son et Picture-in-Picture sur tous les onglets", icon: "music", kbd: sc("toggle_media_hub", "Alt+Shift+M"), kw: "media medias audio video lecture pause son controleur global", run: () => send({ cmd: "toggle_media_hub" }) },
          { title: "Picture-in-Picture (incruster / quitter la vidéo)", meta: "Basculer la vidéo active ou en cours en fenêtre flottante PiP", icon: "pip", kbd: sc("toggle_pip", "Alt+P"), kw: "pip picture in picture image incrustee video flottante", run: () => send({ cmd: "toggle_pip" }) },
          { title: "Capturer la fenêtre visible (PNG)", meta: "Enregistrer immédiatement la zone visible en PNG", icon: "camera", kw: "screenshot capture visible png", run: () => send({ cmd: "execute_screenshot", mode: "visible", format: "png", action: "save" }) },
          { title: "Copier la fenêtre visible dans le presse-papiers", meta: "Capturer et copier l'écran visible", icon: "camera", kw: "screenshot capture copier clipboard presse papiers", run: () => send({ cmd: "execute_screenshot", mode: "visible", format: "png", action: "copy_clipboard" }) },
          { title: "Capturer la page complète (PNG)", meta: "Enregistrer toute la page défilable en PNG", icon: "camera", kw: "screenshot capture page complete full png", run: () => send({ cmd: "execute_screenshot", mode: "full_page", format: "png", action: "save" }) },
          { title: "Exporter la page complète en PDF", meta: "Enregistrer toute la page en PDF vectoriel", icon: "printer", kw: "screenshot capture exporter page complete pdf", run: () => send({ cmd: "execute_screenshot", mode: "full_page", format: "pdf", action: "save" }) },
          { title: "Imprimer la page active", meta: "Dialogue d'impression", icon: "printer", kbd: sc("print_page", "Ctrl+P"), kw: "print imprimer pdf", run: () => send({ cmd: "print_page" }) },
          { title: "Disposition : Barre à gauche", meta: "Onglets verticaux à gauche", icon: "layout", kw: "layout gauche left", run: () => send({ cmd: "set_layout", layout: "left" }) },
          { title: "Disposition : Barre à droite", meta: "Onglets verticaux à droite", icon: "panelRight", kw: "layout droite right", run: () => send({ cmd: "set_layout", layout: "right" }) },
          { title: "Disposition : Barre en haut", meta: "Onglets horizontaux classiques", icon: "window", kw: "layout haut top", run: () => send({ cmd: "set_layout", layout: "top" }) },
          { title: "Thème : Sombre", meta: "Forcer le thème sombre", icon: "moon", kw: "theme dark sombre", run: () => send({ cmd: "set_theme", theme: "dark" }) },
          { title: "Thème : Clair", meta: "Forcer le thème clair", icon: "palette", kw: "theme light clair", run: () => send({ cmd: "set_theme", theme: "light" }) },
          { title: "Thème : Automatique (Windows)", meta: "Suivre le thème du système", icon: "palette", kw: "theme system auto windows", run: () => send({ cmd: "set_theme", theme: "system" }) },
          { title: "Zoom avant", meta: `Zoom actuel : ${state.active_zoom_percent || 100} %`, icon: "plus", kbd: sc("zoom_in", "Ctrl++"), kw: "zoom in agrandir", run: () => send({ cmd: "zoom_in" }) },
          { title: "Zoom arrière", meta: `Zoom actuel : ${state.active_zoom_percent || 100} %`, icon: "sliders", kbd: sc("zoom_out", "Ctrl+-"), kw: "zoom out reduire", run: () => send({ cmd: "zoom_out" }) },
          { title: "Réinitialiser le zoom (100 %)", meta: "Revenir au zoom par défaut", icon: "rotateCcw", kbd: sc("zoom_reset", "Ctrl+0"), kw: "zoom reset", run: () => send({ cmd: "zoom_reset" }) },
        ];
        if (!state.is_private) {
          cmds.splice(10, 0, { title: "Ouvrir les Extensions", meta: "Gérer et installer des extensions Chrome MV3", icon: "puzzle", kw: "extensions bitwarden chrome store", run: () => send({ cmd: "open_settings", section: "extensions" }) });
        }
        if (state.media_playing_count > 0) {
          cmds.splice(1, 0, {
            title: "Mettre en pause tous les médias",
            meta: `${state.media_playing_count} onglet${state.media_playing_count > 1 ? "s" : ""} en lecture`,
            icon: "pause",
            kw: "media pause tout arreter audio video silence",
            run: () => send({ cmd: "pause_all_media" }),
          });
        }
        if (state.can_reopen_closed_tab) {
          cmds.splice(1, 0, { title: "Rouvrir l'onglet fermé", meta: "Restaurer le dernier onglet fermé", icon: "rotateCcw", kbd: sc("reopen_closed_tab", "Ctrl+Shift+T"), kw: "reopen rouvrir ferme", run: () => send({ cmd: "reopen_closed_tab" }) });
        }
        if (activeTab) {
          cmds.splice(2, 0,
            { title: "Dupliquer l'onglet actif", meta: activeTab.title, icon: "layers", kbd: sc("duplicate_tab"), kw: "duplicate dupliquer onglet", run: () => send({ cmd: "duplicate_tab", tab_id: activeTab.id }) },
            { title: activeTab.pinned ? "Désépingler l'onglet actif" : "Épingler l'onglet actif", meta: activeTab.title, icon: "pin", kbd: sc("toggle_pin_tab"), kw: "pin epingler", run: () => send({ cmd: "toggle_pin_tab", tab_id: activeTab.id }) },
            { title: activeTab.is_muted ? "Rétablir le son de l'onglet actif" : "Couper le son de l'onglet actif", meta: activeTab.title, icon: activeTab.is_muted ? "volume" : "volumeX", kbd: sc("toggle_mute_tab", "Ctrl+M"), kw: "mute audio son", run: () => send({ cmd: "toggle_mute_tab", tab_id: activeTab.id }) },
            { title: "Fermer l'onglet actif", meta: activeTab.title, icon: "x", kbd: sc("close_tab", "Ctrl+W"), kw: "close fermer onglet", run: () => send({ cmd: "close_tab", tab_id: activeTab.id }) }
          );
          if (!activeTab.pinned) {
            cmds.splice(4, 0, {
              title: "Créer un sous-groupe avec l'onglet actif…",
              meta: `Dans « ${curWs?.name || "Espace"} »`,
              icon: "folderPlus",
              kw: "groupe sous-groupe tab group creer",
              run: () => openModal({ type: "group_create", tab_id: activeTab.id }),
            });
            if (activeTab.group_id != null) {
              cmds.splice(5, 0, {
                title: "Retirer l'onglet actif de son sous-groupe",
                meta: activeTab.title,
                icon: "layers",
                kw: "retirer degrouper sous-groupe",
                run: () => send({ cmd: "remove_tab_from_group", tab_id: activeTab.id }),
              });
            }
          }
        }
        return cmds;
      };

      const collectGroups = () => {
        const effMode = syncModePills();
        const raw = (input.value || "").trim();
        const cleaned = /^[>@#*]/.test(raw) ? raw.slice(1).trim() : raw;
        const tokens = cleaned.toLowerCase().split(/\s+/).filter(Boolean);
        const matches = (hay) => tokens.length === 0 || tokens.every(t => hay.includes(t));

        const sections = [];

        // 1. Open Tabs
        if (effMode === "all" || effMode === "tabs") {
          const tabItems = [];
          (state.workspaces || []).forEach(w => {
            const gMap = new Map((w.tab_groups || []).map(g => [g.id, g]));
            w.tabs.forEach(t => {
              const grp = t.group_id != null ? gMap.get(t.group_id) : null;
              const hay = `${t.title} ${t.url} ${w.name} ${grp ? grp.title : ""}`.toLowerCase();
              if (!matches(hay)) return;
              const isActive = t.id === state.active_tab_id;
              const isDef = t.load_state === "deferred";
              const isLoaded = t.load_state === "loaded" || t.load_state === "loading";
              const ramBadge = isDef
                ? "En veille · 0 Mo"
                : (typeof t.ram_mb === "number" ? `${t.ram_mb} Mo` : (isActive ? "Actif" : (t.load_state === "internal" ? "Interne" : "En mémoire")));
              tabItems.push({
                kind: "tab",
                title: t.title,
                meta: `${w.name} · ${cleanDisplayUrl(t.url)}`,
                favKey: t.favicon_key || lookupSiteFavicon(t.url),
                wsColor: colorVar(w.color),
                groupTitle: grp ? grp.title : null,
                groupColor: grp ? colorVar(grp.color) : null,
                badge: ramBadge,
                badgeSleep: isDef,
                canSleep: !isActive && isLoaded,
                tabId: t.id,
                score: (isActive ? 5 : 10) + (w.id === state.active_workspace_id ? 3 : 0),
                run: () => { closeModal(); send({ cmd: "activate_tab", tab_id: t.id }); },
              });
            });
          });
          tabItems.sort((a, b) => b.score - a.score);
          const cap = effMode === "tabs" ? 40 : (tokens.length > 0 ? 8 : 6);
          if (tabItems.length > 0) sections.push({ label: "Onglets ouverts", items: tabItems.slice(0, cap) });
        }

        // 2. Workspaces & Tab Sub-groups
        if (effMode === "all" || effMode === "spaces") {
          const spItems = [];
          (state.workspaces || []).forEach(w => {
            const hay = `espace workspace ${w.name}`.toLowerCase();
            if (matches(hay)) {
              spItems.push({
                kind: "workspace",
                title: w.name,
                meta: `${w.tabs.length} onglet${w.tabs.length > 1 ? "s" : ""}${(w.tab_groups || []).length > 0 ? ` · ${w.tab_groups.length} sous-groupe${w.tab_groups.length > 1 ? "s" : ""}` : ""}`,
                wsColor: colorVar(w.color),
                badge: w.id === state.active_workspace_id ? "Actif" : "Espace",
                run: () => { closeModal(); send({ cmd: "switch_workspace", workspace_id: w.id }); },
              });
            }
            (w.tab_groups || []).forEach(g => {
              const cnt = w.tabs.filter(t => t.group_id === g.id).length;
              const ghay = `groupe sous-groupe ${g.title} ${w.name}`.toLowerCase();
              if (matches(ghay)) {
                spItems.push({
                  kind: "group",
                  title: g.title,
                  meta: `Sous-groupe dans ${w.name} · ${cnt} onglet${cnt > 1 ? "s" : ""}`,
                  wsColor: colorVar(g.color),
                  badge: g.collapsed ? "Replié" : "Déplié",
                  run: () => {
                    closeModal();
                    if (w.id !== state.active_workspace_id) {
                      send({ cmd: "switch_workspace", workspace_id: w.id });
                    }
                    send({ cmd: "toggle_tab_group_collapsed", group_id: g.id });
                  },
                });
              }
            });
          });
          const cap = effMode === "spaces" ? 30 : (tokens.length > 0 ? 5 : 4);
          if (spItems.length > 0) sections.push({ label: "Espaces & sous-groupes", items: spItems.slice(0, cap) });
        }

        // 3. Browser Commands
        if (effMode === "all" || effMode === "commands") {
          const cmdItems = [];
          buildCommands().forEach(c => {
            const hay = `${c.title} ${c.meta || ""} ${c.kbd || ""} ${c.kw || ""}`.toLowerCase();
            if (!matches(hay)) return;
            cmdItems.push({
              kind: "command",
              title: c.title,
              meta: c.meta || "",
              icon: c.icon || "command",
              kbd: c.kbd || "",
              run: () => {
                const fn = c.run;
                closeModal(true);
                fn();
              },
            });
          });
          const cap = effMode === "commands" ? 40 : (tokens.length > 0 ? 7 : 5);
          if (cmdItems.length > 0) sections.push({ label: "Commandes", items: cmdItems.slice(0, cap) });
        }

        // 4. Bookmarks & Recent History
        if (effMode === "all" || effMode === "bookmarks") {
          const placeItems = [];
          const seenUrls = new Set();
          (state.bookmarks || []).forEach(b => {
            const hay = `favori bookmark ${b.title} ${b.url} ${b.folder || ""}`.toLowerCase();
            if (!matches(hay)) return;
            seenUrls.add(b.url.toLowerCase());
            placeItems.push({
              kind: "bookmark",
              title: b.title || cleanDisplayUrl(b.url),
              meta: `${b.folder || "Favoris"} · ${cleanDisplayUrl(b.url)}`,
              favKey: lookupSiteFavicon(b.url),
              icon: "star",
              url: b.url,
              run: (bg) => {
                closeModal();
                openUrlWithDisposition(b.url, bg ? "background_tab" : "current");
              },
            });
          });
          (state.recent_history || []).forEach(h => {
            if (seenUrls.has((h.url || "").toLowerCase())) return;
            const hay = `historique ${h.title} ${h.url}`.toLowerCase();
            if (!matches(hay)) return;
            placeItems.push({
              kind: "history",
              title: h.title || cleanDisplayUrl(h.url),
              meta: `Historique · ${cleanDisplayUrl(h.url)}`,
              favKey: lookupSiteFavicon(h.url),
              icon: "clock",
              url: h.url,
              run: (bg) => {
                closeModal();
                openUrlWithDisposition(h.url, bg ? "background_tab" : "current");
              },
            });
          });
          const cap = effMode === "bookmarks" ? 30 : (tokens.length > 0 ? 5 : 0);
          if (cap > 0 && placeItems.length > 0) {
            sections.push({ label: "Favoris & historique", items: placeItems.slice(0, cap) });
          }
        }

        // 5. Settings deep links (when searching in all or commands)
        if ((effMode === "all" || effMode === "commands") && tokens.length > 0) {
          const setItems = [];
          SETTINGS_CATALOG.forEach(entry => {
            const hay = `parametre reglage ${entry.title} ${entry.hint} ${entry.keywords}`.toLowerCase();
            if (!matches(hay)) return;
            setItems.push({
              kind: "setting",
              title: entry.title,
              meta: entry.hint,
              icon: "settings",
              badge: "Paramètre",
              run: () => {
                closeModal(true);
                jumpToSetting(entry.section, entry.id);
              },
            });
          });
          if (setItems.length > 0) sections.push({ label: "Paramètres", items: setItems.slice(0, 4) });
        }

        // 6. Direct Navigation / Web Search fallback
        if (cleaned.length > 0 && (effMode === "all" || effMode === "bookmarks")) {
          const looksUrl = /^(https?:\/\/|chromanion:\/\/|localhost|\d+\.\d+\.\d+\.\d+|[^\s]+\.[a-z]{2,})/i.test(cleaned);
          sections.push({
            label: "Navigation",
            items: [{
              kind: "navigate",
              title: looksUrl ? `Aller à « ${cleaned} »` : `Rechercher « ${cleaned} » sur le web`,
              meta: looksUrl ? "Ouvrir l'adresse" : "Utiliser le moteur de recherche configuré",
              icon: looksUrl ? "arrowUpRight" : "search",
              run: (bg) => {
                closeModal();
                if (bg) send({ cmd: "new_tab", url: cleaned, background: true });
                else send({ cmd: "navigate", input: cleaned });
              },
            }],
          });
        }

        return { sections, cleaned };
      };

      const renderList = () => {
        const { sections, cleaned } = collectGroups();
        flatItems = [];
        sections.forEach(s => s.items.forEach(it => flatItems.push(it)));
        if (selectedIdx >= flatItems.length) selectedIdx = Math.max(0, flatItems.length - 1);

        const countLbl = document.getElementById("cmd-count-lbl");
        if (countLbl) countLbl.textContent = `${flatItems.length} résultat${flatItems.length > 1 ? "s" : ""}`;

        listEl.innerHTML = "";
        if (flatItems.length === 0) {
          const empty = document.createElement("div");
          empty.className = "empty-state";
          empty.style.padding = "26px 12px";
          empty.innerHTML = `<div>Aucun résultat correspondant</div><div class="empty-state-sub">Essayez un titre d'onglet, une commande (&gt;), un espace (#) ou un favori (*).</div>`;
          listEl.appendChild(empty);
          return;
        }

        let flatIdx = 0;
        sections.forEach(sec => {
          const lbl = document.createElement("div");
          lbl.className = "cmd-section-lbl";
          lbl.textContent = sec.label;
          listEl.appendChild(lbl);

          sec.items.forEach(item => {
            const idx = flatIdx++;
            const row = document.createElement("div");
            row.className = "cmd-item" + (idx === selectedIdx ? " selected" : "");
            row.dataset.cmdIdx = String(idx);
            row.setAttribute("role", "option");

            const icoEl = document.createElement("span");
            icoEl.className = "cmd-item-ico";
            if (item.kind === "workspace" || item.kind === "group") {
              const d = document.createElement("span");
              d.className = "ws-dot";
              d.style.background = item.wsColor;
              icoEl.appendChild(d);
            } else if (item.favKey) {
              const img = document.createElement("img");
              img.src = `/favicon/${encodeURIComponent(item.favKey)}`;
              img.alt = "";
              img.onerror = () => { icoEl.innerHTML = iconSvg(item.icon || "globe", "icon-xs"); };
              icoEl.appendChild(img);
            } else {
              icoEl.innerHTML = iconSvg(item.icon || "globe", "icon-xs");
            }

            const copy = document.createElement("div");
            copy.className = "cmd-item-copy";
            const tRow = document.createElement("div");
            tRow.className = "cmd-item-title-row";
            const ttl = document.createElement("span");
            ttl.className = "cmd-item-title";
            ttl.innerHTML = highlightMatch(item.title, cleaned);
            tRow.appendChild(ttl);
            if (item.groupTitle) {
              const gp = document.createElement("span");
              gp.className = "cmd-item-group-pill";
              gp.style.setProperty("--grp-color", item.groupColor);
              gp.textContent = item.groupTitle;
              tRow.appendChild(gp);
            }
            const meta = document.createElement("div");
            meta.className = "cmd-item-meta";
            meta.textContent = item.meta || "";
            copy.append(tRow, meta);

            const right = document.createElement("span");
            right.className = "cmd-item-right";
            if (item.badge) {
              const bdg = document.createElement("span");
              bdg.className = "cmd-item-badge" + (item.badgeSleep ? " sleep" : "");
              bdg.textContent = item.badge;
              right.appendChild(bdg);
            }
            if (item.kbd) {
              const k = document.createElement("span");
              k.className = "menu-kbd";
              k.textContent = item.kbd;
              right.appendChild(k);
            }
            if (item.kind === "tab") {
              if (item.canSleep) {
                const sl = document.createElement("button");
                sl.type = "button";
                sl.className = "cmd-item-action";
                sl.title = "Mettre en veille";
                sl.innerHTML = iconSvg("moon", "icon-xs");
                sl.addEventListener("click", (e) => {
                  e.stopPropagation();
                  send({ cmd: "unload_tab", tab_id: item.tabId });
                });
                right.appendChild(sl);
              }
              const cl = document.createElement("button");
              cl.type = "button";
              cl.className = "cmd-item-action";
              cl.title = "Fermer l'onglet";
              cl.innerHTML = iconSvg("x", "icon-xs");
              cl.addEventListener("click", (e) => {
                e.stopPropagation();
                send({ cmd: "close_tab", tab_id: item.tabId });
              });
              right.appendChild(cl);
            }

            row.append(icoEl, copy, right);
            row.addEventListener("mouseenter", () => {
              selectedIdx = idx;
              listEl.querySelectorAll(".cmd-item").forEach(n => {
                n.classList.toggle("selected", Number(n.dataset.cmdIdx) === selectedIdx);
              });
            });
            row.addEventListener("click", (e) => {
              item.run(!!(e.ctrlKey || e.metaKey));
            });
            listEl.appendChild(row);
          });
        });

        const selEl = listEl.querySelector(`.cmd-item[data-cmd-idx="${selectedIdx}"]`);
        if (selEl) selEl.scrollIntoView({ block: "nearest" });
      };

      input.addEventListener("input", () => {
        activeModal.query = input.value;
        selectedIdx = 0;
        renderList();
      });
      input.addEventListener("keydown", (e) => {
        if (e.key === "ArrowDown") {
          e.preventDefault();
          if (flatItems.length > 0) {
            selectedIdx = (selectedIdx + 1) % flatItems.length;
            renderList();
          }
        } else if (e.key === "ArrowUp") {
          e.preventDefault();
          if (flatItems.length > 0) {
            selectedIdx = selectedIdx <= 0 ? flatItems.length - 1 : selectedIdx - 1;
            renderList();
          }
        } else if (e.key === "Tab") {
          e.preventDefault();
          const curIdx = MODES.findIndex(m => m.id === syncModePills());
          const nextIdx = (curIdx + (e.shiftKey ? -1 : 1) + MODES.length) % MODES.length;
          currentMode = MODES[nextIdx].id;
          activeModal.mode = currentMode;
          if (/^[>@#*]/.test(input.value)) input.value = input.value.slice(1).trimStart();
          selectedIdx = 0;
          renderList();
        } else if (e.key === "Backspace" && input.value === "" && currentMode !== "all") {
          currentMode = "all";
          activeModal.mode = "all";
          selectedIdx = 0;
          renderList();
        } else if (e.key === "Enter") {
          e.preventDefault();
          const chosen = flatItems[selectedIdx];
          if (chosen) chosen.run(!!(e.ctrlKey || e.metaKey));
        }
      });

      renderList();
      setTimeout(() => input.focus(), 0);
      return;
    }

    if (activeModal.type === "nt_tile_menu") {
      const tile = activeModal.tile;
      if (!tile) { closeModal(true); return; }
      card.style.maxWidth = "256px";
      const list = document.createElement("div");
      list.className = "menu-list";
      addMenuRow(list, {
        icon: "arrowUpRight",
        label: "Ouvrir",
        onClick: () => {
          closeModal(true);
          openUrlWithDisposition(tile.url, "current");
        },
      });
      addMenuRow(list, {
        icon: "plus",
        label: "Ouvrir dans un nouvel onglet",
        onClick: () => {
          closeModal(true);
          openUrlWithDisposition(tile.url, "background");
        },
      });
      addMenuRow(list, {
        icon: "refresh",
        label: "Actualiser le favicon",
        onClick: () => {
          send({ cmd: "refresh_new_tab_tile_favicons", url: tile.url, force: true });
          closeModal();
        },
      });
      const sep = document.createElement("div");
      sep.className = "ws-divider";
      list.appendChild(sep);
      if (tile.editable && tile.id != null) {
        addMenuRow(list, {
          icon: "edit",
          label: "Modifier la tuile…",
          onClick: () => openModal({ type: "nt_tile_edit", tile }),
        });
        addMenuRow(list, {
          icon: "trash",
          label: "Supprimer la tuile",
          danger: true,
          onClick: () => {
            send({ cmd: "remove_new_tab_tile", id: tile.id });
            closeModal();
          },
        });
      } else {
        addMenuRow(list, {
          icon: "sliders",
          label: "Activer l'édition des tuiles",
          onClick: () => {
            pushNewTabCustomization({ tiles_source: "custom" });
            closeModal();
          },
        });
      }
      card.appendChild(list);
      return;
    }

    if (activeModal.type === "nt_tile_add" || activeModal.type === "nt_tile_edit") {
      const isEdit = activeModal.type === "nt_tile_edit";
      const existing = isEdit ? activeModal.tile : null;
      card.style.maxWidth = "476px";
      card.appendChild(header(isEdit ? "Modifier la tuile" : "Nouvelle tuile"));

      const existingIcon = existing && existing.icon ? String(existing.icon) : "";
      let iconMode = !existingIcon ? "favicon" : (existingIcon.startsWith("svg:") ? "svg" : "emoji");
      let selectedSvg = existingIcon.startsWith("svg:") ? existingIcon : "svg:globe";
      let emojiText = (!existingIcon.startsWith("svg:") ? existingIcon : "");
      let selectedColor = existing && existing.color ? existing.color : "";
      let titleManuallyEdited = isEdit && !!(existing && existing.title);

      const form = document.createElement("div");
      form.style.cssText = "display:flex;flex-direction:column;gap:12px;";

      // Live tile preview
      const previewWrap = document.createElement("div");
      previewWrap.className = "nt-tile-modal-preview";
      const previewCard = document.createElement("div");
      previewCard.className = "nt-tile-preview-card";
      const previewBadge = document.createElement("span");
      previewBadge.className = "nt-link-mono";
      const previewLabel = document.createElement("span");
      previewLabel.className = "nt-link-label";
      previewCard.append(previewBadge, previewLabel);
      previewWrap.appendChild(previewCard);
      form.appendChild(previewWrap);

      const urlDiv = document.createElement("div");
      urlDiv.innerHTML = `<span class="field-label">Adresse (URL)</span>`;
      const urlInp = document.createElement("input");
      urlInp.className = "text-input";
      urlInp.placeholder = "https://github.com ou youtube.com";
      urlInp.value = existing ? (existing.url || "") : "";
      urlDiv.appendChild(urlInp);

      const titleDiv = document.createElement("div");
      titleDiv.innerHTML = `<span class="field-label">Nom</span>`;
      const titleInp = document.createElement("input");
      titleInp.className = "text-input";
      titleInp.placeholder = "Ex. GitHub, YouTube, Mail…";
      titleInp.maxLength = 60;
      titleInp.value = existing ? (existing.title || "") : "";
      titleDiv.appendChild(titleInp);

      // Quick suggestions from bookmarks & recent history when adding a tile
      if (!isEdit) {
        const existingUrls = new Set((state.settings.newtab_tiles || []).map(t => (t.url || "").toLowerCase()));
        const suggs = [];
        const pushSugg = (title, url) => {
          if (!url || !/^https?:\/\//i.test(url)) return;
          const low = url.toLowerCase();
          if (existingUrls.has(low) || suggs.some(s => s.url.toLowerCase() === low)) return;
          suggs.push({ title: title || suggestTitleFromUrl(url), url });
        };
        (state.recent_history || []).forEach(h => pushSugg(h.title, h.url));
        (state.bookmarks || []).forEach(b => pushSugg(b.title, b.url));
        if (suggs.length > 0) {
          const suggDiv = document.createElement("div");
          suggDiv.innerHTML = `<span class="field-label">Suggestions rapides</span>`;
          const suggRow = document.createElement("div");
          suggRow.className = "nt-tile-suggest-row";
          suggs.slice(0, 6).forEach(sg => {
            const chip = document.createElement("button");
            chip.type = "button";
            chip.className = "nt-tile-suggest-chip";
            chip.title = `${sg.title}\n${sg.url}`;
            const bdg = document.createElement("span");
            bdg.className = "bm-bar-letter";
            applyFaviconToBadge(bdg, lookupSiteFavicon(sg.url), urlHostLetter(sg.url, sg.title));
            const txt = document.createElement("span");
            txt.textContent = sg.title;
            chip.append(bdg, txt);
            chip.addEventListener("click", () => {
              urlInp.value = sg.url;
              titleInp.value = sg.title;
              titleManuallyEdited = true;
              updatePreview();
            });
            suggRow.appendChild(chip);
          });
          suggDiv.appendChild(suggRow);
          form.appendChild(suggDiv);
        }
      }

      form.append(urlDiv, titleDiv);

      // Icon Mode Selector (Favicon auto / Icône SVG / Emoji)
      const iconDiv = document.createElement("div");
      iconDiv.style.cssText = "display:flex;flex-direction:column;gap:8px;";
      iconDiv.innerHTML = `<span class="field-label">Icône de la tuile</span>`;
      const iconModeSeg = document.createElement("div");
      iconModeSeg.className = "nt-seg";
      const iconPanel = document.createElement("div");
      iconDiv.append(iconModeSeg, iconPanel);
      form.appendChild(iconDiv);

      const getCurrentIconValue = () => {
        if (iconMode === "svg") return selectedSvg;
        if (iconMode === "emoji") return emojiText.trim() || null;
        return null;
      };

      const updatePreview = () => {
        const u = urlInp.value.trim();
        const normU = u && !/^[a-z]+:\/\//i.test(u) && u.includes(".") ? `https://${u}` : u;
        const lbl = titleInp.value.trim() || suggestTitleFromUrl(normU) || "Nouvelle tuile";
        previewLabel.textContent = lbl;
        renderTileBadge(previewBadge, normU, lbl, getCurrentIconValue(), selectedColor || null);
      };

      const renderIconControls = () => {
        iconModeSeg.innerHTML = "";
        [
          { id: "favicon", label: "Favicon du site" },
          { id: "svg", label: "Icône" },
          { id: "emoji", label: "Emoji / Texte" },
        ].forEach(opt => {
          const b = document.createElement("button");
          b.type = "button";
          b.className = "nt-seg-btn" + (iconMode === opt.id ? " active" : "");
          b.textContent = opt.label;
          b.addEventListener("click", () => {
            iconMode = opt.id;
            renderIconControls();
            updatePreview();
          });
          iconModeSeg.appendChild(b);
        });

        iconPanel.innerHTML = "";
        if (iconMode === "favicon") {
          const note = document.createElement("div");
          note.className = "nt-drawer-status";
          note.textContent = "Le favicon officiel du site est récupéré automatiquement à l'enregistrement et mis en cache localement.";
          iconPanel.appendChild(note);
        } else if (iconMode === "svg") {
          const grid = document.createElement("div");
          grid.className = "nt-tile-svg-grid";
          WS_SVG_ICONS.slice(0, 24).forEach(ic => {
            const val = `svg:${ic.id}`;
            const b = document.createElement("button");
            b.type = "button";
            b.className = "nt-tile-svg-btn" + (selectedSvg === val ? " active" : "");
            b.title = ic.label;
            renderWorkspaceIcon(b, val, "icon-sm");
            b.addEventListener("click", () => {
              selectedSvg = val;
              renderIconControls();
              updatePreview();
            });
            grid.appendChild(b);
          });
          iconPanel.appendChild(grid);
        } else {
          const wrap = document.createElement("div");
          wrap.style.cssText = "display:flex;flex-direction:column;gap:7px;";
          const quickRow = document.createElement("div");
          quickRow.style.cssText = "display:flex;flex-wrap:wrap;gap:4px;";
          ["⚡", "🚀", "💻", "📧", "🎵", "🎬", "📰", "📚", "🛒", "🎮", "⭐", "🔥"].forEach(em => {
            const b = document.createElement("button");
            b.type = "button";
            b.className = "nt-tile-svg-btn" + (emojiText === em ? " active" : "");
            b.style.cssText = "width:30px;font-size:14px;";
            b.textContent = em;
            b.addEventListener("click", () => {
              emojiText = em;
              emInp.value = em;
              renderIconControls();
              updatePreview();
            });
            quickRow.appendChild(b);
          });
          const emInp = document.createElement("input");
          emInp.className = "text-input";
          emInp.placeholder = "Saisir un emoji ou 1–2 lettres (ex. GH, ⚡)";
          emInp.maxLength = 8;
          emInp.value = emojiText;
          emInp.addEventListener("input", () => {
            emojiText = emInp.value;
            updatePreview();
          });
          wrap.append(quickRow, emInp);
          iconPanel.appendChild(wrap);
        }
      };

      // Color tint picker
      const colDiv = document.createElement("div");
      colDiv.innerHTML = `<span class="field-label">Teinte d'accent (optionnel)</span>`;
      const colRow = document.createElement("div");
      colRow.style.cssText = "display:flex;flex-wrap:wrap;gap:6px;align-items:center;";

      const renderColorButtons = () => {
        colRow.innerHTML = "";
        const noneBtn = document.createElement("button");
        noneBtn.type = "button";
        noneBtn.className = "btn-secondary";
        noneBtn.style.cssText = `height:24px;padding:0 8px;font-size:11px;${selectedColor === "" ? "border-color:var(--accent);color:var(--text);" : ""}`;
        noneBtn.textContent = "Auto";
        noneBtn.addEventListener("click", () => { selectedColor = ""; renderColorButtons(); updatePreview(); });
        colRow.appendChild(noneBtn);
        ["blue", "indigo", "purple", "rose", "orange", "amber", "emerald", "teal", "cyan", "slate"].forEach(cid => {
          const sw = document.createElement("button");
          sw.type = "button";
          sw.style.cssText = `width:22px;height:22px;border-radius:6px;background:${colorVar(cid)};border:1px solid rgba(255,255,255,0.18);${selectedColor === cid ? "box-shadow:0 0 0 2px var(--bg-elevated),0 0 0 4px var(--accent);" : ""}`;
          sw.title = cid;
          sw.addEventListener("click", () => { selectedColor = cid; renderColorButtons(); updatePreview(); });
          colRow.appendChild(sw);
        });
        const hexPick = document.createElement("input");
        hexPick.type = "color";
        hexPick.title = "Couleur personnalisée";
        hexPick.value = isValidHexColor(selectedColor) ? selectedColor : "#3b82f6";
        hexPick.style.cssText = "width:24px;height:24px;border:none;background:transparent;padding:0;cursor:pointer;";
        hexPick.addEventListener("input", () => {
          selectedColor = hexPick.value.toLowerCase();
          updatePreview();
        });
        hexPick.addEventListener("change", () => {
          selectedColor = hexPick.value.toLowerCase();
          renderColorButtons();
          updatePreview();
        });
        colRow.appendChild(hexPick);
      };
      colDiv.appendChild(colRow);
      form.appendChild(colDiv);

      const errEl = document.createElement("div");
      errEl.style.cssText = "display:none;font-size:12px;color:var(--ws-red);";
      form.appendChild(errEl);
      card.appendChild(form);

      urlInp.addEventListener("input", () => {
        if (!titleManuallyEdited) {
          titleInp.value = suggestTitleFromUrl(urlInp.value);
        }
        updatePreview();
      });
      titleInp.addEventListener("input", () => {
        titleManuallyEdited = titleInp.value.trim().length > 0;
        updatePreview();
      });

      renderIconControls();
      renderColorButtons();
      updatePreview();

      const submit = () => {
        const u = urlInp.value.trim();
        if (!u) {
          errEl.textContent = "Saisissez une adresse URL valide.";
          errEl.style.display = "block";
          urlInp.focus();
          return;
        }
        const t = titleInp.value.trim() || suggestTitleFromUrl(u);
        const ic = getCurrentIconValue();
        const col = selectedColor || null;
        if (isEdit && existing) {
          send({ cmd: "update_new_tab_tile", id: existing.id, title: t, url: u, icon: ic, color: col });
        } else {
          send({ cmd: "add_new_tab_tile", title: t, url: u, icon: ic, color: col });
        }
        closeModal();
      };

      [titleInp, urlInp].forEach(inp => {
        inp.addEventListener("keydown", (e) => {
          if (e.key === "Enter") { e.preventDefault(); submit(); }
        });
      });

      const foot = document.createElement("div");
      foot.className = "modal-footer";
      if (isEdit && existing) {
        const del = document.createElement("button");
        del.type = "button";
        del.className = "btn-danger";
        del.style.marginRight = "auto";
        del.textContent = "Supprimer";
        del.addEventListener("click", () => {
          send({ cmd: "remove_new_tab_tile", id: existing.id });
          closeModal();
        });
        foot.appendChild(del);
      }
      const cancel = document.createElement("button");
      cancel.type = "button";
      cancel.className = "btn-secondary";
      cancel.textContent = "Annuler";
      cancel.addEventListener("click", closeModal);
      const ok = document.createElement("button");
      ok.type = "button";
      ok.className = "btn-primary";
      ok.textContent = isEdit ? "Enregistrer" : "Ajouter";
      ok.addEventListener("click", submit);
      foot.append(cancel, ok);
      card.appendChild(foot);
      setTimeout(() => (isEdit ? titleInp : urlInp).focus(), 0);
      return;
    }

    if (activeModal.type === "confirm_close_window") {
      card.style.maxWidth = "400px";
      card.appendChild(header("Fermer la fenêtre ?"));
      const msg = document.createElement("p");
      msg.style.cssText = "margin:0;color:var(--text-muted);font-size:13px;line-height:1.5;";
      msg.textContent = `Cette fenêtre contient ${state.total_tabs} onglets ouverts. Voulez-vous vraiment la fermer ?`;
      card.appendChild(msg);

      const foot = document.createElement("div");
      foot.className = "modal-footer";
      const cancel = document.createElement("button");
      cancel.className = "btn-secondary";
      cancel.textContent = "Annuler";
      cancel.addEventListener("click", closeModal);
      const ok = document.createElement("button");
      ok.className = "btn-danger";
      ok.textContent = "Fermer la fenêtre";
      ok.addEventListener("click", () => {
        closeModal(true);
        send({ cmd: "force_close_window" });
      });
      foot.append(cancel, ok);
      card.appendChild(foot);
      setTimeout(() => ok.focus(), 0);
      return;
    }

    if (activeModal.type === "ext_puzzle") {
      card.style.maxWidth = "340px";
      card.appendChild(header("Extensions"));
      const enabledExts = (state.extensions || []).filter(e => e.enabled);
      const list = document.createElement("div");
      list.className = "menu-list";
      if (enabledExts.length === 0) {
        const empty = document.createElement("div");
        empty.className = "empty-state";
        empty.style.padding = "18px 12px";
        empty.innerHTML = `${iconSvg("puzzle")}<div>Aucune extension active</div>`;
        list.appendChild(empty);
      } else {
        enabledExts.forEach(ext => {
          const row = document.createElement("div");
          row.className = "ext-puzzle-row";

          const mainBtn = document.createElement("button");
          mainBtn.type = "button";
          mainBtn.className = "ext-puzzle-main";
          if (ext.has_icon) {
            const img = document.createElement("img");
            img.src = `/ext-icon/${encodeURIComponent(ext.key)}`;
            img.style.cssText = "width:18px;height:18px;border-radius:4px;object-fit:contain;flex-shrink:0;";
            mainBtn.appendChild(img);
          } else {
            const fb = document.createElement("span");
            fb.className = "ext-fallback-icon";
            fb.textContent = (ext.name || "E").trim()[0]?.toUpperCase() || "E";
            mainBtn.appendChild(fb);
          }
          const nm = document.createElement("span");
          nm.className = "ext-puzzle-name";
          nm.textContent = ext.title || ext.name;
          mainBtn.appendChild(nm);
          mainBtn.addEventListener("click", () => {
            closeModal(true);
            send({ cmd: "click_extension_action", key: ext.key });
          });

          const acts = document.createElement("div");
          acts.className = "ext-puzzle-actions";

          if (ext.has_side_panel && ext.wv2_id) {
            const spBtn = document.createElement("button");
            spBtn.type = "button";
            spBtn.className = "icon-btn";
            spBtn.title = "Ouvrir / fermer le panneau latéral";
            spBtn.innerHTML = iconSvg("panelRight", "icon-xs");
            spBtn.addEventListener("click", (ev) => {
              ev.stopPropagation();
              closeModal(true);
              send({ cmd: "open_extension_side_panel", key: ext.key });
            });
            acts.appendChild(spBtn);
          }

          const pinBtn = document.createElement("button");
          pinBtn.type = "button";
          pinBtn.className = "icon-btn ext-pin-btn" + (ext.pinned ? " pinned" : "");
          pinBtn.title = ext.pinned ? "Désépingler de la barre d'outils" : "Épingler dans la barre d'outils";
          pinBtn.innerHTML = iconSvg("pin", "icon-xs");
          pinBtn.addEventListener("click", (ev) => {
            ev.stopPropagation();
            send({ cmd: "set_extension_pinned", key: ext.key, pinned: !ext.pinned });
          });
          acts.appendChild(pinBtn);

          if (ext.has_options && ext.wv2_id) {
            const optBtn = document.createElement("button");
            optBtn.type = "button";
            optBtn.className = "icon-btn";
            optBtn.title = "Options";
            optBtn.innerHTML = iconSvg("settings", "icon-xs");
            optBtn.addEventListener("click", (ev) => {
              ev.stopPropagation();
              closeModal(true);
              send({ cmd: "open_extension_options", key: ext.key });
            });
            acts.appendChild(optBtn);
          }

          row.append(mainBtn, acts);
          list.appendChild(row);
        });
      }
      card.appendChild(list);

      if (!state.is_private) {
        const foot = document.createElement("div");
        foot.className = "modal-footer";
        const manageBtn = document.createElement("button");
        manageBtn.type = "button";
        manageBtn.className = "btn-secondary";
        manageBtn.innerHTML = `${iconSvg("settings", "icon-xs")}<span>Gérer les extensions</span>`;
        manageBtn.addEventListener("click", () => {
          closeModal(true);
          send({ cmd: "open_settings", section: "extensions" });
        });
        foot.appendChild(manageBtn);
        card.appendChild(foot);
      }
      return;
    }

    if (activeModal.type === "ext_item_menu") {
      const ext = (state.extensions || []).find(e => e.key === activeModal.key);
      if (!ext) { closeModal(true); return; }
      card.style.maxWidth = "290px";
      card.appendChild(header(ext.name));
      const list = document.createElement("div");
      list.className = "menu-list";

      if (Array.isArray(ext.action_menu_items) && ext.action_menu_items.length > 0) {
        ext.action_menu_items.forEach(mi => {
          addMenuRow(list, {
            icon: "puzzle",
            label: mi.title,
            onClick: () => {
              closeModal(true);
              send({ cmd: "trigger_extension_action_context_menu", key: ext.key, menu_item_id: mi.id });
            },
          });
        });
        const sep = document.createElement("div");
        sep.style.cssText = "height:1px;background:var(--border);margin:4px 0;";
        list.appendChild(sep);
      }

      if (ext.has_side_panel && ext.wv2_id) {
        const isSpOpen = !!(state.active_side_panel && state.active_side_panel.ext_key === ext.key);
        addMenuRow(list, {
          icon: "panelRight",
          label: isSpOpen ? "Fermer le panneau latéral" : "Ouvrir le panneau latéral",
          onClick: () => {
            closeModal(true);
            send({ cmd: "open_extension_side_panel", key: ext.key });
          },
        });
      }

      addMenuRow(list, {
        icon: "pin",
        label: ext.pinned ? "Désépingler de la barre d'outils" : "Épingler dans la barre d'outils",
        onClick: () => {
          closeModal(true);
          send({ cmd: "set_extension_pinned", key: ext.key, pinned: !ext.pinned });
        },
      });

      if (ext.has_options && ext.wv2_id) {
        addMenuRow(list, {
          icon: "settings",
          label: "Options",
          onClick: () => {
            closeModal(true);
            send({ cmd: "open_extension_options", key: ext.key });
          },
        });
      }

      if (!state.is_private) {
        addMenuRow(list, {
          icon: "puzzle",
          label: "Gérer les extensions",
          onClick: () => {
            closeModal(true);
            send({ cmd: "open_settings", section: "extensions" });
          },
        });
      }

      card.appendChild(list);
      return;
    }

    if (activeModal.type === "split_layout_picker") {
      const sv = state.active_split;
      card.style.maxWidth = "440px";
      card.appendChild(header("Vue scindée — Gabarits"));

      const grid = document.createElement("div");
      grid.className = "split-picker-grid";

      SPLIT_TEMPLATES.forEach(tpl => {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "split-tpl-card" + (sv && sv.layout === tpl.id ? " active" : "");
        const mini = document.createElement("div");
        mini.className = `split-tpl-mini t-${tpl.id}`;
        for (let i = 0; i < tpl.slots; i++) mini.appendChild(document.createElement("span"));
        const nm = document.createElement("span");
        nm.className = "split-tpl-name";
        nm.textContent = tpl.name;
        const rt = document.createElement("span");
        rt.className = "split-tpl-ratio";
        rt.textContent = tpl.ratio;
        btn.append(mini, nm, rt);
        btn.addEventListener("click", () => {
          send({ cmd: "set_split_layout", layout: tpl.id });
          closeModal(true);
        });
        grid.appendChild(btn);
      });
      card.appendChild(grid);

      if (sv) {
        const presetsRow = document.createElement("div");
        presetsRow.className = "split-presets-row";
        const lbl = document.createElement("span");
        lbl.className = "split-presets-lbl";
        lbl.textContent = "Proportions";
        presetsRow.appendChild(lbl);

        const presets = sv.layout === "columns3"
          ? [
              { label: "33 / 33 / 33", col_ratio: 1 / 3, col_ratio_2: 2 / 3 },
              { label: "25 / 50 / 25", col_ratio: 0.25, col_ratio_2: 0.75 },
              { label: "50 / 25 / 25", col_ratio: 0.50, col_ratio_2: 0.75 },
            ]
          : sv.layout === "rows2"
          ? [
              { label: "50 / 50", row_ratio: 0.5 },
              { label: "65 / 35", row_ratio: 0.65 },
              { label: "35 / 65", row_ratio: 0.35 },
            ]
          : [
              { label: "50 / 50", col_ratio: 0.5, row_ratio: 0.5 },
              { label: "65 / 35", col_ratio: 0.65 },
              { label: "35 / 65", col_ratio: 0.35 },
            ];

        presets.forEach(p => {
          const b = document.createElement("button");
          b.type = "button";
          b.className = "split-preset-pill";
          const isCur =
            (p.col_ratio == null || Math.abs((sv.col_ratio ?? 0.5) - p.col_ratio) < 0.03) &&
            (p.col_ratio_2 == null || Math.abs((sv.col_ratio_2 ?? 0.67) - p.col_ratio_2) < 0.03) &&
            (p.row_ratio == null || Math.abs((sv.row_ratio ?? 0.5) - p.row_ratio) < 0.03);
          if (isCur) b.classList.add("active");
          b.textContent = p.label;
          b.addEventListener("click", () => {
            send({
              cmd: "resize_split_view",
              col_ratio: p.col_ratio,
              col_ratio_2: p.col_ratio_2,
              row_ratio: p.row_ratio,
              commit: true,
            });
            closeModal(true);
          });
          presetsRow.appendChild(b);
        });
        card.appendChild(presetsRow);

        const actRow = document.createElement("div");
        actRow.className = "split-picker-actions";

        const swapBtn = document.createElement("button");
        swapBtn.type = "button";
        swapBtn.className = "btn-secondary";
        swapBtn.style.cssText = "flex:1;display:inline-flex;align-items:center;justify-content:center;gap:6px;";
        swapBtn.innerHTML = `${iconSvg("swapHoriz", "icon-xs")}<span>Permuter</span>`;
        swapBtn.addEventListener("click", () => {
          send({ cmd: "swap_split_panes" });
          closeModal(true);
        });

        const exitBtn = document.createElement("button");
        exitBtn.type = "button";
        exitBtn.className = "btn-danger";
        exitBtn.style.cssText = "flex:1;display:inline-flex;align-items:center;justify-content:center;gap:6px;";
        exitBtn.innerHTML = `${iconSvg("maximize", "icon-xs")}<span>Quitter la vue</span>`;
        exitBtn.addEventListener("click", () => {
          send({ cmd: "close_split_view" });
          closeModal(true);
        });

        actRow.append(swapBtn, exitBtn);
        card.appendChild(actRow);
      }

      const hint = document.createElement("div");
      hint.className = "split-picker-hint";
      hint.textContent = "Glissez n'importe quel onglet directement sur la page (ou glissez l'en-tête d'un panneau) pour placer, permuter ou étendre jusqu'à 4 panneaux.";
      card.appendChild(hint);
      return;
    }

    if (activeModal.type === "split_pane_picker") {
      const ws = activeWorkspace();
      const sv = state.active_split;
      const paneIdx = activeModal.pane_index || 0;
      if (!ws || !sv) { closeModal(); return; }

      card.appendChild(header(`Panneau ${paneIdx + 1} — Choisir un onglet`));
      const list = document.createElement("div");
      list.className = "menu-list";
      list.style.cssText = "max-height:320px;overflow-y:auto;";

      const curTabId = sv.pane_tab_ids[paneIdx];
      ws.tabs.forEach(tab => {
        const inIdx = sv.pane_tab_ids.indexOf(tab.id);
        const badgeTxt = tab.id === curTabId ? "Actuel" : (inIdx >= 0 ? `Permuter (${inIdx + 1})` : "");
        addMenuRow(list, {
          icon: tab.id === curTabId ? "check" : "globe",
          label: tab.title || tab.url,
          kbd: badgeTxt,
          onClick: () => {
            if (tab.id !== curTabId) {
              send({ cmd: "replace_split_pane", pane_index: paneIdx, tab_id: tab.id });
            }
            closeModal(true);
          },
        });
      });
      card.appendChild(list);
      return;
    }

    if (activeModal.type === "windows") {
      card.appendChild(header("Fenêtres ouvertes"));
      const list = document.createElement("div");
      list.className = "menu-list";
      (state.windows || []).forEach((w, idx) => {
        const b = document.createElement("button");
        b.className = "ws-item" + (w.is_current ? " active" : "");
        const chk = document.createElement("span");
        chk.className = "ws-item-check";
        if (w.is_current) chk.innerHTML = iconSvg("check", "icon-xs");
        const ic = document.createElement("span");
        ic.innerHTML = iconSvg(w.is_private ? "shield" : "window", "icon-xs");
        const nm = document.createElement("span");
        nm.className = "ws-name";
        nm.textContent = `${w.is_private ? "Privée" : "Fenêtre"} #${idx + 1} — ${w.active_title}`;
        const ct = document.createElement("span");
        ct.className = "ws-count";
        ct.textContent = `${w.tab_count}`;
        b.append(chk, ic, nm, ct);
        b.addEventListener("click", () => {
          send({ cmd: "focus_window", window_id: w.id });
          closeModal();
        });
        list.appendChild(b);
      });
      card.appendChild(list);

      const foot = document.createElement("div");
      foot.className = "modal-footer";
      const newPriv = document.createElement("button");
      newPriv.className = "btn-secondary";
      newPriv.innerHTML = `${iconSvg("shield", "icon-xs")}<span>Fenêtre privée</span>`;
      newPriv.addEventListener("click", () => { closeModal(); send({ cmd: "new_window", private: true }); });
      const newNorm = document.createElement("button");
      newNorm.className = "btn-primary";
      newNorm.innerHTML = `${iconSvg("plus", "icon-xs")}<span>Nouvelle fenêtre</span>`;
      newNorm.addEventListener("click", () => { closeModal(); send({ cmd: "new_window", private: false }); });
      foot.append(newPriv, newNorm);
      card.appendChild(foot);
      return;
    }
  }
