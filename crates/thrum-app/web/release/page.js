// The browser side of a release page: it draws what release.js decides and opens the scene.
import { createRelease, sizeText } from './release.js';
import { mountPage } from './host-page.js';
import { bindControls } from './thrum-controls.js';

// The largest picture the page asks a scene for, in pixels, and per point of the window.
const MOST_PIXELS = 2560 * 1440;
const MOST_DENSITY = 2;

const element = id => document.getElementById(id);
const description = JSON.parse(element('release').textContent);
const base = document.baseURI;
// The document's base is `scene/<name>/`, so that a scene's own addresses work.
const root = new URL('../../', base).href;
const at = path => (path ? new URL(path, root).href : undefined);
const [stage, canvas, start, again, status, progress, bar, quality, notice, words] =
  ['stage', 'scene', 'start', 'again', 'status', 'progress', 'bar', 'quality', 'notice', 'words'].map(element);
const browserFetch = window.fetch.bind(window);
const remember = `thrum quality ${new URL(root).pathname}`;
const retrying = `thrum again ${new URL(root).pathname}`;
const stored = (store, action) => {
  try {
    return action(window[store]);
  } catch {
    return undefined; // A browser that keeps nothing still plays the scene.
  }
};
const log = error => console.error(error);

let driver;
let sizing;
const wordsReady = showWords();

const release = createRelease({
  description,
  show,
  host: {
    gpu: navigator.gpu,
    root,
    base,
    fetch: browserFetch,
    async sizes() {
      const response = await browserFetch(at(description.sizes));
      if (!response.ok) throw Error(`size list: HTTP ${response.status}`);
      return response.json();
    },
    address: () => location.href,
    setAddress: (url, visitor) => history.replaceState(visitor ? { visitor } : null, '', url),
    lent: () => history.state?.visitor,
    remembered: () => stored('localStorage', store => store.getItem(remember)),
    remember: name => stored('localStorage', store => store.setItem(remember, name)),
    now: () => performance.now(),
    // Two frames put it in a picture, and a moment more gets that picture through the GPU.
    painted: () => new Promise(shown => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(shown, 60)))),
    replaceFetch(fetch) {
      window.fetch = fetch;
    },
    importScene: () => import(at(description.entry)),
    async openScene(script) {
      fitCanvas();
      await script.default?.();
      if (script.create_game_scene) {
        return script.create_game_scene(canvas, at(description.store), at(description.files));
      }
      // A scene with an entry of its own sizes its canvas. The kit's leaves that to the page.
      sizing = new ResizeObserver(() => {
        clearTimeout(sizing.settle);
        sizing.settle = setTimeout(fitCanvas, 120);
      });
      sizing.observe(canvas);
      return script.open_scene(canvas, at(description.store));
    },
    drive(scene) {
      driver = mountPage(scene, {
        afterFrame: () => release.afterFrame(),
        onError: error => release.threw(error),
      });
    },
    stop: () => driver?.stop(),
    reload() {
      stored('sessionStorage', store => store.setItem(retrying, '1'));
      location.reload();
    },
    async firstPicture(page) {
      canvas.focus({ preventScroll: true });
      const script = await wordsReady;
      try {
        await script?.default(page, { element: words, canvas, bindControls });
      } catch (error) {
        log(error);
      }
    },
    log,
  },
});

// A panic in the scene's own background work reaches the window, not a caller.
const trapped = error => {
  if (error instanceof WebAssembly.RuntimeError) release.threw(error);
};
window.addEventListener('error', event => trapped(event.error));
window.addEventListener('unhandledrejection', event => trapped(event.reason));

start.addEventListener('click', () => release.start());
again.addEventListener('click', () => release.tryAgain());
quality.addEventListener('change', () => release.choose(quality.value));

await release.open();
if (stored('sessionStorage', store => store.getItem(retrying))) {
  stored('sessionStorage', store => store.removeItem(retrying));
  release.start();
}

function show(view) {
  stage.dataset.state = view.state;
  start.disabled = view.state !== 'ready';
  if (view.state === 'ready') {
    const more = view.later ? `, then up to ${sizeText(view.later)} more as you explore` : '';
    status.textContent = `${sizeText(view.start)} to download${more}`;
  } else if (view.state === 'loading') {
    bar.max = view.start;
    bar.value = view.received;
    status.textContent = view.restoring ? 'Bringing the scene back…' : view.arrived ? 'Starting the scene… The first time takes longest.' : 'Loading the scene';
    progress.textContent = view.restoring || view.arrived ? '' : `${sizeText(view.received)} of ${sizeText(view.start)}`;
  } else {
    status.textContent = view.sentence;
  }
  again.hidden = !view.retry;
  if (view.state === 'unavailable' || view.state === 'failed') playFilm();
  else element('film')?.pause();
  drawQuality(view.quality);
}

const titled = name => name.charAt(0).toUpperCase() + name.slice(1);

function drawQuality(offered) {
  quality.parentElement.hidden = !offered;
  if (!offered) return;
  if (quality.options.length !== offered.choices.length) {
    element('quality-label').textContent = offered.label;
    quality.replaceChildren(...offered.choices.map(choice => new Option(titled(choice), choice)));
  }
  quality.value = offered.current;
  const changed = !offered.changing && quality.ariaBusy === 'true';
  quality.ariaBusy = String(offered.changing);
  if (!offered.changing && !changed) return;
  clearTimeout(notice.leaving);
  notice.textContent = offered.changing
    ? `Changing to ${titled(offered.current)}… The picture holds still until it’s ready.` : `Now on ${titled(offered.current)}.`;
  notice.dataset.shown = offered.changing ? 'changing' : 'changed';
  if (changed) notice.leaving = setTimeout(() => delete notice.dataset.shown, 2500);
}

function playFilm() {
  let film = element('film');
  if (!film) {
    film = document.createElement('video');
    Object.assign(film, { id: 'film', src: at(description.film), muted: true, loop: true, playsInline: true });
    film.setAttribute('aria-label', `A film of ${description.title}`);
    film.controls = matchMedia('(prefers-reduced-motion: reduce)').matches;
    element('poster').after(film);
  }
  if (!film.controls) film.play().catch(log);
}

function fitCanvas() {
  const { width, height } = canvas.getBoundingClientRect();
  if (!width || !height) return;
  const density = Math.min(devicePixelRatio, MOST_DENSITY, Math.sqrt(MOST_PIXELS / (width * height)));
  const [across, down] = [width, height].map(side => Math.max(1, Math.round(side * density)));
  if (canvas.width !== across) canvas.width = across;
  if (canvas.height !== down) canvas.height = down;
}

async function showWords() {
  if (!description.words) return undefined;
  try {
    const { html, script } = description.words;
    const [text, module] = await Promise.all([
      html && browserFetch(at(html)).then(response => (response.ok ? response.text() : Promise.reject(Error(`${html}: HTTP ${response.status}`)))),
      script && import(at(script)),
    ]);
    if (text) words.innerHTML = text;
    words.hidden = !text;
    return module;
  } catch (error) {
    log(error); // The scene plays without its words.
    return undefined;
  }
}
