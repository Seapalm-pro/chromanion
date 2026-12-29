import http from "node:http";
import crypto from "node:crypto";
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

const fakeInstallerBytes = Buffer.from(
  "MZ-FAKE-CHROMANION-INSTALLER-" + "0123456789abcdef".repeat(256),
  "utf8"
);
const validSha256 = crypto
  .createHash("sha256")
  .update(fakeInstallerBytes)
  .digest("hex");
const tamperedSha256 = "f".repeat(64);

let serveTamperedSha = false;
const hits = [];

const server = http.createServer((req, res) => {
  const urlPath = (req.url || "/").split("?")[0];
  hits.push(urlPath);
  const { port } = server.address();
  const base = `http://127.0.0.1:${port}`;

  if (urlPath === "/releases/latest") {
    const payload = {
      tag_name: "v9.9.9",
      html_url: "https://github.com/Seapalm-pro/chromanion/releases/tag/v9.9.9",
      published_at: "2026-12-29T21:00:00Z",
      body: "## Chromanion v9.9.9\n- Test auto-update",
      draft: false,
      prerelease: false,
      assets: [
        {
          name: "ChromanionSetup-9.9.9-x64.exe",
          browser_download_url: `${base}/download/ChromanionSetup-9.9.9-x64.exe`,
          size: fakeInstallerBytes.length,
        },
        {
          name: "SHA256SUMS.txt",
          browser_download_url: `${base}/download/SHA256SUMS.txt`,
          size: 120,
        },
      ],
    };
    res.writeHead(200, { "Content-Type": "application/json" });
    res.end(JSON.stringify(payload));
    return;
  }

  if (urlPath === "/download/SHA256SUMS.txt") {
    const sha = serveTamperedSha ? tamperedSha256 : validSha256;
    res.writeHead(200, { "Content-Type": "text/plain; charset=utf-8" });
    res.end(`${sha}  ChromanionSetup-9.9.9-x64.exe\n`);
    return;
  }

  if (urlPath === "/download/ChromanionSetup-9.9.9-x64.exe") {
    res.writeHead(200, {
      "Content-Type": "application/octet-stream",
      "Content-Length": String(fakeInstallerBytes.length),
    });
    res.end(fakeInstallerBytes);
    return;
  }

  res.writeHead(404);
  res.end("not found");
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const { port } = server.address();
const apiUrl = `http://127.0.0.1:${port}/releases/latest`;

function cleanupDir(dir) {
  try {
    fs.rmSync(dir, { recursive: true, force: true, maxRetries: 6, retryDelay: 150 });
  } catch (_) {}
}

async function waitForFile(filePath, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (fs.existsSync(filePath)) return true;
    await new Promise((r) => setTimeout(r, 150));
  }
  return false;
}

try {
  // ---------------------------------------------------------------------------
  // Test 1: Zero updater requests while started minimized/unfocused
  // ---------------------------------------------------------------------------
  hits.length = 0;
  serveTamperedSha = false;
  const unfocusedDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-upd-unfocused-"));
  const unfocusedChild = spawn(exePath, ["--start-minimized"], {
    env: {
      ...process.env,
      CHROMANION_SHELL_DATA_DIR: unfocusedDir,
      CHROMANION_SHELL_HEADLESS: process.env.CHROMANION_SHELL_HEADLESS ?? "1",
      CHROMANION_SHELL_SWEEP_MS: "250",
      CHROMANION_UPDATER_API_URL: apiUrl,
      CHROMANION_UPDATER_CURRENT_VERSION: "0.1.0",
      CHROMANION_UPDATER_AUTO_CHECK_TEST: "1",
    },
    stdio: "inherit",
  });
  await new Promise((r) => setTimeout(r, 2000));
  unfocusedChild.kill();
  await new Promise((r) => unfocusedChild.once("exit", r));
  cleanupDir(unfocusedDir);

  if (hits.length !== 0) {
    throw new Error(`Expected 0 updater requests while unfocused, got: ${JSON.stringify(hits)}`);
  }
  console.log("PASS [1/3]: 0 updater HTTP requests when started minimized/unfocused.");

  // ---------------------------------------------------------------------------
  // Test 2: Full check -> SHA256SUMS -> download -> verify -> silent relaunch handoff
  // ---------------------------------------------------------------------------
  hits.length = 0;
  serveTamperedSha = false;
  const okDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-upd-ok-"));
  const receiptPath = path.join(okDir, "updates", "last-install-launch.json");
  const installerPath = path.join(okDir, "updates", "ChromanionSetup-9.9.9-x64.exe");
  const metaPath = path.join(okDir, "updater.json");

  const okChild = spawn(exePath, [], {
    env: {
      ...process.env,
      CHROMANION_SHELL_DATA_DIR: okDir,
      CHROMANION_SHELL_HEADLESS: process.env.CHROMANION_SHELL_HEADLESS ?? "1",
      CHROMANION_SHELL_SWEEP_MS: "250",
      CHROMANION_UPDATER_API_URL: apiUrl,
      CHROMANION_UPDATER_CURRENT_VERSION: "0.1.0",
      CHROMANION_UPDATER_AUTO_CHECK_TEST: "1",
      CHROMANION_UPDATER_AUTO_INSTALL_TEST: "1",
      CHROMANION_UPDATER_TEST_SKIP_LAUNCH: "1",
    },
    stdio: "inherit",
  });

  let exitCode = null;
  const exitPromise = new Promise((r) =>
    okChild.once("exit", (code) => {
      exitCode = code;
      r();
    })
  );

  const gotReceipt = await waitForFile(receiptPath, 10000);
  if (!gotReceipt) {
    okChild.kill();
    await exitPromise;
    throw new Error(`Timed out waiting for installer launch receipt. Hits: ${JSON.stringify(hits)}`);
  }

  await Promise.race([exitPromise, new Promise((r) => setTimeout(r, 4000))]);
  if (exitCode === null) {
    okChild.kill();
    await exitPromise;
    throw new Error("Expected browser to exit cleanly after launching update installer.");
  }

  const receipt = JSON.parse(fs.readFileSync(receiptPath, "utf8"));
  const meta = JSON.parse(fs.readFileSync(metaPath, "utf8"));
  if (!fs.existsSync(installerPath)) {
    throw new Error("Downloaded installer file missing.");
  }
  if (meta.downloaded_version !== "9.9.9" || meta.downloaded_sha256 !== validSha256) {
    throw new Error(`Unexpected updater.json metadata: ${JSON.stringify(meta)}`);
  }
  if (!Array.isArray(receipt.args) || !receipt.args.includes("/SILENT") || !receipt.args.includes("/RELAUNCH")) {
    throw new Error(`Unexpected Inno Setup launch args: ${JSON.stringify(receipt)}`);
  }
  cleanupDir(okDir);
  console.log("PASS [2/3]: Full self-update check, SHA-256 verification, download & Inno Setup relaunch handoff verified.");

  // ---------------------------------------------------------------------------
  // Test 3: Tampered SHA-256 MUST be rejected and temp file deleted
  // ---------------------------------------------------------------------------
  hits.length = 0;
  serveTamperedSha = true;
  const badDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-upd-badsha-"));
  const badInstaller = path.join(badDir, "updates", "ChromanionSetup-9.9.9-x64.exe");
  const badPart = path.join(badDir, "updates", "ChromanionSetup-9.9.9-x64.exe.part");
  const badReceipt = path.join(badDir, "updates", "last-install-launch.json");

  const badChild = spawn(exePath, [], {
    env: {
      ...process.env,
      CHROMANION_SHELL_DATA_DIR: badDir,
      CHROMANION_SHELL_HEADLESS: process.env.CHROMANION_SHELL_HEADLESS ?? "1",
      CHROMANION_SHELL_SWEEP_MS: "250",
      CHROMANION_UPDATER_API_URL: apiUrl,
      CHROMANION_UPDATER_CURRENT_VERSION: "0.1.0",
      CHROMANION_UPDATER_AUTO_CHECK_TEST: "1",
      CHROMANION_UPDATER_AUTO_INSTALL_TEST: "1",
      CHROMANION_UPDATER_TEST_SKIP_LAUNCH: "1",
    },
    stdio: "inherit",
  });

  // Wait until the installer download endpoint was hit, then give it a moment to reject
  const dlDeadline = Date.now() + 8000;
  while (Date.now() < dlDeadline && !hits.includes("/download/ChromanionSetup-9.9.9-x64.exe")) {
    await new Promise((r) => setTimeout(r, 150));
  }
  await new Promise((r) => setTimeout(r, 800));
  badChild.kill();
  await new Promise((r) => badChild.once("exit", r));

  if (!hits.includes("/download/ChromanionSetup-9.9.9-x64.exe")) {
    cleanupDir(badDir);
    throw new Error(`Expected download attempt in tamper test, got hits: ${JSON.stringify(hits)}`);
  }
  if (fs.existsSync(badInstaller) || fs.existsSync(badPart) || fs.existsSync(badReceipt)) {
    cleanupDir(badDir);
    throw new Error("FAIL: Tampered installer was not rejected/cleaned up!");
  }
  cleanupDir(badDir);
  console.log("PASS [3/3]: Corrupted SHA-256 rejected and temporary installer cleanly deleted.");
} finally {
  server.close();
}
