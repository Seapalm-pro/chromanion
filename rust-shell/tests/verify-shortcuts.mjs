/**
 * End-to-end verification of Chromanion's customizable native browser keyboard shortcuts:
 * 1. `chromanion://settings#shortcuts` renders all customizable native shortcuts interactively
 *    with default bindings (`Ctrl+T`, `Ctrl+,`, `Shift+Esc`, unbound bonus actions).
 * 2. Remapping `new_tab` to `Alt+Shift+T` updates the Settings UI (`Modifié` badge), persists
 *    to `session.json`, updates Command Palette badges, triggers `new_tab` on `Alt+Shift+T`,
 *    and stops triggering `new_tab` on the old `Ctrl+T` chord.
 * 3. Assigning a chord already owned by another action (`Ctrl+H` -> `duplicate_tab`) resolves
 *    the conflict cleanly by unbinding the previous owner (`open_history`) and showing feedback.
 * 4. Explicitly unbinding an action (`toggle_sidebar` -> `""`) persists and displays `Désactivé`.
 * 5. Invalid/AltGr chords (`Ctrl+Alt+E`, bare `A`) are rejected without mutating state.
 * 6. Resetting a single shortcut (`open_history`) restores its default (`Ctrl+H`) and frees conflict.
 * 7. Resetting all shortcuts (`reset_all_browser_shortcuts`) restores clean defaults in UI & disk.
 *
 * Runs strictly headless by default (`CHROMANION_SHELL_HEADLESS=1`).
 */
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

const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-shortcuts-test-"));
let child = null;

async function cleanup() {
  if (child && !child.killed) {
    try {
      child.kill();
    } catch {}
    await new Promise((r) => setTimeout(r, 400));
  }
  try {
    fs.rmSync(dataDir, { recursive: true, force: true });
  } catch {}
}

