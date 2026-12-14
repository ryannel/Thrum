// Record WP4.5 paired skinning cost rows (vertex vs compute-once) in hardware Chrome WebGPU.
import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { Cdp, hardware, waitFor, cleanup } from './check_v1_browser.mjs';

const args = process.argv.slice(2);
const flag = name => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : null;
};
const take = flag('--take');
const output = path.resolve(flag('--output') ?? `tmp/wp4-chrome-${take}-${Date.now()}`);
const served = flag('--url') ?? process.env.THRUM_MIRROR_URL;
assert(take === 'views' || take === 'herd', 'usage: --take views|herd --output DIR [--url URL]');
await fs.mkdir(output, { recursive: true });

const EXTENT = [1280, 720];
const SAMPLES = 72;
const CHROME_QUANTIZED_TIMER_NS = 100_000.0;

const log = await fs.open(path.join(output, 'scene.log'), 'w+');
const scene = served ? null : spawn('./dev', ['scene', 'examples/clearing', '--web'], {
  env: { ...process.env, THRUM_SCENE_OUTPUT: output, THRUM_SCENE_WEB_CAPTURE: '1' },
  detached: true,
  stdio: ['ignore', log.fd, log.fd],
});

const loadSamples = [];
const loadTimer = setInterval(() => {
  loadSamples.push({ monotonic_ns: Number(process.hrtime.bigint()), load_1_5_15: os.loadavg() });
}, 150);
loadSamples.push({ monotonic_ns: Number(process.hrtime.bigint()), load_1_5_15: os.loadavg() });

