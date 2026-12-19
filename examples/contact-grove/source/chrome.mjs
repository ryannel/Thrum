// Drive the contact grove page on hardware Chrome: fixed stills at named route times and Sun
// sweeps, a realtime walk under the sweeping Sun, a capture-off cost walk, or a profiler pass that
// counts timestamp work with the profiler off and then on. Every frame records the game's
// ambient occlusion observation (BrowserScene::ambient_occlusion_info).
import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { once } from 'node:events';
import fs from 'node:fs/promises';
import { createServer } from 'node:http';
import path from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { captureReceiver } from '../../../scripts/browser_capture_receiver.mjs';

const walkMs = 12_000;
const captureIntervalMs = 32;
// Route time and Sun sweep of each still; src/proof.rs uses the same ones.
const stills = [['dawn', 1, 0.04], ['shade', 6, 0.45], ['sunlit', 11, 0.95]];
const profilerFrames = 120;
function captureLimits(mode, frameBytes) {
  const record_limit = mode === 'realtime'
    ? Math.ceil(walkMs / captureIntervalMs) + 1
    : mode === 'fixed' ? stills.length : 0;
  const gzipBound = frameBytes + Math.floor(frameBytes / 8) + Math.floor(frameBytes / 64) + 64;
  return {record_limit, output_allowance: record_limit * gzipBound};
}

const [url, folder, profile, mode, ...queries] = process.argv.slice(2);
assert(url && folder && profile && queries.length && ['fixed','realtime','cost','profiler'].includes(mode),
  'chrome.mjs URL OUTPUT PROFILE fixed|realtime|cost|profiler ao=off|screen|traced&surface=plain|occlusion|albedo ...');
const [width, height] = [1280, 720];
const bytes = width * height * 4;
await fs.mkdir(folder, {recursive: true});
const log = await fs.open(path.join(folder, 'chrome.log'), 'w');
const chrome = spawn('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', [
  '--headless=new', '--no-first-run', '--no-default-browser-check', '--disable-background-timer-throttling',
  '--remote-debugging-port=0', `--user-data-dir=${profile}`, 'about:blank',
], {stdio: ['ignore', log.fd, log.fd]});
const exited = once(chrome, 'exit');
await log.close();

async function until(read, description, ms = 45000) {
  const end = performance.now() + ms;
  while (performance.now() < end) {
    const value = await read();
    if (value) return value;
    await sleep(12);
  }
  throw Error(`Timed out waiting for ${description}`);
}

function client(ws) {
  let seq = 0;
  const pending = new Map();
  ws.onmessage = ({data}) => {
    const event = JSON.parse(data);
    const call = pending.get(event.id);
    if (!call) return;
    clearTimeout(call.timer);
    pending.delete(event.id);
    if (event.error) call.reject(Error(event.error.message));
    else call.resolve(event.result);
  };
  return (method, params = {}, sessionId) => new Promise((resolve, reject) => {
    const id = ++seq;
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(Error(`${method} timed out`));
    }, 35000);
    pending.set(id, {resolve, reject, timer});
    ws.send(JSON.stringify({id, method, params, sessionId}));
  });
}

// Observe the device, its errors and every timestamp command without modifying any GPU command.
const observe = `(() => {
  globalThis.grove = {raf: requestAnimationFrame.bind(globalThis), errors: [],
    timestamps: {query_sets: 0, pass_writes: 0, resolves: 0}};
  requestAnimationFrame = () => -1;
  document.addEventListener('DOMContentLoaded', () => {
    const canvas = document.querySelector('canvas');
    canvas.width = ${width}; canvas.height = ${height};
  });
  const request = GPUAdapter.prototype.requestDevice;
  GPUAdapter.prototype.requestDevice = async function (...args) {
    const device = await request.apply(this, args);
    grove.adapter = {fallback: this.info.isFallbackAdapter, vendor: this.info.vendor,
      architecture: this.info.architecture, features: [...this.features].sort()};
    grove.queue = device.queue;
    device.addEventListener('uncapturederror', e => grove.errors.push(e.error.message));
    return device;
  };
  const querySet = GPUDevice.prototype.createQuerySet;
  GPUDevice.prototype.createQuerySet = function (desc) {
    if (desc.type === 'timestamp') grove.timestamps.query_sets++;
    return querySet.call(this, desc);
  };
  for (const name of ['beginRenderPass', 'beginComputePass']) {
    const begin = GPUCommandEncoder.prototype[name];
    GPUCommandEncoder.prototype[name] = function (desc) {
      if (desc?.timestampWrites) grove.timestamps.pass_writes++;
      return begin.call(this, desc);
    };
  }
  const resolve = GPUCommandEncoder.prototype.resolveQuerySet;
  GPUCommandEncoder.prototype.resolveQuerySet = function (...args) {
    grove.timestamps.resolves++;
    return resolve.apply(this, args);
  };
  const setPipeline = GPUComputePassEncoder.prototype.setPipeline;
  grove.reconstructionPasses = 0;
  GPUComputePassEncoder.prototype.setPipeline = function (pipeline) {
    if (pipeline.label === 'portable TAAU') grove.reconstructionPasses++;
    return setPipeline.call(this, pipeline);
  };
  const submit = GPUQueue.prototype.submit;
  grove.submits = 0;
  GPUQueue.prototype.submit = function (buffers) {
    grove.submits++;
    return submit.call(this, buffers);
  };
})();`;

