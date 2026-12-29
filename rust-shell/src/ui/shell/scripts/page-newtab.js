  /* ================= NEW TAB CUSTOMIZATION & PLACES ================= */
  const NEWTAB_GRADIENTS = [
    { id: "aurora", label: "Aurore", tone: "dark", bg: "radial-gradient(110% 90% at 15% 15%, #1d4ed8 0%, transparent 56%), radial-gradient(95% 85% at 88% 18%, #0d9488 0%, transparent 55%), linear-gradient(155deg, #0b1020 0%, #111827 52%, #0f172a 100%)" },
    { id: "ocean", label: "Océan", tone: "dark", bg: "radial-gradient(95% 80% at 80% 10%, #0284c7 0%, transparent 58%), radial-gradient(85% 75% at 15% 90%, #0f766e 0%, transparent 56%), linear-gradient(160deg, #06131f 0%, #0b2239 55%, #0a1929 100%)" },
    { id: "slate", label: "Ardoise", tone: "dark", bg: "radial-gradient(90% 80% at 22% 18%, #334155 0%, transparent 60%), linear-gradient(145deg, #0f1218 0%, #181d27 52%, #11141c 100%)" },
    { id: "dusk", label: "Crépuscule", tone: "dark", bg: "radial-gradient(100% 85% at 82% 20%, #9f1239 0%, transparent 58%), radial-gradient(90% 80% at 18% 82%, #4c1d95 0%, transparent 58%), linear-gradient(150deg, #160c1f 0%, #23142c 55%, #140f1d 100%)" },
    { id: "forest", label: "Forêt", tone: "dark", bg: "radial-gradient(100% 85% at 20% 20%, #047857 0%, transparent 58%), radial-gradient(90% 75% at 85% 85%, #115e59 0%, transparent 56%), linear-gradient(155deg, #071512 0%, #0d231d 54%, #091815 100%)" },
    { id: "amber", label: "Ambre", tone: "dark", bg: "radial-gradient(95% 80% at 78% 22%, #b45309 0%, transparent 56%), radial-gradient(90% 80% at 18% 84%, #7c2d12 0%, transparent 56%), linear-gradient(155deg, #17100c 0%, #261a12 52%, #140e0b 100%)" },
    { id: "cobalt", label: "Cobalt", tone: "dark", bg: "radial-gradient(105% 90% at 75% 15%, #3730a3 0%, transparent 58%), radial-gradient(85% 80% at 20% 85%, #1d4ed8 0%, transparent 55%), linear-gradient(150deg, #090d1f 0%, #121a3b 52%, #0c1228 100%)" },
    { id: "midnight", label: "Minuit", tone: "dark", bg: "radial-gradient(90% 80% at 50% 0%, #1e293b 0%, transparent 62%), linear-gradient(180deg, #090a0f 0%, #11131a 60%, #0a0b10 100%)" },
    { id: "mist", label: "Brume", tone: "light", bg: "radial-gradient(100% 85% at 15% 15%, #dbeafe 0%, transparent 60%), radial-gradient(95% 85% at 85% 85%, #e0f2fe 0%, transparent 60%), linear-gradient(150deg, #f3f6fb 0%, #eaf0f8 55%, #f5f7fb 100%)" },
    { id: "quartz", label: "Quartz", tone: "light", bg: "radial-gradient(100% 85% at 82% 18%, #fce7f3 0%, transparent 58%), radial-gradient(90% 80% at 18% 82%, #fef3c7 0%, transparent 60%), linear-gradient(150deg, #faf7f4 0%, #f5efe9 55%, #f9f6f2 100%)" },
  ];

  const NEWTAB_GALLERY_VER = 2;
  const NEWTAB_GALLERY = [
    { id: "alpine", label: "Alpes au crépuscule", tone: "dark" },
    { id: "forest", label: "Forêt brumeuse", tone: "dark" },
    { id: "dunes", label: "Dunes au couchant", tone: "dark" },
    { id: "fjord", label: "Fjord nordique", tone: "dark" },
    { id: "cosmos", label: "Ciel austral", tone: "dark" },
    { id: "alabaster", label: "Lumière d'albâtre", tone: "light" },
  ];

  const NEWTAB_SOLID_SWATCHES = [
    "#0f172a", "#1e293b", "#18181b", "#1c1917", "#064e3b", "#1e1b4b",
    "#312e81", "#4c1d95", "#7f1d1d", "#f1f5f9", "#f5f0eb", "#e0f2fe",
  ];

  const NEWTAB_STARTER_TILES = [
    { url: "https://www.wikipedia.org", title: "Wikipedia" },
    { url: "https://github.com", title: "GitHub" },
    { url: "https://www.rust-lang.org", title: "Rust" },
    { url: "https://developer.mozilla.org", title: "MDN Web Docs" },
  ];

  function hexLuminance(hex) {
    const clean = String(hex || "").replace(/^#/, "");
    if (!/^[0-9a-f]{6}$/i.test(clean)) return 0.1;
    const r = parseInt(clean.slice(0, 2), 16) / 255;
    const g = parseInt(clean.slice(2, 4), 16) / 255;
    const b = parseInt(clean.slice(4, 6), 16) / 255;
    const lin = (c) => (c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4));
    return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
  }

  function pushNewTabCustomization(patch) {
    send(Object.assign({ cmd: "set_new_tab_customization" }, patch));
  }

  function stopNewTabClock() {
    if (ntClockTimer) {
      clearInterval(ntClockTimer);
      ntClockTimer = null;
    }
  }

  function updateNewTabClock() {
    if (!state) return;
    const s = state.settings || {};
    const timeEl = document.getElementById("nt-clock-time");
    const subEl = document.getElementById("nt-clock-sub");
    if (!timeEl || !subEl) return;
    const now = new Date();
    const use24h = s.newtab_clock_24h !== false;
    try {
      timeEl.textContent = now.toLocaleTimeString("fr-FR", {
        hour: "2-digit",
        minute: "2-digit",
        hour12: !use24h,
      });
    } catch (_) {
      const hh = String(now.getHours()).padStart(2, "0");
      const mm = String(now.getMinutes()).padStart(2, "0");
      timeEl.textContent = `${hh}:${mm}`;
    }
    const hour = now.getHours();
    const autoGreeting = hour < 5 ? "Bonne nuit" : hour < 12 ? "Bonjour" : hour < 18 ? "Bon après-midi" : "Bonsoir";
    const greeting = (s.newtab_greeting || "").trim() || autoGreeting;
    let dateStr = "";
    try {
      dateStr = now.toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long" });
      if (dateStr) dateStr = dateStr.charAt(0).toUpperCase() + dateStr.slice(1);
    } catch (_) {}
    subEl.textContent = dateStr ? `${greeting} · ${dateStr}` : greeting;
  }

  function syncNewTabClockTimer(active) {
    if (active) {
      updateNewTabClock();
      if (!ntClockTimer) {
        ntClockTimer = setInterval(updateNewTabClock, 15000);
      }
    } else {
      stopNewTabClock();
    }
  }

  function applyNewTabBackgroundVisual(mode, preset, galleryId, color, dim, blur, hasImage, imgVer, isPrivate) {
    const view = document.getElementById("newtab-view");
    const media = document.getElementById("nt-bg-media");
    if (!view || !media) return;

    const effectiveMode = isPrivate ? "none" : (mode || "none");
    let hasBg = false;
    let surface = "default";

    if (effectiveMode === "solid") {
      const c = /^#[0-9a-f]{6}$/i.test(color || "") ? color : "#1e293b";
      media.style.backgroundImage = "none";
      media.style.backgroundColor = c;
      hasBg = true;
      surface = hexLuminance(c) > 0.42 ? "on-light" : "on-dark";
    } else if (effectiveMode === "gradient") {
      const g = NEWTAB_GRADIENTS.find(item => item.id === preset) || NEWTAB_GRADIENTS[0];
      media.style.backgroundColor = "";
      media.style.backgroundImage = g.bg;
      hasBg = true;
      surface = g.tone === "light" ? "on-light" : "on-dark";
    } else if (effectiveMode === "gallery") {
      const item = NEWTAB_GALLERY.find(p => p.id === galleryId) || NEWTAB_GALLERY[0];
      media.style.backgroundColor = item.tone === "light" ? "#f4f2ee" : "#0f1117";
      media.style.backgroundImage = `url("/wallpapers/${item.id}.webp?v=${NEWTAB_GALLERY_VER}")`;
      hasBg = true;
      surface = item.tone === "light" ? "on-light" : "on-dark";
    } else if (effectiveMode === "custom_image" && hasImage && imgVer > 0) {
      media.style.backgroundColor = "#0f1117";
      media.style.backgroundImage = `url("/newtab-wallpaper?v=${imgVer}")`;
      hasBg = true;
      surface = "on-dark";
    } else {
      media.style.backgroundImage = "none";
      media.style.backgroundColor = "";
    }

    view.dataset.ntHasBg = hasBg ? "true" : "false";
    view.dataset.ntSurface = surface;
    const dimNum = Number.isFinite(dim) ? Math.max(0, Math.min(80, dim)) : 24;
    const blurNum = Number.isFinite(blur) ? Math.max(0, Math.min(24, blur)) : 0;
    view.dataset.ntBlurred = blurNum > 0 ? "true" : "false";
    view.style.setProperty("--nt-bg-dim", String(dimNum / 100));
    view.style.setProperty("--nt-bg-blur", `${blurNum}px`);
  }

  function triggerNewTabWallpaperFile(file) {
    if (!file) return;
    if (file.size > 12 * 1024 * 1024) {
      const body = document.getElementById("nt-drawer-body");
      if (body) {
        let note = body.querySelector(".nt-drawer-local-err");
        if (!note) {
          note = document.createElement("div");
          note.className = "nt-drawer-status nt-drawer-local-err";
          body.prepend(note);
        }
        note.textContent = "Image trop volumineuse (maximum 12 Mo).";
      }
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") {
        send({ cmd: "set_new_tab_wallpaper_image", data_base64: reader.result });
      }
    };
    reader.readAsDataURL(file);
  }

  function openNewTabWallpaperPicker() {
    const inp = document.createElement("input");
    inp.type = "file";
    inp.accept = "image/png,image/jpeg,image/webp,image/gif,image/avif";
    inp.addEventListener("change", () => {
      const f = inp.files && inp.files[0];
      if (f) triggerNewTabWallpaperFile(f);
    });
    inp.click();
  }

  function setNewTabDrawerOpen(open) {
    if (!state || state.is_private) open = false;
    ntDrawerOpen = !!open;
    const view = document.getElementById("newtab-view");
    if (view) view.classList.toggle("nt-drawer-open", ntDrawerOpen);
    if (ntDrawerOpen) {
      lastNtDrawerSig = "";
      renderNewTabCustomizeDrawer();
    }
  }

  function describeNewTabSummary(s) {
    const galleryItem = NEWTAB_GALLERY.find(p => p.id === s.newtab_wallpaper_gallery) || NEWTAB_GALLERY[0];
    const wpLabels = {
      none: "Fond neutre",
      solid: `Couleur ${s.newtab_wallpaper_color || "#1e293b"}`,
      gradient: `Dégradé ${(NEWTAB_GRADIENTS.find(g => g.id === s.newtab_wallpaper_preset) || NEWTAB_GRADIENTS[0]).label}`,
      gallery: `Photo ${galleryItem.label}`,
      custom_image: "Image personnalisée",
    };
    const styleLabels = { compact: "Compact", cards: "Cartes", icons: "Icônes" };
    const headerLabels = { brand: "Logo", clock: "Horloge", minimal: "Discret", none: "Sans en-tête" };
    return `${wpLabels[s.newtab_wallpaper_mode] || wpLabels.none} · Tuiles ${styleLabels[s.newtab_tile_style] || "Compact"} · ${headerLabels[s.newtab_header_mode] || "Logo"}`;
  }

  function renderNewTabCustomizeDrawer() {
    if (!state || !ntDrawerOpen || state.is_private) return;
    const s = state.settings || {};
    const body = document.getElementById("nt-drawer-body");
    if (!body) return;

    // Avoid tearing down inputs/sliders while the user is actively interacting inside the drawer
    const activeEl = document.activeElement;
    if (activeEl && body.contains(activeEl) && (activeEl.tagName === "INPUT" || activeEl.tagName === "TEXTAREA")) {
      return;
    }

    const drawerSig = [
      ntDrawerTab,
      state.newtab_status || "",
      state.newtab_has_custom_wallpaper ? "1" : "0",
      state.newtab_wallpaper_version || 0,
      s.newtab_wallpaper_mode || "none",
      s.newtab_wallpaper_preset || "aurora",
      s.newtab_wallpaper_gallery || "alpine",
      s.newtab_wallpaper_color || "#1e293b",
      s.newtab_wallpaper_dim ?? 24,
      s.newtab_wallpaper_blur ?? 0,
      s.newtab_tiles_source || "auto",
      s.newtab_tile_style || "compact",
      s.newtab_tile_columns || 4,
      s.newtab_header_mode || "brand",
      s.newtab_clock_24h !== false ? "1" : "0",
      s.newtab_greeting || "",
      s.newtab_layout_align || "center",
      s.newtab_show_search !== false ? "1" : "0",
      s.newtab_show_shortcuts !== false ? "1" : "0",
      s.newtab_show_recent !== false ? "1" : "0",
      s.newtab_show_status !== false ? "1" : "0",
      (state.bookmarks || []).length,
      (s.newtab_tiles || []).map(t => `${t.id}:${t.title}:${t.url}:${t.icon || ""}:${t.color || ""}:${lookupSiteFavicon(t.url) || ""}`).join(","),
    ].join("|");
    if (drawerSig === lastNtDrawerSig && body.childElementCount > 0) return;
    lastNtDrawerSig = drawerSig;

    document.querySelectorAll(".nt-drawer-tab").forEach(btn => {
      const isAct = btn.dataset.ntTab === ntDrawerTab;
      btn.classList.toggle("active", isAct);
      btn.setAttribute("aria-selected", isAct ? "true" : "false");
    });

    body.innerHTML = "";

    if (state.newtab_status) {
      const st = document.createElement("div");
      st.className = "nt-drawer-status";
      st.textContent = state.newtab_status;
      body.appendChild(st);
    }

    if (ntDrawerTab === "bg") {
      const wpMode = s.newtab_wallpaper_mode || "none";
      const hasImg = !!state.newtab_has_custom_wallpaper;
      const imgVer = state.newtab_wallpaper_version || 0;

      // Mode selector
      const isPhotoMode = wpMode === "gallery" || wpMode === "custom_image";
      const modeGroup = document.createElement("div");
      modeGroup.className = "nt-drawer-group";
      modeGroup.innerHTML = `<div class="nt-drawer-label"><span>Arrière-plan</span></div>`;
      const modeSeg = document.createElement("div");
      modeSeg.className = "nt-seg";
      [
        { id: "none", label: "Défaut", active: wpMode === "none" },
        { id: "solid", label: "Uni", active: wpMode === "solid" },
        { id: "gradient", label: "Dégradé", active: wpMode === "gradient" },
        { id: "gallery", label: "Photos", active: isPhotoMode },
      ].forEach(opt => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = "nt-seg-btn" + (opt.active ? " active" : "");
        b.textContent = opt.label;
        b.addEventListener("click", () => {
          if (opt.id === "gallery" && isPhotoMode) return;
          pushNewTabCustomization({ wallpaper_mode: opt.id });
        });
        modeSeg.appendChild(b);
      });
      modeGroup.appendChild(modeSeg);
      body.appendChild(modeGroup);

      if (wpMode === "gradient") {
        const gGroup = document.createElement("div");
        gGroup.className = "nt-drawer-group";
        gGroup.innerHTML = `<div class="nt-drawer-label"><span>Ambiances</span></div>`;
        const grid = document.createElement("div");
        grid.className = "nt-grad-grid";
        NEWTAB_GRADIENTS.forEach(g => {
          const sw = document.createElement("button");
          sw.type = "button";
          sw.className = "nt-grad-swatch" + (s.newtab_wallpaper_preset === g.id ? " active" : "");
          sw.dataset.tone = g.tone;
          sw.style.backgroundImage = g.bg;
          sw.innerHTML = `<span class="nt-grad-name">${g.label}</span>`;
          sw.addEventListener("click", () => {
            pushNewTabCustomization({ wallpaper_mode: "gradient", wallpaper_preset: g.id });
          });
          grid.appendChild(sw);
        });
        gGroup.appendChild(grid);
        body.appendChild(gGroup);
      } else if (wpMode === "solid") {
        const cGroup = document.createElement("div");
        cGroup.className = "nt-drawer-group";
        cGroup.innerHTML = `<div class="nt-drawer-label"><span>Couleur unie</span></div>`;
        const grid = document.createElement("div");
        grid.className = "nt-solid-grid";
        const curColor = (s.newtab_wallpaper_color || "#1e293b").toLowerCase();
        NEWTAB_SOLID_SWATCHES.forEach(hex => {
          const sw = document.createElement("button");
          sw.type = "button";
          sw.className = "nt-solid-swatch" + (curColor === hex ? " active" : "");
          sw.style.background = hex;
          sw.title = hex;
          sw.setAttribute("aria-label", `Couleur ${hex}`);
          sw.addEventListener("click", () => {
            pushNewTabCustomization({ wallpaper_mode: "solid", wallpaper_color: hex });
          });
          grid.appendChild(sw);
        });
        cGroup.appendChild(grid);

        const pickerRow = document.createElement("div");
        pickerRow.className = "nt-color-picker-row";
        const colorInp = document.createElement("input");
        colorInp.type = "color";
        colorInp.value = curColor;
        const hexLbl = document.createElement("span");
        hexLbl.className = "nt-color-hex";
        hexLbl.textContent = curColor;
        colorInp.addEventListener("input", () => {
          hexLbl.textContent = colorInp.value.toLowerCase();
          applyNewTabBackgroundVisual("solid", s.newtab_wallpaper_preset, s.newtab_wallpaper_gallery, colorInp.value, s.newtab_wallpaper_dim, s.newtab_wallpaper_blur, hasImg, imgVer, false);
        });
        colorInp.addEventListener("change", () => {
          pushNewTabCustomization({ wallpaper_mode: "solid", wallpaper_color: colorInp.value });
        });
        pickerRow.append(colorInp, hexLbl);
        cGroup.appendChild(pickerRow);
        body.appendChild(cGroup);
      } else if (isPhotoMode) {
        // Built-in royalty-free photo gallery
        const galGroup = document.createElement("div");
        galGroup.className = "nt-drawer-group";
        galGroup.innerHTML = `<div class="nt-drawer-label"><span>Galerie incluse</span><span class="nt-drawer-label-val">Libres de droits</span></div>`;
        const galGrid = document.createElement("div");
        galGrid.className = "nt-gallery-grid";
        const curGal = s.newtab_wallpaper_gallery || "alpine";
        NEWTAB_GALLERY.forEach(photo => {
          const cardBtn = document.createElement("button");
          cardBtn.type = "button";
          cardBtn.className = "nt-gallery-card" + (wpMode === "gallery" && curGal === photo.id ? " active" : "");
          cardBtn.title = photo.label;
          cardBtn.innerHTML = `<img src="/wallpapers/${photo.id}.webp?v=${NEWTAB_GALLERY_VER}" alt="${escapeHtml(photo.label)}" loading="lazy" /><span class="nt-gallery-caption">${escapeHtml(photo.label)}</span>`;
          cardBtn.addEventListener("click", () => {
            pushNewTabCustomization({ wallpaper_mode: "gallery", wallpaper_gallery: photo.id });
          });
          galGrid.appendChild(cardBtn);
        });
        galGroup.appendChild(galGrid);
        body.appendChild(galGroup);

        // User's local custom image section
        const imgGroup = document.createElement("div");
        imgGroup.className = "nt-drawer-group";
        imgGroup.innerHTML = `<div class="nt-drawer-label"><span>Image locale</span></div>`;
        if (hasImg && imgVer > 0) {
          const prev = document.createElement("div");
          prev.className = "nt-wp-preview-card" + (wpMode === "custom_image" ? " active" : "");
          prev.style.cursor = "pointer";
          prev.title = "Utiliser votre image locale";
          const img = document.createElement("img");
          img.src = `/newtab-wallpaper?v=${imgVer}`;
          img.alt = "Aperçu du fond d'écran";
          prev.appendChild(img);
          prev.addEventListener("click", () => {
            pushNewTabCustomization({ wallpaper_mode: "custom_image" });
          });
          imgGroup.appendChild(prev);

          const acts = document.createElement("div");
          acts.className = "nt-wp-actions";
          const changeBtn = document.createElement("button");
          changeBtn.type = "button";
          changeBtn.className = "btn-secondary";
          changeBtn.textContent = "Changer";
          changeBtn.addEventListener("click", openNewTabWallpaperPicker);
          const delBtn = document.createElement("button");
          delBtn.type = "button";
          delBtn.className = "btn-danger";
          delBtn.textContent = "Supprimer";
          delBtn.addEventListener("click", () => send({ cmd: "remove_new_tab_wallpaper_image" }));
          acts.append(changeBtn, delBtn);
          imgGroup.appendChild(acts);
        } else {
          const dz = document.createElement("div");
          dz.className = "nt-dropzone";
          dz.setAttribute("role", "button");
          dz.tabIndex = 0;
          dz.innerHTML = `
            ${iconSvg("image")}
            <div style="font-size:12px;font-weight:500;">Importer votre propre image</div>
            <div class="nt-dropzone-sub">Glisser-déposer ou cliquer · PNG, JPG, WebP, GIF, AVIF (max 12 Mo)</div>
          `;
          dz.addEventListener("click", openNewTabWallpaperPicker);
          dz.addEventListener("keydown", (e) => {
            if (e.key === "Enter" || e.key === " ") { e.preventDefault(); openNewTabWallpaperPicker(); }
          });
          dz.addEventListener("dragover", (e) => { e.preventDefault(); dz.classList.add("dragover"); });
          dz.addEventListener("dragleave", () => dz.classList.remove("dragover"));
          dz.addEventListener("drop", (e) => {
            e.preventDefault();
            dz.classList.remove("dragover");
            const f = e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files[0];
            if (f) triggerNewTabWallpaperFile(f);
          });
          imgGroup.appendChild(dz);
        }
        body.appendChild(imgGroup);
      }

      // Quick preview of gallery / local upload when on "Défaut" so discovery is immediate
      if (wpMode === "none") {
        const quickGal = document.createElement("div");
        quickGal.className = "nt-drawer-group";
        quickGal.innerHTML = `<div class="nt-drawer-label"><span>Aperçu de la galerie</span><span class="nt-drawer-label-val">Libres de droits</span></div>`;
        const galGrid = document.createElement("div");
        galGrid.className = "nt-gallery-grid";
        NEWTAB_GALLERY.forEach(photo => {
          const cardBtn = document.createElement("button");
          cardBtn.type = "button";
          cardBtn.className = "nt-gallery-card";
          cardBtn.title = photo.label;
          cardBtn.innerHTML = `<img src="/wallpapers/${photo.id}.webp?v=${NEWTAB_GALLERY_VER}" alt="${escapeHtml(photo.label)}" loading="lazy" /><span class="nt-gallery-caption">${escapeHtml(photo.label)}</span>`;
          cardBtn.addEventListener("click", () => {
            pushNewTabCustomization({ wallpaper_mode: "gallery", wallpaper_gallery: photo.id });
          });
          galGrid.appendChild(cardBtn);
        });
        quickGal.appendChild(galGrid);
        body.appendChild(quickGal);
      }

      // Dim & Blur sliders when a background is active
      if (wpMode !== "none") {
        const dimVal = Number.isFinite(s.newtab_wallpaper_dim) ? s.newtab_wallpaper_dim : 24;
        const dimGroup = document.createElement("div");
        dimGroup.className = "nt-drawer-group";
        const dimLbl = document.createElement("div");
        dimLbl.className = "nt-drawer-label";
        dimLbl.innerHTML = `<span>Voile de contraste</span><span class="nt-drawer-label-val">${dimVal} %</span>`;
        const dimRange = document.createElement("input");
        dimRange.type = "range";
        dimRange.className = "nt-range";
        dimRange.min = "0";
        dimRange.max = "80";
        dimRange.value = String(dimVal);
        dimRange.addEventListener("input", () => {
          const v = Number(dimRange.value);
          dimLbl.querySelector(".nt-drawer-label-val").textContent = `${v} %`;
          document.getElementById("newtab-view").style.setProperty("--nt-bg-dim", String(v / 100));
          clearTimeout(ntRangeSendTimer);
          ntRangeSendTimer = setTimeout(() => pushNewTabCustomization({ wallpaper_dim: v }), 150);
        });
        dimGroup.append(dimLbl, dimRange);
        body.appendChild(dimGroup);

        const blurVal = Number.isFinite(s.newtab_wallpaper_blur) ? s.newtab_wallpaper_blur : 0;
        const blurGroup = document.createElement("div");
        blurGroup.className = "nt-drawer-group";
        const blurLbl = document.createElement("div");
        blurLbl.className = "nt-drawer-label";
        blurLbl.innerHTML = `<span>Flou d'arrière-plan</span><span class="nt-drawer-label-val">${blurVal} px</span>`;
        const blurRange = document.createElement("input");
        blurRange.type = "range";
        blurRange.className = "nt-range";
        blurRange.min = "0";
        blurRange.max = "24";
        blurRange.value = String(blurVal);
        blurRange.addEventListener("input", () => {
          const v = Number(blurRange.value);
          blurLbl.querySelector(".nt-drawer-label-val").textContent = `${v} px`;
          const ntView = document.getElementById("newtab-view");
          ntView.dataset.ntBlurred = v > 0 ? "true" : "false";
          ntView.style.setProperty("--nt-bg-blur", `${v}px`);
          clearTimeout(ntRangeSendTimer);
          ntRangeSendTimer = setTimeout(() => pushNewTabCustomization({ wallpaper_blur: v }), 150);
        });
        blurGroup.append(blurLbl, blurRange);
        body.appendChild(blurGroup);
      }
      return;
    }

    if (ntDrawerTab === "tiles") {
      const src = s.newtab_tiles_source || "auto";
      const isCustom = src === "custom" || (src === "auto" && (s.newtab_tiles || []).length > 0);
      const tileStyle = s.newtab_tile_style || "compact";
      const cols = s.newtab_tile_columns || 4;

      // Source selector
      const srcGroup = document.createElement("div");
      srcGroup.className = "nt-drawer-group";
      srcGroup.innerHTML = `<div class="nt-drawer-label"><span>Source des tuiles</span></div>`;
      const srcSeg = document.createElement("div");
      srcSeg.className = "nt-seg";
      [
        { id: "custom", label: "Personnalisées", active: isCustom },
        { id: "bookmarks", label: "Favoris auto", active: !isCustom },
      ].forEach(opt => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = "nt-seg-btn" + (opt.active ? " active" : "");
        b.textContent = opt.label;
        b.addEventListener("click", () => pushNewTabCustomization({ tiles_source: opt.id }));
        srcSeg.appendChild(b);
      });
      srcGroup.appendChild(srcSeg);
      body.appendChild(srcGroup);

      // Style selector
      const stGroup = document.createElement("div");
      stGroup.className = "nt-drawer-group";
      stGroup.innerHTML = `<div class="nt-drawer-label"><span>Style des tuiles</span></div>`;
      const stSeg = document.createElement("div");
      stSeg.className = "nt-seg";
      [
        { id: "compact", label: "Compact" },
        { id: "cards", label: "Cartes" },
        { id: "icons", label: "Icônes" },
      ].forEach(opt => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = "nt-seg-btn" + (tileStyle === opt.id ? " active" : "");
        b.textContent = opt.label;
        b.addEventListener("click", () => pushNewTabCustomization({ tile_style: opt.id }));
        stSeg.appendChild(b);
      });
      stGroup.appendChild(stSeg);
      body.appendChild(stGroup);

      // Columns selector
      const colGroup = document.createElement("div");
      colGroup.className = "nt-drawer-group";
      colGroup.innerHTML = `<div class="nt-drawer-label"><span>Colonnes par ligne</span></div>`;
      const colSeg = document.createElement("div");
      colSeg.className = "nt-seg";
      [3, 4, 5, 6].forEach(n => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = "nt-seg-btn" + (cols === n ? " active" : "");
        b.textContent = String(n);
        b.addEventListener("click", () => pushNewTabCustomization({ tile_columns: n }));
        colSeg.appendChild(b);
      });
      colGroup.appendChild(colSeg);
      body.appendChild(colGroup);

      // Actions + custom tiles quick manager
      const actsGroup = document.createElement("div");
      actsGroup.className = "nt-drawer-group";
      const actsRow = document.createElement("div");
      actsRow.className = "nt-wp-actions";
      const addBtn = document.createElement("button");
      addBtn.type = "button";
      addBtn.className = "btn-primary";
      addBtn.textContent = "+ Ajouter une tuile";
      addBtn.addEventListener("click", () => openModal({ type: "nt_tile_add" }));
      actsRow.appendChild(addBtn);

      const refreshIconsBtn = document.createElement("button");
      refreshIconsBtn.type = "button";
      refreshIconsBtn.className = "btn-secondary";
      refreshIconsBtn.style.cssText = "flex:0 0 auto;padding:0 10px;gap:5px;";
      refreshIconsBtn.title = "Télécharger ou actualiser les favicons de vos tuiles";
      refreshIconsBtn.innerHTML = `${iconSvg("refresh", "icon-xs")}<span>Icônes</span>`;
      refreshIconsBtn.addEventListener("click", () => send({ cmd: "refresh_new_tab_tile_favicons", force: true }));
      actsRow.appendChild(refreshIconsBtn);
      actsGroup.appendChild(actsRow);

      if ((state.bookmarks || []).length > 0 || (isCustom && (s.newtab_tiles || []).length === 0)) {
        const subRow = document.createElement("div");
        subRow.className = "nt-wp-actions";
        if ((state.bookmarks || []).length > 0) {
          const impBtn = document.createElement("button");
          impBtn.type = "button";
          impBtn.className = "btn-secondary";
          impBtn.textContent = "Importer mes favoris";
          impBtn.title = "Copier vos favoris dans les tuiles personnalisées";
          impBtn.addEventListener("click", () => send({ cmd: "import_bookmarks_to_new_tab_tiles" }));
          subRow.appendChild(impBtn);
        }
        if (isCustom && (s.newtab_tiles || []).length === 0) {
          const defBtn = document.createElement("button");
          defBtn.type = "button";
          defBtn.className = "btn-secondary";
          defBtn.textContent = "Tuiles par défaut";
          defBtn.addEventListener("click", () => send({ cmd: "reset_new_tab_tiles" }));
          subRow.appendChild(defBtn);
        }
        actsGroup.appendChild(subRow);
      }

      const tiles = s.newtab_tiles || [];
      if (isCustom && tiles.length > 0) {
        const listLbl = document.createElement("div");
        listLbl.className = "nt-drawer-label";
        listLbl.innerHTML = `<span>Vos tuiles (${tiles.length}/24)</span><span class="nt-drawer-label-val">Glisser ou ↑↓</span>`;
        actsGroup.appendChild(listLbl);

        const list = document.createElement("div");
        list.className = "nt-drawer-tile-list";
        tiles.forEach((tile, idx) => {
          const row = document.createElement("div");
          row.className = "nt-drawer-tile-row";
          row.draggable = true;
          row.addEventListener("dragstart", (e) => {
            ntDragTileId = tile.id;
            row.classList.add("dragging");
            e.dataTransfer.effectAllowed = "move";
            e.dataTransfer.setData("text/plain", String(tile.id));
          });
          row.addEventListener("dragend", () => {
            ntDragTileId = null;
            row.classList.remove("dragging");
            list.querySelectorAll(".nt-drawer-tile-row.drop-target").forEach(el => el.classList.remove("drop-target"));
          });
          row.addEventListener("dragover", (e) => {
            if (ntDragTileId == null || ntDragTileId === tile.id) return;
            e.preventDefault();
            row.classList.add("drop-target");
          });
          row.addEventListener("dragleave", () => row.classList.remove("drop-target"));
          row.addEventListener("drop", (e) => {
            e.preventDefault();
            row.classList.remove("drop-target");
            if (ntDragTileId == null || ntDragTileId === tile.id) return;
            send({ cmd: "reorder_new_tab_tile", id: ntDragTileId, target_index: idx });
            ntDragTileId = null;
          });

          const badge = document.createElement("span");
          badge.className = "nt-link-mono";
          renderTileBadge(badge, tile.url, tile.title, tile.icon, tile.color);

          const info = document.createElement("div");
          info.className = "nt-drawer-tile-info";
          info.innerHTML = `<span class="nt-drawer-tile-name">${escapeHtml(tile.title)}</span><span class="nt-drawer-tile-url">${escapeHtml(cleanDisplayUrl(tile.url))}</span>`;
          const btns = document.createElement("div");
          btns.className = "nt-drawer-tile-acts";

          if (idx > 0) {
            const upBtn = document.createElement("button");
            upBtn.type = "button";
            upBtn.title = "Monter";
            upBtn.innerHTML = `<svg class="icon icon-xs" viewBox="0 0 24 24"><polyline points="18 15 12 9 6 15"/></svg>`;
            upBtn.addEventListener("click", () => send({ cmd: "reorder_new_tab_tile", id: tile.id, target_index: idx - 1 }));
            btns.appendChild(upBtn);
          }
          if (idx < tiles.length - 1) {
            const dnBtn = document.createElement("button");
            dnBtn.type = "button";
            dnBtn.title = "Descendre";
            dnBtn.innerHTML = `<svg class="icon icon-xs" viewBox="0 0 24 24"><polyline points="6 9 12 15 18 9"/></svg>`;
            dnBtn.addEventListener("click", () => send({ cmd: "reorder_new_tab_tile", id: tile.id, target_index: idx + 1 }));
            btns.appendChild(dnBtn);
          }

          const eBtn = document.createElement("button");
          eBtn.type = "button";
          eBtn.title = "Modifier";
          eBtn.innerHTML = iconSvg("edit", "icon-xs");
          eBtn.addEventListener("click", () => openModal({ type: "nt_tile_edit", tile }));
          const dBtn = document.createElement("button");
          dBtn.type = "button";
          dBtn.title = "Supprimer";
          dBtn.innerHTML = iconSvg("trash", "icon-xs");
          dBtn.addEventListener("click", () => send({ cmd: "remove_new_tab_tile", id: tile.id }));
          btns.append(eBtn, dBtn);
          row.append(badge, info, btns);
          list.appendChild(row);
        });
        actsGroup.appendChild(list);
      } else if (isCustom) {
        const hint = document.createElement("div");
        hint.className = "nt-drawer-status";
        hint.textContent = "Aucune tuile personnalisée. Ajoutez un site ou restaurez les tuiles par défaut.";
        actsGroup.appendChild(hint);
      } else {
        const hint = document.createElement("div");
        hint.className = "nt-drawer-status";
        hint.textContent = "Passez en mode Personnalisées ou cliquez sur + Ajouter pour modifier et réordonner vos tuiles.";
        actsGroup.appendChild(hint);
      }
      body.appendChild(actsGroup);
      return;
    }

    // Tab 3: Layout & widgets ("Affichage")
    const hm = s.newtab_header_mode || "brand";
    const hGroup = document.createElement("div");
    hGroup.className = "nt-drawer-group";
    hGroup.innerHTML = `<div class="nt-drawer-label"><span>En-tête</span></div>`;
    const hSeg = document.createElement("div");
    hSeg.className = "nt-seg";
    [
      { id: "brand", label: "Logo" },
      { id: "clock", label: "Horloge" },
      { id: "minimal", label: "Discret" },
      { id: "none", label: "Masqué" },
    ].forEach(opt => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "nt-seg-btn" + (hm === opt.id ? " active" : "");
      b.textContent = opt.label;
      b.addEventListener("click", () => pushNewTabCustomization({ header_mode: opt.id }));
      hSeg.appendChild(b);
    });
    hGroup.appendChild(hSeg);
    body.appendChild(hGroup);

    if (hm === "clock") {
      const clockGroup = document.createElement("div");
      clockGroup.className = "nt-drawer-group";
      const r24 = document.createElement("div");
      r24.className = "nt-drawer-toggle-row";
      r24.innerHTML = `<div class="nt-drawer-toggle-copy"><span class="nt-drawer-toggle-title">Format 24 heures</span></div>`;
      r24.appendChild(createToggleSwitch(s.newtab_clock_24h !== false, (v) => pushNewTabCustomization({ clock_24h: v })));
      clockGroup.appendChild(r24);

      const gLbl = document.createElement("div");
      gLbl.className = "nt-drawer-label";
      gLbl.innerHTML = `<span>Message d'accueil</span><span class="nt-drawer-label-val">Optionnel</span>`;
      const gInp = document.createElement("input");
      gInp.id = "nt-greeting-input";
      gInp.className = "text-input";
      gInp.maxLength = 60;
      gInp.placeholder = "Ex. Bonjour Alex (auto si vide)";
      gInp.value = s.newtab_greeting || "";
      let grTimer = null;
      gInp.addEventListener("input", () => {
        clearTimeout(grTimer);
        grTimer = setTimeout(() => pushNewTabCustomization({ greeting: gInp.value }), 280);
      });
      gInp.addEventListener("change", () => {
        clearTimeout(grTimer);
        pushNewTabCustomization({ greeting: gInp.value });
      });
      clockGroup.append(gLbl, gInp);
      body.appendChild(clockGroup);
    }

    const alGroup = document.createElement("div");
    alGroup.className = "nt-drawer-group";
    alGroup.innerHTML = `<div class="nt-drawer-label"><span>Position du contenu</span></div>`;
    const alSeg = document.createElement("div");
    alSeg.className = "nt-seg";
    [
      { id: "center", label: "Centré" },
      { id: "top", label: "En haut" },
    ].forEach(opt => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "nt-seg-btn" + ((s.newtab_layout_align || "center") === opt.id ? " active" : "");
      b.textContent = opt.label;
      b.addEventListener("click", () => pushNewTabCustomization({ layout_align: opt.id }));
      alSeg.appendChild(b);
    });
    alGroup.appendChild(alSeg);
    body.appendChild(alGroup);

    const blocksGroup = document.createElement("div");
    blocksGroup.className = "nt-drawer-group";
    blocksGroup.innerHTML = `<div class="nt-drawer-label"><span>Éléments visibles</span></div>`;
    [
      { prop: "show_search", val: s.newtab_show_search !== false, title: "Barre de recherche", hint: "Champ central de recherche et d'adresse" },
      { prop: "show_shortcuts", val: s.newtab_show_shortcuts !== false, title: "Tuiles & accès rapides", hint: "Grille de raccourcis personnalisables" },
      { prop: "show_recent", val: s.newtab_show_recent !== false, title: "Récemment visités", hint: "Dernières pages consultées" },
      { prop: "show_status", val: s.newtab_show_status !== false, title: "Ligne d'état mémoire", hint: "Onglets actifs, en veille et RAM" },
    ].forEach(item => {
      const row = document.createElement("div");
      row.className = "nt-drawer-toggle-row";
      row.innerHTML = `
        <div class="nt-drawer-toggle-copy">
          <span class="nt-drawer-toggle-title">${item.title}</span>
          <span class="nt-drawer-toggle-hint">${item.hint}</span>
        </div>
      `;
      row.appendChild(createToggleSwitch(item.val, (v) => pushNewTabCustomization({ [item.prop]: v })));
      blocksGroup.appendChild(row);
    });
    body.appendChild(blocksGroup);
  }

  function renderNewTabPlaces() {
    if (!state) return;
    const s = state.settings || {};
    const view = document.getElementById("newtab-view");
    const isPrivate = !!state.is_private;
    const showSearch = s.newtab_show_search !== false;
    const showShortcuts = s.newtab_show_shortcuts !== false;
    const showRecent = s.newtab_show_recent !== false;
    const showStatus = s.newtab_show_status !== false;
    const headerMode = isPrivate ? "brand" : (s.newtab_header_mode || "brand");
    const layoutAlign = isPrivate ? "center" : (s.newtab_layout_align || "center");
    const tileStyle = s.newtab_tile_style || "compact";
    const tileCols = Math.max(3, Math.min(6, Number(s.newtab_tile_columns) || 4));
    const tilesSource = s.newtab_tiles_source || "auto";
    const customTiles = Array.isArray(s.newtab_tiles) ? s.newtab_tiles : [];

    // Apply wallpaper, alignment, columns & drawer class
    applyNewTabBackgroundVisual(
      s.newtab_wallpaper_mode,
      s.newtab_wallpaper_preset,
      s.newtab_wallpaper_gallery,
      s.newtab_wallpaper_color,
      s.newtab_wallpaper_dim,
      s.newtab_wallpaper_blur,
      !!state.newtab_has_custom_wallpaper,
      state.newtab_wallpaper_version || 0,
      isPrivate
    );
    if (view) {
      view.dataset.ntAlign = layoutAlign;
      view.dataset.ntCols = String(tileCols);
      view.style.setProperty("--nt-cols", String(tileCols));
      view.classList.toggle("nt-drawer-open", ntDrawerOpen && !isPrivate);
    }

    // Header modes: brand / clock / minimal / none
    const headerSlot = document.getElementById("nt-header-slot");
    const brandBlock = document.getElementById("nt-brand-block");
    const clockBlock = document.getElementById("nt-clock-block");
    const clockTimeEl = document.getElementById("nt-clock-time");
    const clockSubEl = document.getElementById("nt-clock-sub");
    if (headerSlot && brandBlock && clockBlock) {
      headerSlot.classList.toggle("hidden", headerMode === "none");
      brandBlock.style.display = headerMode === "brand" ? "flex" : "none";
      clockBlock.style.display = (headerMode === "clock" || headerMode === "minimal") ? "flex" : "none";
      if (clockTimeEl) clockTimeEl.style.display = headerMode === "clock" ? "" : "none";
      if (clockSubEl) clockSubEl.style.display = headerMode === "clock" ? "" : "none";
    }
    syncNewTabClockTimer(headerMode === "clock");

    const searchFormEl = document.getElementById("nt-search-form");
    if (searchFormEl) searchFormEl.style.display = showSearch ? "" : "none";
    const shortcutsSecEl = document.getElementById("nt-shortcuts-section");
    if (shortcutsSecEl) shortcutsSecEl.style.display = showShortcuts ? "" : "none";
    const footerStatusEl = document.querySelector(".nt-footer-status");
    if (footerStatusEl) footerStatusEl.style.display = showStatus ? "" : "none";

    const shortcutsEl = document.getElementById("nt-shortcuts");
    const shortcutsLbl = document.getElementById("nt-shortcuts-lbl");
    const addHeadBtn = document.getElementById("nt-add-tile-head");
    const bookmarks = state.bookmarks || [];
    const recent = state.recent_history || [];

    const useCustom = tilesSource === "custom" || (tilesSource === "auto" && customTiles.length > 0);
    const useBookmarks = !useCustom && (tilesSource === "bookmarks" || bookmarks.length > 0);
    const maxBookmarkTiles = Math.max(8, tileCols * 2);

    const resolvedTiles = useCustom
      ? customTiles.map(t => ({ id: t.id, url: t.url, label: t.title, icon: t.icon || null, color: t.color || null, editable: true }))
      : useBookmarks
        ? bookmarks.slice(0, maxBookmarkTiles).map(b => ({ id: null, url: b.url, label: b.title, icon: null, color: null, editable: false }))
        : NEWTAB_STARTER_TILES.map(t => ({ id: null, url: t.url, label: t.title, icon: null, color: null, editable: false }));

    if (addHeadBtn) {
      addHeadBtn.style.display = (!isPrivate && tilesSource !== "bookmarks" && customTiles.length < 24) ? "" : "none";
    }

    const ntSig =
      `${showSearch}|${showShortcuts}|${showRecent}|${showStatus}|${tileStyle}|${tileCols}|${tilesSource}|${headerMode}|${layoutAlign}::` +
      resolvedTiles.map(t => `${t.id || ""}|${t.label}|${t.url}|${t.icon || ""}|${t.color || ""}|${lookupSiteFavicon(t.url) || ""}`).join("\n") +
      "::" +
      recent.map(h => `${h.url}|${h.title}|${lookupSiteFavicon(h.url) || ""}`).join("\n");

    if (ntDrawerOpen && !isPrivate) {
      renderNewTabCustomizeDrawer();
    }

    if (ntSig === lastNewTabSig && (shortcutsEl.childElementCount > 0 || resolvedTiles.length === 0)) return;
    lastNewTabSig = ntSig;
    shortcutsEl.dataset.tileStyle = tileStyle;
    shortcutsEl.innerHTML = "";

    if (shortcutsLbl) {
      shortcutsLbl.textContent = useCustom
        ? "Mes tuiles"
        : (useBookmarks ? "Favoris" : "Accès rapides");
    }

    resolvedTiles.forEach((item, idx) => {
      const wrap = document.createElement("div");
      wrap.className = "nt-tile-wrap";
      if (item.editable && item.id != null) {
        wrap.draggable = true;
        wrap.dataset.tileId = String(item.id);
        wrap.dataset.tileIndex = String(idx);
        wrap.addEventListener("dragstart", (e) => {
          ntDragTileId = item.id;
          wrap.classList.add("dragging");
          e.dataTransfer.effectAllowed = "move";
          e.dataTransfer.setData("text/plain", String(item.id));
        });
        wrap.addEventListener("dragend", () => {
          ntDragTileId = null;
          wrap.classList.remove("dragging");
          shortcutsEl.querySelectorAll(".nt-tile-wrap.drop-target").forEach(el => el.classList.remove("drop-target"));
        });
        wrap.addEventListener("dragover", (e) => {
          if (ntDragTileId == null || ntDragTileId === item.id) return;
          e.preventDefault();
          e.dataTransfer.dropEffect = "move";
          wrap.classList.add("drop-target");
        });
        wrap.addEventListener("dragleave", () => wrap.classList.remove("drop-target"));
        wrap.addEventListener("drop", (e) => {
          e.preventDefault();
          wrap.classList.remove("drop-target");
          if (ntDragTileId == null || ntDragTileId === item.id) return;
          send({ cmd: "reorder_new_tab_tile", id: ntDragTileId, target_index: idx });
          ntDragTileId = null;
        });
      }

      const a = document.createElement("a");
      a.className = "nt-link";
      a.href = item.url;
      a.draggable = false;
      a.title = `${item.label}\n${item.url}`;
      const mono = document.createElement("span");
      mono.className = "nt-link-mono";
      renderTileBadge(mono, item.url, item.label, item.icon, item.color);
      const lbl = document.createElement("span");
      lbl.className = "nt-link-label";
      lbl.textContent = item.label;
      a.append(mono, lbl);

      a.addEventListener("contextmenu", (e) => {
        if (isPrivate) return;
        e.preventDefault();
        openModal({
          type: "nt_tile_menu",
          tile: { id: item.id, title: item.label, url: item.url, icon: item.icon, color: item.color, editable: item.editable },
          anchorRect: { left: e.clientX, top: e.clientY, right: e.clientX, bottom: e.clientY },
        });
      });

      wrap.appendChild(a);

      if (!isPrivate) {
        const menuBtn = document.createElement("button");
        menuBtn.type = "button";
        menuBtn.className = "nt-tile-menu-btn";
        menuBtn.title = item.editable ? "Options de la tuile" : "Actions";
        menuBtn.setAttribute("aria-label", `Actions pour ${item.label}`);
        menuBtn.innerHTML = iconSvg("dots", "icon-xs");
        menuBtn.addEventListener("click", (e) => {
          e.preventDefault();
          e.stopPropagation();
          openModal({
            type: "nt_tile_menu",
            tile: { id: item.id, title: item.label, url: item.url, icon: item.icon, color: item.color, editable: item.editable },
            anchorRect: menuBtn.getBoundingClientRect(),
          });
        });
        wrap.appendChild(menuBtn);
      }

      shortcutsEl.appendChild(wrap);
    });

    // Subtle "+ Ajouter" tile in custom & auto modes (up to 24 tiles)
    if (!isPrivate && tilesSource !== "bookmarks" && customTiles.length < 24) {
      const addWrap = document.createElement("div");
      addWrap.className = "nt-tile-wrap";
      const addTile = document.createElement("button");
      addTile.type = "button";
      addTile.className = "nt-link nt-tile-add";
      addTile.title = "Ajouter une tuile";
      addTile.innerHTML = `
        <span class="nt-link-mono">${iconSvg("plus", "icon-xs")}</span>
        <span class="nt-link-label">Ajouter</span>
      `;
      addTile.addEventListener("click", () => openModal({ type: "nt_tile_add" }));
      addWrap.appendChild(addTile);
      shortcutsEl.appendChild(addWrap);
    }

    // Recent history chips
    const recentWrap = document.getElementById("nt-recent-wrap");
    const recentList = document.getElementById("nt-recent-list");
    recentWrap.classList.toggle("visible", showRecent && recent.length > 0);
    recentList.innerHTML = "";
    recent.forEach(h => {
      const a = document.createElement("a");
      a.className = "nt-recent-chip";
      a.href = h.url;
      a.title = `${h.title}\n${h.url}`;
      const badge = document.createElement("span");
      badge.className = "bm-bar-letter";
      applyFaviconToBadge(badge, lookupSiteFavicon(h.url), urlHostLetter(h.url, h.title));
      const label = document.createElement("span");
      label.className = "nt-recent-lbl";
      label.textContent = h.title || cleanDisplayUrl(h.url);
      a.append(badge, label);
      a.addEventListener("mousedown", (e) => {
        if (e.button === 1) e.preventDefault();
      });
      a.addEventListener("click", (e) => {
        e.preventDefault();
        openUrlWithDisposition(h.url, linkDispositionFromEvent(e));
      });
      a.addEventListener("auxclick", (e) => {
        if (e.button === 1) {
          e.preventDefault();
          openUrlWithDisposition(h.url, linkDispositionFromEvent(e));
        }
      });
      recentList.appendChild(a);
    });
  }

