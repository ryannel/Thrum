// Drive the cooked basin page at fixed route times or real RAF opportunities on hardware Chrome,
// recording the cooked main-view counts of every submitted frame.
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
const stills = [['basin', 0], ['turned', 1], ['edge', 7]];
const sun = [9, 165];
function captureLimits(mode, frameBytes) {
  // At most one submission per capture interval before the endpoint, then one at or after it.
  const record_limit = mode === 'realtime'
    ? Math.ceil(walkMs / captureIntervalMs) + 1
    : mode === 'fixed' ? stills.length : 0;
  // Budget against zlib's conservative deflateBound plus the gzip wrapper.
  const gzipBound = frameBytes + Math.floor(frameBytes / 8) + Math.floor(frameBytes / 64) + 64;
  return {record_limit, output_allowance: record_limit * gzipBound};
}

const [url, folder, profile, mode, ...queries] = process.argv.slice(2);
assert(url && folder && profile && queries.length && ['fixed','realtime','cost'].includes(mode),
  'chrome.mjs URL OUTPUT PROFILE fixed|realtime|cost path=auto|indirect|direct&culling=on|bypassed ...');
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

// Observe submitted copies and the selected normal views without modifying any GPU command.
const observe = `(() => {
  globalThis.basin = {raf: requestAnimationFrame.bind(globalThis), batches: [],
    errors: [], probe: [], submits: 0};
  requestAnimationFrame = () => -1;
  document.addEventListener('DOMContentLoaded', () => {
    const canvas = document.querySelector('canvas');
    canvas.width = ${width}; canvas.height = ${height};
  });
  const request = GPUAdapter.prototype.requestDevice;
  GPUAdapter.prototype.requestDevice = async function (...args) {
    const device = await request.apply(this, args);
    basin.adapter = {fallback: this.info.isFallbackAdapter, vendor: this.info.vendor,
      architecture: this.info.architecture};
    basin.queue = device.queue;
    device.addEventListener('uncapturederror', e => basin.errors.push(e.error.message));
    return device;
  };
  const views = new WeakMap(), copies = new WeakMap(), commands = new WeakMap(), textures = new WeakMap();
  let nextTexture = 0;
  const textureId = t => {
    if (!textures.has(t)) textures.set(t, ++nextTexture);
    return textures.get(t);
  };
  const createView = GPUTexture.prototype.createView;
  GPUTexture.prototype.createView = function (...args) {
    const view = createView.apply(this, args);
    views.set(view, this);
    return view;
  };
  const bind = GPUDevice.prototype.createBindGroup;
  GPUDevice.prototype.createBindGroup = function (desc) {
    if (desc.label === 'cooked material') {
      const t = views.get(desc.entries.find(e => e.binding === 2).resource);
      basin.probe.push({id: textureId(t), width: t.width, label: t.label, format: t.format, mips: t.mipLevelCount});
    }
    return bind.call(this, desc);
  };
  const record = (encoder, row) => {
    const rows = copies.get(encoder) ?? [];
    if (!rows.length) copies.set(encoder, rows);
    rows.push(row);
  };
  const copy = GPUCommandEncoder.prototype.copyBufferToTexture;
  GPUCommandEncoder.prototype.copyBufferToTexture = function (src, dst, size) {
    const t = dst.texture;
    if (t.label === 'cooked texture') record(this, {kind: 'texture', id: textureId(t), width: t.width, height: t.height,
      format: t.format, levels: t.mipLevelCount, mip: dst.mipLevel ?? 0,
      bytes: src.bytesPerRow * src.rowsPerImage});
    return copy.call(this, src, dst, size);
  };
  const copyBuffer = GPUCommandEncoder.prototype.copyBufferToBuffer;
  GPUCommandEncoder.prototype.copyBufferToBuffer = function (...args) {
    if (args[0]?.label === 'thrum-asset-gpu staging chunk' && typeof args[4] === 'number')
      record(this, {kind: 'buffer', label: args[2].label, bytes: args[4]});
    return copyBuffer.apply(this, args);
  };
  const setPipeline = GPUComputePassEncoder.prototype.setPipeline;
  basin.reconstructionPasses = 0;
  GPUComputePassEncoder.prototype.setPipeline = function (pipeline) {
    if (pipeline.label === 'portable TAAU') basin.reconstructionPasses++;
    return setPipeline.call(this, pipeline);
  };
  const finish = GPUCommandEncoder.prototype.finish;
  GPUCommandEncoder.prototype.finish = function (...args) {
    const command = finish.apply(this, args);
    if (copies.has(this)) commands.set(command, copies.get(this));
    return command;
  };
  const submit = GPUQueue.prototype.submit;
  GPUQueue.prototype.submit = function (buffers) {
    const result = submit.call(this, buffers);
    basin.submits++;
    const rows = buffers.flatMap(buffer => commands.get(buffer) ?? []);
    if (rows.length) basin.batches.push(rows);
    return result;
  };
})();`;

