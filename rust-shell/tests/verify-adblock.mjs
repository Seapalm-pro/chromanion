/**
 * End-to-end verification of Chromanion's Native Rust Ad & Tracker Blocker
 * (EasyList / EasyPrivacy via WebView2 `WebResourceRequested` + `adblock` crate):
 *
 * Phase 1 (Active protection on 127.0.0.1):
 *   - Legitimate `/app.js` MUST load (`app=1`).
 *   - EasyList `/ads/banner.js`, EasyPrivacy `/tracking/pixel.gif`, and custom filter
 *     `/custom-blocked-tracker.js` MUST be blocked at the WebView2 network layer
 *     (0 HTTP hits on the local server!).
 *   - Compiled FlatBuffers cache `adblock/engine.dat` MUST be persisted on disk.
 *
 * Phase 2 (Per-domain whitelist for `localhost`):
 *   - With `adblock_whitelisted_domains: ["localhost"]`, loading `http://localhost:<port>/page`
 *     MUST bypass filtering so `/ads/banner.js`, `/tracking/pixel.gif`, and `/custom-blocked-tracker.js`
 *     all reach the server (`ad=1`, `custom=1`).
 *
 * Phase 3 (Global disable `adblock_enabled: false`):
 *   - On `http://127.0.0.1:<port>/page` with empty whitelist and `adblock_enabled: false`,
 *     all resources MUST load normally.
 *
 * Runs strictly headless by default (`CHROMANION_SHELL_HEADLESS=1`).
 */
import http from "node:http";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(__dirname, "..");
const binPath =
  process.argv[2] || path.join(rootDir, "target", "release", "chromanion-shell.exe");
const headless = process.env.CHROMANION_SHELL_HEADLESS !== "0";

if (!fs.existsSync(binPath)) {
  console.error(`Release binary not found at ${binPath}. Run 'cargo build --release' first.`);
  process.exit(1);
}

let hits = new Map();
let reports = {};

