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

  const m = urlPath.match(/^\/group-page-(\d+)$/);
  if (m) {
    const n = m[1];
    res.writeHead(200, {
      "Content-Type": "text/html; charset=utf-8",
      "Cache-Control": "no-store",
    });
    res.end(`<!doctype html><html><head><title>Grouped Page ${n}</title></head><body><h1>Grouped Page ${n}</h1></body></html>`);
    return;
  }

  res.writeHead(204);
  res.end();
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const { port } = server.address();
const base = `http://127.0.0.1:${port}`;

const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-tab-comfort-test-"));
const sessionPath = path.join(tmpDir, "session.json");

// Session with collapsed sidebar + auto-expand + hover preview + 2 sub-groups (1 collapsed, 1 expanded)
const session = {
  next_id: 50,
  active_window_id: 1,
  settings: {
    layout: "left",
    sidebar_collapsed: true,
    sidebar_auto_expand_on_hover: true,
    show_tab_hover_preview: true,
    theme: "dark",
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
          active_tab_id: 21,
          tab_groups: [
            { id: 30, title: "Docs", color: "emerald", collapsed: false },
            { id: 31, title: "Veille", color: "amber", collapsed: true },
          ],
          tabs: [
            { id: 21, url: `${base}/group-page-1`, title: "Grouped Page 1", pinned: false, group_id: 30 },
            { id: 22, url: `${base}/group-page-2`, title: "Grouped Page 2", pinned: false, group_id: 30 },
            { id: 23, url: `${base}/group-page-3`, title: "Grouped Page 3", pinned: false, group_id: 31 },
            { id: 24, url: `${base}/group-page-4`, title: "Ungrouped Page 4", pinned: false },
          ],
        },
      ],
    },
  ],
};
fs.writeFileSync(sessionPath, JSON.stringify(session, null, 2));

const child = spawn(exePath, [], {
  env: {
    ...process.env,
    CHROMANION_SHELL_DATA_DIR: tmpDir,
    CHROMANION_SHELL_HEADLESS: process.env.CHROMANION_SHELL_HEADLESS ?? "1",
  },
  stdio: "inherit",
});

const deadline = Date.now() + 8000;
while (Date.now() < deadline && (hits.get("/group-page-1") || 0) < 1) {
  await new Promise((r) => setTimeout(r, 150));
}
await new Promise((r) => setTimeout(r, 1200));

child.kill();
await new Promise((r) => child.once("exit", r));
server.close();

await new Promise((r) => setTimeout(r, 400));

const saved = JSON.parse(fs.readFileSync(sessionPath, "utf8"));
try {
  fs.rmSync(tmpDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
} catch (_) {}

const errors = [];
if ((hits.get("/group-page-1") || 0) !== 1) {
  errors.push(`Expected active grouped tab /group-page-1 == 1, got ${hits.get("/group-page-1") || 0}`);
}
for (const n of [2, 3, 4]) {
  if ((hits.get(`/group-page-${n}`) || 0) !== 0) {
    errors.push(`Deferred tab /group-page-${n} unexpectedly loaded (${hits.get(`/group-page-${n}`)})`);
  }
}

const ws = saved.windows?.[0]?.workspaces?.[0];
if (!ws || !Array.isArray(ws.tab_groups) || ws.tab_groups.length !== 2) {
  errors.push(`Expected 2 persisted tab_groups, got ${JSON.stringify(ws?.tab_groups)}`);
} else {
  if (ws.tab_groups[0].title !== "Docs" || ws.tab_groups[0].collapsed !== false) {
    errors.push(`Unexpected first group: ${JSON.stringify(ws.tab_groups[0])}`);
  }
  if (ws.tab_groups[1].title !== "Veille" || ws.tab_groups[1].collapsed !== true) {
    errors.push(`Unexpected second group: ${JSON.stringify(ws.tab_groups[1])}`);
  }
}
if (saved.settings?.sidebar_auto_expand_on_hover !== true || saved.settings?.show_tab_hover_preview !== true) {
  errors.push(`Tab comfort settings not preserved: ${JSON.stringify(saved.settings)}`);
}

if (errors.length > 0) {
  console.error("FAIL:", errors.join("; "));
  process.exit(1);
}

console.log("PASS: Tab sub-groups & tab comfort settings persisted cleanly with strict deferred loading (1 active, 3 deferred = 0 requests).");
