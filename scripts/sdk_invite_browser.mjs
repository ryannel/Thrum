// Drives headless Chrome pages of a Thrum game for the invite-code proofs (GAME-SDK WP26).
//
// One JSON command per input line; one JSON reply per command on standard output. Every open
// page is stepped at about 60 frames a second in the background, so a seated page keeps playing
// while the proof works elsewhere. Each page appends one compact row per frame to
// <output>/chrome-<name>.jsonl.
//
// Commands: {"do":"open","name","url","context"?} {"do":"until","name","text"?|"seat"?|"scene"?,
// "timeout"?} {"do":"key","name","code"} {"do":"capture","name","file"} {"do":"clipboard","name"}
// {"do":"reload","name"} {"do":"eval","name","expression"} {"do":"close","name"} {"do":"quit"}
import fs from 'node:fs/promises';
import { spawn } from 'node:child_process';
import path from 'node:path';
import readline from 'node:readline';

const [output, profile] = process.argv.slice(2);
const chrome = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const log = await fs.open(path.join(output, 'chrome.log'), 'a');
const child = spawn(chrome, [
  `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--headless=new', '--no-first-run',
  '--no-default-browser-check', '--disable-background-networking', '--window-size=640,425',
  'about:blank',
], { stdio: ['ignore', log.fd, log.fd] });
await log.close();
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

async function waitFor(work, reason, ms = 45000) {
  const end = performance.now() + ms;
  while (performance.now() < end) {
    const result = await work();
    if (result) return result;
    await sleep(25);
  }
  throw new Error(`Timed out waiting for ${reason}`);
}

const connection = await waitFor(async () => {
  if (child.exitCode !== null) throw new Error('Chrome exited');
  return fs.readFile(path.join(profile, 'DevToolsActivePort'), 'utf8').catch(error => {
    if (error.code !== 'ENOENT') throw error;
  });
}, 'Chrome DevTools');
const [port, address] = connection.trim().split('\n');
const socket = new WebSocket(`ws://127.0.0.1:${port}${address}`);
await new Promise((ok, fail) => {
  socket.addEventListener('open', ok, { once: true });
  socket.addEventListener('error', fail, { once: true });
});
const calls = new Map();
let serial = 0;
const driverLog = await fs.open(path.join(output, 'browser-driver.log'), 'a');
const note = text => driverLog.write(`${new Date().toISOString()} ${text}\n`);
socket.addEventListener('message', event => {
  const message = JSON.parse(event.data);
  if (message.method) {
    // A page whose renderer exits stops the proof with the reason, instead of a later timeout.
    const page = [...pages.values()].find(entry => entry.sessionId === message.sessionId);
    if (page && (message.method === 'Inspector.targetCrashed' || message.method === 'Inspector.detached')) {
      page.gone = `${message.method} ${JSON.stringify(message.params ?? {})}`;
      note(`${page.name}: ${page.gone}`);
    }
    if (page && message.method === 'Page.frameNavigated' && !message.params.frame.parentId) {
      note(`${page.name}: navigated ${message.params.frame.url}`);
    }
    return;
  }
  const call = calls.get(message.id);
  if (!call) return;
  clearTimeout(call.timer);
  calls.delete(message.id);
  if (message.error) call.fail(Error(message.error.message));
  else call.ok(message.result);
});
const call = (method, params = {}, sessionId) => new Promise((ok, fail) => {
  const id = ++serial;
  const timer = setTimeout(() => { calls.delete(id); fail(Error(`${method} timed out`)); }, 30000);
  calls.set(id, { ok, fail, timer });
  socket.send(JSON.stringify({ id, method, params, sessionId }));
});

const version = await call('Browser.getVersion');
const gpu = await call('SystemInfo.getInfo');
await fs.writeFile(path.join(output, 'browser-gpu.json'), JSON.stringify({ version, gpu }, null, 2));
if (gpu.gpu.featureStatus.webgpu !== 'enabled') throw new Error('WebGPU is not enabled');

const contexts = new Map();
const pages = new Map();

async function context(name) {
  if (!name) return undefined;
  if (!contexts.has(name)) {
    const { browserContextId } = await call('Target.createBrowserContext', {});
    contexts.set(name, browserContextId);
  }
  return contexts.get(name);
}

function compact(row, time, document) {
  return {
    wall_ms: Date.now(), page_ms: time, document, tick: row.commit_tick, ui_text: row.ui_text,
    match: row.match ?? null,
  };
}

async function start(page) {
  await waitFor(async () => {
    const state = await page.evaluate(`({ready: !!window.thrum, error: document.querySelector('#error')?.textContent})`);
    if (state.error) throw Error(state.error);
    return state.ready;
  }, 'game page');
  page.t = 0;
  await page.evaluate('window.thrumManualTime = 0; window.thrum.visible(true, 0);');
  page.ready = true;
}

async function open(name, url, contextName) {
  const browserContextId = await context(contextName);
  const { targetId } = await call('Target.createTarget', { url: 'about:blank', browserContextId });
  const { sessionId } = await call('Target.attachToTarget', { targetId, flatten: true });
  const run = (method, params = {}) => call(method, params, sessionId);
  const evaluate = async expression => {
    const result = await run('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails));
    return result.result.value;
  };
  const origin = new URL(url).origin;
  await call('Browser.grantPermissions', {
    origin, browserContextId, permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'],
  });
  await run('Page.enable');
  await run('Inspector.enable');
  await run('Page.bringToFront');
  await run('Emulation.setFocusEmulationEnabled', { enabled: true });
  await run('Page.addScriptToEvaluateOnNewDocument', { source: 'window.thrumManual = true;' });
  await run('Emulation.setDeviceMetricsOverride', { width: 640, height: 360, deviceScaleFactor: 1, mobile: false });
  const rows = await fs.open(path.join(output, `chrome-${name}.jsonl`), 'a');
  // `document` counts the page's documents: a reload starts the next, with no rows yet.
  const page = {
    name, targetId, sessionId, run, evaluate, rows, ready: false, t: 0, latest: null, busy: null,
    document: 1, latestWall: 0, gone: null, stepping: null,
  };
  pages.set(name, page);
  await run('Page.navigate', { url });
  await start(page);
  return { opened: name, url: await evaluate('location.href') };
}

async function step(page) {
  // A reload may start while this step waits on the page: a row from the old document must
  // never be counted as the new one's.
  const document = page.document;
  page.t += 1000 / 60;
  const submitted = await page.evaluate(`window.thrumManualTime = ${page.t}; window.thrum.frame(${page.t})`);
  if (!submitted) { page.t -= 1000 / 60; return; }
  const row = await page.evaluate('JSON.parse(window.thrum.witness())');
  if (page.document !== document) return;
  const line = compact(row, page.t, document);
  page.latest = row;
  page.latestWall = line.wall_ms;
  await page.rows.write(JSON.stringify(line) + '\n');
}

let pumping = true;
let pumpError = null;
async function pump() {
  while (pumping) {
    const began = performance.now();
    for (const page of pages.values()) {
      if (!page.ready || page.busy) continue;
      try {
        page.stepping = step(page);
        await page.stepping;
      } catch (error) {
        pumpError = `${page.name}: ${error.message}`;
      } finally {
        page.stepping = null;
      }
    }
    await sleep(Math.max(1, 16 - (performance.now() - began)));
  }
}
const pumpDone = pump();

function matches(row, command) {
  if (!row) return false;
  if (command.text && !row.ui_text.some(text => text.includes(command.text))) return false;
  if (command.seat !== undefined && row.match?.local_seat !== command.seat) return false;
  if (command.seated && (row.match?.local_seat === null || row.match?.local_seat === undefined)) return false;
  if (command.scene && !row.match?.scene_type?.endsWith(command.scene)) return false;
  if (command.here) {
    const own = row.match?.roster?.find(entry => entry.seat === row.match.local_seat);
    if (own?.status !== 'Here') return false;
  }
  return true;
}

async function exclusive(page, work) {
  // Hold the pump off this page while a command needs its frames in order.
  while (page.busy) await sleep(5);
  let release;
  page.busy = new Promise(resolve => { release = resolve; });
  try { return await work(); } finally { page.busy = null; release(); }
}

const handlers = {
  open: command => open(command.name, command.url, command.context),
  async until(command) {
    const page = pages.get(command.name);
    const row = await waitFor(async () => {
      if (pumpError) throw new Error(pumpError);
      if (page.gone) throw new Error(`${page.name}: renderer gone (${page.gone})`);
      return matches(page.latest, command) && page.latest;
    }, JSON.stringify(command), command.timeout ?? 60000);
    return { row, document: page.document, wall_ms: page.latestWall, page_ms: page.t };
  },
  async key(command) {
    const page = pages.get(command.name);
    return exclusive(page, async () => {
      const key = command.code.at(-1).toLowerCase();
      await page.run('Input.dispatchKeyEvent', { type: 'rawKeyDown', code: command.code, key });
      await step(page);
      await page.run('Input.dispatchKeyEvent', { type: 'keyUp', code: command.code, key });
      await step(page);
      return { row: page.latest };
    });
  },
  async capture(command) {
    const page = pages.get(command.name);
    return exclusive(page, async () => {
      await page.evaluate('thrum.capture(); true');
      await step(page);
      const witness = page.latest;
      const image = await waitFor(async () => {
        await step(page);
        return page.evaluate(`(() => {
          const image = thrum.poll();
          if (!image) return null;
          const {pixels, ...record} = image;
          return {record, rgba: Array.from(pixels)};
        })()`);
      }, 'Chrome picture');
      // One picture per session: end it, so the next picture of this tab can start one.
      await page.evaluate('thrum.endCapture(); true');
      await fs.writeFile(command.file, Buffer.from(image.rgba));
      return { record: image.record, witness };
    });
  },
  async clipboard(command) {
    const page = pages.get(command.name);
    return { text: await page.evaluate('navigator.clipboard.readText()') };
  },
  async reload(command) {
    const page = pages.get(command.name);
    return exclusive(page, async () => {
      page.ready = false;
      // Let a pump step already under way finish on the old document first.
      await page.stepping?.catch(() => {});
      const before = page.latest;
      // Rows after this are the next document's: nothing of the old page can answer for it.
      page.document += 1;
      page.latest = null;
      note(`${page.name}: reload into document ${page.document}`);
      // Mark the old document, so only the reloaded one is started.
      await page.evaluate('window.thrumBeforeReload = true');
      await page.run('Page.reload', { ignoreCache: false });
      // The new document may be slow to answer while it loads and compiles the game.
      await waitFor(async () => {
        if (page.gone) throw new Error(`${page.name}: renderer gone after the reload (${page.gone})`);
        try {
          return await page.evaluate('!window.thrumBeforeReload');
        } catch {
          return false;
        }
      }, 'the reloaded document', 120000);
      await start(page);
      pumpError = null;
      return { before, document: page.document, url: await page.evaluate('location.href') };
    });
  },
  async eval(command) {
    const page = pages.get(command.name);
    return { value: await page.evaluate(command.expression) };
  },
  async close(command) {
    const page = pages.get(command.name);
    pages.delete(command.name);
    await page.rows.close();
    await call('Target.closeTarget', { targetId: page.targetId });
    return { closed: command.name };
  },
};

const input = readline.createInterface({ input: process.stdin });
const reply = value => process.stdout.write(JSON.stringify(value) + '\n');
try {
  for await (const line of input) {
    if (!line.trim()) continue;
    const command = JSON.parse(line);
    if (command.do === 'quit') break;
    try {
      reply({ ok: true, ...(await handlers[command.do](command)) });
    } catch (error) {
      reply({ ok: false, error: error.message, latest: pages.get(command.name)?.latest ?? null });
    }
  }
} finally {
  pumping = false;
  await pumpDone;
  for (const page of pages.values()) await page.rows.close();
  socket.close();
  child.kill();
  if (child.exitCode === null && child.signalCode === null) await new Promise(resolve => child.once('exit', resolve));
}
