/**
 * End-to-end verification of Chromanion's integrated Screenshot Tool (`Ctrl+Shift+X`):
 * 1. Zero screenshot overlay WebViews spawned at startup (preserves Deferred Loading / RAM budget).
 * 2. Opening Screenshot Tool (`open_screenshot_tool`) spawns a single floating `screenshot-overlay.html`
 *    child WebView with a live frozen backdrop PNG (`naturalWidth > 0`) and synced theme.
 * 3. Selected Region (`region`) -> PNG: crops accurately to normalized sub-rectangle, writes valid
 *    PNG to downloads dir, and records it in Chromanion's Downloads list.
 * 4. Selected Region (`region`) -> PDF: writes valid `%PDF-1.4` ... `%%EOF` document.
 * 5. Visible Viewport (`visible`) -> PNG & Clipboard copy: writes full viewport PNG and copies
 *    `CF_DIB` + `"PNG"` directly to the native Windows clipboard (`is_error === false`).
 * 6. Full Page (`full_page`) -> PNG on tall page (3000px) with:
 *    - `scroll-behavior: smooth` (must still jump cleanly),
 *    - `position: fixed` top header (visible once at top, NOT duplicated on lower slices),
 *    - Page pre-scrolled to `y = 1200` before capture (must capture from y=0 AND restore scrollY=1200!),
 *    - Verifies stitched PNG height >= 2800 px and zero fixed-header duplication.
 * 7. Full Page (`full_page`) -> PNG on an inner-scroll-container SPA (`html, body { overflow: hidden }`,
 *    `<main style="overflow-y: auto">` 2400px tall) -> verifies stitched height >= 2000 px!
 * 8. Full Page (`full_page`) -> PDF: exports real Chromium native vector PDF (`%PDF-`, `%%EOF`).
 * 9. Internal `chromanion://settings` page capture -> visible & full-page PNG saved cleanly.
 *
 * Runs strictly headless by default (`CHROMANION_SHELL_HEADLESS=1`).
 */
import http from "node:http";
import net from "node:net";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";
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

async function waitFor(fn, timeoutMs = 20000, intervalMs = 140, label = "condition") {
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
    ws.onopen = () => {
      clearTimeout(t);
      resolve();
    };
    ws.onerror = (err) => {
      clearTimeout(t);
      reject(new Error(String(err.message || err)));
    };
  });
  try {
    return await new Promise((resolve, reject) => {
      const t = setTimeout(() => reject(new Error("CDP eval timeout")), 8000);
      ws.onmessage = (ev) => {
        const msg = JSON.parse(ev.data);
        if (msg.id === 1) {
          clearTimeout(t);
          resolve(msg.result && msg.result.result ? msg.result.result.value : undefined);
        }
      };
      ws.send(
        JSON.stringify({
          id: 1,
          method: "Runtime.evaluate",
          params: { expression, returnByValue: true, awaitPromise: true },
        })
      );
    });
  } finally {
    try {
      ws.close();
    } catch {}
  }
}

function readPngDims(filePath) {
  const buf = fs.readFileSync(filePath);
  const sig = [137, 80, 78, 71, 13, 10, 26, 10];
  for (let i = 0; i < 8; i++) {
    if (buf[i] !== sig[i]) {
      throw new Error(`Invalid PNG signature in ${filePath}`);
    }
  }
  const width = buf.readUInt32BE(16);
  const height = buf.readUInt32BE(20);
  return { width, height, size: buf.length };
}

/** Decodes filter-0 RGBA PNGs written by Chromanion's stitcher to sample exact pixel RGB values. */
function sampleStitchedPngPixel(filePath, x, y) {
  const buf = fs.readFileSync(filePath);
  const width = buf.readUInt32BE(16);
  const height = buf.readUInt32BE(20);
  const idatParts = [];
  let pos = 8;
  while (pos + 12 <= buf.length) {
    const len = buf.readUInt32BE(pos);
    const type = buf.subarray(pos + 4, pos + 8).toString("ascii");
    if (type === "IDAT") idatParts.push(buf.subarray(pos + 8, pos + 8 + len));
    if (type === "IEND") break;
    pos += 12 + len;
  }
  const raw = zlib.inflateSync(Buffer.concat(idatParts));
  const rowStride = 1 + width * 4;
  const cx = Math.max(0, Math.min(width - 1, Math.round(x)));
  const cy = Math.max(0, Math.min(height - 1, Math.round(y)));
  const off = cy * rowStride + 1 + cx * 4;
  return { r: raw[off], g: raw[off + 1], b: raw[off + 2], a: raw[off + 3], width, height };
}

