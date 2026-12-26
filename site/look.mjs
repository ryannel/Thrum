// Look at the built site as a visitor does: a plain server like GitHub Pages, and a headless Chrome of its own.
//
//   python3 scripts/device_lock.py gpu chrome -- node site/look.mjs pages OUT [--only play/] [--widths 390,1440]
//   python3 scripts/device_lock.py gpu chrome -- node site/look.mjs play OUT SLUG... [--seconds 8] [--film] [--at 5] [--stills 9]
//
// `pages` takes every page of ours at each width, light and dark, and `play` presses Play on a game's page as often as it
// can, waits for the one game, presses its keys and says how long a picture took. Both fail on an error in the page and on
// any request to another host. `--film` keeps what the game draws as OUT/SLUG.film.mp4, for site/pictures.py, from `--at` seconds on, and
// `--stills` takes so many pictures of the window, one a second.
import { spawn } from 'node:child_process';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { delay, exec, openChrome, openTab, until } from '../scripts/release_page_browser.mjs';

const { values: flags, positionals: [mode, out, ...names] } = parseArgs({
  allowPositionals: true,
  options: {
    folder: { type: 'string', default: 'target/site' }, only: { type: 'string' }, widths: { type: 'string', default: '390,820,1440,2560' },
    seconds: { type: 'string', default: '8' }, film: { type: 'boolean' }, rate: { type: 'string' }, width: { type: 'string', default: '1440' },
    height: { type: 'string' }, scale: { type: 'string', default: '1' }, keys: { type: 'string' }, patience: { type: 'string', default: '100' }, at: { type: 'string' }, stills: { type: 'string' }, whole: { type: 'boolean' },
  },
});
const HEIGHTS = { 390: 844, 820: 1180, 1440: 900, 2560: 1440 };
// What a hand does in each game: keys held one after another, in seconds. `@0.5,0.9` clicks there in the stage.
const HANDS = {
  evenfall: [['KeyW', 1.5], ['KeyA', 2], ['KeyW', 4]], 'long-corridor': [['Enter', 0.2], ['', 5], ['KeyW', 2]], rollaway: [['KeyW', 3], ['KeyD', 0.6]],
  waterbearer: [['@0.5,0.93', 4], ['KeyD', 0.6], ['', 1], ['Space', 0.3], ['', 1.5], ['KeyA', 0.6]], emberline: [['@0.5,0.576', 6], ['KeyD', 1], ['', 2], ['Space', 0.2]],
  'gull-point': [['Enter', 0.2], ['', 4], ['KeyD', 2], ['Space', 0.3]], island: [['KeyW', 1.5], ['Space', 0.3], ['KeyW', 1]],
};
const CODES = { Enter: ['Enter', 13], Space: [' ', 32] };

await fs.mkdir(out, { recursive: true });
const server = spawn('python3', ['site/serve.py', '--port', '0', '--folder', flags.folder, ...(flags.rate ? ['--rate', flags.rate] : [])],
  { stdio: ['ignore', 'pipe', 'inherit'] });
const site = await new Promise(resolve => server.stdout.once('data', line => resolve(String(line).trim())));
const profile = await fs.mkdtemp(path.join(os.tmpdir(), 'thrum-site-'));
let chrome;
const wrong = [];

