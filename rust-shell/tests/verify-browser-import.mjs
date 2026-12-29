import http from "node:http";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";
import { DatabaseSync } from "node:sqlite";

const exePath =
  process.argv[2] ||
  path.resolve(import.meta.dirname, "../target/release/chromanion-shell.exe");

if (!fs.existsSync(exePath)) {
  console.error(`Executable not found: ${exePath}`);
  process.exit(1);
}

const WEBKIT_OFFSET_US = 11644473600000000n;
const nowSec = Math.floor(Date.now() / 1000);
const futureSec = nowSec + 86400;
const futureWebkitUs = BigInt(futureSec) * 1000000n + WEBKIT_OFFSET_US;

function encodeMozLz4Literals(text) {
  const payload = Buffer.from(text, "utf8");
  const header = Buffer.alloc(12);
  header.write("mozLz40\0", 0, "ascii");
  header.writeUInt32LE(payload.length, 8);
  const tokenParts = [];
  if (payload.length < 15) {
    tokenParts.push((payload.length << 4) & 0xf0);
  } else {
    tokenParts.push(0xf0);
    let rem = payload.length - 15;
    while (rem >= 255) {
      tokenParts.push(255);
      rem -= 255;
    }
    tokenParts.push(rem);
  }
  return Buffer.concat([header, Buffer.from(tokenParts), payload]);
}

function buildSnssFile(tabs) {
  const chunks = [Buffer.from("SNSS", "ascii"), Buffer.alloc(4)];
  chunks[1].writeUInt32LE(3, 0);

  const pushCmd = (id, payload) => {
    const hdr = Buffer.alloc(3);
    hdr.writeUInt16LE(payload.length + 1, 0);
    hdr.writeUInt8(id, 2);
    chunks.push(hdr, payload);
  };

  const align4 = (n) => (n + 3) & ~3;

  tabs.forEach((t, i) => {
    const tabId = 100 + i;
    const winBuf = Buffer.alloc(8);
    winBuf.writeInt32LE(1, 0);
    winBuf.writeInt32LE(tabId, 4);
    pushCmd(0, winBuf);

    const idxBuf = Buffer.alloc(8);
    idxBuf.writeInt32LE(tabId, 0);
    idxBuf.writeInt32LE(i, 4);
    pushCmd(2, idxBuf);

    const urlBytes = Buffer.from(t.url, "utf8");
    const titleBytes = Buffer.from(t.title, "utf16le");
    const bodyLen = 8 + 4 + align4(urlBytes.length) + 4 + align4(titleBytes.length);
    const pickle = Buffer.alloc(4 + bodyLen);
    let off = 0;
    pickle.writeUInt32LE(bodyLen, off); off += 4;
    pickle.writeInt32LE(tabId, off); off += 4;
    pickle.writeInt32LE(0, off); off += 4;
    pickle.writeUInt32LE(urlBytes.length, off); off += 4;
    urlBytes.copy(pickle, off); off += align4(urlBytes.length);
    pickle.writeUInt32LE(t.title.length, off); off += 4;
    titleBytes.copy(pickle, off);
    pushCmd(6, pickle);

    if (t.pinned) {
      const pinBuf = Buffer.alloc(8);
      pinBuf.writeInt32LE(tabId, 0);
      pinBuf.writeUInt8(1, 4);
      pushCmd(12, pinBuf);
    }
  });

  return Buffer.concat(chunks);
}

const hits = new Map();
let receivedCookieHeader = "";

