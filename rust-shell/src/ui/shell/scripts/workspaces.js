  /* ================= WORKSPACE ICON RAIL (OPERA GX STYLE) ================= */
  function renderWorkspaceRail() {
    const list = document.getElementById("ws-rail-list");
    if (!list || !state) return;
    const workspaces = state.workspaces || [];

    // Remove deleted workspaces
    for (const [wid, node] of wsRailNodes.entries()) {
      if (!workspaces.some(w => w.id === wid)) {
        node.remove();
        wsRailNodes.delete(wid);
      }
    }

    workspaces.forEach(w => {
      const isActive = w.id === state.active_workspace_id;
      const wsColor = state.is_private ? "#9d86f5" : colorVar(w.color);
      let btn = wsRailNodes.get(w.id);

      if (!btn) {
        btn = document.createElement("button");
        btn.className = "ws-rail-btn";
        btn.dataset.workspaceId = String(w.id);

        const ic = document.createElement("span");
        ic.className = "ws-rail-glyph";
        btn.append(ic);

        btn.addEventListener("click", () => {
          send({ cmd: "switch_workspace", workspace_id: w.id });
        });
        btn.addEventListener("contextmenu", (e) => {
          e.preventDefault();
          openModal({ type: "ws_item_menu", workspace_id: w.id });
        });
        btn.addEventListener("dragover", (e) => {
          if (dragTabId === null || (state && state.active_workspace_id === w.id)) return;
          e.preventDefault();
          e.dataTransfer.dropEffect = "move";
          btn.classList.add("drop-target");
        });
        btn.addEventListener("dragleave", (e) => {
          if (e.relatedTarget && btn.contains(e.relatedTarget)) return;
          btn.classList.remove("drop-target");
        });
        btn.addEventListener("drop", (e) => {
          if (dragTabId === null || (state && state.active_workspace_id === w.id)) return;
          e.preventDefault();
          e.stopPropagation();
          const movedTabId = dragTabId;
          endTabDrag();
          flashWorkspaceSelector(w.id);
          send({ cmd: "move_tab_to_workspace", tab_id: movedTabId, workspace_id: w.id });
        });

        wsRailNodes.set(w.id, btn);
        list.appendChild(btn);
      }

      btn.classList.toggle("active", isActive);
      btn.style.setProperty("--item-color", wsColor);
      btn.title = `${w.name} (${w.tabs.length} onglet${w.tabs.length > 1 ? "s" : ""})\nClic : ouvrir · Clic droit : options`;
      btn.setAttribute("aria-label", w.name);
      btn.setAttribute("aria-current", isActive ? "true" : "false");

      const ic = btn.querySelector(".ws-rail-glyph");
      if (ic && btn.dataset.iconVal !== w.icon) {
        btn.dataset.iconVal = w.icon;
        renderWorkspaceIcon(ic, w.icon);
      }
    });

    // Ensure order matches workspaces array without touching #ws-rail-indicator
    let cursor = list.firstElementChild;
    if (cursor && cursor.id === "ws-rail-indicator") cursor = cursor.nextElementSibling;
    workspaces.forEach(w => {
      const btn = wsRailNodes.get(w.id);
      if (!btn) return;
      if (cursor !== btn) {
        list.insertBefore(btn, cursor);
      } else {
        cursor = cursor.nextElementSibling;
      }
    });

    scheduleIndicatorsUpdate();
  }

  /* ================= INLINE WORKSPACES ================= */
  function renderInlineWorkspaces() {
    const wrap = document.getElementById("ws-inline-wrap");
    const panel = document.getElementById("ws-inline-panel");
    const sbBtn = document.getElementById("sidebar-ws-btn");
    const isRail = state && (state.settings.workspace_display || "selector") === "sidebar";
    const isOpen = inlineWsOpen && !isRail && !(state.settings.sidebar_collapsed && !sidebarHoverExpanded) && state.settings.layout !== "top";
    if (wrap) wrap.classList.toggle("open", isOpen);
    panel.classList.toggle("open", isOpen);
    sbBtn.setAttribute("aria-expanded", isOpen ? "true" : "false");
    if (!state) return;

    const sig = state.workspaces
      .map(w => `${w.id}|${w.name}|${w.icon}|${w.color}|${w.tabs.length}|${w.id === state.active_workspace_id}`)
      .join("\n");
    if (sig === lastInlineWsSig && panel.childElementCount > 0) return;
    lastInlineWsSig = sig;
    panel.innerHTML = "";

    state.workspaces.forEach(w => {
      const btn = document.createElement("button");
      btn.className = "ws-item" + (w.id === state.active_workspace_id ? " active" : "");

      const chk = document.createElement("span");
      chk.className = "ws-item-check";
      if (w.id === state.active_workspace_id) chk.innerHTML = iconSvg("check", "icon-xs");

      const dot = document.createElement("span");
      dot.className = "ws-dot";
      dot.style.background = colorVar(w.color);

      const icon = document.createElement("span");
      icon.className = "ws-icon";
      renderWorkspaceIcon(icon, w.icon, "icon-sm");
      if (w.icon.startsWith("svg:")) icon.style.color = colorVar(w.color);

      const name = document.createElement("span");
      name.className = "ws-name";
      name.textContent = w.name;

      const cnt = document.createElement("span");
      cnt.className = "ws-count";
      cnt.textContent = String(w.tabs.length);

      btn.append(chk, dot, icon, name, cnt);
      btn.addEventListener("click", () => {
        inlineWsOpen = false;
        send({ cmd: "switch_workspace", workspace_id: w.id });
      });
      if (w.id !== state.active_workspace_id) {
        bindWorkspaceDropTarget(btn, w.id);
      }
      panel.appendChild(btn);
    });

    const div = document.createElement("div");
    div.className = "ws-divider";
    panel.appendChild(div);

    const addBtn = document.createElement("button");
    addBtn.className = "ws-action-row";
    addBtn.innerHTML = `${iconSvg("plus", "icon-xs")}<span>Nouvel espace…</span>`;
    addBtn.addEventListener("click", () => openModal({ type: "ws_create" }));
    panel.appendChild(addBtn);

    const cur = activeWorkspace();
    if (cur) {
      const editBtn = document.createElement("button");
      editBtn.className = "ws-action-row";
      editBtn.innerHTML = `${iconSvg("edit", "icon-xs")}<span>Personnaliser l'espace…</span>`;
      editBtn.addEventListener("click", () => openModal({ type: "ws_edit", workspace_id: cur.id }));
      panel.appendChild(editBtn);

      if (state.workspaces.length > 1) {
        const delBtn = document.createElement("button");
        delBtn.className = "ws-action-row danger";
        delBtn.innerHTML = `${iconSvg("trash", "icon-xs")}<span>Supprimer l'espace</span>`;
        delBtn.addEventListener("click", () => {
          inlineWsOpen = false;
          send({ cmd: "delete_workspace", workspace_id: cur.id });
        });
        panel.appendChild(delBtn);
      }
    }

    const modeDiv = document.createElement("div");
    modeDiv.className = "ws-divider";
    panel.appendChild(modeDiv);

    const railBtn = document.createElement("button");
    railBtn.className = "ws-action-row";
    railBtn.innerHTML = `${iconSvg("layout", "icon-xs")}<span>Barre d'icônes (Opera GX)</span>`;
    railBtn.addEventListener("click", () => {
      inlineWsOpen = false;
      send({ cmd: "set_workspace_display", display: "sidebar" });
    });
    panel.appendChild(railBtn);
  }

