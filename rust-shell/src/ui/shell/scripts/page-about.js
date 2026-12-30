  /* ================= ABOUT PAGE (chromanion://about) ================= */
  let aboutActiveSection = "overview";
  let aboutLastRenderSig = "";
  let aboutCopiedKind = ""; // "" | "diag" | "exe" | "dir"
  let aboutCopiedTimer = null;

  function formatAboutBuildDateFull(bi) {
    if (!bi) return "—";
    if (bi.build_timestamp && Number(bi.build_timestamp) > 0) {
      try {
        const dt = new Date(Number(bi.build_timestamp) * 1000);
        return dt.toLocaleString("fr-FR", {
          day: "numeric",
          month: "long",
          year: "numeric",
          hour: "2-digit",
          minute: "2-digit",
        });
      } catch (_) {}
    }
    if (bi.build_date) {
      try {
        const dt = new Date(bi.build_date);
        if (!isNaN(dt.getTime())) {
          return dt.toLocaleString("fr-FR", {
            day: "numeric",
            month: "long",
            year: "numeric",
            hour: "2-digit",
            minute: "2-digit",
          });
        }
      } catch (_) {}
      return bi.build_date;
    }
    return "—";
  }

  function formatAboutBuildDateShort(bi) {
    if (!bi) return "—";
    const ts = bi.build_timestamp ? Number(bi.build_timestamp) * 1000 : Date.parse(bi.build_date || "");
    if (ts && !isNaN(ts)) {
      try {
        return new Date(ts).toLocaleDateString("fr-FR", {
          day: "numeric",
          month: "short",
          year: "numeric",
        });
      } catch (_) {}
    }
    return (bi.build_date || "—").slice(0, 10);
  }

  function formatAboutIsoDateFr(iso) {
    if (!iso) return "";
    try {
      const dt = new Date(iso);
      if (!isNaN(dt.getTime())) {
        return dt.toLocaleString("fr-FR", {
          day: "numeric",
          month: "long",
          year: "numeric",
          hour: "2-digit",
          minute: "2-digit",
        });
      }
    } catch (_) {}
    return String(iso);
  }

  function formatInstallScopeLabel(scope) {
    switch (scope) {
      case "user": return "Installation utilisateur (AppData\\Local)";
      case "machine": return "Installation système (Program Files)";
      case "portable": return "Exécutable portable / développement";
      default: return scope || "—";
    }
  }

  function copyAboutText(text, kind) {
    if (!text) return;
    const done = () => {
      aboutCopiedKind = kind;
      if (aboutCopiedTimer) clearTimeout(aboutCopiedTimer);
      aboutCopiedTimer = setTimeout(() => {
        aboutCopiedKind = "";
        aboutCopiedTimer = null;
        aboutLastRenderSig = "";
        const el = document.getElementById("about-view");
        if (el && el.classList.contains("visible")) renderAboutPage(true);
      }, 2200);
      aboutLastRenderSig = "";
      renderAboutPage(true);
    };
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      navigator.clipboard.writeText(text).then(done).catch(() => {
        fallbackCopyText(text);
        done();
      });
    } else {
      fallbackCopyText(text);
      done();
    }
  }

  function fallbackCopyText(text) {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.style.position = "fixed";
    ta.style.opacity = "0";
    document.body.appendChild(ta);
    ta.select();
    try { document.execCommand("copy"); } catch (_) {}
    ta.remove();
  }

  function buildAboutDiagnosticText() {
    if (!state) return "";
    const bi = state.build_info || {};
    const upd = state.app_update || {};
    const ver = bi.version || state.app_version || "0.1.0";
    const lines = [
      `Chromanion : v${ver} (${bi.channel || "Stable"})`,
      `Date de compilation : ${formatAboutBuildDateFull(bi)}${bi.build_date ? ` (${bi.build_date})` : ""}`,
      `Révision Git : ${bi.git_commit || "local"}${bi.git_branch ? ` (${bi.git_branch})` : ""}`,
      `Cible / Profil : ${bi.target || "—"} (${bi.profile || "—"})`,
      `Compilateur : ${bi.rustc_version || "—"}`,
      `Runtime WebView2 : ${state.webview2_version || "WebView2 système"}`,
      `Système : ${bi.os_version || "Windows"} · ${bi.architecture || "x64"}`,
      `Installation : ${formatInstallScopeLabel(bi.install_scope || upd.install_scope)}`,
      `Empreinte : ${state.ram_mb || 0} Mo · ${state.process_count || 0} processus`,
      `Exécutable : ${bi.exe_path || "—"}`,
      `Profil : ${state.data_dir || "—"}`,
    ];
    return lines.join("\n");
  }

  function scrollAboutToSection(secId) {
    aboutActiveSection = secId;
    const nav = document.getElementById("about-nav");
    if (nav) {
      nav.querySelectorAll(".page-nav-item[data-about-sec]").forEach(btn => {
        btn.classList.toggle("active", btn.dataset.aboutSec === secId);
      });
    }
    const target = document.getElementById(`about-sec-${secId}`);
    if (target) {
      target.scrollIntoView({ behavior: "smooth", block: "start" });
    }
  }

  function syncAboutSectionFromUrl(urlLower) {
    const hashIdx = (urlLower || "").indexOf("#");
    if (hashIdx === -1) return;
    const frag = urlLower.slice(hashIdx + 1).trim();
    if (["overview", "updates", "build", "paths"].includes(frag) && frag !== aboutActiveSection) {
      aboutActiveSection = frag;
      requestAnimationFrame(() => scrollAboutToSection(frag));
    }
  }

  function renderAboutPage(force = false) {
    if (!state) return;
    const nav = document.getElementById("about-nav");
    const container = document.getElementById("about-container");
    if (!nav || !container) return;

    const bi = state.build_info || {};
    const upd = state.app_update || {};
    const updPhase = upd.phase || "idle";
    const version = bi.version || state.app_version || "0.1.0";

    const sig = [
      version,
      bi.build_date || "",
      bi.git_commit || "",
      bi.os_version || "",
      state.webview2_version || "",
      state.data_dir || "",
      state.is_private ? "1" : "0",
      updPhase,
      upd.available_version || "",
      upd.bytes_downloaded || 0,
      upd.total_bytes || 0,
      upd.last_check_at || 0,
      upd.published_at || "",
      upd.status_message || "",
      upd.error_message || "",
      aboutActiveSection,
      aboutCopiedKind,
    ].join("|");

    if (!force && sig === aboutLastRenderSig) {
      // Live-patch RAM/process telemetry without rebuilding DOM
      const ramVal = container.querySelector('[data-about-ram="val"]');
      if (ramVal) ramVal.textContent = `${state.ram_mb || 0} Mo`;
      const ramSub = container.querySelector('[data-about-ram="sub"]');
      if (ramSub) ramSub.textContent = `${state.process_count || 0} processus`;
      return;
    }
    aboutLastRenderSig = sig;

    // 1. Sidebar navigation
    nav.innerHTML = `<div class="page-nav-head"><img src="/logo.png" alt="Chromanion" /><span>À propos</span></div>`;
    const hasUpdateBadge = !state.is_private && (updPhase === "available" || updPhase === "downloading" || updPhase === "ready_to_install");
    [
      { id: "overview", label: "Vue d'ensemble", icon: "info" },
      { id: "updates", label: "Mises à jour", icon: "refresh", badge: hasUpdateBadge ? (updPhase === "ready_to_install" ? "Prêt" : "MAJ") : "" },
      { id: "build", label: "Compilation & Moteur", icon: "cpu" },
      { id: "paths", label: "Chemins & Liens", icon: "hardDrive" },
    ].forEach(item => {
      const b = document.createElement("button");
      b.className = "page-nav-item" + (aboutActiveSection === item.id ? " active" : "");
      b.dataset.aboutSec = item.id;
      b.innerHTML = `${iconSvg(item.icon, "icon-sm")}<span>${item.label}</span>${item.badge ? `<span class="nav-count">${escapeHtml(item.badge)}</span>` : ""}`;
      b.addEventListener("click", () => scrollAboutToSection(item.id));
      nav.appendChild(b);
    });

    const navFoot = document.createElement("div");
    navFoot.className = "page-nav-footer";

    const copyDiagNav = document.createElement("button");
    copyDiagNav.className = "page-nav-item";
    copyDiagNav.innerHTML = `${iconSvg(aboutCopiedKind === "diag" ? "check" : "copy", "icon-sm")}<span>${aboutCopiedKind === "diag" ? "Infos copiées" : "Copier le diagnostic"}</span>`;
    copyDiagNav.addEventListener("click", () => copyAboutText(buildAboutDiagnosticText(), "diag"));

    const openSysNav = document.createElement("button");
    openSysNav.className = "page-nav-item";
    openSysNav.innerHTML = `${iconSvg("settings", "icon-sm")}<span>Paramètres système</span>`;
    openSysNav.addEventListener("click", () => send({ cmd: "open_settings", section: "system" }));

    navFoot.append(copyDiagNav, openSysNav);
    nav.appendChild(navFoot);

    // 2. Main content
    container.innerHTML = "";

    // Hero Identity Card
    const hero = document.createElement("div");
    hero.className = "about-hero";
    hero.id = "about-sec-overview";

    let statusBadgeClass = "badge badge-ok";
    let statusBadgeLabel = "À jour";
    if (updPhase === "ready_to_install") {
      statusBadgeClass = "badge badge-ok";
      statusBadgeLabel = `v${upd.available_version || ""} prête`;
    } else if (updPhase === "available") {
      statusBadgeClass = "badge";
      statusBadgeLabel = `v${upd.available_version || ""} disponible`;
    } else if (updPhase === "downloading") {
      const pct = upd.total_bytes > 0
        ? Math.min(100, Math.round((upd.bytes_downloaded / upd.total_bytes) * 100))
        : 0;
      statusBadgeClass = "badge";
      statusBadgeLabel = upd.total_bytes > 0 ? `Téléchargement ${pct} %` : "Téléchargement…";
    } else if (updPhase === "checking") {
      statusBadgeClass = "badge";
      statusBadgeLabel = "Vérification…";
    } else if (updPhase === "installing") {
      statusBadgeClass = "badge badge-ok";
      statusBadgeLabel = "Installation…";
    } else if (updPhase === "error") {
      statusBadgeClass = "badge";
      statusBadgeLabel = "Vérification échouée";
    } else if (updPhase === "idle" && !upd.last_check_at) {
      statusBadgeClass = "badge";
      statusBadgeLabel = "Non vérifié";
    }

    const buildDateFull = formatAboutBuildDateFull(bi);
    const buildDateShort = formatAboutBuildDateShort(bi);
    const commitShort = bi.git_commit || "local";
    const branchSuffix = bi.git_branch ? ` · ${bi.git_branch}` : "";

    hero.innerHTML = `
      <div class="about-hero-top">
        <img class="about-hero-logo" src="/logo.png" alt="Chromanion" />
        <div class="about-hero-copy">
          <div class="about-hero-title-row">
            <h1 class="about-hero-title">Chromanion</h1>
            <span class="about-hero-ver mono">v${escapeHtml(version)}</span>
            <span class="badge">${escapeHtml(bi.channel || "Stable")}</span>
            ${!state.is_private ? `<span class="${statusBadgeClass}">${escapeHtml(statusBadgeLabel)}</span>` : ""}
          </div>
          <p class="about-hero-desc">Navigateur Windows léger en shell Rust (tao + wry/WebView2) à WebContext unique, chargement à la demande et pont d'extensions Chrome MV3.</p>
          <div class="about-hero-meta">
            <span>Compilé le <strong>${escapeHtml(buildDateFull)}</strong></span>
            <span class="about-meta-sep">·</span>
            <span class="mono">${escapeHtml(commitShort)}${escapeHtml(branchSuffix)}</span>
            <span class="about-meta-sep">·</span>
            <span>${escapeHtml(bi.architecture || "64 bits (x64)")}</span>
          </div>
        </div>
      </div>
    `;

    const heroActions = document.createElement("div");
    heroActions.className = "about-hero-actions";

    if (!state.is_private) {
      if (updPhase === "ready_to_install") {
        const instBtn = document.createElement("button");
        instBtn.className = "btn-primary btn-sm";
        instBtn.innerHTML = `${iconSvg("refresh", "icon-xs")}<span>Installer v${escapeHtml(upd.available_version || "")} et redémarrer</span>`;
        instBtn.addEventListener("click", () => send({ cmd: "install_app_update" }));
        heroActions.appendChild(instBtn);
      } else if (updPhase === "available") {
        const dlBtn = document.createElement("button");
        dlBtn.className = "btn-primary btn-sm";
        dlBtn.innerHTML = `${iconSvg("download", "icon-xs")}<span>Télécharger v${escapeHtml(upd.available_version || "")}</span>`;
        dlBtn.addEventListener("click", () => send({ cmd: "download_app_update" }));
        heroActions.appendChild(dlBtn);
      }

      const chkBtn = document.createElement("button");
      chkBtn.className = (updPhase === "available" || updPhase === "ready_to_install") ? "btn-secondary btn-sm" : "btn-primary btn-sm";
      chkBtn.disabled = updPhase === "checking" || updPhase === "downloading" || updPhase === "installing";
      chkBtn.innerHTML = `${iconSvg("refresh", "icon-xs")}<span>${updPhase === "checking" ? "Vérification…" : "Rechercher des mises à jour"}</span>`;
      chkBtn.addEventListener("click", () => send({ cmd: "check_app_updates" }));
      heroActions.appendChild(chkBtn);
    }

    const relNotesBtn = document.createElement("button");
    relNotesBtn.className = "btn-secondary btn-sm";
    relNotesBtn.innerHTML = `${iconSvg("externalLink", "icon-xs")}<span>Notes de version</span>`;
    relNotesBtn.addEventListener("click", () => send({ cmd: "open_release_notes" }));
    heroActions.appendChild(relNotesBtn);

    const copyBtn = document.createElement("button");
    copyBtn.className = "btn-ghost btn-sm";
    copyBtn.innerHTML = `${iconSvg(aboutCopiedKind === "diag" ? "check" : "copy", "icon-xs")}<span>${aboutCopiedKind === "diag" ? "Copié !" : "Copier les infos"}</span>`;
    copyBtn.addEventListener("click", () => copyAboutText(buildAboutDiagnosticText(), "diag"));
    heroActions.appendChild(copyBtn);

    hero.appendChild(heroActions);
    container.appendChild(hero);

    // Telemetry strip
    const strip = document.createElement("div");
    strip.className = "telemetry-strip";
    strip.innerHTML = `
      <div class="telemetry-cell">
        <div class="telemetry-val mono">v${escapeHtml(version)}</div>
        <div class="telemetry-lbl">Canal ${escapeHtml(bi.channel || "Stable")}</div>
      </div>
      <div class="telemetry-cell">
        <div class="telemetry-val" title="${escapeHtml(buildDateFull)}">${escapeHtml(buildDateShort)}</div>
        <div class="telemetry-lbl mono">Commit ${escapeHtml(commitShort)}</div>
      </div>
      <div class="telemetry-cell">
        <div class="telemetry-val mono" title="${escapeHtml(state.webview2_version || "WebView2 système")}">${escapeHtml(state.webview2_version || "WebView2")}</div>
        <div class="telemetry-lbl">Runtime WebView2</div>
      </div>
      <div class="telemetry-cell">
        <div class="telemetry-val num" data-about-ram="val">${state.ram_mb || 0} Mo</div>
        <div class="telemetry-lbl num" data-about-ram="sub">${state.process_count || 0} processus</div>
      </div>
    `;
    container.appendChild(strip);

    // Group 1: Updates
    const updGroup = document.createElement("div");
    updGroup.className = "pref-group";
    updGroup.id = "about-sec-updates";

    const updHead = document.createElement("div");
    updHead.className = "pref-group-head";
    updHead.innerHTML = `
      <div>
        <h2 class="pref-group-title">Mises à jour</h2>
        <p class="pref-group-desc">Canal officiel GitHub Releases (${escapeHtml(upd.repo || bi.repo || "Seapalm-pro/chromanion")}) · vérification SHA-256.</p>
      </div>
    `;
    const updPrefsBtn = document.createElement("button");
    updPrefsBtn.className = "btn-ghost btn-sm";
    updPrefsBtn.innerHTML = `${iconSvg("settings", "icon-xs")}<span>Préférences auto</span>`;
    updPrefsBtn.addEventListener("click", () => send({ cmd: "open_settings", section: "system" }));
    updHead.appendChild(updPrefsBtn);
    updGroup.appendChild(updHead);

    const updStatusRow = document.createElement("div");
    updStatusRow.className = (updPhase === "downloading" || upd.release_notes) ? "pref-row stack" : "pref-row";

    const updCopy = document.createElement("div");
    updCopy.className = "pref-row-copy";
    let updSummaryText = (updPhase === "idle" && !upd.last_check_at)
      ? "Aucune vérification des mises à jour effectuée pour le moment."
      : "Chromanion est à jour.";
    if (state.is_private) {
      updSummaryText = "La vérification des mises à jour est désactivée en fenêtre privée.";
    } else if (updPhase === "error" && upd.error_message) {
      updSummaryText = upd.error_message;
    } else if (upd.status_message) {
      updSummaryText = upd.status_message;
    } else if (updPhase === "ready_to_install") {
      updSummaryText = `La version v${upd.available_version || ""} a été téléchargée et vérifiée — redémarrez pour l'installer.`;
    } else if (updPhase === "available") {
      updSummaryText = `Une nouvelle version v${upd.available_version || ""} est disponible sur GitHub Releases.`;
    } else if (updPhase === "downloading") {
      updSummaryText = `Téléchargement de l'installateur v${upd.available_version || ""} en cours…`;
    } else if (updPhase === "checking") {
      updSummaryText = "Interrogation de GitHub Releases en cours…";
    }

    const lastCheckStr = upd.last_check_at
      ? `Dernière vérification : ${new Date(upd.last_check_at * 1000).toLocaleString("fr-FR")}`
      : "Aucune vérification effectuée sur ce profil pour le moment.";
    const pubStr = upd.published_at
      ? ` · Publiée le ${formatAboutIsoDateFr(upd.published_at)}`
      : "";

    updCopy.innerHTML = `
      <div class="pref-row-label">${escapeHtml(updSummaryText)}</div>
      <div class="pref-row-hint">${escapeHtml(lastCheckStr)}${escapeHtml(pubStr)}</div>
    `;
    updStatusRow.appendChild(updCopy);

    if (updPhase === "downloading") {
      const pct = upd.total_bytes > 0
        ? Math.min(100, Math.round((upd.bytes_downloaded / upd.total_bytes) * 100))
        : 15;
      const barWrap = document.createElement("div");
      barWrap.className = "about-progress-bar";
      barWrap.innerHTML = `<div class="about-progress-fill" style="width:${pct}%"></div>`;
      updStatusRow.appendChild(barWrap);
    }

    if (upd.release_notes && (updPhase === "available" || updPhase === "downloading" || updPhase === "ready_to_install")) {
      const notesEl = document.createElement("pre");
      notesEl.className = "about-release-notes";
      notesEl.textContent = upd.release_notes;
      updStatusRow.appendChild(notesEl);
    }
    updGroup.appendChild(updStatusRow);
    container.appendChild(updGroup);

    // Group 2: Build & Engine details
    const buildGroup = document.createElement("div");
    buildGroup.className = "pref-group";
    buildGroup.id = "about-sec-build";
    buildGroup.innerHTML = `
      <div class="pref-group-head">
        <div>
          <h2 class="pref-group-title">Détails de compilation &amp; Moteur</h2>
          <p class="pref-group-desc">Informations exactes sur cette instance de Chromanion et son environnement Windows.</p>
        </div>
      </div>
    `;

    const buildRows = [
      { key: "Version Chromanion", val: `v${version} (${bi.channel || "Stable"})`, mono: true },
      {
        key: "Date de compilation",
        val: buildDateFull,
        title: bi.build_date ? `UTC : ${bi.build_date}` : "",
        mono: false,
      },
      {
        key: "Horodatage ISO (UTC)",
        val: bi.build_date || "—",
        mono: true,
      },
      {
        key: "Révision Git",
        val: bi.git_branch ? `${commitShort} (branche ${bi.git_branch})` : commitShort,
        mono: true,
      },
      {
        key: "Profil & Cible",
        val: `${bi.profile || "—"} · ${bi.target || "—"}`,
        mono: true,
      },
      {
        key: "Compilateur Rust",
        val: bi.rustc_version || "—",
        mono: true,
      },
      {
        key: "Runtime WebView2",
        val: state.webview2_version || "WebView2 système",
        mono: true,
      },
      {
        key: "Système d'exploitation",
        val: `${bi.os_version || "Windows"} · ${bi.architecture || "64 bits (x64)"}`,
        mono: false,
      },
      {
        key: "Mode d'installation",
        val: formatInstallScopeLabel(bi.install_scope || upd.install_scope),
        mono: false,
      },
      {
        key: "Architecture navigateur",
        val: "Shell Rust (tao + wry) · WebContext unique · Chargement différé",
        mono: false,
      },
    ];

    buildRows.forEach(row => {
      const r = document.createElement("div");
      r.className = "kv-row";
      const k = document.createElement("span");
      k.className = "kv-key";
      k.textContent = row.key;
      const v = document.createElement("span");
      v.className = "kv-val" + (row.mono ? " mono" : "");
      v.textContent = row.val;
      if (row.title) v.title = row.title;
      r.append(k, v);
      buildGroup.appendChild(r);
    });
    container.appendChild(buildGroup);

    // Group 3: Paths & Useful links
    const pathsGroup = document.createElement("div");
    pathsGroup.className = "pref-group";
    pathsGroup.id = "about-sec-paths";
    pathsGroup.innerHTML = `
      <div class="pref-group-head">
        <div>
          <h2 class="pref-group-title">Chemins locaux &amp; Ressources</h2>
          <p class="pref-group-desc">Emplacements sur disque, code source et outils de diagnostic.</p>
        </div>
      </div>
    `;

    // Executable path
    const rExe = document.createElement("div");
    rExe.className = "pref-row";
    rExe.innerHTML = `
      <div class="pref-row-copy">
        <div class="pref-row-label">Exécutable Chromanion</div>
        <div class="pref-row-hint about-path-val">${escapeHtml(bi.exe_path || "—")}</div>
      </div>
    `;
    const copyExeBtn = document.createElement("button");
    copyExeBtn.className = "btn-secondary btn-sm";
    copyExeBtn.innerHTML = `${iconSvg(aboutCopiedKind === "exe" ? "check" : "copy", "icon-xs")}<span>${aboutCopiedKind === "exe" ? "Copié" : "Copier"}</span>`;
    copyExeBtn.addEventListener("click", () => copyAboutText(bi.exe_path || "", "exe"));
    rExe.appendChild(copyExeBtn);
    pathsGroup.appendChild(rExe);

    // Profile directory
    const rDir = document.createElement("div");
    rDir.className = "pref-row";
    rDir.innerHTML = `
      <div class="pref-row-copy">
        <div class="pref-row-label">Dossier du profil utilisateur</div>
        <div class="pref-row-hint about-path-val">${escapeHtml(state.data_dir || "—")}</div>
      </div>
    `;
    const dirActs = document.createElement("div");
    dirActs.className = "item-actions";
    const copyDirBtn = document.createElement("button");
    copyDirBtn.className = "btn-ghost btn-sm";
    copyDirBtn.innerHTML = `${iconSvg(aboutCopiedKind === "dir" ? "check" : "copy", "icon-xs")}<span>${aboutCopiedKind === "dir" ? "Copié" : "Copier"}</span>`;
    copyDirBtn.addEventListener("click", () => copyAboutText(state.data_dir || "", "dir"));
    const openDirBtn = document.createElement("button");
    openDirBtn.className = "btn-secondary btn-sm";
    openDirBtn.innerHTML = `${iconSvg("folder", "icon-xs")}<span>Ouvrir</span>`;
    openDirBtn.addEventListener("click", () => send({ cmd: "open_data_dir" }));
    dirActs.append(copyDirBtn, openDirBtn);
    rDir.appendChild(dirActs);
    pathsGroup.appendChild(rDir);

    // Repository & Releases
    const repoUrl = bi.repo_url || `https://github.com/${bi.repo || "Seapalm-pro/chromanion"}`;
    const releasesUrl = bi.releases_url || upd.releases_url || `${repoUrl}/releases`;
    const rRepo = document.createElement("div");
    rRepo.className = "pref-row";
    rRepo.innerHTML = `
      <div class="pref-row-copy">
        <div class="pref-row-label">Dépôt officiel &amp; Versions</div>
        <div class="pref-row-hint mono">${escapeHtml(bi.repo || "Seapalm-pro/chromanion")}</div>
      </div>
    `;
    const repoActs = document.createElement("div");
    repoActs.className = "item-actions";
    const openRepoBtn = document.createElement("button");
    openRepoBtn.className = "btn-ghost btn-sm";
    openRepoBtn.innerHTML = `${iconSvg("externalLink", "icon-xs")}<span>GitHub</span>`;
    openRepoBtn.addEventListener("click", () => send({ cmd: "new_tab", url: repoUrl, background: false }));
    const openRelBtn = document.createElement("button");
    openRelBtn.className = "btn-secondary btn-sm";
    openRelBtn.innerHTML = `${iconSvg("externalLink", "icon-xs")}<span>Releases</span>`;
    openRelBtn.addEventListener("click", () => send({ cmd: "new_tab", url: releasesUrl, background: false }));
    repoActs.append(openRepoBtn, openRelBtn);
    rRepo.appendChild(repoActs);
    pathsGroup.appendChild(rRepo);

    // Diagnostic tools shortcuts
    const rTools = document.createElement("div");
    rTools.className = "pref-row";
    rTools.innerHTML = `
      <div class="pref-row-copy">
        <div class="pref-row-label">Outils de diagnostic</div>
        <div class="pref-row-hint">Inspectez la mémoire par onglet ou ajustez l'économiseur automatique.</div>
      </div>
    `;
    const toolsActs = document.createElement("div");
    toolsActs.className = "item-actions";
    const tmBtn = document.createElement("button");
    tmBtn.className = "btn-ghost btn-sm";
    tmBtn.innerHTML = `${iconSvg("activity", "icon-xs")}<span>Gestionnaire de tâches</span>`;
    tmBtn.addEventListener("click", () => send({ cmd: "open_task_manager" }));
    const resBtn = document.createElement("button");
    resBtn.className = "btn-secondary btn-sm";
    resBtn.innerHTML = `${iconSvg("cpu", "icon-xs")}<span>Ressources &amp; Mémoire</span>`;
    resBtn.addEventListener("click", () => send({ cmd: "open_settings", section: "resources" }));
    toolsActs.append(tmBtn, resBtn);
    rTools.appendChild(toolsActs);
    pathsGroup.appendChild(rTools);

    container.appendChild(pathsGroup);
  }
