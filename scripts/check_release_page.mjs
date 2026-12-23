#!/usr/bin/env node
// Opens the release folders of the starter, a water scene and the ring of stones in hardware Chrome
// from a plain static server, and checks what each visit fetches. `--built <folder>` reuses scenes
// this script built there before, `--output <folder>` keeps the folders and the record.
import fs from 'node:fs/promises';
import path from 'node:path';
import { parseArgs } from 'node:util';
import {
  SCENES, assert, buildScene, delay, exec, openChrome, openTab, recook, releaseFolder, serve, until,
} from './release_page_browser.mjs';

const { values: options } = parseArgs({ options: {
  built: { type: 'string' }, output: { type: 'string', default: `tmp/release-page/check-${Date.now()}` },
} });
const output = path.resolve(options.output);
await fs.mkdir(output, { recursive: true });
const built = path.resolve(options.built ?? path.join(output, 'built'));
if (!options.built) {
  // One at a time: they share Cargo's build folder.
  for (const name of Object.keys(SCENES)) await buildScene(name, path.join(built, name));
}

const same = (found, expected, label) => {
  const [a, b] = [found, expected].map(names => JSON.stringify([...names].sort()));
  assert(a === b, `${label}: ${a} instead of ${b}`);
};
const listed = list => ({ ...list.start, ...list.later });
/** Nothing is fetched that is neither in the size list nor the page's own. */
function onlyListed(site, list) {
  const { page } = list;
  const own = new Set(['index.html', page.sizes, page.film, page.words?.html, page.words?.script,
    ...['page.js', 'release.js', 'host-page.js', 'thrum-controls.js'].map(name => page.entry.replace(/[^/]*$/, name))]);
  const strays = site.log.map(each => each.path).filter(each => !(each in listed(list)) && !own.has(each) && each !== list.poster);
  assert(strays.length === 0, `fetched without being listed: ${strays}`);
}
const sent = (site, from = 0) => site.log.slice(from).reduce((sum, each) => sum + each.bytes, 0);

/** Open the page, start it and wait for its picture. Answers the requests of the visit. */
async function visit(tab, site, list, query = '', ready = async () => {}) {
  const from = site.log.length;
  await tab.call('Page.navigate', { url: site.url + query });
  await tab.reach('ready');
  same(site.log.slice(from).map(each => each.path).filter(each => each in listed(list)), [], 'listed files requested before the start');
  await ready();
  await tab.start();
  await tab.reach('running');
  const pictured = Date.now();
  assert(await tab.evaluate('__submits') > 0, 'nothing was submitted');
  return { from, pictured, bytes: sent(site, from) };
}

/** Listed files whose body was sent since `from`. */
const bodies = (site, list, from) => new Set(site.log.slice(from)
  .filter(each => each.status === 200 && each.path in listed(list)).map(each => each.path));

async function firstVisit(name, tab, site, list) {
  const missing = name === 'ring' ? Object.keys(list.later).find(each => each.endsWith('light/second.txt')) : undefined;
  if (missing) site.missing.add(missing);
  const first = await visit(tab, site, list, '', async () => {
    if (name !== 'ring') return;
    await until(() => tab.evaluate(`document.querySelector('#words').innerText.includes('Nine stones')`), 'the scene’s words before the start', 5000);
  });
  const start = Object.values(list.start).reduce((sum, size) => sum + size, 0);
  const requested = site.log.slice(first.from);
  for (const each of requested.filter(({ path: file, status }) => status === 200 && file in list.start)) {
    assert(each.bytes === list.start[each.path], `${each.path} was ${each.bytes} bytes, stated ${list.start[each.path]}`);
  }
  same(bodies(site, { start: list.start }, first.from), Object.keys(list.start), 'start files fetched');
  if (missing) {
    const at = file => requested.concat(site.log.slice(first.from)).find(each => each.path.endsWith(file))?.at;
    await until(() => at('light/second.txt'), 'the later files to be asked for', 10000);
    // The server sees the picture before this script does, so compare with the last start file.
    const lastStart = Math.max(...site.log.filter(each => each.path in list.start).map(each => each.at));
    assert(at('light/first.txt') > lastStart, 'a later file was asked for before the first picture’s files');
    await delay(10000);
    const before = await tab.evaluate('__submits');
    await delay(500);
    assert(await tab.evaluate('__submits') > before && await tab.state() === 'running', 'the scene stopped after a later file failed');
    await wordsControl(tab);
  }
  await delay(Math.max(0, first.pictured + 30000 - Date.now()));
  onlyListed(site, list);
  const heads = site.log.slice(first.from).filter(each => each.path === list.page.store);
  assert(heads.length === 1, `the store's record was asked for ${heads.length} times`);
  assert(await tab.state() === 'running', 'the scene is no longer running');
  site.missing.clear();
  return { stated: start, beforePicture: first.bytes, total: sent(site, first.from) };
}