function submitNumber() {
  return Number(/submission=(\d+)/.exec(game.frame_info())[1]);
}

// The cooked main-view counts and timings committed by the latest submitted frame.
function cookedFrame() {
  const info = JSON.parse(game.timing_info());
  return {submission: submitNumber(), cooked: info.cooked, gpu_sum_ns: info.gpu_sum_ns,
    gpu_passes: info.gpu_passes, frame_cpu_ms: info.frame_cpu_ms};
}

async function fixed(put, stills, sun) {
  let now = performance.now();
  const step = async () => {
    const before = submitNumber();
    for (let attempt = 0; attempt < 300; ++attempt) {
      if (game.frame_ready()) game.frame(now += 1000 / 60);
      await basin.queue.onSubmittedWorkDone();
      if (submitNumber() > before) return;
      await new Promise(resolve => setTimeout(resolve, 5));
    }
    throw Error('fixed frame did not submit');
  };
  const frames = [];
  for (const [i, [name, route]] of stills.entries()) {
    game.edit_control('camera.route', route);
    game.edit_control('sun.elevation', sun[0]);
    game.edit_control('sun.azimuth', sun[1]);
    game.mark_capture_camera_cut();
    for (let n = 0; n < 24; n++) await step();
    game.begin_capture();
    await step();
    frames.push({name, route, ...cookedFrame()});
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
  game.mark_capture_camera_cut();
  for (let n = 0; n < 24; n++) {
    await new Promise(basin.raf);
    if (game.frame_ready()) game.frame(performance.now());
  }
  await basin.queue.onSubmittedWorkDone();
  const times = [];
  const frames = [];
  const exports = new Set();
  const routeTime = new Map();
  let uploadFailure;
  let exported = 0, skipped = 0;
  const origin = await new Promise(basin.raf);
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
    const stamp = await new Promise(basin.raf);
    const elapsed = stamp - origin;
    if (elapsed < next) { drain(); continue; }
    next = elapsed + (readback ? intervalMs : 0);
    if (exports.size >= 7 || !game.frame_ready()) { skipped++; drain(); continue; }
    game.edit_control('camera.route', Math.min(durationMs, Math.round(elapsed)) / 1000, stamp);
    const prior = submitNumber();
    const start = performance.now();
    game.frame(stamp);
    const cpu = performance.now() - start;
    const serial = submitNumber();
    if (serial > prior) {
      routeTime.set(serial, elapsed / 1000);
      frames.push({route: Math.min(durationMs, Math.round(elapsed)) / 1000, ...cookedFrame()});
      if (!readback) {
        await basin.queue.onSubmittedWorkDone();
        times.push({seconds: elapsed / 1000, cpu_ms: cpu, queue_complete_ms: performance.now() - start, serial});
      }
    } else skipped++;
    drain();
    if (elapsed >= durationMs) break;
  }
  const expected = submitNumber() - before;
  if (readback) {
    await basin.queue.onSubmittedWorkDone();
    for (let attempt = 0; exported < expected && attempt < 120; attempt++) {
      drain();
      await new Promise(basin.raf);
    }
    if (exported !== expected) throw Error(`exported ${exported}/${expected} submitted frames`);
    await Promise.all(exports);
    if (uploadFailure) throw uploadFailure;
    game.end_capture();
  }
  if (expected < 60) throw Error(`only ${expected} walk submissions`);
  return {expected, exported, times, skipped, frames};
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
      globalThis.putBasin = async (value, ordinal, seconds, name) => {
        if (!value.identity.includes('presented=true')) throw Error('not a submitted canvas frame');
        const {identity, frame, rgba} = value;
        const response = await fetch(${JSON.stringify(captureUrl)} + ordinal, {
          method: 'POST', headers: {'x-frame': JSON.stringify({identity, frame, seconds, name})}, body: rgba});
        if (!response.ok) throw Error(await response.text());
      };`);
    await evaluate(`globalThis.cookedFrame = ${cookedFrame.toString()};`);
    if (mode === 'fixed') manifest.frames = await evaluate(
      `(${fixed.toString()})(putBasin, ${JSON.stringify(stills)}, ${JSON.stringify(sun)})`);
    else manifest.walk = await evaluate(
      `(${walk.toString()})(putBasin, ${mode === 'realtime'}, ${walkMs}, ${captureIntervalMs})`);
    await Promise.all(capture.pending);
    if (failed) throw failed;
    manifest.observed = await evaluate(`({adapter: basin.adapter, bindings: basin.probe, copies: basin.batches, errors: basin.errors, submissions: basin.submits, reconstructionPasses: basin.reconstructionPasses,
      fetched: [...new Set(performance.getEntriesByType("resource").filter(e => e.name.includes("/cas/")).map(e => new URL(e.name).pathname))]})`);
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
