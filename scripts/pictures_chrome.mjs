// Draw the proving ground's moving route in Chrome and keep the submitted picture at each checkpoint.
//   node scripts/pictures_chrome.mjs WEB_ROOT STORE ROUTE.json=OUTPUT_FOLDER...
// Each route gets a Chrome of its own, all at once, so that no page is ever hidden behind another.
import { spawn } from 'node:child_process';
import fs from 'node:fs/promises';
import path from 'node:path';
import { Cdp, assets, serve, waitFor } from './check_v1_browser.mjs';

const CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const [webRoot, store, ...routes] = process.argv.slice(2);
const read = async (type, file) => ({ type, bytes: await fs.readFile(file) });

// The store as `thrum-cook --serve` gives it: its head, and every product by hash.
const cooked = new Map([['/head', await read('application/octet-stream', path.join(store, 'HEAD'))]]);
for (const shard of await fs.readdir(path.join(store, 'cas'))) {
  for (const hash of await fs.readdir(path.join(store, 'cas', shard))) {
    cooked.set(`/cas/${hash}`, await read('application/octet-stream', path.join(store, 'cas', shard, hash)));
  }
}
const content = await serve(cooked, (_request, response) => {
  response.setHeader('Access-Control-Allow-Origin', '*');
  return false;
});
const files = await assets(webRoot);
files.set('/route.html', await read('text/html', path.join(webRoot, 'route.html')));
for (const [index, route] of routes.entries()) {
  files.set(`/route-${index}.json`, await read('application/json', route.split('=')[0]));
}
const pages = await serve(files);
// A run that takes too long is told to end. Its Chromes would outlive it.
const chromes = new Set();
process.once('SIGTERM', () => {
  for (const chrome of chromes) chrome.kill('SIGKILL');
  process.exit(1);
});

async function draw(route, index) {
  const [file, folder] = route.split('=');
  const declared = JSON.parse(await fs.readFile(file, 'utf8'));
  const root = cooked.get('/head').bytes.subarray(24, 56).toString('hex');
  if (root !== declared.cooked_root) throw new Error(`${file} names other cooked content than ${root}`);
  await fs.mkdir(folder, { recursive: true });
  const profile = path.join(folder, 'chrome-profile');
  const log = await fs.open(path.join(folder, 'chrome.log'), 'w');
  const chrome = spawn(CHROME, [`--user-data-dir=${profile}`, '--remote-debugging-port=0', '--headless=new',
    '--no-first-run', '--no-default-browser-check', '--disable-background-networking',
    '--disable-component-update', '--window-size=1280,1100', 'about:blank'], { stdio: ['ignore', log.fd, log.fd] });
  chromes.add(chrome);
  const ended = new Promise(resolve => chrome.once('exit', resolve));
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
    const query = `route=/route-${index}.json&assets=${encodeURIComponent(content.origin)}&culling-proof`;
    await cdp.call('Page.navigate', { url: `${pages.origin}/route.html?${query}` }, sessionId);
    const page = async expression => {
      const reply = await cdp.call('Runtime.evaluate', { expression, returnByValue: true }, sessionId, 60000);
      return reply.result.value;
    };
    for (;;) {
      const state = await waitFor(() => page(`(() => {
        const route = window.thrumRoute;
        if (!route?.done && !route?.waiting) return null;
        return { done: route.done, error: route.error, name: route.waiting, png: window.thrumCheckpointPng };
      })()`), 120000, `${file} to reach its next picture`);
      if (state.error) throw new Error(`${file}: ${state.error}`);
      if (state.done) break;
      const png = Buffer.from(state.png.slice(state.png.indexOf(',') + 1), 'base64');
      await fs.writeFile(path.join(folder, `${state.name}.png`), png);
      await page('window.thrumRoute.resume(), true');
    }
    await cdp.call('Browser.close').catch(() => {});
  } finally {
    const kill = setTimeout(() => chrome.kill('SIGKILL'), 5000);
    chrome.kill();
    await ended;
    chromes.delete(chrome);
    clearTimeout(kill);
    await log.close();
    await fs.rm(profile, { recursive: true, force: true, maxRetries: 5 });
  }
}

try {
  const results = await Promise.allSettled(routes.map(draw));
  for (const { reason } of results.filter(result => result.reason)) {
    console.error(String(reason?.message ?? reason));
    process.exitCode = 1;
  }
} finally {
  for (const { server } of [content, pages]) {
    server.close();
    server.closeAllConnections();
  }
}
