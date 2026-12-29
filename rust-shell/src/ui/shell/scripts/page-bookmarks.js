  /* ================= BOOKMARKS PAGE ================= */
  const BM_DEFAULT_FOLDER = "Barre de favoris";
  const BM_OTHER_FOLDER = "Autres favoris";
  const BM_SORT_LABELS = {
    manual: "Ordre manuel",
    recent: "Plus récents",
    title: "Titre (A → Z)",
    domain: "Domaine",
  };

  function bmPersistPref(key, value) {
    try { localStorage.setItem(key, value); } catch (_) {}
  }

  function bmAllFolders() {
    const out = [BM_DEFAULT_FOLDER, BM_OTHER_FOLDER];
    const seen = new Set(out);
    const add = (name) => {
      const clean = String(name || "").trim();
      if (clean && !seen.has(clean)) {
        seen.add(clean);
        out.push(clean);
      }
    };
    (state && Array.isArray(state.bookmark_folders) ? state.bookmark_folders : []).forEach(add);
    (state && Array.isArray(state.bookmarks) ? state.bookmarks : []).forEach(b => add(b.folder));
    return out;
  }

  function bmIsProtectedFolder(name) {
    return name === BM_DEFAULT_FOLDER || name === BM_OTHER_FOLDER;
  }

  function bmHostOf(rawUrl) {
    try {
      const u = new URL(rawUrl);
      return u.hostname.replace(/^www\./i, "") || rawUrl;
    } catch (_) {
      return cleanDisplayUrl(rawUrl).split("/")[0] || rawUrl;
    }
  }

  function bmUrlParts(rawUrl) {
    try {
      const u = new URL(rawUrl);
      const host = u.hostname.replace(/^www\./i, "");
      const rest = (u.pathname === "/" ? "" : u.pathname) + u.search + u.hash;
      return { host: host || rawUrl, path: rest };
    } catch (_) {
      return { host: cleanDisplayUrl(rawUrl), path: "" };
    }
  }

  function bmFormatRelativeDate(ms) {
    if (!ms || ms <= 0) return "";
    const now = new Date();
    const d = new Date(ms);
    const startToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
    const startYesterday = startToday - 86400000;
    if (ms >= startToday) return "Aujourd'hui";
    if (ms >= startYesterday) return "Hier";
    const diffDays = Math.floor((startToday - ms) / 86400000) + 1;
    if (diffDays > 0 && diffDays < 7) return `Il y a ${diffDays} j`;
    const sameYear = d.getFullYear() === now.getFullYear();
    return d.toLocaleDateString("fr-FR", sameYear
      ? { day: "numeric", month: "short" }
      : { day: "numeric", month: "short", year: "numeric" });
  }

  function bmCopyUrl(url, triggerBtn) {
    try {
      navigator.clipboard.writeText(url);
    } catch (_) {}
    if (triggerBtn) {
      const orig = triggerBtn.innerHTML;
      triggerBtn.classList.add("copied");
      triggerBtn.innerHTML = iconSvg("check", "icon-sm");
      setTimeout(() => {
        if (triggerBtn.isConnected) {
          triggerBtn.classList.remove("copied");
          triggerBtn.innerHTML = orig;
        }
      }, 1200);
    }
    showBmToast("Lien copié dans le presse-papiers");
  }

  function showBmToast(message, undoBookmarks = null) {
    const el = document.getElementById("bm-toast");
    if (!el) return;
    if (bmToastTimer) {
      clearTimeout(bmToastTimer);
      bmToastTimer = null;
    }
    el.innerHTML = "";
    const msg = document.createElement("span");
    msg.textContent = message;
    el.appendChild(msg);

    if (Array.isArray(undoBookmarks) && undoBookmarks.length > 0) {
      const undoBtn = document.createElement("button");
      undoBtn.type = "button";
      undoBtn.className = "bm-toast-undo";
      undoBtn.textContent = "Annuler";
      undoBtn.addEventListener("click", () => {
        send({ cmd: "restore_bookmarks", bookmarks: undoBookmarks });
        el.classList.remove("visible");
        if (bmToastTimer) { clearTimeout(bmToastTimer); bmToastTimer = null; }
      });
      el.appendChild(undoBtn);
    }

    el.classList.add("visible");
    bmToastTimer = setTimeout(() => {
      el.classList.remove("visible");
      bmToastTimer = null;
    }, undoBookmarks ? 6000 : 2800);
  }

  function closeBmMenu() {
    const menu = document.getElementById("bm-floating-menu");
    if (!menu) return;
    bmMenuOpen = false;
    menu.classList.remove("open");
    menu.setAttribute("aria-hidden", "true");
    menu.innerHTML = "";
  }

  function openBmMenu(anchorOrCoords, items) {
    const menu = document.getElementById("bm-floating-menu");
    if (!menu) return;
    menu.innerHTML = "";

    items.forEach(item => {
      if (item.type === "sep") {
        const sep = document.createElement("div");
        sep.className = "bm-menu-sep";
        menu.appendChild(sep);
        return;
      }
      if (item.type === "label") {
        const lbl = document.createElement("div");
        lbl.className = "bm-menu-label";
        lbl.textContent = item.label;
        menu.appendChild(lbl);
        return;
      }
      const btn = document.createElement("button");
      btn.type = "button";
      btn.role = "menuitem";
      btn.className = "bm-menu-item"
        + (item.active ? " active" : "")
        + (item.danger ? " danger" : "");
      btn.innerHTML = `${item.icon ? iconSvg(item.icon, "icon-sm") : ""}<span>${escapeHtml(item.label)}</span>${item.active ? iconSvg("check", "icon-xs") : ""}`;
      btn.addEventListener("click", (e) => {
        e.stopPropagation();
        closeBmMenu();
        item.onClick && item.onClick();
      });
      menu.appendChild(btn);
    });

    menu.classList.add("open");
    menu.setAttribute("aria-hidden", "false");
    bmMenuOpen = true;

    // Position cleanly inside viewport
    let left = 16;
    let top = 16;
    if (anchorOrCoords && typeof anchorOrCoords.getBoundingClientRect === "function") {
      const r = anchorOrCoords.getBoundingClientRect();
      left = r.left;
      top = r.bottom + 5;
      menu.style.left = `${left}px`;
      menu.style.top = `${top}px`;
      const mw = menu.offsetWidth;
      const mh = menu.offsetHeight;
      if (left + mw > window.innerWidth - 12) {
        left = Math.max(12, r.right - mw);
      }
      if (top + mh > window.innerHeight - 12) {
        top = Math.max(12, r.top - mh - 5);
      }
    } else if (anchorOrCoords) {
      left = anchorOrCoords.x;
      top = anchorOrCoords.y;
      menu.style.left = `${left}px`;
      menu.style.top = `${top}px`;
      const mw = menu.offsetWidth;
      const mh = menu.offsetHeight;
      if (left + mw > window.innerWidth - 12) left = Math.max(12, window.innerWidth - mw - 12);
      if (top + mh > window.innerHeight - 12) top = Math.max(12, window.innerHeight - mh - 12);
    }
    menu.style.left = `${Math.round(left)}px`;
    menu.style.top = `${Math.round(top)}px`;
  }

  document.addEventListener("mousedown", (e) => {
    if (!bmMenuOpen) return;
    const menu = document.getElementById("bm-floating-menu");
    if (menu && !menu.contains(e.target)) {
      closeBmMenu();
    }
  });

  function bmFilteredAndSortedBookmarks(allBookmarks) {
    const tokens = bmSearchQuery.trim().toLowerCase().split(/\s+/).filter(Boolean);
    let list = allBookmarks.filter(b => {
      const folder = b.folder || BM_DEFAULT_FOLDER;
      if (bmSelectedFolder !== "__all__" && bmSelectedFolder !== "__recent__" && folder !== bmSelectedFolder) {
        return false;
      }
      if (tokens.length === 0) return true;
      const hay = `${b.title} ${b.url} ${folder}`.toLowerCase();
      return tokens.every(t => hay.includes(t));
    });

    if (bmSelectedFolder === "__recent__") {
      list = [...list].sort((a, b) => (b.created_at_ms || 0) - (a.created_at_ms || 0) || b.id - a.id);
      if (tokens.length === 0) {
        list = list.slice(0, 24);
      }
      return list;
    }

    if (bmSortMode === "recent") {
      list = [...list].sort((a, b) => (b.created_at_ms || 0) - (a.created_at_ms || 0) || b.id - a.id);
    } else if (bmSortMode === "title") {
      list = [...list].sort((a, b) => (a.title || "").localeCompare(b.title || "", "fr", { sensitivity: "base" }));
    } else if (bmSortMode === "domain") {
      list = [...list].sort((a, b) => {
        const cmp = bmHostOf(a.url).localeCompare(bmHostOf(b.url), "fr", { sensitivity: "base" });
        return cmp !== 0 ? cmp : (a.title || "").localeCompare(b.title || "", "fr", { sensitivity: "base" });
      });
    }
    return list;
  }

  function bmRemoveBookmarksWithUndo(bookmarksToDelete) {
    if (!bookmarksToDelete || bookmarksToDelete.length === 0) return;
    const snapshot = bookmarksToDelete.map(b => ({
      id: b.id,
      url: b.url,
      title: b.title,
      folder: b.folder || BM_DEFAULT_FOLDER,
      created_at_ms: b.created_at_ms || Date.now(),
    }));
    const ids = snapshot.map(b => b.id);
    ids.forEach(id => bmSelectedIds.delete(id));
    if (ids.includes(bmEditingId)) bmEditingId = null;
    if (ids.includes(bmKbActiveId)) bmKbActiveId = null;
    if (ids.length === 1) {
      send({ cmd: "remove_bookmark", id: ids[0] });
      showBmToast(`« ${snapshot[0].title} » supprimé`, snapshot);
    } else {
      send({ cmd: "remove_bookmarks", ids });
      showBmToast(`${ids.length} favoris supprimés`, snapshot);
    }
    bmForceRerender = true;
    renderBookmarksPage(true);
  }

  function bmOpenFolderDeferred(folderName) {
    const items = (state.bookmarks || []).filter(b => (b.folder || BM_DEFAULT_FOLDER) === folderName);
    if (items.length === 0) return;
    const urls = items.map(b => b.url);
    send({ cmd: "open_bookmarks_batch", urls, background: true });
    showBmToast(`${Math.min(urls.length, 40)} onglet${urls.length > 1 ? "s" : ""} ouvert${urls.length > 1 ? "s" : ""} en veille (0 RAM)`);
  }

  function bmOpenUrlsDeferred(urls) {
    if (!urls || urls.length === 0) return;
    send({ cmd: "open_bookmarks_batch", urls, background: true });
    showBmToast(`${Math.min(urls.length, 40)} onglet${urls.length > 1 ? "s" : ""} ouvert${urls.length > 1 ? "s" : ""} en veille (0 RAM)`);
  }

  function bmToggleSelect(id, shiftKey) {
    if (shiftKey && bmLastSelectedId !== null && bmLastVisibleIds.includes(bmLastSelectedId) && bmLastVisibleIds.includes(id)) {
      const a = bmLastVisibleIds.indexOf(bmLastSelectedId);
      const b = bmLastVisibleIds.indexOf(id);
      const [lo, hi] = a < b ? [a, b] : [b, a];
      for (let i = lo; i <= hi; i++) bmSelectedIds.add(bmLastVisibleIds[i]);
    } else {
      if (bmSelectedIds.has(id)) bmSelectedIds.delete(id);
      else bmSelectedIds.add(id);
    }
    bmLastSelectedId = id;
    bmForceRerender = true;
    renderBookmarksPage(true);
  }

  function bmComputeRenderSig() {
    const bms = (state && state.bookmarks) || [];
    const folders = bmAllFolders();
    const bmPart = bms.map(b => `${b.id}|${b.title}|${b.url}|${b.folder}|${b.created_at_ms}|${lookupSiteFavicon(b.url) || ""}`).join(";");
    const selPart = Array.from(bmSelectedIds).sort((a, b) => a - b).join(",");
    return [
      bmPart,
      folders.join("|"),
      state && state.settings.show_bookmarks_bar ? "1" : "0",
      state && state.is_private ? "p" : "n",
      bmSelectedFolder,
      bmSearchQuery,
      bmViewMode,
      bmSortMode,
      bmComposerOpen ? "c1" : "c0",
      bmComposerDraft.error || "",
      bmEditingId ?? "",
      bmEditDraft.error || "",
      bmFolderAddOpen ? "fa1" : "fa0",
      bmRenamingFolder || "",
      selPart,
      bmKbActiveId ?? "",
    ].join("##");
  }

  function renderBookmarksPage(force = false) {
    if (!state) return;
    const viewEl = document.getElementById("bookmarks-view");
    const nav = document.getElementById("bookmarks-nav");
    const container = document.getElementById("bookmarks-container");
    if (!viewEl || !nav || !container) return;

    const bookmarks = state.bookmarks || [];
    const folders = bmAllFolders();

    // Prune stale selected IDs
    const validIds = new Set(bookmarks.map(b => b.id));
    for (const sid of Array.from(bmSelectedIds)) {
      if (!validIds.has(sid)) bmSelectedIds.delete(sid);
    }
    if (bmEditingId !== null && !validIds.has(bmEditingId)) bmEditingId = null;

    if (
      bmSelectedFolder !== "__all__" &&
      bmSelectedFolder !== "__recent__" &&
      !folders.includes(bmSelectedFolder)
    ) {
      bmSelectedFolder = "__all__";
    }

    const sig = bmComputeRenderSig();
    if (!force && !bmForceRerender && sig === bmLastRenderSig && container.childElementCount > 0) {
      return;
    }
    bmForceRerender = false;
    bmLastRenderSig = sig;

    const activeEl = document.activeElement;
    const keepSearchFocus = activeEl && activeEl.id === "bm-search-input";
    const keepSearchSelStart = keepSearchFocus ? activeEl.selectionStart : null;
    const keepSearchSelEnd = keepSearchFocus ? activeEl.selectionEnd : null;
    const typingInComposer = activeEl && container.contains(activeEl) && !!activeEl.closest(".bm-composer");
    const typingInInlineEdit = activeEl && container.contains(activeEl) && !!activeEl.closest(".bm-inline-edit");
    const typingInNavInput = activeEl && nav.contains(activeEl) && activeEl.tagName === "INPUT";

    viewEl.classList.toggle("has-selection", bmSelectedIds.size > 0);

    // ---- LEFT NAVIGATION RAIL ----
    if (!typingInNavInput) {
      nav.innerHTML = "";

      const brand = document.createElement("div");
      brand.className = "page-nav-head";
      brand.innerHTML = `<span class="bm-nav-brand-left">${iconSvg("star")}<span>Favoris</span></span><span class="bm-nav-total">${bookmarks.length}</span>`;
      nav.appendChild(brand);

      const addSmartNav = (id, label, icon, count) => {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "page-nav-item" + (bmSelectedFolder === id ? " active" : "");
        btn.innerHTML = `${iconSvg(icon, "icon-sm")}<span>${escapeHtml(label)}</span><span class="nav-count">${count}</span>`;
        btn.addEventListener("click", () => {
          if (bmSelectedFolder !== id) {
            bmSelectedFolder = id;
            bmSelectedIds.clear();
            bmEditingId = null;
            bmKbActiveId = null;
            bmForceRerender = true;
            renderBookmarksPage(true);
            pulseSectionEnter(document.getElementById("bm-list-slot"));
          }
        });
        nav.appendChild(btn);
      };

      const recentCount = Math.min(bookmarks.length, 24);
      addSmartNav("__all__", "Tous les favoris", "star", bookmarks.length);
      addSmartNav("__recent__", "Récents", "clock", recentCount);

      // Folders section header with inline "+" folder creator
      const secRow = document.createElement("div");
      secRow.className = "bm-nav-section-row";
      const secLbl = document.createElement("div");
      secLbl.className = "page-nav-section-lbl";
      secLbl.textContent = "Dossiers";
      const addFolderBtn = document.createElement("button");
      addFolderBtn.type = "button";
      addFolderBtn.className = "bm-nav-add-folder-btn";
      addFolderBtn.title = "Créer un nouveau dossier";
      addFolderBtn.setAttribute("aria-label", "Créer un nouveau dossier");
      addFolderBtn.innerHTML = iconSvg("folderPlus", "icon-xs");
      addFolderBtn.addEventListener("click", () => {
        bmFolderAddOpen = !bmFolderAddOpen;
        bmRenamingFolder = null;
        bmForceRerender = true;
        renderBookmarksPage(true);
        if (bmFolderAddOpen) {
          setTimeout(() => {
            const inp = document.getElementById("bm-new-folder-input");
            if (inp) inp.focus();
          }, 0);
        }
      });
      secRow.append(secLbl, addFolderBtn);
      nav.appendChild(secRow);

      if (bmFolderAddOpen) {
        const form = document.createElement("div");
        form.className = "bm-folder-inline-form";
        const inp = document.createElement("input");
        inp.id = "bm-new-folder-input";
        inp.type = "text";
        inp.className = "bm-folder-inline-input";
        inp.placeholder = "Nom du dossier…";
        const commitCreate = () => {
          const name = inp.value.trim();
          bmFolderAddOpen = false;
          if (name) {
            send({ cmd: "create_bookmark_folder", name });
            bmSelectedFolder = name;
            showBmToast(`Dossier « ${name} » créé`);
          }
          bmForceRerender = true;
          renderBookmarksPage(true);
        };
        const cancelCreate = () => {
          bmFolderAddOpen = false;
          bmForceRerender = true;
          renderBookmarksPage(true);
        };
        inp.addEventListener("keydown", (e) => {
          if (e.key === "Enter") { e.preventDefault(); commitCreate(); }
          else if (e.key === "Escape") { e.preventDefault(); cancelCreate(); }
        });
        const okBtn = document.createElement("button");
        okBtn.type = "button";
        okBtn.className = "bm-folder-act-btn";
        okBtn.title = "Créer";
        okBtn.innerHTML = iconSvg("check", "icon-xs");
        okBtn.addEventListener("click", commitCreate);
        const cxBtn = document.createElement("button");
        cxBtn.type = "button";
        cxBtn.className = "bm-folder-act-btn";
        cxBtn.title = "Annuler";
        cxBtn.innerHTML = iconSvg("x", "icon-xs");
        cxBtn.addEventListener("click", cancelCreate);
        form.append(inp, okBtn, cxBtn);
        nav.appendChild(form);
      }

      folders.forEach(folderName => {
        const count = bookmarks.filter(b => (b.folder || BM_DEFAULT_FOLDER) === folderName).length;
        const isProtected = bmIsProtectedFolder(folderName);

        if (bmRenamingFolder === folderName) {
          const form = document.createElement("div");
          form.className = "bm-folder-inline-form";
          const inp = document.createElement("input");
          inp.id = "bm-rename-folder-input";
          inp.type = "text";
          inp.className = "bm-folder-inline-input";
          inp.value = folderName;
          const commitRename = () => {
            const next = inp.value.trim();
            bmRenamingFolder = null;
            if (next && next !== folderName) {
              send({ cmd: "rename_bookmark_folder", old_name: folderName, new_name: next });
              if (bmSelectedFolder === folderName) bmSelectedFolder = next;
              showBmToast(`Dossier renommé en « ${next} »`);
            }
            bmForceRerender = true;
            renderBookmarksPage(true);
          };
          const cancelRename = () => {
            bmRenamingFolder = null;
            bmForceRerender = true;
            renderBookmarksPage(true);
          };
          inp.addEventListener("keydown", (e) => {
            if (e.key === "Enter") { e.preventDefault(); commitRename(); }
            else if (e.key === "Escape") { e.preventDefault(); cancelRename(); }
          });
          const okBtn = document.createElement("button");
          okBtn.type = "button";
          okBtn.className = "bm-folder-act-btn";
          okBtn.title = "Valider";
          okBtn.innerHTML = iconSvg("check", "icon-xs");
          okBtn.addEventListener("click", commitRename);
          const cxBtn = document.createElement("button");
          cxBtn.type = "button";
          cxBtn.className = "bm-folder-act-btn";
          cxBtn.title = "Annuler";
          cxBtn.innerHTML = iconSvg("x", "icon-xs");
          cxBtn.addEventListener("click", cancelRename);
          form.append(inp, okBtn, cxBtn);
          nav.appendChild(form);
          return;
        }

        const row = document.createElement("div");
        row.className = "bm-folder-row" + (!isProtected ? " has-actions" : "");

        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "page-nav-item" + (bmSelectedFolder === folderName ? " active" : "");
        const fIcon = folderName === BM_DEFAULT_FOLDER ? "layout" : "folder";
        btn.innerHTML = `${iconSvg(fIcon, "icon-sm")}<span>${escapeHtml(folderName)}</span><span class="nav-count">${count}</span>`;
        btn.addEventListener("click", () => {
          if (bmSelectedFolder !== folderName) {
            bmSelectedFolder = folderName;
            bmSelectedIds.clear();
            bmEditingId = null;
            bmKbActiveId = null;
            bmForceRerender = true;
            renderBookmarksPage(true);
            pulseSectionEnter(document.getElementById("bm-list-slot"));
          }
        });
        row.appendChild(btn);

        if (!isProtected) {
          const acts = document.createElement("div");
          acts.className = "bm-folder-actions";

          const renBtn = document.createElement("button");
          renBtn.type = "button";
          renBtn.className = "bm-folder-act-btn";
          renBtn.title = "Renommer le dossier";
          renBtn.innerHTML = iconSvg("edit", "icon-xs");
          renBtn.addEventListener("click", (e) => {
            e.stopPropagation();
            bmRenamingFolder = folderName;
            bmFolderAddOpen = false;
            bmForceRerender = true;
            renderBookmarksPage(true);
            setTimeout(() => {
              const inp = document.getElementById("bm-rename-folder-input");
              if (inp) { inp.focus(); inp.select(); }
            }, 0);
          });

          const delBtn = document.createElement("button");
          delBtn.type = "button";
          delBtn.className = "bm-folder-act-btn danger";
          delBtn.title = count > 0
            ? `Supprimer le dossier (les ${count} favoris seront déplacés vers Autres favoris)`
            : "Supprimer ce dossier vide";
          delBtn.innerHTML = iconSvg("trash", "icon-xs");
          delBtn.addEventListener("click", (e) => {
            e.stopPropagation();
            if (bmSelectedFolder === folderName) bmSelectedFolder = "__all__";
            send({ cmd: "delete_bookmark_folder", name: folderName, delete_bookmarks: false });
            showBmToast(
              count > 0
                ? `Dossier supprimé — ${count} favori${count > 1 ? "s déplacés" : " déplacé"} vers Autres favoris`
                : `Dossier « ${folderName} » supprimé`
            );
          });

          acts.append(renBtn, delBtn);
          row.appendChild(acts);
        }

        // Folder context menu
        row.addEventListener("contextmenu", (e) => {
          e.preventDefault();
          const menuItems = [
            {
              icon: "plus",
              label: "Nouveau favori ici",
              onClick: () => {
                bmSelectedFolder = folderName;
                bmComposerOpen = true;
                bmComposerDraft = { url: "", title: "", folder: folderName, error: "" };
                bmForceRerender = true;
                renderBookmarksPage(true);
                setTimeout(() => { const el = document.getElementById("bm-quick-url"); if (el) el.focus(); }, 0);
              },
            },
          ];
          if (count > 0) {
            menuItems.push({
              icon: "moon",
              label: `Ouvrir tout en veille (${count})`,
              onClick: () => bmOpenFolderDeferred(folderName),
            });
          }
          if (!isProtected) {
            menuItems.push({ type: "sep" });
            menuItems.push({
              icon: "edit",
              label: "Renommer le dossier",
              onClick: () => {
                bmRenamingFolder = folderName;
                bmFolderAddOpen = false;
                bmForceRerender = true;
                renderBookmarksPage(true);
                setTimeout(() => {
                  const inp = document.getElementById("bm-rename-folder-input");
                  if (inp) { inp.focus(); inp.select(); }
                }, 0);
              },
            });
            menuItems.push({
              icon: "trash",
              label: count > 0 ? "Supprimer (garder les favoris)" : "Supprimer le dossier",
              danger: true,
              onClick: () => {
                if (bmSelectedFolder === folderName) bmSelectedFolder = "__all__";
                send({ cmd: "delete_bookmark_folder", name: folderName, delete_bookmarks: false });
                showBmToast(
                  count > 0
                    ? `Dossier supprimé — ${count} favori${count > 1 ? "s déplacés" : " déplacé"} vers Autres favoris`
                    : `Dossier « ${folderName} » supprimé`
                );
              },
            });
          }
          openBmMenu({ x: e.clientX, y: e.clientY }, menuItems);
        });

        // Drop target for dragging bookmarks into this folder
        row.addEventListener("dragover", (e) => {
          if (!bmDragIds || bmDragIds.length === 0) return;
          e.preventDefault();
          e.dataTransfer.dropEffect = "move";
          row.classList.add("drag-over");
        });
        row.addEventListener("dragleave", () => row.classList.remove("drag-over"));
        row.addEventListener("drop", (e) => {
          e.preventDefault();
          row.classList.remove("drag-over");
          if (!bmDragIds || bmDragIds.length === 0) return;
          const ids = [...bmDragIds];
          bmDragIds = null;
          if (ids.length === 1) {
            send({ cmd: "move_bookmark", id: ids[0], folder: folderName, target_id: null, place_after: false });
            showBmToast(`Favori déplacé vers « ${folderName} »`);
          } else {
            send({ cmd: "move_bookmarks_to_folder", ids, folder: folderName });
            bmSelectedIds.clear();
            showBmToast(`${ids.length} favoris déplacés vers « ${folderName} »`);
          }
        });

        nav.appendChild(row);
      });

      // Quiet sidebar footer
      const footer = document.createElement("div");
      footer.className = "page-nav-footer";

      const barRow = document.createElement("label");
      barRow.className = "bm-nav-footer-toggle";
      barRow.title = "Afficher ou masquer la barre de favoris (Ctrl+Shift+B)";
      const barSpan = document.createElement("span");
      barSpan.textContent = "Barre de favoris";
      const togWrap = document.createElement("span");
      togWrap.className = "toggle";
      const togInput = document.createElement("input");
      togInput.type = "checkbox";
      togInput.checked = !!state.settings.show_bookmarks_bar;
      togInput.addEventListener("change", () => {
        send({ cmd: "set_show_bookmarks_bar", show: togInput.checked });
      });
      const togTrack = document.createElement("span");
      togTrack.className = "toggle-track";
      togWrap.append(togInput, togTrack);
      barRow.append(barSpan, togWrap);

      const ioRow = document.createElement("div");
      ioRow.className = "bm-nav-footer-io";
      const impBtn = document.createElement("button");
      impBtn.type = "button";
      impBtn.className = "btn-ghost";
      impBtn.title = "Importer depuis un navigateur ou un fichier HTML";
      impBtn.innerHTML = `${iconSvg("upload", "icon-xs")}<span>Importer</span>`;
      impBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        openBmMenu(impBtn, [
          {
            icon: "compass",
            label: "Depuis un navigateur…",
            onClick: () => send({ cmd: "open_settings", section: "import" }),
          },
          {
            icon: "upload",
            label: "Fichier HTML (Netscape)…",
            onClick: () => triggerBookmarksHtmlImport(),
          },
        ]);
      });
      const expBtn = document.createElement("button");
      expBtn.type = "button";
      expBtn.className = "btn-ghost";
      expBtn.title = "Exporter vos favoris au format HTML standard";
      expBtn.innerHTML = `${iconSvg("download", "icon-xs")}<span>Exporter</span>`;
      expBtn.addEventListener("click", () => send({ cmd: "export_bookmarks_html" }));
      ioRow.append(impBtn, expBtn);

      footer.append(barRow, ioRow);
      nav.appendChild(footer);
    }

    // ---- MAIN WORKSPACE ----
    const visible = bmFilteredAndSortedBookmarks(bookmarks);
    bmLastVisibleIds = visible.map(b => b.id);

    if (typingInComposer || typingInInlineEdit) {
      return;
    }

    if (!keepSearchFocus) {
      container.innerHTML = "";

      // 1. Header bar
      const header = document.createElement("div");
      header.className = "bm-header";

      const copy = document.createElement("div");
      copy.className = "bm-header-copy";
      const titleRow = document.createElement("div");
      titleRow.className = "bm-header-title-row";
      const h1 = document.createElement("h1");
      h1.className = "page-title";
      h1.textContent = bmSelectedFolder === "__all__"
        ? "Tous les favoris"
        : bmSelectedFolder === "__recent__"
          ? "Favoris récents"
          : bmSelectedFolder;
      const countBadge = document.createElement("span");
      countBadge.className = "bm-header-count";
      countBadge.id = "bm-header-count";
      countBadge.textContent = `${visible.length} favori${visible.length > 1 ? "s" : ""}`;
      titleRow.append(h1, countBadge);

      const sub = document.createElement("p");
      sub.className = "page-sub";
      sub.textContent = bmSelectedFolder === "__all__"
        ? `${folders.length} dossiers · Stockés localement et accessibles dans la barre d'adresse.`
        : bmSelectedFolder === "__recent__"
          ? "Vos derniers favoris enregistrés, triés du plus récent au plus ancien."
          : bmSelectedFolder === BM_DEFAULT_FOLDER
            ? "Affichés dans la barre de favoris sous la barre d'adresse (Ctrl+Shift+B)."
            : "Glissez-déposez pour réorganiser ou déplacer vers un autre dossier.";
      copy.append(titleRow, sub);

      const headerActions = document.createElement("div");
      headerActions.className = "bm-header-actions";

      if (visible.length > 0 && bmSelectedFolder !== "__all__") {
        const openAllBtn = document.createElement("button");
        openAllBtn.type = "button";
        openAllBtn.className = "btn-secondary";
        openAllBtn.title = "Ouvrir tous les favoris affichés en onglets en veille (0 RAM)";
        openAllBtn.innerHTML = `${iconSvg("moon", "icon-sm")}<span>Ouvrir tout en veille</span>`;
        openAllBtn.addEventListener("click", () => bmOpenUrlsDeferred(visible.map(b => b.url)));
        headerActions.appendChild(openAllBtn);
      }

      const newBtn = document.createElement("button");
      newBtn.type = "button";
      newBtn.className = "btn-primary";
      newBtn.title = "Ajouter un favori (N)";
      newBtn.innerHTML = `${iconSvg("plus", "icon-sm")}<span>Nouveau favori</span>`;
      newBtn.addEventListener("click", () => {
        bmComposerOpen = !bmComposerOpen;
        if (bmComposerOpen) {
          bmComposerDraft = {
            url: "",
            title: "",
            folder: (bmSelectedFolder === "__all__" || bmSelectedFolder === "__recent__")
              ? BM_DEFAULT_FOLDER
              : bmSelectedFolder,
            error: "",
          };
        }
        bmForceRerender = true;
        renderBookmarksPage(true);
        if (bmComposerOpen) {
          setTimeout(() => {
            const urlEl = document.getElementById("bm-quick-url");
            if (urlEl) urlEl.focus();
          }, 0);
        }
      });
      headerActions.appendChild(newBtn);

      const moreBtn = document.createElement("button");
      moreBtn.type = "button";
      moreBtn.className = "bm-icon-action-btn";
      moreBtn.title = "Plus d'actions";
      moreBtn.setAttribute("aria-label", "Plus d'actions");
      moreBtn.innerHTML = iconSvg("moreH", "icon-sm");
      moreBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        const items = [
          {
            icon: "folderPlus",
            label: "Nouveau dossier",
            onClick: () => {
              bmFolderAddOpen = true;
              bmRenamingFolder = null;
              bmForceRerender = true;
              renderBookmarksPage(true);
              setTimeout(() => { const el = document.getElementById("bm-new-folder-input"); if (el) el.focus(); }, 0);
            },
          },
          {
            icon: "layout",
            label: state.settings.show_bookmarks_bar ? "Masquer la barre de favoris" : "Afficher la barre de favoris",
            onClick: () => send({ cmd: "set_show_bookmarks_bar", show: !state.settings.show_bookmarks_bar }),
          },
        ];
        if (visible.length > 0) {
          items.push({
            icon: "check",
            label: bmSelectedIds.size === visible.length ? "Tout désélectionner" : `Tout sélectionner (${visible.length})`,
            onClick: () => {
              if (bmSelectedIds.size === visible.length) bmSelectedIds.clear();
              else visible.forEach(b => bmSelectedIds.add(b.id));
              bmForceRerender = true;
              renderBookmarksPage(true);
            },
          });
        }
        items.push(
          { type: "sep" },
          {
            icon: "compass",
            label: "Importer d'un navigateur…",
            onClick: () => send({ cmd: "open_settings", section: "import" }),
          },
          {
            icon: "upload",
            label: "Importer un fichier HTML…",
            onClick: () => triggerBookmarksHtmlImport(),
          },
          {
            icon: "download",
            label: "Exporter en HTML",
            onClick: () => send({ cmd: "export_bookmarks_html" }),
          }
        );
        openBmMenu(moreBtn, items);
      });
      headerActions.appendChild(moreBtn);

      header.append(copy, headerActions);
      container.appendChild(header);

      // 2. Command & Filter Toolbar
      const toolbar = document.createElement("div");
      toolbar.className = "bm-toolbar";

      const searchWrap = document.createElement("div");
      searchWrap.className = "bm-search" + (bmSearchQuery ? " has-value" : "");
      searchWrap.innerHTML = iconSvg("search", "icon-sm");
      searchWrap.querySelector("svg").style.color = "var(--text-faint)";

      const searchInput = document.createElement("input");
      searchInput.id = "bm-search-input";
      searchInput.type = "text";
      searchInput.placeholder = "Rechercher par titre, domaine ou dossier…";
      searchInput.value = bmSearchQuery;

      const clearBtn = document.createElement("button");
      clearBtn.type = "button";
      clearBtn.className = "bm-search-clear" + (bmSearchQuery ? " visible" : "");
      clearBtn.title = "Effacer la recherche";
      clearBtn.setAttribute("aria-label", "Effacer la recherche");
      clearBtn.innerHTML = iconSvg("x", "icon-xs");
      clearBtn.addEventListener("click", () => {
        bmSearchQuery = "";
        searchInput.value = "";
        searchWrap.classList.remove("has-value");
        clearBtn.classList.remove("visible");
        bmLastRenderSig = bmComputeRenderSig();
        renderBookmarksListOnly();
        searchInput.focus();
      });

      const kbdHint = document.createElement("kbd");
      kbdHint.className = "bm-search-kbd";
      kbdHint.textContent = "/";

      searchInput.addEventListener("input", () => {
        bmSearchQuery = searchInput.value;
        searchWrap.classList.toggle("has-value", !!bmSearchQuery);
        clearBtn.classList.toggle("visible", !!bmSearchQuery);
        bmLastRenderSig = bmComputeRenderSig();
        renderBookmarksListOnly();
      });

      searchWrap.append(searchInput, clearBtn, kbdHint);

      const rightControls = document.createElement("div");
      rightControls.className = "bm-toolbar-right";

      if (bmSelectedFolder !== "__recent__") {
        const sortBtn = document.createElement("button");
        sortBtn.type = "button";
        sortBtn.className = "bm-sort-btn";
        sortBtn.title = "Trier les favoris";
        sortBtn.innerHTML = `${iconSvg("sort", "icon-xs")}<span>${escapeHtml(BM_SORT_LABELS[bmSortMode] || "Ordre manuel")}</span>`;
        sortBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          openBmMenu(sortBtn, Object.entries(BM_SORT_LABELS).map(([id, label]) => ({
            label,
            active: bmSortMode === id,
            onClick: () => {
              bmSortMode = id;
              bmPersistPref("chromanion_bm_sort", id);
              bmForceRerender = true;
              renderBookmarksPage(true);
            },
          })));
        });
        rightControls.appendChild(sortBtn);
      }

      const viewSeg = document.createElement("div");
      viewSeg.className = "bm-view-seg";
      viewSeg.setAttribute("role", "group");
      viewSeg.setAttribute("aria-label", "Mode d'affichage");
      [
        { id: "list", icon: "list", title: "Affichage en liste" },
        { id: "grid", icon: "grid", title: "Affichage en grille" },
      ].forEach(opt => {
        const vb = document.createElement("button");
        vb.type = "button";
        vb.className = "bm-view-btn" + (bmViewMode === opt.id ? " active" : "");
        vb.title = opt.title;
        vb.setAttribute("aria-label", opt.title);
        vb.setAttribute("aria-pressed", bmViewMode === opt.id ? "true" : "false");
        vb.innerHTML = iconSvg(opt.icon, "icon-sm");
        vb.addEventListener("click", () => {
          if (bmViewMode !== opt.id) {
            bmViewMode = opt.id;
            bmPersistPref("chromanion_bm_view", opt.id);
            bmForceRerender = true;
            renderBookmarksPage(true);
          }
        });
        viewSeg.appendChild(vb);
      });
      rightControls.appendChild(viewSeg);

      toolbar.append(searchWrap, rightControls);
      container.appendChild(toolbar);

      // 3. Inline Quick-Add Composer
      if (bmComposerOpen) {
        const comp = document.createElement("div");
        comp.className = "bm-composer";

        const grid = document.createElement("div");
        grid.className = "bm-composer-grid";

        const urlField = document.createElement("div");
        urlField.className = "bm-composer-field";
        urlField.innerHTML = `<label for="bm-quick-url">Adresse (URL)</label>`;
        const urlInput = document.createElement("input");
        urlInput.id = "bm-quick-url";
        urlInput.type = "text";
        urlInput.className = "text-input";
        urlInput.placeholder = "https://exemple.com";
        urlInput.value = bmComposerDraft.url;
        urlInput.addEventListener("input", () => {
          bmComposerDraft.url = urlInput.value;
          if (bmComposerDraft.error) {
            bmComposerDraft.error = "";
            errEl.textContent = "";
          }
        });
        urlField.appendChild(urlInput);

        const titleField = document.createElement("div");
        titleField.className = "bm-composer-field";
        titleField.innerHTML = `<label for="bm-quick-title">Nom</label>`;
        const titleInput = document.createElement("input");
        titleInput.id = "bm-quick-title";
        titleInput.type = "text";
        titleInput.className = "text-input";
        titleInput.placeholder = "Nom du site (facultatif)";
        titleInput.value = bmComposerDraft.title;
        titleInput.addEventListener("input", () => { bmComposerDraft.title = titleInput.value; });
        titleField.appendChild(titleInput);

        const folderField = document.createElement("div");
        folderField.className = "bm-composer-field";
        folderField.innerHTML = `<label for="bm-quick-folder">Dossier</label>`;
        const folderSel = document.createElement("select");
        folderSel.id = "bm-quick-folder";
        folderSel.className = "bm-select-input";
        folders.forEach(f => {
          const opt = document.createElement("option");
          opt.value = f;
          opt.textContent = f;
          if (f === (bmComposerDraft.folder || BM_DEFAULT_FOLDER)) opt.selected = true;
          folderSel.appendChild(opt);
        });
        folderSel.addEventListener("change", () => { bmComposerDraft.folder = folderSel.value; });
        folderField.appendChild(folderSel);

        grid.append(urlField, titleField, folderField);

        const foot = document.createElement("div");
        foot.className = "bm-composer-foot";
        const errEl = document.createElement("div");
        errEl.className = "bm-composer-error";
        errEl.textContent = bmComposerDraft.error || "";

        const btns = document.createElement("div");
        btns.className = "bm-composer-btns";
        const cancelBtn = document.createElement("button");
        cancelBtn.type = "button";
        cancelBtn.className = "btn-secondary btn-sm";
        cancelBtn.textContent = "Annuler";
        cancelBtn.addEventListener("click", () => {
          bmComposerOpen = false;
          bmComposerDraft.error = "";
          bmForceRerender = true;
          renderBookmarksPage(true);
        });
        const submitBtn = document.createElement("button");
        submitBtn.type = "button";
        submitBtn.className = "btn-primary btn-sm";
        submitBtn.textContent = "Ajouter le favori";

        const doAdd = () => {
          const raw = (bmComposerDraft.url || "").trim();
          if (!raw) {
            bmComposerDraft.error = "Saisissez une adresse web valide (ex. github.com).";
            errEl.textContent = bmComposerDraft.error;
            urlInput.focus();
            return;
          }
          if (/^chromanion:\/\//i.test(raw)) {
            bmComposerDraft.error = "Les pages internes Chromanion ne peuvent pas être enregistrées en favori.";
            errEl.textContent = bmComposerDraft.error;
            urlInput.focus();
            return;
          }
          const normalized = /^(https?:\/\/|file:\/\/)/i.test(raw) ? raw : `https://${raw}`;
          const title = (bmComposerDraft.title || "").trim() || bmHostOf(normalized);
          const folder = (bmComposerDraft.folder || "").trim() || BM_DEFAULT_FOLDER;
          send({ cmd: "add_bookmark", url: normalized, title, folder });
          bmComposerOpen = false;
          bmComposerDraft = { url: "", title: "", folder, error: "" };
          showBmToast(`« ${title} » ajouté dans ${folder}`);
          bmForceRerender = true;
          renderBookmarksPage(true);
        };
        submitBtn.addEventListener("click", doAdd);
        [urlInput, titleInput].forEach(inp => {
          inp.addEventListener("keydown", (e) => {
            if (e.key === "Enter") { e.preventDefault(); doAdd(); }
            else if (e.key === "Escape") {
              e.preventDefault();
              bmComposerOpen = false;
              bmForceRerender = true;
              renderBookmarksPage(true);
            }
          });
        });

        btns.append(cancelBtn, submitBtn);
        foot.append(errEl, btns);
        comp.append(grid, foot);
        container.appendChild(comp);
      }

      // 4. Contextual Multi-Select Action Bar
      const selSlot = document.createElement("div");
      selSlot.id = "bm-selection-slot";
      container.appendChild(selSlot);

      // 5. Bookmarks List / Grid Slot
      const listSlot = document.createElement("div");
      listSlot.id = "bm-list-slot";
      listSlot.style.cssText = "display:flex;flex-direction:column;gap:14px;";
      container.appendChild(listSlot);
    }

    renderBookmarksListOnly();

    if (keepSearchFocus) {
      const inp = document.getElementById("bm-search-input");
      if (inp && document.activeElement !== inp) {
        inp.focus();
        if (keepSearchSelStart !== null) inp.setSelectionRange(keepSearchSelStart, keepSearchSelEnd);
      }
    }
  }

  function renderBookmarksListOnly() {
    const slot = document.getElementById("bm-list-slot");
    const selSlot = document.getElementById("bm-selection-slot");
    const countBadge = document.getElementById("bm-header-count");
    if (!slot || !state) return;

    const bookmarks = state.bookmarks || [];
    const folders = bmAllFolders();
    const visible = bmFilteredAndSortedBookmarks(bookmarks);
    bmLastVisibleIds = visible.map(b => b.id);

    if (countBadge) {
      countBadge.textContent = `${visible.length} favori${visible.length > 1 ? "s" : ""}`;
    }

    // Update contextual selection bar
    if (selSlot) {
      selSlot.innerHTML = "";
      if (bmSelectedIds.size > 0) {
        const selectedBms = bookmarks.filter(b => bmSelectedIds.has(b.id));
        const bar = document.createElement("div");
        bar.className = "bm-selection-bar";

        const left = document.createElement("div");
        left.className = "bm-selection-left";
        const countTxt = document.createElement("span");
        countTxt.textContent = `${selectedBms.length} sélectionné${selectedBms.length > 1 ? "s" : ""}`;
        const selAllBtn = document.createElement("button");
        selAllBtn.type = "button";
        selAllBtn.className = "btn-ghost btn-sm";
        const allVisibleSelected = visible.length > 0 && visible.every(b => bmSelectedIds.has(b.id));
        selAllBtn.textContent = allVisibleSelected ? "Tout désélectionner" : "Tout sélectionner";
        selAllBtn.addEventListener("click", () => {
          if (allVisibleSelected) bmSelectedIds.clear();
          else visible.forEach(b => bmSelectedIds.add(b.id));
          bmForceRerender = true;
          renderBookmarksPage(true);
        });
        left.append(countTxt, selAllBtn);

        const actions = document.createElement("div");
        actions.className = "bm-selection-actions";

        const openBgBtn = document.createElement("button");
        openBgBtn.type = "button";
        openBgBtn.className = "btn-secondary btn-sm";
        openBgBtn.innerHTML = `${iconSvg("moon", "icon-xs")}<span>Ouvrir en veille</span>`;
        openBgBtn.addEventListener("click", () => {
          bmOpenUrlsDeferred(selectedBms.map(b => b.url));
        });

        const moveBtn = document.createElement("button");
        moveBtn.type = "button";
        moveBtn.className = "btn-secondary btn-sm";
        moveBtn.innerHTML = `${iconSvg("folderMove", "icon-xs")}<span>Déplacer vers…</span>`;
        moveBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          openBmMenu(moveBtn, [
            { type: "label", label: "Choisir un dossier" },
            ...folders.map(f => ({
              icon: f === BM_DEFAULT_FOLDER ? "layout" : "folder",
              label: f,
              onClick: () => {
                const ids = selectedBms.map(b => b.id);
                send({ cmd: "move_bookmarks_to_folder", ids, folder: f });
                bmSelectedIds.clear();
                showBmToast(`${ids.length} favori${ids.length > 1 ? "s déplacés" : " déplacé"} vers « ${f} »`);
                bmForceRerender = true;
                renderBookmarksPage(true);
              },
            })),
          ]);
        });

        const delBtn = document.createElement("button");
        delBtn.type = "button";
        delBtn.className = "btn-danger btn-sm";
        delBtn.innerHTML = `${iconSvg("trash", "icon-xs")}<span>Supprimer</span>`;
        delBtn.addEventListener("click", () => bmRemoveBookmarksWithUndo(selectedBms));

        const closeBtn = document.createElement("button");
        closeBtn.type = "button";
        closeBtn.className = "bm-act-btn";
        closeBtn.title = "Annuler la sélection (Échap)";
        closeBtn.innerHTML = iconSvg("x", "icon-xs");
        closeBtn.addEventListener("click", () => {
          bmSelectedIds.clear();
          bmForceRerender = true;
          renderBookmarksPage(true);
        });

        actions.append(openBgBtn, moveBtn, delBtn, closeBtn);
        bar.append(left, actions);
        selSlot.appendChild(bar);
      }
    }

    slot.innerHTML = "";

    // Empty States
    if (visible.length === 0) {
      const panel = document.createElement("div");
      panel.className = "pref-group";
      const empty = document.createElement("div");
      empty.className = "empty-state";

      if (bmSearchQuery.trim()) {
        empty.innerHTML = `
          ${iconSvg("search")}
          <div>Aucun favori pour « ${escapeHtml(bmSearchQuery.trim())} »</div>
          <div class="empty-state-sub">Vérifiez l'orthographe ou recherchez dans tous les dossiers.</div>
        `;
        const acts = document.createElement("div");
        acts.className = "bm-empty-actions";
        const clearSearchBtn = document.createElement("button");
        clearSearchBtn.type = "button";
        clearSearchBtn.className = "btn-secondary btn-sm";
        clearSearchBtn.textContent = "Effacer la recherche";
        clearSearchBtn.addEventListener("click", () => {
          bmSearchQuery = "";
          bmForceRerender = true;
          renderBookmarksPage(true);
        });
        acts.appendChild(clearSearchBtn);
        if (bmSelectedFolder !== "__all__") {
          const allBtn = document.createElement("button");
          allBtn.type = "button";
          allBtn.className = "btn-ghost btn-sm";
          allBtn.textContent = "Chercher dans tous les favoris";
          allBtn.addEventListener("click", () => {
            bmSelectedFolder = "__all__";
            bmForceRerender = true;
            renderBookmarksPage(true);
          });
          acts.appendChild(allBtn);
        }
        empty.appendChild(acts);
      } else if (bookmarks.length === 0) {
        empty.innerHTML = `
          ${iconSvg("star")}
          <div>Votre bibliothèque de favoris est vide</div>
          <div class="empty-state-sub">Appuyez sur Ctrl+D sur n'importe quelle page pour l'enregistrer, ajoutez un lien directement ou importez vos favoris existants.</div>
        `;
        const acts = document.createElement("div");
        acts.className = "bm-empty-actions";
        const addBtn = document.createElement("button");
        addBtn.type = "button";
        addBtn.className = "btn-primary btn-sm";
        addBtn.innerHTML = `${iconSvg("plus", "icon-xs")}<span>Ajouter un favori</span>`;
        addBtn.addEventListener("click", () => {
          bmComposerOpen = true;
          bmComposerDraft = { url: "", title: "", folder: BM_DEFAULT_FOLDER, error: "" };
          bmForceRerender = true;
          renderBookmarksPage(true);
          setTimeout(() => { const el = document.getElementById("bm-quick-url"); if (el) el.focus(); }, 0);
        });
        const impBtn = document.createElement("button");
        impBtn.type = "button";
        impBtn.className = "btn-secondary btn-sm";
        impBtn.innerHTML = `${iconSvg("upload", "icon-xs")}<span>Importer d'un navigateur…</span>`;
        impBtn.addEventListener("click", () => send({ cmd: "open_settings", section: "import" }));
        acts.append(addBtn, impBtn);
        empty.appendChild(acts);
      } else {
        empty.innerHTML = `
          ${iconSvg("folder")}
          <div>Aucun favori dans « ${escapeHtml(bmSelectedFolder)} »</div>
          <div class="empty-state-sub">Glissez-déposez des favoris sur ce dossier dans la colonne de gauche ou ajoutez-en un ici.</div>
        `;
        const acts = document.createElement("div");
        acts.className = "bm-empty-actions";
        const addBtn = document.createElement("button");
        addBtn.type = "button";
        addBtn.className = "btn-primary btn-sm";
        addBtn.innerHTML = `${iconSvg("plus", "icon-xs")}<span>Ajouter dans ce dossier</span>`;
        addBtn.addEventListener("click", () => {
          bmComposerOpen = true;
          bmComposerDraft = {
            url: "",
            title: "",
            folder: bmSelectedFolder === "__recent__" ? BM_DEFAULT_FOLDER : bmSelectedFolder,
            error: "",
          };
          bmForceRerender = true;
          renderBookmarksPage(true);
          setTimeout(() => { const el = document.getElementById("bm-quick-url"); if (el) el.focus(); }, 0);
        });
        acts.appendChild(addBtn);
        empty.appendChild(acts);
      }

      panel.appendChild(empty);
      slot.appendChild(panel);
      return;
    }

    const canReorder = bmSortMode === "manual" && bmSelectedFolder !== "__recent__" && !bmSearchQuery.trim();
    const showFolderPill = bmSelectedFolder === "__all__" || bmSelectedFolder === "__recent__";

    const buildInlineEditor = (bm) => {
      const box = document.createElement("div");
      box.className = "bm-inline-edit";
      box.addEventListener("click", (e) => e.stopPropagation());

      const grid = document.createElement("div");
      grid.className = "bm-composer-grid";

      const titleField = document.createElement("div");
      titleField.className = "bm-composer-field";
      titleField.innerHTML = `<label for="bm-edit-title">Nom</label>`;
      const titleInput = document.createElement("input");
      titleInput.id = "bm-edit-title";
      titleInput.type = "text";
      titleInput.className = "text-input";
      titleInput.value = bmEditDraft.title;
      titleInput.addEventListener("input", () => { bmEditDraft.title = titleInput.value; });
      titleField.appendChild(titleInput);

      const urlField = document.createElement("div");
      urlField.className = "bm-composer-field";
      urlField.innerHTML = `<label for="bm-edit-url">Adresse (URL)</label>`;
      const urlInput = document.createElement("input");
      urlInput.id = "bm-edit-url";
      urlInput.type = "text";
      urlInput.className = "text-input";
      urlInput.value = bmEditDraft.url;
      urlInput.addEventListener("input", () => {
        bmEditDraft.url = urlInput.value;
        if (bmEditDraft.error) { bmEditDraft.error = ""; errEl.textContent = ""; }
      });
      urlField.appendChild(urlInput);

      const folderField = document.createElement("div");
      folderField.className = "bm-composer-field";
      folderField.innerHTML = `<label for="bm-edit-folder">Dossier</label>`;
      const folderSel = document.createElement("select");
      folderSel.id = "bm-edit-folder";
      folderSel.className = "bm-select-input";
      folders.forEach(f => {
        const opt = document.createElement("option");
        opt.value = f;
        opt.textContent = f;
        if (f === (bmEditDraft.folder || BM_DEFAULT_FOLDER)) opt.selected = true;
        folderSel.appendChild(opt);
      });
      folderSel.addEventListener("change", () => { bmEditDraft.folder = folderSel.value; });
      folderField.appendChild(folderSel);

      grid.append(titleField, urlField, folderField);

      const foot = document.createElement("div");
      foot.className = "bm-composer-foot";
      const errEl = document.createElement("div");
      errEl.className = "bm-composer-error";
      errEl.textContent = bmEditDraft.error || "";

      const btns = document.createElement("div");
      btns.className = "bm-composer-btns";
      const cancelBtn = document.createElement("button");
      cancelBtn.type = "button";
      cancelBtn.className = "btn-secondary btn-sm";
      cancelBtn.textContent = "Annuler";
      cancelBtn.addEventListener("click", () => {
        bmEditingId = null;
        bmEditDraft.error = "";
        bmForceRerender = true;
        renderBookmarksPage(true);
      });
      const saveBtn = document.createElement("button");
      saveBtn.type = "button";
      saveBtn.className = "btn-primary btn-sm";
      saveBtn.textContent = "Enregistrer";
      const doSave = () => {
        const raw = (bmEditDraft.url || "").trim();
        if (!raw || /^chromanion:\/\//i.test(raw)) {
          bmEditDraft.error = "Adresse web invalide.";
          errEl.textContent = bmEditDraft.error;
          urlInput.focus();
          return;
        }
        const normalized = /^(https?:\/\/|file:\/\/)/i.test(raw) ? raw : `https://${raw}`;
        const title = (bmEditDraft.title || "").trim() || bmHostOf(normalized);
        const folder = (bmEditDraft.folder || "").trim() || BM_DEFAULT_FOLDER;
        send({ cmd: "update_bookmark", id: bm.id, title, url: normalized, folder });
        bmEditingId = null;
        bmEditDraft.error = "";
        showBmToast("Favori mis à jour");
        bmForceRerender = true;
        renderBookmarksPage(true);
      };
      saveBtn.addEventListener("click", doSave);
      [titleInput, urlInput].forEach(inp => {
        inp.addEventListener("keydown", (e) => {
          if (e.key === "Enter") { e.preventDefault(); doSave(); }
          else if (e.key === "Escape") {
            e.preventDefault();
            bmEditingId = null;
            bmForceRerender = true;
            renderBookmarksPage(true);
          }
        });
      });

      btns.append(cancelBtn, saveBtn);
      foot.append(errEl, btns);
      box.append(grid, foot);
      return box;
    };

    const startInlineEdit = (bm) => {
      bmEditingId = bm.id;
      bmEditDraft = {
        title: bm.title,
        url: bm.url,
        folder: bm.folder || BM_DEFAULT_FOLDER,
        error: "",
      };
      bmForceRerender = true;
      renderBookmarksPage(true);
      setTimeout(() => {
        const el = document.getElementById("bm-edit-title");
        if (el) { el.focus(); el.select(); }
      }, 0);
    };

    const openBookmarkContextMenu = (e, bm) => {
      e.preventDefault();
      const targetList = bmSelectedIds.has(bm.id) && bmSelectedIds.size > 1
        ? bookmarks.filter(b => bmSelectedIds.has(b.id))
        : [bm];
      const isMulti = targetList.length > 1;

      const items = isMulti
        ? [
            {
              icon: "moon",
              label: `Ouvrir ${targetList.length} favoris en veille`,
              onClick: () => bmOpenUrlsDeferred(targetList.map(b => b.url)),
            },
            { type: "sep" },
            { type: "label", label: "Déplacer la sélection vers" },
            ...folders.map(f => ({
              icon: f === BM_DEFAULT_FOLDER ? "layout" : "folder",
              label: f,
              onClick: () => {
                send({ cmd: "move_bookmarks_to_folder", ids: targetList.map(b => b.id), folder: f });
                bmSelectedIds.clear();
                showBmToast(`${targetList.length} favoris déplacés vers « ${f} »`);
              },
            })),
            { type: "sep" },
            {
              icon: "trash",
              label: `Supprimer (${targetList.length})`,
              danger: true,
              onClick: () => bmRemoveBookmarksWithUndo(targetList),
            },
          ]
        : [
            {
              icon: "arrowUpRight",
              label: "Ouvrir dans cet onglet",
              onClick: () => openUrlWithDisposition(bm.url, "current"),
            },
            {
              icon: "moon",
              label: "Ouvrir en veille (0 RAM)",
              onClick: () => send({ cmd: "new_tab", url: bm.url, background: true }),
            },
            {
              icon: "shield",
              label: "Ouvrir en fenêtre privée",
              onClick: () => send({ cmd: "open_url_in_private", url: bm.url }),
            },
            { type: "sep" },
            {
              icon: "copy",
              label: "Copier le lien",
              onClick: () => bmCopyUrl(bm.url, null),
            },
            {
              icon: "edit",
              label: "Modifier",
              onClick: () => startInlineEdit(bm),
            },
            { type: "sep" },
            { type: "label", label: "Déplacer vers" },
            ...folders
              .filter(f => f !== (bm.folder || BM_DEFAULT_FOLDER))
              .map(f => ({
                icon: f === BM_DEFAULT_FOLDER ? "layout" : "folder",
                label: f,
                onClick: () => {
                  send({ cmd: "move_bookmark", id: bm.id, folder: f, target_id: null, place_after: false });
                  showBmToast(`Déplacé vers « ${f} »`);
                },
              })),
            { type: "sep" },
            {
              icon: "trash",
              label: "Supprimer",
              danger: true,
              onClick: () => bmRemoveBookmarksWithUndo([bm]),
            },
          ];

      openBmMenu({ x: e.clientX, y: e.clientY }, items);
    };

    const attachDragHandlers = (el, bm, isGrid) => {
      el.draggable = true;
      el.addEventListener("dragstart", (e) => {
        if (e.target.closest("button, input, select")) {
          e.preventDefault();
          return;
        }
        bmDragIds = bmSelectedIds.has(bm.id) && bmSelectedIds.size > 1
          ? Array.from(bmSelectedIds)
          : [bm.id];
        el.classList.add("dragging");
        e.dataTransfer.effectAllowed = "move";
        e.dataTransfer.setData("text/plain", bm.url);
      });
      el.addEventListener("dragend", () => {
        el.classList.remove("dragging");
        document.querySelectorAll(".drop-before, .drop-after, .drag-over, .drag-over-section").forEach(n => {
          n.classList.remove("drop-before", "drop-after", "drag-over", "drag-over-section");
        });
        bmDragIds = null;
        if (pendingSnapshot) {
          const snap = pendingSnapshot;
          pendingSnapshot = null;
          state = snap;
          renderAll();
        }
      });
      if (canReorder) {
        el.addEventListener("dragover", (e) => {
          if (!bmDragIds || bmDragIds.length !== 1 || bmDragIds[0] === bm.id) return;
          e.preventDefault();
          e.dataTransfer.dropEffect = "move";
          const r = el.getBoundingClientRect();
          const after = isGrid
            ? (e.clientX - r.left) > r.width / 2
            : (e.clientY - r.top) > r.height / 2;
          el.classList.toggle("drop-before", !after);
          el.classList.toggle("drop-after", after);
        });
        el.addEventListener("dragleave", () => {
          el.classList.remove("drop-before", "drop-after");
        });
        el.addEventListener("drop", (e) => {
          if (!bmDragIds || bmDragIds.length !== 1 || bmDragIds[0] === bm.id) return;
          e.preventDefault();
          const after = el.classList.contains("drop-after");
          el.classList.remove("drop-before", "drop-after");
          const draggedId = bmDragIds[0];
          bmDragIds = null;
          send({
            cmd: "move_bookmark",
            id: draggedId,
            folder: bm.folder || BM_DEFAULT_FOLDER,
            target_id: bm.id,
            place_after: after,
          });
        });
      }
    };

    const buildBookmarkItem = (bm, hideFolderPillInGroup = false) => {
      if (bmEditingId === bm.id) {
        return buildInlineEditor(bm);
      }
      const isSelected = bmSelectedIds.has(bm.id);
      const isKbActive = bmKbActiveId === bm.id;
      const parts = bmUrlParts(bm.url);
      const dateStr = bmFormatRelativeDate(bm.created_at_ms);

      const makeCheckBtn = () => {
        const cb = document.createElement("button");
        cb.type = "button";
        cb.className = "bm-check" + (isSelected ? " checked" : "");
        cb.title = isSelected ? "Désélectionner" : "Sélectionner (Shift+clic pour une plage)";
        cb.setAttribute("aria-label", isSelected ? "Désélectionner le favori" : "Sélectionner le favori");
        cb.setAttribute("aria-pressed", isSelected ? "true" : "false");
        cb.innerHTML = iconSvg("check", "icon-xs");
        cb.addEventListener("click", (e) => {
          e.stopPropagation();
          bmToggleSelect(bm.id, e.shiftKey);
        });
        return cb;
      };

      const makeActions = (cls) => {
        const acts = document.createElement("div");
        acts.className = cls;

        const bgBtn = document.createElement("button");
        bgBtn.type = "button";
        bgBtn.className = "bm-act-btn";
        bgBtn.title = "Ouvrir en veille (0 RAM)";
        bgBtn.setAttribute("aria-label", "Ouvrir en veille");
        bgBtn.innerHTML = iconSvg("moon", "icon-sm");
        bgBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          send({ cmd: "new_tab", url: bm.url, background: true });
          showBmToast("Onglet ouvert en veille (0 RAM)");
        });

        const copyBtn = document.createElement("button");
        copyBtn.type = "button";
        copyBtn.className = "bm-act-btn";
        copyBtn.title = "Copier le lien";
        copyBtn.setAttribute("aria-label", "Copier le lien");
        copyBtn.innerHTML = iconSvg("copy", "icon-sm");
        copyBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          bmCopyUrl(bm.url, copyBtn);
        });

        const editBtn = document.createElement("button");
        editBtn.type = "button";
        editBtn.className = "bm-act-btn";
        editBtn.title = "Modifier";
        editBtn.setAttribute("aria-label", "Modifier le favori");
        editBtn.innerHTML = iconSvg("edit", "icon-sm");
        editBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          startInlineEdit(bm);
        });

        const delBtn = document.createElement("button");
        delBtn.type = "button";
        delBtn.className = "bm-act-btn danger";
        delBtn.title = "Supprimer";
        delBtn.setAttribute("aria-label", "Supprimer le favori");
        delBtn.innerHTML = iconSvg("trash", "icon-sm");
        delBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          bmRemoveBookmarksWithUndo([bm]);
        });

        acts.append(bgBtn, copyBtn, editBtn, delBtn);
        return acts;
      };

      const wireOpenAndMenu = (el) => {
        el.dataset.bmId = String(bm.id);
        el.addEventListener("mousedown", (e) => {
          if (e.button === 1 && !e.target.closest("button")) e.preventDefault();
        });
        el.addEventListener("click", (e) => {
          if (e.target.closest("button")) return;
          if (e.shiftKey || bmSelectedIds.size > 0) {
            if (e.shiftKey || e.ctrlKey || e.metaKey) {
              bmToggleSelect(bm.id, e.shiftKey);
              return;
            }
          }
          openUrlWithDisposition(bm.url, linkDispositionFromEvent(e));
        });
        el.addEventListener("auxclick", (e) => {
          if (e.button === 1 && !e.target.closest("button")) {
            e.preventDefault();
            openUrlWithDisposition(bm.url, linkDispositionFromEvent(e));
          }
        });
        el.addEventListener("contextmenu", (e) => openBookmarkContextMenu(e, bm));
      };

      const makeFolderPill = () => {
        const folderName = bm.folder || BM_DEFAULT_FOLDER;
        const pill = document.createElement("button");
        pill.type = "button";
        pill.className = "bm-folder-pill";
        pill.title = `Afficher le dossier « ${folderName} »`;
        pill.innerHTML = `${iconSvg(folderName === BM_DEFAULT_FOLDER ? "layout" : "folder", "icon-xs")}<span>${escapeHtml(folderName)}</span>`;
        pill.addEventListener("click", (e) => {
          e.stopPropagation();
          bmSelectedFolder = folderName;
          bmSelectedIds.clear();
          bmForceRerender = true;
          renderBookmarksPage(true);
        });
        return pill;
      };

      // ---- GRID CARD ----
      if (bmViewMode === "grid") {
        const card = document.createElement("div");
        card.className = "bm-card" + (isSelected ? " selected" : "") + (isKbActive ? " kb-active" : "");
        wireOpenAndMenu(card);
        attachDragHandlers(card, bm, true);

        const top = document.createElement("div");
        top.className = "bm-card-top";
        const lead = document.createElement("div");
        lead.className = "bm-card-lead";
        const fav = document.createElement("span");
        fav.className = "bm-favicon";
        applyFaviconToBadge(fav, lookupSiteFavicon(bm.url), urlHostLetter(bm.url, bm.title));
        lead.append(fav, makeCheckBtn());
        top.append(lead, makeActions("bm-card-actions"));

        const body = document.createElement("div");
        body.className = "bm-card-body";
        const t = document.createElement("div");
        t.className = "bm-card-title";
        t.innerHTML = highlightMatch(bm.title, bmSearchQuery);
        const u = document.createElement("div");
        u.className = "bm-card-url";
        u.title = bm.url;
        u.innerHTML = highlightMatch(parts.host + (parts.path ? parts.path : ""), bmSearchQuery);
        body.append(t, u);

        const foot = document.createElement("div");
        foot.className = "bm-card-foot";
        if (showFolderPill && !hideFolderPillInGroup) {
          foot.appendChild(makeFolderPill());
        }
        const dt = document.createElement("span");
        dt.className = "bm-card-date";
        dt.textContent = dateStr || parts.host;
        foot.appendChild(dt);

        card.append(top, body, foot);
        return card;
      }

      // ---- LIST ROW ----
      const row = document.createElement("div");
      row.className = "bm-row" + (isSelected ? " selected" : "") + (isKbActive ? " kb-active" : "");
      wireOpenAndMenu(row);
      attachDragHandlers(row, bm, false);

      const lead = document.createElement("div");
      lead.className = "bm-row-lead";

      const grip = document.createElement("span");
      grip.className = "bm-drag-handle" + (canReorder ? "" : " hidden");
      grip.title = "Glisser pour réorganiser ou déplacer vers un dossier";
      grip.innerHTML = iconSvg("grip", "icon-xs");

      const fav = document.createElement("span");
      fav.className = "bm-favicon";
      applyFaviconToBadge(fav, lookupSiteFavicon(bm.url), urlHostLetter(bm.url, bm.title));

      lead.append(grip, makeCheckBtn(), fav);

      const main = document.createElement("div");
      main.className = "bm-row-main";
      const t = document.createElement("div");
      t.className = "bm-row-title";
      t.innerHTML = highlightMatch(bm.title, bmSearchQuery);
      const u = document.createElement("div");
      u.className = "bm-row-url";
      u.title = bm.url;
      u.innerHTML = `<span class="bm-host">${highlightMatch(parts.host, bmSearchQuery)}</span>${parts.path ? highlightMatch(parts.path, bmSearchQuery) : ""}`;
      main.append(t, u);

      row.append(lead, main);
      if (showFolderPill && !hideFolderPillInGroup) {
        row.appendChild(makeFolderPill());
      }
      if (dateStr) {
        const dt = document.createElement("span");
        dt.className = "bm-row-date";
        dt.textContent = dateStr;
        row.appendChild(dt);
      }
      row.appendChild(makeActions("bm-row-actions"));
      return row;
    };

    const renderGroupContainer = (items, hideFolderPillInGroup = false) => {
      if (bmViewMode === "grid") {
        const grid = document.createElement("div");
        grid.className = "bm-grid";
        items.forEach(bm => grid.appendChild(buildBookmarkItem(bm, hideFolderPillInGroup)));
        return grid;
      }
      const panel = document.createElement("div");
      panel.className = "pref-group";
      items.forEach(bm => panel.appendChild(buildBookmarkItem(bm, hideFolderPillInGroup)));
      return panel;
    };

    // Group by folder cleanly when viewing "Tous les favoris" in manual order without active search
    if (bmSelectedFolder === "__all__" && bmSortMode === "manual" && !bmSearchQuery.trim()) {
      folders.forEach(folderName => {
        const groupItems = visible.filter(b => (b.folder || BM_DEFAULT_FOLDER) === folderName);
        if (groupItems.length === 0) return;

        const sec = document.createElement("div");
        sec.className = "bm-section";

        const head = document.createElement("div");
        head.className = "bm-section-head";

        const titleBtn = document.createElement("button");
        titleBtn.type = "button";
        titleBtn.className = "bm-section-title-btn";
        titleBtn.innerHTML = `${iconSvg(folderName === BM_DEFAULT_FOLDER ? "layout" : "folder", "icon-sm")}<span>${escapeHtml(folderName)}</span><span class="bm-section-count">${groupItems.length}</span>`;
        titleBtn.addEventListener("click", () => {
          bmSelectedFolder = folderName;
          bmSelectedIds.clear();
          bmForceRerender = true;
          renderBookmarksPage(true);
        });

        const headActs = document.createElement("div");
        headActs.className = "bm-section-head-actions";
        const openGrpBtn = document.createElement("button");
        openGrpBtn.type = "button";
        openGrpBtn.className = "btn-ghost btn-sm";
        openGrpBtn.title = `Ouvrir les ${groupItems.length} favoris de ce dossier en veille (0 RAM)`;
        openGrpBtn.innerHTML = `${iconSvg("moon", "icon-xs")}<span>Ouvrir en veille</span>`;
        openGrpBtn.addEventListener("click", () => bmOpenFolderDeferred(folderName));
        headActs.appendChild(openGrpBtn);

        head.append(titleBtn, headActs);

        // Allow dropping onto section header to move into this folder
        sec.addEventListener("dragover", (e) => {
          if (!bmDragIds || bmDragIds.length === 0) return;
          e.preventDefault();
          sec.classList.add("drag-over-section");
        });
        sec.addEventListener("dragleave", (e) => {
          if (!sec.contains(e.relatedTarget)) sec.classList.remove("drag-over-section");
        });
        sec.addEventListener("drop", (e) => {
          sec.classList.remove("drag-over-section");
          if (e.defaultPrevented || !bmDragIds || bmDragIds.length === 0) return;
          e.preventDefault();
          const ids = [...bmDragIds];
          bmDragIds = null;
          if (ids.length === 1) {
            send({ cmd: "move_bookmark", id: ids[0], folder: folderName, target_id: null, place_after: false });
          } else {
            send({ cmd: "move_bookmarks_to_folder", ids, folder: folderName });
            bmSelectedIds.clear();
          }
          showBmToast(`Déplacé vers « ${folderName} »`);
        });

        sec.append(head, renderGroupContainer(groupItems, true));
        slot.appendChild(sec);
      });
      return;
    }

    slot.appendChild(renderGroupContainer(visible, false));
  }

