  /* ================= TAB DRAG & DROP ================= */
  function clearDropIndicators() {
    document.querySelectorAll(".drop-before, .drop-after, .drop-target, .drop-hover").forEach(el => {
      el.classList.remove("drop-before", "drop-after", "drop-target", "drop-hover");
    });
  }

  function flashWorkspaceSelector(workspaceId) {
    ["sidebar-ws-btn", "top-ws-btn"].forEach(id => {
      const el = document.getElementById(id);
      if (!el) return;
      el.classList.add("drop-flash");
      setTimeout(() => el.classList.remove("drop-flash"), 500);
    });
    if (workspaceId != null) {
      const railBtn = document.querySelector(`.ws-rail-btn[data-workspace-id="${workspaceId}"]`);
      if (railBtn) {
        railBtn.classList.add("drop-flash");
        setTimeout(() => railBtn.classList.remove("drop-flash"), 500);
      }
    }
  }

  function bindWorkspaceDropTarget(el, workspaceId) {
    el.dataset.dropWorkspaceId = String(workspaceId);
  }

  function populateWorkspaceDropBars() {
    const sbBar = document.getElementById("sidebar-ws-drop-bar");
    const topBar = document.getElementById("top-ws-drop-bar");
    const wsRail = document.getElementById("ws-rail");
    if (!sbBar || !topBar || !state) return;
    const others = (state.workspaces || []).filter(w => w.id !== state.active_workspace_id);
    sbBar.innerHTML = "";
    topBar.innerHTML = "";

    if (others.length === 0) {
      sbBar.classList.remove("visible");
      topBar.classList.remove("visible");
      if (wsRail) wsRail.classList.remove("drag-active");
      return;
    }

    // When the Opera GX workspace icon rail is visible, its icons are direct drop targets
    if ((state.settings.workspace_display || "selector") === "sidebar") {
      sbBar.classList.remove("visible");
      topBar.classList.remove("visible");
      if (wsRail) wsRail.classList.add("drag-active");
      return;
    }

    if (!inlineWsOpen || (state.settings.sidebar_collapsed && !sidebarHoverExpanded)) {
      const lbl = document.createElement("div");
      lbl.className = "ws-drop-bar-label";
      lbl.textContent = "Déplacer vers un espace";
      const chips = document.createElement("div");
      chips.className = "ws-drop-chips";
      others.forEach(w => {
        const chip = document.createElement("div");
        chip.className = "ws-drop-chip";
        chip.title = `Déplacer vers ${w.name}`;
        const dot = document.createElement("span");
        dot.className = "ws-dot";
        dot.style.background = colorVar(w.color);
        const ic = document.createElement("span");
        ic.className = "ws-icon";
        renderWorkspaceIcon(ic, w.icon, "icon-xs");
        if (w.icon.startsWith("svg:")) ic.style.color = colorVar(w.color);
        const nm = document.createElement("span");
        nm.className = "ws-drop-chip-name";
        nm.textContent = w.name;
        chip.append(dot, ic, nm);
        bindWorkspaceDropTarget(chip, w.id);
        chips.appendChild(chip);
      });
      sbBar.append(lbl, chips);
      sbBar.classList.add("visible");
    }

    if (state.settings.layout === "top") {
      others.forEach(w => {
        const chip = document.createElement("div");
        chip.className = "ws-drop-chip";
        chip.title = `Déplacer vers ${w.name}`;
        const dot = document.createElement("span");
        dot.className = "ws-dot";
        dot.style.background = colorVar(w.color);
        const ic = document.createElement("span");
        ic.className = "ws-icon";
        renderWorkspaceIcon(ic, w.icon, "icon-xs");
        if (w.icon.startsWith("svg:")) ic.style.color = colorVar(w.color);
        const nm = document.createElement("span");
        nm.className = "ws-drop-chip-name";
        nm.textContent = w.name;
        chip.append(dot, ic, nm);
        bindWorkspaceDropTarget(chip, w.id);
        topBar.appendChild(chip);
      });
      topBar.classList.add("visible");
    }
  }

  function startTabDrag(tab, index, el, pointerId) {
    cancelTabHoverPreview();
    dragTabId = tab.id;
    dragTabPinned = !!tab.pinned;
    dragFromIndex = index;
    dragPointerId = pointerId != null ? pointerId : null;
    dragSourceEl = el;
    dragDetached = false;
    dragLastMoveSentAt = 0;
    if (el) {
      el.classList.add("dragging");
      if (pointerId != null && typeof el.setPointerCapture === "function") {
        try { el.setPointerCapture(pointerId); } catch (_) {}
      }
    }
    document.body.classList.add("tab-dragging");
    populateWorkspaceDropBars();
    send({ cmd: "tab_drag_start", tab_id: tab.id });
  }

  function endTabDrag() {
    if (wsHoverExpandTimer) {
      clearTimeout(wsHoverExpandTimer);
      wsHoverExpandTimer = null;
    }
    if (dragSourceEl && dragPointerId != null && typeof dragSourceEl.releasePointerCapture === "function") {
      try { dragSourceEl.releasePointerCapture(dragPointerId); } catch (_) {}
    }
    if (splitDropOverlayActive) {
      setSplitDropOverlayActive(false);
    }
    dragTabId = null;
    dragFromIndex = -1;
    dragPointerId = null;
    dragSourceEl = null;
    dragDetached = false;
    pendingTabDrag = null;
    document.body.classList.remove("tab-dragging", "tab-dragging-detached");
    clearDropIndicators();
    document.querySelectorAll(".dragging").forEach(el => el.classList.remove("dragging"));
    const sbBar = document.getElementById("sidebar-ws-drop-bar");
    const topBar = document.getElementById("top-ws-drop-bar");
    const wsRail = document.getElementById("ws-rail");
    if (sbBar) { sbBar.classList.remove("visible"); sbBar.innerHTML = ""; }
    if (topBar) { topBar.classList.remove("visible"); topBar.innerHTML = ""; }
    if (wsRail) wsRail.classList.remove("drag-active");
    document.querySelectorAll(".tab-group-header.drag-over, .top-group-chip.drag-over").forEach(el => el.classList.remove("drag-over"));
    maybeReleaseSidebarHover();
    if (pendingSnapshot) {
      const snap = pendingSnapshot;
      pendingSnapshot = null;
      state = snap;
      renderAll();
    }
  }

  function isTabDragDetached(clientX, clientY) {
    if (
      clientX < -16 ||
      clientY < -16 ||
      clientX > window.innerWidth + 16 ||
      clientY > window.innerHeight + 16
    ) {
      return true;
    }
    const layout = (state && state.settings && state.settings.layout) || "left";
    const rects = [];
    if (layout === "top") {
      const topStrip = document.getElementById("topstrip");
      if (topStrip) rects.push(topStrip.getBoundingClientRect());
      const topWsBar = document.getElementById("top-ws-drop-bar");
      if (topWsBar && topWsBar.classList.contains("visible")) {
        rects.push(topWsBar.getBoundingClientRect());
      }
    } else {
      const sidebar = document.getElementById("sidebar");
      if (sidebar) rects.push(sidebar.getBoundingClientRect());
      const wsRail = document.getElementById("ws-rail");
      if (wsRail && wsRail.offsetWidth > 0) rects.push(wsRail.getBoundingClientRect());
    }
    if (rects.length === 0) return false;
    let left = Infinity, top = Infinity, right = -Infinity, bottom = -Infinity;
    for (const r of rects) {
      if (r.width <= 0 && r.height <= 0) continue;
      if (r.left < left) left = r.left;
      if (r.top < top) top = r.top;
      if (r.right > right) right = r.right;
      if (r.bottom > bottom) bottom = r.bottom;
    }
    if (!isFinite(left)) return false;
    // Hysteresis: require a wider pull to detach, tighter pull to re-attach smoothly
    const padX = layout === "top" ? (dragDetached ? 10 : 26) : (dragDetached ? 18 : 52);
    const padY = layout === "top" ? (dragDetached ? 14 : 44) : (dragDetached ? 16 : 42);
    return (
      clientX < left - padX ||
      clientX > right + padX ||
      clientY < top - padY ||
      clientY > bottom + padY
    );
  }

  function resolveTabDropTarget(clientX, clientY, draggedTabId, draggedPinned, isExternal) {
    if (
      clientX < 0 ||
      clientY < 0 ||
      clientX > window.innerWidth ||
      clientY > window.innerHeight
    ) {
      return null;
    }
    const rawEl = document.elementFromPoint(clientX, clientY);
    if (!rawEl) return null;

    // 1. Workspace drop target (drop bar chip, inline drawer item, or workspace rail icon)
    const wsTarget = rawEl.closest("[data-drop-workspace-id], .ws-rail-btn[data-workspace-id]");
    if (wsTarget) {
      const wsId = Number(wsTarget.dataset.dropWorkspaceId || wsTarget.dataset.workspaceId);
      if (Number.isFinite(wsId) && (isExternal || !state || state.active_workspace_id !== wsId)) {
        return { kind: "workspace", el: wsTarget, workspaceId: wsId };
      }
    }

    // 2. Sidebar workspace selector button (hover-to-expand drawer during intra-window drag)
    if (!isExternal) {
      const sbWsBtn = rawEl.closest("#sidebar-ws-btn");
      if (sbWsBtn && state && state.workspaces && state.workspaces.length > 1) {
        return { kind: "ws_selector", el: sbWsBtn };
      }
    }

    // 3. Tab sub-group header / top group chip (non-pinned tabs only)
    if (!draggedPinned) {
      const grpEl = rawEl.closest(".tab-group-header[data-group-id], .top-group-chip[data-group-id]");
      if (grpEl) {
        const groupId = Number(grpEl.dataset.groupId);
        if (Number.isFinite(groupId)) {
          return { kind: "group", el: grpEl, groupId };
        }
      }
    }

    // 4. Tab element (sidebar row, top tab, or pinned tile)
    const tabEl = rawEl.closest(".tab-row[data-tab-id], .top-tab[data-tab-id], .pinned-tile[data-tab-id]");
    if (tabEl) {
      const targetTabId = Number(tabEl.dataset.tabId);
      const meta = tabDataById.get(targetTabId);
      if (meta) {
        if (!isExternal && targetTabId === draggedTabId) {
          return { kind: "self", el: tabEl };
        }
        if (!!meta.tab.pinned === !!draggedPinned) {
          const rect = tabEl.getBoundingClientRect();
          const isHoriz =
            tabEl.classList.contains("top-tab") ||
            (tabEl.classList.contains("pinned-tile") &&
              !(state && state.settings && state.settings.sidebar_collapsed && !sidebarHoverExpanded));
          const after = isHoriz
            ? clientX > rect.left + rect.width / 2
            : clientY > rect.top + rect.height / 2;
          return { kind: "tab", el: tabEl, targetTabId, meta, after };
        }
      }
    }

    // 5. Trailing empty area of the tab strip
    const stripEl = rawEl.closest("#sidebar-tabs, #top-tabs-scroll, #top-tabs-track, #top-drag-spacer");
    if (stripEl) {
      return { kind: "strip_end", el: stripEl };
    }

    return null;
  }

  function finishTabDrag(e, cancelled) {
    if (dragTabId === null) {
      pendingTabDrag = null;
      return;
    }
    suppressTabClickUntil = Date.now() + 260;
    const movedId = dragTabId;
    const movedPinned = dragTabPinned;
    const fromIdx = dragFromIndex;
    const clientX = e && typeof e.clientX === "number" ? e.clientX : -9999;
    const clientY = e && typeof e.clientY === "number" ? e.clientY : -9999;
    const screenX = e && typeof e.screenX === "number" ? e.screenX : null;
    const screenY = e && typeof e.screenY === "number" ? e.screenY : null;
    const wasDetached = e ? isTabDragDetached(clientX, clientY) : dragDetached;

    if (!cancelled && splitDropOverlayActive && splitDropCurrentTarget) {
      const dropAction = splitDropCurrentTarget.action;
      endTabDrag();
      send({ cmd: "tab_drag_end", tab_id: movedId, handled_locally: true });
      send({ cmd: "drop_tab_in_split", tab_id: movedId, action: dropAction });
      return;
    }

    if (!cancelled && !wasDetached && e) {
      const hit = resolveTabDropTarget(clientX, clientY, movedId, movedPinned, false);
      if (hit && hit.kind === "workspace") {
        endTabDrag();
        flashWorkspaceSelector(hit.workspaceId);
        send({ cmd: "tab_drag_end", tab_id: movedId, handled_locally: true });
        send({ cmd: "move_tab_to_workspace", tab_id: movedId, workspace_id: hit.workspaceId });
        return;
      }
      if (hit && hit.kind === "group") {
        endTabDrag();
        send({ cmd: "tab_drag_end", tab_id: movedId, handled_locally: true });
        send({ cmd: "add_tab_to_group", tab_id: movedId, group_id: hit.groupId });
        return;
      }
      if (hit && hit.kind === "tab") {
        const rawPos = hit.after ? hit.meta.index + 1 : hit.meta.index;
        const finalIdx = fromIdx < rawPos ? rawPos - 1 : rawPos;
        const movedMeta = tabDataById.get(movedId);
        const targetGroup = hit.meta.tab.pinned ? undefined : (hit.meta.tab.group_id ?? null);
        const groupChanged =
          movedMeta &&
          !hit.meta.tab.pinned &&
          (movedMeta.tab.group_id ?? null) !== targetGroup;
        const unchanged = finalIdx === fromIdx && !groupChanged;
        endTabDrag();
        send({ cmd: "tab_drag_end", tab_id: movedId, handled_locally: true });
        if (!unchanged) {
          const payload = { cmd: "reorder_tab", tab_id: movedId, target_index: Math.max(0, finalIdx) };
          if (targetGroup !== undefined) payload.target_group_id = targetGroup;
          send(payload);
        }
        return;
      }
      if (hit && hit.kind === "strip_end") {
        const ws = activeWorkspace();
        endTabDrag();
        send({ cmd: "tab_drag_end", tab_id: movedId, handled_locally: true });
        if (ws && ws.tabs.length > 1) {
          send({ cmd: "reorder_tab", tab_id: movedId, target_index: ws.tabs.length - 1 });
        }
        return;
      }
      // Dropped inside the tab strip on self or non-reorder space -> local no-op
      endTabDrag();
      send({ cmd: "tab_drag_end", tab_id: movedId, handled_locally: true });
      return;
    }

    endTabDrag();
    send({
      cmd: "tab_drag_end",
      tab_id: movedId,
      handled_locally: false,
      cancelled: !!cancelled,
      detached: !!wasDetached,
      screen_x: screenX,
      screen_y: screenY,
    });
  }

  window.addEventListener("pointermove", (e) => {
    if (pendingTabDrag && dragTabId === null) {
      if ((e.buttons & 1) === 0) {
        pendingTabDrag = null;
        return;
      }
      const dist = Math.hypot(e.clientX - pendingTabDrag.startX, e.clientY - pendingTabDrag.startY);
      if (dist < 5) return;
      const pending = pendingTabDrag;
      pendingTabDrag = null;
      const meta = tabDataById.get(pending.tabId);
      if (!meta) return;
      startTabDrag(meta.tab, meta.index, pending.el, e.pointerId);
    }

    if (dragTabId === null) return;
    if ((e.buttons & 1) === 0) {
      finishTabDrag(e, false);
      return;
    }

    // Check if dragging over #content-slot -> live Split Snap Drop Overlay!
    const overContent = isPointInContentSlot(e.clientX, e.clientY);
    if (overContent) {
      if (!splitDropOverlayActive) {
        setSplitDropOverlayActive(true);
      }
      updateSplitDropPreview(e.clientX, e.clientY, dragTabId);
      const detached = false;
      const detachedChanged = detached !== dragDetached;
      dragDetached = false;
      document.body.classList.remove("tab-dragging-detached");
      clearDropIndicators();
      if (detachedChanged) {
        send({
          cmd: "tab_drag_move",
          tab_id: dragTabId,
          detached: false,
          screen_x: e.screenX,
          screen_y: e.screenY,
        });
      }
      return;
    } else if (splitDropOverlayActive) {
      setSplitDropOverlayActive(false);
    }

    const detached = isTabDragDetached(e.clientX, e.clientY);
    const detachedChanged = detached !== dragDetached;
    dragDetached = detached;
    document.body.classList.toggle("tab-dragging-detached", detached);

    clearDropIndicators();
    document.querySelectorAll(".tab-group-header.drag-over, .top-group-chip.drag-over").forEach(el => el.classList.remove("drag-over"));

    if (!detached) {
      const hit = resolveTabDropTarget(e.clientX, e.clientY, dragTabId, dragTabPinned, false);
      if (hit && hit.kind === "workspace") {
        hit.el.classList.add("drop-target");
      } else if (hit && hit.kind === "group") {
        hit.el.classList.add("drag-over");
      } else if (hit && hit.kind === "tab") {
        hit.el.classList.toggle("drop-after", hit.after);
        hit.el.classList.toggle("drop-before", !hit.after);
      } else if (hit && hit.kind === "ws_selector") {
        hit.el.classList.add("drop-hover");
        if (!inlineWsOpen && !(state.settings.sidebar_collapsed && !sidebarHoverExpanded) && !wsHoverExpandTimer) {
          wsHoverExpandTimer = setTimeout(() => {
            wsHoverExpandTimer = null;
            if (dragTabId !== null && !inlineWsOpen) {
              inlineWsOpen = true;
              renderInlineWorkspaces();
              const sbBar = document.getElementById("sidebar-ws-drop-bar");
              if (sbBar) { sbBar.classList.remove("visible"); sbBar.innerHTML = ""; }
            }
          }, 220);
        }
      }
      if (!hit || hit.kind !== "ws_selector") {
        if (wsHoverExpandTimer) {
          clearTimeout(wsHoverExpandTimer);
          wsHoverExpandTimer = null;
        }
      }
    } else if (wsHoverExpandTimer) {
      clearTimeout(wsHoverExpandTimer);
      wsHoverExpandTimer = null;
    }

    const now = performance.now();
    if (detachedChanged || now - dragLastMoveSentAt >= 16) {
      dragLastMoveSentAt = now;
      send({
        cmd: "tab_drag_move",
        tab_id: dragTabId,
        detached,
        screen_x: e.screenX,
        screen_y: e.screenY,
      });
    }
  });

  window.addEventListener("pointerup", (e) => {
    pendingTabDrag = null;
    if (dragTabId !== null) {
      finishTabDrag(e, false);
    }
  });

  window.addEventListener("pointercancel", () => {
    pendingTabDrag = null;
    if (dragTabId !== null) {
      finishTabDrag(null, true);
    }
  });

  window.addEventListener("blur", () => {
    pendingTabDrag = null;
    if (dragTabId !== null) {
      finishTabDrag(null, true);
    }
  });

  window.addEventListener("mousedown", (e) => {
    if (e.button === 2 && dragTabId !== null) {
      e.preventDefault();
      finishTabDrag(null, true);
    }
  });

  // External cross-window drag hover / leave hooks invoked by the Rust shell runtime
  window.__chromanionExternalDragHover = (payload) => {
    if (!payload || !state) return;
    externalDragActive = true;
    document.body.classList.add("external-tab-drag-over");
    clearDropIndicators();
    document.querySelectorAll(".tab-group-header.drag-over, .top-group-chip.drag-over").forEach(el => el.classList.remove("drag-over"));

    const ws = activeWorkspace();
    const hit = resolveTabDropTarget(payload.x, payload.y, payload.tabId, !!payload.pinned, true);
    const hint = { workspace_id: null, target_index: null, target_group_id: null };

    if (hit && hit.kind === "workspace") {
      hit.el.classList.add("drop-target");
      hint.workspace_id = hit.workspaceId;
    } else if (hit && hit.kind === "group") {
      hit.el.classList.add("drag-over");
      hint.target_group_id = hit.groupId;
      if (ws) {
        let lastInGroup = -1;
        ws.tabs.forEach((t, idx) => {
          if (t.group_id === hit.groupId) lastInGroup = idx;
        });
        hint.target_index = lastInGroup >= 0 ? lastInGroup + 1 : ws.tabs.length;
      }
    } else if (hit && hit.kind === "tab") {
      hit.el.classList.toggle("drop-after", hit.after);
      hit.el.classList.toggle("drop-before", !hit.after);
      hint.target_index = hit.after ? hit.meta.index + 1 : hit.meta.index;
      if (!hit.meta.tab.pinned && hit.meta.tab.group_id != null) {
        hint.target_group_id = hit.meta.tab.group_id;
      }
    } else if (ws) {
      hint.target_index = ws.tabs.length;
    }

    const sig = JSON.stringify(hint);
    if (sig !== externalDragLastHintSig) {
      externalDragLastHintSig = sig;
      const msg = { cmd: "tab_drag_target_hint" };
      if (hint.workspace_id !== null) msg.workspace_id = hint.workspace_id;
      if (hint.target_index !== null) msg.target_index = hint.target_index;
      if (hint.target_group_id !== null) msg.target_group_id = hint.target_group_id;
      send(msg);
    }
  };

  window.__chromanionExternalDragLeave = () => {
    if (!externalDragActive) return;
    externalDragActive = false;
    externalDragLastHintSig = "";
    document.body.classList.remove("external-tab-drag-over");
    clearDropIndicators();
    document.querySelectorAll(".tab-group-header.drag-over, .top-group-chip.drag-over").forEach(el => el.classList.remove("drag-over"));
  };

  function attachTabDragHandlers(el, tabId, _getIsHorizontal) {
    el.draggable = false;
    el.addEventListener("dragstart", (e) => e.preventDefault());
    el.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return;
      if (e.target.closest("button")) return;
      if (activeModal) return;
      pendingTabDrag = {
        tabId,
        pointerId: e.pointerId,
        startX: e.clientX,
        startY: e.clientY,
        el,
      };
    });
  }

  function createSidebarGroupHeader(groupId) {
    const hdr = document.createElement("div");
    hdr.className = "tab-group-header";
    hdr.dataset.groupId = String(groupId);
    hdr.setAttribute("role", "button");

    const dot = document.createElement("span");
    dot.className = "tab-group-dot";
    const chev = document.createElement("span");
    chev.className = "tab-group-chev";
    chev.innerHTML = iconSvg("chevronRight", "icon-xs");
    const nameEl = document.createElement("span");
    nameEl.className = "tab-group-name";
    const countEl = document.createElement("span");
    countEl.className = "tab-group-count";

    const actions = document.createElement("span");
    actions.className = "tab-group-actions";
    const addBtn = document.createElement("button");
    addBtn.type = "button";
    addBtn.className = "tab-mini-btn";
    addBtn.title = "Nouvel onglet dans ce sous-groupe";
    addBtn.innerHTML = iconSvg("plus", "icon-xs");
    addBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      send({ cmd: "new_tab_in_group", group_id: groupId });
    });
    const menuBtn = document.createElement("button");
    menuBtn.type = "button";
    menuBtn.className = "tab-mini-btn";
    menuBtn.title = "Options du sous-groupe";
    menuBtn.innerHTML = iconSvg("dots", "icon-xs");
    menuBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      openModal({ type: "group_menu", group_id: groupId });
    });
    actions.append(addBtn, menuBtn);

    hdr.append(dot, chev, nameEl, countEl, actions);
    hdr.addEventListener("click", () => send({ cmd: "toggle_tab_group_collapsed", group_id: groupId }));
    hdr.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      openModal({ type: "group_menu", group_id: groupId });
    });
    hdr.addEventListener("dragover", (e) => {
      if (dragTabId === null || dragTabPinned) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = "move";
      hdr.classList.add("drag-over");
    });
    hdr.addEventListener("dragleave", () => hdr.classList.remove("drag-over"));
    hdr.addEventListener("drop", (e) => {
      if (dragTabId === null || dragTabPinned) return;
      e.preventDefault();
      e.stopPropagation();
      const movedId = dragTabId;
      hdr.classList.remove("drag-over");
      endTabDrag();
      send({ cmd: "add_tab_to_group", tab_id: movedId, group_id: groupId });
    });
    return hdr;
  }

  function createTopGroupChip(groupId) {
    const chip = document.createElement("button");
    chip.type = "button";
    chip.className = "top-group-chip";
    chip.dataset.groupId = String(groupId);
    const dot = document.createElement("span");
    dot.className = "tab-group-dot";
    const nameEl = document.createElement("span");
    nameEl.className = "top-group-chip-name";
    const countEl = document.createElement("span");
    countEl.className = "top-group-chip-count";
    chip.append(dot, nameEl, countEl);
    chip.addEventListener("click", () => send({ cmd: "toggle_tab_group_collapsed", group_id: groupId }));
    chip.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      openModal({ type: "group_menu", group_id: groupId });
    });
    chip.addEventListener("dragover", (e) => {
      if (dragTabId === null || dragTabPinned) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = "move";
      chip.classList.add("drag-over");
    });
    chip.addEventListener("dragleave", () => chip.classList.remove("drag-over"));
    chip.addEventListener("drop", (e) => {
      if (dragTabId === null || dragTabPinned) return;
      e.preventDefault();
      e.stopPropagation();
      const movedId = dragTabId;
      chip.classList.remove("drag-over");
      endTabDrag();
      send({ cmd: "add_tab_to_group", tab_id: movedId, group_id: groupId });
    });
    return chip;
  }

  function createPinnedTileElement(tabId) {
    const tile = document.createElement("div");
    tile.className = "pinned-tile";
    tile.dataset.tabId = String(tabId);
    const badge = document.createElement("span");
    badge.className = "tab-badge";
    tile.appendChild(badge);
    tile.addEventListener("mousedown", (e) => { if (e.button === 1) e.preventDefault(); });
    tile.addEventListener("click", () => {
      if (Date.now() < suppressTabClickUntil) return;
      send({ cmd: "activate_tab", tab_id: tabId });
    });
    tile.addEventListener("auxclick", (e) => {
      if (e.button === 1) {
        e.preventDefault();
        send({ cmd: "close_tab", tab_id: tabId });
      }
    });
    tile.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      openModal({ type: "tab_menu", tab_id: tabId });
    });
    attachTabDragHandlers(tile, tabId, () => !(state && state.settings.sidebar_collapsed && !sidebarHoverExpanded));
    bindTabHoverPreview(tile, tabId);
    return tile;
  }

  function createSidebarRowElement(tabId) {
    const row = document.createElement("div");
    row.className = "tab-row";
    row.dataset.tabId = String(tabId);
    row.setAttribute("role", "tab");

    const badge = document.createElement("span");
    badge.className = "tab-badge";

    const aud = document.createElement("button");
    aud.type = "button";
    aud.className = "tab-audio";
    aud.title = "Couper le son de l'onglet (Ctrl+M)";
    aud.innerHTML = iconSvg("volume", "icon-xs");
    aud.style.display = "none";
    aud.addEventListener("click", (e) => {
      e.stopPropagation();
      send({ cmd: "toggle_mute_tab", tab_id: tabId });
    });

    const titleEl = document.createElement("span");
    titleEl.className = "tab-title";

    const splitMark = document.createElement("span");
    splitMark.className = "tab-split-mark";
    splitMark.title = "Onglet en vue scindée";
    splitMark.innerHTML = iconSvg("splitView", "icon-xs");

    const slMark = document.createElement("span");
    slMark.className = "tab-sleep-mark";
    slMark.innerHTML = iconSvg("moon", "icon-xs");
    slMark.style.display = "none";

    const actions = document.createElement("span");
    actions.className = "tab-actions";

    const sleepBtn = document.createElement("button");
    sleepBtn.className = "tab-mini-btn tab-sleep-btn";
    sleepBtn.title = "Mettre en veille";
    sleepBtn.innerHTML = iconSvg("moon", "icon-xs");
    sleepBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      send({ cmd: "unload_tab", tab_id: tabId });
    });

    const menuBtn = document.createElement("button");
    menuBtn.className = "tab-mini-btn";
    menuBtn.title = "Options de l'onglet";
    menuBtn.innerHTML = iconSvg("dots", "icon-xs");
    menuBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      openModal({ type: "tab_menu", tab_id: tabId });
    });

    const closeBtn = document.createElement("button");
    closeBtn.className = "tab-mini-btn";
    closeBtn.title = "Fermer";
    closeBtn.innerHTML = iconSvg("x", "icon-xs");
    closeBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      send({ cmd: "close_tab", tab_id: tabId });
    });

    actions.append(sleepBtn, menuBtn, closeBtn);
    const pipMark = document.createElement("button");
    pipMark.type = "button";
    pipMark.className = "tab-pip";
    pipMark.title = "Picture-in-Picture actif — cliquer pour quitter (Alt+P)";
    pipMark.innerHTML = iconSvg("pip", "icon-xs");
    pipMark.style.display = "none";
    pipMark.addEventListener("click", (e) => {
      e.stopPropagation();
      send({ cmd: "toggle_pip", tab_id: tabId });
    });

    row.append(badge, pipMark, aud, titleEl, splitMark, slMark, actions);

    row.addEventListener("mousedown", (e) => { if (e.button === 1) e.preventDefault(); });
    row.addEventListener("click", () => {
      if (Date.now() < suppressTabClickUntil) return;
      send({ cmd: "activate_tab", tab_id: tabId });
    });
    row.addEventListener("dblclick", (e) => {
      if (e.target.closest("button")) return;
      if (state && state.settings && state.settings.double_click_close_tab) {
        e.preventDefault();
        send({ cmd: "close_tab", tab_id: tabId });
      }
    });
    row.addEventListener("auxclick", (e) => {
      if (e.button === 1) {
        e.preventDefault();
        send({ cmd: "close_tab", tab_id: tabId });
      }
    });
    row.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      openModal({ type: "tab_menu", tab_id: tabId });
    });
    attachTabDragHandlers(row, tabId, () => false);
    bindTabHoverPreview(row, tabId);
    return row;
  }

  function createTopTabElement(tabId) {
    const ttab = document.createElement("div");
    ttab.className = "top-tab";
    ttab.dataset.tabId = String(tabId);

    const tbadge = document.createElement("span");
    tbadge.className = "tab-badge";
    const tpip = document.createElement("button");
    tpip.type = "button";
    tpip.className = "tab-pip";
    tpip.title = "Picture-in-Picture actif — cliquer pour quitter (Alt+P)";
    tpip.innerHTML = iconSvg("pip", "icon-xs");
    tpip.style.display = "none";
    tpip.addEventListener("click", (e) => {
      e.stopPropagation();
      send({ cmd: "toggle_pip", tab_id: tabId });
    });
    const taud = document.createElement("button");
    taud.type = "button";
    taud.className = "tab-audio";
    taud.title = "Couper le son de l'onglet";
    taud.innerHTML = iconSvg("volume", "icon-xs");
    taud.style.display = "none";
    taud.addEventListener("click", (e) => {
      e.stopPropagation();
      send({ cmd: "toggle_mute_tab", tab_id: tabId });
    });
    const ttitle = document.createElement("span");
    ttitle.className = "tab-title";
    const tsplit = document.createElement("span");
    tsplit.className = "tab-split-mark";
    tsplit.title = "Onglet en vue scindée";
    tsplit.innerHTML = iconSvg("splitView", "icon-xs");
    const tclose = document.createElement("button");
    tclose.className = "tab-mini-btn";
    tclose.title = "Fermer";
    tclose.innerHTML = iconSvg("x", "icon-xs");
    tclose.addEventListener("click", (e) => {
      e.stopPropagation();
      send({ cmd: "close_tab", tab_id: tabId });
    });

    ttab.append(tbadge, tpip, taud, ttitle, tsplit, tclose);
    ttab.addEventListener("mousedown", (e) => { if (e.button === 1) e.preventDefault(); });
    ttab.addEventListener("click", () => {
      if (Date.now() < suppressTabClickUntil) return;
      send({ cmd: "activate_tab", tab_id: tabId });
    });
    ttab.addEventListener("dblclick", (e) => {
      if (e.target.closest("button")) return;
      if (state && state.settings && state.settings.double_click_close_tab) {
        e.preventDefault();
        send({ cmd: "close_tab", tab_id: tabId });
      }
    });
    ttab.addEventListener("auxclick", (e) => {
      if (e.button === 1) {
        e.preventDefault();
        send({ cmd: "close_tab", tab_id: tabId });
      }
    });
    ttab.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      openModal({ type: "tab_menu", tab_id: tabId });
    });
    attachTabDragHandlers(ttab, tabId, () => true);
    bindTabHoverPreview(ttab, tabId);
    return ttab;
  }

  function runFlipAnimations(beforeRects, survivingEls) {
    if (prefersReducedMotion() || beforeRects.size === 0) return;
    survivingEls.forEach(el => {
      const prev = beforeRects.get(el);
      if (!prev) return;
      const next = el.getBoundingClientRect();
      if (next.width === 0 && next.height === 0) return;
      const dx = prev.left - next.left;
      const dy = prev.top - next.top;
      if (Math.abs(dx) < 1 && Math.abs(dy) < 1) return;
      if (typeof el.animate === "function") {
        el.animate(
          [
            { transform: `translate3d(${dx}px, ${dy}px, 0)` },
            { transform: "translate3d(0, 0, 0)" },
          ],
          { duration: 210, easing: "cubic-bezier(0.16, 1, 0.3, 1)" }
        );
      }
    });
  }

  function markTabEntering(el) {
    if (prefersReducedMotion()) return;
    el.classList.remove("tab-entering");
    void el.offsetWidth;
    el.classList.add("tab-entering");
    clearTimeout(el.__enterTimer);
    el.__enterTimer = setTimeout(() => el.classList.remove("tab-entering"), 230);
  }

  function reconcileOrder(container, orderedNodes, skipFirstId = null) {
    let cursor = container.firstElementChild;
    if (skipFirstId && cursor && cursor.id === skipFirstId) {
      cursor = cursor.nextElementSibling;
    }
    orderedNodes.forEach(node => {
      if (cursor !== node) {
        container.insertBefore(node, cursor);
      } else {
        cursor = cursor.nextElementSibling;
      }
    });
  }

  /* ================= RENDER TABS (KEYED + FLIP + SLIDING INDICATOR) ================= */
  function renderTabs(ws) {
    const pinnedContainer = document.getElementById("sidebar-pinned");
    const sbContainer = document.getElementById("sidebar-tabs");
    const topContainer = document.getElementById("top-tabs-scroll");

    if (!ws) {
      pinnedTabNodes.forEach(n => n.remove());
      pinnedTabNodes.clear();
      sbTabNodes.forEach(n => n.remove());
      sbTabNodes.clear();
      sbGroupNodes.forEach(n => n.remove());
      sbGroupNodes.clear();
      topTabNodes.forEach(n => n.remove());
      topTabNodes.clear();
      topGroupNodes.forEach(n => n.remove());
      topGroupNodes.clear();
      tabDataById.clear();
      pinnedContainer.classList.remove("has-items");
      lastRenderedWsId = null;
      lastRenderedTabIds = new Set();
      lastRenderedTabLayout = null;
      lastRenderedTabOrderKey = "";
      scheduleIndicatorsUpdate();
      return;
    }

    const isTopLayout = (state.settings.layout || "left") === "top";
    const sameWorkspace = lastRenderedWsId === ws.id;
    const groupsById = new Map();
    const groupCounts = new Map();
    const groupHasActive = new Map();
    (ws.tab_groups || []).forEach(g => {
      groupsById.set(g.id, g);
      groupCounts.set(g.id, 0);
      groupHasActive.set(g.id, false);
    });

    const nextIds = new Set();
    const nextPinnedIds = new Set();
    const nextUnpinnedIds = new Set();
    const orderParts = [isTopLayout ? "T" : "S"];
    tabDataById.clear();

    ws.tabs.forEach((tab, index) => {
      nextIds.add(tab.id);
      if (tab.pinned) nextPinnedIds.add(tab.id);
      else nextUnpinnedIds.add(tab.id);
      let gCollapsed = 0;
      if (!tab.pinned && tab.group_id != null && groupsById.has(tab.group_id)) {
        groupCounts.set(tab.group_id, (groupCounts.get(tab.group_id) || 0) + 1);
        if (tab.id === state.active_tab_id) groupHasActive.set(tab.group_id, true);
        gCollapsed = groupsById.get(tab.group_id).collapsed ? 1 : 0;
      }
      orderParts.push(`${tab.id}:${tab.pinned ? 1 : 0}:${tab.group_id ?? ""}:${gCollapsed}`);
      tabDataById.set(tab.id, { tab, index });
    });

    const nextOrderKey = orderParts.join("|");
    const orderChanged = lastRenderedTabLayout !== isTopLayout || nextOrderKey !== lastRenderedTabOrderKey;
    const shouldFlip = sameWorkspace && orderChanged && lastRenderedTabLayout === isTopLayout && !prefersReducedMotion();

    const topNewTabBtn = isTopLayout ? document.getElementById("top-new-tab-btn") : null;
    const beforeRects = new Map();
    if (shouldFlip) {
      if (isTopLayout) {
        for (const el of topTabNodes.values()) {
          if (el.offsetParent !== null) beforeRects.set(el, el.getBoundingClientRect());
        }
        if (topNewTabBtn && topNewTabBtn.offsetParent !== null) {
          beforeRects.set(topNewTabBtn, topNewTabBtn.getBoundingClientRect());
        }
      } else {
        for (const el of sbTabNodes.values()) {
          if (el.offsetParent !== null) beforeRects.set(el, el.getBoundingClientRect());
        }
        for (const el of pinnedTabNodes.values()) {
          if (el.offsetParent !== null) beforeRects.set(el, el.getBoundingClientRect());
        }
      }
    }

    // Prune removed or pin-switched nodes for the active layout only
    if (isTopLayout) {
      for (const [id, node] of topTabNodes.entries()) {
        if (!nextIds.has(id)) {
          node.remove();
          topTabNodes.delete(id);
        }
      }
      for (const [gid, node] of topGroupNodes.entries()) {
        if (!groupsById.has(gid) || (groupCounts.get(gid) || 0) === 0) {
          node.remove();
          topGroupNodes.delete(gid);
        }
      }
    } else {
      for (const [id, node] of pinnedTabNodes.entries()) {
        if (!nextPinnedIds.has(id)) {
          node.remove();
          pinnedTabNodes.delete(id);
        }
      }
      for (const [id, node] of sbTabNodes.entries()) {
        if (!nextUnpinnedIds.has(id)) {
          node.remove();
          sbTabNodes.delete(id);
        }
      }
      for (const [gid, node] of sbGroupNodes.entries()) {
        if (!groupsById.has(gid) || (groupCounts.get(gid) || 0) === 0) {
          node.remove();
          sbGroupNodes.delete(gid);
        }
      }
    }

    const orderedPinned = [];
    const orderedSb = [];
    const orderedTop = [];
    const emittedSbGroups = new Set();
    const emittedTopGroups = new Set();
    const survivingForFlip = [];
    let activeSbEl = null;
    let activeTopEl = null;
    const richPreviewEnabled = state.settings.show_tab_hover_preview !== false;

    const formatCountdown = (secs) => {
      if (secs == null) return "";
      if (secs < 60) return ` · veille auto dans ${secs} s`;
      return ` · veille auto dans ${Math.ceil(secs / 60)} min`;
    };

    const splitPairIds = new Set(Array.isArray(ws.split_tab_ids) ? ws.split_tab_ids : []);
    const activeSplitIds = state && state.active_split
      ? new Set(state.active_split.pane_tab_ids || [])
      : new Set();

    ws.tabs.forEach((tab) => {
      const isActive = tab.id === state.active_tab_id;
      const isInSplit = splitPairIds.has(tab.id);
      const isSplitCompanion = !isActive && activeSplitIds.has(tab.id);
      const isDeferred = tab.load_state === "deferred";
      const isLoaded = tab.load_state === "loaded" || tab.load_state === "loading";
      const isNewTabInSameWs = sameWorkspace && !lastRenderedTabIds.has(tab.id);

      const stateLabel =
        isDeferred
          ? (isActive && state.awaiting_focus
              ? "En attente du focus (0 RAM)"
              : tab.auto_unloaded
                ? "Mis en veille automatiquement (0 RAM)"
                : "En veille (non chargé · 0 RAM)")
        : tab.load_state === "loading" ? "Chargement…"
        : tab.load_state === "loaded"
          ? (tab.in_pip
              ? "Chargé · Picture-in-Picture (protégé)"
              : tab.is_audible
                ? "Chargé · Audio en cours (protégé)"
                : tab.pinned && state.settings.protect_pinned_tabs
                  ? "Chargé · Épinglé (protégé)"
                  : `Chargé en mémoire${formatCountdown(tab.sleep_in_secs)}`)
        : "Page interne";

      const tooltip = `${tab.title}\n${tab.url}\n${stateLabel}`;
      const tabGroup = (!tab.pinned && tab.group_id != null) ? groupsById.get(tab.group_id) || null : null;
      const tabGroupColor = tabGroup ? colorVar(tabGroup.color) : "";
      const hiddenByCollapsedGroup = !!(tabGroup && tabGroup.collapsed);

      if (!isTopLayout) {
        if (tab.pinned) {
          let tile = pinnedTabNodes.get(tab.id);
          const created = !tile;
          if (!tile) {
            tile = createPinnedTileElement(tab.id);
            pinnedTabNodes.set(tab.id, tile);
            pinnedContainer.appendChild(tile);
          } else if (shouldFlip) {
            survivingForFlip.push(tile);
          }
          tile.classList.toggle("active", isActive);
          tile.classList.toggle("in-split", isInSplit);
          tile.classList.toggle("split-companion", isSplitCompanion);
          tile.classList.toggle("deferred", isDeferred);
          tile.setAttribute("aria-label", tab.title);
          if (richPreviewEnabled) {
            if (tile.hasAttribute("title")) tile.removeAttribute("title");
          } else if (tile.title !== tooltip) {
            tile.title = tooltip;
          }
          updateTabBadge(tile.querySelector(".tab-badge"), tab);
          if (created && isNewTabInSameWs) markTabEntering(tile);
          orderedPinned.push(tile);
        } else {
          if (tabGroup && !emittedSbGroups.has(tabGroup.id)) {
            emittedSbGroups.add(tabGroup.id);
            let hdr = sbGroupNodes.get(tabGroup.id);
            if (!hdr) {
              hdr = createSidebarGroupHeader(tabGroup.id);
              sbGroupNodes.set(tabGroup.id, hdr);
              sbContainer.appendChild(hdr);
            }
            const cnt = groupCounts.get(tabGroup.id) || 0;
            hdr.style.setProperty("--grp-color", tabGroupColor);
            hdr.classList.toggle("collapsed", !!tabGroup.collapsed);
            hdr.classList.toggle("has-active-collapsed", !!tabGroup.collapsed && !!groupHasActive.get(tabGroup.id));
            hdr.title = `${tabGroup.title} (${cnt} onglet${cnt > 1 ? "s" : ""}) — cliquer pour ${tabGroup.collapsed ? "déplier" : "replier"}, clic droit pour gérer`;
            const nm = hdr.querySelector(".tab-group-name");
            if (nm && nm.textContent !== tabGroup.title) nm.textContent = tabGroup.title;
            const ct = hdr.querySelector(".tab-group-count");
            if (ct && ct.textContent !== String(cnt)) ct.textContent = String(cnt);
            orderedSb.push(hdr);
          }

          let row = sbTabNodes.get(tab.id);
          const created = !row;
          if (!row) {
            row = createSidebarRowElement(tab.id);
            sbTabNodes.set(tab.id, row);
            sbContainer.appendChild(row);
          } else if (shouldFlip) {
            survivingForFlip.push(row);
          }
          row.classList.toggle("active", isActive);
          row.classList.toggle("in-split", isInSplit);
          row.classList.toggle("split-companion", isSplitCompanion);
          row.classList.toggle("deferred", isDeferred);
          row.classList.toggle("in-group", !!tabGroup);
          row.classList.toggle("group-collapsed-hidden", hiddenByCollapsedGroup);
          if (tabGroup) row.style.setProperty("--grp-color", tabGroupColor);
          else row.style.removeProperty("--grp-color");
          row.setAttribute("aria-selected", isActive ? "true" : "false");
          row.setAttribute("aria-label", tab.title);
          if (richPreviewEnabled) {
            if (row.hasAttribute("title")) row.removeAttribute("title");
          } else if (row.title !== tooltip) {
            row.title = tooltip;
          }

          updateTabBadge(row.querySelector(".tab-badge"), tab);
          const titleEl = row.querySelector(".tab-title");
          if (titleEl && titleEl.textContent !== tab.title) titleEl.textContent = tab.title;

          const pipEl = row.querySelector(".tab-pip");
          if (pipEl) {
            pipEl.style.display = tab.in_pip ? "" : "none";
          }

          const audEl = row.querySelector(".tab-audio");
          if (audEl) {
            const showAud = !!tab.is_audible || !!tab.is_muted;
            audEl.style.display = showAud ? "" : "none";
            audEl.classList.toggle("muted", !!tab.is_muted);
            const wantedAud = tab.is_muted ? "muted" : "playing";
            if (audEl.dataset.audState !== wantedAud) {
              audEl.dataset.audState = wantedAud;
              audEl.innerHTML = iconSvg(tab.is_muted ? "volumeX" : "volume", "icon-xs");
            }
            audEl.title = tab.is_muted
              ? "Son coupé — cliquer pour rétablir le son"
              : "Audio en cours — cliquer pour couper le son";
          }

          const slMark = row.querySelector(".tab-sleep-mark");
          if (slMark) slMark.style.display = isDeferred ? "" : "none";

          const sleepBtn = row.querySelector(".tab-sleep-btn");
          if (sleepBtn) sleepBtn.style.display = (!isActive && !isSplitCompanion && isLoaded) ? "" : "none";

          if (created && isNewTabInSameWs) markTabEntering(row);
          if (isActive) activeSbEl = row;
          orderedSb.push(row);
        }
      } else {
        // Top bar tab (keyed) — rendered only when layout === "top"
        if (tabGroup && !emittedTopGroups.has(tabGroup.id)) {
          emittedTopGroups.add(tabGroup.id);
          let chip = topGroupNodes.get(tabGroup.id);
          if (!chip) {
            chip = createTopGroupChip(tabGroup.id);
            topGroupNodes.set(tabGroup.id, chip);
            topContainer.appendChild(chip);
          }
          const cnt = groupCounts.get(tabGroup.id) || 0;
          chip.style.setProperty("--grp-color", tabGroupColor);
          chip.classList.toggle("collapsed", !!tabGroup.collapsed);
          chip.classList.toggle("has-active-collapsed", !!tabGroup.collapsed && !!groupHasActive.get(tabGroup.id));
          chip.title = `${tabGroup.title} (${cnt} onglet${cnt > 1 ? "s" : ""}) — cliquer pour ${tabGroup.collapsed ? "déplier" : "replier"}, clic droit pour gérer`;
          const cnm = chip.querySelector(".top-group-chip-name");
          if (cnm && cnm.textContent !== tabGroup.title) cnm.textContent = tabGroup.title;
          const cct = chip.querySelector(".top-group-chip-count");
          if (cct) {
            const wantCnt = tabGroup.collapsed ? `(${cnt})` : "";
            if (cct.textContent !== wantCnt) cct.textContent = wantCnt;
          }
          orderedTop.push(chip);
        }

        let ttab = topTabNodes.get(tab.id);
        const tCreated = !ttab;
        if (!ttab) {
          ttab = createTopTabElement(tab.id);
          topTabNodes.set(tab.id, ttab);
          topContainer.appendChild(ttab);
        } else if (shouldFlip) {
          survivingForFlip.push(ttab);
        }
        ttab.classList.toggle("active", isActive);
        ttab.classList.toggle("in-split", isInSplit);
        ttab.classList.toggle("split-companion", isSplitCompanion);
        ttab.classList.toggle("deferred", isDeferred);
        ttab.classList.toggle("pinned", !!tab.pinned);
        ttab.classList.toggle("in-group", !!tabGroup);
        ttab.classList.toggle("group-collapsed-hidden", hiddenByCollapsedGroup);
        if (tabGroup) ttab.style.setProperty("--grp-color", tabGroupColor);
        else ttab.style.removeProperty("--grp-color");
        ttab.setAttribute("aria-label", tab.title);
        if (richPreviewEnabled) {
          if (ttab.hasAttribute("title")) ttab.removeAttribute("title");
        } else if (ttab.title !== tooltip) {
          ttab.title = tooltip;
        }
        updateTabBadge(ttab.querySelector(".tab-badge"), tab);
        const tPipEl = ttab.querySelector(".tab-pip");
        if (tPipEl) {
          tPipEl.style.display = tab.in_pip ? "" : "none";
        }
        const tAudEl = ttab.querySelector(".tab-audio");
        if (tAudEl) {
          const showAud = !!tab.is_audible || !!tab.is_muted;
          tAudEl.style.display = showAud ? "" : "none";
          tAudEl.classList.toggle("muted", !!tab.is_muted);
          const wantedAud = tab.is_muted ? "muted" : "playing";
          if (tAudEl.dataset.audState !== wantedAud) {
            tAudEl.dataset.audState = wantedAud;
            tAudEl.innerHTML = iconSvg(tab.is_muted ? "volumeX" : "volume", "icon-xs");
          }
          tAudEl.title = tab.is_muted
            ? "Son coupé — cliquer pour rétablir le son"
            : "Audio en cours — cliquer pour couper le son";
        }
        const ttitle = ttab.querySelector(".tab-title");
        if (ttitle && ttitle.textContent !== tab.title) ttitle.textContent = tab.title;
        if (tCreated && isNewTabInSameWs) markTabEntering(ttab);
        if (isActive) activeTopEl = ttab;
        orderedTop.push(ttab);
      }
    });

    if (!isTopLayout) {
      pinnedContainer.classList.toggle("has-items", orderedPinned.length > 0);
      if (orderChanged) {
        reconcileOrder(pinnedContainer, orderedPinned);
        reconcileOrder(sbContainer, orderedSb, "sidebar-tab-indicator");
      }
    } else {
      if (orderChanged) {
        reconcileOrder(topContainer, orderedTop, "top-tab-indicator");
      }
      updateTopTabsOverflow();
    }

    if (shouldFlip) {
      if (topNewTabBtn && beforeRects.has(topNewTabBtn)) {
        survivingForFlip.push(topNewTabBtn);
      }
      runFlipAnimations(beforeRects, survivingForFlip);
    }

    const activeChanged = lastActiveTabId !== state.active_tab_id;
    lastActiveTabId = state.active_tab_id;
    lastRenderedWsId = ws.id;
    lastRenderedTabIds = nextIds;
    lastRenderedTabLayout = isTopLayout;
    lastRenderedTabOrderKey = nextOrderKey;

    if (activeChanged) {
      const behavior = prefersReducedMotion() ? "auto" : "smooth";
      if (activeSbEl && activeSbEl.offsetParent !== null) {
        activeSbEl.scrollIntoView({ block: "nearest", behavior });
      }
      if (activeTopEl && activeTopEl.offsetParent !== null) {
        activeTopEl.scrollIntoView({ inline: "nearest", block: "nearest", behavior });
      }
    }

    scheduleIndicatorsUpdate();
  }

