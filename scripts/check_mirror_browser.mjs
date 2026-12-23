// Qualify the actual kit scene on hardware Chrome and save submitted output.
import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs/promises';
import path from 'node:path';
import { Cdp, hardware, waitFor, cleanup, serve } from './check_v1_browser.mjs';
import { captureReceiver } from './browser_capture_receiver.mjs';

const mode = process.argv[3];
assert(process.argv[2] === '--case' && ['view', 'inspection', 'clearing'].includes(mode));
const clearing = mode === 'clearing';
const extent = clearing ? [1280, 720] : [2560, 1440];
const output = path.resolve(process.env.THRUM_MIRROR_OUTPUT ?? `tmp/scene-views-m3/${mode}-${Date.now()}`);
await fs.mkdir(output, { recursive: true });
const probeFiles = new Map();
if (mode === 'view') {
  const rustc = execFileSync('rustup', ['which', '--toolchain', 'stable', 'rustc'], { encoding: 'utf8' }).trim();
  const env = { ...process.env, PATH: `${path.dirname(rustc)}:${process.env.PATH}` };
  const messages = execFileSync('cargo', ['test', '--no-run', '--locked', '--offline', '--release',
    '-p', 'mirror-scene', '--test', 'pool_gpu', '--target', 'wasm32-unknown-unknown',
    '--message-format=json-render-diagnostics'], { encoding: 'utf8', maxBuffer: 4 * 1024 ** 2, env });
  const artifact = messages.trim().split('\n').map(line => JSON.parse(line))
    .find(row => row.reason === 'compiler-artifact' && row.target.name === 'pool_gpu' && row.executable);
  assert(artifact?.executable, 'browser proof artifact was not built');
  execFileSync('wasm-bindgen', ['--target', 'web', '--out-name', 'browser_probe',
    '--out-dir', output, artifact.executable], { stdio: 'inherit', env });
  for (const [name, type] of [['browser_probe.js', 'text/javascript'], ['browser_probe_bg.wasm', 'application/wasm']]) {
    probeFiles.set(`/${name}`, { bytes: await fs.readFile(path.join(output, name)), type });
  }
}
const log = await fs.open(path.join(output, 'scene.log'), 'w+');
const served = process.env.THRUM_MIRROR_URL;
const scene = served ? null : spawn('./dev', ['scene', clearing ? 'examples/clearing' : 'examples/mirror', '--web'], {
  env: { ...process.env, THRUM_SCENE_OUTPUT: output, THRUM_SCENE_WEB_CAPTURE: '1' },
  detached: true,
  stdio: ['ignore', log.fd, log.fd],
});
let chrome, cdp, profile, receiver, ended = false;
const results = {
  commit: execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim(),
  extent,
  records: [],
  export_slots: 4,
  export_peak: 0,
  output_allowance: 4 * 1024 ** 3,
};
let captureError;
try {
  const url = served ?? await waitFor(async () => {
    const records = await fs.readFile(path.join(output, 'scene.log'), 'utf8');
    if (scene.exitCode !== null) throw Error(records);
    return /SCENE_URL=(\S+)/.exec(records)?.[1];
  }, 600000, 'mirror scene URL');
  const sha = bytes => createHash('sha256').update(bytes).digest('hex');
  const config = await fetch(new URL('config.json', url)).then(response => response.json());
  results.inputs = {
    scene_wasm: sha(Buffer.from(await fetch(new URL('scene_bg.wasm', url)).then(response => response.arrayBuffer()))),
    store_head: sha(Buffer.from(await fetch(new URL('/head', config.store)).then(response => response.arrayBuffer()))),
  };
  if (mode === 'view') results.inputs.probe_wasm = sha(probeFiles.get('/browser_probe_bg.wasm').bytes);
  profile = await fs.mkdtemp(path.join(output, 'chrome-'));
  const chromeLog = await fs.open(path.join(output, 'chrome.log'), 'w');
  chrome = spawn('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', [
    `--user-data-dir=${profile}`, '--headless=new', '--remote-debugging-port=0',
    '--no-first-run', '--no-default-browser-check', 'about:blank',
  ], { stdio: ['ignore', chromeLog.fd, chromeLog.fd] });
  await chromeLog.close();
  chrome.on('exit', () => { ended = true; });
  const [port, endpoint] = await waitFor(async () => {
    if (ended) throw Error('Chrome exited');
    try {
      return (await fs.readFile(path.join(profile, 'DevToolsActivePort'), 'utf8')).trim().split('\n');
    } catch (error) {
      if (error.code !== 'ENOENT') throw error;
    }
  }, 20000, 'Chrome DevTools');
  const socket = new WebSocket(`ws://127.0.0.1:${port}${endpoint}`);
  await new Promise((resolve, reject) => {
    socket.onopen = resolve;
    socket.onerror = reject;
  });
  cdp = new Cdp(socket);
  results.browser = await cdp.call('Browser.getVersion');
  results.gpu = await cdp.call('SystemInfo.getInfo');
  hardware(results.gpu);
  const { targetId } = await cdp.call('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await cdp.call('Target.attachToTarget', { targetId, flatten: true });
  results.consoleErrors = [];
  cdp.event = packet => {
    if (packet.sessionId === sessionId && packet.method === 'Runtime.consoleAPICalled' && packet.params.type === 'error') {
      results.consoleErrors.push(packet.params.args.map(item => item.value ?? item.description).join(' '));
    }
  };
  await cdp.call('Runtime.enable', {}, sessionId);
  await cdp.call('Page.enable', {}, sessionId);
  await cdp.call('Page.addScriptToEvaluateOnNewDocument', { source: `
    globalThis.mirrorErrors = [];
    globalThis.mirrorSubmits = 0;
    const submit = GPUQueue.prototype.submit;
    GPUQueue.prototype.submit = function(...args) {
      mirrorSubmits++;
      return submit.apply(this, args);
    };
    const request = GPUAdapter.prototype.requestDevice;
    GPUAdapter.prototype.requestDevice = async function(...args) {
      const device = await request.apply(this, args);
      device.addEventListener('uncapturederror', event => mirrorErrors.push(event.error.message));
      const info = this.info;
      globalThis.mirrorAdapter = {vendor: info.vendor, architecture: info.architecture, fallback: info.isFallbackAdapter};
      return device;
    };
    // A probe owns the opportunities after startup; the ordinary kit still
    // prepares them and uses its normal presenter and submitted capture tap.
    const raf = requestAnimationFrame;
    globalThis.requestAnimationFrame = callback => globalThis.mirrorManual ? 0 : raf(callback);
    document.addEventListener('DOMContentLoaded', () => {
      const canvas = document.querySelector('canvas');
      canvas.width = ${extent[0]};
      canvas.height = ${extent[1]};
    });
  ` }, sessionId);
  const evaluate = async (expression, timeoutMs) => {
    const response = await cdp.call('Runtime.evaluate', {
      expression, returnByValue: true, awaitPromise: true,
    }, sessionId, timeoutMs);
    if (response.exceptionDetails) throw Error(response.result.description);
    return response.result.value;
  };
  const navUrl = new URL(url);
  if (process.env.THRUM_FAUNA) navUrl.searchParams.set('fauna', '1');
  if (process.env.THRUM_CLEARING_GATHER) navUrl.searchParams.set('gather', '1');
  if (process.env.THRUM_VIEWS) navUrl.searchParams.set('views', '1');
  if (process.env.THRUM_HERD) navUrl.searchParams.set('herd', '1');
  if (process.env.THRUM_SKINNING) navUrl.searchParams.set('skinning', process.env.THRUM_SKINNING);
  await cdp.call('Page.navigate', { url: navUrl.toString() }, sessionId);
  const drawn = await waitFor(async () => {
    const status = await evaluate(`[document.querySelector('#status')?.textContent,
      document.querySelector('#problems')?.textContent, globalThis.mirrorErrors]`);
    assert(!status[1] && !status[2]?.length && !/could not start|failed|unavailable/i.test(status[0]), JSON.stringify(status));
    return /generation \d+ drawn/i.test(status[0]) && status[0];
  }, 120000, 'mirror cooked placements');
  results.drawn = drawn;
  results.adapter = await evaluate('mirrorAdapter');
  assert.match(results.adapter.vendor, /apple/i);
  assert.match(results.adapter.architecture, /metal/i);
  assert.equal(results.adapter.fallback, false);
  results.frame = await evaluate('game.frame_info()');
  await fs.mkdir(path.join(output, 'frames'));
  const exporter = captureReceiver(output, extent[0] * extent[1] * 4, results, error => { captureError = error; });
  receiver = await serve(probeFiles, (request, response) => {
    response.setHeader('Access-Control-Allow-Origin', new URL(url).origin);
    response.setHeader('Access-Control-Allow-Headers', 'x-frame, content-type');
    if (request.method === 'OPTIONS') {
      response.writeHead(204).end();
      return true;
    }
    return exporter.receive(request, response);
  });
  const runArm = async (name, initial, motion, length) => {
    const parallel = process.env.THRUM_HERD || process.env.THRUM_CLEARING_GATHER;
    const slots = clearing && motion && parallel ? 3 : 1;
    const plan = { name, initial, motion, slots, duration: length ?? (clearing ? 4100 : 2850),
      upload: receiver.origin, ordinal: results.records.length };
    return evaluate(`(async ({name, initial, motion, slots, duration, upload, ordinal}) => {
      mirrorManual = true;
      const sleep = ms => new Promise(resolve => setTimeout(resolve,ms));
      await sleep(100);
      while (!game.frame_ready()) await sleep(4);
      const params = values => {
        const refusal = game.apply_params(JSON.stringify(values));
        if (refusal) throw Error(refusal);
      };
      const save = async (capture, time, opportunity) => {
        const response = await fetch(upload + '/capture?ordinal=' + ordinal++, {
          method: 'POST', body: capture.rgba, headers: { 'x-frame': JSON.stringify({
            name, time, opportunity, mode: motion ? 'realtime' : 'fixed',
            identity: capture.identity, frame: capture.frame,
          }) },
        });
        if (!response.ok) throw Error(await response.text());
      };
      game.begin_capture();
      const start = performance.now();
      let last = -1, count = 0, uploadError;
      const pending = new Set();
      // Overlap readback with rendering, keeping each opportunity tied to
      // its actual submission. The T2 observer has three staging slots.
      const awaiting = [];
      // Defer network and compression for short realtime takes only. Bound the
      // copies to one per opportunity (200 for the herd, 300 for the stop).
      const deferred = [];
      const submission = info => info.match(/submission=([0-9]+)/)[1];
      const drain = () => {
        const ready = game.frame_ready();
        while (awaiting.length && pending.size < 3) {
          const capture = game.capture();
          if (!capture) break;
          const {order, time, opportunity} = awaiting.shift();
          if (submission(capture.frame) !== order || !capture.identity.includes('presented=true')) {
            throw Error('unexpected capture ' + capture.identity + ' for ' + order);
          }
          count++;
          if (slots > 1) {
            if (deferred.length >= Math.ceil(duration / 50)) throw Error('take exceeds export capacity');
            deferred.push({capture, time, opportunity});
            continue;
          }
          const work = save(capture, time, opportunity);
          pending.add(work);
          work.then(() => pending.delete(work), error => { uploadError = error; pending.delete(work); });
        }
        if (awaiting.length && performance.now() > awaiting[0].deadline) throw Error('missing submitted image');
        return ready;
      };
      try {
        do {
          const ready = drain();
          const now = performance.now(), time = now - start;
          if (motion && time >= duration) break;
          const opportunity = Math.floor(time / 50);
          if (!ready || opportunity === last || pending.size >= 3 || awaiting.length >= slots) {
            await sleep(2);
            continue;
          }
          last = opportunity;
          const t = Math.max(0, Math.min(1, (time - 350) / 2000));
          const phase = t*t*(3 - 2*t);
          const values = { ...initial };
          if (motion === 'gait') values['clearing.sample'] += time / 1000;
          if (motion === 'pan') values['camera.pan'] = 25 - 50*phase;
          if (motion === 'tilt') values['camera.tilt'] += 22*phase;
          if (motion === 'orbit') values['camera.orbit'] = -25 + 50*phase;
          if (motion === 'sun') {
            values['sun.elevation'] += 10*phase - 5;
            values['sun.azimuth'] += 12*phase - 6;
          }
          params(values);
          const before = mirrorSubmits;
          game.frame(now);
          if (mirrorSubmits === before) continue;
          awaiting.push({order: submission(game.frame_info()), time, opportunity, deadline: performance.now() + 3500});
        } while (motion ? performance.now() - start < duration : !awaiting.length && count === 0);
        while (awaiting.length) {
          drain();
          if (awaiting.length) await sleep(2);
        }
        await Promise.all(pending);
        if (uploadError) throw uploadError;
        if (game.capture_omissions()) throw Error('submitted tap omitted frames');
        while (deferred.length) {
          await Promise.all(deferred.splice(0, 3).map(row => save(row.capture, row.time, row.opportunity)));
        }
        return count;
      } finally {
        game.end_capture();
      }
    })(${JSON.stringify(plan)})`, plan.duration + (slots > 1 ? 90000 : 15000));
  };
  if (clearing) {
    // The takes of `TAKES` in examples/clearing/src/inspection.rs: shot, name, 13 fixed samples
    // from a start every step, extra moments, then a realtime run from a start for its seconds.
    for (const [shot, name, start, step, extra, realtime] of process.env.THRUM_FAUNA ? [
      [0, 'paces-side', 0.6, 1.2, [4.8, 5, 8.4, 9, 9.1, 9.2, 9.3, 9.4, 9.5, 17.4, 18.4], [0, 18]],
      [1, 'paces-front', 0.8, 1.2, [9.2, 9.3, 9.4, 9.5], [4, 8]],
      [2, 'paces-backlit', 1.8, 1, [9.2, 9.3, 9.4], [4, 8]],
      [3, 'paces-feet', 2.4, 0.1, [5.8, 5.9, 6, 6.1, 6.2, 6.3, 9.6, 9.65, 9.7, 9.75, 9.8, 9.85, 9.9, 16.8, 17.2, 17.6, 18, 18.6], [1, 18]],
      [4, 'fawn-side', 0.8, 1.2, [9.2, 9.3, 9.4], [1, 14]],
      [5, 'fawn-feet', 2.4, 0.1, [6, 6.1, 6.2, 9.6, 9.7, 9.8], [1, 6]],
      [6, 'drink-side', 18.6, 0.6, [26.6, 27, 27.4, 28, 28.6, 29, 29.6, 30.4, 31], [18, 14]],
      [7, 'drink-backlit', 19.6, 0.8, [17.6, 18.6, 30.4, 31.6, 32.4], [18, 9]],
      [8, 'drink-feet', 18.6, 0.5, [25.2, 25.6, 26, 31.8, 32.2, 32.6, 33, 33.4], [30.5, 5]],
      [9, 'bed-side', 49.4, 0.35, [37.6, 38.6, 40, 42, 44.6, 48, 54.6, 55.4, 57, 58.4, 58.8, 59.2, 59.6, 60, 60.4, 60.8, 61.2, 62], [36, 27]],
      [10, 'bed-fawn', 47.8, 0.35, [38, 40, 44, 53, 56.6, 57.2, 57.8, 58.4, 59, 59.8, 60.6], [47, 13]],
      [11, 'bed-backlit', 47.8, 0.35, [38, 41, 44, 53, 56.8, 57.4, 58, 58.6, 59.2, 59.8, 60.6], [47, 6]],
      [12, 'hawk-perch', 5.8, 0.06, [0.5, 1.5, 2.5, 3.5, 4.5], [2, 6]],
      [13, 'hawk-flight', 6.2, 0.12, [8.2, 8.6, 9, 9.6, 10.1, 10.4, 10.8, 11.2, 11.6, 12, 12.3, 12.6, 12.9], [5.5, 9.5]],
      [14, 'hawk-land', 11.9, 0.1, [11.6, 13.3, 13.5, 13.7, 13.9, 14.1, 14.4, 15, 16], [10.5, 7]],
    ] : process.env.THRUM_CLEARING_GATHER ? [
      [0, 'gather', 0, 1.2, [2.7, 3.7, 5.1, 9.35, 11.83, 11.95, 12.1, 14.8], [0, 15]],
    ] : process.env.THRUM_VIEWS ? [
      [0, 'views', 0.5, 0.6, [4.2, 7.8], [0, 5]],
    ] : process.env.THRUM_HERD ? [
      [0, 'wide', 0, 0.8, [5], [0, 3]],
      [1, 'travel', 0, 0.8, [5], [0, 10]],
      [2, 'pool', 0, 0.8, [5], [0, 3]],
    ] : [
      [0, 'side', 5.6, 0.1, [0.8, 2.0, 3.2, 8.6, 11.2, 14.4, 16.8, 20.0, 22.6], [0.5, 22.0]],
      [1, 'silhouette', 1.4, 0.12, [4.0, 6.4, 11.0], [1.0, 8.0]],
      [4, 'above', 9.8, 0.25, [2.6, 6.2, 16.2, 17.0, 19.4, 20.2], [9.5, 12.5]],
      [0, 'stop', 12.4, 0.15, [], null],
      [4, 'turn', 15.6, 0.35, [], null],
      [5, 'ground-side', 28.0, 1.6, [50.0, 54.0, 58.0, 62.0, 66.0, 68.5], [27.0, 20.0]],
      [6, 'ground-front', 30.6, 0.5, [40.6, 41.2, 42.4, 43.0, 43.6, 44.4], [30.0, 16.0]],
      [7, 'feet', 39.6, 0.25, [33.0, 34.0, 35.0, 36.0, 44.5, 46.0], [38.5, 8.0]],
      [8, 'watch', 49.0, 1.5, [68.0, 69.5, 70.5], [49.0, 21.0]],
      [2, 'mirror', 0, 0.1, [], [0, 4.1]],
      [9, 'drink-side', 81.8, 0.25, [76.0, 79.0, 87.0, 88.9, 89.0, 89.1, 89.2, 89.3, 89.4, 89.5, 89.6, 89.7, 89.8, 90.0, 91.0, 93.2, 94.5, 96.8, 96.9, 97.0, 97.1, 97.2, 97.3, 97.4, 97.5, 97.6, 97.7, 97.8, 98.2, 99.5], [74.0, 30.0]],
      [10, 'drink-front', 74.5, 0.6, [82.5, 84.0, 86.0, 89.5, 90.5, 92.0, 95.0, 97.5, 98.5], [74.0, 26.0]],
      [11, 'drink-feet', 96.6, 0.15, [81.0, 82.6, 83.4, 84.4, 86.0, 89.6, 93.6], [80.0, 20.0]],
      [12, 'rest-side', 82.6, 0.25, [86.5, 88.0, 89.2, 89.6, 90.0, 90.4, 90.8, 91.2, 92.0, 94.0, 97.5, 99.0, 102.0], [80.0, 26.0]],
      [13, 'rest-feet', 88.8, 0.25, [83.0, 83.6, 84.2, 84.8, 85.6, 87.0], [82.0, 12.0]],
      [14, 'pair-side', 79.0, 0.4, [76.0, 77.0, 88.0, 89.5], [74.5, 16.0]],
      [15, 'pair-feet', 80.0, 0.2, [], [79.0, 6.0]],
      [16, 'walker-side', 77.0, 0.25, [74.5, 75.5, 82.0, 84.0, 86.0, 86.8, 86.9, 87.0, 87.1, 87.2, 87.3, 87.4, 87.5, 87.6, 87.7, 87.8, 88.0, 90.9, 91.0, 91.1, 91.2, 91.3, 91.4, 91.5, 91.6, 91.7, 91.8, 92.0, 94.0, 96.5, 97.0, 97.1, 97.2, 97.3, 97.4, 97.5, 97.6, 97.7, 97.8, 99.0, 103.0], [73.5, 33.0]],
      [17, 'walker-front', 86.4, 0.2, [76.0, 78.0, 79.0, 80.5, 91.0, 92.0, 96.8, 97.4, 100.0], [76.0, 26.0]],
      [18, 'walker-feet', 77.4, 0.15, [86.6, 87.0, 87.4, 91.0, 91.4, 96.8, 97.2, 97.6], [76.0, 24.0]],
    ]) {
      // THRUM_CLEARING_TAKES, a comma-separated list of take names, captures only those.
      if (process.env.THRUM_CLEARING_TAKES && !process.env.THRUM_CLEARING_TAKES.split(',').includes(name)) continue;
      const fixed = [...Array.from({length: 13}, (_, i) => start + i * step), ...extra];
      const params = time => ({'clearing.shot': shot, 'clearing.sample': time});
      for (const [index, time] of fixed.entries()) {
        assert.equal(await runArm(`${name}-fixed-${String(index).padStart(2, '0')}`, params(time)), 1);
      }
      if (realtime !== null) {
        assert(await runArm(`${name}-realtime`, params(realtime[0]), 'gait', realtime[1] * 1000) >= 12, `incomplete ${name} motion`);
      }
    }
  } else for (const [hour, elevation, azimuth] of [['noon', 51, 130], ['dusk', -5, 262]]) {
    const pose = (height, tilt) => ({
      'camera.height': height, 'camera.tilt': tilt, 'camera.pan': 0,
      'camera.orbit': 0, 'sun.elevation': elevation, 'sun.azimuth': azimuth,
    });
    if (mode === 'view') {
      await runArm(`low-${hour}`, pose(1.5, 9));
      continue;
    }
    for (const [name, height, tilt] of [['low', 1.5, 9], ['low-down', 1.5, 31], ['high', 10, 16], ['high-down', 10, 42]]) {
      assert.equal(await runArm(`${name}-${hour}`, pose(height, tilt)), 1);
    }
    for (const motion of ['pan', 'tilt', 'orbit', 'sun', 'mover']) {
      assert(await runArm(`${motion}-${hour}`, pose(1.5, 9), motion) >= 12, `incomplete ${hour} ${motion}`);
    }
  }
  if (mode === 'view') {
    await evaluate(`globalThis.viewProof = { pending: true };
      (async () => {
        const store = (await fetch('config.json').then(response => response.json())).store;
        const probe = await import(${JSON.stringify(receiver.origin + '/browser_probe.js')});
        await probe.default();
        viewProof = { report: await probe.prove_views(store) };
      })().catch(error => { viewProof = { error: String(error), gpu: mirrorErrors }; }); true`);
    results.proof = await waitFor(async () => {
      assert.deepEqual(results.consoleErrors, []);
      const state = await evaluate('viewProof');
      if (state.error) throw Error(JSON.stringify(state));
      return state.report;
    }, 180000, 'stored-format view and aerial comparisons');
    console.log(results.proof);
  }
  if (captureError) throw captureError;
  results.errors = await evaluate('mirrorErrors');
  assert.deepEqual(results.errors, []);
  assert.deepEqual(results.consoleErrors, []);
  if (clearing) {
    // Release the scene and its device before asking the browser to exit.
    await cdp.call('Target.closeTarget', { targetId });
    await waitFor(async () => !(await cdp.call('Target.getTargets')).targetInfos
      .some(target => target.targetId === targetId), 10000, 'herd scene shutdown');
  }
} catch (error) {
  results.failure = String(error);
  throw error;
} finally {
  await fs.writeFile(path.join(output, 'browser.json'), JSON.stringify(results, null, 2) + '\n');
  if (scene && scene.exitCode === null) process.kill(-scene.pid, 'SIGTERM');
  await log.close();
  await cleanup(chrome, () => ended, cdp, receiver?.server, profile);
}
console.log(path.join(output, 'browser.json'));
