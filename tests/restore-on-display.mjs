// Run with Node 22+ and the path to a Chromium-family browser binary.
import assert from 'node:assert/strict';
import { execFile, spawn } from 'node:child_process';
import { once } from 'node:events';
import { appendFileSync } from 'node:fs';
import { cp, mkdtemp, readFile, rm } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

const binary = process.argv[2];
assert.ok(binary, 'Pass the browser executable as the first argument');
const scenario = process.argv[3] ?? '--restore';
assert.ok(['--restore', '--default-startup', '--background-link', '--ctrl-click', '--pending-restart',
  '--extension', '--workspace-restore', '--two-windows', '--minimized-restore', '--crash-move', '--crash-last-member',
  '--appearance', '--lightweight', '--resources', '--measure', '--upgrade'].includes(scenario), 'Unknown scenario: ' + scenario);
const upgrade = scenario === '--upgrade' ? { binary: process.argv[4], seed: process.argv[5], id: process.argv[6] } : null;
if (upgrade) assert.ok(upgrade.binary && ((!upgrade.seed && !upgrade.id) || (upgrade.seed && /^[a-p]{32}$/.test(upgrade.id ?? ''))),
  'Pass the newer executable and, optionally, a closed test profile and its Store extension ID');
const checkGroups = scenario === '--workspace-restore' || !!upgrade;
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
  if (checkGroups) {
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
  const connection = socket;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error('No reply to ' + method));
    }, 15000);
    pending.set(id, { resolve, reject, timer, method, connection });
    connection.send(JSON.stringify({ id, method, params, sessionId }));
  });
}

