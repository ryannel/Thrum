// Drive the cooked scroll page on hardware Chrome: the fixed world-clock sequences of
// scripts/cooked_material_time.py (runs a and b on each forced draw path, every submission
// captured) and the capture-off cost repeats of the hooked scene against the unhooked one.
// Usage: node chrome.mjs URL OUTPUT REPEATS [SUITE]
import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { once } from 'node:events';
import fs from 'node:fs/promises';
import { createServer } from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';

const [url, folder, repeatText, suite = 'rigid'] = process.argv.slice(2);
const repeats = Number(repeatText);
assert(url && folder && Number.isInteger(repeats) && repeats > 0 && ['rigid', 'foliage'].includes(suite),
  'chrome.mjs URL OUTPUT REPEATS [rigid|foliage]');
const [width, height] = [1280, 720];
const bytes = width * height * 4;
// The same schedules as examples/cooked-scroll/src/proof.rs, in world milliseconds.
const schedules = {
  a: [
    ...Array.from({length: 20}, (_, i) => ({at: 50 * (i + 1)})),
    ...[1300, 2600, 4100, 6000].map(at => ({at, hold: true})),
    {resume: true},
    ...Array.from({length: 20}, (_, i) => ({at: 6000 + 50 * (i + 1)})),
  ],
  b: [70, 140, 330, 410, 590, 770, 860, 930, 1000, 1130, 1290, 1370, 1610, 1740, 1880, 1960, 2000]
    .map(at => ({at})),
};
const costSeconds = 6;

await fs.mkdir(folder, {recursive: true});
const profile = await fs.mkdtemp(path.join(os.tmpdir(), 'cooked-scroll-chrome-'));
const log = await fs.open(path.join(folder, 'chrome.log'), 'w');
const chrome = spawn('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', [
  '--headless=new', '--no-first-run', '--no-default-browser-check', '--disable-background-timer-throttling',
  '--remote-debugging-port=0', `--user-data-dir=${profile}`, 'about:blank',
], {stdio: ['ignore', log.fd, log.fd]});
const exited = once(chrome, 'exit');
await log.close();

async function until(read, description, ms = 60000) {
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
    }, 120000);
    pending.set(id, {resolve, reject, timer});
    ws.send(JSON.stringify({id, method, params, sessionId}));
  });
}

// Observe without changing any GPU command: the page's first clock timestamp (its world-time
// origin), the private clock uniform's writes, and every creation or staging copy.
const observe = `(() => {
  const scroll = globalThis.scroll = {raf: requestAnimationFrame.bind(globalThis), errors: [],
    clock: 0, clockWrites: 0, pending: 0,
    counts: {shader_modules: 0, render_pipelines: 0, compute_pipelines: 0, bind_group_layouts: 0,
      pipeline_layouts: 0, cooked_material_bind_groups: 0, foliage_bind_groups: 0,
      staging_copies: 0, texture_uploads: 0}};
  requestAnimationFrame = () => -1;
  document.addEventListener('DOMContentLoaded', () => {
    const canvas = document.querySelector('canvas');
    canvas.width = ${width}; canvas.height = ${height};
  });
  let held;
  Object.defineProperty(globalThis, 'game', {configurable: true, get: () => held, set(game) {
    for (const name of ['frame', 'set_visible', 'set_paused', 'skip_draw']) {
      const method = game[name];
      if (typeof method !== 'function') continue;
      game[name] = function (...args) {
        const stamp = name === 'frame' || name === 'skip_draw' ? args[0] : args[1];
        scroll.origin ??= stamp;
        return method.apply(this, args);
      };
    }
    held = game;
  }});
  const request = GPUAdapter.prototype.requestDevice;
  GPUAdapter.prototype.requestDevice = async function (...args) {
    const device = await request.apply(this, args);
    scroll.adapter = {fallback: this.info.isFallbackAdapter, vendor: this.info.vendor,
      architecture: this.info.architecture};
    scroll.queue = device.queue;
    device.addEventListener('uncapturederror', e => scroll.errors.push(e.error.message));
    return device;
  };
  const count = (proto, name, key, test = () => true) => {
    const original = proto[name];
    proto[name] = function (...args) {
      if (test(...args)) scroll.counts[key]++;
      const result = original.apply(this, args);
      if (result instanceof Promise) {
        scroll.pending++;
        result.finally(() => scroll.pending--);
      }
      return result;
    };
  };
  count(GPUDevice.prototype, 'createShaderModule', 'shader_modules');
  count(GPUDevice.prototype, 'createRenderPipeline', 'render_pipelines');
  count(GPUDevice.prototype, 'createRenderPipelineAsync', 'render_pipelines');
  count(GPUDevice.prototype, 'createComputePipeline', 'compute_pipelines');
  count(GPUDevice.prototype, 'createComputePipelineAsync', 'compute_pipelines');
  count(GPUDevice.prototype, 'createBindGroupLayout', 'bind_group_layouts');
  count(GPUDevice.prototype, 'createPipelineLayout', 'pipeline_layouts');
  count(GPUDevice.prototype, 'createBindGroup', 'cooked_material_bind_groups', d => d?.label === 'cooked material');
  count(GPUDevice.prototype, 'createBindGroup', 'foliage_bind_groups', d => d?.label === 'foliage wind');
  count(GPUCommandEncoder.prototype, 'copyBufferToBuffer', 'staging_copies',
    src => src?.label === 'thrum-asset-gpu staging chunk');
  count(GPUCommandEncoder.prototype, 'copyBufferToTexture', 'texture_uploads',
    (src, dst) => dst?.texture?.label === 'cooked texture');
  const write = GPUQueue.prototype.writeBuffer;
  GPUQueue.prototype.writeBuffer = function (buffer, offset, data, dataOffset = 0, size) {
    if (buffer.label === 'cooked clock') {
      const view = data instanceof ArrayBuffer
        ? new DataView(data, dataOffset)
        : new DataView(data.buffer, data.byteOffset + dataOffset * (data.BYTES_PER_ELEMENT ?? 1));
      scroll.clock = view.getUint32(0, true);
      scroll.clockWrites++;
    }
    return write.call(this, buffer, offset, data, dataOffset, size);
  };
})();`;

