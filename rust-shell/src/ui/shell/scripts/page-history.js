  /* ================= HISTORY PAGE ================= */
  function formatTimeHHMM(ms) {
    if (!ms) return "";
    return new Date(ms).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
  }

  function dateGroupLabel(ms) {
    const now = new Date();
    const startToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
    const startYesterday = startToday - 86400000;
    const startWeek = startToday - 6 * 86400000;
    if (ms >= startToday) return "Aujourd'hui";
    if (ms >= startYesterday) return "Hier";
    if (ms >= startWeek) return "Cette semaine";
    return new Date(ms).toLocaleDateString("fr-FR", { month: "long", year: "numeric" });
  }

  function renderHistoryPage() {
    if (!state) return;
    const nav = document.getElementById("history-nav");
    const container = document.getElementById("history-container");

    const activeEl = document.activeElement;
    const keepSearchFocus = activeEl && activeEl.id === "hist-search-input";

    nav.innerHTML = "";
    const brand = document.createElement("div");
    brand.className = "page-nav-head";
    brand.innerHTML = `${iconSvg("clock")}<span>Historique</span>`;
    nav.appendChild(brand);

    [
      { id: "all", label: "Tout l'historique" },
      { id: "today", label: "Aujourd'hui" },
      { id: "week", label: "7 derniers jours" },
    ].forEach(f => {
      const b = document.createElement("button");
      b.className = "page-nav-item" + (historyRangeFilter === f.id ? " active" : "");
      b.innerHTML = `${iconSvg("clock", "icon-sm")}<span>${f.label}</span>`;
      b.addEventListener("click", () => {
        if (historyRangeFilter !== f.id) {
          historyRangeFilter = f.id;
          renderHistoryPage();
          pulseSectionEnter(document.getElementById("history-container"));
        }
      });
      nav.appendChild(b);
    });

    const footer = document.createElement("div");
    footer.className = "page-nav-footer";
    const clrLbl = document.createElement("div");
    clrLbl.className = "page-nav-section-lbl";
    clrLbl.style.paddingTop = "2px";
    clrLbl.textContent = "Effacer";
    footer.appendChild(clrLbl);

    [
      { range: "last_hour", label: "Dernière heure", danger: false },
      { range: "last24_hours", label: "Dernières 24 h", danger: false },
      { range: "last7_days", label: "7 derniers jours", danger: false },
      { range: "all", label: "Tout effacer", danger: true },
    ].forEach(c => {
      const b = document.createElement("button");
      b.className = "ws-action-row" + (c.danger ? " danger" : "");
      b.innerHTML = `${iconSvg("trash", "icon-xs")}<span>${c.label}</span>`;
      b.addEventListener("click", () => send({ cmd: "clear_history", range: c.range }));
      footer.appendChild(b);
    });
    nav.appendChild(footer);

    if (!keepSearchFocus) {
      container.innerHTML = "";
      const head = document.createElement("div");
      head.className = "page-header";
      head.innerHTML = `
        <h1 class="page-title">Historique</h1>
        <p class="page-sub num" id="hist-subtitle">${state.history_count || 0} page(s) enregistrée(s) localement.</p>
      `;
      container.appendChild(head);

      const searchBar = document.createElement("div");
      searchBar.className = "places-search-bar";
      searchBar.innerHTML = iconSvg("search", "icon-sm");
      searchBar.querySelector("svg").style.color = "var(--text-faint)";
      const searchInput = document.createElement("input");
      searchInput.id = "hist-search-input";
      searchInput.type = "text";
      searchInput.placeholder = "Rechercher par titre ou adresse…";
      searchInput.value = historySearchQuery;
      searchInput.addEventListener("input", () => {
        historySearchQuery = searchInput.value;
        clearTimeout(historyQueryTimer);
        historyQueryTimer = setTimeout(() => {
          send({ cmd: "query_history", query: historySearchQuery, limit: 500 });
        }, 70);
      });
      searchBar.appendChild(searchInput);
      container.appendChild(searchBar);

      const listSlot = document.createElement("div");
      listSlot.id = "hist-list-slot";
      listSlot.style.cssText = "display:flex;flex-direction:column;gap:16px;";
      container.appendChild(listSlot);
    } else {
      const sub = document.getElementById("hist-subtitle");
      if (sub) sub.textContent = `${state.history_count || 0} page(s) enregistrée(s) localement.`;
    }

    renderHistoryListOnly();
  }

  function renderHistoryListOnly() {
    const slot = document.getElementById("hist-list-slot");
    if (!slot || !state) return;
    slot.innerHTML = "";

    const now = Date.now();
    const startToday = new Date(new Date().getFullYear(), new Date().getMonth(), new Date().getDate()).getTime();
    const weekCutoff = now - 7 * 86400000;
    const bmUrlSet = new Set((state.bookmarks || []).map(b => b.url.trim().replace(/\/$/, "").toLowerCase()));

    const items = (historyData.items || []).filter(h => {
      if (historyRangeFilter === "today") return h.last_visited_ms >= startToday;
      if (historyRangeFilter === "week") return h.last_visited_ms >= weekCutoff;
      return true;
    });

    if (items.length === 0) {
      const panel = document.createElement("div");
      panel.className = "pref-group";
      panel.innerHTML = `
        <div class="empty-state">
          ${iconSvg("clock")}
          <div>${historySearchQuery.trim() ? "Aucun résultat" : "Historique vide"}</div>
          <div class="empty-state-sub">${historySearchQuery.trim() ? "Aucune visite ne correspond à cette recherche." : "Vos pages visitées apparaîtront ici."}</div>
        </div>
      `;
      slot.appendChild(panel);
      return;
    }

    const groups = new Map();
    items.forEach(item => {
      const lbl = dateGroupLabel(item.last_visited_ms);
      if (!groups.has(lbl)) groups.set(lbl, []);
      groups.get(lbl).push(item);
    });

    groups.forEach((groupItems, groupLabel) => {
      const section = document.createElement("div");
      const heading = document.createElement("div");
      heading.className = "places-group-title num";
      heading.textContent = `${groupLabel} · ${groupItems.length}`;
      section.appendChild(heading);

      const panel = document.createElement("div");
      panel.className = "pref-group";

      groupItems.forEach(item => {
        const row = document.createElement("div");
        row.className = "item-row clickable";
        row.addEventListener("mousedown", (e) => {
          if (e.button === 1 && !e.target.closest("button")) e.preventDefault();
        });
        row.addEventListener("click", (e) => {
          if (e.target.closest("button")) return;
          openUrlWithDisposition(item.url, linkDispositionFromEvent(e));
        });
        row.addEventListener("auxclick", (e) => {
          if (e.button === 1 && !e.target.closest("button")) {
            e.preventDefault();
            openUrlWithDisposition(item.url, linkDispositionFromEvent(e));
          }
        });

        const time = document.createElement("span");
        time.className = "places-time";
        time.textContent = formatTimeHHMM(item.last_visited_ms);

        const badge = document.createElement("span");
        badge.className = "places-badge";
        applyFaviconToBadge(
          badge,
          lookupSiteFavicon(item.url, historyData.site_favicons),
          urlHostLetter(item.url, item.title)
        );

        const info = document.createElement("div");
        info.className = "item-main";
        const t = document.createElement("div");
        t.className = "item-title";
        t.innerHTML = highlightMatch(item.title || cleanDisplayUrl(item.url), historySearchQuery);
        const u = document.createElement("div");
        u.className = "item-meta";
        u.innerHTML = highlightMatch(cleanDisplayUrl(item.url), historySearchQuery);
        info.append(t, u);

        row.append(time, badge, info);
        if (item.visit_count > 1) {
          const vc = document.createElement("span");
          vc.className = "ac-pill num";
          vc.textContent = `${item.visit_count}×`;
          row.appendChild(vc);
        }

        const acts = document.createElement("div");
        acts.className = "item-actions";

        const isBm = bmUrlSet.has(item.url.trim().replace(/\/$/, "").toLowerCase());
        const star = document.createElement("button");
        star.className = "icon-btn";
        star.innerHTML = iconSvg(isBm ? "starFilled" : "star", "icon-sm");
        if (isBm) star.style.color = "var(--ws-amber)";
        star.title = isBm ? "Retirer des favoris" : "Ajouter aux favoris";
        star.addEventListener("click", () => {
          if (isBm) {
            send({ cmd: "remove_bookmark_by_url", url: item.url });
          } else {
            send({ cmd: "add_bookmark", url: item.url, title: item.title, folder: "Barre de favoris" });
          }
        });

        const bgBtn = document.createElement("button");
        bgBtn.className = "btn-ghost btn-sm";
        bgBtn.textContent = "En veille";
        bgBtn.title = "Ouvrir en arrière-plan (0 RAM)";
        bgBtn.addEventListener("click", () => send({ cmd: "new_tab", url: item.url, background: true }));

        const delBtn = document.createElement("button");
        delBtn.className = "icon-btn";
        delBtn.innerHTML = iconSvg("x", "icon-sm");
        delBtn.title = "Retirer de l'historique";
        delBtn.addEventListener("click", () => {
          send({ cmd: "delete_history_entry", id: item.id });
          historyData.items = historyData.items.filter(x => x.id !== item.id);
          renderHistoryListOnly();
        });

        acts.append(star, bgBtn, delBtn);
        row.appendChild(acts);
        panel.appendChild(row);
      });

      section.appendChild(panel);
      slot.appendChild(section);
    });
  }

