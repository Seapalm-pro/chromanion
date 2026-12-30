  /* ================= OMNIBOX AUTOCOMPLETE ================= */
  const INTERNAL_AC_PAGES = [
    { url: "chromanion://settings", title: "Paramètres Chromanion" },
    { url: "chromanion://settings#resources", title: "Paramètres · Ressources & Mémoire" },
    { url: "chromanion://settings#appearance", title: "Paramètres · Apparence & Nouvel onglet" },
    { url: "chromanion://settings#startup", title: "Paramètres · Navigation & Démarrage" },
    { url: "chromanion://settings#privacy", title: "Paramètres · Confidentialité & Moteur" },
    { url: "chromanion://settings#shortcuts", title: "Paramètres · Raccourcis clavier" },
    { url: "chromanion://settings#import", title: "Paramètres · Importer depuis un navigateur" },
    { url: "chromanion://extensions", title: "Extensions Chromanion" },
    { url: "chromanion://bookmarks", title: "Favoris" },
    { url: "chromanion://history", title: "Historique de navigation" },
    { url: "chromanion://downloads", title: "Téléchargements" },
    { url: "chromanion://passwords", title: "Mots de passe & Saisie automatique" },
    { url: "chromanion://passwords#autofill", title: "Saisie automatique · Profils & Adresses" },
    { url: "chromanion://tasks", title: "Gestionnaire de tâches (Shift+Esc)" },
    { url: "chromanion://about", title: "À propos de Chromanion (version, date de compilation)" },
    { url: "chromanion://newtab", title: "Nouvel onglet" },
  ];

  function normalizeCleanUrlForMatch(u) {
    return String(u || "")
      .trim()
      .toLowerCase()
      .replace(/^https?:\/\//, "")
      .replace(/^www\./, "")
      .replace(/\/+$/, "");
  }

  function computeInlineCompletion(typed, suggestion) {
    if (!typed || acActiveKeyword || typed.trimStart().startsWith("@") || /\s/.test(typed) || acLastInputWasDelete || acUserNavigated) return null;
    if (!suggestion || suggestion.is_fallback || suggestion.kind === "search_suggestion" || suggestion.kind === "site_keyword" || !suggestion.url) return null;
    const rawUrl = String(suggestion.url);
    const typedLower = typed.toLowerCase();
    const candidates = [];
    if (/^https?:\/\//i.test(typedLower)) {
      candidates.push(rawUrl.replace(/\/$/, ""));
    } else if (/^www\./i.test(typedLower)) {
      candidates.push(rawUrl.replace(/^https?:\/\//i, "").replace(/\/$/, ""));
    } else if (/^chromanion:\/\//i.test(typedLower)) {
      candidates.push(rawUrl);
    } else {
      const noScheme = rawUrl.replace(/^https?:\/\//i, "").replace(/\/$/, "");
      candidates.push(noScheme.replace(/^www\./i, ""));
      candidates.push(noScheme);
    }
    for (const cand of candidates) {
      if (cand.toLowerCase().startsWith(typedLower) && cand.length > typed.length) {
        return typed + cand.slice(typed.length);
      }
    }
    return null;
  }

  function applyInlineCompletionIfEligible() {
    const omnibox = document.getElementById("omnibox-input");
    if (!omnibox || document.activeElement !== omnibox) return;
    if (acLastInputWasDelete || acUserNavigated || !acRawInput) {
      acInlineActive = false;
      return;
    }
    if (omnibox.selectionStart !== omnibox.value.length || omnibox.selectionEnd !== omnibox.value.length) {
      return;
    }
    const items = buildDisplayedSuggestions();
    if (items.length === 0 || acSelectedIdx !== 0) {
      acInlineActive = false;
      return;
    }
    const completed = computeInlineCompletion(acRawInput, items[0]);
    if (completed && omnibox.value === acRawInput) {
      omnibox.value = completed;
      omnibox.setSelectionRange(acRawInput.length, completed.length);
      acInlineActive = true;
    } else {
      acInlineActive = false;
    }
  }

  function positionOmniboxDropdown() {
    const form = document.getElementById("omnibox-form");
    const dd = document.getElementById("omnibox-dropdown");
    if (!form || !dd) return;
    const rect = form.getBoundingClientRect();
    const width = Math.max(340, rect.width);
    const maxLeft = Math.max(8, window.innerWidth - width - 8);
    dd.style.left = `${Math.min(maxLeft, Math.max(8, rect.left))}px`;
    dd.style.top = `${rect.bottom + 6}px`;
    dd.style.width = `${width}px`;
  }

  function syncOverlayForOmnibox() {
    const scrim = document.getElementById("omnibox-scrim");
    const needOverlay = !!activeModal || (omniboxOpen && state && !state.active_is_internal);
    if (scrim) {
      const showScrim = omniboxOpen && !activeModal && state && !state.active_is_internal;
      scrim.classList.toggle("visible", !!showScrim);
      if (showScrim) {
        document.getElementById("scrim-title").textContent = state.active_title || "";
        document.getElementById("scrim-url").textContent = state.active_url || "";
      }
    }
    send({ cmd: "set_overlay_open", open: !!needOverlay });
  }

  function getConfiguredSearchKeywords() {
    if (state && state.settings && Array.isArray(state.settings.search_keywords)) {
      return state.settings.search_keywords;
    }
    return [];
  }

  function siteHomeUrlFromTemplate(tpl) {
    try {
      const u = new URL(String(tpl || "").replace(/\{\}/g, "test"));
      return `${u.origin}/`;
    } catch (_) {
      return "";
    }
  }

  function syncOmniboxKeywordChip() {
    const chip = document.getElementById("omnibox-keyword-chip");
    const tagEl = document.getElementById("omnibox-keyword-chip-tag");
    const nameEl = document.getElementById("omnibox-keyword-chip-name");
    const omnibox = document.getElementById("omnibox-input");
    if (!chip || !tagEl || !nameEl || !omnibox) return;
    if (acActiveKeyword) {
      tagEl.textContent = acActiveKeyword.keyword;
      nameEl.textContent = acActiveKeyword.name;
      chip.hidden = false;
      omnibox.placeholder = `Rechercher sur ${acActiveKeyword.name}…`;
    } else {
      chip.hidden = true;
      omnibox.placeholder = "Rechercher ou saisir une adresse…";
    }
  }

  function setActiveSiteKeyword(kwObj) {
    if (!kwObj) {
      acActiveKeyword = null;
    } else {
      acActiveKeyword = {
        keyword: kwObj.keyword,
        name: kwObj.name || kwObj.keyword,
        url_template: kwObj.url_template || "",
        home_url: kwObj.home_url || siteHomeUrlFromTemplate(kwObj.url_template),
        has_suggest: !!(kwObj.has_suggest || kwObj.suggest_url),
      };
    }
    syncOmniboxKeywordChip();
  }

  function composeAutocompleteQuery(rawVal) {
    const text = String(rawVal || "");
    if (acActiveKeyword) {
      return `${acActiveKeyword.keyword} ${text}`;
    }
    return text;
  }

  function tryActivateKeywordFromRawInput(rawVal) {
    if (acActiveKeyword) return null;
    const str = String(rawVal || "");
    const m = str.match(/^\s*(@[a-zA-Z0-9_-]{1,20})\s+(.*)$/);
    if (!m) return null;
    const token = m[1].toLowerCase();
    const rest = m[2] || "";
    const match = getConfiguredSearchKeywords().find(
      k => String(k.keyword || "").toLowerCase() === token
    );
    if (!match) return null;
    setActiveSiteKeyword(match);
    return rest;
  }

  function activateSiteKeywordChip(kwObj, initialQuery = "") {
    const omnibox = document.getElementById("omnibox-input");
    setActiveSiteKeyword(kwObj);
    acLiveSuggestions = [];
    acKeywordHints = [];
    acSuggestions = [];
    acUserNavigated = false;
    acInlineActive = false;
    if (omnibox) {
      omnibox.value = initialQuery;
      omnibox.focus();
      omnibox.setSelectionRange(initialQuery.length, initialQuery.length);
    }
    openOmniboxDropdown(initialQuery, true);
  }

  function formatSearchSuggestionTitle(suggestionText, typedTerm) {
    const text = String(suggestionText || "");
    const typed = String(typedTerm || "").trim();
    if (typed && text.toLowerCase().startsWith(typed.toLowerCase()) && text.length > typed.length) {
      const prefix = text.slice(0, typed.length);
      const rest = text.slice(typed.length);
      return `${escapeHtml(prefix)}<span class="ac-suggest-rest">${escapeHtml(rest)}</span>`;
    }
    return highlightMatch(text, typed);
  }

  function openOmniboxDropdown(query, fromTyping = false) {
    if (activeModal) return;
    clearTimeout(omniboxCloseTimer);
    omniboxCloseTimer = null;
    const wasOpen = omniboxOpen;
    omniboxOpen = true;
    acRawInput = query;
    const fullQuery = composeAutocompleteQuery(query);
    if (fromTyping) {
      acUserNavigated = false;
      // Optimistically prune stale suggestions so fast Enter never triggers an unrelated previous match
      const tokens = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
      if (tokens.length > 0 && acSuggestions.length > 0) {
        acSuggestions = acSuggestions.filter(s => {
          const hay = `${s.title || ""} ${s.url || ""}`.toLowerCase();
          return tokens.every(t => hay.includes(t));
        });
      }
      if (tokens.length === 0) {
        acLiveSuggestions = [];
        acLivePending = false;
      } else if (acLiveSuggestions.length > 0) {
        const lowerQ = query.trim().toLowerCase();
        acLiveSuggestions = acLiveSuggestions.filter(s =>
          String(s.query || "").toLowerCase().includes(lowerQ)
        );
      }
      acSelectedIdx = (query.trim().length > 0 || acActiveKeyword) ? 0 : -1;
    }
    positionOmniboxDropdown();
    document.getElementById("omnibox-dropdown-backdrop").classList.add("open");
    document.getElementById("omnibox-dropdown").classList.add("open");
    if (!wasOpen) {
      syncOverlayForOmnibox();
    }
    acLastQuery = fullQuery;
    send({ cmd: "query_autocomplete", query: fullQuery });
    renderAutocompleteDropdown();
  }

  function closeOmniboxDropdown(restoreValue = false, immediate = false) {
    if (!omniboxOpen && !acActiveKeyword) return;
    omniboxOpen = false;
    acSelectedIdx = -1;
    acUserNavigated = false;
    acInlineActive = false;
    acLiveSuggestions = [];
    acKeywordHints = [];
    acLivePending = false;
    setActiveSiteKeyword(null);
    document.getElementById("omnibox-dropdown-backdrop").classList.remove("open");
    document.getElementById("omnibox-dropdown").classList.remove("open");
    document.getElementById("omnibox-scrim").classList.remove("visible");
    if (restoreValue && state) {
      const omnibox = document.getElementById("omnibox-input");
      const isNewTab = !state.active_url || state.active_url === "chromanion://newtab" || state.active_url === "about:blank";
      const showFull = !!(state.settings && state.settings.show_full_url);
      omnibox.value = isNewTab ? "" : (showFull ? (state.active_url || "") : cleanDisplayUrl(state.active_url || ""));
    }
    clearTimeout(omniboxCloseTimer);
    if (immediate || prefersReducedMotion() || (state && state.active_is_internal)) {
      syncOverlayForOmnibox();
    } else {
      omniboxCloseTimer = setTimeout(() => {
        omniboxCloseTimer = null;
        if (!omniboxOpen && !activeModal) {
          syncOverlayForOmnibox();
        }
      }, 135);
    }
  }

  function buildDisplayedSuggestions() {
    const trimmed = acRawInput.trim();
    const engineLabel = acSearchEngineName || "Moteur de recherche";

    // Mode 1: Active site-search keyword chip (e.g. @yt, @gh, @w)
    if (acActiveKeyword) {
      const kw = acActiveKeyword;
      const items = [];
      if (trimmed) {
        items.push({
          kind: "search",
          url: `${kw.keyword} ${trimmed}`,
          query: trimmed,
          title: `Rechercher « ${trimmed} » sur ${kw.name}`,
          subtitle: `Recherche ${kw.name} (${kw.keyword})`,
          engine_name: kw.name,
          keyword: kw.keyword,
          is_fallback: true,
        });
      } else {
        items.push({
          kind: "direct_url",
          url: kw.home_url || kw.keyword,
          title: `Ouvrir ${kw.name}`,
          subtitle: `Saisissez votre recherche sur ${kw.name}…`,
          engine_name: kw.name,
          keyword: kw.keyword,
          is_fallback: true,
        });
      }

      const lowerTerm = trimmed.toLowerCase();
      (acLiveSuggestions || []).forEach(s => {
        const q = String(s.query || "").trim();
        if (!q || q.toLowerCase() === lowerTerm) return;
        items.push({
          kind: "search_suggestion",
          url: s.url,
          query: q,
          title: q,
          engine_name: s.engine_name || kw.name,
          keyword: kw.keyword,
          is_fallback: false,
        });
      });

      (acSuggestions || []).slice(0, 3).forEach(s => items.push(s));
      return items;
    }

    // Mode 2: Typing "@" or "@prefix" (no whitespace yet) — instant site keyword discovery
    if (trimmed.startsWith("@") && !/\s/.test(trimmed)) {
      const lower = trimmed.toLowerCase();
      const bare = lower.slice(1);
      const source = (acKeywordHints && acKeywordHints.length > 0)
        ? acKeywordHints
        : getConfiguredSearchKeywords().filter(kw => {
            const k = String(kw.keyword || "").toLowerCase();
            if (!bare) return true;
            return k.startsWith(lower) || String(kw.name || "").toLowerCase().includes(bare);
          });

      if (source.length > 0) {
        return source.map(kw => ({
          kind: "site_keyword",
          keyword: kw.keyword,
          name: kw.name,
          url_template: kw.url_template,
          home_url: kw.home_url || siteHomeUrlFromTemplate(kw.url_template),
          has_suggest: !!(kw.has_suggest || kw.suggest_url),
          url: kw.home_url || siteHomeUrlFromTemplate(kw.url_template),
          title: `Rechercher sur ${kw.name}`,
          is_fallback: false,
        }));
      }
    }

    const list = (acSuggestions || []).slice();
    if (!trimmed) return list;

    // Match internal chromanion:// pages when typing chromanion:
    if (/^chromanion:/i.test(trimmed)) {
      const lower = trimmed.toLowerCase();
      INTERNAL_AC_PAGES.forEach(p => {
        if (p.url.toLowerCase().includes(lower) && !list.some(x => x.url === p.url)) {
          list.unshift({ kind: "direct_url", url: p.url, title: p.title, is_fallback: false });
        }
      });
    }

    const isUrl = looksLikeUrl(trimmed);
    const fallback = {
      kind: isUrl ? "direct_url" : "search",
      url: trimmed,
      query: trimmed,
      title: isUrl ? `Aller à ${trimmed}` : `Rechercher « ${trimmed} »`,
      subtitle: isUrl ? "Navigation directe" : `Recherche ${engineLabel}`,
      engine_name: engineLabel,
      is_fallback: true,
    };

    if (isUrl) {
      if (list.length === 0) {
        return [fallback];
      }
      const typedClean = normalizeCleanUrlForMatch(trimmed);
      const topClean = normalizeCleanUrlForMatch(list[0].url);
      // If user explicitly typed a complete domain (e.g. github.com) and top match is a deep subpath
      // or an unrelated URL, keep direct navigation to their exact URL first.
      const topIsSubpathOfTypedRoot = !typedClean.includes("/") && topClean.startsWith(typedClean + "/");
      const topUnrelated = !topClean.startsWith(typedClean);
      if (topClean === typedClean) {
        return list;
      }
      if (topIsSubpathOfTypedRoot || topUnrelated) {
        return [fallback, ...list];
      }
      return [...list, fallback];
    }

    // Standard search query: keep local matches first, then exact query row, then live suggestions
    const liveItems = (acLiveSuggestions || [])
      .filter(s => {
        const q = String(s.query || "").trim();
        return q && q.toLowerCase() !== trimmed.toLowerCase();
      })
      .map(s => ({
        kind: "search_suggestion",
        url: s.url,
        query: String(s.query).trim(),
        title: String(s.query).trim(),
        engine_name: s.engine_name || engineLabel,
        keyword: s.keyword || null,
        is_fallback: false,
      }));

    const localCap = liveItems.length > 0 ? 5 : 8;
    const out = list.slice(0, localCap);
    out.push(fallback);
    liveItems.slice(0, 6).forEach(s => out.push(s));
    return out;
  }

  function activateSuggestion(item, disposition = "current") {
    if (!item) return;
    if (item.kind === "site_keyword") {
      activateSiteKeywordChip(item, "");
      return;
    }
    if (typeof disposition === "boolean") {
      disposition = disposition ? "background_tab" : "current";
    }
    const omnibox = document.getElementById("omnibox-input");
    omnibox.blur();
    closeOmniboxDropdown(false, true);
    const openTabId = item.kind === "open_tab" ? item.tab_id : null;
    openUrlWithDisposition(item.url, disposition, openTabId);
  }

  function previewSelectedSuggestionInOmnibox(items) {
    const omnibox = document.getElementById("omnibox-input");
    if (!omnibox || document.activeElement !== omnibox) return;
    acInlineActive = false;
    if (acSelectedIdx < 0 || acSelectedIdx >= items.length) {
      omnibox.value = acRawInput;
      return;
    }
    const item = items[acSelectedIdx];
    if (item.is_fallback) {
      omnibox.value = acRawInput;
    } else if (item.kind === "search_suggestion") {
      omnibox.value = item.query || item.title || acRawInput;
    } else if (item.kind === "site_keyword") {
      omnibox.value = `${item.keyword} `;
    } else {
      omnibox.value = cleanDisplayUrl(item.url);
    }
    const len = omnibox.value.length;
    omnibox.setSelectionRange(len, len);
  }

  function renderAutocompleteDropdown() {
    const dd = document.getElementById("omnibox-dropdown");
    if (!omniboxOpen || !dd) return;
    positionOmniboxDropdown();
    dd.innerHTML = "";

    const items = buildDisplayedSuggestions();
    if (items.length === 0) {
      const empty = document.createElement("div");
      empty.style.cssText = "padding:14px 12px;font-size:12px;color:var(--text-faint);text-align:center;";
      empty.textContent = "Saisissez une adresse, une recherche ou @yt / @gh / @w…";
      dd.appendChild(empty);
      return;
    }

    if (acSelectedIdx >= items.length) {
      acSelectedIdx = (acRawInput.trim() || acActiveKeyword) ? 0 : -1;
    } else if (acSelectedIdx < 0 && !acUserNavigated && (acRawInput.trim().length > 0 || acActiveKeyword)) {
      acSelectedIdx = 0;
    }

    items.forEach((item, idx) => {
      const row = document.createElement("div");
      row.className = "ac-item" + (idx === acSelectedIdx ? " selected" : "");
      row.setAttribute("role", "option");
      row.setAttribute("aria-selected", idx === acSelectedIdx ? "true" : "false");

      const icon = document.createElement("span");
      icon.className = `ac-icon ${item.kind}`;
      const iconFb = document.createElement("span");
      iconFb.className = "badge-fallback";
      if (item.kind === "bookmark") iconFb.innerHTML = iconSvg("starFilled", "icon-xs");
      else if (item.kind === "open_tab") iconFb.innerHTML = iconSvg("arrowUpRight", "icon-xs");
      else if (item.kind === "history") iconFb.innerHTML = iconSvg("clock", "icon-xs");
      else if (item.kind === "direct_url") iconFb.innerHTML = iconSvg("globe", "icon-xs");
      else if (item.kind === "site_keyword") iconFb.textContent = "@";
      else iconFb.innerHTML = iconSvg("search", "icon-xs");
      icon.appendChild(iconFb);
      if (!item.is_fallback && item.kind !== "search_suggestion" && item.url) {
        const favKey = lookupSiteFavicon(item.url, acSiteFavicons);
        if (favKey) {
          const img = document.createElement("img");
          img.className = "favicon-img";
          img.src = `/favicon/${encodeURIComponent(favKey)}`;
          img.alt = "";
          img.decoding = "async";
          img.draggable = false;
          img.addEventListener("error", () => {
            img.remove();
            icon.classList.remove("has-favicon");
          });
          icon.classList.add("has-favicon");
          icon.appendChild(img);
        }
      }

      const main = document.createElement("div");
      main.className = "ac-main";

      const title = document.createElement("div");
      title.className = "ac-title";
      if (item.is_fallback) {
        title.textContent = item.title;
      } else if (item.kind === "search_suggestion") {
        title.innerHTML = formatSearchSuggestionTitle(item.title, acRawInput);
      } else if (item.kind === "site_keyword") {
        title.textContent = item.title;
      } else {
        title.innerHTML = highlightMatch(item.title || cleanDisplayUrl(item.url), acRawInput);
      }

      const urlEl = document.createElement("div");
      urlEl.className = "ac-url";
      if (item.is_fallback) {
        urlEl.textContent = item.subtitle || (item.kind === "direct_url" ? "Navigation directe" : `Recherche ${acSearchEngineName || "web"}`);
      } else if (item.kind === "search_suggestion") {
        urlEl.textContent = `Suggestion · ${item.engine_name || acSearchEngineName || "Recherche"}`;
      } else if (item.kind === "site_keyword") {
        const hostLabel = cleanDisplayUrl(item.home_url || "");
        urlEl.textContent = `${hostLabel} · Tab ou Espace pour rechercher`;
      } else {
        urlEl.innerHTML = highlightMatch(cleanDisplayUrl(item.url), acRawInput);
      }

      main.append(title, urlEl);
      row.append(icon, main);

      if (item.kind === "open_tab") {
        const pill = document.createElement("span");
        pill.className = "ac-pill accent";
        pill.textContent = "Onglet ouvert";
        row.appendChild(pill);
      } else if (item.kind === "site_keyword") {
        const pill = document.createElement("span");
        pill.className = "ac-pill accent mono";
        pill.textContent = item.keyword;
        row.appendChild(pill);
      } else if (item.kind === "search_suggestion") {
        const pill = document.createElement("span");
        pill.className = "ac-pill";
        pill.textContent = item.keyword ? item.engine_name : (item.engine_name || acSearchEngineName || "Recherche");
        row.appendChild(pill);
      } else if (item.kind === "bookmark") {
        const pill = document.createElement("span");
        pill.className = "ac-pill";
        pill.textContent = item.folder || "Favori";
        row.appendChild(pill);
      } else if (item.kind === "history" && item.visit_count > 1) {
        const pill = document.createElement("span");
        pill.className = "ac-pill num";
        pill.textContent = `${item.visit_count}×`;
        row.appendChild(pill);
      }

      const enterHint = document.createElement("span");
      enterHint.className = "ac-enter-kbd";
      enterHint.textContent = item.kind === "site_keyword" ? "Tab" : "↵";
      enterHint.title = item.kind === "site_keyword"
        ? "Activer la recherche sur ce site"
        : "Appuyer sur Entrée pour ouvrir";
      row.appendChild(enterHint);

      row.addEventListener("mousedown", (e) => e.preventDefault());
      row.addEventListener("mouseenter", () => {
        acSelectedIdx = idx;
        dd.querySelectorAll(".ac-item").forEach((el, i) => {
          el.classList.toggle("selected", i === idx);
          el.setAttribute("aria-selected", i === idx ? "true" : "false");
        });
      });
      row.addEventListener("click", (e) => activateSuggestion(item, linkDispositionFromEvent(e)));
      row.addEventListener("auxclick", (e) => {
        if (e.button === 1) {
          e.preventDefault();
          activateSuggestion(item, linkDispositionFromEvent(e));
        }
      });

      dd.appendChild(row);
    });

    const foot = document.createElement("div");
    foot.className = "ac-footer";
    const rightHint = acLivePending
      ? "Suggestions en direct…"
      : "Ctrl+clic : en veille";
    foot.innerHTML = `<span>↑↓ naviguer · Tab compléter · @ raccourcis site · Alt+Entrée nouvel onglet</span><span>${rightHint}</span>`;
    dd.appendChild(foot);
  }

  function syncBrandMenuButtons() {
    const isOpen = !!(state && state.app_menu_open);
    document.querySelectorAll(".brand-menu-btn").forEach(btn => {
      btn.classList.toggle("menu-open", isOpen);
      btn.setAttribute("aria-expanded", isOpen ? "true" : "false");
    });
  }

  function syncWindowControls() {
    if (!state) return;
    const isMax = !!state.is_maximized;
    const isFs = !!state.is_fullscreen;
    const isFocused = state.is_focused !== false;
    const html = document.documentElement;
    html.dataset.maximized = isMax ? "true" : "false";
    html.dataset.fullscreen = isFs ? "true" : "false";
    html.dataset.windowFocused = isFocused ? "true" : "false";
    const maxGlyph = isMax
      ? '<svg viewBox="0 0 10 10"><rect x="1.5" y="3" width="5.5" height="5.5" rx="0.5"/><path d="M3 3V2a.5.5 0 0 1 .5-.5H8a.5.5 0 0 1 .5.5v4.5a.5.5 0 0 1-.5.5H7"/></svg>'
      : '<svg viewBox="0 0 10 10"><rect x="1.5" y="1.5" width="7" height="7" rx="0.6"/></svg>';
    const maxLabel = isMax ? "Restaurer" : "Agrandir";
    document.querySelectorAll('.win-btn[data-win-action="maximize"]').forEach(btn => {
      if (btn.dataset.maxState !== (isMax ? "1" : "0")) {
        btn.dataset.maxState = isMax ? "1" : "0";
        btn.innerHTML = maxGlyph;
        btn.title = maxLabel;
        btn.setAttribute("aria-label", maxLabel);
      }
    });
  }

