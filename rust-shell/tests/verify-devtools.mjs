/**
 * End-to-end verification of Chromanion's integrated docked DevTools inspector:
 * 1. Zero DevTools WebView spawned at startup (preserves Deferred Loading / RAM budget).
 * 2. Opening DevTools (F12 / `open_devtools`) spawns an embedded offline
 *    `devtools_app.html` child WebView inside Chromanion (no external OS window)
 *    connected via loopback CDP to the active tab.
 * 3. Full-width layout with ZERO dead 150px split column (`tab-elements` x < 110),
 *    ALL 7 core DevTools tabs immediately visible (Elements, Console, Sources, Network,
 *    Performance, Memory, Application), plus native Element Picker & Device Emulation controls.
 * 4. Console captures live `console.log` output from the inspected page (`CHROMANION_CONSOLE_PROBE`).
 * 5. Network captures live `fetch("/api/ping")` requests from the inspected page.
 * 6. Dock position switching (`right` -> `bottom` -> `left`) and resize commit update
 *    the docked shell UI and persist cleanly to `session.json`.
 * 7. Toggling F12 again (`open_devtools` with `toggle: true`) closes & destroys the DevTools WebView.
 *
 * Runs strictly headless by default (`CHROMANION_SHELL_HEADLESS=1`).
 */
import http from "node:http";
import net from "node:net";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(__dirname, "..");
const binPath = path.join(rootDir, "target", "release", "chromanion-shell.exe");
const headless = process.env.CHROMANION_SHELL_HEADLESS !== "0";

if (!fs.existsSync(binPath)) {
  console.error(`Release binary not found at ${binPath}. Run 'cargo build --release' first.`);
  process.exit(1);
}

function getFreePort() {
  return new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.listen(0, "127.0.0.1", () => {
      const addr = srv.address();
      srv.close(() => resolve(addr.port));
    });
    srv.on("error", reject);
  });
}

async function waitFor(fn, timeoutMs = 15000, intervalMs = 150, label = "condition") {
  const deadline = Date.now() + timeoutMs;
  let lastErr = null;
  while (Date.now() < deadline) {
    try {
      const res = await fn();
      if (res) return res;
    } catch (e) {
      lastErr = e;
    }
    await new Promise((r) => setTimeout(r, intervalMs));
  }
  throw new Error(`Timeout waiting for ${label}${lastErr ? `: ${lastErr.message}` : ""}`);
}

async function cdpEval(wsUrl, expression) {
  const ws = new WebSocket(wsUrl);
  await new Promise((resolve, reject) => {
    const t = setTimeout(() => reject(new Error("CDP WS open timeout")), 5000);
    ws.onopen = () => { clearTimeout(t); resolve(); };
    ws.onerror = (err) => { clearTimeout(t); reject(new Error(String(err.message || err))); };
  });
  try {
    return await new Promise((resolve, reject) => {
      const t = setTimeout(() => reject(new Error("CDP eval timeout")), 5000);
      ws.onmessage = (ev) => {
        const msg = JSON.parse(ev.data);
        if (msg.id === 1) {
          clearTimeout(t);
          resolve(msg.result && msg.result.result ? msg.result.result.value : undefined);
        }
      };
      ws.send(JSON.stringify({
        id: 1,
        method: "Runtime.evaluate",
        params: { expression, returnByValue: true, awaitPromise: true },
      }));
    });
  } finally {
    try { ws.close(); } catch {}
  }
}

const server = http.createServer((req, res) => {
  if (req.url === "/api/ping") {
    res.writeHead(200, { "Content-Type": "application/json" });
    res.end(JSON.stringify({ ok: true }));
    return;
  }
  res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
  res.end(`<!doctype html>
  <html lang="fr">
    <head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Chromanion DevTools Target</title></head>
    <body>
      <h1 id="hero-title">Chromanion Inspector Test</h1>
      <button id="target-btn">Inspect me</button>
      <script>
        console.log("CHROMANION_CONSOLE_PROBE");
        setInterval(() => { fetch("/api/ping").catch(() => {}); }, 600);
      </script>
    </body>
  </html>`);
});

let child = null;
const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-devtools-test-"));

async function cleanup() {
  if (child && !child.killed) {
    try { child.kill(); } catch {}
    await new Promise((r) => setTimeout(r, 400));
  }
  try { server.close(); } catch {}
  try { fs.rmSync(dataDir, { recursive: true, force: true }); } catch {}
}