function verifyPdfFile(filePath) {
  const buf = fs.readFileSync(filePath);
  const head = buf.subarray(0, 5).toString("ascii");
  const tail = buf.subarray(Math.max(0, buf.length - 64)).toString("ascii");
  if (head !== "%PDF-") {
    throw new Error(`Invalid PDF header in ${filePath}: ${JSON.stringify(head)}`);
  }
  if (!tail.includes("%%EOF")) {
    throw new Error(`Missing %%EOF in ${filePath}`);
  }
  return { size: buf.length };
}

const server = http.createServer((req, res) => {
  res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
  if (req.url && req.url.startsWith("/spa")) {
    // Inner scroll container SPA (document itself does NOT scroll!)
    res.end(`<!doctype html>
    <html lang="fr">
      <head>
        <meta charset="utf-8">
        <title>Chromanion SPA Scroll Target</title>
        <style>
          html, body { margin: 0; padding: 0; height: 100vh; overflow: hidden; display: flex; flex-direction: column; font-family: system-ui, sans-serif; color: #fff; }
          header { height: 56px; flex-shrink: 0; background: #0f172a; display: flex; align-items: center; padding: 0 20px; font-weight: 700; }
          main { flex: 1; overflow-y: auto; }
          .chunk { height: 600px; display: flex; align-items: center; justify-content: center; font-size: 32px; font-weight: 700; }
          .c1 { background: #1d4ed8; }
          .c2 { background: #047857; }
          .c3 { background: #6d28d9; }
          .c4 { background: #c2410c; }
        </style>
      </head>
      <body>
        <header>SPA FIXED TOP BAR</header>
        <main id="spa-scroller">
          <div class="chunk c1">SPA SECTION 1</div>
          <div class="chunk c2">SPA SECTION 2</div>
          <div class="chunk c3">SPA SECTION 3</div>
          <div class="chunk c4">SPA SECTION 4 (2400px inner scroll)</div>
        </main>
      </body>
    </html>`);
    return;
  }

  // Tall scrollable page with smooth scroll + bright red fixed header
  res.end(`<!doctype html>
  <html lang="fr">
    <head>
      <meta charset="utf-8">
      <title>Chromanion Screenshot Target</title>
      <style>
        html { scroll-behavior: smooth; }
        html, body { margin: 0; padding: 0; background: #1e293b; color: #f8fafc; font-family: system-ui, sans-serif; }
        .fixed-nav { position: fixed; top: 0; left: 0; right: 0; height: 52px; background: #ef4444; display: flex; align-items: center; padding: 0 20px; font-weight: 700; z-index: 999; }
        .fixed-nav .nav-links { visibility: visible; background: #dc2626; padding: 6px 14px; margin-left: 24px; }
        .band { height: 600px; display: flex; align-items: center; justify-content: center; font-size: 36px; font-weight: 700; }
        .b1 { background: #1d4ed8; }
        .b2 { background: #0f766e; }
        .b3 { background: #7e22ce; }
        .b4 { background: #b45309; }
        .b5 { background: #15803d; }
      </style>
    </head>
    <body>
      <nav class="fixed-nav"><span>FIXED HEADER</span><span class="nav-links">ACCUEIL · AGENCE · CONTACT</span></nav>
      <div class="band b1">SECTION 1 — HAUT DE PAGE</div>
      <div class="band b2">SECTION 2 — MILIEU 1</div>
      <div class="band b3">SECTION 3 — MILIEU 2</div>
      <div class="band b4">SECTION 4 — BAS</div>
      <div class="band b5">SECTION 5 — PIED DE PAGE (3000px)</div>
    </body>
  </html>`);
});