const server = http.createServer((req, res) => {
  const urlObj = new URL(req.url || "/", "http://127.0.0.1");
  const p = urlObj.pathname;
  hits.set(p, (hits.get(p) || 0) + 1);

  if (p === "/report") {
    for (const [k, v] of urlObj.searchParams.entries()) {
      reports[k] = v;
    }
    res.writeHead(200, { "Content-Type": "text/plain", "Cache-Control": "no-store" });
    res.end("ok");
    return;
  }

  if (p === "/app.js") {
    res.writeHead(200, {
      "Content-Type": "application/javascript; charset=utf-8",
      "Cache-Control": "no-store",
    });
    res.end("window.__appLoaded = true;");
    return;
  }

  if (p === "/ads/banner.js") {
    res.writeHead(200, {
      "Content-Type": "application/javascript; charset=utf-8",
      "Cache-Control": "no-store",
    });
    res.end("window.__adLoaded = true;");
    return;
  }

  if (p === "/custom-blocked-tracker.js") {
    res.writeHead(200, {
      "Content-Type": "application/javascript; charset=utf-8",
      "Cache-Control": "no-store",
    });
    res.end("window.__customLoaded = true;");
    return;
  }

  if (p === "/tracking/pixel.gif") {
    // Minimal 1x1 transparent GIF
    const gif = Buffer.from(
      "R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7",
      "base64"
    );
    res.writeHead(200, { "Content-Type": "image/gif", "Cache-Control": "no-store" });
    res.end(gif);
    return;
  }

  if (p === "/page") {
    res.writeHead(200, {
      "Content-Type": "text/html; charset=utf-8",
      "Cache-Control": "no-store",
    });
    res.end(`<!doctype html>
<html>
<head>
  <meta charset="utf-8" />
  <title>Adblock E2E Test</title>
</head>
<body>
  <h1>Chromanion Native Adblock Test</h1>
  <div id="ad-banner-box" style="width:300px;height:100px;">Sponsored Banner</div>
  <img id="px" src="/tracking/pixel.gif" alt="" />
  <script src="/app.js"></script>
  <script src="/ads/banner.js"></script>
  <script src="/custom-blocked-tracker.js"></script>
  <script>
    window.addEventListener("load", () => {
      setTimeout(() => {
        const box = document.getElementById("ad-banner-box");
        const boxDisplay = box ? getComputedStyle(box).display : "";
        const q = new URLSearchParams({
          done: "1",
          app: window.__appLoaded ? "1" : "0",
          ad: window.__adLoaded ? "1" : "0",
          custom: window.__customLoaded ? "1" : "0",
          cosmeticHidden: boxDisplay === "none" ? "1" : "0",
        });
        fetch("/report?" + q.toString(), { cache: "no-store" });
      }, 350);
    });
  </script>
</body>
</html>`);
    return;
  }

  res.writeHead(204);
  res.end();
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const { port } = server.address();

const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-adblock-test-"));
const customRulesFile = path.join(dataDir, "test-custom-rules.txt");
fs.writeFileSync(
  customRulesFile,
  "[Adblock Plus 2.0]\n! Custom E2E test filters (network + cosmetic)\n/custom-blocked-tracker.js\n127.0.0.1###ad-banner-box\nlocalhost###ad-banner-box\n"
);

function writeSession(activeUrl, settingsOverride) {
  const session = {
    version: 1,
    next_id: 100,
    active_workspace_id: 1,
    settings: {
      startup: "restore_session",
      memory_saver_enabled: false,
      adblock_enabled: true,
      adblock_easylist: true,
      adblock_easyprivacy: true,
      adblock_liste_fr: false,
      adblock_auto_update: false,
      adblock_whitelisted_domains: [],
      ...settingsOverride,
    },
    workspaces: [
      {
        id: 1,
        name: "Test",
        icon: "🛡️",
        color: "emerald",
        active_tab_id: 10,
        tabs: [
          {
            id: 10,
            url: activeUrl,
            title: "Adblock Test",
            pinned: false,
          },
        ],
      },
    ],
  };
  fs.writeFileSync(path.join(dataDir, "session.json"), JSON.stringify(session, null, 2));
}

async function runPhase(label, activeUrl, settingsOverride, timeoutMs = 15000) {
  hits = new Map();
  reports = {};
  writeSession(activeUrl, settingsOverride);

  const child = spawn(binPath, headless ? ["--headless"] : [], {
    env: {
      ...process.env,
      CHROMANION_SHELL_DATA_DIR: dataDir,
      CHROMANION_SHELL_HEADLESS: headless ? "1" : "0",
      CHROMANION_SHELL_DISABLE_ADBLOCK_AUTO_UPDATE: "1",
      CHROMANION_SHELL_ADBLOCK_RULES_FILE: customRulesFile,
    },
    stdio: "ignore",
  });

  const deadline = Date.now() + timeoutMs;
  try {
    while (Date.now() < deadline && reports.done !== "1") {
      await new Promise((r) => setTimeout(r, 150));
    }
    // Brief grace period to ensure no delayed blocked subresource slips through
    await new Promise((r) => setTimeout(r, 600));
  } finally {
    try {
      child.kill();
    } catch (_) {}
    await new Promise((r) => child.once("exit", r));
    await new Promise((r) => setTimeout(r, 400));
  }

  const snapshot = {
    hits: Object.fromEntries(hits.entries()),
    reports: { ...reports },
  };
  console.log(`[${label}]`, JSON.stringify(snapshot));
  return snapshot;
}

function assert(cond, msg) {
  if (!cond) {
    throw new Error(`ASSERTION FAILED: ${msg}`);
  }
}

try {
  // Phase 1: Native adblock enabled, no whitelist -> ads & trackers MUST be blocked
  const p1 = await runPhase("Phase 1 (Active)", `http://127.0.0.1:${port}/page`, {
    adblock_enabled: true,
    adblock_whitelisted_domains: [],
  });
  assert(p1.reports.done === "1", "Phase 1 page did not finish loading");
  assert(p1.reports.app === "1", `Legitimate /app.js should load (got app=${p1.reports.app})`);
  assert((p1.hits["/app.js"] || 0) >= 1, "Expected >= 1 hit on /app.js");
  assert(p1.reports.ad === "0", `EasyList /ads/banner.js should be blocked (got ad=${p1.reports.ad})`);
  assert(
    (p1.hits["/ads/banner.js"] || 0) === 0,
    `Blocked /ads/banner.js hit server ${p1.hits["/ads/banner.js"]} time(s)`
  );
  assert(
    (p1.hits["/tracking/pixel.gif"] || 0) === 0,
    `Blocked /tracking/pixel.gif hit server ${p1.hits["/tracking/pixel.gif"]} time(s)`
  );
  assert(
    p1.reports.custom === "0",
    `Custom rule /custom-blocked-tracker.js should be blocked (got custom=${p1.reports.custom})`
  );
  assert(
    (p1.hits["/custom-blocked-tracker.js"] || 0) === 0,
    `Blocked /custom-blocked-tracker.js hit server ${p1.hits["/custom-blocked-tracker.js"]} time(s)`
  );
  assert(
    p1.reports.cosmeticHidden === "1",
    `Cosmetic rule 127.0.0.1###ad-banner-box should hide #ad-banner-box (got cosmeticHidden=${p1.reports.cosmeticHidden})`
  );

  // Check binary engine cache on disk
  const cacheFile = path.join(dataDir, "adblock", "engine.dat");
  assert(fs.existsSync(cacheFile), `Expected serialized engine cache at ${cacheFile}`);
  assert(fs.statSync(cacheFile).size > 128, "Expected non-empty serialized engine.dat cache");

  // Phase 2: Whitelist `localhost` -> ads & trackers MUST load on http://localhost:<port>/page
  const p2 = await runPhase("Phase 2 (Whitelisted)", `http://localhost:${port}/page`, {
    adblock_enabled: true,
    adblock_whitelisted_domains: ["localhost"],
  });
  assert(p2.reports.done === "1", "Phase 2 page did not finish loading");
  assert(p2.reports.app === "1", "Phase 2 /app.js should load");
  assert(p2.reports.ad === "1", "Phase 2 whitelisted /ads/banner.js MUST load");
  assert((p2.hits["/ads/banner.js"] || 0) >= 1, "Phase 2 /ads/banner.js did not hit server");
  assert((p2.hits["/tracking/pixel.gif"] || 0) >= 1, "Phase 2 /tracking/pixel.gif did not hit server");
  assert(p2.reports.custom === "1", "Phase 2 whitelisted /custom-blocked-tracker.js MUST load");
  assert(
    p2.reports.cosmeticHidden === "0",
    `Phase 2 whitelisted localhost MUST NOT hide #ad-banner-box (got cosmeticHidden=${p2.reports.cosmeticHidden})`
  );

  // Phase 3: Global adblock_enabled = false -> ads & trackers MUST load on 127.0.0.1
  const p3 = await runPhase("Phase 3 (Disabled)", `http://127.0.0.1:${port}/page`, {
    adblock_enabled: false,
    adblock_whitelisted_domains: [],
  });
  assert(p3.reports.done === "1", "Phase 3 page did not finish loading");
  assert(p3.reports.ad === "1", "Phase 3 disabled /ads/banner.js MUST load");
  assert((p3.hits["/tracking/pixel.gif"] || 0) >= 1, "Phase 3 disabled /tracking/pixel.gif MUST load");
  assert(p3.reports.custom === "1", "Phase 3 disabled /custom-blocked-tracker.js MUST load");
  assert(
    p3.reports.cosmeticHidden === "0",
    `Phase 3 disabled adblock MUST NOT hide #ad-banner-box (got cosmeticHidden=${p3.reports.cosmeticHidden})`
  );

  // Phase 4: Verify YouTube native video ad pruner scriptlet directly (syntax + runtime behavior)
  const adblockRs = fs.readFileSync(path.join(rootDir, "src", "adblock.rs"), "utf8");
  const scriptMatch = adblockRs.match(/const YOUTUBE_ADBLOCK_INIT_SCRIPT: &str = r##"([\s\S]*?)"##;/);
  assert(scriptMatch && scriptMatch[1], "Could not extract YOUTUBE_ADBLOCK_INIT_SCRIPT from adblock.rs");
  const ytScript = scriptMatch[1];

  const vm = await import("node:vm");
  const ipcMessages = [];
  const boostedDelays = [];
  class MockResponse {
    constructor(body, url) {
      this._body = body;
      this.url = url;
    }
    async json() {
      return JSON.parse(this._body);
    }
  }
  const ytSandbox = {
    location: { hostname: "www.youtube.com", pathname: "/watch", search: "?v=abc123", href: "https://www.youtube.com/watch?v=abc123" },
    __chromanionAdblockCfg: { enabled: true, whitelist: [] },
    ipc: { postMessage: (m) => ipcMessages.push(JSON.parse(m)) },
    document: {
      readyState: "complete",
      documentElement: { appendChild() {} },
      head: { appendChild() {} },
      body: {},
      getElementById: () => null,
      querySelector: () => null,
      createElement: () => ({ id: "", textContent: "" }),
      addEventListener() {},
    },
    MutationObserver: class { observe() {} disconnect() {} },
    setInterval: () => 0,
    setTimeout: (fn, delay) => { boostedDelays.push(delay); return 1; },
    addEventListener() {},
    Response: MockResponse,
    fetch: async (url) => {
      if (String(url).includes("/youtubei/v1/get_watch")) {
        return new MockResponse(
          JSON.stringify([
            {
              playerResponse: {
                videoDetails: { title: "GetWatch Video" },
                adPlacements: [{ adPlacementRenderer: {} }],
                adSlots: [{ adSlotRenderer: {} }],
              },
            },
          ]),
          String(url)
        );
      }
      if (String(url).includes("/youtubei/v1/player")) {
        return new MockResponse(
          JSON.stringify({
            videoDetails: { title: "Real Video" },
            adPlacements: [{ adPlacementRenderer: {} }, { adPlacementRenderer: {} }],
            playerAds: [{ playerLegacyDesktopWatchAdsRenderer: {} }],
            adSlots: [{ adSlotRenderer: {} }],
          }),
          String(url)
        );
      }
      return new MockResponse("{}", String(url));
    },
  };
  ytSandbox.window = ytSandbox;
  vm.runInNewContext(ytScript, ytSandbox);

  // 4a. Test ytInitialPlayerResponse pruning + self-cleaning plain data property
  ytSandbox.ytInitialPlayerResponse = {
    videoDetails: { title: "Test" },
    adPlacements: [{ a: 1 }],
    playerAds: [{ b: 2 }],
    adSlots: [{ c: 3 }],
    auxiliaryUi: { messageRenderers: { bkaEnforcementMessageViewModel: { blocked: true } } },
  };
  assert(ytSandbox.ytInitialPlayerResponse.adPlacements === undefined, "ytInitialPlayerResponse.adPlacements not deleted");
  assert(ytSandbox.ytInitialPlayerResponse.playerAds === undefined, "ytInitialPlayerResponse.playerAds not deleted");
  assert(ytSandbox.ytInitialPlayerResponse.adSlots === undefined, "ytInitialPlayerResponse.adSlots not deleted");
  assert(
    !ytSandbox.ytInitialPlayerResponse.auxiliaryUi.messageRenderers.bkaEnforcementMessageViewModel,
    "bkaEnforcementMessageViewModel not pruned"
  );
  const ytDesc = Object.getOwnPropertyDescriptor(ytSandbox, "ytInitialPlayerResponse");
  assert(ytDesc && "value" in ytDesc && !ytDesc.get && !ytDesc.set, "ytInitialPlayerResponse should self-clean into a plain data property");

  // 4b. Test Response.prototype.json pruning on /player & /get_watch without hooking window.fetch
  const playerResp = await ytSandbox.fetch("https://www.youtube.com/youtubei/v1/player?prettyPrint=false");
  const playerJson = await playerResp.json();
  assert(playerJson.videoDetails.title === "Real Video", "videoDetails should be preserved");
  assert(playerJson.adPlacements === undefined, "fetch /player adPlacements not deleted");
  assert(playerJson.playerAds === undefined, "fetch /player playerAds not deleted");
  assert(playerJson.adSlots === undefined, "fetch /player adSlots not deleted");

  const gwResp = await ytSandbox.fetch("https://www.youtube.com/youtubei/v1/get_watch?prettyPrint=false");
  const gwJson = await gwResp.json();
  assert(Array.isArray(gwJson) && gwJson[0].playerResponse.videoDetails.title === "GetWatch Video", "get_watch videoDetails preserved");
  assert(gwJson[0].playerResponse.adPlacements === undefined, "get_watch adPlacements not deleted");
  assert(gwJson[0].playerResponse.adSlots === undefined, "get_watch adSlots not deleted");

  // 4c. Test 17-second anti-adblock timer boost (nano-stb -> 17 ms) + stealth [native code] toString()
  const boundNative = (function () {}).bind(null);
  ytSandbox.setTimeout(boundNative, 17000);
  ytSandbox.setTimeout(boundNative, 500);
  assert(boostedDelays[0] === 17, `Expected 17000ms timer to be boosted to 17ms, got ${boostedDelays[0]}`);
  assert(boostedDelays[1] === 500, `Expected normal 500ms timer unchanged, got ${boostedDelays[1]}`);
  assert(
    vm.runInNewContext("JSON.parse.toString()", ytSandbox).includes("[native code]"),
    "JSON.parse.toString() must remain [native code]"
  );
  assert(
    vm.runInNewContext("JSON.stringify.toString()", ytSandbox).includes("[native code]"),
    "JSON.stringify.toString() must remain [native code]"
  );
  assert(
    vm.runInNewContext("Promise.prototype.then.toString()", ytSandbox).includes("[native code]"),
    "Promise.prototype.then.toString() must remain [native code]"
  );
  // 4d. Test Promise.prototype.then suppresses YouTube onAbnormalityDetected handler
  let abnormalityCalled = false;
  ytSandbox.__markAbnormality = () => { abnormalityCalled = true; };
  await vm.runInNewContext(
    "Promise.resolve().then(function onAbnormalityDetected() { __markAbnormality(); })",
    ytSandbox
  );
  assert(!abnormalityCalled, "onAbnormalityDetected Promise handler should be suppressed");
  assert(ipcMessages.some((m) => m.cmd === "adblock_scriptlet_blocked" && m.kind === "video-ad"), "Expected scriptlet IPC report");

  console.log(
    "PASS: Native Rust adblock verified across network filtering, cosmetic CSS hiding, YouTube video-ad pruning, engine.dat cache, domain whitelist, and global toggle."
  );
} finally {
  server.close();
  await new Promise((r) => setTimeout(r, 400));
  try {
    fs.rmSync(dataDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
  } catch (_) {}
}
