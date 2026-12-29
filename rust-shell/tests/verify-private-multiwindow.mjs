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

// =========================================================================
// PART 1: Multi-window session restore — ONLY the foreground window's active
// tab may load; background restored windows MUST stay strictly Deferred (0 hits).
// =========================================================================
{
  const hits = new Map();
  const server = http.createServer((req, res) => {
    const urlPath = (req.url || "/").split("?")[0];
    hits.set(urlPath, (hits.get(urlPath) || 0) + 1);
    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store" });
    res.end(`<!doctype html><title>${urlPath}</title><h1>${urlPath}</h1>`);
  });

  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address();
  const base = `http://127.0.0.1:${port}`;

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-multiwin-restore-"));
  const session = {
    next_id: 50,
    active_window_id: 1,
    settings: {
      layout: "left",
      sidebar_collapsed: false,
      theme: "system",
      startup: "restore_session",
      search_engine_url: "https://www.google.com/search?q={}",
    },
    windows: [
      {
        id: 1,
        active_workspace_id: 10,
        workspaces: [
          {
            id: 10,
            name: "Espace principal",
            icon: "🌐",
            color: "blue",
            active_tab_id: 11,
            tabs: [
              { id: 11, url: `${base}/w1-active`, title: "W1 Active", pinned: false },
              { id: 12, url: `${base}/w1-bg`, title: "W1 BG", pinned: false },
            ],
          },
        ],
      },
      {
        id: 2,
        active_workspace_id: 20,
        workspaces: [
          {
            id: 20,
            name: "Deuxième fenêtre",
            icon: "💼",
            color: "purple",
            active_tab_id: 21,
            tabs: [
              { id: 21, url: `${base}/w2-active`, title: "W2 Active", pinned: false },
              { id: 22, url: `${base}/w2-bg`, title: "W2 BG", pinned: false },
            ],
          },
        ],
      },
    ],
  };
  fs.writeFileSync(path.join(tmpDir, "session.json"), JSON.stringify(session, null, 2));

  const child = spawn(exePath, [], {
    env: {
      ...process.env,
      CHROMANION_SHELL_DATA_DIR: tmpDir,
      CHROMANION_SHELL_HEADLESS: process.env.CHROMANION_SHELL_HEADLESS ?? "1",
    },
    stdio: "inherit",
  });

  const deadline = Date.now() + 8000;
  while (Date.now() < deadline && !(hits.get("/w1-active") >= 1)) {
    await new Promise((r) => setTimeout(r, 150));
  }
  await new Promise((r) => setTimeout(r, 1500));

  child.kill();
  await new Promise((r) => child.once("exit", r));
  server.close();
  await new Promise((r) => setTimeout(r, 400));
  try {
    fs.rmSync(tmpDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
  } catch (_) {}

  const summary = Object.fromEntries(hits.entries());
  console.log("[Part 1] Multi-window restore HTTP hits:", JSON.stringify(summary));

  const errors = [];
  if ((hits.get("/w1-active") || 0) !== 1) errors.push(`Expected /w1-active == 1, got ${hits.get("/w1-active") || 0}`);
  for (const p of ["/w1-bg", "/w2-active", "/w2-bg"]) {
    if ((hits.get(p) || 0) !== 0) {
      errors.push(`Expected ${p} == 0 (deferred/unfocused window), got ${hits.get(p)}`);
    }
  }
  if (errors.length > 0) {
    console.error("FAIL [Part 1]:", errors.join("; "));
    process.exit(1);
  }
  console.log("PASS [Part 1]: Foreground window loaded its active tab; background restored window stayed strictly Deferred (0 hits).");
}

// =========================================================================
// PART 2: Private browsing (with_incognito(true)) cookie isolation,
// multi-window creation/removal via chrome.windows, and zero disk persistence.
// =========================================================================
{
  const observedCookies = new Map();
  let report = null;

  const server = http.createServer((req, res) => {
    const parsed = new URL(req.url || "/", "http://127.0.0.1");
    const cookieHeader = req.headers.cookie || "";

    if (req.method === "POST" && parsed.pathname === "/priv-report") {
      let body = "";
      req.on("data", (c) => (body += c));
      req.on("end", () => {
        report = JSON.parse(body);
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

    if (parsed.pathname === "/set-cookie") {
      const val = parsed.searchParams.get("val") || "v";
      res.writeHead(200, {
        "Content-Type": "text/html; charset=utf-8",
        "Cache-Control": "no-store",
        "Set-Cookie": `chromanion_test=${val}; Path=/`,
      });
      res.end(`<!doctype html><title>Set ${val}</title><h1>Set ${val}</h1>`);
      return;
    }

    if (parsed.pathname === "/check-cookie") {
      const who = parsed.searchParams.get("who") || "unknown";
      observedCookies.set(who, cookieHeader);
      res.writeHead(200, {
        "Content-Type": "text/html; charset=utf-8",
        "Cache-Control": "no-store",
      });
      res.end(`<!doctype html><title>Check ${who}</title><h1>${cookieHeader}</h1>`);
      return;
    }

    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
    res.end("<!doctype html><title>OK</title>");
  });

  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address();
  const base = `http://127.0.0.1:${port}`;

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-private-test-"));
  const dataDir = path.join(tmpDir, "data");
  const extDir = path.join(tmpDir, "priv-ext");
  fs.mkdirSync(extDir, { recursive: true });

  fs.writeFileSync(
    path.join(extDir, "manifest.json"),
    JSON.stringify(
      {
        manifest_version: 3,
        name: "Private MultiWindow Verifier",
        version: "1.0",
        permissions: ["tabs"],
        host_permissions: [`${base}/*`],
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
    // 1. Set cookie in normal window
    const normTab = await chrome.tabs.create({ url: "${base}/set-cookie?val=normal_secret", active: true });
    await sleep(1400);
    await chrome.tabs.update(normTab.id, { url: "${base}/check-cookie?who=normal_before" });
    await sleep(1200);

    // 2. Open an Incognito (with_incognito(true)) window checking cookies
    const privWin = await chrome.windows.create({
      incognito: true,
      url: "${base}/check-cookie?who=private_initial",
      focused: true,
    });
    await sleep(1800);

    // 3. Set a different cookie INSIDE the private window
    const privTabId = privWin.tabs[0].id;
    await chrome.tabs.update(privTabId, { url: "${base}/set-cookie?val=incognito_secret" });
    await sleep(1400);
    await chrome.tabs.update(privTabId, { url: "${base}/check-cookie?who=private_after" });
    await sleep(1200);

    // 4. Verify normal window did NOT receive incognito_secret
    await chrome.tabs.update(normTab.id, { url: "${base}/check-cookie?who=normal_after" });
    await sleep(1200);

    const allWins = await chrome.windows.getAll({ populate: true });

    // 5. Close private window cleanly
    await chrome.windows.remove(privWin.id);
    await sleep(400);
    const winsAfterClose = await chrome.windows.getAll({});

    await fetch("${base}/priv-report", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        ok: true,
        privWinIncognito: privWin.incognito,
        winCountWithPrivate: allWins.length,
        winCountAfterClose: winsAfterClose.length,
      }),
    });
  } catch (err) {
    await fetch("${base}/priv-report", {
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

  const deadline = Date.now() + 20000;
  while (Date.now() < deadline && !report) {
    await new Promise((r) => setTimeout(r, 150));
  }

  child.kill();
  await new Promise((r) => child.once("exit", r));
  server.close();
  await new Promise((r) => setTimeout(r, 400));

  const sessionPath = path.join(dataDir, "session.json");
  const sessionRaw = fs.existsSync(sessionPath) ? fs.readFileSync(sessionPath, "utf8") : "";

  try {
    fs.rmSync(tmpDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
  } catch (_) {}

  console.log("[Part 2] Report:", JSON.stringify(report));
  console.log("[Part 2] Observed cookies:", JSON.stringify(Object.fromEntries(observedCookies.entries())));

  const errors = [];
  if (!report || !report.ok) errors.push(`Report failed: ${JSON.stringify(report)}`);
  if (report?.privWinIncognito !== true) errors.push("Private window did not report incognito: true");
  if (report?.winCountWithPrivate !== 2) errors.push(`Expected 2 windows with private open, got ${report?.winCountWithPrivate}`);
  if (report?.winCountAfterClose !== 1) errors.push(`Expected 1 window after closing private, got ${report?.winCountAfterClose}`);

  if (!(observedCookies.get("normal_before") || "").includes("normal_secret")) {
    errors.push(`Normal window did not keep its own cookie: ${observedCookies.get("normal_before")}`);
  }
  if ((observedCookies.get("private_initial") || "").includes("normal_secret")) {
    errors.push(`LEAK! Private window received normal window cookie: ${observedCookies.get("private_initial")}`);
  }
  if (!(observedCookies.get("private_after") || "").includes("incognito_secret")) {
    errors.push(`Private window did not retain its own InPrivate cookie: ${observedCookies.get("private_after")}`);
  }
  if ((observedCookies.get("normal_after") || "").includes("incognito_secret")) {
    errors.push(`LEAK! Normal window received private cookie: ${observedCookies.get("normal_after")}`);
  }
  if (sessionRaw.includes("incognito_secret") || sessionRaw.includes("private_initial")) {
    errors.push("LEAK! Private window URLs were persisted in session.json!");
  }

  if (errors.length > 0) {
    console.error("FAIL [Part 2]:", errors.join("; "));
    process.exit(1);
  }
  console.log("PASS [Part 2]: with_incognito(true) isolated cookies bidirectionally, multi-window create/close worked, and session.json stayed clean!");
}
