#!/usr/bin/env node
// Records what a visitor sees on a release page, in hardware Chrome, as films with the page's own
// timing. The takes are the first load on a slowed connection at a desktop's and a phone's width, a
// change of quality, and each way the page can fail. The loads and the changes of quality run
// shaders the machine has never compiled, as a new visitor's does.
//
//   node scripts/record_release_page.mjs --built <folder> --output <folder> [--take <name>]...
//   node scripts/record_release_page.mjs --built <folder> --pictures <scene>
//
// `--built` is a folder check_release_page.mjs built its scenes in. `--pictures` writes a scene's
// poster and film beside its description, from the running scene.
import fs from 'node:fs/promises';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { SCENES, assert, delay, exec, openChrome, openTab, releaseFolder, serve, until } from './release_page_browser.mjs';

const { values: options } = parseArgs({ options: {
  built: { type: 'string' }, output: { type: 'string', default: 'tmp/release-page/takes' },
  take: { type: 'string', multiple: true }, pictures: { type: 'string' },
} });
const output = path.resolve(options.output);
const built = path.resolve(options.built);
const DESKTOP = { width: 1280, height: 800, scale: 1 };
const PHONE = { width: 390, height: 844, scale: 2 };
// Twenty megabits a second, an ordinary home or phone connection.
const SLOW = 2.5e6;

/**
 * Script that gives the machine shaders it has never compiled, as a new visitor's has. A new Chrome
 * profile isn't enough, because macOS keeps compiled pipelines of its own. Constants with four or
 * more decimals move by a few of the smallest steps a 32-bit number has, differently for each take.
 * Rounder ones, such as 0.5 and 2.0, stay: moving those opens lines in the water's surface.
 */
function firstVisit() {
  const steps = 1 + Math.floor(Math.random() * 60);
  return `if (globalThis.GPUDevice) {
    const make = GPUDevice.prototype.createShaderModule;
    const moved = text => {
      const number = new Float32Array([text]);
      new Uint32Array(number.buffer)[0] += ${steps};
      return number[0].toFixed(12);
    };
    GPUDevice.prototype.createShaderModule = function (asked) {
      return make.call(this, { ...asked, code: asked.code.replace(/\\b\\d+\\.\\d{4,}\\b(?!e)/g, moved) });
    };
  }`;
}

