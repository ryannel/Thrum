// Turns a picture into the game when somebody asks for it. Nothing of a game is fetched before that.
// The game's own page, in a frame, shows how far it is and says why when it cannot go on.
const told = (stage, words) => { stage.querySelector('.told').textContent = words; };

async function refusal() {
  if (!isSecureContext) return 'A browser draws games only for a page with an https address, and this one has none.';
  if (!navigator.gpu) return 'This browser has no WebGPU, which draws the game. Chrome or Edge on a computer has it.';
  if (!await navigator.gpu.requestAdapter().catch(() => null)) {
    return 'This browser found no graphics chip to draw the game with. Its hardware acceleration may be turned off.';
  }
}

// What somebody sees who cannot play: a film of it, if there is one.
function showFilm(stage) {
  if (!stage.dataset.film || stage.querySelector('video')) return;
  const film = document.createElement('video');
  Object.assign(film, { src: stage.dataset.film, muted: true, loop: true, playsInline: true });
  film.controls = matchMedia('(prefers-reduced-motion: reduce)').matches;
  film.setAttribute('aria-label', `A film of ${stage.dataset.title}`);
  stage.querySelector('picture').after(film);
  if (!film.controls) film.play().catch(() => {});
}

// The button rests while a game starts and while it plays, so that several presses give one game.
async function play(stage, button) {
  button.disabled = true;
  try { await start(stage, button); } finally { button.disabled = stage.dataset.state === 'playing'; }
}

async function start(stage, button) {
  const no = await refusal();
  if (no) {
    told(stage, `${no}${stage.dataset.film ? ' Here is a film of it instead.' : ''}`);
    button.hidden = true;
    return showFilm(stage);
  }
  const page = new URL(stage.dataset.game, document.baseURI);
  // A frame does not say that its page is missing, so the page is asked for first.
  const there = await fetch(page).then(reply => reply.ok, () => false);
  if (!there) return told(stage, 'The game did not answer. Look at your connection and press Play again.');
  const frame = document.createElement('iframe');
  frame.title = stage.dataset.title;
  frame.allow = 'fullscreen; gamepad; autoplay; keyboard-lock';
  frame.src = page;
  frame.addEventListener('load', () => {
    frame.focus();
    frame.contentDocument?.querySelector('#start:not([disabled])')?.click();
    follow(frame);
  });
  told(stage, '');
  stage.append(frame);
  stage.dataset.state = 'playing';
}

// A release page has a start button of its own. The visitor has pressed ours already.
function follow(frame) {
  const start = frame.contentDocument?.querySelector('#start');
  if (!start) return;
  const press = () => { if (!start.disabled) { watch.disconnect(); start.click(); } };
  const watch = new MutationObserver(press);
  watch.observe(start, { attributes: true });
  press();
}

function stop(stage) {
  stage.querySelector('iframe')?.remove();
  delete stage.dataset.state;
  const button = stage.querySelector('.play');
  button.disabled = false;
  button.focus();
}

for (const stage of document.querySelectorAll('.stage')) {
  const button = stage.querySelector('.play');
  button.addEventListener('click', () => play(stage, button));
  const controls = stage.parentElement.querySelector('.controls');
  controls?.querySelector('.whole').addEventListener('click', () => {
    const frame = stage.querySelector('iframe');
    frame?.requestFullscreen?.().then(() => frame.focus(), () => {});
  });
  controls?.querySelector('.stop').addEventListener('click', () => stop(stage));
}
