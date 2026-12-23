// What the release page's browser proofs share: building a scene's release folder, a plain static
// server, and an owned Chrome on hardware WebGPU. check_release_page.mjs and
// record_release_page.mjs use it.
import fs from 'node:fs/promises';
import http from 'node:http';
import path from 'node:path';
import zlib from 'node:zlib';
import { createHash } from 'node:crypto';
import { execFile, spawn } from 'node:child_process';
import { promisify } from 'node:util';

export const exec = promisify(execFile);
export const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
export const assert = (ok, message) => {
  if (!ok) throw Error(message);
};

export async function until(ask, label, limit = 60000) {
  for (const end = Date.now() + limit; Date.now() < end; await delay(50)) {
    const answer = await ask();
    if (answer) return answer;
  }
  throw Error(`timed out waiting for ${label}`);
}

/** The scenes the proofs open. Each has a description beside its poster and film. */
export const SCENES = {
  starter: { folder: 'examples/starter', description: 'tests/fixtures/platform-runtime-web/starter/release.json' },
  water: { folder: 'examples/water', description: 'tests/fixtures/platform-runtime-web/water/release.json' },
  ring: { folder: 'examples/release-page', description: 'examples/release-page/release/release.json' },
};

const COOK = path.resolve(process.env.CARGO_TARGET_DIR ?? 'target', 'release/thrum-cook');

/** Build a scene with the documented command, and stop it once its Wasm and store are there. */
export async function buildScene(name, output) {
  const log = path.join(output, 'build.log');
  await fs.mkdir(output, { recursive: true });
  const file = await fs.open(log, 'w');
  const command = spawn('./dev', ['scene', SCENES[name].folder, '--web'], {
    env: { ...process.env, THRUM_SCENE_OUTPUT: output }, stdio: ['ignore', file.fd, file.fd], detached: true,
  });
  const ended = new Promise(resolve => command.on('exit', resolve));
  try {
    await until(async () => {
      const text = await fs.readFile(log, 'utf8');
      assert(command.exitCode === null, `building ${name} failed: ${text.slice(-2000)}`);
      return text.includes('SCENE_URL=');
    }, `${name} to build`, 25 * 60000);
  } finally {
    try {
      process.kill(-command.pid, 'SIGINT');
    } catch { /* it has already ended */ }
    await ended;
    await file.close();
  }
}

/** Make a scene's release folder from its built files and answer its size list. */
export async function releaseFolder(name, { built, store = path.join(built, 'store'), web = path.join(built, 'web'), output }) {
  await exec(COOK, ['release-folder', path.resolve(SCENES[name].description), web, output, '--store', store]);
  return sizeList(output);
}

export async function sizeList(folder) {
  const index = await fs.readFile(path.join(folder, 'index.html'), 'utf8');
  const page = JSON.parse(/<script id="release" type="application\/json">(.*)<\/script>/.exec(index)[1]);
  const poster = /<img id="poster" src="(?:\.\.\/)*([^"]*)"/.exec(index)[1];
  return { page, poster, ...JSON.parse(await fs.readFile(path.join(folder, page.sizes), 'utf8')) };
}

/** Cook a scene's assets again with its plain white texture tinted, into a copy of its store. */
export async function recook(name, built, work) {
  const [assets, store] = ['assets', 'store'].map(each => path.join(work, each));
  await fs.cp(path.join(SCENES[name].folder, 'assets'), assets, { recursive: true });
  await fs.cp(path.join(built, 'store'), store, { recursive: true });
  await fs.writeFile(path.join(assets, 'textures/white.png'), tintedPng());
  await exec(COOK, ['cook', assets, store]);
  return store;
}

function tintedPng() {
  const side = 4;
  const chunk = (type, body) => {
    const named = Buffer.concat([Buffer.from(type), body]);
    const [length, check] = [Buffer.alloc(4), Buffer.alloc(4)];
    length.writeUInt32BE(body.length);
    check.writeUInt32BE(zlib.crc32(named));
    return Buffer.concat([length, named, check]);
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(side, 0);
  header.writeUInt32BE(side, 4);
  header.set([8, 2], 8);
  const row = Buffer.from([0, ...Array(side).fill([255, 236, 214]).flat()]);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', header),
    chunk('IDAT', zlib.deflateSync(Buffer.concat(Array(side).fill(row)))), chunk('IEND', Buffer.alloc(0))]);
}

