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

const payload = "Chromanion download manager verification payload\n" + "0123456789abcdef".repeat(512);
const expectedBytes = Buffer.byteLength(payload, "utf8");
const hits = new Map();

const server = http.createServer((req, res) => {
  const urlPath = (req.url || "/").split("?")[0];
  hits.set(urlPath, (hits.get(urlPath) || 0) + 1);

  if (urlPath === "/trigger") {
    res.writeHead(200, {
      "Content-Type": "text/html; charset=utf-8",
      "Cache-Control": "no-store",
    });
    res.end(`<!doctype html>
<html>
  <head><title>Download Trigger</title></head>
  <body>
    <a id="dl1" href="/files/chromanion-sample.txt?n=1" download="chromanion-sample.txt">Download 1</a>
    <a id="dl2" href="/files/chromanion-sample.txt?n=2" download="chromanion-sample.txt">Download 2</a>
    <script>
      window.addEventListener("load", () => {
        setTimeout(() => document.getElementById("dl1").click(), 250);
        setTimeout(() => document.getElementById("dl2").click(), 900);
      });
    </script>
  </body>
</html>`);
    return;
  }

  if (urlPath === "/files/chromanion-sample.txt") {
    res.writeHead(200, {
      "Content-Type": "application/octet-stream",
      "Content-Disposition": 'attachment; filename="chromanion-sample.txt"',
      "Content-Length": String(expectedBytes),
      "Cache-Control": "no-store",
    });
    res.end(payload);
    return;
  }

  if (urlPath === "/deferred-page") {
    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
    res.end("<!doctype html><html><body>Deferred</body></html>");
    return;
  }

  res.writeHead(204);
  res.end();
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const { port } = server.address();
const base = `http://127.0.0.1:${port}`;

const tmpDataDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-dl-data-"));
const tmpDownloadsDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-dl-out-"));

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
        { id: 10, url: `${base}/trigger`, title: "Download Trigger", pinned: false },
        { id: 11, url: `${base}/deferred-page`, title: "Deferred", pinned: false },
      ],
    },
  ],
};
fs.writeFileSync(path.join(tmpDataDir, "session.json"), JSON.stringify(session, null, 2));

const child = spawn(exePath, [], {
  env: {
    ...process.env,
    CHROMANION_SHELL_DATA_DIR: tmpDataDir,
    CHROMANION_SHELL_DOWNLOADS_DIR: tmpDownloadsDir,
    CHROMANION_SHELL_HEADLESS: process.env.CHROMANION_SHELL_HEADLESS ?? "1",
  },
  stdio: "inherit",
});

const downloadedFile1 = path.join(tmpDownloadsDir, "chromanion-sample.txt");
const downloadedFile2 = path.join(tmpDownloadsDir, "chromanion-sample (1).txt");
const downloadsJson = path.join(tmpDataDir, "downloads.json");

let recordedItems = [];
let downloadedContent1 = null;
let downloadedContent2 = null;
const deadline = Date.now() + 14000;

while (Date.now() < deadline) {
  if (fs.existsSync(downloadedFile1) && fs.existsSync(downloadedFile2) && fs.existsSync(downloadsJson)) {
    try {
      const parsed = JSON.parse(fs.readFileSync(downloadsJson, "utf8"));
      const completed = (parsed.items || []).filter((d) => d.status === "completed");
      const has1 = completed.find((d) => d.filename === "chromanion-sample.txt");
      const has2 = completed.find((d) => d.filename === "chromanion-sample (1).txt");
      if (has1 && has2) {
        const c1 = fs.readFileSync(downloadedFile1, "utf8");
        const c2 = fs.readFileSync(downloadedFile2, "utf8");
        if (c1.length === payload.length && c2.length === payload.length) {
          recordedItems = [has1, has2];
          downloadedContent1 = c1;
          downloadedContent2 = c2;
          break;
        }
      }
    } catch (_) {}
  }
  await new Promise((r) => setTimeout(r, 200));
}

child.kill();
await new Promise((r) => child.once("exit", r));
server.close();

await new Promise((r) => setTimeout(r, 400));
for (const dir of [tmpDataDir, tmpDownloadsDir]) {
  try {
    fs.rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
  } catch (_) {}
}

const errors = [];
if (recordedItems.length !== 2) {
  errors.push(`downloads.json did not record both completed downloads (found ${recordedItems.length})`);
} else {
  for (const item of recordedItems) {
    if (item.bytes_received !== expectedBytes) {
      errors.push(`Expected bytes_received=${expectedBytes} for ${item.filename}, got ${item.bytes_received}`);
    }
  }
}
if (downloadedContent1 !== payload) {
  errors.push("First downloaded file content did not match expected payload");
}
if (downloadedContent2 !== payload) {
  errors.push("Deduplicated second downloaded file content did not match expected payload");
}
if ((hits.get("/deferred-page") || 0) !== 0) {
  errors.push(`Deferred tab unexpectedly requested ${hits.get("/deferred-page")} time(s)`);
}

if (errors.length > 0) {
  console.error("FAIL:", errors.join("; "));
  process.exit(1);
}

console.log(
  `PASS: 2 downloads completed (${expectedBytes} bytes each, deduplicated to chromanion-sample (1).txt), persisted in downloads.json, deferred tab untouched.`
);