function submitNumber() {
  return Number(/submission=(\d+)/.exec(game.frame_info())[1]);
}

// The game's ambient occlusion observation as of the latest submitted frame.
function groveFrame() {
  return {submission: submitNumber(), ambient_occlusion: JSON.parse(game.ambient_occlusion_info())};
}

async function fixed(put, stills) {
  let now = performance.now();
  const step = async () => {
    const before = submitNumber();
    for (let attempt = 0; attempt < 300; ++attempt) {
      if (game.frame_ready()) game.frame(now += 1000 / 60);
      await grove.queue.onSubmittedWorkDone();
      if (submitNumber() > before) return;
      await new Promise(resolve => setTimeout(resolve, 5));
    }
    throw Error('fixed frame did not submit');
  };
  const frames = [];
  for (const [i, [name, route, sweep]] of stills.entries()) {
    game.edit_control('camera.route', route);
    game.edit_control('sun.sweep', sweep);
    game.mark_capture_camera_cut();
    for (let n = 0; n < 24; n++) await step();
    game.begin_capture();
    await step();
    frames.push({name, route, sweep, ...groveFrame()});
    for (let n = 0; n < 300; ++n) {
      game.frame_ready();
      const image = game.capture();
      if (image) { await put(image, i, route, name); break; }
      if (n === 299) throw Error('fixed image did not arrive');
      await new Promise(resolve => setTimeout(resolve, 5));
    }
    if (game.capture_omissions()) throw Error('fixed capture omitted a submission');
    game.end_capture();
  }
  return frames;
}

async function walk(put, readback, durationMs, intervalMs) {
  game.edit_control('camera.route', 0);
  game.edit_control('sun.sweep', 0);
  game.mark_capture_camera_cut();
  for (let n = 0; n < 24; n++) {
    await new Promise(grove.raf);
    if (game.frame_ready()) game.frame(performance.now());
  }
  await grove.queue.onSubmittedWorkDone();
  const times = [];
  const frames = [];
  const exports = new Set();
  const routeTime = new Map();
  let uploadFailure;
  let exported = 0, skipped = 0;
  const origin = await new Promise(grove.raf);
  let next = 0;
  const before = submitNumber();
  if (readback) game.begin_capture();
  function drain() {
    if (!readback) return;
    if (uploadFailure) throw uploadFailure;
    game.frame_ready();
    for (let image; (image = game.capture());) {
      const serial = Number(/submission=(\d+)/.exec(image.frame)[1]);
      if (!routeTime.has(serial)) throw Error('captured a frame outside the walk');
      const delivery = put(image, exported++, routeTime.get(serial));
      exports.add(delivery);
      delivery.then(() => exports.delete(delivery), error => {
        exports.delete(delivery);
        uploadFailure ??= error;
      });
    }
    if (game.capture_omissions()) throw Error('walk omitted a submitted image');
  }
  for (;;) {
    const stamp = await new Promise(grove.raf);
    const elapsed = stamp - origin;
    if (elapsed < next) { drain(); continue; }
    next = elapsed + (readback ? intervalMs : 0);
    if (exports.size >= 7 || !game.frame_ready()) { skipped++; drain(); continue; }
    const route = Math.min(durationMs, Math.round(elapsed)) / 1000;
    game.edit_control('camera.route', route, stamp);
    game.edit_control('sun.sweep', route * 1000 / durationMs, stamp);
    const prior = submitNumber();
    const start = performance.now();
    game.frame(stamp);
    const cpu = performance.now() - start;
    const serial = submitNumber();
    if (serial > prior) {
      routeTime.set(serial, elapsed / 1000);
      frames.push({route, ...groveFrame()});
      if (!readback) {
        await grove.queue.onSubmittedWorkDone();
        times.push({seconds: elapsed / 1000, cpu_ms: cpu, queue_complete_ms: performance.now() - start, serial});
      }
    } else skipped++;
    drain();
    if (elapsed >= durationMs) break;
  }
  const expected = submitNumber() - before;
  if (readback) {
    await grove.queue.onSubmittedWorkDone();
    for (let attempt = 0; exported < expected && attempt < 120; attempt++) {
      drain();
      await new Promise(grove.raf);
    }
    if (exported !== expected) throw Error(`exported ${exported}/${expected} submitted frames`);
    await Promise.all(exports);
    if (uploadFailure) throw uploadFailure;
    game.end_capture();
  }
  if (expected < 60) throw Error(`only ${expected} walk submissions`);
  return {expected, exported, times, skipped, frames};
}

