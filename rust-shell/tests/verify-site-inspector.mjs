/**
 * End-to-end verification of Site Inspector & Per-Domain Permissions:
 * 1. Global `block_popups: true` blocks `window.open()` on domains without exception (127.0.0.1).
 * 2. Per-domain pop-up exception (`popups: "allow"` for `localhost` in site-permissions.json)
 *    allows `window.open()` on `localhost` even while global `block_popups` is true!
 * 3. Per-domain WebView2 permissions (`notifications: "allow"`, `geolocation: "deny"` for `localhost`)
 *    are enforced natively in WebView2 (`Notification.requestPermission()` -> `"granted"`,
 *    `navigator.permissions.query({ name: "geolocation" })` -> `"denied"`).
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
const binPath = path.join(rootDir, "target", "release", "chromanion-shell.exe");
const headless = process.env.CHROMANION_SHELL_HEADLESS !== "0";

if (!fs.existsSync(binPath)) {
  console.error(`Release binary not found at ${binPath}. Run 'cargo build --release' first.`);
  process.exit(1);
}

const hits = new Map();
const reports = {};

const server = http.createServer((req, res) => {
  const urlObj = new URL(req.url, "http://localhost");
  const p = urlObj.pathname;
  hits.set(p, (hits.get(p) || 0) + 1);

  if (p === "/report") {
    for (const [k, v] of urlObj.searchParams.entries()) {
      reports[k] = v;
    }
    res.writeHead(200, { "Content-Type": "text/plain" });
    res.end("ok");
    return;
  }

  if (p === "/blocked-host") {
    const port = server.address().port;
    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
    res.end(`<!doctype html><title>Blocked Host</title><h1>Blocked Host</h1>
      <script>
        window.open("http://127.0.0.1:${port}/popup-from-blocked", "_blank");
        fetch("/report?blocked_host_loaded=1");
      </script>`);
    return;
  }

  if (p === "/allowed-host") {
    const port = server.address().port;
    res.writeHead(200, {
      "Content-Type": "text/html; charset=utf-8",
      "Set-Cookie": "chromanion_site_ck=ok123; Path=/",
    });
    res.end(`<!doctype html><title>Allowed Host</title><h1>Allowed Host</h1>
      <script>
        (async () => {
          try {
            const notif = await Notification.requestPermission();
            await fetch("/report?notif=" + encodeURIComponent(notif));
          } catch (e) {
            await fetch("/report?notif=err:" + encodeURIComponent(String(e)));
          }
          try {
            const geo = await navigator.permissions.query({ name: "geolocation" });
            await fetch("/report?geo=" + encodeURIComponent(geo.state));
          } catch (e) {
            await fetch("/report?geo=err:" + encodeURIComponent(String(e)));
          }
          window.open("http://localhost:${port}/popup-from-allowed", "_blank");
          await fetch("/report?allowed_host_done=1");
        })();
      </script>`);
    return;
  }

  if (p === "/popup-from-blocked" || p === "/popup-from-allowed") {
    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
    res.end(`<!doctype html><title>${p}</title><h1>${p}</h1>`);
    return;
  }

  res.writeHead(200, { "Content-Type": "text/plain" });
  res.end("ok");
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const port = server.address().port;

const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-site-inspector-"));

function writeSessionAndPerms(activeUrl) {
  const session = {
    version: 1,
    next_id: 100,
    active_workspace_id: 1,
    settings: {
      block_popups: true,
      startup: "restore_session",
      memory_saver_enabled: false,
    },
    workspaces: [
      {
        id: 1,
        name: "Test",
        icon: "🌐",
        color: "blue",
        active_tab_id: 10,
        tabs: [
          {
            id: 10,
            url: activeUrl,
            title: "Test Tab",
            pinned: false,
          },
        ],
      },
    ],
  };
  fs.writeFileSync(path.join(dataDir, "session.json"), JSON.stringify(session, null, 2));

  const perms = {
    domains: {
      localhost: {
        notifications: "allow",
        geolocation: "deny",
        popups: "allow",
      },
    },
  };
  fs.writeFileSync(path.join(dataDir, "site-permissions.json"), JSON.stringify(perms, null, 2));
}

async function runPhase(activeUrl, waitCondition, timeoutMs = 15000) {
  writeSessionAndPerms(activeUrl);
  const child = spawn(binPath, headless ? ["--headless"] : [], {
    env: {
      ...process.env,
      CHROMANION_SHELL_DATA_DIR: dataDir,
      CHROMANION_SHELL_HEADLESS: headless ? "1" : "0",
    },
    stdio: "ignore",
  });

  const deadline = Date.now() + timeoutMs;
  try {
    while (Date.now() < deadline && !waitCondition()) {
      await new Promise((r) => setTimeout(r, 150));
    }
    // Brief grace window to make sure any blocked pop-up doesn't fire late
    await new Promise((r) => setTimeout(r, 900));
  } finally {
    try {
      child.kill();
    } catch (_) {}
    await new Promise((r) => setTimeout(r, 400));
  }
}

function assert(cond, msg) {
  if (!cond) {
    throw new Error(`ASSERTION FAILED: ${msg}`);
  }
}

try {
  // Phase 1: 127.0.0.1 has NO pop-up exception -> global block_popups=true MUST block its popup
  await runPhase(
    `http://127.0.0.1:${port}/blocked-host`,
    () => reports.blocked_host_loaded === "1"
  );
  assert(
    (hits.get("/blocked-host") || 0) >= 1,
    "Phase 1: /blocked-host did not load"
  );
  assert(
    (hits.get("/popup-from-blocked") || 0) === 0,
    `Phase 1: Pop-up from 127.0.0.1 should have been blocked, got ${hits.get("/popup-from-blocked")} hits`
  );

  // Phase 2: localhost has popups=allow, notifications=allow, geolocation=deny
  await runPhase(
    `http://localhost:${port}/allowed-host`,
    () =>
      reports.allowed_host_done === "1" &&
      (hits.get("/popup-from-allowed") || 0) >= 1 &&
      Boolean(reports.notif) &&
      Boolean(reports.geo)
  );
  assert(
    (hits.get("/allowed-host") || 0) >= 1,
    "Phase 2: /allowed-host did not load"
  );
  assert(
    (hits.get("/popup-from-allowed") || 0) >= 1,
    "Phase 2: Pop-up from localhost should have been allowed by per-domain exception"
  );
  assert(
    reports.notif === "granted",
    `Phase 2: Expected notifications='granted' on localhost, got '${reports.notif}'`
  );
  assert(
    reports.geo === "denied",
    `Phase 2: Expected geolocation='denied' on localhost, got '${reports.geo}'`
  );

  console.log(
    `PASS: Site Inspector & per-domain permissions verified (127.0.0.1 popup blocked=0 hits, localhost popup exception allowed=${hits.get("/popup-from-allowed")} hit, notifications=${reports.notif}, geolocation=${reports.geo}).`
  );
} finally {
  server.close();
  try {
    fs.rmSync(dataDir, { recursive: true, force: true });
  } catch (_) {}
}
