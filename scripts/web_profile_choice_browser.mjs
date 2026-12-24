// PLATFORM-RUNTIME-WEB WP4.2: engine clients hosted through thrum_app::web's PageGame learn their
// profile choice at start and after every restore, in one owned hardware Chrome.
// Usage: node scripts/web_profile_choice_browser.mjs <proving web root> <stores folder> <output folder>
// The stores folder is written by `cargo run -p thrum-cook --example texture-profile-stores`.
import fs from 'node:fs/promises';
import path from 'node:path';
import {spawn} from 'node:child_process';
import {Cdp, addSnippets, serve, hardware, waitFor, cleanup, injectCanvasFailure, readCanvasInjection} from './check_v1_browser.mjs';

const [webRoot, storesDir, output] = process.argv.slice(2);
if (!output) throw new Error('usage: web_profile_choice_browser.mjs <web root> <stores> <output>');
const fixture = JSON.parse(await fs.readFile(path.join(storesDir, 'fixture.json'), 'utf8'));
// Every device the page creates, with what it requested, so the driver destroys the live one
// and the record shows the request. Observation only; the engine never sees this list.
const page = `<!doctype html><canvas width="128" height="128"></canvas><script type="module">
const query = new URL(location.href).searchParams;
window.devices = []; window.requests = [];
const requestDevice = GPUAdapter.prototype.requestDevice;
GPUAdapter.prototype.requestDevice = async function (descriptor) {
  const features = [...(descriptor?.requiredFeatures ?? [])].sort();
  const device = await requestDevice.call(this, descriptor);
  window.requests.push(features); window.devices.push(device);
  return device;
};
window.client = {started: false};
try {
  const module = await import('/v1_game.js');
  await module.default();
  const client = await module.start_texture_choice_client(document.querySelector('canvas'), location.origin, query.get('opt') === '1', query.get('remove') ?? '');
  window.client = {started: true, client, frameErrors: []};
  const frame = now => {
    try { client.frame(now); } catch (error) { window.client.frameErrors.push(String(error)); }
    requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
} catch (error) { window.client = {started: true, error: String(error)}; }
</script>`;
const files = new Map();
for (const name of ['v1_game.js', 'v1_game_bg.wasm']) {
  files.set(`/${name}`, {bytes: await fs.readFile(path.join(webRoot, name)), type: name.endsWith('.wasm') ? 'application/wasm' : 'text/javascript'});
}
await addSnippets(files, webRoot);
files.set('/client.html', {bytes: Buffer.from(page), type: 'text/html'});