// Page functions, evaluated in the page.
function submission() {
  return Number(/submission=(\d+)/.exec(game.frame_info())[1]);
}

function row() {
  const info = game.frame_info();
  const timing = JSON.parse(game.timing_info());
  const cooked = timing.cooked ?? {};
  const foliage = timing.foliage ?? {};
  return {
    submission: String(submission()),
    tick: /tick=(\d+)/.exec(info)[1],
    clock_bits: scroll.clock.toString(16).padStart(8, '0'),
    draw_path: cooked.draw_path ?? 'none',
    indirect_draws: String(cooked.indexed_indirect_draws ?? 0),
    direct_draws: String(cooked.indexed_direct_draws ?? 0),
    secondary_views: String(cooked.secondary_views ?? 0),
    submitted_rigid_meshes: String(cooked.submitted_rigid_meshes ?? 0),
    foliage_forward: String(foliage.forward ?? 0),
    foliage_cutout: String(foliage.cutout ?? 0),
    foliage_instances: String(foliage.instances ?? 0),
    foliage_secondary_draws: String(foliage.secondary_draws ?? 0),
    foliage_secondary_instances: String(foliage.secondary_instances ?? 0),
  };
}

// One submitted frame at host timestamp `stamp`. A declined callback (a drawable or frame slot
// not yet free) is retried at the same timestamp, so the world time is unchanged; the number of
// declined calls is returned.
async function step(stamp) {
  const before = submission();
  for (let declined = 0; declined < 600; declined++) {
    if (game.frame_ready()) {
      game.frame(stamp);
      await scroll.queue.onSubmittedWorkDone();
      if (submission() > before) return declined;
    }
    await new Promise(resolve => setTimeout(resolve, 5));
  }
  throw Error(`no submission at ${stamp}: ${game.report()}`);
}

// Draw at world time zero until the cooked scene is drawn and no creation, staging copy or
// asynchronous pipeline has been seen for sixty frames.
async function warm() {
  if (scroll.origin === undefined) game.set_visible(true, performance.now());
  const foliageMode = new URLSearchParams(location.search).get('suite') === 'foliage';
  let quiet = 0, last = '', frames = 0;
  while (quiet < 60) {
    if (++frames > 6000) throw Error('the cooked scene never settled');
    await step(scroll.origin);
    const counts = JSON.stringify(scroll.counts);
    const r = row();
    const foliageReady = !foliageMode || (Number(r.foliage_forward) >= 4 && Number(r.foliage_cutout) >= 2);
    const drawn = /generation .* drawn/i.test(game.report())
      && Number(r.submitted_rigid_meshes) > 0 && foliageReady;
    quiet = drawn && counts === last && scroll.pending === 0 ? quiet + 1 : 0;
    last = counts;
  }
  return frames;
}

