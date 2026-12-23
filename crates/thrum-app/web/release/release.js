// What a release page decides: its states, sizes, progress, quality and failures. The page's own
// script (page.js) supplies the browser through `host` and draws what `show` is given, so this file
// names no browser object and scripts/test_release_page.mjs runs it as it is.

/** Why a visitor sees the film, and whether trying again can help. */
const REASONS = {
  'no-webgpu': ['unavailable', 'This browser can’t draw the live scene, because it has no WebGPU. Here is a film of it.'],
  'no-adapter': ['unavailable', 'This browser found no graphics hardware it can use for the live scene. Here is a film of it.'],
  software: ['unavailable', 'This browser is drawing without graphics hardware, which is too slow for the live scene. Here is a film of it.'],
  refused: ['unavailable', 'The graphics hardware here refused the live scene. Here is a film of it.'],
  file: ['failed', 'Part of the scene didn’t arrive. Check your connection, then try again.'],
  scene: ['failed', 'The scene ran into a problem and stopped. You can try it again.'],
  lost: ['failed', 'The graphics hardware stopped responding, so the scene paused. You can bring it back.'],
};

/** A download size as a visitor reads it. */
export function sizeText(bytes) {
  return bytes < 1e5 ? `${Math.max(1, Math.round(bytes / 1e3))} KB` : `${(bytes / 1e6).toFixed(1)} MB`;
}

/** The address's name, the remembered one, then the recommended one: the first the scene has. */
export function firstQuality(choices, ...names) {
  return names.find(name => choices.includes(name));
}

/** What `gpu` (the browser's `navigator.gpu`) can open: undefined, or a reason it can't. */
export async function deviceProblem(gpu) {
  if (!gpu) return 'no-webgpu';
  let adapter;
  try {
    adapter = await gpu.requestAdapter({ powerPreference: 'high-performance' });
  } catch {
    return 'no-adapter';
  }
  if (!adapter) return 'no-adapter';
  const software = adapter.info?.isFallbackAdapter ?? adapter.isFallbackAdapter;
  if (software || /swiftshader/i.test(adapter.info?.architecture ?? '')) return 'software';
  try {
    (await adapter.requestDevice()).destroy();
  } catch {
    return 'refused';
  }
}

const total = files => Object.values(files).reduce((sum, size) => sum + size, 0);
// Animation callbacks after the first picture, or after a change of quality, whose pictures may still
// bring new GPU work. The water's last pipelines are first drawn with in the seventh.
const SETTLING = 10;
const scriptMissing = error => error?.name === 'TypeError' && /import(ed|ing)/i.test(error.message);

/**
 * One visit. `description` is what the folder's page carries, and `host` is the browser:
 *   gpu, root (the folder's whole address), base (the document's), fetch(input, init),
 *   sizes() -> the size list {start: {path: bytes}, later: {path: bytes}},
 *   address(), setAddress(url, visitor) keeping the visitor's own address through a reload when it
 *   is lent, lent() -> that address, remembered(), remember(name), now(),
 *   painted() -> settles once what was shown last is on the screen,
 *   replaceFetch(fetch), importScene() -> the scene's script,
 *   openScene(script) -> its page object, drive(scene), stop(), reload(), log(error),
 *   firstPicture(page object for the scene's own words).
 */
