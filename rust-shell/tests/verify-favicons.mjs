import http from "node:http";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";

const exePath =
  process.argv[2] ||
  path.resolve(import.meta.dirname, "../target/release/chromanion-shell.exe");

if (!fs.existsSync(exePath)) {
  console.error(`Executable not found: ${exePath}`);
  process.exit(1);
}

// Valid 1x1 blue PNG
const VALID_PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==",
  "base64"
);

// Distinct 1x1 red PNG for private window isolation test
const PRIVATE_PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==",
  "base64"
);

const hits = new Map();
let report = null;

const server = http.createServer((req, res) => {
  const urlPath = (req.url || "/").split("?")[0];
  hits.set(urlPath, (hits.get(urlPath) || 0) + 1);

  if (req.method === "POST" && urlPath === "/favicon-report") {
    let body = "";
    req.on("data", (c) => (body += c));
    req.on("end", () => {
      report = JSON.parse(body);
      res.writeHead(200, {
        "Access-Control-Allow-Origin": "*",
        "Content-Type": "application/json",
      });
      res.end('{"ok":true}');
    });
    return;
  }

  if (req.method === "OPTIONS") {
    res.writeHead(204, {
      "Access-Control-Allow-Origin": "*",
      "Access-Control-Allow-Headers": "Content-Type",
      "Access-Control-Allow-Methods": "POST, GET, OPTIONS",
    });
    res.end();
    return;
  }

  if (urlPath === "/icon.png" || urlPath === "/deferred-icon.png") {
    res.writeHead(200, {
      "Content-Type": "image/png",
      "Cache-Control": "no-store",
    });
    res.end(VALID_PNG);
    return;
  }

  if (urlPath === "/private-icon.png") {
    res.writeHead(200, {
      "Content-Type": "image/png",
      "Cache-Control": "no-store",
    });
    res.end(PRIVATE_PNG);
    return;
  }

  if (urlPath === "/page-with-icon") {
    res.writeHead(200, {
      "Content-Type": "text/html; charset=utf-8",
      "Cache-Control": "no-store",
    });
    res.end(
      `<!doctype html><html><head><title>Favicon Page</title><link rel="icon" type="image/png" href="/icon.png"></head><body><h1>Hello Favicon</h1></body></html>`
    );
    return;
  }

  if (urlPath === "/deferred-page") {
    res.writeHead(200, {
      "Content-Type": "text/html; charset=utf-8",
      "Cache-Control": "no-store",
    });
    res.end(
      `<!doctype html><html><head><title>Deferred</title><link rel="icon" type="image/png" href="/deferred-icon.png"></head><body><h1>Deferred</h1></body></html>`
    );
    return;
  }

  if (urlPath === "/private-page") {
    res.writeHead(200, {
      "Content-Type": "text/html; charset=utf-8",
      "Cache-Control": "no-store",
    });
    res.end(
      `<!doctype html><html><head><title>Private Favicon</title><link rel="icon" type="image/png" href="/private-icon.png"></head><body><h1>Private</h1></body></html>`
    );
    return;
  }

  res.writeHead(404);
  res.end();
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const { port } = server.address();
const base = `http://127.0.0.1:${port}`;
// Second origin pointing to same local server for private isolation verification
const privBase = `http://localhost:${port}`;

const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-favicon-verify-"));
const dataDir = path.join(tmpDir, "data");
const extDir = path.join(tmpDir, "fav-ext");
fs.mkdirSync(extDir, { recursive: true });

fs.writeFileSync(
  path.join(extDir, "manifest.json"),
  JSON.stringify(
    {
      manifest_version: 3,
      name: "Favicon Verifier",
      version: "1.0",
      permissions: ["tabs"],
      host_permissions: [`${base}/*`, `${privBase}/*`],
      background: { service_worker: "worker.js" },
    },
    null,
    2
  )
);

fs.writeFileSync(
  path.join(extDir, "worker.js"),
  `
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
(async () => {
  try {
    // Open a focused normal window with a page that has a PNG favicon
    const normWin = await chrome.windows.create({
      url: "${base}/page-with-icon",
      focused: true,
    });
    const normTabId = normWin.tabs[0].id;

    // Also add a strictly deferred background tab
    const bgTab = await chrome.tabs.create({
      windowId: normWin.id,
      url: "${base}/deferred-page",
      active: false,
    });

    // Wait for WebView2 FaviconChanged + GetFavicon to report favIconUrl
    let normTab = null;
    for (let i = 0; i < 40; i++) {
      await sleep(150);
      normTab = await chrome.tabs.get(normTabId);
      if (normTab && normTab.favIconUrl) break;
    }

    // Open a private window on a distinct origin (localhost) to verify memory-only storage
    const privWin = await chrome.windows.create({
      incognito: true,
      url: "${privBase}/private-page",
      focused: true,
    });
    const privTabId = privWin.tabs[0].id;
    let privTab = null;
    for (let i = 0; i < 40; i++) {
      await sleep(150);
      privTab = await chrome.tabs.get(privTabId);
      if (privTab && privTab.favIconUrl) break;
    }

    await chrome.windows.remove(privWin.id);
    await sleep(300);

    await fetch("${base}/favicon-report", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        ok: true,
        normTabId,
        normFavIconUrl: normTab && normTab.favIconUrl || null,
        bgTabDiscarded: bgTab && bgTab.discarded,
        privFavIconUrl: privTab && privTab.favIconUrl || null,
      }),
    });
  } catch (err) {
    await fetch("${base}/favicon-report", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ ok: false, error: String(err && err.stack || err) }),
    });
  }
})();
`
);

const child = spawn(exePath, [], {
  env: {
    ...process.env,
    CHROMANION_SHELL_DATA_DIR: dataDir,
    CHROMANION_SHELL_LOAD_EXTENSION: extDir,
    CHROMANION_SHELL_HEADLESS: process.env.CHROMANION_SHELL_HEADLESS ?? "1",
  },
  stdio: "inherit",
});

const deadline = Date.now() + 18_000;
while (Date.now() < deadline && !report) {
  await new Promise((r) => setTimeout(r, 150));
}
await new Promise((r) => setTimeout(r, 400));

child.kill();
await new Promise((r) => child.once("exit", r));
server.close();
await new Promise((r) => setTimeout(r, 400));

const indexPath = path.join(dataDir, "favicons", "index.json");
const sessionPath = path.join(dataDir, "session.json");
let indexJson = null;
let sessionJson = null;
let pngValid = false;
let pngFiles = [];

if (fs.existsSync(indexPath)) {
  try {
    indexJson = JSON.parse(fs.readFileSync(indexPath, "utf8"));
  } catch (_) {}
}
if (fs.existsSync(sessionPath)) {
  try {
    sessionJson = JSON.parse(fs.readFileSync(sessionPath, "utf8"));
  } catch (_) {}
}
const favDir = path.join(dataDir, "favicons");
if (fs.existsSync(favDir)) {
  pngFiles = fs.readdirSync(favDir).filter((f) => f.endsWith(".png"));
}
const normKey = indexJson?.origins?.[base] || null;
if (normKey) {
  const pngPath = path.join(favDir, `${normKey}.png`);
  if (fs.existsSync(pngPath)) {
    const buf = fs.readFileSync(pngPath);
    pngValid =
      buf.length >= 8 &&
      buf[0] === 0x89 &&
      buf[1] === 0x50 &&
      buf[2] === 0x4e &&
      buf[3] === 0x47;
  }
}

try {
  fs.rmSync(tmpDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
} catch (_) {}

console.log("Favicon report:", JSON.stringify(report));
console.log("HTTP hits:", JSON.stringify(Object.fromEntries(hits.entries())));
console.log("Persisted index:", JSON.stringify(indexJson), "pngFiles:", pngFiles, "pngValid:", pngValid);

const errors = [];
if (!report || !report.ok) errors.push(`Report failed: ${JSON.stringify(report)}`);
if ((hits.get("/page-with-icon") || 0) < 1) errors.push("Normal page did not load");
if ((hits.get("/icon.png") || 0) < 1) errors.push("Normal favicon /icon.png was never fetched");
if ((hits.get("/deferred-page") || 0) !== 0) errors.push("Deferred tab unexpectedly loaded");
if ((hits.get("/deferred-icon.png") || 0) !== 0) errors.push("Deferred favicon unexpectedly fetched");
if (report?.normFavIconUrl !== `${base}/icon.png`) {
  errors.push(`Expected normFavIconUrl '${base}/icon.png', got '${report?.normFavIconUrl}'`);
}
if (report?.privFavIconUrl !== `${privBase}/private-icon.png`) {
  errors.push(`Expected privFavIconUrl '${privBase}/private-icon.png', got '${report?.privFavIconUrl}'`);
}
if (!normKey) errors.push("favicons/index.json missing normal origin mapping");
if (indexJson?.origins?.[privBase]) {
  errors.push("LEAK! Private window origin was persisted in favicons/index.json!");
}
if (pngFiles.length !== 1) {
  errors.push(`Expected exactly 1 persisted PNG file (normal only), got ${pngFiles.length}: ${pngFiles}`);
}
if (!pngValid) errors.push("Persisted normal favicon PNG is missing or invalid");

const persistedTabs = (sessionJson?.windows || [])
  .flatMap((w) => w.workspaces || [])
  .flatMap((ws) => ws.tabs || []);
const savedNormTab = persistedTabs.find((t) => t.id === report?.normTabId);
if (!savedNormTab || savedNormTab.favicon_key !== normKey) {
  errors.push(`session.json did not persist tab.favicon_key=${normKey} (got ${JSON.stringify(savedNormTab)})`);
}

if (errors.length > 0) {
  console.error("FAIL:", errors.join("; "));
  process.exit(1);
}

console.log(
  "PASS: Real WebView2 captured normal & private favicons via ICoreWebView2_15, persisted normal PNG & session.json favicon_key, isolated private favicon from disk, and kept deferred tab at 0 requests!"
);
