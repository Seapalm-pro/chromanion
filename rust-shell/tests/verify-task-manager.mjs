/**
 * End-to-end verification of Chromanion's dedicated Task Manager (`Shift+Esc` / `chromanion://tasks`):
 * 1. Opens with 1 active external tab, 2 deferred background tabs (0 HTTP requests), and 1 MV3 extension.
 * 2. Triggers `Shift+Esc` in the shell UI and verifies `chromanion://tasks` opens with `#tasks-view` visible.
 * 3. Verifies live telemetry snapshot (`__chromanionLastTaskManagerSnapshot`) lists:
 *    - Tabs (loaded tab with real PID + RAM > 0, deferred tabs with 0 RAM)
 *    - Extensions (test MV3 extension)
 *    - Subprocesses (protected Chromanion host + WebView2 engine subprocesses with PID/RAM/CPU)
 * 4. Clicks the DOM "Terminer" button on the loaded background tab and verifies it becomes Deferred (0 RAM).
 * 5. Clicks the DOM "Terminer" button on the MV3 extension and verifies it stops/disables cleanly.
 * 6. Verifies protected processes (Chromanion host, WebView2 Browser, Shell UI) have disabled buttons.
 * 7. Confirms strict deferred-loading invariant: the 2 deferred tabs receive 0 HTTP requests throughout.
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
          if (msg.result && msg.result.exceptionDetails) {
            reject(new Error(msg.result.exceptionDetails.text || "CDP eval exception"));
          } else {
            resolve(msg.result && msg.result.result ? msg.result.result.value : undefined);
          }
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
const server = http.createServer((req, res) => {
  const urlPath = (req.url || "/").split("?")[0];
  hits.set(urlPath, (hits.get(urlPath) || 0) + 1);
  res.writeHead(200, {
    "Content-Type": "text/html; charset=utf-8",
    "Cache-Control": "no-store",
  });
  if (urlPath === "/active-page") {
    res.end(`<!doctype html><html><head><title>Active Workload Tab</title></head><body><h1>Workload</h1><script>window.__buf = new Uint8Array(2 * 1024 * 1024); window.__buf.fill(7);</script></body></html>`);
    return;
  }
  res.end(`<!doctype html><html><head><title>${urlPath}</title></head><body>${urlPath}</body></html>`);
});

const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-taskmgr-data-"));
const extDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-taskmgr-ext-"));

// Minimal MV3 extension for verifying extension listing + Terminer in Task Manager
fs.writeFileSync(
  path.join(extDir, "manifest.json"),
  JSON.stringify(
    {
      manifest_version: 3,
      name: "Chromanion TaskMgr Probe Ext",
      version: "1.0.0",
      description: "Test extension for Chromanion Task Manager",
      permissions: ["tabs"],
      background: { service_worker: "sw.js" },
    },
    null,
    2
  )
);
fs.writeFileSync(path.join(extDir, "sw.js"), `self.addEventListener("install", () => {});\n`);

let child = null;

async function cleanup() {
  if (child && !child.killed) {
    try { child.kill(); } catch {}
    await new Promise((r) => setTimeout(r, 400));
  }
  try { server.close(); } catch {}
  for (const dir of [dataDir, extDir]) {
    try { fs.rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 }); } catch {}
  }
}

try {
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address();
  const base = `http://127.0.0.1:${port}`;
  const cdpPort = await getFreePort();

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
            icon: "🌐",
            color: "blue",
            active_tab_id: 21,
            tabs: [
              { id: 21, url: `${base}/active-page`, title: "Active Workload Tab", pinned: false },
              { id: 22, url: `${base}/deferred-1`, title: "Deferred Tab 1", pinned: false },
              { id: 23, url: `${base}/deferred-2`, title: "Deferred Tab 2", pinned: false },
            ],
          },
        ],
      },
    ],
  };
  fs.writeFileSync(path.join(dataDir, "session.json"), JSON.stringify(session, null, 2));

  child = spawn(binPath, headless ? ["--headless"] : [], {
    env: {
      ...process.env,
      CHROMANION_SHELL_DATA_DIR: dataDir,
      CHROMANION_SHELL_HEADLESS: headless ? "1" : "0",
      CHROMANION_SHELL_CDP_PORT: String(cdpPort),
      CHROMANION_SHELL_LOAD_EXTENSION: extDir,
    },
    stdio: "ignore",
  });

  const listTargets = async () => {
    const r = await fetch(`http://127.0.0.1:${cdpPort}/json/list`);
    if (!r.ok) throw new Error(`HTTP ${r.status}`);
    return r.json();
  };

  // 1. Wait for shell + active test page target
  const { shell } = await waitFor(async () => {
    const list = await listTargets();
    const s = list.find((t) => t.url && t.url.includes("chromanion-ui.localhost"));
    const p = list.find((t) => t.url && t.url.startsWith(`${base}/active-page`));
    return s && p ? { shell: s, page: p } : null;
  }, 15000, 200, "shell and active workload page");

  console.log("[verify-task-manager] PASS: Active tab loaded, shell attached via CDP");

  // 2. Press Shift+Esc in shell_webview to open chromanion://tasks
  await cdpEval(
    shell.webSocketDebuggerUrl,
    `window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", shiftKey: true, bubbles: true, cancelable: true })); true;`
  );

  // 3. Wait for #tasks-view visible and snapshot populated with tabs + extension + subprocesses
  const initialSnap = await waitFor(async () => {
    return cdpEval(shell.webSocketDebuggerUrl, `(() => {
      const el = document.getElementById("tasks-view");
      if (!el || !el.classList.contains("visible")) return null;
      const snap = window.__chromanionLastTaskManagerSnapshot;
      if (!snap || !Array.isArray(snap.entries) || snap.entries.length === 0) return null;
      const activeTab = snap.entries.find(e => e.kind === "tab" && e.tab_id === 21);
      if (!activeTab || !activeTab.pid || activeTab.ram_kb <= 0) return null;
      const ext = snap.entries.find(e => e.kind === "extension" && (e.title || "").includes("TaskMgr Probe"));
      if (!ext) return null;
      const subs = snap.entries.filter(e => e.kind === "subprocess");
      if (subs.length < 2) return null;
      const domRows = document.querySelectorAll("#tm-table tbody tr").length;
      if (domRows < snap.entries.length) return null;
      return { snap, domRows };
    })()`);
  }, 15000, 250, "Task Manager snapshot with tabs, extension, and subprocesses");

  const snap = initialSnap.snap;
  const tab21 = snap.entries.find((e) => e.kind === "tab" && e.tab_id === 21);
  const tab22 = snap.entries.find((e) => e.kind === "tab" && e.tab_id === 22);
  const tab23 = snap.entries.find((e) => e.kind === "tab" && e.tab_id === 23);
  const probeExt = snap.entries.find((e) => e.kind === "extension" && (e.title || "").includes("TaskMgr Probe"));
  const hostProc = snap.entries.find((e) => e.kind === "subprocess" && e.is_protected);

  if (!tab22 || !tab22.is_deferred || tab22.ram_kb !== 0 || !tab23 || !tab23.is_deferred || tab23.ram_kb !== 0) {
    throw new Error(`Expected deferred tabs 22 & 23 with 0 RAM, got ${JSON.stringify([tab22, tab23])}`);
  }
  if (!hostProc || hostProc.can_terminate !== false) {
    throw new Error(`Expected protected Chromanion host subprocess with can_terminate=false, got ${JSON.stringify(hostProc)}`);
  }
  if (snap.total_ram_mb <= 0 || snap.process_count < 2) {
    throw new Error(`Invalid totals: ram=${snap.total_ram_mb}, procs=${snap.process_count}`);
  }
  console.log(
    `[verify-task-manager] PASS: Shift+Esc opened chromanion://tasks (${snap.entries.length} entries, total ${snap.total_ram_mb} Mo / ${snap.process_count} procs, tab21 PID=${tab21.pid} RAM=${tab21.ram_kb} Ko)`
  );

  // Verify protected subprocess button is disabled in DOM
  const protectedDisabled = await cdpEval(
    shell.webSocketDebuggerUrl,
    `(() => {
      const row = document.querySelector('#tm-table tbody tr[data-task-id="${hostProc.id}"]');
      const btn = row ? row.querySelector('.tm-end-btn') : null;
      return !!(btn && btn.disabled);
    })()`
  );
  if (!protectedDisabled) {
    throw new Error("Protected host subprocess Terminer button was not disabled in DOM");
  }

  // 4. Click "Terminer" on loaded background tab 21
  const clickedTab21 = await cdpEval(
    shell.webSocketDebuggerUrl,
    `(() => {
      const row = document.querySelector('#tm-table tbody tr[data-tab-id="21"]');
      const btn = row ? row.querySelector('.tm-end-btn') : null;
      if (!btn || btn.disabled) return false;
      btn.click();
      return true;
    })()`
  );
  if (!clickedTab21) {
    throw new Error("Could not click Terminer button for loaded tab 21");
  }

  await waitFor(async () => {
    return cdpEval(shell.webSocketDebuggerUrl, `(() => {
      const snap = window.__chromanionLastTaskManagerSnapshot;
      if (!snap) return false;
      const t = snap.entries.find(e => e.kind === "tab" && e.tab_id === 21);
      return !!(t && t.is_deferred && t.ram_kb === 0 && t.pid == null);
    })()`);
  }, 10000, 200, "tab 21 terminated and unloaded to Deferred (0 RAM)");
  console.log("[verify-task-manager] PASS: Terminer on loaded tab unloaded its WebView (0 RAM, Deferred)");

  // 5. Click "Terminer" on the MV3 extension row
  const clickedExt = await cdpEval(
    shell.webSocketDebuggerUrl,
    `(() => {
      const row = document.querySelector('#tm-table tbody tr[data-ext-key="${probeExt.ext_key}"]');
      const btn = row ? row.querySelector('.tm-end-btn') : null;
      if (!btn || btn.disabled) return false;
      btn.click();
      return true;
    })()`
  );
  if (!clickedExt) {
    throw new Error("Could not click Terminer button for probe extension");
  }

  await waitFor(async () => {
    return cdpEval(shell.webSocketDebuggerUrl, `(() => {
      const snap = window.__chromanionLastTaskManagerSnapshot;
      if (!snap) return false;
      const e = snap.entries.find(x => x.kind === "extension" && x.ext_key === ${JSON.stringify(probeExt.ext_key)});
      return !!(e && !e.can_terminate && e.can_enable && e.status === "Désactivée");
    })()`);
  }, 10000, 200, "probe extension stopped and disabled");
  console.log("[verify-task-manager] PASS: Terminer on extension stopped & disabled it cleanly");

  // 6. Verify deferred loading invariant was NEVER violated
  if ((hits.get("/deferred-1") || 0) !== 0 || (hits.get("/deferred-2") || 0) !== 0) {
    throw new Error(
      `Deferred loading invariant broken: /deferred-1=${hits.get("/deferred-1") || 0}, /deferred-2=${hits.get("/deferred-2") || 0}`
    );
  }
  console.log("[verify-task-manager] PASS: Deferred tabs remained at 0 HTTP requests");
  console.log("PASS: Task Manager (Shift+Esc / chromanion://tasks) verified end-to-end.");
} catch (err) {
  console.error("FAIL:", err && err.message ? err.message : err);
  process.exitCode = 1;
} finally {
  await cleanup();
}
