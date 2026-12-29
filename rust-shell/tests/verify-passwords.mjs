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
  res.writeHead(200, {
    "Content-Type": "text/html; charset=utf-8",
    "Cache-Control": "no-store",
  });
  if (urlPath === "/login") {
    res.end(`<!doctype html><html><head><title>Connexion Test</title></head><body>
      <form id="f" action="/after" method="get">
        <input type="email" name="email" value="alex@example.com" />
        <input type="password" name="password" value="ChromaTest!99" />
        <button type="submit">Se connecter</button>
      </form>
    </body></html>`);
    return;
  }
  res.end(`<!doctype html><title>${urlPath}</title><h1>${urlPath}</h1>`);
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const { port } = server.address();
const base = `http://127.0.0.1:${port}`;

const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-passwords-test-"));

// Pre-seed passwords.json (plain: base64 fallback works cleanly for fixture seeding)
const seededVault = {
  version: 1,
  next_password_id: 2,
  next_profile_id: 2,
  entries: [
    {
      id: 1,
      origin: "https://github.com",
      url: "https://github.com/login",
      title: "GitHub",
      username: "alex@example.com",
      password_enc: "plain:" + Buffer.from("StrongPass#2026!", "utf8").toString("base64"),
      notes: "Compte dev",
      created_at_ms: Date.now() - 10_000,
      updated_at_ms: Date.now() - 10_000,
      last_used_ms: null,
      source: "chromanion",
    },
  ],
  autofill_profiles: [
    {
      id: 1,
      label: "Personnel",
      full_name: "Alex Martin",
      email: "alex@example.com",
      phone: "+33 6 00 00 00 00",
      organization: "",
      street: "10 rue de la Paix",
      city: "Paris",
      postal_code: "75002",
      country: "France",
      created_at_ms: Date.now() - 10_000,
      updated_at_ms: Date.now() - 10_000,
    },
  ],
  never_save_domains: ["banque.example.com"],
};
fs.writeFileSync(path.join(tmpDir, "passwords.json"), JSON.stringify(seededVault, null, 2));

// Session with active chromanion://passwords internal page + 1 deferred background tab
const session = {
  next_id: 30,
  active_workspace_id: 1,
  settings: {
    layout: "left",
    sidebar_collapsed: false,
    theme: "dark",
    startup: "restore_session",
    search_engine_url: "https://www.google.com/search?q={}",
    enable_native_autofill: true,
    enable_native_password_save: true,
  },
  workspaces: [
    {
      id: 1,
      name: "Espace principal",
      icon: "🌐",
      color: "blue",
      active_tab_id: 10,
      tabs: [
        { id: 10, url: "chromanion://passwords", title: "Mots de passe", pinned: false },
        { id: 11, url: `${base}/deferred-bg`, title: "Différé", pinned: false },
      ],
    },
  ],
};
fs.writeFileSync(path.join(tmpDir, "session.json"), JSON.stringify(session, null, 2));

let crashed = false;
const child = spawn(exePath, [], {
  env: {
    ...process.env,
    CHROMANION_SHELL_DATA_DIR: tmpDir,
    CHROMANION_SHELL_HEADLESS: process.env.CHROMANION_SHELL_HEADLESS ?? "1",
  },
  stdio: "inherit",
});
child.once("exit", (code, signal) => {
  if (signal === null && code !== 0 && code !== null) {
    crashed = true;
  }
});

// Let chromanion://passwords initialize and render in the single WebContext
await new Promise((r) => setTimeout(r, 2500));

const stillAlive = child.exitCode === null && !crashed;
child.kill();
await new Promise((r) => child.once("exit", r));
server.close();

let vaultAfter = null;
try {
  vaultAfter = JSON.parse(fs.readFileSync(path.join(tmpDir, "passwords.json"), "utf8"));
} catch (_) {}

await new Promise((r) => setTimeout(r, 350));
try {
  fs.rmSync(tmpDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
} catch (_) {}

const errors = [];
if (!stillAlive) {
  errors.push("chromanion-shell exited unexpectedly while opening chromanion://passwords");
}
if ((hits.get("/deferred-bg") || 0) !== 0) {
  errors.push("Deferred background tab unexpectedly loaded when chromanion://passwords was active");
}
if (!vaultAfter || (vaultAfter.entries || []).length !== 1) {
  errors.push("passwords.json entries were not preserved cleanly");
}
if (!vaultAfter || (vaultAfter.autofill_profiles || []).length !== 1) {
  errors.push("passwords.json autofill_profiles were not preserved cleanly");
}
if (!vaultAfter || !(vaultAfter.never_save_domains || []).includes("banque.example.com")) {
  errors.push("passwords.json never_save_domains were not preserved cleanly");
}

if (errors.length > 0) {
  console.error("FAIL:", errors.join(" | "));
  process.exit(1);
}

console.log(
  "PASS: chromanion://passwords renders cleanly in single WebContext with 0 deferred hits and intact vault."
);
