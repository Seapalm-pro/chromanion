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

const headlessEnv = process.env.CHROMANION_SHELL_HEADLESS ?? "1";

function runProcessToExit(args, env, cwd) {
  return new Promise((resolve, reject) => {
    const child = spawn(exePath, args, {
      cwd,
      env: { ...process.env, ...env, CHROMANION_SHELL_HEADLESS: headlessEnv },
      stdio: "inherit",
    });
    const timer = setTimeout(() => {
      child.kill();
      reject(new Error(`Secondary process timed out for args: ${args.join(" ")}`));
    }, 10000);
    child.once("exit", (code) => {
      clearTimeout(timer);
      resolve(code);
    });
    child.once("error", (err) => {
      clearTimeout(timer);
      reject(err);
    });
  });
}

// =========================================================================
// PART 1: Cold start with CLI URL + local .html & .pdf arguments while
// preserving strict Deferred Loading for restored tabs and extra CLI files.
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

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-os-ipc-test-"));
  const filesDir = path.join(tmpDir, "local-files");
  fs.mkdirSync(filesDir, { recursive: true });

  const localHtml = path.join(filesDir, "hello page.html");
  const localPdf = path.join(filesDir, "sample.pdf");
  fs.writeFileSync(localHtml, "<!doctype html><title>Local HTML</title><h1>Local HTML</h1>");
  fs.writeFileSync(localPdf, "%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n");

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
          { id: 10, url: `${base}/restored-1`, title: "Restored 1", pinned: false },
          { id: 11, url: `${base}/restored-2`, title: "Restored 2", pinned: false },
        ],
      },
    ],
  };
  fs.writeFileSync(path.join(tmpDir, "session.json"), JSON.stringify(session, null, 2));

  // Launch primary instance with CLI URL + local .html + local .pdf
  const primary = spawn(
    exePath,
    ["--", `${base}/cli-cold-start`, "hello page.html", localPdf],
    {
      cwd: filesDir,
      env: {
        ...process.env,
        CHROMANION_SHELL_DATA_DIR: tmpDir,
        CHROMANION_SHELL_HEADLESS: headlessEnv,
      },
      stdio: "inherit",
    }
  );

  // Wait for primary to load the first CLI URL
  const deadline1 = Date.now() + 9000;
  while (Date.now() < deadline1 && !(hits.get("/cli-cold-start") >= 1)) {
    await new Promise((r) => setTimeout(r, 150));
  }
  await new Promise((r) => setTimeout(r, 1000));

  // =========================================================================
  // PART 2: Single-Instance IPC (Mutex + Named Pipe) — simulate clicking a
  // link from Discord/Outlook/VS Code while primary is already running!
  // =========================================================================
  const secondaryExitCode1 = await runProcessToExit(
    ["--", `${base}/from-discord-link`, `${base}/extra-deferred-link`],
    { CHROMANION_SHELL_DATA_DIR: tmpDir },
    tmpDir
  );

  const deadline2 = Date.now() + 8000;
  while (Date.now() < deadline2 && !(hits.get("/from-discord-link") >= 1)) {
    await new Promise((r) => setTimeout(r, 150));
  }

  // Launch another secondary instance opening a relative local .html file from filesDir
  // (verifies relative path resolution in secondary process before Named Pipe handoff)
  const secondaryHtmlWithPing = path.join(filesDir, "ping.html");
  fs.writeFileSync(
    secondaryHtmlWithPing,
    `<!doctype html><title>Local Ping</title><script>fetch("${base}/local-html-loaded").catch(()=>{});</script>`
  );
  const secondaryExitCode2 = await runProcessToExit(
    ["--", "ping.html"],
    { CHROMANION_SHELL_DATA_DIR: tmpDir },
    filesDir
  );

  const deadline3 = Date.now() + 8000;
  while (Date.now() < deadline3 && !(hits.get("/local-html-loaded") >= 1)) {
    await new Promise((r) => setTimeout(r, 150));
  }

  await new Promise((r) => setTimeout(r, 1200));

  primary.kill();
  await new Promise((r) => primary.once("exit", r));
  server.close();
  await new Promise((r) => setTimeout(r, 400));

  const savedSessionRaw = fs.readFileSync(path.join(tmpDir, "session.json"), "utf8");

  try {
    fs.rmSync(tmpDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
  } catch (_) {}

  const summary = Object.fromEntries(hits.entries());
  console.log("[Part 1 & 2] HTTP hits observed:", JSON.stringify(summary));

  const errors = [];
  if ((hits.get("/cli-cold-start") || 0) !== 1) {
    errors.push(`Expected /cli-cold-start == 1, got ${hits.get("/cli-cold-start") || 0}`);
  }
  if ((hits.get("/restored-1") || 0) !== 0 || (hits.get("/restored-2") || 0) !== 0) {
    errors.push(`Restored tabs must stay Deferred (0 hits), got restored-1=${hits.get("/restored-1") || 0}, restored-2=${hits.get("/restored-2") || 0}`);
  }
  if (secondaryExitCode1 !== 0) {
    errors.push(`Secondary URL handoff exited with ${secondaryExitCode1}, expected 0`);
  }
  if ((hits.get("/from-discord-link") || 0) !== 1) {
    errors.push(`Expected /from-discord-link == 1 via Named Pipe IPC, got ${hits.get("/from-discord-link") || 0}`);
  }
  if ((hits.get("/extra-deferred-link") || 0) !== 0) {
    errors.push(`Extra CLI URL /extra-deferred-link must remain Deferred (0 hits), got ${hits.get("/extra-deferred-link")}`);
  }
  if (secondaryExitCode2 !== 0) {
    errors.push(`Secondary local file handoff exited with ${secondaryExitCode2}, expected 0`);
  }
  if ((hits.get("/local-html-loaded") || 0) < 1) {
    errors.push("Expected local ping.html handed off via Named Pipe to load and ping /local-html-loaded");
  }
  if (!savedSessionRaw.includes("hello%20page.html") || !savedSessionRaw.includes("sample.pdf")) {
    errors.push("Expected local .html and .pdf CLI arguments to be stored as file:/// URLs in session.json");
  }

  if (errors.length > 0) {
    console.error("FAIL [Part 1 & 2]:", errors.join("; "));
    process.exit(1);
  }
  console.log("PASS [Part 1 & 2]: CLI URL/.html/.pdf opening & Single-Instance Named Pipe handoff worked cleanly with strict Deferred Loading.");
}

