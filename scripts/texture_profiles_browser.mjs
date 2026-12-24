// CONTENT-LOOP WP24.4: the portable recipe's texture choice in one owned hardware Chrome.
// Usage: node scripts/texture_profiles_browser.mjs <proving web root> <stores folder> <output folder>
// The stores folder is written by `cargo run -p thrum-cook --example texture-profile-stores`.
import fs from 'node:fs/promises';
import path from 'node:path';
import {spawn} from 'node:child_process';
import {Cdp, addSnippets, serve, hardware, waitFor, cleanup} from './check_v1_browser.mjs';

const [webRoot, storesDir, output] = process.argv.slice(2);
if (!output) throw new Error('usage: texture_profiles_browser.mjs <web root> <stores> <output>');
const fixture = JSON.parse(await fs.readFile(path.join(storesDir, 'fixture.json'), 'utf8'));
const page = `<!doctype html><script type="module">
const query = new URL(location.href).searchParams;
window.textureProbe = {done: false};
try {
  const module = await import('/v1_game.js');
  await module.default();
  const report = await module.qualify_texture_profiles(location.origin, query.get('compressed') === '1', query.get('remove') ?? '', query.get('lease') === '1');
  window.textureProbe = {done: true, report: JSON.parse(report)};
} catch (error) { window.textureProbe = {done: true, error: String(error)}; }
</script>`;
const files = new Map();
for (const name of ['v1_game.js', 'v1_game_bg.wasm']) {
  files.set(`/${name}`, {bytes: await fs.readFile(path.join(webRoot, name)), type: name.endsWith('.wasm') ? 'application/wasm' : 'text/javascript'});
}
await addSnippets(files, webRoot);
files.set('/probe.html', {bytes: Buffer.from(page), type: 'text/html'});
let active = 'full';
const fetched = [];
const receive = (request, response) => {
  const url = new URL(request.url, 'http://localhost').pathname;
  const store = path.join(storesDir, active);
  let file;
  if (url === '/head') file = path.join(store, 'HEAD');
  else if (url.startsWith('/cas/')) {
    const hash = url.slice(5);
    if (!/^[0-9a-f]{64}$/.test(hash)) return false;
    file = path.join(store, 'cas', hash.slice(0, 2), hash);
    fetched.push(hash);
  } else return false;
  fs.readFile(file).then(bytes => {
    response.writeHead(200, {'Content-Type': 'application/octet-stream', 'Content-Length': bytes.length, 'Cache-Control': 'no-store'});
    response.end(bytes);
  }, () => response.writeHead(404).end());
  return true;
};

const formats = {
  portable: 'Rgba8UnormSrgb',
  'apple-astc': 'Astc { block: B4x4, channel: UnormSrgb }',
  'desktop-bc': 'Bc7RgbaUnormSrgb',
};
const family = {astc: 'apple-astc', bc: 'desktop-bc'};
const record = {pass: false, fixture, arms: []};
const check = (condition, message) => { if (!condition) throw new Error(message); };
const distance = (a, b) => Math.max(...a.slice(0, 3).map((value, index) => Math.abs(value - b[index])));

