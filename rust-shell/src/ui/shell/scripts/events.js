  /* ================= EVENT BINDINGS ================= */
  document.getElementById("collapse-btn").addEventListener("click", () => {
    inlineWsOpen = false;
    sidebarHoverExpanded = false;
    clearTimeout(sidebarHoverEnterTimer);
    clearTimeout(sidebarHoverLeaveTimer);
    send({ cmd: "toggle_sidebar_collapsed" });
  });

  document.getElementById("sb-btn-palette").addEventListener("click", () => {
    openCommandPalette("all");
  });

  // Auto-expand collapsed sidebar on hover + hide hover preview on scroll/leave
  (() => {
    const sbEl = document.getElementById("sidebar");
    const sbTabsEl = document.getElementById("sidebar-tabs");
    const topTabsEl = document.getElementById("top-tabs-scroll");
    if (sbEl) {
      sbEl.addEventListener("mouseenter", () => {
        clearTimeout(sidebarHoverLeaveTimer);
        sidebarHoverLeaveTimer = null;
        if (!state || !state.settings.sidebar_collapsed || state.settings.sidebar_auto_expand_on_hover === false || state.settings.layout === "top") return;
        if (sidebarHoverExpanded) return;
        clearTimeout(sidebarHoverEnterTimer);
        sidebarHoverEnterTimer = setTimeout(() => {
          sidebarHoverEnterTimer = null;
          applySidebarHoverExpanded(true);
        }, 110);
      });
      sbEl.addEventListener("dragenter", () => {
        if (!state || !state.settings.sidebar_collapsed || state.settings.sidebar_auto_expand_on_hover === false || state.settings.layout === "top") return;
        clearTimeout(sidebarHoverEnterTimer);
        clearTimeout(sidebarHoverLeaveTimer);
        applySidebarHoverExpanded(true);
      });
      sbEl.addEventListener("mouseleave", () => {
        clearTimeout(sidebarHoverEnterTimer);
        sidebarHoverEnterTimer = null;
        cancelTabHoverPreview();
        if (!sidebarHoverExpanded || activeModal || dragTabId !== null) return;
        clearTimeout(sidebarHoverLeaveTimer);
        sidebarHoverLeaveTimer = setTimeout(() => {
          sidebarHoverLeaveTimer = null;
          maybeReleaseSidebarHover();
        }, 240);
      });
    }
    if (sbTabsEl) sbTabsEl.addEventListener("scroll", () => cancelTabHoverPreview(), { passive: true });
    if (topTabsEl) topTabsEl.addEventListener("scroll", () => cancelTabHoverPreview(), { passive: true });
    window.addEventListener("blur", () => {
      cancelTabHoverPreview();
    });
  })();

  document.getElementById("sidebar-ws-btn").addEventListener("click", () => {
    if (state && state.settings.sidebar_collapsed && !sidebarHoverExpanded) {
      openModal({ type: "ws_picker" });
    } else {
      inlineWsOpen = !inlineWsOpen;
      renderInlineWorkspaces();
    }
  });

  document.getElementById("top-ws-btn").addEventListener("click", () => openModal({ type: "ws_picker" }));
  document.getElementById("sidebar-ws-heading").addEventListener("click", () => {
    const cur = activeWorkspace();
    if (cur) openModal({ type: "ws_edit", workspace_id: cur.id });
  });
  document.getElementById("ws-rail-add-btn").addEventListener("click", () => openModal({ type: "ws_create" }));
  document.getElementById("ws-rail-manage-btn").addEventListener("click", () => openModal({ type: "ws_picker" }));
  document.getElementById("ws-rail-mode-btn").addEventListener("click", () => send({ cmd: "set_workspace_display", display: "selector" }));
  document.getElementById("sidebar-new-tab-btn").addEventListener("click", () => send({ cmd: "new_tab" }));
  document.getElementById("top-new-tab-btn").addEventListener("click", () => send({ cmd: "new_tab" }));

  document.getElementById("btn-back").addEventListener("click", () => send({ cmd: "back" }));
  document.getElementById("btn-forward").addEventListener("click", () => send({ cmd: "forward" }));
  const reloadBtnEl = document.getElementById("btn-reload");
  reloadBtnEl.addEventListener("mousedown", (e) => {
    if (e.button === 1) e.preventDefault();
  });
  reloadBtnEl.addEventListener("click", (e) => {
    if ((e.ctrlKey || e.metaKey) && state && state.active_tab_id) {
      send({ cmd: "duplicate_tab", tab_id: state.active_tab_id });
      return;
    }
    if (reloadBtnEl && !prefersReducedMotion()) {
      reloadBtnEl.classList.remove("spinning");
      void reloadBtnEl.offsetWidth;
      reloadBtnEl.classList.add("spinning");
      clearTimeout(reloadBtnEl.__spinTimer);
      reloadBtnEl.__spinTimer = setTimeout(() => reloadBtnEl.classList.remove("spinning"), 440);
    }
    send({ cmd: e.shiftKey ? "hard_reload" : "reload" });
  });
  reloadBtnEl.addEventListener("auxclick", (e) => {
    if (e.button === 1 && state && state.active_tab_id) {
      e.preventDefault();
      send({ cmd: "duplicate_tab", tab_id: state.active_tab_id });
    }
  });

  const homeBtnEl = document.getElementById("btn-home");
  if (homeBtnEl) {
    homeBtnEl.addEventListener("mousedown", (e) => {
      if (e.button === 1) e.preventDefault();
    });
    homeBtnEl.addEventListener("click", (e) => {
      const disp = linkDispositionFromEvent(e);
      const homeUrl = (state && state.settings && state.settings.home_url) || "chromanion://newtab";
      if (disp === "current") {
        send({ cmd: "go_home", background: false });
      } else {
        openUrlWithDisposition(homeUrl, disp);
      }
    });
    homeBtnEl.addEventListener("auxclick", (e) => {
      if (e.button === 1) {
        e.preventDefault();
        const homeUrl = (state && state.settings && state.settings.home_url) || "chromanion://newtab";
        openUrlWithDisposition(homeUrl, linkDispositionFromEvent(e));
      }
    });
  }

  const zoomPillEl = document.getElementById("btn-zoom-pill");
  if (zoomPillEl) {
    zoomPillEl.addEventListener("click", () => send({ cmd: "zoom_reset" }));
  }

  const siteInfoBtnEl = document.getElementById("btn-site-info");
  if (siteInfoBtnEl) {
    siteInfoBtnEl.addEventListener("click", () => {
      const urlLower = ((state && state.active_url) || "").toLowerCase();
      const isNewTabUrl = !urlLower || urlLower === "chromanion://newtab" || urlLower === "about:blank";
      if (isNewTabUrl) {
        const input = document.getElementById("omnibox-input");
        if (input) input.focus();
        return;
      }
      closeOmniboxDropdown(true);
      if (activeModal) closeModal(true);
      const r = siteInfoBtnEl.getBoundingClientRect();
      send({ cmd: "toggle_site_info", anchor_x: Math.round(r.left), anchor_y: Math.round(r.bottom + 6), initial_tab: "permissions" });
    });
  }

  const adblockShieldBtnEl = document.getElementById("btn-adblock-shield");
  if (adblockShieldBtnEl) {
    adblockShieldBtnEl.addEventListener("click", () => {
      closeOmniboxDropdown(true);
      if (activeModal) closeModal(true);
      const r = adblockShieldBtnEl.getBoundingClientRect();
      send({ cmd: "toggle_site_info", anchor_x: Math.round(r.right - 386), anchor_y: Math.round(r.bottom + 6), initial_tab: "adblock" });
    });
  }

  const popupPillEl = document.getElementById("btn-popup-blocked");
  if (popupPillEl) {
    popupPillEl.addEventListener("click", () => {
      closeOmniboxDropdown(true);
      if (activeModal) closeModal(true);
      const anchorEl = document.getElementById("btn-site-info") || popupPillEl;
      const r = anchorEl.getBoundingClientRect();
      send({ cmd: "toggle_site_info", anchor_x: Math.round(r.left), anchor_y: Math.round(r.bottom + 6) });
    });
  }

  // Sidebar utility dock
  document.getElementById("sb-btn-bookmarks").addEventListener("click", () => { closeOmniboxDropdown(true); send({ cmd: "open_bookmarks" }); });
  document.getElementById("sb-btn-history").addEventListener("click", () => { closeOmniboxDropdown(true); send({ cmd: "open_history" }); });
  document.getElementById("sb-btn-downloads").addEventListener("click", () => { closeOmniboxDropdown(true); send({ cmd: "open_downloads" }); });
  document.getElementById("sb-btn-passwords").addEventListener("click", () => { closeOmniboxDropdown(true); send({ cmd: "open_passwords" }); });
  document.getElementById("sb-btn-extensions").addEventListener("click", () => { closeOmniboxDropdown(true); send({ cmd: "open_settings", section: "extensions" }); });

  const pwSavePillEl = document.getElementById("btn-password-save-pill");
  if (pwSavePillEl) {
    pwSavePillEl.addEventListener("click", () => {
      closeOmniboxDropdown(true);
      if (state && state.pending_password_save) {
        openModal({ type: "save_password", draftUsername: state.pending_password_save.username || "" });
      }
    });
  }
  const pwKeyBtnEl = document.getElementById("btn-omnibox-passwords");
  if (pwKeyBtnEl) {
    pwKeyBtnEl.addEventListener("click", () => {
      closeOmniboxDropdown(true);
      if (state && state.pending_password_save) {
        openModal({ type: "save_password", draftUsername: state.pending_password_save.username || "" });
      } else {
        openModal({ type: "quick_autofill" });
      }
    });
  }
  const pwCsvInputEl = document.getElementById("pw-csv-import-input");
  if (pwCsvInputEl) {
    pwCsvInputEl.addEventListener("change", () => {
      const file = pwCsvInputEl.files && pwCsvInputEl.files[0];
      if (!file) return;
      const reader = new FileReader();
      reader.onload = () => {
        if (typeof reader.result === "string") {
          send({ cmd: "import_passwords_csv", csv: reader.result });
        }
      };
      reader.readAsText(file, "utf-8");
    });
  }
  document.getElementById("sb-btn-settings").addEventListener("click", () => { closeOmniboxDropdown(true); send({ cmd: "open_settings", section: "resources" }); });
  document.getElementById("sidebar-ram-btn").addEventListener("click", () => { closeOmniboxDropdown(true); send({ cmd: "open_settings", section: "resources" }); });
  document.getElementById("sidebar-sleep-btn").addEventListener("click", () => send({ cmd: "unload_other_tabs" }));

  // Toolbar right actions & top-left Chromanion menu buttons (native floating overlay — active tab stays live!)
  const updatePillEl = document.getElementById("btn-update-pill");
  if (updatePillEl) {
    updatePillEl.addEventListener("click", () => {
      closeOmniboxDropdown(true);
      const upd = state && state.app_update;
      if (upd && upd.phase === "ready_to_install") {
        send({ cmd: "install_app_update" });
      } else {
        send({ cmd: "open_settings", section: "system" });
      }
    });
  }
  const splitViewBtnEl = document.getElementById("btn-split-view");
  if (splitViewBtnEl) {
    splitViewBtnEl.addEventListener("click", () => {
      closeOmniboxDropdown(true);
      openModal({ type: "split_layout_picker" });
    });
  }

  // Focus the unfocused internal pane when the user interacts inside it
  ["newtab-view", "settings-view", "bookmarks-view", "history-view", "downloads-view", "passwords-view", "tasks-view", "about-view"].forEach(id => {
    const el = document.getElementById(id);
    if (!el) return;
    el.addEventListener("pointerdown", () => {
      const paneIdx = window.__chromanionSplitPrimaryInternalPaneIndex;
      if (paneIdx !== null && paneIdx !== undefined && state && state.active_split && state.active_split.active_pane_index !== paneIdx) {
        send({ cmd: "focus_split_pane", pane_index: paneIdx });
      }
    }, true);
  });

  // Pane-header drag to swap panes or re-drop onto any template slot!
  window.addEventListener("pointermove", (e) => {
    if (!splitPaneDrag) return;
    if ((e.buttons & 1) === 0) {
      splitPaneDrag = null;
      if (splitDropOverlayActive) setSplitDropOverlayActive(false);
      return;
    }
    if (!splitPaneDrag.active) {
      if (Math.hypot(e.clientX - splitPaneDrag.startX, e.clientY - splitPaneDrag.startY) < 6) return;
      splitPaneDrag.active = true;
      suppressTabClickUntil = Date.now() + 300;
      if (splitPaneDrag.el && typeof splitPaneDrag.el.setPointerCapture === "function") {
        try { splitPaneDrag.el.setPointerCapture(splitPaneDrag.pointerId); } catch (_) {}
      }
      setSplitDropOverlayActive(true);
    }
    updateSplitDropPreview(e.clientX, e.clientY, splitPaneDrag.tabId);
  });

  window.addEventListener("pointerup", () => {
    if (!splitPaneDrag) return;
    const d = splitPaneDrag;
    splitPaneDrag = null;
    if (d.active) {
      suppressTabClickUntil = Date.now() + 300;
      const target = splitDropCurrentTarget;
      if (d.el && typeof d.el.releasePointerCapture === "function") {
        try { d.el.releasePointerCapture(d.pointerId); } catch (_) {}
      }
      setSplitDropOverlayActive(false);
      if (target && target.action) {
        send({ cmd: "drop_tab_in_split", tab_id: d.tabId, action: target.action });
      }
    }
  });

  window.addEventListener("pointercancel", () => {
    if (splitPaneDrag) {
      splitPaneDrag = null;
      if (splitDropOverlayActive) setSplitDropOverlayActive(false);
    }
  });

  window.addEventListener("resize", () => {
    if (state && state.active_split) {
      positionSplitElementsLive();
    }
  });

  document.getElementById("btn-windows").addEventListener("click", () => openModal({ type: "windows" }));
  const extPuzzleBtnEl = document.getElementById("btn-ext-puzzle");
  if (extPuzzleBtnEl) {
    extPuzzleBtnEl.addEventListener("click", () => openModal({ type: "ext_puzzle" }));
  }
  const spCloseBtnEl = document.getElementById("sidepanel-close-btn");
  if (spCloseBtnEl) {
    spCloseBtnEl.addEventListener("click", () => send({ cmd: "close_side_panel" }));
  }
  const spResizerEl = document.getElementById("sidepanel-resizer");
  if (spResizerEl) {
    let spDragging = false;
    let spStartX = 0;
    let spStartW = 360;
    let spLastW = 360;
    let spRafId = null;
    spResizerEl.addEventListener("mousedown", (e) => {
      if (e.button !== 0 || !state || !state.active_side_panel) return;
      e.preventDefault();
      spDragging = true;
      spStartX = e.clientX;
      spStartW = state.active_side_panel.width || 360;
      spLastW = spStartW;
      spResizerEl.classList.add("dragging");
    });
    window.addEventListener("mousemove", (e) => {
      if (!spDragging) return;
      const nextW = Math.max(260, Math.min(560, Math.round(spStartW + (spStartX - e.clientX))));
      if (nextW === spLastW) return;
      spLastW = nextW;
      const shell = document.getElementById("sidepanel-shell");
      if (shell) shell.style.setProperty("--sidepanel-w", `${nextW}px`);
      if (spRafId === null) {
        spRafId = requestAnimationFrame(() => {
          spRafId = null;
          if (spDragging) {
            send({ cmd: "resize_side_panel", width: spLastW, commit: false });
          }
        });
      }
    });
    window.addEventListener("mouseup", () => {
      if (!spDragging) return;
      spDragging = false;
      spResizerEl.classList.remove("dragging");
      if (spRafId !== null) {
        cancelAnimationFrame(spRafId);
        spRafId = null;
      }
      send({ cmd: "resize_side_panel", width: spLastW, commit: true });
    });
  }
  const dtPickerBtnEl = document.getElementById("devtools-picker-btn");
  if (dtPickerBtnEl) {
    dtPickerBtnEl.addEventListener("click", () => send({ cmd: "devtools_start_picker" }));
  }
  const dtDeviceBtnEl = document.getElementById("devtools-device-btn");
  if (dtDeviceBtnEl) {
    dtDeviceBtnEl.addEventListener("click", () => send({ cmd: "devtools_toggle_device" }));
  }
  const dtUndockBtnEl = document.getElementById("devtools-undock-btn");
  if (dtUndockBtnEl) {
    dtUndockBtnEl.addEventListener("click", () => send({ cmd: "undock_devtools" }));
  }
  const dtCloseBtnEl = document.getElementById("devtools-close-btn");
  if (dtCloseBtnEl) {
    dtCloseBtnEl.addEventListener("click", () => send({ cmd: "close_devtools" }));
  }
  document.querySelectorAll(".devtools-dock-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const side = btn.dataset.dock;
      if (side) send({ cmd: "set_devtools_dock", side });
    });
  });
  const dtDeviceSelectEl = document.getElementById("devtools-device-select");
  if (dtDeviceSelectEl) {
    dtDeviceSelectEl.addEventListener("change", () => {
      const landscape = !!(state && state.active_devtools && state.active_devtools.device_landscape);
      send({ cmd: "devtools_set_device", active: true, preset: dtDeviceSelectEl.value, landscape });
    });
  }
  const dtDeviceRotateEl = document.getElementById("devtools-device-rotate");
  if (dtDeviceRotateEl) {
    dtDeviceRotateEl.addEventListener("click", () => {
      const dt = (state && state.active_devtools) || {};
      send({
        cmd: "devtools_set_device",
        active: true,
        preset: dt.device_preset || "iphone",
        landscape: !dt.device_landscape,
      });
    });
  }
  const dtResizerEl = document.getElementById("devtools-resizer");
  if (dtResizerEl) {
    let dtDragging = false;
    let dtSide = "right";
    let dtStartCoord = 0;
    let dtStartSize = 540;
    let dtLastSize = 540;

    dtResizerEl.addEventListener("dblclick", (e) => {
      if (!state || !state.active_devtools || !state.active_devtools.visible) return;
      e.preventDefault();
      const side = state.active_devtools.dock_side || "right";
      const defSize = side === "bottom" ? 340 : 540;
      const shell = document.getElementById("devtools-shell");
      if (shell) {
        shell.style.setProperty(side === "bottom" ? "--devtools-h" : "--devtools-w", `${defSize}px`);
      }
      send({ cmd: "resize_devtools", size: defSize, commit: true });
    });

    dtResizerEl.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || !state || !state.active_devtools || !state.active_devtools.visible) return;
      e.preventDefault();
      dtDragging = true;
      dtSide = state.active_devtools.dock_side || "right";
      dtStartCoord = dtSide === "bottom" ? e.clientY : e.clientX;
      dtStartSize = dtSide === "bottom"
        ? (state.active_devtools.height || 340)
        : (state.active_devtools.width || 540);
      dtLastSize = dtStartSize;
      dtResizerEl.classList.add("dragging");
      try { dtResizerEl.setPointerCapture(e.pointerId); } catch (_) {}
    });

    window.addEventListener("pointermove", (e) => {
      if (!dtDragging) return;
      const shell = document.getElementById("devtools-shell");
      const slot = document.getElementById("content-slot");
      const spW = (state && state.active_side_panel) ? Math.round(state.active_side_panel.width || 360) : 0;
      const availW = Math.max(300, (slot ? slot.clientWidth : window.innerWidth) - spW);
      const availH = Math.max(180, slot ? slot.clientHeight : window.innerHeight);
      if (dtSide === "bottom") {
        const maxH = Math.min(900, Math.max(180, availH - 146));
        const nextH = Math.max(180, Math.min(maxH, Math.round(dtStartSize + (dtStartCoord - e.clientY))));
        dtLastSize = nextH;
        if (shell) shell.style.setProperty("--devtools-h", `${nextH}px`);
        send({ cmd: "resize_devtools", size: nextH, commit: false });
      } else if (dtSide === "left") {
        const maxW = Math.min(1200, Math.max(300, availW - 246));
        const nextW = Math.max(300, Math.min(maxW, Math.round(dtStartSize + (e.clientX - dtStartCoord))));
        dtLastSize = nextW;
        if (shell) shell.style.setProperty("--devtools-w", `${nextW}px`);
        send({ cmd: "resize_devtools", size: nextW, commit: false });
      } else {
        const maxW = Math.min(1200, Math.max(300, availW - 246));
        const nextW = Math.max(300, Math.min(maxW, Math.round(dtStartSize + (dtStartCoord - e.clientX))));
        dtLastSize = nextW;
        if (shell) shell.style.setProperty("--devtools-w", `${nextW}px`);
        send({ cmd: "resize_devtools", size: nextW, commit: false });
      }
    });

    const finishDtDrag = (e) => {
      if (!dtDragging) return;
      dtDragging = false;
      dtResizerEl.classList.remove("dragging");
      try { dtResizerEl.releasePointerCapture(e.pointerId); } catch (_) {}
      send({ cmd: "resize_devtools", size: dtLastSize, commit: true });
    };
    window.addEventListener("pointerup", finishDtDrag);
    window.addEventListener("pointercancel", finishDtDrag);
  }
  document.getElementById("btn-downloads-toolbar").addEventListener("click", () => { closeOmniboxDropdown(true); send({ cmd: "open_downloads" }); });
  const pipToolbarBtnEl = document.getElementById("btn-pip-toolbar");
  if (pipToolbarBtnEl) {
    pipToolbarBtnEl.addEventListener("click", () => {
      closeOmniboxDropdown(true);
      send({ cmd: "toggle_pip" });
    });
  }
  const mediaHubBtnEl = document.getElementById("btn-media-hub");
  if (mediaHubBtnEl) {
    mediaHubBtnEl.addEventListener("click", () => {
      closeOmniboxDropdown(true);
      if (activeModal) closeModal(true);
      const r = mediaHubBtnEl.getBoundingClientRect();
      send({ cmd: "toggle_media_hub", anchor_x: Math.round(r.right - 368), anchor_y: Math.round(r.bottom + 6) });
    });
  }
  document.getElementById("btn-screenshot-toolbar").addEventListener("click", () => { closeOmniboxDropdown(true); send({ cmd: "open_screenshot_tool" }); });
  document.querySelectorAll(".brand-menu-btn").forEach(btn => {
    btn.addEventListener("click", () => {
      closeOmniboxDropdown(true);
      if (activeModal) closeModal(true);
      send({ cmd: "toggle_app_menu" });
    });
    btn.addEventListener("auxclick", (e) => {
      if (e.button === 1) {
        e.preventDefault();
        closeOmniboxDropdown(true);
        if (activeModal) closeModal(true);
        send({ cmd: "close_app_menu", from_blur: false });
        send({ cmd: "open_settings", section: "resources" });
      }
    });
  });

  function requestCloseCurrentWindow() {
    if (state && state.settings && state.settings.confirm_close_multiple_tabs && state.total_tabs > 1) {
      openModal({ type: "confirm_close_window" });
    } else {
      send({ cmd: "close_window" });
    }
  }

  // Custom frameless window controls (minimize, maximize/restore, close)
  document.querySelectorAll(".win-btn[data-win-action]").forEach(btn => {
    btn.addEventListener("click", () => {
      const act = btn.dataset.winAction;
      if (act === "minimize") send({ cmd: "minimize_window" });
      else if (act === "maximize") send({ cmd: "toggle_maximize_window" });
      else if (act === "close") requestCloseCurrentWindow();
    });
  });

  // Top-edge resize handle (unmaximized borderless window)
  const topResizeStrip = document.getElementById("win-resize-top");
  if (topResizeStrip) {
    topResizeStrip.addEventListener("mousedown", (e) => {
      if (e.button !== 0) return;
      const dir = e.target && e.target.dataset ? e.target.dataset.resize : null;
      if (dir) {
        e.preventDefault();
        send({ cmd: "start_window_resize", direction: dir });
      }
    });
  }

  // Native titlebar drag, double-click maximize/restore, and right-click system menu
  const DRAG_INTERACTIVE_SELECTOR =
    "button, input, a, select, textarea, .tab-row, .top-tab, .pinned-tile, .omnibox-form, .ws-selector, .top-ws-btn, .win-controls, .brand-menu-btn, .top-ws-drop-bar, [draggable='true']";

  function isDragRegionEvent(e) {
    const target = e.target;
    if (!target || typeof target.closest !== "function") return false;
    const region = target.closest("[data-drag-region='true']");
    if (!region) return false;
    // In top layout, only #topstrip acts as the window titlebar; #toolbar stays static
    if (state && state.settings && state.settings.layout === "top" && region.closest("#toolbar")) {
      return false;
    }
    if (target.closest(DRAG_INTERACTIVE_SELECTOR)) return false;
    return true;
  }

  let pendingWinDrag = null;
  document.addEventListener("mousedown", (e) => {
    if (e.button !== 0 || !isDragRegionEvent(e)) return;
    if (e.detail >= 2) {
      pendingWinDrag = null;
      return;
    }
    pendingWinDrag = { x: e.clientX, y: e.clientY };
  });
  document.addEventListener("mousemove", (e) => {
    if (!pendingWinDrag) return;
    if ((e.buttons & 1) === 0) {
      pendingWinDrag = null;
      return;
    }
    const dx = e.clientX - pendingWinDrag.x;
    const dy = e.clientY - pendingWinDrag.y;
    if (dx * dx + dy * dy >= 9) {
      pendingWinDrag = null;
      send({ cmd: "start_window_drag" });
    }
  });
  document.addEventListener("mouseup", () => {
    pendingWinDrag = null;
  });
  document.addEventListener("dblclick", (e) => {
    if (e.button !== 0 || !isDragRegionEvent(e)) return;
    pendingWinDrag = null;
    e.preventDefault();
    send({ cmd: "toggle_maximize_window" });
  });
  document.addEventListener("contextmenu", (e) => {
    if (!isDragRegionEvent(e)) return;
    e.preventDefault();
    send({ cmd: "open_window_system_menu" });
  });

  // New Tab quiet links & customizer drawer wiring
  document.getElementById("nt-add-tile-head").addEventListener("click", () => openModal({ type: "nt_tile_add" }));
  document.getElementById("nt-open-bookmarks").addEventListener("click", () => send({ cmd: "open_bookmarks" }));
  document.getElementById("nt-open-history").addEventListener("click", () => send({ cmd: "open_history" }));
  document.getElementById("nt-open-resources").addEventListener("click", () => send({ cmd: "open_settings", section: "resources" }));
  document.getElementById("nt-customize-btn").addEventListener("click", () => setNewTabDrawerOpen(true));
  document.getElementById("nt-drawer-close").addEventListener("click", () => setNewTabDrawerOpen(false));
  document.getElementById("nt-drawer-done").addEventListener("click", () => setNewTabDrawerOpen(false));
  document.getElementById("nt-drawer-reset").addEventListener("click", () => send({ cmd: "reset_new_tab_customization" }));
  document.querySelectorAll(".nt-drawer-tab").forEach(btn => {
    btn.addEventListener("click", () => {
      ntDrawerTab = btn.dataset.ntTab || "bg";
      lastNtDrawerSig = "";
      renderNewTabCustomizeDrawer();
      if (ntDrawerTab === "tiles" && !ntAutoFetchedFavicons && state && !state.is_private) {
        ntAutoFetchedFavicons = true;
        send({ cmd: "refresh_new_tab_tile_favicons", force: false });
      }
    });
  });

  // Double-click empty sidebar tab area opens a new tab (like Chrome)
  const sbTabsEl = document.getElementById("sidebar-tabs");
  if (sbTabsEl) {
    sbTabsEl.addEventListener("dblclick", (e) => {
      if (e.target === sbTabsEl) {
        e.preventDefault();
        send({ cmd: "new_tab" });
      }
    });
  }

  // Trailing drop area for tabs
  ["sidebar-tabs", "top-tabs-scroll", "top-tabs-track", "top-drag-spacer"].forEach(containerId => {
    const el = document.getElementById(containerId);
    if (!el) return;
    el.addEventListener("dragover", (e) => {
      if (dragTabId === null || e.target !== el) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = "move";
    });
    el.addEventListener("drop", (e) => {
      if (dragTabId === null || e.target !== el) return;
      e.preventDefault();
      const ws = activeWorkspace();
      const movedId = dragTabId;
      endTabDrag();
      if (ws && ws.tabs.length > 1) {
        send({ cmd: "reorder_tab", tab_id: movedId, target_index: ws.tabs.length - 1 });
      }
    });
  });

  // Top tab strip ergonomics: resize observer for compaction + wheel scroll fallback at extreme tab counts
  const topTabsTrack = document.getElementById("top-tabs-track");
  if (topTabsTrack && typeof ResizeObserver === "function") {
    const topTrackRo = new ResizeObserver(() => scheduleIndicatorsUpdate());
    topTrackRo.observe(topTabsTrack);
  }
  const topTabsScroll = document.getElementById("top-tabs-scroll");
  if (topTabsScroll) {
    let topScrollRaf = 0;
    topTabsScroll.addEventListener("scroll", () => {
      if (topScrollRaf) return;
      topScrollRaf = requestAnimationFrame(() => {
        topScrollRaf = 0;
        updateTopTabsOverflow();
      });
    }, { passive: true });
    topTabsScroll.addEventListener("wheel", (e) => {
      if (topTabsScroll.scrollWidth <= topTabsScroll.clientWidth + 1) return;
      if (Math.abs(e.deltaY) > Math.abs(e.deltaX) && e.deltaY !== 0) {
        e.preventDefault();
        topTabsScroll.scrollBy({ left: e.deltaY, behavior: "auto" });
      }
    }, { passive: false });
  }

  // Drag hover over sidebar workspace selector opens workspace drawer
  const sbWsBtn = document.getElementById("sidebar-ws-btn");
  if (sbWsBtn) {
    sbWsBtn.addEventListener("dragover", (e) => {
      if (dragTabId === null || !state || state.workspaces.length <= 1) return;
      e.preventDefault();
      sbWsBtn.classList.add("drop-hover");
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
    });
    sbWsBtn.addEventListener("dragleave", () => {
      sbWsBtn.classList.remove("drop-hover");
      if (wsHoverExpandTimer) {
        clearTimeout(wsHoverExpandTimer);
        wsHoverExpandTimer = null;
      }
    });
  }

  document.getElementById("btn-bookmark-star").addEventListener("click", () => {
    closeOmniboxDropdown(true);
    bookmarkCurrentPage();
  });

  document.getElementById("btn-store-install").addEventListener("click", () => {
    if (!state || !state.store_listing_id) return;
    const id = state.store_listing_id;
    const isInstalling = (state.installing_store_ids || []).includes(id);
    if (isInstalling) return;
    const alreadyInstalled = (state.extensions || []).some(e => e.key === id);
    if (alreadyInstalled) {
      send({ cmd: "open_settings", section: "extensions" });
    } else {
      send({ cmd: "install_extension_store", input: id });
    }
  });

  // Omnibox interactions
  const omniboxInput = document.getElementById("omnibox-input");

  document.getElementById("omnibox-keyword-chip-clear").addEventListener("mousedown", (e) => {
    e.preventDefault();
  });
  document.getElementById("omnibox-keyword-chip-clear").addEventListener("click", () => {
    setActiveSiteKeyword(null);
    acLiveSuggestions = [];
    acLivePending = false;
    omniboxInput.focus();
    openOmniboxDropdown(omniboxInput.value, true);
  });

  function resolveOmniboxSubmitTarget(items) {
    if (omniboxOpen && items.length > 0) {
      if (acSelectedIdx >= 0 && acSelectedIdx < items.length) {
        return items[acSelectedIdx];
      }
      if (acRawInput.trim().length > 0 || acActiveKeyword) {
        return items[0];
      }
    }
    return null;
  }

  document.getElementById("omnibox-form").addEventListener("submit", (e) => {
    e.preventDefault();
    const items = buildDisplayedSuggestions();
    const target = resolveOmniboxSubmitTarget(items);
    if (target) {
      activateSuggestion(target, "current");
      return;
    }
    const rawVal = omniboxInput.value.trim();
    const val = acActiveKeyword ? `${acActiveKeyword.keyword} ${rawVal}`.trim() : rawVal;
    if (!val) return;
    omniboxInput.blur();
    closeOmniboxDropdown(false, true);
    send({ cmd: "navigate", input: val });
  });

  omniboxInput.addEventListener("focus", (e) => {
    // Always reveal full raw URL while editing in omnibox
    if (!acActiveKeyword && state && !state.active_is_internal && state.active_url) {
      const cleanVal = cleanDisplayUrl(state.active_url);
      if (e.target.value === cleanVal) {
        e.target.value = state.active_url;
      }
    }
    setTimeout(() => e.target.select(), 0);
    acSelectedIdx = -1;
    acUserNavigated = false;
    acLastInputWasDelete = false;
    acInlineActive = false;
    const curVal = e.target.value.trim();
    const isCurrentPageUrl = !acActiveKeyword && state && !state.active_is_internal && curVal === (state.active_url || "").trim();
    openOmniboxDropdown(isCurrentPageUrl ? "" : curVal, false);
  });

  omniboxInput.addEventListener("beforeinput", (e) => {
    const t = e.inputType || "";
    acLastInputWasDelete = t.startsWith("delete") || t === "historyUndo";
  });

  omniboxInput.addEventListener("input", (e) => {
    acInlineActive = false;
    let val = e.target.value;
    const remainder = tryActivateKeywordFromRawInput(val);
    if (remainder !== null) {
      val = remainder;
      e.target.value = val;
      e.target.setSelectionRange(val.length, val.length);
    }
    openOmniboxDropdown(val, true);
    applyInlineCompletionIfEligible();
  });

  omniboxInput.addEventListener("keydown", (e) => {
    const items = buildDisplayedSuggestions();
    if (
      e.key === "Backspace" &&
      acActiveKeyword &&
      omniboxInput.selectionStart === 0 &&
      omniboxInput.selectionEnd === 0 &&
      omniboxInput.value === ""
    ) {
      e.preventDefault();
      const restored = acActiveKeyword.keyword;
      setActiveSiteKeyword(null);
      acLiveSuggestions = [];
      acLivePending = false;
      omniboxInput.value = restored;
      omniboxInput.setSelectionRange(restored.length, restored.length);
      openOmniboxDropdown(restored, true);
      return;
    }
    if (e.key === "ArrowDown" && omniboxOpen) {
      e.preventDefault();
      if (items.length > 0) {
        acUserNavigated = true;
        acSelectedIdx = (acSelectedIdx + 1) % items.length;
        previewSelectedSuggestionInOmnibox(items);
        renderAutocompleteDropdown();
      }
      return;
    }
    if (e.key === "ArrowUp" && omniboxOpen) {
      e.preventDefault();
      if (items.length > 0) {
        acUserNavigated = true;
        acSelectedIdx = acSelectedIdx <= 0 ? items.length - 1 : acSelectedIdx - 1;
        previewSelectedSuggestionInOmnibox(items);
        renderAutocompleteDropdown();
      }
      return;
    }
    if (e.key === "Tab" && omniboxOpen && items.length > 0) {
      const target = acSelectedIdx >= 0 ? items[acSelectedIdx] : items[0];
      if (target && target.kind === "site_keyword") {
        e.preventDefault();
        activateSiteKeywordChip(target, "");
        return;
      }
      if (target && target.kind === "search_suggestion") {
        e.preventDefault();
        const completed = target.query || target.title || "";
        acInlineActive = false;
        acUserNavigated = false;
        acLastInputWasDelete = false;
        omniboxInput.value = completed;
        omniboxInput.setSelectionRange(completed.length, completed.length);
        openOmniboxDropdown(completed, true);
        return;
      }
      if (target && !target.is_fallback) {
        e.preventDefault();
        acInlineActive = false;
        acUserNavigated = false;
        acLastInputWasDelete = false;
        omniboxInput.value = target.url;
        omniboxInput.setSelectionRange(target.url.length, target.url.length);
        openOmniboxDropdown(target.url, true);
      }
      return;
    }
    if (e.key === "Enter" && e.altKey && !e.ctrlKey && !e.metaKey) {
      // Chrome Alt+Enter: open in a new foreground tab (Shift+Alt+Enter: background tab)
      e.preventDefault();
      const disp = e.shiftKey ? "background_tab" : "foreground_tab";
      const target = resolveOmniboxSubmitTarget(items);
      if (target) {
        activateSuggestion(target, disp);
      } else if (omniboxInput.value.trim() || acActiveKeyword) {
        const rawVal = omniboxInput.value.trim();
        const val = acActiveKeyword ? `${acActiveKeyword.keyword} ${rawVal}`.trim() : rawVal;
        omniboxInput.blur();
        closeOmniboxDropdown(false, true);
        openUrlWithDisposition(val, disp);
      }
      return;
    }
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && !e.altKey) {
      e.preventDefault();
      const raw = (acRawInput || omniboxInput.value).trim();
      // Chrome Ctrl+Enter: wrap a bare single keyword as https://www.<word>.com
      if (!acActiveKeyword && !acUserNavigated && !e.shiftKey && raw && !raw.startsWith("@") && !/\s/.test(raw) && !raw.includes(".") && !raw.includes("://") && !raw.includes("/")) {
        const dotCom = `https://www.${raw}.com`;
        omniboxInput.blur();
        closeOmniboxDropdown(false, true);
        send({ cmd: "navigate", input: dotCom });
        return;
      }
      const target = resolveOmniboxSubmitTarget(items);
      if (target) {
        activateSuggestion(target, e.shiftKey ? "foreground_tab" : "background_tab");
      } else if (omniboxInput.value.trim() || acActiveKeyword) {
        const rawVal = omniboxInput.value.trim();
        const val = acActiveKeyword ? `${acActiveKeyword.keyword} ${rawVal}`.trim() : rawVal;
        omniboxInput.blur();
        closeOmniboxDropdown(false, true);
        openUrlWithDisposition(val, e.shiftKey ? "foreground_tab" : "background_tab");
      }
      return;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      if (acActiveKeyword && omniboxInput.value === "") {
        setActiveSiteKeyword(null);
        acLiveSuggestions = [];
        acLivePending = false;
        openOmniboxDropdown("", false);
        return;
      }
      if (omniboxOpen) {
        closeOmniboxDropdown(true);
      }
      omniboxInput.blur();
    }
  });

  omniboxInput.addEventListener("blur", () => {
    setTimeout(() => {
      if (document.activeElement !== omniboxInput && omniboxOpen) {
        closeOmniboxDropdown(true);
      }
    }, 120);
  });

  document.getElementById("omnibox-dropdown-backdrop").addEventListener("mousedown", () => {
    omniboxInput.blur();
    closeOmniboxDropdown(true);
  });

  window.addEventListener("resize", () => {
    if (omniboxOpen) positionOmniboxDropdown();
    scheduleIndicatorsUpdate();
  });

  const shellEl = document.getElementById("shell");
  if (shellEl) {
    shellEl.addEventListener("transitionend", (e) => {
      if (e.target === shellEl) scheduleIndicatorsUpdate();
    });
  }

  document.getElementById("nt-search-form").addEventListener("submit", (e) => {
    e.preventDefault();
    const input = document.getElementById("nt-search-input");
    const val = input.value.trim();
    if (!val) return;
    input.value = "";
    const paneTabId = window.__chromanionSplitPrimaryInternalTabId;
    if (state && state.active_split && paneTabId && paneTabId !== state.active_tab_id) {
      send({ cmd: "navigate_pane", tab_id: paneTabId, input: val });
    } else {
      send({ cmd: "navigate", input: val });
    }
  });

  document.getElementById("nt-shortcuts").addEventListener("mousedown", (e) => {
    const a = e.target.closest("a.nt-link");
    if (a && e.button === 1) e.preventDefault();
  });
  document.getElementById("nt-shortcuts").addEventListener("click", (e) => {
    const a = e.target.closest("a.nt-link");
    if (!a) return;
    e.preventDefault();
    openUrlWithDisposition(a.href, linkDispositionFromEvent(e));
  });
  document.getElementById("nt-shortcuts").addEventListener("auxclick", (e) => {
    const a = e.target.closest("a.nt-link");
    if (!a || e.button !== 1) return;
    e.preventDefault();
    openUrlWithDisposition(a.href, linkDispositionFromEvent(e));
  });

  // Hardware mouse Back / Forward side buttons (XButton1 / XButton2) inside shell UI
  window.addEventListener("mouseup", (e) => {
    if (e.button === 3) {
      e.preventDefault();
      send({ cmd: "back" });
    } else if (e.button === 4) {
      e.preventDefault();
      send({ cmd: "forward" });
    }
  });

  document.getElementById("modal-backdrop").addEventListener("click", (e) => {
    if (e.target.id === "modal-backdrop") closeModal();
  });

  function executeShellShortcutAction(action) {
    switch (action) {
      case "open_task_manager": closeOmniboxDropdown(true); send({ cmd: "open_task_manager" }); return true;
      case "toggle_fullscreen": send({ cmd: "toggle_fullscreen" }); return true;
      case "open_devtools": send({ cmd: "open_devtools", toggle: true }); return true;
      case "open_devtools_console": send({ cmd: "open_devtools", panel: "console", toggle: false }); return true;
      case "open_devtools_picker": send({ cmd: "open_devtools", panel: "elements", picker: true, toggle: false }); return true;
      case "find_in_page": closeOmniboxDropdown(true); send({ cmd: "open_find_bar" }); return true;
      case "find_next": send({ cmd: "find_in_page_next" }); return true;
      case "find_previous": send({ cmd: "find_in_page_prev" }); return true;
      case "reload": send({ cmd: "reload" }); return true;
      case "hard_reload": send({ cmd: "hard_reload" }); return true;
      case "focus_omnibox": omniboxInput.focus(); omniboxInput.select(); return true;
      case "focus_omnibox_search": window.__chromanionFocusOmniboxSearch(); return true;
      case "new_window": closeOmniboxDropdown(true); send({ cmd: "new_window", private: false }); return true;
      case "new_private_window": closeOmniboxDropdown(true); send({ cmd: "new_window", private: true }); return true;
      case "close_window": closeOmniboxDropdown(true); requestCloseCurrentWindow(); return true;
      case "reopen_closed_tab": send({ cmd: "reopen_closed_tab" }); return true;
      case "tab_search": openCommandPalette("tabs"); return true;
      case "command_palette": openCommandPalette("all"); return true;
      case "command_palette_commands": openCommandPalette("commands"); return true;
      case "open_bookmarks": closeOmniboxDropdown(true); send({ cmd: "open_bookmarks" }); return true;
      case "toggle_bookmarks_bar": send({ cmd: "set_show_bookmarks_bar", show: !(state && state.settings.show_bookmarks_bar) }); return true;
      case "toggle_split_view": closeOmniboxDropdown(true); send({ cmd: "toggle_split_view" }); return true;
      case "swap_split_panes": send({ cmd: "swap_split_panes" }); return true;
      case "open_screenshot": closeOmniboxDropdown(true); send({ cmd: "open_screenshot_tool" }); return true;
      case "ext_open_popup": send({ cmd: "ext_open_popup" }); return true;
      case "ext_autofill_login": send({ cmd: "ext_autofill_login" }); return true;
      case "open_clear_browsing_data": closeOmniboxDropdown(true); send({ cmd: "open_clear_browsing_data" }); return true;
      case "move_tab_prev": send({ cmd: "move_active_tab", delta: -1 }); return true;
      case "move_tab_next": send({ cmd: "move_active_tab", delta: 1 }); return true;
      case "new_tab": send({ cmd: "new_tab" }); return true;
      case "close_tab": if (state?.active_tab_id) send({ cmd: "close_tab", tab_id: state.active_tab_id }); return true;
      case "duplicate_tab": if (state?.active_tab_id) send({ cmd: "duplicate_tab", tab_id: state.active_tab_id }); return true;
      case "toggle_pin_tab": if (state?.active_tab_id) send({ cmd: "toggle_pin_tab", tab_id: state.active_tab_id }); return true;
      case "unload_other_tabs": send({ cmd: "unload_other_tabs" }); return true;
      case "bookmark_current": closeOmniboxDropdown(true); bookmarkCurrentPage(); return true;
      case "open_history": closeOmniboxDropdown(true); send({ cmd: "open_history" }); return true;
      case "open_downloads": closeOmniboxDropdown(true); send({ cmd: "open_downloads" }); return true;
      case "open_passwords": closeOmniboxDropdown(true); send({ cmd: "open_passwords" }); return true;
      case "toggle_sidebar": send({ cmd: "toggle_sidebar_collapsed" }); return true;
      case "toggle_mute_tab": if (state?.active_tab_id) send({ cmd: "toggle_mute_tab", tab_id: state.active_tab_id }); return true;
      case "toggle_pip": send({ cmd: "toggle_pip" }); return true;
      case "toggle_media_hub": send({ cmd: "toggle_media_hub" }); return true;
      case "print_page": send({ cmd: "print_page" }); return true;
      case "view_source": send({ cmd: "view_page_source" }); return true;
      case "zoom_in": send({ cmd: "zoom_in" }); return true;
      case "zoom_out": send({ cmd: "zoom_out" }); return true;
      case "zoom_reset": send({ cmd: "zoom_reset" }); return true;
      case "open_settings": closeOmniboxDropdown(true); send({ cmd: "open_settings", section: "resources" }); return true;
      case "next_tab": send({ cmd: "next_tab" }); return true;
      case "prev_tab": send({ cmd: "prev_tab" }); return true;
      case "back": send({ cmd: "back" }); return true;
      case "forward": send({ cmd: "forward" }); return true;
      case "go_home": send({ cmd: "go_home", background: false }); return true;
      default: {
        const m = /^tab_([1-8])$/.exec(action);
        if (m) {
          send({ cmd: "activate_tab_index", index: Number(m[1]) - 1 });
          return true;
        }
        if (action === "tab_last") {
          send({ cmd: "activate_tab_index", index: 8 });
          return true;
        }
        return false;
      }
    }
  }

  // Global keyboard shortcuts (dynamic customizable map + French AZERTY / QWERTY + AltGr safe)
  window.addEventListener("keydown", (e) => {
    if (recordingShortcut) return;
    // Never hijack AltGr combinations (Ctrl+Alt without Shift on AZERTY / European keyboards)
    if (e.ctrlKey && e.altKey && !e.shiftKey) return;

    if (e.key === "Escape" && !e.ctrlKey && !e.altKey && !e.shiftKey) {
      if (quickPeekState && quickPeekState.open) { e.preventDefault(); send({ cmd: "close_quick_peek" }); return; }
      if (dragTabId !== null) { e.preventDefault(); finishTabDrag(null, true); return; }
      if (bmMenuOpen) { closeBmMenu(); return; }
      if (state && state.app_menu_open) { send({ cmd: "close_app_menu", from_blur: false }); return; }
      if (state && state.media_hub_open) { send({ cmd: "close_media_hub", from_blur: false }); return; }
      if (state && state.find_bar_open) { send({ cmd: "close_find_bar" }); return; }
      if (state && state.screenshot_open) { send({ cmd: "close_screenshot_tool" }); return; }
      if (omniboxOpen) { omniboxInput.blur(); closeOmniboxDropdown(true); return; }
      if (state && state.active_popup_ext) { send({ cmd: "close_extension_popup" }); return; }
      if (activeModal) { closeModal(); return; }
      if (ntDrawerOpen) { setNewTabDrawerOpen(false); return; }
      if (inlineWsOpen) { inlineWsOpen = false; renderInlineWorkspaces(); return; }
      const bmEl = document.getElementById("bookmarks-view");
      if (bmEl && bmEl.classList.contains("visible")) {
        if (bmEditingId !== null || bmComposerOpen || bmFolderAddOpen || bmRenamingFolder !== null) {
          bmEditingId = null;
          bmComposerOpen = false;
          bmFolderAddOpen = false;
          bmRenamingFolder = null;
          bmForceRerender = true;
          renderBookmarksPage(true);
          return;
        }
        if (bmSelectedIds.size > 0) {
          bmSelectedIds.clear();
          bmForceRerender = true;
          renderBookmarksPage(true);
          return;
        }
        if (bmSearchQuery) {
          bmSearchQuery = "";
          bmForceRerender = true;
          renderBookmarksPage(true);
          return;
        }
      }
      return;
    }

    const matchedAction = resolveBrowserShortcutActionForEvent(e);
    if (matchedAction) {
      e.preventDefault();
      executeShellShortcutAction(matchedAction);
      return;
    }

    if (!e.ctrlKey && !e.altKey && !e.metaKey && e.key === "/") {
      const ae = document.activeElement;
      const inField = ae && (ae.tagName === "INPUT" || ae.tagName === "TEXTAREA" || ae.tagName === "SELECT" || ae.isContentEditable);
      const settingsEl = document.getElementById("settings-view");
      if (!inField && settingsEl && settingsEl.classList.contains("visible")) {
        const sSearch = document.getElementById("settings-search-input");
        if (sSearch) {
          e.preventDefault();
          sSearch.focus();
          sSearch.select();
          return;
        }
      }
      const bmEl = document.getElementById("bookmarks-view");
      if (!inField && bmEl && bmEl.classList.contains("visible")) {
        const bSearch = document.getElementById("bm-search-input");
        if (bSearch) {
          e.preventDefault();
          bSearch.focus();
          bSearch.select();
          return;
        }
      }
      const tmEl = document.getElementById("tasks-view");
      if (!inField && tmEl && tmEl.classList.contains("visible")) {
        const tSearch = document.getElementById("tasks-search-input");
        if (tSearch) {
          e.preventDefault();
          tSearch.focus();
          tSearch.select();
          return;
        }
      }
    }
    // Bookmarks page ergonomics keyboard navigation
    {
      const bmEl = document.getElementById("bookmarks-view");
      if (bmEl && bmEl.classList.contains("visible") && !activeModal && !omniboxOpen) {
        const ae = document.activeElement;
        const inField = ae && (ae.tagName === "INPUT" || ae.tagName === "TEXTAREA" || ae.tagName === "SELECT" || ae.isContentEditable);
        const k = (e.key || "").toLowerCase();
        if (e.ctrlKey && !e.altKey && !e.shiftKey && k === "a" && !inField) {
          if (bmLastVisibleIds.length > 0) {
            e.preventDefault();
            bmLastVisibleIds.forEach(id => bmSelectedIds.add(id));
            bmForceRerender = true;
            renderBookmarksPage(true);
            return;
          }
        }
        if (!e.ctrlKey && !e.altKey && !e.metaKey && !inField) {
          if (k === "n") {
            e.preventDefault();
            bmComposerOpen = true;
            bmComposerDraft = {
              url: "",
              title: "",
              folder: (bmSelectedFolder === "__all__" || bmSelectedFolder === "__recent__")
                ? BM_DEFAULT_FOLDER
                : bmSelectedFolder,
              error: "",
            };
            bmForceRerender = true;
            renderBookmarksPage(true);
            setTimeout(() => { const el = document.getElementById("bm-quick-url"); if (el) el.focus(); }, 0);
            return;
          }
          if ((e.key === "ArrowDown" || e.key === "ArrowUp") && bmLastVisibleIds.length > 0) {
            e.preventDefault();
            const curIdx = bmLastVisibleIds.indexOf(bmKbActiveId);
            const nextIdx = e.key === "ArrowDown"
              ? (curIdx < 0 ? 0 : Math.min(bmLastVisibleIds.length - 1, curIdx + 1))
              : (curIdx < 0 ? bmLastVisibleIds.length - 1 : Math.max(0, curIdx - 1));
            bmKbActiveId = bmLastVisibleIds[nextIdx];
            bmForceRerender = true;
            renderBookmarksPage(true);
            const targetEl = bmEl.querySelector(`[data-bm-id="${bmKbActiveId}"]`);
            if (targetEl) targetEl.scrollIntoView({ block: "nearest" });
            return;
          }
          if (e.key === "Enter" && bmKbActiveId !== null && state) {
            const bm = (state.bookmarks || []).find(b => b.id === bmKbActiveId);
            if (bm) {
              e.preventDefault();
              openUrlWithDisposition(bm.url, "current");
              return;
            }
          }
          if ((e.key === "Delete" || e.key === "Backspace") && state) {
            if (bmSelectedIds.size > 0) {
              e.preventDefault();
              bmRemoveBookmarksWithUndo((state.bookmarks || []).filter(b => bmSelectedIds.has(b.id)));
              return;
            }
            if (bmKbActiveId !== null) {
              const bm = (state.bookmarks || []).find(b => b.id === bmKbActiveId);
              if (bm) {
                e.preventDefault();
                bmRemoveBookmarksWithUndo([bm]);
                return;
              }
            }
          }
        }
      }
    }
  });

  // Scoped Find-in-Page engine for internal chromanion:// pages (CSS Custom Highlight API).
  // Strictly scoped to the active visible internal page container so sidebar, tabs, toolbar,
  // bookmarks bar, and modals are NEVER matched.
  const internalFind = {
    active: false,
    tabId: null,
    seq: 0,
    query: "",
    caseSensitive: false,
    wholeWord: false,
    ranges: [],
    index: -1,
    containerId: null,
    recheckTimer: null,
  };

  function getActiveInternalFindContainer() {
    const slot = document.getElementById("content-slot");
    if (!slot) return null;
    if (state && state.active_split) {
      const activeIdx = state.active_split.active_pane_index || 0;
      const primIdx = slot.dataset.splitInternalPaneIndex != null ? Number(slot.dataset.splitInternalPaneIndex) : null;
      if (primIdx !== null && primIdx !== activeIdx) {
        const secPane = document.querySelector(`#split-secondary-internals .split-sec-pane[data-pane-index="${activeIdx}"]`);
        return secPane || null;
      }
      if (primIdx === null) return null;
    }
    const candidates = ["settings-view", "bookmarks-view", "history-view", "downloads-view", "passwords-view", "tasks-view", "about-view", "newtab-view"];
    for (const id of candidates) {
      const el = document.getElementById(id);
      if (el && el.classList.contains("visible")) return el;
    }
    return null;
  }

  function clearInternalFindHighlights() {
    internalFind.ranges = [];
    internalFind.index = -1;
    if (window.CSS && CSS.highlights) {
      CSS.highlights.delete("chromanion-find");
      CSS.highlights.delete("chromanion-find-active");
    }
  }

  function applyInternalFindHighlights(shouldScroll) {
    if (window.CSS && CSS.highlights) {
      if (internalFind.ranges.length === 0) {
        CSS.highlights.delete("chromanion-find");
        CSS.highlights.delete("chromanion-find-active");
      } else {
        CSS.highlights.set("chromanion-find", new Highlight(...internalFind.ranges));
        const activeRange = internalFind.ranges[internalFind.index];
        if (activeRange) {
          CSS.highlights.set("chromanion-find-active", new Highlight(activeRange));
          if (shouldScroll) {
            const node = activeRange.startContainer;
            const el = node && (node.nodeType === 1 ? node : node.parentElement);
            if (el && typeof el.scrollIntoView === "function") {
              el.scrollIntoView({ block: "center", inline: "nearest", behavior: "smooth" });
            }
          }
        }
      }
    }
    window.__chromanionInternalFindState = {
      active: internalFind.active,
      tabId: internalFind.tabId,
      containerId: internalFind.containerId,
      activeMatch: internalFind.ranges.length > 0 && internalFind.index >= 0 ? internalFind.index + 1 : 0,
      matchCount: internalFind.ranges.length,
    };
  }

  function collectInternalFindRanges(root, query, caseSensitive, wholeWord) {
    const out = [];
    if (!root || !query) return out;
    const needle = caseSensitive ? query : query.toLowerCase();
    const isWordChar = (ch) => !!ch && /[\p{L}\p{N}_]/u.test(ch);
    const skipTags = new Set(["SCRIPT", "STYLE", "NOSCRIPT", "SVG", "TEXTAREA", "TEMPLATE"]);
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
      acceptNode(node) {
        if (!node.nodeValue || !node.nodeValue.trim()) return NodeFilter.FILTER_REJECT;
        const p = node.parentElement;
        if (!p) return NodeFilter.FILTER_REJECT;
        let cur = p;
        while (cur && cur !== root) {
          if (skipTags.has(cur.tagName)) return NodeFilter.FILTER_REJECT;
          if (cur.getAttribute && cur.getAttribute("aria-hidden") === "true") return NodeFilter.FILTER_REJECT;
          cur = cur.parentElement;
        }
        const cs = getComputedStyle(p);
        if (cs.display === "none" || cs.visibility === "hidden" || parseFloat(cs.opacity) === 0) {
          return NodeFilter.FILTER_REJECT;
        }
        return NodeFilter.FILTER_ACCEPT;
      },
    });
    let textNode;
    while ((textNode = walker.nextNode())) {
      const raw = textNode.nodeValue;
      const hay = caseSensitive ? raw : raw.toLowerCase();
      let pos = 0;
      while (pos <= hay.length - needle.length) {
        const idx = hay.indexOf(needle, pos);
        if (idx === -1) break;
        const afterIdx = idx + needle.length;
        const beforeOk = !wholeWord || idx === 0 || !isWordChar(raw[idx - 1]);
        const afterOk = !wholeWord || afterIdx >= raw.length || !isWordChar(raw[afterIdx]);
        if (beforeOk && afterOk) {
          const r = document.createRange();
          r.setStart(textNode, idx);
          r.setEnd(textNode, afterIdx);
          if (r.getClientRects().length > 0) {
            out.push(r);
          }
        }
        pos = idx + Math.max(1, needle.length);
      }
    }
    return out;
  }

  function runInternalFind(preserveIndex, shouldScroll) {
    clearInternalFindHighlights();
    const root = getActiveInternalFindContainer();
    internalFind.containerId = root ? root.id : null;
    if (!internalFind.active || !internalFind.query || !root) {
      applyInternalFindHighlights(false);
      if (internalFind.tabId !== null) {
        send({
          cmd: "internal_find_result",
          tab_id: internalFind.tabId,
          seq: internalFind.seq,
          active_match: 0,
          match_count: 0,
        });
      }
      return;
    }
    const prevIdx = preserveIndex ? internalFind.index : 0;
    internalFind.ranges = collectInternalFindRanges(
      root,
      internalFind.query,
      internalFind.caseSensitive,
      internalFind.wholeWord
    );
    if (internalFind.ranges.length > 0) {
      internalFind.index = Math.max(0, Math.min(prevIdx, internalFind.ranges.length - 1));
    } else {
      internalFind.index = -1;
    }
    applyInternalFindHighlights(shouldScroll);
    send({
      cmd: "internal_find_result",
      tab_id: internalFind.tabId,
      seq: internalFind.seq,
      active_match: internalFind.index >= 0 ? internalFind.index + 1 : 0,
      match_count: internalFind.ranges.length,
    });
  }

  function scheduleInternalFindRefresh() {
    if (!internalFind.active || !internalFind.query || !state || !state.find_bar_open) return;
    if (internalFind.recheckTimer) clearTimeout(internalFind.recheckTimer);
    internalFind.recheckTimer = setTimeout(() => {
      internalFind.recheckTimer = null;
      if (internalFind.active && internalFind.query && state && state.find_bar_open) {
        runInternalFind(true, false);
      }
    }, 60);
  }

  window.__chromanionInternalFindStart = (payload) => {
    if (!payload) return;
    internalFind.active = true;
    internalFind.tabId = payload.tab_id;
    internalFind.seq = payload.seq || 0;
    internalFind.query = String(payload.query || "");
    internalFind.caseSensitive = !!payload.case_sensitive;
    internalFind.wholeWord = !!payload.whole_word;
    runInternalFind(false, true);
  };

  window.__chromanionInternalFindStep = (payload) => {
    if (!payload || !internalFind.active) return;
    internalFind.tabId = payload.tab_id;
    internalFind.seq = payload.seq || internalFind.seq;
    if (internalFind.ranges.length === 0) {
      runInternalFind(false, true);
      return;
    }
    const delta = payload.forward === false ? -1 : 1;
    internalFind.index = (internalFind.index + delta + internalFind.ranges.length) % internalFind.ranges.length;
    applyInternalFindHighlights(true);
    send({
      cmd: "internal_find_result",
      tab_id: internalFind.tabId,
      seq: internalFind.seq,
      active_match: internalFind.index + 1,
      match_count: internalFind.ranges.length,
    });
  };

  window.__chromanionInternalFindStop = () => {
    if (internalFind.recheckTimer) {
      clearTimeout(internalFind.recheckTimer);
      internalFind.recheckTimer = null;
    }
    internalFind.active = false;
    internalFind.tabId = null;
    internalFind.query = "";
    internalFind.containerId = null;
    clearInternalFindHighlights();
    window.__chromanionInternalFindState = {
      active: false,
      tabId: null,
      containerId: null,
      activeMatch: 0,
      matchCount: 0,
    };
  };

  // Exposed hooks called from Rust
  window.__chromanionRender = (snapshot) => {
    if (dragTabId !== null || bmDragIds !== null) {
      pendingSnapshot = snapshot;
      return;
    }
    state = snapshot;
    renderAll();
    scheduleInternalFindRefresh();
  };

  window.__chromanionPatchRam = (ramMb, processCount) => {
    if (!state) return;
    state.ram_mb = Number(ramMb) || 0;
    state.process_count = Number(processCount) || 0;
    const ramStr = state.ram_mb > 0 ? ` · ${state.ram_mb} Mo` : "";
    const loadedLbl = `${state.loaded_tabs} actif${state.loaded_tabs > 1 ? "s" : ""}`;
    const deferredLbl = `${state.deferred_tabs} en veille`;
    const sbRam = document.getElementById("sidebar-ram-text");
    if (sbRam) sbRam.textContent = `${loadedLbl} · ${deferredLbl}${ramStr}`;
    const ntLine = document.getElementById("nt-status-line");
    if (ntLine) ntLine.textContent = `${loadedLbl} · ${deferredLbl} (0 RAM)${ramStr}`;
    const kpiRam = document.querySelector('[data-kpi="ram"]');
    if (kpiRam) kpiRam.textContent = `${state.ram_mb} Mo`;
    const kpiProc = document.querySelector('[data-kpi="proc"]');
    if (kpiProc) kpiProc.textContent = `${state.process_count} processus`;
    const aboutRam = document.querySelector('[data-about-ram="val"]');
    if (aboutRam) aboutRam.textContent = `${state.ram_mb} Mo`;
    const aboutProc = document.querySelector('[data-about-ram="sub"]');
    if (aboutProc) aboutProc.textContent = `${state.process_count} processus`;
  };

  window.__chromanionTaskManagerSnapshot = (snapshot) => {
    taskManagerSnapshot = snapshot;
    window.__chromanionLastTaskManagerSnapshot = snapshot;
    const tasksEl = document.getElementById("tasks-view");
    if (tasksEl && tasksEl.classList.contains("visible")) {
      renderTaskManagerPage(true);
    }
  };

  window.__chromanionPatchDownloadProgress = (id, bytesReceived, totalBytes, speedBps, etaSecs) => {
    if (!state || !Array.isArray(state.downloads)) return;
    const dl = state.downloads.find(d => d.id === id);
    if (!dl) return;
    dl.bytes_received = Number(bytesReceived) || 0;
    if (totalBytes != null) dl.total_bytes = Number(totalBytes);
    dl.speed_bps = speedBps != null ? Number(speedBps) : null;
    dl.eta_secs = etaSecs != null ? Number(etaSecs) : null;
    renderDownloadsBadges();
    const downloadsEl = document.getElementById("downloads-view");
    if (!downloadsEl || !downloadsEl.classList.contains("visible")) return;
    const row = downloadsEl.querySelector(`.item-row[data-download-id="${id}"]`);
    if (!row) return;
    const pct = dl.total_bytes && dl.total_bytes > 0
      ? Math.min(100, Math.round((dl.bytes_received * 100) / dl.total_bytes))
      : null;
    const pill = row.querySelector(".dl-pill");
    if (pill && dl.status === "in_progress") {
      pill.textContent = pct != null ? `${pct}%` : "En cours";
    }
    const fill = row.querySelector(".dl-progress-fill");
    if (fill) {
      fill.classList.toggle("indeterminate", pct == null && dl.status === "in_progress");
      if (pct != null) fill.style.width = `${pct}%`;
    }
    const meta = row.querySelector(".item-meta");
    if (meta) {
      meta.textContent = buildDownloadMetaText(dl);
    }
  };

  window.__chromanionFocusOmnibox = () => {
    omniboxInput.focus();
    omniboxInput.select();
  };

  window.__chromanionFocusOmniboxSearch = () => {
    omniboxInput.value = "";
    omniboxInput.focus();
    openOmniboxDropdown("", true);
  };

  window.__chromanionJumpSetting = (sectionId, settingId) => {
    jumpToSetting(sectionId, settingId);
  };

  window.__chromanionBookmarkCurrent = () => {
    closeOmniboxDropdown(true);
    bookmarkCurrentPage();
  };

  window.__chromanionOpenCommandPalette = (mode = "all") => {
    openCommandPalette(mode);
  };

  window.__chromanionOpenTabSearch = () => {
    openCommandPalette("tabs");
  };

  window.__chromanionRequestCloseConfirm = () => {
    closeOmniboxDropdown(true);
    openModal({ type: "confirm_close_window" });
  };

  window.__chromanionAutocomplete = (payload) => {
    if (!payload) return;
    if (acLastQuery !== null && payload.query !== acLastQuery) return;
    acSuggestions = payload.suggestions || [];
    acKeywordHints = payload.keyword_hints || [];
    acLiveSuggestions = payload.live_suggestions || [];
    acLivePending = !!payload.live_pending;
    if (payload.search_engine_name) {
      acSearchEngineName = payload.search_engine_name;
    }
    acSiteFavicons = payload.site_favicons || {};
    if (!acUserNavigated) {
      acSelectedIdx = (acRawInput.trim().length > 0 || acActiveKeyword) ? 0 : -1;
    }
    applyInlineCompletionIfEligible();
    renderAutocompleteDropdown();
  };

  window.__chromanionLiveSuggestions = (payload) => {
    if (!payload) return;
    if (acLastQuery !== null && payload.query !== acLastQuery) return;
    acLiveSuggestions = payload.live_suggestions || [];
    acLivePending = !!payload.live_pending;
    if (omniboxOpen) {
      renderAutocompleteDropdown();
    }
  };

  window.__chromanionHistoryData = (payload) => {
    if (!payload) return;
    historyData = payload;
    if (historyPageActive) {
      renderHistoryListOnly();
    }
  };

  window.__chromanionPasswordSecret = (payload) => {
    if (!payload) return;
    if (!payload.ok) {
      showBmToast(payload.error || "Impossible de lire ce mot de passe.");
      return;
    }
    const pw = payload.password || "";
    if (payload.action === "copy") {
      copyTextToClipboard(pw, "Mot de passe copié dans le presse-papiers.");
      return;
    }
    if (payload.action === "edit") {
      if (activeModal && activeModal.type === "pw_editor") {
        activeModal.draftPassword = pw;
        activeModal.loadedExistingPassword = true;
        activeModal.showPassword = true;
        const inp = document.getElementById("pw-editor-secret-input");
        if (inp) {
          inp.type = "text";
          inp.value = pw;
          inp.dispatchEvent(new Event("input"));
        }
      }
      return;
    }
    const rk = `${payload.source || "vault"}:${payload.key}`;
    setRevealedPassword(rk, pw);
    renderPasswordsPage();
  };

  window.__chromanionGeneratedPassword = (payload) => {
    if (!payload || !payload.password) return;
    if (activeModal && activeModal.type === "pw_editor") {
      activeModal.draftPassword = payload.password;
      activeModal.showPassword = true;
      const inp = document.getElementById("pw-editor-secret-input");
      if (inp) {
        inp.type = "text";
        inp.value = payload.password;
        inp.dispatchEvent(new Event("input"));
        inp.focus();
      }
    }
  };

  let lastImportFocusRescanMs = 0;
  window.addEventListener("focus", () => {
    const onImportView = settingsSection === "import" || (activeModal && activeModal.type === "browser_pw_import");
    if (
      onImportView &&
      !browserProfilesScanning &&
      (!state || !state.import_in_progress) &&
      browserProfiles.some(p => p.cookies_locked || p.passwords_locked)
    ) {
      const now = Date.now();
      if (now - lastImportFocusRescanMs > 1200) {
        lastImportFocusRescanMs = now;
        browserProfilesScanning = true;
        send({ cmd: "scan_browser_profiles" });
      }
    }
  });

  window.__chromanionBrowserProfiles = (payload) => {
    if (!payload) return;
    browserProfiles = Array.isArray(payload.profiles) ? payload.profiles : [];
    browserProfilesLoaded = true;
    browserProfilesScanning = false;
    if (!selectedImportProfileId || !browserProfiles.some(p => p.id === selectedImportProfileId)) {
      selectedImportProfileId = browserProfiles.length > 0 ? browserProfiles[0].id : null;
    }
    if (settingsSection === "import") {
      lastSettingsStructSig = "";
      renderSettingsPage(true);
    }
    if (activeModal && activeModal.type === "browser_pw_import") {
      if (!activeModal.selectedProfileId || !browserProfiles.some(p => p.id === activeModal.selectedProfileId)) {
        const preferred = browserProfiles.find(p => p.has_passwords) || browserProfiles[0] || null;
        activeModal.selectedProfileId = preferred ? preferred.id : "";
      }
      renderModal();
    }
  };

  send({ cmd: "ready" });
