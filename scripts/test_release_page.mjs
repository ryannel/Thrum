// The release page's own script, run as the page loads it but with no browser: the visitor, the
// device, the network and the scene are stand-ins.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createRelease, deviceProblem } from '../crates/thrum-app/web/release/release.js';

const ROOT = 'https://host.test/demos/lake/';
const BASE = `${ROOT}scene/1a/`;
const SIZES = {
  start: { 'scene/1a/scene.js': 100, 'scene/1a/scene_bg.wasm': 6000, 'scene/1a/worker.js': 20, 'data/2b/plants.bin': 880 },
  later: { 'data/2b/cell-1.bin': 400, 'data/2b/cell-2.bin': 300 },
};
const START = 7000;
const [WASM, PLANTS, CELL, CELL_2] = ['scene/1a/scene_bg.wasm', 'data/2b/plants.bin', 'data/2b/cell-1.bin', 'data/2b/cell-2.bin'];
const settle = () => new Promise(resolve => setImmediate(resolve));

const adapter = (more = {}) => ({
  info: { isFallbackAdapter: false }, requestDevice: async () => ({ destroy() {} }), ...more,
});
const gpu = found => ({ requestAdapter: async () => found });

/** A scene whose answers the test sets, with one quality control unless `choices` is null. */
function fakeScene(choices = ['low', 'medium', 'high']) {
  const scene = {
    picture: false, fault: undefined, busy: false, refusal: undefined, recoveries: 0, changes: [],
    controls: [
      { key: 'sun.height', kind: 'slider', label: 'Sun height', value: 10 },
      ...(choices ? [{ key: 'water.quality', kind: 'text', label: 'Water quality', value: 'high', choices }] : []),
    ],
    controls_json: () => JSON.stringify({ revision: 1, controls: scene.controls }),
    control_changes: () => (scene.changes.length ? JSON.stringify({ revision: 2, changed: scene.changes.splice(0) }) : undefined),
    submitted: 0n, finished: undefined,
    last_submission: () => scene.submitted,
    completed_submission: () => scene.finished,
    edit_control(key, value) {
      scene.controls.find(control => control.key === key).value = value;
      scene.changes.push({ key, value });
      return true;
    },
    first_picture: () => scene.picture,
    graphics_fault: () => scene.fault,
    recovering: () => scene.busy,
    graphics_recovery_error: () => scene.refusal,
    request_graphics_recovery() {
      scene.recoveries += 1;
      scene.busy = true;
    },
  };
  return scene;
}

/** One visit, opened up to the page's first state. `serve` answers a request by its path. */
async function visit({ found = adapter(), address = ROOT, remembered, quality = true, scene = fakeScene(), serve, importScene, open, painted, lent } = {}) {
  const seen = { views: [], requests: [], addresses: [], remembered, stopped: 0, reloads: 0, driven: 0, errors: [] };
  let location = address;
  let pageFetch;
  const files = { ...SIZES.start, ...SIZES.later };
  const host = {
    gpu: found && gpu(found === 'none' ? null : found), root: ROOT, base: BASE,
    async fetch(input) {
      const path = new URL(input, BASE).href.slice(ROOT.length).split('?')[0];
      seen.requests.push(path);
      return serve?.(path) ?? new Response(new Uint8Array(files[path] ?? 5));
    },
    sizes: async () => SIZES,
    address: () => location,
    lent: () => lent,
    setAddress(url, visitor) {
      location = url;
      lent = visitor;
      seen.addresses.push(url);
    },
    remembered: () => seen.remembered,
    remember(name) {
      seen.remembered = name;
    },
    now: () => 0,
    painted: painted ?? (async () => {}),
    replaceFetch(fetch) {
      pageFetch = fetch;
    },
    importScene: importScene ?? (async () => ({})),
    async openScene() {
      seen.addressWhileOpening = location;
      await open?.(pageFetch);
      return scene;
    },
    drive() {
      seen.driven += 1;
    },
    stop() {
      seen.stopped += 1;
    },
    reload() {
      seen.reloads += 1;
    },
    log: error => seen.errors.push(error),
    firstPicture(page) {
      seen.page = page;
    },
  };
  const description = {
    entry: 'scene/1a/scene.js', launch: { mirror: 'calm' },
    ...(quality ? { quality: { control: 'water.quality', recommended: 'medium' } } : {}),
  };
  const release = createRelease({ description, host, show: view => seen.views.push(structuredClone(view)) });
  await release.open();
  return {
    release, scene, seen, fetch: (path, init) => pageFetch(ROOT + path, init), location: () => location,
    view: () => seen.views.at(-1), lent: () => lent,
    async start() {
      await release.start();
      await settle();
    },
    async picture() {
      scene.picture = true;
      scene.finished = scene.submitted;
      for (let each = 0; each < 10; each += 1) release.afterFrame();
      await settle();
    },
  };
}

