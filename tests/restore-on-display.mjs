// Run with Node 22+ and the path to a Chromium-family browser binary.
import assert from 'node:assert/strict';
import { execFile, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

const binary = process.argv[2];
assert.ok(binary, 'Pass the browser executable as the first argument');
const scenario = process.argv[3] ?? '--restore';
assert.ok(['--restore', '--default-startup', '--background-link', '--pending-restart',
  '--extension', '--workspace-restore', '--two-windows', '--appearance', '--measure'].includes(scenario), 'Unknown scenario: ' + scenario);
const tabCount = 20;
const profile = await mkdtemp(join(tmpdir(), 'chromanion-restore-test-'));
const requests = [];
const readyAt = new Map();
const icon = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAFklEQVR4nGPQdU0iCTGMahjVMHw1AACBDNQBZJ+/lAAAAABJRU5ErkJggg==', 'base64');
let sharedCookieOnTabZero = false;
let seededGroups;
const server = createServer((request, response) => {
  requests.push(request.url);
  if (request.url.startsWith('/ready/')) readyAt.set(request.url, performance.now());
  response.setHeader('Cache-Control', 'no-store');
  if (/^\/icon\/\d+$/.test(request.url)) {
    response.writeHead(200, { 'Content-Type': 'image/png' }).end(icon);
    return;
  }
  const match = /^\/tab\/(\d+)$/.exec(request.url);
  if (!match) {
    response.writeHead(204).end();
    return;
  }
  const id = match[1];
  if (scenario === '--workspace-restore') {
    if (id === '19') response.setHeader('Set-Cookie', 'workspace_test=shared; Max-Age=600; Path=/; HttpOnly; SameSite=Lax');
    if (id === '0') sharedCookieOnTabZero = (request.headers.cookie ?? '').split('; ').includes('workspace_test=shared');
  }
  response.writeHead(200, { 'Content-Type': 'text/html' }).end(
    `<title>Tab ${id}</title><link rel="icon" href="/icon/${id}"><script>
      fetch('/script/${id}');
      requestAnimationFrame(() => requestAnimationFrame(() => fetch('/ready/${id}')));
    </script><a href="/tab/20">Next</a>`,
  );
});
server.listen(0, '127.0.0.1');
await once(server, 'listening');
const origin = 'http://127.0.0.1:' + server.address().port;

async function until(check, description) {
  const end = Date.now() + 30000;
  do {
    const value = await check();
    if (value) return value;
    await delay(100);
  } while (Date.now() < end);
  throw new Error('Timeout: ' + description);
}

let child;
let exited;
let socket;
let nextId = 0;
const pending = new Map();
function command(method, params = {}, sessionId) {
  const id = ++nextId;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error('No reply to ' + method));
    }, 15000);
    pending.set(id, { resolve, reject, timer });
    socket.send(JSON.stringify({ id, method, params, sessionId }));
  });
}

async function start(restore) {
  // The endpoint file survives a clean exit on some Windows builds.
  const endpoint = join(profile, 'DevToolsActivePort');
  await rm(endpoint, { force: true });
  const startupArgs = restore ? [] : [origin + '/tab/0'];
  if (restore && scenario !== '--default-startup') startupArgs.push('--restore-last-session');
  child = spawn(binary, [
    '--headless=new', '--no-first-run', '--no-default-browser-check',
    '--remote-debugging-port=0', '--user-data-dir=' + profile,
    ...(['--extension', '--workspace-restore'].includes(scenario)
      ? ['--load-extension=' + fileURLToPath(new URL('./extension/', import.meta.url))]
      : []),
    ...startupArgs,
  ], { windowsHide: true, stdio: 'ignore' });
  await once(child, 'spawn');
  exited = once(child, 'exit');
  const [port, path] = await until(async () => {
    if (child.exitCode !== null) throw new Error('Browser exited: ' + child.exitCode);
    const lines = (await readFile(endpoint, 'utf8').catch(() => '')).trim().split(/\r?\n/);
    return lines.length === 2 && lines[1].startsWith('/devtools/') && lines;
  }, 'browser control endpoint');
  socket = new WebSocket(`ws://127.0.0.1:${port}${path}`);
  socket.addEventListener('message', ({ data }) => {
    const { id, result, error } = JSON.parse(data);
    const call = pending.get(id);
    if (!call) return;
    pending.delete(id);
    clearTimeout(call.timer);
    if (error) call.reject(new Error(error.message));
    else call.resolve(result);
  });
  socket.addEventListener('close', () => {
    for (const { reject, timer } of pending.values()) {
      clearTimeout(timer);
      reject(new Error('Browser disconnected'));
    }
    pending.clear();
  });
  await once(socket, 'open');
}

