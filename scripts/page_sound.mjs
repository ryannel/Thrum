// Listens to a game's page in Chrome: scripts/page_sound.py gives the exported page's folder and a work folder.
import { spawn } from 'node:child_process';
import fs from 'node:fs/promises';
import path from 'node:path';
import { Cdp, serve, waitFor } from './check_v1_browser.mjs';

const CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const [folder, work] = process.argv.slice(2);
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.wasm': 'application/wasm', '.json': 'application/json' };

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

const files = new Map();
for (const name of await fs.readdir(folder, { recursive: true })) {
  const file = path.join(folder, name);
  if ((await fs.stat(file)).isFile()) {
    files.set(`/${name}`, { type: TYPES[path.extname(name)] ?? 'application/octet-stream', bytes: await fs.readFile(file) });
  }
}
const site = await serve(files);
const profile = path.join(work, 'chrome-profile');
await fs.rm(profile, { recursive: true, force: true });
const log = await fs.open(path.join(work, 'chrome.log'), 'w');
const chrome = spawn(CHROME, [`--user-data-dir=${profile}`, '--remote-debugging-port=0', '--headless=new',
  '--mute-audio', '--no-first-run', '--no-default-browser-check', '--disable-background-networking',
  '--disable-component-update', '--window-size=640,400', 'about:blank'], { stdio: ['ignore', log.fd, log.fd] });
const ended = new Promise(resolve => chrome.once('exit', resolve));
process.once('SIGTERM', () => { chrome.kill('SIGKILL'); process.exit(1); });

try {
  const [port, address] = await waitFor(async () => {
    if (chrome.exitCode !== null) throw new Error('Chrome ended before it opened');
    const text = await fs.readFile(path.join(profile, 'DevToolsActivePort'), 'utf8').catch(() => '');
    return text.includes('\n') && text.trim().split('\n');
  }, 60000, 'Chrome to open');
  const socket = new WebSocket(`ws://127.0.0.1:${port}${address}`);
  await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
  const cdp = new Cdp(socket);
  const { targetId } = await cdp.call('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await cdp.call('Target.attachToTarget', { targetId, flatten: true });
  const page = async expression => {
    const { result } = await cdp.call('Runtime.evaluate', { expression, returnByValue: true }, sessionId, 60000);
    return result.value;
  };
  const press = async (type, code, key) =>
    cdp.call('Input.dispatchKeyEvent', { type, code, key, windowsVirtualKeyCode: key.toUpperCase().charCodeAt(0) }, sessionId);
  await cdp.call('Page.enable', {}, sessionId);
  await cdp.call('Page.addScriptToEvaluateOnNewDocument', { source: listen }, sessionId);
  await cdp.call('Page.navigate', { url: `${site.origin}/` }, sessionId);
  const said = async () => page(`document.querySelector('#error')?.textContent || window.thrumSoundError || ''`);
  await waitFor(async () => {
    const error = await said();
    if (error) throw new Error(`the page says: ${error}`);
    return page('Boolean(window.thrum && window.thrumAudio)');
  }, 60000, 'the game to start');

  // A key the game does not use opens the sound, as a player's first one does. Nothing plays yet.
  await press('rawKeyDown', 'KeyP', 'p');
  await press('keyUp', 'KeyP', 'p');
  await waitFor(() => page(`window.heard?.context.state === 'running'`), 20000, `the page to connect a sound to its speakers at the first key ${await said()}`);
  await new Promise(resolve => setTimeout(resolve, 1500));
  const before = await page('window.heard.peak');
  if (before > 1e-4) throw new Error(`the page made a sound of ${before} before the player did anything`);

  await press('rawKeyDown', 'Space', ' ');
  await new Promise(resolve => setTimeout(resolve, 200));
  await press('keyUp', 'Space', ' ');
  await waitFor(() => page('window.heard.peak > 0.01'), 10000, 'the jump to be heard, and the page stayed silent');
  await new Promise(resolve => setTimeout(resolve, 500));
  console.log(`the page is silent until the player jumps, and the jump is heard: its loudest sample is ${(await page('window.heard.peak')).toFixed(3)}`);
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
  site.server.close();
  site.server.closeAllConnections();
}
