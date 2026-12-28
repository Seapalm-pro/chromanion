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
let report = null;

const server = http.createServer((req, res) => {
  const urlPath = (req.url || "/").split("?")[0];
  hits.set(urlPath, (hits.get(urlPath) || 0) + 1);

  if (req.method === "POST" && urlPath === "/mem-report") {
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

  res.writeHead(200, { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store" });
  res.end(`<!doctype html><title>${urlPath}</title><h1>${urlPath}</h1>`);
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const { port } = server.address();
const base = `http://127.0.0.1:${port}`;

const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-memsaver-test-"));
const dataDir = path.join(tmpDir, "data");
const extDir = path.join(tmpDir, "mem-ext");
fs.mkdirSync(extDir, { recursive: true });

fs.writeFileSync(
  path.join(extDir, "manifest.json"),
  JSON.stringify(
    {
      manifest_version: 3,
      name: "Memory Saver Verifier",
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
    // 1. Open Tab A in foreground -> loads!
    const tabA = await chrome.tabs.create({ url: "${base}/tab-a", active: true });
    await sleep(1200);
    const tabABefore = await chrome.tabs.get(tabA.id);

    // 2. Open Tab B in foreground -> Tab A moves to background!
    const tabB = await chrome.tabs.create({ url: "${base}/tab-b", active: true });
    await sleep(3200); // > 2s auto-unload timeout

    const tabAAfterSleep = await chrome.tabs.get(tabA.id);
    const tabBAfterSleep = await chrome.tabs.get(tabB.id);

    // 3. Re-activate Tab A -> must reload cleanly!
    await chrome.tabs.update(tabA.id, { active: true });
    await sleep(1200);
    const tabAAfterWake = await chrome.tabs.get(tabA.id);

    await fetch("${base}/mem-report", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        ok: true,
        tabABeforeDiscarded: tabABefore.discarded,
        tabAAfterSleepDiscarded: tabAAfterSleep.discarded,
        tabBAfterSleepDiscarded: tabBAfterSleep.discarded,
        tabAAfterWakeDiscarded: tabAAfterWake.discarded,
      }),
    });
  } catch (err) {
    await fetch("${base}/mem-report", {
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
    CHROMANION_SHELL_MEMORY_TIMEOUT_SECS: "2",
    CHROMANION_SHELL_SWEEP_MS: "250",
    CHROMANION_SHELL_HEADLESS: process.env.CHROMANION_SHELL_HEADLESS ?? "1",
  },
  stdio: "inherit",
});

const deadline = Date.now() + 14000;
while (Date.now() < deadline && !report) {
  await new Promise((r) => setTimeout(r, 150));
}

child.kill();
await new Promise((r) => child.once("exit", r));
server.close();
await new Promise((r) => setTimeout(r, 400));
try {
  fs.rmSync(tmpDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
} catch (_) {}

const summary = Object.fromEntries(hits.entries());
console.log("Memory saver report:", JSON.stringify(report));
console.log("HTTP hits:", JSON.stringify(summary));

const errors = [];
if (!report || !report.ok) errors.push(`Report failed: ${JSON.stringify(report)}`);
if (report?.tabABeforeDiscarded !== false) errors.push("Tab A should be loaded initially");
if (report?.tabAAfterSleepDiscarded !== true) errors.push("Idle background Tab A was NOT auto-unloaded!");
if (report?.tabBAfterSleepDiscarded !== false) errors.push("Active Tab B was erroneously unloaded!");
if (report?.tabAAfterWakeDiscarded !== false) errors.push("Tab A did not wake up when re-activated!");
if ((hits.get("/tab-a") || 0) < 2) errors.push(`Expected /tab-a to reload on wake (>=2 hits), got ${hits.get("/tab-a") || 0}`);

if (errors.length > 0) {
  console.error("FAIL:", errors.join("; "));
  process.exit(1);
}

console.log("PASS: Idle background Tab A was automatically unloaded after timeout, active Tab B stayed alive, and Tab A reloaded cleanly when re-selected!");
