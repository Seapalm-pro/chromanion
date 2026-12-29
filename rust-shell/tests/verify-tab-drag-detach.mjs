/**
 * End-to-end verification of Tab Detach & Cross-Window Drag-and-Drop:
 * 1. Detaching an active loaded tab out of the tab bar creates a new window AND
 *    live-reparents its WebView2 child HWND with ZERO reload (DOM JS token preserved, HTTP hits === 1),
 *    while background Deferred tabs remain strictly Deferred (0 HTTP hits).
 * 2. Dragging the sole tab of Window 2 over Window 1 activates Window 1's live external drop-target
 *    UI (`external-tab-drag-over`), inserts the tab at the hovered index (0), preserves the live
 *    WebView2 with ZERO reload, and automatically closes the now-empty source Window 2.
 * 3. Dragging a normal tab onto a Private window NEVER crosses the privacy boundary
 *    (strict normal <-> private isolation).
 * 4. Cancelling an in-progress detached drag leaves windows and tabs untouched.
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
const binPath = process.argv[2] || path.join(rootDir, "target", "release", "chromanion-shell.exe");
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

async function waitFor(fn, timeoutMs = 15000, intervalMs = 120, label = "condition") {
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
          if (msg.result && msg.result.exceptionDetails) {
            reject(new Error(`CDP exception: ${JSON.stringify(msg.result.exceptionDetails)}`));
            return;
          }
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

const hits = new Map();
const docHits = new Map();
const server = http.createServer((req, res) => {
  const urlPath = (req.url || "/").split("?")[0];
  const isDocNav = req.headers["sec-fetch-dest"] === "document";
  hits.set(urlPath, (hits.get(urlPath) || 0) + 1);
  if (isDocNav) {
    docHits.set(urlPath, (docHits.get(urlPath) || 0) + 1);
  }
  res.writeHead(200, {
    "Content-Type": "text/html; charset=utf-8",
    "Cache-Control": "no-store",
  });
  if (urlPath === "/tab-live") {
    const seq = docHits.get(urlPath) || 1;
    res.end(`<!doctype html><html><head><title>Live Reparent Tab</title></head><body><h1>Live</h1><script>window.__dragToken = "ALIVE_LOAD_${seq}";</script></body></html>`);
    return;
  }
  res.end(`<!doctype html><html><head><title>Page ${urlPath}</title></head><body><h1>${urlPath}</h1></body></html>`);
});

let child = null;
const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-tab-drag-test-"));

async function cleanup() {
  if (child && !child.killed) {
    try { child.kill(); } catch {}
    await new Promise((r) => setTimeout(r, 400));
  }
  try { server.close(); } catch {}
  try { fs.rmSync(dataDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 }); } catch {}
}

try {
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const pagePort = server.address().port;
  const base = `http://127.0.0.1:${pagePort}`;
  const cdpPort = await getFreePort();

  // Seed Window 1 with 1 active tab (/tab-live) and 2 background deferred tabs (/tab-2, /tab-3)
  const session = {
    next_id: 50,
    active_window_id: 1,
    settings: {
      layout: "left",
      sidebar_collapsed: false,
      theme: "dark",
      startup: "restore_session",
      search_engine_url: "https://www.google.com/search?q={}",
    },
    windows: [
      {
        id: 1,
        active_workspace_id: 10,
        workspaces: [
          {
            id: 10,
            name: "Travail",
            icon: "💼",
            color: "blue",
            active_tab_id: 11,
            tabs: [
              { id: 11, url: `${base}/tab-live`, title: "Live Reparent Tab", pinned: false },
              { id: 12, url: `${base}/tab-2`, title: "Tab Two", pinned: false },
              { id: 13, url: `${base}/tab-3`, title: "Tab Three", pinned: false },
            ],
          },
        ],
      },
    ],
  };
  fs.writeFileSync(path.join(dataDir, "session.json"), JSON.stringify(session, null, 2));

  child = spawn(binPath, [headless ? "--headless" : ""].filter(Boolean), {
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

  const getShellTargets = async () => {
    const list = await listTargets();
    return list.filter((t) => t.type === "page" && t.url && t.url.includes("chromanion-ui.localhost"));
  };

  const getShellInfo = async (wsUrl) => {
    return cdpEval(
      wsUrl,
      `(() => {
        const rows = Array.from(document.querySelectorAll("#sidebar-tabs .tab-row[data-tab-id]"));
        const activeRow = rows.find(r => r.classList.contains("active"));
        return {
          is_private: document.documentElement.dataset.private === "true",
          tab_ids: rows.map(r => Number(r.dataset.tabId)),
          active_tab_id: activeRow ? Number(activeRow.dataset.tabId) : null,
          external_drag_over: document.body.classList.contains("external-tab-drag-over"),
          screenX: window.screenX,
          screenY: window.screenY,
          innerW: window.innerWidth,
          innerH: window.innerHeight,
          dpr: window.devicePixelRatio || 1,
        };
      })()`
    );
  };

  const sendShellCmd = (wsUrl, cmdObj) =>
    cdpEval(wsUrl, `window.ipc.postMessage(${JSON.stringify(JSON.stringify(cmdObj))}); true;`);

  // Wait for Window 1 shell & /tab-live page to load
  const initial = await waitFor(async () => {
    const list = await listTargets();
    const shell = list.find((t) => t.type === "page" && t.url && t.url.includes("chromanion-ui.localhost"));
    const live = list.find((t) => t.type === "page" && t.url && t.url.startsWith(`${base}/tab-live`));
    if (!shell || !live) return null;
    const tok = await cdpEval(live.webSocketDebuggerUrl, "window.__dragToken");
    const info = await getShellInfo(shell.webSocketDebuggerUrl);
    return tok === "ALIVE_LOAD_1" && info && info.tab_ids.length === 3 ? { shell, live, info } : null;
  }, 15000, 150, "initial shell and live tab");

  if ((docHits.get("/tab-live") || 0) !== 1) {
    throw new Error(`Expected /tab-live docHits == 1 initially, got ${docHits.get("/tab-live")}`);
  }
  if ((docHits.get("/tab-2") || 0) !== 0 || (docHits.get("/tab-3") || 0) !== 0) {
    throw new Error(`Deferred tabs loaded prematurely: ${JSON.stringify(Object.fromEntries(docHits))}`);
  }
  console.log("[1/4] Initial state verified (1 active loaded, 2 strictly deferred)");
  await cdpEval(initial.live.webSocketDebuggerUrl, "window.__mutated = 999; true;");

  // =========================================================================
  // TEST 1: Detach Tab 11 out of Window 1 into a brand new Window 2 (zero reload!)
  // =========================================================================
  const detachScreenX = 3200;
  const detachScreenY = 300;
  await sendShellCmd(initial.shell.webSocketDebuggerUrl, { cmd: "tab_drag_start", tab_id: 11 });
  await sendShellCmd(initial.shell.webSocketDebuggerUrl, {
    cmd: "tab_drag_move",
    tab_id: 11,
    detached: true,
    screen_x: detachScreenX,
    screen_y: detachScreenY,
  });
  await sendShellCmd(initial.shell.webSocketDebuggerUrl, {
    cmd: "tab_drag_end",
    tab_id: 11,
    handled_locally: false,
    cancelled: false,
    detached: true,
    screen_x: detachScreenX,
    screen_y: detachScreenY,
  });

  const afterDetach = await waitFor(async () => {
    const shells = await getShellTargets();
    if (shells.length !== 2) return null;
    const infos = [];
    for (const s of shells) {
      const info = await getShellInfo(s.webSocketDebuggerUrl);
      if (info) infos.push({ target: s, info });
    }
    const w1 = infos.find((x) => x.info.tab_ids.includes(12) && !x.info.tab_ids.includes(11));
    const w2 = infos.find((x) => x.info.tab_ids.includes(11) && !x.info.tab_ids.includes(12));
    if (w1 && w2) return { w1, w2 };
    return null;
  }, 12000, 150, "detached window 2 with tab 11");

  await new Promise((r) => setTimeout(r, 800));

  // Verify ZERO RELOAD: live WebView2 reparented cleanly!
  const liveTargetsAfterDetach = (await listTargets()).filter(
    (t) => t.type === "page" && t.url && t.url.startsWith(`${base}/tab-live`)
  );
  if (liveTargetsAfterDetach.length !== 1) {
    throw new Error(`Expected exactly 1 live /tab-live target after detach, got ${liveTargetsAfterDetach.length}`);
  }
  const tokenAfterDetach = await cdpEval(liveTargetsAfterDetach[0].webSocketDebuggerUrl, "({ tok: window.__dragToken, mut: window.__mutated })");
  if (
    liveTargetsAfterDetach[0].id !== initial.live.id ||
    tokenAfterDetach.tok !== "ALIVE_LOAD_1" ||
    tokenAfterDetach.mut !== 999
  ) {
    throw new Error(
      `Live WebView2 reparenting failed on detach! idMatch=${liveTargetsAfterDetach[0].id === initial.live.id}, state=${JSON.stringify(tokenAfterDetach)}`
    );
  }
  if ((docHits.get("/tab-3") || 0) !== 0) {
    throw new Error(`Background deferred /tab-3 unexpectedly loaded: docHits=${docHits.get("/tab-3")}`);
  }
  console.log("[2/4] PASS: Tab detached to Window 2 with ZERO reload (live WebView2 reparented, /tab-3 still deferred)");

  // =========================================================================
  // TEST 2: Drag sole Tab 11 from Window 2 back over Window 1 -> hover highlight,
  //         insert at index 0, ZERO reload, and auto-close empty Window 2!
  // =========================================================================
  const w1Info = await getShellInfo(afterDetach.w1.target.webSocketDebuggerUrl);
  // Compute a physical screen coordinate inside Window 1's sidebar area
  const dpr = w1Info.dpr || 1;
  const w1DropX = Math.round((w1Info.screenX + 80) * dpr);
  const w1DropY = Math.round((w1Info.screenY + 140) * dpr);

  await sendShellCmd(afterDetach.w2.target.webSocketDebuggerUrl, { cmd: "tab_drag_start", tab_id: 11 });
  await sendShellCmd(afterDetach.w2.target.webSocketDebuggerUrl, {
    cmd: "tab_drag_move",
    tab_id: 11,
    detached: true,
    screen_x: w1DropX,
    screen_y: w1DropY,
  });

  // Verify Window 1 lit up its external drop-target highlight!
  await waitFor(async () => {
    const cur = await getShellInfo(afterDetach.w1.target.webSocketDebuggerUrl);
    return cur && cur.external_drag_over === true;
  }, 5000, 80, "Window 1 external-tab-drag-over highlight");

  // Explicitly hint insertion at index 0 (simulating hovering top of first tab)
  await sendShellCmd(afterDetach.w1.target.webSocketDebuggerUrl, {
    cmd: "tab_drag_target_hint",
    target_index: 0,
  });
  await new Promise((r) => setTimeout(r, 120));

  // Complete drop onto Window 1
  await sendShellCmd(afterDetach.w2.target.webSocketDebuggerUrl, {
    cmd: "tab_drag_end",
    tab_id: 11,
    handled_locally: false,
    cancelled: false,
    detached: true,
    screen_x: w1DropX,
    screen_y: w1DropY,
  });

  // Verify Window 1 now has [11, 12, 13], highlight cleared, AND empty Window 2 auto-closed!
  const afterRedock = await waitFor(async () => {
    const shells = await getShellTargets();
    if (shells.length !== 1) return null;
    const info = await getShellInfo(shells[0].webSocketDebuggerUrl);
    if (
      info &&
      info.external_drag_over === false &&
      JSON.stringify(info.tab_ids) === JSON.stringify([11, 12, 13])
    ) {
      return { shell: shells[0], info };
    }
    return null;
  }, 12000, 150, "re-dock into Window 1 at index 0 and auto-close empty Window 2");

  await new Promise((r) => setTimeout(r, 600));
  const liveAfterRedock = (await listTargets()).find(
    (t) => t.type === "page" && t.url && t.url.startsWith(`${base}/tab-live`)
  );
  const tokenAfterRedock = liveAfterRedock
    ? await cdpEval(liveAfterRedock.webSocketDebuggerUrl, "({ tok: window.__dragToken, mut: window.__mutated })")
    : null;
  if (
    !liveAfterRedock ||
    liveAfterRedock.id !== initial.live.id ||
    !tokenAfterRedock ||
    tokenAfterRedock.tok !== "ALIVE_LOAD_1" ||
    tokenAfterRedock.mut !== 999
  ) {
    throw new Error(
      `Expected ZERO reload after cross-window re-dock: idMatch=${liveAfterRedock?.id === initial.live.id}, state=${JSON.stringify(tokenAfterRedock)}`
    );
  }
  console.log("[3/4] PASS: Cross-window drop highlighted target, inserted at index 0, preserved live WebView (0 reloads), and auto-closed empty Window 2");

  // =========================================================================
  // TEST 3: Cancelled drag does nothing; dropping normal tab over Private window
  //         MUST NOT cross the privacy boundary!
  // =========================================================================
  await sendShellCmd(afterRedock.shell.webSocketDebuggerUrl, { cmd: "tab_drag_start", tab_id: 11 });
  await sendShellCmd(afterRedock.shell.webSocketDebuggerUrl, {
    cmd: "tab_drag_move",
    tab_id: 11,
    detached: true,
    screen_x: 3300,
    screen_y: 350,
  });
  await sendShellCmd(afterRedock.shell.webSocketDebuggerUrl, {
    cmd: "tab_drag_end",
    tab_id: 11,
    handled_locally: false,
    cancelled: true,
    detached: true,
    screen_x: 3300,
    screen_y: 350,
  });
  await new Promise((r) => setTimeout(r, 350));
  const afterCancel = await getShellInfo(afterRedock.shell.webSocketDebuggerUrl);
  const shellsAfterCancel = await getShellTargets();
  if (shellsAfterCancel.length !== 1 || !afterCancel.tab_ids.includes(11)) {
    throw new Error(`Cancelled drag mutated state: shells=${shellsAfterCancel.length}, ${JSON.stringify(afterCancel)}`);
  }

  // Open a Private window and verify normal tab cannot be dropped into it
  await sendShellCmd(afterRedock.shell.webSocketDebuggerUrl, { cmd: "new_window", private: true });
  const privWin = await waitFor(async () => {
    const shells = await getShellTargets();
    for (const s of shells) {
      const info = await getShellInfo(s.webSocketDebuggerUrl);
      if (info && info.is_private) return { target: s, info };
    }
    return null;
  }, 10000, 150, "private window open");

  const privX = Math.round((privWin.info.screenX + 120) * (privWin.info.dpr || 1));
  const privY = Math.round((privWin.info.screenY + 120) * (privWin.info.dpr || 1));
  await sendShellCmd(afterRedock.shell.webSocketDebuggerUrl, { cmd: "tab_drag_start", tab_id: 13 });
  await sendShellCmd(afterRedock.shell.webSocketDebuggerUrl, {
    cmd: "tab_drag_move",
    tab_id: 13,
    detached: true,
    screen_x: privX,
    screen_y: privY,
  });
  await new Promise((r) => setTimeout(r, 200));
  const privDuringHover = await getShellInfo(privWin.target.webSocketDebuggerUrl);
  if (privDuringHover.external_drag_over) {
    throw new Error("PRIVACY LEAK: Private window accepted external hover from normal tab!");
  }
  await sendShellCmd(afterRedock.shell.webSocketDebuggerUrl, {
    cmd: "tab_drag_end",
    tab_id: 13,
    handled_locally: false,
    cancelled: false,
    detached: true,
    screen_x: privX,
    screen_y: privY,
  });
  await new Promise((r) => setTimeout(r, 600));
  const privAfterDrop = await getShellInfo(privWin.target.webSocketDebuggerUrl);
  if (privAfterDrop.tab_ids.includes(13)) {
    throw new Error("PRIVACY LEAK: Normal tab 13 was dropped into Private window!");
  }
  console.log("[4/4] PASS: Cancelled drag was a clean no-op, and normal -> private drop strictly rejected!");
  console.log("ALL PASS: verify-tab-drag-detach.mjs succeeded.");
} finally {
  await cleanup();
}