// =========================================================================
// PART 3: Starting --start-minimized with a CLI URL obeys Invariant #3
// (0 requests while minimized), and a subsequent Single-Instance IPC link
// wakes the window and loads ONLY the newly activated tab!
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

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-os-min-wake-"));
  const primary = spawn(exePath, ["--start-minimized", "--", `${base}/minimized-initial`], {
    env: {
      ...process.env,
      CHROMANION_SHELL_DATA_DIR: tmpDir,
      CHROMANION_SHELL_HEADLESS: headlessEnv,
    },
    stdio: "inherit",
  });

  // Wait 2.5s while minimized: ZERO requests allowed!
  await new Promise((r) => setTimeout(r, 2500));
  const hitsWhileMinimized = hits.size;

  // Now simulate clicking a link externally while Chromanion is minimized
  const exitCode = await runProcessToExit(
    ["--", `${base}/wake-link`],
    { CHROMANION_SHELL_DATA_DIR: tmpDir },
    tmpDir
  );

  const deadline = Date.now() + 8000;
  while (Date.now() < deadline && !(hits.get("/wake-link") >= 1)) {
    await new Promise((r) => setTimeout(r, 150));
  }
  await new Promise((r) => setTimeout(r, 1000));

  primary.kill();
  await new Promise((r) => primary.once("exit", r));
  server.close();
  await new Promise((r) => setTimeout(r, 400));
  try {
    fs.rmSync(tmpDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 150 });
  } catch (_) {}

  const summary = Object.fromEntries(hits.entries());
  console.log("[Part 3] Minimized-then-IPC-wake hits:", JSON.stringify(summary));

  const errors = [];
  if (hitsWhileMinimized !== 0) {
    errors.push(`Expected 0 hits while --start-minimized, got ${hitsWhileMinimized}`);
  }
  if (exitCode !== 0) {
    errors.push(`Secondary wake process exited with ${exitCode}, expected 0`);
  }
  if ((hits.get("/wake-link") || 0) !== 1) {
    errors.push(`Expected /wake-link == 1 after IPC wake, got ${hits.get("/wake-link") || 0}`);
  }
  if ((hits.get("/minimized-initial") || 0) !== 0) {
    errors.push(`Expected /minimized-initial to stay Deferred (0 hits), got ${hits.get("/minimized-initial")}`);
  }

  if (errors.length > 0) {
    console.error("FAIL [Part 3]:", errors.join("; "));
    process.exit(1);
  }
  console.log("PASS [Part 3]: --start-minimized stayed at 0 hits, and external link activation woke Chromanion cleanly.");
}