const read = async response => (await response.arrayBuffer()).byteLength;

test('1: ready states both sizes and requests nothing', async () => {
  const page = await visit();
  assert.deepEqual([page.view().state, page.view().start, page.view().later], ['ready', START, 700]);
  assert.deepEqual(page.seen.requests, []);
});

test('2: progress adds up the start files, never falls and stands at their size with the picture', async () => {
  let body;
  const page = await visit({ serve: path => (path === WASM ? new Response(new ReadableStream({ start(at) { body = at; } })) : undefined) });
  await page.start();
  assert.equal(page.view().received, 100, 'the entry script counts once it is imported');
  const wasm = page.fetch(`${WASM}?v=1`).then(read);
  await settle();
  for (const [chunk, received] of [[1000, 1100], [2500, 3600]]) {
    body.enqueue(new Uint8Array(chunk));
    await settle();
    assert.equal(page.view().received, received);
  }
  // A later file changes nothing, and neither does something that isn't listed.
  assert.equal(await read(await page.fetch(CELL)), 400);
  await read(await page.fetch('elsewhere.txt'));
  await settle();
  assert.deepEqual([page.view().received, page.view().start], [3600, START]);
  assert.equal(await read(await page.fetch(PLANTS)), 880);
  await settle();
  // The same file again, such as in a second module, counts once.
  await read(await page.fetch(PLANTS));
  await settle();
  assert.equal(page.view().received, 4480);
  body.enqueue(new Uint8Array(2500));
  body.close();
  assert.equal(await wasm, 6000, 'the scene gets the whole file');
  await settle();
  // Only the worker's script, which no `fetch` of the page's sees, is still to be counted.
  assert.deepEqual([page.view().received, page.view().arrived], [6980, true]);
  await page.picture();
  assert.deepEqual([page.view().state, page.view().received], ['running', START]);
  await read(await page.fetch(CELL_2));
  await settle();
  assert.deepEqual([page.view().received, page.view().start, page.view().later], [START, START, 700]);
  const received = page.seen.views.map(view => view.received);
  assert.deepEqual(received, received.toSorted((a, b) => a - b));
});

test('3: a device that cannot run the scene leads to the film, with no request and no retry', async () => {
  const sentences = new Set();
  for (const [reason, found] of [
    ['no-webgpu', null],
    ['no-adapter', 'none'],
    ['software', adapter({ info: { isFallbackAdapter: true } })],
    ['refused', adapter({ requestDevice: () => Promise.reject(Error('limits')) })],
  ]) {
    const page = await visit({ found });
    const { state, reason: shown, sentence, retry } = page.view();
    assert.deepEqual([state, shown, retry], ['unavailable', reason, null]);
    assert.ok(sentence);
    sentences.add(sentence);
    await page.start();
    page.release.tryAgain();
    assert.equal(page.view().state, 'unavailable');
    assert.deepEqual([page.seen.requests, page.seen.reloads, page.seen.driven], [[], 0, 0]);
  }
  assert.equal(sentences.size, 4);
  assert.equal(await deviceProblem(gpu(adapter())), undefined);
});

test('4: a missing start file, a scene that throws and a lost device each fail with a retry', async t => {
  const sentences = new Set();
  const failed = (page, reason, retry) => {
    assert.deepEqual([page.view().state, page.view().reason, page.view().retry], ['failed', reason, retry]);
    sentences.add(page.view().sentence);
  };
  await t.test('a start file: refused, cut off, or an import', async () => {
    const broken = () => new Response(new ReadableStream({ pull: at => at.error(TypeError('network error')) }));
    for (const answer of [() => new Response('', { status: 404 }), () => Promise.reject(TypeError('offline')), broken]) {
      const page = await visit({
        serve: path => (path === PLANTS ? answer() : undefined),
        open: async fetch => {
          const response = await fetch(ROOT + PLANTS);
          if (!response.ok) throw Error('plants');
          await response.arrayBuffer();
        },
      });
      await page.start();
      failed(page, 'file', 'reload');
      assert.equal(page.seen.driven, 0);
      page.release.tryAgain();
      assert.equal(page.seen.reloads, 1);
    }
    const page = await visit({ importScene: () => Promise.reject(TypeError(`Failed to fetch dynamically imported module: ${BASE}scene.js`)) });
    await page.start();
    failed(page, 'file', 'reload');
  });
  await t.test('the scene throws as it opens and as it runs', async () => {
    const opening = await visit({ open: () => Promise.reject(Error('no mesh')) });
    await opening.start();
    failed(opening, 'scene', 'reload');
    const running = await visit();
    await running.start();
    await running.picture();
    running.release.threw(Error('frame'));
    failed(running, 'scene', 'reload');
    assert.equal(running.seen.stopped, 1);
    running.release.tryAgain();
    assert.equal(running.seen.reloads, 1);
  });
  await t.test('a device lost while running comes back through the scene itself', async () => {
    const page = await visit();
    await page.start();
    await page.picture();
    page.scene.fault = 'device lost';
    page.release.afterFrame();
    failed(page, 'lost', 'restore');
    assert.equal(page.seen.stopped, 0, 'the scene is still driven');
    page.release.tryAgain();
    page.release.afterFrame();
    assert.deepEqual([page.view().state, page.view().restoring, page.scene.recoveries], ['loading', true, 1]);
    Object.assign(page.scene, { fault: undefined, busy: false });
    for (let each = 0; each < 9; each += 1) page.release.afterFrame();
    assert.deepEqual([page.view().state, page.view().restoring], ['loading', true], 'the new device settles behind the poster');
    page.release.afterFrame();
    assert.deepEqual([page.view().state, page.view().received, page.seen.reloads], ['running', START, 0]);
    // A recovery that is refused leaves loading the page again.
    page.scene.fault = 'device lost';
    page.release.afterFrame();
    page.release.tryAgain();
    Object.assign(page.scene, { busy: false, refusal: 'no adapter' });
    page.release.afterFrame();
    failed(page, 'lost', 'reload');
  });
  assert.equal(sentences.size, 3);
});