/** Record the tab's own pictures until `act` ends, then write them as a film at their own times. */
async function film(tab, file, act) {
  const frames = [];
  const folder = `${file}-frames`;
  await fs.mkdir(folder, { recursive: true });
  let on = true;
  tab.listen('Page.screencastFrame', ({ data, metadata, sessionId }) => {
    if (!on) return;
    const name = `${String(frames.length).padStart(5, '0')}.jpg`;
    frames.push({ name, at: metadata.timestamp, written: fs.writeFile(path.join(folder, name), Buffer.from(data, 'base64')) });
    tab.call('Page.screencastFrameAck', { sessionId }).catch(() => {});
  });
  await tab.call('Page.startScreencast', { format: 'jpeg', quality: 88 });
  const marks = [];
  try {
    await act(label => marks.push([label, Date.now() / 1000]));
  } finally {
    on = false;
    await tab.call('Page.stopScreencast');
  }
  await Promise.all(frames.map(frame => frame.written));
  const lines = frames.map(({ name, at }, index) => `file '${name}'\nduration ${Math.max(0.001, (frames[index + 1]?.at ?? at + 0.5) - at).toFixed(4)}`);
  await fs.writeFile(path.join(folder, 'list.txt'), `${lines.join('\n')}\nfile '${frames.at(-1).name}'\n`);
  await exec('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'concat', '-safe', '0', '-i', path.join(folder, 'list.txt'),
    '-vf', 'scale=trunc(iw/2)*2:trunc(ih/2)*2', '-r', '30', '-c:v', 'libx264', '-crf', '20', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', `${file}.mp4`]);
  await fs.rm(folder, { recursive: true });
  // The longest the picture stood still once the scene ran, to tell a slow scene from a stuck one.
  const running = marks.find(([label]) => label === 'running')?.[1] ?? Infinity;
  const gaps = frames.slice(1).map(({ at }, index) => (frames[index].at > running ? at - frames[index].at : 0));
  // Each stand-still of half a second or more after that: when it began and how long it was.
  const still = gaps.flatMap((gap, index) => (gap >= 0.5 ? [[frames[index].at - frames[0].at, gap].map(each => Number(each.toFixed(2)))] : []));
  return { frames: frames.length, still, longestGapRunning: Number(Math.max(0, ...gaps).toFixed(2)), marks: Object.fromEntries(marks.map(([label, at]) => [label, Number((at - frames[0].at).toFixed(2))])) };
}

const FAILURES = {
  'no-webgpu': { before: 'Object.defineProperty(Navigator.prototype, "gpu", { value: undefined });' },
  'no-adapter': { before: 'GPU.prototype.requestAdapter = async () => null;' },
  software: { before: 'Object.defineProperty(GPUAdapterInfo.prototype, "isFallbackAdapter", { get: () => true });' },
  refused: { before: 'GPUAdapter.prototype.requestDevice = () => Promise.reject(new DOMException("limits", "OperationError"));' },
  'missing-file': { missing: true, state: 'failed' },
  'scene-throws': { state: 'failed', during: 'GPUQueue.prototype.submit = () => { throw Error("a fault put in by the take"); };' },
  'device-lost': { state: 'failed', during: '__devices.at(-1).destroy();', restore: true },
};

/** The first load, as a visitor on a slow connection sees it. */
const load = async (tab, site, mark) => {
  mark('opened');
  await tab.call('Page.navigate', { url: site.url });
  await until(() => tab.evaluate('document.querySelector("#poster")?.complete && document.querySelector("#poster").naturalWidth > 0'), 'the poster');
  mark('poster');
  await tab.reach('ready');
  mark('ready');
  await delay(1500);
  await tab.start();
  mark('started');
  await tab.reach('running', 180000);
  mark('running');
  await delay(4000);
};

const quality = async (tab, site, mark) => {
  await tab.call('Page.navigate', { url: site.url });
  await tab.start();
  await tab.reach('running', 180000);
  mark('running');
  await delay(2000);
  for (const name of ['low', 'ultra']) {
    mark(name);
    // The list is the browser's own window, which a recording of the page can't show.
    await tab.evaluate(`(() => { const list = document.querySelector('#quality'); list.focus(); list.value = '${name}'; list.dispatchEvent(new Event('change', { bubbles: true })); })()`);
    await until(() => tab.evaluate(`document.querySelector('#notice').dataset.shown === 'changed'`), `${name} to be ready`, 180000);
    mark(`${name} ready`);
    await delay(4000);
    assert(await tab.state() === 'running', `the scene stopped at ${name}`);
  }
};

const failure = ({ state = 'unavailable', during, restore, missing }) => async (tab, site, mark, list) => {
  if (missing) site.missing.add(Object.keys(list.start).find(each => each.startsWith('store/cas/')));
  await tab.call('Page.navigate', { url: site.url });
  if (state === 'failed') await tab.start();
  if (during) {
    await tab.reach('running');
    await delay(1500);
    mark('fault');
    await tab.evaluate(during);
  }
  await until(async () => await tab.state() === state, state);
  mark(state);
  await delay(3500);
  if (!restore) return;
  await tab.click('#again');
  mark('tried again');
  await tab.reach('running');
  mark('running');
  await delay(2000);
};

const TAKES = {
  'starter-desktop': ['starter', DESKTOP, load, SLOW],
  'starter-phone': ['starter', PHONE, load, SLOW],
  'water-desktop': ['water', DESKTOP, load, SLOW],
  'water-phone': ['water', PHONE, load, SLOW],
  'ring-desktop': ['ring', DESKTOP, load, SLOW],
  'ring-phone': ['ring', PHONE, load, SLOW],
  'water-quality-desktop': ['water', DESKTOP, quality],
  'water-quality-phone': ['water', PHONE, quality],
  ...Object.fromEntries(Object.entries(FAILURES).map(([name, fault]) => [`water-${name}`, ['water', DESKTOP, failure(fault), undefined, fault.before ?? '']])),
};

async function record(name) {
  const [scene, viewport, act, rate, before = firstVisit()] = TAKES[name];
  const work = path.join(output, 'work', name);
  const folder = path.join(work, 'release');
  const list = await releaseFolder(scene, { built: path.join(built, scene), output: folder });
  const site = await serve(scene, folder, { rate });
  const chrome = await openChrome(path.join(work, 'chrome'), viewport);
  try {
    const tab = await openTab(chrome, before);
    const file = path.join(output, name);
    const take = await film(tab, file, mark => act(tab, site, mark, list));
    await fs.writeFile(`${file}.png`, await tab.screenshot());
    return { ...take, text: await tab.text(), rate, stated: Object.values(list.start).reduce((sum, size) => sum + size, 0) };
  } finally {
    await chrome.close();
    await site.close();
    await fs.rm(work, { recursive: true, maxRetries: 10, retryDelay: 200 });
  }
}

/** A scene's poster and film, taken from its canvas once it has settled. */
async function pictures(scene) {
  const beside = path.dirname(path.resolve(SCENES[scene].description));
  for (const name of ['poster.jpg', 'film.mp4']) {
    // The folder needs both files; the first ones stand in until this scene has its own.
    await fs.writeFile(path.join(beside, name), '', { flag: 'a' });
  }
  const work = path.join(output, 'work', `pictures-${scene}`);
  const folder = path.join(work, 'release');
  await releaseFolder(scene, { built: path.join(built, scene), output: folder });
  const site = await serve(scene, folder);
  const chrome = await openChrome(path.join(work, 'chrome'), { width: 1600, height: 1000, scale: 1 });
  try {
    const tab = await openTab(chrome);
    await tab.call('Page.navigate', { url: site.url });
    await tab.start();
    await tab.reach('running');
    await delay(9000);
    // The page's own controls stay out of the scene's pictures.
    await tab.evaluate("document.head.append(Object.assign(document.createElement('style'), { textContent: '#stage > :not(#scene) { display: none !important; }' }))");
    const source = path.join(work, 'canvas');
    await film(tab, source, () => delay(6500));
    const ffmpeg = (...args) => exec('ffmpeg', ['-y', '-loglevel', 'error', '-i', `${source}.mp4`, ...args]);
    await fs.writeFile(`${source}.png`, await tab.screenshot());
    await exec('ffmpeg', ['-y', '-loglevel', 'error', '-i', `${source}.png`, '-q:v', '5', path.join(beside, 'poster.jpg')]);
    await ffmpeg('-t', '6', '-an', '-vf', 'scale=1280:-2,fps=30', '-c:v', 'libx264', '-preset', 'slow', '-crf', '27', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', path.join(beside, 'film.mp4'));
  } finally {
    await chrome.close();
    await site.close();
    await fs.rm(work, { recursive: true, maxRetries: 10, retryDelay: 200 });
  }
}

if (options.pictures) {
  await pictures(options.pictures);
} else {
  const names = options.take ?? Object.keys(TAKES);
  const takes = {};
  // The loads and the changes of quality run alone, since their times are a visitor's own.
  const failing = name => name.replace(/^water-/, '') in FAILURES;
  const rounds = names.filter(name => !failing(name)).map(name => [name]);
  const failures = names.filter(failing);
  while (failures.length) rounds.push(failures.splice(0, 3));
  for (const round of rounds) {
    await Promise.all(round.map(async name => {
      takes[name] = await record(name);
      console.log(name, JSON.stringify(takes[name]));
    }));
  }
  const revision = (await exec('git', ['rev-parse', 'HEAD'])).stdout.trim();
  await fs.writeFile(path.join(output, 'takes.json'), `${JSON.stringify({ revision, takes }, null, 2)}\n`);
}