// Content requests in arrival order, with the store and status that answered each.
let active = 'full';
const denied = new Set();
let log = [];
const receive = (request, response) => {
  const url = new URL(request.url, 'http://localhost');
  const entry = {path: url.pathname, store: active};
  if (url.pathname === '/ready') {
    log.push({...entry, ready: Object.fromEntries(url.searchParams), status: 204});
    response.writeHead(204).end();
    return true;
  }
  const store = path.join(storesDir, active);
  let file;
  if (url.pathname === '/head') file = path.join(store, 'HEAD');
  else if (url.pathname.startsWith('/cas/')) {
    const hash = url.pathname.slice(5);
    if (!/^[0-9a-f]{64}$/.test(hash)) return false;
    entry.hash = hash;
    if (denied.has(hash)) {
      log.push({...entry, status: 404});
      response.writeHead(404).end();
      return true;
    }
    file = path.join(store, 'cas', hash.slice(0, 2), hash);
  } else return false;
  log.push(entry);
  fs.readFile(file).then(bytes => {
    entry.status = 200;
    response.writeHead(200, {'Content-Type': 'application/octet-stream', 'Content-Length': bytes.length, 'Cache-Control': 'no-store'});
    response.end(bytes);
  }, () => { entry.status = 404; response.writeHead(404).end(); });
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
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const order = enabled => ['astc', 'bc'].filter(name => enabled[name]).map(name => family[name]).concat('portable');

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

  // One client in its own page, driven by animation frames, with helpers to read and act on it.
  const open = async (name, store, opt, remove = '') => {
    active = store;
    log = [];
    denied.clear();
    const {targetId} = await cdp.call('Target.createTarget', {url: 'about:blank'});
    const {sessionId} = await cdp.call('Target.attachToTarget', {targetId, flatten: true});
    await cdp.call('Page.enable', {}, sessionId);
    await cdp.call('Page.navigate', {url: `${serving.origin}/client.html?opt=${opt ? 1 : 0}&remove=${remove}`}, sessionId);
    const evaluate = async expression => {
      const result = await cdp.call('Runtime.evaluate', {expression, returnByValue: true, awaitPromise: true}, sessionId);
      if (result.exceptionDetails) throw new Error(`${name}: ${JSON.stringify(result.exceptionDetails)}`);
      return result.result.value;
    };
    const started = await waitFor(() => evaluate('window.client.started ? {error: window.client.error ?? null} : null'), 60000, `${name} start`);
    if (started.error) throw new Error(`${name}: ${started.error}`);
    const arm = {arm: name, store, opt_in: opt, removed_at_start: remove, phases: []};
    record.arms.push(arm);
    const read = async () => {
      const state = await evaluate('({report: JSON.parse(window.client.client.report()), frameErrors: window.client.frameErrors, requests: window.requests, devices: window.devices.length})');
      check(state.frameErrors.length === 0, `${name}: frame errors ${JSON.stringify(state.frameErrors)}`);
      return {...state.report, device_requests: state.requests, devices_created: state.devices};
    };
    const phase = async (label, report) => {
      const entry = {phase: label, report, served: [...log]};
      arm.phases.push(entry);
      const loader = report.loader;
      console.log(name, label, JSON.stringify({generation: report.shell.generation, profiles: report.shell.profiles?.textures ?? null, notices: report.notices.map(n => [n.generation, n.textures]), drawn: loader?.drawn_device_generation, format: loader?.swap_format, errors: loader?.errors.length, fetch_failures: report.fetch_failures.length, recovery_error: report.shell.recovery_error}));
      return report;
    };
    const drawnOn = (generation, label) => waitFor(async () => {
      const report = await read();
      const loader = report.loader;
      return loader.drawn_device_generation === generation && loader.drawn === fixture.stores[store] && loader.draws >= 1 && report.shell.presented > 0 && !report.fetching ? report : null;
    }, 60000, `${name}: draw on device ${generation} (${label})`);
    // Destroy the live GPUDevice for real: the newest one the page created.
    const destroy = async () => {
      const before = await read();
      check(before.shell.profiles !== null && before.shell.fault === null, `${name}: destroy needs a healthy device`);
      await evaluate('window.devices.at(-1).destroy(), true');
      const lost = await waitFor(async () => { const report = await read(); return report.shell.fault ? report : null; }, 15000, `${name}: observed loss`);
      return {before, lost};
    };
    // During loss and preparation, no choice and no new notice until the replacement publishes.
    const watchNoChoice = async (notices, recovered, milliseconds) => {
      const deadline = Date.now() + milliseconds;
      let samples = 0;
      while (Date.now() < deadline) {
        const report = await read();
        if (report.shell.recovered > recovered) {
          check(report.shell.profiles !== null, `${name}: published without a choice`);
          return {samples, published: true};
        }
        check(report.shell.profiles === null, `${name}: choice reported before publication ${JSON.stringify(report.shell.profiles)}`);
        check(report.notices.length === notices, `${name}: notice before publication ${JSON.stringify(report.notices)}`);
        samples += 1;
        await new Promise(resolve => setTimeout(resolve, 50));
      }
      return {samples, published: false};
    };
    const recover = async () => {
      await evaluate('window.client.client.request_graphics_recovery(), true');
    };
    const restrict = remove => evaluate(`window.client.client.restrict_replacements(${JSON.stringify(remove)}), true`);
    const close = () => cdp.call('Target.closeTarget', {targetId});
    return {arm, read, phase, drawnOn, destroy, watchNoChoice, recover, restrict, close, sessionId, evaluate};
  };
  // Hardware WebGPU in Chrome, not a software adapter.
  const assertHardware = (name, report) => {
    check(report.adapter.backend === 'BrowserWebGpu', `${name}: not WebGPU`);
    check(report.adapter.device_type !== 'Cpu' && !/swiftshader|llvmpipe|software/i.test(report.adapter.name + report.adapter.driver), `${name}: software adapter ${JSON.stringify(report.adapter)}`);
  };
  // The ready point came before the server answered any content request.
  const assertReadyFirst = (name, report, served) => {
    check(served[0]?.path === '/ready', `${name}: first request ${JSON.stringify(served[0])} is not the ready point`);
    check(Number(served[0].ready.generation) === report.ready.generation, `${name}: ready marker generation`);
    check(served.slice(1).every(entry => entry.path !== '/ready'), `${name}: more than one ready point`);
  };
  // The latest fetch is for `generation`, at the fixture's HEAD, with exactly `profile`'s variant;
  // the loader drew that fetched hash in the variant's format on that device.
  const assertDrawn = (name, report, generation, profileName, served) => {
    const fetch = report.fetches.at(-1);
    check(fetch.device_generation === generation && fetch.head === fixture.stores[active] && fetch.accepted, `${name}: fetch ${JSON.stringify(fetch)}`);
    const variant = fetch.variants.find(entry => entry.profile === profileName);
    check(variant?.fetched && variant.hash === fixture.base[profileName], `${name}: ${profileName} variant not fetched ${JSON.stringify(fetch.variants)}`);
    check(fetch.variants.filter(entry => entry.fetched).length === 1, `${name}: more than one variant fetched`);
    if (served) check(served.some(entry => entry.hash === variant.hash && entry.status === 200) || report.fetches.slice(0, -1).some(earlier => earlier.variants.some(v => v.hash === variant.hash && v.fetched)), `${name}: fetched hash not served`);
    const loader = report.loader;
    check(loader.drawn_device_generation === generation && loader.draws >= 1 && loader.errors.length === 0, `${name}: missing draw ${JSON.stringify(loader)}`);
    check(loader.drawn_base_colour === variant.hash, `${name}: drawn ${loader.drawn_base_colour} differs from fetched ${variant.hash}`);
    check(loader.swap_profile === profileName && loader.swap_format === formats[profileName], `${name}: resident ${loader.swap_profile} ${loader.swap_format}`);
    check(same(loader.live_choice.textures, fetch.textures) && loader.live_choice.generation === generation, `${name}: loader choice ${JSON.stringify(loader.live_choice)} differs from the fetch`);
    return variant;
  };
  const assertNotice = (name, report, count, generation, textures) => {
    check(report.notices.length === count, `${name}: ${report.notices.length} notices, expected ${count}`);
    const notice = report.notices.at(-1);
    check(notice.generation === generation && same(notice.textures, textures), `${name}: notice ${JSON.stringify(notice)}, expected ${generation} ${textures}`);
    check(same(report.shell.profiles, notice), `${name}: live profiles ${JSON.stringify(report.shell.profiles)} differ from the notice`);
    check(report.shell.generation === generation && report.device_generation === generation, `${name}: shell generation ${report.shell.generation}`);
    check(report.shell.recovery_error === null && !report.shell.restore_offered, `${name}: recovery error after publication`);
  };
  // A healthy device with no recovery error and no Restore offered: a content failure only.
  const assertContentOnly = (name, report) => {
    check(report.shell.fault === null && report.shell.recovery_error === null && !report.shell.restore_offered && !report.shell.recovering, `${name}: content failure reached the device path ${JSON.stringify(report.shell)}`);
  };

  // (1) A client that does not opt in: no compressed family, Portable alone, an RGBA8 draw, and
  // one notice with Portable again across one loss and restore.
  {
    const c = await open('not-opted', 'full', false);
    let report = await c.phase('start', await c.drawnOn(1, 'start'));
    assertHardware('not-opted', report);
    assertReadyFirst('not-opted', report, c.arm.phases[0].served);
    check(!report.enabled.astc && !report.enabled.bc, 'not-opted: compression enabled');
    check(!report.ready.astc && !report.ready.bc && same(report.ready.textures, ['portable']), `not-opted: ready ${JSON.stringify(report.ready)}`);
    check(report.device_requests.length === 1 && !report.device_requests[0].some(name => name.startsWith('texture-compression')), `not-opted: request ${JSON.stringify(report.device_requests)}`);
    assertDrawn('not-opted', report, 1, 'portable', c.arm.phases[0].served);
    check(report.notices.length === 0, 'not-opted: notice at start');
    await c.destroy();
    const lossWatch = await c.watchNoChoice(0, 0, 600);
    check(!lossWatch.published && lossWatch.samples > 0, 'not-opted: loss watch');
    await c.recover();
    c.arm.recovery_watch = await c.watchNoChoice(0, 0, 30000);
    report = await c.phase('restored', await c.drawnOn(2, 'restored'));
    assertNotice('not-opted', report, 1, 2, ['portable']);
    assertDrawn('not-opted', report, 2, 'portable');
    check(report.device_requests.every(features => !features.some(name => name.startsWith('texture-compression'))), 'not-opted: replacement asked for compression');
    check(same(report.device_requests[0], report.device_requests[1]), 'not-opted: replacement request differs from the first');
    await c.close();
  }

  // (2)-(6) A client that opts in through PageGame.
  {
    const c = await open('opted', 'full', true);
    let report = await c.phase('start', await c.drawnOn(1, 'start'));
    assertHardware('opted', report);
    assertReadyFirst('opted', report, c.arm.phases[0].served);
    const offered = Object.keys(family).filter(name => report.enabled[name]);
    check(offered.length > 0, 'opted: the proof device offers no supported compressed format');
    record.offered = offered;
    const first = order(report.enabled);
    check(report.ready.generation === 1 && same(report.ready.textures, first) && report.ready.astc === report.enabled.astc && report.ready.bc === report.enabled.bc, `opted: ready ${JSON.stringify(report.ready)}`);
    check(report.device_requests[0].some(name => name.startsWith('texture-compression')), 'opted: the opt-in did not reach the request');
    assertDrawn('opted', report, 1, first[0], c.arm.phases[0].served);
    check(report.loader.swap_format !== formats.portable, 'opted: drew RGBA8 with compression enabled');

    // (3) A real destroy: no choice and no notice until the replacement publishes.
    await c.destroy();
    const lossWatch = await c.watchNoChoice(0, 0, 600);
    check(!lossWatch.published && lossWatch.samples > 0, 'opted: loss watch');
    // (4) The replacement loses the drawn family.
    const drop = offered.includes('astc') && first[0] === family.astc ? 'astc' : offered[0];
    await c.restrict(drop);
    c.arm.removed_on_replacement = drop;
    const served = log.length;
    await c.recover();
    c.arm.recovery_watch = await c.watchNoChoice(0, 0, 30000);
    check(c.arm.recovery_watch.published, 'opted: replacement did not publish');
    report = await c.phase('family-removed', await c.drawnOn(2, 'family removed'));
    const shorter = order({...report.enabled});
    check(!report.enabled[drop] && shorter.length === first.length - 1, `opted: replacement families ${JSON.stringify(report.enabled)}`);
    assertNotice('opted', report, 1, 2, shorter);
    const next = assertDrawn('opted', report, 2, shorter[0], log.slice(served));
    check(report.fetches.length === 2 && report.fetches[1].head === report.fetches[0].head, 'opted: did not fetch again at an unchanged HEAD');
    c.arm.next_variant = next;

    // (5) Same families: still one notice, with the new generation.
    await c.destroy();
    check((await c.watchNoChoice(1, 1, 400)).samples > 0, 'opted: second loss watch');
    await c.recover();
    check((await c.watchNoChoice(1, 1, 30000)).published, 'opted: same-family replacement did not publish');
    report = await c.phase('same-families', await c.drawnOn(3, 'same families'));
    assertNotice('opted', report, 2, 3, shorter);
    assertDrawn('opted', report, 3, shorter[0]);

    // (6) A failed attempt: no notice, no choice, a recovery error and a retry; the retry
    // publishes once and its notice names the generation that published.
    await c.destroy();
    const injection = await injectCanvasFailure(cdp, c.sessionId, 'configure', 'WP4 injected configure failure');
    await c.recover();
    const failed = await waitFor(async () => {
      const value = await c.read();
      check(value.shell.profiles === null && value.notices.length === 2, `opted: choice or notice during the failing attempt ${JSON.stringify(value.shell)}`);
      return !value.shell.recovering && value.shell.recovery_error ? value : null;
    }, 30000, 'opted: failed attempt');
    await c.phase('attempt-failed', failed);
    c.arm.configure_injection = await readCanvasInjection(cdp, c.sessionId, injection);
    check(c.arm.configure_injection.hits === 1 && c.arm.configure_injection.restored, `opted: injection ${JSON.stringify(c.arm.configure_injection)}`);
    check(failed.shell.restore_offered && failed.shell.recovered === 2 && failed.shell.recovery_attempts === 3, `opted: failed attempt state ${JSON.stringify(failed.shell)}`);
    check((await c.watchNoChoice(2, 2, 500)).samples > 0, 'opted: no choice after the failure');
    await c.recover();
    check((await c.watchNoChoice(2, 2, 30000)).published, 'opted: retry did not publish');
    report = await c.phase('retried', await c.drawnOn(5, 'retry'));
    check(report.shell.recovery_attempts === 4 && report.shell.recovered === 3, `opted: retry counters ${JSON.stringify(report.shell)}`);
    assertNotice('opted', report, 3, 5, shorter);
    assertDrawn('opted', report, 5, shorter[0]);
    check(report.device_requests.every(features => features.some(name => name.startsWith('texture-compression'))), `opted: a replacement dropped the opt-in ${JSON.stringify(report.device_requests)}`);
    await c.close();
  }

  // (7a) A restore that leaves a compressed-only store unusable: the loader's named refusal.
  {
    const store = record.offered.includes('astc') ? 'astc' : 'bc';
    const c = await open('compressed-only-refused', store, true);
    let report = await c.phase('start', await c.drawnOn(1, 'start'));
    assertDrawn('compressed-only-refused', report, 1, family[store], c.arm.phases[0].served);
    await c.destroy();
    await c.restrict('astc,bc');
    await c.recover();
    check((await c.watchNoChoice(0, 0, 30000)).published, 'refused: replacement did not publish');
    report = await waitFor(async () => {
      const value = await c.read();
      return value.loader.unavailable && !value.fetching ? value : null;
    }, 30000, 'refused: named refusal');
    await c.phase('refused', report);
    assertNotice('compressed-only-refused', report, 1, 2, ['portable']);
    check(report.fetches.at(-1).device_generation === 2 && report.fetches.at(-1).variants.every(entry => !entry.fetched), 'refused: an unusable variant was fetched');
    check(report.loader.unavailable?.reader === 'base colour' && report.loader.unavailable.name === 'textures/base' && same(report.loader.unavailable.attempts, ['portable']), `refused: typed refusal ${JSON.stringify(report.loader.unavailable)}`);
    check(report.loader.errors.some(error => error.endsWith('base colour textures/base: unavailable; tried portable')), `refused: refusal text ${JSON.stringify(report.loader.errors)}`);
    check(report.loader.drawn_device_generation !== 2, 'refused: drew on the portable device');
    assertContentOnly('compressed-only-refused', report);
    await c.close();
  }

  // (7b) A content request answered 404 after a restore: a fetch failure, not a device failure.
  {
    const c = await open('fetch-404', 'full', true);
    let report = await c.phase('start', await c.drawnOn(1, 'start'));
    const first = order(report.enabled);
    await c.destroy();
    const drop = first[0] === family.astc ? 'astc' : 'bc';
    await c.restrict(drop);
    const nextProfile = first[1];
    const nextHash = report.fetches[0].variants.find(entry => entry.profile === nextProfile).hash;
    denied.add(nextHash);
    await c.recover();
    check((await c.watchNoChoice(0, 0, 30000)).published, 'fetch-404: replacement did not publish');
    report = await waitFor(async () => {
      const value = await c.read();
      return value.fetch_failures.length && !value.fetching ? value : null;
    }, 30000, 'fetch-404: fetch failure');
    await c.phase('fetch-failed', report);
    check(log.some(entry => entry.hash === nextHash && entry.status === 404), 'fetch-404: the denied variant was not requested');
    const failed = report.fetch_failures.at(-1);
    check(failed.device_generation === 2 && /404/.test(failed.error), `fetch-404: failure ${JSON.stringify(failed)}`);
    assertNotice('fetch-404', report, 1, 2, first.slice(1));
    check(report.loader.unavailable === null, 'fetch-404: reported as a loader refusal');
    assertContentOnly('fetch-404', report);
    c.arm.denied = {profile: nextProfile, hash: nextHash, error: failed.error};
    await c.close();
  }
  record.pass = true;
} catch (error) { failure = error; record.error = String(error); }
finally {
  try { await cleanup(child, () => ended, cdp, server, profile); } catch (error) { failure ??= error; record.error ??= String(error); }
  await fs.writeFile(path.join(output, 'browser.json'), JSON.stringify(record, null, 2) + '\n');
}
if (failure) { console.error(failure); process.exit(1); }
console.log('pass', path.join(output, 'browser.json'));
