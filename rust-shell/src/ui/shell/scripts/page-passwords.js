  /* ================= PASSWORDS & AUTOFILL PAGE (chromanion://passwords) ================= */
  function syncPasswordsSectionFromUrl(urlLower) {
    if (!urlLower || urlLower === pwLastHashUrl) return;
    pwLastHashUrl = urlLower;
    const hashIdx = urlLower.indexOf("#");
    if (hashIdx >= 0) {
      const h = urlLower.slice(hashIdx + 1).trim();
      if (h === "autofill" || h === "prefs" || h === "credentials") {
        pwSection = h;
      }
    }
  }

  // State pushes arrive constantly; rebuild the page only when something it displays changed.
  function renderPasswordsPageIfChanged() {
    const sig = JSON.stringify([
      pwSection, pwNeverDomainDraft,
      state.passwords, state.webview2_passwords, state.autofill_profiles,
      state.never_save_domains, state.webview2_never_save_domains,
      state.password_status, state.external_password_manager,
      state.last_import_report, state.settings,
      Object.entries(state.site_favicons || {}).sort(),
    ]);
    if (sig === pwLastRenderSig) return;
    pwLastRenderSig = sig;
    renderPasswordsPage();
  }

  function renderPasswordsPage() {
    if (!state) return;
    const nav = document.getElementById("passwords-nav");
    const container = document.getElementById("passwords-container");
    if (!nav || !container) return;

    const vaultItems = Array.isArray(state.passwords) ? state.passwords : [];
    const wv2Items = (Array.isArray(state.webview2_passwords) ? state.webview2_passwords : [])
      .filter(w => !w.already_in_vault);
    const profiles = Array.isArray(state.autofill_profiles) ? state.autofill_profiles : [];
    const neverDomains = Array.isArray(state.never_save_domains) ? state.never_save_domains : [];

    nav.innerHTML = `<div class="page-nav-head">${iconSvg("key")}<span>Mots de passe</span></div>`;
    [
      { id: "credentials", label: "Identifiants", count: vaultItems.length + wv2Items.length, icon: "key" },
      { id: "autofill", label: "Saisie automatique", count: profiles.length, icon: "user" },
      { id: "prefs", label: "Paramètres & WebView2", count: neverDomains.length || null, icon: "sliders" },
    ].forEach(item => {
      const b = document.createElement("button");
      b.className = "page-nav-item" + (pwSection === item.id ? " active" : "");
      b.innerHTML = `${iconSvg(item.icon, "icon-sm")}<span>${item.label}</span>${item.count !== null ? `<span class="nav-count">${item.count}</span>` : ""}`;
      b.addEventListener("click", () => {
        if (pwSection !== item.id) {
          pwSection = item.id;
          renderPasswordsPage();
          pulseSectionEnter(document.getElementById("passwords-container"));
        }
      });
      nav.appendChild(b);
    });

    const footer = document.createElement("div");
    footer.className = "page-nav-footer";
    const addSideBtn = document.createElement("button");
    addSideBtn.className = "btn-primary";
    addSideBtn.style.width = "100%";
    addSideBtn.innerHTML = `${iconSvg("plus", "icon-xs")}<span>${pwSection === "autofill" ? "Nouveau profil" : "Ajouter un identifiant"}</span>`;
    addSideBtn.addEventListener("click", () => {
      if (pwSection === "autofill") openAutofillProfileModal(null);
      else openPasswordEditorModal(null);
    });

    const expSideBtn = document.createElement("button");
    expSideBtn.className = "btn-secondary";
    expSideBtn.style.width = "100%";
    expSideBtn.innerHTML = `${iconSvg("download", "icon-xs")}<span>Exporter CSV</span>`;
    expSideBtn.disabled = (vaultItems.length + wv2Items.length) === 0;
    expSideBtn.addEventListener("click", () => send({ cmd: "export_passwords_csv", include_webview2: pwExportIncludeWv2 }));

    const impBrowserSideBtn = document.createElement("button");
    impBrowserSideBtn.className = "btn-secondary";
    impBrowserSideBtn.style.width = "100%";
    impBrowserSideBtn.innerHTML = `${iconSvg("globe", "icon-xs")}<span>Importer d'un navigateur…</span>`;
    impBrowserSideBtn.addEventListener("click", openBrowserPasswordImportModal);

    const impSideBtn = document.createElement("button");
    impSideBtn.className = "btn-ghost";
    impSideBtn.style.width = "100%";
    impSideBtn.innerHTML = `${iconSvg("upload", "icon-xs")}<span>Importer CSV…</span>`;
    impSideBtn.addEventListener("click", triggerPasswordsCsvImport);

    footer.append(addSideBtn, impBrowserSideBtn, expSideBtn, impSideBtn);
    nav.appendChild(footer);

    // Preserve focus inside search input while filtering credentials
    const activeEl = document.activeElement;
    if (pwSection === "credentials" && activeEl && activeEl.id === "pw-search-input") {
      const listHost = container.querySelector("#pw-list-host");
      if (listHost) {
        renderPasswordsListInto(listHost, vaultItems, wv2Items);
        pwLastRenderSig = ""; // partial render: complete it on the next push
        return;
      }
    }
    if (pwSection === "prefs" && activeEl && activeEl.id === "pw-never-domain-input") {
      pwLastRenderSig = "";
      return;
    }

    container.innerHTML = "";
    if (pwSection === "credentials") {
      renderPasswordsCredentialsSection(container, vaultItems, wv2Items);
    } else if (pwSection === "autofill") {
      renderPasswordsAutofillSection(container, profiles);
    } else {
      renderPasswordsPrefsSection(container, vaultItems, wv2Items, neverDomains);
    }
  }

  function triggerPasswordsCsvImport() {
    const inp = document.getElementById("pw-csv-import-input");
    if (!inp) return;
    inp.value = "";
    inp.click();
  }

  function openBrowserPasswordImportModal() {
    if (!browserProfilesLoaded && !browserProfilesScanning) {
      browserProfilesScanning = true;
      send({ cmd: "scan_browser_profiles" });
    }
    const defaultProf = browserProfiles.find(p => p.has_passwords) || browserProfiles[0] || null;
    openModal({
      type: "browser_pw_import",
      selectedProfileId: defaultProf ? defaultProf.id : "",
      customOpen: false,
      customBrowser: "chrome",
      customPath: "",
    });
  }

  function openPasswordEditorModal(entry) {
    openModal({
      type: "pw_editor",
      entryId: entry ? entry.id : null,
      draftUrl: entry ? (entry.url || entry.origin || "") : "",
      draftTitle: entry ? (entry.title || "") : "",
      draftUsername: entry ? (entry.username || "") : "",
      draftPassword: "",
      draftNotes: entry ? (entry.notes || "") : "",
      showPassword: !entry,
      isEdit: !!entry,
      loadedExistingPassword: false,
    });
  }

  function openAutofillProfileModal(profile) {
    openModal({
      type: "af_editor",
      profileId: profile ? profile.id : null,
      draftLabel: profile ? (profile.label || "") : "",
      draftFullName: profile ? (profile.full_name || "") : "",
      draftEmail: profile ? (profile.email || "") : "",
      draftPhone: profile ? (profile.phone || "") : "",
      draftOrg: profile ? (profile.organization || "") : "",
      draftStreet: profile ? (profile.street || "") : "",
      draftCity: profile ? (profile.city || "") : "",
      draftPostal: profile ? (profile.postal_code || "") : "",
      draftCountry: profile ? (profile.country || "") : "",
    });
  }

  function renderPasswordsCredentialsSection(container, vaultItems, wv2Items) {
    const head = document.createElement("div");
    head.className = "page-header";
    const headRow = document.createElement("div");
    headRow.className = "pw-page-head-row";

    const titleWrap = document.createElement("div");
    titleWrap.innerHTML = `
      <h1 class="page-title">Mots de passe <span class="pw-dpapi-badge">${iconSvg("shieldCheck", "icon-xs")}Windows DPAPI</span></h1>
      <p class="page-sub">Consultez, éditez, générez et exportez vos identifiants chiffrés localement sur votre session Windows.</p>
    `;

    const headActs = document.createElement("div");
    headActs.className = "pw-head-actions";
    const addBtn = document.createElement("button");
    addBtn.type = "button";
    addBtn.className = "btn-primary btn-sm";
    addBtn.innerHTML = `${iconSvg("plus", "icon-xs")}<span>Ajouter</span>`;
    addBtn.addEventListener("click", () => openPasswordEditorModal(null));

    const browserImpBtn = document.createElement("button");
    browserImpBtn.type = "button";
    browserImpBtn.className = "btn-secondary btn-sm";
    browserImpBtn.innerHTML = `${iconSvg("globe", "icon-xs")}<span>Importer d'un navigateur</span>`;
    browserImpBtn.addEventListener("click", openBrowserPasswordImportModal);

    const impBtn = document.createElement("button");
    impBtn.type = "button";
    impBtn.className = "btn-secondary btn-sm";
    impBtn.innerHTML = `${iconSvg("upload", "icon-xs")}<span>Importer CSV</span>`;
    impBtn.addEventListener("click", triggerPasswordsCsvImport);

    const expBtn = document.createElement("button");
    expBtn.type = "button";
    expBtn.className = "btn-secondary btn-sm";
    expBtn.innerHTML = `${iconSvg("download", "icon-xs")}<span>Exporter CSV</span>`;
    expBtn.disabled = (vaultItems.length + wv2Items.length) === 0;
    expBtn.addEventListener("click", () => send({ cmd: "export_passwords_csv", include_webview2: pwExportIncludeWv2 }));

    headActs.append(addBtn, browserImpBtn, impBtn, expBtn);
    headRow.append(titleWrap, headActs);
    head.appendChild(headRow);
    container.appendChild(head);

    if (state.external_password_manager) {
      const extNotice = document.createElement("div");
      extNotice.className = "pw-ext-notice";
      const nativeOn = state.settings && state.settings.enable_native_password_save !== false;
      extNotice.innerHTML = `
        ${iconSvg("puzzle", "icon-sm")}
        <div style="flex:1;min-width:0;">
          <strong>${escapeHtml(state.external_password_manager)} est actif</strong> — le gestionnaire intégré Chromanion reste disponible en complément ou pour l'export CSV.
          ${nativeOn ? "Vous pouvez couper l'enregistrement natif pour éviter les doubles invites." : "L'enregistrement natif est déjà désactivé pour éviter tout conflit."}
        </div>
      `;
      if (nativeOn) {
        const cutBtn = document.createElement("button");
        cutBtn.type = "button";
        cutBtn.className = "btn-secondary btn-sm";
        cutBtn.textContent = "Couper l'enregistrement natif";
        cutBtn.addEventListener("click", () => pushPrivacySettings({ enable_native_password_save: false }));
        extNotice.appendChild(cutBtn);
      }
      container.appendChild(extNotice);
    }

    if (state.password_status) {
      const banner = document.createElement("div");
      banner.className = "status-banner";
      banner.innerHTML = `${iconSvg("info", "icon-sm")}<div>${escapeHtml(state.password_status)}</div>`;
      container.appendChild(banner);
    }

    if (
      state.last_import_report &&
      state.last_import_report.passwords_requested &&
      (state.last_import_report.warnings || []).length > 0
    ) {
      const warn = document.createElement("div");
      warn.className = "import-report-warn";
      warn.innerHTML = state.last_import_report.warnings.map(w => `• ${escapeHtml(w)}`).join("<br>");
      container.appendChild(warn);
    }

    // Security health KPI strip
    const weakCount = vaultItems.filter(p => p.strength === "weak").length;
    const reusedCount = vaultItems.filter(p => p.is_reused).length;
    const totalCount = vaultItems.length + wv2Items.length;
    const healthGrid = document.createElement("div");
    healthGrid.className = "pw-health-grid";
    [
      {
        filter: "all",
        val: totalCount,
        cls: totalCount > 0 ? "ok" : "",
        lbl: wv2Items.length > 0 ? `Identifiants (${wv2Items.length} WebView2)` : "Identifiants enregistrés",
        icon: "key",
      },
      {
        filter: "alerts",
        val: weakCount,
        cls: weakCount > 0 ? "danger" : "ok",
        lbl: weakCount > 0 ? "Mots de passe faibles" : "Aucun mot de passe faible",
        icon: "alertTriangle",
      },
      {
        filter: "alerts",
        val: reusedCount,
        cls: reusedCount > 0 ? "warn" : "ok",
        lbl: reusedCount > 0 ? "Mots de passe réutilisés" : "Aucune réutilisation",
        icon: "shieldCheck",
      },
    ].forEach(card => {
      const el = document.createElement("button");
      el.type = "button";
      el.className = "pw-health-card" + (pwFilter === card.filter && card.filter !== "all" ? " active" : "");
      el.innerHTML = `
        <div>
          <div class="pw-health-val ${card.cls}">${card.val}</div>
          <div class="pw-health-lbl">${card.lbl}</div>
        </div>
        ${iconSvg(card.icon)}
      `;
      el.addEventListener("click", () => {
        pwFilter = pwFilter === card.filter && card.filter !== "all" ? "all" : card.filter;
        renderPasswordsPage();
      });
      healthGrid.appendChild(el);
    });
    container.appendChild(healthGrid);

    // WebView2 native import callout if unimported WebView2 entries exist
    if (wv2Items.length > 0) {
      const wv2Bar = document.createElement("div");
      wv2Bar.className = "status-banner";
      wv2Bar.innerHTML = `
        ${iconSvg("key", "icon-sm")}
        <div style="flex:1;"><strong>${wv2Items.length} identifiant(s) WebView2 natif(s)</strong> détecté(s) dans le profil. Importez-les dans le coffre Chromanion pour les éditer et activer l'audit de sécurité.</div>
      `;
      const impAllBtn = document.createElement("button");
      impAllBtn.type = "button";
      impAllBtn.className = "btn-primary btn-sm";
      impAllBtn.textContent = "Tout importer";
      impAllBtn.addEventListener("click", () => send({ cmd: "import_webview2_passwords", key: null }));
      wv2Bar.appendChild(impAllBtn);
      container.appendChild(wv2Bar);
    }

    // Search + Filter pills
    const filterBar = document.createElement("div");
    filterBar.className = "pw-filter-bar";

    const searchBar = document.createElement("div");
    searchBar.className = "places-search-bar";
    searchBar.style.flex = "1";
    searchBar.style.minWidth = "220px";
    searchBar.innerHTML = iconSvg("search", "icon-sm");
    searchBar.querySelector("svg").style.color = "var(--text-faint)";
    const searchInput = document.createElement("input");
    searchInput.id = "pw-search-input";
    searchInput.type = "text";
    searchInput.placeholder = "Rechercher un site, domaine, identifiant ou note…";
    searchInput.value = pwSearchQuery;
    searchInput.addEventListener("input", () => {
      pwSearchQuery = searchInput.value;
      renderPasswordsPage();
    });
    searchBar.appendChild(searchInput);

    const chips = document.createElement("div");
    chips.className = "chip-row";
    [
      { id: "all", label: "Tous" },
      { id: "vault", label: `Coffre (${vaultItems.length})` },
      ...(wv2Items.length > 0 ? [{ id: "webview2", label: `WebView2 (${wv2Items.length})` }] : []),
      ...((weakCount + reusedCount) > 0 ? [{ id: "alerts", label: `Alertes (${vaultItems.filter(p => p.strength === "weak" || p.is_reused).length})` }] : []),
    ].forEach(c => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "chip-btn" + (pwFilter === c.id ? " active" : "");
      b.textContent = c.label;
      b.addEventListener("click", () => {
        pwFilter = c.id;
        renderPasswordsPage();
      });
      chips.appendChild(b);
    });

    filterBar.append(searchBar, chips);
    container.appendChild(filterBar);

    const listHost = document.createElement("div");
    listHost.id = "pw-list-host";
    renderPasswordsListInto(listHost, vaultItems, wv2Items);
    container.appendChild(listHost);
  }

  function renderPasswordsListInto(host, vaultItems, wv2Items) {
    host.innerHTML = "";
    const q = pwSearchQuery.trim().toLowerCase();

    const filteredVault = (pwFilter === "webview2") ? [] : vaultItems.filter(p => {
      if (pwFilter === "alerts" && p.strength !== "weak" && !p.is_reused) return false;
      if (!q) return true;
      return (p.title || "").toLowerCase().includes(q)
        || (p.domain || "").toLowerCase().includes(q)
        || (p.url || "").toLowerCase().includes(q)
        || (p.username || "").toLowerCase().includes(q)
        || (p.notes || "").toLowerCase().includes(q);
    });

    const filteredWv2 = (pwFilter === "vault" || pwFilter === "alerts") ? [] : wv2Items.filter(w => {
      if (!q) return true;
      return (w.domain || "").toLowerCase().includes(q)
        || (w.url || "").toLowerCase().includes(q)
        || (w.username || "").toLowerCase().includes(q);
    });

    const panel = document.createElement("div");
    panel.className = "pref-group";

    if (filteredVault.length === 0 && filteredWv2.length === 0) {
      panel.innerHTML = `
        <div class="empty-state">
          ${iconSvg("key")}
          <div>${q || pwFilter !== "all" ? "Aucun identifiant correspondant" : "Aucun mot de passe enregistré"}</div>
          <div class="empty-state-sub">${q || pwFilter !== "all"
            ? "Essayez un autre filtre ou une autre recherche."
            : "Ajoutez un identifiant manuellement, importez un fichier CSV (Chrome, Edge, Bitwarden) ou connectez-vous à un site pour enregistrer vos accès."}</div>
        </div>
      `;
      host.appendChild(panel);
      return;
    }

    filteredVault.forEach(item => {
      const rk = `vault:${item.id}`;
      const revealed = revealedPasswords.get(rk);

      const row = document.createElement("div");
      row.className = "pw-entry-row";

      const badge = document.createElement("span");
      badge.className = "places-badge";
      applyFaviconToBadge(badge, lookupSiteFavicon(item.url), urlHostLetter(item.url, item.title));

      const main = document.createElement("div");
      main.className = "pw-entry-main";

      const head = document.createElement("div");
      head.className = "pw-entry-head";
      const titleEl = document.createElement("span");
      titleEl.className = "pw-entry-title";
      titleEl.innerHTML = highlightMatch(item.title || item.domain, pwSearchQuery);

      const domEl = document.createElement("span");
      domEl.className = "pw-entry-domain";
      domEl.innerHTML = highlightMatch(item.domain, pwSearchQuery);
      head.append(titleEl, domEl);

      if (item.strength === "weak") {
        const tag = document.createElement("span");
        tag.className = "pw-tag weak";
        tag.textContent = "Faible";
        head.appendChild(tag);
      }
      if (item.is_reused) {
        const tag = document.createElement("span");
        tag.className = "pw-tag reused";
        tag.textContent = "Réutilisé";
        head.appendChild(tag);
      }
      if (item.source === "webview2") {
        const tag = document.createElement("span");
        tag.className = "pw-tag wv2";
        tag.textContent = "Importé WebView2";
        head.appendChild(tag);
      } else if (item.source && item.source.startsWith("import:")) {
        const tag = document.createElement("span");
        tag.className = "pw-tag";
        tag.textContent = item.source.slice(7);
        head.appendChild(tag);
      }

      const userLine = document.createElement("div");
      userLine.className = "pw-entry-user";
      const userSpan = document.createElement("span");
      userSpan.innerHTML = item.username
        ? highlightMatch(item.username, pwSearchQuery)
        : "<em>(sans identifiant)</em>";
      userLine.appendChild(userSpan);

      const secretPill = document.createElement("span");
      secretPill.className = "pw-secret-pill" + (revealed ? " revealed" : "");
      secretPill.textContent = revealed
        ? revealed.value
        : "•".repeat(Math.max(8, Math.min(18, item.password_len || 10)));
      secretPill.title = revealed ? "Masquage automatique après 30 s" : "Mot de passe masqué";
      userLine.appendChild(secretPill);

      main.append(head, userLine);

      if (item.notes) {
        const notesEl = document.createElement("div");
        notesEl.className = "item-meta";
        notesEl.textContent = item.notes;
        main.appendChild(notesEl);
      }

      const acts = document.createElement("div");
      acts.className = "item-actions";

      const eyeBtn = document.createElement("button");
      eyeBtn.type = "button";
      eyeBtn.className = "icon-btn";
      eyeBtn.innerHTML = iconSvg(revealed ? "eyeOff" : "eye", "icon-sm");
      eyeBtn.title = revealed ? "Masquer le mot de passe" : "Afficher le mot de passe";
      eyeBtn.addEventListener("click", () => {
        if (revealed) {
          hideRevealedPassword(rk);
          renderPasswordsPage();
        } else {
          send({ cmd: "reveal_password", id: item.id, action: "reveal" });
        }
      });

      const copyUserBtn = document.createElement("button");
      copyUserBtn.type = "button";
      copyUserBtn.className = "btn-ghost btn-sm";
      copyUserBtn.textContent = "Identifiant";
      copyUserBtn.title = "Copier l'identifiant";
      copyUserBtn.disabled = !item.username;
      copyUserBtn.addEventListener("click", () => copyTextToClipboard(item.username, "Identifiant copié."));

      const copyPwBtn = document.createElement("button");
      copyPwBtn.type = "button";
      copyPwBtn.className = "btn-secondary btn-sm";
      copyPwBtn.innerHTML = `${iconSvg("copy", "icon-xs")}<span>Copier</span>`;
      copyPwBtn.title = "Copier le mot de passe";
      copyPwBtn.addEventListener("click", () => send({ cmd: "reveal_password", id: item.id, action: "copy" }));

      const openBtn = document.createElement("button");
      openBtn.type = "button";
      openBtn.className = "icon-btn";
      openBtn.innerHTML = iconSvg("externalLink", "icon-sm");
      openBtn.title = `Ouvrir ${item.domain}`;
      openBtn.addEventListener("click", () => send({ cmd: "new_tab", url: item.url, background: false }));

      const editBtn = document.createElement("button");
      editBtn.type = "button";
      editBtn.className = "icon-btn";
      editBtn.innerHTML = iconSvg("edit", "icon-sm");
      editBtn.title = "Modifier l'identifiant";
      editBtn.addEventListener("click", () => openPasswordEditorModal(item));

      const delBtn = document.createElement("button");
      delBtn.type = "button";
      delBtn.className = "icon-btn";
      delBtn.innerHTML = iconSvg("trash", "icon-sm");
      delBtn.title = "Supprimer l'identifiant";
      delBtn.addEventListener("click", () => {
        hideRevealedPassword(rk);
        send({ cmd: "delete_password", id: item.id });
      });

      acts.append(eyeBtn, copyUserBtn, copyPwBtn, openBtn, editBtn, delBtn);
      row.append(badge, main, acts);
      panel.appendChild(row);
    });

    filteredWv2.forEach(item => {
      const rk = `webview2:${item.key}`;
      const revealed = revealedPasswords.get(rk);

      const row = document.createElement("div");
      row.className = "pw-entry-row";

      const badge = document.createElement("span");
      badge.className = "places-badge";
      applyFaviconToBadge(badge, lookupSiteFavicon(item.url), urlHostLetter(item.url, item.domain));

      const main = document.createElement("div");
      main.className = "pw-entry-main";

      const head = document.createElement("div");
      head.className = "pw-entry-head";
      const titleEl = document.createElement("span");
      titleEl.className = "pw-entry-title";
      titleEl.innerHTML = highlightMatch(item.domain, pwSearchQuery);
      const tag = document.createElement("span");
      tag.className = "pw-tag wv2";
      tag.textContent = "WebView2 natif";
      head.append(titleEl, tag);
      if (!item.readable) {
        const lockTag = document.createElement("span");
        lockTag.className = "pw-tag";
        lockTag.textContent = "Protégé OS";
        head.appendChild(lockTag);
      }

      const userLine = document.createElement("div");
      userLine.className = "pw-entry-user";
      const userSpan = document.createElement("span");
      userSpan.innerHTML = item.username
        ? highlightMatch(item.username, pwSearchQuery)
        : "<em>(sans identifiant)</em>";
      userLine.appendChild(userSpan);

      const secretPill = document.createElement("span");
      secretPill.className = "pw-secret-pill" + (revealed ? " revealed" : "");
      secretPill.textContent = revealed ? revealed.value : "••••••••••••";
      userLine.appendChild(secretPill);

      main.append(head, userLine);

      const acts = document.createElement("div");
      acts.className = "item-actions";

      if (item.readable) {
        const eyeBtn = document.createElement("button");
        eyeBtn.type = "button";
        eyeBtn.className = "icon-btn";
        eyeBtn.innerHTML = iconSvg(revealed ? "eyeOff" : "eye", "icon-sm");
        eyeBtn.title = revealed ? "Masquer" : "Afficher";
        eyeBtn.addEventListener("click", () => {
          if (revealed) {
            hideRevealedPassword(rk);
            renderPasswordsPage();
          } else {
            send({ cmd: "reveal_webview2_password", key: item.key, action: "reveal" });
          }
        });

        const copyBtn = document.createElement("button");
        copyBtn.type = "button";
        copyBtn.className = "btn-secondary btn-sm";
        copyBtn.innerHTML = `${iconSvg("copy", "icon-xs")}<span>Copier</span>`;
        copyBtn.addEventListener("click", () => send({ cmd: "reveal_webview2_password", key: item.key, action: "copy" }));

        const importBtn = document.createElement("button");
        importBtn.type = "button";
        importBtn.className = "btn-primary btn-sm";
        importBtn.textContent = "Importer";
        importBtn.title = "Copier dans le coffre éditable Chromanion";
        importBtn.addEventListener("click", () => send({ cmd: "import_webview2_passwords", key: item.key }));

        acts.append(eyeBtn, copyBtn, importBtn);
      }

      row.append(badge, main, acts);
      panel.appendChild(row);
    });

    host.appendChild(panel);
  }

  function renderPasswordsAutofillSection(container, profiles) {
    const head = document.createElement("div");
    head.className = "page-header";
    const headRow = document.createElement("div");
    headRow.className = "pw-page-head-row";
    const titleWrap = document.createElement("div");
    titleWrap.innerHTML = `
      <h1 class="page-title">Saisie automatique</h1>
      <p class="page-sub">Enregistrez vos coordonnées et adresses pour remplir les formulaires web en un clic depuis la barre d'adresse.</p>
    `;
    const addBtn = document.createElement("button");
    addBtn.type = "button";
    addBtn.className = "btn-primary btn-sm";
    addBtn.innerHTML = `${iconSvg("plus", "icon-xs")}<span>Ajouter un profil</span>`;
    addBtn.addEventListener("click", () => openAutofillProfileModal(null));
    headRow.append(titleWrap, addBtn);
    head.appendChild(headRow);
    container.appendChild(head);

    if (state.password_status) {
      const banner = document.createElement("div");
      banner.className = "status-banner";
      banner.innerHTML = `${iconSvg("info", "icon-sm")}<div>${escapeHtml(state.password_status)}</div>`;
      container.appendChild(banner);
    }

    if (
      state.last_import_report &&
      state.last_import_report.passwords_requested &&
      (state.last_import_report.warnings || []).length > 0
    ) {
      const warn = document.createElement("div");
      warn.className = "import-report-warn";
      warn.innerHTML = state.last_import_report.warnings.map(w => `• ${escapeHtml(w)}`).join("<br>");
      container.appendChild(warn);
    }

    if (profiles.length === 0) {
      const emptyPanel = document.createElement("div");
      emptyPanel.className = "pref-group";
      emptyPanel.innerHTML = `
        <div class="empty-state">
          ${iconSvg("user")}
          <div>Aucun profil de saisie automatique</div>
          <div class="empty-state-sub">Créez un profil (nom, e-mail, téléphone, adresse) pour pré-remplir vos formulaires sans tout retaper.</div>
        </div>
      `;
      container.appendChild(emptyPanel);
      return;
    }

    const grid = document.createElement("div");
    grid.className = "af-profile-grid";

    profiles.forEach(p => {
      const card = document.createElement("div");
      card.className = "af-profile-card";

      const pHead = document.createElement("div");
      pHead.className = "af-profile-head";
      const pTitle = document.createElement("div");
      pTitle.className = "af-profile-title";
      pTitle.textContent = p.label || p.full_name || "Profil";

      const pActs = document.createElement("div");
      pActs.className = "item-actions";
      const editBtn = document.createElement("button");
      editBtn.type = "button";
      editBtn.className = "icon-btn";
      editBtn.innerHTML = iconSvg("edit", "icon-sm");
      editBtn.title = "Modifier le profil";
      editBtn.addEventListener("click", () => openAutofillProfileModal(p));

      const delBtn = document.createElement("button");
      delBtn.type = "button";
      delBtn.className = "icon-btn";
      delBtn.innerHTML = iconSvg("trash", "icon-sm");
      delBtn.title = "Supprimer le profil";
      delBtn.addEventListener("click", () => send({ cmd: "delete_autofill_profile", id: p.id }));

      pActs.append(editBtn, delBtn);
      pHead.append(pTitle, pActs);

      const chips = document.createElement("div");
      chips.className = "af-field-chips";
      const addrLine = [p.street, [p.postal_code, p.city].filter(Boolean).join(" "), p.country]
        .filter(Boolean)
        .join(", ");
      [
        { icon: "user", val: p.full_name, lbl: "Nom copié." },
        { icon: "mail", val: p.email, lbl: "E-mail copié." },
        { icon: "phone", val: p.phone, lbl: "Téléphone copié." },
        { icon: "folder", val: p.organization, lbl: "Organisation copiée." },
        { icon: "mapPin", val: addrLine, lbl: "Adresse copiée." },
      ].forEach(f => {
        if (!f.val) return;
        const chip = document.createElement("button");
        chip.type = "button";
        chip.className = "af-field-chip";
        chip.title = "Cliquer pour copier";
        chip.innerHTML = `${iconSvg(f.icon, "icon-xs")}<span>${escapeHtml(f.val)}</span>`;
        chip.addEventListener("click", () => copyTextToClipboard(f.val, f.lbl));
        chips.appendChild(chip);
      });

      card.append(pHead, chips);
      grid.appendChild(card);
    });

    container.appendChild(grid);
  }

  function renderPasswordsPrefsSection(container, vaultItems, wv2Items, neverDomains) {
    const s = state.settings || {};
    const head = document.createElement("div");
    head.className = "page-header";
    head.innerHTML = `
      <h1 class="page-title">Paramètres &amp; WebView2</h1>
      <p class="page-sub">Contrôlez les options natives WebView2, la portabilité CSV et les sites exclus de l'enregistrement.</p>
    `;
    container.appendChild(head);

    if (state.password_status) {
      const banner = document.createElement("div");
      banner.className = "status-banner";
      banner.innerHTML = `${iconSvg("info", "icon-sm")}<div>${escapeHtml(state.password_status)}</div>`;
      container.appendChild(banner);
    }

    if (
      state.last_import_report &&
      state.last_import_report.passwords_requested &&
      (state.last_import_report.warnings || []).length > 0
    ) {
      const warn = document.createElement("div");
      warn.className = "import-report-warn";
      warn.innerHTML = state.last_import_report.warnings.map(w => `• ${escapeHtml(w)}`).join("<br>");
      container.appendChild(warn);
    }

    // Group 1: Native toggles synced with settings#privacy
    const toggleGroup = document.createElement("div");
    toggleGroup.className = "pref-group";
    toggleGroup.innerHTML = `<div class="pref-group-head"><h2 class="pref-group-title">Comportement de la saisie automatique</h2></div>`;

    [
      {
        key: "enable_native_password_save",
        val: s.enable_native_password_save !== false,
        label: "Proposer d'enregistrer les mots de passe",
        hint: "Synchronisé avec le moteur WebView2 et les invites Chromanion. Désactivez si vous utilisez exclusivement Bitwarden.",
      },
      {
        key: "enable_native_autofill",
        val: s.enable_native_autofill !== false,
        label: "Saisie automatique des formulaires WebView2",
        hint: "Autorise le remplissage automatique natif des champs de formulaire et d'adresse.",
      },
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
      toggleGroup.appendChild(r);
    });
    container.appendChild(toggleGroup);

    // Group 2: WebView2 native Login Data & CSV portability
    const syncGroup = document.createElement("div");
    syncGroup.className = "pref-group";
    syncGroup.innerHTML = `<div class="pref-group-head"><h2 class="pref-group-title">Synchronisation WebView2 &amp; Portabilité CSV</h2></div>`;

    const wv2Row = document.createElement("div");
    wv2Row.className = "pref-row";
    const totalWv2 = (state.webview2_passwords || []).length;
    wv2Row.innerHTML = `
      <div class="pref-row-copy">
        <div class="pref-row-label">Base native WebView2 (Login Data)</div>
        <div class="pref-row-hint">${totalWv2} identifiant(s) détecté(s) dans WebView2 (${wv2Items.length} non encore importé(s) dans le coffre Chromanion).</div>
      </div>
    `;
    const wv2Btns = document.createElement("div");
    wv2Btns.style.cssText = "display:flex;gap:6px;flex-wrap:wrap;";
    const refreshBtn = document.createElement("button");
    refreshBtn.type = "button";
    refreshBtn.className = "btn-secondary btn-sm";
    refreshBtn.innerHTML = `${iconSvg("refresh", "icon-xs")}<span>Actualiser</span>`;
    refreshBtn.addEventListener("click", () => send({ cmd: "refresh_webview2_passwords" }));
    const impWv2Btn = document.createElement("button");
    impWv2Btn.type = "button";
    impWv2Btn.className = "btn-primary btn-sm";
    impWv2Btn.textContent = "Importer dans Chromanion";
    impWv2Btn.disabled = wv2Items.length === 0;
    impWv2Btn.addEventListener("click", () => send({ cmd: "import_webview2_passwords", key: null }));
    wv2Btns.append(refreshBtn, impWv2Btn);
    wv2Row.appendChild(wv2Btns);
    syncGroup.appendChild(wv2Row);

    const browserSyncRow = document.createElement("div");
    browserSyncRow.className = "pref-row";
    browserSyncRow.innerHTML = `
      <div class="pref-row-copy">
        <div class="pref-row-label">Importer directement depuis Chrome ou un autre navigateur</div>
        <div class="pref-row-hint">Détecte Google Chrome, Microsoft Edge, Brave, Opera GX, Opera et Mozilla Firefox (lecture seule, chiffré localement via Windows DPAPI).</div>
      </div>
    `;
    const browserSyncBtn = document.createElement("button");
    browserSyncBtn.type = "button";
    browserSyncBtn.className = "btn-primary btn-sm";
    browserSyncBtn.innerHTML = `${iconSvg("globe", "icon-xs")}<span>Choisir un navigateur…</span>`;
    browserSyncBtn.addEventListener("click", openBrowserPasswordImportModal);
    browserSyncRow.appendChild(browserSyncBtn);
    syncGroup.appendChild(browserSyncRow);

    const csvRow = document.createElement("div");
    csvRow.className = "pref-row";
    csvRow.innerHTML = `
      <div class="pref-row-copy">
        <div class="pref-row-label">Exporter / Importer les mots de passe (CSV)</div>
        <div class="pref-row-hint">Format standard <code>name,url,username,password,note</code> compatible Google Chrome, Microsoft Edge, Bitwarden et 1Password.</div>
      </div>
    `;
    const csvBtns = document.createElement("div");
    csvBtns.style.cssText = "display:flex;gap:6px;flex-wrap:wrap;";
    const impCsvBtn = document.createElement("button");
    impCsvBtn.type = "button";
    impCsvBtn.className = "btn-secondary btn-sm";
    impCsvBtn.innerHTML = `${iconSvg("upload", "icon-xs")}<span>Importer CSV…</span>`;
    impCsvBtn.addEventListener("click", triggerPasswordsCsvImport);
    const expCsvBtn = document.createElement("button");
    expCsvBtn.type = "button";
    expCsvBtn.className = "btn-secondary btn-sm";
    expCsvBtn.innerHTML = `${iconSvg("download", "icon-xs")}<span>Exporter CSV</span>`;
    expCsvBtn.disabled = (vaultItems.length + wv2Items.length) === 0;
    expCsvBtn.addEventListener("click", () => send({ cmd: "export_passwords_csv", include_webview2: pwExportIncludeWv2 }));
    csvBtns.append(impCsvBtn, expCsvBtn);
    csvRow.appendChild(csvBtns);
    syncGroup.appendChild(csvRow);

    const clearWv2Row = document.createElement("div");
    clearWv2Row.className = "pref-row";
    clearWv2Row.innerHTML = `
      <div class="pref-row-copy">
        <div class="pref-row-label">Effacer la saisie auto et les mots de passe WebView2</div>
        <div class="pref-row-hint">Ouvre le panneau d'effacement des données de navigation (sans supprimer votre coffre Chromanion).</div>
      </div>
    `;
    const clearWv2Btn = document.createElement("button");
    clearWv2Btn.type = "button";
    clearWv2Btn.className = "btn-ghost btn-sm";
    clearWv2Btn.textContent = "Effacer les données…";
    clearWv2Btn.addEventListener("click", () => send({ cmd: "open_clear_browsing_data" }));
    clearWv2Row.appendChild(clearWv2Btn);
    syncGroup.appendChild(clearWv2Row);

    container.appendChild(syncGroup);

    // Group 3: Never-save domains
    const neverGroup = document.createElement("div");
    neverGroup.className = "pref-group";
    neverGroup.innerHTML = `
      <div class="pref-group-head">
        <div>
          <h2 class="pref-group-title">Sites exclus de l'enregistrement</h2>
          <p class="pref-group-desc">Chromanion ne proposera jamais d'enregistrer vos mots de passe sur ces domaines.</p>
        </div>
      </div>
    `;

    const addRow = document.createElement("div");
    addRow.className = "pref-row";
    const formWrap = document.createElement("div");
    formWrap.className = "inline-form";
    formWrap.style.width = "100%";
    const domInput = document.createElement("input");
    domInput.id = "pw-never-domain-input";
    domInput.className = "text-input";
    domInput.style.flex = "1";
    domInput.placeholder = "ex. banque.example.com";
    domInput.value = pwNeverDomainDraft;
    domInput.addEventListener("input", () => { pwNeverDomainDraft = domInput.value; });
    const addDom = () => {
      const v = domInput.value.trim();
      if (!v) return;
      pwNeverDomainDraft = "";
      send({ cmd: "add_never_save_domain", domain: v });
    };
    domInput.addEventListener("keydown", (e) => { if (e.key === "Enter") addDom(); });
    const addDomBtn = document.createElement("button");
    addDomBtn.type = "button";
    addDomBtn.className = "btn-secondary btn-sm";
    addDomBtn.textContent = "Exclure";
    addDomBtn.addEventListener("click", addDom);
    formWrap.append(domInput, addDomBtn);
    addRow.appendChild(formWrap);
    neverGroup.appendChild(addRow);

    const wv2Never = Array.isArray(state.webview2_never_save_domains) ? state.webview2_never_save_domains : [];
    if (neverDomains.length === 0 && wv2Never.length === 0) {
      const emptyR = document.createElement("div");
      emptyR.className = "pref-row";
      emptyR.innerHTML = `<div class="pref-row-hint">Aucun domaine exclu pour le moment.</div>`;
      neverGroup.appendChild(emptyR);
    } else {
      neverDomains.forEach(dom => {
        const r = document.createElement("div");
        r.className = "pref-row";
        r.innerHTML = `<div class="pref-row-copy"><div class="pref-row-label">${escapeHtml(dom)}</div></div>`;
        const rm = document.createElement("button");
        rm.type = "button";
        rm.className = "btn-ghost btn-sm";
        rm.textContent = "Retirer";
        rm.addEventListener("click", () => send({ cmd: "remove_never_save_domain", domain: dom }));
        r.appendChild(rm);
        neverGroup.appendChild(r);
      });
      wv2Never.filter(d => !neverDomains.includes(d)).forEach(dom => {
        const r = document.createElement("div");
        r.className = "pref-row";
        r.innerHTML = `<div class="pref-row-copy"><div class="pref-row-label">${escapeHtml(dom)} <span class="pw-tag wv2">WebView2</span></div></div>`;
        neverGroup.appendChild(r);
      });
    }
    container.appendChild(neverGroup);
  }

