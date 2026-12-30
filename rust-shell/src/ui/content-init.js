(() => {
  if (window.__chromanionHooked) return;
  window.__chromanionHooked = true;

  function post(payload) {
    const msg = JSON.stringify(payload);
    try {
      if (window.ipc && typeof window.ipc.postMessage === "function") {
        window.ipc.postMessage(msg);
        return true;
      }
      if (window.chrome && window.chrome.webview && typeof window.chrome.webview.postMessage === "function") {
        window.chrome.webview.postMessage(msg);
        return true;
      }
    } catch (_) {}
    return false;
  }

  function extractAnchorHref(el) {
    if (!el || el.nodeType !== 1) return null;
    const tag = (el.tagName || "").toLowerCase();
    if (tag !== "a" && tag !== "area") return null;
    if (el.hasAttribute && el.hasAttribute("download")) return null;
    let raw = null;
    if (typeof el.href === "string") {
      raw = el.href;
    } else if (el.href && typeof el.href.baseVal === "string") {
      raw = el.href.baseVal;
    } else if (el.getAttribute) {
      raw = el.getAttribute("href") || el.getAttribute("xlink:href");
    }
    if (!raw) return null;
    const trimmed = raw.trim();
    if (!trimmed || /^(javascript|mailto|tel|data|blob):/i.test(trimmed)) return null;
    try {
      const resolved = new URL(trimmed, document.baseURI).href;
      if (/^https?:/i.test(resolved)) return resolved;
    } catch (_) {}
    return null;
  }

  function findLinkHref(e) {
    if (typeof e.composedPath === "function") {
      const path = e.composedPath();
      for (let i = 0; i < path.length; i++) {
        const href = extractAnchorHref(path[i]);
        if (href) return href;
      }
    }
    let el = e.target;
    while (el && el !== document) {
      const href = extractAnchorHref(el);
      if (href) return href;
      el = el.parentElement || (el.getRootNode && el.getRootNode().host) || null;
    }
    return null;
  }

  // Quick Peek (Aperçu Éclair) press-and-hold gesture on links (420 ms, cancelled if dragged > 7 px)
  let quickPeekHoldTimer = null;
  let quickPeekRingTimer = null;
  let quickPeekRingEl = null;
  let quickPeekHoldOrigin = null;
  let quickPeekSuppressClickUntil = 0;

  function isEditableTarget(el) {
    let cur = el;
    while (cur && cur.nodeType === 1) {
      const tag = (cur.tagName || "").toLowerCase();
      if (tag === "input" || tag === "textarea" || tag === "select") return true;
      if (cur.isContentEditable) return true;
      cur = cur.parentElement;
    }
    return false;
  }

  function removeQuickPeekRing() {
    if (quickPeekRingEl && quickPeekRingEl.parentNode) {
      quickPeekRingEl.parentNode.removeChild(quickPeekRingEl);
    }
    quickPeekRingEl = null;
  }

  function cancelQuickPeekHold() {
    if (quickPeekHoldTimer) {
      clearTimeout(quickPeekHoldTimer);
      quickPeekHoldTimer = null;
    }
    if (quickPeekRingTimer) {
      clearTimeout(quickPeekRingTimer);
      quickPeekRingTimer = null;
    }
    quickPeekHoldOrigin = null;
    removeQuickPeekRing();
  }

  function showQuickPeekRing(x, y) {
    removeQuickPeekRing();
    if (!document.documentElement) return;
    const el = document.createElement("div");
    el.setAttribute("aria-hidden", "true");
    el.style.cssText =
      "position:fixed;left:" +
      Math.round(x - 11) +
      "px;top:" +
      Math.round(y - 11) +
      "px;width:22px;height:22px;border-radius:9999px;pointer-events:none;z-index:2147483647;" +
      "border:2px solid rgba(96,165,250,0.92);background:rgba(37,99,235,0.16);" +
      "box-shadow:0 2px 10px rgba(0,0,0,0.28);transform:scale(0.65);opacity:0;" +
      "transition:transform 240ms cubic-bezier(0.16,1,0.3,1),opacity 120ms ease-out;";
    document.documentElement.appendChild(el);
    quickPeekRingEl = el;
    requestAnimationFrame(() => {
      if (quickPeekRingEl === el) {
        el.style.transform = "scale(1.12)";
        el.style.opacity = "1";
      }
    });
  }

  document.addEventListener("pointerdown", (e) => {
    cancelQuickPeekHold();
    if (e.button !== 0 || e.isPrimary === false) return;
    if (e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
    if (isEditableTarget(e.target)) return;
    const href = findLinkHref(e);
    if (!href) return;
    const startX = e.clientX;
    const startY = e.clientY;
    quickPeekHoldOrigin = { x: startX, y: startY, href };
    quickPeekRingTimer = setTimeout(() => {
      quickPeekRingTimer = null;
      if (quickPeekHoldOrigin) {
        showQuickPeekRing(quickPeekHoldOrigin.x, quickPeekHoldOrigin.y);
      }
    }, 150);
    quickPeekHoldTimer = setTimeout(() => {
      const targetHref = quickPeekHoldOrigin ? quickPeekHoldOrigin.href : null;
      cancelQuickPeekHold();
      if (!targetHref) return;
      quickPeekSuppressClickUntil = Date.now() + 750;
      post({ cmd: "quick_peek_link", url: targetHref });
    }, 420);
  }, true);

  document.addEventListener("pointermove", (e) => {
    if (!quickPeekHoldOrigin) return;
    const dx = e.clientX - quickPeekHoldOrigin.x;
    const dy = e.clientY - quickPeekHoldOrigin.y;
    if (dx * dx + dy * dy > 49) {
      cancelQuickPeekHold();
    }
  }, true);

  document.addEventListener("pointerup", cancelQuickPeekHold, true);
  document.addEventListener("pointercancel", cancelQuickPeekHold, true);
  document.addEventListener("dragstart", cancelQuickPeekHold, true);
  document.addEventListener("contextmenu", cancelQuickPeekHold, true);
  window.addEventListener("wheel", cancelQuickPeekHold, { capture: true, passive: true });
  window.addEventListener("keydown", cancelQuickPeekHold, true);
  window.addEventListener("blur", cancelQuickPeekHold, true);

  // Prevent autoscroll on middle-click over links so auxclick opens a tab cleanly like Chrome
  document.addEventListener("mousedown", (e) => {
    if (e.button === 1 && findLinkHref(e)) {
      e.preventDefault();
    }
  }, true);

  // Chrome click modifiers + Quick Peek (Alt+clic) on links:
  // Alt+click -> Quick Peek ephemeral modal overlay (0 tab created)
  // Ctrl+click -> background tab (Deferred)
  // Ctrl+Shift+click -> foreground tab
  // Shift+click -> new window
  document.addEventListener("click", (e) => {
    if (Date.now() < quickPeekSuppressClickUntil) {
      quickPeekSuppressClickUntil = 0;
      e.preventDefault();
      e.stopImmediatePropagation();
      return;
    }
    if (e.button !== 0) return;
    const hasCtrl = !!(e.ctrlKey || e.metaKey);
    const hasShift = !!e.shiftKey;
    const hasAlt = !!e.altKey;
    if (hasAlt && !hasCtrl && !hasShift) {
      const href = findLinkHref(e);
      if (href && post({ cmd: "quick_peek_link", url: href })) {
        e.preventDefault();
        e.stopImmediatePropagation();
      }
      return;
    }
    if (hasAlt) return;
    if (!hasCtrl && !hasShift) return;
    const href = findLinkHref(e);
    if (!href) return;
    const disposition = hasCtrl
      ? (hasShift ? "foreground_tab" : "background_tab")
      : "new_window";
    if (post({ cmd: "open_link", url: href, disposition })) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  }, true);

  // Middle-click -> background tab (Deferred); Shift+Middle-click -> foreground tab
  document.addEventListener("auxclick", (e) => {
    if (e.button !== 1) return;
    const href = findLinkHref(e);
    if (!href) return;
    const disposition = e.shiftKey ? "foreground_tab" : "background_tab";
    if (post({ cmd: "open_link", url: href, disposition })) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  }, true);

  // Notify host when user interacts with or focuses this tab (activates pane in Split View)
  let lastFocusPing = 0;
  function pingFocus() {
    const now = Date.now();
    if (now - lastFocusPing < 80) return;
    lastFocusPing = now;
    post({ cmd: "focus_tab" });
  }
  document.addEventListener("pointerdown", pingFocus, true);
  window.addEventListener("focus", pingFocus, true);

  // Hardware mouse Back / Forward side buttons (XButton1 / XButton2)
  window.addEventListener("mouseup", (e) => {
    if (e.button === 3) {
      e.preventDefault();
      post({ cmd: "shortcut", action: "back" });
    } else if (e.button === 4) {
      e.preventDefault();
      post({ cmd: "shortcut", action: "forward" });
    }
  }, true);

  // Non-Windows fallback (on Windows, native WebView2 AcceleratorKeyPressed handles customizable browser shortcuts)
  if (!/Windows/i.test(navigator.userAgent || "")) {
    window.addEventListener("keydown", (e) => {
      if (e.defaultPrevented) return;
      if (e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) {
        const k = (e.key || "").toLowerCase();
        if (k === "k") {
          e.preventDefault();
          post({ cmd: "shortcut", action: "command_palette" });
        } else if (k === "e") {
          e.preventDefault();
          post({ cmd: "shortcut", action: "focus_omnibox_search" });
        }
      }
    }, false);
    window.addEventListener("keydown", (e) => {
      if (e.ctrlKey && e.altKey) return;
      if (e.key === "Escape" && e.shiftKey && !e.ctrlKey && !e.altKey) { e.preventDefault(); post({ cmd: "shortcut", action: "open_task_manager" }); return; }
      if (e.key === "Escape") { post({ cmd: "shortcut", action: "escape" }); return; }
      if (e.key === "F11" && !e.ctrlKey && !e.altKey && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "toggle_fullscreen" }); return; }
      if (e.key === "F12" && !e.ctrlKey && !e.altKey && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "open_devtools" }); return; }
      if (e.key === "F3" && !e.ctrlKey && !e.altKey) { e.preventDefault(); post({ cmd: "shortcut", action: e.shiftKey ? "find_previous" : "find_next" }); return; }
      if (e.key === "F5") { e.preventDefault(); post({ cmd: "shortcut", action: (e.ctrlKey || e.shiftKey) ? "hard_reload" : "reload" }); return; }
      if (e.key === "F6" && !e.ctrlKey && !e.altKey && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "focus_omnibox" }); return; }
      if (e.ctrlKey && e.shiftKey && !e.altKey) {
        const k = (e.key || "").toLowerCase();
        if (k === "n") { e.preventDefault(); post({ cmd: "shortcut", action: "new_private_window" }); return; }
        if (k === "w") { e.preventDefault(); post({ cmd: "shortcut", action: "close_window" }); return; }
        if (k === "t") { e.preventDefault(); post({ cmd: "shortcut", action: "reopen_closed_tab" }); return; }
        if (k === "a") { e.preventDefault(); post({ cmd: "shortcut", action: "tab_search" }); return; }
        if (k === "g") { e.preventDefault(); post({ cmd: "shortcut", action: "find_previous" }); return; }
        if (k === "p") { e.preventDefault(); post({ cmd: "shortcut", action: "command_palette_commands" }); return; }
        if (k === "r") { e.preventDefault(); post({ cmd: "shortcut", action: "hard_reload" }); return; }
        if (k === "s") { e.preventDefault(); post({ cmd: "shortcut", action: "toggle_split_view" }); return; }
        if (k === "e") { e.preventDefault(); post({ cmd: "shortcut", action: "swap_split_panes" }); return; }
        if (k === "x") { e.preventDefault(); post({ cmd: "shortcut", action: "open_screenshot" }); return; }
        if (k === "i") { e.preventDefault(); post({ cmd: "shortcut", action: "open_devtools" }); return; }
        if (k === "j") { e.preventDefault(); post({ cmd: "shortcut", action: "open_devtools_console" }); return; }
        if (k === "c") { e.preventDefault(); post({ cmd: "shortcut", action: "open_devtools_picker" }); return; }
        if (k === "y") { e.preventDefault(); post({ cmd: "shortcut", action: "ext_open_popup" }); return; }
        if (k === "l") { e.preventDefault(); post({ cmd: "shortcut", action: "ext_autofill_login" }); return; }
        if (k === "o") { e.preventDefault(); post({ cmd: "shortcut", action: "open_bookmarks" }); return; }
        if (k === "b") { e.preventDefault(); post({ cmd: "shortcut", action: "toggle_bookmarks_bar" }); return; }
        if (e.key === "Delete") { e.preventDefault(); post({ cmd: "shortcut", action: "open_clear_browsing_data" }); return; }
        if (e.key === "PageUp") { e.preventDefault(); post({ cmd: "shortcut", action: "move_tab_prev" }); return; }
        if (e.key === "PageDown") { e.preventDefault(); post({ cmd: "shortcut", action: "move_tab_next" }); return; }
      }
      if (e.ctrlKey && !e.altKey) {
        const k = (e.key || "").toLowerCase();
        if (k === "n" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "new_window" }); return; }
        if (k === "t" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "new_tab" }); return; }
        if ((k === "w" || e.key === "F4") && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "close_tab" }); return; }
        if (k === "f" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "find_in_page" }); return; }
        if (k === "g" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "find_next" }); return; }
        if (k === "l" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "focus_omnibox" }); return; }
        if (k === "r" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "reload" }); return; }
        if (k === "b" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "toggle_sidebar" }); return; }
        if (k === "d" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "bookmark_current" }); return; }
        if (k === "h" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "open_history" }); return; }
        if (k === "j" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "open_downloads" }); return; }
        if (k === "m" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "toggle_mute_tab" }); return; }
        if (k === "p" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "print_page" }); return; }
        if (k === "u" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "view_source" }); return; }
        if (e.key === "+" || e.key === "=" || e.code === "NumpadAdd") { e.preventDefault(); post({ cmd: "shortcut", action: "zoom_in" }); return; }
        if (e.key === "-" || e.key === "_" || e.code === "NumpadSubtract") { e.preventDefault(); post({ cmd: "shortcut", action: "zoom_out" }); return; }
        if (e.key === "0" || e.code === "Digit0" || e.code === "Numpad0") { e.preventDefault(); post({ cmd: "shortcut", action: "zoom_reset" }); return; }
        if (e.key === "," && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "open_settings" }); return; }
        if (e.key === "Tab") { e.preventDefault(); post({ cmd: "shortcut", action: e.shiftKey ? "prev_tab" : "next_tab" }); return; }
        if (e.key === "PageDown" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "next_tab" }); return; }
        if (e.key === "PageUp" && !e.shiftKey) { e.preventDefault(); post({ cmd: "shortcut", action: "prev_tab" }); return; }
        const dm = /^(?:Digit|Numpad)([1-9])$/.exec(e.code || "");
        const digit = dm ? dm[1] : (k >= "1" && k <= "9" ? k : null);
        if (digit && !e.shiftKey) {
          e.preventDefault();
          post({ cmd: "shortcut", action: digit === "9" ? "tab_last" : `tab_${digit}` });
          return;
        }
      }
      if (e.altKey && !e.ctrlKey && !e.shiftKey) {
        if (e.key === "ArrowLeft") { e.preventDefault(); post({ cmd: "shortcut", action: "back" }); return; }
        if (e.key === "ArrowRight") { e.preventDefault(); post({ cmd: "shortcut", action: "forward" }); return; }
        if (e.key === "Home") { e.preventDefault(); post({ cmd: "shortcut", action: "go_home" }); return; }
        if ((e.key || "").toLowerCase() === "d") { e.preventDefault(); post({ cmd: "shortcut", action: "focus_omnibox" }); return; }
        if ((e.key || "").toLowerCase() === "p") { e.preventDefault(); post({ cmd: "shortcut", action: "toggle_pip" }); return; }
      }
      if (e.altKey && e.shiftKey && !e.ctrlKey) {
        if ((e.key || "").toLowerCase() === "m") { e.preventDefault(); post({ cmd: "shortcut", action: "toggle_media_hub" }); return; }
      }
    }, true);
  }

  // Native in-page Chrome Web Store integration:
  // Replaces Google's disabled "Add to Chrome" / "Ajouter à Google Chrome" button with a
  // live "Ajouter à Chromanion" / "Supprimer de Chromanion" CTA and syncs SPA navigations.
  const isCwsHost =
    window === window.top &&
    (location.hostname === "chromewebstore.google.com" ||
      (location.hostname === "chrome.google.com" && location.pathname.startsWith("/webstore")));

  if (isCwsHost) {
    const storeState = {
      installedIds: new Set(),
      installingIds: new Set(),
      errors: {},
      isPrivate: false,
      synced: false,
    };

    const INSTALL_BTN_RE =
      /^(?:ajouter\s+[àa]\s+(?:google\s+)?chrome|supprimer\s+de\s+(?:google\s+)?chrome|add\s+to\s+(?:google\s+)?chrome|remove\s+from\s+(?:google\s+)?chrome|a[ñn]adir\s+a\s+(?:google\s+)?chrome|eliminar\s+de\s+(?:google\s+)?chrome|zu\s+chrome\s+hinzuf[üu]gen|aus\s+chrome\s+entfernen|hinzuf[üu]gen|aggiungi\s+a\s+(?:google\s+)?chrome|rimuovi\s+da\s+(?:google\s+)?chrome|adicionar\s+ao\s+(?:google\s+)?chrome|remover\s+do\s+(?:google\s+)?chrome|toevoegen\s+aan\s+chrome|dodaj\s+do\s+chrome|добавить\s+в\s+chrome|chrome\s*に追加|chrome에\s*추가)$/i;

    const SWITCH_BANNER_RE =
      /(?:passez\s+[àa]\s+(?:google\s+)?chrome|switch\s+to\s+(?:google\s+)?chrome|t[ée]l[ée]charger\s+(?:google\s+)?chrome|download\s+(?:google\s+)?chrome|pour\s+installer\s+des\s+extensions|to\s+install\s+extensions|use\s+chrome\s+to\s+install)/i;

    function normText(str) {
      return (str || "").replace(/\s+/g, " ").trim();
    }

    function getListingIdFromUrl(href) {
      try {
        const u = new URL(href || location.href);
        const path = u.pathname || "";
        if (!/\/detail\//i.test(path)) return null;
        const segs = path.split("/").filter(Boolean);
        for (let i = segs.length - 1; i >= 0; i--) {
          if (/^[a-p]{32}$/i.test(segs[i])) return segs[i].toLowerCase();
        }
      } catch (_) {}
      return null;
    }

    function isEnglishPage() {
      const lang = (document.documentElement && document.documentElement.lang || "").toLowerCase();
      return lang.startsWith("en");
    }

    function isDarkPage() {
      try {
        const bg = getComputedStyle(document.body || document.documentElement).backgroundColor || "";
        const m = bg.match(/rgba?\(\s*(\d+)[,\s]+(\d+)[,\s]+(\d+)(?:[,\s/]+([\d.]+))?/i);
        if (m) {
          const alpha = m[4] !== undefined ? parseFloat(m[4]) : 1;
          if (alpha > 0.1) {
            const lum = 0.299 * (+m[1]) + 0.587 * (+m[2]) + 0.114 * (+m[3]);
            return lum < 128;
          }
        }
      } catch (_) {}
      return !!(window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches);
    }

    function ensureStoreStyles() {
      if (document.getElementById("chromanion-cws-style")) return;
      const root = document.head || document.documentElement;
      if (!root) return;
      const style = document.createElement("style");
      style.id = "chromanion-cws-style";
      const existingNonce = document.querySelector("style[nonce], script[nonce]");
      if (existingNonce && existingNonce.nonce) {
        style.setAttribute("nonce", existingNonce.nonce);
      }
      style.textContent = `
        .chromanion-cws-wrap {
          display: inline-flex;
          flex-direction: column;
          align-items: flex-start;
          gap: 6px;
          vertical-align: middle;
          --chr-btn-bg: #0b57d0;
          --chr-btn-bg-hover: #0a4ec0;
          --chr-btn-bg-active: #0842a0;
          --chr-btn-fg: #ffffff;
          --chr-btn-shadow: 0 1px 2px rgba(0, 0, 0, 0.18);
          --chr-btn-shadow-hover: 0 2px 6px rgba(11, 87, 208, 0.34);
          --chr-rm-bg: #eef3fc;
          --chr-rm-fg: #0b57d0;
          --chr-rm-border: #c2d7fa;
          --chr-rm-hover-bg: #fce8e6;
          --chr-rm-hover-fg: #b3261e;
          --chr-rm-hover-border: #f2b8b5;
          --chr-dis-bg: rgba(31, 31, 31, 0.10);
          --chr-dis-fg: rgba(31, 31, 31, 0.52);
          --chr-err-fg: #b3261e;
        }
        .chromanion-cws-wrap[data-chromanion-cws-dark="1"] {
          --chr-btn-bg: #a8c7fa;
          --chr-btn-bg-hover: #bad3fb;
          --chr-btn-bg-active: #93b8f6;
          --chr-btn-fg: #062e6f;
          --chr-btn-shadow: 0 1px 3px rgba(0, 0, 0, 0.36);
          --chr-btn-shadow-hover: 0 2px 8px rgba(168, 199, 250, 0.28);
          --chr-rm-bg: rgba(168, 199, 250, 0.12);
          --chr-rm-fg: #a8c7fa;
          --chr-rm-border: rgba(168, 199, 250, 0.34);
          --chr-rm-hover-bg: rgba(242, 184, 181, 0.16);
          --chr-rm-hover-fg: #f2b8b5;
          --chr-rm-hover-border: rgba(242, 184, 181, 0.45);
          --chr-dis-bg: rgba(227, 227, 227, 0.12);
          --chr-dis-fg: rgba(227, 227, 227, 0.55);
          --chr-err-fg: #f2b8b5;
        }
        .chromanion-cws-btn {
          appearance: none;
          border: 1px solid transparent;
          outline: none;
          display: inline-flex;
          align-items: center;
          justify-content: center;
          gap: 8px;
          min-height: 44px;
          padding: 0 22px;
          border-radius: 9999px;
          font-family: "Google Sans", "Segoe UI Variable Text", "Segoe UI", Roboto, Arial, sans-serif;
          font-size: 14px;
          font-weight: 500;
          letter-spacing: 0.01em;
          line-height: 1.2;
          white-space: nowrap;
          cursor: pointer;
          user-select: none;
          background: var(--chr-btn-bg);
          color: var(--chr-btn-fg);
          box-shadow: var(--chr-btn-shadow);
          transition: background-color 140ms ease, color 140ms ease, border-color 140ms ease, box-shadow 140ms ease, transform 100ms ease, opacity 140ms ease;
        }
        .chromanion-cws-btn:hover:not(:disabled) {
          background: var(--chr-btn-bg-hover);
          box-shadow: var(--chr-btn-shadow-hover);
        }
        .chromanion-cws-btn:active:not(:disabled) {
          background: var(--chr-btn-bg-active);
          transform: scale(0.985);
        }
        .chromanion-cws-btn:focus-visible {
          outline: 2px solid var(--chr-btn-bg);
          outline-offset: 2px;
        }
        .chromanion-cws-btn[data-state="installed"] {
          background: var(--chr-rm-bg);
          color: var(--chr-rm-fg);
          border-color: var(--chr-rm-border);
          box-shadow: none;
        }
        .chromanion-cws-btn[data-state="installed"]:hover:not(:disabled) {
          background: var(--chr-rm-hover-bg);
          color: var(--chr-rm-hover-fg);
          border-color: var(--chr-rm-hover-border);
          box-shadow: none;
        }
        .chromanion-cws-btn[data-state="installing"] {
          opacity: 0.86;
          cursor: progress;
        }
        .chromanion-cws-btn[data-state="private"],
        .chromanion-cws-btn:disabled:not([data-state="installing"]) {
          background: var(--chr-dis-bg);
          color: var(--chr-dis-fg);
          box-shadow: none;
          cursor: not-allowed;
        }
        .chromanion-cws-spinner {
          width: 15px;
          height: 15px;
          border-radius: 50%;
          border: 2px solid currentColor;
          border-right-color: transparent;
          display: inline-block;
          flex-shrink: 0;
          animation: chromanionCwsSpin 0.72s linear infinite;
        }
        @keyframes chromanionCwsSpin {
          to { transform: rotate(360deg); }
        }
        .chromanion-cws-icon {
          width: 16px;
          height: 16px;
          flex-shrink: 0;
          display: inline-block;
        }
        .chromanion-cws-error {
          font-family: "Segoe UI Variable Text", "Segoe UI", Roboto, Arial, sans-serif;
          font-size: 12px;
          line-height: 1.35;
          color: var(--chr-err-fg);
          max-width: 340px;
        }
      `;
      root.appendChild(style);
    }

    function createSvgIcon(paths, strokeWidth) {
      const ns = "http://www.w3.org/2000/svg";
      const svg = document.createElementNS(ns, "svg");
      svg.setAttribute("class", "chromanion-cws-icon");
      svg.setAttribute("viewBox", "0 0 24 24");
      svg.setAttribute("fill", "none");
      svg.setAttribute("stroke", "currentColor");
      svg.setAttribute("stroke-width", String(strokeWidth || 2));
      svg.setAttribute("stroke-linecap", "round");
      svg.setAttribute("stroke-linejoin", "round");
      svg.setAttribute("aria-hidden", "true");
      for (const spec of paths) {
        const el = document.createElementNS(ns, spec.tag);
        for (const [k, v] of Object.entries(spec.attrs)) {
          el.setAttribute(k, v);
        }
        svg.appendChild(el);
      }
      return svg;
    }

    function createIconNode(kind) {
      if (kind === "spinner") {
        const span = document.createElement("span");
        span.className = "chromanion-cws-spinner";
        span.setAttribute("aria-hidden", "true");
        return span;
      }
      if (kind === "remove") {
        return createSvgIcon([
          { tag: "polyline", attrs: { points: "3 6 5 6 21 6" } },
          { tag: "path", attrs: { d: "M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6" } },
          { tag: "path", attrs: { d: "M10 11v6" } },
          { tag: "path", attrs: { d: "M14 11v6" } },
        ], 2);
      }
      if (kind === "private") {
        return createSvgIcon([
          { tag: "path", attrs: { d: "M12 2 4 5v6c0 5.5 3.4 9.7 8 11 4.6-1.3 8-5.5 8-11V5l-8-3Z" } },
        ], 2);
      }
      return createSvgIcon([
        { tag: "path", attrs: { d: "M12 5v14" } },
        { tag: "path", attrs: { d: "M5 12h14" } },
      ], 2.2);
    }

    function hideSwitchBanner(el) {
      if (!el || el.nodeType !== 1) return;
      if (el.dataset.chromanionHiddenBanner === "1") return;
      const txt = normText(el.textContent);
      if (!txt || txt.length > 320) return;
      if (SWITCH_BANNER_RE.test(txt)) {
        el.dataset.chromanionHiddenBanner = "1";
        el.style.setProperty("display", "none", "important");
      }
    }

    function findNativeInstallButtons() {
      const scope = document.querySelector("main, [role='main']") || document.body;
      if (!scope) return [];
      const found = [];
      const buttons = scope.querySelectorAll("button:not([data-chromanion-store-btn])");
      for (const btn of buttons) {
        const text = normText(btn.textContent);
        const aria = normText(btn.getAttribute("aria-label"));
        const matchesText = INSTALL_BTN_RE.test(text) || INSTALL_BTN_RE.test(aria);
        const inActionSlot = !!(btn.closest(".OdjmDb, .kgmDH") && (btn.hasAttribute("aria-describedby") || /chrome/i.test(text)));
        if (matchesText || inActionSlot) {
          found.push(btn);
        }
      }
      return found;
    }

    function updateInjectedButton(wrap, extId) {
      const btn = wrap.querySelector("button[data-chromanion-store-btn]");
      const errEl = wrap.querySelector(".chromanion-cws-error");
      if (!btn) return;
      const en = isEnglishPage();
      const dark = isDarkPage();
      wrap.dataset.chromanionCwsDark = dark ? "1" : "0";
      btn.dataset.extId = extId;

      const isPrivate = !!storeState.isPrivate;
      const isInstalling = storeState.installingIds.has(extId);
      const isInstalled = storeState.installedIds.has(extId);
      const errMsg = storeState.errors && storeState.errors[extId];

      let nextState = "install";
      let label = en ? "Add to Chromanion" : "Ajouter à Chromanion";
      let icon = "add";
      let disabled = false;

      if (isPrivate) {
        nextState = "private";
        label = en ? "Unavailable in Private mode" : "Indisponible en mode privé";
        icon = "private";
        disabled = true;
      } else if (isInstalling) {
        nextState = "installing";
        label = en ? "Installing…" : "Installation…";
        icon = "spinner";
        disabled = true;
      } else if (isInstalled) {
        nextState = "installed";
        label = en ? "Remove from Chromanion" : "Supprimer de Chromanion";
        icon = "remove";
        disabled = false;
      }

      if (btn.dataset.state !== nextState || btn.dataset.label !== label || btn.disabled !== disabled) {
        btn.dataset.state = nextState;
        btn.dataset.label = label;
        btn.disabled = disabled;
        const labelSpan = document.createElement("span");
        labelSpan.textContent = label;
        btn.replaceChildren(createIconNode(icon), labelSpan);
        btn.title =
          nextState === "private"
            ? (en ? "Switch to a normal window to install extensions" : "Ouvrez une fenêtre normale pour installer des extensions")
            : label;
      }

      if (errEl) {
        if (errMsg && !isInstalling && !isInstalled) {
          errEl.textContent = errMsg;
          errEl.style.display = "block";
        } else {
          errEl.textContent = "";
          errEl.style.display = "none";
        }
      }
    }

    function enhanceStorePage() {
      if (!document.body) return;
      ensureStoreStyles();

      // Hide Google's "Switch to Chrome to install extensions" notices cleanly
      document.querySelectorAll(".gSrP5d, [role='alert'], [role='status']").forEach(hideSwitchBanner);

      const extId = getListingIdFromUrl(location.href);
      if (!extId) {
        document.querySelectorAll("[data-chromanion-store-wrap]").forEach((el) => el.remove());
        return;
      }

      const nativeBtns = findNativeInstallButtons();
      document.querySelectorAll("[data-chromanion-store-wrap='1']").forEach((wrap) => {
        const prev = wrap.previousElementSibling;
        if (!prev || prev.dataset.chromanionOrig !== "1") {
          wrap.remove();
        }
      });
      for (const origBtn of nativeBtns) {
        const descIds = (origBtn.getAttribute("aria-describedby") || "").split(/\s+/).filter(Boolean);
        for (const id of descIds) {
          hideSwitchBanner(document.getElementById(id));
        }
        origBtn.style.setProperty("display", "none", "important");
        origBtn.dataset.chromanionOrig = "1";

        const parent = origBtn.parentElement;
        if (!parent) continue;
        let wrap = parent.querySelector(":scope > [data-chromanion-store-wrap='1']");
        if (!wrap) {
          wrap = document.createElement("div");
          wrap.className = "chromanion-cws-wrap";
          wrap.setAttribute("data-chromanion-store-wrap", "1");

          const btn = document.createElement("button");
          btn.type = "button";
          btn.className = "chromanion-cws-btn";
          btn.setAttribute("data-chromanion-store-btn", "1");
          btn.addEventListener("click", (e) => {
            e.preventDefault();
            e.stopPropagation();
            const currentId = btn.dataset.extId || getListingIdFromUrl(location.href);
            if (!currentId || storeState.isPrivate) return;
            if (storeState.installingIds.has(currentId)) return;
            if (storeState.installedIds.has(currentId)) {
              post({ cmd: "store_remove", ext_id: currentId });
            } else {
              storeState.installingIds.add(currentId);
              if (storeState.errors) delete storeState.errors[currentId];
              updateAllInjectedButtons(currentId);
              post({ cmd: "store_install", ext_id: currentId });
            }
          });

          const errEl = document.createElement("div");
          errEl.className = "chromanion-cws-error";
          errEl.style.display = "none";

          wrap.appendChild(btn);
          wrap.appendChild(errEl);
          origBtn.insertAdjacentElement("afterend", wrap);
        }
        updateInjectedButton(wrap, extId);
      }
    }

    function updateAllInjectedButtons(extId) {
      if (!extId) return;
      document.querySelectorAll("[data-chromanion-store-wrap='1']").forEach((wrap) => {
        updateInjectedButton(wrap, extId);
      });
    }

    window.__chromanionStoreSync = function (payload) {
      if (!payload || typeof payload !== "object") return;
      storeState.installedIds = new Set(Array.isArray(payload.installedIds) ? payload.installedIds : []);
      storeState.installingIds = new Set(Array.isArray(payload.installingIds) ? payload.installingIds : []);
      storeState.errors = payload.errors && typeof payload.errors === "object" ? payload.errors : {};
      storeState.isPrivate = !!payload.isPrivate;
      storeState.synced = true;
      enhanceStorePage();
    };

    let lastHref = "";
    let enhanceTimer = null;
    function scheduleEnhance() {
      if (enhanceTimer) return;
      enhanceTimer = setTimeout(() => {
        enhanceTimer = null;
        enhanceStorePage();
      }, 40);
    }

    function notifyStoreUrl(force) {
      const href = location.href;
      if (!force && href === lastHref) return;
      lastHref = href;
      post({ cmd: "store_sync", url: href });
      scheduleEnhance();
    }

    const origPushState = history.pushState;
    if (typeof origPushState === "function") {
      history.pushState = function () {
        const res = origPushState.apply(this, arguments);
        notifyStoreUrl(false);
        return res;
      };
    }
    const origReplaceState = history.replaceState;
    if (typeof origReplaceState === "function") {
      history.replaceState = function () {
        const res = origReplaceState.apply(this, arguments);
        notifyStoreUrl(false);
        return res;
      };
    }
    let observerStarted = false;
    function startObserver() {
      if (observerStarted || !document.documentElement) return;
      observerStarted = true;
      const obs = new MutationObserver(() => {
        if (location.href !== lastHref) {
          notifyStoreUrl(false);
        } else {
          scheduleEnhance();
        }
      });
      obs.observe(document.documentElement, { childList: true, subtree: true });
    }

    window.addEventListener("popstate", () => notifyStoreUrl(false));
    window.addEventListener("DOMContentLoaded", () => {
      startObserver();
      notifyStoreUrl(true);
    });
    window.addEventListener("load", () => {
      startObserver();
      notifyStoreUrl(true);
    });
    if (window.matchMedia) {
      try {
        window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", scheduleEnhance);
      } catch (_) {}
    }
    if (document.readyState !== "loading") {
      startObserver();
      notifyStoreUrl(true);
    }
  }

  // Passive login form capture for Chromanion's optional save-password prompt
  // (Rust host ignores it when disabled, in InPrivate windows, or on excluded domains).
  if (/^https?:$/i.test(location.protocol || "")) {
    let lastCredSig = "";
    let lastCredAt = 0;

    function isVisibleInput(el) {
      if (!el || el.disabled || el.type === "hidden") return false;
      const st = window.getComputedStyle ? getComputedStyle(el) : null;
      if (st && (st.display === "none" || st.visibility === "hidden")) return false;
      const r = el.getBoundingClientRect ? el.getBoundingClientRect() : null;
      return !r || (r.width > 0 && r.height > 0);
    }

    function pickUsernameForPassword(root, pwInput) {
      const inputs = Array.from((root || document).querySelectorAll("input"));
      const candidates = [];
      for (const inp of inputs) {
        if (inp === pwInput) break;
        const t = (inp.type || "text").toLowerCase();
        if (!["text", "email", "tel", "search", "url"].includes(t)) continue;
        if (!isVisibleInput(inp)) continue;
        const val = (inp.value || "").trim();
        if (!val || val.length > 256) continue;
        const hint = `${inp.autocomplete || ""} ${inp.name || ""} ${inp.id || ""} ${inp.placeholder || ""}`.toLowerCase();
        let score = 1;
        if (hint.includes("username") || hint.includes("email") || t === "email") score += 4;
        if (hint.includes("user") || hint.includes("login") || hint.includes("ident") || hint.includes("account")) score += 2;
        if (hint.includes("search") || hint.includes("otp") || hint.includes("code") || hint.includes("captcha")) score -= 3;
        candidates.push({ val, score });
      }
      if (!candidates.length) return "";
      candidates.sort((a, b) => b.score - a.score);
      return candidates[0].val;
    }

    function captureLoginFromRoot(root) {
      const scope = root && root.querySelectorAll ? root : document;
      const pwInputs = Array.from(scope.querySelectorAll('input[type="password"]'))
        .filter(el => el && typeof el.value === "string" && el.value.length > 0 && isVisibleInput(el));
      if (!pwInputs.length) return;
      const pwEl = pwInputs[0];
      const password = pwEl.value;
      if (!password || password.length > 512) return;
      const username = pickUsernameForPassword(pwEl.form || scope, pwEl);
      const sig = `${location.origin}|${username}|${password.length}`;
      const now = Date.now();
      if (sig === lastCredSig && now - lastCredAt < 1500) return;
      lastCredSig = sig;
      lastCredAt = now;
      post({
        cmd: "password_submitted",
        url: location.href,
        title: document.title || "",
        username,
        password,
      });
    }

    document.addEventListener("submit", (e) => {
      try { captureLoginFromRoot(e.target); } catch (_) {}
    }, true);

    document.addEventListener("keydown", (e) => {
      if (e.key !== "Enter") return;
      const t = e.target;
      if (t && t.tagName === "INPUT" && (t.type || "").toLowerCase() === "password" && t.value) {
        try { captureLoginFromRoot(t.form || document); } catch (_) {}
      }
    }, true);
  }

  // Passive Global Media Controller & Picture-in-Picture (PiP) observer/controller.
  // Zero polling: reports state only when media events occur or when queried by the Media Hub popover.
  if (window === window.top) {
    const trackedMedia = new Set();
    const mediaSessionHandlers = Object.create(null);
    let lastPlayedEl = null;
    let lastReportedSig = "";
    let mediaReportTimer = null;

    try {
      if (typeof MediaSession !== "undefined" && MediaSession.prototype) {
        const origSetAction = MediaSession.prototype.setActionHandler;
        if (typeof origSetAction === "function") {
          MediaSession.prototype.setActionHandler = function (action, handler) {
            try {
              if (typeof action === "string") {
                if (typeof handler === "function") {
                  mediaSessionHandlers[action] = handler;
                } else {
                  delete mediaSessionHandlers[action];
                }
                scheduleMediaReport();
              }
            } catch (_) {}
            return origSetAction.apply(this, arguments);
          };
        }
        const metaDesc = Object.getOwnPropertyDescriptor(MediaSession.prototype, "metadata");
        if (metaDesc && typeof metaDesc.set === "function") {
          Object.defineProperty(MediaSession.prototype, "metadata", {
            configurable: true,
            enumerable: metaDesc.enumerable,
            get: metaDesc.get,
            set: function (val) {
              const r = metaDesc.set.call(this, val);
              scheduleMediaReport();
              return r;
            },
          });
        }
        const pbDesc = Object.getOwnPropertyDescriptor(MediaSession.prototype, "playbackState");
        if (pbDesc && typeof pbDesc.set === "function") {
          Object.defineProperty(MediaSession.prototype, "playbackState", {
            configurable: true,
            enumerable: pbDesc.enumerable,
            get: pbDesc.get,
            set: function (val) {
              const r = pbDesc.set.call(this, val);
              scheduleMediaReport();
              return r;
            },
          });
        }
      }
    } catch (_) {}

    function isMediaEl(node) {
      return !!(node && node.nodeType === 1 && (node.tagName === "VIDEO" || node.tagName === "AUDIO"));
    }

    function hasLoadedSource(el) {
      if (!el) return false;
      try {
        if (el.readyState >= 1) return true;
        if (el.currentSrc || el.src || el.srcObject) return true;
      } catch (_) {}
      return false;
    }

    function collectMediaElements() {
      const out = [];
      const seen = new Set();
      const add = (el) => {
        if (!isMediaEl(el) || seen.has(el)) return;
        if (!el.isConnected && el !== document.pictureInPictureElement) return;
        seen.add(el);
        out.push(el);
      };
      for (const el of Array.from(trackedMedia)) {
        if (!el || (!el.isConnected && el !== document.pictureInPictureElement)) {
          trackedMedia.delete(el);
        } else {
          add(el);
        }
      }
      try {
        document.querySelectorAll("video, audio").forEach(add);
      } catch (_) {}
      if (document.pictureInPictureElement) {
        add(document.pictureInPictureElement);
      }
      return out.filter(hasLoadedSource);
    }

    function videoScore(v) {
      try {
        const r = v.getBoundingClientRect ? v.getBoundingClientRect() : null;
        const area = r && r.width > 0 && r.height > 0 ? r.width * r.height : 0;
        const intrinsic = (v.videoWidth || 0) * (v.videoHeight || 0);
        return area > 0 ? area : intrinsic;
      } catch (_) {
        return 0;
      }
    }

    function pickPrimaryMedia(elements) {
      if (!elements.length) return null;
      const pipEl = document.pictureInPictureElement;
      if (pipEl && elements.includes(pipEl)) return pipEl;
      const playing = elements.filter((el) => !el.paused && !el.ended && el.readyState >= 1);
      if (playing.length > 0) {
        if (lastPlayedEl && playing.includes(lastPlayedEl)) return lastPlayedEl;
        const playingVideo = playing.find((el) => el.tagName === "VIDEO");
        return playingVideo || playing[0];
      }
      if (lastPlayedEl && elements.includes(lastPlayedEl)) return lastPlayedEl;
      const videos = elements.filter((el) => el.tagName === "VIDEO" && el.readyState >= 1);
      if (videos.length > 0) {
        videos.sort((a, b) => videoScore(b) - videoScore(a));
        return videos[0];
      }
      return elements[0];
    }

    function pickPrimaryVideo(elements) {
      const list = elements || collectMediaElements();
      const pipEl = document.pictureInPictureElement;
      if (pipEl && pipEl.tagName === "VIDEO") return pipEl;
      const videos = list.filter((el) => el.tagName === "VIDEO" && (el.readyState >= 1 || el.srcObject));
      if (!videos.length) return null;
      const playing = videos.filter((v) => !v.paused && !v.ended);
      if (playing.length > 0) {
        if (lastPlayedEl && playing.includes(lastPlayedEl)) return lastPlayedEl;
        playing.sort((a, b) => videoScore(b) - videoScore(a));
        return playing[0];
      }
      if (lastPlayedEl && lastPlayedEl.tagName === "VIDEO" && videos.includes(lastPlayedEl)) {
        return lastPlayedEl;
      }
      videos.sort((a, b) => videoScore(b) - videoScore(a));
      return videos[0];
    }

    function pickBestArtwork(meta, primaryVideo) {
      try {
        if (meta && Array.isArray(meta.artwork) && meta.artwork.length > 0) {
          let best = "";
          let bestArea = -1;
          for (const art of meta.artwork) {
            if (!art || typeof art.src !== "string" || !art.src.trim()) continue;
            let resolved = art.src.trim();
            if (!/^(https?:|data:image\/)/i.test(resolved)) {
              try { resolved = new URL(resolved, document.baseURI).href; } catch (_) {}
            }
            if (!/^(https?:|data:image\/)/i.test(resolved)) continue;
            let area = 0;
            const m = /^(\d+)x(\d+)$/i.exec(String(art.sizes || "").trim());
            if (m) area = Number(m[1]) * Number(m[2]);
            if (!best || area > bestArea) {
              best = resolved;
              bestArea = area;
            }
          }
          if (best) return best;
        }
        if (primaryVideo && typeof primaryVideo.poster === "string" && primaryVideo.poster.trim()) {
          const resolved = new URL(primaryVideo.poster.trim(), document.baseURI).href;
          if (/^(https?:|data:image\/)/i.test(resolved)) return resolved;
        }
      } catch (_) {}
      return "";
    }

    function buildMediaSnapshot() {
      const elements = collectMediaElements();
      const primary = pickPrimaryMedia(elements);
      const primaryVideo = pickPrimaryVideo(elements);
      const ms = navigator.mediaSession || null;
      const meta = (ms && ms.metadata) || null;
      const pipEl = document.pictureInPictureElement || null;

      const anyPlayingEl = elements.some((el) => !el.paused && !el.ended && el.readyState >= 1);
      const msPlaying = !!(ms && ms.playbackState === "playing");
      const isPlaying = anyPlayingEl || msPlaying;
      const hasVideo = !!primaryVideo || !!pipEl;
      const canPip = !!document.pictureInPictureEnabled && (hasVideo || !!pipEl);
      const inPip = !!pipEl;
      const hasMedia =
        elements.length > 0 ||
        inPip ||
        isPlaying ||
        !!(meta && (meta.title || meta.artist));

      let currentTime = 0;
      let duration = 0;
      let isLive = false;
      let canSeek = false;
      if (primary) {
        try {
          const d = Number(primary.duration);
          const ct = Number(primary.currentTime);
          if (Number.isFinite(ct) && ct >= 0) currentTime = ct;
          if (d === Infinity) {
            isLive = true;
          } else if (Number.isFinite(d) && d > 0) {
            duration = d;
            canSeek = true;
          }
        } catch (_) {}
      }

      const title = (meta && typeof meta.title === "string" && meta.title.trim())
        ? meta.title.trim()
        : (document.title || "");
      const artist = (meta && typeof meta.artist === "string" && meta.artist.trim())
        ? meta.artist.trim()
        : "";
      const album = (meta && typeof meta.album === "string" && meta.album.trim())
        ? meta.album.trim()
        : "";
      const artworkUrl = pickBestArtwork(meta, primaryVideo);

      return {
        cmd: "media_state",
        has_media: hasMedia,
        has_video: hasVideo,
        is_playing: isPlaying,
        in_pip: inPip,
        can_pip: canPip,
        title,
        artist,
        album,
        artwork_url: artworkUrl,
        current_time: currentTime,
        duration,
        is_live: isLive,
        can_seek: canSeek,
        can_prev: typeof mediaSessionHandlers.previoustrack === "function",
        can_next: typeof mediaSessionHandlers.nexttrack === "function",
      };
    }

    function reportMediaState(force) {
      const snap = buildMediaSnapshot();
      const sig = `${snap.has_media}|${snap.has_video}|${snap.is_playing}|${snap.in_pip}|${snap.can_pip}|${snap.title}|${snap.artist}|${snap.artwork_url}|${Math.floor(snap.current_time)}|${Math.floor(snap.duration)}|${snap.is_live}|${snap.can_prev}|${snap.can_next}`;
      if (!force && sig === lastReportedSig) return;
      if (!force && !snap.has_media && !lastReportedSig) return;
      lastReportedSig = sig;
      post(snap);
    }

    function scheduleMediaReport() {
      if (mediaReportTimer) return;
      mediaReportTimer = setTimeout(() => {
        mediaReportTimer = null;
        reportMediaState(false);
      }, 140);
    }

    const onMediaEvent = (e) => {
      const t = e.target;
      if (!isMediaEl(t)) return;
      trackedMedia.add(t);
      if (e.type === "play" || e.type === "playing") {
        lastPlayedEl = t;
      }
      if (e.type === "enterpictureinpicture" || e.type === "leavepictureinpicture") {
        reportMediaState(true);
      } else {
        scheduleMediaReport();
      }
    };

    [
      "play",
      "playing",
      "pause",
      "ended",
      "emptied",
      "loadedmetadata",
      "durationchange",
      "enterpictureinpicture",
      "leavepictureinpicture",
    ].forEach((evtName) => {
      document.addEventListener(evtName, onMediaEvent, true);
    });

    window.__chromanionQueryMediaState = function () {
      reportMediaState(true);
    };

    window.__chromanionMediaControl = async function (action, value) {
      try {
        const elements = collectMediaElements();
        const primary = pickPrimaryMedia(elements);
        const primaryVideo = pickPrimaryVideo(elements);
        const playingEls = elements.filter((el) => !el.paused && !el.ended && el.readyState >= 1);
        const ms = navigator.mediaSession || null;
        const currentlyPlaying = playingEls.length > 0 || !!(ms && ms.playbackState === "playing");

        if (action === "pause" || (action === "toggle_play" && currentlyPlaying)) {
          let handled = false;
          if (playingEls.length > 0) {
            for (const el of playingEls) {
              try { el.pause(); handled = true; } catch (_) {}
            }
          }
          if (!handled && typeof mediaSessionHandlers.pause === "function") {
            mediaSessionHandlers.pause({ action: "pause" });
            handled = true;
          }
          reportMediaState(true);
          return {
            ok: handled,
            in_pip: !!document.pictureInPictureElement,
            is_playing: false,
            error: handled ? "" : "Aucun média actif à mettre en pause.",
          };
        }

        if (action === "play" || (action === "toggle_play" && !currentlyPlaying)) {
          let handled = false;
          if (primary) {
            try {
              await primary.play();
              lastPlayedEl = primary;
              handled = true;
            } catch (_) {}
          }
          if (!handled && typeof mediaSessionHandlers.play === "function") {
            try {
              mediaSessionHandlers.play({ action: "play" });
              handled = true;
            } catch (_) {}
          }
          reportMediaState(true);
          const nowPlaying = collectMediaElements().some((el) => !el.paused && !el.ended && el.readyState >= 1)
            || !!(ms && ms.playbackState === "playing");
          return {
            ok: handled || nowPlaying,
            in_pip: !!document.pictureInPictureElement,
            is_playing: nowPlaying,
            error: (handled || nowPlaying) ? "" : "Impossible de reprendre la lecture sur cet onglet.",
          };
        }

        if (action === "prev") {
          if (typeof mediaSessionHandlers.previoustrack === "function") {
            mediaSessionHandlers.previoustrack({ action: "previoustrack" });
            reportMediaState(true);
            return { ok: true, in_pip: !!document.pictureInPictureElement, is_playing: currentlyPlaying };
          }
          if (primary && Number.isFinite(primary.duration) && primary.duration > 0) {
            primary.currentTime = Math.max(0, (primary.currentTime || 0) - 10);
            reportMediaState(true);
            return { ok: true, in_pip: !!document.pictureInPictureElement, is_playing: currentlyPlaying };
          }
          return { ok: false, error: "Aucune piste précédente disponible." };
        }

        if (action === "next") {
          if (typeof mediaSessionHandlers.nexttrack === "function") {
            mediaSessionHandlers.nexttrack({ action: "nexttrack" });
            reportMediaState(true);
            return { ok: true, in_pip: !!document.pictureInPictureElement, is_playing: currentlyPlaying };
          }
          if (primary && Number.isFinite(primary.duration) && primary.duration > 0) {
            primary.currentTime = Math.min(primary.duration, (primary.currentTime || 0) + 10);
            reportMediaState(true);
            return { ok: true, in_pip: !!document.pictureInPictureElement, is_playing: currentlyPlaying };
          }
          return { ok: false, error: "Aucune piste suivante disponible." };
        }

        if (action === "seek_back" || action === "seek_forward" || action === "seek_to") {
          const delta = Number(value) || 10;
          if (primary && Number.isFinite(primary.duration) && primary.duration > 0) {
            const cur = Number(primary.currentTime) || 0;
            const target = action === "seek_to"
              ? Math.max(0, Math.min(primary.duration, Number(value) || 0))
              : action === "seek_back"
                ? Math.max(0, cur - delta)
                : Math.min(primary.duration, cur + delta);
            primary.currentTime = target;
            reportMediaState(true);
            return { ok: true, in_pip: !!document.pictureInPictureElement, is_playing: !primary.paused };
          }
          if (action === "seek_to" && typeof mediaSessionHandlers.seekto === "function") {
            mediaSessionHandlers.seekto({ action: "seekto", seekTime: Math.max(0, Number(value) || 0) });
            reportMediaState(true);
            return { ok: true, in_pip: !!document.pictureInPictureElement, is_playing: currentlyPlaying };
          }
          return { ok: false, error: "Impossible de déplacer la tête de lecture." };
        }

        if (action === "exit_pip" || (action === "toggle_pip" && document.pictureInPictureElement)) {
          if (document.pictureInPictureElement && typeof document.exitPictureInPicture === "function") {
            await document.exitPictureInPicture();
          }
          reportMediaState(true);
          return { ok: true, in_pip: !!document.pictureInPictureElement, is_playing: currentlyPlaying };
        }

        if (action === "enter_pip" || action === "toggle_pip") {
          if (!document.pictureInPictureEnabled) {
            return { ok: false, in_pip: false, error: "Picture-in-Picture n'est pas activé sur cette page." };
          }
          const video = primaryVideo;
          if (!video || typeof video.requestPictureInPicture !== "function") {
            return { ok: false, in_pip: false, error: "Aucune vidéo prête pour le mode Picture-in-Picture." };
          }
          try {
            video.disablePictureInPicture = false;
            video.removeAttribute("disablepictureinpicture");
          } catch (_) {}
          if (video.readyState === 0) {
            try { await video.play(); } catch (_) {}
          }
          await video.requestPictureInPicture();
          lastPlayedEl = video;
          reportMediaState(true);
          return {
            ok: true,
            in_pip: !!document.pictureInPictureElement,
            is_playing: !video.paused && !video.ended,
          };
        }

        return { ok: false, error: "Action média inconnue." };
      } catch (err) {
        reportMediaState(true);
        return {
          ok: false,
          in_pip: !!document.pictureInPictureElement,
          error: (err && err.message) ? String(err.message) : "Impossible d'exécuter l'action média.",
        };
      }
    };
  }
})();