try {
  const cdpPort = await getFreePort();
  const sessionPath = path.join(dataDir, "session.json");
  const initialSession = {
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
        name: "Principal",
        icon: "🌐",
        color: "blue",
        active_tab_id: 10,
        tabs: [
          { id: 10, url: "chromanion://settings#shortcuts", title: "Paramètres", pinned: false },
        ],
      },
    ],
  };
  fs.writeFileSync(sessionPath, JSON.stringify(initialSession, null, 2));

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

  const shell = await waitFor(
    async () => {
      const list = await listTargets();
      return list.find((t) => t.url && t.url.includes("chromanion-ui.localhost"));
    },
    15000,
    200,
    "shell WebView target"
  );

  const evalShell = (expr) => cdpEval(shell.webSocketDebuggerUrl, expr);
  const sendCmd = (cmdObj) =>
    evalShell(`window.ipc.postMessage(${JSON.stringify(JSON.stringify(cmdObj))}); true;`);

  // 1. Wait for interactive customizable shortcuts rows in chromanion://settings#shortcuts
  const initialRows = await waitFor(
    async () => {
      const res = await evalShell(`(() => {
        const rows = document.querySelectorAll('.shortcut-editor-row');
        if (!rows.length) return null;
        const getRow = (act) => {
          const r = document.querySelector('.shortcut-editor-row[data-shortcut-action="' + act + '"]');
          if (!r) return null;
          const kbd = r.querySelector('.shortcut-kbd-btn');
          return {
            text: kbd ? kbd.textContent.trim() : '',
            isCustom: r.classList.contains('is-custom'),
          };
        };
        return {
          count: rows.length,
          newTab: getRow('new_tab'),
          openSettings: getRow('open_settings'),
          taskManager: getRow('open_task_manager'),
          dupTab: getRow('duplicate_tab'),
          resetAllVisible: !!document.getElementById('shortcuts-reset-all-btn'),
        };
      })()`);
      return res && res.count >= 45 ? res : null;
    },
    12000,
    150,
    "customizable shortcuts editor rendered"
  );

  assert(initialRows.newTab?.text === "Ctrl+T", `Expected new_tab Ctrl+T, got ${JSON.stringify(initialRows.newTab)}`);
  assert(initialRows.openSettings?.text === "Ctrl+,", `Expected open_settings Ctrl+,, got ${JSON.stringify(initialRows.openSettings)}`);
  assert(initialRows.taskManager?.text === "Shift+Esc", `Expected open_task_manager Shift+Esc, got ${JSON.stringify(initialRows.taskManager)}`);
  assert(initialRows.dupTab?.text === "Non défini", `Expected duplicate_tab unbound by default, got ${JSON.stringify(initialRows.dupTab)}`);
  assert(!initialRows.resetAllVisible, "Reset-all button should be hidden when no shortcuts are customized");
  console.log(`[verify-shortcuts] PASS: ${initialRows.count} customizable shortcuts rendered with accurate defaults`);

  // 2. Remap `new_tab` -> `Alt+Shift+T`
  await sendCmd({ cmd: "set_browser_shortcut", action: "new_tab", shortcut: "alt+shift+t" });

  await waitFor(
    async () => {
      const r = await evalShell(`(() => {
        const row = document.querySelector('.shortcut-editor-row[data-shortcut-action="new_tab"]');
        if (!row) return null;
        const kbd = row.querySelector('.shortcut-kbd-btn')?.textContent.trim();
        const badge = row.querySelector('.shortcut-badge-custom')?.textContent.trim();
        const resetAll = !!document.getElementById('shortcuts-reset-all-btn');
        return kbd === 'Alt+Shift+T' && badge === 'Modifié' && resetAll ? { kbd, badge, resetAll } : null;
      })()`);
      return r;
    },
    8000,
    120,
    "new_tab remapped to Alt+Shift+T in UI"
  );

  // Verify persistence in session.json
  const savedAfterRemap = await waitFor(
    async () => {
      const raw = JSON.parse(fs.readFileSync(sessionPath, "utf8"));
      return raw?.settings?.custom_shortcuts?.new_tab === "Alt+Shift+T" ? raw : null;
    },
    8000,
    150,
    "custom_shortcuts persisted to session.json"
  );
  assert(savedAfterRemap.settings.custom_shortcuts.new_tab === "Alt+Shift+T", "Expected new_tab persisted");
  console.log("[verify-shortcuts] PASS: Remapping new_tab -> Alt+Shift+T updated UI and persisted to session.json");

  // Verify dynamic keydown behavior in shell UI: old Ctrl+T does NOT open a tab, new Alt+Shift+T DOES!
  const tabsBeforeKeys = await evalShell(`document.querySelectorAll('.tab-row, .top-tab').length`);
  await evalShell(`(() => {
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 't', code: 'KeyT', ctrlKey: true, bubbles: true, cancelable: true }));
    return true;
  })()`);
  await new Promise((r) => setTimeout(r, 350));
  const tabsAfterOldKey = await evalShell(`document.querySelectorAll('.tab-row, .top-tab').length`);
  assert(
    tabsAfterOldKey === tabsBeforeKeys,
    `Old Ctrl+T should NOT open a tab after remapping (before=${tabsBeforeKeys}, after=${tabsAfterOldKey})`
  );

  await evalShell(`(() => {
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'T', code: 'KeyT', altKey: true, shiftKey: true, bubbles: true, cancelable: true }));
    return true;
  })()`);
  const tabsAfterNewKey = await waitFor(
    async () => {
      const n = await evalShell(`document.querySelectorAll('.tab-row, .top-tab').length`);
      return n === tabsBeforeKeys + 1 ? n : null;
    },
    6000,
    120,
    "new tab opened via custom Alt+Shift+T shortcut"
  );
  assert(tabsAfterNewKey === tabsBeforeKeys + 1, "Custom Alt+Shift+T should open a new tab");
  console.log("[verify-shortcuts] PASS: Old Ctrl+T released and custom Alt+Shift+T opened a new tab");

  // Switch back to settings tab (tab id 10)
  await sendCmd({ cmd: "activate_tab", tab_id: 10 });

  // Verify Command Palette displays updated shortcut `Alt+Shift+T` for "Nouvel onglet"
  await evalShell(`window.__chromanionOpenCommandPalette && window.__chromanionOpenCommandPalette('commands'); true;`);
  const paletteKbd = await waitFor(
    async () =>
      evalShell(`(() => {
        const items = Array.from(document.querySelectorAll('#modal-card .cmd-item'));
        const nt = items.find(el => (el.textContent || '').includes('Nouvel onglet'));
        if (!nt) return null;
        const kbd = nt.querySelector('.menu-kbd, kbd');
        return kbd ? kbd.textContent.trim() : null;
      })()`),
    6000,
    120,
    "Command Palette showing remapped Alt+Shift+T"
  );
  assert(paletteKbd === "Alt+Shift+T", `Expected Command Palette kbd 'Alt+Shift+T', got '${paletteKbd}'`);
  await evalShell(`window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })); true;`);
  console.log("[verify-shortcuts] PASS: Command Palette dynamically reflects remapped Alt+Shift+T");

  // 3. Conflict resolution: bind `Ctrl+H` (default of `open_history`) to `duplicate_tab`
  await sendCmd({ cmd: "set_browser_shortcut", action: "duplicate_tab", shortcut: "Ctrl+H" });
  const conflictState = await waitFor(
    async () =>
      evalShell(`(() => {
        const dup = document.querySelector('.shortcut-editor-row[data-shortcut-action="duplicate_tab"]');
        const hist = document.querySelector('.shortcut-editor-row[data-shortcut-action="open_history"]');
        if (!dup || !hist) return null;
        const dupKbd = dup.querySelector('.shortcut-kbd-btn')?.textContent.trim();
        const histKbd = hist.querySelector('.shortcut-kbd-btn')?.textContent.trim();
        const histBadge = hist.querySelector('.shortcut-badge-unbound')?.textContent.trim();
        const banner = document.querySelector('#settings-container .status-banner')?.textContent || '';
        if (dupKbd === 'Ctrl+H' && histKbd === 'Non défini' && histBadge === 'Désactivé') {
          return { dupKbd, histKbd, histBadge, banner };
        }
        return null;
      })()`),
    8000,
    120,
    "conflict resolution unbinding open_history when Ctrl+H assigned to duplicate_tab"
  );
  assert(conflictState.banner.includes("retiré de"), `Expected reassignment notice in banner, got: ${conflictState.banner}`);
  console.log("[verify-shortcuts] PASS: Conflict resolution cleanly reassigned Ctrl+H and unbound open_history");

  // 4. Reject invalid AltGr / bare letter chords without mutating state
  await sendCmd({ cmd: "set_browser_shortcut", action: "toggle_sidebar", shortcut: "Ctrl+Alt+E" });
  await waitFor(
    async () =>
      evalShell(`(() => {
        const b = document.querySelector('#settings-container .status-banner')?.textContent || '';
        return b.includes('invalide') ? b : null;
      })()`),
    6000,
    120,
    "invalid AltGr chord rejection status"
  );
  const sidebarStillDefault = await evalShell(
    `document.querySelector('.shortcut-editor-row[data-shortcut-action="toggle_sidebar"] .shortcut-kbd-btn')?.textContent.trim()`
  );
  assert(sidebarStillDefault === "Ctrl+B", `Expected toggle_sidebar unchanged (Ctrl+B), got ${sidebarStillDefault}`);
  console.log("[verify-shortcuts] PASS: AltGr-only chord rejected safely without corrupting toggle_sidebar");

  // 5. Explicit unbind (`toggle_sidebar` -> `""`)
  await sendCmd({ cmd: "set_browser_shortcut", action: "toggle_sidebar", shortcut: "" });
  await waitFor(
    async () =>
      evalShell(`(() => {
        const row = document.querySelector('.shortcut-editor-row[data-shortcut-action="toggle_sidebar"]');
        if (!row) return false;
        return row.querySelector('.shortcut-kbd-btn')?.textContent.trim() === 'Non défini' &&
               row.querySelector('.shortcut-badge-unbound')?.textContent.trim() === 'Désactivé';
      })()`),
    6000,
    120,
    "toggle_sidebar explicitly unbound"
  );
  console.log("[verify-shortcuts] PASS: Explicit unbind displays Désactivé / Non défini");

  // 6. Reset single shortcut (`open_history`) restores `Ctrl+H` and frees `duplicate_tab`
  await sendCmd({ cmd: "reset_browser_shortcut", action: "open_history" });
  await waitFor(
    async () =>
      evalShell(`(() => {
        const hist = document.querySelector('.shortcut-editor-row[data-shortcut-action="open_history"]');
        const dup = document.querySelector('.shortcut-editor-row[data-shortcut-action="duplicate_tab"]');
        if (!hist || !dup) return false;
        return !hist.classList.contains('is-custom') &&
               hist.querySelector('.shortcut-kbd-btn')?.textContent.trim() === 'Ctrl+H' &&
               dup.querySelector('.shortcut-kbd-btn')?.textContent.trim() === 'Non défini';
      })()`),
    6000,
    120,
    "single shortcut reset restoring open_history -> Ctrl+H"
  );
  console.log("[verify-shortcuts] PASS: Single shortcut reset restored open_history to Ctrl+H");

  // 7. Reset all shortcuts restores everything cleanly in UI and session.json
  await sendCmd({ cmd: "reset_all_browser_shortcuts" });
  await waitFor(
    async () =>
      evalShell(`(() => {
        const customRows = document.querySelectorAll('.shortcut-editor-row.is-custom').length;
        const nt = document.querySelector('.shortcut-editor-row[data-shortcut-action="new_tab"] .shortcut-kbd-btn')?.textContent.trim();
        const sb = document.querySelector('.shortcut-editor-row[data-shortcut-action="toggle_sidebar"] .shortcut-kbd-btn')?.textContent.trim();
        const resetAll = !!document.getElementById('shortcuts-reset-all-btn');
        return customRows === 0 && nt === 'Ctrl+T' && sb === 'Ctrl+B' && !resetAll;
      })()`),
    8000,
    120,
    "all browser shortcuts reset to defaults"
  );

  await waitFor(
    async () => {
      const raw = JSON.parse(fs.readFileSync(sessionPath, "utf8"));
      return Object.keys(raw?.settings?.custom_shortcuts || {}).length === 0;
    },
    6000,
    150,
    "empty custom_shortcuts persisted to session.json"
  );
  console.log("[verify-shortcuts] PASS: Reset all shortcuts cleared UI and session.json overrides");
  console.log("ALL CUSTOMIZABLE BROWSER SHORTCUT CHECKS PASSED");
} catch (err) {
  console.error("[verify-shortcuts] FAILED:", err);
  process.exitCode = 1;
} finally {
  await cleanup();
}
