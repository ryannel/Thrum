// The ordinary game page supplies one report for every observed submission.
import fs from 'node:fs/promises';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
export const cloudCases = ['clouds-first-frame', 'clouds-local-volumes', 'clouds-state', 'clouds-placed', 'clouds-controls', 'clouds-ground-controls'];

export function cloudObserver(mode) {
  const ground = mode === 'clouds-state';
  return `
    globalThis.thrumCloudCheck = {enabled: ${!['clouds-placed', 'clouds-controls', 'clouds-ground-controls'].includes(mode)}, ground: ${ground}, frames: [], visibility: [], gpuErrors: []};
    const requestDevice = GPUAdapter.prototype.requestDevice;
    GPUAdapter.prototype.requestDevice = async function(...args) {
      const device = await Reflect.apply(requestDevice, this, args);
      device.addEventListener('uncapturederror', event => {
        thrumCloudCheck.gpuErrors.push(event.error.message);
      });
      return device;
    };
    document.addEventListener('visibilitychange', () => {
      thrumCloudCheck.visibility.push({hidden: document.hidden, time: performance.now()});
    });
  `;
}

export async function preparePlacedClouds(files, output, repo) {
  const source = path.join(output, 'placed-source');
  const store = path.join(output, 'placed-store');
  execFileSync('cargo', ['run', '--locked', '--offline', '--release', '-p', 'v1-game',
    '--example', 'cook_cloud_library', '--', source, store], { cwd: repo, stdio: 'inherit' });
  const file = bytes => ({ bytes, type: 'application/octet-stream' });
  files.set('/head', file(await fs.readFile(path.join(store, 'HEAD'))));
  for (const shard of await fs.readdir(path.join(store, 'cas'))) {
    for (const hash of await fs.readdir(path.join(store, 'cas', shard))) {
      files.set(`/cas/${hash}`, file(await fs.readFile(path.join(store, 'cas', shard, hash))));
    }
  }
}

