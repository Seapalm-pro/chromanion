  /* ================= SHORTCUT CAPTURE, LOOKUP & EXTENSIONS STRIP ================= */
  let recordingShortcut = null; // null | { kind: "ext", key, command } | { kind: "browser", action }
  let shortcutCaptureHint = "";
  let shortcutCaptureHintTimer = null;

  function clearShortcutCaptureHint() {
    shortcutCaptureHint = "";
    if (shortcutCaptureHintTimer) {
      clearTimeout(shortcutCaptureHintTimer);
      shortcutCaptureHintTimer = null;
    }
  }

  function startExtShortcutCapture(key, command) {
    clearShortcutCaptureHint();
    recordingShortcut = { kind: "ext", key, command };
    send({ cmd: "set_shortcut_capture", active: true });
    forceSettingsRerender = true;
    renderSettingsPage();
  }

  function startBrowserShortcutCapture(action) {
    clearShortcutCaptureHint();
    recordingShortcut = { kind: "browser", action };
    send({ cmd: "set_shortcut_capture", active: true });
    forceSettingsRerender = true;
    renderSettingsPage();
  }

  function stopShortcutCapture(skipRender = false) {
    if (!recordingShortcut) return;
    recordingShortcut = null;
    clearShortcutCaptureHint();
    send({ cmd: "set_shortcut_capture", active: false });
    if (!skipRender) {
      forceSettingsRerender = true;
      renderSettingsPage();
    }
  }

  function stopExtShortcutCapture() {
    stopShortcutCapture(false);
  }

  function commitCapturedShortcut(chord) {
    if (!recordingShortcut) return;
    const target = recordingShortcut;
    recordingShortcut = null;
    clearShortcutCaptureHint();
    send({ cmd: "set_shortcut_capture", active: false });
    if (!chord) {
      forceSettingsRerender = true;
      renderSettingsPage();
      return;
    }
    if (target.kind === "ext") {
      send({ cmd: "set_extension_command_shortcut", key: target.key, command: target.command, shortcut: chord });
    } else if (target.kind === "browser") {
      send({ cmd: "set_browser_shortcut", action: target.action, shortcut: chord });
    }
  }

  // Native Windows WebView2 AcceleratorKeyPressed capture hooks (AZERTY/QWERTY 1:1 with Win32 VK)
  window.__chromanionShortcutCaptured = (chord) => {
    commitCapturedShortcut(chord || null);
  };

  window.__chromanionShortcutCaptureHint = (reason) => {
    if (!recordingShortcut) return;
    shortcutCaptureHint = String(reason || "");
    if (shortcutCaptureHintTimer) clearTimeout(shortcutCaptureHintTimer);
    shortcutCaptureHintTimer = setTimeout(() => {
      shortcutCaptureHintTimer = null;
      shortcutCaptureHint = "";
      if (recordingShortcut) {
        forceSettingsRerender = true;
        renderSettingsPage();
      }
    }, 2200);
    forceSettingsRerender = true;
    renderSettingsPage();
  };

  function formatKeyEventToChromeShortcut(e) {
    const rawKey = e.key || "";
    if (["Control", "Shift", "Alt", "Meta", "Dead", "Unidentified"].includes(rawKey)) {
      return null;
    }
    // Never accept plain Ctrl+Alt without Shift (AltGr on European/AZERTY keyboards)
    if (e.ctrlKey && e.altKey && !e.shiftKey) {
      return null;
    }
    let keyToken = null;
    const code = e.code || "";
    // Check layout character first for ASCII letters so French AZERTY matches Win32 VK 1:1
    if (rawKey.length === 1 && /^[a-zA-Z]$/.test(rawKey)) {
      keyToken = rawKey.toUpperCase();
    } else if (/^F([1-9]|1[0-2])$/.test(rawKey)) {
      keyToken = rawKey;
    } else if (/^(?:Digit|Numpad)([0-9])$/.test(code)) {
      keyToken = code.slice(-1);
    } else if (rawKey.length === 1 && /^[0-9]$/.test(rawKey)) {
      keyToken = rawKey;
    } else if (rawKey === "+" || rawKey === "=" || code === "NumpadAdd") {
      keyToken = "Plus";
    } else if (rawKey === "-" || code === "NumpadSubtract" || code === "Minus") {
      keyToken = "Minus";
    } else if (rawKey === "," || code === "Comma") {
      keyToken = "Comma";
    } else if (rawKey === "." || code === "Period") {
      keyToken = "Period";
    } else if (rawKey === "/" || code === "Slash") {
      keyToken = "Slash";
    } else if (rawKey === ";" || code === "Semicolon") {
      keyToken = "Semicolon";
    } else if (rawKey === "[" || code === "BracketLeft") {
      keyToken = "BracketLeft";
    } else if (rawKey === "]" || code === "BracketRight") {
      keyToken = "BracketRight";
    } else if (rawKey === "`" || code === "Backquote") {
      keyToken = "Backquote";
    } else if (rawKey === " " || code === "Space") {
      keyToken = "Space";
    } else if (["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(rawKey)) {
      keyToken = rawKey.replace("Arrow", "");
    } else if (["Home", "End", "PageUp", "PageDown", "Insert", "Delete", "Backspace", "Tab", "Escape"].includes(rawKey)) {
      keyToken = rawKey;
    } else if (/^Key([A-Z])$/.test(code)) {
      keyToken = code.slice(3);
    }
    if (!keyToken) return null;
    if (keyToken === "Escape") {
      if (!e.shiftKey && !e.ctrlKey && !e.altKey) return null;
    } else {
      const isFn = /^F([1-9]|1[0-2])$/.test(keyToken);
      if (!isFn && !e.ctrlKey && !e.altKey) return null;
    }
    const parts = [];
    if (e.ctrlKey) parts.push("Ctrl");
    if (e.altKey) parts.push("Alt");
    if (e.shiftKey) parts.push("Shift");
    parts.push(keyToken);
    return parts.join("+");
  }

  function getBrowserShortcutEntry(action) {
    if (!state || !Array.isArray(state.browser_shortcuts)) return null;
    return state.browser_shortcuts.find(s => s.action === action) || null;
  }

  function getBrowserShortcutDisplay(action, fallback = "") {
    const entry = getBrowserShortcutEntry(action);
    if (!entry) return fallback;
    return entry.display || "";
  }

  function resolveBrowserShortcutActionForEvent(e) {
    const chord = formatKeyEventToChromeShortcut(e);
    if (!chord) return null;
    const list = (state && Array.isArray(state.browser_shortcuts)) ? state.browser_shortcuts : [];
    for (let i = 0; i < list.length; i++) {
      const item = list[i];
      if (item.shortcut === chord) return item.action;
    }
    for (let i = 0; i < list.length; i++) {
      const item = list[i];
      if (Array.isArray(item.active_aliases) && item.active_aliases.includes(chord)) {
        return item.action;
      }
      // AZERTY Ctrl+Shift+Plus alias for default zoom_in
      if (item.action === "zoom_in" && !item.is_custom && chord === "Ctrl+Shift+Plus") {
        return "zoom_in";
      }
    }
    const tabIdxMatch = /^Ctrl\+([1-9])$/.exec(chord);
    if (tabIdxMatch) {
      return tabIdxMatch[1] === "9" ? "tab_last" : `tab_${tabIdxMatch[1]}`;
    }
    return null;
  }

  window.addEventListener("keydown", (e) => {
    if (!recordingShortcut) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (e.key === "Escape" && !e.ctrlKey && !e.altKey && !e.shiftKey) {
      stopShortcutCapture();
      return;
    }
    if (e.ctrlKey && e.altKey && !e.shiftKey) {
      window.__chromanionShortcutCaptureHint("Ctrl+Alt sans Shift est réservé à AltGr sur les claviers européens.");
      return;
    }
    const chord = formatKeyEventToChromeShortcut(e);
    if (!chord) {
      if (!["Control", "Shift", "Alt", "Meta", "Dead", "Unidentified"].includes(e.key || "")) {
        window.__chromanionShortcutCaptureHint("Ajoutez Ctrl ou Alt (ou utilisez une touche F1–F12).");
      }
      return;
    }
    commitCapturedShortcut(chord);
  }, true);

  window.addEventListener("blur", () => {
    if (recordingShortcut) stopShortcutCapture();
  });

  /* ================= SPLIT VIEW MULTI-PANE RENDER, RESIZERS & LIVE SNAP DROP ================= */
  const SPLIT_TEMPLATES = [
    { id: "columns2", name: "Côte à côte", ratio: "1/2 · 1/2", slots: 2 },
    { id: "rows2", name: "Empilé", ratio: "Haut / Bas", slots: 2 },
    { id: "columns3", name: "3 colonnes", ratio: "1/3 · 1/3 · 1/3", slots: 3 },
    { id: "left_main_right_stack", name: "Principal gauche", ratio: "1/2 + 2×1/4", slots: 3 },
    { id: "right_main_left_stack", name: "Principal droite", ratio: "2×1/4 + 1/2", slots: 3 },
    { id: "grid4", name: "Grille 2×2", ratio: "4 × 1/4", slots: 4 },
  ];
  const SPLIT_HEADER_H = 28;
  const SPLIT_DIV_W = 6;

  let splitResizeState = null; // { axis, colRatio, colRatio2, rowRatio, raf }
  let splitLastHeadersSig = "";
  let splitLastDividersSig = "";
  let splitLastSecSig = "";
  let splitDropOverlayActive = false;
  let splitDropCurrentTarget = null; // { action, previewRect, label }
  let splitPaneDrag = null; // { tabId, paneIndex, pointerId, startX, startY, active }

  function getSplitViewportMetrics() {
    const slot = document.getElementById("content-slot");
    if (!slot) return { vx: 0, vy: 0, vw: 800, vh: 600 };
    const spW = (state && state.active_side_panel) ? Math.round(state.active_side_panel.width || 360) : 0;
    const dt = (state && state.active_devtools && state.active_devtools.visible) ? state.active_devtools : null;
    const dtSide = dt ? (dt.dock_side || "right") : null;
    const dtLeft = dtSide === "left" ? Math.round(dt.width || 0) : 0;
    const dtRight = dtSide === "right" ? Math.round(dt.width || 0) : 0;
    const dtBottom = dtSide === "bottom" ? Math.round(dt.height || 0) : 0;
    const vx = dtLeft;
    const vy = 0;
    const vw = Math.max(2, slot.clientWidth - dtLeft - spW - dtRight);
    const vh = Math.max(2, slot.clientHeight - dtBottom);
    return { vx, vy, vw, vh };
  }

  function computeSplitLayoutGeometry(sv) {
    const { vx, vy, vw, vh } = getSplitViewportMetrics();
    const d = SPLIT_DIV_W;
    const layout = sv.layout || "columns2";
    const rCol = splitResizeState ? splitResizeState.colRatio : (sv.col_ratio ?? 0.5);
    const rCol2 = splitResizeState ? splitResizeState.colRatio2 : (sv.col_ratio_2 ?? 0.6667);
    const rRow = splitResizeState ? splitResizeState.rowRatio : (sv.row_ratio ?? 0.5);

    const col2 = () => {
      const usableW = Math.max(2, vw - d);
      const minW = Math.min(180, usableW * 0.45);
      const maxW = Math.max(minW, usableW - minW);
      const clamped = Math.max(0.20, Math.min(0.80, Number.isFinite(rCol) ? rCol : 0.5));
      const w0 = Math.round(Math.max(minW, Math.min(maxW, usableW * clamped)));
      return { w0, w1: Math.max(1, usableW - w0), usableW };
    };
    const row2 = () => {
      const usableH = Math.max(2, vh - d);
      const minH = Math.min(120, usableH * 0.45);
      const maxH = Math.max(minH, usableH - minH);
      const clamped = Math.max(0.20, Math.min(0.80, Number.isFinite(rRow) ? rRow : 0.5));
      const h0 = Math.round(Math.max(minH, Math.min(maxH, usableH * clamped)));
      return { h0, h1: Math.max(1, usableH - h0), usableH };
    };

    const cells = [];
    const dividers = [];

    if (layout === "columns2") {
      const { w0, w1 } = col2();
      cells.push({ x: vx, y: vy, w: w0, h: vh });
      cells.push({ x: vx + w0 + d, y: vy, w: w1, h: vh });
      dividers.push({ kind: "vertical", axis: "col1", x: vx + w0, y: vy, w: d, h: vh });
    } else if (layout === "rows2") {
      const { h0, h1 } = row2();
      cells.push({ x: vx, y: vy, w: vw, h: h0 });
      cells.push({ x: vx, y: vy + h0 + d, w: vw, h: h1 });
      dividers.push({ kind: "horizontal", axis: "row", x: vx, y: vy + h0, w: vw, h: d });
    } else if (layout === "columns3") {
      const usableW = Math.max(3, vw - 2 * d);
      const a = Math.max(0.18, Math.min(0.64, Number.isFinite(rCol) ? rCol : 1 / 3));
      const b = Math.max(Math.min(a + 0.16, 0.82), Math.min(0.84, Number.isFinite(rCol2) ? rCol2 : 2 / 3));
      const w0 = Math.max(1, Math.min(usableW - 2, Math.round(usableW * a)));
      const x2End = Math.max(Math.min(w0 + 1, usableW - 1), Math.min(usableW - 1, Math.round(usableW * b)));
      const w1 = Math.max(1, x2End - w0);
      const w2 = Math.max(1, usableW - w0 - w1);
      cells.push({ x: vx, y: vy, w: w0, h: vh });
      cells.push({ x: vx + w0 + d, y: vy, w: w1, h: vh });
      cells.push({ x: vx + w0 + d + w1 + d, y: vy, w: w2, h: vh });
      dividers.push({ kind: "vertical", axis: "col1", x: vx + w0, y: vy, w: d, h: vh });
      dividers.push({ kind: "vertical", axis: "col2", x: vx + w0 + d + w1, y: vy, w: d, h: vh });
    } else if (layout === "left_main_right_stack") {
      const { w0, w1 } = col2();
      const { h0, h1 } = row2();
      cells.push({ x: vx, y: vy, w: w0, h: vh });
      cells.push({ x: vx + w0 + d, y: vy, w: w1, h: h0 });
      cells.push({ x: vx + w0 + d, y: vy + h0 + d, w: w1, h: h1 });
      dividers.push({ kind: "vertical", axis: "col1", x: vx + w0, y: vy, w: d, h: vh });
      dividers.push({ kind: "horizontal", axis: "row", x: vx + w0 + d, y: vy + h0, w: w1, h: d });
    } else if (layout === "right_main_left_stack") {
      const { w0, w1 } = col2();
      const { h0, h1 } = row2();
      cells.push({ x: vx, y: vy, w: w0, h: h0 });
      cells.push({ x: vx, y: vy + h0 + d, w: w0, h: h1 });
      cells.push({ x: vx + w0 + d, y: vy, w: w1, h: vh });
      dividers.push({ kind: "vertical", axis: "col1", x: vx + w0, y: vy, w: d, h: vh });
      dividers.push({ kind: "horizontal", axis: "row", x: vx, y: vy + h0, w: w0, h: d });
    } else {
      // grid4
      const { w0, w1 } = col2();
      const { h0, h1 } = row2();
      cells.push({ x: vx, y: vy, w: w0, h: h0 });
      cells.push({ x: vx + w0 + d, y: vy, w: w1, h: h0 });
      cells.push({ x: vx, y: vy + h0 + d, w: w0, h: h1 });
      cells.push({ x: vx + w0 + d, y: vy + h0 + d, w: w1, h: h1 });
      dividers.push({ kind: "vertical", axis: "col1", x: vx + w0, y: vy, w: d, h: vh });
      dividers.push({ kind: "horizontal", axis: "row", x: vx, y: vy + h0, w: vw, h: d });
      dividers.push({ kind: "cross", axis: "both", x: vx + w0 - 4, y: vy + h0 - 4, w: 14, h: 14 });
    }
    return { cells, dividers, vx, vy, vw, vh };
  }

  function applyPrimaryInternalCellCss(cell) {
    const slot = document.getElementById("content-slot");
    if (!slot || !cell) return;
    slot.style.setProperty("--split-int-x", `${cell.x}px`);
    slot.style.setProperty("--split-int-y", `${cell.y + SPLIT_HEADER_H}px`);
    slot.style.setProperty("--split-int-w", `${cell.w}px`);
    slot.style.setProperty("--split-int-h", `${Math.max(1, cell.h - SPLIT_HEADER_H)}px`);
  }

  function updateSplitRatioPill(visible, sv) {
    const pill = document.getElementById("split-ratio-pill");
    if (!pill) return;
    if (!visible || !sv) {
      pill.classList.remove("visible");
      return;
    }
    const rCol = splitResizeState ? splitResizeState.colRatio : (sv.col_ratio ?? 0.5);
    const rCol2 = splitResizeState ? splitResizeState.colRatio2 : (sv.col_ratio_2 ?? 0.6667);
    const rRow = splitResizeState ? splitResizeState.rowRatio : (sv.row_ratio ?? 0.5);
    if (sv.layout === "columns3") {
      const p1 = Math.round(rCol * 100);
      const p2 = Math.round((rCol2 - rCol) * 100);
      const p3 = Math.max(0, 100 - p1 - p2);
      pill.textContent = `${p1} % · ${p2} % · ${p3} %`;
    } else if (sv.layout === "rows2") {
      const p1 = Math.round(rRow * 100);
      pill.textContent = `${p1} % / ${100 - p1} %`;
    } else if (sv.layout === "columns2") {
      const p1 = Math.round(rCol * 100);
      pill.textContent = `${p1} % · ${100 - p1} %`;
    } else {
      const cx = Math.round(rCol * 100);
      const ry = Math.round(rRow * 100);
      pill.textContent = `${cx}/${100 - cx} · ${ry}/${100 - ry}`;
    }
    pill.classList.add("visible");
  }

  function startSplitDividerDrag(e, axis, dividerEl) {
    if (e.button !== 0 || !state || !state.active_split) return;
    e.preventDefault();
    const sv = state.active_split;
    splitResizeState = {
      axis,
      colRatio: sv.col_ratio ?? 0.5,
      colRatio2: sv.col_ratio_2 ?? 0.6667,
      rowRatio: sv.row_ratio ?? 0.5,
      raf: 0,
      el: dividerEl,
    };
    dividerEl.classList.add("dragging");
    updateSplitRatioPill(true, sv);
    try { dividerEl.setPointerCapture(e.pointerId); } catch (_) {}

    const onMove = (ev) => {
      if (!splitResizeState || !state || !state.active_split) return;
      const slot = document.getElementById("content-slot");
      if (!slot) return;
      const rect = slot.getBoundingClientRect();
      const { vx, vy, vw, vh } = getSplitViewportMetrics();
      const curSv = state.active_split;

      if (axis === "col1" || axis === "both") {
        if (curSv.layout === "columns3") {
          const usableW = Math.max(3, vw - 2 * SPLIT_DIV_W);
          const relX = ev.clientX - rect.left - vx - SPLIT_DIV_W / 2;
          const maxC1 = Math.min(0.64, splitResizeState.colRatio2 - 0.16);
          splitResizeState.colRatio = Math.max(0.18, Math.min(maxC1, relX / usableW));
        } else {
          const usableW = Math.max(2, vw - SPLIT_DIV_W);
          const relX = ev.clientX - rect.left - vx - SPLIT_DIV_W / 2;
          splitResizeState.colRatio = Math.max(0.20, Math.min(0.80, relX / usableW));
        }
      }
      if (axis === "col2") {
        const usableW = Math.max(3, vw - 2 * SPLIT_DIV_W);
        const relX = ev.clientX - rect.left - vx - SPLIT_DIV_W * 1.5;
        const minC2 = Math.max(0.36, splitResizeState.colRatio + 0.16);
        splitResizeState.colRatio2 = Math.max(minC2, Math.min(0.84, relX / usableW));
      }
      if (axis === "row" || axis === "both") {
        const usableH = Math.max(2, vh - SPLIT_DIV_W);
        const relY = ev.clientY - rect.top - vy - SPLIT_DIV_W / 2;
        splitResizeState.rowRatio = Math.max(0.20, Math.min(0.80, relY / usableH));
      }

      positionSplitElementsLive();
      updateSplitRatioPill(true, curSv);

      if (!splitResizeState.raf) {
        splitResizeState.raf = requestAnimationFrame(() => {
          if (!splitResizeState) return;
          splitResizeState.raf = 0;
          send({
            cmd: "resize_split_view",
            col_ratio: splitResizeState.colRatio,
            col_ratio_2: splitResizeState.colRatio2,
            row_ratio: splitResizeState.rowRatio,
            commit: false,
          });
        });
      }
    };

    const onEnd = (ev) => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onEnd);
      window.removeEventListener("pointercancel", onEnd);
      if (!splitResizeState) return;
      const finalCol = splitResizeState.colRatio;
      const finalCol2 = splitResizeState.colRatio2;
      const finalRow = splitResizeState.rowRatio;
      if (splitResizeState.raf) cancelAnimationFrame(splitResizeState.raf);
      if (splitResizeState.el) {
        splitResizeState.el.classList.remove("dragging");
        try {
          if (ev && ev.pointerId != null && splitResizeState.el.hasPointerCapture(ev.pointerId)) {
            splitResizeState.el.releasePointerCapture(ev.pointerId);
          }
        } catch (_) {}
      }
      splitResizeState = null;
      updateSplitRatioPill(false, null);
      send({
        cmd: "resize_split_view",
        col_ratio: finalCol,
        col_ratio_2: finalCol2,
        row_ratio: finalRow,
        commit: true,
      });
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onEnd);
    window.addEventListener("pointercancel", onEnd);
  }

  function positionSplitElementsLive() {
    if (!state || !state.active_split) return;
    const sv = state.active_split;
    const geo = computeSplitLayoutGeometry(sv);
    const hdrLayer = document.getElementById("split-headers-layer");
    const divLayer = document.getElementById("split-dividers-layer");
    const secLayer = document.getElementById("split-secondary-internals");

    if (hdrLayer) {
      hdrLayer.querySelectorAll(".split-pane-header").forEach(el => {
        const idx = Number(el.dataset.paneIndex);
        const c = geo.cells[idx];
        if (!c) return;
        el.style.left = `${c.x}px`;
        el.style.top = `${c.y}px`;
        el.style.width = `${c.w}px`;
      });
    }
    if (divLayer) {
      divLayer.querySelectorAll(".split-divider").forEach((el, i) => {
        const d = geo.dividers[i];
        if (!d) return;
        el.style.left = `${d.x}px`;
        el.style.top = `${d.y}px`;
        el.style.width = `${d.w}px`;
        el.style.height = `${d.h}px`;
      });
    }
    const primIdx = window.__chromanionSplitPrimaryInternalPaneIndex;
    if (primIdx !== null && primIdx !== undefined && geo.cells[primIdx]) {
      applyPrimaryInternalCellCss(geo.cells[primIdx]);
    }
    if (secLayer) {
      secLayer.querySelectorAll(".split-sec-pane").forEach(el => {
        const idx = Number(el.dataset.paneIndex);
        const c = geo.cells[idx];
        if (!c) return;
        el.style.left = `${c.x}px`;
        el.style.top = `${c.y + SPLIT_HEADER_H}px`;
        el.style.width = `${c.w}px`;
        el.style.height = `${Math.max(1, c.h - SPLIT_HEADER_H)}px`;
      });
    }
  }

  function buildSplitSecondaryCard(tab, paneIndex) {
    const pane = document.createElement("div");
    pane.className = "split-sec-pane";
    pane.dataset.paneIndex = String(paneIndex);
    const urlLower = (tab.url || "").toLowerCase();
    const isNewTab = !urlLower || urlLower === "chromanion://newtab" || urlLower === "about:blank";

    const card = document.createElement("div");
    card.className = "split-sec-card";
    card.addEventListener("click", (e) => {
      if (e.target.closest("form, input, button")) return;
      send({ cmd: "focus_split_pane", pane_index: paneIndex });
    });

    const ic = document.createElement("div");
    ic.className = "split-sec-icon";
    ic.innerHTML = iconSvg(isNewTab ? "splitView" : internalTabIcon(tab.url), "icon-sm");

    const title = document.createElement("div");
    title.className = "split-sec-title";
    title.textContent = isNewTab ? `Panneau ${paneIndex + 1} — Nouvel onglet` : (tab.title || "Page Chromanion");

    const sub = document.createElement("div");
    sub.className = "split-sec-sub";
    sub.textContent = isNewTab
      ? "Saisissez une adresse ou choisissez un accès rapide."
      : "Cliquez pour activer cette page interne dans ce panneau.";

    card.append(ic, title, sub);

    if (isNewTab) {
      const form = document.createElement("form");
      form.className = "split-sec-form";
      form.innerHTML = `${iconSvg("search", "icon-xs")}`;
      const inp = document.createElement("input");
      inp.type = "text";
      inp.className = "split-sec-input";
      inp.placeholder = "Rechercher ou saisir une adresse…";
      inp.autocomplete = "off";
      inp.spellcheck = false;
      inp.addEventListener("focus", () => {
        if (state && state.active_split && state.active_split.active_pane_index !== paneIndex) {
          send({ cmd: "focus_split_pane", pane_index: paneIndex });
        }
      });
      form.appendChild(inp);
      form.addEventListener("submit", (e) => {
        e.preventDefault();
        const val = inp.value.trim();
        if (!val) return;
        inp.value = "";
        send({ cmd: "navigate_pane", tab_id: tab.id, input: val });
      });
      card.appendChild(form);

      const quickWrap = document.createElement("div");
      quickWrap.className = "split-sec-shortcuts";
      const quickItems = (state && state.bookmarks && state.bookmarks.length > 0)
        ? state.bookmarks.slice(0, 4).map(b => ({ title: b.title, url: b.url }))
        : [
            { title: "Wikipedia", url: "https://www.wikipedia.org" },
            { title: "GitHub", url: "https://github.com" },
            { title: "MDN", url: "https://developer.mozilla.org" },
          ];
      quickItems.forEach(item => {
        const chip = document.createElement("button");
        chip.type = "button";
        chip.className = "split-sec-chip";
        chip.textContent = item.title;
        chip.title = item.url;
        chip.addEventListener("click", () => {
          send({ cmd: "navigate_pane", tab_id: tab.id, input: item.url });
        });
        quickWrap.appendChild(chip);
      });
      card.appendChild(quickWrap);
    } else {
      const focusBtn = document.createElement("button");
      focusBtn.type = "button";
      focusBtn.className = "btn-primary";
      focusBtn.textContent = "Activer ce panneau";
      focusBtn.addEventListener("click", () => send({ cmd: "focus_split_pane", pane_index: paneIndex }));
      card.appendChild(focusBtn);
    }

    pane.appendChild(card);
    return pane;
  }

  function renderSplitView(ws, primaryInternalPaneIndex, secondaryInternalPanes) {
    const hdrLayer = document.getElementById("split-headers-layer");
    const divLayer = document.getElementById("split-dividers-layer");
    const secLayer = document.getElementById("split-secondary-internals");
    const sv = state && state.active_split;

    if (!sv || !ws) {
      if (splitLastHeadersSig !== "") {
        splitLastHeadersSig = "";
        if (hdrLayer) hdrLayer.innerHTML = "";
      }
      if (splitLastDividersSig !== "") {
        splitLastDividersSig = "";
        if (divLayer) divLayer.innerHTML = "";
      }
      if (splitLastSecSig !== "") {
        splitLastSecSig = "";
        if (secLayer) secLayer.innerHTML = "";
      }
      updateSplitRatioPill(false, null);
      return;
    }

    const geo = computeSplitLayoutGeometry(sv);
    if (primaryInternalPaneIndex !== null && geo.cells[primaryInternalPaneIndex]) {
      applyPrimaryInternalCellCss(geo.cells[primaryInternalPaneIndex]);
    }

    // 1. Headers
    const paneIds = sv.pane_tab_ids || [];
    const headersSig = `${sv.layout}|${sv.active_pane_index}|` + paneIds.map((tid, idx) => {
      const t = ws.tabs.find(x => x.id === tid);
      return t ? `${idx}:${t.id}:${t.title}:${t.url}:${t.favicon_key || ""}` : `${idx}:?`;
    }).join(";");

    if (hdrLayer && headersSig !== splitLastHeadersSig) {
      splitLastHeadersSig = headersSig;
      hdrLayer.innerHTML = "";
      paneIds.forEach((tid, idx) => {
        const tab = ws.tabs.find(x => x.id === tid);
        const cell = geo.cells[idx];
        if (!tab || !cell) return;
        const isFocused = idx === sv.active_pane_index;
        const isExt = !!(tab.url && !tab.url.toLowerCase().startsWith("chromanion://") && tab.url.toLowerCase() !== "about:blank");
        const host = isExt ? cleanDisplayUrl(tab.url).split("/")[0] : "";

        const hdr = document.createElement("div");
        hdr.className = "split-pane-header" + (isFocused ? " focused" : "");
        hdr.dataset.paneIndex = String(idx);
        hdr.dataset.tabId = String(tab.id);
        hdr.style.left = `${cell.x}px`;
        hdr.style.top = `${cell.y}px`;
        hdr.style.width = `${cell.w}px`;

        const grip = document.createElement("span");
        grip.className = "split-pane-grip";
        grip.title = "Glisser pour permuter ou changer de gabarit";
        grip.innerHTML = iconSvg("grip", "icon-xs");

        const badge = document.createElement("span");
        badge.className = "split-pane-badge";
        if (tab.favicon_key) {
          badge.classList.add("has-favicon");
          const img = document.createElement("img");
          img.src = `/favicon/${encodeURIComponent(tab.favicon_key)}`;
          img.alt = "";
          badge.appendChild(img);
        } else if (!isExt) {
          badge.innerHTML = iconSvg(internalTabIcon(tab.url), "icon-xs");
        } else {
          badge.textContent = urlHostLetter(tab.url, tab.title);
        }

        const titleSpan = document.createElement("span");
        titleSpan.className = "split-pane-title";
        titleSpan.textContent = tab.title || "Onglet";
        titleSpan.title = `${tab.title}\n${tab.url}\nGlisser l'en-tête pour réorganiser`;

        hdr.append(grip, badge, titleSpan);

        if (host && cell.w >= 300 && host.toLowerCase() !== (tab.title || "").toLowerCase()) {
          const hostSpan = document.createElement("span");
          hostSpan.className = "split-pane-host";
          hostSpan.textContent = host;
          hdr.appendChild(hostSpan);
        }

        const actions = document.createElement("span");
        actions.className = "split-pane-actions";

        const pickBtn = document.createElement("button");
        pickBtn.type = "button";
        pickBtn.className = "split-pane-btn";
        pickBtn.title = "Changer l'onglet de ce panneau";
        pickBtn.innerHTML = iconSvg("layers", "icon-xs");
        pickBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          openModal({ type: "split_pane_picker", pane_index: idx });
        });
        actions.appendChild(pickBtn);

        if (isExt) {
          const reloadBtn = document.createElement("button");
          reloadBtn.type = "button";
          reloadBtn.className = "split-pane-btn";
          reloadBtn.title = "Actualiser ce panneau";
          reloadBtn.innerHTML = iconSvg("refresh", "icon-xs");
          reloadBtn.addEventListener("click", (e) => {
            e.stopPropagation();
            send({ cmd: "reload_tab", tab_id: tab.id });
          });
          actions.appendChild(reloadBtn);
        }

        const expandBtn = document.createElement("button");
        expandBtn.type = "button";
        expandBtn.className = "split-pane-btn";
        expandBtn.title = "Agrandir ce panneau en plein écran";
        expandBtn.innerHTML = iconSvg("maximize", "icon-xs");
        expandBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          send({ cmd: "close_split_view", keep_pane_index: idx });
        });

        const closeBtn = document.createElement("button");
        closeBtn.type = "button";
        closeBtn.className = "split-pane-btn danger";
        closeBtn.title = paneIds.length > 2 ? "Fermer cet onglet (réduit la grille)" : "Fermer cet onglet";
        closeBtn.innerHTML = iconSvg("x", "icon-xs");
        closeBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          send({ cmd: "close_tab", tab_id: tab.id });
        });

        actions.append(expandBtn, closeBtn);
        hdr.appendChild(actions);

        hdr.addEventListener("click", (e) => {
          if (e.target.closest("button")) return;
          if (Date.now() < suppressTabClickUntil) return;
          send({ cmd: "focus_split_pane", pane_index: idx });
        });
        hdr.addEventListener("pointerdown", (e) => {
          if (e.button !== 0 || e.target.closest("button")) return;
          splitPaneDrag = {
            tabId: tab.id,
            paneIndex: idx,
            pointerId: e.pointerId,
            startX: e.clientX,
            startY: e.clientY,
            active: false,
            el: hdr,
          };
        });

        hdrLayer.appendChild(hdr);
      });
    }

    // 2. Interactive Dividers
    const dividersSig = `${sv.layout}|${geo.dividers.length}`;
    if (divLayer && dividersSig !== splitLastDividersSig) {
      splitLastDividersSig = dividersSig;
      divLayer.innerHTML = "";
      geo.dividers.forEach((d) => {
        const el = document.createElement("div");
        el.className = `split-divider ${d.kind}`;
        el.setAttribute("role", "separator");
        el.title = d.kind === "cross"
          ? "Glisser pour redimensionner la grille · Double-cliquer pour égaliser"
          : "Glisser pour redimensionner · Double-cliquer pour égaliser";
        el.addEventListener("pointerdown", (e) => startSplitDividerDrag(e, d.axis, el));
        el.addEventListener("dblclick", (e) => {
          e.preventDefault();
          const cur = state && state.active_split;
          if (!cur) return;
          const payload = { cmd: "resize_split_view", commit: true };
          if (d.axis === "col1" || d.axis === "col2" || d.axis === "both") {
            if (cur.layout === "columns3") {
              payload.col_ratio = 1 / 3;
              payload.col_ratio_2 = 2 / 3;
            } else {
              payload.col_ratio = 0.5;
            }
          }
          if (d.axis === "row" || d.axis === "both") {
            payload.row_ratio = 0.5;
          }
          send(payload);
        });
        divLayer.appendChild(el);
      });
    }

    // 3. Secondary internal pane cards (when 2..4 internal tabs are visible simultaneously)
    const secSig = secondaryInternalPanes.map(p => `${p.paneIndex}:${p.tab.id}:${p.tab.url}:${p.tab.title}`).join("|");
    if (secLayer && secSig !== splitLastSecSig) {
      splitLastSecSig = secSig;
      secLayer.innerHTML = "";
      secondaryInternalPanes.forEach(({ tab, paneIndex }) => {
        secLayer.appendChild(buildSplitSecondaryCard(tab, paneIndex));
      });
    }

    // Always sync exact pixel positions
    positionSplitElementsLive();
  }

  /* ================= LIVE DRAG-AND-DROP SPLIT OVERLAY ENGINE ================= */
  function ensureSplitSnapBarBuilt() {
    const bar = document.getElementById("split-snap-bar");
    if (!bar || bar.childElementCount > 0) return;
    SPLIT_TEMPLATES.forEach(tpl => {
      const wrap = document.createElement("div");
      wrap.className = "snap-tpl";
      wrap.dataset.layout = tpl.id;
      wrap.title = `${tpl.name} (${tpl.ratio})`;
      for (let i = 0; i < tpl.slots; i++) {
        const slot = document.createElement("div");
        slot.className = "snap-slot";
        slot.dataset.layout = tpl.id;
        slot.dataset.slot = String(i);
        wrap.appendChild(slot);
      }
      bar.appendChild(wrap);
    });
  }

  function setSplitDropOverlayActive(active) {
    const overlay = document.getElementById("split-drop-overlay");
    if (!overlay) return;
    if (splitDropOverlayActive === active) return;
    splitDropOverlayActive = active;
    overlay.classList.toggle("visible", active);
    if (!active) {
      splitDropCurrentTarget = null;
      const prev = document.getElementById("split-drop-preview-rect");
      if (prev) prev.classList.remove("visible");
      overlay.querySelectorAll(".snap-slot.hovered").forEach(el => el.classList.remove("hovered"));
      const outlines = document.getElementById("split-drop-pane-outlines");
      if (outlines) outlines.innerHTML = "";
    } else {
      ensureSplitSnapBarBuilt();
      renderSplitDropOutlines();
    }
    send({ cmd: "set_split_drop_overlay", active });
  }

  function renderSplitDropOutlines() {
    const outlines = document.getElementById("split-drop-pane-outlines");
    if (!outlines || !state) return;
    outlines.innerHTML = "";
    const sv = state.active_split;
    const ws = activeWorkspace();
    if (!sv || !ws) return;
    const geo = computeSplitLayoutGeometry(sv);
    const activeLayoutId = sv.layout;
    document.querySelectorAll("#split-snap-bar .snap-tpl").forEach(el => {
      el.classList.toggle("active-tpl", el.dataset.layout === activeLayoutId);
    });
    geo.cells.forEach((c, idx) => {
      const tid = sv.pane_tab_ids[idx];
      const tab = ws.tabs.find(t => t.id === tid);
      const box = document.createElement("div");
      box.className = "split-drop-pane-outline";
      box.style.left = `${c.x + 6}px`;
      box.style.top = `${c.y + 6}px`;
      box.style.width = `${Math.max(20, c.w - 12)}px`;
      box.style.height = `${Math.max(20, c.h - 12)}px`;
      box.textContent = tab ? `Panneau ${idx + 1} · ${tab.title}` : `Panneau ${idx + 1}`;
      outlines.appendChild(box);
    });
  }

  function isPointInContentSlot(clientX, clientY) {
    const slot = document.getElementById("content-slot");
    if (!slot) return false;
    const r = slot.getBoundingClientRect();
    return clientX >= r.left && clientX <= r.right && clientY >= r.top && clientY <= r.bottom;
  }

  function computeSplitDropTarget(clientX, clientY, draggedTabId) {
    const slot = document.getElementById("content-slot");
    if (!slot) return null;
    const rect = slot.getBoundingClientRect();
    const { vx, vy, vw, vh } = getSplitViewportMetrics();
    const lx = clientX - rect.left;
    const ly = clientY - rect.top;
    if (lx < vx || lx > vx + vw || ly < vy || ly > vy + vh) return null;

    // 1. Check top-center Snap Bar slot first (highest precision!)
    const snapBar = document.getElementById("split-snap-bar");
    document.querySelectorAll("#split-snap-bar .snap-slot.hovered").forEach(el => el.classList.remove("hovered"));
    if (snapBar) {
      const br = snapBar.getBoundingClientRect();
      if (clientX >= br.left - 8 && clientX <= br.right + 8 && clientY >= br.top - 8 && clientY <= br.bottom + 8) {
        let bestSlot = null;
        let bestDist = Infinity;
        snapBar.querySelectorAll(".snap-slot").forEach(slotEl => {
          const sr = slotEl.getBoundingClientRect();
          const cx = (sr.left + sr.right) / 2;
          const cy = (sr.top + sr.bottom) / 2;
          const inside = clientX >= sr.left && clientX <= sr.right && clientY >= sr.top && clientY <= sr.bottom;
          const dist = inside ? -1 : Math.hypot(clientX - cx, clientY - cy);
          if (dist < bestDist) {
            bestDist = dist;
            bestSlot = slotEl;
          }
        });
        if (bestSlot) {
          bestSlot.classList.add("hovered");
          const layout = bestSlot.dataset.layout;
          const slotIdx = Number(bestSlot.dataset.slot);
          const tpl = SPLIT_TEMPLATES.find(t => t.id === layout);
          const previewGeo = computeSplitLayoutGeometry({
            layout,
            col_ratio: layout === "columns3" ? 1 / 3 : 0.5,
            col_ratio_2: 2 / 3,
            row_ratio: 0.5,
          });
          const cell = previewGeo.cells[slotIdx] || previewGeo.cells[0];
          return {
            action: { kind: "template_slot", layout, slot_index: slotIdx },
            previewRect: cell,
            label: `${tpl ? tpl.name : layout} · Panneau ${slotIdx + 1}`,
          };
        }
      }
    }

    // 2. Direct viewport drop zones
    const sv = state && state.active_split;
    if (!sv) {
      const rx = (lx - vx) / Math.max(1, vw);
      const ry = (ly - vy) / Math.max(1, vh);
      const pad = 8;
      if (rx < 0.34) {
        return {
          action: { kind: "edge", edge: "left" },
          previewRect: { x: vx + pad, y: vy + pad, w: Math.round(vw / 2) - pad * 1.5, h: vh - pad * 2 },
          label: "Scinder à gauche (1/2)",
        };
      }
      if (rx > 0.66) {
        return {
          action: { kind: "edge", edge: "right" },
          previewRect: { x: vx + Math.round(vw / 2) + pad * 0.5, y: vy + pad, w: Math.round(vw / 2) - pad * 1.5, h: vh - pad * 2 },
          label: "Scinder à droite (1/2)",
        };
      }
      if (ry < 0.5) {
        return {
          action: { kind: "edge", edge: "top" },
          previewRect: { x: vx + pad, y: vy + pad, w: vw - pad * 2, h: Math.round(vh / 2) - pad * 1.5 },
          label: "Scinder en haut (Haut / Bas)",
        };
      }
      return {
        action: { kind: "edge", edge: "bottom" },
        previewRect: { x: vx + pad, y: vy + Math.round(vh / 2) + pad * 0.5, w: vw - pad * 2, h: Math.round(vh / 2) - pad * 1.5 },
        label: "Scinder en bas (Haut / Bas)",
      };
    }

    // 3. Active multi-pane Split View: replace center or split edge to expand (2 -> 3 -> 4!)
    const geo = computeSplitLayoutGeometry(sv);
    const alreadyInSplit = (sv.pane_tab_ids || []).includes(draggedTabId);
    const canExpand = !alreadyInSplit && (sv.pane_tab_ids || []).length < 4;
    let hitIdx = geo.cells.findIndex(c => lx >= c.x && lx <= c.x + c.w && ly >= c.y && ly <= c.y + c.h);
    if (hitIdx < 0) hitIdx = 0;
    const c = geo.cells[hitIdx];
    const rx = (lx - c.x) / Math.max(1, c.w);
    const ry = (ly - c.y) / Math.max(1, c.h);
    const pad = 6;

    if (canExpand) {
      const edgeThreshold = 0.24;
      if (rx < edgeThreshold) {
        return {
          action: { kind: "edge", edge: "left", target_pane: hitIdx },
          previewRect: { x: c.x + pad, y: c.y + pad, w: Math.round(c.w * 0.48) - pad, h: c.h - pad * 2 },
          label: `Ajouter à gauche du panneau ${hitIdx + 1}`,
        };
      }
      if (rx > 1 - edgeThreshold) {
        return {
          action: { kind: "edge", edge: "right", target_pane: hitIdx },
          previewRect: { x: c.x + Math.round(c.w * 0.52), y: c.y + pad, w: Math.round(c.w * 0.48) - pad, h: c.h - pad * 2 },
          label: `Ajouter à droite du panneau ${hitIdx + 1}`,
        };
      }
      if (ry < edgeThreshold) {
        return {
          action: { kind: "edge", edge: "top", target_pane: hitIdx },
          previewRect: { x: c.x + pad, y: c.y + pad, w: c.w - pad * 2, h: Math.round(c.h * 0.48) - pad },
          label: `Ajouter au-dessus du panneau ${hitIdx + 1}`,
        };
      }
      if (ry > 1 - edgeThreshold) {
        return {
          action: { kind: "edge", edge: "bottom", target_pane: hitIdx },
          previewRect: { x: c.x + pad, y: c.y + Math.round(c.h * 0.52), w: c.w - pad * 2, h: Math.round(c.h * 0.48) - pad },
          label: `Ajouter en dessous du panneau ${hitIdx + 1}`,
        };
      }
    }

    return {
      action: { kind: "replace_pane", pane_index: hitIdx },
      previewRect: { x: c.x + pad, y: c.y + pad, w: c.w - pad * 2, h: c.h - pad * 2 },
      label: alreadyInSplit ? `Permuter avec le panneau ${hitIdx + 1}` : `Remplacer le panneau ${hitIdx + 1}`,
    };
  }

  function updateSplitDropPreview(clientX, clientY, draggedTabId) {
    const target = computeSplitDropTarget(clientX, clientY, draggedTabId);
    splitDropCurrentTarget = target;
    const prevEl = document.getElementById("split-drop-preview-rect");
    if (!prevEl) return;
    if (!target || !target.previewRect) {
      prevEl.classList.remove("visible");
      return;
    }
    const r = target.previewRect;
    prevEl.style.left = `${r.x}px`;
    prevEl.style.top = `${r.y}px`;
    prevEl.style.width = `${Math.max(24, r.w)}px`;
    prevEl.style.height = `${Math.max(24, r.h)}px`;
    prevEl.innerHTML = `<span class="split-drop-preview-label">${iconSvg("splitView", "icon-sm")}<span>${escapeHtml(target.label)}</span></span>`;
    prevEl.classList.add("visible");
  }

  function renderSidePanelShell() {
    const shell = document.getElementById("sidepanel-shell");
    if (!shell || !state) return;
    const sp = state.active_side_panel;
    if (!sp) {
      shell.classList.remove("visible");
      return;
    }
    shell.classList.add("visible");
    shell.style.setProperty("--sidepanel-w", `${Math.round(sp.width || 360)}px`);
    const titleEl = document.getElementById("sidepanel-title");
    if (titleEl) titleEl.textContent = sp.title || "Panneau latéral";
    const iconSlot = document.getElementById("sidepanel-icon-slot");
    if (iconSlot) {
      const nextSig = `${sp.ext_key}|${!!sp.has_icon}`;
      if (iconSlot.dataset.sig !== nextSig) {
        iconSlot.dataset.sig = nextSig;
        iconSlot.innerHTML = "";
        if (sp.has_icon) {
          const img = document.createElement("img");
          img.src = `/ext-icon/${encodeURIComponent(sp.ext_key)}`;
          img.alt = sp.title || "";
          iconSlot.appendChild(img);
        } else {
          const fb = document.createElement("span");
          fb.className = "ext-fallback-icon";
          fb.textContent = (sp.title || "E").trim()[0]?.toUpperCase() || "E";
          iconSlot.appendChild(fb);
        }
      }
    }
  }

  function renderDevToolsShell() {
    const shell = document.getElementById("devtools-shell");
    if (!shell || !state) return;
    const dt = state.active_devtools;
    if (!dt || !dt.visible) {
      shell.classList.remove("visible");
      return;
    }
    const side = dt.dock_side || "right";
    shell.classList.remove("dock-right", "dock-bottom", "dock-left");
    shell.classList.add(`dock-${side}`, "visible");

    const spOffset = state.active_side_panel ? Math.round(state.active_side_panel.width || 360) : 0;
    shell.style.setProperty("--sp-offset", `${spOffset}px`);
    shell.style.setProperty("--devtools-w", `${Math.round(dt.width || 540)}px`);
    shell.style.setProperty("--devtools-h", `${Math.round(dt.height || 340)}px`);

    const devBar = document.getElementById("devtools-device-bar");
    const devSel = document.getElementById("devtools-device-select");
    if (devBar) {
      devBar.classList.toggle("active", !!dt.device_mode);
    }
    if (devSel && dt.device_preset && devSel.value !== dt.device_preset) {
      devSel.value = dt.device_preset;
    }

    const targetEl = document.getElementById("devtools-target-label");
    if (targetEl) {
      let label = dt.target_title || "";
      try {
        if (dt.target_url) {
          const parsed = new URL(dt.target_url);
          if (parsed.host) label = parsed.host;
        }
      } catch (_) {}
      targetEl.textContent = label ? `· ${label}` : "";
      targetEl.title = dt.target_url || dt.target_title || "";
    }

    shell.querySelectorAll(".devtools-dock-btn").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.dock === side);
    });
  }

  function renderExtensionStrip() {
    const strip = document.getElementById("ext-strip");
    const puzzleBtn = document.getElementById("btn-ext-puzzle");
    const allEnabled = ((state && state.extensions) || []).filter(e => e.enabled);
    const activeSpKey = (state && state.active_side_panel && state.active_side_panel.ext_key) || null;
    const activePopKey = (state && state.active_popup_ext) || null;

    if (puzzleBtn) {
      puzzleBtn.classList.toggle("visible", allEnabled.length > 0);
      puzzleBtn.classList.toggle("active", !!(activeModal && activeModal.type === "ext_puzzle"));
      const unpinnedCount = allEnabled.filter(e => !e.pinned).length;
      puzzleBtn.title = unpinnedCount > 0
        ? `Extensions (${allEnabled.length} actives, ${unpinnedCount} dans le menu)`
        : `Extensions (${allEnabled.length} active${allEnabled.length > 1 ? "s" : ""})`;
    }

    const visibleExts = allEnabled.filter(
      e => e.pinned || e.key === activePopKey || e.key === activeSpKey
    );
    const sig = visibleExts
      .map(e => `${e.key}|${e.title || e.name}|${e.has_icon}|${e.wv2_id || ""}|${e.badge_text || ""}|${e.badge_color || ""}|${activePopKey === e.key}|${activeSpKey === e.key}|${e.pinned}`)
      .join("\n");
    if (sig === lastExtStripSig) return;
    lastExtStripSig = sig;
    strip.innerHTML = "";
    visibleExts.forEach(ext => {
      const btn = document.createElement("button");
      const isOpen = activePopKey === ext.key || activeSpKey === ext.key;
      btn.className = "ext-action-btn" + (isOpen ? " popup-open" : "");
      btn.title = `${ext.title || ext.name}${ext.wv2_id ? "" : " (chargement…)"}\nClic droit : options et épinglage`;

      if (ext.has_icon) {
        const img = document.createElement("img");
        img.src = `/ext-icon/${encodeURIComponent(ext.key)}`;
        img.alt = ext.name;
        btn.appendChild(img);
      } else {
        const fb = document.createElement("span");
        fb.className = "ext-fallback-icon";
        fb.textContent = (ext.name || "E").trim()[0]?.toUpperCase() || "E";
        btn.appendChild(fb);
      }

      if (ext.badge_text) {
        const b = document.createElement("span");
        b.className = "ext-badge";
        b.textContent = ext.badge_text.slice(0, 4);
        if (ext.badge_color) b.style.background = ext.badge_color;
        btn.appendChild(b);
      }

      btn.addEventListener("click", () => send({ cmd: "click_extension_action", key: ext.key }));
      btn.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        openModal({ type: "ext_item_menu", key: ext.key });
      });
      strip.appendChild(btn);
    });
  }

