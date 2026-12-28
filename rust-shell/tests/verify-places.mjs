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

  if (urlPath === "/visited-page") {
    res.writeHead(200, {
      "Content-Type": "text/html; charset=utf-8",
      "Cache-Control": "no-store",
    });
    res.end(
      `<!doctype html><html><head><title>Page Visitée Réelle</title></head><body><h1>Visite enregistrée</h1></body></html>`
    );
    return;
  }

  res.writeHead(200, {
    "Content-Type": "text/html; charset=utf-8",
    "Cache-Control": "no-store",
  });
  res.end(`<!doctype html><title>${urlPath}</title><h1>${urlPath}</h1>`);
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const { port } = server.address();
const base = `http://127.0.0.1:${port}`;

const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-places-test-"));

// Pre-seed bookmarks.json to verify persistence across restarts
const seededBookmarks = {
  next_id: 3,
  items: [
    {
      id: 1,
      url: `${base}/bookmarked-page`,
      title: "Page Favorite",
      folder: "Barre de favoris",
      created_at_ms: Date.now() - 60_000,
    },
    {
      id: 2,
      url: "https://www.rust-lang.org",
      title: "Rust Language",
      folder: "Autres favoris",
      created_at_ms: Date.now() - 30_000,
    },
  ],
};
fs.writeFileSync(
  path.join(tmpDir, "bookmarks.json"),
  JSON.stringify(seededBookmarks, null, 2)
);

// Session with 1 active tab + 1 deferred background tab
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
        { id: 10, url: `${base}/visited-page`, title: "Initial", pinned: false },
        { id: 11, url: `${base}/deferred-never-visited`, title: "En attente", pinned: false },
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

const historyPath = path.join(tmpDir, "history.json");
const deadline = Date.now() + 10_000;
let historyJson = null;

while (Date.now() < deadline) {
  if (fs.existsSync(historyPath)) {
    try {
      const parsed = JSON.parse(fs.readFileSync(historyPath, "utf8"));
      const entry = (parsed.items || []).find((i) => i.url === `${base}/visited-page`);
      if (entry && entry.title === "Page Visitée Réelle") {
        historyJson = parsed;
        break;
      }
      historyJson = parsed;
    } catch (_) {}
  }
  await new Promise((r) => setTimeout(r, 150));
}

// Allow a brief window to confirm deferred tab never fires
await new Promise((r) => setTimeout(r, 800));

child.kill();
await new Promise((r) => child.once("exit", r));
server.close();

let bookmarksAfter = null;
try {
  bookmarksAfter = JSON.parse(fs.readFileSync(path.join(tmpDir, "bookmarks.json"), "utf8"));
} catch (_) {}
if (!historyJson && fs.existsSync(historyPath)) {
  try {
    historyJson = JSON.parse(fs.readFileSync(historyPath, "utf8"));
  } catch (_) {}
}

await new Promise((r) => setTimeout(r, 400));
try {
  fs.rmSync(tmpDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
} catch (_) {}

console.log("HTTP hits:", JSON.stringify(Object.fromEntries(hits.entries())));
console.log("Persisted history.json:", JSON.stringify(historyJson));
console.log("Persisted bookmarks.json:", JSON.stringify(bookmarksAfter));

const errors = [];
if ((hits.get("/visited-page") || 0) < 1) {
  errors.push("Active tab /visited-page did not load");
}
if ((hits.get("/deferred-never-visited") || 0) !== 0) {
  errors.push("Deferred tab /deferred-never-visited unexpectedly loaded");
}

const visitedEntry = (historyJson?.items || []).find((i) => i.url === `${base}/visited-page`);
if (!visitedEntry) {
  errors.push("history.json missing visited active tab URL");
} else {
  if (visitedEntry.title !== "Page Visitée Réelle") {
    errors.push(`Expected history title 'Page Visitée Réelle', got '${visitedEntry.title}'`);
  }
  if ((visitedEntry.visit_count || 0) < 1) {
    errors.push(`Expected visit_count >= 1, got ${visitedEntry.visit_count}`);
  }
}

const deferredEntry = (historyJson?.items || []).find(
  (i) => i.url === `${base}/deferred-never-visited`
);
if (deferredEntry) {
  errors.push("Deferred tab URL was erroneously recorded in history.json");
}

if (!bookmarksAfter || (bookmarksAfter.items || []).length !== 2) {
  errors.push("bookmarks.json did not preserve the 2 seeded bookmarks");
}

if (errors.length > 0) {
  console.error("FAIL:", errors.join("; "));
  process.exit(1);
}

console.log(
  "PASS: Active tab visit persisted to history.json with live document.title, deferred tab stayed out of history (0 requests), and bookmarks.json persisted cleanly!"
);
