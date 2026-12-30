  /* ================= TAB COMFORT: HOVER PREVIEW & SIDEBAR AUTO-EXPAND ================= */
  function cancelTabHoverPreview() {
    clearTimeout(tabPreviewTimer);
    tabPreviewTimer = null;
    if (tabPreviewActiveId !== null) {
      tabPreviewActiveId = null;
      send({ cmd: "hide_tab_hover_preview" });
    }
  }

  function scheduleTabHoverPreview(tabId, anchorEl) {
    if (!state || state.settings.show_tab_hover_preview === false) return;
    if (activeModal || omniboxOpen || dragTabId !== null) return;
    if (state.app_menu_open || state.site_info_open || state.media_hub_open) return;
    clearTimeout(tabPreviewTimer);
    const delay = tabPreviewActiveId !== null ? 55 : 320;
    tabPreviewTimer = setTimeout(() => {
      tabPreviewTimer = null;
      if (!state || state.settings.show_tab_hover_preview === false) return;
      if (activeModal || omniboxOpen || dragTabId !== null) return;
      if (!anchorEl || !anchorEl.isConnected) return;
      const rect = anchorEl.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return;
      tabPreviewActiveId = tabId;
      send({
        cmd: "show_tab_hover_preview",
        tab_id: tabId,
        anchor_x: rect.left,
        anchor_y: rect.top,
        anchor_w: rect.width,
        anchor_h: rect.height,
      });
    }, delay);
  }

  function bindTabHoverPreview(el, tabId) {
    el.addEventListener("mouseenter", () => scheduleTabHoverPreview(tabId, el));
    el.addEventListener("mouseleave", () => cancelTabHoverPreview());
    el.addEventListener("mousedown", () => cancelTabHoverPreview());
  }

  function applySidebarHoverExpanded(next) {
    const canHover = !!(
      state &&
      state.settings.sidebar_collapsed &&
      state.settings.sidebar_auto_expand_on_hover !== false &&
      state.settings.layout !== "top"
    );
    const effective = canHover && !!next;
    if (sidebarHoverExpanded === effective) return;
    sidebarHoverExpanded = effective;
    const html = document.documentElement;
    const collapsedVis = !!(state && state.settings.sidebar_collapsed && !sidebarHoverExpanded);
    html.dataset.collapsed = collapsedVis ? "true" : "false";
    html.dataset.sidebarHoverExpanded = sidebarHoverExpanded ? "true" : "false";
    const colBtn = document.getElementById("collapse-btn");
    if (colBtn) {
      colBtn.title = sidebarHoverExpanded
        ? "Épingler la barre ouverte (Ctrl+B)"
        : "Replier / déplier la barre (Ctrl+B)";
    }
    send({ cmd: "set_sidebar_hover_expanded", expanded: effective });
    scheduleIndicatorsUpdate();
  }

  function maybeReleaseSidebarHover() {
    if (!sidebarHoverExpanded) return;
    if (activeModal || dragTabId !== null) return;
    const sb = document.getElementById("sidebar");
    if (sb && !sb.matches(":hover")) {
      applySidebarHoverExpanded(false);
    }
  }

  function openCommandPalette(mode = "all", initialQuery = "") {
    cancelTabHoverPreview();
    closeOmniboxDropdown(true);
    openModal({
      type: "command_palette",
      mode: mode || "all",
      query: initialQuery || "",
    });
  }

  /* ================= MODALS & POPOVER ================= */
  function openModal(modalObj) {
    cancelTabHoverPreview();
    clearTimeout(modalCloseTimer);
    modalCloseTimer = null;
    clearTimeout(omniboxCloseTimer);
    omniboxCloseTimer = null;
    if (omniboxOpen || acActiveKeyword) {
      omniboxOpen = false;
      acSelectedIdx = -1;
      acLiveSuggestions = [];
      acKeywordHints = [];
      acLivePending = false;
      setActiveSiteKeyword(null);
      document.getElementById("omnibox-dropdown-backdrop").classList.remove("open");
      document.getElementById("omnibox-dropdown").classList.remove("open");
      document.getElementById("omnibox-scrim").classList.remove("visible");
    }
    activeModal = modalObj;
    inlineWsOpen = false;
    const wsWrap = document.getElementById("ws-inline-wrap");
    if (wsWrap) wsWrap.classList.remove("open");
    document.getElementById("sidebar-ws-btn").setAttribute("aria-expanded", "false");
    syncBrandMenuButtons();
    send({ cmd: "set_overlay_open", open: true });
    renderModal();
  }

  function closeModal(immediate = false) {
    if (!activeModal) return;
    activeModal = null;
    syncBrandMenuButtons();
    const backdrop = document.getElementById("modal-backdrop");
    const card = document.getElementById("modal-card");
    backdrop.classList.remove("open");
    clearTimeout(modalCloseTimer);
    const finalize = () => {
      modalCloseTimer = null;
      if (activeModal) return;
      backdrop.classList.remove("anchored", "cmd-palette-backdrop");
      card.classList.remove("popover", "cmd-palette-card");
      card.innerHTML = "";
      if (!omniboxOpen) {
        send({ cmd: "set_overlay_open", open: false });
      }
      maybeReleaseSidebarHover();
    };
    if (immediate || prefersReducedMotion()) {
      finalize();
    } else {
      modalCloseTimer = setTimeout(finalize, 145);
    }
  }

  function bookmarkCurrentPage() {
    if (!state || state.active_is_internal || !isRecordableUrl(state.active_url)) return;
    const norm = (u) => String(u || "").trim().replace(/\/$/, "").toLowerCase();
    const existing = (state.bookmarks || []).find(b => norm(b.url) === norm(state.active_url));
    if (existing) {
      openModal({
        type: "bookmark_edit",
        id: existing.id,
        draftTitle: existing.title,
        draftUrl: existing.url,
        draftFolder: existing.folder || "Barre de favoris",
      });
    } else {
      send({
        cmd: "add_bookmark",
        url: state.active_url,
        title: state.active_title || state.active_url,
        folder: "Barre de favoris",
      });
      openModal({
        type: "bookmark_edit",
        isNew: true,
        matchUrl: state.active_url,
        draftTitle: state.active_title || state.active_url,
        draftUrl: state.active_url,
        draftFolder: "Barre de favoris",
      });
    }
  }

  /* ================= MASTER RENDER ================= */
  function renderAll() {
    if (!state) return;
    const ws = activeWorkspace();
    const html = document.documentElement;
    const nextTheme = state.effective_theme || "dark";
    const nextWsId = ws ? ws.id : null;
    if (lastEffectiveTheme !== null && (lastEffectiveTheme !== nextTheme || lastActiveWorkspaceId !== nextWsId)) {
      triggerThemeTransition();
    }
    lastEffectiveTheme = nextTheme;
    lastActiveWorkspaceId = nextWsId;

    if (!state.settings.sidebar_collapsed || state.settings.sidebar_auto_expand_on_hover === false || state.settings.layout === "top" || !state.sidebar_hover_expanded) {
      if (!state.settings.sidebar_collapsed || state.settings.sidebar_auto_expand_on_hover === false || state.settings.layout === "top") {
        sidebarHoverExpanded = false;
      } else if (!state.is_focused) {
        sidebarHoverExpanded = false;
      }
    }
    const effectiveCollapsed = !!(state.settings.sidebar_collapsed && !sidebarHoverExpanded);
    html.dataset.theme = nextTheme;
    html.dataset.layout = state.settings.layout || "left";
    html.dataset.wsDisplay = state.settings.workspace_display || "selector";
    html.dataset.density = state.settings.ui_density || "default";
    html.dataset.collapsed = effectiveCollapsed ? "true" : "false";
    html.dataset.sidebarHoverExpanded = (state.settings.sidebar_collapsed && sidebarHoverExpanded) ? "true" : "false";
    const colBtn = document.getElementById("collapse-btn");
    if (colBtn) {
      colBtn.title = (state.settings.sidebar_collapsed && sidebarHoverExpanded)
        ? "Épingler la barre ouverte (Ctrl+B)"
        : "Replier / déplier la barre (Ctrl+B)";
    }
    html.dataset.bookmarksBar = state.settings.show_bookmarks_bar ? "true" : "false";
    html.dataset.private = state.is_private ? "true" : "false";
    html.dataset.activeInternal = state.active_is_internal ? "true" : "false";
    syncWindowControls();
    syncBrandMenuButtons();
    const accentPref = state.settings.accent_mode || "workspace";
    const resolvedAccent = state.is_private
      ? "#9d86f5"
      : (accentPref === "workspace" ? colorVar(ws ? ws.color : "blue") : colorVar(accentPref));
    html.style.setProperty("--accent", resolvedAccent);

    const activeTabObj = ws ? ws.tabs.find(t => t.id === state.active_tab_id) : null;
    syncToolbarProgress(activeTabObj);

    const privLabel = document.getElementById("private-pill-label");
    if (privLabel && state.is_private) {
      privLabel.textContent = state.private_window_count > 1
        ? `Privé · ${state.private_window_count}`
        : "Privé";
    }

    const ntTitle = document.getElementById("nt-title");
    if (ntTitle) ntTitle.textContent = state.is_private ? "Navigation privée" : "Chromanion";

    const winBtn = document.getElementById("btn-windows");
    const winCountLbl = document.getElementById("win-count-label");
    const visibleWins = state.windows || [];
    if (winBtn && winCountLbl) {
      winBtn.classList.toggle("visible", visibleWins.length > 1);
      winCountLbl.textContent = String(visibleWins.length);
    }

    // Workspace headers
    if (ws) {
      const wsColor = state.is_private ? "#9d86f5" : colorVar(ws.color);
      document.getElementById("sb-ws-dot").style.background = wsColor;
      const sbIconEl = document.getElementById("sb-ws-icon");
      renderWorkspaceIcon(sbIconEl, ws.icon, "icon-sm");
      sbIconEl.style.color = ws.icon.startsWith("svg:") ? wsColor : "";
      document.getElementById("sb-ws-name").textContent = ws.name;
      document.getElementById("sb-ws-count").textContent = String(ws.tabs.length);

      document.getElementById("sb-ws-heading-dot").style.background = wsColor;
      document.getElementById("sb-ws-heading-name").textContent = ws.name;
      document.getElementById("sb-ws-heading-count").textContent = String(ws.tabs.length);

      document.getElementById("top-ws-dot").style.background = wsColor;
      const topIconEl = document.getElementById("top-ws-icon");
      renderWorkspaceIcon(topIconEl, ws.icon, "icon-sm");
      topIconEl.style.color = ws.icon.startsWith("svg:") ? wsColor : "";
      document.getElementById("top-ws-name").textContent = ws.name;

      const ntDotEl = document.getElementById("nt-ws-dot");
      ntDotEl.style.background = wsColor;
      const ntIconEl = document.getElementById("nt-ws-icon");
      const ntClockDotEl = document.getElementById("nt-clock-ws-dot");
      const ntClockIconEl = document.getElementById("nt-clock-ws-icon");
      const ntClockLblEl = document.getElementById("nt-clock-ws-label");
      if (ntClockDotEl) ntClockDotEl.style.background = wsColor;
      if (state.is_private) {
        ntDotEl.style.display = "";
        ntIconEl.innerHTML = "";
        ntIconEl.style.display = "none";
        document.getElementById("nt-ws-label").textContent = `Session InPrivate · ${ws.name}`;
        if (ntClockDotEl) ntClockDotEl.style.display = "";
        if (ntClockIconEl) { ntClockIconEl.innerHTML = ""; ntClockIconEl.style.display = "none"; }
        if (ntClockLblEl) ntClockLblEl.textContent = `Session InPrivate · ${ws.name}`;
      } else {
        const isSvgIcon = String(ws.icon || "").startsWith("svg:");
        ntDotEl.style.display = isSvgIcon ? "none" : "";
        ntIconEl.style.display = "";
        renderWorkspaceIcon(ntIconEl, ws.icon, "icon-xs");
        ntIconEl.style.color = isSvgIcon ? wsColor : "";
        document.getElementById("nt-ws-label").textContent = ws.name;
        if (ntClockDotEl) ntClockDotEl.style.display = isSvgIcon ? "none" : "";
        if (ntClockIconEl) {
          ntClockIconEl.style.display = "";
          renderWorkspaceIcon(ntClockIconEl, ws.icon, "icon-xs");
          ntClockIconEl.style.color = isSvgIcon ? wsColor : "";
        }
        if (ntClockLblEl) ntClockLblEl.textContent = ws.name;
      }
    }

    // Optional Home button
    const homeBtn = document.getElementById("btn-home");
    if (homeBtn) {
      homeBtn.classList.toggle("visible", !!state.settings.show_home_button);
      const hUrl = state.settings.home_url || "chromanion://newtab";
      homeBtn.title = `Accueil : ${hUrl} (Alt+Origine · clic milieu : nouvel onglet)`;
    }

    // Omnibox value (respects show_full_url when unfocused)
    const omnibox = document.getElementById("omnibox-input");
    if (document.activeElement !== omnibox) {
      const isNewTab = !state.active_url || state.active_url === "chromanion://newtab" || state.active_url === "about:blank";
      if (isNewTab) {
        omnibox.value = "";
      } else if (state.settings.show_full_url || state.active_is_internal) {
        omnibox.value = state.active_url || "";
      } else {
        omnibox.value = cleanDisplayUrl(state.active_url || "");
      }
    }

    // Per-tab Zoom indicator pill (visible whenever tab zoom differs from default)
    const zoomPill = document.getElementById("btn-zoom-pill");
    if (zoomPill) {
      const defZoom = state.settings.default_zoom_percent || 100;
      const curZoom = state.active_zoom_percent || defZoom;
      const showZoom = !state.active_is_internal && curZoom !== defZoom;
      zoomPill.classList.toggle("visible", showZoom);
      if (showZoom) {
        zoomPill.textContent = `${curZoom} %`;
        zoomPill.title = `Zoom de l'onglet : ${curZoom} % (cliquer pour réinitialiser à ${defZoom} %)`;
      }
    }

    // Omnibox leading site security / inspector padlock button
    const siteBtn = document.getElementById("btn-site-info");
    if (siteBtn) {
      const urlLower = (state.active_url || "").toLowerCase();
      const isNewTabUrl = !urlLower || urlLower === "chromanion://newtab" || urlLower === "about:blank";
      const isHttps = !state.active_is_internal && urlLower.startsWith("https://");
      const isHttp = !state.active_is_internal && urlLower.startsWith("http://");
      const permCount = Number(state.active_site_permissions_count || 0);
      siteBtn.classList.toggle("is-https", isHttps);
      siteBtn.classList.toggle("is-http", isHttp);
      siteBtn.classList.toggle("active", !!state.site_info_open);
      siteBtn.classList.toggle("has-perms", !state.active_is_internal && permCount > 0);
      if (isNewTabUrl) {
        siteBtn.innerHTML = `<svg class="icon icon-sm" viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>`;
        siteBtn.title = "Rechercher ou saisir une adresse (Ctrl+L)";
      } else if (isHttps) {
        siteBtn.innerHTML = `<svg class="icon icon-xs" viewBox="0 0 24 24" aria-hidden="true"><rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/></svg>`;
        siteBtn.title = permCount > 0
          ? `Connexion sécurisée (HTTPS) · ${permCount} permission${permCount > 1 ? "s" : ""} personnalisée${permCount > 1 ? "s" : ""}\nCliquer pour voir le certificat, les cookies et les permissions`
          : "Connexion sécurisée (HTTPS)\nCliquer pour voir le certificat, les cookies et les permissions";
      } else if (isHttp) {
        siteBtn.innerHTML = `<svg class="icon icon-xs" viewBox="0 0 24 24" aria-hidden="true"><rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 7.6-1.7"/></svg><span>Non sécurisé</span>`;
        siteBtn.title = "Connexion non sécurisée (HTTP)\nCliquer pour voir les cookies et gérer les permissions";
      } else {
        siteBtn.innerHTML = `<svg class="icon icon-xs" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2 4 5v6c0 5.5 3.4 9.7 8 11 4.6-1.3 8-5.5 8-11V5l-8-3Z"/></svg>`;
        siteBtn.title = "Page interne Chromanion — cliquer pour les informations";
      }
    }

    // Blocked pop-up indicator pill
    const popupPill = document.getElementById("btn-popup-blocked");
    if (popupPill) {
      const blocked = state.blocked_popup_url || "";
      popupPill.classList.toggle("visible", !!blocked && !state.active_is_internal);
      if (blocked) {
        popupPill.title = `Pop-up bloqué : ${blocked}\nCliquer pour l'ouvrir ou autoriser les pop-ups sur ce domaine`;
      }
    }

    // Omnibox password save pill & quick-fill key button
    const pwSavePill = document.getElementById("btn-password-save-pill");
    const pendingPw = !state.active_is_internal ? state.pending_password_save : null;
    if (pwSavePill) {
      pwSavePill.classList.toggle("visible", !!pendingPw);
      if (pendingPw) {
        pwSavePill.textContent = pendingPw.is_update ? "Mettre à jour" : "Enregistrer";
        pwSavePill.title = pendingPw.is_update
          ? `Mettre à jour le mot de passe pour ${pendingPw.domain}`
          : `Enregistrer l'identifiant pour ${pendingPw.domain}`;
      }
    }
    const pwKeyBtn = document.getElementById("btn-omnibox-passwords");
    const pwKeyBadge = document.getElementById("omnibox-key-badge");
    if (pwKeyBtn) {
      const pwMatches = (!state.active_is_internal && Array.isArray(state.active_tab_password_matches))
        ? state.active_tab_password_matches
        : [];
      const afCount = Array.isArray(state.autofill_profiles) ? state.autofill_profiles.length : 0;
      const showKey = !state.active_is_internal && isRecordableUrl(state.active_url) && (pwMatches.length > 0 || afCount > 0 || !!pendingPw);
      pwKeyBtn.classList.toggle("visible", showKey);
      pwKeyBtn.classList.toggle("has-match", pwMatches.length > 0);
      if (pwKeyBadge) {
        pwKeyBadge.hidden = pwMatches.length === 0;
        pwKeyBadge.textContent = pwMatches.length > 9 ? "9+" : String(pwMatches.length);
      }
      pwKeyBtn.title = pwMatches.length > 0
        ? `${pwMatches.length} identifiant(s) enregistré(s) pour ce site — cliquer pour remplir`
        : "Saisie automatique & mots de passe";
    }

    // Omnibox native adblock shield button + per-tab blocked counter
    const shieldBtn = document.getElementById("btn-adblock-shield");
    const shieldBadge = document.getElementById("omnibox-shield-badge");
    if (shieldBtn) {
      const canShield = !state.active_is_internal && isRecordableUrl(state.active_url);
      const ab = state.adblock || { enabled: true };
      const blockedCnt = Number(state.active_tab_blocked_count || 0);
      const isPaused = !ab.enabled || !!state.active_domain_adblock_whitelisted;
      shieldBtn.classList.toggle("visible", canShield);
      shieldBtn.classList.toggle("is-active", canShield && !isPaused);
      shieldBtn.classList.toggle("is-paused", canShield && isPaused);
      const svgEl = shieldBtn.querySelector("svg");
      if (svgEl) {
        svgEl.innerHTML = isPaused
          ? '<path d="M19.69 14a6.9 6.9 0 0 0 .31-2V5l-8-3-3.16 1.18"/><path d="M4.73 4.73 4 5v7c0 6 8 10 8 10a20.29 20.29 0 0 0 5.62-4.38"/><line x1="2" y1="2" x2="22" y2="22"/>'
          : '<path d="M12 2 4 5v6c0 5.5 3.4 9.7 8 11 4.6-1.3 8-5.5 8-11V5l-8-3Z"/>';
      }
      if (shieldBadge) {
        shieldBadge.hidden = !canShield || isPaused || blockedCnt === 0;
        shieldBadge.textContent = blockedCnt > 99 ? "99+" : String(blockedCnt);
      }
      if (!ab.enabled) {
        shieldBtn.title = "Bloqueur natif désactivé — cliquer pour gérer";
      } else if (state.active_domain_adblock_whitelisted) {
        shieldBtn.title = "Site en liste blanche (bloqueur en pause) — cliquer pour réactiver";
      } else if (blockedCnt > 0) {
        shieldBtn.title = `Bloqueur natif actif : ${blockedCnt} pub${blockedCnt > 1 ? "s" : ""}/tracker${blockedCnt > 1 ? "s" : ""} bloqué${blockedCnt > 1 ? "s" : ""} sur cet onglet — cliquer pour inspecter`;
      } else {
        shieldBtn.title = "Bloqueur natif actif (EasyList / EasyPrivacy) — 0 élément bloqué sur cet onglet";
      }
    }

    // Omnibox star
    const starBtn = document.getElementById("btn-bookmark-star");
    const canStar = !state.active_is_internal && isRecordableUrl(state.active_url);
    const isNowBookmarked = !!state.active_is_bookmarked;
    const justBookmarked = canStar && isNowBookmarked && !lastActiveWasBookmarked && lastActiveBookmarkedUrl === state.active_url;
    lastActiveBookmarkedUrl = state.active_url || null;
    lastActiveWasBookmarked = isNowBookmarked;
    starBtn.classList.toggle("visible", canStar);
    starBtn.classList.toggle("bookmarked", isNowBookmarked);
    if (justBookmarked && !prefersReducedMotion()) {
      starBtn.classList.remove("star-pop");
      void starBtn.offsetWidth;
      starBtn.classList.add("star-pop");
      setTimeout(() => starBtn.classList.remove("star-pop"), 320);
    }
    starBtn.title = state.active_is_bookmarked
      ? "Modifier ou retirer ce favori (Ctrl+D)"
      : "Ajouter aux favoris (Ctrl+D)";

    // Quiet memory status
    const ramStr = state.ram_mb > 0 ? ` · ${state.ram_mb} Mo` : "";
    const loadedLbl = `${state.loaded_tabs} actif${state.loaded_tabs > 1 ? "s" : ""}`;
    const deferredLbl = `${state.deferred_tabs} en veille`;
    document.getElementById("sidebar-ram-text").textContent = `${loadedLbl} · ${deferredLbl}${ramStr}`;
    document.getElementById("nt-status-line").textContent = `${loadedLbl} · ${deferredLbl} (0 RAM)${ramStr}`;

    const sbSleepBtn = document.getElementById("sidebar-sleep-btn");
    if (sbSleepBtn) {
      const visibleExtCount = state.active_split
        ? (state.active_split.panes_internal || []).filter(isInt => !isInt).length
        : (state.active_is_internal ? 0 : 1);
      const canSleepOthers = state.loaded_tabs > visibleExtCount;
      sbSleepBtn.classList.toggle("visible", canSleepOthers);
    }

    // Toolbar Split View button state
    const splitBtnEl = document.getElementById("btn-split-view");
    const splitBadgeEl = document.getElementById("split-btn-badge");
    if (splitBtnEl) {
      const sv = state.active_split;
      const isSplitActive = !!sv;
      const count = sv && Array.isArray(sv.pane_tab_ids) ? sv.pane_tab_ids.length : 0;
      splitBtnEl.classList.toggle("active", isSplitActive);
      splitBtnEl.setAttribute("aria-pressed", isSplitActive ? "true" : "false");
      if (splitBadgeEl) splitBadgeEl.textContent = count > 0 ? String(count) : "";
      splitBtnEl.title = isSplitActive
        ? `Vue scindée active (${count} panneaux) — cliquer pour choisir un gabarit ou quitter (Ctrl+Shift+S)`
        : "Vue scindée — choisir un gabarit (1/2, 1/3, grille 2×2…) ou Ctrl+Shift+S";
    }

    const scBtnEl = document.getElementById("btn-screenshot-toolbar");
    if (scBtnEl) {
      scBtnEl.classList.toggle("active", !!state.screenshot_open);
      scBtnEl.setAttribute("aria-pressed", state.screenshot_open ? "true" : "false");
    }

    // Toolbar Self-Updater pill (hidden unless update available / downloading / ready)
    const updPillEl = document.getElementById("btn-update-pill");
    const updPillLbl = document.getElementById("btn-update-pill-label");
    if (updPillEl && updPillLbl) {
      const upd = state.app_update || {};
      const ph = upd.phase || "idle";
      const showUpd = !state.is_private && (ph === "available" || ph === "downloading" || ph === "ready_to_install");
      updPillEl.hidden = !showUpd;
      updPillEl.classList.toggle("ready", ph === "ready_to_install");
      if (ph === "ready_to_install") {
        updPillLbl.textContent = `Mettre à jour v${upd.available_version || ""}`;
        updPillEl.title = `Chromanion v${upd.available_version || ""} est prêt — cliquer pour installer et redémarrer`;
      } else if (ph === "downloading") {
        const pct = upd.total_bytes > 0
          ? Math.min(100, Math.round((upd.bytes_downloaded / upd.total_bytes) * 100))
          : 0;
        updPillLbl.textContent = upd.total_bytes > 0 ? `MAJ ${pct} %` : "MAJ…";
        updPillEl.title = `Téléchargement de Chromanion v${upd.available_version || ""} en cours…`;
      } else if (ph === "available") {
        updPillLbl.textContent = `MAJ v${upd.available_version || ""}`;
        updPillEl.title = `Nouvelle version Chromanion v${upd.available_version || ""} disponible`;
      }
    }

    // Toolbar Global Media Controller & Picture-in-Picture quick buttons
    const mediaBtnEl = document.getElementById("btn-media-hub");
    const mediaBadgeEl = document.getElementById("media-btn-badge");
    const mediaCount = Number(state.media_count || 0);
    const mediaPlaying = Number(state.media_playing_count || 0);
    const mediaPip = Number(state.media_pip_count || 0);
    if (mediaBtnEl) {
      const showMedia = mediaCount > 0 || mediaPip > 0 || !!state.media_hub_open;
      mediaBtnEl.classList.toggle("visible", showMedia);
      mediaBtnEl.classList.toggle("is-playing", mediaPlaying > 0);
      mediaBtnEl.classList.toggle("active", !!state.media_hub_open);
      mediaBtnEl.classList.toggle("has-multi", mediaCount > 1);
      mediaBtnEl.setAttribute("aria-expanded", state.media_hub_open ? "true" : "false");
      if (mediaBadgeEl) {
        mediaBadgeEl.textContent = mediaCount > 9 ? "9+" : String(mediaCount);
      }
      if (mediaPip > 0) {
        mediaBtnEl.title = `Médias en cours (${mediaCount} · Picture-in-Picture actif) — Alt+Shift+M`;
      } else if (mediaPlaying > 0) {
        mediaBtnEl.title = `Médias en cours (${mediaPlaying} en lecture) — Alt+Shift+M`;
      } else {
        mediaBtnEl.title = "Médias en cours — contrôleur global (Alt+Shift+M)";
      }
    }

    const pipBtnEl = document.getElementById("btn-pip-toolbar");
    if (pipBtnEl) {
      const pipActive = !!state.active_tab_in_pip || mediaPip > 0;
      const showPip = pipActive || !!state.active_tab_has_video;
      pipBtnEl.classList.toggle("visible", showPip);
      pipBtnEl.classList.toggle("is-pip-active", pipActive);
      pipBtnEl.setAttribute("aria-pressed", pipActive ? "true" : "false");
      pipBtnEl.title = pipActive
        ? "Picture-in-Picture actif — cliquer pour quitter (Alt+P)"
        : "Ouvrir la vidéo en Picture-in-Picture (Alt+P)";
    }

    if (state.screenshot_status && state.screenshot_status.seq && state.screenshot_status.seq !== lastScreenshotStatusSeq) {
      lastScreenshotStatusSeq = state.screenshot_status.seq;
      const st = state.screenshot_status;
      const pill = document.getElementById("screenshot-toast-pill");
      if (pill) {
        if (screenshotToastTimer) {
          clearTimeout(screenshotToastTimer);
          screenshotToastTimer = null;
        }
        pill.innerHTML = "";
        pill.classList.toggle("error", !!st.is_error);
        pill.title = st.message || "";
        const txt = document.createElement("span");
        txt.className = "screenshot-toast-pill-text";
        const isPending = (st.message || "").toLowerCase().includes("cours");
        txt.textContent = st.is_error
          ? "Erreur capture"
          : st.download_id
            ? "Capture enregistrée"
            : isPending
              ? "Capture en cours…"
              : "Copié";
        pill.appendChild(txt);
        if (st.download_id) {
          const openBtn = document.createElement("button");
          openBtn.type = "button";
          openBtn.className = "screenshot-toast-act";
          openBtn.textContent = "Ouvrir";
          openBtn.addEventListener("click", () => {
            send({ cmd: "open_download_file", download_id: st.download_id });
            pill.classList.remove("visible");
          });
          const dirBtn = document.createElement("button");
          dirBtn.type = "button";
          dirBtn.className = "screenshot-toast-act";
          dirBtn.textContent = "Dossier";
          dirBtn.addEventListener("click", () => {
            send({ cmd: "reveal_download_in_folder", download_id: st.download_id });
            pill.classList.remove("visible");
          });
          pill.append(openBtn, dirBtn);
        }
        pill.classList.add("visible");
        screenshotToastTimer = setTimeout(() => {
          pill.classList.remove("visible");
          screenshotToastTimer = null;
        }, st.download_id ? 6000 : 3200);
      }
      if (state.active_is_internal) {
        showBmToast(st.message || "");
      }
    }

    // Resolve which tab (if any) owns the primary internal page view, and collect any secondary internal panes
    const contentSlotEl = document.getElementById("content-slot");
    let primaryInternalTab = null;
    let primaryInternalPaneIndex = null;
    const secondaryInternalPanes = [];

    if (state.active_split && ws) {
      const sv = state.active_split;
      const paneIds = sv.pane_tab_ids || [];
      const panesInt = sv.panes_internal || [];
      const activeIdx = Math.min(sv.active_pane_index || 0, Math.max(0, paneIds.length - 1));

      // Prefer the currently focused pane if it's internal; otherwise pick the first internal pane
      if (panesInt[activeIdx]) {
        primaryInternalPaneIndex = activeIdx;
      } else {
        const firstInt = panesInt.findIndex(Boolean);
        if (firstInt >= 0) primaryInternalPaneIndex = firstInt;
      }

      paneIds.forEach((tid, idx) => {
        if (!panesInt[idx]) return;
        const tab = ws.tabs.find(t => t.id === tid);
        if (!tab) return;
        if (idx === primaryInternalPaneIndex) {
          primaryInternalTab = tab;
        } else {
          secondaryInternalPanes.push({ tab, paneIndex: idx });
        }
      });

      contentSlotEl.dataset.splitActive = "true";
      if (primaryInternalPaneIndex !== null) {
        contentSlotEl.dataset.splitHasPrimaryInternal = "true";
        contentSlotEl.dataset.splitInternalPaneIndex = String(primaryInternalPaneIndex);
      } else {
        delete contentSlotEl.dataset.splitHasPrimaryInternal;
        delete contentSlotEl.dataset.splitInternalPaneIndex;
      }
    } else {
      delete contentSlotEl.dataset.splitActive;
      delete contentSlotEl.dataset.splitHasPrimaryInternal;
      delete contentSlotEl.dataset.splitInternalPaneIndex;
      if (state.active_is_internal && ws) {
        primaryInternalTab = ws.tabs.find(t => t.id === state.active_tab_id) || {
          id: state.active_tab_id,
          url: state.active_url,
          title: state.active_title,
        };
      }
    }
    window.__chromanionSplitPrimaryInternalTabId = primaryInternalTab ? primaryInternalTab.id : null;
    window.__chromanionSplitPrimaryInternalPaneIndex = primaryInternalPaneIndex;

    // Internal page view routing
    const internalUrlLower = primaryInternalTab ? (primaryInternalTab.url || "").toLowerCase() : "";
    const hasPrimaryInternal = !!primaryInternalTab;
    const isSettingsPage = hasPrimaryInternal && (internalUrlLower.startsWith("chromanion://settings") || internalUrlLower.startsWith("chromanion://extensions"));
    const isBookmarksPage = hasPrimaryInternal && internalUrlLower.startsWith("chromanion://bookmarks");
    const isHistoryPage = hasPrimaryInternal && internalUrlLower.startsWith("chromanion://history");
    const isDownloadsPage = hasPrimaryInternal && internalUrlLower.startsWith("chromanion://downloads");
    const isPasswordsPage = hasPrimaryInternal && internalUrlLower.startsWith("chromanion://passwords");
    const isTasksPage = hasPrimaryInternal && internalUrlLower.startsWith("chromanion://tasks");
    const isAboutPage = hasPrimaryInternal && internalUrlLower.startsWith("chromanion://about");
    const isNewTabPage = hasPrimaryInternal && !isSettingsPage && !isBookmarksPage && !isHistoryPage && !isDownloadsPage && !isPasswordsPage && !isTasksPage && !isAboutPage;

    const newTabEl = document.getElementById("newtab-view");
    const settingsEl = document.getElementById("settings-view");
    const bookmarksEl = document.getElementById("bookmarks-view");
    const historyEl = document.getElementById("history-view");
    const downloadsEl = document.getElementById("downloads-view");
    const passwordsEl = document.getElementById("passwords-view");
    const tasksEl = document.getElementById("tasks-view");
    const aboutEl = document.getElementById("about-view");

    newTabEl.classList.toggle("visible", isNewTabPage);
    settingsEl.classList.toggle("visible", isSettingsPage);
    bookmarksEl.classList.toggle("visible", isBookmarksPage);
    historyEl.classList.toggle("visible", isHistoryPage);
    downloadsEl.classList.toggle("visible", isDownloadsPage);
    passwordsEl.classList.toggle("visible", isPasswordsPage);
    tasksEl.classList.toggle("visible", isTasksPage);
    aboutEl.classList.toggle("visible", isAboutPage);

    const nextViewKey = isNewTabPage ? "newtab"
      : isSettingsPage ? "settings"
      : isBookmarksPage ? "bookmarks"
      : isHistoryPage ? "history"
      : isDownloadsPage ? "downloads"
      : isPasswordsPage ? "passwords"
      : isTasksPage ? "tasks"
      : isAboutPage ? "about"
      : "external";
    if (lastActiveViewKey !== null && nextViewKey !== lastActiveViewKey) {
      if (isNewTabPage) pulseViewEnter(newTabEl);
      else if (isSettingsPage) pulseViewEnter(settingsEl);
      else if (isBookmarksPage) pulseViewEnter(bookmarksEl);
      else if (isHistoryPage) pulseViewEnter(historyEl);
      else if (isDownloadsPage) pulseViewEnter(downloadsEl);
      else if (isPasswordsPage) pulseViewEnter(passwordsEl);
      else if (isTasksPage) pulseViewEnter(tasksEl);
      else if (isAboutPage) pulseViewEnter(aboutEl);
    }
    lastActiveViewKey = nextViewKey;

    // Highlight active sidebar utility dock icon
    document.getElementById("sb-btn-bookmarks").classList.toggle("active", isBookmarksPage);
    document.getElementById("sb-btn-history").classList.toggle("active", isHistoryPage);
    document.getElementById("sb-btn-downloads").classList.toggle("active", isDownloadsPage);
    document.getElementById("sb-btn-passwords").classList.toggle("active", isPasswordsPage);
    document.getElementById("sb-btn-extensions").classList.toggle("active", isSettingsPage && settingsSection === "extensions");
    document.getElementById("sb-btn-settings").classList.toggle("active", isSettingsPage && settingsSection !== "extensions");

    renderDownloadsBadges();

    if (isNewTabPage) {
      if (ntPendingOpenDrawer && !state.is_private) {
        ntPendingOpenDrawer = false;
        ntDrawerOpen = true;
      }
      renderNewTabPlaces();
    } else {
      if (ntDrawerOpen) {
        ntDrawerOpen = false;
        newTabEl.classList.remove("nt-drawer-open");
      }
      stopNewTabClock();
    }
    if (isSettingsPage) {
      syncSettingsSectionFromUrl(internalUrlLower);
      renderSettingsPage();
    }
    if (isBookmarksPage) {
      renderBookmarksPage();
    } else {
      closeBmMenu();
    }
    if (isHistoryPage) {
      if (!historyPageActive) {
        historyPageActive = true;
        send({ cmd: "query_history", query: historySearchQuery, limit: 500 });
      }
      renderHistoryPage();
    } else {
      historyPageActive = false;
    }
    if (isDownloadsPage) renderDownloadsPage();
    if (isPasswordsPage) {
      syncPasswordsSectionFromUrl(internalUrlLower);
      renderPasswordsPageIfChanged();
    } else {
      pwLastRenderSig = "";
      if (revealedPasswords.size > 0) clearAllRevealedPasswords();
    }
    if (isTasksPage) {
      ensureTaskManagerActive();
      renderTaskManagerPage();
    } else {
      stopTaskManagerPolling();
    }
    if (isAboutPage) {
      syncAboutSectionFromUrl(internalUrlLower);
      renderAboutPage();
    } else {
      aboutLastRenderSig = "";
    }

    renderSplitView(ws, primaryInternalPaneIndex, secondaryInternalPanes);

    // Chrome Web Store install pill
    const storeBtn = document.getElementById("btn-store-install");
    const storeId = state.store_listing_id;
    const isInstalling = !!(storeId && (state.installing_store_ids || []).includes(storeId));
    const alreadyInstalled = !!(storeId && (state.extensions || []).some(e => e.key === storeId));
    storeBtn.classList.toggle("visible", !!storeId);
    storeBtn.classList.toggle("installing", isInstalling);
    storeBtn.classList.toggle("installed", !isInstalling && alreadyInstalled);
    storeBtn.disabled = isInstalling;
    if (isInstalling) {
      storeBtn.textContent = "Installation…";
      storeBtn.title = "Installation de l'extension en cours…";
    } else if (alreadyInstalled) {
      storeBtn.textContent = "Installée";
      storeBtn.title = "Extension installée dans Chromanion — cliquer pour gérer les extensions";
    } else {
      storeBtn.textContent = "Ajouter à Chromanion";
      storeBtn.title = "Installer cette extension directement dans Chromanion";
    }

    renderBookmarksBar();
    renderExtensionStrip();
    renderSidePanelShell();
    renderDevToolsShell();
    renderWorkspaceRail();
    renderInlineWorkspaces();
    renderTabs(ws);
    if (omniboxOpen) positionOmniboxDropdown();
    if (activeModal) {
      const isFormModal = activeModal.type === "ws_create"
        || activeModal.type === "ws_edit"
        || activeModal.type === "nt_tile_add"
        || activeModal.type === "nt_tile_edit"
        || activeModal.type === "pw_editor"
        || activeModal.type === "af_editor"
        || activeModal.type === "save_password"
        || (activeModal.type === "browser_pw_import" && activeModal.customOpen);
      const modalCard = document.getElementById("modal-card");
      const activeEl = document.activeElement;
      const typingInModal = activeEl && modalCard.contains(activeEl) && (activeEl.tagName === "INPUT" || activeEl.tagName === "TEXTAREA");
      if (!isFormModal && !typingInModal) renderModal();
    }
  }

  /* ================= BOOKMARKS BAR ================= */
  function renderBookmarksBar() {
    const bar = document.getElementById("bookmarks-bar");
    if (!bar || !state) return;
    const all = state.bookmarks || [];
    const barItems = all.filter(b => (b.folder || "Barre de favoris") === "Barre de favoris");
    const shown = barItems.length > 0 ? barItems : all.slice(0, 12);
    const sig = shown.map(b => `${b.id}|${b.title}|${b.url}|${lookupSiteFavicon(b.url) || ""}`).join("\n");
    if (sig === lastBookmarksBarSig && bar.childElementCount > 0) return;
    lastBookmarksBarSig = sig;
    bar.innerHTML = "";

    if (shown.length === 0) {
      const empty = document.createElement("span");
      empty.className = "bm-bar-empty";
      empty.textContent = "Aucun favori — appuyez sur Ctrl+D pour enregistrer une page";
      bar.appendChild(empty);
    } else {
      shown.forEach(bm => {
        const btn = document.createElement("button");
        btn.className = "bm-bar-item";
        btn.title = `${bm.title}\n${bm.url}\nCtrl+clic : onglet en veille`;
        const lt = document.createElement("span");
        lt.className = "bm-bar-letter";
        applyFaviconToBadge(lt, lookupSiteFavicon(bm.url), urlHostLetter(bm.url, bm.title));
        const tt = document.createElement("span");
        tt.className = "bm-bar-item-title";
        tt.textContent = bm.title;
        btn.append(lt, tt);
        btn.addEventListener("mousedown", (e) => {
          if (e.button === 1) e.preventDefault();
        });
        btn.addEventListener("click", (e) => {
          openUrlWithDisposition(bm.url, linkDispositionFromEvent(e));
        });
        btn.addEventListener("auxclick", (e) => {
          if (e.button === 1) {
            e.preventDefault();
            openUrlWithDisposition(bm.url, linkDispositionFromEvent(e));
          }
        });
        btn.addEventListener("contextmenu", (e) => {
          e.preventDefault();
          openModal({
            type: "bookmark_edit",
            id: bm.id,
            draftTitle: bm.title,
            draftUrl: bm.url,
            draftFolder: bm.folder || "Barre de favoris",
          });
        });
        bar.appendChild(btn);
      });
    }

    const spacer = document.createElement("span");
    spacer.className = "bm-bar-spacer";
    bar.appendChild(spacer);

    const allBtn = document.createElement("button");
    allBtn.className = "bm-bar-item";
    allBtn.innerHTML = `${iconSvg("star", "icon-xs")}<span>Gérer</span>`;
    allBtn.title = "Ouvrir les favoris (Ctrl+Shift+O)";
    allBtn.addEventListener("click", () => send({ cmd: "open_bookmarks" }));
    bar.appendChild(allBtn);
  }

