/**
 * End-to-end verification of live omnibox search suggestions & site search keywords (@yt, @gh, @w):
 * 1. Zero suggest HTTP requests at startup (preserves deferred loading / zero startup traffic).
 * 2. Live search suggestions for default engine populate dropdown asynchronously without jumping index 0.
 * 3. Privacy guard: URLs, domains, and emails never hit the suggest endpoint.
 * 4. Typing "@" lists site search keywords (@yt, @gh, @w, ...); typing "@yt " activates inline chip
 *    and fetches YouTube live suggestions for the typed query.
 * 5. Non-suggest keyword "@gh wry" makes 0 suggest HTTP calls while showing GitHub search action.
 * 6. Adding custom keyword "@local" persists to session.json and navigating "@local chromanion rocks"
 *    resolves and loads the target search URL.
 * 7. Disabling live suggestions via settings stops all suggest HTTP calls.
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
const binPath =
  process.argv[2] || path.join(rootDir, "target", "release", "chromanion-shell.exe");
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

async function waitFor(fn, timeoutMs = 12000, intervalMs = 120, label = "condition") {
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

const suggestHits = [];
const searchNavHits = [];

const server = http.createServer((req, res) => {
  const u = new URL(req.url || "/", "http://127.0.0.1");
  if (u.pathname === "/suggest") {
    const q = u.searchParams.get("q") || "";
    const engine = u.searchParams.get("engine") || "";
    suggestHits.push({ q, engine });
    const suggestions = engine === "@yt"
      ? [`${q} tutorial`, `${q} live demo`, `${q} review`]
      : [`${q} documentation`, `${q} github`, `${q} examples`];
    res.writeHead(200, {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "no-store",
    });
    res.end(JSON.stringify([q, suggestions]));
    return;
  }
  if (u.pathname === "/local-search") {
    const q = u.searchParams.get("q") || "";
    searchNavHits.push(q);
    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
    res.end(`<!doctype html><html><head><title>LocalSearch: ${q}</title></head><body><h1>${q}</h1></body></html>`);
    return;
  }
  res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
  res.end(`<!doctype html><html><head><title>Home</title></head><body><h1>Ready</h1></body></html>`);
});

let child = null;
const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-suggest-test-"));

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
  const srvPort = server.address().port;
  const base = `http://127.0.0.1:${srvPort}`;
  const cdpPort = await getFreePort();

  child = spawn(binPath, [headless ? "--headless" : ""].filter(Boolean), {
    env: {
      ...process.env,
      CHROMANION_SHELL_DATA_DIR: dataDir,
      CHROMANION_SHELL_HEADLESS: headless ? "1" : "0",
      CHROMANION_SHELL_CDP_PORT: String(cdpPort),
      CHROMANION_SHELL_SUGGEST_ENDPOINT: `${base}/suggest?engine={engine}&q={}`,
      CHROMANION_SHELL_SUGGEST_DEBOUNCE_MS: "25",
    },
    stdio: "ignore",
  });

  const listTargets = async () => {
    const r = await fetch(`http://127.0.0.1:${cdpPort}/json/list`);
    if (!r.ok) throw new Error(`HTTP ${r.status}`);
    return r.json();
  };

  const shellTarget = await waitFor(async () => {
    const list = await listTargets();
    return list.find((t) => t.url && t.url.includes("chromanion-ui.localhost")) || null;
  }, 15000, 150, "shell WebView target");

  const shellEval = (expr) => cdpEval(shellTarget.webSocketDebuggerUrl, expr);

  await waitFor(
    () => shellEval(`Boolean(document.getElementById("omnibox-input") && window.__chromanionLiveSuggestions)`),
    10000,
    150,
    "shell omnibox ready"
  );

  // 1. Zero suggest traffic at startup
  if (suggestHits.length !== 0) {
    throw new Error(`Expected 0 suggest requests at startup, got ${suggestHits.length}`);
  }
  console.log("[verify-search-suggestions] PASS: 0 suggest requests at startup");

  const typeOmnibox = async (value) => {
    await shellEval(`(() => {
      const inp = document.getElementById("omnibox-input");
      inp.focus();
      inp.value = ${JSON.stringify(value)};
      inp.setSelectionRange(inp.value.length, inp.value.length);
      inp.dispatchEvent(new Event("input", { bubbles: true }));
      return true;
    })()`);
  };

  // 2. Live search suggestions for default engine
  await typeOmnibox("rust webview");

  const liveRows = await waitFor(async () => {
    const rows = await shellEval(`Array.from(document.querySelectorAll("#omnibox-dropdown .ac-item")).map(el => ({
      title: (el.querySelector(".ac-title")?.textContent || "").trim(),
      url: (el.querySelector(".ac-url")?.textContent || "").trim(),
      selected: el.classList.contains("selected"),
      isLive: Boolean(el.querySelector(".ac-icon.search_suggestion")),
    }))`);
    return rows && rows.some((r) => r.isLive && r.title === "rust webview documentation") ? rows : null;
  }, 8000, 100, "live search suggestions in dropdown");

  if (!liveRows[0].selected || !liveRows[0].title.includes("rust webview")) {
    throw new Error(`Expected index 0 to stay on exact typed query, got: ${JSON.stringify(liveRows[0])}`);
  }
  console.log("[verify-search-suggestions] PASS: Default engine live suggestions rendered cleanly");

  // 3. Privacy guard: URLs, bare domains, and emails must NOT hit suggest endpoint
  const countBeforePrivacy = suggestHits.length;
  for (const sensitive of ["https://secret.local/token", "example.com", "alice@example.com"]) {
    await typeOmnibox(sensitive);
    await new Promise((r) => setTimeout(r, 120));
  }
  if (suggestHits.length !== countBeforePrivacy) {
    throw new Error(
      `Privacy guard leaked sensitive input to suggest endpoint: ${JSON.stringify(suggestHits.slice(countBeforePrivacy))}`
    );
  }
  console.log("[verify-search-suggestions] PASS: URLs, domains, and emails never sent to suggest API");

  // 4. Typing "@" discovers site search keywords (@yt, @gh, @w, ...)
  await typeOmnibox("@");
  const kwHints = await waitFor(async () => {
    const pills = await shellEval(`Array.from(document.querySelectorAll("#omnibox-dropdown .ac-pill.mono")).map(el => el.textContent.trim())`);
    return pills && pills.includes("@yt") && pills.includes("@gh") && pills.includes("@w") ? pills : null;
  }, 5000, 100, "@ keyword discovery hints");
  console.log(`[verify-search-suggestions] PASS: "@" listed site keywords: ${kwHints.join(", ")}`);

  // 5. Typing "@yt " activates inline chip, then typing "rust" fetches YouTube live suggestions
  await typeOmnibox("@yt ");
  const chipInfo = await waitFor(async () => {
    const info = await shellEval(`(() => {
      const chip = document.getElementById("omnibox-keyword-chip");
      const tag = document.getElementById("omnibox-keyword-chip-tag")?.textContent || "";
      const name = document.getElementById("omnibox-keyword-chip-name")?.textContent || "";
      const val = document.getElementById("omnibox-input")?.value || "";
      return (!chip.hidden && tag === "@yt") ? { tag, name, val } : null;
    })()`);
    return info;
  }, 5000, 100, "@yt inline keyword chip");
  if (chipInfo.name !== "YouTube" || chipInfo.val !== "") {
    throw new Error(`Unexpected @yt chip state: ${JSON.stringify(chipInfo)}`);
  }

  await typeOmnibox("rust");
  await waitFor(async () => {
    const rows = await shellEval(`Array.from(document.querySelectorAll("#omnibox-dropdown .ac-item")).map(el => ({
      title: (el.querySelector(".ac-title")?.textContent || "").trim(),
      isLive: Boolean(el.querySelector(".ac-icon.search_suggestion")),
    }))`);
    return rows && rows.some((r) => r.isLive && r.title === "rust tutorial") ? rows : null;
  }, 8000, 100, "@yt live search suggestions");

  const ytHit = suggestHits.find((h) => h.engine === "@yt" && h.q === "rust");
  if (!ytHit) {
    throw new Error(`Expected mock suggest hit for engine=@yt q=rust, hits: ${JSON.stringify(suggestHits)}`);
  }
  console.log("[verify-search-suggestions] PASS: @yt chip + YouTube live suggestions verified");

  // 6. Non-suggest keyword "@gh wry" makes 0 suggest HTTP calls
  await shellEval(`document.getElementById("omnibox-keyword-chip-clear").click(); true;`);
  const countBeforeGh = suggestHits.length;
  await typeOmnibox("@gh wry");
  await waitFor(async () => {
    const info = await shellEval(`(() => {
      const tag = document.getElementById("omnibox-keyword-chip-tag")?.textContent || "";
      const title0 = document.querySelector("#omnibox-dropdown .ac-item .ac-title")?.textContent || "";
      return tag === "@gh" && title0.includes("GitHub") && title0.includes("wry") ? { tag, title0 } : null;
    })()`);
    return info;
  }, 5000, 100, "@gh keyword chip");
  await new Promise((r) => setTimeout(r, 150));
  if (suggestHits.length !== countBeforeGh) {
    throw new Error(`Expected 0 suggest requests for @gh, got ${suggestHits.length - countBeforeGh}`);
  }
  console.log("[verify-search-suggestions] PASS: @gh keyword works cleanly with 0 suggest requests");

  // 7. Add custom keyword @local, verify persistence in session.json, and navigate with it
  await shellEval(`window.ipc.postMessage(${JSON.stringify(JSON.stringify({
    cmd: "add_search_keyword",
    keyword: "@local",
    name: "LocalTest",
    url_template: `${base}/local-search?q={}`,
  }))}); true;`);

  const sessionPath = path.join(dataDir, "session.json");
  await waitFor(async () => {
    if (!fs.existsSync(sessionPath)) return false;
    const parsed = JSON.parse(fs.readFileSync(sessionPath, "utf8"));
    return (parsed.settings?.search_keywords || []).some((k) => k.keyword === "@local");
  }, 6000, 150, "@local persisted in session.json");

  await shellEval(`window.ipc.postMessage(${JSON.stringify(JSON.stringify({
    cmd: "navigate",
    input: "@local chromanion rocks",
  }))}); true;`);

  await waitFor(() => searchNavHits.includes("chromanion rocks"), 10000, 150, "@local navigation hit");
  console.log("[verify-search-suggestions] PASS: Custom @local keyword persisted & resolved navigation");

  // 8. Disabling live suggestions via settings stops all suggest HTTP calls
  await shellEval(`window.ipc.postMessage(${JSON.stringify(JSON.stringify({
    cmd: "set_autocomplete_prefs",
    bookmarks: true,
    history: true,
    open_tabs: true,
    search_suggestions: false,
  }))}); true;`);
  await new Promise((r) => setTimeout(r, 250));

  const countBeforeDisabled = suggestHits.length;
  await shellEval(`document.getElementById("omnibox-keyword-chip-clear").click(); true;`);
  await typeOmnibox("bonjour monde");
  await new Promise((r) => setTimeout(r, 200));
  if (suggestHits.length !== countBeforeDisabled) {
    throw new Error(
      `Live suggestions fired even when disabled: ${JSON.stringify(suggestHits.slice(countBeforeDisabled))}`
    );
  }
  console.log("[verify-search-suggestions] PASS: Disabling live suggestions stops suggest HTTP requests");

  console.log("PASS: All live search suggestion & @keyword site search checks passed!");
} finally {
  await cleanup();
}
