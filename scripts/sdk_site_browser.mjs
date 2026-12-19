// Reads and plays the book's served site in Chrome (GAME-SDK WP97.2).
//
//   node scripts/sdk_site_browser.mjs <plan.json>
//
// The plan, written by scripts/sdk_site_proof.py, names the served address, the chapter pages and
// the two games. The driver walks the navigation with real clicks at 1440 px, opens the contents
// menu at 390 px, measures every page at both widths for sideways overflow and overlapping
// header items, then plays Rockfall and Skylark inside their chapters with real key events: the
// player moves, the page stays put, a submitted frame is kept (T2), and the page still works after
// scrolling past the running game. Writes browser.json and its pictures beside the plan.
import fs from 'node:fs/promises';
import { spawn } from 'node:child_process';
import path from 'node:path';

const plan = JSON.parse(await fs.readFile(process.argv[2], 'utf8'));
const output = plan.output;
const chrome = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
const log = (...parts) => console.log(new Date().toISOString(), ...parts);

const chromeLog = await fs.open(path.join(output, 'chrome.log'), 'a');
const child = spawn(chrome, [
  `--user-data-dir=${plan.profile}`, '--remote-debugging-port=0', '--headless=new', '--no-first-run',
  '--no-default-browser-check', '--disable-background-networking', '--window-size=1440,900',
  'about:blank',
], { stdio: ['ignore', chromeLog.fd, chromeLog.fd] });
await chromeLog.close();

async function waitFor(work, reason, ms = 30000) {
  const end = performance.now() + ms;
  while (performance.now() < end) {
    const result = await work();
    if (result) return result;
    await sleep(50);
  }
  throw new Error(`Timed out waiting for ${reason}`);
}

const port = await waitFor(async () => {
  if (child.exitCode !== null) throw new Error('Chrome exited');
  return fs.readFile(path.join(plan.profile, 'DevToolsActivePort'), 'utf8').catch(() => null);
}, 'Chrome DevTools');
const [devtools, address] = port.trim().split('\n');
const socket = new WebSocket(`ws://127.0.0.1:${devtools}${address}`);
await new Promise((ok, fail) => {
  socket.addEventListener('open', ok, { once: true });
  socket.addEventListener('error', fail, { once: true });
});
const calls = new Map();
const consoleErrors = [];
let serial = 0;
socket.addEventListener('message', event => {
  const message = JSON.parse(event.data);
  if (message.method === 'Runtime.exceptionThrown') {
    consoleErrors.push(message.params.exceptionDetails.exception?.description ?? message.params.exceptionDetails.text);
  }
  if (message.method === 'Log.entryAdded' && message.params.entry.level === 'error') {
    consoleErrors.push(`${message.params.entry.text} ${message.params.entry.url ?? ''}`);
  }
  const call = calls.get(message.id);
  if (!call) return;
  calls.delete(message.id);
  clearTimeout(call.timer);
  if (message.error) call.fail(new Error(`${call.method}: ${message.error.message}`));
  else call.ok(message.result);
});
const send = (method, params = {}, sessionId) => new Promise((ok, fail) => {
  const id = ++serial;
  const timer = setTimeout(() => { calls.delete(id); fail(new Error(`${method} timed out`)); }, 60000);
  calls.set(id, { ok, fail, timer, method });
  socket.send(JSON.stringify({ id, method, params, sessionId }));
});

const report = { started: new Date().toISOString(), navigation: { steps: [] }, widths: {}, games: {}, pictures: [] };
const gpu = await send('SystemInfo.getInfo');
const version = await send('Browser.getVersion');
report.chrome = version.product;
report.webgpu = {
  feature_status: gpu.gpu.featureStatus.webgpu,
  devices: gpu.gpu.devices.map(device => ({ vendor: device.vendorString, device: device.deviceString })),
};
if (report.webgpu.feature_status !== 'enabled') throw new Error(`WebGPU is ${report.webgpu.feature_status}`);

const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
const run = (method, params = {}) => send(method, params, sessionId);
await run('Page.enable');
await run('Runtime.enable');
await run('Log.enable');
await run('Emulation.setFocusEmulationEnabled', { enabled: true });

