  /* ================= QUICK PEEK (APERÇU ÉCLAIR) ================= */
  let quickPeekState = null;
  let quickPeekCopyTimer = null;

  function renderQuickPeek(payload) {
    const backdrop = document.getElementById("quick-peek-backdrop");
    const card = document.getElementById("quick-peek-card");
    const bgLayer = document.getElementById("quick-peek-bg-layer");
    const bgShot = document.getElementById("quick-peek-bg-shot");
    if (!backdrop || !card) return;

    if (!payload || !payload.open) {
      quickPeekState = null;
      backdrop.classList.remove("open");
      backdrop.setAttribute("aria-hidden", "true");
      if (bgLayer) bgLayer.classList.remove("has-shot");
      if (bgShot) bgShot.removeAttribute("src");
      return;
    }

    quickPeekState = payload;
    backdrop.classList.add("open");
    backdrop.setAttribute("aria-hidden", "false");

    const l = payload.layout;
    if (l) {
      card.style.left = `${l.card_x}px`;
      card.style.top = `${l.card_y}px`;
      card.style.width = `${l.card_w}px`;
      card.style.height = `${l.card_h}px`;
    }

    if (bgLayer && bgShot) {
      const vp = payload.viewport;
      if (payload.backdrop_preview_url && vp && vp.w > 1 && vp.h > 1) {
        bgLayer.style.left = `${vp.x}px`;
        bgLayer.style.top = `${vp.y}px`;
        bgLayer.style.width = `${vp.w}px`;
        bgLayer.style.height = `${vp.h}px`;
        if (bgShot.getAttribute("src") !== payload.backdrop_preview_url) {
          bgShot.setAttribute("src", payload.backdrop_preview_url);
        }
        bgLayer.classList.add("has-shot");
      } else {
        bgLayer.classList.remove("has-shot");
      }
    }

    const titleEl = document.getElementById("quick-peek-title");
    const urlEl = document.getElementById("quick-peek-url");
    const metaEl = document.getElementById("quick-peek-meta");
    const favEl = document.getElementById("quick-peek-favicon");
    const lockEl = document.getElementById("quick-peek-lock");
    const backBtn = document.getElementById("quick-peek-back");
    const fwdBtn = document.getElementById("quick-peek-forward");
    const progEl = document.getElementById("quick-peek-progress");

    if (titleEl) titleEl.textContent = payload.title || payload.host || "Aperçu Éclair";
    if (urlEl) {
      const shortUrl = (payload.url || "").replace(/^https?:\/\//i, "");
      urlEl.textContent = shortUrl || payload.host || "";
    }
    if (metaEl) metaEl.title = `${payload.url || ""}\nCliquer pour copier le lien`;

    if (favEl) {
      if (payload.favicon_key) {
        const src = `/favicon/${encodeURIComponent(payload.favicon_key)}`;
        const existingImg = favEl.querySelector("img");
        if (!existingImg || existingImg.getAttribute("src") !== src) {
          favEl.innerHTML = "";
          const img = document.createElement("img");
          img.src = src;
          img.alt = "";
          img.onerror = () => {
            favEl.innerHTML = iconSvg("globe", "icon-xs");
          };
          favEl.appendChild(img);
        }
      } else {
        favEl.innerHTML = iconSvg("globe", "icon-xs");
      }
    }

    if (lockEl) {
      lockEl.hidden = !payload.is_secure;
      lockEl.classList.toggle("secure", !!payload.is_secure);
    }

    if (backBtn) backBtn.disabled = !payload.can_go_back;
    if (fwdBtn) fwdBtn.disabled = !payload.can_go_forward;
    if (progEl) progEl.classList.toggle("loading", !!payload.loading);
  }

  window.__chromanionRenderQuickPeek = renderQuickPeek;

  function bindQuickPeekControls() {
    const scrim = document.getElementById("quick-peek-scrim");
    const backBtn = document.getElementById("quick-peek-back");
    const fwdBtn = document.getElementById("quick-peek-forward");
    const reloadBtn = document.getElementById("quick-peek-reload");
    const metaBtn = document.getElementById("quick-peek-meta");
    const splitBtn = document.getElementById("quick-peek-split");
    const tabBtn = document.getElementById("quick-peek-promote-tab");
    const closeBtn = document.getElementById("quick-peek-close");

    if (scrim) {
      scrim.addEventListener("mousedown", (e) => {
        if (e.button === 0 || e.button === 1 || e.button === 2) {
          e.preventDefault();
          send({ cmd: "close_quick_peek" });
        }
      });
    }
    if (backBtn) {
      backBtn.addEventListener("click", () => send({ cmd: "quick_peek_back" }));
    }
    if (fwdBtn) {
      fwdBtn.addEventListener("click", () => send({ cmd: "quick_peek_forward" }));
    }
    if (reloadBtn) {
      reloadBtn.addEventListener("click", () => send({ cmd: "quick_peek_reload" }));
    }
    if (metaBtn) {
      metaBtn.addEventListener("click", () => {
        if (!quickPeekState || !quickPeekState.url) return;
        const url = quickPeekState.url;
        if (navigator.clipboard && navigator.clipboard.writeText) {
          navigator.clipboard.writeText(url).catch(() => {});
        }
        const badge = document.getElementById("quick-peek-copied");
        if (badge) {
          badge.classList.add("show");
          clearTimeout(quickPeekCopyTimer);
          quickPeekCopyTimer = setTimeout(() => badge.classList.remove("show"), 1300);
        }
      });
    }
    if (splitBtn) {
      splitBtn.addEventListener("click", () => send({ cmd: "promote_quick_peek_to_split" }));
    }
    if (tabBtn) {
      tabBtn.addEventListener("mousedown", (e) => {
        if (e.button === 1) e.preventDefault();
      });
      tabBtn.addEventListener("click", (e) => {
        const background = !!(e.ctrlKey || e.metaKey);
        send({ cmd: "promote_quick_peek_to_tab", background });
      });
      tabBtn.addEventListener("auxclick", (e) => {
        if (e.button === 1) {
          e.preventDefault();
          send({ cmd: "promote_quick_peek_to_tab", background: true });
        }
      });
    }
    if (closeBtn) {
      closeBtn.addEventListener("click", () => send({ cmd: "close_quick_peek" }));
    }

    // Alt+clic on internal web links (New Tab tiles, Bookmarks, History) also opens Quick Peek!
    document.addEventListener("click", (e) => {
      if (e.button !== 0 || !e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
      const linkEl = e.target && e.target.closest ? e.target.closest("a[href], [data-url]") : null;
      if (!linkEl) return;
      const rawUrl = (linkEl.getAttribute("href") || linkEl.dataset.url || "").trim();
      if (!/^https?:\/\//i.test(rawUrl)) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      send({ cmd: "open_quick_peek", url: rawUrl });
    }, true);
  }

  bindQuickPeekControls();