async function stop() {
  if (!child || child.exitCode !== null) return;
  if (socket?.readyState === WebSocket.OPEN) {
    await command('Browser.close').catch(() => {});
  } else {
    child.kill();
  }
  const closedCleanly = await Promise.race([
    exited.then(() => true),
    delay(120000, false, { ref: false }),
  ]);
  if (!closedCleanly) {
    child.kill();
    await exited;
    child = undefined;
    throw new Error('The test browser did not close its session cleanly');
  }
  child = undefined;
}

async function prepareSession() {
  const opener = await until(async () => (await command('Target.getTargets')).targetInfos
    .find(t => t.type === 'page' && t.url === origin + '/tab/0'), 'initial test tab');
  await command('Target.activateTarget', { targetId: opener.targetId });
  await until(() => requests.includes('/script/0'), 'visit initial tab');
  if (scenario === '--workspace-restore') {
    await until(() => requests.includes('/icon/0'), 'seed an icon for the first tab');
  }
  for (let i = 1; i < tabCount; ++i) {
    const { targetId } = await command('Target.createTarget', { url: origin + '/tab/' + i });
    await command('Target.activateTarget', { targetId });
    await until(() => requests.includes('/script/' + i), 'visit seed tab ' + i);
  }
  if (scenario === '--workspace-restore') {
    const call = await testExtension();
    seededGroups = await call(`(async () => {
      const tabs = (await chrome.tabs.query({})).filter(t => t.url?.startsWith(${JSON.stringify(origin + '/tab/')}));
      const groups = {};
      for (const [i, title] of ['Travail', 'Perso', 'Lecture'].entries()) {
        const members = tabs.filter(t => Number(new URL(t.url).pathname.split('/').pop()) % 3 === i);
        const groupId = await chrome.tabs.group({tabIds: members.map(t => t.id)});
        await chrome.tabGroups.update(groupId, {title});
        groups[title] = (await chrome.tabs.query({groupId})).sort((a,b) => a.index - b.index)
          .map(t => Number(new URL(t.url).pathname.split('/').pop()));
      }
      return groups;
    })()`);
    assert.deepEqual(Object.values(seededGroups).map(members => members.length), [7, 7, 6]);
  }
  const lastURL = origin + '/tab/19';
  const targets = (await command('Target.getTargets')).targetInfos;
  await command('Target.activateTarget', { targetId: targets.find(t => t.url === lastURL).targetId });
  await stop();
}

async function checkRestore() {
  await prepareSession();
  requests.length = 0;
  await start(true);
  await until(() => requests.includes('/script/19'), 'restore selected page');
  await delay(10000);
  const destinations = () => [...new Set(requests.filter(p => /^\/tab\/\d+$/.test(p)))];
  console.log('Restored document requests:', destinations().length, 'of', tabCount);
  assert.deepEqual(destinations(), ['/tab/19']);
  assert.deepEqual(requests.filter(p => /^\/(?:tab|script|icon)\/\d+$/.test(p) && !p.endsWith('/19')), []);
  if (scenario === '--workspace-restore') {
    const call = await testExtension();
    const groups = await call(`(async () => {
      const result = {};
      for (const group of await chrome.tabGroups.query({})) {
        const tabs = await chrome.tabs.query({groupId: group.id});
        result[group.title] = tabs.sort((a,b) => a.index - b.index)
          .map(t => Number(new URL(t.url || t.pendingUrl).pathname.split('/').pop()));
      }
      return result;
    })()`);
    assert.deepEqual(groups, seededGroups, 'Workspace membership and tab order survived restart');
    await until(async () => (await call(`chrome.tabs.query({}).then(items =>
      items.find(t => (t.url || t.pendingUrl) === ${JSON.stringify(origin + '/tab/0')})?.favIconUrl)`)) === origin + '/icon/0',
    'cached icon on the unvisited restored tab');
    assert.deepEqual(requests.filter(p => p.endsWith('/0')), [], 'Cached icon contacted the unvisited site');
    sharedCookieOnTabZero = false;
  }
  const restored = (await command('Target.getTargets')).targetInfos;
  const next = restored.find(t => t.url === origin + '/tab/0');
  assert.ok(next, 'The unvisited restored tab must remain addressable');
  await command('Target.activateTarget', { targetId: next.targetId });
  await until(() => requests.includes('/script/0'), 'first display of another restored tab');
  assert.deepEqual(requests.filter(p => p.startsWith('/tab/')), ['/tab/19', '/tab/0']);
  if (scenario === '--workspace-restore') assert.ok(sharedCookieOnTabZero, 'Cookie shared across restored workspaces');
  console.log('PASS: only the displayed pages navigated and ran their scripts');
}