/** A control in the scene's words changes the picture through the page object. */
async function wordsControl(tab) {
  const shot = () => tab.evaluate(`(async () => {
    const small = new OffscreenCanvas(64, 40).getContext('2d');
    await new Promise(requestAnimationFrame);
    small.drawImage(document.querySelector('#scene'), 0, 0, 64, 40);
    return Array.from(small.getImageData(0, 0, 64, 40).data);
  })()`);
  const before = await shot();
  await tab.evaluate(`(() => {
    const slider = document.querySelector('#words input[type=range]');
    slider.value = 48;
    slider.dispatchEvent(new Event('input', { bubbles: true }));
  })()`);
  await delay(1000);
  const after = await shot();
  const change = before.reduce((sum, value, index) => sum + Math.abs(value - after[index]), 0) / before.length;
  assert(change > 3, `the words' control changed the picture by ${change}`);
}

async function checkScene(name) {
  const work = path.join(output, name);
  const scene = path.join(built, name);
  const folder = path.join(work, 'release');
  const record = {};
  const painted = await recook(name, scene, path.join(work, 'recooked'));
  // A custom section with an empty name: another Wasm that does the same.
  const web = path.join(work, 'web');
  await fs.cp(path.join(scene, 'web'), web, { recursive: true });
  await fs.appendFile(path.join(web, 'scene_bg.wasm'), Buffer.from([0, 1, 0]));

  for (const lifetime of [false, true]) {
    let list = await releaseFolder(name, { built: scene, output: folder });
    const site = await serve(name, folder, { lifetime });
    const chrome = await openChrome(path.join(work, `chrome-${lifetime}`));
    try {
      const tab = await openTab(chrome);
      if (lifetime) await visit(tab, site, list);
      else Object.assign(record, await firstVisit(name, tab, site, list));

      if (name === 'ring') {
        // The later file that was missing arrives once, and is then as unchanged as the rest.
        const from = site.log.length;
        await visit(tab, site, list);
        await until(() => site.log.slice(from).some(each => each.path.endsWith('light/second.txt')) || lifetime, 'the later files', 10000);
      }
      let { from } = await visit(tab, site, list);
      await delay(1000);
      same(bodies(site, list, from), [], 'bodies sent to an unchanged second visit');

      const before = listed(list);
      const fresh = () => Object.keys(listed(list)).filter(each => !(each in before));
      list = await releaseFolder(name, { built: scene, store: painted, output: folder });
      assert(fresh().every(each => each.startsWith('store/')) && fresh().length === 3, `a cooked product renamed ${fresh()}`);
      ({ from } = await visit(tab, site, list));
      same(bodies(site, list, from), fresh(), 'bodies sent after one product changed');

      Object.assign(before, listed(list));
      list = await releaseFolder(name, { built: scene, store: painted, web, output: folder });
      assert(fresh().some(each => each.endsWith('.wasm')) && fresh().every(each => each.startsWith('scene/')), `the Wasm renamed ${fresh()}`);
      ({ from } = await visit(tab, site, list));
      same(bodies(site, list, from), fresh(), 'bodies sent after the Wasm changed');
      if (name === 'water') await mistypedQuality(tab, site, list);

      const without = await openTab(chrome, 'Object.defineProperty(Navigator.prototype, "gpu", { value: undefined });');
      from = site.log.length;
      await without.call('Page.navigate', { url: site.url });
      await until(async () => await without.state() === 'unavailable', 'the film without WebGPU');
      await delay(500);
      same(site.log.slice(from).map(each => each.path).filter(each => each in listed(list)), [], 'listed files requested without WebGPU');
      assert(tab.problems.filter(each => !each.includes('light/second.txt')).length === 0, `the page reported ${tab.problems}`);
    } finally {
      await chrome.close();
      await site.close();
    }
  }
  return record;
}

/** A shared address with a mistyped quality still opens the scene, and stays as it was. */
async function mistypedQuality(tab, site, list) {
  await visit(tab, site, list, '?quality=hihg');
  const [chosen, search] = await tab.evaluate('[document.querySelector("#quality").value, location.search]');
  assert(chosen === list.page.quality.recommended && search === '?quality=hihg', `a mistyped quality gave ${chosen} at ${search}`);
}

const began = Date.now();
const names = Object.keys(SCENES);
const results = await Promise.allSettled(names.map(checkScene));
const revision = (await exec('git', ['rev-parse', 'HEAD'])).stdout.trim();
const record = { revision, seconds: Math.round((Date.now() - began) / 1000), folders: {} };
results.forEach(({ value, reason }, index) => {
  record.folders[names[index]] = value ?? { failed: reason.message };
});
await fs.writeFile(path.join(output, 'record.json'), `${JSON.stringify(record, null, 2)}\n`);
console.log(JSON.stringify(record, null, 2));
if (results.some(each => each.status === 'rejected')) process.exit(1);