test('5: a later file that does not arrive leaves the scene as it is, before and after the picture', async () => {
  for (const answer of [() => new Response('', { status: 404 }), () => Promise.reject(TypeError('offline'))]) {
    const page = await visit({ serve: path => ([CELL, CELL_2, PLANTS].includes(path) ? answer() : undefined) });
    await page.start();
    await page.fetch(CELL).catch(() => {});
    await settle();
    assert.equal(page.view().state, 'loading');
    await page.picture();
    // After the picture even a start file asked for again ends nothing.
    for (const path of [CELL_2, PLANTS]) await page.fetch(path).catch(() => {});
    await settle();
    page.release.afterFrame();
    assert.deepEqual([page.view().state, page.seen.stopped], ['running', 0]);
  }
});

test('5: a start file still arriving when the picture shows ends nothing if it breaks off', async () => {
  let body;
  const page = await visit({ serve: path => (path === PLANTS ? new Response(new ReadableStream({ start(at) { body = at; } })) : undefined) });
  await page.start();
  const plants = page.fetch(PLANTS).then(read).catch(error => error.message);
  await settle();
  await page.picture();
  body.error(TypeError('network error'));
  assert.equal(await plants, 'network error');
  await settle();
  assert.equal(page.view().state, 'running');
});

test('6: the first quality is the address’s, the remembered one, then the recommended one', async () => {
  for (const [address, remembered, expected] of [
    ['?quality=low', 'high', 'low'],
    ['?quality=lwo', 'high', 'high'],
    ['?quality=lwo', 'epic', 'medium'],
    ['', 'low', 'low'],
    ['', undefined, 'medium'],
  ]) {
    const page = await visit({ address: ROOT + address, remembered });
    await page.start();
    assert.equal(page.view().state, 'loading', 'the choice is made before the poster lifts');
    assert.equal(page.scene.controls[1].value, expected);
    assert.deepEqual(page.view().quality, { label: 'Water quality', choices: ['low', 'medium', 'high'], current: expected, changing: false });
  }
  const none = await visit({ remembered: 'epic', scene: fakeScene(['calm', 'rough']) });
  await none.start();
  assert.equal(none.view().quality.current, 'high', 'with no usable name the scene keeps its own');
  for (const page of [await visit({ quality: false }), await visit({ scene: fakeScene(null) })]) {
    await page.start();
    await page.picture();
    assert.equal(page.view().quality, null);
  }
});

test('the scene sees its launch parameters, and the visitor’s address comes back', async () => {
  const address = `${ROOT}?quality=low&from=mail`;
  const page = await visit({ address });
  await page.start();
  assert.equal(page.seen.addressWhileOpening, `${ROOT}?mirror=calm`);
  await page.picture();
  assert.equal(page.location(), address);
  await page.release.choose('high');
  assert.equal(page.location(), `${ROOT}?quality=high&from=mail`);
  assert.deepEqual([page.seen.remembered, page.view().quality.current, page.scene.controls[1].value], ['high', 'high', 'high']);
  page.release.choose('epic');
  assert.equal(page.view().quality.current, 'high');
  const plain = await visit({ open: () => Promise.reject(Error('no')) });
  await plain.start();
  assert.equal(plain.location(), ROOT);
});

