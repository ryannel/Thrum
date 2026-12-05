// Drive the actual SDK browser page through Chrome and retain only its submitted frames.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import path from 'node:path';
import { crc32, deflateSync } from 'node:zlib';

const [url, output, game, profile, source, sheet, edited, repin] = process.argv.slice(2);
const chrome = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const log = await fs.open(path.join(output, 'chrome.log'), 'a');
const child = spawn(chrome, [
  `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--headless=new',
  '--no-first-run', '--no-default-browser-check', '--disable-background-networking',
  '--window-size=640,425', 'about:blank',
], { stdio: ['ignore', log.fd, log.fd] });
await log.close();

async function waitFor(run, what, limit = 20000) {
  const end = performance.now() + limit;
  while (performance.now() < end) {
    const result = await run();
    if (result) return result;
    await pause(20);
  }
  throw new Error(`timed out waiting for ${what}`);
}

function client(socket) {
  let next = 0;
  const pending = new Map();
  socket.addEventListener('message', (event) => {
    const message = JSON.parse(event.data);
    const call = pending.get(message.id);
    if (!call) return;
    clearTimeout(call.timer);
    pending.delete(message.id);
    if (message.error) call.reject(new Error(message.error.message));
    else call.resolve(message.result);
  });
  return (method, params = {}, sessionId) => new Promise((resolve, reject) => {
    const id = ++next;
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error(`${method} timed out`));
    }, 30000);
    pending.set(id, { resolve, reject, timer });
    socket.send(JSON.stringify({ id, method, params, sessionId }));
  });
}

function png(width, height, pixels) {
  const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  const head = Buffer.alloc(13);
  head.writeUInt32BE(width);
  head.writeUInt32BE(height, 4);
  head[8] = 8;
  head[9] = 6;
  const row = width * 4;
  const filtered = Buffer.alloc((row + 1) * height);
  for (let y = 0; y < height; y += 1) {
    pixels.copy(filtered, y * (row + 1) + 1, y * row, (y + 1) * row);
  }
  const chunk = (name, bytes) => {
    const header = Buffer.alloc(8);
    header.writeUInt32BE(bytes.length);
    header.write(name, 4, 4, 'ascii');
    const checksum = Buffer.alloc(4);
    checksum.writeUInt32BE(crc32(Buffer.concat([header.subarray(4), bytes])));
    return Buffer.concat([header, bytes, checksum]);
  };
  return Buffer.concat([signature, chunk('IHDR', head), chunk('IDAT', deflateSync(filtered)), chunk('IEND', Buffer.alloc(0))]);
}

let socket;
let status = 0;
try {
  const endpoint = await waitFor(async () => {
    if (child.exitCode !== null) throw new Error('Chrome exited');
    return fs.readFile(path.join(profile, 'DevToolsActivePort'), 'utf8').catch((error) => {
      if (error.code !== 'ENOENT') throw error;
    });
  }, 'DevTools');
  const [port, address] = endpoint.trim().split('\n');
  socket = new WebSocket(`ws://127.0.0.1:${port}${address}`);
  await new Promise((resolve, reject) => {
    socket.addEventListener('open', resolve, { once: true });
    socket.addEventListener('error', reject, { once: true });
  });
  const call = client(socket);
  const version = await call('Browser.getVersion');
  const gpu = await call('SystemInfo.getInfo');
  await fs.writeFile(path.join(output, 'browser-gpu.json'), JSON.stringify({ version, gpu }, null, 2));
  assert.match(JSON.stringify(gpu.gpu.devices), /Apple M3 Max/);
  assert.equal(gpu.gpu.featureStatus.webgpu, 'enabled');
  const { targetId } = await call('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await call('Target.attachToTarget', { targetId, flatten: true });
  const run = (method, params = {}) => call(method, params, sessionId);
  const evaluate = async (expression) => {
    const result = await run('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails));
    return result.result.value;
  };
  await run('Page.enable');
  await run('Page.bringToFront');
  await run('Page.addScriptToEvaluateOnNewDocument', { source: `
    window.thrumManual = true;
    window.thrumGameStarts = 0;
    let api;
    Object.defineProperty(window, 'thrum', {
      get: () => api,
      set: (value) => { ++window.thrumGameStarts; api = value; },
    });
  ` });
  await run('Emulation.setDeviceMetricsOverride', { width: 640, height: 360, deviceScaleFactor: 1, mobile: false });
  await run('Page.navigate', { url });
  async function ready(previous = null) {
    await waitFor(async () => {
      const state = await evaluate(`({
        ready: !!window.thrum,
        error: document.querySelector("#error")?.textContent,
        origin: performance.timeOrigin
      })`);
      if (state.error) throw new Error(state.error);
      return state.ready && state.origin !== previous;
    }, 'rebuilt Chrome game', 300000);
    await evaluate('window.thrumManualTime = 0; window.thrum.visible(true, 0);');
    const origin = await evaluate('performance.timeOrigin');
    return { origin, sample: 0 };
  }

  let tab = await ready();
  let capturing = false;
  let nextRecord = 0;
  const witnesses = [];
  const key = async (code, down) => {
    await run('Input.dispatchKeyEvent', {
      type: down ? 'rawKeyDown' : 'keyUp', code, key: code.at(-1).toLowerCase(),
    });
  };

  async function step(count, retainLast = false) {
    for (let i = 0; i < count; ++i) {
      const time = ++tab.sample * 1000 / 60;
      await waitFor(() => evaluate(`window.thrumManualTime = ${time}; window.thrum.frame(${time})`), 'fixed Chrome submission');
      if (capturing && (!retainLast || i + 1 < count)) {
        await waitFor(() => evaluate('!!window.thrum.poll()'), 'discarded Chrome readback');
      }
    }
  }

  async function picture(label) {
    if (!capturing) {
      await evaluate('window.thrum.capture()');
      capturing = true;
    }
    await step(1, true);
    const raw = await waitFor(() => evaluate(`(() => {
      const picture = window.thrum.poll();
      if (!picture) return null;
      const { pixels, ...meta } = picture;
      let bytes = '';
      for (let at = 0; at < pixels.length; at += 8192) {
        bytes += String.fromCharCode(...pixels.subarray(at, at + 8192));
      }
      return { meta, bytes: btoa(bytes), world: JSON.parse(window.thrum.witness()) };
    })()`), 'T2 image');
    const rgba = Buffer.from(raw.bytes, 'base64');
    assert.equal(raw.meta.tick, raw.world.commit_tick);
    const file = String(nextRecord++).padStart(3, '0') + '-' + label + '.png';
    await fs.writeFile(path.join(output, file), png(raw.meta.width, raw.meta.height, rgba));
    let magenta = 0;
    let cyan = 0;
    for (let at = 0; at < rgba.length; at += 4) {
      if (rgba[at] > 165 && rgba[at + 1] < 95 && rgba[at + 2] > 165) magenta++;
      if (rgba[at] < 115 && rgba[at + 1] > 170 && rgba[at + 2] > 130) cyan++;
    }
    const result = {
      ...raw.meta, world: raw.world, file, magenta, cyan, origin: tab.origin,
      game_starts: await evaluate('window.thrumGameStarts'),
      mode: 'fixed', sample: tab.sample, sample_ms: tab.sample * 1000 / 60,
      rgba_sha256: createHash('sha256').update(rgba).digest('hex'),
    };
    witnesses.push(result);
    await fs.writeFile(path.join(output, 'frames.json'), JSON.stringify(witnesses, null, 2));
    assert.equal(result.game_starts, 1, 'one game initializes per navigation');
    return result;
  }

  const replace = async (file, contents) => {
    await fs.writeFile(file + '.saving', contents);
    await fs.rename(file + '.saving', file);
  };

  const change = async (before, after) => {
    const rules = await fs.readFile(source, 'utf8');
    assert.ok(rules.includes(before));
    await replace(source, rules.replace(before, after));
  };

  await step(3);
  const started = await picture('started');
  assert.equal(await evaluate('location.origin + "/"'), url);
  if (game === 'publish-2d') {
    assert.ok(started.cyan > 10, 'the cooked ship is visible');
    await key('KeyD', true);
    await step(8);
    await key('KeyD', false);
    const driven = await picture('steered');
    assert.ok(driven.world.pose[0] > started.world.pose[0] + 0.1);
    assert.ok(driven.tick > started.tick && driven.cyan > 10);
  } else if (game === '2d') {
    await key('KeyD', true);
    await step(6);
    await key('KeyD', false);
    const driven = await picture('steered');
    assert.ok(driven.world.pose[0] > started.world.pose[0] + 0.1);
    assert.equal(driven.magenta, 0);
    const oldAssets = await evaluate('window.thrumAssetGeneration');
    assert.ok(oldAssets);
    const originalSheet = await fs.readFile(sheet);
    await replace(sheet, await fs.readFile(edited));
    await waitFor(() => evaluate(`window.thrumAssetGeneration !== ${JSON.stringify(oldAssets)}`),
      'fetched cooked publication without advancing time');
    await step(8);
    const hot = await picture('recooked');
    assert.ok(hot.magenta > 10);
    assert.equal(hot.origin, started.origin);
    assert.ok(hot.tick > driven.tick);
    await change('SHIP_START_Y: i32 = -6', 'SHIP_START_Y: i32 = -3');
    tab = await ready(tab.origin);
    capturing = false;
    await step(4);
    const restarted = await picture('reloaded');
    assert.equal(restarted.world.scene, started.world.scene);
    assert.equal(restarted.world.pose[1], -3);
    const fixture = JSON.parse(await fs.readFile(repin, 'utf8'));
    const fingerprint = () => Promise.all(fixture.fingerprint.map(async (file) => [
      (await fs.stat(file, { bigint: true })).mtimeNs,
      createHash('sha256').update(await fs.readFile(file)).digest('hex'),
    ]));
    const unchanged = await fingerprint();
    const generation = async () => (await fetch(url + 'generation')).text();
    const previous = await generation();
    const toolLog = path.join(output, 'tool.log');
    const assetOrigin = await evaluate('window.thrumStore');
    const storeHead = () => fs.readFile(path.join(fixture.store, 'HEAD'));
    const servedHead = async () => {
      const response = await fetch(assetOrigin + '/head', {headers: {Origin: new URL(url).origin}});
      assert.equal(response.status, 200);
      return Buffer.from(await response.arrayBuffer());
    };
    const currentAssets = () => evaluate('window.thrumAssetGeneration');
    const beforeHead = await storeHead();
    const beforeAssets = await currentAssets();
    const headHash = (bytes) => createHash('sha256').update(bytes).digest('hex');
    assert.ok(beforeAssets);
    assert.deepEqual(await servedHead(), beforeHead);
    const refused = {};
    for (const lock of ['stale', 'resolved']) {
      const offset = (await fs.readFile(toolLog, 'utf8')).length;
      const pins = lock === 'stale' ? fixture.files.slice(0, -1) : fixture.files.slice(-1);
      for (const file of pins) await replace(file.path, file.alternate);
      if (lock === 'stale') await change('SHIP_START_Y: i32 = -3', 'SHIP_START_Y: i32 = -2');
      await waitFor(async () => {
        const log = (await fs.readFile(toolLog, 'utf8')).slice(offset);
        return log.includes(fixture.message) && log.includes(fixture.repair);
      }, 'live SDK refusal (' + lock + ')', 120000);
      await replace(sheet, originalSheet);
      // Allow multiple reconciliation cycles before inspecting the same page.
      await new Promise(resolve => setTimeout(resolve, 1500));
      const retained = await picture('live-repin-' + lock + '-refused');
      await key('KeyD', true);
      await step(8);
      await key('KeyD', false);
      const moved = await picture('live-repin-' + lock + '-steers');
      assert.ok(moved.world.pose[0] > retained.world.pose[0] + 0.1);
      assert.ok(retained.magenta > 10 && moved.magenta > 10);
      assert.equal(moved.world.pose[1], -3);
      assert.equal(await evaluate('performance.timeOrigin'), restarted.origin);
      assert.equal(await generation(), previous);
      assert.deepEqual(await fingerprint(), unchanged);
      assert.deepEqual(await storeHead(), beforeHead);
      assert.deepEqual(await servedHead(), beforeHead);
      assert.equal(await currentAssets(), beforeAssets);
      refused[lock] = {head: headHash(beforeHead), assets: beforeAssets,
        edition: previous, retained, moved};
    }
    for (const file of fixture.files) await replace(file.path, file.original);
    await change('SHIP_START_Y: i32 = -2', 'SHIP_START_Y: i32 = -4');
    tab = await ready(tab.origin);
    capturing = false;
    await waitFor(async () => Number(await currentAssets()) > Number(beforeAssets), 'recovered asset generation');
    await step(8);
    const restored = await picture('live-repin-restored');
    assert.equal(restored.world.scene, restarted.world.scene);
    assert.ok(restored.cyan > 10 && restored.magenta === 0);
    assert.equal(restored.world.pose[1], -4);
    assert.equal(Number(await generation()), Number(previous) + 1);
    const afterHead = await storeHead();
    assert.notDeepEqual(afterHead, beforeHead);
    assert.deepEqual(await servedHead(), afterHead);
    await fs.writeFile(path.join(output, 'live-repin.json'), JSON.stringify({
      before: restarted, beforeHead: headHash(beforeHead), beforeAssets, refused, restored,
      restoredHead: headHash(afterHead), restoredAssets: await currentAssets(),
    }, null, 2));
  } else if (game === 'first-sheet') {
    assert.equal(started.cyan, 0);
    assert.equal(await evaluate('window.thrumStore'), null);
    await key('KeyD', true);
    await step(6);
    await key('KeyD', false);
    const steered = await picture('sheetless-steering');
    assert.ok(steered.world.pose[0] > started.world.pose[0] + 0.1);
    const dir = path.join(path.dirname(source), '..', 'assets');
    await fs.mkdir(dir, { recursive: true });
    await fs.rename(sheet, path.join(dir, 'ship'));
    await replace(source, await fs.readFile(edited));
    tab = await ready(tab.origin);
    capturing = false;
    await step(6);
    const published = await picture('first-sheet');
    assert.ok(published.cyan > 10);
    assert.equal(published.world.scene_type, started.world.scene_type);
    assert.ok(await evaluate('window.thrumAssetGeneration'));
    assert.equal(await evaluate('location.origin + "/"'), url);
  } else {
    assert.equal(started.world.scene_references[0], 'rooftops');
    assert.match(started.world.scene_type, /::rules::Level$/);
    await key('KeyF', true);
    await step(6);
    await key('KeyF', false);
    await step(3);
    const before = await picture('before-restart');
    assert.match(before.world.scene_type, /::bonus::Level$/);
    assert.match(before.world.restart_proof.value, /upgrade: Heal/);
    await change('RESTART_SPEED: i32 = 6', 'RESTART_SPEED: i32 = 9');
    tab = await ready(tab.origin);
    capturing = false;
    await step(4);
    const after = await picture('after-restart');
    assert.equal(after.world.scene_type, before.world.scene_type);
    const old = before.world.restart_proof;
    const updated = after.world.restart_proof;
    assert.equal(updated.value, old.value);
    assert.match(updated.value, /course: Id.*prefab: Prefab\("return coin"\).*former_entity.*former_piece.*former_bot/);
    assert.deepEqual(after.world.scene_references, ['rooftops']);
    assert.equal(after.world.pose[1], 3);
    assert.deepEqual(updated.seated[0], old.seated[0]);
    assert.equal(updated.seated[0].status, 'Here');
    assert.equal(updated.seated[1].status, 'Bot');
    assert.equal(updated.alive.length, 1);
    assert.equal(updated.pieces.length, 1);
    await change('    Heal,', '    Inserted,\n    Heal,');
    tab = await ready(tab.origin);
    capturing = false;
    await step(4);
    const fallback = await picture('fallback-after-schema-change');
    assert.equal(fallback.world.scene_type, started.world.scene_type);
    const warnings = async () => (await fs.readFile(path.join(output, 'tool.log'), 'utf8'))
      .split('\n').filter(line => line.startsWith('T0311:'));
    await waitFor(async () => (await warnings()).length > 0, 'restart fallback warning');
    assert.deepEqual((await warnings()).map(line =>
      /::bonus::Level: its fields changed; started in Level instead$/.test(line)), [true]);
  }
  await call('Browser.close').catch(() => {});
} catch (error) {
  console.error(error);
  status = 1;
} finally {
  socket?.close();
  if (child.exitCode === null) {
    child.kill('SIGTERM');
    await new Promise(resolve => child.once('exit', resolve));
  }
}
process.exitCode = status;
