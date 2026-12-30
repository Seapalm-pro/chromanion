  /* -------- SECTION 7: IMPORTER DES DONNÉES -------- */
  function renderSettingsImportSection(container) {
      if (!browserProfilesLoaded && !browserProfilesScanning && !state.is_private) {
        browserProfilesScanning = true;
        send({ cmd: "scan_browser_profiles" });
      }
      container.innerHTML = `
        <div class="page-header">
          <h1 class="page-title">Importer depuis un autre navigateur</h1>
          <p class="page-sub">Transférez vos favoris, votre historique, vos cookies et vos onglets ouverts depuis Google Chrome, Mozilla Firefox ou Opera GX.</p>
        </div>
      `;
      appendSettingsStatus(container);

      if (state.is_private) {
        const privGroup = document.createElement("div");
        privGroup.className = "pref-group";
        privGroup.innerHTML = `
          <div class="empty-state">
            ${iconSvg("shield")}
            <div>L'import de données est désactivé en navigation privée.</div>
            <div class="empty-state-sub">Ouvrez une fenêtre Chromanion normale pour importer vos favoris, votre historique, vos cookies et vos onglets.</div>
          </div>
        `;
        container.appendChild(privGroup);
        applyPendingSettingHighlight(container);
        return;
      }

      const selectedProf = !importCustomOpen
        ? browserProfiles.find(p => p.id === selectedImportProfileId) || null
        : null;
      const activeBrowserKind = importCustomOpen
        ? importCustomBrowser
        : (selectedProf ? selectedProf.browser : null);
      const activeBrowserLabel = importCustomOpen
        ? browserDisplayLabel(importCustomBrowser)
        : (selectedProf ? selectedProf.browser_label : "Aucun navigateur sélectionné");
      const activeProfileSub = importCustomOpen
        ? (importCustomPath.trim() ? importCustomPath.trim() : "Dossier de profil personnalisé")
        : (selectedProf ? `Profil · ${selectedProf.profile_name}` : "Sélectionnez un profil ci-dessous");

      // Visual transfer summary strip: [Source Browser Logo] ──→ [Chromanion Logo]
      const transferBar = document.createElement("div");
      transferBar.className = "import-transfer-bar";
      transferBar.dataset.settingId = "browser_import";

      const srcLogoHtml = activeBrowserKind
        ? `<span class="import-logo-frame">${browserLogoSvg(activeBrowserKind, 26)}</span>`
        : `<div class="import-supported-strip">
             <span class="import-logo-frame xs">${browserLogoSvg("chrome", 18)}</span>
             <span class="import-logo-frame xs">${browserLogoSvg("firefox", 18)}</span>
             <span class="import-logo-frame xs">${browserLogoSvg("opera_gx", 18)}</span>
           </div>`;

      transferBar.innerHTML = `
        <div class="import-transfer-endpoint">
          ${srcLogoHtml}
          <div class="import-transfer-meta">
            <div class="import-transfer-title">${escapeHtml(activeBrowserLabel)}</div>
            <div class="import-transfer-sub">${escapeHtml(activeProfileSub)}</div>
          </div>
        </div>
        <div class="import-transfer-bridge" aria-hidden="true">
          <span class="import-transfer-line"></span>
          ${iconSvg("arrowRight", "icon-sm")}
          <span class="import-transfer-line"></span>
        </div>
        <div class="import-transfer-endpoint target">
          <div class="import-transfer-meta">
            <div class="import-transfer-title">Chromanion</div>
            <div class="import-transfer-sub">Profil local · Lecture seule</div>
          </div>
          <span class="import-logo-frame"><img src="/logo.png" alt="Chromanion" /></span>
        </div>
      `;
      container.appendChild(transferBar);

      // Post-import report (shown prominently right under transfer strip when present)
      if (state.last_import_report) {
        const rep = state.last_import_report;
        const repKind = browserKindFromLabel(rep.browser_label);
        const repGroup = document.createElement("div");
        repGroup.className = "pref-group";

        const repHead = document.createElement("div");
        repHead.className = "pref-group-head";
        repHead.innerHTML = `
          <div style="display:flex;align-items:center;gap:10px;min-width:0;">
            <span class="import-logo-frame xs">${browserLogoSvg(repKind, 18)}</span>
            <div>
              <h2 class="pref-group-title">Import terminé · ${escapeHtml(rep.browser_label)} (${escapeHtml(rep.profile_name)})</h2>
              ${rep.workspace_created ? `<p class="pref-group-desc">Onglets placés en mode différé dans l'espace « ${escapeHtml(rep.workspace_created)} ».</p>` : ""}
            </div>
          </div>
        `;
        const repActs = document.createElement("div");
        repActs.className = "item-actions";
        if (rep.cookies_locked) {
          const matchingProf = browserProfiles.find(
            p => p.browser_label === rep.browser_label && p.profile_name === rep.profile_name
          );
          if (matchingProf && !matchingProf.cookies_locked) {
            const retryCk = document.createElement("button");
            retryCk.className = "btn-primary btn-sm";
            retryCk.disabled = !!state.import_in_progress;
            retryCk.innerHTML = `${iconSvg("lock", "icon-xs")}<span>Importer les cookies maintenant</span>`;
            retryCk.addEventListener("click", () => {
              send({
                cmd: "import_from_browser",
                profile_id: matchingProf.id,
                custom_browser: null,
                custom_path: null,
                options: {
                  bookmarks: false,
                  history: false,
                  cookies: true,
                  passwords: false,
                  open_tabs: false,
                  tabs_in_new_workspace: false,
                  downloads: false,
                  search_engine: false,
                },
              });
            });
            repActs.appendChild(retryCk);
          } else {
            const recheckBtn = document.createElement("button");
            recheckBtn.className = "btn-secondary btn-sm";
            recheckBtn.disabled = browserProfilesScanning || !!state.import_in_progress;
            recheckBtn.innerHTML = `${iconSvg("refresh", "icon-xs" + (browserProfilesScanning ? " import-spin" : ""))}<span>Revérifier</span>`;
            recheckBtn.addEventListener("click", () => {
              browserProfilesScanning = true;
              renderSettingsPage(true);
              send({ cmd: "scan_browser_profiles" });
            });
            repActs.appendChild(recheckBtn);
          }
        }
        if (rep.bookmarks_imported > 0) {
          const goBm = document.createElement("button");
          goBm.className = "btn-ghost btn-sm";
          goBm.textContent = "Favoris";
          goBm.addEventListener("click", () => send({ cmd: "open_bookmarks" }));
          repActs.appendChild(goBm);
        }
        if (rep.history_imported > 0) {
          const goHist = document.createElement("button");
          goHist.className = "btn-ghost btn-sm";
          goHist.textContent = "Historique";
          goHist.addEventListener("click", () => send({ cmd: "open_history" }));
          repActs.appendChild(goHist);
        }
        if ((rep.passwords_imported || 0) + (rep.passwords_updated || 0) > 0) {
          const goPw = document.createElement("button");
          goPw.className = "btn-ghost btn-sm";
          goPw.textContent = "Mots de passe";
          goPw.addEventListener("click", () => send({ cmd: "open_passwords" }));
          repActs.appendChild(goPw);
        }
        repHead.appendChild(repActs);
        repGroup.appendChild(repHead);

        const metrics = document.createElement("div");
        metrics.className = "import-report-metrics";
        const cookiesWarn = !!rep.cookies_requested && (rep.cookies_imported || 0) === 0
          && (rep.cookies_locked || (rep.cookies_skipped_app_bound || 0) > 0 || (rep.cookies_failed || 0) > 0);
        const cookiesLabel = rep.cookies_locked
          ? "Cookies (verrouillés)"
          : "Cookies WebView2";
        const pwImportedTotal = (rep.passwords_imported || 0) + (rep.passwords_updated || 0);
        const pwWarn = !!rep.passwords_requested && pwImportedTotal === 0
          && (rep.passwords_locked || (rep.passwords_skipped_app_bound || 0) > 0 || (rep.passwords_failed || 0) > 0);
        const pwLabel = rep.passwords_locked
          ? "Mots de passe (verrouillés)"
          : "Mots de passe";
        const metricItems = [
          [rep.bookmarks_imported || 0, "Favoris", false],
          [rep.history_imported || 0, "Historique", false],
          [rep.cookies_imported || 0, cookiesLabel, cookiesWarn],
          [pwImportedTotal, pwLabel, pwWarn],
          [rep.tabs_imported || 0, "Onglets différés", false],
        ];
        if (rep.downloads_imported > 0) {
          metricItems.push([rep.downloads_imported, "Téléchargements", false]);
        }
        metrics.innerHTML = metricItems
          .map(([val, lbl, isWarn]) => `
            <div class="import-report-metric${isWarn ? " warn" : ""}">
              <div class="import-report-val">${val}</div>
              <div class="import-report-lbl">${lbl}</div>
            </div>
          `)
          .join("");
        repGroup.appendChild(metrics);

        if ((rep.warnings || []).length > 0) {
          const warn = document.createElement("div");
          warn.className = "import-report-warn";
          warn.innerHTML = rep.warnings.map(w => `• ${escapeHtml(w)}`).join("<br>");
          repGroup.appendChild(warn);
        }
        container.appendChild(repGroup);
      }

      // Group 1: Detected Browsers & Profiles (clean hairline radio list with real logos)
      const srcGroup = document.createElement("div");
      srcGroup.className = "pref-group";

      const srcHead = document.createElement("div");
      srcHead.className = "pref-group-head";
      srcHead.innerHTML = `
        <div>
          <h2 class="pref-group-title">Navigateur et profil source</h2>
          <p class="pref-group-desc">Profils détectés automatiquement sur cet ordinateur (Chrome, Firefox, Opera GX, Edge, Brave, Opera).</p>
        </div>
      `;
      const rescanBtn = document.createElement("button");
      rescanBtn.className = "btn-secondary btn-sm";
      rescanBtn.disabled = browserProfilesScanning || !!state.import_in_progress;
      rescanBtn.innerHTML = `${iconSvg("refresh", "icon-xs" + (browserProfilesScanning ? " import-spin" : ""))}<span>${browserProfilesScanning ? "Recherche…" : "Actualiser"}</span>`;
      rescanBtn.addEventListener("click", () => {
        browserProfilesScanning = true;
        renderSettingsPage(true);
        send({ cmd: "scan_browser_profiles" });
      });
      srcHead.appendChild(rescanBtn);
      srcGroup.appendChild(srcHead);

      if (browserProfilesScanning && !browserProfilesLoaded) {
        const loading = document.createElement("div");
        loading.className = "empty-state";
        loading.innerHTML = `
          <div class="import-empty-logos">
            ${browserLogoSvg("chrome", 26)}
            ${browserLogoSvg("firefox", 26)}
            ${browserLogoSvg("opera_gx", 26)}
          </div>
          <div>Recherche des profils installés sur Windows…</div>
        `;
        srcGroup.appendChild(loading);
      } else if (browserProfiles.length > 0) {
        browserProfiles.forEach((prof) => {
          const isSel = !importCustomOpen && selectedImportProfileId === prof.id;
          const row = document.createElement("button");
          row.type = "button";
          row.className = "import-source-row" + (isSel ? " selected" : "");
          row.setAttribute("role", "radio");
          row.setAttribute("aria-checked", isSel ? "true" : "false");

          const avail = [];
          if (prof.has_bookmarks) avail.push("Favoris");
          if (prof.has_history) avail.push("Historique");
          if (prof.has_cookies) avail.push(prof.cookies_locked ? "Cookies (verrouillés)" : "Cookies");
          if (prof.has_passwords) avail.push(prof.passwords_locked ? "Mots de passe (verrouillés)" : "Mots de passe");
          if (prof.has_open_tabs) avail.push("Onglets ouverts");
          if (prof.has_downloads) avail.push("Téléchargements");

          const lockBadge = (prof.cookies_locked || prof.passwords_locked)
            ? `<span class="import-lock-pill">${iconSvg("lock", "icon-xs")}<span>Navigateur ouvert</span></span>`
            : "";

          row.innerHTML = `
            <span class="import-radio" aria-hidden="true"><span class="import-radio-dot"></span></span>
            <span class="import-logo-frame sm">${browserLogoSvg(prof.browser, 22)}</span>
            <div class="import-source-info">
              <div class="import-source-name-line">
                <span class="import-source-browser">${escapeHtml(prof.browser_label)}</span>
                <span class="import-source-profile">${escapeHtml(prof.profile_name)}</span>
                ${lockBadge}
              </div>
              <div class="import-source-avail">${escapeHtml(avail.join(" · "))}</div>
            </div>
            ${isSel ? `<span class="import-source-check">${iconSvg("check", "icon-xs")}<span>Sélectionné</span></span>` : ""}
          `;
          row.addEventListener("click", () => {
            importCustomOpen = false;
            selectedImportProfileId = prof.id;
            renderSettingsPage(true);
          });
          srcGroup.appendChild(row);
        });
      } else {
        const empty = document.createElement("div");
        empty.className = "empty-state";
        empty.innerHTML = `
          <div class="import-empty-logos">
            ${browserLogoSvg("chrome", 28)}
            ${browserLogoSvg("firefox", 28)}
            ${browserLogoSvg("opera_gx", 28)}
          </div>
          <div>Aucun profil Chrome, Firefox ou Opera GX détecté automatiquement.</div>
          <div class="empty-state-sub">Si votre navigateur est en version portable ou dans un emplacement personnalisé, indiquez son dossier ci-dessous.</div>
        `;
        srcGroup.appendChild(empty);
      }

      // Custom profile row inside source group
      const rCustom = document.createElement("div");
      rCustom.className = importCustomOpen ? "pref-row stack" : "pref-row";
      const customHead = document.createElement("div");
      customHead.style.cssText = "display:flex;align-items:center;justify-content:space-between;width:100%;gap:12px;";
      customHead.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Dossier de profil personnalisé</div>
          <div class="pref-row-hint">Pour les installations portables ou profils stockés hors AppData.</div>
        </div>
      `;
      const customBtn = document.createElement("button");
      customBtn.type = "button";
      customBtn.className = importCustomOpen ? "btn-secondary btn-sm" : "btn-ghost btn-sm";
      customBtn.innerHTML = `${iconSvg("folder", "icon-xs")}<span>${importCustomOpen ? "Fermer" : "Choisir un dossier…"}</span>`;
      customBtn.addEventListener("click", () => {
        importCustomOpen = !importCustomOpen;
        renderSettingsPage(true);
      });
      customHead.appendChild(customBtn);
      rCustom.appendChild(customHead);

      if (importCustomOpen) {
        const cRow = document.createElement("div");
        cRow.className = "import-custom-row";
        const logoSlot = document.createElement("span");
        logoSlot.className = "import-logo-frame sm";
        logoSlot.innerHTML = browserLogoSvg(importCustomBrowser, 22);

        const sel = document.createElement("select");
        sel.className = "import-custom-select";
        [
          ["chrome", "Google Chrome"],
          ["firefox", "Mozilla Firefox"],
          ["opera_gx", "Opera GX"],
          ["edge", "Microsoft Edge"],
          ["brave", "Brave"],
          ["opera", "Opera"],
        ].forEach(([val, lbl]) => {
          const opt = document.createElement("option");
          opt.value = val;
          opt.textContent = lbl;
          opt.selected = importCustomBrowser === val;
          sel.appendChild(opt);
        });
        sel.addEventListener("change", () => {
          importCustomBrowser = sel.value;
          logoSlot.innerHTML = browserLogoSvg(importCustomBrowser, 22);
          renderSettingsPage(true);
        });

        const inp = document.createElement("input");
        inp.type = "text";
        inp.className = "import-custom-input";
        inp.placeholder = "C:\\Users\\...\\User Data\\Default";
        inp.value = importCustomPath;
        inp.addEventListener("input", () => {
          importCustomPath = inp.value;
          const btn = container.querySelector("[data-action='run-browser-import']");
          if (btn) btn.disabled = !!state.import_in_progress || !anyDataSelected() || importCustomPath.trim().length === 0;
        });
        cRow.append(logoSlot, sel, inp);
        rCustom.appendChild(cRow);
      }
      srcGroup.appendChild(rCustom);
      container.appendChild(srcGroup);

      // Group 2: Data selection using native Chromanion toggle rows
      const anyDataSelected = () => (
        importDraft.bookmarks ||
        importDraft.history ||
        importDraft.cookies ||
        importDraft.passwords ||
        importDraft.open_tabs ||
        importDraft.downloads ||
        importDraft.search_engine
      );

      const dataGroup = document.createElement("div");
      dataGroup.className = "pref-group";
      dataGroup.innerHTML = `
        <div class="pref-group-head">
          <div>
            <h2 class="pref-group-title">Données à importer</h2>
            <p class="pref-group-desc">Choisissez précisément les éléments à transférer vers votre profil Chromanion.</p>
          </div>
        </div>
      `;

      const targetWsLabel = activeBrowserKind ? browserWorkspaceLabel(activeBrowserKind) : "Import";
      const dataRows = [
        {
          key: "bookmarks",
          icon: "star",
          label: "Favoris et dossiers",
          hint: "Conserve la barre de favoris, les sous-dossiers et le Speed Dial Opera GX.",
          available: selectedProf ? selectedProf.has_bookmarks : true,
        },
        {
          key: "history",
          icon: "clock",
          label: "Historique de navigation",
          hint: "Fusionne vos visites récentes et enrichit les suggestions de la barre d'adresse.",
          available: selectedProf ? selectedProf.has_history : true,
        },
        {
          key: "cookies",
          icon: "lock",
          label: "Cookies et sessions connectées",
          hint: "Injecte les cookies actifs dans WebView2. Fermez le navigateur source avant l'import pour éviter les verrous Windows.",
          available: selectedProf ? selectedProf.has_cookies : true,
        },
        {
          key: "passwords",
          icon: "key",
          label: "Mots de passe enregistrés",
          hint: "Importe les identifiants depuis Chrome, Edge, Brave, Opera GX, Opera et Firefox (sans mot de passe principal) dans votre coffre chiffré Windows DPAPI.",
          available: selectedProf ? selectedProf.has_passwords : true,
        },
        {
          key: "open_tabs",
          icon: "layers",
          label: "Onglets ouverts",
          hint: "Importe vos onglets ouverts et épinglés en mode différé (0 Mo RAM et 0 requête jusqu'au premier clic).",
          available: selectedProf ? selectedProf.has_open_tabs : true,
        },
        {
          key: "downloads",
          icon: "download",
          label: "Historique des téléchargements",
          hint: "Reprend la liste des fichiers téléchargés récemment.",
          available: selectedProf ? selectedProf.has_downloads : true,
        },
        {
          key: "search_engine",
          icon: "search",
          label: "Moteur de recherche par défaut",
          hint: "Remplace votre moteur Chromanion par celui du navigateur source (Chrome, Opera GX, Edge, Brave).",
          available: selectedProf ? selectedProf.has_search_engine : !importCustomOpen || importCustomBrowser !== "firefox",
        },
      ];

      dataRows.forEach((item) => {
        const row = document.createElement("div");
        row.className = "pref-row";
        const missingTag = !item.available
          ? `<span class="import-opt-missing">Non détecté sur ce profil</span>`
          : "";
        row.innerHTML = `
          <div class="import-opt-lead">
            <span class="import-opt-icon">${iconSvg(item.icon, "icon-sm")}</span>
            <div class="pref-row-copy">
              <div class="pref-row-label">${item.label}${missingTag}</div>
              <div class="pref-row-hint">${item.hint}</div>
            </div>
          </div>
        `;
        const sw = createToggleSwitch(!!importDraft[item.key], (checked) => {
          importDraft[item.key] = checked;
          renderSettingsPage(true);
        });
        if (state.import_in_progress) sw.disabled = true;
        row.appendChild(sw);
        dataGroup.appendChild(row);

        // Prominent actionable warning when the selected browser holds an exclusive Windows lock on Cookies
        if (item.key === "cookies" && importDraft.cookies && selectedProf && selectedProf.cookies_locked) {
          const lockBanner = document.createElement("div");
          lockBanner.className = "import-lock-banner";
          lockBanner.innerHTML = `
            <div class="import-lock-banner-copy">
              ${iconSvg("info", "icon-sm")}
              <div>
                <div><strong>${escapeHtml(selectedProf.browser_label)} est ouvert</strong> : vos sessions connectées ne pourront pas être importées tant qu'il tourne.</div>
                <div class="import-lock-banner-sub">Windows verrouille sa base de cookies en lecture exclusive. Fermez complètement ${escapeHtml(selectedProf.browser_label)} (y compris dans la zone de notification), puis cliquez sur Revérifier.</div>
              </div>
            </div>
          `;
          const checkBtn = document.createElement("button");
          checkBtn.type = "button";
          checkBtn.className = "btn-secondary btn-sm";
          checkBtn.style.flexShrink = "0";
          checkBtn.disabled = browserProfilesScanning || !!state.import_in_progress;
          checkBtn.innerHTML = `${iconSvg("refresh", "icon-xs" + (browserProfilesScanning ? " import-spin" : ""))}<span>${browserProfilesScanning ? "Vérification…" : "Revérifier"}</span>`;
          checkBtn.addEventListener("click", () => {
            browserProfilesScanning = true;
            renderSettingsPage(true);
            send({ cmd: "scan_browser_profiles" });
          });
          lockBanner.appendChild(checkBtn);
          dataGroup.appendChild(lockBanner);
        }

        // Prominent actionable warning when the selected browser holds an exclusive Windows lock on Login Data / key4.db
        if (item.key === "passwords" && importDraft.passwords && selectedProf && selectedProf.passwords_locked) {
          const pwLockBanner = document.createElement("div");
          pwLockBanner.className = "import-lock-banner";
          pwLockBanner.innerHTML = `
            <div class="import-lock-banner-copy">
              ${iconSvg("info", "icon-sm")}
              <div>
                <div><strong>${escapeHtml(selectedProf.browser_label)} verrouille sa base de mots de passe</strong>.</div>
                <div class="import-lock-banner-sub">Fermez complètement ${escapeHtml(selectedProf.browser_label)} puis cliquez sur Revérifier, ou exportez vos mots de passe en CSV pour les importer dans chromanion://passwords.</div>
              </div>
            </div>
          `;
          const recheckPwBtn = document.createElement("button");
          recheckPwBtn.type = "button";
          recheckPwBtn.className = "btn-secondary btn-sm";
          recheckPwBtn.style.flexShrink = "0";
          recheckPwBtn.disabled = browserProfilesScanning || !!state.import_in_progress;
          recheckPwBtn.innerHTML = `${iconSvg("refresh", "icon-xs" + (browserProfilesScanning ? " import-spin" : ""))}<span>${browserProfilesScanning ? "Vérification…" : "Revérifier"}</span>`;
          recheckPwBtn.addEventListener("click", () => {
            browserProfilesScanning = true;
            renderSettingsPage(true);
            send({ cmd: "scan_browser_profiles" });
          });
          pwLockBanner.appendChild(recheckPwBtn);
          dataGroup.appendChild(pwLockBanner);
        }

        // Indented sub-option for dedicated workspace right under Open Tabs
        if (item.key === "open_tabs" && importDraft.open_tabs) {
          const subRow = document.createElement("div");
          subRow.className = "pref-row import-sub-row";
          subRow.innerHTML = `
            <div class="import-opt-lead" style="gap:10px;">
              <span style="color:var(--text-faint);display:inline-flex;align-items:center;flex-shrink:0;">${iconSvg("cornerDownRight", "icon-xs")}</span>
              <div class="pref-row-copy">
                <div class="pref-row-label">Placer dans un nouvel espace dédié (« ${escapeHtml(targetWsLabel)} »)</div>
                <div class="pref-row-hint">Désactivez pour ajouter les onglets différés à votre espace actif.</div>
              </div>
            </div>
          `;
          const wsSw = createToggleSwitch(!!importDraft.tabs_in_new_workspace, (checked) => {
            importDraft.tabs_in_new_workspace = checked;
          });
          if (state.import_in_progress) wsSw.disabled = true;
          subRow.appendChild(wsSw);
          dataGroup.appendChild(subRow);
        }
      });

      // Action bar inside Group 2 footer
      const actBar = document.createElement("div");
      actBar.className = "import-action-bar";

      const note = document.createElement("div");
      note.className = "import-action-note";
      note.innerHTML = `${iconSvg("shield", "icon-sm")}<span>Lecture seule : aucun fichier de votre autre navigateur n'est modifié.</span>`;

      const runBtn = document.createElement("button");
      runBtn.type = "button";
      runBtn.className = "btn-primary";
      runBtn.dataset.action = "run-browser-import";
      const hasSource = importCustomOpen
        ? importCustomPath.trim().length > 0
        : !!selectedProf;
      runBtn.disabled = !!state.import_in_progress || !hasSource || !anyDataSelected();
      const ctaLabel = state.import_in_progress
        ? "Import en cours…"
        : (activeBrowserKind ? `Importer depuis ${activeBrowserLabel}` : "Importer maintenant");
      runBtn.innerHTML = `${iconSvg("upload", "icon-sm")}<span>${escapeHtml(ctaLabel)}</span>`;
      runBtn.addEventListener("click", () => {
        if (!anyDataSelected()) return;
        send({
          cmd: "import_from_browser",
          profile_id: importCustomOpen ? "" : (selectedImportProfileId || ""),
          custom_browser: importCustomOpen ? importCustomBrowser : null,
          custom_path: importCustomOpen ? importCustomPath.trim() : null,
          options: { ...importDraft },
        });
      });

      actBar.append(note, runBtn);
      dataGroup.appendChild(actBar);
      container.appendChild(dataGroup);

      applyPendingSettingHighlight(container);
      return;
  }

  /* -------- SECTION 8: PROFIL & SYSTÈME -------- */
  function renderSettingsSystemSection(container) {
      container.innerHTML = `
        <div class="page-header">
          <h1 class="page-title">Profil &amp; Système</h1>
          <p class="page-sub">Mises à jour automatiques, données locales, réinitialisation des réglages et informations techniques Chromanion.</p>
        </div>
      `;
      appendSettingsStatus(container);

      // Group 0: Self-Updater (GitHub Releases + Inno Setup)
      const upd = state.app_update || {};
      const updPhase = upd.phase || "idle";
      const updGroup = document.createElement("div");
      updGroup.className = "pref-group";
      updGroup.dataset.settingId = "app_updates";

      const updHead = document.createElement("div");
      updHead.className = "pref-group-head";
      updHead.innerHTML = `
        <div>
          <h2 class="pref-group-title">Mises à jour de Chromanion</h2>
          <p class="pref-group-desc">Canal officiel GitHub Releases (${escapeHtml(upd.repo || "Seapalm-pro/chromanion")}) · vérification SHA-256.</p>
        </div>
      `;
      const relNotesBtn = document.createElement("button");
      relNotesBtn.className = "btn-ghost btn-sm";
      relNotesBtn.innerHTML = `${iconSvg("externalLink", "icon-xs")}<span>Notes de version</span>`;
      relNotesBtn.addEventListener("click", () => send({ cmd: "open_release_notes" }));
      updHead.appendChild(relNotesBtn);
      updGroup.appendChild(updHead);

      const rUpdMain = document.createElement("div");
      rUpdMain.className = updPhase === "downloading" || upd.release_notes ? "pref-row stack" : "pref-row";

      const updTop = document.createElement("div");
      updTop.style.display = "flex";
      updTop.style.alignItems = "center";
      updTop.style.justifyContent = "space-between";
      updTop.style.gap = "12px";
      updTop.style.width = "100%";

      const updCopy = document.createElement("div");
      updCopy.className = "pref-row-copy";
      const updTitleLine = document.createElement("div");
      updTitleLine.className = "pref-row-label";
      updTitleLine.style.display = "flex";
      updTitleLine.style.alignItems = "center";
      updTitleLine.style.gap = "8px";
      updTitleLine.style.flexWrap = "wrap";
      updTitleLine.appendChild(document.createTextNode(`Chromanion v${upd.current_version || state.app_version || "0.1.0"}`));

      const updBadge = document.createElement("span");
      if (updPhase === "ready_to_install") {
        updBadge.className = "badge badge-ok";
        updBadge.textContent = `v${upd.available_version || ""} prête`;
      } else if (updPhase === "available") {
        updBadge.className = "badge";
        updBadge.textContent = `v${upd.available_version || ""} disponible`;
      } else if (updPhase === "downloading") {
        const pct = upd.total_bytes > 0
          ? Math.min(100, Math.round((upd.bytes_downloaded / upd.total_bytes) * 100))
          : 0;
        updBadge.className = "badge";
        updBadge.textContent = upd.total_bytes > 0 ? `Téléchargement ${pct} %` : "Téléchargement…";
      } else if (updPhase === "checking") {
        updBadge.className = "badge";
        updBadge.textContent = "Vérification…";
      } else if (updPhase === "installing") {
        updBadge.className = "badge badge-ok";
        updBadge.textContent = "Installation…";
      } else if (updPhase === "error") {
        updBadge.className = "badge";
        updBadge.textContent = "Erreur";
      } else if (updPhase === "idle" && !upd.last_check_at) {
        updBadge.className = "badge";
        updBadge.textContent = "Non vérifié";
      } else {
        updBadge.className = "badge badge-ok";
        updBadge.textContent = "À jour";
      }
      updTitleLine.appendChild(updBadge);

      const updHint = document.createElement("div");
      updHint.className = "pref-row-hint";
      if (upd.error_message && updPhase === "error") {
        updHint.textContent = upd.error_message;
      } else if (upd.status_message) {
        updHint.textContent = upd.status_message;
      } else if (upd.last_check_at) {
        const dt = new Date(upd.last_check_at * 1000);
        updHint.textContent = `Dernière vérification : ${dt.toLocaleString("fr-FR")}`;
      } else {
        updHint.textContent = "Vérifie automatiquement les nouvelles releases publiées depuis la branche main.";
      }
      updCopy.append(updTitleLine, updHint);

      const updActs = document.createElement("div");
      updActs.className = "item-actions";
      if (updPhase === "ready_to_install") {
        const instBtn = document.createElement("button");
        instBtn.className = "btn-primary btn-sm";
        instBtn.dataset.action = "install-app-update";
        instBtn.innerHTML = `${iconSvg("refresh", "icon-xs")}<span>Installer et redémarrer</span>`;
        instBtn.addEventListener("click", () => send({ cmd: "install_app_update" }));
        updActs.appendChild(instBtn);
      } else if (updPhase === "available") {
        const dlBtn = document.createElement("button");
        dlBtn.className = "btn-primary btn-sm";
        dlBtn.dataset.action = "download-app-update";
        dlBtn.innerHTML = `${iconSvg("download", "icon-xs")}<span>Télécharger v${escapeHtml(upd.available_version || "")}</span>`;
        dlBtn.addEventListener("click", () => send({ cmd: "download_app_update" }));
        updActs.appendChild(dlBtn);
      }
      const chkBtn = document.createElement("button");
      chkBtn.className = updPhase === "available" || updPhase === "ready_to_install" ? "btn-ghost btn-sm" : "btn-secondary btn-sm";
      chkBtn.dataset.action = "check-app-updates";
      chkBtn.disabled = updPhase === "checking" || updPhase === "downloading" || updPhase === "installing";
      chkBtn.innerHTML = `${iconSvg("refresh", "icon-xs")}<span>${updPhase === "checking" ? "Vérification…" : "Rechercher"}</span>`;
      chkBtn.addEventListener("click", () => send({ cmd: "check_app_updates" }));
      updActs.appendChild(chkBtn);

      updTop.append(updCopy, updActs);
      rUpdMain.appendChild(updTop);

      if (updPhase === "downloading") {
        const pct = upd.total_bytes > 0
          ? Math.min(100, Math.round((upd.bytes_downloaded / upd.total_bytes) * 100))
          : 15;
        const barWrap = document.createElement("div");
        barWrap.style.width = "100%";
        barWrap.style.height = "5px";
        barWrap.style.borderRadius = "99px";
        barWrap.style.background = "var(--border-strong)";
        barWrap.style.overflow = "hidden";
        barWrap.style.marginTop = "6px";
        const barFill = document.createElement("div");
        barFill.style.width = `${pct}%`;
        barFill.style.height = "100%";
        barFill.style.background = "var(--accent)";
        barFill.style.transition = "width 160ms ease-out";
        barWrap.appendChild(barFill);
        rUpdMain.appendChild(barWrap);
      }

      if (upd.release_notes && (updPhase === "available" || updPhase === "downloading" || updPhase === "ready_to_install")) {
        const notesEl = document.createElement("pre");
        notesEl.style.margin = "8px 0 0 0";
        notesEl.style.padding = "10px 12px";
        notesEl.style.borderRadius = "var(--radius-sm)";
        notesEl.style.background = "var(--bg-subtle)";
        notesEl.style.border = "1px solid var(--border)";
        notesEl.style.fontFamily = "var(--font)";
        notesEl.style.fontSize = "12px";
        notesEl.style.lineHeight = "1.45";
        notesEl.style.whiteSpace = "pre-wrap";
        notesEl.style.maxHeight = "140px";
        notesEl.style.overflowY = "auto";
        notesEl.style.width = "100%";
        notesEl.textContent = upd.release_notes;
        rUpdMain.appendChild(notesEl);
      }
      updGroup.appendChild(rUpdMain);

      // Auto-check toggle
      const rUpdAutoCheck = document.createElement("div");
      rUpdAutoCheck.className = "pref-row";
      rUpdAutoCheck.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Vérifier automatiquement les mises à jour</div>
          <div class="pref-row-hint">Contrôle en arrière-plan au démarrage puis toutes les 6 h après ouverture de la fenêtre (zéro requête avant focus).</div>
        </div>
      `;
      const autoCheckEnabled = state.settings.auto_check_updates !== false;
      const autoDlEnabled = state.settings.auto_download_updates !== false;
      const autoCheckSwitch = makeSwitch(autoCheckEnabled, (next) => {
        send({ cmd: "set_app_update_prefs", auto_check: next, auto_download: autoDlEnabled });
      }, "Vérifier automatiquement les mises à jour");
      rUpdAutoCheck.appendChild(autoCheckSwitch);
      updGroup.appendChild(rUpdAutoCheck);

      // Auto-download toggle
      const rUpdAutoDl = document.createElement("div");
      rUpdAutoDl.className = "pref-row";
      rUpdAutoDl.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Télécharger automatiquement l'installateur en arrière-plan</div>
          <div class="pref-row-hint">Prépare et vérifie l'empreinte SHA-256 de la nouvelle version pour une installation en un clic.</div>
        </div>
      `;
      const autoDlSwitch = makeSwitch(autoDlEnabled, (next) => {
        send({ cmd: "set_app_update_prefs", auto_check: autoCheckEnabled, auto_download: next });
      }, "Télécharger automatiquement l'installateur");
      rUpdAutoDl.appendChild(autoDlSwitch);
      updGroup.appendChild(rUpdAutoDl);

      container.appendChild(updGroup);

      // Group 1: Windows Integration & Data Portability
      const portGroup = document.createElement("div");
      portGroup.className = "pref-group";
      portGroup.innerHTML = `<div class="pref-group-head"><h2 class="pref-group-title">Intégration Windows &amp; Portabilité</h2></div>`;

      if (!state.is_private) {
        const rDirectImp = document.createElement("div");
        rDirectImp.className = "pref-row";
        rDirectImp.innerHTML = `
          <div class="pref-row-copy">
            <div class="pref-row-label">Importer depuis un autre navigateur</div>
            <div class="pref-row-hint">Favoris, historique, cookies et onglets depuis Chrome, Firefox ou Opera GX.</div>
          </div>
        `;
        const goImpBtn = document.createElement("button");
        goImpBtn.className = "btn-secondary";
        goImpBtn.innerHTML = `${iconSvg("upload", "icon-sm")}<span>Ouvrir l'import</span>`;
        goImpBtn.addEventListener("click", () => jumpToSetting("import", "browser_import"));
        rDirectImp.appendChild(goImpBtn);
        portGroup.appendChild(rDirectImp);
      }

      const rDefBrowser = document.createElement("div");
      rDefBrowser.className = "pref-row";
      rDefBrowser.dataset.settingId = "default_browser";
      const osReg = state.os_registration || {};
      const defCopy = document.createElement("div");
      defCopy.className = "pref-row-copy";
      const defTitleLine = document.createElement("div");
      defTitleLine.className = "pref-row-label";
      defTitleLine.style.display = "flex";
      defTitleLine.style.alignItems = "center";
      defTitleLine.style.gap = "8px";
      defTitleLine.style.flexWrap = "wrap";
      defTitleLine.appendChild(document.createTextNode("Navigateur par défaut"));
      const defBadge = document.createElement("span");
      defBadge.className = osReg.is_default_browser ? "badge badge-ok" : "badge";
      if (osReg.is_default_browser) {
        defBadge.textContent = "Actif";
      } else if (osReg.is_registered) {
        defBadge.textContent = "Enregistré dans Windows";
      } else {
        defBadge.textContent = "Non enregistré";
      }
      defTitleLine.appendChild(defBadge);
      const defHint = document.createElement("div");
      defHint.className = "pref-row-hint";
      if (osReg.is_default_browser) {
        const extras = [];
        if (osReg.is_default_html) extras.push(".html");
        if (osReg.is_default_pdf) extras.push(".pdf");
        defHint.textContent = extras.length
          ? `Chromanion ouvre vos liens web (http/https) et fichiers ${extras.join(", ")}.`
          : "Chromanion est votre navigateur par défaut pour les liens web (http/https). Vous pouvez aussi associer .html et .pdf dans Windows.";
      } else if (osReg.is_registered) {
        defHint.textContent = "Chromanion est inscrit dans Windows (http, https, .html, .pdf). Cliquez pour le sélectionner dans Applications par défaut.";
      } else {
        defHint.textContent = "Inscrit Chromanion dans Windows (http, https, .html, .pdf) puis ouvre directement les paramètres Applications par défaut.";
      }
      defCopy.append(defTitleLine, defHint);
      rDefBrowser.appendChild(defCopy);

      const defActs = document.createElement("div");
      defActs.className = "item-actions";
      const defBrowserBtn = document.createElement("button");
      defBrowserBtn.className = osReg.is_default_browser ? "btn-secondary btn-sm" : "btn-primary btn-sm";
      defBrowserBtn.innerHTML = `${iconSvg("externalLink", "icon-xs")}<span>${osReg.is_default_browser ? "Paramètres Windows" : "Définir par défaut"}</span>`;
      defBrowserBtn.addEventListener("click", () => send({ cmd: "open_default_apps_settings" }));
      defActs.appendChild(defBrowserBtn);
      if (osReg.registration_scope === "user") {
        const unregBtn = document.createElement("button");
        unregBtn.className = "btn-ghost btn-sm";
        unregBtn.textContent = "Désinscrire";
        unregBtn.title = "Retire l'inscription utilisateur Chromanion du registre Windows";
        unregBtn.addEventListener("click", () => send({ cmd: "unregister_os_associations" }));
        defActs.appendChild(unregBtn);
      }
      rDefBrowser.appendChild(defActs);
      portGroup.appendChild(rDefBrowser);

      const rBmPort = document.createElement("div");
      rBmPort.className = "pref-row";
      rBmPort.dataset.settingId = "bookmarks_portability";
      rBmPort.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Importer / Exporter les favoris (HTML)</div>
          <div class="pref-row-hint">Format standard Netscape compatible Chrome, Edge, Firefox, Brave et Opera.</div>
        </div>
      `;
      const bmPortActs = document.createElement("div");
      bmPortActs.className = "item-actions";
      const bmImpBtn = document.createElement("button");
      bmImpBtn.className = "btn-secondary btn-sm";
      bmImpBtn.innerHTML = `${iconSvg("upload", "icon-xs")}<span>Importer…</span>`;
      bmImpBtn.addEventListener("click", () => triggerBookmarksHtmlImport());
      const bmExpBtn = document.createElement("button");
      bmExpBtn.className = "btn-ghost btn-sm";
      bmExpBtn.innerHTML = `${iconSvg("download", "icon-xs")}<span>Exporter</span>`;
      bmExpBtn.addEventListener("click", () => send({ cmd: "export_bookmarks_html" }));
      bmPortActs.append(bmImpBtn, bmExpBtn);
      rBmPort.appendChild(bmPortActs);
      portGroup.appendChild(rBmPort);

      const rSetPort = document.createElement("div");
      rSetPort.className = "pref-row";
      rSetPort.dataset.settingId = "settings_portability";
      rSetPort.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Sauvegarder / Restaurer les paramètres (JSON)</div>
          <div class="pref-row-hint">Exporte votre configuration Chromanion dans Téléchargements ou importe une sauvegarde.</div>
        </div>
      `;
      const setPortActs = document.createElement("div");
      setPortActs.className = "item-actions";
      const setImpBtn = document.createElement("button");
      setImpBtn.className = "btn-secondary btn-sm";
      setImpBtn.innerHTML = `${iconSvg("upload", "icon-xs")}<span>Importer…</span>`;
      setImpBtn.addEventListener("click", () => triggerSettingsJsonImport());
      const setExpBtn = document.createElement("button");
      setExpBtn.className = "btn-ghost btn-sm";
      setExpBtn.innerHTML = `${iconSvg("download", "icon-xs")}<span>Exporter</span>`;
      setExpBtn.addEventListener("click", () => send({ cmd: "export_settings_json" }));
      setPortActs.append(setImpBtn, setExpBtn);
      rSetPort.appendChild(setPortActs);
      portGroup.appendChild(rSetPort);
      container.appendChild(portGroup);

      // Group 2: Profile & local data
      const profGroup = document.createElement("div");
      profGroup.className = "pref-group";
      profGroup.innerHTML = `<div class="pref-group-head"><h2 class="pref-group-title">Profil local &amp; Stockage</h2></div>`;

      const rDir = document.createElement("div");
      rDir.className = "pref-row";
      rDir.dataset.settingId = "profile_dir";
      rDir.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Dossier du profil Chromanion</div>
          <div class="pref-row-hint" style="font-family:var(--font-mono);font-size:11.5px;word-break:break-all;user-select:text;-webkit-user-select:text;">${escapeHtml(state.data_dir || "")}</div>
        </div>
      `;
      const openDirBtn = document.createElement("button");
      openDirBtn.className = "btn-secondary";
      openDirBtn.innerHTML = `${iconSvg("folder", "icon-sm")}<span>Ouvrir le dossier</span>`;
      openDirBtn.addEventListener("click", () => send({ cmd: "open_data_dir" }));
      rDir.appendChild(openDirBtn);
      profGroup.appendChild(rDir);

      const rStats = document.createElement("div");
      rStats.className = "pref-row";
      rStats.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Données enregistrées</div>
          <div class="pref-row-hint num">${(state.bookmarks || []).length} favori(s) · ${state.history_count || 0} entrée(s) d'historique · ${state.favicon_cache_count || 0} favicon(s) · ${(state.extensions || []).length} extension(s)</div>
        </div>
      `;
      const goPrivBtn = document.createElement("button");
      goPrivBtn.className = "btn-ghost btn-sm";
      goPrivBtn.textContent = "Nettoyer…";
      goPrivBtn.addEventListener("click", () => jumpToSetting("privacy", "clear_browsing_data"));
      rStats.appendChild(goPrivBtn);
      profGroup.appendChild(rStats);
      container.appendChild(profGroup);

      // Group 2: Reset settings
      const resetGroup = document.createElement("div");
      resetGroup.className = "pref-group";
      const rReset = document.createElement("div");
      rReset.className = confirmResetSettings ? "pref-row stack" : "pref-row";
      rReset.dataset.settingId = "reset_settings";
      rReset.innerHTML = `
        <div class="pref-row-copy">
          <div class="pref-row-label">Réinitialiser tous les paramètres</div>
          <div class="pref-row-hint">Restaure les valeurs par défaut (apparence, veille mémoire, recherche, confidentialité). Vos onglets, espaces, favoris et extensions sont conservés.</div>
        </div>
      `;
      if (confirmResetSettings) {
        const bar = document.createElement("div");
        bar.className = "inline-confirm-bar";
        bar.innerHTML = `<span>Restaurer les paramètres par défaut de Chromanion ?</span>`;
        const acts = document.createElement("div");
        acts.className = "inline-confirm-actions";
        const cancelBtn = document.createElement("button");
        cancelBtn.className = "btn-secondary btn-sm";
        cancelBtn.textContent = "Annuler";
        cancelBtn.addEventListener("click", () => { confirmResetSettings = false; renderSettingsPage(false); });
        const confirmBtn = document.createElement("button");
        confirmBtn.className = "btn-danger btn-sm";
        confirmBtn.textContent = "Confirmer la réinitialisation";
        confirmBtn.addEventListener("click", () => {
          confirmResetSettings = false;
          settingsDrafts.customMinutes = "";
          settingsDrafts.searchTemplate = "";
          settingsDrafts.downloadDir = null;
          send({ cmd: "reset_settings" });
        });
        acts.append(cancelBtn, confirmBtn);
        bar.appendChild(acts);
        rReset.appendChild(bar);
      } else {
        const resetBtn = document.createElement("button");
        resetBtn.className = "btn-secondary";
        resetBtn.innerHTML = `${iconSvg("rotateCcw", "icon-sm")}<span>Réinitialiser</span>`;
        resetBtn.addEventListener("click", () => {
          confirmResetSettings = true;
          renderSettingsPage(false);
        });
        rReset.appendChild(resetBtn);
      }
      resetGroup.appendChild(rReset);
      container.appendChild(resetGroup);

      // Group 3: About
      const bi = state.build_info || {};
      const aboutBuildDateStr = typeof formatAboutBuildDateFull === "function"
        ? formatAboutBuildDateFull(bi)
        : (bi.build_date || "—");
      const aboutGroup = document.createElement("div");
      aboutGroup.className = "pref-group";
      aboutGroup.dataset.settingId = "about_chromanion";

      const aboutHead = document.createElement("div");
      aboutHead.className = "pref-group-head";
      aboutHead.innerHTML = `<h2 class="pref-group-title">À propos de Chromanion</h2>`;
      const openAboutBtn = document.createElement("button");
      openAboutBtn.className = "btn-secondary btn-sm";
      openAboutBtn.innerHTML = `${iconSvg("info", "icon-xs")}<span>Ouvrir la page À propos</span>`;
      openAboutBtn.addEventListener("click", () => send({ cmd: "open_about" }));
      aboutHead.appendChild(openAboutBtn);
      aboutGroup.appendChild(aboutHead);

      const aboutBody = document.createElement("div");
      aboutBody.innerHTML = `
        <div class="kv-row">
          <span class="kv-key">Version Chromanion</span>
          <span class="kv-val mono">v${escapeHtml(state.app_version || "0.1.0")} (${escapeHtml(bi.channel || "Stable")})</span>
        </div>
        <div class="kv-row">
          <span class="kv-key">Date de compilation</span>
          <span class="kv-val">${escapeHtml(aboutBuildDateStr)}</span>
        </div>
        <div class="kv-row">
          <span class="kv-key">Révision Git</span>
          <span class="kv-val mono">${escapeHtml(bi.git_commit || "local")}${bi.git_branch ? ` · ${escapeHtml(bi.git_branch)}` : ""}</span>
        </div>
        <div class="kv-row">
          <span class="kv-key">Runtime WebView2</span>
          <span class="kv-val mono">${escapeHtml(state.webview2_version || "WebView2 système")}</span>
        </div>
        <div class="kv-row">
          <span class="kv-key">Architecture</span>
          <span class="kv-val">Shell Rust (tao + wry) · WebContext unique · Chargement différé</span>
        </div>
        <div class="kv-row">
          <span class="kv-key">Empreinte actuelle</span>
          <span class="kv-val num">${state.ram_mb} Mo · ${state.process_count} processus</span>
        </div>
      `;
      aboutGroup.appendChild(aboutBody);
      container.appendChild(aboutGroup);
      applyPendingSettingHighlight(container);
  }

