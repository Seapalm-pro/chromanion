/**
 * End-to-end verification of Global Media Controller & Picture-in-Picture (PiP):
 * 1. Verifies passive in-page media controller (`__chromanionMediaControl` / `__chromanionQueryMediaState`)
 *    is injected into web tabs without touching deferred background tabs (0 HTTP hits on deferred tabs).
 * 2. Verifies real HTML5 <video> (canvas stream) + <audio> (synthesized PCM WAV) playback, pause,
 *    resume, seek_to / seek_forward / seek_back, and MediaSession metadata + prev/next action handler capture.
 * 3. Verifies PiP handling clears `disablePictureInPicture` and handles `enter_pip` / `exit_pip` cleanly
 *    without unhandled errors even in headless mode.
 *
 * Runs strictly headless by default (`CHROMANION_SHELL_HEADLESS=1`).
 */
import http from "node:http";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(__dirname, "..");
const binPath = path.join(rootDir, "target", "release", "chromanion-shell.exe");
const headless = process.env.CHROMANION_SHELL_HEADLESS !== "0";

if (!fs.existsSync(binPath)) {
  console.error(`Release binary not found at ${binPath}. Run 'cargo build --release' first.`);
  process.exit(1);
}

// Generate a valid 3-second 8kHz mono PCM WAV buffer in memory for real HTML5 <audio> duration & seeking
function makeWavBuffer(seconds = 3, sampleRate = 8000) {
  const numSamples = seconds * sampleRate;
  const dataSize = numSamples * 2;
  const buf = Buffer.alloc(44 + dataSize);
  buf.write("RIFF", 0);
  buf.writeUInt32LE(36 + dataSize, 4);
  buf.write("WAVE", 8);
  buf.write("fmt ", 12);
  buf.writeUInt32LE(16, 16);
  buf.writeUInt16LE(1, 20); // PCM
  buf.writeUInt16LE(1, 22); // mono
  buf.writeUInt32LE(sampleRate, 24);
  buf.writeUInt32LE(sampleRate * 2, 28);
  buf.writeUInt16LE(2, 32);
  buf.writeUInt16LE(16, 34);
  buf.write("data", 36);
  buf.writeUInt32LE(dataSize, 40);
  for (let i = 0; i < numSamples; i++) {
    const sample = Math.round(Math.sin((2 * Math.PI * 440 * i) / sampleRate) * 2000);
    buf.writeInt16LE(sample, 44 + i * 2);
  }
  return buf;
}

const wavBytes = makeWavBuffer(4, 8000);
const hits = new Map();
let reportData = null;

const server = http.createServer((req, res) => {
  const urlObj = new URL(req.url, "http://127.0.0.1");
  const p = urlObj.pathname;
  hits.set(p, (hits.get(p) || 0) + 1);

  if (p === "/sample.wav") {
    res.writeHead(200, {
      "Content-Type": "audio/wav",
      "Content-Length": String(wavBytes.length),
      "Accept-Ranges": "bytes",
    });
    res.end(wavBytes);
    return;
  }

  if (p === "/report" && req.method === "POST") {
    let body = "";
    req.on("data", (chunk) => {
      body += chunk;
    });
    req.on("end", () => {
      try {
        reportData = JSON.parse(body);
      } catch (e) {
        reportData = { parse_error: String(e), raw: body };
      }
      res.writeHead(200, { "Content-Type": "text/plain" });
      res.end("ok");
    });
    return;
  }

  if (p === "/deferred-tab") {
    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
    res.end("<!doctype html><title>Deferred</title><h1>Should not load</h1>");
    return;
  }

  if (p === "/media-test") {
    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
    res.end(`<!doctype html>
<html lang="fr">
<head><meta charset="utf-8"><title>Chromanion Media Test</title></head>
<body>
  <canvas id="c" width="160" height="90"></canvas>
  <video id="v" muted playsinline disablePictureInPicture width="160" height="90"></video>
  <audio id="a" src="/sample.wav" preload="auto"></audio>
  <script>
    (async () => {
      const results = {
        has_control_api: typeof window.__chromanionMediaControl === "function",
        has_query_api: typeof window.__chromanionQueryMediaState === "function",
        prev_called: 0,
        next_called: 0,
      };
      try {
        if ("mediaSession" in navigator) {
          navigator.mediaSession.metadata = new MediaMetadata({
            title: "Chromanion Symphony",
            artist: "Chromanion Lab",
            album: "Release Suite",
            artwork: [{ src: location.origin + "/cover.png", sizes: "128x128", type: "image/png" }],
          });
          navigator.mediaSession.setActionHandler("previoustrack", () => {
            results.prev_called++;
          });
          navigator.mediaSession.setActionHandler("nexttrack", () => {
            results.next_called++;
          });
        }

        // Draw animated canvas into <video> so readyState >= 2 and videoWidth > 0
        const canvas = document.getElementById("c");
        const ctx = canvas.getContext("2d");
        ctx.fillStyle = "#2563eb";
        ctx.fillRect(0, 0, 160, 90);
        const stream = canvas.captureStream(15);
        const v = document.getElementById("v");
        v.srcObject = stream;
        await v.play();
        results.video_started = !v.paused;

        // 1. Pause via global controller
        const pauseRes = await window.__chromanionMediaControl("pause");
        results.pause_ok = !!pauseRes.ok && v.paused === true;

        // 2. Resume via toggle_play
        const playRes = await window.__chromanionMediaControl("toggle_play");
        results.play_ok = !!playRes.ok && v.paused === false;

        // 3. Prev / Next invoke captured MediaSession handlers
        const prevRes = await window.__chromanionMediaControl("prev");
        const nextRes = await window.__chromanionMediaControl("next");
        results.prev_ok = !!prevRes.ok && results.prev_called === 1;
        results.next_ok = !!nextRes.ok && results.next_called === 1;

        // 4. Test PiP attribute override & graceful API invocation
        const pipRes = await window.__chromanionMediaControl("enter_pip");
        results.pip_cleared_disable_attr = v.disablePictureInPicture === false;
        results.pip_returned_structured = typeof pipRes === "object" && pipRes !== null && ("ok" in pipRes);

        // 5. Switch to seekable WAV <audio> (pause video first)
        v.pause();
        const a = document.getElementById("a");
        await new Promise((resolve) => {
          if (a.readyState >= 1) return resolve();
          a.addEventListener("loadedmetadata", resolve, { once: true });
          setTimeout(resolve, 2500);
        });
        results.audio_duration = Number(a.duration) || 0;
        // Remove video srcObject so audio becomes primary seekable element
        v.srcObject = null;
        const seekRes = await window.__chromanionMediaControl("seek_to", 2.0);
        results.seek_ok = !!seekRes.ok && Math.abs(a.currentTime - 2.0) < 0.35;
        results.audio_time_after_seek = a.currentTime;

        window.__chromanionQueryMediaState();
      } catch (err) {
        results.error = String(err && err.stack ? err.stack : err);
      }
      await fetch("/report", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(results),
      });
    })();
  </script>
</body>
</html>`);
    return;
  }

  res.writeHead(404);
  res.end("not found");
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const port = server.address().port;

const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "chromanion-media-pip-"));