/** A tab that keeps what it asked for, how many bytes came, and every request that left this site. */
async function open(width, height, dark, scale = 1) {
  const tab = await openTab({ cdp: chrome.cdp, viewport: { width, height, scale } });
  tab.bytes = 0;
  tab.asked = new Map();
  await tab.call('Network.enable');
  await tab.call('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: dark ? 'dark' : 'light' }] });
  tab.listen('Network.requestWillBeSent', ({ requestId, request }) => {
    tab.asked.set(requestId, request.url);
    if (!request.url.startsWith(site) && !/^(data|blob|about):/.test(request.url)) wrong.push(`${request.url} was asked for`);
  });
  tab.listen('Network.responseReceived', ({ response }) => { if (response.status >= 400) wrong.push(`${response.status} ${response.url}`); });
  tab.listen('Network.loadingFinished', ({ encodedDataLength }) => { tab.bytes += encodedDataLength; });
  return tab;
}

const go = async (tab, page) => {
  await tab.call('Page.navigate', { url: site + page });
  await until(() => tab.evaluate('document.readyState === "complete" && location.href !== "about:blank"'), page);
  await tab.evaluate('document.fonts.ready.then(() => 0)');
};

async function pages() {
  const found = (await fs.readdir(flags.folder, { recursive: true })).filter(name => name.endsWith('.html') && !name.startsWith('games/')).sort();
  for (const width of flags.widths.split(',').map(Number)) {
    for (const dark of [false, true]) {
      const tab = await open(width, HEIGHTS[width] ?? 900, dark);
      for (const page of found.filter(name => (flags.only ? name === flags.only : true))) {
        // Every chapter of the book is the same page. All are opened, and three are kept as pictures.
        const chapter = page.startsWith('book/') && !['book/index.html', 'book/rules.html', 'book/not-built.html'].includes(page);
        if (chapter && (dark || width !== 390)) continue;
        await go(tab, page);
        await tab.evaluate('Promise.all([...document.images].map(i => { i.loading = "eager"; return i.decode().catch(() => 0); })).then(() => 0)');
        const over = await tab.evaluate('document.documentElement.scrollWidth') - width;
        if (over > 0) wrong.push(`${page} is ${over} wider than ${width}`);
        if (chapter) continue;
        const { cssContentSize: { height } } = await tab.call('Page.getLayoutMetrics');
        const tall = Math.min(height, 6000);
        const { data } = await tab.call('Page.captureScreenshot', { format: 'jpeg', quality: 82, captureBeyondViewport: true,
          clip: { x: 0, y: 0, width, height: tall, scale: 1 } });
        await fs.writeFile(path.join(out, `${page.replace(/\/?index\.html$|\.html$/, '').replaceAll('/', '-') || 'first'}-${width}-${dark ? 'dark' : 'light'}.jpg`), Buffer.from(data, 'base64'));
      }
      wrong.push(...tab.problems);
      await tab.close();
    }
  }
}

async function click(tab, [x, y, width, height], place) {
  const [across, down] = place.slice(1).split(',').map(Number);
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) {
    await tab.call('Input.dispatchMouseEvent', { type, x: x + width * across, y: y + height * down, button: 'left', clickCount: 1 });
  }
}

async function press(tab, code, down) {
  const [key, windowsVirtualKeyCode] = CODES[code] ?? [code.slice(3).toLowerCase(), code.charCodeAt(3)];
  await tab.call('Input.dispatchKeyEvent', { type: down ? 'keyDown' : 'keyUp', code, key, windowsVirtualKeyCode, text: down && key.length === 1 ? key : undefined });
}

/** Keep every picture the tab shows from now on. The function it returns cuts them to a box and joins them. */
async function filming(tab, folder) {
  await fs.rm(folder, { recursive: true, force: true });
  await fs.mkdir(folder, { recursive: true });
  const shown = [], written = [];
  let on = true;
  tab.listen('Page.screencastFrame', ({ data, metadata, sessionId }) => {
    tab.call('Page.screencastFrameAck', { sessionId }).catch(() => {});
    if (!on) return;
    const name = `${String(shown.length).padStart(5, '0')}.jpg`;
    shown.push({ name, at: metadata.timestamp });
    written.push(fs.writeFile(path.join(folder, name), Buffer.from(data, 'base64')));
  });
  await tab.call('Page.startScreencast', { format: 'jpeg', quality: 93, everyNthFrame: 2 });
  return async ([x, y, width, height], to) => {
    on = false;
    await tab.call('Page.stopScreencast');
    await Promise.all(written);
    const list = shown.slice(0, -1).map(({ name, at }, count) => `file '${name}'\nduration ${(shown[count + 1].at - at).toFixed(4)}`);
    await fs.writeFile(path.join(folder, 'list.txt'), `ffconcat version 1.0\n${list.join('\n')}\n`);
    const even = side => 2 * Math.floor(side / 2);
    await exec('ffmpeg', ['-v', 'error', '-y', '-i', path.join(folder, 'list.txt'), '-vf', `crop=${even(width)}:${even(height)}:${x}:${y},fps=30`,
      '-c:v', 'libx264', '-crf', '14', '-preset', 'fast', '-pix_fmt', 'yuv420p', to]);
    await fs.rm(folder, { recursive: true, force: true });
  };
}

