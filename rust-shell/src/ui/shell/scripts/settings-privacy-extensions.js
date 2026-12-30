  /* -------- SECTION 4: CONFIDENTIALITÉ & MOTEUR -------- */
  function renderSettingsPrivacySection(container) {
      const s = state.settings;
      container.innerHTML = `
        <div class="page-header">
          <h1 class="page-title">Confidentialité &amp; Moteur</h1>
          <p class="page-sub">Protection anti-pistage native WebView2, formulaires, options du moteur et nettoyage des données.</p>
        </div>
      `;
      appendSettingsStatus(container);

      // Group 0: Native Rust Ad & Tracker Blocker (EasyList / EasyPrivacy / Liste FR)
      const ab = state.adblock || {
        enabled: s.adblock_enabled !== false,
        active_rule_count: 0,
        using_downloaded_lists: false,
        total_blocked_session: 0,
        total_blocked_lifetime: 0,
        updating: false,
        last_updated_at: 0,
        status_message: null,
        lists: [],
      };
      const abGroup = document.createElement("div");
      abGroup.className = "pref-group";
      abGroup.dataset.settingId = "adblock_enabled";

      const abHead = document.createElement("div");
      abHead.className = "pref-group-head";
      abHead.innerHTML = `
        <div>
          <h2 class="pref-group-title">Bloqueur de pubs &amp; trackers natif (Rust)</h2>
          <p class="pref-group-desc">Filtrage réseau (<code>WebResourceRequested</code>), masquage cosmétique CSS et filtrage vidéo natif YouTube via le moteur Rust <code>adblock</code> (EasyList / EasyPrivacy / uBlock Filters) — sans extension MV3.</p>
        </div>
      `;
      const updateListsBtn = document.createElement("button");
      updateListsBtn.type = "button";
      updateListsBtn.className = "btn-secondary btn-sm";
      updateListsBtn.disabled = !!ab.updating || s.adblock_enabled === false;
      updateListsBtn.textContent = ab.updating ? "Mise à jour…" : "Mettre à jour les listes";
      updateListsBtn.addEventListener("click", () => send({ cmd: "update_adblock_lists" }));
      abHead.appendChild(updateListsBtn);
      abGroup.appendChild(abHead);

      if (ab.status_message) {
        const abStatus = document.createElement("div");
        abStatus.className = "status-banner";
        abStatus.textContent = ab.status_message;
        abGroup.appendChild(abStatus);
      }

      const abKpi = document.createElement("div");
      abKpi.className = "kpi-grid";
      abKpi.style.margin = "10px 14px 4px";
      const lastUpdLabel = ab.last_updated_at > 0
        ? new Date(ab.last_updated_at * 1000).toLocaleDateString("fr-FR", { day: "2-digit", month: "short", year: "numeric" })
        : "Base intégrée";
      abKpi.innerHTML = `
        <div class="kpi-card">
          <div class="kpi-label">Règles réseau actives</div>
          <div class="kpi-value">${Number(ab.active_rule_count || 0).toLocaleString("fr-FR")}</div>
          <div class="kpi-sub">${ab.using_downloaded_lists ? `Listes à jour (${lastUpdLabel})` : "Base intégrée (cliquer « Mettre à jour » pour EasyList complet)"}</div>
        </div>
        <div class="kpi-card">
          <div class="kpi-label">Bloqués (session)</div>
          <div class="kpi-value">${Number(ab.total_blocked_session || 0).toLocaleString("fr-FR")}</div>
          <div class="kpi-sub">Requêtes coupées avant transfert réseau</div>
        </div>
        <div class="kpi-card">
          <div class="kpi-label">Bloqués (total)</div>
          <div class="kpi-value">${Number(ab.total_blocked_lifetime || 0).toLocaleString("fr-FR")}</div>
          <div class="kpi-sub">Cumul sur ce profil Chromanion</div>
        </div>
      `;
      abGroup.appendChild(abKpi);

      const rAbMaster = document.createElement("div");
      rAbMaster.className = "pref-row";
      rAbMaster.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Activer le bloqueur de pubs &amp; trackers natif</div>
          <div class="pref-row-hint">Bloque les régies publicitaires et scripts de suivi directement en Rust sans extension navigateur.</div>
        </div>
      `;
      rAbMaster.appendChild(createToggleSwitch(s.adblock_enabled !== false, (val) => pushAdblockSettings({ enabled: val }), "adblock_enabled"));
      abGroup.appendChild(rAbMaster);

      const abListItems = Array.isArray(ab.lists) && ab.lists.length > 0
        ? ab.lists
        : [
            { id: "easylist", label: "EasyList", description: "Publicités web, bannières, scripts et cadres publicitaires.", enabled: s.adblock_easylist !== false, downloaded: false, rule_count: 0, updated_at: 0 },
            { id: "easyprivacy", label: "EasyPrivacy", description: "Trackers, télémétrie, analytics et pixels de suivi.", enabled: s.adblock_easyprivacy !== false, downloaded: false, rule_count: 0, updated_at: 0 },
            { id: "ublock_filters", label: "uBlock Filters & Quick Fixes", description: "Filtres uBlock Origin + correctifs rapides (YouTube, pubs vidéo, anti-adblock).", enabled: s.adblock_ublock_filters !== false, downloaded: false, rule_count: 0, updated_at: 0 },
            { id: "liste_fr", label: "Liste FR", description: "Publicités francophones (complément EasyList).", enabled: !!s.adblock_liste_fr, downloaded: false, rule_count: 0, updated_at: 0 },
          ];
      abListItems.forEach(list => {
        const rList = document.createElement("div");
        rList.className = "pref-row";
        const metaTxt = list.last_error
          ? `Erreur : ${list.last_error}`
          : list.downloaded
            ? `${Number(list.rule_count || 0).toLocaleString("fr-FR")} règles · Liste complète`
            : `${Number(list.rule_count || 0).toLocaleString("fr-FR")} règles · Base intégrée`;
        rList.innerHTML = `
          <div class="pref-row-copy">
            <div class="pref-row-label">${escapeHtml(list.label)} <span style="font-size:11px;font-weight:500;color:var(--text-faint);margin-left:6px;">${escapeHtml(metaTxt)}</span></div>
            <div class="pref-row-hint">${escapeHtml(list.description)}</div>
          </div>
        `;
        const keyMap = { easylist: "easylist", easyprivacy: "easyprivacy", ublock_filters: "ublock_filters", liste_fr: "liste_fr" };
        const patchKey = keyMap[list.id] || "easylist";
        rList.appendChild(createToggleSwitch(!!list.enabled, (val) => pushAdblockSettings({ [patchKey]: val }), `adblock_${list.id}`));
        abGroup.appendChild(rList);
      });

      const rAbAuto = document.createElement("div");
      rAbAuto.className = "pref-row";
      rAbAuto.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Mise à jour automatique des listes (toutes les 24 h)</div>
          <div class="pref-row-hint">Télécharge silencieusement EasyList / EasyPrivacy en arrière-plan après le démarrage (jamais sans focus).</div>
        </div>
      `;
      rAbAuto.appendChild(createToggleSwitch(s.adblock_auto_update !== false, (val) => pushAdblockSettings({ auto_update: val }), "adblock_auto_update"));
      abGroup.appendChild(rAbAuto);

      // Whitelist per domain
      const abWlDomains = Array.isArray(s.adblock_whitelisted_domains) ? s.adblock_whitelisted_domains : [];
      const rAbWl = document.createElement("div");
      rAbWl.className = "pref-row stack";
      rAbWl.dataset.settingId = "adblock_whitelist";
      rAbWl.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Liste blanche par domaine</div>
          <div class="pref-row-hint">Les sites ajoutés ici (et leurs sous-domaines) ne sont jamais filtrés par le bloqueur. Vous pouvez aussi basculer un site en 1 clic depuis l'icône Bouclier de la barre d'adresse.</div>
        </div>
      `;
      const abWlForm = document.createElement("div");
      abWlForm.className = "inline-form";
      const abWlInput = document.createElement("input");
      abWlInput.type = "text";
      abWlInput.className = "text-input";
      abWlInput.placeholder = "ex. lemonde.fr ou *.example.com";
      const addAbWl = () => {
        const val = abWlInput.value.trim();
        if (!val) return;
        abWlInput.value = "";
        forceSettingsRerender = true;
        send({ cmd: "add_adblock_whitelist_domain", domain: val });
      };
      const abWlBtn = document.createElement("button");
      abWlBtn.type = "button";
      abWlBtn.className = "btn-secondary";
      abWlBtn.textContent = "Ajouter";
      abWlBtn.addEventListener("click", addAbWl);
      abWlInput.addEventListener("keydown", (e) => { if (e.key === "Enter") addAbWl(); });
      abWlForm.append(abWlInput, abWlBtn);
      rAbWl.appendChild(abWlForm);

      if (abWlDomains.length > 0) {
        const chipList = document.createElement("div");
        chipList.className = "domain-chip-list";
        abWlDomains.forEach(dom => {
          const chip = document.createElement("span");
          chip.className = "domain-chip";
          const txt = document.createElement("span");
          txt.textContent = dom;
          const rm = document.createElement("button");
          rm.type = "button";
          rm.className = "domain-chip-rm";
          rm.title = `Retirer ${dom} de la liste blanche`;
          rm.innerHTML = iconSvg("x", "icon-xs");
          rm.addEventListener("click", () => send({ cmd: "remove_adblock_whitelist_domain", domain: dom }));
          chip.append(txt, rm);
          chipList.appendChild(chip);
        });
        rAbWl.appendChild(chipList);
      }
      abGroup.appendChild(rAbWl);
      container.appendChild(abGroup);

      // Group 1: Tracking & History
      const trGroup = document.createElement("div");
      trGroup.className = "pref-group";
      trGroup.innerHTML = `<div class="pref-group-head"><h2 class="pref-group-title">Protection &amp; Historique</h2></div>`;

      const curTp = s.tracking_prevention || "balanced";
      const tpHints = {
        none: "Aucun blocage automatique des traqueurs tiers.",
        basic: "Bloque les traqueurs malveillants connus (cryptomineurs, empreintes).",
        balanced: "Recommandé : bloque les traqueurs des sites non visités tout en préservant la compatibilité.",
        strict: "Bloque la majorité des traqueurs tiers ; certains sites peuvent demander une exception.",
      };
      const rTp = document.createElement("div");
      rTp.className = "pref-row stack";
      rTp.dataset.settingId = "tracking_prevention";
      rTp.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Protection contre le pistage (WebView2)</div>
          <div class="pref-row-hint">${tpHints[curTp] || tpHints.balanced}</div>
        </div>
      `;
      const tpSeg = document.createElement("div");
      tpSeg.className = "segmented full";
      tpSeg.dataset.segGroup = "tracking_prevention";
      [
        { id: "none", label: "Désactivée" },
        { id: "basic", label: "Basique" },
        { id: "balanced", label: "Équilibrée" },
        { id: "strict", label: "Stricte" },
      ].forEach(opt => {
        const b = document.createElement("button");
        b.className = "seg-btn" + (curTp === opt.id ? " active" : "");
        b.dataset.segVal = opt.id;
        b.textContent = opt.label;
        b.addEventListener("click", () => pushPrivacySettings({ tracking_prevention: opt.id }));
        tpSeg.appendChild(b);
      });
      rTp.appendChild(tpSeg);
      trGroup.appendChild(rTp);

      const rSmart = document.createElement("div");
      rSmart.className = "pref-row";
      rSmart.dataset.settingId = "smartscreen_enabled";
      rSmart.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Protection SmartScreen (anti-phishing &amp; malwares)</div>
          <div class="pref-row-hint">Vérifie la réputation des sites web et téléchargements dangereux via Microsoft Defender SmartScreen (natif WebView2, activé par défaut).</div>
        </div>
      `;
      rSmart.appendChild(createToggleSwitch(s.smartscreen_enabled !== false, (val) => pushPrivacySettings({ smartscreen_enabled: val }), "smartscreen_enabled"));
      trGroup.appendChild(rSmart);

      const rHist = document.createElement("div");
      rHist.className = "pref-row";
      rHist.dataset.settingId = "record_history";
      rHist.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Enregistrer l'historique de navigation</div>
          <div class="pref-row-hint">Mémorise les sites visités localement (toujours désactivé en fenêtre privée).</div>
        </div>
      `;
      rHist.appendChild(createToggleSwitch(s.record_history !== false, (val) => pushPrivacySettings({ record_history: val }), "record_history"));
      trGroup.appendChild(rHist);

      const rHttps = document.createElement("div");
      rHttps.className = "pref-row";
      rHttps.dataset.settingId = "https_only_mode";
      rHttps.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Mode HTTPS uniquement</div>
          <div class="pref-row-hint">Met automatiquement à niveau les connexions <code>http://</code> vers <code>https://</code> (hors <code>localhost</code> et réseau local).</div>
        </div>
      `;
      rHttps.appendChild(createToggleSwitch(!!s.https_only_mode, (val) => pushPrivacySettings({ https_only_mode: val }), "https_only_mode"));
      trGroup.appendChild(rHttps);

      const rPopups = document.createElement("div");
      rPopups.className = "pref-row";
      rPopups.dataset.settingId = "block_popups";
      rPopups.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Bloquer les fenêtres pop-up par défaut</div>
          <div class="pref-row-hint">Empêche les sites d'ouvrir automatiquement des fenêtres pop-up. Vous pouvez autoriser un domaine par exception depuis le cadenas de la barre d'adresse.</div>
        </div>
      `;
      rPopups.appendChild(createToggleSwitch(!!s.block_popups, (val) => pushPrivacySettings({ block_popups: val }), "block_popups"));
      trGroup.appendChild(rPopups);
      container.appendChild(trGroup);

      // Group 1b: Per-domain Site Permissions manager
      if (!state.is_private) {
        const permDomains = Array.isArray(state.site_permissions_domains) ? state.site_permissions_domains : [];
        const permGroup = document.createElement("div");
        permGroup.className = "pref-group";
        permGroup.dataset.settingId = "site_permissions";

        const permHead = document.createElement("div");
        permHead.className = "pref-group-head";
        permHead.innerHTML = `
          <div>
            <h2 class="pref-group-title">Permissions par domaine</h2>
            <p class="pref-group-desc">Caméra, micro, géolocalisation, notifications, presse-papiers et exceptions pop-up définies via le cadenas de la barre d'adresse.</p>
          </div>
        `;
        if (permDomains.length > 0) {
          const clearAllBtn = document.createElement("button");
          clearAllBtn.type = "button";
          clearAllBtn.className = "btn-ghost btn-sm";
          clearAllBtn.textContent = "Tout révoquer";
          clearAllBtn.addEventListener("click", () => send({ cmd: "clear_all_site_permissions" }));
          permHead.appendChild(clearAllBtn);
        }
        permGroup.appendChild(permHead);

        const PERM_LABELS = {
          camera: "Caméra",
          microphone: "Micro",
          geolocation: "Géolocalisation",
          notifications: "Notifications",
          clipboard: "Presse-papiers",
          popups: "Pop-ups",
        };

        if (permDomains.length === 0) {
          const emptyRow = document.createElement("div");
          emptyRow.className = "pref-row";
          emptyRow.innerHTML = `
            <div class="pref-row-copy">
              <div class="pref-row-hint">Aucune permission personnalisée enregistrée. Cliquez sur le cadenas dans la barre d'adresse d'un site pour inspecter son certificat HTTPS, ses cookies et gérer ses permissions.</div>
            </div>
          `;
          permGroup.appendChild(emptyRow);
        } else {
          permDomains.forEach(entry => {
            const row = document.createElement("div");
            row.className = "site-perm-domain-row";

            const main = document.createElement("div");
            main.className = "site-perm-domain-main";
            const host = document.createElement("div");
            host.className = "site-perm-domain-host";
            host.textContent = entry.domain;

            const chips = document.createElement("div");
            chips.className = "site-perm-chips";
            const permsObj = entry.permissions || {};
            Object.keys(PERM_LABELS).forEach(kind => {
              const dec = permsObj[kind];
              if (!dec || dec === "default") return;
              const chip = document.createElement("span");
              chip.className = "site-perm-chip " + (dec === "allow" ? "allow" : "deny");
              const lbl = document.createElement("span");
              lbl.textContent = `${PERM_LABELS[kind]} : ${dec === "allow" ? "Autorisé" : "Bloqué"}`;
              const rm = document.createElement("button");
              rm.type = "button";
              rm.className = "site-perm-chip-x";
              rm.title = `Révoquer ${PERM_LABELS[kind]} pour ${entry.domain}`;
              rm.textContent = "×";
              rm.addEventListener("click", () => {
                send({
                  cmd: "set_site_permission",
                  domain: entry.domain,
                  origin: null,
                  kind,
                  decision: "default",
                });
              });
              chip.append(lbl, rm);
              chips.appendChild(chip);
            });
            main.append(host, chips);

            const revokeBtn = document.createElement("button");
            revokeBtn.type = "button";
            revokeBtn.className = "btn-ghost btn-sm";
            revokeBtn.textContent = "Révoquer";
            revokeBtn.title = `Révoquer toutes les permissions pour ${entry.domain}`;
            revokeBtn.addEventListener("click", () => {
              send({ cmd: "clear_site_permissions", domain: entry.domain, origin: null });
            });

            row.append(main, revokeBtn);
            permGroup.appendChild(row);
          });
        }
        container.appendChild(permGroup);
      }

      // Group 2: Native WebView2 Engine controls
      const engGroup = document.createElement("div");
      engGroup.className = "pref-group";
      engGroup.innerHTML = `<div class="pref-group-head"><h2 class="pref-group-title">Moteur WebView2 &amp; Formulaires</h2></div>`;

      // Quick link to dedicated Password Manager & Autofill UI (chromanion://passwords)
      {
        const pwCount = (state.passwords || []).length;
        const wv2Count = (state.webview2_passwords || []).length;
        const afCount = (state.autofill_profiles || []).length;
        const rPw = document.createElement("div");
        rPw.className = "pref-row";
        rPw.dataset.settingId = "password_manager_page";
        rPw.innerHTML = `
          <div class="pref-row-copy">
            <div class="pref-row-label">Gestionnaire de mots de passe &amp; saisie auto</div>
            <div class="pref-row-hint">${pwCount} identifiant(s) dans le coffre Chromanion${wv2Count > 0 ? ` · ${wv2Count} WebView2` : ""} · ${afCount} profil(s) de saisie auto · export/import CSV.</div>
          </div>
        `;
        const openPwBtn = document.createElement("button");
        openPwBtn.type = "button";
        openPwBtn.className = "btn-secondary btn-sm";
        openPwBtn.innerHTML = `${iconSvg("key", "icon-xs")}<span>Ouvrir chromanion://passwords</span>`;
        openPwBtn.addEventListener("click", () => send({ cmd: "open_passwords" }));
        rPw.appendChild(openPwBtn);
        engGroup.appendChild(rPw);
      }

      [
        { id: "enable_javascript", key: "enable_javascript", val: s.enable_javascript !== false, label: "JavaScript sur les pages web", hint: "Nécessaire au fonctionnement de la plupart des sites modernes (rechargez l'onglet après changement)." },
        { id: "native_autofill", key: "enable_native_autofill", val: s.enable_native_autofill !== false, label: "Saisie automatique des formulaires", hint: "Propose automatiquement les adresses et champs saisis précédemment." },
        { id: "native_password_save", key: "enable_native_password_save", val: s.enable_native_password_save !== false, label: "Enregistrement natif des mots de passe", hint: "Désactivez cette option si vous utilisez Bitwarden ou un autre gestionnaire externe." },
        { id: "link_status_bar", key: "show_link_status_bar", val: s.show_link_status_bar !== false, label: "Barre d'état des liens au survol", hint: "Affiche l'adresse de destination en bas à gauche lors du survol d'un lien." },
        { id: "devtools", key: "enable_devtools", val: s.enable_devtools !== false, label: "Outils de développement (DevTools)", hint: "Autorise F12 et l'inspecteur WebView2 dans les pages web." },
        { id: "pinch_zoom", key: "enable_pinch_zoom", val: s.enable_pinch_zoom !== false, label: "Zoom par pincement (pavé tactile)", hint: "Permet le zoom fluide à deux doigts sur les pages web." },
        { id: "enable_swipe_navigation", key: "enable_swipe_navigation", val: s.enable_swipe_navigation !== false, label: "Navigation par balayage (pavé tactile)", hint: "Autorise le geste gauche/droite à deux doigts pour revenir en arrière ou avancer." },
      ].forEach(item => {
        const r = document.createElement("div");
        r.className = "pref-row";
        r.dataset.settingId = item.id;
        r.innerHTML = `
          <div class="pref-row-copy">
            <div class="pref-row-label">${item.label}</div>
            <div class="pref-row-hint">${item.hint}</div>
          </div>
        `;
        r.appendChild(createToggleSwitch(item.val, (v) => pushPrivacySettings({ [item.key]: v }), item.key));
        engGroup.appendChild(r);
      });
      container.appendChild(engGroup);

      // Group 2b: Auto-clear on exit
      const exitGroup = document.createElement("div");
      exitGroup.className = "pref-group";
      exitGroup.dataset.settingId = "clear_on_exit";
      exitGroup.innerHTML = `
        <div class="pref-group-head">
          <div>
            <h2 class="pref-group-title">Effacer automatiquement à la fermeture</h2>
            <p class="pref-group-desc">Nettoyage automatique exécuté lorsque la dernière fenêtre normale de Chromanion se ferme.</p>
          </div>
        </div>
      `;
      [
        { key: "clear_on_exit_history", val: !!s.clear_on_exit_history, label: "Effacer l'historique à la fermeture", hint: "Supprime l'historique de navigation local en quittant." },
        { key: "clear_on_exit_cookies", val: !!s.clear_on_exit_cookies, label: "Effacer les cookies à la fermeture", hint: "Déconnecte automatiquement vos sessions web en quittant." },
        { key: "clear_on_exit_cache", val: !!s.clear_on_exit_cache, label: "Vider le cache disque à la fermeture", hint: "Libère le cache des fichiers et images temporaires en quittant." },
      ].forEach(item => {
        const r = document.createElement("div");
        r.className = "pref-row";
        r.innerHTML = `
          <div class="pref-row-copy">
            <div class="pref-row-label">${item.label}</div>
            <div class="pref-row-hint">${item.hint}</div>
          </div>
        `;
        r.appendChild(createToggleSwitch(item.val, (v) => pushPrivacySettings({ [item.key]: v }), item.key));
        exitGroup.appendChild(r);
      });
      container.appendChild(exitGroup);

      // Group 3: Clear browsing data
      const clrKeys = [
        "clear_history",
        "clear_cache",
        "clear_cookies",
        "clear_site_storage",
        "clear_downloads",
        "clear_favicons",
        "clear_autofill",
      ];
      const selectedClrCount = clrKeys.filter(k => !!clearDataDraft[k]).length;
      const allClrSelected = selectedClrCount === clrKeys.length;

      const clrGroup = document.createElement("div");
      clrGroup.className = "pref-group";
      clrGroup.dataset.settingId = "clear_browsing_data";
      const clrHead = document.createElement("div");
      clrHead.className = "pref-group-head";
      clrHead.innerHTML = `
        <div>
          <h2 class="pref-group-title">Effacer les données de navigation</h2>
          <p class="pref-group-desc">Supprime sélectivement vos traces locales Chromanion et les données WebView2.</p>
        </div>
      `;
      const toggleAllClrBtn = document.createElement("button");
      toggleAllClrBtn.type = "button";
      toggleAllClrBtn.className = "btn-ghost btn-sm";
      toggleAllClrBtn.textContent = allClrSelected ? "Tout décocher" : "Tout cocher";
      toggleAllClrBtn.addEventListener("click", () => {
        const nextVal = !allClrSelected;
        clrKeys.forEach(k => { clearDataDraft[k] = nextVal; });
        confirmClearData = false;
        renderSettingsPage(false);
      });
      clrHead.appendChild(toggleAllClrBtn);
      clrGroup.appendChild(clrHead);

      const rRange = document.createElement("div");
      rRange.className = "pref-row stack";
      rRange.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Période à effacer</div>
        </div>
      `;
      const rangeSeg = document.createElement("div");
      rangeSeg.className = "segmented full";
      [
        { id: "last_hour", label: "Dernière heure" },
        { id: "last_24_hours", label: "24 heures" },
        { id: "last_7_days", label: "7 jours" },
        { id: "all", label: "Tout" },
      ].forEach(opt => {
        const b = document.createElement("button");
        b.className = "seg-btn" + (clearDataDraft.range === opt.id ? " active" : "");
        b.textContent = opt.label;
        b.addEventListener("click", () => {
          clearDataDraft.range = opt.id;
          confirmClearData = false;
          renderSettingsPage(false);
        });
        rangeSeg.appendChild(b);
      });
      rRange.appendChild(rangeSeg);

      const finishedDownloads = (state.downloads || []).filter(d => d.status !== "in_progress").length;
      const grid = document.createElement("div");
      grid.className = "clear-data-grid";
      [
        { key: "clear_history", title: "Historique de navigation", sub: `${state.history_count || 0} entrée(s) locales` },
        { key: "clear_cache", title: "Cache disque et ressources", sub: "Images, scripts et fichiers mis en cache" },
        { key: "clear_cookies", title: "Cookies et sessions", sub: "Déconnecte les sites web ouverts" },
        { key: "clear_site_storage", title: "Stockage local des sites", sub: "localStorage, IndexedDB et données hors-ligne" },
        { key: "clear_downloads", title: "Historique des téléchargements", sub: `${finishedDownloads} terminé(s) (fichiers conservés)` },
        { key: "clear_favicons", title: "Cache des favicons", sub: `${state.favicon_cache_count || 0} site(s) en cache local` },
        { key: "clear_autofill", title: "Saisie auto & mots de passe WebView2", sub: "Données enregistrées par le moteur" },
      ].forEach(opt => {
        const lbl = document.createElement("label");
        lbl.className = "clear-check-item" + (clearDataDraft[opt.key] ? " checked" : "");
        const cb = document.createElement("input");
        cb.type = "checkbox";
        cb.checked = !!clearDataDraft[opt.key];
        cb.addEventListener("change", () => {
          clearDataDraft[opt.key] = cb.checked;
          confirmClearData = false;
          renderSettingsPage(false);
        });
        const copy = document.createElement("div");
        copy.className = "clear-check-copy";
        copy.innerHTML = `<div class="clear-check-title">${opt.title}</div><div class="clear-check-sub num">${opt.sub}</div>`;
        lbl.append(cb, copy);
        grid.appendChild(lbl);
      });
      rRange.appendChild(grid);

      const anySelected = clearDataDraft.clear_history || clearDataDraft.clear_downloads || clearDataDraft.clear_favicons || clearDataDraft.clear_cookies || clearDataDraft.clear_cache || clearDataDraft.clear_site_storage || clearDataDraft.clear_autofill;
      if (confirmClearData) {
        const bar = document.createElement("div");
        bar.className = "inline-confirm-bar";
        bar.innerHTML = `<span>Confirmer la suppression définitive des catégories cochées ?</span>`;
        const acts = document.createElement("div");
        acts.className = "inline-confirm-actions";
        const cancelBtn = document.createElement("button");
        cancelBtn.className = "btn-secondary btn-sm";
        cancelBtn.textContent = "Annuler";
        cancelBtn.addEventListener("click", () => { confirmClearData = false; renderSettingsPage(false); });
        const goBtn = document.createElement("button");
        goBtn.className = "btn-danger btn-sm";
        goBtn.textContent = "Effacer maintenant";
        goBtn.addEventListener("click", () => {
          confirmClearData = false;
          send({ cmd: "clear_browsing_data", ...clearDataDraft });
          renderSettingsPage(false);
        });
        acts.append(cancelBtn, goBtn);
        bar.appendChild(acts);
        rRange.appendChild(bar);
      } else {
        const actionRow = document.createElement("div");
        actionRow.className = "inline-form";
        actionRow.style.justifyContent = "flex-end";
        const clearBtn = document.createElement("button");
        clearBtn.className = "btn-danger";
        clearBtn.disabled = !anySelected;
        clearBtn.innerHTML = `${iconSvg("trash", "icon-sm")}<span>${anySelected ? `Effacer (${selectedClrCount} catégorie${selectedClrCount > 1 ? "s" : ""})` : "Sélectionnez une catégorie"}</span>`;
        clearBtn.addEventListener("click", () => {
          confirmClearData = true;
          renderSettingsPage(false);
        });
        actionRow.appendChild(clearBtn);
        rRange.appendChild(actionRow);
      }
      clrGroup.appendChild(rRange);
      container.appendChild(clrGroup);
      applyPendingSettingHighlight(container);
      return;
  }

  /* -------- SECTION 5: EXTENSIONS -------- */
  function renderSettingsExtensionsSection(container) {
      container.innerHTML = `
        <div class="page-header">
          <h1 class="page-title">Extensions</h1>
          <p class="page-sub">Installez, activez et gérez vos extensions dans Chromanion.</p>
        </div>
      `;

      if (state.ext_status && dismissedExtStatus !== state.ext_status) {
        const statusEl = document.createElement("div");
        statusEl.className = "status-banner";
        statusEl.innerHTML = `${iconSvg("info", "icon-sm")}<div>${escapeHtml(state.ext_status)}</div>`;
        const cl = document.createElement("button");
        cl.type = "button";
        cl.className = "status-banner-close";
        cl.title = "Masquer cette notification";
        cl.setAttribute("aria-label", "Fermer");
        cl.innerHTML = iconSvg("x", "icon-xs");
        cl.addEventListener("click", () => {
          dismissedExtStatus = state.ext_status;
          statusEl.remove();
        });
        statusEl.appendChild(cl);
        container.appendChild(statusEl);
      } else if (!state.ext_status) {
        dismissedExtStatus = null;
      }

      const instGroup = document.createElement("div");
      instGroup.className = "pref-group";

      // Store install row
      const rStore = document.createElement("div");
      rStore.className = "pref-row stack";
      rStore.dataset.settingId = "ext_store";
      rStore.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Installer depuis le catalogue en ligne</div>
          <div class="pref-row-hint">Collez le lien d'une fiche d'extension ou son identifiant (32 lettres).</div>
        </div>
      `;
      const storeForm = document.createElement("div");
      storeForm.className = "inline-form";
      const storeInput = document.createElement("input");
      storeInput.className = "text-input";
      storeInput.placeholder = "Lien d'une fiche d'extension ou identifiant";
      storeInput.value = settingsDrafts.storeInput || "";
      storeInput.addEventListener("input", () => { settingsDrafts.storeInput = storeInput.value; });
      const storeSubmit = document.createElement("button");
      storeSubmit.className = "btn-primary";
      storeSubmit.textContent = "Installer";
      const runStoreInstall = (val) => {
        const target = (val || storeInput.value || "").trim();
        if (!target) return;
        settingsDrafts.storeInput = "";
        storeInput.value = "";
        forceSettingsRerender = true;
        send({ cmd: "install_extension_store", input: target });
      };
      storeSubmit.addEventListener("click", () => runStoreInstall());
      storeInput.addEventListener("keydown", (e) => { if (e.key === "Enter") runStoreInstall(); });
      const openStoreBtn = document.createElement("button");
      openStoreBtn.type = "button";
      openStoreBtn.className = "btn-ghost";
      openStoreBtn.innerHTML = `${iconSvg("externalLink", "icon-xs")}<span>Parcourir</span>`;
      openStoreBtn.title = "Parcourir le catalogue d'extensions dans un nouvel onglet";
      openStoreBtn.addEventListener("click", () => send({ cmd: "new_tab", url: "https://chromewebstore.google.com/", background: false }));
      storeForm.append(storeInput, storeSubmit, openStoreBtn);

      const presets = document.createElement("div");
      presets.className = "chip-row";
      [
        { label: "Bitwarden", id: "nngceckbapebfimnlniiiahkandclblb" },
        { label: "uBlock Origin Lite", id: "ddkjiahejlhfcafbddmgiahcphecmpfh" },
        { label: "Dark Reader", id: "eimadpbcbfnmbkopoojfekhnkhdbieeh" },
      ].forEach(p => {
        const chip = document.createElement("button");
        chip.type = "button";
        chip.className = "chip-btn";
        chip.innerHTML = `${iconSvg("plus", "icon-xs")}<span>${p.label}</span>`;
        chip.addEventListener("click", () => runStoreInstall(p.id));
        presets.appendChild(chip);
      });
      rStore.append(storeForm, presets);
      instGroup.appendChild(rStore);

      // Local unpacked install row
      const rLocal = document.createElement("div");
      rLocal.className = "pref-row stack";
      rLocal.dataset.settingId = "ext_local";
      rLocal.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Extension décompressée locale</div>
          <div class="pref-row-hint">Chemin vers un dossier contenant <code>manifest.json</code>.</div>
        </div>
      `;
      const localForm = document.createElement("div");
      localForm.className = "inline-form";
      const localInput = document.createElement("input");
      localInput.className = "text-input";
      localInput.placeholder = "C:\\chemin\\vers\\extension";
      localInput.value = settingsDrafts.localInput || "";
      localInput.addEventListener("input", () => { settingsDrafts.localInput = localInput.value; });
      const localSubmit = document.createElement("button");
      localSubmit.className = "btn-secondary";
      localSubmit.textContent = "Charger";
      const runLocalInstall = () => {
        const p = (localInput.value || "").trim();
        if (!p) return;
        settingsDrafts.localInput = "";
        localInput.value = "";
        forceSettingsRerender = true;
        send({ cmd: "install_extension_local", path: p });
      };
      localSubmit.addEventListener("click", runLocalInstall);
      localInput.addEventListener("keydown", (e) => { if (e.key === "Enter") runLocalInstall(); });
      localForm.append(localInput, localSubmit);
      rLocal.appendChild(localForm);
      instGroup.appendChild(rLocal);

      // Auto-update & manual update check row (Chrome Web Store extensions)
      const rUpd = document.createElement("div");
      rUpd.className = "pref-row";
      rUpd.dataset.settingId = "ext_updates";
      const lastChkTs = Number(state.last_ext_update_check || 0);
      const lastChkLabel = lastChkTs > 0
        ? `Dernière vérification : ${new Date(lastChkTs * 1000).toLocaleString("fr-FR", { dateStyle: "short", timeStyle: "short" })}`
        : "Vérification automatique toutes les 6 h pour les extensions du Store.";
      rUpd.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Mises à jour automatiques (Chrome Web Store)</div>
          <div class="pref-row-hint">${escapeHtml(lastChkLabel)}</div>
        </div>
      `;
      const updCtrl = document.createElement("div");
      updCtrl.style.cssText = "display:inline-flex;align-items:center;gap:10px;flex-shrink:0;";
      const checkBtn = document.createElement("button");
      checkBtn.type = "button";
      checkBtn.className = "btn-secondary btn-sm";
      checkBtn.disabled = !!state.ext_update_checking;
      checkBtn.innerHTML = `${iconSvg("refresh", "icon-xs")}<span>${state.ext_update_checking ? "Vérification…" : "Rechercher des mises à jour"}</span>`;
      checkBtn.addEventListener("click", () => send({ cmd: "check_extension_updates" }));
      updCtrl.append(
        checkBtn,
        createToggleSwitch(
          state.settings.auto_update_extensions !== false,
          (val) => send({ cmd: "set_auto_update_extensions", enabled: val }),
          "auto_update_extensions"
        )
      );
      rUpd.appendChild(updCtrl);
      instGroup.appendChild(rUpd);
      container.appendChild(instGroup);

      // Installed list (filtered live in place without stealing focus from filter input)
      const allExts = state.extensions || [];
      const listGroup = document.createElement("div");
      listGroup.className = "pref-group";
      const listHead = document.createElement("div");
      listHead.className = "pref-group-head";
      listHead.innerHTML = `<h2 class="pref-group-title num">Extensions installées (${allExts.length})</h2>`;
      const extListSlot = document.createElement("div");
      extListSlot.id = "ext-list-slot";

      const renderExtensionsListOnly = () => {
        extListSlot.innerHTML = "";
        const extTokens = extSearchQuery.trim().toLowerCase().split(/\s+/).filter(Boolean);
        const exts = extTokens.length === 0
          ? allExts
          : allExts.filter(e => {
              const hay = `${e.name} ${e.description || ""} ${e.key}`.toLowerCase();
              return extTokens.every(tok => hay.includes(tok));
            });

        if (exts.length === 0) {
          const empty = document.createElement("div");
          empty.className = "empty-state";
          empty.innerHTML = `
            ${iconSvg("puzzle")}
            <div>${allExts.length === 0 ? "Aucune extension installée" : "Aucune extension correspondante"}</div>
            <div class="empty-state-sub">${allExts.length === 0 ? "Installez une extension depuis le catalogue en ligne ou un dossier local ci-dessus." : "Essayez un autre filtre."}</div>
          `;
          extListSlot.appendChild(empty);
          return;
        }

        exts.forEach(ext => {
          const row = document.createElement("div");
          row.className = "item-row";
          row.style.alignItems = "flex-start";

          if (ext.has_icon) {
            const img = document.createElement("img");
            img.src = `/ext-icon/${encodeURIComponent(ext.key)}`;
            img.style.cssText = "width:26px;height:26px;border-radius:6px;object-fit:contain;flex-shrink:0;margin-top:2px;";
            row.appendChild(img);
          } else {
            const fb = document.createElement("span");
            fb.className = "ext-fallback-icon";
            fb.style.cssText = "width:26px;height:26px;font-size:12px;margin-top:2px;";
            fb.textContent = (ext.name || "E").trim()[0]?.toUpperCase() || "E";
            row.appendChild(fb);
          }

          const info = document.createElement("div");
          info.className = "item-main";
          const t = document.createElement("div");
          t.className = "item-title";
          t.textContent = `${ext.name} v${ext.version}`;
          const m = document.createElement("div");
          m.className = "item-meta";
          const statusLabel = !ext.enabled ? "Désactivée" : (ext.wv2_id ? "Active" : "Chargement…");
          const srcLabel = ext.source === "store" ? "Chrome Web Store" : "Locale";
          m.textContent = `${statusLabel} · ${srcLabel}${ext.description ? " · " + ext.description : ""}`;
          info.append(t, m);

          if (Array.isArray(ext.permissions) && ext.permissions.length > 0) {
            const det = document.createElement("details");
            det.className = "perm-details";
            const sum = document.createElement("summary");
            sum.className = "num";
            sum.textContent = `Permissions (${ext.permissions.length})`;
            const tags = document.createElement("div");
            tags.className = "perm-tags";
            ext.permissions.forEach(p => {
              const sp = document.createElement("span");
              sp.className = "perm-tag";
              sp.textContent = p;
              tags.appendChild(sp);
            });
            det.append(sum, tags);
            info.appendChild(det);
          }

          // Sub-panel: Private browsing permission + configurable chrome.commands shortcuts
          const subPanel = document.createElement("div");
          subPanel.className = "ext-sub-panel";

          const privRow = document.createElement("div");
          privRow.className = "ext-sub-row";
          privRow.innerHTML = `<span>${iconSvg("shield", "icon-xs")} Autoriser en navigation privée</span>`;
          privRow.querySelector("span").style.cssText = "display:inline-flex;align-items:center;gap:6px;";
          privRow.appendChild(
            createToggleSwitch(
              !!ext.allow_in_private,
              (val) => send({ cmd: "set_extension_allow_in_private", key: ext.key, allowed: val }),
              `ext-priv:${ext.key}`
            )
          );
          subPanel.appendChild(privRow);

          if (Array.isArray(ext.commands) && ext.commands.length > 0) {
            const cmdHeader = document.createElement("div");
            cmdHeader.className = "ext-sub-row";
            cmdHeader.innerHTML = `<span style="display:inline-flex;align-items:center;gap:6px;">${iconSvg("keyboard", "icon-xs")} Raccourcis clavier (${ext.commands.length})</span>`;
            subPanel.appendChild(cmdHeader);

            const cmdList = document.createElement("div");
            cmdList.className = "ext-cmd-list";
            ext.commands.forEach(cmd => {
              const isRecording = !!(
                recordingShortcut &&
                recordingShortcut.kind === "ext" &&
                recordingShortcut.key === ext.key &&
                recordingShortcut.command === cmd.name
              );
              const cr = document.createElement("div");
              cr.className = "ext-cmd-row";
              const desc = document.createElement("span");
              desc.className = "ext-cmd-desc";
              desc.textContent = cmd.description || cmd.name;
              desc.title = cmd.name;

              const ctrls = document.createElement("div");
              ctrls.className = "ext-cmd-controls";

              const kbd = document.createElement("span");
              if (isRecording) {
                kbd.className = "ext-cmd-kbd recording";
                kbd.textContent = "Appuyez sur un raccourci…";
              } else if (cmd.shortcut) {
                kbd.className = "ext-cmd-kbd";
                kbd.textContent = cmd.shortcut;
              } else {
                kbd.className = "ext-cmd-kbd empty";
                kbd.textContent = "Non défini";
              }
              ctrls.appendChild(kbd);

              const editBtn = document.createElement("button");
              editBtn.type = "button";
              editBtn.className = isRecording ? "btn-primary btn-sm" : "btn-ghost btn-sm";
              editBtn.textContent = isRecording ? "Annuler" : "Modifier";
              editBtn.addEventListener("click", () => {
                if (isRecording) {
                  stopExtShortcutCapture();
                } else {
                  startExtShortcutCapture(ext.key, cmd.name);
                }
              });
              ctrls.appendChild(editBtn);

              if (cmd.shortcut && !isRecording) {
                const clrBtn = document.createElement("button");
                clrBtn.type = "button";
                clrBtn.className = "icon-btn";
                clrBtn.title = "Désassigner ce raccourci";
                clrBtn.innerHTML = iconSvg("x", "icon-xs");
                clrBtn.addEventListener("click", () => {
                  send({ cmd: "set_extension_command_shortcut", key: ext.key, command: cmd.name, shortcut: "" });
                });
                ctrls.appendChild(clrBtn);
              }
              if (cmd.is_custom && !isRecording) {
                const rstBtn = document.createElement("button");
                rstBtn.type = "button";
                rstBtn.className = "icon-btn";
                rstBtn.title = `Réinitialiser (${cmd.default_shortcut || "aucun"})`;
                rstBtn.innerHTML = iconSvg("rotateCcw", "icon-xs");
                rstBtn.addEventListener("click", () => {
                  send({ cmd: "reset_extension_command_shortcut", key: ext.key, command: cmd.name });
                });
                ctrls.appendChild(rstBtn);
              }

              cr.append(desc, ctrls);
              cmdList.appendChild(cr);
            });
            subPanel.appendChild(cmdList);
          }

          info.appendChild(subPanel);

          const acts = document.createElement("div");
          acts.className = "item-actions";
          const pinBtn = document.createElement("button");
          pinBtn.type = "button";
          pinBtn.className = "icon-btn ext-pin-btn" + (ext.pinned ? " pinned" : "");
          pinBtn.innerHTML = iconSvg("pin", "icon-sm");
          pinBtn.title = ext.pinned ? "Désépingler de la barre d'outils" : "Épingler dans la barre d'outils";
          pinBtn.addEventListener("click", () => send({ cmd: "set_extension_pinned", key: ext.key, pinned: !ext.pinned }));
          acts.appendChild(pinBtn);

          if (ext.enabled && ext.has_side_panel && ext.wv2_id) {
            const spBtn = document.createElement("button");
            spBtn.type = "button";
            spBtn.className = "btn-secondary btn-sm";
            spBtn.innerHTML = `${iconSvg("panelRight", "icon-xs")}<span>Panneau</span>`;
            spBtn.addEventListener("click", () => send({ cmd: "open_extension_side_panel", key: ext.key }));
            acts.appendChild(spBtn);
          }
          if (ext.enabled && ext.has_popup && ext.wv2_id) {
            const popBtn = document.createElement("button");
            popBtn.type = "button";
            popBtn.className = "btn-secondary btn-sm";
            popBtn.textContent = "Popup";
            popBtn.addEventListener("click", () => send({ cmd: "click_extension_action", key: ext.key }));
            acts.appendChild(popBtn);
          }
          if (ext.has_options && ext.wv2_id) {
            const optBtn = document.createElement("button");
            optBtn.type = "button";
            optBtn.className = "btn-ghost btn-sm";
            optBtn.textContent = "Options";
            optBtn.addEventListener("click", () => send({ cmd: "open_extension_options", key: ext.key }));
            acts.appendChild(optBtn);
          }
          acts.appendChild(createToggleSwitch(ext.enabled, (val) => send({ cmd: "toggle_extension", key: ext.key, enabled: val }), `ext:${ext.key}`));

          const rmBtn = document.createElement("button");
          rmBtn.className = "icon-btn";
          rmBtn.innerHTML = iconSvg("trash", "icon-sm");
          rmBtn.title = "Supprimer l'extension";
          rmBtn.addEventListener("click", () => send({ cmd: "remove_extension", key: ext.key }));
          acts.appendChild(rmBtn);

          row.append(info, acts);
          extListSlot.appendChild(row);
        });
      };

      if (allExts.length >= 2) {
        const fInput = document.createElement("input");
        fInput.className = "text-input";
        fInput.style.cssText = "max-width:210px;height:28px;font-size:12px;";
        fInput.placeholder = "Filtrer…";
        fInput.value = extSearchQuery;
        fInput.addEventListener("input", () => {
          extSearchQuery = fInput.value;
          renderExtensionsListOnly();
        });
        listHead.appendChild(fInput);
      }
      listGroup.append(listHead, extListSlot);
      renderExtensionsListOnly();
      container.appendChild(listGroup);
      applyPendingSettingHighlight(container);
      return;
  }

  /* -------- SECTION 6: RACCOURCIS CLAVIER -------- */
  function renderSettingsShortcutsSection(container) {
      const allShortcuts = Array.isArray(state.browser_shortcuts) ? state.browser_shortcuts : [];
      const customCount = allShortcuts.filter(s => s.is_custom).length;
      const extWithCmdsCount = (state.extensions || []).filter(e => Array.isArray(e.commands) && e.commands.length > 0).length;

      const head = document.createElement("div");
      head.className = "page-header shortcut-page-header";
      const headCopy = document.createElement("div");
      headCopy.innerHTML = `
        <h1 class="page-title">Raccourcis clavier</h1>
        <p class="page-sub">Personnalisez les raccourcis natifs de Chromanion. Cliquez sur un raccourci pour enregistrer une nouvelle combinaison (Échap pour annuler).</p>
      `;
      const headActs = document.createElement("div");
      headActs.className = "shortcut-header-actions";
      if (!state.is_private && extWithCmdsCount > 0) {
        const extJumpBtn = document.createElement("button");
        extJumpBtn.type = "button";
        extJumpBtn.className = "btn-ghost btn-sm";
        extJumpBtn.innerHTML = `${iconSvg("puzzle", "icon-xs")}<span>Raccourcis d'extensions (${extWithCmdsCount})</span>`;
        extJumpBtn.addEventListener("click", () => {
          stopShortcutCapture(true);
          jumpToSetting("extensions", null);
        });
        headActs.appendChild(extJumpBtn);
      }
      if (customCount > 0) {
        const resetAllBtn = document.createElement("button");
        resetAllBtn.type = "button";
        resetAllBtn.className = "btn-secondary btn-sm";
        resetAllBtn.id = "shortcuts-reset-all-btn";
        resetAllBtn.innerHTML = `${iconSvg("rotateCcw", "icon-xs")}<span>Tout réinitialiser (${customCount})</span>`;
        resetAllBtn.addEventListener("click", () => {
          stopShortcutCapture(true);
          shortcutFilterModifiedOnly = false;
          send({ cmd: "reset_all_browser_shortcuts" });
        });
        headActs.appendChild(resetAllBtn);
      }
      head.append(headCopy, headActs);
      container.appendChild(head);

      appendSettingsStatus(container);

      const toolbar = document.createElement("div");
      toolbar.className = "shortcut-toolbar";

      const searchBar = document.createElement("div");
      searchBar.className = "places-search-bar";
      searchBar.style.flex = "1";
      searchBar.innerHTML = iconSvg("search", "icon-sm");
      searchBar.querySelector("svg").style.color = "var(--text-faint)";
      const scInput = document.createElement("input");
      scInput.id = "shortcuts-search-input";
      scInput.type = "text";
      scInput.placeholder = "Filtrer une action, une catégorie ou une touche…";
      scInput.value = shortcutSearchQuery;
      scInput.addEventListener("input", () => {
        shortcutSearchQuery = scInput.value;
        renderShortcutsGroupsOnly();
      });
      searchBar.appendChild(scInput);
      toolbar.appendChild(searchBar);

      const filterSeg = document.createElement("div");
      filterSeg.className = "segmented";
      const allFilterBtn = document.createElement("button");
      allFilterBtn.type = "button";
      allFilterBtn.className = "seg-btn" + (!shortcutFilterModifiedOnly ? " active" : "");
      allFilterBtn.textContent = `Tous (${allShortcuts.length})`;
      allFilterBtn.addEventListener("click", () => {
        if (!shortcutFilterModifiedOnly) return;
        shortcutFilterModifiedOnly = false;
        allFilterBtn.classList.add("active");
        modFilterBtn.classList.remove("active");
        renderShortcutsGroupsOnly();
      });
      const modFilterBtn = document.createElement("button");
      modFilterBtn.type = "button";
      modFilterBtn.className = "seg-btn" + (shortcutFilterModifiedOnly ? " active" : "");
      modFilterBtn.textContent = `Modifiés (${customCount})`;
      modFilterBtn.disabled = customCount === 0 && !shortcutFilterModifiedOnly;
      modFilterBtn.addEventListener("click", () => {
        if (shortcutFilterModifiedOnly) return;
        shortcutFilterModifiedOnly = true;
        modFilterBtn.classList.add("active");
        allFilterBtn.classList.remove("active");
        renderShortcutsGroupsOnly();
      });
      filterSeg.append(allFilterBtn, modFilterBtn);
      toolbar.appendChild(filterSeg);
      container.appendChild(toolbar);

      const listSlot = document.createElement("div");
      listSlot.id = "shortcuts-list-slot";
      listSlot.dataset.settingId = "shortcuts_list";
      listSlot.style.cssText = "display:flex;flex-direction:column;gap:14px;";
      container.appendChild(listSlot);

      const renderShortcutsGroupsOnly = () => {
        listSlot.innerHTML = "";
        const q = shortcutSearchQuery.trim();
        const tokens = q.toLowerCase().split(/\s+/).filter(Boolean);
        let total = 0;

        // Group browser shortcuts preserving Rust category order
        const grouped = [];
        const catMap = new Map();
        allShortcuts.forEach(item => {
          if (shortcutFilterModifiedOnly && !item.is_custom) return;
          const aliasText = (item.active_aliases_display || []).join(" ");
          const hay = `${item.category_label} ${item.label} ${item.action} ${item.display} ${item.shortcut} ${item.default_display} ${aliasText} ${item.shadowed_by_extension || ""}`.toLowerCase();
          if (tokens.length > 0 && !tokens.every(tok => hay.includes(tok))) return;
          let grp = catMap.get(item.category);
          if (!grp) {
            grp = { id: item.category, title: item.category_label, items: [] };
            catMap.set(item.category, grp);
            grouped.push(grp);
          }
          grp.items.push(item);
        });

        grouped.forEach(cat => {
          total += cat.items.length;
          const g = document.createElement("div");
          g.className = "pref-group";

          const catHead = document.createElement("div");
          catHead.className = "shortcut-cat-head";
          catHead.innerHTML = `<span>${escapeHtml(cat.title)}</span><span class="shortcut-cat-count num">${cat.items.length}</span>`;
          g.appendChild(catHead);

          const list = document.createElement("div");
          list.className = "shortcut-editor-list";

          cat.items.forEach(item => {
            const isRecording = !!(
              recordingShortcut &&
              recordingShortcut.kind === "browser" &&
              recordingShortcut.action === item.action
            );
            const row = document.createElement("div");
            row.className = "shortcut-editor-row" + (isRecording ? " recording" : "") + (item.is_custom ? " is-custom" : "");
            row.dataset.shortcutAction = item.action;

            const main = document.createElement("div");
            main.className = "shortcut-editor-main";

            const labelLine = document.createElement("div");
            labelLine.className = "shortcut-editor-label";
            labelLine.innerHTML = `<span>${highlightMatch(item.label, q)}</span>`;

            if (item.is_custom) {
              const badge = document.createElement("span");
              badge.className = item.shortcut ? "shortcut-badge-custom" : "shortcut-badge-unbound";
              badge.textContent = item.shortcut ? "Modifié" : "Désactivé";
              labelLine.appendChild(badge);
            }
            main.appendChild(labelLine);

            const metaParts = [];
            if (!item.is_custom && Array.isArray(item.active_aliases_display) && item.active_aliases_display.length > 0) {
              metaParts.push(`Aussi : ${item.active_aliases_display.join(" / ")}`);
            } else if (item.is_custom && item.default_display) {
              metaParts.push(`Défaut : ${item.default_display}`);
            }
            if (isRecording && shortcutCaptureHint) {
              const hintEl = document.createElement("div");
              hintEl.className = "shortcut-capture-hint";
              hintEl.textContent = shortcutCaptureHint;
              main.appendChild(hintEl);
            } else if (item.shadowed_by_extension) {
              const warnEl = document.createElement("div");
              warnEl.className = "shortcut-shadow-warn";
              warnEl.innerHTML = `${iconSvg("info", "icon-xs")}<span>Actuellement intercepté par l'extension « ${escapeHtml(item.shadowed_by_extension)} »</span>`;
              if (!state.is_private) {
                warnEl.style.cursor = "pointer";
                warnEl.title = "Gérer les raccourcis d'extensions";
                warnEl.addEventListener("click", () => {
                  stopShortcutCapture(true);
                  jumpToSetting("extensions", null);
                });
              }
              main.appendChild(warnEl);
            } else if (metaParts.length > 0) {
              const metaEl = document.createElement("div");
              metaEl.className = "shortcut-editor-meta";
              metaEl.textContent = metaParts.join(" · ");
              main.appendChild(metaEl);
            }

            const ctrls = document.createElement("div");
            ctrls.className = "shortcut-editor-controls";

            const kbdBtn = document.createElement("button");
            kbdBtn.type = "button";
            if (isRecording) {
              kbdBtn.className = "ext-cmd-kbd shortcut-kbd-btn recording";
              kbdBtn.textContent = "Appuyez sur un raccourci…";
              kbdBtn.title = "Appuyez sur la combinaison souhaitée (Échap pour annuler)";
            } else if (item.display) {
              kbdBtn.className = "ext-cmd-kbd shortcut-kbd-btn";
              kbdBtn.innerHTML = highlightMatch(item.display, q);
              kbdBtn.title = "Cliquer pour modifier ce raccourci";
            } else {
              kbdBtn.className = "ext-cmd-kbd shortcut-kbd-btn empty";
              kbdBtn.textContent = "Non défini";
              kbdBtn.title = "Cliquer pour attribuer un raccourci";
            }
            kbdBtn.addEventListener("click", () => {
              if (isRecording) {
                stopShortcutCapture();
              } else {
                startBrowserShortcutCapture(item.action);
              }
            });
            ctrls.appendChild(kbdBtn);

            const editBtn = document.createElement("button");
            editBtn.type = "button";
            editBtn.className = isRecording ? "btn-primary btn-sm" : "btn-ghost btn-sm";
            editBtn.textContent = isRecording ? "Annuler" : "Modifier";
            editBtn.addEventListener("click", () => {
              if (isRecording) {
                stopShortcutCapture();
              } else {
                startBrowserShortcutCapture(item.action);
              }
            });
            ctrls.appendChild(editBtn);

            if (item.shortcut && !isRecording) {
              const clrBtn = document.createElement("button");
              clrBtn.type = "button";
              clrBtn.className = "icon-btn";
              clrBtn.title = "Désassigner ce raccourci";
              clrBtn.setAttribute("aria-label", `Désassigner ${item.label}`);
              clrBtn.innerHTML = iconSvg("x", "icon-xs");
              clrBtn.addEventListener("click", () => {
                send({ cmd: "set_browser_shortcut", action: item.action, shortcut: "" });
              });
              ctrls.appendChild(clrBtn);
            }

            if (item.is_custom && !isRecording) {
              const rstBtn = document.createElement("button");
              rstBtn.type = "button";
              rstBtn.className = "icon-btn";
              rstBtn.title = `Réinitialiser (${item.default_display || "non défini"})`;
              rstBtn.setAttribute("aria-label", `Réinitialiser ${item.label}`);
              rstBtn.innerHTML = iconSvg("rotateCcw", "icon-xs");
              rstBtn.addEventListener("click", () => {
                send({ cmd: "reset_browser_shortcut", action: item.action });
              });
              ctrls.appendChild(rstBtn);
            }

            row.append(main, ctrls);
            list.appendChild(row);
          });

          g.appendChild(list);
          listSlot.appendChild(g);
        });

        // Fixed / mouse / omnibox reference shortcuts (hidden when filtering "Modifiés")
        if (!shortcutFilterModifiedOnly) {
          FIXED_SHORTCUT_GROUPS.forEach(cat => {
            const items = tokens.length === 0
              ? cat.items
              : cat.items.filter(([lbl, key]) => {
                  const hay = `${cat.title} ${lbl} ${key}`.toLowerCase();
                  return tokens.every(tok => hay.includes(tok));
                });
            if (items.length === 0) return;
            total += items.length;
            const g = document.createElement("div");
            g.className = "pref-group";
            g.innerHTML = `
              <div class="shortcut-cat-head"><span>${escapeHtml(cat.title)}</span></div>
              <div class="shortcut-grid">
                ${items.map(([lbl, key]) => `<div class="shortcut-row"><span>${highlightMatch(lbl, q)}</span><kbd>${highlightMatch(key, q)}</kbd></div>`).join("")}
              </div>
            `;
            listSlot.appendChild(g);
          });
        }

        if (total === 0) {
          const g = document.createElement("div");
          g.className = "pref-group";
          g.innerHTML = `
            <div class="empty-state">
              ${iconSvg("keyboard")}
              <div>${shortcutFilterModifiedOnly ? "Aucun raccourci modifié" : "Aucun raccourci correspondant"}</div>
              <div class="empty-state-sub">${shortcutFilterModifiedOnly ? "Cliquez sur un raccourci dans « Tous » pour le personnaliser." : "Essayez « onglet », « Ctrl », « favori », « zoom » ou « Bitwarden »."}</div>
            </div>
          `;
          listSlot.appendChild(g);
        }
      };

      renderShortcutsGroupsOnly();
      applyPendingSettingHighlight(container);
      return;
  }

