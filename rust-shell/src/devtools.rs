use serde_json::Value;
use std::net::TcpListener;
use wry::WebView;

/// Target panel inside the docked Chromium DevTools frontend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevToolsPanel {
    Elements,
    Console,
    Sources,
    Network,
    Performance,
    Memory,
    Application,
    Security,
    Lighthouse,
}

impl DevToolsPanel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Elements => "elements",
            Self::Console => "console",
            Self::Sources => "sources",
            Self::Network => "network",
            Self::Performance => "timeline",
            Self::Memory => "heap-profiler",
            Self::Application => "resources",
            Self::Security => "security",
            Self::Lighthouse => "lighthouse",
        }
    }

    pub fn from_str_opt(raw: Option<&str>) -> Self {
        match raw.unwrap_or("elements").trim().to_ascii_lowercase().as_str() {
            "console" => Self::Console,
            "sources" => Self::Sources,
            "network" => Self::Network,
            "timeline" | "performance" => Self::Performance,
            "heap-profiler" | "memory" => Self::Memory,
            "resources" | "application" => Self::Application,
            "security" => Self::Security,
            "lighthouse" => Self::Lighthouse,
            _ => Self::Elements,
        }
    }
}

/// Requested action when opening or focusing the docked DevTools inspector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevToolsOpenIntent {
    /// F12 / Ctrl+Shift+I: toggle docked DevTools for the active tab.
    Toggle,
    /// Open (or focus) a specific DevTools panel (e.g. Ctrl+Shift+J -> Console).
    Panel(DevToolsPanel),
    /// Ctrl+Shift+C: open Elements and activate the live DOM element picker.
    ElementPicker,
    /// Right-click -> Inspecter: open Elements and reveal the element at `(phys_x, phys_y)`.
    InspectPoint { phys_x: i32, phys_y: i32 },
}

/// Picks a loopback TCP port on `127.0.0.1` for WebView2's local CDP endpoint.
/// Prefers a deterministic port range (`19222..=19280`) so DevTools' `http://127.0.0.1:<port>`
/// origin stays stable across restarts (preserving DevTools preferences, console history,
/// and custom tab order in `localStorage`), falling back to an OS ephemeral port if needed.
/// Can be overridden via `CHROMANION_SHELL_CDP_PORT` (or disabled with `off`/`none`).
pub fn allocate_cdp_port() -> Option<u16> {
    if let Ok(raw) = std::env::var("CHROMANION_SHELL_CDP_PORT") {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("off") || trimmed.eq_ignore_ascii_case("none") {
            return None;
        }
        if let Ok(port) = trimmed.parse::<u16>() {
            if port > 0 {
                return Some(port);
            }
        }
    }
    for candidate in 19222..=19280 {
        if let Ok(listener) = TcpListener::bind(("127.0.0.1", candidate)) {
            let port = listener
                .local_addr()
                .ok()
                .map(|a| a.port())
                .unwrap_or(candidate);
            drop(listener);
            if port > 0 {
                return Some(port);
            }
        }
    }
    let listener = TcpListener::bind("127.0.0.1:0").ok()?;
    let port = listener.local_addr().ok()?.port();
    drop(listener);
    if port > 0 {
        Some(port)
    } else {
        None
    }
}

/// Builds the canonical WebView2 browser arguments shared identically across ALL WebViewBuilders
/// in Chromanion's single `WebContext` (Invariant #1).
///
/// Binds `--remote-debugging-port` strictly to loopback (`127.0.0.1`) WITHOUT `--remote-allow-origins=*`,
/// so Chromium rejects cross-origin WebSocket connections from arbitrary websites and only allows
/// the same-origin local DevTools frontend (`http://127.0.0.1:{port}/devtools/devtools_app.html`).
pub fn build_webview2_browser_args(base_args: &str, cdp_port: Option<u16>) -> String {
    match cdp_port {
        Some(port) if port > 0 => format!("{base_args} --remote-debugging-port={port}"),
        _ => base_args.to_string(),
    }
}

