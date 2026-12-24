// COOKED-DRAW WP7.3: the submitted generation's sampled texture total in one owned hardware Chrome.
// Usage: node scripts/draw_residency_browser.mjs <draw-probe web root> <store folder> <fixture.json> <output folder>
// The store and fixture are written by `cargo run -p thrum-cook --example draw-residency-store`.
// Expected totals come from the fixture's authored sizes and formats, never from the engine.
import fs from 'node:fs/promises';
import path from 'node:path';
import {spawn} from 'node:child_process';
import {Cdp, addSnippets, serve, hardware, waitFor, cleanup} from './check_v1_browser.mjs';

const [webRoot, storeDir, fixturePath, output] = process.argv.slice(2);
if (!output) throw new Error('usage: draw_residency_browser.mjs <web root> <store> <fixture.json> <output>');
const fixture = JSON.parse(await fs.readFile(fixturePath, 'utf8'));
const page = `<!doctype html><script type="module">
const query = new URL(location.href).searchParams;
window.residencyProbe = {done: false};
try {
  const module = await import('/v1_game.js');
  await module.default();
  const report = await module.qualify_draw_residency(location.origin, query.get('compressed') === '1', query.get('recover') === '1');
  window.residencyProbe = {done: true, report: JSON.parse(report)};
} catch (error) { window.residencyProbe = {done: true, error: String(error)}; }
</script>`;
const files = new Map();
for (const name of ['v1_game.js', 'v1_game_bg.wasm']) {
  files.set(`/${name}`, {bytes: await fs.readFile(path.join(webRoot, name)), type: name.endsWith('.wasm') ? 'application/wasm' : 'text/javascript'});
}
await addSnippets(files, webRoot);
files.set('/probe.html', {bytes: Buffer.from(page), type: 'text/html'});
const receive = (request, response) => {
  const url = new URL(request.url, 'http://localhost').pathname;
  let file;
  if (url === '/head') file = path.join(storeDir, 'HEAD');
  else if (url.startsWith('/cas/')) {
    const hash = url.slice(5);
    if (!/^[0-9a-f]{64}$/.test(hash)) return false;
    file = path.join(storeDir, 'cas', hash.slice(0, 2), hash);
  } else return false;
  fs.readFile(file).then(bytes => {
    response.writeHead(200, {'Content-Type': 'application/octet-stream', 'Content-Length': bytes.length, 'Cache-Control': 'no-store'});
    response.end(bytes);
  }, () => response.writeHead(404).end());
  return true;
};

// Every role the draws bind, by manifest name. The unused lease is bound by none.
const ROLES = [
  ['rigid colour', 'textures/base'],
  ['rigid detail', 'textures/detail'],
  ['foliage colour', 'textures/leaf'],
  ['shared mask (two batches)', 'textures/mask'],
  ['aliased mask', 'textures/base'],
  ['crown colour atlas (two batches)', 'textures/crown'],
  ['crown data atlas (two batches)', 'textures/crown_data'],
];
const DEFAULTS = 12;
const WGPU = {Rgba8Srgb: 'Rgba8UnormSrgb', Rgba8Unorm: 'Rgba8Unorm', Bc7Srgb: 'Bc7RgbaUnormSrgb', Astc4x4Srgb: 'Astc { block: B4x4, channel: UnormSrgb }'};
const resolve = (name, choice) => {
  const variants = fixture.textures[name].variants;
  const profile = choice.find(candidate => variants[candidate]);
  if (!profile) throw new Error(`${name}: no variant for ${choice}`);
  return {profile, ...variants[profile], format: WGPU[variants[profile].format] ?? variants[profile].format};
};
const expected = choice => {
  const distinct = new Map();
  for (const [role, name] of ROLES) {
    const variant = resolve(name, choice);
    const entry = distinct.get(variant.hash) ?? {name, bytes: variant.bytes, profile: variant.profile, roles: []};
    entry.roles.push(role);
    distinct.set(variant.hash, entry);
  }
  const total = DEFAULTS + [...distinct.values()].reduce((sum, entry) => sum + entry.bytes, 0);
  const atlas = resolve('textures/crown', choice).bytes + resolve('textures/crown_data', choice).bytes;
  return {total, atlas, distinct: Object.fromEntries(distinct), unused: resolve('textures/unused', choice).bytes};
};

const record = {pass: false, fixture, arms: []};
const check = (condition, message) => { if (!condition) throw new Error(message); };

