/**
 * End-to-end verification of Chromanion's Quick Peek ("Aperçu Éclair") ephemeral modal overlay:
 * 1. Startup loads only the active origin page with 0 Quick Peek WebViews and 1 tab.
 * 2. Alt+click on a real <a> link opens the target URL in a centered 80% modal WebView
 *    without navigating the origin tab and with 0 tabs created.
 * 3. Clicking the outside backdrop scrim immediately destroys the Quick Peek WebView (CDP target gone, 0 tabs created).
 * 4. Press-and-hold (long-press >= 420ms) on a link opens Quick Peek and suppresses the release click
 *    so the origin tab does not navigate, still with 0 tabs created.
 * 5. Pressing Escape immediately destroys the Quick Peek WebView (0 tabs created).
 * 6. Navigating inside Quick Peek and promoting to Tab closes Quick Peek and creates a real tab at the current URL.
 * 7. Promoting Quick Peek to Split View closes Quick Peek and opens Split View alongside the active tab.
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

function assert(cond, msg) {
  if (!cond) throw new Error(`ASSERTION FAILED: ${msg}`);
}

const server = http.createServer((req, res) => {
  const urlPath = (req.url || "/").split("?")[0];
  res.writeHead(200, { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store" });
  if (urlPath === "/origin") {
    res.end(`<!doctype html><html lang="fr"><head><meta charset="utf-8"><title>Origin Feed</title></head><body>
      <h1>Origin Feed</h1>
      <a id="link-wiki" href="/peek-article">Article Wikipédia</a>
      <a id="link-issue" href="/peek-issue">Issue GitHub</a>
      <a id="link-split" href="/peek-split">Doc Split</a>
    </body></html>`);
    return;
  }
  if (urlPath === "/peek-article") {
    res.end(`<!doctype html><html lang="fr"><head><meta charset="utf-8"><title>Article Wikipédia — Quick Peek</title></head><body>
      <h1>Article Wikipédia</h1>
      <a id="link-next" href="/peek-article-2">Section suivante</a>
    </body></html>`);
    return;
  }
  if (urlPath === "/peek-article-2") {
    res.end(`<!doctype html><html lang="fr"><head><meta charset="utf-8"><title>Section Suivante</title></head><body>
      <h1>Section Suivante</h1>
    </body></html>`);
    return;
  }
  if (urlPath === "/peek-issue") {
    res.end(`<!doctype html><html lang="fr"><head><meta charset="utf-8"><title>GitHub Issue #42</title></head><body>
      <h1>Issue #42</h1>
    </body></html>`);
    return;
  }
  if (urlPath === "/peek-split") {
    res.end(`<!doctype html><html lang="fr"><head><meta charset="utf-8"><title>Documentation Split</title></head><body>
      <h1>Documentation Split</h1>
    </body></html>`);
    return;
  }
  res.end(`<!doctype html><html><head><title>Other</title></head><body>Other</body></html>`);
});

let child = null;
const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-quick-peek-test-"));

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
    fs.rmSync(dataDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
  } catch {}
}

try {
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const pagePort = server.address().port;
  const base = `http://127.0.0.1:${pagePort}`;
  const originUrl = `${base}/origin`;
  const cdpPort = await getFreePort();

  const session = {
    version: 1,
    next_id: 50,
    active_workspace_id: 1,
    settings: {
      theme: "dark",
      startup: "restore_session",
      memory_saver_enabled: false,
    },
    workspaces: [
      {
        id: 1,
        name: "Principal",
        icon: "🌐",
        color: "blue",
        active_tab_id: 10,
        tabs: [{ id: 10, url: originUrl, title: "Origin Feed", pinned: false }],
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

  // 1. Wait for shell + origin page
  const initial = await waitFor(
    async () => {
      const list = await listTargets();
      const shell = list.find((t) => t.url && t.url.includes("chromanion-ui.localhost"));
      const origin = list.find((t) => t.url && t.url.startsWith(originUrl));
      return shell && origin ? { list, shell, origin } : null;
    },
    15000,
    200,
    "shell and origin page targets"
  );

  const readShellStatus = () =>
    cdpEval(
      initial.shell.webSocketDebuggerUrl,
      `(() => {
        const bd = document.getElementById("quick-peek-backdrop");
        const card = document.getElementById("quick-peek-card");
        const title = document.getElementById("quick-peek-title");
        const url = document.getElementById("quick-peek-url");
        const tabs = document.querySelectorAll("#sidebar-tabs [data-tab-id]");
        const splitPanes = document.querySelectorAll(".split-pane-header");
        return {
          qpOpen: !!(bd && bd.classList.contains("open")),
          title: title ? title.textContent.trim() : "",
          url: url ? url.textContent.trim() : "",
          cardW: card ? parseFloat(card.style.width) || 0 : 0,
          cardH: card ? parseFloat(card.style.height) || 0 : 0,
          winW: window.innerWidth,
          winH: window.innerHeight,
          tabCount: tabs.length,
          splitPaneCount: splitPanes.length,
        };
      })()`
    );

  const st0 = await waitFor(
    async () => {
      const s = await readShellStatus();
      return s && s.tabCount === 1 ? s : null;
    },
    8000,
    150,
    "initial 1 tab in shell"
  );
  assert(!st0.qpOpen, "Quick Peek must be closed at startup");
  console.log("[verify-quick-peek] PASS: startup has 1 tab and 0 Quick Peek WebViews");

  // 2. Trigger Alt+click on #link-wiki inside origin tab
  await cdpEval(
    initial.origin.webSocketDebuggerUrl,
    `(() => {
      const a = document.getElementById("link-wiki");
      a.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, altKey: true }));
      return true;
    })()`
  );

  const peekTarget1 = await waitFor(
    async () => {
      const list = await listTargets();
      return list.find((t) => t.url && t.url.includes("/peek-article"));
    },
    10000,
    150,
    "Quick Peek WebView for /peek-article"
  );
  assert(!!peekTarget1, "Quick Peek target should spawn for /peek-article");

  const st1 = await waitFor(
    async () => {
      const s = await readShellStatus();
      return s && s.qpOpen && s.title.includes("Article Wikipédia") ? s : null;
    },
    8000,
    150,
    "Quick Peek UI open with Article Wikipédia title"
  );
  assert(st1.tabCount === 1, `Alt+click must create 0 tabs (got ${st1.tabCount})`);
  const ratioW = st1.cardW / st1.winW;
  const ratioH = st1.cardH / st1.winH;
  assert(
    ratioW >= 0.75 && ratioW <= 0.85 && ratioH >= 0.75 && ratioH <= 0.85,
    `Expected ~80% modal card size, got ${(ratioW * 100).toFixed(1)}% x ${(ratioH * 100).toFixed(1)}%`
  );
  const originStillAtOrigin = await cdpEval(initial.origin.webSocketDebuggerUrl, "location.pathname");
  assert(originStillAtOrigin === "/origin", `Origin tab must remain at /origin, got ${originStillAtOrigin}`);
  console.log(
    `[verify-quick-peek] PASS: Alt+click opened 80% modal (${(ratioW * 100).toFixed(0)}%x${(ratioH * 100).toFixed(0)}%) with 0 tabs created`
  );

  // 3. Click outside on #quick-peek-scrim -> immediately destroys Quick Peek WebView
  await cdpEval(
    initial.shell.webSocketDebuggerUrl,
    `(() => {
      const scrim = document.getElementById("quick-peek-scrim");
      scrim.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
      return true;
    })()`
  );

  await waitFor(
    async () => {
      const list = await listTargets();
      const s = await readShellStatus();
      const gone = !list.some((t) => t.url && t.url.includes("/peek-article"));
      return gone && s && !s.qpOpen;
    },
    8000,
    150,
    "Quick Peek WebView destroyed after backdrop click"
  );
  const stAfterBackdrop = await readShellStatus();
  assert(stAfterBackdrop.tabCount === 1, `Backdrop dismiss must leave 1 tab (got ${stAfterBackdrop.tabCount})`);
  console.log("[verify-quick-peek] PASS: click outside destroyed Quick Peek WebView immediately (0 tabs created)");

  // 4. Press-and-hold (long-press >= 420ms) on #link-issue -> opens Quick Peek and suppresses release click
  await cdpEval(
    initial.origin.webSocketDebuggerUrl,
    `(async () => {
      const a = document.getElementById("link-issue");
      const r = a.getBoundingClientRect();
      const cx = r.left + 4, cy = r.top + 4;
      a.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, cancelable: true, button: 0, isPrimary: true, clientX: cx, clientY: cy }));
      await new Promise(res => setTimeout(res, 500));
      a.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, cancelable: true, button: 0, isPrimary: true, clientX: cx, clientY: cy }));
      a.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, clientX: cx, clientY: cy }));
      return true;
    })()`
  );

  await waitFor(
    async () => {
      const list = await listTargets();
      return list.find((t) => t.url && t.url.includes("/peek-issue"));
    },
    10000,
    150,
    "Quick Peek WebView via press-and-hold on /peek-issue"
  );
  const stHold = await waitFor(
    async () => {
      const s = await readShellStatus();
      return s && s.qpOpen && s.title.includes("Issue #42") ? s : null;
    },
    8000,
    150,
    "Quick Peek UI open for /peek-issue"
  );
  assert(stHold.tabCount === 1, `Long-press must create 0 tabs (got ${stHold.tabCount})`);
  const originPathAfterHold = await cdpEval(initial.origin.webSocketDebuggerUrl, "location.pathname");
  assert(
    originPathAfterHold === "/origin",
    `Long-press release click must be suppressed on origin tab (got ${originPathAfterHold})`
  );
  console.log("[verify-quick-peek] PASS: press-and-hold opened Quick Peek without navigating origin tab");

  // 5. Press Escape -> immediately destroys Quick Peek WebView
  await cdpEval(
    initial.shell.webSocketDebuggerUrl,
    `(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
      return true;
    })()`
  );

  await waitFor(
    async () => {
      const list = await listTargets();
      const s = await readShellStatus();
      const gone = !list.some((t) => t.url && t.url.includes("/peek-issue"));
      return gone && s && !s.qpOpen;
    },
    8000,
    150,
    "Quick Peek WebView destroyed after Escape"
  );
  console.log("[verify-quick-peek] PASS: Escape destroyed Quick Peek WebView immediately");

  // 6. Open Quick Peek on /peek-article, navigate inside it to /peek-article-2, then promote to Tab
  await cdpEval(
    initial.origin.webSocketDebuggerUrl,
    `(() => {
      document.getElementById("link-wiki").dispatchEvent(
        new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, altKey: true })
      );
      return true;
    })()`
  );
  const peekForPromote = await waitFor(
    async () => {
      const list = await listTargets();
      return list.find((t) => t.url && t.url.includes("/peek-article"));
    },
    10000,
    150,
    "Quick Peek for tab promotion"
  );

  await cdpEval(
    peekForPromote.webSocketDebuggerUrl,
    `(() => { document.getElementById("link-next").click(); return true; })()`
  );
  await waitFor(
    async () => {
      const s = await readShellStatus();
      return s && s.qpOpen && s.url.includes("/peek-article-2");
    },
    8000,
    150,
    "Quick Peek navigated internally to /peek-article-2"
  );

  await cdpEval(
    initial.shell.webSocketDebuggerUrl,
    `(() => { document.getElementById("quick-peek-promote-tab").click(); return true; })()`
  );
  const promotedTabState = await waitFor(
    async () => {
      const list = await listTargets();
      const s = await readShellStatus();
      const hasTabTarget = list.some((t) => t.url && t.url.includes("/peek-article-2"));
      return s && !s.qpOpen && s.tabCount === 2 && hasTabTarget ? s : null;
    },
    10000,
    150,
    "Quick Peek promoted to real tab at /peek-article-2"
  );
  assert(promotedTabState.tabCount === 2, "Expected 2 tabs after promoting Quick Peek to Tab");
  console.log("[verify-quick-peek] PASS: promoted Quick Peek (after internal nav) to real tab");

  // 7. Open Quick Peek on /peek-split via IPC and promote to Split View
  await cdpEval(
    initial.shell.webSocketDebuggerUrl,
    `(() => {
      window.ipc.postMessage(JSON.stringify({ cmd: "open_quick_peek", url: ${JSON.stringify(`${base}/peek-split`)} }));
      return true;
    })()`
  );
  await waitFor(
    async () => {
      const s = await readShellStatus();
      return s && s.qpOpen && s.url.includes("/peek-split");
    },
    10000,
    150,
    "Quick Peek open for /peek-split"
  );

  await cdpEval(
    initial.shell.webSocketDebuggerUrl,
    `(() => { document.getElementById("quick-peek-split").click(); return true; })()`
  );
  const splitState = await waitFor(
    async () => {
      const list = await listTargets();
      const s = await readShellStatus();
      const hasSplitTarget = list.some((t) => t.url && t.url.includes("/peek-split"));
      return s && !s.qpOpen && s.splitPaneCount >= 2 && hasSplitTarget ? s : null;
    },
    10000,
    150,
    "Quick Peek promoted to Split View"
  );
  assert(splitState.splitPaneCount >= 2, `Expected Split View with >= 2 panes (got ${splitState.splitPaneCount})`);
  console.log("[verify-quick-peek] PASS: promoted Quick Peek to Split View");

  console.log("[verify-quick-peek] ALL CHECKS PASSED");
} catch (err) {
  console.error("[verify-quick-peek] FAIL:", err);
  process.exitCode = 1;
} finally {
  await cleanup();
}