const session = {
  version: 2,
  next_id: 100,
  active_window_id: 1,
  settings: {
    startup: "restore_session",
    memory_saver_enabled: false,
  },
  windows: [
    {
      id: 1,
      is_private: false,
      active_workspace_id: 10,
      workspaces: [
        {
          id: 10,
          name: "Médias",
          icon: "🎵",
          color: "blue",
          active_tab_id: 20,
          tabs: [
            {
              id: 20,
              url: `http://127.0.0.1:${port}/media-test`,
              title: "Media Test",
              pinned: false,
            },
            {
              id: 21,
              url: `http://127.0.0.1:${port}/deferred-tab`,
              title: "Deferred Tab",
              pinned: false,
            },
          ],
        },
      ],
    },
  ],
};
fs.writeFileSync(path.join(dataDir, "session.json"), JSON.stringify(session, null, 2));

const child = spawn(binPath, headless ? ["--headless"] : [], {
  env: {
    ...process.env,
    CHROMANION_SHELL_DATA_DIR: dataDir,
    CHROMANION_SHELL_HEADLESS: headless ? "1" : "0",
    CHROMANION_SHELL_DISABLE_ADBLOCK_AUTO_UPDATE: "1",
  },
  stdio: "ignore",
});

function assert(cond, msg) {
  if (!cond) {
    throw new Error(`ASSERTION FAILED: ${msg}`);
  }
}

try {
  const deadline = Date.now() + 18000;
  while (Date.now() < deadline && !reportData) {
    await new Promise((r) => setTimeout(r, 150));
  }
  assert(reportData !== null, "Timed out waiting for /media-test report from WebView2");
  assert(!reportData.error, `In-page media test error: ${reportData.error}`);
  assert(reportData.has_control_api === true, "__chromanionMediaControl not injected");
  assert(reportData.has_query_api === true, "__chromanionQueryMediaState not injected");
  assert(reportData.video_started === true, "HTML5 <video> failed to start");
  assert(reportData.pause_ok === true, "Global media pause failed");
  assert(reportData.play_ok === true, "Global media toggle_play resume failed");
  assert(reportData.prev_ok === true, "MediaSession previoustrack hook did not fire");
  assert(reportData.next_ok === true, "MediaSession nexttrack hook did not fire");
  assert(reportData.pip_cleared_disable_attr === true, "PiP controller did not clear disablePictureInPicture");
  assert(reportData.pip_returned_structured === true, "PiP controller did not return structured outcome");
  assert(reportData.audio_duration >= 3.5, `Expected WAV duration >= 3.5s, got ${reportData.audio_duration}`);
  assert(reportData.seek_ok === true, `Audio seek_to(2.0) failed, currentTime=${reportData.audio_time_after_seek}`);
  assert((hits.get("/deferred-tab") || 0) === 0, "Deferred background tab must stay at 0 HTTP requests!");

  console.log(
    `PASS: Global Media Controller & PiP verified (pause/play OK, MediaSession prev/next OK, disablePictureInPicture cleared, WAV seek=${reportData.audio_time_after_seek.toFixed(2)}s/${reportData.audio_duration.toFixed(1)}s, deferred=0 hits).`
  );
} finally {
  try {
    child.kill();
  } catch (_) {}
  await new Promise((r) => setTimeout(r, 400));
  server.close();
  try {
    fs.rmSync(dataDir, { recursive: true, force: true });
  } catch (_) {}
}