const TYPES = {
  html: 'text/html; charset=utf-8', js: 'text/javascript', json: 'application/json', wasm: 'application/wasm',
  jpg: 'image/jpeg', mp4: 'video/mp4',
};

/**
 * A plain static server for one folder under /demos/<name>/. It ignores queries, sends an ETag and
 * no date, and with `lifetime` gives every file but index.html a year. `missing` holds paths it
 * answers with 404, `rate` slows all its bodies to that many bytes a second, and `log` keeps each
 * request.
 */
export async function serve(name, folder, { lifetime = false, rate } = {}) {
  const site = { folder, log: [], missing: new Set(), rate };
  const prefix = `/demos/${name}/`;
  let free = 0;
  const server = http.createServer(async (request, response) => {
    const address = new URL(request.url, 'http://host').pathname;
    const file = address.startsWith(prefix) ? decodeURIComponent(address.slice(prefix.length)) || 'index.html' : undefined;
    const entry = { path: file ?? address, at: Date.now(), status: 404, bytes: 0 };
    site.log.push(entry);
    let body;
    if (file && !file.includes('..') && !site.missing.has(file)) {
      body = await fs.readFile(path.join(site.folder, file)).catch(() => undefined);
    }
    if (!body) return response.writeHead(404).end();
    const headers = {
      ETag: `"${createHash('sha256').update(body).digest('hex').slice(0, 24)}"`,
      'Content-Type': TYPES[file.split('.').at(-1)] ?? 'application/octet-stream',
      ...(lifetime && file !== 'index.html' ? { 'Cache-Control': 'max-age=31536000' } : {}),
    };
    if (request.headers['if-none-match'] === headers.ETag) {
      entry.status = 304;
      return response.writeHead(304, headers).end();
    }
    let status = 200;
    const range = /^bytes=(\d+)-(\d*)$/.exec(request.headers.range ?? '');
    if (range) {
      const last = range[2] ? Number(range[2]) : body.length - 1;
      headers['Content-Range'] = `bytes ${range[1]}-${last}/${body.length}`;
      body = body.subarray(Number(range[1]), last + 1);
      status = 206;
    }
    entry.status = status;
    response.writeHead(status, { ...headers, 'Content-Length': body.length });
    const step = site.rate ? Math.ceil(site.rate / 50) : body.length;
    for (let from = 0; from < body.length && !response.destroyed; from += step) {
      const part = body.subarray(from, from + step);
      if (site.rate) {
        // One line's worth of bytes for every request together, as a slow connection has.
        free = Math.max(free, Date.now()) + (part.length / site.rate) * 1000;
        await delay(free - Date.now());
      }
      response.write(part);
      entry.bytes += part.length;
    }
    entry.done = Date.now();
    response.end();
  });
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  site.url = `http://127.0.0.1:${server.address().port}${prefix}`;
  site.close = () => {
    server.closeAllConnections();
    return new Promise(resolve => server.close(resolve));
  };
  return site;
}

/** An owned headless Chrome with a cache of its own, refused unless WebGPU has hardware. */
export async function openChrome(profile, { width = 1280, height = 800, scale = 1 } = {}) {
  await fs.mkdir(profile, { recursive: true });
  const chrome = spawn('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', [
    `--user-data-dir=${profile}`, '--headless=new', '--remote-debugging-port=0', '--no-first-run',
    '--no-default-browser-check', `--window-size=${width},${height}`, 'about:blank',
  ], { stdio: 'ignore' });
  const ended = new Promise(resolve => chrome.on('exit', resolve));
  const close = async () => {
    chrome.kill();
    await ended;
  };
  try {
    const [port, target] = await until(async () => {
      const text = await fs.readFile(path.join(profile, 'DevToolsActivePort'), 'utf8').catch(() => '');
      return text.includes('/') && text.trim().split('\n');
    }, 'Chrome', 20000);
    const cdp = await connect(`ws://127.0.0.1:${port}${target}`);
    const { gpu } = await cdp.call('SystemInfo.getInfo');
    const devices = JSON.stringify(gpu.devices);
    assert(gpu.featureStatus.webgpu === 'enabled' && !/swiftshader|llvmpipe|software/i.test(devices), `hardware WebGPU is required: ${devices}`);
    return { cdp, close, viewport: { width, height, scale } };
  } catch (error) {
    await close();
    throw error;
  }
}