let chrome, cdp, profile, ended = false;
try {
  const baseUrl = served ?? await waitFor(async () => {
    const text = await fs.readFile(path.join(output, 'scene.log'), 'utf8');
    if (scene.exitCode !== null) throw Error(text);
    return /SCENE_URL=(\S+)/.exec(text)?.[1];
  }, 600000, 'clearing scene URL');

  const sha = bytes => createHash('sha256').update(bytes).digest('hex');
  const config = await fetch(new URL('config.json', baseUrl)).then(r => r.json());
  const wasmSha = sha(Buffer.from(await fetch(new URL('scene_bg.wasm', baseUrl)).then(r => r.arrayBuffer())));
  const headSha = sha(Buffer.from(await fetch(new URL('/head', config.store)).then(r => r.arrayBuffer())));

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
  const browser = await cdp.call('Browser.getVersion');
  const gpu = await cdp.call('SystemInfo.getInfo');
  hardware(gpu);

  let adapterInfo = null;
  let timerPeriodNs = 0;

  const runArm = async (armName, skinningParam) => {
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
      globalThis.mirrorErrors = [];
      const request = GPUAdapter.prototype.requestDevice;
      GPUAdapter.prototype.requestDevice = async function(...args) {
        const device = await request.apply(this, args);
        device.addEventListener('uncapturederror', event => mirrorErrors.push(event.error.message));
        const info = this.info;
        globalThis.mirrorAdapter = {
          vendor: info.vendor,
          architecture: info.architecture,
          device: info.device,
          description: info.description,
          fallback: info.isFallbackAdapter,
        };
        return device;
      };
      const raf = requestAnimationFrame;
      globalThis.requestAnimationFrame = callback => globalThis.mirrorManual ? 0 : raf(callback);
      document.addEventListener('DOMContentLoaded', () => {
        const canvas = document.querySelector('canvas');
        canvas.width = ${EXTENT[0]};
        canvas.height = ${EXTENT[1]};
      });
    ` }, sessionId);

    const evaluate = async (expression, timeoutMs = 120000) => {
      const response = await cdp.call('Runtime.evaluate', {
        expression, returnByValue: true, awaitPromise: true,
      }, sessionId, timeoutMs);
      if (response.exceptionDetails) {
        throw Error(
          response.exceptionDetails.exception?.description
            ?? response.result?.description
            ?? JSON.stringify(response.exceptionDetails),
        );
      }
      return response.result.value;
    };

    const navUrl = new URL(baseUrl);
    navUrl.searchParams.set(take, '1');
    navUrl.searchParams.set('isolate', '1');
    navUrl.searchParams.set('skinning', skinningParam);
    await cdp.call('Page.navigate', { url: navUrl.toString() }, sessionId);

    await waitFor(async () => {
      const status = await evaluate(`[document.querySelector('#status')?.textContent,
        document.querySelector('#problems')?.textContent, globalThis.mirrorErrors]`);
      assert(!status[1] && !status[2]?.length && !/could not start|failed|unavailable/i.test(status[0]), JSON.stringify(status));
      return /generation \d+ drawn/i.test(status[0]) && status[0];
    }, 120000, `${take} ${armName} cooked placements`);

    adapterInfo = await evaluate('mirrorAdapter');
    assert.match(adapterInfo.vendor, /apple/i);
    assert.equal(adapterInfo.fallback, false);

    const rows = await evaluate(`(async () => {
      mirrorManual = true;
      const sleep = ms => new Promise(r => setTimeout(r, ms));
      await sleep(100);
      while (!game.frame_ready()) await sleep(4);
      game.set_timing_requested(true);
      const params = values => {
        const refusal = game.apply_params(JSON.stringify(values));
        if (refusal) throw Error(refusal);
      };
      const waitSubmission = async target => {
        const deadline = performance.now() + 10000;
        while (performance.now() < deadline) {
          game.frame_ready();
          const info = JSON.parse(game.timing_info());
          if (info.submission >= target && info.gpu_passes) return info;
          await sleep(2);
        }
        throw Error('timed out waiting for GPU timing on submission ' + target + '; last=' + game.timing_info() + ' frame=' + game.frame_info());
      };
      const stepFixed = async t => {
        params({'clearing.shot': 0, 'clearing.sample': t});
        while (!game.frame_ready()) await sleep(2);
        const before = Number((game.frame_info().match(/submission=([0-9]+)/) || [0,0])[1]);
        const cpuStart = performance.now();
        game.frame(performance.now());
        const cpuMs = performance.now() - cpuStart;
        const after = Number((game.frame_info().match(/submission=([0-9]+)/) || [0,0])[1]);
        if (after <= before) return null;
        const info = await waitSubmission(after);
        info.wall_cpu_ms = cpuMs;
        return info;
      };
      const from = 1.0;
      for (let before = 3; before >= 1; before--) {
        let res = null;
        while (!res) res = await stepFixed(from - before / 60.0);
      }
      const out = [];
      for (let s = 0; s < ${SAMPLES}; s++) {
        const t = from + s / 60.0;
        let info = null;
        while (!info) info = await stepFixed(t);
        out.push({ sample: s, seconds: t, info });
      }
      return out;
    })()`, 180000);

    assert.equal(consoleErrors.length, 0, `console errors: ${consoleErrors.join('; ')}`);
    await cdp.call('Target.closeTarget', { targetId });

    const header = 'sample,seconds,submission,skinning_path,skin_compute_dispatches,instances,views,joints,sampled_joints,near,mid,far,main_draws,secondary_draws,main_shadow_draws,secondary_shadow_draws,skinning_pass_gpu_ns,skinned_draws_gpu_ns,frame_gpu_ns,frame_cpu_ns,animation_cpu_ns,timer_resolution_ns,palette_bytes,record_bytes';
    const lines = [header];
    for (const { sample, seconds, info } of rows) {
      const a = info.animation;
      const passes = info.gpu_passes ?? {};
      timerPeriodNs = info.timestamp_period_ns ?? 0;
      const timerRes = Math.max(timerPeriodNs, CHROME_QUANTIZED_TIMER_NS);
      let skinningPassNs = 0;
      let skinnedDrawsNs = 0;
      for (const [name, ns] of Object.entries(passes)) {
        if (name.includes('contribution compute')) skinningPassNs += ns;
        if (
          name.endsWith('skinned draw') ||
          (a.secondary_draws > 0 && name.includes('secondary view opaque')) ||
          (a.main_shadow_draws > 0 && (name.includes('Sun shadow') || name.includes('air shadow heights'))) ||
          (a.secondary_shadow_draws > 0 && name.includes('secondary view Sun cascade'))
        ) {
          skinnedDrawsNs += ns;
        }
      }
      const views = (a.main_draws > 0 ? 1 : 0) + (a.secondary_draws > 0 ? 1 : 0)
        + (a.main_shadow_draws > 0 ? 1 : 0) + (a.secondary_shadow_draws > 0 ? 1 : 0);
      const frameCpuNs = Math.round(((info.frame_cpu_ms && info.frame_cpu_ms > 0) ? info.frame_cpu_ms : info.wall_cpu_ms) * 1e6);
      lines.push([
        sample, seconds, info.submission, a.skinning_path, a.skin_compute_dispatches,
        a.instances, views, a.joints, a.sampled_joints, a.near, a.mid, a.far,
        a.main_draws, a.secondary_draws, a.main_shadow_draws, a.secondary_shadow_draws,
        skinningPassNs, skinnedDrawsNs, info.gpu_sum_ns ?? 0, frameCpuNs, 0,
        timerRes, a.palette_bytes, a.record_bytes,
      ].join(','));
    }
    await fs.writeFile(path.join(output, `${armName}.csv`), lines.join('\n') + '\n');
  };

  await runArm('vertex', 'vertex');
  await runArm('compute_once', 'force-compute-once');

  const timerRes = Math.max(timerPeriodNs, CHROME_QUANTIZED_TIMER_NS);
  const adapterText = [
    `Adapter: Chrome WebGPU (${adapterInfo.vendor} / ${adapterInfo.architecture}, backend: BrowserWebGpu)`,
    `Browser: ${browser.product} ${browser.revision}`,
    `Viewport: ${EXTENT[0]}x${EXTENT[1]}`,
    `TimerResolutionNs: ${timerRes} (WebGPU quantized 100us; timestamp_period_ns=${timerPeriodNs})`,
    `Mode: WP4 skinning pair (${take}), hardware Chrome WebGPU, capture off`,
  ].join('\n') + '\n';
  await fs.writeFile(path.join(output, 'adapter.txt'), adapterText);

  clearInterval(loadTimer);
  loadSamples.push({ monotonic_ns: Number(process.hrtime.bigint()), load_1_5_15: os.loadavg() });

  const fileSha = async name => sha(await fs.readFile(path.join(output, name)));
  const record = {
    build: execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim(),
    binary_sha256: wasmSha,
    store_head_sha256: headSha,
    system: `${os.platform()}-${os.release()}-${os.arch()}`,
    logical_cpus: os.cpus().length,
    concurrent_load: loadSamples,
    inputs: {
      'adapter.txt': await fileSha('adapter.txt'),
      'vertex.csv': await fileSha('vertex.csv'),
      'compute_once.csv': await fileSha('compute_once.csv'),
    },
  };
  await fs.writeFile(path.join(output, 'run.json'), JSON.stringify(record, null, 2) + '\n');
  console.log(`Recorded Chrome WebGPU WP4 ${take} pair to ${output}`);
} finally {
  clearInterval(loadTimer);
  try { cdp?.close(); } catch {}
  if (chrome && !ended) {
    chrome.kill('SIGKILL');
  }
  if (profile) await fs.rm(profile, { recursive: true, force: true }).catch(() => {});
  await log.close();
}
process.exit(0);