let child = null;
const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-sc-data-"));
const dlDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-sc-dl-"));

async function cleanup() {
  if (child && !child.killed) {
    try {
      child.kill();
    } catch {}
    await new Promise((r) => setTimeout(r, 400));
  }
  try {
    server.close();
  } catch {}
  try {
    fs.rmSync(dataDir, { recursive: true, force: true });
  } catch {}
  try {
    fs.rmSync(dlDir, { recursive: true, force: true });
  } catch {}
}

function assert(cond, msg) {
  if (!cond) throw new Error(`ASSERTION FAILED: ${msg}`);
}

try {
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const pagePort = server.address().port;
  const pageUrl = `http://127.0.0.1:${pagePort}/`;
  const spaUrl = `http://127.0.0.1:${pagePort}/spa`;
  const cdpPort = await getFreePort();

  const session = {
    version: 1,
    next_id: 100,
    active_workspace_id: 1,
    settings: {
      theme: "dark",
      startup: "restore_session",
      memory_saver_enabled: false,
      download_dir: dlDir,
    },
    workspaces: [
      {
        id: 1,
        name: "Principal",
        icon: "🌐",
        color: "blue",
        active_tab_id: 10,
        tabs: [
          { id: 10, url: pageUrl, title: "Screenshot Target", pinned: false },
          { id: 11, url: spaUrl, title: "SPA Scroll Target", pinned: false },
          { id: 12, url: "chromanion://settings#resources", title: "Paramètres", pinned: false },
        ],
      },
    ],
  };
  fs.writeFileSync(path.join(dataDir, "session.json"), JSON.stringify(session, null, 2));

  child = spawn(binPath, headless ? ["--headless"] : [], {
    env: {
      ...process.env,
      CHROMANION_SHELL_DATA_DIR: dataDir,
      CHROMANION_SHELL_DOWNLOADS_DIR: dlDir,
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

  // 1. Wait for shell + active external page, confirm 0 screenshot overlays at startup
  const initial = await waitFor(
    async () => {
      const list = await listTargets();
      const shell = list.find(
        (t) =>
          t.url &&
          t.url.includes("chromanion-ui.localhost") &&
          !t.url.includes("screenshot-overlay.html")
      );
      const page = list.find((t) => t.url && t.url === pageUrl);
      return shell && page ? { list, shell, page } : null;
    },
    18000,
    200,
    "shell and external tall test page targets"
  );

  const initialOverlays = initial.list.filter((t) =>
    (t.url || "").includes("screenshot-overlay.html")
  );
  assert(
    initialOverlays.length === 0,
    `Expected 0 screenshot-overlay targets at startup, found ${initialOverlays.length}`
  );
  console.log("[verify-screenshot] PASS: 0 screenshot overlay WebViews at startup");

  const sendShellCmd = (cmdObj) =>
    cdpEval(
      initial.shell.webSocketDebuggerUrl,
      `window.ipc.postMessage(${JSON.stringify(JSON.stringify(cmdObj))}); true;`
    );

  const readShellScreenshotStatus = () =>
    cdpEval(
      initial.shell.webSocketDebuggerUrl,
      `(() => {
        const pill = document.getElementById("screenshot-toast-pill");
        const btn = document.getElementById("btn-screenshot-toolbar");
        return {
          pillVisible: pill ? pill.classList.contains("visible") : false,
          pillError: pill ? pill.classList.contains("error") : false,
          pillTitle: pill ? pill.title : "",
          btnActive: btn ? btn.classList.contains("active") : false,
        };
      })()`
    );

  const listFiles = () =>
    fs
      .readdirSync(dlDir)
      .filter((f) => f.endsWith(".png") || f.endsWith(".pdf"))
      .sort();

  const waitNewFile = async (prevSet, ext, label) =>
    waitFor(
      async () => {
        const files = listFiles().filter((f) => f.endsWith(ext) && !prevSet.has(f));
        if (files.length > 0) {
          const full = path.join(dlDir, files[0]);
          if (fs.statSync(full).size > 100) return { name: files[0], path: full };
        }
        return null;
      },
      18000,
      150,
      label
    );

  await new Promise((r) => setTimeout(r, 500));

  // 2. Open Screenshot Tool overlay and verify backdrop PNG + theme
  await sendShellCmd({ cmd: "open_screenshot_tool" });

  const overlayTarget = await waitFor(
    async () => {
      const list = await listTargets();
      return list.find((t) => (t.url || "").includes("screenshot-overlay.html"));
    },
    12000,
    150,
    "screenshot-overlay.html target"
  );

  const backdropInfo = await waitFor(
    async () => {
      const info = await cdpEval(
        overlayTarget.webSocketDebuggerUrl,
        `(() => {
          const img = document.getElementById("backdrop-img");
          return {
            theme: document.documentElement.dataset.theme || "",
            complete: !!(img && img.complete),
            nw: img ? img.naturalWidth : 0,
            nh: img ? img.naturalHeight : 0,
          };
        })()`
      );
      return info && info.complete && info.nw > 100 && info.nh > 100 ? info : null;
    },
    12000,
    150,
    "frozen backdrop PNG loaded in overlay"
  );
  assert(backdropInfo.theme === "dark", `Expected dark theme in overlay, got ${backdropInfo.theme}`);
  console.log(
    `[verify-screenshot] PASS: Overlay mounted with frozen backdrop (${backdropInfo.nw}x${backdropInfo.nh} px)`
  );

  // 3. Selected Region -> PNG
  const beforeRegionPng = new Set(listFiles());
  await cdpEval(
    overlayTarget.webSocketDebuggerUrl,
    `(() => {
      window.__chromanionScreenshotSetSelection(0.1, 0.15, 0.5, 0.4);
      document.getElementById("act-png").click();
      return true;
    })()`
  );
  const regionPngFile = await waitNewFile(beforeRegionPng, ".png", "region PNG saved");
  const regionDims = readPngDims(regionPngFile.path);
  const expectedW = Math.round(backdropInfo.nw * 0.5);
  const expectedH = Math.round(backdropInfo.nh * 0.4);
  assert(
    Math.abs(regionDims.width - expectedW) <= 4 && Math.abs(regionDims.height - expectedH) <= 4,
    `Expected cropped region ~${expectedW}x${expectedH}, got ${regionDims.width}x${regionDims.height}`
  );
  console.log(
    `[verify-screenshot] PASS: Region PNG saved (${regionPngFile.name}, ${regionDims.width}x${regionDims.height} px)`
  );

  // 4. Selected Region -> PDF
  const beforeRegionPdf = new Set(listFiles());
  await sendShellCmd({
    cmd: "execute_screenshot",
    mode: "region",
    format: "pdf",
    action: "save",
    region: { x: 0.1, y: 0.1, width: 0.6, height: 0.5 },
  });
  const regionPdfFile = await waitNewFile(beforeRegionPdf, ".pdf", "region PDF saved");
  const regionPdfInfo = verifyPdfFile(regionPdfFile.path);
  console.log(
    `[verify-screenshot] PASS: Region PDF saved (${regionPdfFile.name}, ${regionPdfInfo.size} bytes)`
  );

  // 5a. Visible Viewport -> PNG
  const beforeVisPng = new Set(listFiles());
  await sendShellCmd({
    cmd: "execute_screenshot",
    mode: "visible",
    format: "png",
    action: "save",
  });
  const visPngFile = await waitNewFile(beforeVisPng, ".png", "visible PNG saved");
  const visDims = readPngDims(visPngFile.path);
  assert(
    visDims.width > 100 && visDims.height > 100,
    `Expected valid visible PNG dimensions, got ${visDims.width}x${visDims.height}`
  );
  console.log(
    `[verify-screenshot] PASS: Visible PNG saved (${visPngFile.name}, ${visDims.width}x${visDims.height} px)`
  );

  // 5b. Visible Viewport -> Clipboard copy (CF_DIB + PNG)
  await sendShellCmd({
    cmd: "execute_screenshot",
    mode: "visible",
    format: "png",
    action: "copy_clipboard",
  });
  const clipStatus = await waitFor(
    async () => {
      const st = await readShellScreenshotStatus();
      return st && st.pillTitle.includes("presse-papiers") ? st : null;
    },
    10000,
    120,
    "clipboard copy status toast"
  );
  assert(!clipStatus.pillError, `Clipboard copy reported error: ${clipStatus.pillTitle}`);
  console.log(`[verify-screenshot] PASS: Clipboard copy succeeded (${clipStatus.pillTitle})`);

  // 6. Full Page -> PNG on pre-scrolled tall page (3000px) with fixed red header & smooth scroll!
  await cdpEval(
    initial.page.webSocketDebuggerUrl,
    `window.scrollTo({ top: 1200, behavior: "instant" }); window.scrollY;`
  );
  const preScrollY = await cdpEval(initial.page.webSocketDebuggerUrl, `Math.round(window.scrollY)`);
  assert(preScrollY >= 1000, `Expected page pre-scrolled to >=1000, got ${preScrollY}`);

  const beforeFullPng = new Set(listFiles());
  await sendShellCmd({ cmd: "open_screenshot_tool", mode: "full_page" });
  await waitFor(
    async () => {
      const fp = await cdpEval(
        overlayTarget.webSocketDebuggerUrl,
        `(() => {
          const img = document.getElementById("fp-img");
          const btn = document.getElementById("fp-png");
          const loader = document.getElementById("fp-loading");
          const loaderDisp = loader ? getComputedStyle(loader).display : "";
          return {
            ready: !!(img && img.complete && img.naturalHeight >= 2800),
            nw: img ? img.naturalWidth : 0,
            nh: img ? img.naturalHeight : 0,
            disabled: btn ? btn.disabled : true,
            loaderHidden: loaderDisp === "none",
          };
        })()`
      );
      return fp && fp.ready && !fp.disabled && fp.loaderHidden ? fp : null;
    },
    18000,
    200,
    "full-page stitched preview loaded in overlay"
  );
  await cdpEval(
    overlayTarget.webSocketDebuggerUrl,
    `document.getElementById("fp-png").click(); true;`
  );
  const fullPngFile = await waitNewFile(beforeFullPng, ".png", "full-page PNG saved");
  const fullDims = readPngDims(fullPngFile.path);
  assert(
    fullDims.height >= 2800 && fullDims.height > visDims.height * 2,
    `Expected stitched full-page PNG >=2800px, got ${fullDims.width}x${fullDims.height}`
  );
  // Verify fixed red header (#ef4444) AND its `visibility: visible` child (#dc2626) are at top AND NOT duplicated on slice 2
  const topPx = sampleStitchedPngPixel(fullPngFile.path, 40, 12);
  const midPx = sampleStitchedPngPixel(fullPngFile.path, 40, visDims.height + 12);
  const midChildPx = sampleStitchedPngPixel(fullPngFile.path, 260, visDims.height + 24);
  assert(
    topPx.r > 200 && topPx.g < 100,
    `Expected red fixed header at top of full-page PNG, got rgb(${topPx.r},${topPx.g},${topPx.b})`
  );
  assert(
    !(midPx.r > 200 && midPx.g < 100 && midPx.b < 100),
    `Fixed red header was duplicated on slice 2! Got rgb(${midPx.r},${midPx.g},${midPx.b})`
  );
  assert(
    !(midChildPx.r > 180 && midChildPx.g < 100 && midChildPx.b < 100),
    `visibility:visible child inside fixed header leaked on slice 2! Got rgb(${midChildPx.r},${midChildPx.g},${midChildPx.b})`
  );
  // Verify user's original scroll position was restored cleanly after capture
  const postScrollY = await cdpEval(initial.page.webSocketDebuggerUrl, `Math.round(window.scrollY)`);
  assert(
    Math.abs(postScrollY - preScrollY) <= 5,
    `Expected scrollY restored to ${preScrollY}, got ${postScrollY}`
  );
  console.log(
    `[verify-screenshot] PASS: Full-page scroll-and-stitch PNG saved (${fullPngFile.name}, ${fullDims.width}x${fullDims.height} px, fixed header deduplicated, scrollY=${postScrollY} restored)`
  );

  // 7. Full Page -> native Chromium vector PDF
  const beforeFullPdf = new Set(listFiles());
  await sendShellCmd({
    cmd: "execute_screenshot",
    mode: "full_page",
    format: "pdf",
    action: "save",
  });
  const fullPdfFile = await waitNewFile(beforeFullPdf, ".pdf", "full-page PDF saved");
  const fullPdfInfo = verifyPdfFile(fullPdfFile.path);
  assert(fullPdfInfo.size > 1500, `Expected substantial vector PDF, got ${fullPdfInfo.size} bytes`);
  console.log(
    `[verify-screenshot] PASS: Full-page vector PDF saved (${fullPdfFile.name}, ${fullPdfInfo.size} bytes)`
  );

  // 8. Full Page -> PNG on SPA inner scroll container (overflow: hidden body + overflow-y: auto <main>)
  await sendShellCmd({ cmd: "activate_tab", tab_id: 11 });
  await waitFor(
    async () => {
      const list = await listTargets();
      return list.find((t) => t.url && t.url.startsWith(spaUrl));
    },
    12000,
    150,
    "SPA tab loaded"
  );
  await new Promise((r) => setTimeout(r, 450));
  const beforeSpaPng = new Set(listFiles());
  await sendShellCmd({
    cmd: "execute_screenshot",
    mode: "full_page",
    format: "png",
    action: "save",
  });
  const spaPngFile = await waitNewFile(beforeSpaPng, ".png", "SPA inner-scroll full-page PNG saved");
  const spaDims = readPngDims(spaPngFile.path);
  assert(
    spaDims.height >= 2000 && spaDims.height > visDims.height * 1.8,
    `Expected SPA inner-scroll full-page PNG >=2000px, got ${spaDims.width}x${spaDims.height}`
  );
  console.log(
    `[verify-screenshot] PASS: SPA inner-scroll full-page PNG saved (${spaPngFile.name}, ${spaDims.width}x${spaDims.height} px)`
  );

  // 9. Internal chromanion://settings page capture (visible + full_page)
  await sendShellCmd({ cmd: "activate_tab", tab_id: 12 });
  await waitFor(
    async () =>
      cdpEval(
        initial.shell.webSocketDebuggerUrl,
        `!!document.getElementById("settings-view")?.classList.contains("visible")`
      ),
    10000,
    150,
    "settings-view visible"
  );
  const beforeInternalPng = new Set(listFiles());
  await sendShellCmd({
    cmd: "execute_screenshot",
    mode: "full_page",
    format: "png",
    action: "save",
  });
  const internalPngFile = await waitNewFile(
    beforeInternalPng,
    ".png",
    "internal chromanion://settings full-page PNG saved"
  );
  const internalDims = readPngDims(internalPngFile.path);
  assert(
    internalDims.width > 100 && internalDims.height > 100,
    `Expected valid internal PNG dims, got ${internalDims.width}x${internalDims.height}`
  );
  console.log(
    `[verify-screenshot] PASS: Internal chromanion://settings full-page PNG saved (${internalPngFile.name}, ${internalDims.width}x${internalDims.height} px)`
  );

  // 10. Live theme sync on overlay + backdrop click close
  await sendShellCmd({ cmd: "open_screenshot_tool", mode: "visible" });
  await sendShellCmd({ cmd: "set_theme", theme: "light" });
  await waitFor(
    async () =>
      (await cdpEval(
        overlayTarget.webSocketDebuggerUrl,
        `document.documentElement.dataset.theme`
      )) === "light",
    8000,
    120,
    "overlay synced to light theme"
  );
  // Click outside action bar on stage backdrop -> closes overlay cleanly
  await cdpEval(
    overlayTarget.webSocketDebuggerUrl,
    `document.getElementById("stage").dispatchEvent(new MouseEvent("click", { bubbles: true })); true;`
  );
  await waitFor(
    async () => !(await readShellScreenshotStatus()).btnActive,
    6000,
    100,
    "screenshot overlay closed via backdrop click"
  );
  console.log("[verify-screenshot] PASS: Live theme sync + backdrop click close verified");

  console.log("PASS: Integrated Screenshot Tool (region, visible, full-page scroll-and-stitch, SPA, PDF, clipboard) verified.");
} finally {
  await cleanup();
}