export async function qualifyClouds({ cdp, sessionId, targetId, mode, poll, game, timeout, waitFor, destroy }) {
  if (mode === 'clouds-ground-controls') {
    return qualifyGroundControls({ game, poll, timeout, waitFor });
  }
  if (mode === 'clouds-controls') {
    return qualifyControls({ game, poll, timeout, waitFor });
  }
  const read = async () => {
    await poll();
    const state = await game.invoke(`return {
      frames: thrumCloudCheck.frames,
      visibility: thrumCloudCheck.visibility,
      gpuErrors: thrumCloudCheck.gpuErrors,
      hidden: document.hidden,
      fault: game.graphics_fault(),
      tick: Number(game.committed_tick()),
      presented: Number(game.presented()),
      report: game.report(),
    };`);
    if (state.gpuErrors.length) throw new Error(`WebGPU errors: ${state.gpuErrors.join('\n')}`);
    return state;
  };
  const deadline = Date.now() + timeout;
  const until = (condition, description) => waitFor(async () => {
    const state = await read();
    return condition(state) ? state : undefined;
  }, Math.max(0, deadline - Date.now()), description);
  if (mode === 'clouds-placed') {
    await game.invoke("game.edit_control('camera.yaw', -65, performance.now()); game.edit_control('camera.pitch', 14, performance.now());");
    const resident = await waitFor(async () => {
      await read();
      const report = await game.invoke("return JSON.parse(game.placed_cloud_report() ?? 'null');");
      return report?.volume_instances > 0 ? report : undefined;
    }, timeout, 'submitted placed-cloud lease');
    for (const name of ['cloud-library', 'cloud-growth']) {
      if (!resident.resources.some(([resource, bytes]) => resource === `${name} R8Unorm` && bytes > 0)) {
        throw new Error(`Portable WebGPU did not resolve ${name} as R8Unorm`);
      }
    }
    await game.invoke('thrumCloudCheck.enabled = true;');
    const visible = await until(value => value.frames.find(row => row.visible_trace_texels > 0), 'visible placed cloud');
    await game.invoke('thrumCloudCheck.enabled = false;');
    const final = await read();
    return { target: 'chrome-webgpu', resident, visible: visible.frames.at(-1), gpuErrors: final.gpuErrors };
  }
  const localVolumes = mode === 'clouds-local-volumes';
  const cleanFrame = row =>
    row.weather_texels[0] > 0 && row.weather_texels[1] > 0 && row.weather_rows.length === 4 &&
    row.weather_volume?.key_ticks.length > 0 && row.weather_volume.samples > 0 &&
    (localVolumes || row.weather_volume.key_ticks.length === 30);
  const initial = await until(value => value.frames.length > 0, 'first submitted cloud frame');
  const first = initial.frames[0];
  if (first.presented !== 1 || first.generation !== 1 || first.tick !== 0 || !cleanFrame(first)) {
    throw new Error(`First submission was not a verified cloud frame: ${JSON.stringify(first)}`);
  }
  if (mode === 'clouds-first-frame' || localVolumes) {
    if (!(first.visible_trace_texels > 0)) throw new Error('First submission has no visible cloud trace texels');
    await game.invoke('thrumCloudCheck.hold = true;');
    const final = await until(state => state.frames.length === state.presented, 'first-frame readbacks drained');
    const active = await game.invoke("return JSON.parse(game.cloud_capture_settings() ?? 'null');");
    if (localVolumes && (!active?.form_digest || active.cloud_refresh_stride !== 2 || !active.world_light)) {
      throw new Error(`The plain game did not submit local volumes: ${JSON.stringify(active)}`);
    }
    return {first, active, gpuErrors: final.gpuErrors, scope: 'Visible cloud trace and whole submitted weather map, including exact lattice identities and comparison against the CPU field at the Metal tolerance'};
  }
  const before = await until(({frames}) => frames.length >= 3 && frames.every(row => row.tick === first.tick), 'repeated submitted tick');
  await game.invoke('game.set_paused(false, performance.now());');
  const partial = await until(({frames}) => frames.some(row => row.weather_rows.some(level => level.current_rows > 0 &&
    level.current_rows < 256) && row.ground.reference_texels.some(count => count > 0 && count < 256 * 256)), 'partially refreshed weather and Sun rows');

  const { targetId: other } = await cdp.call('Target.createTarget', { url: 'about:blank', background: true });
  let hidden, resumed;
  try {
    await cdp.call('Target.activateTarget', { targetId: other });
    hidden = await until(state => state.hidden && state.frames.length === state.presented, 'hidden tab with all submissions checked');
    await new Promise(resolve => setTimeout(resolve, 700));
    const held = await read();
    if (!held.hidden || held.presented !== hidden.presented || held.tick !== hidden.tick) {
      throw new Error('Cloud game submitted or ticked while its Chrome tab was hidden');
    }
    await cdp.call('Target.activateTarget', { targetId });
    resumed = await until(value => !value.hidden && value.frames.length > hidden.presented, 'first checked frame after showing the tab');
  } finally {
    await cdp.call('Target.closeTarget', { targetId: other });
  }

  const hitch = await game.invoke(`
    const start = performance.now();
    const tick = Number(game.committed_tick());
    const presented = Number(game.presented());
    // Rebase the admission clock ahead of the block so slow diagnostic
    // readback callbacks cannot turn this bounded hitch into a clock overload.
    game.set_paused(true, start);
    game.set_paused(false, start);
    while (performance.now() - start < 55) { /* block the actual page event loop */ }
    const result = {start, end: performance.now(), tick, presented, throughTick: tick + 3};
    thrumCloudCheck.hitch = result;
    return result;
  `);
  const afterHitch = await until(({frames}) => frames.find(row => row.presented === hitch.presented + 1),
    'first checked submission after the page hitch');
  const gap = afterHitch.frames.find(row => row.presented === hitch.presented + 1);
  const prior = afterHitch.frames.find(row => row.presented === hitch.presented);
  if (!prior || gap.generation !== prior.generation || gap.tick - prior.tick < 3 ||
      gap.callback_ms < hitch.end) {
    throw new Error(`No multi-turn hitch on the original device: ${JSON.stringify({hitch, prior, gap})}`);
  }
  checkVolumeTurns(prior, gap);
  await game.invoke('delete thrumCloudCheck.hitch;');
  await game.invoke('thrumCloudCheck.hold = true;');
  await until(value => value.frames.length === value.presented, 'readbacks drained before device destruction');
  await destroy();
  const lost = await until(value => /^Destroyed:/.test(value.fault ?? '') && value.frames.length === value.presented, 'device lost after checked submissions');
  await game.invoke('thrumCloudCheck.hold = false; thrumCloudCheck.resume();');
  await until(value => value.tick > lost.tick && value.presented === lost.presented, 'world ticks with no lost-device submissions');
  await game.invoke('document.querySelector("#restore-graphics").click();');
  await until(value => !value.fault && value.frames.filter(row => row.generation === 2).length >= 3, 'three checked replacement-device frames');
  await game.invoke('thrumCloudCheck.hold = true;');
  const final = await until(value => value.frames.length === value.presented, 'replacement readbacks drained');
  const firstReplacement = final.frames.find(row => row.generation === 2);
  if ([first, firstReplacement].some(row => !row.ground.reference_texels.every(count => count === 256 * 256)) ||
      firstReplacement.presented !== lost.presented + 1 ||
      [...firstReplacement.weather_rows, ...firstReplacement.ground.rows].some(row => row.oldest_tick !== firstReplacement.tick)) {
    throw new Error('Replacement device did not rebuild every row on its first submission');
  }
  for (const row of [first, firstReplacement]) {
    if (row.weather_volume.shown_tick !== row.tick ||
        row.weather_volume.key_ticks.some(([older, newer]) => older !== row.tick || newer !== row.tick)) {
      throw new Error('Weather-volume reset must seed both keys of every part from the submitted tick');
    }
  }
  for (let i = 1; i < final.frames.length; i++) {
    const row = final.frames[i], previous = final.frames[i - 1];
    if (row.generation !== previous.generation) continue;
    checkVolumeTurns(previous, row);
  }
  if (final.frames.some((row, i) => row.presented !== i + 1 || !cleanFrame(row) || !row.ground?.shade_texels ||
      (i > 0 && row.tick < final.frames[i - 1].tick))) {
    throw new Error('Missing, clear, or out-of-order cloud submission in the lifecycle record');
  }
  if (!final.visibility.some(edge => edge.hidden) || !final.visibility.some(edge => !edge.hidden)) {
    throw new Error('Chrome tab visibility did not change in both directions');
  }
  return { frames: final.frames, visibility: final.visibility, gpuErrors: final.gpuErrors, repeated_through: before.presented,
    partial_refresh_by: partial.presented, hidden_at: hidden.presented, resumed_at: resumed.presented,
    hitch, after_hitch: gap.presented, lost_at: lost.presented, first_replacement: firstReplacement.presented,
    scope: 'Every observed actual page submission; weather against its CPU row source; every written Sun-path ground slice against an independent march through the verified weather map, retained rows against the last observed write, and every packed ground texel against those slices, with cadence bounds' };
}