let child, cdp, server, ended = false, failure;
const profile = await fs.mkdtemp(path.join(output, 'chrome-profile-'));
try {
  const serving = await serve(files, receive);
  server = serving.server;
  record.origin = serving.origin;
  const chromeLog = await fs.open(path.join(output, 'chrome.log'), 'a');
  child = spawn('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', [`--user-data-dir=${profile}`, '--remote-debugging-port=0', '--headless=new', '--no-first-run', '--no-default-browser-check', '--disable-background-networking', '--disable-component-update', 'about:blank'], {stdio: ['ignore', chromeLog.fd, chromeLog.fd]});
  child.once('exit', () => { ended = true; });
  await chromeLog.close();
  const endpoint = await waitFor(async () => {
    if (ended) throw new Error('Chrome exited');
    try { return (await fs.readFile(path.join(profile, 'DevToolsActivePort'), 'utf8')).trim().split('\n'); }
    catch (error) { if (error.code !== 'ENOENT') throw error; }
  }, 15000, 'Chrome DevTools');
  const socket = new WebSocket(`ws://127.0.0.1:${endpoint[0]}${endpoint[1]}`);
  await new Promise((resolve, reject) => { socket.addEventListener('open', resolve, {once: true}); socket.addEventListener('error', reject, {once: true}); });
  cdp = new Cdp(socket);
  record.browser = await cdp.call('Browser.getVersion');
  record.gpu = await cdp.call('SystemInfo.getInfo');
  hardware(record.gpu);

  const run = async (name, store, compressed, remove, lease = true) => {
    active = store;
    fetched.length = 0;
    const {targetId} = await cdp.call('Target.createTarget', {url: 'about:blank'});
    const {sessionId} = await cdp.call('Target.attachToTarget', {targetId, flatten: true});
    await cdp.call('Page.enable', {}, sessionId);
    await cdp.call('Page.navigate', {url: `${serving.origin}/probe.html?compressed=${compressed ? 1 : 0}&remove=${remove}&lease=${lease ? 1 : 0}`}, sessionId);
    const state = await waitFor(async () => {
      const result = await cdp.call('Runtime.evaluate', {expression: 'window.textureProbe?.done ? JSON.stringify(window.textureProbe) : null', returnByValue: true}, sessionId);
      return result.result.value && JSON.parse(result.result.value);
    }, 90000, name);
    await cdp.call('Target.closeTarget', {targetId});
    if (state.error) throw new Error(`${name}: ${state.error}`);
    const report = {...state.report, arm: name, store, lease_requested: lease, served: [...fetched]};
    check(report.adapter.backend === 'BrowserWebGpu', `${name}: not WebGPU`);
    check(report.adapter.device_type !== 'Cpu' && !/swiftshader|llvmpipe|software/i.test(report.adapter.name + report.adapter.driver), `${name}: software adapter ${JSON.stringify(report.adapter)}`);
    check(report.limits_default, `${name}: portable limits changed`);
    check(JSON.stringify(report.live_choice) === JSON.stringify(report.choice.textures), `${name}: loader choice differs from the ready point`);
    record.arms.push(report);
    console.log(name, JSON.stringify({enabled: report.enabled, choice: report.choice.textures, drawn: report.drawn, draws: report.draws, format: report.swap_format, leased: report.leased?.format, mean: report.centre_mean.map(Math.round), errors: report.errors}));
    return report;
  };
  const drawn = (report, profileName) => {
    const variant = report.variants.find(entry => entry.profile === profileName);
    check(variant?.fetched, `${report.arm}: ${profileName} variant not fetched`);
    check(report.variants.filter(entry => entry.fetched).length === 1, `${report.arm}: more than one variant fetched`);
    check(report.served.includes(variant.hash), `${report.arm}: fetched hash not served`);
    check(report.drawn === report.head && report.draws >= 1 && report.errors.length === 0, `${report.arm}: missing draw ${JSON.stringify(report.errors)}`);
    check(report.drawn_base_colour === variant.hash, `${report.arm}: drawn hash differs from fetched`);
    check(report.swap_profile === profileName && report.swap_format === formats[profileName], `${report.arm}: resident ${report.swap_profile} ${report.swap_format}`);
    check(Boolean(report.leased) === report.lease_requested, `${report.arm}: lease ${JSON.stringify(report.leased)}`);
    if (report.leased) {
      check(report.leased.profile === profileName && report.leased.hash === variant.hash && report.leased.format === formats[profileName], `${report.arm}: leased ${JSON.stringify(report.leased)}`);
    }
  };

  const off = await run('option-off', 'full', false, '');
  check(!off.enabled.astc && !off.enabled.bc, 'option off enabled compression');
  check(JSON.stringify(off.choice.textures) === '["portable"]', 'option off choice');
  drawn(off, 'portable');
  const on = await run('option-on', 'full', true, '');
  const offered = Object.keys(family).filter(name => on.enabled[name]);
  check(offered.length > 0, 'the proof device offers no supported compressed format');
  record.offered = offered;
  const order = ['astc', 'bc'].filter(name => on.enabled[name]).map(name => family[name]).concat('portable');
  check(JSON.stringify(on.choice.textures) === JSON.stringify(order), `option on choice ${on.choice.textures}`);
  drawn(on, order[0]);
  for (const name of offered) {
    const other = name === 'astc' ? 'bc' : 'astc';
    // A compressed-only placement: a lease would also need the portable companion.
    const isolated = await run(`${name}-only`, name, true, other, false);
    check(isolated.enabled[name] && !isolated.enabled[other], `${name} isolation`);
    check(JSON.stringify(isolated.choice.textures) === JSON.stringify([family[name], 'portable']), `${name} choice`);
    check(isolated.variants.length === 1 && isolated.variants[0].profile === family[name], `${name} store is compressed-only`);
    drawn(isolated, family[name]);
    const error = distance(isolated.centre_mean, off.centre_mean);
    check(error <= 8, `${name} sampled colour differs from the portable draw by ${error}`);
    isolated.colour_error = error;
  }
  const none = await run('both-removed', 'full', true, 'astc,bc');
  check(!none.enabled.astc && !none.enabled.bc, 'removal left compression enabled');
  drawn(none, 'portable');
  check(distance(none.centre_mean, off.centre_mean) <= 1, 'RGBA8 fallback colour');
  const refusedStore = offered.includes('astc') ? 'astc' : 'bc';
  const refused = await run('compressed-only-refused', refusedStore, true, 'astc,bc', false);
  check(refused.drawn === null && refused.draws === 0 && refused.leased === null, 'a compressed-only feed drew on an uncompressed device');
  check(refused.variants.every(entry => !entry.fetched), 'an unusable variant was fetched');
  check(refused.errors.some(error => error.endsWith('base colour textures/base: unavailable; tried portable')), `refusal text ${JSON.stringify(refused.errors)}`);
  check(refused.unavailable?.reader === 'base colour' && refused.unavailable.name === 'textures/base' && JSON.stringify(refused.unavailable.attempts) === '["portable"]', `typed refusal ${JSON.stringify(refused.unavailable)}`);
  check(distance(refused.centre_mean, off.centre_mean) > 24, 'the refused arm is indistinguishable from a draw');
  record.pass = true;
} catch (error) { failure = error; record.error = String(error); }
finally {
  try { await cleanup(child, () => ended, cdp, server, profile); } catch (error) { failure ??= error; record.error ??= String(error); }
  await fs.writeFile(path.join(output, 'browser.json'), JSON.stringify(record, null, 2) + '\n');
}
if (failure) { console.error(failure); process.exit(1); }
console.log('pass', path.join(output, 'browser.json'));