async function connect(address) {
  const socket = new WebSocket(address);
  await new Promise((resolve, reject) => Object.assign(socket, { onopen: resolve, onerror: reject }));
  const waiting = new Map();
  const listeners = new Set();
  let next = 0;
  socket.onmessage = ({ data }) => {
    const packet = JSON.parse(data);
    if (!packet.id) return listeners.forEach(listener => listener(packet));
    const { resolve, reject } = waiting.get(packet.id);
    waiting.delete(packet.id);
    if (packet.error) reject(Error(JSON.stringify(packet.error)));
    else resolve(packet.result);
  };
  return {
    listeners,
    call: (method, params = {}, sessionId) => new Promise((resolve, reject) => {
      waiting.set(++next, { resolve, reject });
      socket.send(JSON.stringify({ id: next, method, params, ...(sessionId ? { sessionId } : {}) }));
    }),
  };
}

// Counts the pictures a page submits, and keeps its devices for a test that loses one.
const WITNESS = `
  globalThis.__submits = 0;
  globalThis.__devices = [];
  if (globalThis.GPUQueue) {
    const submit = GPUQueue.prototype.submit;
    GPUQueue.prototype.submit = function (...work) { __submits++; return submit.apply(this, work); };
    const request = GPUAdapter.prototype.requestDevice;
    GPUAdapter.prototype.requestDevice = async function (...asked) {
      const device = await request.apply(this, asked);
      __devices.push(device);
      return device;
    };
  }`;

/** One tab. `before` is script run ahead of the page's own, on every load. */
export async function openTab({ cdp, viewport }, before = '') {
  const { targetId } = await cdp.call('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await cdp.call('Target.attachToTarget', { targetId, flatten: true });
  const call = (method, params) => cdp.call(method, params, sessionId);
  const problems = [];
  const listen = (method, action) => cdp.listeners.add(packet => {
    if (packet.sessionId === sessionId && packet.method === method) action(packet.params);
  });
  listen('Runtime.exceptionThrown', ({ exceptionDetails: each }) => problems.push(each.exception?.description ?? each.text));
  listen('Runtime.consoleAPICalled', ({ type, args }) => {
    if (type === 'error') problems.push(args.map(each => each.description ?? each.value).join(' '));
  });
  await call('Page.enable');
  await call('Runtime.enable');
  const { width, height, scale } = viewport;
  await call('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: scale, mobile: width < 600 });
  await call('Page.addScriptToEvaluateOnNewDocument', { source: `${WITNESS}\n${before}` });
  const evaluate = async expression => {
    const answer = await call('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (answer.exceptionDetails) throw Error(JSON.stringify(answer.exceptionDetails));
    return answer.result.value;
  };
  const tab = {
    call, evaluate, listen, problems,
    state: () => evaluate('document.querySelector("#stage")?.dataset.state'),
    text: () => evaluate('document.querySelector("#status")?.textContent'),
    async reach(state, limit) {
      return until(async () => {
        const now = await tab.state();
        if (now !== state && ['failed', 'unavailable'].includes(now)) {
          throw Error(`the page is ${now}: ${await tab.text()} ${problems.join('\n')}`);
        }
        return now === state;
      }, `the page to be ${state}: ${problems}`, limit);
    },
    async click(selector) {
      const at = await evaluate(`(() => { const r = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
      for (const type of ['mousePressed', 'mouseReleased']) {
        await call('Input.dispatchMouseEvent', { type, x: at[0], y: at[1], button: 'left', clickCount: 1 });
      }
    },
    async start() {
      await tab.reach('ready');
      await tab.click('#start');
    },
    screenshot: async () => Buffer.from((await call('Page.captureScreenshot', { format: 'png' })).data, 'base64'),
    close: () => cdp.call('Target.closeTarget', { targetId }),
  };
  return tab;
}