async function start(restore) {
  // The endpoint file survives a clean exit on some Windows builds.
  const endpoint = join(profile, 'DevToolsActivePort');
  await rm(endpoint, { force: true });
  const startupArgs = restore ? [] : [origin + '/tab/0'];
  if (restore && scenario !== '--default-startup') startupArgs.push('--restore-last-session');
  child = spawn(restore && upgrade ? upgrade.binary : binary, [
    ...(scenario === '--minimized-restore' ? [] : ['--headless=new']),
    '--no-first-run', '--no-default-browser-check',
    '--enable-logging=stderr', '--log-level=1',
    '--remote-debugging-port=0', '--user-data-dir=' + profile,
    ...((['--extension', '--minimized-restore', '--crash-move', '--crash-last-member'].includes(scenario) || checkGroups)
      ? ['--load-extension=' + fileURLToPath(new URL('./extension/', import.meta.url))]
      : []),
    ...startupArgs,
  ], { windowsHide: true, stdio: ['ignore', 'ignore', 'pipe'] });
  const nativeErrors = [];
  child.stderr.setEncoding('utf8').on('data', chunk => {
    if (process.env.CHROMANION_TEST_BROWSER_LOG) appendFileSync(process.env.CHROMANION_TEST_BROWSER_LOG, chunk);
    for (const line of chunk.split(/\r?\n/)) {
      if (/ERROR:|FATAL:/.test(line)) nativeErrors.push(line);
    }
    if (nativeErrors.length > 10) nativeErrors.splice(0, nativeErrors.length - 10);
  });
  await once(child, 'spawn');
  exited = once(child, 'exit');
  const [port, path] = await until(async () => {
    if (child.exitCode !== null) {
      throw new Error(['Browser exited: ' + child.exitCode, ...nativeErrors].join('\n'));
    }
    const lines = (await readFile(endpoint, 'utf8').catch(() => '')).trim().split(/\r?\n/);
    return lines.length === 2 && lines[1].startsWith('/devtools/') && lines;
  }, 'browser control endpoint');
  const connection = new WebSocket(`ws://127.0.0.1:${port}${path}`);
  socket = connection;
  connection.addEventListener('message', ({ data }) => {
    const { id, result, error } = JSON.parse(data);
    const call = pending.get(id);
    if (!call) return;
    pending.delete(id);
    clearTimeout(call.timer);
    if (error) call.reject(new Error(error.message));
    else call.resolve(result);
  });
  connection.addEventListener('close', () => {
    for (const [id, call] of pending) {
      if (call.connection !== connection) continue;
      pending.delete(id);
      clearTimeout(call.timer);
      call.reject(new Error(['Browser disconnected during ' + call.method, ...nativeErrors].join('\n')));
    }
  });
  await once(connection, 'open');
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
  if (checkGroups) {
    await until(() => requests.includes('/icon/0'), 'seed an icon for the first tab');
  }
  for (let i = 1; i < tabCount; ++i) {
    const { targetId } = await command('Target.createTarget', { url: origin + '/tab/' + i });
    await command('Target.activateTarget', { targetId });
    await until(() => requests.includes('/script/' + i), 'visit seed tab ' + i);
  }
  if (checkGroups) {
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
  if (upgrade) {
    const target = await command('Target.createTarget', { url: 'chrome://settings/appearance' });
    const settings = await appearancePage(target.targetId);
    await settings.vertical(true);
    if (!(await settings.pref('vertical_tabs.on_right'))) await settings.flipSide(true);
    await command('Target.closeTarget', { targetId: target.targetId });
  }
  const lastURL = origin + '/tab/19';
  const targets = (await command('Target.getTargets')).targetInfos;
  await command('Target.activateTarget', { targetId: targets.find(t => t.url === lastURL).targetId });
  await stop();
}

async function checkRestore() {
  const previous = upgrade ? { version: (await command('Browser.getVersion')).product,
    extension: upgrade.id ? await installedStoreExtension(upgrade.id) : null } : null;
  await prepareSession();
  requests.length = 0;
  await start(true);
  await until(() => requests.includes('/script/19'), 'restore selected page');
  await delay(10000);
  const destinations = () => [...new Set(requests.filter(p => /^\/tab\/\d+$/.test(p)))];
  console.log('Restored document requests:', destinations().length, 'of', tabCount);
  assert.deepEqual(destinations(), ['/tab/19']);
  assert.deepEqual(requests.filter(p => /^\/(?:tab|script|icon)\/\d+$/.test(p) && !p.endsWith('/19')), []);
  if (checkGroups) {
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
  if (checkGroups) assert.ok(sharedCookieOnTabZero, 'Cookie shared across restored workspaces');
  if (upgrade) {
    const version = (await command('Browser.getVersion')).product;
    assert.ok(version.split('/').pop().localeCompare(previous.version.split('/').pop(), 'en', {numeric:true}) > 0);
    if (upgrade.id) assert.deepEqual(await installedStoreExtension(upgrade.id), previous.extension);
    const target = await command('Target.createTarget', { url: 'chrome://settings/appearance' });
    const settings = await appearancePage(target.targetId);
    assert.equal(await settings.pref('vertical_tabs.enabled'), true);
    assert.equal(await settings.pref('vertical_tabs.on_right'), true);
    console.log('PASS: upgrade', previous.version, '->', version, JSON.stringify(previous.extension));
  }
  console.log('PASS: only the displayed pages navigated and ran their scripts');
}

async function idleSample() {
  const processes = async () => (await command('SystemInfo.getProcessInfo')).processInfo;
  const deadline = Date.now() + 90000;
  let after, cpuPercent;
  do {
    const count = requests.length;
    await delay(8000);
    if (requests.length !== count) continue;
    const before = new Map((await processes()).map(p => [p.id, p.cpuTime]));
    const startTime = performance.now();
    await delay(3000);
    after = await processes();
    if (requests.length !== count) continue;
    const elapsedSeconds = (performance.now() - startTime) / 1000;
    const cpuSeconds = after.reduce((sum, p) => sum + Math.max(0, p.cpuTime - (before.get(p.id) ?? 0)), 0);
    cpuPercent = 100 * cpuSeconds / elapsedSeconds;
    break;
  } while (Date.now() < deadline);
  assert.ok(Number.isFinite(cpuPercent), 'Unable to sample an idle browser without requests to the fixture');
  const ids = after.map(p => Number(p.id)).filter(id => Number.isSafeInteger(id) && id > 0);
  assert.ok(ids.length);
  const { stdout } = await promisify(execFile)('powershell.exe', [
    '-NoProfile', '-Command',
    `(Get-Process -Id ${ids.join(',')} -ErrorAction SilentlyContinue | Measure-Object PrivateMemorySize64 -Sum).Sum`,
  ], { windowsHide: true });
  const privateBytes = Number(stdout.trim());
  assert.ok(privateBytes > 0);
  return { privateMiB: privateBytes / 2 ** 20, idleCpuPercentOfOneCore: cpuPercent };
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
  const ctrlClick = scenario === '--ctrl-click';
  for (const type of ['mousePressed', 'mouseReleased']) {
    await command('Input.dispatchMouseEvent', {
      type, button: ctrlClick ? 'left' : 'middle', modifiers: ctrlClick ? 2 : 0,
      buttons: type === 'mousePressed' ? (ctrlClick ? 1 : 4) : 0,
      x: x + width / 2, y: y + height / 2, clickCount: 1,
    }, sessionId);
  }
  let tab = await until(async () => (await pages()).find(t =>
    !initial.some(existing => existing.targetId === t.targetId)), 'background tab created');
  await delay(2000);
  assert.deepEqual(requests.filter(p => p.endsWith('/20')), [], 'Unselected background link contacted the site');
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
  console.log('PASS:', ctrlClick ? 'Ctrl+click' : 'middle-click', 'loaded the destination only on display');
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

async function installedStoreExtension(id) {
  const { targetId } = await command('Target.createTarget', { url: 'chrome://extensions/' });
  try {
    const { sessionId } = await command('Target.attachToTarget', { targetId, flatten: true });
    await until(async () => (await command('Runtime.evaluate', {
      expression: 'typeof globalThis.chrome?.developerPrivate?.getExtensionsInfo === "function"',
    }, sessionId)).result.value, 'extensions manager');
    const { result } = await command('Runtime.evaluate', {
      expression: `new Promise(resolve => chrome.developerPrivate.getExtensionsInfo({}, list => {
        const e = list.find(x => x.id === ${JSON.stringify(id)});
        resolve(e ? {id:e.id, name:e.name, version:e.version, state:e.state, location:e.location} : null);
      }))`, awaitPromise: true, returnByValue: true,
    }, sessionId);
    assert.equal(result.value?.location, 'FROM_STORE');
    assert.equal(result.value.state, 'ENABLED');
    return result.value;
  } finally {
    await command('Target.closeTarget', { targetId });
  }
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
  await until(() => requests.includes('/script/0') || requests.includes('/script/30'), 'foreground window restored');
  await delay(3000);
  const loaded = ['/tab/0', '/tab/30'].filter(path => requests.includes(path));
  assert.equal(loaded.length, 1, 'Exactly one restored window may navigate');
  const pages = await targets();
  const foreground = pages.find(t => t.url === origin + loaded[0]);
  const { sessionId } = await command('Target.attachToTarget', { targetId: foreground.targetId, flatten: true });
  const { result } = await command('Runtime.evaluate', {
    expression: 'document.visibilityState === "visible" && document.hasFocus()',
  }, sessionId);
  assert.equal(result.value, true, 'The loaded document must belong to the foreground window');
  const otherId = loaded[0] === '/tab/0' ? 30 : 0;
  const other = pages.find(t => t.url === origin + '/tab/' + otherId);
  assert.ok(other, 'Inactive window restored with its URL');
  assert.deepEqual(requests.filter(p => p.endsWith('/' + otherId)), [], 'Inactive window loaded before activation');
  await command('Target.activateTarget', { targetId: other.targetId });
  await until(() => requests.includes('/script/' + otherId), 'second window activated');
  assert.equal(requests.filter(p => p === '/tab/' + otherId).length, 1);
  console.log('PASS: the second restored window waited for activation');
}

async function checkMinimizedRestore() {
  const api = await testExtension();
  const secondUrl = origin + '/tab/30';
  const { targetId } = await command('Target.createTarget', { url: secondUrl, newWindow: true });
  await until(() => requests.includes('/script/30'), 'seed the second window');
  const { sessionId } = await command('Target.attachToTarget', { targetId, flatten: true });
  const token = 'history-' + Date.now();
  const saved = await command('Runtime.evaluate', {
    expression: `history.replaceState({proof:${JSON.stringify(token)}}, ''); history.state.proof`,
  }, sessionId);
  assert.equal(saved.result.value, token);
  const { windowId } = await command('Browser.getWindowForTarget', { targetId });
  await command('Browser.setWindowBounds', { windowId, bounds: { windowState: 'minimized' } });
  assert.equal((await command('Browser.getWindowBounds', { windowId })).bounds.windowState, 'minimized');
  const main = await api(`chrome.tabs.query({}).then(items => items.find(t => t.url === ${JSON.stringify(origin + '/tab/0')}))`);
  const first = (await command('Target.getTargets')).targetInfos.find(t => t.url === origin + '/tab/0');
  await command('Target.activateTarget', { targetId: first.targetId });
  await until(async () => (await api(`chrome.windows.get(${main.windowId})`)).focused, 'first window active before restart');
  assert.equal((await command('Browser.getWindowBounds', { windowId })).bounds.windowState, 'minimized');
  await stop();
  requests.length = 0;
  await start(true);
  const reopened = await testExtension();
  const findTab = `chrome.tabs.query({}).then(items => items.find(t => (t.url || t.pendingUrl) === ${JSON.stringify(secondUrl)}))`;
  const cold = await until(() => reopened(findTab), 'restored inactive tab');
  assert.deepEqual(requests.filter(p => p.endsWith('/30')), []);
  await reopened(`chrome.windows.remove(${cold.windowId})`);
  const savedId = await until(() => reopened(`chrome.sessions.getRecentlyClosed().then(items => {
    const item = items.find(x => x.window?.tabs.some(t => t.url === ${JSON.stringify(secondUrl)}) ||
      x.tab?.url === ${JSON.stringify(secondUrl)});
    return item?.window?.sessionId || item?.tab?.sessionId;
  })`), 'closed window stored in session history');
  assert.deepEqual(requests.filter(p => p.endsWith('/30')), []);
  await reopened(`chrome.sessions.restore(${JSON.stringify(savedId)}).then(() => true)`);
  const restored = await until(() => reopened(findTab), 'reopened window');
  await reopened(`chrome.windows.update(${restored.windowId}, {state:'normal'}).then(() =>
    chrome.windows.update(${restored.windowId}, {focused:true})).then(() => chrome.tabs.update(${restored.id}, {active:true}))`);
  await until(() => requests.includes('/script/30'), 'visit the restored document');
  const page = (await command('Target.getTargets')).targetInfos.find(t => t.url === secondUrl);
  const attached = await command('Target.attachToTarget', { targetId: page.targetId, flatten: true });
  const history = await command('Runtime.evaluate', { expression: 'history.state?.proof' }, attached.sessionId);
  assert.equal(history.result.value, token, 'Reopening the unvisited window retained committed history.state');
  assert.equal(requests.filter(p => p === '/tab/30').length, 1);
  console.log('PASS: minimized session closed before activation retained history and loaded only on visit');
}

async function checkCrashMove() {
  const api = await testExtension();
  const pendingUrl = origin + '/tab/71';
  for (const id of [66, 67]) {
    await command('Target.createTarget', { url: origin + '/tab/' + id });
    await until(() => requests.includes('/script/' + id), 'visit workspace anchor ' + id);
  }
  await testExtension();
  await api(`(async () => {
    const items = await chrome.tabs.query({});
    const anchors = [66, 67].map(id => items.find(t => t.url === ${JSON.stringify(origin + '/tab/')} + id));
    const groups = [];
    for (const [i, tab] of anchors.entries()) {
      const group = await chrome.tabs.group({tabIds:tab.id});
      await chrome.tabGroups.update(group, {title:['First', 'Second'][i]});
      groups.push(group);
    }
    const tab = await chrome.tabs.create({url:${JSON.stringify(pendingUrl)}, active:false});
    await chrome.tabs.group({groupId:groups[0], tabIds:tab.id});
    if (${scenario === '--crash-last-member'}) await chrome.tabs.ungroup(anchors[0].id);
  })()`);
  // A clean restart proves that the original membership is already durable.
  await stop();
  await start(true);
  const move = await testExtension();
  const findPending = `chrome.tabs.query({}).then(items => items.filter(
    t => t.url === ${JSON.stringify(pendingUrl)} || t.pendingUrl === ${JSON.stringify(pendingUrl)}))`;
  const before = await move(findPending);
  assert.equal(before.length, 1);
  assert.equal((await move(`chrome.tabGroups.get(${before[0].groupId})`)).title, 'First');
  const second = await move("chrome.tabGroups.query({title:'Second'}).then(groups => groups[0].id)");
  // Let the native session writer finish its first snapshot in this process.
  // The interruption under test is immediately after the move below.
  await delay(3500);
  await move(`chrome.tabs.group({groupId:${second}, tabIds:${before[0].id}})`);
  child.kill();
  await exited;
  child = undefined;
  await start(true);
  const recovered = await testExtension();
  await until(async () => (await recovered(findPending)).length, 'pending URL recovered after crash');
  const matches = await recovered(findPending);
  assert.equal(matches.length, 1, 'Interrupted move restored exactly one tab');
  const group = await recovered(`chrome.tabGroups.get(${matches[0].groupId})`);
  assert.ok(['First', 'Second'].includes(group.title));
  assert.deepEqual(requests.filter(p => p.endsWith('/71')), []);
  await recovered(`chrome.tabs.update(${matches[0].id}, {active:true})`);
  await until(() => requests.includes('/script/71'), 'activate the recovered tab');
  assert.equal(requests.filter(p => p === '/tab/71').length, 1);
  console.log('PASS: interrupted workspace move restored one pending tab in a valid workspace');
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
  // Chromanion opens with the tabs on the left. Visit the top bar, then return.
  assert.equal(await settings.pref('vertical_tabs.enabled'), true);
  assert.equal(await settings.pref('vertical_tabs.on_right'), false);
  await settings.vertical(false);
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
  // Measure the layout change independently of which window Windows restored
  // to the foreground. The new background page must be cold before the action.
  const cold = await command('Target.createTarget', { url: origin + '/tab/51', background: true, newWindow: false });
  await delay(500);
  assert.deepEqual(requests.filter(p => p.endsWith('/51')), [], 'The background page must start pending');
  const before = requests.filter(p => p.startsWith('/tab/'));
  await settings.flipSide(false);
  await settings.vertical(false);
  await delay(500);
  assert.deepEqual(requests.filter(p => p.startsWith('/tab/')), before, 'Settings woke a background page');
  await command('Target.activateTarget', { targetId: cold.targetId });
  await until(() => requests.includes('/script/51'), 'visit the pending page after the layout change');
  console.log('PASS: all three positions are reachable in Settings, survive restart and preserve pending pages');
}

async function checkResources() {
  const { targetId } = await command('Target.createTarget', { url: 'chrome://settings/ressources' });
  await command('Target.activateTarget', { targetId });
  const { sessionId } = await command('Target.attachToTarget', { targetId, flatten: true });
  const evaluate = async expression => {
    const { result, exceptionDetails } = await command('Runtime.evaluate',
      { expression, returnByValue: true, awaitPromise: true }, sessionId);
    assert.ok(!exceptionDetails, exceptionDetails?.exception?.description);
    return result.value;
  };
  await until(() => evaluate('document.readyState === "complete" && !!document.querySelector("settings-ui")'), 'settings');
  // Text of the whole settings app, shadow roots included.
  await evaluate(`globalThis.deepText = function deepText(root = document) {
    let text = '';
    for (const node of root.querySelectorAll('*')) {
      if (node.shadowRoot) text += ' ' + deepText(node.shadowRoot);
      if (node.childNodes) for (const child of node.childNodes) if (child.nodeType === 3) text += child.textContent;
    }
    return text;
  }; globalThis.deepFind = function deepFind(selector, root = document) {
    const match = root.querySelector(selector);
    if (match) return match;
    for (const node of root.querySelectorAll('*')) {
      if (node.shadowRoot) { const nested = deepFind(selector, node.shadowRoot); if (nested) return nested; }
    }
    return null;
  }; true`);
  await until(() => evaluate('!!deepFind("settings-ressources-page")?.shadowRoot'), 'resources page');
  // Live readouts arrive from the browser every two seconds.
  await until(async () => /\d/.test(await evaluate('deepFind("settings-ressources-page").shadowRoot.textContent')), 'resource readouts');
  await delay(3000);
  const text = await evaluate('deepText()');
  assert.ok(!/Chromium/.test(text), 'Settings must not mention Chromium');
  if (process.env.CHROMANION_QA_IMAGE_DIR) {
    const { writeFile } = await import('node:fs/promises');
    const { data } = await command('Page.captureScreenshot', { format: 'png' }, sessionId);
    await writeFile(join(process.env.CHROMANION_QA_IMAGE_DIR, 'ressources.png'), Buffer.from(data, 'base64'));
  }
  console.log('PASS: the Ressources page shows live usage and Settings never says Chromium');
}

async function checkLightweight() {
  async function open(url) {
    const { targetId } = await command('Target.createTarget', { url });
    await command('Target.activateTarget', { targetId });
    const { sessionId } = await command('Target.attachToTarget', { targetId, flatten: true });
    const evaluate = async expression => {
      const { result, exceptionDetails } = await command('Runtime.evaluate',
        { expression, returnByValue: true, awaitPromise: true }, sessionId);
      assert.ok(!exceptionDetails, exceptionDetails?.exception?.description);
      return result.value;
    };
    await until(() => evaluate(`location.href.startsWith(${JSON.stringify(url)}) && document.readyState === 'complete'`), url);
    return evaluate;
  }
  const settings = await open('chrome://settings/people');
  await settings(`globalThis.testControl = function findControl(selector, root = document) {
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
  const visible = selector => settings(`(() => {
    const element = testControl(${JSON.stringify(selector)});
    return !!element && element.getBoundingClientRect().height > 0;
  })()`);
  await until(() => visible('#importDataDialogTrigger'), 'import row in the people section');
  for (const selector of ['#profile-row', 'settings-sync-account-control', '#sync-setup', '#manage-google-account', '#edit-profile']) {
    assert.equal(await visible(selector), false, selector + ' must stay hidden');
  }
  const version = await open('chrome://version');
  const disabled = await version(`document.getElementById('command_line').textContent.split(/[ "]+/)
    .filter(argument => argument.startsWith('--disable-features=')).map(argument => argument.slice(19)).join(',')`);
  for (const feature of ['Glic', 'Compose', 'LensOverlay', 'AimEnabled', 'HistoryEmbeddings', 'ShoppingList', 'PriceInsights']) {
    assert.ok(disabled.split(',').includes(feature), feature + ' must be disabled');
  }
  console.log('PASS: no account or profile settings, and Google AI and shopping features are disabled');
}

try {
  if (upgrade?.seed) await cp(upgrade.seed, profile, { recursive: true });
  await start(false);
  if (['--background-link', '--ctrl-click', '--pending-restart'].includes(scenario)) await checkBackgroundLink();
  else if (scenario === '--extension') await checkExtension();
  else if (scenario === '--two-windows') await checkTwoWindows();
  else if (scenario === '--minimized-restore') await checkMinimizedRestore();
  else if (scenario === '--crash-move' || scenario === '--crash-last-member') await checkCrashMove();
  else if (scenario === '--appearance') await checkAppearance();
  else if (scenario === '--lightweight') await checkLightweight();
  else if (scenario === '--resources') await checkResources();
  else if (scenario === '--measure') await measure();
  else await checkRestore();
} catch (error) {
  if (process.env.CHROMANION_TEST_DIAGNOSTICS === '1' && socket?.readyState === WebSocket.OPEN) {
    console.error('Requests at failure:', JSON.stringify(requests));
    const { targetInfos } = await command('Target.getTargets');
    for (const target of targetInfos.filter(t => t.type === 'page')) {
      try {
        const { sessionId } = await command('Target.attachToTarget', { targetId: target.targetId, flatten: true });
        const history = await command('Page.getNavigationHistory', {}, sessionId);
        const document = await command('Runtime.evaluate', {
          expression: '({url:location.href,visibility:document.visibilityState,focus:document.hasFocus()})', returnByValue: true,
        }, sessionId);
        console.error('Test tab at failure:', JSON.stringify({ url: target.url, history, document: document.result.value }));
      } catch (diagnosticError) {
        console.error('Test tab:', target.url, diagnosticError.message);
      }
    }
  }
  throw error;
} finally {
  try {
    await stop();
  } finally {
    server.closeAllConnections();
    await new Promise(resolve => server.close(resolve));
    await rm(profile, { recursive: true, force: true, maxRetries: 4, retryDelay: 200 });
  }
}
