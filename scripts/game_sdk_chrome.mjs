// Drive the actual SDK browser page through Chrome and retain only its submitted frames.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import path from 'node:path';
import { crc32, deflateSync } from 'node:zlib';
import { captureJourney } from './player_sdk.mjs';

const [url, output, game, profile, sheet, edited] = process.argv.slice(2);
const journey = game === 'player-battery' ? JSON.parse(await fs.readFile(path.join(output, 'replay.json'))) : null;
const chrome = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const log = await fs.open(path.join(output, 'chrome.log'), 'a');
const child = spawn(chrome, [
  `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--headless=new',
  '--no-first-run', '--no-default-browser-check', '--disable-background-networking',
  '--window-size=640,425', 'about:blank',
], { stdio: ['ignore', log.fd, log.fd] });
await log.close();

async function waitFor(run, what, limit = 20000) {
  const end = performance.now() + limit;
  while (performance.now() < end) {
    const result = await run();
    if (result) return result;
    await pause(20);
  }
  throw new Error(`timed out waiting for ${what}`);
}

function client(socket) {
  let next = 0;
  const pending = new Map();
  socket.addEventListener('message', (event) => {
    const message = JSON.parse(event.data);
    const call = pending.get(message.id);
    if (!call) return;
    clearTimeout(call.timer);
    pending.delete(message.id);
    if (message.error) call.reject(new Error(message.error.message));
    else call.resolve(message.result);
  });
  return (method, params = {}, sessionId) => new Promise((resolve, reject) => {
    const id = ++next;
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error(`${method} timed out`));
    }, 30000);
    pending.set(id, { resolve, reject, timer });
    socket.send(JSON.stringify({ id, method, params, sessionId }));
  });
}

function png(width, height, pixels) {
  const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  const head = Buffer.alloc(13);
  head.writeUInt32BE(width);
  head.writeUInt32BE(height, 4);
  head[8] = 8;
  head[9] = 6;
  const row = width * 4;
  const filtered = Buffer.alloc((row + 1) * height);
  for (let y = 0; y < height; y += 1) {
    pixels.copy(filtered, y * (row + 1) + 1, y * row, (y + 1) * row);
  }
  const chunk = (name, bytes) => {
    const header = Buffer.alloc(8);
    header.writeUInt32BE(bytes.length);
    header.write(name, 4, 4, 'ascii');
    const checksum = Buffer.alloc(4);
    checksum.writeUInt32BE(crc32(Buffer.concat([header.subarray(4), bytes])));
    return Buffer.concat([header, bytes, checksum]);
  };
  return Buffer.concat([signature, chunk('IHDR', head), chunk('IDAT', deflateSync(filtered)), chunk('IEND', Buffer.alloc(0))]);
}

let socket;
let status = 0;
try {
  const endpoint = await waitFor(async () => {
    if (child.exitCode !== null) throw new Error('Chrome exited');
    return fs.readFile(path.join(profile, 'DevToolsActivePort'), 'utf8').catch((error) => {
      if (error.code !== 'ENOENT') throw error;
    });
  }, 'DevTools');
  const [port, address] = endpoint.trim().split('\n');
  socket = new WebSocket(`ws://127.0.0.1:${port}${address}`);
  await new Promise((resolve, reject) => {
    socket.addEventListener('open', resolve, { once: true });
    socket.addEventListener('error', reject, { once: true });
  });
  const call = client(socket);
  const version = await call('Browser.getVersion');
  const gpu = await call('SystemInfo.getInfo');
  await fs.writeFile(path.join(output, 'browser-gpu.json'), JSON.stringify({ version, gpu }, null, 2));
  assert.match(JSON.stringify(gpu.gpu.devices), /Apple M3 Max/);
  assert.equal(gpu.gpu.featureStatus.webgpu, 'enabled');
  const { targetId } = await call('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await call('Target.attachToTarget', { targetId, flatten: true });
  const run = (method, params = {}) => call(method, params, sessionId);
  const evaluate = async (expression) => {
    const result = await run('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails));
    return result.result.value;
  };
  await run('Page.enable');
  await run('Page.bringToFront');
  await run('Page.addScriptToEvaluateOnNewDocument', { source: 'window.thrumManual = true;' });
  const [width, height] = journey?.extent ?? [640, 360];
  await run('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
  await run('Page.navigate', { url });
  await waitFor(async () => {
    const state = await evaluate('({ ready: !!window.thrum, error: document.querySelector("#error")?.textContent, exports: window.thrumExports })');
    if (state.error) throw new Error(`game refused: ${state.error}`);
    return state.ready;
  }, `${game} WASM game`, 60000);
  if (journey) {
    await captureJourney({ url, output, journey, run, evaluate, waitFor, device: gpu.gpu.devices[0], version });
  } else {
  await evaluate('window.thrumManual = true; window.thrum.visible(true, performance.now())');
  const frameTime = await evaluate('performance.now()');
  await evaluate('window.thrum.frame(' + frameTime + ')');
  if (game === 'named-scene') {
    const world = await evaluate('JSON.parse(window.thrum.witness())');
    assert.deepEqual(world.scene_references, ['foundry']);
    await fs.writeFile(path.join(output, 'scene.json'), JSON.stringify(world, null, 2));
  } else {
  await evaluate('window.thrum.capture()');
  const images = [];
  const input = [];
  const key = async (code, pressed, step) => {
    const keyName = code.startsWith('Key') ? code.at(-1).toLowerCase() : code === 'Space' ? ' ' : code;
    await run('Input.dispatchKeyEvent', { type: pressed ? 'rawKeyDown' : 'keyUp', code, key: keyName });
    input.push({ code, pressed, step });
  };
  const toggle = async (code, step) => { await key(code, true, step); await key(code, false, step); };
  const image = async (label, extent = [640, 360]) => {
    const raw = await waitFor(() => evaluate(`(() => {
      const picture = window.thrum.poll();
      if (!picture || picture.width !== ${extent[0]} || picture.height !== ${extent[1]}) return null;
      const { pixels, ...meta } = picture;
      let bytes = '';
      for (let index = 0; index < pixels.length; index += 8192)
        bytes += String.fromCharCode(...pixels.subarray(index, index + 8192));
      return { meta, base64: btoa(bytes) };
    })()`), 'submitted engine pixels');
    const bytes = Buffer.from(raw.base64, 'base64');
    const file = `${String(images.length).padStart(4, '0')}-${label}.png`;
    await fs.writeFile(path.join(output, file), png(raw.meta.width, raw.meta.height, bytes));
    let editedPixels = 0;
    for (let i = 0; i < bytes.length; i += 4) {
      if (bytes[i] > 155 && bytes[i + 1] < 95 && bytes[i + 2] > 155) editedPixels += 1;
    }
    const world = await evaluate('window.thrum.witness ? JSON.parse(window.thrum.witness()) : null');
    assert.equal(raw.meta.tick, world.commit_tick, 'the readback matches this submitted publication');
    images.push({ ...raw.meta, world, file, editedPixels, mode: label, rgba_sha256: createHash('sha256').update(bytes).digest('hex') });
  };
  const click = async () => {
    await run('Input.dispatchMouseEvent', { type: 'mousePressed', button: 'left', clickCount: 1, x: 320, y: 180 });
    await run('Input.dispatchMouseEvent', { type: 'mouseReleased', button: 'left', clickCount: 1, x: 320, y: 180 });
  };
  const pointerState = () => evaluate(`({
    locked: document.pointerLockElement === document.querySelector('#game'),
    wanted: window.thrum.wantsPointer(),
    focused: document.hasFocus(),
    visible: !document.hidden,
    error: document.querySelector('#error').textContent
  })`);
  const acquirePointer = async (step) => {
    await run('Page.bringToFront');
    const state = await waitFor(async () => {
      const current = await pointerState();
      return current.focused && current.visible && current;
    }, `owned Chrome page focused for the gesture at step ${step}`, 5000);
    assert.ok(state.wanted && !state.locked && !state.error, JSON.stringify(state));
    await click();
  };
  const pointerTransition = async (step, locked) => {
    const state = await waitFor(async () => {
      const current = await pointerState();
      assert.equal(current.error, '', JSON.stringify({ step, ...current }));
      return current.locked === locked && current;
    }, `pointer ${locked ? 'grab' : 'release'} at step ${step}`, 5000)
      .catch(async (error) => { throw new Error(`${error.message}: ${JSON.stringify(await pointerState())}`); });
    input.push({ step, ...state });
  };
  let fixedTime = frameTime;
  const interval = 1000 / 60;
  const cameraTargetError = (row) => Math.max(...row.world.previous_pose.map((start, axis) => {
    const target = start + row.alpha * (row.world.pose[axis] - start);
    return Math.abs(row.world.camera[axis] - target);
  }));
  for (let step = 0; step < 56; step += 1) {
    if (step === 15 && sheet) {
      const staging = sheet + '.editing';
      await fs.copyFile(edited, staging);
      await fs.rename(staging, sheet);
      input.push({ step, sheet: 'roofs/roofs.png', action: 'save' });
      await pause(1750);
    }
    if (step === (game === 'skylark' ? 4 : 2)) await key('KeyD', true, step);
    if (game === 'skylark') {
      if (step === 0 || step === 3) await toggle('Tab', step);
      if (step === 1) {
        await evaluate(`(() => {
          const canvas = document.querySelector('#game');
          const request = canvas.requestPointerLock.bind(canvas);
          const pointer = window.thrum.pointer;
          window.menuClick = { wanted: window.thrum.wantsPointer(), requests: 0, buttons: [] };
          canvas.requestPointerLock = (...args) => { window.menuClick.requests++; return request(...args); };
          window.thrum.pointer = (...args) => {
            if (args[0] === 3) window.menuClick.buttons.push(args.slice(1));
            return pointer(...args);
          };
          canvas.addEventListener('mousedown', (event) => {
            window.menuClick.prevented = event.defaultPrevented;
            canvas.requestPointerLock = request;
          }, { once: true });
          window.addEventListener('mouseup', () => { window.thrum.pointer = pointer; }, { once: true });
        })()`);
        await click();
        const menuClick = await evaluate('window.menuClick');
        assert.deepEqual(menuClick, { wanted: false, requests: 0, buttons: [[0, 1], [0, 0]], prevented: false });
        input.push({ step, menuClick });
      }
      if (step === 5) await acquirePointer(step);
      if (step === 10) await toggle('Space', step);
      if (step === 20 || step === 28) await toggle('Escape', step);
      if (step === 34 || step === 40) await toggle('Tab', step);
      if (step === 43) await acquirePointer(step);
      if (step === 46) await toggle('KeyR', step);
      if (step === 47) await key('KeyD', false, step);
      if (step === 48) await toggle('KeyT', step);
      if (step === 49) await key('KeyD', true, step);
      if (step === 53) await evaluate('window.thrum.rewind(12)');
      if (step === 50) await toggle('KeyM', step);
    } else if (step === 30) {
      await key('KeyD', false, step);
      await key('KeyA', true, step);
    }
    fixedTime += game === 'skylark' && step === 48 ? 3 * interval : interval;
    await waitFor(() => evaluate(`window.thrum.frame(${fixedTime})`), "frame submission at step " + step);
    await image('fixed');
    if (game === 'skylark' && [8, 38, 45].includes(step)) {
      await pointerTransition(step, step !== 38);
    }
  }
  await key('KeyD', false, 56);
  await key('KeyA', false, 56);
  if (game === 'skylark') {
    assert.equal(images[21].world.game_tick, images[27].world.game_tick, 'the same game tick is shown throughout the pause');
    assert.ok(images[30].world.game_tick > images[27].world.game_tick, 'the same key resumes the game');
    assert.deepEqual(input.filter((row) => 'locked' in row).map((row) => row.locked), [true, false, true]);
    if (sheet) {
      assert.ok(images.slice(0, 15).every((row) => row.editedPixels === 0), 'original roof palette');
      assert.ok(images.slice(15, 46).some((row) => row.editedPixels > 64), 'edited roof palette in the same running page');
    }
    assert.ok(images.slice(46, 53).some((row) => row.world.tile_sheets.includes('dusk')));
    assert.ok(images.slice(54).some((row) => row.world.tile_sheets.includes('roofs')));
    const [before, cut] = images.slice(47, 49);
    assert.ok(cut.tick - before.tick >= 2, 'multiple commits before the checkpoint picture');
    assert.equal(cut.world.cut, false, 'the latest tick did not teleport');
    const travelled = Math.max(...before.world.pose.map((start, axis) => Math.abs(cut.world.pose[axis] - start)));
    assert.ok(travelled > 0.25 && cut.world.pose[0] === cut.world.previous_pose[0],
      'the hero returned to the checkpoint: ' + JSON.stringify({ before: before.world.pose, after: cut.world.pose }));
    assert.ok(cameraTargetError(cut) < 0.0001, 'the first camera picture cuts as well');
    const moving = images[52];
    assert.ok(cameraTargetError(moving) > 0.01, 'ordinary movement still damps');
  }
  const realtimeStart = performance.now();
  let timestamp = fixedTime;
  for (let frame = 0; frame < 30; frame += 1) {
    if (frame === 0) await key('KeyD', true, frame + 56);
    if (frame === 4 && game === 'skylark') await toggle('Space', frame + 56);
    if (frame === 15) {
      await key('KeyD', false, frame + 56);
      await key('KeyA', true, frame + 56);
    }
    if (frame === 28) await key('KeyA', false, frame + 56);
    const offset = performance.now();
    // Monotonic timestamps at each proof opportunity, with the page clock running.
    timestamp = fixedTime + offset - realtimeStart + 1;
    await waitFor(() => evaluate('window.thrum.frame(' + timestamp + ')'), 'realtime frame submission');
    await image('realtime');
    await pause(Math.max(0, 16.667 - (performance.now() - offset)));
  }
  const extents = game === 'skylark' ? [['wide', 864, 360], ['tall', 400, 560]] : [];
  for (const [label, width, height] of extents) {
    await run('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
    const measured = await evaluate(`(() => {
      const canvas = document.querySelector("canvas");
      canvas.width = Math.round(canvas.clientWidth * devicePixelRatio);
      canvas.height = Math.round(canvas.clientHeight * devicePixelRatio);
      return [canvas.width, canvas.height];
    })()`);
    assert.deepEqual(measured, [width, height]);
    // Use the same authored checkpoint and camera cut at each extent.
    await toggle('KeyT', images.length);
    timestamp += 1000 / 60;
    await waitFor(() => evaluate('window.thrum.frame(' + timestamp + ')'), label + ' frame submission');
    await image(label, [width, height]);
    const current = images.at(-1);
    assert.deepEqual([current.width, current.height], [width, height]);
    assert.equal(current.world.cut, true, 'the checkpoint cuts the camera at this extent');
    assert.deepEqual(current.world.camera, current.world.pose);
    if (label === 'tall') {
      assert.deepEqual(current.world.camera, images.at(-2).world.camera, 'same world rectangle');
    }
  }
  await fs.writeFile(path.join(output, 'frames.json'), JSON.stringify({ game, url, input, images }, null, 2));
  if (game === 'rockfall') {
    const focusStates = [];
    const observe = async (label) => {
      const state = await evaluate(`({
        focus: document.hasFocus(),
        hidden: document.hidden,
        world: JSON.parse(window.thrum.witness())
      })`);
      focusStates.push({ label, ...state });
      return state;
    };
    const advance = async (steps) => {
      for (let step = 0; step < steps; step += 1) {
        timestamp += 1000 / 60;
        await waitFor(() => evaluate(`window.thrum.frame(${timestamp})`), 'focus probe submission');
      }
    };
    const start = await observe('before steering');
    await key('KeyD', true, 'before hiding');
    await advance(4);
    const held = await observe('D held in the game');
    const other = await call('Target.createTarget', { url: 'about:blank' });
    try {
      const tab = await call('Target.attachToTarget', { targetId: other.targetId, flatten: true });
      await call('Page.bringToFront', {}, tab.sessionId);
      await waitFor(() => evaluate('document.hidden && !document.hasFocus()'), 'game tab loses focus');
      await observe('game hidden');
      await call('Input.dispatchKeyEvent', { type: 'keyUp', code: 'KeyD', key: 'd' }, tab.sessionId);
      await run('Page.bringToFront');
      await waitFor(() => evaluate('!document.hidden && document.hasFocus()'), 'game tab regains focus');
      timestamp = Math.max(timestamp, await evaluate('performance.now()'));
      await advance(2);
      const returned = await observe('back in the game with D up');
      await advance(6);
      const idle = await observe('six more ticks without a new key');
      await key('KeyD', true, 'fresh press after returning');
      await advance(4);
      const fresh = await observe('D pressed again in the game');
      await key('KeyD', false, 'focus probe complete');
      await fs.writeFile(path.join(output, 'blur.json'), JSON.stringify(focusStates, null, 2));
      assert.ok(held.world.pose[0] > start.world.pose[0], 'the first press steers the ship');
      assert.equal(returned.world.pose[0], held.world.pose[0], 'the hidden tab clears held steering');
      assert.ok(idle.world.commit_tick >= returned.world.commit_tick + 5, 'the returned game advances');
      assert.equal(idle.world.pose[0], returned.world.pose[0], 'the ship holds until a fresh press');
      assert.ok(fresh.world.pose[0] > idle.world.pose[0], 'a fresh press restores steering');
    } finally {
      await call('Target.closeTarget', { targetId: other.targetId });
    }
  }
  }
  }
} catch (error) {
  status = 1;
  await new Promise((resolve) => process.stderr.write((error.stack ?? String(error)) + '\n', resolve));
} finally {
  socket?.close();
  child.kill('SIGTERM');
  await waitFor(() => child.exitCode !== null || child.signalCode !== null, 'Chrome teardown').catch(() => child.kill('SIGKILL'));
}
// The capture is flushed and the owned browser has been reaped. Close any
// lingering DevTools handles so the supervising proof receives this verdict.
process.exit(status);
