// Hardware Chrome inspection of the gloss row (src/gloss.rs): the stills and the Sun scrub of
// src/gloss_inspect.rs with the original reflection filter and with the filtered chain, written
// in its run layout so package_gloss.py packages either.
//
//   node examples/lighting/gloss_chrome.mjs <new run folder under tmp/>
import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { createServer } from 'node:http';
import fs from 'node:fs/promises';
import path from 'node:path';
import { Cdp, hardware, waitFor, cleanup } from '../../scripts/check_v1_browser.mjs';

const EXTENT = [1920, 1080];
const SETTLE = 24;
// HOURS of src/gloss_inspect.rs: name, Sun elevation, Sun azimuth.
const HOURS = [['noon', 60, 200], ['low', 4, 180], ['twilight', -3, 180], ['twilight-side', -3, 270]];
const ARMS = [['full', 1], ['chain', 0]];
const posArgs = process.argv.slice(2);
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
    assert(/^clear-(scrub-)?(full|chain)\/[a-z0-9-]+\.rgba$/.test(name), `bad file ${name}`);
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
  }, 900000, 'gloss scene URL');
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
  for (const [arm, filter] of ARMS) {
    await fs.mkdir(path.join(output, `clear-${arm}`));
    await fs.mkdir(path.join(output, `clear-scrub-${arm}`));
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
    page.searchParams.set('journey', 'gloss');
    await cdp.call('Page.navigate', { url: page.toString() }, sessionId);
    const drawn = await waitFor(async () => {
      const status = await evaluate(`[document.querySelector('#status')?.textContent,
        document.querySelector('#problems')?.textContent, globalThis.gpuErrors]`);
      assert(!status[1] && !status[2]?.length && !/could not start|failed|unavailable/i.test(status[0]), JSON.stringify(status));
      return /generation \d+ drawn/i.test(status[0]) && status[0];
    }, 120000, 'gloss cooked placements');
    const record = results.arms[arm] = { url: page.toString(), drawn };
    record.adapter = await evaluate('adapterInfo');
    assert.match(record.adapter.vendor, /apple/i);
    assert.match(record.adapter.architecture, /metal/i);
    assert.equal(record.adapter.fallback, false);
    const plan = { arm, filter, upload, settle: SETTLE, hours: HOURS };
    const rows = await evaluate(`(async (plan) => {
      const {arm, filter, upload, settle, hours} = plan;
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
      const out = {fixed: [], scrub: []};
      game.set_quality('atmosphere.reflection filter', filter);
      const sun = (elevation, azimuth) => params({'sun.elevation': elevation, 'sun.azimuth': azimuth});
      game.begin_capture();
      try {
        // Fixed stills: a synthetic 60 Hz clock from the page's current time.
        let clock = performance.now();
        const tick = () => (clock += 1000 / 60);
        let index = 0;
        for (const [name, elevation, azimuth] of hours) {
          sun(elevation, azimuth);
          for (let frame = 0; frame < settle; frame++) await submitted(tick);
          const capture = await submitted(tick);
          save('clear-' + arm + '/' + name + '.rgba', capture);
          out.fixed.push(row(name + '.rgba', capture, index++, 0, 0));
          while (pending.size >= 2) await Promise.race(pending);
        }
        await Promise.all(pending);
        // The scrub of src/gloss_inspect.rs on real page time: 1.5 degrees a submission from day
        // into night and back, holding at each end.
        sun(30, 180);
        for (let frame = 0; frame < settle; frame++) await submitted(() => performance.now());
        const start = performance.now();
        for (let count = 0; count < 180; count++) {
          const step = count % 90;
          sun(30 - 1.5 * Math.min(step, 30) + 1.5 * Math.max(0, Math.min(30, step - 45)), 180);
          const at = performance.now() - start;
          const capture = await submitted(() => performance.now());
          const file = String(count).padStart(4, '0') + '.rgba';
          save('clear-scrub-' + arm + '/' + file, capture);
          out.scrub.push(row(file, capture, count, at, 0));
          while (pending.size >= 4) await Promise.race(pending);
          if (uploadError) throw uploadError;
        }
        await Promise.all(pending);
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
    await ledger(`clear-${arm}`, rows.fixed);
    await ledger(`clear-scrub-${arm}`, rows.scrub);
    record.fixed = rows.fixed;
    record.scrub = rows.scrub;
    record.gpu_errors = await evaluate('gpuErrors');
    record.console_errors = consoleErrors;
    assert.deepEqual(record.gpu_errors, []);
    assert.deepEqual(consoleErrors, []);
    await cdp.call('Target.closeTarget', { targetId });
  }
  const adapter = results.arms.full.adapter;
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