function checkVolumeTurns(previous, row) {
  const current = row.weather_volume;
  const prior = previous.weather_volume;
  const interval = current.key_ticks.length;
  const crossed = Math.min(interval, row.tick - previous.tick);
  for (let part = 0; part < interval; part++) {
    const sinceTurn = (row.tick % interval + interval - (part + 1)) % interval;
    const expected = sinceTurn < crossed ? [prior.key_ticks[part][1], row.tick] : prior.key_ticks[part];
    if (current.key_ticks[part].some((key, index) => key !== expected[index])) {
      throw new Error(`Weather-volume part ${part}: expected keys ${expected}, got ${current.key_ticks[part]}`);
    }
  }
}

async function qualifyControls({ game, poll, timeout, waitFor }) {
  const schema = await game.invoke("return JSON.parse(game.controls_json()).controls;");
  const expected = [
    ['clouds.coverage', 'Coverage', 0, 100, '%'],
    ['clouds.type', 'Cloud type', 0, 1, ''],
    ['clouds.wind_speed', 'Wind speed', 0, 40, 'm/s'],
    ['clouds.wind_direction', 'Wind direction', 0, 360, '°'],
    ['clouds.time_lapse', 'Weather time-lapse', 1, 60, '×'],
    ['clouds.overlay', 'Internal field', 0, 7, ''],
    ['sky.solar_time', 'Solar time', 0, 24, 'h'],
  ];
  for (const [key, label, min, max, unit] of expected) {
    const control = schema.find(control => control.key === key);
    if (control?.label !== label || control.kind !== 'slider' ||
        control.min !== min || control.max !== max || control.display.unit !== unit) {
      throw new Error(`Wrong cloud control schema: ${JSON.stringify(control)}`);
    }
    const shown = await game.invoke(`
      const row = document.querySelector('[data-control="' + ${JSON.stringify(key)} + '"]');
      return [row?.querySelector('span')?.textContent, row?.querySelector('input')?.min,
              row?.querySelector('input')?.max];`);
    if (shown.join() !== [label, min, max].join()) throw new Error(`Wrong rendered control: ${key}`);
  }
  const initialReport = await waitFor(async () => {
    await poll();
    const status = await game.invoke("return document.querySelector('#params-status').textContent;");
    return status || undefined;
  }, timeout, 'cloud parameter file report');
  if (!/^clouds-low-sun.params.json: \d+ changed, \d+ unchanged, 0 refused$/.test(initialReport)) {
    throw new Error(`Cloud parameter file refused: ${initialReport}`);
  }
  const presets = [];
  for (const [name, coverage, type] of [['clear', 0, 1], ['fair', 50, 1],
      ['broken', 72.6, 0.42], ['overcast', 100, 0]]) {
    const state = await game.invoke(`return (async () => {
      const file = await fetch(${JSON.stringify('clouds-' + name + '.params.json')});
      if (!file.ok) throw new Error('Preset file did not load');
      const refused = game.apply_params(await file.text());
      const values = Object.fromEntries(JSON.parse(game.controls_json()).controls
        .filter(control => control.key.startsWith('clouds.'))
        .map(control => [control.key, control.value]));
      return {refused, values};
    })();`);
    if (state.refused || state.values['clouds.coverage'] !== coverage || state.values['clouds.type'] !== type ||
        state.values['clouds.wind_speed'] !== 10 || state.values['clouds.wind_direction'] !== 0 ||
        state.values['clouds.time_lapse'] !== 1 || state.values['clouds.overlay'] !== 0) {
      throw new Error(`Preset ${name} did not apply: ${JSON.stringify(state)}`);
    }
    presets.push({ name, ...state });
  }
  const start = await game.invoke("return Number(game.presented());");
  await waitFor(async () => {
    await poll();
    const health = await game.invoke(`return { presented: Number(game.presented()),
      fault: game.graphics_fault(), errors: thrumCloudCheck.gpuErrors };`);
    if (health.fault || health.errors.length) throw new Error(JSON.stringify(health));
    return health.presented > start;
  }, timeout, 'submitted frame after preset edits');
  return { target: 'chrome-webgpu', schema, initialReport, presets };
}

