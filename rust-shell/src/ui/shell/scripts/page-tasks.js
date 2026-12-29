  /* ================= TASK MANAGER PAGE (chromanion://tasks — Shift+Esc) ================= */
  let taskManagerSnapshot = null;
  let taskManagerFilter = "all"; // "all" | "tab" | "extension" | "subprocess"
  let taskManagerSearch = "";
  let taskManagerSortKey = "ram_kb"; // "title" | "status" | "pid" | "cpu_percent" | "ram_kb"
  let taskManagerSortDir = "desc"; // "asc" | "desc"
  let taskManagerHideDeferred = false;
  let taskManagerPaused = false;
  let taskManagerSelectedId = null;
  let taskManagerPageActive = false;
  let taskManagerPollTimer = null;

  function ensureTaskManagerActive() {
    if (!taskManagerPageActive) {
      taskManagerPageActive = true;
      send({ cmd: "refresh_task_manager" });
    }
    if (!taskManagerPollTimer && !taskManagerPaused) {
      taskManagerPollTimer = setInterval(() => {
        const el = document.getElementById("tasks-view");
        if (!el || !el.classList.contains("visible")) {
          stopTaskManagerPolling();
          return;
        }
        if (!taskManagerPaused) {
          send({ cmd: "refresh_task_manager" });
        }
      }, 2000);
    }
  }

  function stopTaskManagerPolling() {
    taskManagerPageActive = false;
    if (taskManagerPollTimer) {
      clearInterval(taskManagerPollTimer);
      taskManagerPollTimer = null;
    }
  }

  function formatTaskRam(ramKb, isDeferred) {
    const kb = Number(ramKb) || 0;
    if (kb <= 0) return isDeferred ? "0 Mo" : "0 Ko";
    if (kb < 1024) return `${kb} Ko`;
    const mb = kb / 1024;
    return mb >= 100 ? `${Math.round(mb)} Mo` : `${mb.toFixed(1).replace(".", ",")} Mo`;
  }

  function formatTaskCpu(cpu) {
    const v = Number(cpu) || 0;
    return `${v.toFixed(1).replace(".", ",")} %`;
  }

  function filteredSortedTaskEntries(snap) {
    const all = Array.isArray(snap?.entries) ? snap.entries : [];
    const q = taskManagerSearch.trim().toLowerCase();
    const list = all.filter(item => {
      if (taskManagerFilter !== "all" && item.kind !== taskManagerFilter) return false;
      if (taskManagerHideDeferred && item.is_deferred) return false;
      if (!q) return true;
      const hay = `${item.title || ""} ${item.subtitle || ""} ${item.status || ""} ${item.badge || ""} ${item.pid || ""} ${item.kind || ""}`.toLowerCase();
      return hay.includes(q);
    });
    const dir = taskManagerSortDir === "asc" ? 1 : -1;
    list.sort((a, b) => {
      let cmp = 0;
      if (taskManagerSortKey === "ram_kb") {
        cmp = (a.ram_kb || 0) - (b.ram_kb || 0);
      } else if (taskManagerSortKey === "cpu_percent") {
        cmp = (a.cpu_percent || 0) - (b.cpu_percent || 0);
      } else if (taskManagerSortKey === "pid") {
        cmp = (a.pid || 0) - (b.pid || 0);
      } else if (taskManagerSortKey === "status") {
        cmp = String(a.status || "").localeCompare(String(b.status || ""), "fr");
      } else {
        cmp = String(a.title || "").localeCompare(String(b.title || ""), "fr");
      }
      if (cmp !== 0) return cmp * dir;
      if ((b.ram_kb || 0) !== (a.ram_kb || 0)) return (b.ram_kb || 0) - (a.ram_kb || 0);
      return String(a.title || "").localeCompare(String(b.title || ""), "fr");
    });
    return list;
  }

  function sendEndTask(entry) {
    if (!entry || !entry.can_terminate || entry.is_protected) return;
    send({
      cmd: "end_task",
      kind: entry.kind,
      pid: entry.pid != null ? entry.pid : null,
      tab_id: entry.tab_id != null ? entry.tab_id : null,
      ext_key: entry.ext_key || null,
    });
  }

  function renderTaskManagerPage(preserveSearchFocus = false) {
    const nav = document.getElementById("tasks-nav");
    const container = document.getElementById("tasks-container");
    if (!nav || !container) return;

    const snap = taskManagerSnapshot;
    const allEntries = Array.isArray(snap?.entries) ? snap.entries : [];
    const tabCount = allEntries.filter(e => e.kind === "tab").length;
    const extCount = allEntries.filter(e => e.kind === "extension").length;
    const subCount = allEntries.filter(e => e.kind === "subprocess").length;

    nav.innerHTML = `<div class="page-nav-head">${iconSvg("activity")}<span>Gestionnaire de tâches</span></div>`;
    [
      { id: "all", label: "Toutes les tâches", count: allEntries.length, icon: "layers" },
      { id: "tab", label: "Onglets", count: tabCount, icon: "window" },
      { id: "extension", label: "Extensions", count: extCount, icon: "puzzle" },
      { id: "subprocess", label: "Sous-processus", count: subCount, icon: "cpu" },
    ].forEach(item => {
      const b = document.createElement("button");
      b.className = "page-nav-item" + (taskManagerFilter === item.id ? " active" : "");
      b.dataset.tmNav = item.id;
      b.innerHTML = `${iconSvg(item.icon, "icon-sm")}<span>${item.label}</span><span class="nav-count">${item.count}</span>`;
      b.addEventListener("click", () => {
        if (taskManagerFilter !== item.id) {
          taskManagerFilter = item.id;
          renderTaskManagerPage(false);
          pulseSectionEnter(document.getElementById("tasks-container"));
        }
      });
      nav.appendChild(b);
    });

    const navFooter = document.createElement("div");
    navFooter.className = "page-nav-footer";
    navFooter.style.cssText = "display:flex;flex-direction:column;gap:6px;";
    const sleepAllBtn = document.createElement("button");
    sleepAllBtn.className = "btn-secondary";
    sleepAllBtn.style.width = "100%";
    sleepAllBtn.innerHTML = `${iconSvg("moon", "icon-sm")}<span>Mettre en veille</span>`;
    sleepAllBtn.title = "Décharger tous les onglets d'arrière-plan non protégés";
    sleepAllBtn.addEventListener("click", () => {
      send({ cmd: "unload_other_tabs" });
      setTimeout(() => send({ cmd: "refresh_task_manager" }), 250);
    });
    const memSettingsBtn = document.createElement("button");
    memSettingsBtn.className = "btn-secondary";
    memSettingsBtn.style.width = "100%";
    memSettingsBtn.innerHTML = `${iconSvg("sliders", "icon-sm")}<span>Réglages mémoire</span>`;
    memSettingsBtn.addEventListener("click", () => send({ cmd: "open_settings", section: "resources" }));
    navFooter.append(sleepAllBtn, memSettingsBtn);
    nav.appendChild(navFooter);

    const activeEl = document.activeElement;
    const keepFocus = preserveSearchFocus || (activeEl && activeEl.id === "tasks-search-input");
    const existingHost = container.querySelector("#tm-dynamic-host");
    if (keepFocus && existingHost) {
      renderTaskManagerDynamicInto(existingHost, snap);
      return;
    }

    container.innerHTML = "";
    const head = document.createElement("div");
    head.className = "page-header";
    const headRow = document.createElement("div");
    headRow.className = "tm-head-row";
    const titleBox = document.createElement("div");
    titleBox.innerHTML = `
      <h1 class="page-title" style="display:flex;align-items:center;gap:10px;flex-wrap:wrap;">
        <span>Gestionnaire de tâches</span>
        <kbd style="font-size:11px;padding:2px 7px;border-radius:6px;background:var(--bg-subtle);border:1px solid var(--border);color:var(--text-muted);font-weight:500;">Shift+Esc</kbd>
      </h1>
      <p class="page-sub">Consommation CPU et mémoire en temps réel des onglets, extensions MV3 et sous-processus WebView2.</p>
    `;

    const actions = document.createElement("div");
    actions.className = "tm-head-actions";

    const livePill = document.createElement("span");
    livePill.id = "tm-live-pill";
    livePill.className = "tm-live-pill" + (taskManagerPaused ? " paused" : "");
    livePill.innerHTML = `<span class="tm-live-dot"></span><span>${taskManagerPaused ? "En pause" : "En direct"}</span>`;

    const pauseBtn = document.createElement("button");
    pauseBtn.className = "btn-secondary";
    pauseBtn.id = "tm-pause-btn";
    pauseBtn.textContent = taskManagerPaused ? "Reprendre" : "Pause";
    pauseBtn.addEventListener("click", () => {
      taskManagerPaused = !taskManagerPaused;
      if (taskManagerPaused) {
        if (taskManagerPollTimer) {
          clearInterval(taskManagerPollTimer);
          taskManagerPollTimer = null;
        }
      } else {
        ensureTaskManagerActive();
        send({ cmd: "refresh_task_manager" });
      }
      renderTaskManagerPage(false);
    });

    const refreshBtn = document.createElement("button");
    refreshBtn.className = "btn-secondary";
    refreshBtn.id = "tm-refresh-btn";
    refreshBtn.innerHTML = `${iconSvg("refresh", "icon-xs")}<span>Actualiser</span>`;
    refreshBtn.addEventListener("click", () => send({ cmd: "refresh_task_manager" }));

    actions.append(livePill, pauseBtn, refreshBtn);
    headRow.append(titleBox, actions);
    head.appendChild(headRow);
    container.appendChild(head);

    const toolbar = document.createElement("div");
    toolbar.className = "tm-toolbar";

    const searchBar = document.createElement("div");
    searchBar.className = "places-search-bar";
    searchBar.style.flex = "1";
    searchBar.style.minWidth = "220px";
    searchBar.innerHTML = iconSvg("search", "icon-sm");
    searchBar.querySelector("svg").style.color = "var(--text-faint)";
    const searchInput = document.createElement("input");
    searchInput.id = "tasks-search-input";
    searchInput.type = "text";
    searchInput.placeholder = "Filtrer par nom, URL, PID ou type…";
    searchInput.value = taskManagerSearch;
    searchInput.addEventListener("input", () => {
      taskManagerSearch = searchInput.value;
      const host = container.querySelector("#tm-dynamic-host");
      if (host) renderTaskManagerDynamicInto(host, taskManagerSnapshot);
    });
    searchBar.appendChild(searchInput);

    const hideDefBtn = document.createElement("button");
    hideDefBtn.type = "button";
    hideDefBtn.className = "tm-filter-toggle" + (taskManagerHideDeferred ? " active" : "");
    hideDefBtn.innerHTML = `${iconSvg("moon", "icon-xs")}<span>Masquer la veille (0 RAM)</span>`;
    hideDefBtn.addEventListener("click", () => {
      taskManagerHideDeferred = !taskManagerHideDeferred;
      hideDefBtn.classList.toggle("active", taskManagerHideDeferred);
      const host = container.querySelector("#tm-dynamic-host");
      if (host) renderTaskManagerDynamicInto(host, taskManagerSnapshot);
    });

    toolbar.append(searchBar, hideDefBtn);
    container.appendChild(toolbar);

    const dynamicHost = document.createElement("div");
    dynamicHost.id = "tm-dynamic-host";
    dynamicHost.style.cssText = "display:flex;flex-direction:column;gap:14px;";
    container.appendChild(dynamicHost);
    renderTaskManagerDynamicInto(dynamicHost, snap);
  }

  function renderTaskManagerDynamicInto(host, snap) {
    host.innerHTML = "";

    const totalRam = snap ? snap.total_ram_mb : (state ? state.ram_mb : 0);
    const totalCpu = snap ? snap.total_cpu_percent : 0;
    const procCount = snap ? snap.process_count : (state ? state.process_count : 0);
    const loadedTabs = snap ? snap.loaded_tabs_count : (state ? state.loaded_tabs : 0);
    const deferredTabs = snap ? snap.deferred_tabs_count : (state ? state.deferred_tabs : 0);
    const activeExts = snap ? snap.active_extensions_count : 0;
    const totalExts = snap ? snap.extensions_count : 0;
    const cpus = snap ? snap.logical_cpus : 1;

    const strip = document.createElement("div");
    strip.className = "telemetry-strip";
    strip.innerHTML = `
      <div class="telemetry-cell">
        <div class="telemetry-val" data-tm-kpi="ram">${totalRam} Mo</div>
        <div class="telemetry-lbl" data-tm-kpi="proc">${procCount} processus</div>
      </div>
      <div class="telemetry-cell">
        <div class="telemetry-val" data-tm-kpi="cpu">${formatTaskCpu(totalCpu)}</div>
        <div class="telemetry-lbl">${cpus} cœurs logiques</div>
      </div>
      <div class="telemetry-cell">
        <div class="telemetry-val" data-tm-kpi="tabs">${loadedTabs} actifs</div>
        <div class="telemetry-lbl">${deferredTabs} en veille (0 RAM)</div>
      </div>
      <div class="telemetry-cell">
        <div class="telemetry-val" data-tm-kpi="exts">${activeExts} / ${totalExts}</div>
        <div class="telemetry-lbl">Extensions actives</div>
      </div>
    `;
    host.appendChild(strip);

    if (snap && snap.status_message) {
      const banner = document.createElement("div");
      banner.className = "status-banner";
      banner.id = "tm-status-banner";
      banner.innerHTML = `${iconSvg("info", "icon-sm")}<div>${escapeHtml(snap.status_message)}</div>`;
      host.appendChild(banner);
    }

    if (!snap) {
      const loadingBox = document.createElement("div");
      loadingBox.className = "pref-group";
      loadingBox.innerHTML = `
        <div class="empty-state">
          ${iconSvg("activity")}
          <div>Collecte des processus en cours…</div>
          <div class="empty-state-sub">Interrogation de WebView2 et de l'arbre des processus Windows.</div>
        </div>
      `;
      host.appendChild(loadingBox);
      return;
    }

    const rows = filteredSortedTaskEntries(snap);
    const maxRamKb = rows.reduce((m, r) => Math.max(m, r.ram_kb || 0), 1);

    const wrap = document.createElement("div");
    wrap.className = "tm-table-wrap";
    const table = document.createElement("table");
    table.className = "tm-table";
    table.id = "tm-table";

    const sortIndicator = (key) => {
      if (taskManagerSortKey !== key) return "";
      return taskManagerSortDir === "asc" ? " ▲" : " ▼";
    };

    const thead = document.createElement("thead");
    const trHead = document.createElement("tr");
    const cols = [
      { key: "title", label: "Tâche", width: "40%", num: false },
      { key: "status", label: "État", width: "17%", num: false },
      { key: "pid", label: "PID", width: "9%", num: true },
      { key: "cpu_percent", label: "CPU", width: "9%", num: true },
      { key: "ram_kb", label: "Mémoire", width: "13%", num: true },
      { key: null, label: "Action", width: "12%", num: true },
    ];
    cols.forEach(col => {
      const th = document.createElement("th");
      th.style.width = col.width;
      if (col.num) th.className = "num";
      if (col.key) {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "tm-sort-btn" + (taskManagerSortKey === col.key ? " active" : "");
        btn.textContent = col.label + sortIndicator(col.key);
        btn.addEventListener("click", () => {
          if (taskManagerSortKey === col.key) {
            taskManagerSortDir = taskManagerSortDir === "desc" ? "asc" : "desc";
          } else {
            taskManagerSortKey = col.key;
            taskManagerSortDir = (col.key === "title" || col.key === "status") ? "asc" : "desc";
          }
          renderTaskManagerDynamicInto(host, snap);
        });
        th.appendChild(btn);
      } else {
        th.textContent = col.label;
      }
      trHead.appendChild(th);
    });
    thead.appendChild(trHead);
    table.appendChild(thead);

    const tbody = document.createElement("tbody");
    if (rows.length === 0) {
      const tr = document.createElement("tr");
      const td = document.createElement("td");
      td.colSpan = 6;
      td.innerHTML = `<div class="empty-state" style="padding:26px 12px;">${iconSvg("search")}<div>Aucune tâche correspondante</div></div>`;
      tr.appendChild(td);
      tbody.appendChild(tr);
    } else {
      rows.forEach(entry => {
        const tr = document.createElement("tr");
        tr.dataset.taskId = entry.id;
        tr.dataset.taskKind = entry.kind;
        if (entry.pid != null) tr.dataset.pid = String(entry.pid);
        if (entry.tab_id != null) tr.dataset.tabId = String(entry.tab_id);
        if (entry.ext_key) tr.dataset.extKey = entry.ext_key;
        if (entry.id === taskManagerSelectedId) tr.classList.add("selected");
        if (entry.is_deferred) tr.classList.add("deferred");

        tr.addEventListener("click", (e) => {
          if (e.target.closest("button")) return;
          taskManagerSelectedId = entry.id;
          tbody.querySelectorAll("tr.selected").forEach(r => r.classList.remove("selected"));
          tr.classList.add("selected");
          updateSelectedFooter(entry);
        });
        if (entry.can_focus && entry.tab_id != null) {
          tr.title = "Double-cliquer pour afficher cet onglet";
          tr.addEventListener("dblclick", () => {
            if (entry.window_id != null && state && entry.window_id !== state.window_id) {
              send({ cmd: "focus_window", window_id: entry.window_id });
            }
            send({ cmd: "activate_tab", tab_id: entry.tab_id });
          });
        }

        // Col 1: Task title + subtitle + chips
        const tdTask = document.createElement("td");
        const iconName = entry.kind === "tab" ? "window" : entry.kind === "extension" ? "puzzle" : "cpu";
        const chips = [];
        if (entry.badge) {
          chips.push(`<span class="tm-chip">${escapeHtml(entry.badge)}</span>`);
        }
        if (entry.is_audible) {
          chips.push(`<span class="tm-chip audio">${iconSvg("volume", "icon-xs")} Audio</span>`);
        }
        if (entry.is_pinned) {
          chips.push(`<span class="tm-chip">${iconSvg("pin", "icon-xs")}</span>`);
        }
        if (entry.shared_process) {
          chips.push(`<span class="tm-chip shared" title="Plusieurs onglets partagent ce processus de rendu">Partagé</span>`);
        }
        tdTask.innerHTML = `
          <div class="tm-task-cell">
            <span class="tm-kind-icon ${escapeHtml(entry.kind)}">${iconSvg(iconName, "icon-sm")}</span>
            <div class="tm-task-text">
              <div class="tm-task-title-row">
                <span class="tm-task-title" title="${escapeHtml(entry.title)}">${escapeHtml(entry.title)}</span>
                ${chips.join("")}
              </div>
              <div class="tm-task-sub" title="${escapeHtml(entry.subtitle)}">${escapeHtml(entry.subtitle)}</div>
            </div>
          </div>
        `;

        // Col 2: Status
        const tdStatus = document.createElement("td");
        const statusCls = entry.is_protected ? "protected" : entry.is_active ? "active" : "";
        tdStatus.innerHTML = `<span class="tm-status-pill ${statusCls}">${escapeHtml(entry.status)}</span>`;

        // Col 3: PID
        const tdPid = document.createElement("td");
        tdPid.className = "num";
        tdPid.style.color = entry.pid ? "var(--text-muted)" : "var(--text-faint)";
        tdPid.textContent = entry.pid != null ? String(entry.pid) : "—";

        // Col 4: CPU
        const tdCpu = document.createElement("td");
        tdCpu.className = "num";
        const cpuCls = entry.cpu_percent >= 35 ? "hot" : entry.cpu_percent >= 10 ? "warm" : "";
        tdCpu.innerHTML = `<span class="tm-cpu-val ${cpuCls}">${formatTaskCpu(entry.cpu_percent)}</span>`;

        // Col 5: Memory + proportional bar
        const tdRam = document.createElement("td");
        tdRam.className = "num";
        const pct = entry.ram_kb > 0 ? Math.max(4, Math.min(100, Math.round((entry.ram_kb * 100) / maxRamKb))) : 0;
        const barCls = entry.ram_kb >= 400 * 1024 ? "very-heavy" : entry.ram_kb >= 150 * 1024 ? "heavy" : "";
        tdRam.innerHTML = `
          <div class="tm-ram-cell">
            <span>${formatTaskRam(entry.ram_kb, entry.is_deferred)}</span>
            <div class="tm-ram-bar"><div class="tm-ram-fill ${barCls}" style="width:${pct}%"></div></div>
          </div>
        `;

        // Col 6: Action button(s)
        const tdAct = document.createElement("td");
        const actWrap = document.createElement("div");
        actWrap.className = "tm-actions-cell";

        if (entry.can_focus && entry.tab_id != null) {
          const goBtn = document.createElement("button");
          goBtn.type = "button";
          goBtn.className = "icon-btn";
          goBtn.title = "Afficher cet onglet";
          goBtn.innerHTML = iconSvg("arrowUpRight", "icon-xs");
          goBtn.addEventListener("click", () => {
            if (entry.window_id != null && state && entry.window_id !== state.window_id) {
              send({ cmd: "focus_window", window_id: entry.window_id });
            }
            send({ cmd: "activate_tab", tab_id: entry.tab_id });
          });
          actWrap.appendChild(goBtn);
        }

        if (entry.can_enable && entry.ext_key) {
          const enBtn = document.createElement("button");
          enBtn.type = "button";
          enBtn.className = "tm-end-btn enable";
          enBtn.textContent = "Réactiver";
          enBtn.addEventListener("click", () => {
            send({ cmd: "toggle_extension", key: entry.ext_key, enabled: true });
            setTimeout(() => send({ cmd: "refresh_task_manager" }), 350);
          });
          actWrap.appendChild(enBtn);
        } else {
          const endBtn = document.createElement("button");
          endBtn.type = "button";
          endBtn.className = "tm-end-btn" + (entry.terminate_label === "Fermer" ? " secondary" : "");
          endBtn.textContent = entry.terminate_label || "Terminer";
          endBtn.disabled = !entry.can_terminate || entry.is_protected;
          if (entry.is_protected) {
            endBtn.title = "Processus protégé nécessaire au fonctionnement de Chromanion";
          } else if (entry.kind === "tab" && !entry.is_deferred && entry.terminate_label === "Terminer") {
            endBtn.title = "Terminer la WebView de l'onglet et libérer sa mémoire (rechargé à la demande)";
          } else if (entry.kind === "extension") {
            endBtn.title = "Arrêter et désactiver cette extension";
          } else if (entry.kind === "subprocess") {
            endBtn.title = `Terminer le sous-processus Windows PID ${entry.pid}`;
          }
          endBtn.addEventListener("click", () => sendEndTask(entry));
          actWrap.appendChild(endBtn);
        }

        tdAct.appendChild(actWrap);
        tr.append(tdTask, tdStatus, tdPid, tdCpu, tdRam, tdAct);
        tbody.appendChild(tr);
      });
    }

    table.appendChild(tbody);
    wrap.appendChild(table);
    host.appendChild(wrap);

    const footerBar = document.createElement("div");
    footerBar.className = "tm-footer-bar";
    const footerInfo = document.createElement("span");
    footerInfo.id = "tm-footer-info";
    const footerEndBtn = document.createElement("button");
    footerEndBtn.type = "button";
    footerEndBtn.className = "tm-end-btn";
    footerEndBtn.id = "tm-footer-end-btn";

    const updateSelectedFooter = (sel) => {
      if (sel) {
        const pidTxt = sel.pid != null ? ` · PID ${sel.pid}` : "";
        footerInfo.textContent = `Sélection : ${sel.title}${pidTxt} · ${formatTaskCpu(sel.cpu_percent)} · ${formatTaskRam(sel.ram_kb, sel.is_deferred)}`;
        footerEndBtn.textContent = sel.can_enable ? "Réactiver l'extension" : (sel.terminate_label === "Fermer" ? "Fermer l'onglet" : "Terminer le processus");
        footerEndBtn.disabled = !sel.can_terminate && !sel.can_enable;
        footerEndBtn.onclick = () => {
          if (sel.can_enable && sel.ext_key) {
            send({ cmd: "toggle_extension", key: sel.ext_key, enabled: true });
            setTimeout(() => send({ cmd: "refresh_task_manager" }), 350);
          } else {
            sendEndTask(sel);
          }
        };
      } else {
        footerInfo.textContent = `${rows.length} tâche${rows.length > 1 ? "s" : ""} affichée${rows.length > 1 ? "s" : ""} · Sélectionnez une ligne ou cliquez sur Terminer.`;
        footerEndBtn.textContent = "Terminer le processus";
        footerEndBtn.disabled = true;
        footerEndBtn.onclick = null;
      }
    };

    const currentSel = rows.find(r => r.id === taskManagerSelectedId) || null;
    updateSelectedFooter(currentSel);
    footerBar.append(footerInfo, footerEndBtn);
    host.appendChild(footerBar);
  }