async function idleSample() {
  const processes = async () => (await command('SystemInfo.getProcessInfo')).processInfo;
  await delay(3000);
  const before = new Map((await processes()).map(p => [p.id, p.cpuTime]));
  const startTime = performance.now();
  await delay(3000);
  const after = await processes();
  const elapsedSeconds = (performance.now() - startTime) / 1000;
  const cpuSeconds = after.reduce((sum, p) => sum + Math.max(0, p.cpuTime - (before.get(p.id) ?? 0)), 0);
  const ids = after.map(p => Number(p.id)).filter(id => Number.isSafeInteger(id) && id > 0);
  assert.ok(ids.length);
  const { stdout } = await promisify(execFile)('powershell.exe', [
    '-NoProfile', '-Command',
    `(Get-Process -Id ${ids.join(',')} -ErrorAction SilentlyContinue | Measure-Object PrivateMemorySize64 -Sum).Sum`,
  ], { windowsHide: true });
  const privateBytes = Number(stdout.trim());
  assert.ok(privateBytes > 0);
  return { privateMiB: privateBytes / 2 ** 20, idleCpuPercentOfOneCore: 100 * cpuSeconds / elapsedSeconds };
}

async function measure() {
  await prepareSession();
  const samples = [];
  for (let run = 0; run < 5; ++run) {
    requests.length = 0;
    readyAt.clear();
    const startTime = performance.now();
    await start(true);
    await until(() => readyAt.has('/ready/19'), 'foreground page frame after restart');
    const startupMs = readyAt.get('/ready/19') - startTime;
    const restored = await idleSample();
    const loaded = new Set(requests.filter(p => p.startsWith('/tab/'))).size;
    const tabs = (await command('Target.getTargets')).targetInfos;
    for (let i = 0; i < tabCount; ++i) {
      const target = tabs.find(t => t.url === origin + '/tab/' + i);
      assert.ok(target, 'Missing restored tab ' + i);
      await command('Target.activateTarget', { targetId: target.targetId });
      await until(() => requests.includes('/script/' + i), 'visit tab ' + i);
    }
    samples.push({ startupMs, loaded, restored, visited: await idleSample() });
    await stop();
  }
  const median = values => [...values].sort((a, b) => a - b)[2];
  const medians = Object.fromEntries(['restored', 'visited'].map(stage => [
    stage, Object.fromEntries(Object.keys(samples[0][stage]).map(key =>
      [key, median(samples.map(sample => sample[stage][key]))])),
  ]));
  medians.startupMs = median(samples.map(sample => sample.startupMs));
  console.log(JSON.stringify({ binary, tabCount, samples, medians }, null, 2));
}