/// Constructs the local offline bundled Chromium/Edge DevTools URL targeting a specific tab's CDP ID.
///
/// Always passes `can_dock=true&dockSide=undocked` (never `dockSide=right/left/bottom`),
/// because Chromanion itself handles docking around the inspected tab WebView. Passing
/// `dockSide=right` inside `devtools_app.html` causes Edge/Chromium DevTools to allocate a dead
/// 150px empty left split placeholder inside the DevTools WebView.
pub fn build_devtools_frontend_url(cdp_port: u16, target_id: &str, panel: DevToolsPanel) -> String {
    format!(
        "http://127.0.0.1:{cdp_port}/devtools/devtools_app.html?ws=127.0.0.1:{cdp_port}/devtools/page/{target_id}&panel={}&can_dock=true&dockSide=undocked",
        panel.as_str()
    )
}

/// Converts a physical right-click point from `ICoreWebView2ContextMenuRequestedEventArgs::Location`
/// into CSS viewport coordinates suitable for CDP `DOM.getNodeForLocation`.
pub fn physical_point_to_css(
    phys_x: i32,
    phys_y: i32,
    scale_factor: f64,
    zoom_percent: u16,
) -> (i32, i32) {
    let dpi = if scale_factor.is_finite() && scale_factor > 0.1 {
        scale_factor
    } else {
        1.0
    };
    let zoom = (zoom_percent.clamp(50, 300) as f64) / 100.0;
    let divisor = (dpi * zoom).max(0.1);
    let cx = ((phys_x as f64) / divisor).round().max(0.0) as i32;
    let cy = ((phys_y as f64) / divisor).round().max(0.0) as i32;
    (cx, cy)
}