const FRAME = 'document.querySelector(".stage iframe")';
async function play(slug) {
  const width = Number(flags.width), height = Number(flags.height ?? HEIGHTS[width] ?? 900);
  const tab = await open(width, height, false, Number(flags.scale));
  try {
    await go(tab, slug === 'first' ? 'index.html' : `play/${slug}/`);
    const before = tab.bytes, began = Date.now();
    // An impatient visitor presses again as soon as the button lets him.
    await tab.evaluate(`(() => { const b = document.querySelector('.stage .play');
      new MutationObserver(() => { if (!b.disabled) b.click(); }).observe(b, { attributes: true, attributeFilter: ['disabled'] }); })()`);
    await tab.click('.stage .play');
    // A game is there when its own cover is gone. A release page says that it runs.
    await until(async () => {
      const told = await tab.evaluate(`(() => { const d = ${FRAME}?.contentDocument; if (!d) return document.querySelector('.told').textContent;
        const l = d.querySelector('#loading'), s = d.querySelector('#stage'); if (l?.classList.contains('failed')) return l.textContent.trim();
        if (s) return s.dataset.state === 'running' ? true : ['failed', 'unavailable'].includes(s.dataset.state) ? d.querySelector('#status').textContent : '';
        return !l && !!d.querySelector('canvas') && d.readyState === 'complete' ? true : ''; })()`);
      if (typeof told === 'string' && told) throw Error(`${slug}: ${told}`);
      return told;
    }, `${slug} to play`, 120000);
    const ready = Date.now() - began;
    await tab.evaluate(`(() => { const w = ${FRAME}.contentWindow, t = window.__t = []; let last = 0; const f = now => { if (last) t.push(now - last); last = now; w.requestAnimationFrame(f); }; w.requestAnimationFrame(f); })()`);
    const box = await tab.evaluate('(() => { const r = document.querySelector(".stage").getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; })()');
    const hand = flags.keys ? flags.keys.split(',').map(part => part.split(':')).map(([code, long]) => [code, Number(long)]) : HANDS[slug] ?? [];
    if (hand.length) await tab.evaluate(`${FRAME}.focus()`);
    let film = flags.film && !flags.at && await filming(tab, path.join(out, `${slug}-frames`));
    const start = Date.now();
    for (const [code, long] of hand) {
      if (code[0] === '@') await click(tab, box, code);
      else if (code) await press(tab, code, true);
      await delay(long * 1000);
      if (code && code[0] !== '@') await press(tab, code, false);
    }
    if (flags.at) {
      await delay(Number(flags.at) * 1000);
      film = flags.film && await filming(tab, path.join(out, `${slug}-frames`));
    }
    // A still each second, to choose the best of.
    for (let still = 0; still < Number(flags.stills ?? 0); still++) {
      await delay(1000);
      const { data } = await tab.call('Page.captureScreenshot', { format: 'png' });
      await fs.writeFile(path.join(out, `${slug}-${still}.png`), Buffer.from(data, 'base64'));
    }
    await delay(Math.max(flags.at ? Number(flags.seconds) * 1000 : 0, Number(flags.seconds) * 1000 - (Date.now() - start)));
    const times = (await tab.evaluate('__t.slice(20)')).sort((a, b) => a - b);
    const part = share => times[Math.floor(times.length * share)]?.toFixed(1);
    const { data } = await tab.call('Page.captureScreenshot', { format: 'png', ...(flags.whole ? {} : { clip: { x: box[0], y: box[1], width: box[2], height: box[3], scale: 1 } }) });
    await fs.writeFile(path.join(out, `${slug}.png`), Buffer.from(data, 'base64'));
    if (film) await film(box, path.join(out, `${slug}.film.mp4`));
    const frames = () => tab.evaluate('document.querySelectorAll(".stage iframe").length');
    if (await frames() !== 1) wrong.push(`${slug}: ${await frames()} games run after some presses on Play`);
    console.log(`${slug}: ${((tab.bytes - before) / 1e6).toFixed(1)} MB over the line, playing after ${(ready / 1000).toFixed(1)} s, a picture every ${part(0.5)} ms in the middle, ${part(0.95)} at the 95th of a hundred, ${times.length} pictures, load ${os.loadavg()[0].toFixed(0)}`);
    wrong.push(...tab.problems.map(each => `${slug}: ${each}`));
  } finally { await tab.close(); }
}

try {
  chrome = await openChrome(profile, { width: 1440, height: 900 });
  if (mode === 'pages') await pages();
  else for (const slug of names) {
    // A page that has stopped answering would hold the graphics chip for ever.
    const late = delay(Number(flags.patience) * 1000).then(() => { throw Error(`${slug} did not end within ${flags.patience} s`); });
    await Promise.race([play(slug), late]).catch(error => wrong.push(String(error)));
    late.catch(() => {});
  }
} finally {
  await chrome?.close();
  server.kill();
  await fs.rm(profile, { recursive: true, force: true, maxRetries: 5 });
}
for (const each of new Set(wrong)) console.log('WRONG', each);
process.exit(wrong.length ? 1 : 0);