const server = http.createServer((req, res) => {
  const urlPath = (req.url || "/").split("?")[0];
  hits.set(urlPath, (hits.get(urlPath) || 0) + 1);
  if (urlPath === "/cookie-echo") {
    receivedCookieHeader = String(req.headers.cookie || "");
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

const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-import-e2e-"));
const dataDir = path.join(tmpRoot, "chromanion-data");
const fakeLocal = path.join(tmpRoot, "LocalAppData");
const fakeRoaming = path.join(tmpRoot, "RoamingAppData");
fs.mkdirSync(dataDir, { recursive: true });

// 1. Fake Google Chrome profile (bookmarks, history, downloads, plaintext cookie, SNSS tabs)
const chromeUserData = path.join(fakeLocal, "Google", "Chrome", "User Data");
const chromeDef = path.join(chromeUserData, "Default");
fs.mkdirSync(path.join(chromeDef, "Network"), { recursive: true });
fs.mkdirSync(path.join(chromeDef, "Sessions"), { recursive: true });
fs.writeFileSync(
  path.join(chromeUserData, "Local State"),
  JSON.stringify({ profile: { info_cache: { Default: { name: "Perso Chrome" } } } })
);
fs.writeFileSync(
  path.join(chromeDef, "Bookmarks"),
  JSON.stringify({
    roots: {
      bookmark_bar: {
        type: "folder",
        children: [
          { type: "url", name: "Chrome Bookmark", url: "https://chrome-bm.example.com/", date_added: "13380000000000000" },
        ],
      },
    },
  })
);
{
  const db = new DatabaseSync(path.join(chromeDef, "History"));
  db.exec(`
    CREATE TABLE urls (id INTEGER PRIMARY KEY, url TEXT, title TEXT, visit_count INTEGER, hidden INTEGER, last_visit_time INTEGER);
    CREATE TABLE downloads (id INTEGER PRIMARY KEY, target_path TEXT, tab_url TEXT, total_bytes INTEGER, state INTEGER, start_time INTEGER, end_time INTEGER, mime_type TEXT);
    CREATE TABLE downloads_url_chains (id INTEGER, chain_index INTEGER, url TEXT);
    INSERT INTO urls VALUES (1, 'https://chrome-hist.example.com/', 'Chrome History Item', 9, 0, 13400000000000000);
    INSERT INTO downloads VALUES (1, 'C:\\Downloads\\chrome-file.zip', 'https://example.com', 2048, 1, 13400000000000000, 13400000005000000, 'application/zip');
    INSERT INTO downloads_url_chains VALUES (1, 0, 'https://example.com/chrome-file.zip');
  `);
  db.close();
}
{
  const db = new DatabaseSync(path.join(chromeDef, "Network", "Cookies"));
  db.exec(`
    CREATE TABLE cookies (host_key TEXT, name TEXT, value TEXT, encrypted_value BLOB, path TEXT, expires_utc INTEGER, is_secure INTEGER, is_httponly INTEGER, samesite INTEGER, has_expires INTEGER, last_access_utc INTEGER);
    INSERT INTO cookies VALUES ('127.0.0.1', 'chrome_ck', 'from_chrome_ok', X'', '/', ${futureWebkitUs.toString()}, 0, 0, 1, 1, ${futureWebkitUs.toString()});
  `);
  db.close();
}
fs.writeFileSync(
  path.join(chromeDef, "Sessions", "Session_13400000000000000"),
  buildSnssFile([
    { url: `${base}/imported-chrome-tab-1`, title: "Chrome Tab 1", pinned: true },
    { url: `${base}/imported-chrome-tab-2`, title: "Chrome Tab 2", pinned: false },
  ])
);

// 2. Fake Mozilla Firefox profile (places.sqlite bookmarks+history, cookies.sqlite, recovery.jsonlz4)
const ffRoot = path.join(fakeRoaming, "Mozilla", "Firefox");
const ffProf = path.join(ffRoot, "Profiles", "xyz999.default-release");
fs.mkdirSync(path.join(ffProf, "sessionstore-backups"), { recursive: true });
fs.writeFileSync(
  path.join(ffRoot, "profiles.ini"),
  "[Profile0]\nName=default-release\nIsRelative=1\nPath=Profiles/xyz999.default-release\nDefault=1\n"
);
{
  const db = new DatabaseSync(path.join(ffProf, "places.sqlite"));
  db.exec(`
    CREATE TABLE moz_places (id INTEGER PRIMARY KEY, url TEXT, title TEXT, visit_count INTEGER, hidden INTEGER, last_visit_date INTEGER);
    CREATE TABLE moz_bookmarks (id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER, parent INTEGER, position INTEGER, title TEXT, dateAdded INTEGER, guid TEXT);
    INSERT INTO moz_places VALUES (1, 'https://firefox-bm.example.org/', 'Firefox Bookmark', 4, 0, 1760000100000000);
    INSERT INTO moz_bookmarks VALUES (1, 2, NULL, 0, 0, '', 0, 'root________');
    INSERT INTO moz_bookmarks VALUES (2, 2, NULL, 1, 0, 'Barre personnelle', 0, 'toolbar_____');
    INSERT INTO moz_bookmarks VALUES (3, 1, 1, 2, 0, 'Firefox Bookmark', 1760000100000000, 'bm1_________');
  `);
  db.close();
}
{
  const db = new DatabaseSync(path.join(ffProf, "cookies.sqlite"));
  db.exec(`
    CREATE TABLE moz_cookies (id INTEGER PRIMARY KEY, host TEXT, name TEXT, value TEXT, path TEXT, expiry INTEGER, isSecure INTEGER, isHttpOnly INTEGER, sameSite INTEGER, lastAccessed INTEGER);
    INSERT INTO moz_cookies VALUES (1, '127.0.0.1', 'firefox_ck', 'from_firefox_ok', '/', ${futureSec}, 0, 0, 1, ${nowSec * 1000000});
  `);
  db.close();
}
fs.writeFileSync(
  path.join(ffProf, "sessionstore-backups", "recovery.jsonlz4"),
  encodeMozLz4Literals(
    JSON.stringify({
      windows: [
        {
          tabs: [
            {
              entries: [{ url: `${base}/imported-firefox-tab`, title: "Firefox Open Tab" }],
              index: 1,
              pinned: true,
            },
          ],
        },
      ],
    })
  )
);

// 3. Fake Opera GX profile (Default subfolder like modern Opera GX: Speed Dial + trash exclusion, History, Network/Cookies, SNSS open tab)
const gxRoot = path.join(fakeRoaming, "Opera Software", "Opera GX Stable");
const gxDef = path.join(gxRoot, "Default");
fs.mkdirSync(path.join(gxDef, "Network"), { recursive: true });
fs.mkdirSync(path.join(gxDef, "Sessions"), { recursive: true });
fs.writeFileSync(
  path.join(gxDef, "Bookmarks"),
  JSON.stringify({
    roots: {
      custom_root: {
        speedDial: {
          type: "folder",
          children: [
            { type: "url", name: "GX Speed Dial", url: "https://operagx-sd.example.net/", date_added: "13380000000000000" },
          ],
        },
        trash: {
          type: "folder",
          children: [
            { type: "url", name: "Trash Item", url: "https://trash.example.net/" },
          ],
        },
      },
    },
  })
);
{
  const db = new DatabaseSync(path.join(gxDef, "History"));
  db.exec(`
    CREATE TABLE urls (id INTEGER PRIMARY KEY, url TEXT, title TEXT, visit_count INTEGER, hidden INTEGER, last_visit_time INTEGER);
    INSERT INTO urls VALUES (1, 'https://operagx-hist.example.net/', 'Opera GX History', 6, 0, 13400000000000000);
  `);
  db.close();
}
{
  const db = new DatabaseSync(path.join(gxDef, "Network", "Cookies"));
  db.exec(`
    CREATE TABLE cookies (host_key TEXT, top_frame_site_key TEXT, name TEXT, value TEXT, encrypted_value BLOB, path TEXT, expires_utc INTEGER, is_secure INTEGER, is_httponly INTEGER, samesite INTEGER, has_expires INTEGER, last_access_utc INTEGER);
    INSERT INTO cookies VALUES ('127.0.0.1', '', 'operagx_ck', 'from_operagx_ok', X'', '/', ${futureWebkitUs.toString()}, 0, 1, 1, 1, ${futureWebkitUs.toString()});
    INSERT INTO cookies VALUES ('127.0.0.1', 'https://other.test', 'operagx_ck', 'chips_must_be_ignored', X'', '/', ${futureWebkitUs.toString()}, 0, 1, 1, 1, ${(futureWebkitUs + 100n).toString()});
  `);
  db.close();
}
fs.writeFileSync(
  path.join(gxDef, "Sessions", "Session_13400000000000000"),
  buildSnssFile([
    { url: `${base}/imported-operagx-tab`, title: "Opera GX Tab", pinned: false },
  ])
);

// Phase 1: Run Chromanion headless with CHROMANION_IMPORT_AUTO_BROWSER=all
const child1 = spawn(exePath, [], {
  env: {
    ...process.env,
    CHROMANION_SHELL_DATA_DIR: dataDir,
    CHROMANION_SHELL_HEADLESS: process.env.CHROMANION_SHELL_HEADLESS ?? "1",
    CHROMANION_IMPORT_LOCALAPPDATA: fakeLocal,
    CHROMANION_IMPORT_APPDATA: fakeRoaming,
    CHROMANION_IMPORT_AUTO_BROWSER: "all",
  },
  stdio: "inherit",
});

const reportsPath = path.join(dataDir, "import-reports.json");
const deadline1 = Date.now() + 12_000;
while (Date.now() < deadline1 && !fs.existsSync(reportsPath)) {
  await new Promise((r) => setTimeout(r, 150));
}
// Give WebView2 cookie manager a short moment to flush cookies to disk before stopping
await new Promise((r) => setTimeout(r, 1200));
child1.kill();
await new Promise((r) => child1.once("exit", r));

let ok = true;
const assert = (cond, msg) => {
  if (!cond) {
    console.error("FAIL:", msg);
    ok = false;
  }
};

assert(fs.existsSync(reportsPath), "import-reports.json was not written");
const reports = fs.existsSync(reportsPath)
  ? JSON.parse(fs.readFileSync(reportsPath, "utf8"))
  : [];

assert(reports.length === 3, `Expected 3 imported browsers (Chrome, Firefox, Opera GX), got ${reports.length}`);

// Verify bookmarks.json
const bmJson = JSON.parse(fs.readFileSync(path.join(dataDir, "bookmarks.json"), "utf8"));
const bmUrls = (bmJson.items || []).map((b) => b.url);
assert(bmUrls.includes("https://chrome-bm.example.com/"), "Chrome bookmark missing");
assert(bmUrls.includes("https://firefox-bm.example.org/"), "Firefox bookmark missing");
assert(bmUrls.includes("https://operagx-sd.example.net/"), "Opera GX Speed Dial bookmark missing");
assert(!bmUrls.includes("https://trash.example.net/"), "Opera GX trash bookmark should NOT be imported");

// Verify history.json
const histJson = JSON.parse(fs.readFileSync(path.join(dataDir, "history.json"), "utf8"));
const histUrls = (histJson.items || []).map((h) => h.url);
assert(histUrls.includes("https://chrome-hist.example.com/"), "Chrome history missing");
assert(histUrls.includes("https://firefox-bm.example.org/"), "Firefox history missing");
assert(histUrls.includes("https://operagx-hist.example.net/"), "Opera GX history missing");

// Verify downloads.json
const dlJson = JSON.parse(fs.readFileSync(path.join(dataDir, "downloads.json"), "utf8"));
assert(
  (dlJson.items || []).some((d) => d.filename === "chrome-file.zip"),
  "Chrome download history entry missing"
);

// Verify session.json: 3 dedicated workspaces created + ZERO HTTP hits for all imported deferred tabs!
const sessJson = JSON.parse(fs.readFileSync(path.join(dataDir, "session.json"), "utf8"));
const win0 = (sessJson.windows || [])[0];
const wsNames = (win0?.workspaces || []).map((w) => w.name);
assert(wsNames.includes("Import Chrome"), "Missing 'Import Chrome' workspace");
assert(wsNames.includes("Import Firefox"), "Missing 'Import Firefox' workspace");
assert(wsNames.includes("Import Opera GX"), "Missing 'Import Opera GX' workspace");
assert((hits.get("/imported-chrome-tab-1") || 0) === 0, "Imported Chrome tab 1 must stay Deferred (0 HTTP hits)");
assert((hits.get("/imported-chrome-tab-2") || 0) === 0, "Imported Chrome tab 2 must stay Deferred (0 HTTP hits)");
assert((hits.get("/imported-firefox-tab") || 0) === 0, "Imported Firefox tab must stay Deferred (0 HTTP hits)");
assert((hits.get("/imported-operagx-tab") || 0) === 0, "Imported Opera GX tab must stay Deferred (0 HTTP hits)");

// Phase 2: Verify imported Chrome + Firefox cookies actually arrive in a real HTTP request via WebView2!
win0.workspaces[0].tabs = [
  { id: 9001, url: `${base}/cookie-echo`, title: "Cookie Echo", pinned: false },
];
win0.workspaces[0].active_tab_id = 9001;
win0.active_workspace_id = win0.workspaces[0].id;
fs.writeFileSync(path.join(dataDir, "session.json"), JSON.stringify(sessJson, null, 2));

const child2 = spawn(exePath, [], {
  env: {
    ...process.env,
    CHROMANION_SHELL_DATA_DIR: dataDir,
    CHROMANION_SHELL_HEADLESS: process.env.CHROMANION_SHELL_HEADLESS ?? "1",
  },
  stdio: "inherit",
});

const deadline2 = Date.now() + 10_000;
while (Date.now() < deadline2 && (hits.get("/cookie-echo") || 0) === 0) {
  await new Promise((r) => setTimeout(r, 150));
}
await new Promise((r) => setTimeout(r, 400));
child2.kill();
await new Promise((r) => child2.once("exit", r));
server.close();

assert((hits.get("/cookie-echo") || 0) >= 1, "Cookie echo page did not load");
assert(
  receivedCookieHeader.includes("chrome_ck=from_chrome_ok"),
  `Imported Chrome cookie not received in HTTP request (Cookie header: "${receivedCookieHeader}")`
);
assert(
  receivedCookieHeader.includes("firefox_ck=from_firefox_ok"),
  `Imported Firefox cookie not received in HTTP request (Cookie header: "${receivedCookieHeader}")`
);
assert(
  receivedCookieHeader.includes("operagx_ck=from_operagx_ok"),
  `Imported Opera GX cookie not received in HTTP request (Cookie header: "${receivedCookieHeader}")`
);
assert(
  !receivedCookieHeader.includes("chips_must_be_ignored"),
  `Partitioned CHIPS cookie should NOT overwrite first-party Opera GX cookie (Cookie header: "${receivedCookieHeader}")`
);

try {
  fs.rmSync(tmpRoot, { recursive: true, force: true });
} catch {}

if (!ok) {
  console.error("FAIL: Direct browser import verification failed.");
  process.exit(1);
}

console.log(
  `PASS: Direct browser import verified for Chrome, Firefox & Opera GX (${bmUrls.length} bookmarks, ${histUrls.length} history, 0 HTTP hits for deferred tabs, real WebView2 Cookie header: "${receivedCookieHeader}").`
);