async function sequence(run, steps, put) {
  const frames = [];
  const warmed = await warm();
  game.begin_capture();
  let paused = false, previous = 0;
  const margin = 0.5;
  const capture = async (file, wanted) => {
    for (let n = 0; n < 600; n++) {
      game.frame_ready();
      const image = game.capture();
      if (image) {
        if (!image.identity.includes('presented=true')) throw Error('not a submitted canvas frame');
        const got = Number(/submission=(\d+)/.exec(image.frame)[1]);
        if (String(got) !== wanted) throw Error(`captured submission ${got}, expected ${wanted}`);
        await put(file, image.rgba);
        return;
      }
      await new Promise(resolve => setTimeout(resolve, 5));
    }
    throw Error(`${file}: image did not arrive`);
  };
  const draw = async (index, at, stamp) => {
    const declined = await step(stamp);
    const file = `${run}/${String(index).padStart(3, '0')}.rgba`;
    const r = {run, step: String(index), observation_ms: String(at), paused: String(paused), file,
      declined: String(declined), ...row()};
    await capture(file, r.submission);
    frames.push(r);
  };
  // The tick-zero image, then the warmed sequence whose creations are counted.
  await draw(0, 0, scroll.origin);
  const before = {...scroll.counts};
  for (const [i, s] of steps.entries()) {
    if (s.resume) {
      game.set_paused(false, scroll.origin + previous + margin);
      paused = false;
      continue;
    }
    if (s.hold && !paused) {
      game.set_paused(true, scroll.origin + previous + margin);
      paused = true;
    }
    await draw(i + 1, s.at, scroll.origin + s.at + margin);
    previous = s.at;
  }
  if (game.capture_omissions()) throw Error('a submitted image was omitted');
  game.end_capture();
  const after = {...scroll.counts};
  const delta = Object.fromEntries(Object.keys(after).map(k => [k, after[k] - before[k]]));
  delta.pending_pipelines = scroll.pending;
  return {frames, warmed, counts: delta};
}

