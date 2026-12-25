// Opens exported games in Chrome for scripts/exported_pages.py: a work folder, then each page's kind and its folder.
import { spawn } from 'node:child_process';
import fs from 'node:fs/promises';
import path from 'node:path';
import { Cdp, decodePng, serve, waitFor } from './check_v1_browser.mjs';

const CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.wasm': 'application/wasm', '.json': 'application/json' };
const [WIDTH, HEIGHT] = [640, 400];
const [work, ...asked] = process.argv.slice(2);
const pause = ms => new Promise(resolve => setTimeout(resolve, ms));

// Whatever the page connects to its speakers also reaches an analyser, which keeps the loudest sample there was.
const listen = `(() => {
  const connect = AudioNode.prototype.connect;
  AudioNode.prototype.connect = function (to, ...rest) {
    if (to instanceof AudioDestinationNode) {
      const ear = this.context.createAnalyser();
      ear.fftSize = 32768;
      connect.call(this, ear);
      const heard = window.heard = { peak: 0, context: this.context };
      const samples = new Float32Array(ear.fftSize);
      setInterval(() => {
        ear.getFloatTimeDomainData(samples);
        for (const sample of samples) heard.peak = Math.max(heard.peak, Math.abs(sample));
      }, 100);
    }
    return connect.call(this, to, ...rest);
  };
})()`;

