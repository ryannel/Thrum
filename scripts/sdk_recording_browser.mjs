import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import { spawn } from 'node:child_process';
import path from 'node:path';

const [mode, url, output, profile] = process.argv.slice(2);
const chrome = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const log = await fs.open(path.join(output, 'chrome.log'), 'a');
const child = spawn(chrome, [
  `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--headless=new', '--no-first-run',
  '--no-default-browser-check', '--disable-background-networking',
  '--window-size=640,425', 'about:blank',
], { stdio: ['ignore', log.fd, log.fd] });
await log.close();

async function waitFor(work, reason, ms = 45000) {
  const end = performance.now() + ms;
  while (performance.now() < end) {
    const result = await work();
    if (result) return result;
    await new Promise(resolve => setTimeout(resolve, 25));
  }
  throw new Error(`Timed out waiting for ${reason}`);
}
const save = (name, value) => fs.writeFile(path.join(output, name), JSON.stringify(value, null, 2));
let socket;
try {
  const connection = await waitFor(async () => {
    if (child.exitCode !== null) throw new Error('Chrome exited');
    return fs.readFile(path.join(profile, 'DevToolsActivePort'), 'utf8').catch(error => {
      if (error.code !== 'ENOENT') throw error;
    });
  }, 'Chrome DevTools');
  const [port, address] = connection.trim().split('\n');
  socket = new WebSocket(`ws://127.0.0.1:${port}${address}`);
  await new Promise((ok, fail) => {
    socket.addEventListener('open', ok, { once: true });
    socket.addEventListener('error', fail, { once: true });
  });
  const calls = new Map();
  let serial = 0;
  socket.addEventListener('message', event => {
    const message = JSON.parse(event.data);
    const call = calls.get(message.id);
    if (!call) return;
    clearTimeout(call.timer);
    calls.delete(message.id);
    if (message.error) call.fail(Error(message.error.message));
    else call.ok(message.result);
  });
  const call = (method, params = {}, sessionId) => new Promise((ok, fail) => {
    const id = ++serial;
    const timer = setTimeout(() => { calls.delete(id); fail(Error(`${method} timed out`)); }, 30000);
    calls.set(id, {ok, fail, timer});
    socket.send(JSON.stringify({ id, method, params, sessionId }));
  });
  const version = await call('Browser.getVersion');
  const gpu = await call('SystemInfo.getInfo');
  await save('browser-gpu.json', { version, gpu });
  assert.match(JSON.stringify(gpu.gpu.devices), /Apple M3 Max/);
  assert.equal(gpu.gpu.featureStatus.webgpu, 'enabled');

  async function page() {
    const { targetId } = await call('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await call('Target.attachToTarget', { targetId, flatten: true });
    const run = (method, params = {}) => call(method, params, sessionId);
    const evalPage = async expression => {
      const result = await run('Runtime.evaluate', {expression, returnByValue: true, awaitPromise: true});
      if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails));
      return result.result.value;
    };
    await run('Page.enable');
    await run('Page.bringToFront');
    await run('Page.addScriptToEvaluateOnNewDocument', { source: 'window.thrumManual = true;' });
    await run('Emulation.setDeviceMetricsOverride', { width: 640, height: 360, deviceScaleFactor: 1, mobile: false });
    await run('Page.navigate', {url});
    await waitFor(async () => {
      const state = await evalPage(`({ready: !!window.thrum, error: document.querySelector('#error')?.textContent})`);
      if (state.error) throw Error(state.error);
      return state.ready;
    }, 'game page');
    await evalPage('window.thrumManualTime = 0; window.thrum.visible(true, 0);');
    let t = 0;
    async function frame() {
      t += 1000 / 60;
      await waitFor(() => evalPage(`window.thrumManualTime = ${t}; window.thrum.frame(${t})`), 'WebGPU submission');
      return evalPage('JSON.parse(window.thrum.witness())');
    }
    const key = (code, down) => run('Input.dispatchKeyEvent', {
      type: down ? 'rawKeyDown' : 'keyUp', code, key: code.at(-1).toLowerCase(),
    });
    return { close: () => call('Target.closeTarget', { targetId }), frame, key, evaluate: evalPage };
  }

  if (mode === 'match') {
    const config = await fs.readFile(path.join(output, 'match-config.json'), 'utf8')
      .then(JSON.parse, error => { if (error.code !== 'ENOENT') throw error; return {}; });
    const game = await page();
    async function paced() {
      await new Promise(resolve => setTimeout(resolve, 16));
      return game.frame();
    }
    const admitted = await waitFor(async () => {
      const row = await paced();
      return row.match?.local_seat !== null && row.match?.local_seat !== undefined && row;
    }, 'confirmed local match seat');
    if (config.waitForPeerMs) {
      assert(admitted.match.scene_type.endsWith('::Lobby'), admitted);
      await fs.writeFile(path.join(output, 'chrome-in-lobby'), '');
      await waitFor(async () => {
        await paced();
        return fs.stat(path.join(output, 'start-game')).then(() => true, () => false);
      }, 'both guests in the windowless lobby', config.waitForPeerMs);
    }
    if (config.start) {
      await game.key(config.start, true);
      await paced();
      await game.key(config.start, false);
    }
    let intermission = false;
    let firstWave;
    const initial = await waitFor(async () => {
      const row = await paced();
      if (!row.match?.scene_type.endsWith('::Arena')
        || !row.ui_text.some(text => text.startsWith('Wave '))) return null;
      if (!config.upgrade) return row;
      if (!firstWave) {
        firstWave = row;
        await save('chrome-late-join.json', firstWave);
      }
      // Start the three movement inputs with a complete wave ahead. A guest
      // can arrive just before a modal locks movement in the current wave.
      intermission ||= row.ui_text.some(text => text.endsWith('/ 0 followers'));
      return intermission
        && row.ui_text.some(text => /\/ [1-9]\d* followers$/.test(text))
        && !row.ui_text.includes('More damage') && row;
    }, 'first confirmed play picture');
    await fs.writeFile(path.join(output, 'chrome-in-play'), '');
    const trace = config.waitForPeerMs ? [admitted, initial] : [initial];
    await game.key('KeyW', true);
    for (let frame = 0; frame < 90; ++frame) trace.push(await paced());
    await game.key('KeyW', false);

    if (config.upgrade) {
      await waitFor(async () => {
        const row = await paced();
        trace.push(row);
        return row.ui_text.includes('More damage');
      }, 'the Chrome guest’s between-wave upgrade offer', 25000);
      await game.key('KeyU', true);
      trace.push(await paced());
      await game.key('KeyU', false);
      await waitFor(async () => {
        const row = await paced();
        trace.push(row);
        return row.ui_text.includes('Upgrades [0, 0, 1, 0]')
          && row.ui_text.includes('Damage [1, 1, 2, 0]')
          && !row.ui_text.includes('More damage');
      }, 'the same guest’s confirmed damage upgrade', 15000);
      // The intermission has no followers. Submit the upgraded hero with
      // the next crowd in play, rather than a cleared arena.
      await waitFor(async () => {
        const row = await paced();
        trace.push(row);
        return row.ui_text.some(text => /\/ [1-9]\d* followers$/.test(text));
      }, 'the next combat wave with the confirmed upgrade', 25000);
      for (let frame = 0; frame < 8; ++frame) trace.push(await paced());
    }

    const capture = await game.evaluate('thrum.capture(); true');
    assert(capture);
    const witness = await paced();
    const submitted = await waitFor(() => game.evaluate(`(() => {
      const image = thrum.poll();
      if (!image) return null;
      const {pixels, ...record} = image;
      return {record, rgba: Array.from(pixels)};
    })()`), 'fixed Chrome T2 output');
    assert.equal(submitted.record.tick, witness.commit_tick);
    await fs.writeFile(path.join(output, 'chrome-play.rgba'), Buffer.from(submitted.rgba));
    await save('chrome-play.json', {mode: 'fixed', record: submitted.record, witness});
    trace.push(witness);
    await save('chrome-match-trace.json', trace);
    if (config.defeat) {
      const ended = [];
      await waitFor(async () => {
        const row = await paced();
        if (!row.match?.scene_type.endsWith('::Ended')) return false;
        if (row.ui_text.includes('Defeat')) ended.push(row);
        const span = ended.length >= 2
          ? ended[ended.length - 1].match.commit_tick - ended[0].match.commit_tick
          : 0;
        return ended.length >= 12 && (ended.length >= 90 || span >= 120);
      }, 'the last hero to fall and the defeat screen to draw', 90000);
      await save('chrome-defeat.json', ended);
    }
    await game.close();
  } else if (mode === 'replay') {
    const expected = JSON.parse(await fs.readFile(path.join(output, 'mac-end.json'), 'utf8'));
    const game = await page();
    const trace = [];
    while (true) {
      const witness = await game.frame();
      trace.push(witness);
      if (witness.commit_tick >= expected.commit_tick) break;
      assert(trace.length < expected.commit_tick + 30);
    }
    const end = trace.at(-1);
    await save('chrome-trace.json', trace);
    for (const field of ['commit_tick', 'pose', 'digest']) assert.deepEqual(end[field], expected[field], field);
    await game.close();
  } else {
    const first = await page();
    const before = await first.frame();
    assert.equal(before.commit_tick, 0);
    assert(before.ui_text.includes('Personal best 0'), before.ui_text);
    await first.key('KeyD', true);
    for (let i = 0; i !== 8; ++i) await first.frame();
    await first.key('KeyD', false);
    const saved = await waitFor(async () => {
      const witness = await first.frame();
      return witness.ui_text.includes('Both writes complete') && witness;
    }, 'both IndexedDB commits');
    assert(saved.ui_text.includes('Checkpoint 7'), saved.ui_text);
    assert(saved.ui_text.includes('Personal best 7'), saved.ui_text);
    await first.close();

    const fresh = await page();
    const loaded = await fresh.frame();
    assert.equal(loaded.commit_tick, 0);
    assert(loaded.ui_text.includes('Personal best 7'), loaded.ui_text);
    assert(loaded.ui_text.includes('Checkpoint 0'), loaded.ui_text);
    await fresh.key('KeyR', true);
    await fresh.frame();
    await fresh.key('KeyR', false);
    const restored = await waitFor(async () => {
      const witness = await fresh.frame();
      return witness.ui_text.includes('Checkpoint 7') && witness;
    }, 'restored checkpoint in the fresh page');
    await save('storage-trace.json', { before, saved, loaded, restored });
    await fresh.close();
  }
} finally {
  socket?.close();
  child.kill();
  if (child.exitCode === null && child.signalCode === null) await new Promise(resolve => child.once('exit', resolve));
}
