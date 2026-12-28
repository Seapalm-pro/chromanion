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
  res.writeHead(200, { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store" });
  res.end(`<!doctype html><title>${urlPath}</title><h1>${urlPath}</h1>`);
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const { port } = server.address();
const base = `http://127.0.0.1:${port}`;

const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-unfocused-test-"));
const session = {
  next_id: 20,
  active_workspace_id: 1,
  settings: {
    layout: "left",
    sidebar_collapsed: false,
    theme: "system",
    startup: "restore_session",
    search_engine_url: "https://www.google.com/search?q={}",
    memory_saver_enabled: true,
    memory_saver_timeout_secs: 1800,
    max_loaded_tabs: 0,
    protect_pinned_tabs: true,
    protect_audible_tabs: true,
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
  ],
};
fs.writeFileSync(path.join(tmpDir, "session.json"), JSON.stringify(session, null, 2));

const child = spawn(exePath, ["--start-minimized"], {
  env: {
    ...process.env,
    CHROMANION_SHELL_DATA_DIR: tmpDir,
    CHROMANION_SHELL_HEADLESS: process.env.CHROMANION_SHELL_HEADLESS ?? "1",
  },
  stdio: "inherit",
});

// Wait 3.5 seconds while minimized/unfocused: ZERO tabs (not even active page-1!) may load.
await new Promise((r) => setTimeout(r, 3500));

child.kill();
await new Promise((r) => child.once("exit", r));
server.close();
await new Promise((r) => setTimeout(r, 400));
try {
  fs.rmSync(tmpDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
} catch (_) {}

const summary = Object.fromEntries(hits.entries());
console.log("HTTP hits while unfocused/minimized:", JSON.stringify(summary));

if (hits.size !== 0) {
  console.error("FAIL: Expected 0 HTTP requests while window starts unfocused/minimized, got:", summary);
  process.exit(1);
}

console.log("PASS: 0 tabs loaded (0 HTTP requests across all 3 tabs including active tab) when started unfocused/minimized.");