class Page {
  constructor(cdp, sessionId) { Object.assign(this, { cdp, sessionId }); }
  call(method, params = {}) { return this.cdp.call(method, params, this.sessionId, 60000); }
  async read(expression) {
    const { result, exceptionDetails } = await this.call('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  }
  async press(code, key, ms) {
    const event = { code, key, windowsVirtualKeyCode: key.toUpperCase().charCodeAt(0) };
    await this.call('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...event });
    await pause(ms);
    await this.call('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
  }
  /// What the page shows: the red, green and blue of a place.
  async picture(name) {
    const { data } = await this.call('Page.captureScreenshot', { format: 'png' });
    const png = Buffer.from(data, 'base64');
    await fs.writeFile(path.join(work, `${name}.png`), png);
    const { rgba } = decodePng(png);
    return (x, y) => rgba.subarray((y * WIDTH + x) * 4, (y * WIDTH + x) * 4 + 3);
  }
  async started() {
    await waitFor(async () => {
      const error = await this.read(`document.querySelector('#error')?.textContent || window.thrumSoundError || ''`);
      if (error) throw new Error(`the page says: ${error}`);
      if (await this.read('Boolean(window.faults?.length)')) throw new Error('the game did not start');
      return this.read('Boolean(window.thrum)');
    }, 120000, 'the game to start').catch(async error => {
      const told = await this.read(`document.querySelector('#loading')?.innerText ?? ''`);
      throw new Error(`${error.message}. The page shows "${told.trim()}", and its console ${JSON.stringify(await this.read('window.faults'))}`);
    });
    // The page's own cover is gone, and the first pictures are drawn.
    await pause(2000);
  }
}

/// The pixels a picture has of something: how many, and their middle.
function found(picture, is, [left, top, right, bottom] = [0, 0, WIDTH, HEIGHT]) {
  let [count, x, y] = [0, 0, 0];
  for (let row = top; row < bottom; row++) {
    for (let column = left; column < right; column++) {
      if (is(picture(column, row))) { count++; x += column; y += row; }
    }
  }
  return { count, x: x / count, y: y / count };
}

const CHECKS = {
  async '2d'(page) {
    // The ship is teal and white, and nothing else is as bright.
    const ship = async name => found(await page.picture(name), ([, green]) => green > 140);
    const before = await ship('2d-before');
    if (before.count < 100 || before.count > 20000) throw new Error(`the ship is not drawn: ${before.count} pixels are hers`);
    await page.press('KeyD', 'd', 500);
    const after = await ship('2d-after');
    if (!(after.x > before.x + 40) || Math.abs(after.y - before.y) > 4) {
      throw new Error(`D did not steer the ship: it was at ${before.x}, ${before.y} and is at ${after.x}, ${after.y}`);
    }
    return `the ship is drawn, and D takes it from ${before.x.toFixed()} to ${after.x.toFixed()} across`;
  },
  async '3d'(page) {
    // Her cloak is the one deep teal thing in the middle of the picture, over a rose terrace and sand.
    const picture = await page.picture('3d-person');
    const cloak = found(picture, ([red, green, blue]) => green > red * 1.4 && blue > red * 1.3 && green < 140, [270, 130, 370, 300]);
    if (cloak.count < 150) throw new Error(`the person is not drawn: ${cloak.count} pixels are her cloak`);
    // A key the game does not use opens the sound, as a player's first one does. Nothing plays yet.
    await page.press('KeyP', 'p', 0);
    await waitFor(() => page.read(`window.heard?.context.state === 'running'`), 20000, 'the page to connect a sound to its speakers at the first key');
    await pause(1500);
    const before = await page.read('window.heard.peak');
    if (before > 1e-4) throw new Error(`the page made a sound of ${before} before the player did anything`);
    await page.press('Space', ' ', 200);
    await waitFor(() => page.read('window.heard.peak > 0.01'), 10000, 'the jump to be heard, and the page stayed silent');
    return `the person is drawn, ${cloak.count} pixels of her cloak, and the page is silent until she jumps`;
  },
};

async function site(folder) {
  const files = new Map();
  for (const name of await fs.readdir(folder, { recursive: true })) {
    const file = path.join(folder, name);
    if ((await fs.stat(file)).isFile()) {
      files.set(`/${name}`, { type: TYPES[path.extname(name)] ?? 'application/octet-stream', bytes: await fs.readFile(file) });
    }
  }
  return serve(files);
}

const profile = path.join(work, 'chrome-profile');
await fs.rm(profile, { recursive: true, force: true });
const log = await fs.open(path.join(work, 'chrome.log'), 'w');
const chrome = spawn(CHROME, [`--user-data-dir=${profile}`, '--remote-debugging-port=0', '--headless=new',
  '--mute-audio', '--no-first-run', '--no-default-browser-check', '--disable-background-networking',
  '--disable-component-update', `--window-size=${WIDTH},${HEIGHT}`, 'about:blank'], { stdio: ['ignore', log.fd, log.fd] });
const ended = new Promise(resolve => chrome.once('exit', resolve));
process.once('SIGTERM', () => { chrome.kill('SIGKILL'); process.exit(1); });
const sites = [];

try {
  const [port, address] = await waitFor(async () => {
    if (chrome.exitCode !== null) throw new Error('Chrome ended before it opened');
    const text = await fs.readFile(path.join(profile, 'DevToolsActivePort'), 'utf8').catch(() => '');
    return text.includes('\n') && text.trim().split('\n');
  }, 60000, 'Chrome to open');
  const socket = new WebSocket(`ws://127.0.0.1:${port}${address}`);
  await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
  const cdp = new Cdp(socket);
  for (let at = 0; at < asked.length; at += 2) {
    const [kind, folder] = asked.slice(at);
    const served = await site(folder);
    sites.push(served);
    const { targetId } = await cdp.call('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await cdp.call('Target.attachToTarget', { targetId, flatten: true });
    const page = new Page(cdp, sessionId);
    await page.call('Emulation.setDeviceMetricsOverride', { width: WIDTH, height: HEIGHT, deviceScaleFactor: 1, mobile: false });
    await page.call('Page.enable');
    await page.call('Page.addScriptToEvaluateOnNewDocument', { source: `${listen};
      window.faults = [];
      const say = console.error;
      console.error = (...words) => { window.faults.push(words.join(' ')); say(...words); };
      addEventListener('error', event => window.faults.push(event.message));
      addEventListener('unhandledrejection', event => window.faults.push(String(event.reason)));` });
    await page.call('Page.navigate', { url: `${served.origin}/` });
    await page.started();
    const shown = await CHECKS[kind](page);
    const faults = await page.read('window.faults');
    if (faults.length) throw new Error(`${kind}: the page's console says: ${faults.join('; ')}`);
    console.log(`${kind}: ${shown}`);
    await cdp.call('Target.closeTarget', { targetId });
  }
  await cdp.call('Browser.close').catch(() => {});
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
} finally {
  const kill = setTimeout(() => chrome.kill('SIGKILL'), 5000);
  chrome.kill();
  await ended;
  clearTimeout(kill);
  await log.close();
  await fs.rm(profile, { recursive: true, force: true, maxRetries: 5 });
  for (const { server } of sites) { server.close(); server.closeAllConnections(); }
}
