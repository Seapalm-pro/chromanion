/**
 * End-to-end verification of Chromanion's Advanced Downloads Manager:
 * 1. Retry after interruption (`retry_download`) on a persisted interrupted download, verifying in-place relaunch,
 *    byte-exact completion, and zero orphaned tabs opened.
 * 2. Live speed (Ko/s, Mo/s) + ETA ("restantes") on a throttled WebView2 download rendered in `.item-meta`.
 * 3. Pause & Resume via the real DOM buttons on `chromanion://downloads` (`ICoreWebView2DownloadOperation::Pause/Resume`),
 *    verifying status transitions (`in_progress` -> `paused` -> `in_progress` -> `completed`) and byte-exact integrity.
 * 4. Option « Demander où enregistrer chaque fichier » (`download_ask_save_as`) toggled in UI + verified via
 *    WebView2 `GetDeferral()` -> async Save As (`CHROMANION_SHELL_TEST_SAVE_AS`):
 *    - First download saved to a custom destination outside the default downloads folder.
 *    - Second download canceled cleanly from the Save As dialog (no file written, no stray history item).
 * 5. Strict deferred-loading invariant: background deferred tab receives 0 HTTP requests.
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

async function waitFor(fn, timeoutMs = 20000, intervalMs = 120, label = "condition") {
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

// Deterministic binary payloads
const slowPayload = Buffer.alloc(1024 * 1024); // 1 MiB for throttled speed/ETA + pause/resume
for (let i = 0; i < slowPayload.length; i++) slowPayload[i] = (i * 29 + 13) & 0xff;

const retryPayload = Buffer.from("Chromanion retried payload OK!\n" + "abcdef0123456789".repeat(2048), "utf8");
const askPayload = Buffer.from("Chromanion ask-where-to-save payload!\n" + "XYZ987654321".repeat(512), "utf8");

const hits = new Map();
let slowFastAfterResume = false;

const server = http.createServer((req, res) => {
  const urlPath = (req.url || "/").split("?")[0];
  hits.set(urlPath, (hits.get(urlPath) || 0) + 1);

  if (urlPath === "/page") {
    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store" });
    res.end(`<!doctype html>
<html>
  <head><title>Advanced Download Test</title></head>
  <body>
    <a id="slow" href="/files/slow-archive.bin" download="slow-archive.bin">Slow</a>
    <a id="ask1" href="/files/ask-target.bin?n=1" download="ask-target.bin">Ask 1</a>
    <a id="ask2" href="/files/ask-target.bin?n=2" download="ask-target.bin">Ask 2</a>
  </body>
</html>`);
    return;
  }

  if (urlPath === "/files/slow-archive.bin") {
    // Support HTTP Range so WebView2 Pause/Resume continues seamlessly from paused offset
    const range = req.headers.range;
    let start = 0;
    let end = slowPayload.length - 1;
    let status = 200;
    const headers = {
      "Content-Type": "application/octet-stream",
      "Content-Disposition": 'attachment; filename="slow-archive.bin"',
      "Accept-Ranges": "bytes",
      "ETag": '"slow-archive-v1"',
      "Cache-Control": "no-store",
    };
    if (range) {
      const m = /^bytes=(\d+)-(\d*)$/.exec(range);
      if (m) {
        start = Math.min(Number(m[1]), slowPayload.length - 1);
        if (m[2]) end = Math.min(Number(m[2]), slowPayload.length - 1);
        status = 206;
        headers["Content-Range"] = `bytes ${start}-${end}/${slowPayload.length}`;
      }
    }
    const slice = slowPayload.subarray(start, end + 1);
    headers["Content-Length"] = String(slice.length);
    res.writeHead(status, headers);

    // Stream at ~256 KiB/s (~32 KiB every 120ms) so speed, ETA, and Pause/Resume are reliably observed
    let offset = 0;
    const chunkSize = 32 * 1024;
    let closed = false;
    req.on("close", () => { closed = true; });
    const pump = () => {
      if (closed || res.writableEnded) return;
      if (offset >= slice.length) {
        res.end();
        return;
      }
      const next = Math.min(offset + chunkSize, slice.length);
      res.write(slice.subarray(offset, next));
      offset = next;
      setTimeout(pump, slowFastAfterResume ? 25 : 120);
    };
    pump();
    return;
  }

  if (urlPath === "/files/retry-target.bin") {
    res.writeHead(200, {
      "Content-Type": "application/octet-stream",
      "Content-Disposition": 'attachment; filename="retry-target.bin"',
      "Content-Length": String(retryPayload.length),
      "Accept-Ranges": "bytes",
      "Cache-Control": "no-store",
    });
    res.end(retryPayload);
    return;
  }

  if (urlPath === "/files/ask-target.bin") {
    res.writeHead(200, {
      "Content-Type": "application/octet-stream",
      "Content-Disposition": 'attachment; filename="ask-target.bin"',
      "Content-Length": String(askPayload.length),
      "Cache-Control": "no-store",
    });
    res.end(askPayload);
    return;
  }

  if (urlPath === "/deferred-page") {
    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
    res.end("<!doctype html><html><body>Deferred</body></html>");
    return;
  }

  res.writeHead(204);
  res.end();
});

const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-dladv-data-"));
const defaultDlDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-dladv-default-"));
const customSaveDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-dladv-custom-"));
const customSaveFile = path.join(customSaveDir, "mon-fichier-choisi.bin");

let child = null;

async function cleanup() {
  if (child && !child.killed) {
    try { child.kill(); } catch {}
    await new Promise((r) => setTimeout(r, 400));
  }
  try { server.close(); } catch {}
  for (const d of [dataDir, defaultDlDir, customSaveDir]) {
    try { fs.rmSync(d, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 }); } catch {}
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
      download_ask_save_as: false,
      auto_open_downloads: false,
    },
    windows: [
      {
        id: 1,
        active_workspace_id: 10,
        workspaces: [
          {
            id: 10,
            name: "Espace principal",
            icon: "🌐",
            color: "blue",
            active_tab_id: 21,
            tabs: [
              { id: 21, url: `${base}/page`, title: "Advanced Download Test", pinned: false },
              { id: 22, url: `${base}/deferred-page`, title: "Deferred", pinned: false },
            ],
          },
        ],
      },
    ],
  };
  fs.writeFileSync(path.join(dataDir, "session.json"), JSON.stringify(session, null, 2));

  // Pre-seed an interrupted download (as if interrupted before browser restart) for Retry test
  const retryDest = path.join(defaultDlDir, "retry-target.bin");
  const initialDownloads = {
    next_id: 10,
    items: [
      {
        id: 5,
        url: `${base}/files/retry-target.bin`,
        filename: "retry-target.bin",
        file_path: retryDest,
        mime_type: "application/octet-stream",
        bytes_received: 512,
        total_bytes: retryPayload.length,
        status: "interrupted",
        started_at: Math.floor(Date.now() / 1000) - 60,
        completed_at: Math.floor(Date.now() / 1000) - 55,
        error: "Erreur réseau",
      },
    ],
  };
  fs.writeFileSync(path.join(dataDir, "downloads.json"), JSON.stringify(initialDownloads, null, 2));

  child = spawn(binPath, headless ? ["--headless"] : [], {
    env: {
      ...process.env,
      CHROMANION_SHELL_DATA_DIR: dataDir,
      CHROMANION_SHELL_DOWNLOADS_DIR: defaultDlDir,
      CHROMANION_SHELL_HEADLESS: headless ? "1" : "0",
      CHROMANION_SHELL_CDP_PORT: String(cdpPort),
      CHROMANION_SHELL_TEST_SAVE_AS: `${customSaveFile}|cancel`,
    },
    stdio: "ignore",
  });

  const listTargets = async () => {
    const r = await fetch(`http://127.0.0.1:${cdpPort}/json/list`);
    if (!r.ok) throw new Error(`HTTP ${r.status}`);
    return r.json();
  };

  const { shell, page } = await waitFor(async () => {
    const list = await listTargets();
    const s = list.find((t) => t.url && t.url.includes("chromanion-ui.localhost") && t.webSocketDebuggerUrl);
    const p = list.find((t) => t.url && t.url.includes("/page") && t.webSocketDebuggerUrl);
    return s && p ? { shell: s, page: p } : null;
  }, 15000, 150, "shell and test page CDP targets");

  // =========================================================================
  // 1. Open chromanion://downloads via real IPC and test RETRY after interruption
  // =========================================================================
  await cdpEval(shell.webSocketDebuggerUrl, `window.ipc.postMessage(JSON.stringify({ cmd: "open_downloads" })); true;`);
  await waitFor(async () => {
    return cdpEval(shell.webSocketDebuggerUrl, `Boolean(document.getElementById("downloads-view")?.classList.contains("visible") && document.querySelector('.item-row[data-download-id="5"]'))`);
  }, 10000, 120, "downloads view with pre-seeded interrupted item #5");

  const tabsBeforeRetry = await cdpEval(shell.webSocketDebuggerUrl, `document.querySelectorAll("#sidebar-tabs .tab-row").length`);
  const retryClicked = await cdpEval(shell.webSocketDebuggerUrl, `(() => {
    const row = document.querySelector('.item-row[data-download-id="5"]');
    if (!row) return false;
    const btn = Array.from(row.querySelectorAll("button")).find(b => b.textContent.includes("Relancer"));
    if (!btn) return false;
    btn.click();
    return true;
  })()`);
  if (!retryClicked) throw new Error("Relancer button not found on interrupted download row #5");

  await waitFor(async () => {
    const pill = await cdpEval(shell.webSocketDebuggerUrl, `document.querySelector('.item-row[data-download-id="5"] .dl-pill')?.textContent || ""`);
    return pill === "Terminé" && fs.existsSync(retryDest);
  }, 12000, 150, "retried download completion");

  const tabsAfterRetry = await cdpEval(shell.webSocketDebuggerUrl, `document.querySelectorAll("#sidebar-tabs .tab-row").length`);
  if (tabsAfterRetry !== tabsBeforeRetry) {
    throw new Error(`Retry opened extra tab(s): before=${tabsBeforeRetry}, after=${tabsAfterRetry}`);
  }
  const retriedBytes = fs.readFileSync(retryDest);
  if (!retriedBytes.equals(retryPayload)) {
    throw new Error(`Retried file content mismatch (${retriedBytes.length} vs ${retryPayload.length})`);
  }

  // =========================================================================
  // 2. Trigger throttled WebView2 download -> verify Speed + ETA -> Pause -> Resume -> Complete
  // =========================================================================
  await cdpEval(page.webSocketDebuggerUrl, `document.getElementById("slow").click(); true;`);

  // Wait for live speed (/s) and ETA ("restantes") rendered in the DOM on the slow download!
  const telemetry = await waitFor(async () => {
    return cdpEval(shell.webSocketDebuggerUrl, `(() => {
      const rows = Array.from(document.querySelectorAll("#downloads-view .item-row"));
      const row = rows.find(r => (r.querySelector(".item-title")?.textContent || "") === "slow-archive.bin");
      if (!row) return null;
      const pill = row.querySelector(".dl-pill");
      if (!pill || !pill.classList.contains("in_progress")) return null;
      const meta = row.querySelector(".item-meta")?.textContent || "";
      if (meta.includes("/s") && meta.includes("restant")) {
        return { id: row.dataset.downloadId, meta, pill: pill.textContent };
      }
      return null;
    })()`);
  }, 12000, 100, "live speed and ETA on slow download");

  // Click DOM "Pause" button
  const pauseClicked = await cdpEval(shell.webSocketDebuggerUrl, `(() => {
    const row = document.querySelector('.item-row[data-download-id="${telemetry.id}"]');
    const btn = row && Array.from(row.querySelectorAll("button")).find(b => b.textContent.includes("Pause"));
    if (!btn) return false;
    btn.click();
    return true;
  })()`);
  if (!pauseClicked) throw new Error("Pause button not found on active slow download");

  // Verify it enters Paused state cleanly in DOM
  const pausedInfo = await waitFor(async () => {
    return cdpEval(shell.webSocketDebuggerUrl, `(() => {
      const row = document.querySelector('.item-row[data-download-id="${telemetry.id}"]');
      if (!row) return null;
      const pill = row.querySelector(".dl-pill");
      if (!pill || !pill.classList.contains("paused")) return null;
      const hasResume = Array.from(row.querySelectorAll("button")).some(b => b.textContent.includes("Reprendre"));
      const fillPaused = Boolean(row.querySelector(".dl-progress-fill.paused"));
      const meta = row.querySelector(".item-meta")?.textContent || "";
      return hasResume && fillPaused ? { pill: pill.textContent, meta } : null;
    })()`);
  }, 10000, 120, "download paused state in DOM");

  slowFastAfterResume = true; // Speed up remaining chunks after resume

  // Click DOM "Reprendre" button
  const resumeClicked = await cdpEval(shell.webSocketDebuggerUrl, `(() => {
    const row = document.querySelector('.item-row[data-download-id="${telemetry.id}"]');
    const btn = row && Array.from(row.querySelectorAll("button")).find(b => b.textContent.includes("Reprendre"));
    if (!btn) return false;
    btn.click();
    return true;
  })()`);
  if (!resumeClicked) throw new Error("Reprendre button not found on paused download");

  // Verify resumed download completes with exact payload bytes
  const slowDest = path.join(defaultDlDir, "slow-archive.bin");
  await waitFor(async () => {
    const pill = await cdpEval(shell.webSocketDebuggerUrl, `document.querySelector('.item-row[data-download-id="${telemetry.id}"] .dl-pill')?.textContent || ""`);
    return pill === "Terminé" && fs.existsSync(slowDest);
  }, 18000, 150, "resumed download completion");

  const slowActual = fs.readFileSync(slowDest);
  if (!slowActual.equals(slowPayload)) {
    throw new Error(`Resumed slow download mismatch (${slowActual.length} vs ${slowPayload.length})`);
  }

  // =========================================================================
  // 3. Toggle « Demander où enregistrer chaque fichier » and test Save As + Cancel
  // =========================================================================
  const toggledAsk = await cdpEval(shell.webSocketDebuggerUrl, `(() => {
    const cb = document.querySelector('input[data-setting-toggle="dl_page_ask_save_as"]');
    if (!cb) return false;
    cb.click();
    return true;
  })()`);
  if (!toggledAsk) throw new Error("Ask-where-to-save toggle not found on chromanion://downloads");

  await waitFor(async () => {
    try {
      const s = JSON.parse(fs.readFileSync(path.join(dataDir, "session.json"), "utf8"));
      return s.settings && s.settings.download_ask_save_as === true;
    } catch { return false; }
  }, 5000, 100, "download_ask_save_as persisted in session.json");

  // Trigger ask1 -> Save As resolves to customSaveFile (outside defaultDlDir!)
  await cdpEval(page.webSocketDebuggerUrl, `document.getElementById("ask1").click(); true;`);
  await waitFor(async () => {
    const okDom = await cdpEval(shell.webSocketDebuggerUrl, `(() => {
      const rows = Array.from(document.querySelectorAll("#downloads-view .item-row"));
      const row = rows.find(r => (r.querySelector(".item-title")?.textContent || "") === "mon-fichier-choisi.bin");
      return Boolean(row && row.querySelector(".dl-pill")?.textContent === "Terminé");
    })()`);
    return okDom && fs.existsSync(customSaveFile);
  }, 12000, 150, "custom Save As download completion");

  const customBytes = fs.readFileSync(customSaveFile);
  if (!customBytes.equals(askPayload)) {
    throw new Error("Custom Save As file content mismatch");
  }
  if (fs.existsSync(path.join(defaultDlDir, "ask-target.bin"))) {
    throw new Error("ask1 unexpectedly wrote into default downloads dir instead of chosen Save As path");
  }

  const countBeforeCancel = await cdpEval(shell.webSocketDebuggerUrl, `document.querySelectorAll("#downloads-view .item-row").length`);

  // Trigger ask2 -> Save As returns "cancel" -> download must be canceled cleanly
  await cdpEval(page.webSocketDebuggerUrl, `document.getElementById("ask2").click(); true;`);
  await new Promise((r) => setTimeout(r, 1500));

  const countAfterCancel = await cdpEval(shell.webSocketDebuggerUrl, `document.querySelectorAll("#downloads-view .item-row").length`);
  if (countAfterCancel !== countBeforeCancel) {
    throw new Error(`Canceled Save As unexpectedly added a download entry (${countBeforeCancel} -> ${countAfterCancel})`);
  }
  if (fs.existsSync(path.join(defaultDlDir, "ask-target.bin"))) {
    throw new Error("Canceled Save As unexpectedly wrote a file");
  }

  // Verify deferred tab remained strictly untouched
  if ((hits.get("/deferred-page") || 0) !== 0) {
    throw new Error(`Deferred tab was unexpectedly requested ${hits.get("/deferred-page")} time(s)`);
  }

  console.log(
    `PASS: Advanced downloads verified — live telemetry ("${telemetry.meta}"), pause ("${pausedInfo.pill}") -> resume (1 MiB exact), retry after interruption (0 extra tabs), ask-where-to-save (custom path + cancel), deferred tab untouched.`
  );
} catch (err) {
  console.error("FAIL:", err && err.stack ? err.stack : err);
  process.exitCode = 1;
} finally {
  await cleanup();
}
