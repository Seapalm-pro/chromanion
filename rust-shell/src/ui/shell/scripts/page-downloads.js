  /* ================= DOWNLOADS MANAGER ================= */
  function formatBytes(bytes) {
    if (bytes == null || isNaN(bytes)) return "—";
    if (bytes < 1024) return `${bytes} o`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} Ko`;
    if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} Mo`;
    return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} Go`;
  }

  function formatSpeed(bps) {
    if (bps == null || !isFinite(bps) || bps < 0) return "";
    if (bps < 1024) return `${Math.round(bps)} o/s`;
    if (bps < 1024 * 1024) return `${(bps / 1024).toFixed(1)} Ko/s`;
    if (bps < 1024 * 1024 * 1024) return `${(bps / (1024 * 1024)).toFixed(1)} Mo/s`;
    return `${(bps / (1024 * 1024 * 1024)).toFixed(2)} Go/s`;
  }

  function formatEta(secs) {
    if (secs == null || !isFinite(secs) || secs < 0) return "";
    const s = Math.round(secs);
    if (s <= 0) return "presque terminé";
    if (s < 60) return `${s} s restantes`;
    const m = Math.floor(s / 60);
    const remS = s % 60;
    if (m < 60) return remS > 0 ? `${m} min ${remS} s restantes` : `${m} min restantes`;
    const h = Math.floor(m / 60);
    const remM = m % 60;
    return remM > 0 ? `${h} h ${remM} min restantes` : `${h} h restantes`;
  }

  function isDownloadActiveStatus(status) {
    return status === "in_progress" || status === "paused";
  }

  function buildDownloadMetaText(dl) {
    let hostLabel = dl.url || "";
    try { hostLabel = new URL(dl.url).hostname; } catch (_) {}

    const showRatio = isDownloadActiveStatus(dl.status) && dl.total_bytes;
    const sizeStr = showRatio
      ? `${formatBytes(dl.bytes_received)} / ${formatBytes(dl.total_bytes)}`
      : formatBytes(dl.bytes_received);

    if (dl.status === "in_progress") {
      const speedStr = dl.speed_bps != null ? formatSpeed(dl.speed_bps) : "";
      const etaStr = dl.eta_secs != null ? formatEta(dl.eta_secs) : "";
      return [sizeStr, speedStr, etaStr, hostLabel].filter(Boolean).join(" · ");
    }
    if (dl.status === "paused") {
      return [sizeStr, "En pause", hostLabel].filter(Boolean).join(" · ");
    }
    const timeStr = formatDownloadTime(dl.completed_at || dl.started_at);
    return [sizeStr, hostLabel, timeStr].filter(Boolean).join(" · ");
  }

  function formatDownloadExt(filename) {
    const parts = (filename || "").split(".");
    if (parts.length > 1) {
      const ext = parts[parts.length - 1].replace(/[^a-zA-Z0-9]/g, "").slice(0, 4);
      if (ext) return ext.toUpperCase();
    }
    return "FILE";
  }

  function formatDownloadTime(tsSecs) {
    if (!tsSecs) return "";
    try {
      return new Date(tsSecs * 1000).toLocaleString("fr-FR", {
        day: "2-digit",
        month: "2-digit",
        hour: "2-digit",
        minute: "2-digit",
      });
    } catch (_) {
      return "";
    }
  }

  function renderDownloadsBadges() {
    if (!state) return;
    const active = state.active_downloads || 0;
    const label = active > 9 ? "9+" : String(active);
    const title = active > 0 ? `Téléchargements (${active} en cours) — Ctrl+J` : "Téléchargements (Ctrl+J)";

    [["btn-downloads-toolbar", "tb-dl-badge"], ["sb-btn-downloads", "sb-dl-badge"]].forEach(([btnId, badgeId]) => {
      const btn = document.getElementById(btnId);
      const badge = document.getElementById(badgeId);
      if (!btn || !badge) return;
      btn.classList.toggle("has-active", active > 0);
      btn.title = title;
      badge.classList.toggle("visible", active > 0);
      badge.textContent = label;
    });
  }

  function renderDownloadsPage() {
    if (!state) return;
    const nav = document.getElementById("downloads-nav");
    const container = document.getElementById("downloads-container");
    if (!nav || !container) return;

    const allItems = state.downloads || [];
    const activeItems = allItems.filter(d => isDownloadActiveStatus(d.status));
    const doneItems = allItems.filter(d => d.status === "completed");

    nav.innerHTML = `<div class="page-nav-head">${iconSvg("download")}<span>Téléchargements</span></div>`;
    [
      { id: "all", label: "Tous", count: allItems.length, icon: "download" },
      { id: "in_progress", label: "En cours", count: activeItems.length, icon: "clock" },
      { id: "completed", label: "Terminés", count: doneItems.length, icon: "check" },
    ].forEach(item => {
      const b = document.createElement("button");
      b.className = "page-nav-item" + (downloadsFilter === item.id ? " active" : "");
      b.innerHTML = `${iconSvg(item.icon, "icon-sm")}<span>${item.label}</span><span class="nav-count">${item.count}</span>`;
      b.addEventListener("click", () => {
        if (downloadsFilter !== item.id) {
          downloadsFilter = item.id;
          renderDownloadsPage();
          pulseSectionEnter(document.getElementById("downloads-container"));
        }
      });
      nav.appendChild(b);
    });

    const footer = document.createElement("div");
    footer.className = "page-nav-footer";
    const openDirNav = document.createElement("button");
    openDirNav.className = "btn-secondary";
    openDirNav.style.width = "100%";
    openDirNav.innerHTML = `${iconSvg("folder", "icon-sm")}<span>Ouvrir le dossier</span>`;
    openDirNav.addEventListener("click", () => send({ cmd: "open_downloads_folder" }));
    footer.appendChild(openDirNav);
    nav.appendChild(footer);

    const activeEl = document.activeElement;
    const preserveSearchFocus = activeEl && activeEl.id === "dl-search-input";

    const q = downloadsSearchQuery.trim().toLowerCase();
    const filtered = allItems.filter(d => {
      if (downloadsFilter === "in_progress" && !isDownloadActiveStatus(d.status)) return false;
      if (downloadsFilter === "completed" && d.status !== "completed") return false;
      if (!q) return true;
      return (d.filename || "").toLowerCase().includes(q) || (d.url || "").toLowerCase().includes(q);
    });

    if (preserveSearchFocus) {
      const listHost = container.querySelector("#dl-list-host");
      if (listHost) {
        renderDownloadsListInto(listHost, filtered);
        return;
      }
    }

    container.innerHTML = "";
    const head = document.createElement("div");
    head.className = "page-header";
    head.innerHTML = `
      <h1 class="page-title">Téléchargements</h1>
      <p class="page-sub">Dossier actif : <code>${escapeHtml(state.effective_download_dir || "")}</code></p>
    `;
    container.appendChild(head);

    if (state.download_status) {
      const banner = document.createElement("div");
      banner.className = "status-banner";
      banner.innerHTML = `${iconSvg("info", "icon-sm")}<div>${escapeHtml(state.download_status)}</div>`;
      container.appendChild(banner);
    }

    const askBar = document.createElement("div");
    askBar.className = "dl-ask-bar";
    askBar.innerHTML = `
      <div class="dl-ask-copy">
        <div class="dl-ask-title">Demander où enregistrer chaque fichier</div>
        <div class="dl-ask-sub">Ouvre la boîte « Enregistrer sous » avant chaque téléchargement.</div>
      </div>
    `;
    askBar.appendChild(
      createToggleSwitch(
        !!(state.settings && state.settings.download_ask_save_as),
        (val) => send({ cmd: "set_download_ask_save_as", ask: val }),
        "dl_page_ask_save_as"
      )
    );
    container.appendChild(askBar);

    const controls = document.createElement("div");
    controls.className = "inline-form";

    const searchBar = document.createElement("div");
    searchBar.className = "places-search-bar";
    searchBar.style.flex = "1";
    searchBar.innerHTML = iconSvg("search", "icon-sm");
    searchBar.querySelector("svg").style.color = "var(--text-faint)";
    const searchInput = document.createElement("input");
    searchInput.id = "dl-search-input";
    searchInput.placeholder = "Filtrer par fichier ou site…";
    searchInput.value = downloadsSearchQuery;
    searchInput.addEventListener("input", () => {
      downloadsSearchQuery = searchInput.value;
      renderDownloadsPage();
    });
    searchBar.appendChild(searchInput);

    const clearBtn = document.createElement("button");
    clearBtn.className = "btn-secondary";
    clearBtn.textContent = "Effacer les terminés";
    clearBtn.disabled = allItems.every(d => isDownloadActiveStatus(d.status));
    clearBtn.addEventListener("click", () => send({ cmd: "clear_finished_downloads" }));

    controls.append(searchBar, clearBtn);
    container.appendChild(controls);

    const listHost = document.createElement("div");
    listHost.id = "dl-list-host";
    renderDownloadsListInto(listHost, filtered);
    container.appendChild(listHost);
  }

  function renderDownloadsListInto(host, items) {
    host.innerHTML = "";
    const panel = document.createElement("div");
    panel.className = "pref-group";

    if (items.length === 0) {
      panel.innerHTML = `
        <div class="empty-state">
          ${iconSvg("download")}
          <div>Aucun téléchargement</div>
          <div class="empty-state-sub">Les fichiers téléchargés depuis vos onglets apparaîtront ici en temps réel.</div>
        </div>
      `;
      host.appendChild(panel);
      return;
    }

    items.forEach(dl => {
      const row = document.createElement("div");
      row.className = "item-row";
      row.dataset.downloadId = String(dl.id);

      const badge = document.createElement("div");
      badge.className = "dl-type-badge";
      badge.textContent = formatDownloadExt(dl.filename);

      const info = document.createElement("div");
      info.className = "item-main";

      const titleLine = document.createElement("div");
      titleLine.className = "dl-title-line";
      const nameEl = document.createElement("span");
      nameEl.className = "item-title";
      nameEl.textContent = dl.filename;
      nameEl.title = dl.file_path;

      const pct = dl.total_bytes && dl.total_bytes > 0
        ? Math.min(100, Math.round((dl.bytes_received * 100) / dl.total_bytes))
        : null;
      const pill = document.createElement("span");
      pill.className = `dl-pill ${dl.status}`;
      pill.textContent =
        dl.status === "in_progress" ? (pct != null ? `${pct}%` : "En cours")
        : dl.status === "paused" ? (pct != null ? `En pause · ${pct}%` : "En pause")
        : dl.status === "completed" ? "Terminé"
        : dl.status === "canceled" ? "Annulé"
        : (dl.error || "Interrompu");
      titleLine.append(nameEl, pill);
      info.appendChild(titleLine);

      if (isDownloadActiveStatus(dl.status)) {
        const track = document.createElement("div");
        track.className = "dl-progress-track";
        const fill = document.createElement("div");
        fill.className =
          "dl-progress-fill" +
          (dl.status === "paused" ? " paused" : "") +
          (pct == null && dl.status === "in_progress" ? " indeterminate" : "");
        if (pct != null) fill.style.width = `${pct}%`;
        else if (dl.status === "paused") fill.style.width = "100%";
        track.appendChild(fill);
        info.appendChild(track);
      }

      const meta = document.createElement("div");
      meta.className = "item-meta num";
      meta.textContent = buildDownloadMetaText(dl);
      meta.title = dl.url || "";
      info.appendChild(meta);

      const acts = document.createElement("div");
      acts.className = "item-actions";

      if (dl.status === "in_progress") {
        const pauseBtn = document.createElement("button");
        pauseBtn.className = "btn-secondary btn-sm";
        pauseBtn.innerHTML = `${iconSvg("pause", "icon-sm")}<span>Pause</span>`;
        pauseBtn.addEventListener("click", () => send({ cmd: "pause_download", download_id: dl.id }));
        acts.appendChild(pauseBtn);

        const cancelBtn = document.createElement("button");
        cancelBtn.className = "btn-danger btn-sm";
        cancelBtn.textContent = "Annuler";
        cancelBtn.addEventListener("click", () => send({ cmd: "cancel_download", download_id: dl.id }));
        acts.appendChild(cancelBtn);
      } else if (dl.status === "paused") {
        const resumeBtn = document.createElement("button");
        resumeBtn.className = "btn-primary btn-sm";
        resumeBtn.innerHTML = `${iconSvg("play", "icon-sm")}<span>Reprendre</span>`;
        resumeBtn.addEventListener("click", () => send({ cmd: "resume_download", download_id: dl.id }));
        acts.appendChild(resumeBtn);

        const cancelBtn = document.createElement("button");
        cancelBtn.className = "btn-danger btn-sm";
        cancelBtn.textContent = "Annuler";
        cancelBtn.addEventListener("click", () => send({ cmd: "cancel_download", download_id: dl.id }));
        acts.appendChild(cancelBtn);
      } else {
        if (dl.status === "completed") {
          const openBtn = document.createElement("button");
          openBtn.className = "btn-secondary btn-sm";
          openBtn.textContent = "Ouvrir";
          openBtn.addEventListener("click", () => send({ cmd: "open_download_file", download_id: dl.id }));
          acts.appendChild(openBtn);

          const revBtn = document.createElement("button");
          revBtn.className = "btn-ghost btn-sm";
          revBtn.textContent = "Dossier";
          revBtn.addEventListener("click", () => send({ cmd: "reveal_download_in_folder", download_id: dl.id }));
          acts.appendChild(revBtn);
        } else if (dl.url) {
          if (dl.status === "interrupted" && dl.can_resume) {
            const resumeBtn = document.createElement("button");
            resumeBtn.className = "btn-primary btn-sm";
            resumeBtn.innerHTML = `${iconSvg("play", "icon-sm")}<span>Reprendre</span>`;
            resumeBtn.addEventListener("click", () => send({ cmd: "resume_download", download_id: dl.id }));
            acts.appendChild(resumeBtn);
          } else {
            const retryBtn = document.createElement("button");
            retryBtn.className = "btn-secondary btn-sm";
            retryBtn.innerHTML = `${iconSvg("refresh", "icon-sm")}<span>Relancer</span>`;
            retryBtn.addEventListener("click", () => send({ cmd: "retry_download", download_id: dl.id }));
            acts.appendChild(retryBtn);
          }
        }

        const rmBtn = document.createElement("button");
        rmBtn.className = "icon-btn";
        rmBtn.innerHTML = iconSvg("x", "icon-sm");
        rmBtn.title = "Retirer de la liste";
        rmBtn.addEventListener("click", () => send({ cmd: "remove_download", download_id: dl.id }));
        acts.appendChild(rmBtn);
      }

      row.append(badge, info, acts);
      panel.appendChild(row);
    });

    host.appendChild(panel);
  }