// Run frames with the profiler off and then on, counting timestamp commands in each phase and
// reading the profiler rows and the ambient occlusion observation at each phase's end.
async function profiler(frames) {
  const phase = async enabled => {
    game.edit_control('profiler.enabled', enabled);
    // Let a toggle settle before counting: the first frames may still carry the previous state.
    for (let n = 0; n < 8; n++) {
      const stamp = await new Promise(grove.raf);
      if (game.frame_ready()) game.frame(stamp);
    }
    await grove.queue.onSubmittedWorkDone();
    const before = {...grove.timestamps};
    const first = submitNumber();
    for (let n = 0; n < frames; n++) {
      const stamp = await new Promise(grove.raf);
      if (game.frame_ready()) game.frame(stamp);
    }
    await grove.queue.onSubmittedWorkDone();
    for (let n = 0; n < 8; n++) {
      const stamp = await new Promise(grove.raf);
      game.frame_ready();
    }
    const after = {...grove.timestamps};
    const delta = Object.fromEntries(Object.keys(after).map(k => [k, after[k] - before[k]]));
    const controls = JSON.parse(game.controls_json());
    return {enabled, submissions: submitNumber() - first, timestamp_commands: delta,
      ambient_occlusion: JSON.parse(game.ambient_occlusion_info()), controls};
  };
  return [await phase(false), await phase(true), await phase(false)];
}