async function checkBackgroundLink() {
  await until(() => requests.includes('/script/0'), 'opener ready');
  const pages = async () => (await command('Target.getTargets')).targetInfos.filter(t => t.type === 'page');
  const initial = await pages();
  const opener = initial.find(t => t.url === origin + '/tab/0');
  const { sessionId } = await command('Target.attachToTarget', { targetId: opener.targetId, flatten: true });
  const rect = await command('Runtime.evaluate', {
    expression: 'document.querySelector("a").getBoundingClientRect().toJSON()', returnByValue: true,
  }, sessionId);
  const { x, y, width, height } = rect.result.value;
  for (const type of ['mousePressed', 'mouseReleased']) {
    await command('Input.dispatchMouseEvent', {
      type, button: 'middle', buttons: type === 'mousePressed' ? 4 : 0,
      x: x + width / 2, y: y + height / 2, clickCount: 1,
    }, sessionId);
  }
  let tab = await until(async () => (await pages()).find(t =>
    !initial.some(existing => existing.targetId === t.targetId)), 'background tab created');
  await delay(2000);
  assert.deepEqual(requests.filter(p => p.endsWith('/20')), [], 'Unselected middle-click tab contacted the site');
  if (scenario === '--pending-restart') {
    await stop();
    requests.length = 0;
    await start(true);
    await until(() => requests.includes('/script/0'), 'restore original foreground page');
    tab = await until(async () => (await pages()).find(t =>
      t.url === origin + '/tab/20'), 'restore the pending destination');
    assert.deepEqual(requests.filter(p => p.endsWith('/20')), []);
  }
  await command('Target.activateTarget', { targetId: tab.targetId });
  await until(() => requests.includes('/script/20'), 'background link first displayed');
  assert.equal(requests.filter(p => p === '/tab/20').length, 1);
  console.log('PASS: middle-click loaded the destination only on display');
}