async function evaluate(expression) {
  const result = await run('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
  if (result.exceptionDetails) throw new Error(`${expression.slice(0, 80)}: ${JSON.stringify(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text)}`);
  return result.result.value;
}

async function width(pixels) {
  const phone = pixels < 600;
  await run('Emulation.setDeviceMetricsOverride', {
    width: pixels, height: phone ? 844 : 900, deviceScaleFactor: phone ? 3 : 1, mobile: phone,
  });
  await run('Emulation.setTouchEmulationEnabled', { enabled: phone, maxTouchPoints: phone ? 5 : 1 });
}

async function loaded(previous) {
  await waitFor(async () => {
    try {
      const state = await evaluate('({href: location.href, ready: document.readyState})');
      return state.href !== previous && state.ready === 'complete';
    } catch { return false; }
  }, `a page after ${previous}`);
  await sleep(150);
  return evaluate('location.href');
}

async function open(url) {
  const before = await evaluate('location.href');
  await run('Page.navigate', { url });
  return before === url ? (await sleep(500), url) : loaded(before);
}

async function box(selector, index = 0) {
  return evaluate(`(() => {
    const element = document.querySelectorAll(${JSON.stringify(selector)})[${index}];
    if (!element) return null;
    element.scrollIntoView({block: 'center', inline: 'nearest'});
    const rect = element.getBoundingClientRect();
    return {x: rect.left + rect.width / 2, y: rect.top + rect.height / 2, text: element.textContent.trim().slice(0, 80)};
  })()`);
}

async function click(x, y) {
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) {
    await run('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: type === 'mouseMoved' ? 0 : 1 });
  }
}

async function follow(selector, index = 0) {
  const before = await evaluate('location.href');
  const target = await box(selector, index);
  if (!target) throw new Error(`nothing matches ${selector}[${index}] on ${before}`);
  await sleep(100);
  const again = await box(selector, index);
  await click(again.x, again.y);
  const after = await loaded(before);
  return { from: before, clicked: target.text, to: after };
}

async function screenshot(label) {
  const { data } = await run('Page.captureScreenshot', { format: 'png' });
  await fs.writeFile(path.join(output, `${label}.png`), Buffer.from(data, 'base64'));
  report.pictures.push(`${label}.png`);
}

const page = name => new URL(name, plan.url).href;
const step = (what, ok, detail) => {
  report.navigation.steps.push({ what, ok, ...detail });
  log(ok ? 'ok  ' : 'FAIL', what);
};

// ---------------------------------------------------------------- navigation at 1440 px
await width(1440);
await open(page('index.html'));
await screenshot('page-1440-contents');
for (let n = 0; n < plan.chapters.length; n += 1) {
  await open(page('index.html'));
  const hop = await follow('#contents ol a', n);
  const seen = await evaluate(`({h1: document.querySelector('article h1')?.textContent,
    current: document.querySelector('#contents a[aria-current="page"]')?.getAttribute('href')})`);
  step(`contents link ${n + 1} to ${plan.chapters[n]}`, hop.to === page(plan.chapters[n]) && seen.h1 === plan.titles[n]
    && seen.current === plan.chapters[n], { ...hop, ...seen });
}
await open(page('index.html'));
let walked = [];
for (let n = 0; n < plan.chapters.length; n += 1) {
  const hop = await follow('.pager .next');
  walked.push(hop.to);
}
step('next links walk every chapter in order', walked.join() === plan.chapters.map(page).join(), { walked });
step('the last chapter has no next link', !(await evaluate("!!document.querySelector('.pager .next')")), {});
const back = await follow('.pager .previous');
step('a previous link goes back', back.to === page(plan.chapters.at(-2)), back);

// Every link in every chapter, followed by the browser's own fetch.
const links = new Map();
for (const chapter of ['index.html', ...plan.chapters]) {
  await open(page(chapter));
  const found = await evaluate(`[...document.querySelectorAll('a[href], link[href], script[src], button[data-src]')]
    .map(e => e.href || e.src || new URL(e.dataset.src, location.href).href)`);
  for (const link of found) if (!links.has(link)) links.set(link, chapter);
}
const internal = [...links.keys()].filter(link => link.startsWith(plan.url));
const external = [...links.keys()].filter(link => !link.startsWith(plan.url) && !link.startsWith('javascript:'));
const answers = await evaluate(`Promise.all(${JSON.stringify(internal)}.map(async link => {
  const response = await fetch(link);
  const [base, fragment] = link.split('#');
  let anchor = true;
  if (fragment && response.headers.get('content-type')?.includes('html')) {
    const html = await response.text();
    anchor = new DOMParser().parseFromString(html, 'text/html').getElementById(decodeURIComponent(fragment)) !== null;
  }
  return {link, status: response.status, anchor};
}))`);
const failed = answers.filter(answer => answer.status !== 200 || !answer.anchor);
step(`every link in the contents and chapters arrives (${internal.length})`, failed.length === 0, { failed });
report.navigation.chapter_links = { internal: internal.length, external };

// The reference, and back.
await open(page('index.html'));
const toReference = await follow('.top .reference-link');
const referenceTitle = await evaluate('document.title');
step('the header goes to the API reference', toReference.to === page(plan.reference) && /thrum/.test(referenceTitle),
  { ...toReference, title: referenceTitle });
await screenshot('page-1440-reference');
const item = await follow('.item-table a, dl.item-table a, .item-name a');
const itemTitle = await evaluate('document.title');
step('a reference item opens', item.to.startsWith(page('reference/thrum/')), { ...item, title: itemTitle });
await screenshot('page-1440-reference-item');
report.reference_item = item.to;
const home = await follow('.thrum-book');
step('the reference leads back to the book', home.to === page('index.html'), home);
const search = await evaluate(`(async () => {
  const response = await fetch(${JSON.stringify(page('reference/search.index/root.js'))}).catch(() => null);
  return response ? response.status : 0;
})()`);
report.navigation.reference_search_root = search;

// ---------------------------------------------------------------- both widths
const measured = ['index.html', ...plan.chapters, plan.reference, new URL(report.reference_item).pathname.slice(1)];
for (const pixels of [1440, 390]) {
  await width(pixels);
  const rows = [];
  for (const name of measured) {
    await open(page(name));
    const row = await evaluate(`(() => {
      const root = document.documentElement;
      const overlaps = [];
      const header = [...document.querySelectorAll('.top > *')].filter(e => e.offsetParent && getComputedStyle(e).display !== 'none');
      for (let i = 0; i < header.length; i += 1) for (let j = i + 1; j < header.length; j += 1) {
        const a = header[i].getBoundingClientRect(), b = header[j].getBoundingClientRect();
        if (a.right > b.left + 0.5 && b.right > a.left + 0.5 && a.bottom > b.top && b.bottom > a.top) {
          overlaps.push([header[i].className, header[j].className]);
        }
      }
      const clipped = [...document.querySelectorAll('article pre')].filter(pre =>
        pre.scrollWidth > pre.clientWidth + 1 && !['auto', 'scroll'].includes(getComputedStyle(pre).overflowX)).length;
      const contents = document.querySelector('#contents');
      return {
        page: location.pathname, width: innerWidth, scroll_width: root.scrollWidth,
        overflow: root.scrollWidth > innerWidth + 1, overlaps, clipped_code: clipped,
        code_blocks: document.querySelectorAll('article pre').length,
        scrolling_code_blocks: [...document.querySelectorAll('article pre')].filter(pre => pre.scrollWidth > pre.clientWidth + 1).length,
        contents_shown: contents ? getComputedStyle(contents).display !== 'none' : null,
      };
    })()`);
    rows.push(row);
  }
  report.widths[pixels] = {
    pages: rows,
    overflowing: rows.filter(row => row.overflow || row.overlaps.length || row.clipped_code),
  };
  log(`${pixels}px: ${rows.length} pages, ${report.widths[pixels].overflowing.length} overflowing`);
}
await open(page('index.html'));
await screenshot('page-390-contents');
const menuHidden = !(await evaluate("getComputedStyle(document.querySelector('#contents')).display !== 'none'"));
const menu = await box('.top .menu');
await click(menu.x, menu.y);
await sleep(200);
const menuOpen = await evaluate("getComputedStyle(document.querySelector('#contents')).display !== 'none'");
await screenshot('page-390-contents-menu');
const phoneHop = await follow('#contents ol a', 4);
step('at 390 px the contents fold into a menu that opens and navigates', menuHidden && menuOpen
  && phoneHop.to === page(plan.chapters[4]), { menuHidden, menuOpen, ...phoneHop });
await open(page(plan.long));
await screenshot('page-390-long-chapter');
await evaluate('scrollTo(0, document.documentElement.scrollHeight * 0.4)');
await sleep(200);
await screenshot('page-390-long-chapter-middle');
await open(page(new URL(report.reference_item).pathname.slice(1)));
await screenshot('page-390-reference-item');
await width(1440);
await open(page(plan.long));
await evaluate('scrollTo(0, document.documentElement.scrollHeight * 0.4)');
await sleep(200);
await screenshot('page-1440-long-chapter-middle');

// ---------------------------------------------------------------- the games
const KEYS = {
  KeyD: { key: 'd', keyCode: 68 }, KeyA: { key: 'a', keyCode: 65 }, Space: { key: ' ', keyCode: 32 },
  ArrowRight: { key: 'ArrowRight', keyCode: 39 }, ArrowLeft: { key: 'ArrowLeft', keyCode: 37 },
  ArrowDown: { key: 'ArrowDown', keyCode: 40 }, ArrowUp: { key: 'ArrowUp', keyCode: 38 },
  PageDown: { key: 'PageDown', keyCode: 34 }, End: { key: 'End', keyCode: 35 },
  Enter: { key: 'Enter', keyCode: 13 },
};
async function key(code, down) {
  const { key: name, keyCode } = KEYS[code];
  await run('Input.dispatchKeyEvent', {
    type: down ? 'rawKeyDown' : 'keyUp', code, key: name, windowsVirtualKeyCode: keyCode, nativeVirtualKeyCode: keyCode,
  });
  if (down && (code === 'Space' || code === 'Enter')) {
    const text = code === 'Space' ? ' ' : '\r';
    await run('Input.dispatchKeyEvent', { type: 'char', text, key: name, code });
  }
}
async function hold(code, ms) {
  await key(code, true);
  await sleep(ms);
  await key(code, false);
}
// Hold a key while reading the player's position, so a player the rocks hit mid-way still counts.
async function steer(code, ms) {
  const start = (await witness())?.pose;
  const seen = [];
  await key(code, true);
  const end = performance.now() + ms;
  while (performance.now() < end) {
    await sleep(50);
    const pose = (await witness())?.pose;
    if (pose) seen.push(pose[0]);
  }
  await key(code, false);
  return { start, xs: [Math.min(...seen), Math.max(...seen)], samples: seen.length };
}
async function settled() {
  let last = null;
  for (let i = 0; i < 60; i += 1) {
    const y = (await witness())?.pose?.[1];
    if (y !== undefined && last !== null && Math.abs(y - last) < 1e-4) return y;
    last = y ?? null;
    await sleep(60);
  }
  return last;
}
const inGame = expression => evaluate(`(async () => {
  const game = document.querySelector('figure.game iframe')?.contentWindow;
  if (!game) return null;
  return (${expression})(game);
})()`);
const witness = () => inGame(`game => game.thrum ? JSON.parse(game.thrum.witness()) : null`);

async function submittedFrame(label) {
  await inGame('game => { game.thrum.capture(); return true; }');
  const image = await waitFor(() => inGame(`game => {
    const image = game.thrum.poll();
    if (!image) return null;
    const {pixels, ...record} = image;
    let binary = '';
    for (let i = 0; i < pixels.length; i += 0x8000) binary += String.fromCharCode(...pixels.subarray(i, i + 0x8000));
    return {record, rgba: btoa(binary)};
  }`), 'a submitted frame', 20000);
  await inGame('game => { game.thrum.endCapture(); return true; }');
  const rgba = Buffer.from(image.rgba, 'base64');
  await fs.writeFile(path.join(output, `${label}.rgba`), rgba);
  await fs.writeFile(path.join(output, `${label}.rgba.json`), JSON.stringify(image.record, null, 2));
  const colours = new Set();
  let lit = 0;
  for (let i = 0; i < rgba.length; i += 4 * 97) {
    colours.add((rgba[i] << 16) | (rgba[i + 1] << 8) | rgba[i + 2]);
    if (rgba[i] + rgba[i + 1] + rgba[i + 2] > 60) lit += 1;
  }
  report.pictures.push(`${label}.png`);
  return { ...image.record, sampled_colours: colours.size, lit_fraction: lit / Math.ceil(rgba.length / (4 * 97)) };
}

for (const [name, game] of Object.entries(plan.games)) {
  await width(1440);
  await open(page(game.page));
  const result = { page: game.page };
  const play = await box('figure.game .play');
  result.play_button = play.text;
  await click(play.x, play.y);
  await waitFor(() => inGame(`game => {
    const error = game.document.querySelector('#error')?.textContent;
    if (error) throw new Error(error);
    return !!game.thrum;
  }`), `${name} to start`, 60000);
  const first = await waitFor(async () => {
    const row = await witness();
    return row && row.commit_tick > 30 && row.pose && row;
  }, `${name} to tick with a player`, 60000);
  result.started_scene = first.scene_type ?? first.scene;
  result.adapter = await inGame(`async game => {
    const adapter = await game.navigator.gpu.requestAdapter();
    const info = adapter.info;
    return {vendor: info.vendor, architecture: info.architecture, device: info.device, description: info.description,
      isFallbackAdapter: info.isFallbackAdapter ?? adapter.isFallbackAdapter ?? false};
  }`);
  result.focus_in_game = await evaluate("document.activeElement?.tagName === 'IFRAME'");
  result.ticks_before = first.commit_tick;
  const scrollBefore = await evaluate('scrollY');
  const right = await steer(game.keys.right, 700);
  result.right = right;
  result.moved_right = right.xs[1] > right.start[0] + 0.1;
  if (game.keys.jump) {
    const ground = await settled();
    await key(game.keys.jump, true);
    let highest = ground;
    for (let i = 0; i < 15; i += 1) {
      await sleep(40);
      highest = Math.max(highest, (await witness()).pose[1]);
    }
    await key(game.keys.jump, false);
    result.jump = { from: ground, highest, rose: highest > ground + 0.1 };
  }
  for (const code of [...game.keys.other, 'ArrowDown', 'ArrowUp', 'Space', 'PageDown', 'End']) await hold(code, 120);
  await sleep(200);
  result.page_scroll_during_keys = (await evaluate('scrollY')) - scrollBefore;
  result.game_scroll_during_keys = await inGame('game => game.scrollY');
  result.submitted_frame = await submittedFrame(`t2-${name}-in-chapter`);
  await screenshot(`page-1440-${name}-playing`);
  const row = await witness();
  result.ticks_after = row.commit_tick;
  result.ui_text = row.ui_text;

  // Scroll past the running game with the wheel, read on, come back and play again.
  const tickAway = row.commit_tick;
  for (let i = 0; i < 8; i += 1) {
    await run('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 1100, y: 600, deltaX: 0, deltaY: 900 });
    await sleep(60);
  }
  await sleep(800);
  const away = await evaluate(`(() => { const r = document.querySelector('figure.game').getBoundingClientRect();
    return {scroll_y: scrollY, game_visible: r.bottom > 0 && r.top < innerHeight}; })()`);
  const text = await box('article p', 6);
  await click(text.x, text.y);
  const focusBack = await evaluate("document.activeElement?.tagName !== 'IFRAME'");
  const beforeKeyScroll = await evaluate('scrollY');
  await hold('PageDown', 60);
  await sleep(400);
  const keyScrolled = (await evaluate('scrollY')) > beforeKeyScroll;
  const frameBox = await box('figure.game iframe');
  await sleep(800);
  const returned = await witness();
  await click(frameBox.x, frameBox.y);
  // A ship the rocks hit while the page was read waits on its result page: play again from the
  // keyboard, as a player would.
  const restart = [];
  for (const code of ['Enter', 'Space']) {
    const now = await witness();
    if (now.pose) break;
    restart.push({ code, ui_text: now.ui_text, focused: now.interface?.focused ?? null });
    await hold(code, 100);
    await sleep(500);
  }
  const replay = await steer(game.keys.left, 600);
  result.after_scroll_past = {
    away, focus_left_game: focusBack, keyboard_scrolls_page: keyScrolled,
    tick_left: tickAway, tick_returned: returned.commit_tick, ticks_advanced: returned.commit_tick > tickAway,
    restart, replay_left: replay, moved_left: !!replay.start && replay.xs[0] < replay.start[0] - 0.1,
    page_usable: focusBack && keyScrolled && !away.game_visible && !!replay.start && replay.xs[0] < replay.start[0] - 0.1,
  };
  result.second_frame = await submittedFrame(`t2-${name}-after-scrolling`);
  await screenshot(`page-1440-${name}-after-scrolling`);

  // The same chapter at phone width, with the game started.
  await width(390);
  await open(page(game.page));
  const phonePlay = await box('figure.game .play');
  await click(phonePlay.x, phonePlay.y);
  await waitFor(async () => { const r = await witness(); return r && r.commit_tick > 30; }, `${name} at 390 px`, 60000);
  await sleep(500);
  await screenshot(`page-390-${name}-playing`);
  result.phone = await evaluate(`(() => { const r = document.querySelector('figure.game').getBoundingClientRect();
    return {width: r.width, height: r.height, page_overflow: document.documentElement.scrollWidth > innerWidth + 1}; })()`);
  report.games[name] = result;
  log(name, JSON.stringify({ moved: result.moved_right, jump: result.jump?.rose, scroll: result.page_scroll_during_keys,
    usable: result.after_scroll_past.page_usable }));
}

report.console_errors = consoleErrors;
report.finished = new Date().toISOString();
await fs.writeFile(path.join(output, 'browser.json'), JSON.stringify(report, null, 2));
socket.close();
child.kill();