let socket, call, server;
try {
  const endpoint = await until(async () => {
    if (chrome.exitCode !== null) throw Error('Chrome exited');
    return fs.readFile(path.join(profile, 'DevToolsActivePort'), 'utf8').catch(error => {
      if (error.code !== 'ENOENT') throw error;
    });
  }, 'Chrome debugging endpoint');
  const [port, address] = endpoint.trim().split('\n');
  socket = new WebSocket(`ws://127.0.0.1:${port}${address}`);
  await once(socket, 'open');
  call = client(socket);
  const browser = await call('Browser.getVersion');
  const {gpu} = await call('SystemInfo.getInfo');
  assert.match(JSON.stringify(gpu.devices), /Apple M3 Max/);
  assert.doesNotMatch(JSON.stringify(gpu.devices), /swiftshader|software/i);
  assert.equal(gpu.featureStatus.webgpu, 'enabled');
  const {targetId} = await call('Target.createTarget', {url: 'about:blank'});
  const {sessionId} = await call('Target.attachToTarget', {targetId, flatten: true});
  const send = (method, params = {}) => call(method, params, sessionId);
  const evaluate = async expression => {
    const r = await send('Runtime.evaluate', {expression, awaitPromise: true, returnByValue: true});
    if (r.exceptionDetails) throw Error(r.result.description ?? JSON.stringify(r.exceptionDetails));
    return r.result.value;
  };
  await send('Page.enable');
  await send('Page.bringToFront');
  await send('Page.addScriptToEvaluateOnNewDocument', {source: observe});
  await send('Emulation.setDeviceMetricsOverride', {width: 1280, height: 900, deviceScaleFactor: 1, mobile: false});
  const viewWasm = await (await fetch(new URL('scene_bg.wasm', url))).arrayBuffer();
  const wasm = createHash('sha256').update(Buffer.from(viewWasm)).digest('hex');
  const commit = execFileSync('git', ['rev-parse', 'HEAD'], {encoding: 'utf8'}).trim();

  for (const query of queries) {
    const out = path.join(folder, query.replaceAll(/[^a-z0-9._-]/gi, '_'));
    await fs.mkdir(path.join(out, 'frames'), {recursive: true});
    const manifest = {mode, query, commit, browser, gpu, wasm, extent: [width,height], records: [],
      ...captureLimits(mode, bytes), export_slots: 8, export_peak: 0};
    let failed;
    const capture = captureReceiver(out, bytes, manifest, error => {failed = error;});
    server = createServer((request, response) => {
      response.setHeader('Access-Control-Allow-Origin', new URL(url).origin);
      response.setHeader('Access-Control-Allow-Headers', 'x-frame, content-type');
      response.setHeader('Access-Control-Allow-Methods', 'POST');
      if (request.method === 'OPTIONS') { response.writeHead(204).end(); return; }
      if (!capture.receive(request, response)) response.writeHead(404).end();
    });
    server.listen(0, '127.0.0.1');
    await once(server, 'listening');
    const search = `?${query}&mode=${mode}`;
    await send('Page.navigate', {url: url + search});
    await until(async () => {
      const state = await evaluate(`location.search===${JSON.stringify(search)} && ({
        game: !!window.game, status: document.querySelector('#status')?.textContent,
        problem: document.querySelector('#problems')?.textContent})`);
      if (state.problem || state.status?.startsWith('Scene could not start'))
        throw Error(state.problem || state.status);
      return state.game;
    }, 'ordinary sky-kit page');
    await evaluate('game.set_visible(true, performance.now())');
    manifest.status = await until(async () => {
      const status = await evaluate('game.frame(performance.now()); game.report()');
      if (/failed|refused/i.test(status)) throw Error(status);
      return /generation .* drawn/i.test(status) && status;
    }, 'drawn publication');
    const captureUrl = `http://127.0.0.1:${server.address().port}/capture?ordinal=`;
    await evaluate(`globalThis.submitNumber = ${submitNumber.toString()};
      globalThis.putGrove = async (value, ordinal, seconds, name) => {
        if (!value.identity.includes('presented=true')) throw Error('not a submitted canvas frame');
        const {identity, frame, rgba} = value;
        const response = await fetch(${JSON.stringify(captureUrl)} + ordinal, {
          method: 'POST', headers: {'x-frame': JSON.stringify({identity, frame, seconds, name})}, body: rgba});
        if (!response.ok) throw Error(await response.text());
      };`);
    await evaluate(`globalThis.groveFrame = ${groveFrame.toString()};`);
    manifest.prepared = await evaluate('JSON.parse(game.ambient_occlusion_info())');
    if (mode === 'fixed') manifest.frames = await evaluate(
      `(${fixed.toString()})(putGrove, ${JSON.stringify(stills)})`);
    else if (mode === 'profiler') manifest.profiler = await evaluate(
      `(${profiler.toString()})(${profilerFrames})`);
    else manifest.walk = await evaluate(
      `(${walk.toString()})(putGrove, ${mode === 'realtime'}, ${walkMs}, ${captureIntervalMs})`);
    await Promise.all(capture.pending);
    if (failed) throw failed;
    manifest.observed = await evaluate(`({adapter: grove.adapter, errors: grove.errors, submissions: grove.submits,
      reconstructionPasses: grove.reconstructionPasses, timestamps: grove.timestamps})`);
    manifest.ambient_occlusion = await evaluate('JSON.parse(game.ambient_occlusion_info())');
    assert.equal(manifest.observed.adapter.fallback, false);
    assert.deepEqual(manifest.observed.errors, []);
    if (mode === 'fixed') assert.equal(manifest.records.length, stills.length);
    if (mode === 'realtime') {
      assert.equal(manifest.records.filter(Boolean).length, manifest.walk.expected);
      manifest.walk.reconstructed = manifest.records.filter(row => Number(/history_previous=(\d+)/.exec(row.frame)[1]) > 0).length;
      assert(manifest.walk.reconstructed + 2 >= manifest.walk.expected, 'walk kept no submitted predecessor');
      assert(manifest.observed.reconstructionPasses >= manifest.walk.expected, 'walk skipped portable TAAU');
    }
    await fs.writeFile(path.join(out, 'receipt.json'), JSON.stringify(manifest, null, 2) + '\n');
    server.close();
    server = undefined;
  }
} finally {
  server?.closeAllConnections();
  server?.close();
  if (socket?.readyState === WebSocket.OPEN) await call('Browser.close').catch(() => {});
  if (!await Promise.race([exited.then(() => true), sleep(2500, false)])) {
    chrome.kill('SIGTERM');
    await exited;
  }
  socket?.close();
}