export function createRelease({ description, host, show }) {
  const view = {
    state: 'opening', start: 0, later: 0, received: 0, arrived: false, reason: null, sentence: '', retry: null,
    restoring: false, quality: null,
  };
  let list;
  let scene;
  let pictured = false;
  let visitor;
  // The change of quality under way: the name still to ask for, then what shows that it has ended.
  let change;
  // The first pictures, still behind the poster while the GPU gets through their new work.
  let opening;
  let running = false;
  const arrived = new Map();
  const waiting = [];
  const update = change => show(Object.assign(view, change));

  function fail(reason, error) {
    if (view.state === 'failed' || view.state === 'unavailable') return;
    if (error) host.log(error);
    const [state, sentence] = REASONS[reason];
    returnAddress();
    opening = undefined;
    // A lost device's scene keeps its place and is driven on, so that it can be restored.
    const restore = reason === 'lost' && !view.restoring;
    if (!restore) host.stop();
    update({ state, reason, sentence, restoring: false, quality: view.quality && { ...view.quality, changing: false },
      retry: state === 'unavailable' ? null : restore ? 'restore' : 'reload' });
  }

  // Bytes of the start's files. Several requests for one file count it once.
  function count(path, bytes) {
    if (pictured) return;
    arrived.set(path, Math.min(list.start[path], Math.max(bytes, arrived.get(path) ?? 0)));
    const received = [...arrived.values()].reduce((sum, size) => sum + size, 0);
    // The browser fetches imported scripts and workers itself, so the page can't see them arrive.
    const here = Object.entries(list.start)
      .every(([file, size]) => /\.m?js$/.test(file) || arrived.get(file) === size);
    if (received > view.received) update({ received, arrived: here });
  }

  /** The listed path of a request, or undefined when it is for something else. */
  function startFile(input) {
    const url = new URL(typeof input === 'string' ? input : input.url ?? input, host.base);
    const address = url.origin + url.pathname;
    if (!address.startsWith(host.root)) return undefined;
    const path = decodeURIComponent(address.slice(host.root.length));
    return Object.hasOwn(list.start, path) ? path : undefined;
  }

  /** The page's `fetch` while a scene runs. It hands back the browser's own answer untouched. */
  async function countingFetch(input, init) {
    const path = startFile(input);
    if (path === undefined || pictured) return host.fetch(input, init);
    const cancelled = () => (init?.signal ?? input.signal)?.aborted;
    const missing = error => {
      if (!pictured && !cancelled()) fail('file', error);
    };
    let response;
    try {
      response = await host.fetch(input, init);
    } catch (error) {
      missing(error);
      throw error;
    }
    if (!response.ok) {
      missing(Error(`${path}: HTTP ${response.status}`));
      return response;
    }
    const reader = response.clone().body?.getReader();
    if (reader) (async () => {
      let bytes = 0;
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        count(path, bytes += value.byteLength);
      }
    })().catch(missing);
    return response;
  }

  // The scene reads its launch parameters from the page's address, so they stand in for the
  // visitor's own until the first picture.
  function lendAddress() {
    visitor = host.address();
    const url = new URL(visitor);
    url.search = new URLSearchParams(description.launch ?? {}).toString();
    host.setAddress(url.href, visitor);
  }
  function returnAddress() {
    if (visitor !== undefined) host.setAddress(visitor);
    visitor = undefined;
  }

  // The scene reports each control change once, so the page reads them for itself and for the
  // scene's own words.
  function readChanges() {
    const text = scene.control_changes();
    if (!text) return;
    waiting.push(JSON.parse(text));
    const mine = waiting.at(-1).changed.find(({ key }) => key === description.quality?.control);
    if (mine && view.quality && change?.asked === undefined && mine.value !== view.quality.current) {
      change = { callbacks: 0 };
      update({ quality: { ...view.quality, current: mine.value, changing: true } });
    }
  }

  // A new quality can hold the GPU, and with it the whole page, for many seconds. So the page says
  // that it is changing, and asks the scene only once that is on the screen.
  async function choose(name) {
    if (!view.quality?.choices.includes(name) || name === view.quality.current) return;
    const announced = change?.asked !== undefined;
    change = { asked: name, callbacks: 0 };
    update({ quality: { ...view.quality, current: name, changing: true } });
    if (announced) return;
    await host.painted();
    const { asked } = change;
    change = { callbacks: 0 };
    try {
      // A scene that has stopped meanwhile gets the choice when the page loads again.
      if (view.retry !== 'reload') scene.edit_control(description.quality.control, asked, host.now());
    } catch (error) {
      host.log(error);
      change = undefined;
      return update({ quality: { ...view.quality, current: qualityControl().value, changing: false } });
    }
    host.remember(asked);
    const url = new URL(host.address());
    if (url.searchParams.has('quality')) {
      url.searchParams.set('quality', asked);
      host.setAddress(url.href);
    }
  }

  /** Whether the GPU has finished a picture made well after `since` began. Asked once a callback. */
  function settled(since) {
    since.callbacks += 1;
    if (since.callbacks === SETTLING) since.order = scene.last_submission();
    return since.callbacks >= SETTLING && (since.order === undefined || scene.completed_submission() >= since.order);
  }

  function followChange() {
    if (!change || change.asked !== undefined || !settled(change)) return;
    change = undefined;
    update({ quality: { ...view.quality, changing: false } });
  }
  const shared = {
    // The scene's own words may offer the quality too, and theirs is announced the same way.
    edit_control(key, value, now) {
      if (key !== description.quality?.control || !view.quality?.choices.includes(value)) return scene.edit_control(key, value, now);
      const changed = value !== view.quality.current;
      choose(value);
      return changed;
    },
    controls_json() {
      readChanges();
      waiting.length = 0;
      return scene.controls_json();
    },
    control_changes() {
      readChanges();
      if (!waiting.length) return undefined;
      const changed = new Map(waiting.flatMap(each => each.changed).map(each => [each.key, each]));
      const { revision } = waiting.at(-1);
      waiting.length = 0;
      return JSON.stringify({ revision, changed: [...changed.values()] });
    },
  };

  /** The scene's page object with those three calls in place of its own. */
  const pageObject = () => new Proxy(scene, {
    get(target, name) {
      const value = shared[name] ?? target[name];
      return typeof value === 'function' ? value.bind(target) : value;
    },
  });

  const qualityControl = () => JSON.parse(scene.controls_json()).controls
    .find(({ key }) => key === description.quality.control);

  function offerQuality() {
    const wanted = description.quality;
    if (!wanted) return;
    const control = qualityControl();
    if (!control?.choices) return;
    const { choices } = control;
    const asked = new URL(visitor).searchParams.get('quality');
    const name = firstQuality(choices, asked, host.remembered(), wanted.recommended);
    if (name !== undefined && name !== control.value) scene.edit_control(wanted.control, name, host.now());
    update({ quality: { label: control.label, choices, current: name ?? control.value, changing: false } });
  }

  return {
    /** Read the sizes and check the device. Nothing listed is requested. */
    async open() {
      // A visit reloaded while its address was lent takes its own back.
      const own = host.lent();
      if (own) host.setAddress(own);
      const problem = deviceProblem(host.gpu);
      try {
        list = await host.sizes();
      } catch (error) {
        const reason = await problem;
        return fail(reason ?? 'file', reason ? undefined : error);
      }
      const reason = await problem;
      if (reason) return fail(reason);
      update({ state: 'ready', start: total(list.start), later: total(list.later) });
    },

    /** The visitor pressed start. */
    async start() {
      if (view.state !== 'ready') return;
      update({ state: 'loading' });
      lendAddress();
      host.replaceFetch(countingFetch);
      let script;
      try {
        script = await host.importScene();
      } catch (error) {
        return fail(scriptMissing(error) ? 'file' : 'scene', error);
      }
      count(description.entry, list.start[description.entry]);
      try {
        const opened = await host.openScene(script);
        if (view.state !== 'loading') return;
        scene = opened;
        offerQuality();
        host.drive(scene);
      } catch (error) {
        fail('scene', error);
      }
    },

    /** After each animation callback of the scene. */
    afterFrame() {
      if (!scene || !['loading', 'running', 'failed'].includes(view.state)) return;
      const refused = scene.graphics_recovery_error();
      const lost = Boolean(scene.graphics_fault());
      if (view.state === 'failed') return;
      if (view.restoring) {
        if (refused || (lost && !scene.recovering())) return fail('lost', refused);
        if (lost || scene.recovering()) return;
        opening ??= { callbacks: 0 };
        if (!settled(opening)) return;
        update({ restoring: false });
      } else if (lost) return fail('lost', scene.graphics_fault());
      readChanges();
      if (view.state === 'running') followChange();
      if (view.state !== 'loading' || !scene.first_picture()) return;
      if (!pictured) {
        pictured = true;
        opening = { callbacks: 0 };
        update({ received: view.start, arrived: true });
      }
      if (!settled(opening)) return;
      const first = !running;
      running = true;
      opening = undefined;
      returnAddress();
      update({ state: 'running' });
      if (first) host.firstPicture(pageObject());
    },

    /** The scene threw, whatever the cause. */
    threw(error) {
      if (view.state === 'loading' || view.state === 'running') fail('scene', error);
    },

    tryAgain() {
      if (view.retry === 'reload') return host.reload();
      if (view.retry !== 'restore') return;
      try {
        scene.request_graphics_recovery();
        update({ state: 'loading', reason: null, sentence: '', retry: null, restoring: true });
      } catch (error) {
        host.log(error);
        host.reload();
      }
    },

    /** The visitor chose a quality. */
    choose,
  };
}