/// One arm's submitted generation against its independent sum and its actual bindings.
const verify = (label, arm, choice) => {
  check(arm.adapter.backend === 'BrowserWebGpu', `${label}: not WebGPU`);
  check(arm.adapter.device_type !== 'Cpu' && !/swiftshader|llvmpipe|software/i.test(arm.adapter.name + arm.adapter.driver), `${label}: software adapter ${JSON.stringify(arm.adapter)}`);
  check(JSON.stringify(arm.choice) === JSON.stringify(choice), `${label}: live choice ${arm.choice} differs from ${choice}`);
  check(arm.errors.length === 0, `${label}: ${JSON.stringify(arm.errors)}`);
  // A fresh submission on this device: its own swap, upload and draws of this HEAD.
  check(arm.drawn === arm.head && arm.drawn === fixture.head, `${label}: drawn ${arm.drawn}, head ${arm.head}`);
  check(arm.drawn_device === arm.device, `${label}: drawn on device ${arm.drawn_device}, not ${arm.device}`);
  check(arm.swaps > arm.swaps_before && arm.swap.uploaded_bytes > 0 && arm.swap.generation === arm.head, `${label}: no fresh swap ${JSON.stringify(arm.swap)}`);
  check(arm.rigid_draws >= 1 && arm.foliage.forward >= 3 && arm.foliage.impostor_draws >= 1, `${label}: draws ${arm.rigid_draws} ${JSON.stringify(arm.foliage)}`);
  const sums = expected(choice);
  // The bindings are the products the expectation names, in their actual resident formats.
  const base = resolve('textures/base', choice);
  check(arm.placements[0].base_colour === base.hash, `${label}: placement colour ${arm.placements[0].base_colour}`);
  check(arm.swap.base_colour_formats[0] === base.format, `${label}: placement format ${arm.swap.base_colour_formats[0]} not ${base.format}`);
  check(arm.placements[0].detail?.[0] === resolve('textures/detail', choice).hash, `${label}: detail ${JSON.stringify(arm.placements[0].detail)}`);
  for (const name of ['textures/unused', 'textures/mask', 'textures/base', 'textures/crown', 'textures/crown_data']) {
    const lent = arm.leased.find(product => product.name === name);
    const variant = resolve(name, choice);
    check(lent && lent.hash === variant.hash && lent.format === variant.format && lent.device === arm.device, `${label}: lease ${name} ${JSON.stringify(lent)} not ${variant.hash} ${variant.format}`);
  }
  check(arm.foliage.resident_atlas_bytes === sums.atlas, `${label}: atlas breakdown ${arm.foliage.resident_atlas_bytes} not ${sums.atlas}`);
  check(arm.total === sums.total, `${label}: total ${arm.total} not ${sums.total}`);
  const row = {label, device: arm.device, choice, total: arm.total, expected: sums.total, atlas: arm.foliage.resident_atlas_bytes,
    base_format: base.format, unused_excluded: sums.unused, distinct: sums.distinct, draws: {rigid: arm.rigid_draws, ...arm.foliage}, adapter: arm.adapter, swap: arm.swap};
  record.arms.push(row);
  console.log(label, JSON.stringify({device: arm.device, choice, total: arm.total, expected: sums.total, atlas: row.atlas, base_format: base.format, swap: arm.swap}));
  return row;
};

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

  const run = async (name, compressed, recover) => {
    const {targetId} = await cdp.call('Target.createTarget', {url: 'about:blank'});
    const {sessionId} = await cdp.call('Target.attachToTarget', {targetId, flatten: true});
    await cdp.call('Page.enable', {}, sessionId);
    await cdp.call('Page.navigate', {url: `${serving.origin}/probe.html?compressed=${compressed ? 1 : 0}&recover=${recover ? 1 : 0}`}, sessionId);
    const state = await waitFor(async () => {
      const result = await cdp.call('Runtime.evaluate', {expression: 'window.residencyProbe?.done ? JSON.stringify(window.residencyProbe) : null', returnByValue: true}, sessionId);
      return result.result.value && JSON.parse(result.result.value);
    }, 120000, name);
    await cdp.call('Target.closeTarget', {targetId});
    if (state.error) throw new Error(`${name}: ${state.error}`);
    return state.report;
  };

  // Portable: every product RGBA8.
  const portable = await run('portable', false, false);
  check(JSON.stringify(portable.choice) === '["portable"]', `portable choice ${portable.choice}`);
  const portableRow = verify('portable', portable.arms[0], ['portable']);

  // The WP24 opt-in: the placement colour compressed beside portable maps, then a forced
  // Portable recovery at the unchanged HEAD.
  const mixed = await run('compressed-then-recovered', true, true);
  const compressedChoice = mixed.choice;
  check(compressedChoice.length > 1 && compressedChoice.at(-1) === 'portable' && compressedChoice[0] !== 'portable', `compressed choice ${compressedChoice}`);
  const compressedRow = verify('compressed placement, portable maps', mixed.arms[0], compressedChoice);
  check(compressedRow.base_format !== 'Rgba8UnormSrgb', 'the placement colour is not compressed');
  check(compressedRow.total !== portableRow.total, 'compressed and portable totals are equal, so a stale total could pass');
  // Mixed formats in one generation: the maps stayed portable.
  for (const name of ['textures/detail', 'textures/leaf', 'textures/mask', 'textures/crown', 'textures/crown_data']) {
    check(resolve(name, compressedChoice).profile === 'portable', `${name} is not portable in the compressed arm`);
  }
  // While the replacement device restages, no lost generation or its total is current.
  record.lost = mixed.lost;
  check(mixed.lost.length > 0 && mixed.lost.every(frame => frame.drawn === null && frame.total === 0 && !frame.leased), `stale state after loss ${JSON.stringify(mixed.lost)}`);
  const recovered = verify('forced Portable recovery', mixed.arms[1], ['portable']);
  check(recovered.device !== compressedRow.device, 'recovery reused the device');
  check(recovered.total === portableRow.total, 'recovery total differs from the fresh portable total');
  record.pass = true;
} catch (error) { failure = error; record.error = String(error); }
finally {
  try { await cleanup(child, () => ended, cdp, server, profile); } catch (error) { failure ??= error; record.error ??= String(error); }
  await fs.writeFile(path.join(output, 'browser.json'), JSON.stringify(record, null, 2) + '\n');
}
if (failure) { console.error(failure); process.exit(1); }
console.log('pass', path.join(output, 'browser.json'));