async function testExtension() {
  const harness = await until(async () => (await command('Target.getTargets')).targetInfos.find(
    t => t.url.startsWith('chrome-extension://') && t.url.endsWith('/test.html'),
  ), 'test extension installed in temporary profile');
  await command('Target.activateTarget', { targetId: harness.targetId });
  const { sessionId } = await command('Target.attachToTarget', { targetId: harness.targetId, flatten: true });
  await until(async () => {
    const { result } = await command('Runtime.evaluate', {
      expression: 'location.protocol === "chrome-extension:" && typeof chrome.tabs?.query === "function"',
    }, sessionId);
    return result.value === true;
  }, 'extension page API ready');
  return async expression => {
    const result = await command('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }, sessionId);
    assert.ok(!result.exceptionDetails, result.exceptionDetails?.exception?.description);
    return result.result.value;
  };
}

async function checkExtension() {
  const extensionCall = await testExtension();
  const url = i => JSON.stringify(origin + '/tab/' + i);
  const id = await extensionCall(`chrome.tabs.create({active:false,url:${url(21)}}).then(tab => tab.id)`);
  assert.ok(Number.isSafeInteger(id));
  await extensionCall(`chrome.tabs.move(${id},{index:0})`);
  await extensionCall(`chrome.tabs.update(${id},{pinned:true})`);
  await extensionCall(`chrome.tabs.update(${id},{pinned:false})`);
  await extensionCall(`chrome.tabs.update(${id},{url:${url(22)}})`);
  const closed = await extensionCall(`chrome.tabs.create({active:false,url:${url(23)}}).then(tab => tab.id)`);
  await extensionCall(`chrome.tabs.remove(${closed})`);
  await delay(2000);
  assert.deepEqual(requests.filter(p => /\/(21|22|23)$/.test(p)), []);
  assert.equal(await extensionCall(`chrome.tabs.get(${id}).then(tab => tab.id)`), id);
  await extensionCall(`chrome.tabs.update(${id},{active:true})`);
  await until(() => requests.includes('/script/22'), 'extension-activated page to run');
  assert.deepEqual(requests.filter(p => p.startsWith('/tab/') && /\/(21|22|23)$/.test(p)), ['/tab/22']);
  console.log('PASS: extension create, replace, close and activation preserved lazy loading');
}

async function checkTwoWindows() {
  const targets = async () => (await command('Target.getTargets')).targetInfos.filter(t => t.type === 'page');
  await until(() => requests.includes('/script/0'), 'first window ready');
  const first = (await targets()).find(t => t.url === origin + '/tab/0');
  await command('Target.createTarget', { url: origin + '/tab/30', newWindow: true });
  await until(() => requests.includes('/script/30'), 'seed second window');
  await command('Target.activateTarget', { targetId: first.targetId });
  await stop();
  requests.length = 0;
  await start(true);
  await until(() => requests.includes('/script/0'), 'foreground window restored');
  const other = await until(async () => (await targets()).find(t => t.url === origin + '/tab/30'), 'second window restored');
  await delay(3000);
  assert.deepEqual(requests.filter(p => p.endsWith('/30')), [], 'Inactive window loaded before activation');
  await command('Target.activateTarget', { targetId: other.targetId });
  await until(() => requests.includes('/script/30'), 'second window activated');
  assert.equal(requests.filter(p => p === '/tab/30').length, 1);
  console.log('PASS: the second restored window waited for activation');
}

async function appearancePage(targetId) {
  await command('Target.activateTarget', { targetId });
  const { sessionId } = await command('Target.attachToTarget', { targetId, flatten: true });
  async function evaluate(expression) {
    const { result, exceptionDetails } = await command('Runtime.evaluate',
      { expression, returnByValue: true, awaitPromise: true }, sessionId);
    assert.ok(!exceptionDetails, exceptionDetails?.exception?.description);
    return result.value;
  }
  await until(() => evaluate('location.href.startsWith("chrome://settings/appearance") && !!document.querySelector("settings-ui")'),
    'appearance settings document');
  await evaluate(`globalThis.testControl = function findControl(selector, root = document) {
    const match = root.querySelector(selector);
    if (match) return match;
    for (const element of root.querySelectorAll('*')) {
      if (element.shadowRoot) {
        const nested = findControl(selector, element.shadowRoot);
        if (nested) return nested;
      }
    }
    return null;
  }; true`);
  await until(() => evaluate('!!testControl("settings-dropdown-menu#tabStripPosition")?.shadowRoot?.querySelector("select")'),
    'tab position dropdown');
  const pref = key => evaluate(`new Promise(resolve => chrome.settingsPrivate.getPref(${JSON.stringify(key)}, p => resolve(p.value)))`);
  return {
    pref,
    async vertical(enabled) {
      await evaluate(`(() => {
        const select = testControl('settings-dropdown-menu#tabStripPosition').shadowRoot.querySelector('select');
        select.value = '${enabled}';
        select.dispatchEvent(new Event('change', {bubbles:true, composed:true}));
      })()`);
      await until(async () => (await pref('vertical_tabs.enabled')) === enabled, 'tab orientation updated');
    },
    async flipSide(right) {
      await until(() => evaluate('testControl("settings-toggle-button#verticalTabsOnRight")?.getBoundingClientRect().height > 0'),
        'visible side control');
      await evaluate('testControl("settings-toggle-button#verticalTabsOnRight").click()');
      await until(async () => (await pref('vertical_tabs.on_right')) === right, 'tab side updated');
    },
  };
}

async function checkAppearance() {
  const url = 'chrome://settings/appearance';
  const target = await command('Target.createTarget', { url });
  let settings = await appearancePage(target.targetId);
  assert.equal(await settings.pref('vertical_tabs.enabled'), false);
  await settings.vertical(true);
  await settings.flipSide(true);
  await stop();
  requests.length = 0;
  await start(true);
  const restored = await until(async () => (await command('Target.getTargets')).targetInfos.find(t => t.url.startsWith(url)),
    'restored appearance settings');
  settings = await appearancePage(restored.targetId);
  assert.equal(await settings.pref('vertical_tabs.enabled'), true);
  assert.equal(await settings.pref('vertical_tabs.on_right'), true);
  await settings.flipSide(false);
  await settings.vertical(false);
  assert.deepEqual(requests.filter(p => p.startsWith('/tab/')), [], 'Settings woke a restored background page');
  console.log('PASS: all three positions are reachable in Settings, survive restart and preserve pending pages');
}

try {
  await start(false);
  if (['--background-link', '--pending-restart'].includes(scenario)) await checkBackgroundLink();
  else if (scenario === '--extension') await checkExtension();
  else if (scenario === '--two-windows') await checkTwoWindows();
  else if (scenario === '--appearance') await checkAppearance();
  else if (scenario === '--measure') await measure();
  else await checkRestore();
} finally {
  try {
    await stop();
  } finally {
    server.closeAllConnections();
    await new Promise(resolve => server.close(resolve));
    await rm(profile, { recursive: true, force: true, maxRetries: 4, retryDelay: 200 });
  }
}