/// Parses the JSON payload returned by CDP `Target.getTargetInfo` and extracts `targetInfo.targetId`.
pub fn parse_cdp_target_id(json_str: &str) -> Option<String> {
    let val: Value = serde_json::from_str(json_str).ok()?;
    let id = val
        .get("targetInfo")
        .and_then(|ti| ti.get("targetId"))
        .and_then(|v| v.as_str())
        .or_else(|| val.get("targetId").and_then(|v| v.as_str()))?;
    let trimmed = id.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Queries the exact CDP `targetId` of a loaded WebView2 tab via
/// `ICoreWebView2::CallDevToolsProtocolMethod("Target.getTargetInfo", "{}")`.
/// Works reliably even when multiple tabs share the same URL or live in a private window.
pub fn query_tab_cdp_target_id<F>(tab_webview: &WebView, on_done: F) -> Result<(), String>
where
    F: FnOnce(Option<String>) + 'static,
{
    #[cfg(target_os = "windows")]
    {
        native::query_target_id_com(tab_webview, on_done)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = tab_webview;
        on_done(None);
        Ok(())
    }
}

/// Copies UTF-8 text into the native Windows clipboard (fallback for DevTools `copyText`).
pub fn copy_text_to_clipboard(text: &str) {
    #[cfg(target_os = "windows")]
    native::copy_text_win32(text);
    #[cfg(not(target_os = "windows"))]
    let _ = text;
}

/// Builds the initialization script injected ONLY into the docked DevTools frontend WebView2.
///
/// Capabilities:
/// 1. Pre-boot layout & tab defaults (runs BEFORE `devtools_app.js`):
///    - Always sets `currentDockState = "undocked"` so DevTools fills 100% of its docked area.
///    - Seeds all 7 core DevTools panels (`Elements`, `Console`, `Sources`, `Network`, `Performance`,
///      `Memory`, `Application`) on first run and hides Edge's Welcome tab.
///    - Syncs `ui-theme` with Chromanion's light/dark theme.
/// 2. Full `InspectorFrontendHost` bridge:
///    - `closeWindow` / `requestSetDockSide` -> dock/undock/close in Chromanion.
///    - `openInNewTab` -> opens URLs cleanly in a Chromanion tab instead of a raw popup.
///    - `copyText` -> reliable clipboard copy (DOM clipboard + native Windows clipboard fallback).
/// 3. Live CDP WebSocket bridge:
///    - Exact right-click element inspection (`DOM.getNodeForLocation` -> `Overlay.inspectNodeRequested`).
///    - Working Device Emulation (`Emulation.setDeviceMetricsOverride` + touch + mobile User-Agent)
///      hooked directly onto DevTools' native Device Mode toggle button (`Ctrl+Shift+M`) and
///      controllable from Chromanion's header preset selector.
///    - Tracks the user's selected DevTools panel so switching browser tabs preserves it.
pub fn build_devtools_init_script(dark_theme: bool) -> String {
    let ui_theme = if dark_theme { "dark" } else { "default" };
    DEVTOOLS_INIT_SCRIPT_TEMPLATE.replace("__CHROMANION_UI_THEME__", ui_theme)
}

const DEVTOOLS_INIT_SCRIPT_TEMPLATE: &str = r#"(() => {
  if (window.__chromanionDevToolsBridgeInstalled) return;
  window.__chromanionDevToolsBridgeInstalled = true;

  // --- 0. Pre-boot DevTools layout & tab defaults (runs BEFORE devtools_app.js!) ---
  try {
    localStorage.setItem("currentDockState", '"undocked"');
    localStorage.setItem("ui-theme", JSON.stringify("__CHROMANION_UI_THEME__"));

    if (!localStorage.getItem("chromanion-dt-seeded-v2")) {
      localStorage.setItem("closeable-tabs", JSON.stringify({
        "welcome": false,
        "elements": true,
        "console": true,
        "sources": true,
        "network": true,
        "timeline": true,
        "heap-profiler": true,
        "resources": true,
        "security": false,
        "lighthouse": false,
        "cssoverview": false,
        "issues-pane": false
      }));
      localStorage.setItem("panel-tabOrder", JSON.stringify({
        "elements": 10,
        "console": 20,
        "sources": 30,
        "network": 40,
        "timeline": 50,
        "heap-profiler": 60,
        "resources": 70
      }));
      localStorage.setItem("chromanion-dt-seeded-v2", "1");
    }
  } catch (_) {}

  const postHost = (payload) => {
    try {
      if (window.chrome && window.chrome.webview && window.chrome.webview.postMessage) {
        window.chrome.webview.postMessage(JSON.stringify(payload));
      }
    } catch (_) {}
  };

  // --- 1. Track the DevTools CDP WebSocket for exact node inspection & real Device Emulation ---
  let activeWs = null;
  let internalMsgId = 900000000;
  const pendingInternal = new Map();
  let queuedInspectPoint = null;
  let queuedStartPicker = false;
  let wsConnectedAt = 0;

  const DEVICE_PRESETS = {
    iphone: {
      id: "iphone",
      label: "iPhone 15",
      width: 390,
      height: 844,
      dpr: 3,
      mobile: true,
      ua: "Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Mobile/15E148 Safari/604.1",
    },
    pixel: {
      id: "pixel",
      label: "Pixel 8",
      width: 412,
      height: 915,
      dpr: 2.625,
      mobile: true,
      ua: "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36",
    },
    ipad: {
      id: "ipad",
      label: "iPad Air",
      width: 820,
      height: 1180,
      dpr: 2,
      mobile: true,
      ua: "Mozilla/5.0 (iPad; CPU OS 17_4 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Mobile/15E148 Safari/604.1",
    },
    mobile_s: {
      id: "mobile_s",
      label: "Mobile S",
      width: 360,
      height: 740,
      dpr: 3,
      mobile: true,
      ua: "Mozilla/5.0 (Linux; Android 14; SM-S911B) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36",
    },
  };

  let deviceModeActive = false;
  let devicePresetId = "iphone";
  let deviceLandscape = false;

  const NativeWebSocket = window.WebSocket;
  if (typeof NativeWebSocket === "function") {
    class ChromanionDevToolsWebSocket extends NativeWebSocket {
      constructor(url, protocols) {
        if (protocols !== undefined) {
          super(url, protocols);
        } else {
          super(url);
        }
        const urlStr = String(url || "");
        if (urlStr.includes("/devtools/page/")) {
          activeWs = this;
          this._chromanionListeners = new Map();
          this._chromanionOnMessage = null;

          const origAdd = this.addEventListener.bind(this);
          const origRemove = this.removeEventListener.bind(this);

          this.addEventListener = (type, listener, options) => {
            if (type === "message" && typeof listener === "function") {
              const wrapped = (ev) => {
                if (this._handleInternalMessage(ev)) return;
                return listener.call(this, ev);
              };
              this._chromanionListeners.set(listener, wrapped);
              return origAdd(type, wrapped, options);
            }
            return origAdd(type, listener, options);
          };

          this.removeEventListener = (type, listener, options) => {
            if (type === "message" && this._chromanionListeners.has(listener)) {
              const wrapped = this._chromanionListeners.get(listener);
              this._chromanionListeners.delete(listener);
              return origRemove(type, wrapped, options);
            }
            return origRemove(type, listener, options);
          };

          Object.defineProperty(this, "onmessage", {
            configurable: true,
            get: () => this._chromanionOnMessage,
            set: (fn) => {
              this._chromanionOnMessage = fn;
              super.onmessage = (ev) => {
                if (this._handleInternalMessage(ev)) return;
                if (typeof fn === "function") fn.call(this, ev);
              };
            },
          });

          origAdd("open", () => {
            wsConnectedAt = Date.now();
            postHost({ cmd: "devtools_frontend_ready" });
            if (queuedInspectPoint) {
              const pt = queuedInspectPoint;
              queuedInspectPoint = null;
              setTimeout(() => runInspectPoint(pt.x, pt.y), 450);
            }
            if (queuedStartPicker) {
              queuedStartPicker = false;
              setTimeout(() => triggerElementPicker(), 450);
            }
          });
        }
      }

      _handleInternalMessage(ev) {
        try {
          if (typeof ev.data !== "string") return false;
          const parsed = JSON.parse(ev.data);
          if (parsed && typeof parsed.id === "number" && pendingInternal.has(parsed.id)) {
            const resolver = pendingInternal.get(parsed.id);
            pendingInternal.delete(parsed.id);
            resolver(parsed);
            return true;
          }
        } catch (_) {}
        return false;
      }

      _injectSyntheticEvent(method, params) {
        const payload = JSON.stringify({ method, params });
        const ev = new MessageEvent("message", { data: payload });
        if (typeof this._chromanionOnMessage === "function") {
          try { this._chromanionOnMessage.call(this, ev); } catch (_) {}
        }
        for (const origFn of this._chromanionListeners.keys()) {
          try { origFn.call(this, ev); } catch (_) {}
        }
      }
    }
    window.WebSocket = ChromanionDevToolsWebSocket;
  }

  function sendInternalCdp(method, params) {
    return new Promise((resolve) => {
      if (!activeWs || activeWs.readyState !== 1) {
        resolve(null);
        return;
      }
      const id = ++internalMsgId;
      const timer = setTimeout(() => {
        pendingInternal.delete(id);
        resolve(null);
      }, 3000);
      pendingInternal.set(id, (msg) => {
        clearTimeout(timer);
        resolve(msg);
      });
      try {
        activeWs.send(JSON.stringify({ id, method, params: params || {} }));
      } catch (_) {
        clearTimeout(timer);
        pendingInternal.delete(id);
        resolve(null);
      }
    });
  }

  async function applyDeviceEmulation(active, presetId, landscape) {
    deviceModeActive = !!active;
    if (presetId && DEVICE_PRESETS[presetId]) {
      devicePresetId = presetId;
    }
    if (typeof landscape === "boolean") {
      deviceLandscape = landscape;
    }
    const preset = DEVICE_PRESETS[devicePresetId] || DEVICE_PRESETS.iphone;
    if (deviceModeActive) {
      const w = deviceLandscape ? preset.height : preset.width;
      const h = deviceLandscape ? preset.width : preset.height;
      await sendInternalCdp("Emulation.setDeviceMetricsOverride", {
        width: w,
        height: h,
        deviceScaleFactor: preset.dpr,
        mobile: preset.mobile,
        screenWidth: w,
        screenHeight: h,
        screenOrientation: deviceLandscape
          ? { type: "landscapePrimary", angle: 90 }
          : { type: "portraitPrimary", angle: 0 },
      });
      await sendInternalCdp("Emulation.setTouchEmulationEnabled", {
        enabled: true,
        maxTouchPoints: 5,
      });
      await sendInternalCdp("Emulation.setUserAgentOverride", {
        userAgent: preset.ua,
      });
    } else {
      await sendInternalCdp("Emulation.clearDeviceMetricsOverride", {});
      await sendInternalCdp("Emulation.setTouchEmulationEnabled", { enabled: false });
      await sendInternalCdp("Emulation.setUserAgentOverride", { userAgent: "" });
    }
    postHost({
      cmd: "devtools_device_state",
      active: deviceModeActive,
      preset: devicePresetId,
      landscape: deviceLandscape,
    });
  }

  async function runInspectPoint(x, y) {
    if (!activeWs || activeWs.readyState !== 1) {
      queuedInspectPoint = { x, y };
      return;
    }
    const elapsed = Date.now() - wsConnectedAt;
    if (elapsed < 450) {
      await new Promise((r) => setTimeout(r, 450 - elapsed));
    }
    await sendInternalCdp("DOM.enable", {});
    await sendInternalCdp("DOM.getDocument", { depth: 0 });
    const loc = await sendInternalCdp("DOM.getNodeForLocation", {
      x: Math.max(0, Math.round(x)),
      y: Math.max(0, Math.round(y)),
      includeUserAgentShadowDOM: true,
      ignorePointerEventsNone: false,
    });
    const backendNodeId = loc && loc.result && loc.result.backendNodeId;
    if (backendNodeId && activeWs && typeof activeWs._injectSyntheticEvent === "function") {
      selectPanelById("elements");
      activeWs._injectSyntheticEvent("Overlay.inspectNodeRequested", { backendNodeId });
    }
  }

  function walkShadow(root, predicate) {
    if (!root) return null;
    const all = root.querySelectorAll ? root.querySelectorAll("*") : [];
    for (const el of all) {
      if (predicate(el)) return el;
      if (el.shadowRoot) {
        const hit = walkShadow(el.shadowRoot, predicate);
        if (hit) return hit;
      }
    }
    return null;
  }

  function findToolbarButton(matcher) {
    return walkShadow(document, (el) => {
      if (el.tagName !== "BUTTON") return false;
      const aria = (el.getAttribute("aria-label") || "").toLowerCase();
      const title = (el.getAttribute("title") || "").toLowerCase();
      const jslog = (el.getAttribute("jslog") || "").toLowerCase();
      return matcher(aria, title, jslog);
    });
  }

  function triggerElementPicker() {
    if (!activeWs || activeWs.readyState !== 1) {
      queuedStartPicker = true;
      return;
    }
    const btn = findToolbarButton((aria, title, jslog) =>
      jslog.includes("elements.toggle-element-search") ||
      aria.includes("shift\u200a+\u200ac") ||
      aria.includes("shift+c") ||
      title.includes("shift+c") ||
      aria.includes("select an element") ||
      aria.includes("sélectionner un élément")
    );
    if (btn) {
      btn.click();
    }
  }

  function findDeviceButton() {
    return findToolbarButton((aria, title, jslog) =>
      jslog.includes("emulation.toggle-device-mode") ||
      aria.includes("shift\u200a+\u200am") ||
      aria.includes("shift+m") ||
      title.includes("shift+m") ||
      aria.includes("émulation d’appareil") ||
      aria.includes("émulation d'appareil") ||
      aria.includes("device emulation") ||
      aria.includes("device toolbar")
    );
  }

  function syncDeviceButtonVisual() {
    const btn = findDeviceButton();
    if (btn) {
      btn.setAttribute("aria-pressed", deviceModeActive ? "true" : "false");
    }
  }

  function triggerDeviceEmulation() {
    applyDeviceEmulation(!deviceModeActive, devicePresetId, deviceLandscape).then(syncDeviceButtonVisual);
  }

  function selectPanelById(panelId) {
    const target = String(panelId || "elements").toLowerCase();
    const tab = walkShadow(document, (el) => {
      if (el.getAttribute("role") !== "tab") return false;
      const id = (el.id || "").toLowerCase();
      const jslog = (el.getAttribute("jslog") || "").toLowerCase();
      if (id === `tab-${target}` || jslog.includes(`context: ${target}`)) return true;
      const lbl = (el.getAttribute("aria-label") || el.textContent || "").trim().toLowerCase();
      if (target === "elements" && (lbl === "elements" || lbl === "éléments")) return true;
      if (target === "console" && lbl === "console") return true;
      if (target === "sources" && lbl === "sources") return true;
      if (target === "network" && (lbl === "network" || lbl === "réseau")) return true;
      if (target === "timeline" && (lbl === "performance" || lbl === "performances")) return true;
      if (target === "heap-profiler" && (lbl === "memory" || lbl === "mémoire")) return true;
      if (target === "resources" && lbl === "application") return true;
      return false;
    });
    if (tab) {
      if (tab.getAttribute("aria-selected") !== "true") {
        tab.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
        tab.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, cancelable: true, button: 0 }));
        tab.click();
      }
      return;
    }
    try {
      const u = new URL(location.href);
      if ((u.searchParams.get("panel") || "").toLowerCase() !== target) {
        u.searchParams.set("panel", target);
        location.replace(u.toString());
      }
    } catch (_) {}
  }

  // --- 2. Intercept DevTools' native Device Emulation button & track active tab ---
  let lastReportedPanel = "";
  const knownPanels = new Set([
    "elements", "console", "sources", "network", "timeline", "heap-profiler",
    "resources", "security", "lighthouse"
  ]);

  document.addEventListener("click", (e) => {
    const path = typeof e.composedPath === "function" ? e.composedPath() : [];
    for (const node of path) {
      if (!node || node.nodeType !== 1) continue;
      if (node.tagName === "BUTTON") {
        const aria = (node.getAttribute("aria-label") || "").toLowerCase();
        const jslog = (node.getAttribute("jslog") || "").toLowerCase();
        if (
          jslog.includes("emulation.toggle-device-mode") ||
          aria.includes("émulation d’appareil") ||
          aria.includes("émulation d'appareil") ||
          aria.includes("device emulation") ||
          aria.includes("device toolbar")
        ) {
          // DevTools' hosted DeviceModeWrapper is a no-op without screencast; drive real CDP Emulation!
          setTimeout(() => {
            applyDeviceEmulation(!deviceModeActive, devicePresetId, deviceLandscape).then(syncDeviceButtonVisual);
          }, 0);
          return;
        }
      }
      if (node.getAttribute && node.getAttribute("role") === "tab" && node.id && node.id.startsWith("tab-")) {
        const p = node.id.slice(4).toLowerCase();
        if (knownPanels.has(p) && p !== lastReportedPanel) {
          lastReportedPanel = p;
          postHost({ cmd: "devtools_panel_changed", panel: p });
        }
      }
    }
  }, true);

  // --- 3. Hook InspectorFrontendHost close, dock, openInNewTab, and copyText ---
  const patchFrontendHost = () => {
    const host = window.InspectorFrontendHost;
    if (!host || host.__chromanionPatched) return false;
    host.__chromanionPatched = true;

    const origClose = typeof host.closeWindow === "function" ? host.closeWindow.bind(host) : null;
    host.closeWindow = () => {
      postHost({ cmd: "close_devtools" });
      if (origClose) {
        try { origClose(); } catch (_) {}
      }
    };

    const origDock = typeof host.requestSetDockSide === "function" ? host.requestSetDockSide.bind(host) : null;
    host.requestSetDockSide = (side) => {
      const s = String(side || "").toLowerCase();
      if (s === "undocked") {
        postHost({ cmd: "undock_devtools" });
      } else if (s === "right" || s === "bottom" || s === "left") {
        postHost({ cmd: "set_devtools_dock", side: s });
      }
      if (origDock) {
        try { origDock(side); } catch (_) {}
      }
    };

    host.openInNewTab = (url) => {
      if (typeof url === "string" && url.trim()) {
        postHost({ cmd: "devtools_open_url", url: url.trim() });
      }
    };

    const origCopy = typeof host.copyText === "function" ? host.copyText.bind(host) : null;
    host.copyText = (text) => {
      const s = text == null ? "" : String(text);
      postHost({ cmd: "devtools_copy_text", text: s });
      try {
        if (navigator.clipboard && navigator.clipboard.writeText) {
          navigator.clipboard.writeText(s).catch(() => {});
        }
      } catch (_) {}
      if (origCopy) {
        try { origCopy(s); } catch (_) {}
      }
    };
    return true;
  };

  let patchAttempts = 0;
  const patchTimer = setInterval(() => {
    patchAttempts++;
    if (patchFrontendHost() || patchAttempts > 60) {
      clearInterval(patchTimer);
    }
  }, 150);

  // Expose helper commands invoked from Rust via evaluate_script
  window.__chromanionDevToolsInspectPoint = (x, y) => { runInspectPoint(x, y); };
  window.__chromanionDevToolsStartPicker = () => { triggerElementPicker(); };
  window.__chromanionDevToolsToggleDevice = () => { triggerDeviceEmulation(); };
  window.__chromanionDevToolsSetDevice = (active, presetId, landscape) => {
    applyDeviceEmulation(active, presetId, landscape).then(syncDeviceButtonVisual);
  };
  window.__chromanionDevToolsSelectPanel = (panel) => { selectPanelById(panel); };
})();"#;