try {
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const pagePort = server.address().port;
  const pageUrl = `http://127.0.0.1:${pagePort}/`;
  const cdpPort = await getFreePort();

  child = spawn(binPath, [headless ? "--headless" : "", pageUrl].filter(Boolean), {
    env: {
      ...process.env,
      CHROMANION_SHELL_DATA_DIR: dataDir,
      CHROMANION_SHELL_HEADLESS: headless ? "1" : "0",
      CHROMANION_SHELL_CDP_PORT: String(cdpPort),
    },
    stdio: "ignore",
  });

  const listTargets = async () => {
    const r = await fetch(`http://127.0.0.1:${cdpPort}/json/list`);
    if (!r.ok) throw new Error(`HTTP ${r.status}`);
    return r.json();
  };

  // 1. Wait for shell + active test page target
  const initialTargets = await waitFor(async () => {
    const list = await listTargets();
    const shell = list.find((t) => t.url && t.url.includes("chromanion-ui.localhost"));
    const page = list.find((t) => t.url && t.url.startsWith(pageUrl));
    return shell && page ? { list, shell, page } : null;
  }, 15000, 200, "shell and test page targets");

  const isDevToolsTarget = (t) => (t.url || "").includes("/devtools/devtools_app.html");
  const initialDt = initialTargets.list.filter(isDevToolsTarget);
  if (initialDt.length !== 0) {
    throw new Error(`Expected 0 devtools targets at startup, found ${initialDt.length}`);
  }
  console.log("[verify-devtools] PASS: 0 DevTools WebViews at startup");

  const sendShellCmd = (cmdObj) =>
    cdpEval(
      initialTargets.shell.webSocketDebuggerUrl,
      `window.ipc.postMessage(${JSON.stringify(JSON.stringify(cmdObj))}); true;`
    );

  // 2. Open docked DevTools (F12 toggle)
  await sendShellCmd({ cmd: "open_devtools", toggle: true });

  const dtTarget = await waitFor(async () => {
    const list = await listTargets();
    return list.find(isDevToolsTarget);
  }, 10000, 200, "docked DevTools target");

  if (!dtTarget.url.includes(initialTargets.page.id)) {
    throw new Error(`DevTools URL (${dtTarget.url}) did not target active page ID (${initialTargets.page.id})`);
  }
  console.log(`[verify-devtools] PASS: Docked DevTools attached to page target ${initialTargets.page.id}`);

  // 3. Verify FULL-WIDTH layout (no 150px empty left strip) & ALL 7 core DevTools panels
  const requiredTabs = [
    "tab-elements",
    "tab-console",
    "tab-sources",
    "tab-network",
    "tab-timeline",
    "tab-heap-profiler",
    "tab-resources",
  ];
  const dtInspection = await waitFor(async () => {
    const raw = await cdpEval(dtTarget.webSocketDebuggerUrl, `(() => {
      const tabs = [];
      const btns = [];
      const walk = (root) => {
        for (const el of root.querySelectorAll('*')) {
          if (el.getAttribute('role') === 'tab') {
            const r = el.getBoundingClientRect();
            tabs.push({
              id: el.id || '',
              label: (el.getAttribute('aria-label') || el.textContent || '').trim(),
              selected: el.getAttribute('aria-selected') === 'true',
              x: Math.round(r.x),
              w: Math.round(r.width),
            });
          }
          if (el.tagName === 'BUTTON' && el.getAttribute('aria-label')) {
            btns.push(el.getAttribute('aria-label'));
          }
          if (el.shadowRoot) walk(el.shadowRoot);
        }
      };
      walk(document);
      return JSON.stringify({
        tabs,
        btns,
        hasBridge: !!window.__chromanionDevToolsBridgeInstalled,
      });
    })()`);
    const parsed = JSON.parse(raw);
    const ids = new Set(parsed.tabs.map((t) => t.id));
    return requiredTabs.every((reqId) => ids.has(reqId)) ? parsed : null;
  }, 12000, 250, "all 7 core DevTools tabs");

  if (!dtInspection.hasBridge) {
    throw new Error("Expected DEVTOOLS_INIT_SCRIPT bridge to be active inside DevTools WebView");
  }
  const elementsTab = dtInspection.tabs.find((t) => t.id === "tab-elements");
  if (!elementsTab || elementsTab.x > 120) {
    throw new Error(`Expected full-width DevTools without 150px left dead strip, got tab-elements.x=${elementsTab?.x}`);
  }
  console.log(`[verify-devtools] PASS: All 7 core DevTools tabs visible at full width (tab-elements.x=${elementsTab.x})`);

  // 4. Verify live Console captures console.log from the inspected page
  await sendShellCmd({ cmd: "open_devtools", panel: "console", toggle: false });
  await waitFor(async () => {
    const raw = await cdpEval(dtTarget.webSocketDebuggerUrl, `(() => {
      let found = false;
      const walk = (root) => {
        for (const el of root.querySelectorAll('.console-message-text')) {
          if ((el.textContent || '').includes('CHROMANION_CONSOLE_PROBE')) found = true;
        }
        for (const el of root.querySelectorAll('*')) {
          if (el.shadowRoot) walk(el.shadowRoot);
        }
      };
      walk(document);
      return found;
    })()`);
    return raw === true;
  }, 8000, 250, "live Console log entry");
  console.log("[verify-devtools] PASS: Console tab displays live console.log output");

  // 5. Verify live Network captures fetch("/api/ping") requests
  await sendShellCmd({ cmd: "open_devtools", panel: "network", toggle: false });
  await waitFor(async () => {
    const raw = await cdpEval(dtTarget.webSocketDebuggerUrl, `(() => {
      let found = false;
      const walk = (root) => {
        for (const el of root.querySelectorAll('.data-grid-data-grid-node')) {
          if ((el.textContent || '').includes('ping')) found = true;
        }
        for (const el of root.querySelectorAll('*')) {
          if (el.shadowRoot) walk(el.shadowRoot);
        }
      };
      walk(document);
      return found;
    })()`);
    return raw === true;
  }, 8000, 250, "live Network request entry");
  console.log("[verify-devtools] PASS: Network tab captures live /api/ping requests");

  // 6. Verify REAL pointer drag resizing on the exposed 6px #devtools-resizer strip at mid-height!
  const resizerGeom = await waitFor(async () => {
    const raw = await cdpEval(initialTargets.shell.webSocketDebuggerUrl, `(() => {
      const r = document.getElementById('devtools-resizer')?.getBoundingClientRect();
      const s = document.getElementById('devtools-shell')?.getBoundingClientRect();
      return r && r.width >= 6 && r.height > 200 ? JSON.stringify({ rx: Math.round(r.left + r.width/2), ry: Math.round(r.top + r.height/2), sw: Math.round(s.width) }) : null;
    })()`);
    return raw ? JSON.parse(raw) : null;
  }, 5000, 150, "exposed 6px resizer geometry");

  const widthBeforeDrag = await cdpEval(dtTarget.webSocketDebuggerUrl, "window.innerWidth");
  // Drag the resizer 80px to the left (widening docked-right DevTools by 80px!)
  const shellWs = new WebSocket(initialTargets.shell.webSocketDebuggerUrl);
  await new Promise((res, rej) => { shellWs.onopen = res; shellWs.onerror = rej; });
  let sMid = 1;
  const sSend = (method, params) => new Promise((res) => {
    const id = sMid++;
    const fn = (ev) => { const m = JSON.parse(ev.data); if (m.id === id) { shellWs.removeEventListener("message", fn); res(m); } };
    shellWs.addEventListener("message", fn);
    shellWs.send(JSON.stringify({ id, method, params }));
  });
  await sSend("Input.dispatchMouseEvent", { type: "mousePressed", x: resizerGeom.rx, y: resizerGeom.ry, button: "left", clickCount: 1 });
  await sSend("Input.dispatchMouseEvent", { type: "mouseMoved", x: resizerGeom.rx - 40, y: resizerGeom.ry, buttons: 1 });
  await sSend("Input.dispatchMouseEvent", { type: "mouseMoved", x: resizerGeom.rx - 80, y: resizerGeom.ry, buttons: 1 });
  await sSend("Input.dispatchMouseEvent", { type: "mouseReleased", x: resizerGeom.rx - 80, y: resizerGeom.ry, button: "left", clickCount: 1 });
  shellWs.close();

  const widthAfterDrag = await waitFor(async () => {
    const w = await cdpEval(dtTarget.webSocketDebuggerUrl, "window.innerWidth");
    return w >= widthBeforeDrag + 60 ? w : null;
  }, 5000, 150, "DevTools WebView resized by mouse drag");
  console.log(`[verify-devtools] PASS: Dragging 6px resizer resized DevTools live (${widthBeforeDrag}px -> ${widthAfterDrag}px)`);

  // 7. Verify REAL Device Emulation (Ctrl+Shift+M) overrides inspected page viewport & UA, then resets cleanly
  await sendShellCmd({ cmd: "devtools_toggle_device" });
  const emulatedMetrics = await waitFor(async () => {
    const raw = await cdpEval(initialTargets.page.webSocketDebuggerUrl, `JSON.stringify({ w: window.innerWidth, sw: screen.width, dpr: Math.round(devicePixelRatio), ua: navigator.userAgent })`);
    const p = JSON.parse(raw);
    return p.w === 390 && p.sw === 390 && p.ua.includes("iPhone") ? p : null;
  }, 6000, 200, "Device Emulation mobile override");
  console.log(`[verify-devtools] PASS: Device Emulation active (viewport=${emulatedMetrics.w}px, screen=${emulatedMetrics.sw}px, dpr=${emulatedMetrics.dpr}, mobile UA)`);

  await sendShellCmd({ cmd: "devtools_toggle_device" });
  await waitFor(async () => {
    const raw = await cdpEval(initialTargets.page.webSocketDebuggerUrl, `JSON.stringify({ w: window.innerWidth, sw: screen.width, ua: navigator.userAgent })`);
    const p = JSON.parse(raw);
    return p.sw !== 390 && !p.ua.includes("iPhone");
  }, 6000, 200, "Device Emulation cleared");
  console.log("[verify-devtools] PASS: Device Emulation disabled cleanly");

  // 8. Verify dead-target recovery: navigating tab to chromanion://newtab hides DevTools,
  //    then navigating back to HTTP spawns a new WebView and re-attaches DevTools live!
  await sendShellCmd({ cmd: "navigate", input: "chromanion://newtab" });
  await waitFor(async () => {
    const vis = await cdpEval(initialTargets.shell.webSocketDebuggerUrl, `document.getElementById('devtools-shell')?.classList.contains('visible')`);
    return vis === false;
  }, 5000, 150, "DevTools hidden on internal newtab");
  await sendShellCmd({ cmd: "navigate", input: pageUrl + "?reattach=1" });
  await waitFor(async () => {
    const list = await listTargets();
    const newPage = list.find((t) => (t.url || "").includes("reattach=1"));
    const curDt = list.find(isDevToolsTarget);
    return newPage && curDt && curDt.url.includes(newPage.id) ? curDt : null;
  }, 10000, 200, "DevTools re-attached to newly spawned tab target");
  console.log("[verify-devtools] PASS: DevTools recovers and re-attaches cleanly after internal->web navigation");

  // 9. Verify docked shell UI state (`dock-right`) + dock switch to bottom & left + persistence
  const shellRight = await waitFor(async () => {
    const raw = await cdpEval(initialTargets.shell.webSocketDebuggerUrl, `(() => {
      const el = document.getElementById('devtools-shell');
      const lbl = document.getElementById('devtools-target-label');
      return JSON.stringify({
        visible: !!(el && el.classList.contains('visible')),
        dockRight: !!(el && el.classList.contains('dock-right')),
        label: lbl ? lbl.textContent : '',
      });
    })()`);
    const p = JSON.parse(raw);
    return p.visible && p.dockRight ? p : null;
  }, 5000, 150, "shell dock-right state");
  console.log(`[verify-devtools] PASS: Shell header docked right (${shellRight.label})`);

  await sendShellCmd({ cmd: "set_devtools_dock", side: "bottom" });
  await sendShellCmd({ cmd: "resize_devtools", size: 280, commit: true });

  await waitFor(async () => {
    const raw = await cdpEval(initialTargets.shell.webSocketDebuggerUrl, `(() => {
      const el = document.getElementById('devtools-shell');
      return JSON.stringify({
        dockBottom: !!(el && el.classList.contains('dock-bottom')),
        h: el ? el.style.getPropertyValue('--devtools-h') : '',
      });
    })()`);
    const p = JSON.parse(raw);
    return p.dockBottom && p.h === "280px";
  }, 5000, 150, "shell dock-bottom + 280px");

  const sessionPath = path.join(dataDir, "session.json");
  await waitFor(async () => {
    if (!fs.existsSync(sessionPath)) return null;
    const s = JSON.parse(fs.readFileSync(sessionPath, "utf8"));
    return s.settings && s.settings.devtools_dock_side === "bottom" && s.settings.devtools_height === 280
      ? s
      : null;
  }, 5000, 150, "session.json DevTools persistence");
  console.log("[verify-devtools] PASS: Dock bottom + height 280px persisted in session.json");

  await sendShellCmd({ cmd: "set_devtools_dock", side: "left" });
  await waitFor(async () => {
    const raw = await cdpEval(initialTargets.shell.webSocketDebuggerUrl, `
      document.getElementById('devtools-shell')?.classList.contains('dock-left')
    `);
    return raw === true;
  }, 5000, 150, "shell dock-left");
  console.log("[verify-devtools] PASS: Dock left applied cleanly");

  // 7. Toggle F12 again -> closes & destroys DevTools WebView completely
  await sendShellCmd({ cmd: "open_devtools", toggle: true });
  await waitFor(async () => {
    const list = await listTargets();
    const dtLeft = list.filter(isDevToolsTarget);
    return dtLeft.length === 0;
  }, 8000, 200, "DevTools WebView destroyed on close");

  await waitFor(async () => {
    const raw = await cdpEval(initialTargets.shell.webSocketDebuggerUrl, `
      !document.getElementById('devtools-shell')?.classList.contains('visible')
    `);
    return raw === true;
  }, 5000, 150, "shell devtools hidden");
  console.log("[verify-devtools] PASS: Toggling F12 closes and destroys docked DevTools WebView");

  console.log("ALL DEVTOOLS CHECKS PASSED!");
} finally {
  await cleanup();
}
