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

const server = http.createServer((req, res) => {
  const urlPath = (req.url || "/").split("?")[0];
  hits.set(urlPath, (hits.get(urlPath) || 0) + 1);

  if (urlPath.startsWith("/script-")) {
    res.writeHead(200, {
      "Content-Type": "application/javascript; charset=utf-8",
      "Cache-Control": "no-store",
    });
    res.end("window.__loaded = true;");
    return;
  }

  const m = urlPath.match(/^\/page-(\d+)$/);
  if (m) {
    const n = m[1];
    res.writeHead(200, {
      "Content-Type": "text/html; charset=utf-8",
      "Cache-Control": "no-store",
    });
    res.end(
      `<!doctype html><html><head><title>Page ${n}</title><script src="/script-${n}.js"></script></head><body><h1>Page ${n}</h1></body></html>`
    );
    return;
  }

  res.writeHead(204);
  res.end();
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const { port } = server.address();
const base = `http://127.0.0.1:${port}`;

const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-shell-test-"));
const session = {
  next_id: 20,
  active_workspace_id: 1,
  settings: {
    layout: "left",
    sidebar_collapsed: false,
    theme: "system",
    startup: "restore_session",
    search_engine_url: "https://www.google.com/search?q={}",
  },
  workspaces: [
    {
      id: 1,
      name: "Espace principal",
      icon: "🌐",
      color: "blue",
      active_tab_id: 10,
      tabs: [
        { id: 10, url: `${base}/page-1`, title: "Page 1", pinned: false },
        { id: 11, url: `${base}/page-2`, title: "Page 2", pinned: false },
        { id: 12, url: `${base}/page-3`, title: "Page 3", pinned: false },
      ],
    },
    {
      id: 2,
      name: "Travail",
      icon: "💼",
      color: "purple",
      active_tab_id: 13,
      tabs: [
        { id: 13, url: `${base}/page-4`, title: "Page 4", pinned: false },
        { id: 14, url: `${base}/page-5`, title: "Page 5", pinned: false },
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
while (Date.now() < deadline && !(hits.get("/page-1") >= 1 && hits.get("/script-1.js") >= 1)) {
  await new Promise((r) => setTimeout(r, 150));
}
// Wait extra 1.5s to verify no background/deferred tabs start loading.
await new Promise((r) => setTimeout(r, 1500));

child.kill();
await new Promise((r) => child.once("exit", r));
server.close();

// WebView2 helper processes may take a moment to release file handles on Windows.
await new Promise((r) => setTimeout(r, 400));
try {
  fs.rmSync(tmpDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
} catch (_) {}

const summary = Object.fromEntries(hits.entries());
console.log("HTTP hits observed:", JSON.stringify(summary));

const errors = [];
if (hits.get("/page-1") !== 1) errors.push(`Expected /page-1 == 1, got ${hits.get("/page-1") || 0}`);
if (hits.get("/script-1.js") !== 1) errors.push(`Expected /script-1.js == 1, got ${hits.get("/script-1.js") || 0}`);
for (const n of [2, 3, 4, 5]) {
  if ((hits.get(`/page-${n}`) || 0) !== 0) {
    errors.push(`Deferred tab /page-${n} unexpectedly requested ${hits.get(`/page-${n}`)} time(s)`);
  }
  if ((hits.get(`/script-${n}.js`) || 0) !== 0) {
    errors.push(`Deferred script /script-${n}.js unexpectedly requested`);
  }
}

if (errors.length > 0) {
  console.error("FAIL:", errors.join("; "));
  process.exit(1);
}

console.log("PASS: 1 active tab loaded, 4 deferred tabs across 2 workspaces made 0 requests.");
