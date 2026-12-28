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
let sidePanelPing = null;
let popupPing = null;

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

  if (req.method === "POST" && urlPath === "/sidepanel-ping") {
    let body = "";
    req.on("data", (c) => (body += c));
    req.on("end", () => {
      try {
        sidePanelPing = JSON.parse(body);
      } catch (e) {
        sidePanelPing = { parseError: String(e) };
      }
      res.writeHead(200, { "Access-Control-Allow-Origin": "*", "Content-Type": "application/json" });
      res.end('{"ok":true}');
    });
    return;
  }

  if (req.method === "POST" && urlPath === "/popup-ping") {
    let body = "";
    req.on("data", (c) => (body += c));
    req.on("end", () => {
      try {
        popupPing = JSON.parse(body);
      } catch (e) {
        popupPing = { parseError: String(e) };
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
      permissions: ["tabs", "tabGroups", "sessions", "bookmarks", "history", "downloads", "storage", "contextMenus", "sidePanel"],
      host_permissions: [`${base}/*`],
      action: { default_title: "SelfTest", default_popup: "popup.html" },
      side_panel: { default_path: "panel.html" },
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
  path.join(extDir, "popup.html"),
  `<!doctype html><html><head><meta charset="utf-8"><style>
    html, body { margin: 0; padding: 0; width: 500px; height: 260px; }
  </style></head><body><div style="width:500px;height:260px;">Popup Auto-Resize Test</div>
  <script src="popup.js"></script></body></html>`
);

fs.writeFileSync(
  path.join(extDir, "popup.js"),
  `(async () => {
    const ctxs = await chrome.runtime.getContexts({});
    await new Promise((r) => setTimeout(r, 500));
    await fetch("${base}/popup-ping", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        contextType: ctxs && ctxs[0] && ctxs[0].contextType,
        innerWidth: window.innerWidth,
        innerHeight: window.innerHeight,
      }),
    });
  })();`
);

fs.writeFileSync(
  path.join(extDir, "panel.html"),
  `<!doctype html><html><head><meta charset="utf-8"></head><body><h1>Side Panel Live</h1>
  <script src="panel.js"></script></body></html>`
);

fs.writeFileSync(
  path.join(extDir, "panel.js"),
  `(async () => {
    const ctxs = await chrome.runtime.getContexts({});
    await fetch("${base}/sidepanel-ping", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        contextType: ctxs && ctxs[0] && ctxs[0].contextType,
        loaded: true,
      }),
    });
  })();`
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
    const actionSettings = await chrome.action.getUserSettings();

    // Window & commands & management & storage.session & incognito access
    const win = await chrome.windows.getCurrent({ populate: true });
    const winByConst = await chrome.windows.get(chrome.windows.WINDOW_ID_CURRENT);
    const cmds = await chrome.commands.getAll();
    const selfInfo = await chrome.management.getSelf();
    const incognitoAllowed = await chrome.extension.isAllowedIncognitoAccess();
    await chrome.storage.session.set({ probe: 42 });
    const sessData = await chrome.storage.session.get("probe");

    // chrome.sidePanel API + live panel open
    await chrome.sidePanel.setPanelBehavior({ openPanelOnActionClick: true });
    const spBehavior = await chrome.sidePanel.getPanelBehavior();
    const spOptsDefault = await chrome.sidePanel.getOptions({});
    await chrome.sidePanel.setOptions({ tabId: fgTab.id, path: "panel.html", enabled: true });
    const spOptsTab = await chrome.sidePanel.getOptions({ tabId: fgTab.id });
    await chrome.sidePanel.open({ tabId: fgTab.id });

    // Live popup open + auto-resize verification
    await chrome.action.openPopup();

    // Bookmarks & History bridge
    const bm = await chrome.bookmarks.create({ title: "Chromanion Test BM", url: "${base}/bm-target" });
    const bmHits = await chrome.bookmarks.search("Chromanion Test BM");
    await chrome.bookmarks.remove(bm.id);
    await chrome.history.addUrl({ url: "${base}/hist-target" });
    const histHits = await chrome.history.search({ text: "hist-target" });

    // Zoom API
    await chrome.tabs.setZoom(fgTab.id, 1.25);
    const zoomVal = await chrome.tabs.getZoom(fgTab.id);

    // ContextMenus API (create parent/child/checkbox, update, remove)
    const cmHasItemType = !!(chrome.contextMenus && chrome.contextMenus.ItemType && chrome.contextMenus.ItemType.CHECKBOX === "checkbox");
    const cmParentId = chrome.contextMenus.create({ id: "cm_root", title: "SelfTest Menu", contexts: ["all"] });
    const cmChildId = chrome.contextMenus.create({ id: "cm_child", parentId: "cm_root", title: "Search %s", contexts: ["selection"] });
    const cmCheckId = chrome.contextMenus.create({ id: "cm_chk", parentId: "cm_root", type: "checkbox", title: "Toggle", checked: false, contexts: ["all"] });
    await chrome.contextMenus.update("cm_chk", { checked: true, title: "Toggle Updated" });
    await chrome.contextMenus.remove("cm_child");
    const cmOk = cmHasItemType && cmParentId === "cm_root" && cmChildId === "cm_child" && cmCheckId === "cm_chk";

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
        isOnToolbar: actionSettings && actionSettings.isOnToolbar,
        windowTabCount: win && win.tabs && win.tabs.length,
        windowIdMatchesConst: win && winByConst && win.id === winByConst.id,
        commandCount: cmds.length,
        firstCommandName: cmds[0] && cmds[0].name,
        firstCommandShortcut: cmds[0] && cmds[0].shortcut,
        selfVersion: selfInfo && selfInfo.version,
        incognitoAllowed,
        spOpenOnClick: spBehavior && spBehavior.openPanelOnActionClick,
        spDefaultPath: spOptsDefault && spOptsDefault.path,
        spTabEnabled: spOptsTab && spOptsTab.enabled,
        sessionProbe: sessData && sessData.probe,
        bmSearchCount: bmHits.length,
        histSearchCount: histHits.length,
        zoomVal,
        cmOk,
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

const deadline = Date.now() + 12000;
while (
  Date.now() < deadline &&
  (!extReport || !(hits.get("/active-by-ext") >= 1) || !sidePanelPing || !popupPing)
) {
  await new Promise((r) => setTimeout(r, 150));
}
await new Promise((r) => setTimeout(r, 800));

child.kill();
await new Promise((r) => child.once("exit", r));
server.close();

await new Promise((r) => setTimeout(r, 400));
try {
  fs.rmSync(tmpDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
} catch (_) {}

console.log("Extension report:", JSON.stringify(extReport));
console.log("SidePanel ping:", JSON.stringify(sidePanelPing));
console.log("Popup ping:", JSON.stringify(popupPing));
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
if (extReport?.isOnToolbar !== true) errors.push(`Expected action.getUserSettings().isOnToolbar === true, got ${extReport?.isOnToolbar}`);
if (extReport?.windowIdMatchesConst !== true) errors.push("WINDOW_ID_CURRENT (-2) did not resolve to current window");
if (extReport?.commandCount < 1 || extReport?.firstCommandName !== "autofill_login" || extReport?.firstCommandShortcut !== "Ctrl+Shift+L") {
  errors.push(`Expected manifest command 'autofill_login' -> 'Ctrl+Shift+L', got ${JSON.stringify(extReport)}`);
}
if (extReport?.selfVersion !== "1.2") errors.push(`Expected management.getSelf version '1.2', got ${extReport?.selfVersion}`);
if (extReport?.incognitoAllowed !== false) errors.push(`Expected isAllowedIncognitoAccess() === false by default, got ${extReport?.incognitoAllowed}`);
if (extReport?.spOpenOnClick !== true || extReport?.spDefaultPath !== "panel.html" || extReport?.spTabEnabled !== true) {
  errors.push(`Expected sidePanel options/behavior to roundtrip, got ${JSON.stringify(extReport)}`);
}
if (!sidePanelPing || sidePanelPing.contextType !== "SIDE_PANEL") {
  errors.push(`Expected live sidePanel to load and report SIDE_PANEL context, got ${JSON.stringify(sidePanelPing)}`);
}
if (!popupPing || popupPing.contextType !== "POPUP") {
  errors.push(`Expected live popup to load and report POPUP context, got ${JSON.stringify(popupPing)}`);
}
if (popupPing && (popupPing.innerWidth < 460 || popupPing.innerHeight > 320)) {
  errors.push(`Expected popup to auto-resize near 500x260, got ${popupPing.innerWidth}x${popupPing.innerHeight}`);
}
if (extReport?.sessionProbe !== 42) errors.push(`Expected storage.session probe 42, got ${extReport?.sessionProbe}`);
if (extReport?.bmSearchCount < 1) errors.push("chrome.bookmarks create+search failed");
if (extReport?.histSearchCount < 1) errors.push("chrome.history addUrl+search failed");
if (extReport?.zoomVal !== 1.25) errors.push(`Expected tabs zoom 1.25, got ${extReport?.zoomVal}`);
if (extReport?.cmOk !== true) errors.push(`Expected chrome.contextMenus CRUD ok, got ${JSON.stringify(extReport?.cmOk)}`);
if ((hits.get("/active-by-ext") || 0) < 1) errors.push("Foreground tab created by extension did not load");
if ((hits.get("/deferred-by-ext") || 0) !== 0) errors.push("Deferred background tab created by extension unexpectedly loaded!");

if (errors.length > 0) {
  console.error("FAIL:", errors.join("; "));
  process.exit(1);
}

console.log("PASS: Real MV3 Service Worker validated tabs, tabGroups, per-tab action, windows (-2), bookmarks, history, commands, management, storage.session, zoom, _metadata filtering, and strict deferred loading!");