#[cfg(target_os = "windows")]
mod native {
    use super::*;
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    use windows::core::{HSTRING, PCWSTR};
    use wry::WebViewExtWindows;

    pub fn query_target_id_com<F>(tab_webview: &WebView, on_done: F) -> Result<(), String>
    where
        F: FnOnce(Option<String>) + 'static,
    {
        let wv = tab_webview.webview();
        let method = HSTRING::from("Target.getTargetInfo");
        let params = HSTRING::from("{}");

        let mut cb_opt = Some(on_done);
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
            move |hr, result_json| {
                if let Some(cb) = cb_opt.take() {
                    let target_id = if hr.is_ok() && !result_json.is_empty() {
                        parse_cdp_target_id(&result_json)
                    } else {
                        None
                    };
                    cb(target_id);
                }
                Ok(())
            },
        ));

        unsafe {
            wv.CallDevToolsProtocolMethod(
                PCWSTR(method.as_ptr()),
                PCWSTR(params.as_ptr()),
                &handler,
            )
            .map_err(|e| format!("CallDevToolsProtocolMethod(Target.getTargetInfo) failed: {e}"))
        }
    }

    pub fn copy_text_win32(text: &str) {
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
        };
        use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

        const CF_UNICODETEXT: u32 = 13;
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let byte_len = wide.len() * std::mem::size_of::<u16>();

        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return;
            }
            let _ = EmptyClipboard();
            let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
            if !hmem.is_null() {
                let ptr = GlobalLock(hmem) as *mut u16;
                if !ptr.is_null() {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                    let _ = GlobalUnlock(hmem);
                    let _ = SetClipboardData(CF_UNICODETEXT, hmem);
                }
            }
            let _ = CloseClipboard();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::DevToolsDockSide;

    #[test]
    fn parse_cdp_target_id_extracts_nested_target_info() {
        let payload = r#"{
            "targetInfo": {
                "targetId": "6332C2C22DD3970010FEACD5BD750D4A",
                "type": "page",
                "title": "Example",
                "url": "https://example.com/"
            }
        }"#;
        assert_eq!(
            parse_cdp_target_id(payload).as_deref(),
            Some("6332C2C22DD3970010FEACD5BD750D4A")
        );
        assert_eq!(parse_cdp_target_id(r#"{"targetInfo":{"targetId":""}}"#), None);
        assert_eq!(parse_cdp_target_id("not-json"), None);
    }

    #[test]
    fn build_devtools_frontend_url_uses_undocked_side_for_full_width_layout() {
        let url = build_devtools_frontend_url(19222, "ABCD1234", DevToolsPanel::Console);
        assert_eq!(
            url,
            "http://127.0.0.1:19222/devtools/devtools_app.html?ws=127.0.0.1:19222/devtools/page/ABCD1234&panel=console&can_dock=true&dockSide=undocked"
        );
    }

    #[test]
    fn build_devtools_init_script_injects_theme_and_seeds_core_panels() {
        let dark = build_devtools_init_script(true);
        assert!(dark.contains("\"dark\""));
        assert!(dark.contains("\"currentDockState\", '\"undocked\"'"));
        assert!(dark.contains("\"network\": true"));
        assert!(dark.contains("\"sources\": true"));
        assert!(dark.contains("Emulation.setDeviceMetricsOverride"));
        assert!(dark.contains("devtools_open_url"));

        let light = build_devtools_init_script(false);
        assert!(light.contains("\"default\""));
    }

    #[test]
    fn build_browser_args_adds_loopback_cdp_without_wildcard_origins() {
        let args = build_webview2_browser_args("--disable-background-networking", Some(19222));
        assert!(args.contains("--disable-background-networking"));
        assert!(args.contains("--remote-debugging-port=19222"));
        assert!(!args.contains("--remote-allow-origins=*"));

        let no_cdp = build_webview2_browser_args("--disable-background-networking", None);
        assert_eq!(no_cdp, "--disable-background-networking");
    }

    #[test]
    fn physical_point_to_css_accounts_for_dpi_and_zoom() {
        assert_eq!(physical_point_to_css(300, 150, 1.5, 100), (200, 100));
        assert_eq!(physical_point_to_css(400, 200, 1.0, 200), (200, 100));
        assert_eq!(physical_point_to_css(-10, 50, 1.0, 100), (0, 50));
    }

    #[test]
    fn panel_parser_handles_all_core_devtools_panels() {
        assert_eq!(DevToolsPanel::from_str_opt(Some("timeline")), DevToolsPanel::Performance);
        assert_eq!(DevToolsPanel::from_str_opt(Some("heap-profiler")), DevToolsPanel::Memory);
        assert_eq!(DevToolsPanel::from_str_opt(Some("resources")), DevToolsPanel::Application);
        assert_eq!(DevToolsPanel::from_str_opt(Some("security")), DevToolsPanel::Security);
        assert_eq!(DevToolsPanel::from_str_opt(Some("lighthouse")), DevToolsPanel::Lighthouse);
    }

    #[test]
    fn ipc_devtools_commands_deserialize_with_expected_names() {
        use crate::ipc::FromUi;

        assert!(matches!(
            serde_json::from_str::<FromUi>(r#"{"cmd":"open_devtools","toggle":true}"#).unwrap(),
            FromUi::OpenDevTools { panel: None, picker: false, toggle: Some(true) }
        ));
        assert!(matches!(
            serde_json::from_str::<FromUi>(r#"{"cmd":"open_devtools","panel":"console","toggle":false}"#).unwrap(),
            FromUi::OpenDevTools { panel: Some(ref p), picker: false, toggle: Some(false) } if p == "console"
        ));
        assert!(matches!(
            serde_json::from_str::<FromUi>(r#"{"cmd":"close_devtools"}"#).unwrap(),
            FromUi::CloseDevTools
        ));
        assert!(matches!(
            serde_json::from_str::<FromUi>(r#"{"cmd":"set_devtools_dock","side":"bottom"}"#).unwrap(),
            FromUi::SetDevToolsDock { side: DevToolsDockSide::Bottom }
        ));
        assert!(matches!(
            serde_json::from_str::<FromUi>(r#"{"cmd":"undock_devtools"}"#).unwrap(),
            FromUi::UndockDevTools
        ));
        assert!(matches!(
            serde_json::from_str::<FromUi>(r#"{"cmd":"resize_devtools","size":320,"commit":true}"#).unwrap(),
            FromUi::ResizeDevTools { size, commit: true } if (size - 320.0).abs() < 0.01
        ));
        assert!(matches!(
            serde_json::from_str::<FromUi>(r#"{"cmd":"devtools_start_picker"}"#).unwrap(),
            FromUi::DevToolsStartPicker
        ));
        assert!(matches!(
            serde_json::from_str::<FromUi>(r#"{"cmd":"devtools_toggle_device"}"#).unwrap(),
            FromUi::DevToolsToggleDevice
        ));
    }
}
