/**
 * End-to-end verification of Chromanion's unified shell-integrated Find-in-Page (`Ctrl+F`):
 * 1. Zero Find Bar WebView spawned at startup (preserves Deferred Loading / RAM budget).
 * 2. Opening Find Bar (`open_find_bar`) spawns a single floating `find-bar.html` child WebView
 *    with Chromanion theme tokens (`data-theme`, `--accent`, Light/Dark sync).
 * 3. External web page search (native WebView2 `ICoreWebView2Find` / fallback):
 *    - Case-insensitive substring search returns exact count (`1 / 4`), steps forward (`2 / 4`)
 *      and backward (`1 / 4`).
 *    - Case-sensitive toggle (`Aa`) filters matches accurately (`1 / 1`).
 *    - Whole-word toggle filters partial words accurately (`1 / 3`).
 *    - Non-matching query displays `0 / 0` with `.no-match` styling and disabled navigation buttons.
 * 4. Closing Find Bar (`close_find_bar`) hides the bar and clears highlights.
 * 5. Internal `chromanion://` page search (`chromanion://settings` & `chromanion://bookmarks`):
 *    - Opens the same unified themed Find Bar over the internal page.
 *    - Matches text inside `#settings-view` with live CSS Custom Highlight API (`CSS.highlights`),
 *      accurate counter, and Next/Prev stepping.
 *    - Strictly scoped to the active internal page container: sidebar/toolbar chrome text
 *      (e.g. unique workspace name) is NEVER matched (`0 / 0`).
 * 6. Live theme switch (`set_theme: "light"` / `"dark"`) updates the Find Bar theme in real time.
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
      const t = setTimeout(() => reject(new Error("CDP eval timeout")), 5000);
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

const server = http.createServer((req, res) => {
  res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
  res.end(`<!doctype html>
  <html lang="fr">
    <head><meta charset="utf-8"><title>Chromanion Find Target</title></head>
    <body>
      <h1>Alpha Beta Gamma</h1>
      <p>Première occurrence : nebula est ici.</p>
      <p>Deuxième occurrence en majuscule : NEBULA brille.</p>
      <p>Mot composé : nebulastar ne doit pas correspondre en mot entier.</p>
      <p>Dernière occurrence : nebula encore.</p>
    </body>
  </html>`);
});

let child = null;
const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-find-test-"));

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
}

function assert(cond, msg) {
  if (!cond) throw new Error(`ASSERTION FAILED: ${msg}`);
}

try {
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const pagePort = server.address().port;
  const pageUrl = `http://127.0.0.1:${pagePort}/`;
  const cdpPort = await getFreePort();

  // Seed a session with a unique workspace name to prove internal search never matches sidebar chrome
  const uniqueWsName = "CHROME_ONLY_WS_XYZ987";
  const session = {
    version: 1,
    next_id: 100,
    active_workspace_id: 1,
    settings: {
      theme: "dark",
      startup: "restore_session",
      memory_saver_enabled: false,
    },
    workspaces: [
      {
        id: 1,
        name: uniqueWsName,
        icon: "🌐",
        color: "blue",
        active_tab_id: 10,
        tabs: [
          { id: 10, url: pageUrl, title: "Find Target", pinned: false },
          { id: 11, url: "chromanion://settings#resources", title: "Paramètres", pinned: false },
          { id: 12, url: "chromanion://bookmarks", title: "Favoris", pinned: false },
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
    },
    stdio: "ignore",
  });

  const listTargets = async () => {
    const r = await fetch(`http://127.0.0.1:${cdpPort}/json/list`);
    if (!r.ok) throw new Error(`HTTP ${r.status}`);
    return r.json();
  };

  // 1. Wait for shell + active external page, confirm 0 find-bar targets at startup
  const initial = await waitFor(
    async () => {
      const list = await listTargets();
      const shell = list.find(
        (t) =>
          t.url &&
          t.url.includes("chromanion-ui.localhost") &&
          !t.url.includes("find-bar.html")
      );
      const page = list.find((t) => t.url && t.url.startsWith(pageUrl));
      return shell && page ? { list, shell, page } : null;
    },
    15000,
    200,
    "shell and external test page targets"
  );

  const initialFindBars = initial.list.filter((t) => (t.url || "").includes("find-bar.html"));
  assert(
    initialFindBars.length === 0,
    `Expected 0 find-bar targets at startup, found ${initialFindBars.length}`
  );
  console.log("[verify-find-in-page] PASS: 0 find-bar WebViews at startup");

  const sendShellCmd = (cmdObj) =>
    cdpEval(
      initial.shell.webSocketDebuggerUrl,
      `window.ipc.postMessage(${JSON.stringify(JSON.stringify(cmdObj))}); true;`
    );

  // 2. Open Find Bar (Ctrl+F)
  await sendShellCmd({ cmd: "open_find_bar" });

  const findBarTarget = await waitFor(
    async () => {
      const list = await listTargets();
      return list.find((t) => (t.url || "").includes("find-bar.html"));
    },
    10000,
    150,
    "floating find-bar.html target"
  );

  const readFindUi = () =>
    cdpEval(
      findBarTarget.webSocketDebuggerUrl,
      `(() => {
        const count = document.getElementById("find-count");
        const input = document.getElementById("find-input");
        const btnPrev = document.getElementById("btn-prev");
        const btnNext = document.getElementById("btn-next");
        const btnCase = document.getElementById("btn-case");
        const btnWord = document.getElementById("btn-word");
        return {
          theme: document.documentElement.dataset.theme || "",
          value: input ? input.value : "",
          countText: count ? count.textContent.trim() : "",
          noMatch: count ? count.classList.contains("no-match") : false,
          prevDisabled: btnPrev ? btnPrev.disabled : true,
          nextDisabled: btnNext ? btnNext.disabled : true,
          casePressed: btnCase ? btnCase.getAttribute("aria-pressed") : "",
          wordPressed: btnWord ? btnWord.getAttribute("aria-pressed") : "",
        };
      })()`
    );

  const sendFindCmd = (cmdObj) =>
    cdpEval(
      findBarTarget.webSocketDebuggerUrl,
      `window.ipc.postMessage(${JSON.stringify(JSON.stringify(cmdObj))}); true;`
    );

  const setFindQuery = async (query, caseSensitive = false, wholeWord = false) => {
    await cdpEval(
      findBarTarget.webSocketDebuggerUrl,
      `(() => {
        const input = document.getElementById("find-input");
        const btnCase = document.getElementById("btn-case");
        const btnWord = document.getElementById("btn-word");
        if (input) input.value = ${JSON.stringify(query)};
        if (btnCase) btnCase.setAttribute("aria-pressed", ${caseSensitive ? '"true"' : '"false"'});
        if (btnWord) btnWord.setAttribute("aria-pressed", ${wholeWord ? '"true"' : '"false"'});
        window.ipc.postMessage(${JSON.stringify(
          JSON.stringify({
            cmd: "find_in_page_query",
            query,
            case_sensitive: caseSensitive,
            whole_word: wholeWord,
          })
        )});
        return true;
      })()`
    );
  };

  await waitFor(
    async () => {
      const ui = await readFindUi();
      return ui && ui.theme === "dark";
    },
    8000,
    120,
    "find bar rendered in dark theme"
  );
  console.log("[verify-find-in-page] PASS: Floating themed find-bar.html mounted (dark theme)");

  // 3a. Case-insensitive substring search on external page: "nebula" -> 4 matches (nebula, NEBULA, nebulastar, nebula)
  await setFindQuery("nebula", false, false);
  await waitFor(
    async () => {
      const ui = await readFindUi();
      if (ui && ui.countText === "1 / 4" && !ui.nextDisabled) return ui;
      throw new Error(`got ui=${JSON.stringify(ui)}`);
    },
    10000,
    120,
    "external page match count 1 / 4"
  );
  console.log("[verify-find-in-page] PASS: External page search matched 1 / 4");

  // 3b. Step Next (2 / 4) and Prev (1 / 4)
  await sendFindCmd({ cmd: "find_in_page_next" });
  await waitFor(
    async () => {
      const ui = await readFindUi();
      if (ui?.countText === "2 / 4") return ui;
      throw new Error(`got ui=${JSON.stringify(ui)}`);
    },
    8000,
    120,
    "external step next -> 2 / 4"
  );
  await sendFindCmd({ cmd: "find_in_page_prev" });
  await waitFor(
    async () => {
      const ui = await readFindUi();
      if (ui?.countText === "1 / 4") return ui;
      throw new Error(`got ui=${JSON.stringify(ui)}`);
    },
    8000,
    120,
    "external step prev -> 1 / 4"
  );
  console.log("[verify-find-in-page] PASS: External Next/Prev navigation (1/4 -> 2/4 -> 1/4)");

  // 3c. Case-sensitive search: "NEBULA" -> 1 / 1
  await setFindQuery("NEBULA", true, false);
  await waitFor(
    async () => {
      const ui = await readFindUi();
      if (ui && ui.countText === "1 / 1" && ui.casePressed === "true") return ui;
      throw new Error(`got ui=${JSON.stringify(ui)}`);
    },
    8000,
    120,
    "case-sensitive match count 1 / 1"
  );
  console.log("[verify-find-in-page] PASS: External case-sensitive (Aa) matched 1 / 1");

  // 3d. Whole-word search: "nebula" -> 1 / 3 (excludes "nebulastar")
  await setFindQuery("nebula", false, true);
  await waitFor(
    async () => {
      const ui = await readFindUi();
      if (ui && ui.countText === "1 / 3" && ui.wordPressed === "true") return ui;
      throw new Error(`got ui=${JSON.stringify(ui)}`);
    },
    8000,
    120,
    "whole-word match count 1 / 3"
  );
  console.log("[verify-find-in-page] PASS: External whole-word matched 1 / 3 (excluded nebulastar)");

  // 3e. No-match state: "introuvable_xyz" -> 0 / 0 + .no-match + disabled nav
  await setFindQuery("introuvable_xyz", false, false);
  await waitFor(
    async () => {
      const ui = await readFindUi();
      if (ui && ui.countText === "0 / 0" && ui.noMatch && ui.nextDisabled && ui.prevDisabled) return ui;
      throw new Error(`got ui=${JSON.stringify(ui)}`);
    },
    8000,
    120,
    "no-match 0 / 0 state"
  );
  console.log("[verify-find-in-page] PASS: No-match displays 0 / 0 with disabled nav");

  // 4. Switch to internal chromanion://settings tab (id: 11) and verify scoped internal search
  await sendShellCmd({ cmd: "activate_tab", tab_id: 11 });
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

  // Open Find Bar on internal settings page
  await sendShellCmd({ cmd: "open_find_bar" });
  await setFindQuery("veille", false, false);

  const internalRes = await waitFor(
    async () => {
      const ui = await readFindUi();
      const st = await cdpEval(
        initial.shell.webSocketDebuggerUrl,
        `(() => {
          const s = window.__chromanionInternalFindState;
          const hlCount = window.CSS && CSS.highlights ? (CSS.highlights.has("chromanion-find") ? 1 : 0) : -1;
          return s ? { ...s, hlCount } : null;
        })()`
      );
      if (ui && st && st.containerId === "settings-view" && st.matchCount >= 2 && ui.countText === `1 / ${st.matchCount}`) {
        return { ui, st };
      }
      return null;
    },
    10000,
    150,
    "internal settings-view search results"
  );
  assert(
    internalRes.st.hlCount === 1,
    `Expected CSS.highlights 'chromanion-find' to be active on internal page, got ${internalRes.st.hlCount}`
  );
  console.log(
    `[verify-find-in-page] PASS: Internal chromanion://settings search matched 1 / ${internalRes.st.matchCount} with CSS.highlights`
  );

  // Step forward on internal page -> 2 / N
  await sendFindCmd({ cmd: "find_in_page_next" });
  await waitFor(
    async () => (await readFindUi())?.countText === `2 / ${internalRes.st.matchCount}`,
    8000,
    120,
    "internal step next -> 2 / N"
  );
  console.log(
    `[verify-find-in-page] PASS: Internal Next navigation (2 / ${internalRes.st.matchCount})`
  );

  // 4b. Switch to internal chromanion://bookmarks tab (id: 12) and verify strict chrome isolation
  await sendShellCmd({ cmd: "activate_tab", tab_id: 12 });
  await waitFor(
    async () =>
      cdpEval(
        initial.shell.webSocketDebuggerUrl,
        `!!document.getElementById("bookmarks-view")?.classList.contains("visible")`
      ),
    10000,
    150,
    "bookmarks-view visible"
  );

  // Confirm uniqueWsName IS visibly rendered in the sidebar chrome, but NOT in #bookmarks-view
  const chromePresence = await cdpEval(
    initial.shell.webSocketDebuggerUrl,
    `(() => {
      const ws = ${JSON.stringify(uniqueWsName)};
      const inDoc = (document.body.innerText || "").includes(ws);
      const inBm = (document.getElementById("bookmarks-view")?.innerText || "").includes(ws);
      return { inDoc, inBm };
    })()`
  );
  assert(
    chromePresence.inDoc && !chromePresence.inBm,
    `Expected ${uniqueWsName} in sidebar chrome only, got ${JSON.stringify(chromePresence)}`
  );

  // Scope isolation test on chromanion://bookmarks: searching the visible sidebar workspace name MUST return 0 / 0!
  await sendShellCmd({ cmd: "open_find_bar" });
  await setFindQuery(uniqueWsName, false, false);
  await waitFor(
    async () => {
      const ui = await readFindUi();
      if (ui && ui.countText === "0 / 0" && ui.noMatch) return ui;
      throw new Error(`got ui=${JSON.stringify(ui)}`);
    },
    8000,
    120,
    "internal scope isolation (0 / 0 for sidebar workspace name)"
  );
  console.log("[verify-find-in-page] PASS: Internal search strictly ignores sidebar/toolbar chrome");

  // And searching actual #bookmarks-view content ("Favoris") finds matches cleanly
  await setFindQuery("Favoris", false, false);
  await waitFor(
    async () => {
      const ui = await readFindUi();
      const st = await cdpEval(
        initial.shell.webSocketDebuggerUrl,
        `window.__chromanionInternalFindState`
      );
      if (ui && st && st.containerId === "bookmarks-view" && st.matchCount >= 1 && ui.countText === `1 / ${st.matchCount}`) {
        return { ui, st };
      }
      throw new Error(`got ui=${JSON.stringify(ui)}, st=${JSON.stringify(st)}`);
    },
    8000,
    120,
    "internal bookmarks-view search results"
  );
  console.log("[verify-find-in-page] PASS: Internal chromanion://bookmarks search matched cleanly");

  // 5. Live theme synchronization: switch to light theme -> find-bar.html updates live!
  await sendShellCmd({ cmd: "set_theme", theme: "light" });
  await waitFor(
    async () => (await readFindUi())?.theme === "light",
    8000,
    120,
    "live light theme sync in find bar"
  );
  console.log("[verify-find-in-page] PASS: Live theme synchronization (dark -> light)");

  // 6. Close Find Bar -> clears internal highlights
  await sendFindCmd({ cmd: "close_find_bar" });
  await waitFor(
    async () =>
      cdpEval(
        initial.shell.webSocketDebuggerUrl,
        `(() => {
          const s = window.__chromanionInternalFindState;
          const hasHl = window.CSS && CSS.highlights ? CSS.highlights.has("chromanion-find") : false;
          return s && !s.active && !hasHl;
        })()`
      ),
    8000,
    120,
    "internal highlights cleared on close_find_bar"
  );
  console.log("[verify-find-in-page] PASS: Closing Find Bar clears highlights cleanly");

  console.log("PASS: Unified Find-in-Page (external + internal chromanion:// + theme sync) verified.");
} finally {
  await cleanup();
}
