  const PALETTE_AND_FEATURE_MODAL_TYPES = new Set([
    "command_palette",
    "tab_search",
    "nt_tile_menu",
    "nt_tile_add",
    "nt_tile_edit",
    "confirm_close_window",
    "ext_puzzle",
    "ext_item_menu",
    "split_layout_picker",
    "split_pane_picker",
    "windows",
  ]);

  /* ================= MODALS & UNIFIED APP MENU ================= */
  function renderModal() {
    const backdrop = document.getElementById("modal-backdrop");
    const card = document.getElementById("modal-card");
    if (!activeModal || !state) {
      backdrop.classList.remove("open", "anchored");
      card.classList.remove("popover", "ws-modal");
      return;
    }

    const isPopover = activeModal.type === "app_menu";
    const isPalette = activeModal.type === "command_palette" || activeModal.type === "tab_search";
    backdrop.classList.add("open");
    backdrop.classList.toggle("anchored", isPopover);
    backdrop.classList.toggle("cmd-palette-backdrop", isPalette);
    card.classList.toggle("popover", isPopover);
    card.classList.toggle("cmd-palette-card", isPalette);
    card.classList.remove("ws-modal");
    card.style.maxWidth = "";
    card.innerHTML = "";

    const header = (title) => {
      const h = document.createElement("div");
      h.className = "modal-header";
      const t = document.createElement("h2");
      t.className = "modal-title";
      t.textContent = title;
      const x = document.createElement("button");
      x.className = "icon-btn";
      x.setAttribute("aria-label", "Fermer");
      x.innerHTML = iconSvg("x", "icon-sm");
      x.addEventListener("click", closeModal);
      h.append(t, x);
      return h;
    };

    const addMenuRow = (parent, { icon, label, kbd, danger, onClick }) => {
      const b = document.createElement("button");
      b.className = "menu-item" + (danger ? " danger" : "");
      b.innerHTML = `${iconSvg(icon, "icon-sm")}<span>${escapeHtml(label)}</span>${kbd ? `<span class="menu-kbd">${escapeHtml(kbd)}</span>` : ""}`;
      b.addEventListener("click", onClick);
      parent.appendChild(b);
      return b;
    };

    if (activeModal.type === "app_menu") {
      const brandHead = document.createElement("div");
      brandHead.className = "app-menu-brand";
      const brandImg = document.createElement("img");
      brandImg.src = "/logo.png";
      brandImg.alt = "Chromanion";
      const brandInfo = document.createElement("div");
      brandInfo.className = "app-menu-brand-info";
      const brandName = document.createElement("div");
      brandName.className = "app-menu-brand-name";
      brandName.textContent = "Chromanion";
      const brandSub = document.createElement("div");
      brandSub.className = "app-menu-brand-sub";
      brandSub.textContent = state.is_private
        ? "Navigation privée"
        : `v${state.app_version || "0.1.0"}`;
      brandInfo.append(brandName, brandSub);
      const quickSettings = document.createElement("button");
      quickSettings.className = "app-menu-quick-settings";
      quickSettings.title = "Ouvrir les paramètres (Ctrl+,)";
      quickSettings.innerHTML = `${iconSvg("settings", "icon-xs")}<span>Paramètres</span>`;
      quickSettings.addEventListener("click", () => {
        closeModal();
        send({ cmd: "open_settings", section: "resources" });
      });
      brandHead.append(brandImg, brandInfo, quickSettings);
      card.appendChild(brandHead);

      const list = document.createElement("div");
      list.className = "menu-list";

      addMenuRow(list, {
        icon: "plus",
        label: "Nouvel onglet",
        kbd: "Ctrl+T",
        onClick: () => { closeModal(); send({ cmd: "new_tab" }); },
      });
      addMenuRow(list, {
        icon: "window",
        label: "Nouvelle fenêtre",
        kbd: "Ctrl+N",
        onClick: () => { closeModal(); send({ cmd: "new_window", private: false }); },
      });
      addMenuRow(list, {
        icon: "shield",
        label: "Nouvelle fenêtre privée",
        kbd: "Ctrl+Shift+N",
        onClick: () => { closeModal(); send({ cmd: "new_window", private: true }); },
      });

      const d1 = document.createElement("div");
      d1.className = "ws-divider";
      list.appendChild(d1);

      addMenuRow(list, {
        icon: "star",
        label: "Favoris",
        kbd: "Ctrl+Shift+O",
        onClick: () => { closeModal(); send({ cmd: "open_bookmarks" }); },
      });
      addMenuRow(list, {
        icon: "layout",
        label: state.settings.show_bookmarks_bar ? "Masquer la barre de favoris" : "Afficher la barre de favoris",
        kbd: "Ctrl+Shift+B",
        onClick: () => { closeModal(); send({ cmd: "set_show_bookmarks_bar", show: !state.settings.show_bookmarks_bar }); },
      });
      addMenuRow(list, {
        icon: "clock",
        label: "Historique",
        kbd: "Ctrl+H",
        onClick: () => { closeModal(); send({ cmd: "open_history" }); },
      });
      addMenuRow(list, {
        icon: "download",
        label: state.active_downloads > 0 ? `Téléchargements (${state.active_downloads})` : "Téléchargements",
        kbd: "Ctrl+J",
        onClick: () => { closeModal(); send({ cmd: "open_downloads" }); },
      });
      const pwMenuCount = (state.passwords || []).length;
      addMenuRow(list, {
        icon: "key",
        label: pwMenuCount > 0 ? `Mots de passe (${pwMenuCount})` : "Mots de passe",
        onClick: () => { closeModal(); send({ cmd: "open_passwords" }); },
      });
      if (!state.is_private) {
        addMenuRow(list, {
          icon: "puzzle",
          label: "Extensions",
          onClick: () => { closeModal(); send({ cmd: "open_settings", section: "extensions" }); },
        });
      }

      const d2 = document.createElement("div");
      d2.className = "ws-divider";
      list.appendChild(d2);

      // Quick inline layout + theme switchers
      const quickBlock = document.createElement("div");
      quickBlock.className = "menu-inline-block";

      const lHead = document.createElement("div");
      lHead.className = "menu-inline-head";
      lHead.textContent = "Disposition";
      const lSeg = document.createElement("div");
      lSeg.className = "segmented full";
      [
        { id: "left", label: "Gauche" },
        { id: "right", label: "Droite" },
        { id: "top", label: "Haut" },
      ].forEach(opt => {
        const b = document.createElement("button");
        b.className = "seg-btn" + (state.settings.layout === opt.id ? " active" : "");
        b.textContent = opt.label;
        b.addEventListener("click", () => send({ cmd: "set_layout", layout: opt.id }));
        lSeg.appendChild(b);
      });

      const wsHead = document.createElement("div");
      wsHead.className = "menu-inline-head";
      wsHead.style.marginTop = "4px";
      wsHead.textContent = "Espaces";
      const wsSeg = document.createElement("div");
      wsSeg.className = "segmented full";
      const curWsMode = state.settings.workspace_display || "selector";
      [
        { id: "selector", label: "Sélecteur" },
        { id: "sidebar", label: "Barre d'icônes" },
      ].forEach(opt => {
        const b = document.createElement("button");
        b.className = "seg-btn" + (curWsMode === opt.id ? " active" : "");
        b.textContent = opt.label;
        b.addEventListener("click", () => send({ cmd: "set_workspace_display", display: opt.id }));
        wsSeg.appendChild(b);
      });

      const tHead = document.createElement("div");
      tHead.className = "menu-inline-head";
      tHead.style.marginTop = "4px";
      tHead.textContent = "Thème";
      const tSeg = document.createElement("div");
      tSeg.className = "segmented full";
      [
        { id: "system", label: "Auto" },
        { id: "light", label: "Clair" },
        { id: "dark", label: "Sombre" },
      ].forEach(opt => {
        const b = document.createElement("button");
        b.className = "seg-btn" + (state.settings.theme === opt.id ? " active" : "");
        b.textContent = opt.label;
        b.addEventListener("click", () => send({ cmd: "set_theme", theme: opt.id }));
        tSeg.appendChild(b);
      });

      quickBlock.append(lHead, lSeg, wsHead, wsSeg, tHead, tSeg);
      list.appendChild(quickBlock);

      const d3 = document.createElement("div");
      d3.className = "ws-divider";
      list.appendChild(d3);

      const ramTxt = state.ram_mb > 0 ? `${state.ram_mb} Mo` : `${state.loaded_tabs} actif${state.loaded_tabs > 1 ? "s" : ""}`;
      addMenuRow(list, {
        icon: "cpu",
        label: "Ressources & mémoire",
        kbd: ramTxt,
        onClick: () => { closeModal(); send({ cmd: "open_settings", section: "resources" }); },
      });
      if (state.loaded_tabs > (state.active_is_internal ? 0 : 1)) {
        addMenuRow(list, {
          icon: "moon",
          label: "Mettre les onglets en veille",
          onClick: () => { closeModal(); send({ cmd: "unload_other_tabs" }); },
        });
      }
      addMenuRow(list, {
        icon: "settings",
        label: "Paramètres",
        kbd: "Ctrl+,",
        onClick: () => { closeModal(); send({ cmd: "open_settings", section: "resources" }); },
      });
      addMenuRow(list, {
        icon: "info",
        label: "À propos de Chromanion",
        kbd: `v${state.app_version || "0.1.0"}`,
        onClick: () => { closeModal(); send({ cmd: "open_about" }); },
      });
      addMenuRow(list, {
        icon: "x",
        label: "Fermer la fenêtre",
        kbd: "Ctrl+Shift+W",
        danger: true,
        onClick: () => { closeModal(); send({ cmd: "close_window" }); },
      });

      card.appendChild(list);
      return;
    }

    if (activeModal.type === "ws_picker") {
      card.appendChild(header("Espaces"));
      const list = document.createElement("div");
      list.className = "menu-list";
      state.workspaces.forEach(w => {
        const b = document.createElement("button");
        b.className = "ws-item" + (w.id === state.active_workspace_id ? " active" : "");
        const chk = document.createElement("span");
        chk.className = "ws-item-check";
        if (w.id === state.active_workspace_id) chk.innerHTML = iconSvg("check", "icon-xs");
        const dot = document.createElement("span");
        dot.className = "ws-dot";
        dot.style.background = colorVar(w.color);
        const ic = document.createElement("span");
        ic.className = "ws-icon";
        renderWorkspaceIcon(ic, w.icon, "icon-sm");
        if (w.icon.startsWith("svg:")) ic.style.color = colorVar(w.color);
        const nm = document.createElement("span");
        nm.className = "ws-name";
        nm.textContent = w.name;
        const ct = document.createElement("span");
        ct.className = "ws-count";
        ct.textContent = `${w.tabs.length} onglet${w.tabs.length > 1 ? "s" : ""}`;
        b.append(chk, dot, ic, nm, ct);
        b.addEventListener("click", () => {
          send({ cmd: "switch_workspace", workspace_id: w.id });
          closeModal();
        });
        list.appendChild(b);
      });
      card.appendChild(list);

      const dispWrap = document.createElement("div");
      dispWrap.innerHTML = `<span class="field-label">Affichage des espaces</span>`;
      const dispSeg = document.createElement("div");
      dispSeg.className = "segmented full";
      const curDisp = state.settings.workspace_display || "selector";
      [
        { id: "selector", label: "Sélecteur compact" },
        { id: "sidebar", label: "Barre d'icônes (Opera GX)" },
      ].forEach(opt => {
        const b = document.createElement("button");
        b.className = "seg-btn" + (curDisp === opt.id ? " active" : "");
        b.textContent = opt.label;
        b.addEventListener("click", () => {
          send({ cmd: "set_workspace_display", display: opt.id });
          closeModal();
        });
        dispSeg.appendChild(b);
      });
      dispWrap.appendChild(dispSeg);
      card.appendChild(dispWrap);

      const foot = document.createElement("div");
      foot.className = "modal-footer";
      const cur = activeWorkspace();
      if (cur && state.workspaces.length > 1) {
        const del = document.createElement("button");
        del.className = "btn-danger";
        del.style.marginRight = "auto";
        del.textContent = "Supprimer";
        del.addEventListener("click", () => {
          send({ cmd: "delete_workspace", workspace_id: cur.id });
          closeModal();
        });
        foot.appendChild(del);
      }
      if (cur) {
        const edit = document.createElement("button");
        edit.className = "btn-secondary";
        edit.textContent = "Personnaliser";
        edit.addEventListener("click", () => openModal({ type: "ws_edit", workspace_id: cur.id }));
        foot.appendChild(edit);
      }
      const create = document.createElement("button");
      create.className = "btn-primary";
      create.innerHTML = `${iconSvg("plus", "icon-xs")}<span>Nouvel espace</span>`;
      create.addEventListener("click", () => openModal({ type: "ws_create" }));
      foot.appendChild(create);
      card.appendChild(foot);
      return;
    }

    if (activeModal.type === "ws_item_menu") {
      const target = state.workspaces.find(w => w.id === activeModal.workspace_id);
      if (!target) { closeModal(); return; }
      const h = document.createElement("div");
      h.className = "modal-header";
      const tWrap = document.createElement("div");
      tWrap.style.cssText = "display:inline-flex;align-items:center;gap:8px;min-width:0;";
      const hDot = document.createElement("span");
      hDot.className = "ws-dot";
      hDot.style.background = colorVar(target.color);
      const hIc = document.createElement("span");
      hIc.className = "ws-icon";
      renderWorkspaceIcon(hIc, target.icon, "icon-sm");
      if (target.icon.startsWith("svg:")) hIc.style.color = colorVar(target.color);
      const hTitle = document.createElement("h2");
      hTitle.className = "modal-title";
      hTitle.textContent = target.name;
      tWrap.append(hDot, hIc, hTitle);
      const xBtn = document.createElement("button");
      xBtn.className = "icon-btn";
      xBtn.setAttribute("aria-label", "Fermer");
      xBtn.innerHTML = iconSvg("x", "icon-sm");
      xBtn.addEventListener("click", closeModal);
      h.append(tWrap, xBtn);
      card.appendChild(h);

      const list = document.createElement("div");
      list.className = "menu-list";

      if (target.id !== state.active_workspace_id) {
        addMenuRow(list, {
          icon: "arrowUpRight",
          label: "Ouvrir cet espace",
          onClick: () => {
            send({ cmd: "switch_workspace", workspace_id: target.id });
            closeModal();
          },
        });
      }

      addMenuRow(list, {
        icon: "edit",
        label: "Personnaliser (nom, icône, couleur)…",
        onClick: () => openModal({ type: "ws_edit", workspace_id: target.id }),
      });

      if (state.workspaces.length > 1) {
        addMenuRow(list, {
          icon: "trash",
          label: "Supprimer cet espace",
          danger: true,
          onClick: () => {
            send({ cmd: "delete_workspace", workspace_id: target.id });
            closeModal();
          },
        });
      }

      const sep = document.createElement("div");
      sep.className = "ws-divider";
      list.appendChild(sep);

      addMenuRow(list, {
        icon: "layout",
        label: "Revenir au sélecteur compact d'espaces",
        onClick: () => {
          send({ cmd: "set_workspace_display", display: "selector" });
          closeModal();
        },
      });

      card.appendChild(list);
      return;
    }

    if (activeModal.type === "ws_create" || activeModal.type === "ws_edit") {
      const isEdit = activeModal.type === "ws_edit";
      const target = isEdit ? state.workspaces.find(w => w.id === activeModal.workspace_id) : null;
      let draftName = activeModal.draftName ?? (target ? target.name : "");
      let draftColor = activeModal.draftColor ?? (target ? target.color : COLORS[state.workspaces.length % COLORS.length].id);
      let draftIcon = activeModal.draftIcon ?? (target ? target.icon : "svg:globe");
      let iconCategory = activeModal.iconCategory ?? (String(draftIcon).startsWith("svg:") ? "svg" : "general");
      let iconSearch = activeModal.iconSearch ?? "";

      card.classList.add("ws-modal");

      const head = header(isEdit ? "Personnaliser l'espace" : "Nouvel espace");
      head.classList.remove("modal-header");
      head.classList.add("ws-modal-head");
      card.appendChild(head);

      const body = document.createElement("div");
      body.className = "ws-modal-body";

      // Live dual preview (mini Opera GX rail tile + compact selector pill)
      const previewBar = document.createElement("div");
      previewBar.className = "ws-preview-bar";
      const previewSlot = document.createElement("div");
      previewSlot.className = "ws-preview-rail-slot";
      const previewRail = document.createElement("div");
      previewRail.className = "ws-preview-rail";
      previewSlot.appendChild(previewRail);

      const previewPill = document.createElement("div");
      previewPill.className = "ws-preview-pill";
      const previewDot = document.createElement("span");
      previewDot.className = "ws-dot";
      const previewPillIcon = document.createElement("span");
      previewPillIcon.className = "ws-icon";
      const previewPillName = document.createElement("span");
      previewPillName.className = "ws-preview-pill-name";
      previewPill.append(previewDot, previewPillIcon, previewPillName);

      const previewHex = document.createElement("span");
      previewHex.className = "ws-preview-hex";
      previewBar.append(previewSlot, previewPill, previewHex);
      body.appendChild(previewBar);

      // Name field
      const nameDiv = document.createElement("div");
      nameDiv.innerHTML = `<span class="field-label">Nom</span>`;
      const nameInput = document.createElement("input");
      nameInput.className = "text-input";
      nameInput.placeholder = "Travail, Gaming, Recherche, Perso…";
      nameInput.value = draftName;
      nameDiv.appendChild(nameInput);
      body.appendChild(nameDiv);

      // Color presets + native Color Picker + Hex input
      const colDiv = document.createElement("div");
      colDiv.innerHTML = `<span class="field-label">Couleur d'accent</span>`;
      const colGrid = document.createElement("div");
      colGrid.className = "color-grid";
      const swatchButtons = [];
      COLORS.forEach(c => {
        const sw = document.createElement("button");
        sw.type = "button";
        sw.className = "color-swatch";
        sw.dataset.colorId = c.id;
        sw.style.background = c.css;
        sw.title = c.label;
        sw.setAttribute("aria-label", c.label);
        colGrid.appendChild(sw);
        swatchButtons.push(sw);
      });

      const customColRow = document.createElement("div");
      customColRow.className = "color-custom-row";
      const pickerWrap = document.createElement("label");
      pickerWrap.className = "color-picker-btn";
      pickerWrap.title = "Ouvrir le sélecteur de couleur personnalisée";
      const pickerDot = document.createElement("span");
      pickerDot.className = "color-picker-dot";
      const colorInput = document.createElement("input");
      colorInput.type = "color";
      colorInput.className = "color-picker-native";
      colorInput.setAttribute("aria-label", "Choisir une couleur personnalisée");
      pickerWrap.append(pickerDot, colorInput);

      const customColLbl = document.createElement("span");
      customColLbl.className = "color-custom-label";
      customColLbl.textContent = "Couleur personnalisée";

      const hexWrap = document.createElement("div");
      hexWrap.className = "color-hex-wrap";
      const hexChip = document.createElement("span");
      hexChip.className = "color-hex-chip";
      const hexInput = document.createElement("input");
      hexInput.type = "text";
      hexInput.className = "color-hex-input";
      hexInput.maxLength = 7;
      hexInput.placeholder = "#60A5FA";
      hexInput.spellcheck = false;
      hexInput.setAttribute("aria-label", "Code couleur hexadécimal");
      hexWrap.append(hexChip, hexInput);

      customColRow.append(pickerWrap, customColLbl, hexWrap);
      colDiv.append(colGrid, customColRow);
      body.appendChild(colDiv);

      // Categorized icon picker (42 SVG vector icons + 96 emojis + live search + custom input)
      const icDiv = document.createElement("div");
      icDiv.innerHTML = `<span class="field-label">Icône de l'espace</span>`;

      const icTop = document.createElement("div");
      icTop.className = "icon-picker-top";

      const searchWrap = document.createElement("div");
      searchWrap.className = "icon-search-wrap";
      searchWrap.innerHTML = iconSvg("search", "icon-xs");
      const iconSearchInput = document.createElement("input");
      iconSearchInput.type = "text";
      iconSearchInput.placeholder = "Rechercher (code, jeu, musique, banque, fusée…)";
      iconSearchInput.value = iconSearch;
      searchWrap.appendChild(iconSearchInput);

      const catTabs = document.createElement("div");
      catTabs.className = "icon-cat-tabs";
      const categories = [
        { id: "svg", label: "Icônes" },
        ...WS_EMOJI_CATEGORIES.map(c => ({ id: c.id, label: c.label })),
      ];
      const catTabButtons = [];
      categories.forEach(cat => {
        const tb = document.createElement("button");
        tb.type = "button";
        tb.className = "icon-cat-tab";
        tb.dataset.catId = cat.id;
        tb.textContent = cat.label;
        catTabs.appendChild(tb);
        catTabButtons.push(tb);
      });

      const icGrid = document.createElement("div");
      icGrid.className = "emoji-grid";

      const customRow = document.createElement("div");
      customRow.className = "icon-custom-row";
      const customEmoji = document.createElement("input");
      customEmoji.className = "text-input";
      customEmoji.placeholder = "Autre emoji (Win + .) ou 1–2 initiales";
      customEmoji.maxLength = 12;
      customEmoji.value = WS_BUILT_IN_ICONS.has(String(draftIcon)) ? "" : normalizeWorkspaceIconDisplay(draftIcon).text;
      customEmoji.addEventListener("focus", () => customEmoji.select());
      customRow.appendChild(customEmoji);

      icTop.append(searchWrap, catTabs, icGrid);
      icDiv.append(icTop, customRow);
      body.appendChild(icDiv);
      card.appendChild(body);

      const syncPreviewAndColors = (skipHexSync = false) => {
        const cssCol = colorVar(draftColor);
        const hexCol = resolveColorToHex(draftColor);
        const isCustomHex = isValidHexColor(draftColor);
        const isSvgIcon = String(draftIcon || "").startsWith("svg:");

        card.style.setProperty("--preview-color", cssCol);
        previewBar.style.setProperty("--preview-color", cssCol);
        previewDot.style.background = cssCol;
        previewDot.style.display = isSvgIcon ? "none" : "";
        renderWorkspaceIcon(previewRail, draftIcon);
        renderWorkspaceIcon(previewPillIcon, draftIcon, "icon-sm");
        previewPillName.textContent = (draftName || "").trim() || (isEdit && target ? target.name : "Nouvel espace");
        previewHex.textContent = hexCol.toUpperCase();

        swatchButtons.forEach(sw => {
          sw.classList.toggle("active", sw.dataset.colorId === draftColor);
        });
        pickerWrap.classList.toggle("active", isCustomHex);
        pickerDot.style.background = hexCol;
        hexChip.style.background = hexCol;
        if (colorInput.value.toLowerCase() !== hexCol.toLowerCase()) {
          colorInput.value = hexCol;
        }
        if (!skipHexSync) {
          hexInput.value = hexCol.toUpperCase();
          hexWrap.classList.remove("invalid");
        }
      };

      const renderIconGrid = () => {
        catTabButtons.forEach(tb => {
          tb.classList.toggle("active", !iconSearch.trim() && tb.dataset.catId === iconCategory);
        });
        icGrid.innerHTML = "";
        const q = iconSearch.trim().toLowerCase();

        let entries = [];
        if (q) {
          WS_SVG_ICONS.forEach(i => {
            if (`${i.id} ${i.label} ${i.tags}`.toLowerCase().includes(q)) {
              entries.push({ value: `svg:${i.id}`, title: i.label });
            }
          });
          WS_EMOJI_CATEGORIES.forEach(cat => {
            cat.items.forEach(it => {
              if (`${it.v} ${it.tags} ${cat.label}`.toLowerCase().includes(q)) {
                entries.push({ value: it.v, title: it.tags.split(" ")[0] });
              }
            });
          });
        } else if (iconCategory === "svg") {
          entries = WS_SVG_ICONS.map(i => ({ value: `svg:${i.id}`, title: i.label }));
        } else {
          const cat = WS_EMOJI_CATEGORIES.find(c => c.id === iconCategory) || WS_EMOJI_CATEGORIES[0];
          entries = cat.items.map(it => ({ value: it.v, title: it.tags.split(" ")[0] }));
        }

        if (entries.length === 0) {
          const empty = document.createElement("div");
          empty.className = "icon-empty-msg";
          empty.textContent = "Aucune icône correspondante — saisissez un emoji libre ci-dessous.";
          icGrid.appendChild(empty);
          return;
        }

        entries.forEach(entry => {
          const eb = document.createElement("button");
          eb.type = "button";
          eb.className = "emoji-btn" + (draftIcon === entry.value ? " active" : "");
          eb.title = entry.title;
          renderWorkspaceIcon(eb, entry.value);
          eb.addEventListener("click", () => {
            draftIcon = entry.value;
            activeModal.draftIcon = draftIcon;
            customEmoji.value = "";
            icGrid.querySelectorAll(".emoji-btn.active").forEach(b => b.classList.remove("active"));
            eb.classList.add("active");
            syncPreviewAndColors();
          });
          icGrid.appendChild(eb);
        });
      };

      // Live bindings (no full modal re-render so colorpicker & focus never drop)
      nameInput.addEventListener("input", () => {
        draftName = nameInput.value;
        activeModal.draftName = draftName;
        previewPillName.textContent = draftName.trim() || (isEdit && target ? target.name : "Nouvel espace");
      });

      swatchButtons.forEach(sw => {
        sw.addEventListener("click", () => {
          draftColor = sw.dataset.colorId;
          activeModal.draftColor = draftColor;
          syncPreviewAndColors();
        });
      });

      colorInput.addEventListener("input", () => {
        const hex = normalizeHexInput(colorInput.value);
        if (!hex) return;
        draftColor = hex;
        activeModal.draftColor = draftColor;
        syncPreviewAndColors();
      });

      hexInput.addEventListener("input", () => {
        const raw = hexInput.value.trim();
        const normalized = normalizeHexInput(raw.startsWith("#") ? raw : `#${raw}`);
        if (normalized) {
          draftColor = normalized;
          activeModal.draftColor = draftColor;
          hexWrap.classList.remove("invalid");
          syncPreviewAndColors(true);
        } else {
          hexWrap.classList.toggle("invalid", raw.length > 0);
        }
      });

      catTabButtons.forEach(tb => {
        tb.addEventListener("click", () => {
          iconCategory = tb.dataset.catId;
          activeModal.iconCategory = iconCategory;
          if (iconSearch) {
            iconSearch = "";
            activeModal.iconSearch = "";
            iconSearchInput.value = "";
          }
          renderIconGrid();
        });
      });

      iconSearchInput.addEventListener("input", () => {
        iconSearch = iconSearchInput.value;
        activeModal.iconSearch = iconSearch;
        renderIconGrid();
      });

      customEmoji.addEventListener("input", () => {
        const val = customEmoji.value.trim();
        if (val) {
          const norm = normalizeWorkspaceIconDisplay(val);
          draftIcon = norm.text;
          activeModal.draftIcon = draftIcon;
          icGrid.querySelectorAll(".emoji-btn.active").forEach(b => b.classList.remove("active"));
          syncPreviewAndColors();
        }
      });

      syncPreviewAndColors();
      renderIconGrid();

      const foot = document.createElement("div");
      foot.className = "ws-modal-foot";
      const cancel = document.createElement("button");
      cancel.className = "btn-secondary";
      cancel.textContent = "Annuler";
      cancel.addEventListener("click", closeModal);

      const submit = document.createElement("button");
      submit.className = "btn-primary";
      submit.textContent = isEdit ? "Enregistrer" : "Créer";
      const doSave = () => {
        if (isEdit && target) {
          send({ cmd: "update_workspace", workspace_id: target.id, name: draftName, icon: draftIcon, color: draftColor });
        } else {
          send({ cmd: "create_workspace", name: draftName, icon: draftIcon, color: draftColor });
        }
        closeModal();
      };
      submit.addEventListener("click", doSave);
      nameInput.addEventListener("keydown", (e) => { if (e.key === "Enter") doSave(); });
      hexInput.addEventListener("keydown", (e) => { if (e.key === "Enter") doSave(); });
      foot.append(cancel, submit);
      card.appendChild(foot);
      setTimeout(() => nameInput.focus(), 0);
      return;
    }

    if (activeModal.type === "tab_menu") {
      let targetTab = null;
      let targetWs = null;
      for (const w of state.workspaces) {
        const found = w.tabs.find(t => t.id === activeModal.tab_id);
        if (found) { targetTab = found; targetWs = w; break; }
      }
      if (!targetTab) { closeModal(); return; }

      card.appendChild(header(targetTab.title));
      const list = document.createElement("div");
      list.className = "menu-list";

      const isExternalTab = targetTab.url && !targetTab.url.toLowerCase().startsWith("chromanion://");

      if (isExternalTab && (targetTab.load_state === "loaded" || targetTab.load_state === "loading")) {
        addMenuRow(list, {
          icon: "refresh",
          label: "Actualiser l'onglet",
          onClick: () => { send({ cmd: "reload_tab", tab_id: targetTab.id }); closeModal(); },
        });
      }

      addMenuRow(list, {
        icon: "layers",
        label: "Dupliquer l'onglet",
        onClick: () => { send({ cmd: "duplicate_tab", tab_id: targetTab.id }); closeModal(); },
      });

      const sv = state.active_split;
      const inCurrentSplit = !!(sv && (sv.pane_tab_ids || []).includes(targetTab.id));
      if (inCurrentSplit) {
        addMenuRow(list, {
          icon: "grid",
          label: "Choisir un gabarit de vue scindée…",
          onClick: () => openModal({ type: "split_layout_picker" }),
        });
        addMenuRow(list, {
          icon: "swapHoriz",
          label: "Permuter les panneaux",
          kbd: "Ctrl+Shift+E",
          onClick: () => { send({ cmd: "swap_split_panes" }); closeModal(); },
        });
        if ((sv.pane_tab_ids || []).length > 2) {
          const pIdx = sv.pane_tab_ids.indexOf(targetTab.id);
          addMenuRow(list, {
            icon: "splitView",
            label: "Retirer cet onglet de la grille",
            onClick: () => { send({ cmd: "detach_split_pane", pane_index: pIdx }); closeModal(); },
          });
        }
        addMenuRow(list, {
          icon: "maximize",
          label: "Quitter la vue scindée",
          kbd: "Ctrl+Shift+S",
          onClick: () => { send({ cmd: "close_split_view" }); closeModal(); },
        });
      } else if (targetTab.id === state.active_tab_id) {
        addMenuRow(list, {
          icon: "splitView",
          label: "Ouvrir en vue scindée…",
          kbd: "Ctrl+Shift+S",
          onClick: () => openModal({ type: "split_layout_picker" }),
        });
      } else if (targetWs.id === state.active_workspace_id) {
        addMenuRow(list, {
          icon: "splitView",
          label: sv && (sv.pane_tab_ids || []).length < 4
            ? "Ajouter cet onglet à la vue scindée"
            : "Afficher en vue scindée avec l'onglet actif",
          onClick: () => { send({ cmd: "split_with_tab", tab_id: targetTab.id }); closeModal(); },
        });
      }

      addMenuRow(list, {
        icon: "pin",
        label: targetTab.pinned ? "Désépingler l'onglet" : "Épingler l'onglet",
        onClick: () => { send({ cmd: "toggle_pin_tab", tab_id: targetTab.id }); closeModal(); },
      });

      // Sub-groups management for unpinned tabs inside the workspace
      if (!targetTab.pinned) {
        const wsGroups = targetWs.tab_groups || [];
        const currentGroup = targetTab.group_id != null
          ? wsGroups.find(g => g.id === targetTab.group_id) || null
          : null;
        const divGrp = document.createElement("div");
        divGrp.className = "ws-divider";
        list.appendChild(divGrp);
        const glbl = document.createElement("div");
        glbl.className = "menu-section-lbl";
        glbl.textContent = "Sous-groupe d'onglets";
        list.appendChild(glbl);

        if (currentGroup) {
          addMenuRow(list, {
            icon: "edit",
            label: `Gérer le groupe « ${currentGroup.title} »…`,
            onClick: () => openModal({ type: "group_menu", group_id: currentGroup.id }),
          });
          addMenuRow(list, {
            icon: "x",
            label: "Retirer du sous-groupe",
            onClick: () => { send({ cmd: "remove_tab_from_group", tab_id: targetTab.id }); closeModal(); },
          });
        }

        addMenuRow(list, {
          icon: "folderPlus",
          label: currentGroup ? "Déplacer vers un nouveau sous-groupe…" : "Ajouter à un nouveau sous-groupe…",
          onClick: () => openModal({ type: "group_create", tab_id: targetTab.id }),
        });

        wsGroups.filter(g => !currentGroup || g.id !== currentGroup.id).forEach(g => {
          const b = document.createElement("button");
          b.className = "menu-item";
          const dot = document.createElement("span");
          dot.className = "ws-dot";
          dot.style.background = colorVar(g.color);
          const nm = document.createElement("span");
          nm.textContent = `Ajouter à « ${g.title} »`;
          b.append(dot, nm);
          b.addEventListener("click", () => {
            send({ cmd: "add_tab_to_group", tab_id: targetTab.id, group_id: g.id });
            closeModal();
          });
          list.appendChild(b);
        });
      }

      if (isExternalTab) {
        addMenuRow(list, {
          icon: targetTab.is_muted ? "volume" : "volumeX",
          label: targetTab.is_muted ? "Rétablir le son de l'onglet" : "Couper le son de l'onglet",
          kbd: targetTab.id === state.active_tab_id ? "Ctrl+M" : "",
          onClick: () => { send({ cmd: "toggle_mute_tab", tab_id: targetTab.id }); closeModal(); },
        });
        if (targetTab.load_state === "loaded" || targetTab.load_state === "loading") {
          addMenuRow(list, {
            icon: "pip",
            label: targetTab.in_pip ? "Quitter Picture-in-Picture" : "Image dans l'image (Picture-in-Picture)",
            kbd: targetTab.id === state.active_tab_id ? "Alt+P" : "",
            onClick: () => { send({ cmd: "toggle_pip", tab_id: targetTab.id }); closeModal(); },
          });
        }
      }

      const isVisSplit = !!(state.active_split && (state.active_split.pane_tab_ids || []).includes(targetTab.id));
      if (targetTab.id !== state.active_tab_id && !isVisSplit && (targetTab.load_state === "loaded" || targetTab.load_state === "loading")) {
        addMenuRow(list, {
          icon: "moon",
          label: "Mettre en veille (libérer la RAM)",
          onClick: () => { send({ cmd: "unload_tab", tab_id: targetTab.id }); closeModal(); },
        });
      }

      if (isExternalTab) {
        addMenuRow(list, {
          icon: "copy",
          label: "Copier le lien",
          onClick: () => {
            try { navigator.clipboard.writeText(targetTab.url); } catch (_) {}
            closeModal();
          },
        });
      }

      const otherWorkspaces = state.workspaces.filter(w => w.id !== targetWs.id);
      if (otherWorkspaces.length > 0) {
        const div = document.createElement("div");
        div.className = "ws-divider";
        list.appendChild(div);
        const lbl = document.createElement("div");
        lbl.className = "menu-section-lbl";
        lbl.textContent = "Déplacer vers un espace";
        list.appendChild(lbl);

        otherWorkspaces.forEach(w => {
          const mv = document.createElement("button");
          mv.className = "menu-item";
          const dot = document.createElement("span");
          dot.className = "ws-dot";
          dot.style.background = colorVar(w.color);
          const ic = document.createElement("span");
          ic.className = "ws-icon";
          renderWorkspaceIcon(ic, w.icon, "icon-sm");
          if (w.icon.startsWith("svg:")) ic.style.color = colorVar(w.color);
          const nm = document.createElement("span");
          nm.textContent = w.name;
          mv.append(dot, ic, nm);
          mv.addEventListener("click", () => {
            send({ cmd: "move_tab_to_workspace", tab_id: targetTab.id, workspace_id: w.id });
            closeModal();
          });
          list.appendChild(mv);
        });
      }

      const divWin = document.createElement("div");
      divWin.className = "ws-divider";
      list.appendChild(divWin);

      addMenuRow(list, {
        icon: state.is_private ? "shield" : "window",
        label: state.is_private ? "Déplacer vers une nouvelle fenêtre privée" : "Déplacer vers une nouvelle fenêtre",
        onClick: () => { send({ cmd: "move_tab_to_new_window", tab_id: targetTab.id }); closeModal(); },
      });

      if (!state.is_private && targetTab.url && !targetTab.url.toLowerCase().startsWith("chromanion://")) {
        addMenuRow(list, {
          icon: "shield",
          label: "Ouvrir l'URL en navigation privée",
          onClick: () => { send({ cmd: "open_url_in_private", url: targetTab.url }); closeModal(); },
        });
      }

      const otherSameModeWins = (state.windows || []).filter(
        w => !w.is_current && !!w.is_private === !!state.is_private
      );
      if (otherSameModeWins.length > 0) {
        const wlbl = document.createElement("div");
        wlbl.className = "menu-section-lbl";
        wlbl.textContent = "Déplacer vers une autre fenêtre";
        list.appendChild(wlbl);

        otherSameModeWins.forEach((w, idx) => {
          addMenuRow(list, {
            icon: w.is_private ? "shield" : "layers",
            label: `Fenêtre ${idx + 1} — ${w.active_title}`,
            kbd: `${w.tab_count}`,
            onClick: () => {
              send({ cmd: "move_tab_to_window", tab_id: targetTab.id, target_window_id: w.id });
              closeModal();
            },
          });
        });
      }

      const div2 = document.createElement("div");
      div2.className = "ws-divider";
      list.appendChild(div2);

      if (!state.is_private && state.can_reopen_closed_tab) {
        addMenuRow(list, {
          icon: "rotateCcw",
          label: "Rouvrir l'onglet fermé",
          kbd: "Ctrl+Shift+T",
          onClick: () => { send({ cmd: "reopen_closed_tab" }); closeModal(); },
        });
      }

      const tabIdx = targetWs.tabs.findIndex(t => t.id === targetTab.id);
      const hasRightUnpinned = tabIdx >= 0 && targetWs.tabs.slice(tabIdx + 1).some(t => !t.pinned);
      const hasOtherUnpinned = targetWs.tabs.some(t => t.id !== targetTab.id && !t.pinned);

      if (hasRightUnpinned) {
        addMenuRow(list, {
          icon: "x",
          label: "Fermer les onglets à droite",
          onClick: () => { send({ cmd: "close_tabs_to_right", tab_id: targetTab.id }); closeModal(); },
        });
      }
      if (hasOtherUnpinned) {
        addMenuRow(list, {
          icon: "x",
          label: "Fermer les autres onglets",
          onClick: () => { send({ cmd: "close_other_tabs", tab_id: targetTab.id }); closeModal(); },
        });
      }

      addMenuRow(list, {
        icon: "x",
        label: "Fermer l'onglet",
        kbd: "Ctrl+W",
        danger: true,
        onClick: () => { send({ cmd: "close_tab", tab_id: targetTab.id }); closeModal(); },
      });

      card.appendChild(list);
      return;
    }

    if (activeModal.type === "group_menu") {
      let targetGroup = null;
      let targetWs = null;
      for (const w of state.workspaces || []) {
        const g = (w.tab_groups || []).find(x => x.id === activeModal.group_id);
        if (g) { targetGroup = g; targetWs = w; break; }
      }
      if (!targetGroup || !targetWs) { closeModal(); return; }

      const memberTabs = targetWs.tabs.filter(t => t.group_id === targetGroup.id);
      const hasSleepable = memberTabs.some(t =>
        t.id !== state.active_tab_id &&
        (t.load_state === "loaded" || t.load_state === "loading")
      );

      const h = document.createElement("div");
      h.className = "modal-header";
      const tWrap = document.createElement("div");
      tWrap.style.cssText = "display:inline-flex;align-items:center;gap:8px;min-width:0;";
      const hDot = document.createElement("span");
      hDot.className = "ws-dot";
      hDot.style.background = colorVar(targetGroup.color);
      const hTitle = document.createElement("h2");
      hTitle.className = "modal-title";
      hTitle.textContent = `${targetGroup.title} (${memberTabs.length})`;
      tWrap.append(hDot, hTitle);
      const xBtn = document.createElement("button");
      xBtn.className = "icon-btn";
      xBtn.setAttribute("aria-label", "Fermer");
      xBtn.innerHTML = iconSvg("x", "icon-sm");
      xBtn.addEventListener("click", closeModal);
      h.append(tWrap, xBtn);
      card.appendChild(h);

      const list = document.createElement("div");
      list.className = "menu-list";

      addMenuRow(list, {
        icon: "plus",
        label: "Nouvel onglet dans le groupe",
        onClick: () => { send({ cmd: "new_tab_in_group", group_id: targetGroup.id }); closeModal(); },
      });
      addMenuRow(list, {
        icon: "edit",
        label: "Renommer / changer la couleur…",
        onClick: () => openModal({ type: "group_edit", group_id: targetGroup.id }),
      });
      addMenuRow(list, {
        icon: "chevronRight",
        label: targetGroup.collapsed ? "Déplier le sous-groupe" : "Replier le sous-groupe",
        onClick: () => { send({ cmd: "toggle_tab_group_collapsed", group_id: targetGroup.id }); closeModal(); },
      });
      if (hasSleepable) {
        addMenuRow(list, {
          icon: "moon",
          label: "Mettre en veille les onglets du groupe",
          onClick: () => { send({ cmd: "unload_tab_group", group_id: targetGroup.id }); closeModal(); },
        });
      }
      const d = document.createElement("div");
      d.className = "ws-divider";
      list.appendChild(d);
      addMenuRow(list, {
        icon: "layers",
        label: "Dégrouper les onglets (garder ouverts)",
        onClick: () => { send({ cmd: "ungroup_tab_group", group_id: targetGroup.id }); closeModal(); },
      });
      addMenuRow(list, {
        icon: "trash",
        label: `Fermer le groupe et ses ${memberTabs.length} onglet${memberTabs.length > 1 ? "s" : ""}`,
        danger: true,
        onClick: () => { send({ cmd: "close_tab_group", group_id: targetGroup.id }); closeModal(); },
      });
      card.appendChild(list);
      return;
    }

    if (activeModal.type === "group_create" || activeModal.type === "group_edit") {
      const isEdit = activeModal.type === "group_edit";
      let existingGroup = null;
      const curWs = activeWorkspace();
      if (isEdit) {
        for (const w of state.workspaces || []) {
          const g = (w.tab_groups || []).find(x => x.id === activeModal.group_id);
          if (g) { existingGroup = g; break; }
        }
        if (!existingGroup) { closeModal(); return; }
      }
      let draftTitle = existingGroup ? existingGroup.title : "";
      let draftColor = existingGroup
        ? existingGroup.color
        : COLORS[((curWs?.tab_groups?.length || 0) + 2) % COLORS.length].id;

      card.style.maxWidth = "380px";
      card.appendChild(header(isEdit ? "Modifier le sous-groupe" : "Nouveau sous-groupe"));

      const form = document.createElement("div");
      form.style.cssText = "display:flex;flex-direction:column;gap:12px;";

      const nameWrap = document.createElement("div");
      nameWrap.innerHTML = `<span class="field-label">Nom du sous-groupe</span>`;
      const nameInput = document.createElement("input");
      nameInput.className = "text-input";
      nameInput.maxLength = 48;
      nameInput.placeholder = "Ex. Recherche, Docs, Shopping…";
      nameInput.value = draftTitle;
      nameWrap.appendChild(nameInput);

      const colorWrap = document.createElement("div");
      colorWrap.innerHTML = `<span class="field-label">Couleur</span>`;
      const swatchGrid = document.createElement("div");
      swatchGrid.className = "grp-swatch-grid";
      COLORS.forEach(c => {
        const sw = document.createElement("button");
        sw.type = "button";
        sw.className = "grp-swatch" + (c.id === draftColor ? " selected" : "");
        sw.style.background = colorVar(c.id);
        sw.title = c.label;
        sw.addEventListener("click", () => {
          draftColor = c.id;
          swatchGrid.querySelectorAll(".grp-swatch").forEach(n => n.classList.remove("selected"));
          sw.classList.add("selected");
        });
        swatchGrid.appendChild(sw);
      });
      colorWrap.appendChild(swatchGrid);
      form.append(nameWrap, colorWrap);
      card.appendChild(form);

      const foot = document.createElement("div");
      foot.className = "modal-footer";
      const cancel = document.createElement("button");
      cancel.className = "btn-secondary";
      cancel.textContent = "Annuler";
      cancel.addEventListener("click", closeModal);
      const save = document.createElement("button");
      save.className = "btn-primary";
      save.textContent = isEdit ? "Enregistrer" : "Créer le groupe";
      const doSave = () => {
        const title = nameInput.value.trim();
        if (isEdit) {
          send({ cmd: "update_tab_group", group_id: existingGroup.id, title: title || existingGroup.title, color: draftColor });
        } else {
          send({ cmd: "create_tab_group", tab_id: activeModal.tab_id, title, color: draftColor });
        }
        closeModal();
      };
      save.addEventListener("click", doSave);
      nameInput.addEventListener("keydown", (e) => { if (e.key === "Enter") doSave(); });
      foot.append(cancel, save);
      card.appendChild(foot);
      setTimeout(() => { nameInput.focus(); nameInput.select(); }, 0);
      return;
    }

    if (PALETTE_AND_FEATURE_MODAL_TYPES.has(activeModal.type)) {
      renderPaletteAndFeatureModal(card, header, addMenuRow);
      return;
    }
    renderBookmarkAndPasswordModal(card, header, addMenuRow);
  }