test('the page and the scene’s own words each learn of every control change', async () => {
  const page = await visit();
  await page.start();
  await page.picture();
  page.seen.page.controls_json();
  assert.equal(page.seen.page.control_changes(), undefined);
  page.scene.edit_control('water.quality', 'low');
  page.release.afterFrame();
  page.scene.edit_control('sun.height', 4);
  page.scene.edit_control('sun.height', 5);
  assert.deepEqual(JSON.parse(page.seen.page.control_changes()).changed, [
    { key: 'water.quality', value: 'low' }, { key: 'sun.height', value: 5 },
  ]);
  assert.equal(page.view().quality.current, 'low');
  assert.equal(page.seen.page.control_changes(), undefined);
});

test('a visit reloaded while its address is lent takes its own back', async () => {
  const address = `${ROOT}?quality=low`;
  const page = await visit({ address });
  await page.start();
  assert.deepEqual([page.location(), page.lent()], [`${ROOT}?mirror=calm`, address]);
  const again = await visit({ address: page.location(), lent: page.lent() });
  assert.deepEqual([again.location(), again.lent()], [address, undefined]);
  await again.start();
  assert.equal(again.view().quality.current, 'low');
});

/** A running page whose `painted` waits for the test. */
async function changing() {
  const waiting = [];
  const page = await visit({ painted: () => new Promise(shown => { waiting.push(shown); }) });
  await page.start();
  await page.picture();
  return { ...page, async paint() { waiting.splice(0).forEach(shown => shown()); await settle(); },
    quality: () => [page.view().quality.current, page.view().quality.changing, page.scene.controls[1].value],
    callbacks(count) {
      for (let each = 0; each < count; each += 1) {
        page.scene.submitted += 1n;
        page.release.afterFrame();
      }
    } };
}

test('a change of quality is on the screen before the scene hears of it, and ends with the GPU', async () => {
  for (const by of ['the page', 'the scene’s words']) {
    const page = await changing();
    if (by === 'the page') page.release.choose('low');
    else assert.equal(page.seen.page.edit_control('water.quality', 'low', 0), true);
    assert.deepEqual(page.quality(), ['low', true, 'medium'], `${by}: announced, not yet asked for`);
    page.callbacks(30);
    assert.deepEqual(page.quality(), ['low', true, 'medium'], `${by}: nothing ends before it was asked for`);
    await page.paint();
    page.scene.finished = page.scene.submitted;
    page.callbacks(5);
    assert.deepEqual(page.quality(), ['low', true, 'low'], `${by}: pictures from before the change don’t end it`);
    page.callbacks(30);
    assert.equal(page.view().quality.changing, true, `${by}: the GPU is still busy`);
    page.scene.finished = page.scene.submitted;
    page.callbacks(1);
    assert.deepEqual(page.quality(), ['low', false, 'low'], by);
  }
});

test('the last of several choices wins, and one the scene makes itself is announced', async () => {
  const page = await changing();
  page.release.choose('low');
  page.release.choose('high');
  await page.paint();
  assert.deepEqual([page.quality(), page.seen.remembered], [['high', true, 'high'], 'high']);
  assert.deepEqual(page.scene.changes.map(({ value }) => value), ['high'], 'the scene hears only of the last');
  page.release.choose('low');
  page.callbacks(1);
  assert.equal(page.view().quality.current, 'low', 'the report of the change before does not undo a newer choice');
  await page.paint();
  page.scene.finished = 1000n;
  page.callbacks(10);
  assert.deepEqual(page.quality(), ['low', false, 'low']);
  page.scene.edit_control('water.quality', 'high');
  page.callbacks(1);
  assert.deepEqual(page.quality(), ['high', true, 'high']);
});

test('a refused change goes back, and a scene that stops meanwhile keeps the choice for the next load', async () => {
  const page = await changing();
  page.scene.edit_control = () => { throw Error('no'); };
  page.release.choose('low');
  await page.paint();
  assert.deepEqual([page.quality(), page.seen.remembered], [['medium', false, 'medium'], undefined]);
  const stopped = await changing();
  stopped.release.choose('low');
  stopped.release.threw(Error('no'));
  await stopped.paint();
  assert.deepEqual([stopped.quality(), stopped.seen.remembered], [['low', false, 'medium'], 'low']);
});

test('the poster stays until the GPU has finished pictures made after the first', async () => {
  const page = await visit({ serve: path => (path === PLANTS ? new Response('', { status: 404 }) : undefined) });
  await page.start();
  page.scene.picture = true;
  const callbacks = count => {
    for (let each = 0; each < count; each += 1) {
      page.scene.submitted += 1n;
      page.release.afterFrame();
    }
  };
  page.scene.finished = 1n;
  callbacks(40);
  assert.deepEqual([page.view().state, page.view().received, page.view().arrived], ['loading', START, true]);
  await page.fetch(PLANTS);
  await settle();
  assert.equal(page.view().state, 'loading', 'the first picture is there, so no file can end the run');
  page.scene.finished = page.scene.submitted;
  callbacks(1);
  assert.equal(page.view().state, 'running');
});
