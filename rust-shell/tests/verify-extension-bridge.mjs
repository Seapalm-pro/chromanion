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

const hits = new Map();
let extReport = null;

const server = http.createServer((req, res) => {
  const urlPath = (req.url || "/").split("?")[0];
  hits.set(urlPath, (hits.get(urlPath) || 0) + 1);

  if (req.method === "POST" && urlPath === "/ext-report") {
    let body = "";
    req.on("data", (c) => (body += c));
    req.on("end", () => {
      try {
        extReport = JSON.parse(body);
      } catch (e) {
        extReport = { parseError: String(e), raw: body };
      }
      res.writeHead(200, { "Access-Control-Allow-Origin": "*", "Content-Type": "application/json" });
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

  res.writeHead(200, { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store" });
  res.end(`<!doctype html><title>${urlPath}</title><h1>${urlPath}</h1>`);
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const { port } = server.address();
const base = `http://127.0.0.1:${port}`;

const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-ext-bridge-test-"));
const dataDir = path.join(tmpDir, "data");
const extDir = path.join(tmpDir, "test-ext");
fs.mkdirSync(path.join(extDir, "_metadata"), { recursive: true });
fs.writeFileSync(path.join(extDir, "_metadata", "verified_contents.json"), "{}");

fs.writeFileSync(
  path.join(extDir, "manifest.json"),
  JSON.stringify(
    {
      manifest_version: 3,
      name: "Chromanion Extension Self-Test",
      version: "1.2",
      permissions: ["tabs", "tabGroups", "sessions", "bookmarks", "history", "downloads", "storage"],
      host_permissions: [`${base}/*`],
      action: { default_title: "SelfTest" },
      commands: {
        autofill_login: {
          suggested_key: { default: "Ctrl+Shift+L" },
          description: "Auto-fill credentials",
        },
      },
      background: { service_worker: "worker.js" },
    },
    null,
    2
  )
);

fs.writeFileSync(
  path.join(extDir, "worker.js"),
  `
(async () => {
  try {
    const initialTabs = await chrome.tabs.query({ currentWindow: true });
    const groups = await chrome.tabGroups.query({});
    const bgTab = await chrome.tabs.create({ url: "${base}/deferred-by-ext", active: false });
    const fgTab = await chrome.tabs.create({ url: "${base}/active-by-ext", active: true });
    const activeTabs = await chrome.tabs.query({ active: true, windowId: chrome.windows.WINDOW_ID_CURRENT });

    // Array URL filter + discarded filter
    const urlArrayMatch = await chrome.tabs.query({ url: ["${base}/deferred-*", "${base}/active-*"] });
    const discardedTabs = await chrome.tabs.query({ discarded: true });

    // Global vs per-tab badge isolation
    await chrome.action.setBadgeText({ text: "OK" });
    await chrome.action.setBadgeText({ text: "7", tabId: fgTab.id });
    const badge = await chrome.action.getBadgeText({});
    const fgBadge = await chrome.action.getBadgeText({ tabId: fgTab.id });
    const bgBadge = await chrome.action.getBadgeText({ tabId: bgTab.id });

    // Window & commands & management & storage.session
    const win = await chrome.windows.getCurrent({ populate: true });
    const winByConst = await chrome.windows.get(chrome.windows.WINDOW_ID_CURRENT);
    const cmds = await chrome.commands.getAll();
    const selfInfo = await chrome.management.getSelf();
    await chrome.storage.session.set({ probe: 42 });
    const sessData = await chrome.storage.session.get("probe");

    // Bookmarks & History bridge
    const bm = await chrome.bookmarks.create({ title: "Chromanion Test BM", url: "${base}/bm-target" });
    const bmHits = await chrome.bookmarks.search("Chromanion Test BM");
    await chrome.bookmarks.remove(bm.id);
    await chrome.history.addUrl({ url: "${base}/hist-target" });
    const histHits = await chrome.history.search({ text: "hist-target" });

    // Zoom API
    await chrome.tabs.setZoom(fgTab.id, 1.25);
    const zoomVal = await chrome.tabs.getZoom(fgTab.id);

    await fetch("${base}/ext-report", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        ok: true,
        initialTabCount: initialTabs.length,
        groupCount: groups.length,
        firstGroupTitle: groups[0] && groups[0].title,
        bgTabId: bgTab && bgTab.id,
        bgTabDiscarded: bgTab && bgTab.discarded,
        fgTabId: fgTab && fgTab.id,
        activeTabUrl: activeTabs[0] && activeTabs[0].url,
        urlArrayMatchCount: urlArrayMatch.length,
        discardedCount: discardedTabs.length,
        badge,
        fgBadge,
        bgBadge,
        windowTabCount: win && win.tabs && win.tabs.length,
        windowIdMatchesConst: win && winByConst && win.id === winByConst.id,
        commandCount: cmds.length,
        firstCommandName: cmds[0] && cmds[0].name,
        selfVersion: selfInfo && selfInfo.version,
        sessionProbe: sessData && sessData.probe,
        bmSearchCount: bmHits.length,
        histSearchCount: histHits.length,
        zoomVal,
      }),
    });
  } catch (err) {
    await fetch("${base}/ext-report", {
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

const deadline = Date.now() + 10000;
while (Date.now() < deadline && (!extReport || !(hits.get("/active-by-ext") >= 1))) {
  await new Promise((r) => setTimeout(r, 150));
}
await new Promise((r) => setTimeout(r, 1000));

child.kill();
await new Promise((r) => child.once("exit", r));
server.close();

await new Promise((r) => setTimeout(r, 400));
try {
  fs.rmSync(tmpDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
} catch (_) {}

console.log("Extension report:", JSON.stringify(extReport));
console.log("HTTP hits:", JSON.stringify(Object.fromEntries(hits.entries())));

const errors = [];
if (!extReport || !extReport.ok) errors.push(`Extension report failed: ${JSON.stringify(extReport)}`);
if (extReport?.groupCount < 1 || extReport?.firstGroupTitle !== "Espace principal") {
  errors.push(`Expected workspace tabGroup 'Espace principal', got ${JSON.stringify(extReport)}`);
}
if (extReport?.bgTabDiscarded !== true) errors.push("Background tab created by extension should be deferred/discarded");
if (extReport?.urlArrayMatchCount !== 2) errors.push(`Expected 2 tabs matching URL array filter, got ${extReport?.urlArrayMatchCount}`);
if (extReport?.discardedCount < 1) errors.push(`Expected >=1 discarded tab, got ${extReport?.discardedCount}`);
if (extReport?.badge !== "OK") errors.push(`Expected global badge 'OK', got ${extReport?.badge}`);
if (extReport?.fgBadge !== "7") errors.push(`Expected fg per-tab badge '7', got ${extReport?.fgBadge}`);
if (extReport?.bgBadge !== "OK") errors.push(`Expected bg tab fallback badge 'OK', got ${extReport?.bgBadge}`);
if (extReport?.windowIdMatchesConst !== true) errors.push("WINDOW_ID_CURRENT (-2) did not resolve to current window");
if (extReport?.commandCount < 1 || extReport?.firstCommandName !== "autofill_login") {
  errors.push(`Expected manifest command 'autofill_login', got ${JSON.stringify(extReport)}`);
}
if (extReport?.selfVersion !== "1.2") errors.push(`Expected management.getSelf version '1.2', got ${extReport?.selfVersion}`);
if (extReport?.sessionProbe !== 42) errors.push(`Expected storage.session probe 42, got ${extReport?.sessionProbe}`);
if (extReport?.bmSearchCount < 1) errors.push("chrome.bookmarks create+search failed");
if (extReport?.histSearchCount < 1) errors.push("chrome.history addUrl+search failed");
if (extReport?.zoomVal !== 1.25) errors.push(`Expected tabs zoom 1.25, got ${extReport?.zoomVal}`);
if ((hits.get("/active-by-ext") || 0) < 1) errors.push("Foreground tab created by extension did not load");
if ((hits.get("/deferred-by-ext") || 0) !== 0) errors.push("Deferred background tab created by extension unexpectedly loaded!");

if (errors.length > 0) {
  console.error("FAIL:", errors.join("; "));
  process.exit(1);
}

console.log("PASS: Real MV3 Service Worker validated tabs, tabGroups, per-tab action, windows (-2), bookmarks, history, commands, management, storage.session, zoom, _metadata filtering, and strict deferred loading!");