async function cost(seconds) {
  // Animation frames stop while the Mac's display sleeps; name that rather than hang.
  const animationFrame = () => Promise.race([new Promise(scroll.raf), new Promise((_, reject) =>
    setTimeout(() => reject(Error('animation frames stalled; wake the display')), 5000))]);
  for (let n = 0; n < 60; n++) {
    const stamp = await animationFrame();
    if (game.frame_ready()) game.frame(stamp);
    await scroll.queue.onSubmittedWorkDone();
  }
  game.set_timing_requested(false);
  const times = [];
  const origin = await animationFrame();
  let skipped = 0;
  for (;;) {
    const stamp = await animationFrame();
    if (!game.frame_ready()) { skipped++; continue; }
    const prior = submission();
    const start = performance.now();
    game.frame(stamp);
    const cpu = performance.now() - start;
    await scroll.queue.onSubmittedWorkDone();
    if (submission() > prior)
      times.push({seconds: (stamp - origin) / 1000, cpu_ms: cpu,
        queue_complete_ms: performance.now() - start, clock: scroll.clock,
        tick: Number(/tick=(\d+)/.exec(game.frame_info())[1])});
    else skipped++;
    if (stamp - origin >= seconds * 1000) break;
  }
  return {times, skipped};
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
  assert.doesNotMatch(JSON.stringify(gpu.devices), /swiftshader|software/i);
  assert.equal(gpu.featureStatus.webgpu, 'enabled');
  const adapter = gpu.devices.map(d => d.deviceString).join(', ');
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
  const wasmBytes = await (await fetch(new URL('scene_bg.wasm', url))).arrayBuffer();
  const wasm = createHash('sha256').update(Buffer.from(wasmBytes)).digest('hex');
  const commit = execFileSync('git', ['rev-parse', 'HEAD'], {encoding: 'utf8'}).trim();

  // Raw frames land under the current output folder; the page names each file.
  let target, failed;
  server = createServer(async (request, response) => {
    response.setHeader('Access-Control-Allow-Origin', new URL(url).origin);
    response.setHeader('Access-Control-Allow-Methods', 'POST');
    if (request.method === 'OPTIONS') { response.writeHead(204).end(); return; }
    try {
      const file = new URL(request.url, 'http://localhost').searchParams.get('file');
      assert.match(file, /^[ab]\/\d{3}\.rgba$/);
      const chunks = [];
      for await (const chunk of request) chunks.push(chunk);
      const body = Buffer.concat(chunks);
      assert.equal(body.length, bytes, 'frame size');
      await fs.mkdir(path.join(target, path.dirname(file)), {recursive: true});
      await fs.writeFile(path.join(target, file), body, {flag: 'wx'});
      response.writeHead(200).end();
    } catch (error) {
      failed ??= error;
      response.writeHead(500).end(String(error));
    }
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  const putUrl = `http://127.0.0.1:${server.address().port}/frame?file=`;

  async function open(query) {
    const search = `?${query}`;
    await send('Page.navigate', {url: url + search});
    await until(async () => {
      const state = await evaluate(`location.search===${JSON.stringify(search)} && ({
        game: !!window.game && !!globalThis.scroll?.queue, status: document.querySelector('#status')?.textContent,
        problem: document.querySelector('#problems')?.textContent})`);
      if (state.problem || state.status?.startsWith('Scene could not start'))
        throw Error(state.problem || state.status);
      return state.game;
    }, 'cooked scroll page');
    await evaluate(`globalThis.submission = ${submission.toString()};
      globalThis.row = ${row.toString()};
      globalThis.step = ${step.toString()};
      globalThis.warm = ${warm.toString()};
      globalThis.put = async (file, rgba) => {
        const response = await fetch(${JSON.stringify(putUrl)} + file, {method: 'POST', body: rgba});
        if (!response.ok) throw Error(await response.text());
      };`);
  }

  for (const drawPath of ['indirect', 'direct']) {
    target = path.join(folder, drawPath);
    await fs.rm(target, {recursive: true, force: true});
    await fs.mkdir(target, {recursive: true});
    const receipt = {query: `suite=${suite}&path=${drawPath}&hook=on`, suite, commit, browser, gpu, wasm, adapter,
      extent: [width, height], frames: [], runs: {}, observed: {errors: [], sequence: {}}};
    for (const [run, steps] of Object.entries(schedules)) {
      // A fresh page per run: run b replays from tick zero on another schedule.
      await open(`suite=${suite}&path=${drawPath}&hook=on`);
      const result = await evaluate(`(${sequence.toString()})(${JSON.stringify(run)},
        ${JSON.stringify(steps)}, put)`);
      if (failed) throw failed;
      receipt.frames.push(...result.frames);
      receipt.runs[run] = {warm_frames: result.warmed};
      receipt.observed.sequence[run] = result.counts;
      const seen = await evaluate('({adapter: scroll.adapter, errors: scroll.errors, origin: scroll.origin, clock_writes: scroll.clockWrites})');
      receipt.observed.adapter = seen.adapter;
      receipt.observed.errors.push(...seen.errors);
      receipt.runs[run].origin_ms = seen.origin;
      receipt.runs[run].clock_writes = seen.clock_writes;
    }
    await fs.writeFile(path.join(target, 'receipt.json'), JSON.stringify(receipt, null, 2) + '\n');
  }

  for (let repeat = 0; repeat < repeats; repeat++) {
    const order = repeat % 2 === 0 ? ['on', 'off'] : ['off', 'on'];
    for (const hook of order) {
      const out = path.join(folder, 'cost', `r${repeat}`);
      await fs.mkdir(out, {recursive: true});
      const load = {loadavg: os.loadavg(), free_bytes: os.freemem()};
      await open(`suite=${suite}&path=auto&hook=${hook}`);
      await evaluate('warm()');
      const result = await evaluate(`(${cost.toString()})(${costSeconds})`);
      const seen = await evaluate('({adapter: scroll.adapter, errors: scroll.errors, draw_path: JSON.parse(game.timing_info()).cooked?.draw_path})');
      assert.equal(seen.adapter.fallback, false);
      assert.deepEqual(seen.errors, []);
      await fs.writeFile(path.join(out, `hook-${hook}.json`), JSON.stringify(
        {hook, repeat, commit, wasm, adapter, load, draw_path: seen.draw_path, ...result}, null, 2) + '\n');
    }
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
  await fs.rm(profile, {recursive: true, force: true});
}
