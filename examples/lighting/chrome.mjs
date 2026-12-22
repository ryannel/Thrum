// Hardware Chrome inspection of the lighting courtyard through the kit page and the T2
// submitted-image tap: the stills and walk of src/inspection.rs, written in its run layout
// so package_inspection.py packages either. Fixed stills step a synthetic 60 Hz clock;
// the walk takes real page time at 30 Hz opportunities.
//
//   node examples/lighting/chrome.mjs <new run folder under tmp/>
import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { createServer } from 'node:http';
import fs from 'node:fs/promises';
import path from 'node:path';
import { Cdp, hardware, waitFor, cleanup } from '../../scripts/check_v1_browser.mjs';

const EXTENT = [1920, 1080];
const SETTLE = 40;
// VIEWS and HOURS of src/inspection.rs.
const VIEWS = [
  ['courtyard', [0.0, 1.7, 15.0], 0.0, 6.0],
  ['red', [-1.0, 1.7, -4.5], 90.0, 24.0],
  ['grey', [-1.0, 1.7, 4.5], 90.0, 24.0],
  ['porch', [0.0, 1.4, -2.5], 0.0, -12.0],
];
const HOURS = [['noon', 60.0, 200.0], ['low', 22.0, 250.0]];

const wp3 = process.argv.includes('--wp3');
const wp4 = process.argv.includes('--wp4');
const posArgs = process.argv.slice(2).filter(arg => arg !== '--wp3' && arg !== '--wp4');
const output = path.resolve(posArgs[0] ?? '');
assert(posArgs[0] && output.startsWith(path.resolve('tmp') + path.sep), 'name a new run folder under tmp/');
await fs.mkdir(output);
const log = await fs.open(path.join(output, 'scene.log'), 'w+');
const scene = spawn('./dev', ['scene', 'examples/lighting', '--web'], {
  env: { ...process.env, THRUM_SCENE_OUTPUT: path.join(output, 'scene'), THRUM_SCENE_WEB_CAPTURE: '1' },
  detached: true,
  stdio: ['ignore', log.fd, log.fd],
});
// The page posts each submitted image here; the path names its file in the run layout.
const receiver = createServer(async (request, response) => {
  response.setHeader('Access-Control-Allow-Origin', '*');
  response.setHeader('Access-Control-Allow-Headers', 'content-type');
  if (request.method === 'OPTIONS') return response.writeHead(204).end();
  try {
    const name = new URL(request.url, 'http://localhost').searchParams.get('file');
    assert(/^(off|screen|on|walk|circle|walk-wet)\/[a-z0-9-]+\.rgba$/.test(name), `bad file ${name}`);
    const chunks = [];
    for await (const chunk of request) chunks.push(chunk);
    const bytes = Buffer.concat(chunks);
    assert.equal(bytes.length, EXTENT[0] * EXTENT[1] * 4, `${name} is not a full frame`);
    await fs.writeFile(path.join(output, name), bytes, { flag: 'wx' });
    response.writeHead(200).end();
  } catch (error) {
    response.writeHead(500).end(String(error));
  }
});
await new Promise(resolve => receiver.listen(0, '127.0.0.1', resolve));
const upload = `http://127.0.0.1:${receiver.address().port}`;
let chrome, cdp, profile, ended = false;
const results = { commit: execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim(), extent: EXTENT, arms: {} };
try {
  const url = await waitFor(async () => {
    const records = await fs.readFile(path.join(output, 'scene.log'), 'utf8');
    if (scene.exitCode !== null) throw Error(records);
    return /SCENE_URL=(\S+)/.exec(records)?.[1];
  }, 900000, 'lighting scene URL');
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
  await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
  cdp = new Cdp(socket);
  results.browser = await cdp.call('Browser.getVersion');
  results.gpu = await cdp.call('SystemInfo.getInfo');
  hardware(results.gpu);
  const armList = wp3 ? ['off', 'on'] : ['off', 'screen'];
  for (const arm of armList) {
    await fs.mkdir(path.join(output, arm));
    if (!wp3 && !wp4 && arm === 'screen') await fs.mkdir(path.join(output, 'walk'));
    if (wp3 && arm === 'on') await fs.mkdir(path.join(output, 'circle'));
    if (wp4 && arm === 'screen') await fs.mkdir(path.join(output, 'walk-wet'));
    const { targetId } = await cdp.call('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await cdp.call('Target.attachToTarget', { targetId, flatten: true });
    const consoleErrors = [];
    cdp.event = packet => {
      if (packet.sessionId === sessionId && packet.method === 'Runtime.consoleAPICalled' && packet.params.type === 'error') {
        consoleErrors.push(packet.params.args.map(item => item.value ?? item.description).join(' '));
      }
    };
    await cdp.call('Runtime.enable', {}, sessionId);
    await cdp.call('Page.enable', {}, sessionId);
    await cdp.call('Page.addScriptToEvaluateOnNewDocument', { source: `
      globalThis.gpuErrors = [];
      globalThis.submits = 0;
      const submit = GPUQueue.prototype.submit;
      GPUQueue.prototype.submit = function(...args) { submits++; return submit.apply(this, args); };
      const request = GPUAdapter.prototype.requestDevice;
      GPUAdapter.prototype.requestDevice = async function(...args) {
        const device = await request.apply(this, args);
        device.addEventListener('uncapturederror', event => gpuErrors.push(event.error.message));
        const info = this.info;
        globalThis.adapterInfo = {vendor: info.vendor, architecture: info.architecture,
          device: info.device, description: info.description, fallback: info.isFallbackAdapter};
        return device;
      };
      // The driver owns the opportunities once the scene has drawn.
      const raf = requestAnimationFrame;
      globalThis.requestAnimationFrame = callback => globalThis.manual ? 0 : raf(callback);
      document.addEventListener('DOMContentLoaded', () => {
        const canvas = document.querySelector('canvas');
        canvas.width = ${EXTENT[0]};
        canvas.height = ${EXTENT[1]};
      });
    ` }, sessionId);
    const evaluate = async (expression, timeoutMs) => {
      const response = await cdp.call('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true }, sessionId, timeoutMs);
      if (response.exceptionDetails) throw Error(response.result?.description ?? JSON.stringify(response.exceptionDetails));
      return response.result.value;
    };
    const page = new URL(url);
    if (wp3) {
      page.searchParams.set('gi', 'screen');
      page.searchParams.set('transmission', arm);
    } else if (wp4) {
      page.searchParams.set('gi', 'screen');
      page.searchParams.set('reflections', arm);
    } else {
      page.searchParams.set('gi', arm);
    }
    await cdp.call('Page.navigate', { url: page.toString() }, sessionId);
    const drawn = await waitFor(async () => {
      const status = await evaluate(`[document.querySelector('#status')?.textContent,
        document.querySelector('#problems')?.textContent, globalThis.gpuErrors]`);
      assert(!status[1] && !status[2]?.length && !/could not start|failed|unavailable/i.test(status[0]), JSON.stringify(status));
      return /generation \d+ drawn/i.test(status[0]) && status[0];
    }, 120000, 'lighting cooked placements');
    const record = results.arms[arm] = { url: page.toString(), drawn };
    record.adapter = await evaluate('adapterInfo');
    assert.match(record.adapter.vendor, /apple/i);
    assert.match(record.adapter.architecture, /metal/i);
    assert.equal(record.adapter.fallback, false);
    record.global_illumination = await evaluate('game.global_illumination_info()');
    if (wp3 || wp4) {
      assert(record.global_illumination.includes('method: Some(Screen)'), record.global_illumination);
    } else {
      assert(record.global_illumination.includes(arm === 'screen' ? 'method: Some(Screen)' : 'requested: Off'),
        record.global_illumination);
    }
    record.ambient_occlusion = JSON.parse(await evaluate('game.ambient_occlusion_info()'));
    record.reflections = await evaluate('game.reflections_info()');
    assert(record.reflections.includes(wp4 && arm === 'screen' ? 'method: Some(Screen)' : 'requested: Off'), record.reflections);
    await fs.writeFile(path.join(output, `${arm}-selection.txt`),
      (wp4 ? record.reflections : record.global_illumination) + '\n');
    const wp4Views = [
      ['wet-strip', [0.0, 1.45, 7.2], 0.0, 10.0],
      ['polished-floor', [-1.4, 1.35, -13.6], 158.0, 12.0],
      ['metal-sphere', [-0.6, 1.25, 4.4], -38.0, 8.0],
    ];
    const wp4Hours = [['noon', 60.0, 200.0], ['low', 22.0, 245.0]];
    const plan = wp3
      ? { wp3: true, wp4: false, arm, upload, settle: SETTLE, shots: [['behind', 18.0, 10.0], ['beside', 22.0, 92.0], ['front', 24.0, 190.0]], circle: arm === 'on' }
      : wp4
        ? { wp3: false, wp4: true, arm, upload, settle: SETTLE, views: wp4Views, hours: wp4Hours, walk: arm === 'screen' }
        : { wp3: false, wp4: false, arm, upload, settle: SETTLE, views: VIEWS, hours: HOURS, walk: arm === 'screen' };
    const rows = await evaluate(`(async (plan) => {
      const {wp3, wp4, arm, upload, settle, views, hours, walk, shots, circle} = plan;
      manual = true;
      const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
      await sleep(100);
      const field = (text, key) => new RegExp(key + '=([^ ]+)').exec(text)?.[1];
      // Duration's Debug form, as the identity carries it.
      const nanos = text => {
        const [, value, unit] = /^([0-9.]+)(ns|µs|ms|s)$/.exec(text);
        return Math.round(Number(value) * {ns: 1, 'µs': 1e3, ms: 1e6, s: 1e9}[unit]);
      };
      const params = values => {
        const refusal = game.apply_params(JSON.stringify(values));
        if (refusal) throw Error(refusal);
      };
      // Drive one opportunity until it submits, then wait for its submitted image.
      const submitted = async (time) => {
        for (let tries = 0; ; tries++) {
          const before = submits;
          game.frame(time());
          if (submits !== before) break;
          if (tries > 600) throw Error('frame was not submitted');
          await sleep(2);
        }
        const deadline = performance.now() + 15000;
        for (;;) {
          game.frame_ready();
          const capture = game.capture();
          if (capture) {
            if (!capture.identity.includes('presented=true')) throw Error('unpresented capture ' + capture.identity);
            return capture;
          }
          if (performance.now() > deadline) throw Error('submitted capture timed out');
          await sleep(1);
        }
      };
      const pending = new Set();
      let uploadError;
      const save = (file, capture) => {
        const work = fetch(upload + '/frame?file=' + file, {method: 'POST', body: capture.rgba})
          .then(async response => { if (!response.ok) throw Error(await response.text()); });
        pending.add(work);
        work.then(() => pending.delete(work), error => { uploadError = error; pending.delete(work); });
      };
      const row = (file, capture, opportunity, scenario, skipped) => ({
        file, opportunity, scenario_ns: Math.round(scenario * 1e6), skipped,
        submission: field(capture.frame, 'submission'), tick: field(capture.frame, 'tick'),
        phase: field(capture.frame, 'alpha'), submitted_elapsed_ns: nanos(field(capture.identity, 'elapsed')),
        identity: capture.identity, frame: capture.frame,
      });
      const out = {fixed: [], walk: []};
      game.begin_capture();
      try {
        // Fixed stills: a synthetic 60 Hz clock from the page's current time.
        let clock = performance.now();
        const tick = () => (clock += 1000 / 60);
        let index = 0;
        if (wp3) {
          for (const [name, elevation, azimuth] of shots) {
            params({'block.distance': 0, 'camera.x': 0.15, 'camera.y': 1.38, 'camera.z': 17.35, 'camera.yaw': 0.0, 'camera.pitch': 2.0,
              'sun.elevation': elevation, 'sun.azimuth': azimuth});
            for (let frame = 0; frame < settle; frame++) await submitted(tick);
            const capture = await submitted(tick);
            const file = name + '.rgba';
            save(arm + '/' + file, capture);
            out.fixed.push(row(file, capture, index++, 0, 0));
            while (pending.size >= 2) await Promise.race(pending);
          }
          await Promise.all(pending);
          if (!circle) return out;
          const center = [-0.25, 1.32, 14.0], radius = 3.25;
          const at = t => {
            const theta = Math.max(0, Math.min(1, t / 6.0)) * Math.PI * 2;
            const x = center[0] + radius * Math.sin(theta);
            const z = center[2] + radius * Math.cos(theta);
            let yaw = ((-theta * 180 / Math.PI) % 360 + 360) % 360;
            if (yaw > 180) yaw -= 360;
            return {'block.distance': 0, 'camera.x': x, 'camera.y': 1.42, 'camera.z': z, 'camera.yaw': yaw,
              'camera.pitch': 2.0, 'sun.elevation': 18.0, 'sun.azimuth': 10.0};
          };
          params(at(0));
          for (let frame = 0; frame < settle; frame++) await submitted(() => performance.now());
          const start = performance.now();
          let last = -1, count = 0;
          for (;;) {
            const seconds = (performance.now() - start) / 1000;
            const opportunity = Math.floor(seconds * 30);
            if (opportunity === last) { await sleep(1); continue; }
            const skipped = opportunity - last - 1;
            last = opportunity;
            const scenario = opportunity / 30;
            params(at(scenario));
            const capture = await submitted(() => performance.now());
            const file = String(count).padStart(4, '0') + '.rgba';
            save('circle/' + file, capture);
            out.walk.push(row(file, capture, opportunity, scenario * 1000, skipped));
            count++;
            while (pending.size >= 4) await Promise.race(pending);
            if (uploadError) throw uploadError;
            if (scenario >= 6) break;
          }
          await Promise.all(pending);
          if (count < 60) throw Error('circle submitted only ' + count + ' frames');
          return out;
        }
        for (const [hour, elevation, azimuth] of hours) {
          for (const [view, [x, y, z], yaw, pitch] of views) {
            params({'block.distance': 0, 'camera.x': x, 'camera.y': y, 'camera.z': z, 'camera.yaw': yaw, 'camera.pitch': pitch,
              'sun.elevation': elevation, 'sun.azimuth': azimuth});
            for (let frame = 0; frame < settle; frame++) await submitted(tick);
            const capture = await submitted(tick);
            const file = view + '-' + hour + '.rgba';
            save(arm + '/' + file, capture);
            out.fixed.push(row(file, capture, index++, 0, 0));
            while (pending.size >= 2) await Promise.race(pending);
          }
        }
        await Promise.all(pending);
        if (!walk) return out;
        // The walk of src/inspection.rs, at the low Sun, on real page time.
        const [, elevation, azimuth] = hours[1];
        const smooth = s => { const u = Math.max(0, Math.min(1, s)); return u * u * (3 - 2 * u); };
        const at = wp4
          ? t => {
              const w = smooth((t - 0.3) / 3.2), turn = smooth((t - 2.2) / 1.8), down = smooth((t - 3.6) / 2.0);
              return {'block.distance': 4.5, 'camera.x': -0.3 + 0.5 * turn, 'camera.y': 1.45, 'camera.z': 7.0 - 5.5 * w,
                'camera.yaw': 24.0 * turn, 'camera.pitch': 10.0 + 38.0 * down, 'sun.elevation': 22.0, 'sun.azimuth': 245.0};
            }
          : t => {
              const w = smooth((t - 0.5) / 4), turn = smooth((t - 3.5) / 2);
              return {'block.distance': 4.5, 'camera.x': -2, 'camera.y': 1.7, 'camera.z': 7 - 11 * w, 'camera.yaw': 35 - 125 * turn,
                'camera.pitch': 12, 'sun.elevation': elevation, 'sun.azimuth': azimuth};
            };
        const walkDir = wp4 ? 'walk-wet/' : 'walk/';
        params(at(0));
        for (let frame = 0; frame < settle; frame++) await submitted(() => performance.now());
        const start = performance.now();
        let last = -1, count = 0;
        for (;;) {
          const seconds = (performance.now() - start) / 1000;
          const opportunity = Math.floor(seconds * 30);
          if (opportunity === last) { await sleep(1); continue; }
          const skipped = opportunity - last - 1;
          last = opportunity;
          const scenario = opportunity / 30;
          params(at(scenario));
          const capture = await submitted(() => performance.now());
          const file = String(count).padStart(4, '0') + '.rgba';
          save(walkDir + file, capture);
          out.walk.push(row(file, capture, opportunity, scenario * 1000, skipped));
          count++;
          while (pending.size >= 4) await Promise.race(pending);
          if (uploadError) throw uploadError;
          if (scenario >= 6) break;
        }
        await Promise.all(pending);
        if (count < 60) throw Error('walk submitted only ' + count + ' frames');
        return out;
      } finally {
        await Promise.allSettled(pending);
        if (uploadError) throw uploadError;
        if (game.capture_omissions()) throw Error(game.capture_omissions() + ' submitted capture omissions');
        game.end_capture();
      }
    })(${JSON.stringify(plan)})`, 600000);
    const ledger = async (folder, list) => {
      const header = 'file,opportunity,scenario_ns,skipped,submission,tick,phase,submitted_elapsed_ns,copy_gpu_ns';
      const lines = list.map(r => [r.file, r.opportunity, r.scenario_ns, r.skipped, r.submission, r.tick, r.phase, r.submitted_elapsed_ns, 0].join(','));
      await fs.writeFile(path.join(output, folder, 'frames.csv'), [header, ...lines].join('\n') + '\n');
    };
    await ledger(arm, rows.fixed);
    if (rows.walk.length) await ledger(wp3 ? 'circle' : wp4 ? 'walk-wet' : 'walk', rows.walk);
    record.fixed = rows.fixed;
    record.walk = rows.walk;
    record.gpu_errors = await evaluate('gpuErrors');
    record.console_errors = consoleErrors;
    assert.deepEqual(record.gpu_errors, []);
    assert.deepEqual(consoleErrors, []);
    await cdp.call('Target.closeTarget', { targetId });
  }
  const adapter = results.arms[wp3 ? 'on' : 'screen'].adapter;
  await fs.writeFile(path.join(output, 'adapter.txt'),
    `${JSON.stringify(adapter)}\nChrome ${results.browser.product}\n` +
    `GPU ${JSON.stringify(results.gpu.gpu.devices.map(device => device.deviceString))}\nExtent: [${EXTENT}]\n`);
} catch (error) {
  results.failure = String(error);
  throw error;
} finally {
  await fs.writeFile(path.join(output, 'browser.json'), JSON.stringify(results, null, 2) + '\n');
  if (scene.exitCode === null) process.kill(-scene.pid, 'SIGTERM');
  await log.close();
  await cleanup(chrome, () => ended, cdp, receiver, profile);
}
console.log(path.join(output, 'browser.json'));
