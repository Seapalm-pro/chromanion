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
      `<!doctype html><html><head><title>Split Page ${n}</title><script src="/script-${n}.js"></script></head><body><h1>Split Page ${n}</h1></body></html>`
    );
    return;
  }

  res.writeHead(204);
  res.end();
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const { port } = server.address();
const base = `http://127.0.0.1:${port}`;

function buildGrid4SplitSession() {
  return {
    next_id: 40,
    active_window_id: 1,
    settings: {
      layout: "left",
      sidebar_collapsed: false,
      theme: "system",
      startup: "restore_session",
      search_engine_url: "https://www.google.com/search?q={}",
      memory_saver_enabled: true,
      memory_saver_timeout_secs: 2,
      max_loaded_tabs: 4,
      protect_pinned_tabs: true,
      protect_audible_tabs: true,
    },
    windows: [
      {
        id: 1,
        active_workspace_id: 2,
        workspaces: [
          {
            id: 2,
            name: "Grille 2x2",
            icon: "💼",
            color: "blue",
            active_tab_id: 10,
            split_view: {
              layout: "grid4",
              pane_tab_ids: [10, 11, 12, 13],
              col_ratio: 0.48,
              col_ratio_2: 0.6667,
              row_ratio: 0.52,
            },
            tabs: [
              { id: 10, url: `${base}/page-1`, title: "Grid TL", pinned: false },
              { id: 11, url: `${base}/page-2`, title: "Grid TR", pinned: false },
              { id: 12, url: `${base}/page-3`, title: "Grid BL", pinned: false },
              { id: 13, url: `${base}/page-4`, title: "Grid BR", pinned: false },
              { id: 14, url: `${base}/page-5`, title: "Deferred BG", pinned: false },
            ],
          },
          {
            id: 3,
            name: "Autre espace",
            icon: "🌐",
            color: "purple",
            active_tab_id: 15,
            split_view: {
              layout: "columns2",
              pane_tab_ids: [15, 16],
              col_ratio: 0.5,
              col_ratio_2: 0.6667,
              row_ratio: 0.5,
            },
            tabs: [
              { id: 15, url: `${base}/page-6`, title: "Inactive WS Left", pinned: false },
              { id: 16, url: `${base}/page-7`, title: "Inactive WS Right", pinned: false },
            ],
          },
        ],
      },
    ],
  };
}

// Phase 1: Unfocused / minimized startup MUST load 0 tabs even with a 4-pane 2x2 Grid!
const tmpUnfocused = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-split-unfocused-"));
fs.writeFileSync(path.join(tmpUnfocused, "session.json"), JSON.stringify(buildGrid4SplitSession(), null, 2));

const unfocusedChild = spawn(exePath, ["--start-minimized"], {
  env: {
    ...process.env,
    CHROMANION_SHELL_DATA_DIR: tmpUnfocused,
    CHROMANION_SHELL_HEADLESS: process.env.CHROMANION_SHELL_HEADLESS ?? "1",
  },
  stdio: "inherit",
});

await new Promise((r) => setTimeout(r, 2500));
unfocusedChild.kill();
await new Promise((r) => unfocusedChild.once("exit", r));
await new Promise((r) => setTimeout(r, 300));
try {
  fs.rmSync(tmpUnfocused, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
} catch (_) {}

if (hits.size !== 0) {
  console.error("FAIL (Phase 1 - unfocused 2x2 split startup):", Object.fromEntries(hits.entries()));
  server.close();
  process.exit(1);
}

// Phase 2: Focused startup with Grid4 MUST load ALL 4 visible panes (/page-1..4),
// keep all 3 background/inactive-workspace tabs (/page-5..7) at 0 requests, and protect all 4 panes
// from Memory Saver!
const tmpFocused = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-split-focused-"));
fs.writeFileSync(path.join(tmpFocused, "session.json"), JSON.stringify(buildGrid4SplitSession(), null, 2));

const focusedChild = spawn(exePath, [], {
  env: {
    ...process.env,
    CHROMANION_SHELL_DATA_DIR: tmpFocused,
    CHROMANION_SHELL_HEADLESS: process.env.CHROMANION_SHELL_HEADLESS ?? "1",
    CHROMANION_SHELL_MEMORY_TIMEOUT_SECS: "2",
    CHROMANION_SHELL_SWEEP_MS: "500",
  },
  stdio: "inherit",
});

const deadline = Date.now() + 10000;
while (
  Date.now() < deadline &&
  ![1, 2, 3, 4].every((n) => hits.get(`/page-${n}`) >= 1 && hits.get(`/script-${n}.js`) >= 1)
) {
  await new Promise((r) => setTimeout(r, 150));
}

// Wait past the 2s memory saver timeout to confirm none of the 4 visible panes gets unloaded/reloaded
// and no deferred tab starts loading.
await new Promise((r) => setTimeout(r, 2600));

focusedChild.kill();
await new Promise((r) => focusedChild.once("exit", r));
server.close();
await new Promise((r) => setTimeout(r, 400));
try {
  fs.rmSync(tmpFocused, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
} catch (_) {}

const summary = Object.fromEntries(hits.entries());
console.log("Split View 2x2 Grid HTTP hits observed:", JSON.stringify(summary));

const errors = [];
for (const n of [1, 2, 3, 4]) {
  if (hits.get(`/page-${n}`) !== 1) errors.push(`Expected /page-${n} == 1, got ${hits.get(`/page-${n}`) || 0}`);
  if (hits.get(`/script-${n}.js`) !== 1) errors.push(`Expected /script-${n}.js == 1, got ${hits.get(`/script-${n}.js`) || 0}`);
}

for (const n of [5, 6, 7]) {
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

console.log(
  "PASS: Unfocused 2x2 grid split made 0 requests; focused 2x2 grid loaded all 4 panes simultaneously while 3 deferred tabs (including inactive workspace split) made 0 requests."
);
