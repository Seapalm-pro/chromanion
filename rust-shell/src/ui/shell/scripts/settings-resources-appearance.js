  /* -------- SECTION 1: RESSOURCES & MÉMOIRE -------- */
  function renderSettingsResourcesSection(container) {
      const head = document.createElement("div");
      head.className = "page-header";
      head.innerHTML = `
        <h1 class="page-title">Ressources &amp; Mémoire</h1>
        <p class="page-sub">Mise en veille automatique des onglets inactifs, exclusions par domaine et chargement à la demande.</p>
      `;
      container.appendChild(head);
      appendSettingsStatus(container);

      const strip = document.createElement("div");
      strip.className = "telemetry-strip";
      strip.innerHTML = `
        <div class="telemetry-cell">
          <div class="telemetry-val" data-kpi="ram">${state.ram_mb} Mo</div>
          <div class="telemetry-lbl" data-kpi="proc">${state.process_count} processus</div>
        </div>
        <div class="telemetry-cell">
          <div class="telemetry-val" data-kpi="loaded">${state.loaded_tabs}</div>
          <div class="telemetry-lbl">WebViews actives</div>
        </div>
        <div class="telemetry-cell">
          <div class="telemetry-val" data-kpi="deferred">${state.deferred_tabs}</div>
          <div class="telemetry-lbl">En veille (0 RAM)</div>
        </div>
        <div class="telemetry-cell">
          <div class="telemetry-val" data-kpi="auto">${state.auto_unloaded_count}</div>
          <div class="telemetry-lbl">Veilles auto (session)</div>
        </div>
      `;
      container.appendChild(strip);

      const tmQuickGroup = document.createElement("div");
      tmQuickGroup.className = "pref-group";
      const tmQuickRow = document.createElement("div");
      tmQuickRow.className = "pref-row";
      tmQuickRow.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Gestionnaire de tâches dédié</div>
          <div class="pref-row-hint">Inspectez en direct le CPU et la RAM de chaque onglet, extension et sous-processus WebView2, et terminez une tâche bloquée (<kbd>Shift+Esc</kbd>).</div>
        </div>
      `;
      const openTmBtn = document.createElement("button");
      openTmBtn.className = "btn-secondary";
      openTmBtn.innerHTML = `${iconSvg("activity", "icon-xs")}<span>Ouvrir chromanion://tasks</span>`;
      openTmBtn.addEventListener("click", () => send({ cmd: "open_task_manager" }));
      tmQuickRow.appendChild(openTmBtn);
      tmQuickGroup.appendChild(tmQuickRow);
      container.appendChild(tmQuickGroup);

      const group = document.createElement("div");
      group.className = "pref-group";

      // Row 1: Master switch
      const rEnable = document.createElement("div");
      rEnable.className = "pref-row";
      rEnable.dataset.settingId = "memory_saver_enabled";
      rEnable.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Économiseur de mémoire automatique</div>
          <div class="pref-row-hint">Décharge la WebView des onglets inactifs et la recharge instantanément à votre retour.</div>
        </div>
      `;
      rEnable.appendChild(createToggleSwitch(state.settings.memory_saver_enabled, (val) => pushMemSettings({ enabled: val }), "memory_saver_enabled"));
      group.appendChild(rEnable);

      if (state.settings.memory_saver_enabled) {
        // Row 2: Timeout
        const curMins = Math.max(1, Math.round(state.settings.memory_saver_timeout_secs / 60));
        const rTimeout = document.createElement("div");
        rTimeout.className = "pref-row stack";
        rTimeout.dataset.settingId = "memory_timeout";
        rTimeout.innerHTML = `
          <div class="pref-row-copy">
            <div class="pref-row-label">Délai d'inactivité avant mise en veille</div>
            <div class="pref-row-hint num">Actuellement réglé sur ${curMins} minute${curMins > 1 ? "s" : ""}.</div>
          </div>
        `;
        const toSeg = document.createElement("div");
        toSeg.className = "segmented full";
        toSeg.dataset.segGroup = "timeout_secs";
        [
          { secs: 60, label: "1 min" },
          { secs: 300, label: "5 min" },
          { secs: 900, label: "15 min" },
          { secs: 1800, label: "30 min" },
          { secs: 3600, label: "60 min" },
        ].forEach(opt => {
          const b = document.createElement("button");
          b.className = "seg-btn" + (state.settings.memory_saver_timeout_secs === opt.secs ? " active" : "");
          b.dataset.segVal = String(opt.secs);
          b.textContent = opt.label;
          b.addEventListener("click", () => {
            settingsDrafts.customMinutes = "";
            forceSettingsRerender = true;
            pushMemSettings({ timeout_secs: opt.secs });
          });
          toSeg.appendChild(b);
        });

        const customRow = document.createElement("div");
        customRow.className = "inline-form";
        const customLbl = document.createElement("span");
        customLbl.style.cssText = "font-size:12px;color:var(--text-muted);";
        customLbl.textContent = "Délai personnalisé :";
        const numWrap = document.createElement("div");
        numWrap.className = "num-unit-wrap";
        const customInput = document.createElement("input");
        customInput.type = "number";
        customInput.min = "1";
        customInput.max = "1440";
        customInput.placeholder = "1–1440";
        customInput.value = settingsDrafts.customMinutes || String(curMins);
        customInput.addEventListener("input", () => { settingsDrafts.customMinutes = customInput.value; });
        const unitSpan = document.createElement("span");
        unitSpan.className = "num-unit-lbl";
        unitSpan.textContent = "min";
        numWrap.append(customInput, unitSpan);
        const customApply = document.createElement("button");
        customApply.className = "btn-secondary";
        customApply.textContent = "Appliquer";
        const applyCustom = () => {
          const mins = parseInt(customInput.value, 10);
          if (!isNaN(mins) && mins >= 1 && mins <= 1440) {
            settingsDrafts.customMinutes = "";
            forceSettingsRerender = true;
            customInput.blur();
            pushMemSettings({ timeout_secs: mins * 60 });
          }
        };
        customApply.addEventListener("click", applyCustom);
        customInput.addEventListener("keydown", (e) => { if (e.key === "Enter") applyCustom(); });
        customRow.append(customLbl, numWrap, customApply);
        rTimeout.append(toSeg, customRow);
        group.appendChild(rTimeout);

        // Row 3: LRU cap
        const rCap = document.createElement("div");
        rCap.className = "pref-row stack";
        rCap.dataset.settingId = "memory_lru";
        rCap.innerHTML = `
          <div class="pref-row-copy">
            <div class="pref-row-label">Plafond d'onglets actifs en mémoire (LRU)</div>
            <div class="pref-row-hint">Décharge les onglets les moins récemment utilisés au-delà de ce seuil.</div>
          </div>
        `;
        const capSeg = document.createElement("div");
        capSeg.className = "segmented full";
        capSeg.dataset.segGroup = "max_loaded_tabs";
        [
          { n: 0, label: "Illimité" },
          { n: 3, label: "3" },
          { n: 5, label: "5" },
          { n: 10, label: "10" },
          { n: 20, label: "20" },
        ].forEach(opt => {
          const b = document.createElement("button");
          b.className = "seg-btn" + (state.settings.max_loaded_tabs === opt.n ? " active" : "");
          b.dataset.segVal = String(opt.n);
          b.textContent = opt.label;
          b.addEventListener("click", () => pushMemSettings({ max_loaded_tabs: opt.n }));
          capSeg.appendChild(b);
        });
        rCap.appendChild(capSeg);
        group.appendChild(rCap);

        // Row 4: Protect pinned
        const rPin = document.createElement("div");
        rPin.className = "pref-row";
        rPin.dataset.settingId = "protect_pinned";
        rPin.innerHTML = `
          <div class="pref-row-copy">
            <div class="pref-row-label">Protéger les onglets épinglés</div>
            <div class="pref-row-hint">Ne jamais mettre en veille automatiquement un onglet épinglé.</div>
          </div>
        `;
        rPin.appendChild(createToggleSwitch(state.settings.protect_pinned_tabs, (val) => pushMemSettings({ protect_pinned: val }), "protect_pinned_tabs"));
        group.appendChild(rPin);

        // Row 5: Protect audible
        const rAud = document.createElement("div");
        rAud.className = "pref-row";
        rAud.dataset.settingId = "protect_audible";
        rAud.innerHTML = `
          <div class="pref-row-copy">
            <div class="pref-row-label">Protéger les onglets audio</div>
            <div class="pref-row-hint">Détection native Windows de la lecture audio ou vidéo en cours.</div>
          </div>
        `;
        rAud.appendChild(createToggleSwitch(state.settings.protect_audible_tabs, (val) => pushMemSettings({ protect_audible: val }), "protect_audible_tabs"));
        group.appendChild(rAud);

        // Row 6: Excluded domains (never sleep)
        const excluded = state.settings.memory_saver_excluded_domains || [];
        const rExcl = document.createElement("div");
        rExcl.className = "pref-row stack";
        rExcl.dataset.settingId = "excluded_domains";
        rExcl.innerHTML = `
          <div class="pref-row-copy">
            <div class="pref-row-label">Sites exclus de la mise en veille</div>
            <div class="pref-row-hint">Ces domaines (et leurs sous-domaines) ne sont jamais déchargés automatiquement.</div>
          </div>
        `;
        const exclForm = document.createElement("div");
        exclForm.className = "inline-form";
        const exclInput = document.createElement("input");
        exclInput.className = "text-input";
        exclInput.placeholder = "Ex. mail.google.com, slack.com, notion.so";
        exclInput.value = settingsDrafts.excludedDomain || "";
        exclInput.addEventListener("input", () => { settingsDrafts.excludedDomain = exclInput.value; });
        const addExcl = () => {
          const val = (exclInput.value || "").trim();
          if (!val) return;
          settingsDrafts.excludedDomain = "";
          exclInput.value = "";
          forceSettingsRerender = true;
          send({ cmd: "add_memory_excluded_domain", domain: val });
        };
        const exclBtn = document.createElement("button");
        exclBtn.className = "btn-secondary";
        exclBtn.textContent = "Ajouter";
        exclBtn.addEventListener("click", addExcl);
        exclInput.addEventListener("keydown", (e) => { if (e.key === "Enter") addExcl(); });
        exclForm.append(exclInput, exclBtn);
        rExcl.appendChild(exclForm);

        if (excluded.length > 0) {
          const chipList = document.createElement("div");
          chipList.className = "domain-chip-list";
          excluded.forEach(dom => {
            const chip = document.createElement("span");
            chip.className = "domain-chip";
            const txt = document.createElement("span");
            txt.textContent = dom;
            const rm = document.createElement("button");
            rm.type = "button";
            rm.className = "domain-chip-rm";
            rm.title = `Retirer ${dom}`;
            rm.innerHTML = iconSvg("x", "icon-xs");
            rm.addEventListener("click", () => send({ cmd: "remove_memory_excluded_domain", domain: dom }));
            chip.append(txt, rm);
            chipList.appendChild(chip);
          });
          rExcl.appendChild(chipList);
        }
        group.appendChild(rExcl);
      }

      // Manual sleep action row
      const rNow = document.createElement("div");
      rNow.className = "pref-row";
      rNow.dataset.settingId = "sleep_now";
      rNow.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Libérer la mémoire maintenant</div>
          <div class="pref-row-hint">Met immédiatement en veille tous les onglets externes d'arrière-plan non protégés.</div>
        </div>
      `;
      const sleepAllBtn = document.createElement("button");
      sleepAllBtn.className = "btn-secondary";
      sleepAllBtn.innerHTML = `${iconSvg("moon", "icon-sm")}<span>Mettre en veille</span>`;
      sleepAllBtn.addEventListener("click", () => send({ cmd: "unload_other_tabs" }));
      rNow.appendChild(sleepAllBtn);
      group.appendChild(rNow);
      container.appendChild(group);

      // Loaded tabs live monitor
      const loadedList = [];
      state.workspaces.forEach(w => {
        w.tabs.forEach(t => {
          if (t.load_state === "loaded" || t.load_state === "loading") {
            loadedList.push({ ws: w, tab: t });
          }
        });
      });

      const monGroup = document.createElement("div");
      monGroup.className = "pref-group";
      const monHead = document.createElement("div");
      monHead.className = "pref-group-head";
      monHead.innerHTML = `
        <div>
          <h2 class="pref-group-title num">Onglets chargés en mémoire (${loadedList.length})</h2>
          <p class="pref-group-desc num">${state.deferred_tabs} autre(s) onglet(s) en veille à 0 RAM.</p>
        </div>
      `;
      monGroup.appendChild(monHead);

      if (loadedList.length === 0) {
        const empty = document.createElement("div");
        empty.className = "empty-state";
        empty.innerHTML = `
          ${iconSvg("moon")}
          <div>Aucune WebView externe active</div>
          <div class="empty-state-sub">Tous vos onglets web sont actuellement déchargés.</div>
        `;
        monGroup.appendChild(empty);
      } else {
        const excludedDomains = state.settings.memory_saver_excluded_domains || [];
        loadedList.forEach(({ ws: w, tab }) => {
          const row = document.createElement("div");
          row.className = "item-row";

          const isDomProtected = isUrlDomainExcluded(tab.url, excludedDomains);
          const tabHost = extractHostFromUrl(tab.url);

          const info = document.createElement("div");
          info.className = "item-main";
          const title = document.createElement("div");
          title.className = "item-title";
          title.textContent = tab.title;
          const meta = document.createElement("div");
          meta.className = "item-meta num";
          const statusTxt = tab.id === state.active_tab_id
            ? "Actif"
            : tab.is_audible
              ? "Audio (protégé)"
              : tab.pinned && state.settings.protect_pinned_tabs
                ? "Épinglé (protégé)"
                : isDomProtected
                  ? "Domaine protégé"
                  : tab.sleep_in_secs != null
                    ? (tab.sleep_in_secs < 60 ? `Veille dans ${tab.sleep_in_secs} s` : `Veille dans ${Math.ceil(tab.sleep_in_secs / 60)} min`)
                    : "En mémoire";
          meta.textContent = `${w.name} · ${statusTxt} · ${cleanDisplayUrl(tab.url)}`;
          info.append(title, meta);

          const acts = document.createElement("div");
          acts.className = "item-actions";
          if (tabHost && !isDomProtected && state.settings.memory_saver_enabled) {
            const protBtn = document.createElement("button");
            protBtn.className = "btn-ghost btn-sm";
            protBtn.title = `Toujours garder ${tabHost} en mémoire`;
            protBtn.textContent = "Protéger";
            protBtn.addEventListener("click", () => send({ cmd: "add_memory_excluded_domain", domain: tabHost }));
            acts.appendChild(protBtn);
          }
          const goBtn = document.createElement("button");
          goBtn.className = "btn-secondary btn-sm";
          goBtn.textContent = "Afficher";
          goBtn.addEventListener("click", () => send({ cmd: "activate_tab", tab_id: tab.id }));
          acts.appendChild(goBtn);

          if (tab.id !== state.active_tab_id) {
            const slBtn = document.createElement("button");
            slBtn.className = "btn-ghost btn-sm";
            slBtn.textContent = "Veille";
            slBtn.addEventListener("click", () => send({ cmd: "unload_tab", tab_id: tab.id }));
            acts.appendChild(slBtn);
          }

          const clBtn = document.createElement("button");
          clBtn.className = "icon-btn";
          clBtn.innerHTML = iconSvg("x", "icon-sm");
          clBtn.title = "Fermer l'onglet";
          clBtn.addEventListener("click", () => send({ cmd: "close_tab", tab_id: tab.id }));
          acts.appendChild(clBtn);

          row.append(info, acts);
          monGroup.appendChild(row);
        });
      }
      container.appendChild(monGroup);
      applyPendingSettingHighlight(container);
      return;
  }

  /* -------- SECTION 2: APPARENCE & DISPOSITION -------- */
  function renderSettingsAppearanceSection(container) {
      const s = state.settings;
      container.innerHTML = `
        <div class="page-header">
          <h1 class="page-title">Apparence &amp; Nouvel onglet</h1>
          <p class="page-sub">Disposition des onglets, thème, densité, couleur d'accentuation, zoom web et contenu du Nouvel onglet.</p>
        </div>
      `;

      // Group 1: Interface & Theme
      const group = document.createElement("div");
      group.className = "pref-group";
      group.innerHTML = `<div class="pref-group-head"><h2 class="pref-group-title">Interface &amp; Disposition</h2></div>`;

      // Layout
      const rLayout = document.createElement("div");
      rLayout.className = "pref-row";
      rLayout.dataset.settingId = "layout";
      rLayout.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Position des onglets</div>
          <div class="pref-row-hint">Commutation instantanée sans recharger la page active.</div>
        </div>
      `;
      const layoutSeg = document.createElement("div");
      layoutSeg.className = "segmented";
      layoutSeg.dataset.segGroup = "layout";
      [
        { id: "left", label: "Gauche" },
        { id: "right", label: "Droite" },
        { id: "top", label: "Haut" },
      ].forEach(opt => {
        const b = document.createElement("button");
        b.className = "seg-btn" + (s.layout === opt.id ? " active" : "");
        b.dataset.segVal = opt.id;
        b.textContent = opt.label;
        b.addEventListener("click", () => send({ cmd: "set_layout", layout: opt.id }));
        layoutSeg.appendChild(b);
      });
      rLayout.appendChild(layoutSeg);
      group.appendChild(rLayout);

      // Workspace display mode
      const rWsDisplay = document.createElement("div");
      rWsDisplay.className = "pref-row";
      rWsDisplay.dataset.settingId = "workspace_display";
      rWsDisplay.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Affichage des espaces</div>
          <div class="pref-row-hint">Sélecteur compact ou barre latérale d'icônes façon Opera GX (compatible avec les onglets en haut).</div>
        </div>
      `;
      const wsDisplaySeg = document.createElement("div");
      wsDisplaySeg.className = "segmented";
      wsDisplaySeg.dataset.segGroup = "workspace_display";
      const curWsDisplay = s.workspace_display || "selector";
      [
        { id: "selector", label: "Sélecteur" },
        { id: "sidebar", label: "Barre d'icônes" },
      ].forEach(opt => {
        const b = document.createElement("button");
        b.className = "seg-btn" + (curWsDisplay === opt.id ? " active" : "");
        b.dataset.segVal = opt.id;
        b.textContent = opt.label;
        b.addEventListener("click", () => send({ cmd: "set_workspace_display", display: opt.id }));
        wsDisplaySeg.appendChild(b);
      });
      rWsDisplay.appendChild(wsDisplaySeg);
      group.appendChild(rWsDisplay);

      if (s.layout !== "top") {
        const rCollapse = document.createElement("div");
        rCollapse.className = "pref-row";
        rCollapse.dataset.settingId = "sidebar_collapsed";
        rCollapse.innerHTML = `
          <div class="pref-row-copy">
            <div class="pref-row-label">Barre latérale compacte</div>
            <div class="pref-row-hint">Réduit la barre à une colonne d'icônes (<code>Ctrl+B</code>).</div>
          </div>
        `;
        rCollapse.appendChild(createToggleSwitch(s.sidebar_collapsed, () => send({ cmd: "toggle_sidebar_collapsed" }), "sidebar_collapsed"));
        group.appendChild(rCollapse);

        const rAutoExpand = document.createElement("div");
        rAutoExpand.className = "pref-row";
        rAutoExpand.dataset.settingId = "sidebar_auto_expand_on_hover";
        rAutoExpand.innerHTML = `
          <div class="pref-row-copy">
            <div class="pref-row-label">Déplier la barre repliée au survol</div>
            <div class="pref-row-hint">Affiche temporairement les titres et sous-groupes lorsque la souris survole la barre compacte.</div>
          </div>
        `;
        rAutoExpand.appendChild(createToggleSwitch(s.sidebar_auto_expand_on_hover !== false, (val) => {
          send({
            cmd: "set_tab_comfort_prefs",
            show_tab_hover_preview: s.show_tab_hover_preview !== false,
            sidebar_auto_expand_on_hover: val,
          });
        }, "sidebar_auto_expand_on_hover"));
        group.appendChild(rAutoExpand);
      }

      const rHoverPreview = document.createElement("div");
      rHoverPreview.className = "pref-row";
      rHoverPreview.dataset.settingId = "show_tab_hover_preview";
      rHoverPreview.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Aperçu enrichi des onglets au survol</div>
          <div class="pref-row-hint">Affiche une info-bulle enrichie (aperçu de page, URL et RAM) au survol de chaque onglet.</div>
        </div>
      `;
      rHoverPreview.appendChild(createToggleSwitch(s.show_tab_hover_preview !== false, (val) => {
        send({
          cmd: "set_tab_comfort_prefs",
          show_tab_hover_preview: val,
          sidebar_auto_expand_on_hover: s.sidebar_auto_expand_on_hover !== false,
        });
      }, "show_tab_hover_preview"));
      group.appendChild(rHoverPreview);

      // Density
      const rDensity = document.createElement("div");
      rDensity.className = "pref-row";
      rDensity.dataset.settingId = "ui_density";
      rDensity.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Densité de l'interface</div>
          <div class="pref-row-hint">Ajuste la hauteur des onglets et l'espacement des listes internes.</div>
        </div>
      `;
      const denSeg = document.createElement("div");
      denSeg.className = "segmented";
      denSeg.dataset.segGroup = "ui_density";
      const curDen = s.ui_density || "default";
      [
        { id: "compact", label: "Compact" },
        { id: "default", label: "Standard" },
        { id: "comfortable", label: "Confortable" },
      ].forEach(opt => {
        const b = document.createElement("button");
        b.className = "seg-btn" + (curDen === opt.id ? " active" : "");
        b.dataset.segVal = opt.id;
        b.textContent = opt.label;
        b.addEventListener("click", () => send({ cmd: "set_ui_density", density: opt.id }));
        denSeg.appendChild(b);
      });
      rDensity.appendChild(denSeg);
      group.appendChild(rDensity);

      // Theme
      const rTheme = document.createElement("div");
      rTheme.className = "pref-row";
      rTheme.dataset.settingId = "theme";
      rTheme.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Thème de l'interface</div>
          <div class="pref-row-hint">Suit par défaut le réglage clair ou sombre de Windows.</div>
        </div>
      `;
      const themeSeg = document.createElement("div");
      themeSeg.className = "segmented";
      themeSeg.dataset.segGroup = "theme";
      [
        { id: "system", label: "Système" },
        { id: "light", label: "Clair" },
        { id: "dark", label: "Sombre" },
      ].forEach(opt => {
        const b = document.createElement("button");
        b.className = "seg-btn" + (s.theme === opt.id ? " active" : "");
        b.dataset.segVal = opt.id;
        b.textContent = opt.label;
        b.addEventListener("click", () => send({ cmd: "set_theme", theme: opt.id }));
        themeSeg.appendChild(b);
      });
      rTheme.appendChild(themeSeg);
      group.appendChild(rTheme);

      // Web content color scheme (prefers-color-scheme on websites)
      const rWebScheme = document.createElement("div");
      rWebScheme.className = "pref-row";
      rWebScheme.dataset.settingId = "web_color_scheme";
      rWebScheme.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Thème préféré des sites web</div>
          <div class="pref-row-hint">Indique aux pages web si vous préférez leur mode clair ou sombre (<code>prefers-color-scheme</code>).</div>
        </div>
      `;
      const wsSchemeSeg = document.createElement("div");
      wsSchemeSeg.className = "segmented";
      wsSchemeSeg.dataset.segGroup = "web_color_scheme";
      const curWebScheme = s.web_color_scheme || "system";
      [
        { id: "system", label: "Auto" },
        { id: "light", label: "Clair" },
        { id: "dark", label: "Sombre" },
      ].forEach(opt => {
        const b = document.createElement("button");
        b.className = "seg-btn" + (curWebScheme === opt.id ? " active" : "");
        b.dataset.segVal = opt.id;
        b.textContent = opt.label;
        b.addEventListener("click", () => pushToolbarPrefs({ web_color_scheme: opt.id }));
        wsSchemeSeg.appendChild(b);
      });
      rWebScheme.appendChild(wsSchemeSeg);
      group.appendChild(rWebScheme);

      // Accent color
      const curAccent = s.accent_mode || "workspace";
      const rAccent = document.createElement("div");
      rAccent.className = "pref-row stack";
      rAccent.dataset.settingId = "accent_mode";
      rAccent.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Couleur d'accentuation</div>
          <div class="pref-row-hint">Par défaut, l'accent suit la couleur de votre espace actif.</div>
        </div>
      `;
      const accentRow = document.createElement("div");
      accentRow.className = "accent-picker-wrap";

      const wsChip = document.createElement("button");
      wsChip.type = "button";
      wsChip.className = "chip-btn" + (curAccent === "workspace" ? " active" : "");
      wsChip.textContent = "Suivre l'espace actif";
      wsChip.addEventListener("click", () => send({ cmd: "set_accent_mode", mode: "workspace" }));
      accentRow.appendChild(wsChip);

      ["blue", "indigo", "purple", "rose", "orange", "amber", "emerald", "teal", "cyan", "slate"].forEach(cid => {
        const cObj = COLORS.find(c => c.id === cid);
        if (!cObj) return;
        const sw = document.createElement("button");
        sw.type = "button";
        sw.className = "accent-swatch" + (curAccent === cid ? " active" : "");
        sw.style.setProperty("--swatch", cObj.css);
        sw.title = cObj.label;
        sw.setAttribute("aria-label", `Accent ${cObj.label}`);
        sw.addEventListener("click", () => send({ cmd: "set_accent_mode", mode: cid }));
        accentRow.appendChild(sw);
      });

      const customHex = document.createElement("input");
      customHex.type = "color";
      customHex.className = "accent-color-custom" + (curAccent.startsWith("#") ? " active" : "");
      customHex.title = "Couleur personnalisée";
      customHex.value = curAccent.startsWith("#") ? curAccent : "#2563eb";
      customHex.addEventListener("change", () => send({ cmd: "set_accent_mode", mode: customHex.value }));
      accentRow.appendChild(customHex);
      if (curAccent.startsWith("#")) {
        const hexTag = document.createElement("span");
        hexTag.className = "accent-hex-tag";
        hexTag.textContent = curAccent.toUpperCase();
        accentRow.appendChild(hexTag);
      }

      rAccent.appendChild(accentRow);
      group.appendChild(rAccent);

      // Bookmarks bar
      const rBmBar = document.createElement("div");
      rBmBar.className = "pref-row";
      rBmBar.dataset.settingId = "show_bookmarks_bar";
      rBmBar.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Barre de favoris</div>
          <div class="pref-row-hint">Afficher sous la barre d'adresse (<code>Ctrl+Shift+B</code>).</div>
        </div>
      `;
      rBmBar.appendChild(createToggleSwitch(!!s.show_bookmarks_bar, (val) => send({ cmd: "set_show_bookmarks_bar", show: val }), "show_bookmarks_bar"));
      group.appendChild(rBmBar);

      // Home button + custom home URL
      const rHome = document.createElement("div");
      rHome.className = s.show_home_button ? "pref-row stack" : "pref-row";
      rHome.dataset.settingId = "show_home_button";
      const rHomeHead = document.createElement("div");
      rHomeHead.className = "pref-row-head";
      rHomeHead.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Bouton Accueil dans la barre d'outils</div>
          <div class="pref-row-hint">Affiche un bouton Accueil à côté du bouton Actualiser (<code>Alt+Origine</code>).</div>
        </div>
      `;
      rHomeHead.appendChild(createToggleSwitch(!!s.show_home_button, (val) => pushToolbarPrefs({ show_home_button: val }), "show_home_button"));
      rHome.appendChild(rHomeHead);

      if (s.show_home_button) {
        const homeForm = document.createElement("div");
        homeForm.className = "inline-form";
        const homeInput = document.createElement("input");
        homeInput.className = "text-input";
        homeInput.placeholder = "chromanion://newtab ou https://…";
        homeInput.value = settingsDrafts.homeUrl ?? (s.home_url || "chromanion://newtab");
        homeInput.addEventListener("input", () => { settingsDrafts.homeUrl = homeInput.value; });
        const saveHome = () => {
          const val = (homeInput.value || "").trim() || "chromanion://newtab";
          settingsDrafts.homeUrl = undefined;
          forceSettingsRerender = true;
          homeInput.blur();
          pushToolbarPrefs({ home_url: val });
        };
        const homeSaveBtn = document.createElement("button");
        homeSaveBtn.className = "btn-secondary";
        homeSaveBtn.textContent = "Enregistrer";
        homeSaveBtn.addEventListener("click", saveHome);
        homeInput.addEventListener("keydown", (e) => { if (e.key === "Enter") saveHome(); });
        homeForm.append(homeInput, homeSaveBtn);
        rHome.appendChild(homeForm);
      }
      group.appendChild(rHome);

      // Full URL in omnibox
      const rFullUrl = document.createElement("div");
      rFullUrl.className = "pref-row";
      rFullUrl.dataset.settingId = "show_full_url";
      rFullUrl.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Afficher l'URL complète dans la barre d'adresse</div>
          <div class="pref-row-hint">Conserve toujours <code>https://</code> et <code>www.</code> même lorsque la barre n'est pas focalisée.</div>
        </div>
      `;
      rFullUrl.appendChild(createToggleSwitch(!!s.show_full_url, (val) => pushToolbarPrefs({ show_full_url: val }), "show_full_url"));
      group.appendChild(rFullUrl);
      container.appendChild(group);

      // Group 2: Web Zoom
      const zoomGroup = document.createElement("div");
      zoomGroup.className = "pref-group";
      const curZoom = s.default_zoom_percent || 100;
      const rZoom = document.createElement("div");
      rZoom.className = "pref-row stack";
      rZoom.dataset.settingId = "default_zoom";
      rZoom.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Zoom par défaut des pages web</div>
          <div class="pref-row-hint num">Actuellement réglé sur ${curZoom} %. Appliqué immédiatement aux onglets ouverts et suivants.</div>
        </div>
      `;
      const zoomSeg = document.createElement("div");
      zoomSeg.className = "segmented full";
      zoomSeg.dataset.segGroup = "default_zoom_percent";
      [75, 90, 100, 110, 125, 150].forEach(pct => {
        const b = document.createElement("button");
        b.className = "seg-btn num" + (curZoom === pct ? " active" : "");
        b.dataset.segVal = String(pct);
        b.textContent = `${pct} %`;
        b.addEventListener("click", () => send({ cmd: "set_default_zoom", percent: pct }));
        zoomSeg.appendChild(b);
      });
      rZoom.appendChild(zoomSeg);
      zoomGroup.appendChild(rZoom);
      container.appendChild(zoomGroup);

      // Group 3: New Tab Page customization
      const ntGroup = document.createElement("div");
      ntGroup.className = "pref-group";
      ntGroup.dataset.settingId = "newtab_prefs";
      ntGroup.innerHTML = `
        <div class="pref-group-head">
          <div>
            <h2 class="pref-group-title">Page Nouvel onglet</h2>
            <p class="pref-group-desc">Fond d'écran, tuiles, horloge et blocs visibles sur <code>chromanion://newtab</code>.</p>
          </div>
        </div>
      `;
      const rCust = document.createElement("div");
      rCust.className = "pref-row";
      rCust.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Fond d'écran, tuiles &amp; affichage</div>
          <div class="pref-row-hint">${escapeHtml(describeNewTabSummary(s))}</div>
        </div>
      `;
      const openCustBtn = document.createElement("button");
      openCustBtn.type = "button";
      openCustBtn.className = "btn-secondary";
      openCustBtn.style.cssText = "height:30px;padding:0 12px;font-size:12px;gap:6px;";
      openCustBtn.innerHTML = `${iconSvg("sliders", "icon-xs")}<span>Personnaliser</span>`;
      openCustBtn.addEventListener("click", () => {
        ntPendingOpenDrawer = true;
        send({ cmd: "new_tab", url: "chromanion://newtab", background: false });
      });
      rCust.appendChild(openCustBtn);
      ntGroup.appendChild(rCust);

      [
        { key: "newtab_show_search", prop: "show_search", val: s.newtab_show_search !== false, label: "Barre de recherche centrale", hint: "Champ de recherche et d'adresse centré." },
        { key: "newtab_show_shortcuts", prop: "show_shortcuts", val: s.newtab_show_shortcuts !== false, label: "Tuiles et accès rapides", hint: "Grille de raccourcis personnalisables ou favoris." },
        { key: "newtab_show_recent", prop: "show_recent", val: s.newtab_show_recent !== false, label: "Récemment visités", hint: "Accès direct à vos dernières pages consultées." },
        { key: "newtab_show_status", prop: "show_status", val: s.newtab_show_status !== false, label: "Ligne d'état mémoire", hint: "Résumé discret des onglets actifs, en veille et RAM." },
      ].forEach(item => {
        const r = document.createElement("div");
        r.className = "pref-row";
        r.innerHTML = `
          <div class="pref-row-copy">
            <div class="pref-row-label">${item.label}</div>
            <div class="pref-row-hint">${item.hint}</div>
          </div>
        `;
        r.appendChild(createToggleSwitch(item.val, (v) => pushNewTabPrefs({ [item.prop]: v }), item.key));
        ntGroup.appendChild(r);
      });
      container.appendChild(ntGroup);
      applyPendingSettingHighlight(container);
      return;
  }

  /* -------- SECTION 3: NAVIGATION & DÉMARRAGE -------- */
  function renderSettingsStartupSection(container) {
      const s = state.settings;
      container.innerHTML = `
        <div class="page-header">
          <h1 class="page-title">Navigation &amp; Démarrage</h1>
          <p class="page-sub">Restauration de session, comportement des onglets, moteur de recherche et téléchargements.</p>
        </div>
      `;
      appendSettingsStatus(container);

      const stGroup = document.createElement("div");
      stGroup.className = "pref-group";

      // Startup behavior
      const rStart = document.createElement("div");
      rStart.className = "pref-row stack";
      rStart.dataset.settingId = "startup";
      rStart.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Au démarrage</div>
          <div class="pref-row-hint">Les onglets restaurés ou ouverts au démarrage restent en veille (0 requête, 0 RAM) jusqu'à leur affichage.</div>
        </div>
      `;
      const stSeg = document.createElement("div");
      stSeg.className = "segmented full";
      stSeg.dataset.segGroup = "startup";
      [
        { id: "restore_session", label: "Reprendre la session" },
        { id: "new_tab", label: "Nouvel onglet" },
        { id: "specific_pages", label: "Pages spécifiques" },
      ].forEach(opt => {
        const b = document.createElement("button");
        b.className = "seg-btn" + (s.startup === opt.id ? " active" : "");
        b.dataset.segVal = opt.id;
        b.textContent = opt.label;
        b.addEventListener("click", () => send({ cmd: "set_startup", startup: opt.id }));
        stSeg.appendChild(b);
      });
      rStart.appendChild(stSeg);

      if (s.startup === "specific_pages") {
        const urls = s.startup_urls || [];
        if (urls.length > 0) {
          const list = document.createElement("div");
          list.className = "startup-url-list";
          urls.forEach((u, idx) => {
            const row = document.createElement("div");
            row.className = "startup-url-row";
            const txt = document.createElement("span");
            txt.className = "startup-url-text";
            txt.textContent = u;
            const rm = document.createElement("button");
            rm.type = "button";
            rm.className = "icon-btn";
            rm.title = "Retirer cette page";
            rm.innerHTML = iconSvg("x", "icon-xs");
            rm.addEventListener("click", () => {
              const next = urls.filter((_, i) => i !== idx);
              send({ cmd: "set_startup_urls", urls: next });
            });
            row.append(txt, rm);
            list.appendChild(row);
          });
          rStart.appendChild(list);
        }

        const addRow = document.createElement("div");
        addRow.className = "inline-form";
        const uInput = document.createElement("input");
        uInput.className = "text-input";
        uInput.placeholder = "https://exemple.com";
        uInput.value = settingsDrafts.startupUrlInput || "";
        uInput.addEventListener("input", () => { settingsDrafts.startupUrlInput = uInput.value; });
        const addStartupUrl = () => {
          const raw = (uInput.value || "").trim();
          if (!raw) return;
          settingsDrafts.startupUrlInput = "";
          uInput.value = "";
          forceSettingsRerender = true;
          send({ cmd: "set_startup_urls", urls: [...urls, raw] });
        };
        const uAddBtn = document.createElement("button");
        uAddBtn.className = "btn-secondary";
        uAddBtn.textContent = "Ajouter";
        uAddBtn.addEventListener("click", addStartupUrl);
        uInput.addEventListener("keydown", (e) => { if (e.key === "Enter") addStartupUrl(); });

        const useCurrentBtn = document.createElement("button");
        useCurrentBtn.className = "btn-ghost";
        useCurrentBtn.textContent = "Utiliser les onglets ouverts";
        useCurrentBtn.addEventListener("click", () => {
          const ws = activeWorkspace();
          const currentUrls = (ws ? ws.tabs : [])
            .filter(t => isRecordableUrl(t.url))
            .map(t => t.url);
          if (currentUrls.length > 0) {
            send({ cmd: "set_startup_urls", urls: currentUrls });
          }
        });
        addRow.append(uInput, uAddBtn, useCurrentBtn);
        rStart.appendChild(addRow);
      }
      stGroup.appendChild(rStart);

      // New tab position
      const rTabPos = document.createElement("div");
      rTabPos.className = "pref-row";
      rTabPos.dataset.settingId = "new_tab_position";
      rTabPos.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Position des nouveaux onglets</div>
          <div class="pref-row-hint">Emplacement lors d'un clic sur « + » ou <code>Ctrl+T</code>.</div>
        </div>
      `;
      const posSeg = document.createElement("div");
      posSeg.className = "segmented";
      posSeg.dataset.segGroup = "new_tab_position";
      const curPos = s.new_tab_position || "at_end";
      [
        { id: "at_end", label: "À la fin" },
        { id: "next_to_active", label: "À côté de l'actif" },
      ].forEach(opt => {
        const b = document.createElement("button");
        b.className = "seg-btn" + (curPos === opt.id ? " active" : "");
        b.dataset.segVal = opt.id;
        b.textContent = opt.label;
        b.addEventListener("click", () => send({ cmd: "set_new_tab_position", position: opt.id }));
        posSeg.appendChild(b);
      });
      rTabPos.appendChild(posSeg);
      stGroup.appendChild(rTabPos);

      // Close tab focus behavior
      const rCloseFocus = document.createElement("div");
      rCloseFocus.className = "pref-row";
      rCloseFocus.dataset.settingId = "close_tab_focus";
      rCloseFocus.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Onglet activé après fermeture</div>
          <div class="pref-row-hint">Choisit quel onglet reçoit le focus lorsque vous fermez l'onglet actif.</div>
        </div>
      `;
      const cfSeg = document.createElement("div");
      cfSeg.className = "segmented";
      cfSeg.dataset.segGroup = "close_tab_focus";
      const curCf = s.close_tab_focus || "adjacent";
      [
        { id: "adjacent", label: "Onglet voisin" },
        { id: "last_active", label: "Dernier utilisé" },
      ].forEach(opt => {
        const b = document.createElement("button");
        b.className = "seg-btn" + (curCf === opt.id ? " active" : "");
        b.dataset.segVal = opt.id;
        b.textContent = opt.label;
        b.addEventListener("click", () => pushTabBehaviorPrefs({ close_tab_focus: opt.id }));
        cfSeg.appendChild(b);
      });
      rCloseFocus.appendChild(cfSeg);
      stGroup.appendChild(rCloseFocus);

      // Double-click to close tab
      const rDblClose = document.createElement("div");
      rDblClose.className = "pref-row";
      rDblClose.dataset.settingId = "double_click_close_tab";
      rDblClose.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Double-clic sur un onglet pour le fermer</div>
          <div class="pref-row-hint">En complément du clic milieu et du bouton de fermeture.</div>
        </div>
      `;
      rDblClose.appendChild(createToggleSwitch(!!s.double_click_close_tab, (val) => pushTabBehaviorPrefs({ double_click_close_tab: val }), "double_click_close_tab"));
      stGroup.appendChild(rDblClose);

      // Confirm close multiple tabs
      const rConfirmClose = document.createElement("div");
      rConfirmClose.className = "pref-row";
      rConfirmClose.dataset.settingId = "confirm_close_multiple_tabs";
      rConfirmClose.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Confirmer avant de fermer plusieurs onglets</div>
          <div class="pref-row-hint">Affiche une demande de confirmation lors de la fermeture d'une fenêtre multi-onglets.</div>
        </div>
      `;
      rConfirmClose.appendChild(createToggleSwitch(!!s.confirm_close_multiple_tabs, (val) => pushTabBehaviorPrefs({ confirm_close_multiple_tabs: val }), "confirm_close_multiple_tabs"));
      stGroup.appendChild(rConfirmClose);
      container.appendChild(stGroup);

      const note = document.createElement("div");
      note.className = "status-banner";
      note.innerHTML = `${iconSvg("shield", "icon-sm")}<div><strong>Démarrage sans focus protégé :</strong> lorsque Chromanion s'ouvre réduit (<code>--start-minimized</code>) ou en arrière-plan, aucun onglet ne charge tant que la fenêtre n'a pas reçu le focus.</div>`;
      container.appendChild(note);

      // Search & Downloads group
      const ioGroup = document.createElement("div");
      ioGroup.className = "pref-group";

      const rSearch = document.createElement("div");
      rSearch.className = "pref-row stack";
      rSearch.dataset.settingId = "search_engine";
      rSearch.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Moteur de recherche</div>
          <div class="pref-row-hint">Utilisé dans la barre d'adresse et le Nouvel onglet (<code>{}</code> représente la requête).</div>
        </div>
      `;
      const presets = document.createElement("div");
      presets.className = "chip-row";
      SEARCH_ENGINE_PRESETS.forEach(p => {
        const chip = document.createElement("button");
        chip.className = "chip-btn" + (s.search_engine_url === p.tpl ? " active" : "");
        chip.textContent = p.label;
        chip.addEventListener("click", () => {
          settingsDrafts.searchTemplate = "";
          forceSettingsRerender = true;
          send({ cmd: "set_search_engine", template: p.tpl });
        });
        presets.appendChild(chip);
      });
      const sForm = document.createElement("div");
      sForm.className = "inline-form";
      const sInput = document.createElement("input");
      sInput.className = "text-input";
      sInput.value = settingsDrafts.searchTemplate || s.search_engine_url;
      sInput.addEventListener("input", () => { settingsDrafts.searchTemplate = sInput.value; });
      const sSave = document.createElement("button");
      sSave.className = "btn-secondary";
      sSave.textContent = "Enregistrer";
      const saveSearch = () => {
        settingsDrafts.searchTemplate = "";
        forceSettingsRerender = true;
        sInput.blur();
        send({ cmd: "set_search_engine", template: sInput.value });
      };
      sSave.addEventListener("click", saveSearch);
      sInput.addEventListener("keydown", (e) => { if (e.key === "Enter") saveSearch(); });
      sForm.append(sInput, sSave);
      rSearch.append(presets, sForm);
      ioGroup.appendChild(rSearch);

      const rDl = document.createElement("div");
      rDl.className = "pref-row stack";
      rDl.dataset.settingId = "download_dir";
      rDl.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Dossier de téléchargement</div>
          <div class="pref-row-hint">Laisser vide pour utiliser le dossier Téléchargements de Windows.</div>
        </div>
      `;
      const dlForm = document.createElement("div");
      dlForm.className = "inline-form";
      const dlInput = document.createElement("input");
      dlInput.className = "text-input";
      dlInput.placeholder = state.effective_download_dir || "Dossier par défaut";
      dlInput.value = settingsDrafts.downloadDir ?? (s.download_dir || state.effective_download_dir || "");
      dlInput.addEventListener("input", () => { settingsDrafts.downloadDir = dlInput.value; });
      const saveDlDir = () => {
        settingsDrafts.downloadDir = null;
        forceSettingsRerender = true;
        dlInput.blur();
        send({ cmd: "set_download_dir", path: dlInput.value.trim() });
      };
      const dlSave = document.createElement("button");
      dlSave.className = "btn-secondary";
      dlSave.textContent = "Enregistrer";
      dlSave.addEventListener("click", saveDlDir);
      dlInput.addEventListener("keydown", (e) => { if (e.key === "Enter") saveDlDir(); });
      const dlOpen = document.createElement("button");
      dlOpen.className = "btn-ghost";
      dlOpen.textContent = "Ouvrir";
      dlOpen.addEventListener("click", () => send({ cmd: "open_downloads_folder" }));
      dlForm.append(dlInput, dlSave, dlOpen);
      rDl.appendChild(dlForm);

      if (s.download_dir) {
        const dlReset = document.createElement("button");
        dlReset.className = "btn-ghost btn-sm";
        dlReset.style.alignSelf = "flex-start";
        dlReset.textContent = "Réinitialiser au dossier Windows par défaut";
        dlReset.addEventListener("click", () => {
          settingsDrafts.downloadDir = null;
          forceSettingsRerender = true;
          send({ cmd: "set_download_dir", path: "" });
        });
        rDl.appendChild(dlReset);
      }
      ioGroup.appendChild(rDl);

      // Ask where to save each file before downloading
      const rAskDl = document.createElement("div");
      rAskDl.className = "pref-row";
      rAskDl.dataset.settingId = "download_ask_save_as";
      rAskDl.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Demander où enregistrer chaque fichier</div>
          <div class="pref-row-hint">Affiche la boîte « Enregistrer sous » avant chaque nouveau téléchargement.</div>
        </div>
      `;
      rAskDl.appendChild(createToggleSwitch(!!s.download_ask_save_as, (val) => send({ cmd: "set_download_ask_save_as", ask: val }), "download_ask_save_as"));
      ioGroup.appendChild(rAskDl);

      // Auto-open downloads panel on start
      const rAutoDl = document.createElement("div");
      rAutoDl.className = "pref-row";
      rAutoDl.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Ouvrir la page Téléchargements automatiquement</div>
          <div class="pref-row-hint">Affiche le suivi des téléchargements dès le démarrage d'un fichier.</div>
        </div>
      `;
      rAutoDl.appendChild(createToggleSwitch(!!s.auto_open_downloads, (val) => pushTabBehaviorPrefs({ auto_open_downloads: val }), "auto_open_downloads"));
      ioGroup.appendChild(rAutoDl);
      container.appendChild(ioGroup);

      // Autocomplete sources group
      const acGroup = document.createElement("div");
      acGroup.className = "pref-group";
      acGroup.dataset.settingId = "autocomplete_prefs";
      acGroup.innerHTML = `
        <div class="pref-group-head">
          <div>
            <h2 class="pref-group-title">Suggestions de la barre d'adresse</h2>
            <p class="pref-group-desc">Sources locales et suggestions en direct lors de la saisie dans la barre d'adresse.</p>
          </div>
        </div>
      `;
      [
        { key: "autocomplete_search_suggestions", prop: "search_suggestions", val: s.autocomplete_search_suggestions !== false, label: "Suggestions de recherche en direct", hint: "Interroge votre moteur de recherche (ou le site actif) pendant la saisie. Automatiquement désactivé en navigation privée et pour les adresses URL." },
        { key: "autocomplete_bookmarks", prop: "bookmarks", val: s.autocomplete_bookmarks !== false, label: "Proposer mes favoris", hint: "Affiche les favoris correspondants en priorité." },
        { key: "autocomplete_history", prop: "history", val: s.autocomplete_history !== false, label: "Proposer mon historique de navigation", hint: "Classe les pages visitées selon leur fréquence et récence." },
        { key: "autocomplete_open_tabs", prop: "open_tabs", val: s.autocomplete_open_tabs !== false, label: "Proposer les onglets déjà ouverts", hint: "Permet de basculer directement vers un onglet existant sans le dupliquer." },
      ].forEach(item => {
        const r = document.createElement("div");
        r.className = "pref-row";
        r.innerHTML = `
          <div class="pref-row-copy">
            <div class="pref-row-label">${item.label}</div>
            <div class="pref-row-hint">${item.hint}</div>
          </div>
        `;
        r.appendChild(createToggleSwitch(item.val, (v) => pushAutocompletePrefs({ [item.prop]: v }), item.key));
        acGroup.appendChild(r);
      });
      container.appendChild(acGroup);

      // Site search keywords (@yt, @gh, @w, ...) group
      const kwGroup = document.createElement("div");
      kwGroup.className = "pref-group";
      kwGroup.dataset.settingId = "search_keywords";
      kwGroup.innerHTML = `
        <div class="pref-group-head">
          <div>
            <h2 class="pref-group-title">Raccourcis de recherche par site (@mots-clés)</h2>
            <p class="pref-group-desc">Tapez <code>@yt</code>, <code>@gh</code>, <code>@w</code>… suivi d'un espace ou <code>Tab</code> dans la barre d'adresse pour rechercher directement sur un site.</p>
          </div>
        </div>
      `;
      const kwRow = document.createElement("div");
      kwRow.className = "pref-row stack";
      const kwList = document.createElement("div");
      kwList.className = "kw-settings-list";
      const keywords = Array.isArray(s.search_keywords) ? s.search_keywords : [];
      if (keywords.length === 0) {
        const emptyKw = document.createElement("div");
        emptyKw.style.cssText = "font-size:12px;color:var(--text-faint);padding:6px 2px;";
        emptyKw.textContent = "Aucun raccourci configuré. Ajoutez-en un ci-dessous ou réinitialisez les raccourcis par défaut.";
        kwList.appendChild(emptyKw);
      } else {
        keywords.forEach(kw => {
          const item = document.createElement("div");
          item.className = "kw-settings-row";

          const tag = document.createElement("span");
          tag.className = "kw-settings-tag";
          tag.textContent = kw.keyword;

          const info = document.createElement("div");
          info.className = "kw-settings-info";
          const nameRow = document.createElement("div");
          nameRow.className = "kw-settings-name";
          const nameTxt = document.createElement("span");
          nameTxt.textContent = kw.name;
          nameRow.appendChild(nameTxt);
          if (kw.suggest_url) {
            const liveBdg = document.createElement("span");
            liveBdg.className = "kw-live-badge";
            liveBdg.textContent = "En direct";
            nameRow.appendChild(liveBdg);
          }
          const urlTxt = document.createElement("div");
          urlTxt.className = "kw-settings-url";
          urlTxt.textContent = kw.url_template;
          info.append(nameRow, urlTxt);

          const delBtn = document.createElement("button");
          delBtn.type = "button";
          delBtn.className = "btn-ghost btn-sm";
          delBtn.title = `Supprimer ${kw.keyword}`;
          delBtn.textContent = "Supprimer";
          delBtn.addEventListener("click", () => {
            forceSettingsRerender = true;
            send({ cmd: "remove_search_keyword", keyword: kw.keyword });
          });

          item.append(tag, info, delBtn);
          kwList.appendChild(item);
        });
      }
      kwRow.appendChild(kwList);

      const kwAddGrid = document.createElement("div");
      kwAddGrid.className = "kw-add-grid";
      const kwTokInp = document.createElement("input");
      kwTokInp.className = "text-input";
      kwTokInp.placeholder = "@npm";
      kwTokInp.value = settingsDrafts.kwToken || "";
      kwTokInp.addEventListener("input", () => { settingsDrafts.kwToken = kwTokInp.value; });

      const kwNameInp = document.createElement("input");
      kwNameInp.className = "text-input";
      kwNameInp.placeholder = "Nom (ex. npm)";
      kwNameInp.value = settingsDrafts.kwName || "";
      kwNameInp.addEventListener("input", () => { settingsDrafts.kwName = kwNameInp.value; });

      const kwUrlInp = document.createElement("input");
      kwUrlInp.className = "text-input";
      kwUrlInp.placeholder = "https://www.npmjs.com/search?q={}";
      kwUrlInp.value = settingsDrafts.kwUrl || "";
      kwUrlInp.addEventListener("input", () => { settingsDrafts.kwUrl = kwUrlInp.value; });

      const submitKw = () => {
        const keyword = kwTokInp.value.trim();
        const url_template = kwUrlInp.value.trim();
        if (!keyword || !url_template) return;
        const name = kwNameInp.value.trim();
        settingsDrafts.kwToken = "";
        settingsDrafts.kwName = "";
        settingsDrafts.kwUrl = "";
        forceSettingsRerender = true;
        send({ cmd: "add_search_keyword", keyword, name, url_template });
      };
      [kwTokInp, kwNameInp, kwUrlInp].forEach(inp => {
        inp.addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); submitKw(); } });
      });

      const kwAddBtn = document.createElement("button");
      kwAddBtn.type = "button";
      kwAddBtn.className = "btn-secondary";
      kwAddBtn.textContent = "Ajouter";
      kwAddBtn.addEventListener("click", submitKw);

      kwAddGrid.append(kwTokInp, kwNameInp, kwUrlInp, kwAddBtn);
      kwRow.appendChild(kwAddGrid);

      const kwResetBtn = document.createElement("button");
      kwResetBtn.type = "button";
      kwResetBtn.className = "btn-ghost btn-sm";
      kwResetBtn.style.alignSelf = "flex-start";
      kwResetBtn.textContent = "Réinitialiser les raccourcis par défaut";
      kwResetBtn.addEventListener("click", () => {
        forceSettingsRerender = true;
        send({ cmd: "reset_search_keywords" });
      });
      kwRow.appendChild(kwResetBtn);

      kwGroup.appendChild(kwRow);
      container.appendChild(kwGroup);
      applyPendingSettingHighlight(container);
      return;
  }