async function qualifyGroundControls({ game, poll, timeout, waitFor }) {
  const read = () => game.invoke(`return {
    controls: JSON.parse(game.controls_json()).controls.filter(control => control.key.startsWith('clouds.')),
    report: document.querySelector('#params-status').textContent,
    presented: Number(game.presented()),
    errors: thrumCloudCheck.gpuErrors,
  };`);
  const initial = await read();
  if (!/^clouds-ground-study.params.json: \d+ changed, \d+ unchanged, 0 refused$/.test(initial.report)) {
    throw new Error(`Ground parameter file refused: ${initial.report}`);
  }
  for (const [key, label, kind, min, max, unit] of [
    ['mist_amount', 'Mist amount', 'slider', 0, 1, ''],
    ['fog_amount', 'Fog bank amount', 'slider', 0, 1, ''],
    ['moisture', 'Moisture', 'slider', 0, 1, ''],
    ['visual_range', 'Clear-air visual range', 'slider', 3, 300, 'km'],
    ['angstrom_exponent', 'Ångström exponent', 'slider', 0, 2, ''],
    ['radiative_day', 'Radiative day', 'toggle'],
    ['overlay', 'Internal field', 'slider', 0, 10, ''],
  ]) {
    const fullKey = 'clouds.' + key;
    const spec = initial.controls.find(control => control.key === fullKey);
    const shown = await game.invoke(`return !!document.querySelector('[data-control="${fullKey}"] input');`);
    if (!shown || spec?.label !== label || spec.kind !== kind ||
        (kind === 'slider' && (spec.min !== min || spec.max !== max || spec.display.unit !== unit))) {
      throw new Error(`Wrong Ground control ${fullKey}: ${JSON.stringify(spec)}`);
    }
  }
  const fields = ['mist_amount', 'fog_amount', 'moisture', 'visual_range', 'angstrom_exponent', 'radiative_day', 'overlay'];
  const values = state => fields.map(key => state.controls.find(spec => spec.key === 'clouds.' + key).value);
  const presets = [];
  for (const [name, expected] of [
    ['dawn-mist', [1, 0, 1, 60, 0, true, 0]],
    ['sea-fog', [0, 0.75, 0.9, 35, 0, false, 0]],
    ['reload-params', [0.6, 0.3, 0.8, 85, 1.3, false, 9]],
  ]) {
    const before = await read();
    const selector = name === 'reload-params' ? '#reload-params' : `[data-ground-preset="${name}"]`;
    await game.invoke(`const button = document.querySelector(${JSON.stringify(selector)});
      if (!button || button.hidden) throw new Error('Ground preset button is unavailable');
      button.click();`);
    const state = await waitFor(async () => {
      await poll();
      const current = await read();
      if (current.errors.length) throw new Error(current.errors.join('\n'));
      return current.presented > before.presented && JSON.stringify(values(current)) === JSON.stringify(expected)
        ? current : undefined;
    }, timeout, `submitted Ground frame after ${name}`);
    presets.push({ name, values: values(state), presented: state.presented });
  }
  return { target: 'chrome-webgpu', schema: initial.controls, initialReport: initial.report, presets };
}
