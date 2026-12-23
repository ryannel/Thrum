// A separate capture driver. The deterministic route page keeps its original refusals.
import init, * as bindings from './v1_game.js';
const { create_route_game, create_sprite_game, create_sprite_probe, create_cooked_sprite_game, create_interface_text_game, fetch_cooked_valley, fetch_cooked_nav_store } = bindings;
import { startCaptureUploadWorker, uploadCapture } from './capture_upload.mjs';
const record = { done: false, complete: false, opportunities: [], images: [], actions: [], export_peak: 0 };
window.thrumCapture = record;
const query = new URL(location.href).searchParams;
const mode = query.get('mode');
const control = query.get('control');
const source = query.get('source') ?? 'sdr';
const governed = query.get('governor') === 'on';
const exitRecord = query.get('exit-record');
const forestRain = query.get('forest-day') === 'rain';
const forestDay = query.get('forest-day') === 'on' || forestRain;
const solarWindow = query.has('solar-window') ? JSON.parse(query.get('solar-window')) : null;
const frameCost = query.get('frame-cost');
const routeRecord = exitRecord || frameCost;
const daySweep = query.get('day-sweep') === 'on';
const detailedRecord = exitRecord || frameCost === 'detailed' || forestRain;
const scene = query.get('scene') ?? 'day';
const forest = scene === 'forest';
const spriteScroll = scene === 'sprites-scroll';
const spriteSheets = scene === 'sprites-sheets';
const spriteStatus = scene === 'sprites-status';
const spriteField = scene === 'sprites-field' || spriteScroll || spriteSheets || spriteStatus;
const witness = query.get('witness') ?? 'off';
const atmosphere = query.get('atmosphere') ?? 'off';
const chartTake = query.get('chart-take') ?? 'off';
const chartCadence = Number(query.get('chart-cadence'));
const chartProof = chartTake !== 'off';
const chartScrubAfter = Number(query.get('chart-scrub-after') ?? 21);
const heldSetup = witness !== 'off' || atmosphere !== 'off' || chartProof;
const atmosphereMotion = atmosphere === 'scrub' || atmosphere === 'ground-pan';
const clouds = query.get('clouds') ?? 'off';
const cloudView = query.has('cloud-view');
const cloudSpool = cloudView && control === 'ordinary' && (clouds === 'world-light-local-volumes' || clouds === 'front' || scene === 'vegetation') && mode === 'realtime';
const forestSpool = forest && mode === 'realtime' && control === 'ordinary' && source === 'sdr';
const exitSpool = query.has('exit-spool');
const routeSpool = cloudSpool || forestSpool || exitSpool;
const configuredExportSlots = Number(query.get('export-slots'));
const allowedExportSlots = atmosphereMotion || chartProof || cloudView ? [24, 32, 64, 128] : [24, 32, 64];
const exportSlots = (governed || spriteField || scene === 'exit' || forest || cloudSpool || heldSetup || clouds !== 'off') && allowedExportSlots.includes(configuredExportSlots) ? configuredExportSlots : 8;
const useUploadWorker = mode === 'realtime' && control === 'ordinary' &&
  (governed || spriteField || scene === 'exit' || forest || cloudSpool || heldSetup || clouds !== 'off');
const useAnimationFrame = (governed || scene === 'exit' || forest || atmosphereMotion || chartProof || clouds !== 'off') && mode === 'realtime' &&
  (control === 'ordinary' || control === 'off');
if (!['day', 'night', 'noon', 'exit', 'forest', 'vegetation', 'sprites-field', 'sprites-scroll', 'sprites-sheets', 'sprites-status'].includes(scene)) throw new Error('Unknown route scene');
if (!['sdr', 'scene-linear'].includes(source)) throw new Error('Unknown capture source');
const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
let hidden = document.hidden;
document.addEventListener('visibilitychange', () => { hidden ||= document.hidden; });
let game;
let hazeTake;
const inflight = new Set();
const reusablePixels = [];
let uploadWorker;
let exportError;
let withholdUntil = 0;
const fail = message => { throw new Error(message); };
function applyCaptureParameters(text, timestamp) {
  const result = JSON.parse(game.apply_parameters(text, timestamp));
  if (result.problems.length) fail(result.problems.join('; '));
}
function drain() {
  if (control === 'off' || performance.now() < withholdUntil) return;
  for (;;) {
    if (forest && inflight.size >= exportSlots) return;
    const pixels = reusablePixels.pop();
    const image = game.next_submitted_image(pixels);
    if (!image) {
      if (pixels) reusablePixels.push(pixels);
      return;
    }
    const metadata = JSON.parse(image.metadata);
    metadata.available_ms = performance.now();
    if (inflight.size >= exportSlots) {
      record.export_omissions = (record.export_omissions ?? 0) + 1;
      continue;
    }
    record.images.push(metadata);
    const ordinal = record.images.length - 1;
    const upload = uploadWorker ? uploadWorker.upload(ordinal, image).then(reply => {
      reusablePixels.push(reply.pixels);
      if (reply.retries.length) (record.export_retries ??= []).push(...reply.retries);
      if (reply.error) throw new Error(reply.error);
      if (spriteField || routeSpool) metadata.rgba_sha256 = reply.rgba_sha256;
    }) : uploadCapture(ordinal, image, retry => (record.export_retries ??= []).push(retry));
    const task = upload
      .catch(error => { exportError = String(error); }).finally(() => inflight.delete(task));
    inflight.add(task);
    record.export_peak = Math.max(record.export_peak, inflight.size);
  }
}
async function runCapture() {
  if (!['fixed', 'realtime'].includes(mode)) fail('mode must be fixed or realtime');
  if (frameCost !== null && !['control', 'detailed'].includes(frameCost)) {
    fail('This build supports only control and detailed frame cost arms');
  }
  if (hidden) fail('capture page started hidden');
  await init();
  if (spriteField) return captureSpriteField();
  let text = await (await fetch('/'+(query.get('route') ?? 'moving-v1.json'))).text();
  const route = JSON.parse(text);
  const forestDawn = forestDay && mode === 'realtime'
    ? route.origin_tick + route.checkpoints.find(key => key.name === 'dawn-cut')?.tick
    : undefined;
  if (forestDay && mode === 'realtime' && !Number.isSafeInteger(forestDawn)) {
    fail('forest-day needs the authored dawn checkpoint');
  }
  const view = cloudView ? await (await fetch('/capture-view.json')).json() : undefined;
  if (view) {
    route.render_extent = view.extent;
    text = JSON.stringify(route);
    record.cloud_view = view;
  }
  if (witness !== 'off') { route.overlay = 'reconstruction'; text = JSON.stringify(route); }
  if (scene === 'night' || scene === 'noon') {
    route.start.solar_hours = scene === 'night' ? 0 : 12;
    text = JSON.stringify(route);
  }
  if (query.get('overlay') === 'off') { route.overlay = 'off'; text = JSON.stringify(route); }
  record.effective_route = route;
  record.scene = scene;
  if (useUploadWorker) {
    uploadWorker = await startCaptureUploadWorker({ spool: routeSpool });
    const bytes = route.render_extent[0] * route.render_extent[1] * (source === 'scene-linear' ? 8 : 4);
    for (let index = 0; index < exportSlots; index++) reusablePixels.push(new Uint8Array(bytes));
  }
  record.diagnostic_clouds = query.get('diagnostic-clouds') === 'on';
  if (clouds !== 'off') record.clouds = clouds;
  const forestFauna = Boolean(query.get('fauna-store'));
  const cloudWeather = forestRain ? {forest_rain: true} : forestDay ? {forest_day: true} : forestFauna ? {forest_fauna: true} : view && !(scene === 'day' && clouds === 'off') ? {
    preset: view.preset, rate: view.weather_rate, wind: view.wind, initial_time: view.initial_time,
    placed_origin: query.get('cloud-store') ?? undefined, placement: view.placement,
  } : undefined;
  game = await create_route_game(document.querySelector('canvas'), text, query.get('diagnostic-clouds') === 'on', query.get('culling') ?? undefined, query.get('meshes') === 'on', query.get('reconstruction') === 'taau', query.get('scene') === 'exit', clouds, query.get('haze') ?? undefined, cloudWeather === undefined ? undefined : JSON.stringify(cloudWeather), forest || scene === 'vegetation', mode === 'fixed');
  if (detailedRecord || view?.pass_timings === true) {
    game.enable_exit_frame_timings();
    if (frameCost) game.observe_frame_cost();
    record.exit_frames = [];
  } else if (chartProof) {
    game.enable_exit_frame_timings();
    record.chart_frames = [];
  } else if (useAnimationFrame) game.capture_without_pass_timings();
  window.captureGame = game;
  const effect = query.get('effect') ?? 'off';
  if (!['off','slab','depth-only'].includes(effect)) fail('Unknown effect diagnostic');
  record.effect = effect;
  const cooked = await fetch_cooked_valley(query.get('assets'));
  if (forest) {
    const [manifest, ground, surface, river] = await Promise.all([
      fetch('/valley.json'), fetch('/ground.bin'), fetch('/surface.bin'), fetch('/river.bin'),
    ]);
    if (!manifest.ok || !ground.ok) fail('Missing pinned forest binding');
    if (query.get('navigation') === 'on') game.set_navigation(true, Number(query.get('navigation-from') ?? 0));
    const navOrigin = query.get('nav-store');
    if (navOrigin) {
      // The selection's own cooked nav tile store, fetched as the valley's is (NAVIGATION WP3.8).
      const asked = performance.now();
      const navCooked = await fetch_cooked_nav_store(navOrigin);
      record.navigation_store_fetch = { origin: navOrigin, publication_fetch_ms: performance.now() - asked };
      game.set_navigation_store(navCooked);
    }
    if (query.get('wildlife') === 'on') game.set_wildlife(true, Number(query.get('wildlife-from') ?? 0));
    const faunaOrigin = query.get('fauna-store');
    const faunaCooked = faunaOrigin ? await fetch_cooked_valley(faunaOrigin) : undefined;
    if (faunaCooked) {
      game.attach_forest_valley_with_fauna(
        cooked,
        await manifest.text(),
        new Uint8Array(await ground.arrayBuffer()),
        query.get('approach'),
        surface.ok ? new Uint8Array(await surface.arrayBuffer()) : undefined,
        river.ok ? new Uint8Array(await river.arrayBuffer()) : undefined,
        faunaCooked,
        query.get('fauna-scenario') ?? undefined,
        query.get('fauna-seed') ? BigInt(query.get('fauna-seed')) : undefined,
      );
    } else {
      game.attach_forest_valley(
        cooked,
        await manifest.text(),
        new Uint8Array(await ground.arrayBuffer()),
        query.get('approach'),
        surface.ok ? new Uint8Array(await surface.arrayBuffer()) : undefined,
        river.ok ? new Uint8Array(await river.arrayBuffer()) : undefined,
      );
    }
  } else {
    game.attach_cooked_valley(cooked, effect === 'off' ? undefined : effect === 'slab', undefined, chartProof,
      scene === 'vegetation' ? query.get('foliage') : undefined, query.get('wind') ?? undefined);
  }
  if (forest && query.get('nav-store')) record.navigation_store = JSON.parse(game.navigation_store_record());
  game.set_visible(true, 0);
  if (view && !atmosphereMotion) {
    await captureCloudView(view, route.render_extent);
    return;
  }
  if (clouds !== 'off' && witness === 'off') {
    const key = route.keys[0];
    game.set_cloud_capture_eye(...key.eye);
    game.set_camera_yaw(key.yaw_degrees * Math.PI / 180);
    game.set_camera_pitch(key.pitch_degrees * Math.PI / 180);
  }
  if (forest) {
    const preload = performance.now();
    const deadline = preload + 30000;
    let status;
    do {
      if (performance.now() > deadline) fail('Forest residency deadline');
      if (game.route_slot_ready()) game.frame(0);
      status = JSON.parse(game.cooked_status());
      if (status.errors.length) fail(status.errors.join('; '));
      await wait(1);
    } while (status.drawn !== route.cooked_generation || !game.forest_material_ready());
    record.terrain_preload = { ...JSON.parse(game.forest_draw()), elapsed_ms: performance.now() - preload };
  }
  if (!heldSetup) {
    // Fixed-time preparation stops at the ordinary route installation barrier.
    let lastWithoutDraw = 0;
    while (game.committed_tick() < route.origin_tick - 1) {
      if (!game.route_slot_ready()) { await wait(1); continue; }
      game.frame(game.route_step_ms(0.5));
      if (routeRecord && !record.startup_proxy) {
        const draw = JSON.parse(game.cooked_status());
        const observed = performance.now();
        if (draw.drawn === route.cooked_generation) {
          record.startup_proxy = {
            label: 'navigation start to observed first cooked scene draw',
            lower_ms: lastWithoutDraw, upper_ms: observed,
          };
        } else {
          lastWithoutDraw = observed;
        }
      }
      await wait(1);
    }
  } else {
    game.set_paused(true,0);
    const deadline = performance.now()+15000;
    while (JSON.parse(game.cooked_status()).drawn !== 1) {
      if (performance.now()>deadline) fail('reconstruction witness cooked residency deadline');
      if (game.route_slot_ready()) game.frame(0);
      await wait(1);
    }
    if (game.committed_tick() !== 0) fail('reconstruction witness advanced during residency');
  }
  if (!heldSetup) game.install_route(text);
  if (forestDay) {
    const scale = query.get('forest-scale') === '67' ? 67 : 100;
    if (scale === 67) game.forest_draw_scale();
    record.forest_render_scale_percent = scale;
  }
  if (heldSetup && atmosphere === 'off' && !chartProof) {
    game.set_time_of_day(witness === 'stars' ? 0 : 0.5);
    if (witness === 'stars') game.set_camera_pitch(7*Math.PI/180);
  }
  if (solarWindow !== null) {
    game.begin_exit_solar_window(route.origin_tick, route.origin_tick + route.keys.at(-1).tick, ...solarWindow);
    record.solar_window = solarWindow;
  }
  if (governed) {
    if (!chartProof) game.route_render_scale(108);
    if (!game.enable_route_governor()) fail('the prepared capture route refused the governor');
  }
  if (daySweep && !routeRecord) game.begin_exit_solar_sweep(route.origin_tick, route.origin_tick + route.keys.at(-1).tick);
  if (routeRecord) {
    const last = route.origin_tick + route.keys.at(-1).tick;
    if (exitRecord === 'day') game.begin_exit_solar_sweep(route.origin_tick, last);
    record.exit_selections = JSON.parse(game.exit_selections());
    if (detailedRecord) game.drain_exit_frame_timings();
  }
  const base = game.route_step_ms(0.5) - 1000 / 60;
  game.set_paused(true, base);
  if (atmosphere !== 'off' || chartProof) {
    const parameters = await (await fetch('/capture-params.json')).text();
    record.parameters = JSON.parse(parameters);
    applyCaptureParameters(parameters, base);
  }
  if (chartProof) {
    if (chartTake === 'fast') game.set_time_of_day((16.8 - chartScrubAfter / 750) / 24);
    if (chartTake === 'clock') game.set_time_of_day(16.9 / 24);
    if (governed) game.set_capture_chart_cadence(chartCadence);
  }
  if (query.has('haze-take')) {
    hazeTake = await (await fetch('/haze-take.json')).text();
    record.haze_take = JSON.parse(hazeTake);
    game.configure_haze_take(hazeTake);
    game.sample_haze_take(0);
  }
  if (atmosphere === 'cost') game.enable_haze_timings();
  if (heldSetup) {
    // Match the native witness's held setup before recording elapsed motion.
    // Residency and the phase edit above must not become an AA startup transient.
    for (let frame = 0; frame < 128; frame++) {
      const deadline = performance.now()+15000;
      while (!game.route_slot_ready()) {
        if (performance.now()>deadline) fail('reconstruction witness warmup deadline');
        await wait(1);
      }
      game.frame(base);
      await wait(1);
    }
    if (game.committed_tick() !== 0) fail('reconstruction witness advanced during warmup');
    record.held_warmup_submissions = 128;
  }
  if (chartProof) game.drain_exit_frame_timings();
  record.initial_report = JSON.parse(game.route_report(0));
  if (query.has('renderer-signature')) record.renderer_signature = JSON.parse(game.renderer_signature());
  record.culling = game.report();
  record.start_before_ms = performance.now();
  if (control !== 'off') {
    if (source === 'scene-linear') {
      const deadline = performance.now() + 15000;
      for (;;) {
        try { game.begin_linear_capture(1); break; }
        catch (error) {
          if (!String(error).includes('capture stage change requires retired frames') || performance.now() >= deadline) throw error;
          await wait(2);
        }
      }
    }
    else game.begin_submitted_capture(1);
  }
  record.pixel_source = source;
  if (forest && control !== 'off') record.admission_policy = 'wait';
  record.start_after_ms = performance.now();
  record.base_world_ms = base;
  record.mode = mode;
  record.governor = governed;
  record.gpu_pass_timing = Boolean(detailedRecord) || chartProof || !useAnimationFrame;
  record.witness = witness;
  record.extent = route.render_extent;
  record.ui = { included: 'canvas scene and engine route overlay', excluded: 'DOM, browser and native UI' };
  record.device_pixel_ratio = devicePixelRatio;
  record.scheduling = useAnimationFrame ? 'visible headless page, browser animation-frame callbacks and elapsed time' :
    mode === 'fixed' ? 'visible headless page, synthetic 60 Hz samples with explicit GPU/export waits' :
    'visible headless page, timer opportunities at 60 Hz, ordinary lifecycle policy';
  if (control === 'loss') {
    game.set_paused(false, base);
    game.frame(base + 1000 / 60);
    record.waiting = 'destroy-pending';
    const deadline = performance.now() + 10000;
    while (!game.graphics_fault()) {
      if (performance.now() > deadline) fail('device loss was not delivered');
      await wait(4);
    }
    const refused = body => { try { body(); return ''; } catch (e) { return String(e); } };
    record.loss = { tick_before: game.committed_tick(),
      pending_refusal: refused(() => game.next_submitted_image()),
      begin_refusal: refused(() => game.begin_submitted_capture(2)) };
    let time = base + 1000 / 60;
    for (let i = 0; i < 12; i++) { time += 1000 / 60; game.frame(time); await wait(4); }
    record.loss.tick_after = game.committed_tick();
    game.request_graphics_recovery();
    while (game.graphics_fault() || game.recovering()) {
      if (performance.now() > deadline) fail('device recovery timed out');
      time += 1000 / 60; game.frame(time); await wait(4);
    }
    record.loss.retired_refusal = refused(() => game.next_submitted_image());
    game.end_submitted_capture();
    game.begin_submitted_capture(2);
    time += 1000 / 60; game.frame(time);
    let fresh;
    while (!(fresh = game.next_submitted_image())) {
      if (performance.now() > deadline) fail('replacement capture timed out');
      await wait(4);
    }
    record.loss.replacement = JSON.parse(fresh.metadata);
    record.loss.replacement_bytes = fresh.pixels.length;
    await uploadCapture(0, fresh, retry => (record.export_retries ??= []).push(retry));
    if (fresh.pixels.length !== route.render_extent[0] * route.render_extent[1] * 4) fail('replacement pixels failed export');
    record.images.push(record.loss.replacement);
    if (!/lost/.test(record.loss.pending_refusal) || !/lost/.test(record.loss.begin_refusal)
        || !record.loss.retired_refusal || record.loss.tick_after <= record.loss.tick_before
        || record.loss.replacement.device_generation < 2 || record.loss.replacement.session !== 2) fail('loss/recovery control failed');
    record.control_pass = true;
    throw new Error('expected incomplete interval after pending-readback device loss');
  }
  const start = performance.now();
  if (useAnimationFrame) record.elapsed_origin_ms = start;
  if (control === 'saturation') {
    withholdUntil = start + 2000;
    record.actions.push({ kind: 'withhold readback collection', start_ms: start, end_ms: withholdUntil });
  }
  const bankMover = atmosphereMotion && record.haze_take?.motion === 'mover';
  const longGroundTake = ['climb', 'approach'].includes(record.haze_take?.motion);
  const throughHandover = atmosphereMotion && record.haze_take?.motion === 'throughhandover';
  const groundDuration = throughHandover ? 32000 : bankMover ? 13000 : longGroundTake ? 12000 : 7000;
  const chartDuration = { fast: 18500, clock: 15500, scrub: 6800 }[chartTake];
  const duration = chartProof ? chartDuration : atmosphereMotion ? (atmosphere === 'scrub' ? 10000 : groundDuration) :
    (route.keys.at(-1).tick + 121) * 1000 / 60;
  const fixedDeadline = forestDay ? 240000 : 120000;
  const fixedExitPhaseMs = scene === 'exit' && mode === 'fixed'
    ? (route.phase[0] / route.phase[1]) * 1000 / 60 : 0;
  let ordinal = 0;
  let acted = false;
  let released = false;
  let lastRaf;
  let lastPresented;
  let lastTerrainPresented;
  let forestPause;
  let skippedJump = false;
  while (atmosphere === 'checkpoint' ? ordinal < 1 : atmosphere === 'cost' ? ordinal < 96 :
    (atmosphereMotion || chartProof) ? performance.now() - start < duration :
    witness !== 'off' ? ordinal < 270 : mode === 'fixed' ? ordinal < (forest ? 24 : route.keys.at(-1).tick + 121) :
    performance.now() - start < duration || game.committed_tick() < route.origin_tick + route.keys.at(-1).tick + 59) {
    if (hidden) fail('page became hidden during capture');
    // Match the native wait arm: hold the next opportunity, not the clock,
    // before submitting a frame whose readback cannot fit.
    if (forest && control !== 'off') {
      while (inflight.size + 6 >= exportSlots) {
        record.export_waits = (record.export_waits ?? 0) + 1;
        await wait(1);
        drain();
        if (exportError) fail(exportError);
      }
    }
    const due = start + ordinal * 1000 / 60;
    let rafMs;
    if (mode === 'fixed') {
      while (!game.route_slot_ready()) { drain(); await wait(1); }
      while (inflight.size > 0) { drain(); await wait(1); }
    } else if (useAnimationFrame) {
      do { rafMs = await new Promise(requestAnimationFrame); }
      while (chartProof && lastRaf !== undefined && rafMs - lastRaf < 14);
      lastRaf = rafMs;
    } else if (performance.now() < due) { drain(); await wait(Math.min(4, due - performance.now())); continue; }
    const requested = performance.now();
    if (!acted && control === 'stall' && requested - start > 1500) {
      const action = { kind: 'page dispatch stall', start_ms: performance.now(), requested_ms: 250 };
      while (performance.now() - action.start_ms < 250) { /* intentional diagnostic stall */ }
      action.end_ms = performance.now(); record.actions.push(action); acted = true;
    }
    if (!acted && control === 'resize' && requested - start > 1500) {
      const canvas = document.querySelector('canvas');
      canvas.width = 961; canvas.height = 541;
      record.actions.push({ kind: 'surface resize', requested_ms: performance.now(), extent: [961, 541] });
      acted = true;
    }
    const timestamp = mode === 'fixed'  ? base + (ordinal + 1) * 1000 / 60 : base + performance.now() - start;
    if (witness === 'pan') game.set_camera_yaw(36*Math.PI/180*Math.max(0,Math.min(1,(timestamp-base-1000)/2000)));
    if (witness === 'scrub' && timestamp-base >= 1000) {
      const solar = 6+12*Math.max(0,Math.min(1,(timestamp-base-1000)/2000));
      game.set_time_of_day(solar/24);
      record.actions.push({kind:'solar-scrub',frame_ms:timestamp,solar_hours:solar});
    }
    if (atmosphereMotion && hazeTake) {
      const pose = JSON.parse(game.sample_haze_take(Math.max(0, (timestamp - base) / 1000)));
      record.actions.push({kind:'haze', frame_ms:timestamp, pose});
    } else if (atmosphereMotion) {
      const scrub = atmosphere === 'scrub';
      const progress = Math.max(0, Math.min(1, (timestamp-base-1000)/(scrub ? 8000 : 5000)));
      const solar = scrub ? 5+19*progress : 17.4+0.4*progress;
      const yaw = scrub ? -45+22.5*Math.sin(2*Math.PI*progress) : -110+40*progress;
      game.set_time_of_day(solar / 24);
      game.set_camera_yaw(yaw * Math.PI / 180);
      record.actions.push({kind:atmosphere,frame_ms:timestamp,solar_hours:game.time_of_day()*24,yaw_degrees:yaw});
    }
    if (chartProof) {
      const seconds = (timestamp - base) / 1000;
      const submitted = Number(game.presented()) - record.initial_report.presented;
      const climb = chartTake === 'scrub' && seconds < 4.9
        ? Math.max(0, Math.min(1, (submitted - 72) / 156)) : 0;
      const eye = [0, 244.92267 + 108 * climb, 16 - 100 * climb];
      if (lastPresented !== submitted) {
        game.set_chart_capture_eye(...eye);
        if (governed) game.set_capture_chart_cadence(chartCadence);
        let hours;
        let phase = 'clock';
        const scrubFrame = submitted - chartScrubAfter;
        if (lastPresented === undefined && chartTake !== 'scrub') {
          game.set_paused(false, timestamp);
        }
        if (chartTake === 'fast' && scrubFrame >= 0 && scrubFrame < 16) {
          if (scrubFrame === 0) game.set_paused(true, timestamp);
          hours = 16.9 + scrubFrame * 0.1;
          phase = 'scrub';
        } else if (chartTake === 'fast' && scrubFrame === 16) {
          game.set_paused(false, timestamp);
        } else if (chartTake === 'scrub') {
          hours = seconds >= 5.6 ? 12 : 17.7;
          phase = seconds >= 5.6 ? 'jump' : 'climb';
        }
        if (hours !== undefined) game.set_time_of_day(hours / 24);
        record.actions.push({kind: 'chart pose', submission_after: Number(game.presented()), frame_ms: timestamp,
          solar_hours: hours ?? game.time_of_day() * 24, eye, phase, jump: phase === 'jump'});
        lastPresented = submitted;
      }
    }
    if (!chartProof && (atmosphere === 'off' || bankMover) && !released && timestamp - base >= 1000 && !['stars','scrub'].includes(witness)) {
      // Resume clears the clock fraction. Put the fixed exit route's origin
      // between the last held callback and this sample to restore its phase.
      game.set_paused(false, timestamp - fixedExitPhaseMs);
      record.hold_release = { page_ms: performance.now(), frame_ms: timestamp };
      released = true;
    }
    if (performance.now() - start > (mode === 'fixed' ? fixedDeadline : Math.max(20000, duration + 6000))) fail('scenario deadline');
    const before = game.committed_tick();
    if (forestDay && released && mode === 'realtime') {
      if (forestPause === undefined && before >= 165 && before < 200) {
        game.set_paused(true, timestamp);
        forestPause = timestamp + 350;
        record.actions.push({kind: 'forest F1 pause', tick: before, timestamp});
      } else if (forestPause !== undefined && timestamp >= forestPause) {
        game.set_paused(false, timestamp);
        forestPause = Infinity;
        record.actions.push({kind: 'forest F1 resume', tick: before, timestamp});
      }
    }
    const forestSkip = forestDawn !== undefined && !skippedJump && before >= forestDawn - 6 && before < forestDawn;
    const previousPresented = forestDay ? Number(game.presented()) : null;
    if (forestSkip) {
      game.skip_forest_draw(timestamp);
      skippedJump = game.committed_tick() >= forestDawn;
    } else {
      game.frame(timestamp);
    }
    const opportunity = { ordinal, requested_ms: requested, frame_ms: timestamp, returned_ms: performance.now(), tick: game.committed_tick() };
    if (forestDay) {
      opportunity.presented = Number(game.presented());
      opportunity.submitted = opportunity.presented > previousPresented;
      opportunity.forest = JSON.parse(game.forest_endpoint());
      opportunity.intentional_no_draw = forestSkip;
      opportunity.forest_f1_hold = Number.isFinite(forestPause);
    }
    if (chartProof) {
      opportunity.presented = Number(game.presented());
      opportunity.committed_solar_hours = game.time_of_day() * 24;
    }
    if ((routeRecord || chartProof || governed || clouds !== 'off') && useAnimationFrame) opportunity.raf_ms = rafMs;
    if (control === 'off' && (scene === 'exit' || frameCost)) opportunity.presented = Number(game.presented());
    if (forest && Number(game.presented()) !== lastTerrainPresented) {
      opportunity.presented = Number(game.presented());
      opportunity.terrain = JSON.parse(game.forest_draw());
      lastTerrainPresented = opportunity.presented;
    }
    if (frameCost) opportunity.cost = JSON.parse(game.frame_cost_state());
    if (frameCost === 'detailed' &&
        opportunity.presented === (record.opportunities.at(-1)?.presented ?? record.initial_report.presented)) {
      const prefix = 'Thrum Web skipped: ';
      const misses = performance.getEntriesByType('mark').filter(mark => mark.name.startsWith(prefix));
      opportunity.admission_skips = misses.filter(mark => mark.startTime >= requested)
        .map(mark => mark.name.slice(prefix.length));
      for (const mark of misses) performance.clearMarks(mark.name);
    }
    record.opportunities.push(opportunity);
    if (detailedRecord) {
      const samples = JSON.parse(game.drain_exit_frame_timings());
      if (frameCost) for (const sample of samples) sample.completed_callback = ordinal;
      record.exit_frames.push(...samples);
    }
    if (chartProof) record.chart_frames.push(...JSON.parse(game.drain_exit_frame_timings()));
    ordinal++;
    if (mode === 'realtime' && !useAnimationFrame) ordinal = Math.max(ordinal, Math.floor((performance.now() - start) * 60 / 1000));
    if (control !== 'saturation' || performance.now() - start > 2000) drain();
    if (useAnimationFrame) opportunity.drain_finished_ms = performance.now();
    if (!useAnimationFrame) await wait(mode === 'fixed' ? 1 : 0);
  }
  const drainStart = performance.now();
  for (;;) {
    drain();
    if (control === 'off' || game.submitted_capture_pending() === 0) break;
    if (performance.now() - drainStart > 5000) fail('capture finalization deadline');
    await wait(4);
  }
  await Promise.all(inflight);
  record.renderer_omissions = game.submitted_capture_omissions();
  record.end_ms = performance.now();
  if (chartProof) record.chart_frames.push(...JSON.parse(game.drain_exit_frame_timings()));
  record.final_report = JSON.parse(game.route_report(0));
  if (routeRecord) record.exit_cooked = JSON.parse(game.cooked_status());
  if (frameCost) {
    const canvas = document.querySelector('canvas');
    record.canvas_extent = [canvas.width, canvas.height];
  }
  if (atmosphere === 'cost') record.haze_cost = JSON.parse(game.haze_cost());
  if (record.renderer_omissions || record.export_omissions || exportError) fail(`incomplete capture: renderer=${record.renderer_omissions}, export=${record.export_omissions ?? 0}, error=${exportError}`);
  if (forestSpool) await downloadSubmittedSpool(route.render_extent, 'forest-route.rgba');
  if (exitSpool) await downloadSubmittedSpool(route.render_extent, 'exit-route.rgba');
  record.complete = true;
}

async function captureSpriteField() {
  if (mode !== 'realtime' || control !== 'ordinary' || source !== 'sdr') fail('sprite field requires a realtime SDR capture');
  const canvas = document.querySelector('canvas');
  const extent = [1920, 1080];
  [canvas.width, canvas.height] = extent;
  let store;
  if (spriteScroll || spriteStatus) {
    canvas.style.width = `${extent[0] / devicePixelRatio}px`;
    canvas.style.height = `${extent[1] / devicePixelRatio}px`;
    if (spriteStatus) {
      const fontStore = await fetch_cooked_valley(query.get('assets'));
      game = await create_interface_text_game(canvas, fontStore, devicePixelRatio, 'status', 10_000);
      game.set_interface_output(devicePixelRatio, 0, 0, 0, 0);
    } else game = await create_sprite_probe(canvas, query.get('sprite-probe'));
    const bounds = canvas.getBoundingClientRect();
    record.device_pixel_ratio = devicePixelRatio;
    record.css_extent = [bounds.width, bounds.height];
  } else if (spriteSheets) {
    store = await fetch_cooked_valley(query.get('assets'));
    game = await create_cooked_sprite_game(canvas, store, 500);
  } else {
    game = await create_sprite_game(canvas, 2, 10000);
  }
  const passTimings = spriteScroll && query.has('sprite-pass-timing');
  if (!passTimings) game.capture_without_pass_timings();
  game.set_visible(true, 0);
  game.set_paused(true, 0);
  uploadWorker = await startCaptureUploadWorker({ spool: true });
  for (let index = 0; index < exportSlots; index++) {
    reusablePixels.push(new Uint8Array(extent[0] * extent[1] * 4));
  }
  const deadline = performance.now() + 15000;
  while (!game.route_slot_ready() || game.presented() === 0n) {
    if (performance.now() > deadline) fail('sprite field warmup deadline');
    game.frame(0);
    await wait(2);
  }
  if (store || spriteStatus) {
    while (game.presented() < 8n || (spriteStatus && !JSON.parse(game.status_cost_report()).counts)) {
      if (performance.now() > deadline) fail('sprite sheet warmup deadline');
      game.frame(0);
      await wait(3);
    }
  }
  record.initial_report = JSON.parse(game.route_report(0));
  record.graph = JSON.parse(game.sprite_scene_report()).passes;
  record.scene = scene;
  record.mode = mode;
  record.pixel_source = source;
  record.extent = extent;
  record.scheduling = 'elapsed timer opportunities against a 45 Hz schedule on the visible headless page';
  record.admission_policy = 'wait';
  record.spool_backpressure_opportunities = 0;
  record.gpu_pass_timing = passTimings;
  record.start_before_ms = performance.now();
  game.begin_submitted_capture(1);
  const start = performance.now();
  record.start_after_ms = start;
  game.set_paused(false, 0);
  const period = 1000 / 45;
  let next = 0;
  let save;
  let polling;
  while (performance.now() - start < (spriteStatus ? 4900 : spriteSheets ? 4600 : spriteScroll ? 4400 : 22400)) {
    if (hidden) fail('sprite capture page became hidden');
    drain();
    const elapsed = performance.now() - start;
    if (store && !save && elapsed >= 1600) {
      const requested = performance.now();
      save = fetch('/sprite-sheet-edit', { method: 'POST' }).then(async response => {
        if (!response.ok) fail('sprite sheet save failed');
        record.actions.push({ kind: 'sheet-save', requested_ms: requested,
          acknowledged_ms: performance.now(), ...(await response.json()) });
      }).catch(error => { exportError = String(error); });
      polling = store.next_publication().then(changed => {
        if (!changed) fail('sprite sheet publication not fetched');
        record.actions.push({ kind: 'sheet-fetched', at_ms: performance.now() });
      }).catch(error => { exportError = String(error); });
    }
    if (elapsed < next) {
      await wait(Math.min(3, next - elapsed));
      continue;
    }
    const ordinal = Math.floor(elapsed / period);
    next = (ordinal + 1) * period;
    // Leave room for the last GPU-ready readbacks before offering another frame.
    if (inflight.size >= exportSlots - 3) {
      record.spool_backpressure_opportunities++;
      await wait(1);
      continue;
    }
    game.frame(elapsed);
    record.opportunities.push({
      ordinal, frame_ms: elapsed, returned_ms: performance.now(),
      tick: game.committed_tick(), presented: Number(game.presented()),
    });
    await wait(0);
  }
  await Promise.all([save, polling]);
  const drainUntil = performance.now() + 10000;
  for (;;) {
    drain();
    if (game.submitted_capture_pending() === 0) break;
    if (performance.now() >= drainUntil) fail('sprite field readback deadline');
    await wait(2);
  }
  await Promise.all(inflight);
  record.renderer_omissions = game.submitted_capture_omissions();
  record.end_ms = performance.now();
  record.final_report = JSON.parse(game.route_report(0));
  if (passTimings) record.sprite_timing = JSON.parse(game.sprite_scene_report());
  if (record.renderer_omissions || record.export_omissions || exportError || !record.images.length) {
    fail(`incomplete sprite capture: renderer=${record.renderer_omissions}, export=${record.export_omissions ?? 0}, error=${exportError}`);
  }
  if (record.images.at(-1).submit_ms - record.images[0].submit_ms < (spriteStatus ? 4200 : spriteSheets || spriteScroll ? 3500 : 20000)) fail('sprite capture interval was too short');
  await downloadSubmittedSpool(extent, 'sprites-field.rgba');
  record.complete = true;
}

async function downloadSubmittedSpool(extent, name) {
  record.spool_bytes = await uploadWorker.seal();
  const directory = await navigator.storage.getDirectory();
  const entry = await directory.getFileHandle('sprite-capture.rgba');
  const file = await entry.getFile();
  if (file.size !== record.spool_bytes || file.size !== record.images.length * extent[0] * extent[1] * 4) {
    fail('sealed browser spool size differs from submitted images');
  }
  // The public browser download streams the File without a page-sized array
  // or an HTTP request per frame. The runner owns the download directory.
  const download = document.createElement('a');
  download.href = URL.createObjectURL(file);
  download.download = name;
  download.click();
}

async function captureCloudView(view, extent) {
  game.set_paused(true, 0);
  const ready = async (predicate, description, budgetMs = 15000) => {
    const deadline = performance.now() + budgetMs;
    while (!predicate()) {
      if (performance.now() >= deadline) fail(description);
      await wait(2);
    }
  };
  await ready(() => {
    if (JSON.parse(game.cooked_status()).drawn === 1) return true;
    if (game.route_slot_ready()) game.frame(0);
    return false;
  }, 'cloud view did not draw the cooked valley');
  if (scene === 'vegetation') {
    record.foliage = query.get('foliage');
    record.wind = query.get('wind');
    if (view.orbit_time !== undefined) game.vegetation_orbit(view.orbit_time);
    if (view.motion?.kind === 'vegetation_two_sided') game.vegetation_two_sided(view.motion.route, 0);
    if (view.motion?.kind === 'vegetation_canopy') game.vegetation_canopy(view.motion.route, 0);
    // VEGETATION WP20: the bank walk opens at its arm's scale; a fixed view holds its own.
    if (view.motion?.kind === 'vegetation_walk') game.vegetation_walk(view.motion.scale, 0);
    if (view.render_scale !== undefined) game.set_vegetation_render_scale(view.render_scale);
    if (view.ridge_walk_time !== undefined) game.vegetation_ridge_walk(view.ridge_walk_time);
    if (view.ground_walk_time !== undefined) game.vegetation_ground_walk(view.ground_walk_time);
    if (control === 'off') game.enable_haze_timings();
  } else if (control === 'off') {
    // The front and its no-cloud control use the same camera cut before warmup.
    game.move_cloud_capture_eye(...view.eye, true);
  } else game.set_cloud_capture_eye(...view.eye);
  const edits = JSON.parse(game.apply_parameters(JSON.stringify(view.params), 0));
  if (edits.problems.length || game.committed_tick() !== 0 || !game.paused()) fail(`invalid held cloud view: ${JSON.stringify(edits)}`);
  if (view.motion?.kind !== "day") game.hold_cloud_capture_sun();
  if (view.front_quality !== undefined) {
    if (!Number.isInteger(view.front_quality) || view.front_quality < 0 || view.front_quality > 2) {
      fail('front quality must be 0, 1 or 2');
    }
    game.cloud_capture_front_quality(view.front_quality);
  }
  if (query.has('cloud-store')) {
    await ready(() => {
      const placed = JSON.parse(game.placed_cloud_report() ?? 'null');
      if (placed?.resources?.some(([name]) => name.startsWith('cloud-growth '))) return true;
      if (game.route_slot_ready()) game.frame(0);
      return false;
    }, 'cloud volumes did not become resident');
    if (mode === 'fixed') {
      game.set_paused(false, 0);
      let time = 0;
      await ready(() => {
        if (game.committed_tick() >= 300) return true;
        if (game.route_slot_ready()) {
          time = game.route_step_ms(0.5);
          game.frame(time);
        }
        return false;
      }, 'placed cloud weather did not settle at tick 300', 75000);
      game.set_paused(true, time);
    }
  }
  if (view.settle_ground) {
    const settleTicks = mode === 'fixed' && view.weather_rate === 60 ? 16
      : view.motion?.kind === 'sweep' && view.weather_rate === 1 ? 72 : 0;
    if (!settleTicks || query.has('cloud-store')) fail('invalid Ground control warmup');
    game.set_paused(false, 0);
    let time = 0;
    await ready(() => {
      if (game.committed_tick() >= settleTicks) return true;
      if (game.route_slot_ready()) {
        time = game.route_step_ms(0.5);
        game.frame(time);
      }
      return false;
    }, 'Ground controls did not settle before the still');
    game.set_paused(true, time);
  }
  const heldTick = game.committed_tick();
  const heldTime = heldTick ? game.route_step_ms(0.5) : 0;
  if (view.overlay_before !== undefined) {
    if (mode !== 'fixed' || !Number.isInteger(view.overlay_before) ||
        view.overlay_before < 1 || view.overlay_before > 7) fail('invalid initial cloud overlay');
    applyCaptureParameters(JSON.stringify({'clouds.overlay': view.overlay_before}), heldTime);
  }
  const warmupEnd = performance.now() + 3000;
  const warmupStart = game.presented();
  const targetSubmission = view.warmup_submission;
  // Both realtime and fixed views can wait for a repeatable amount of
  // cache fill at the held tick before starting the capture clock.
  if (targetSubmission !== undefined && (
      !Number.isSafeInteger(targetSubmission) || targetSubmission <= Number(warmupStart))) {
    fail('invalid cloud warmup submission');
  }
  const deadline = performance.now() + 30000;
  while (targetSubmission === undefined ? performance.now() < warmupEnd
      : Number(game.presented()) < targetSubmission) {
    if (performance.now() >= deadline) fail('cloud warmup missed its submission');
    if (hidden) fail('cloud view became hidden during warmup');
    if (game.route_slot_ready()) game.frame(heldTime);
    await wait(2);
  }
  if (query.has('cloud-store')) record.placed_clouds = JSON.parse(game.placed_cloud_report());
  if (view.refresh_stride !== undefined) {
    game.cloud_capture_refresh_stride(view.refresh_stride);
  }
  if (view.local_light !== undefined) game.cloud_capture_local_light(view.local_light);
  record.cloud_settings = JSON.parse(game.cloud_capture_settings() ?? 'null');
  record.cloud_resource_bytes = JSON.parse(game.cloud_capture_resource_bytes() ?? 'null');
  record.held_warmup_submissions = Number(game.presented() - warmupStart);
  if (!record.held_warmup_submissions || game.committed_tick() !== heldTick) fail('cloud view warmup missed the held tick');
  if (view.overlay_before !== undefined) {
    applyCaptureParameters('{"clouds.overlay":0}', heldTime);
  }
  await ready(() => game.route_slot_ready(), 'cloud view has no free frame slot');
  record.initial_report = JSON.parse(game.route_report(0));
  record.culling = game.report();
  if (scene === 'vegetation' && control === 'off') {
    // Time only the settled scene: every foliage representation and its leases resident, then
    // only submissions made after this point. Earlier profiler samples belong to loading frames.
    const enabled = !record.foliage.endsWith('-off');
    await ready(() => {
      if (game.route_slot_ready()) game.frame(heldTime);
      if (!enabled) return true;
      const veg = JSON.parse(game.vegetation_report() ?? 'null');
      const draws = veg?.draws;
      if (veg?.material_preload?.error) throw new Error(`vegetation material hook failed: ${veg.material_preload.error}`);
      const hooked = record.foliage.startsWith('batch-material-') && record.foliage !== 'batch-material-default'
        || /^colour-swap-(near|far)-hook-/.test(record.foliage);
      if (hooked && !veg?.material_preload?.accepted) return false;
      const secondary = (draws?.secondary_views ?? [])
        .reduce((sum, view) => sum + (view.geometry_draws ?? 0) + (view.impostor_draws ?? 0), 0);
      // The two-sided and batch-material stands have no walking crown atlases.
      const atlas = record.foliage.startsWith('two-sided-') || record.foliage.startsWith('batch-material-') || draws?.resident_atlas_bytes > 0;
      return draws && atlas && draws.forward + draws.impostor_draws + secondary > 0;
    }, 'vegetation timing view never drew its foliage', 60000);
    for (let settle = 0; settle < 60; settle += 1) {
      await new Promise(requestAnimationFrame);
      if (game.route_slot_ready()) game.frame(heldTime);
    }
    // A canopy, walk, ridge-walk or staging-forest route is timed across its whole motion;
    // other views hold for three seconds.
    const canopy = view.motion?.kind === 'vegetation_canopy' ? view.motion.route : null;
    const walkScale = view.motion?.kind === 'vegetation_walk' ? view.motion.scale : null;
    const ridgeWalk = view.motion?.kind === 'vegetation_ridge_walk';
    const stagingForest = view.motion?.kind === 'vegetation_staging_forest';
    const timedMs = (canopy || walkScale || ridgeWalk || stagingForest) ? view.duration_seconds * 1000 : 3000;
    if (ridgeWalk || stagingForest) {
      const measureFrom = JSON.parse(game.drain_cost_frames()).submission ?? -1;
      record.measure_from_submission = measureFrom;
      const frames = [];
      const stagingSamples = [];
      let last = measureFrom;
      const start = performance.now();
      let pinnedStep = 0;
      const pinnedTotal = 240;
      while (stagingForest ? pinnedStep < pinnedTotal : (performance.now() - start < timedMs)) {
        await new Promise(requestAnimationFrame);
        if (hidden) fail('vegetation timing view became hidden');
        const seconds = stagingForest ? pinnedStep * 0.05 : (performance.now() - start) / 1000;
        let phase = null;
        let stepRecorded = null;
        if (game.route_slot_ready()) {
          if (ridgeWalk) game.vegetation_ridge_walk(seconds);
          else {
            phase = game.vegetation_staging_forest(seconds);
            stepRecorded = pinnedStep;
            pinnedStep += 1;
          }
          game.frame(heldTime);
        }
        const drained = JSON.parse(game.drain_cost_frames());
        frames.push(...drained.frames);
        if (drained.submission !== null && drained.submission > last) {
          last = drained.submission;
          const veg = JSON.parse(game.vegetation_report());
          const d = veg?.draws;
          stagingSamples.push({
            submission: last,
            route_s: seconds,
            phase,
            pinned_step: stepRecorded,
            instances: d?.instances ?? 0,
            impostor_instances: d?.impostor_instances ?? 0,
            sun_casters: d?.sun_casters ?? 0,
            secondary_instances: (d?.secondary_views ?? []).reduce((a, b) => a + (b.instances ?? 0), 0),
            staging: d?.staging ?? null,
          });
        }
      }
      const tail = performance.now() + 2000;
      while (performance.now() < tail && !frames.some(frame => frame.submission >= last)) {
        await new Promise(requestAnimationFrame);
        game.route_slot_ready();
        frames.push(...JSON.parse(game.drain_cost_frames()).frames);
      }
      record.cost = JSON.parse(game.haze_cost());
      record.cost.frames = frames.filter(frame => frame.submission > measureFrom && frame.submission <= last);
      record.cost.staging_samples = stagingSamples;
      record.cost.last_route_submission = last;
      record.vegetation = JSON.parse(game.vegetation_report());
      record.final_report = JSON.parse(game.route_report(0));
      if (record.cost.frames.length < 20) fail('missing vegetation timing samples');
      record.complete = true;
      return;
    }
    if (walkScale) {
      // The walk outlasts one bounded report, so its completed timings are copied and released
      // every callback, and each submission is paired with the route time it showed.
      const measureFrom = JSON.parse(game.drain_cost_frames()).submission ?? -1;
      record.measure_from_submission = measureFrom;
      const frames = [];
      const route = [];
      let last = measureFrom;
      const start = performance.now();
      while (performance.now() - start < timedMs) {
        await new Promise(requestAnimationFrame);
        if (hidden) fail('vegetation timing view became hidden');
        const seconds = (performance.now() - start) / 1000;
        if (game.route_slot_ready()) {
          game.vegetation_walk(walkScale, seconds);
          game.frame(heldTime);
        }
        const drained = JSON.parse(game.drain_cost_frames());
        frames.push(...drained.frames);
        if (drained.submission !== null && drained.submission > last) {
          last = drained.submission;
          route.push({submission: last, route_s: seconds});
        }
      }
      // Let the route's last submissions complete without submitting more.
      const tail = performance.now() + 2000;
      while (performance.now() < tail && !frames.some(frame => frame.submission >= last)) {
        await new Promise(requestAnimationFrame);
        game.route_slot_ready();
        frames.push(...JSON.parse(game.drain_cost_frames()).frames);
      }
      record.cost = JSON.parse(game.haze_cost());
      record.cost.frames = frames.filter(frame => frame.submission > measureFrom && frame.submission <= last);
      record.cost.route = route;
      record.cost.last_route_submission = last;
      record.cost.timing = 'every completed frame copied and released each callback (drain_cost_frames)';
      record.vegetation = JSON.parse(game.vegetation_report());
      record.final_report = JSON.parse(game.route_report(0));
      if (record.cost.frames.length < 20) fail('missing vegetation timing samples');
      record.complete = true;
      return;
    }
    const measureFrom = JSON.parse(game.drain_cost_frames()).submission ?? -1;
    record.measure_from_submission = measureFrom;
    const frames = [];
    const stagingSamples = [];
    let last = measureFrom;
    const start = performance.now();
    while (performance.now() - start < timedMs) {
      await new Promise(requestAnimationFrame);
      if (hidden) fail('vegetation timing view became hidden');
      if (canopy) game.vegetation_canopy(canopy, (performance.now() - start) / 1000);
      if (game.route_slot_ready()) game.frame(heldTime);
      const drained = JSON.parse(game.drain_cost_frames());
      frames.push(...drained.frames);
      if (drained.submission !== null && drained.submission > last) {
        last = drained.submission;
        const veg = JSON.parse(game.vegetation_report());
        const d = veg?.draws;
        if (d?.staging) {
          stagingSamples.push({
            submission: last,
            instances: d.instances ?? 0,
            impostor_instances: d.impostor_instances ?? 0,
            sun_casters: d.sun_casters ?? 0,
            secondary_instances: (d.secondary_views ?? []).reduce((a, b) => a + (b.instances ?? 0), 0),
            staging: d.staging,
          });
        }
      }
    }
    const tail = performance.now() + 2000;
    while (performance.now() < tail && !frames.some(frame => frame.submission >= last)) {
      await new Promise(requestAnimationFrame);
      game.route_slot_ready();
      frames.push(...JSON.parse(game.drain_cost_frames()).frames);
    }
    record.cost = JSON.parse(game.haze_cost());
    record.cost.frames = frames.filter(frame => frame.submission > measureFrom && frame.submission <= last);
    if (stagingSamples.length) record.cost.staging_samples = stagingSamples;
    record.vegetation = JSON.parse(game.vegetation_report());
    record.final_report = JSON.parse(game.route_report(0));
    if (record.cost.frames.length < 20) fail('missing vegetation timing samples');
    record.complete = true;
    return;
  }
  const observing = control === 'off' && (clouds === 'front' || clouds === 'off');
  record.start_before_ms = performance.now();
  if (observing) {
    if (mode !== 'realtime' || view.pass_timings !== true) fail('front cost requires a timed realtime view');
    game.drain_exit_frame_timings();
    record.observer_only = true;
  } else if (mode === 'fixed') game.begin_fixed_submission(1);
  else game.begin_submitted_capture(1);
  record.start_after_ms = performance.now();
  record.mode = mode;
  record.pixel_source = source;
  record.extent = extent;
  record.base_world_ms = heldTime;
  if (mode === 'fixed') {
    record.scheduling = 'one held T2 submission';
    game.frame(heldTime);
    record.opportunities.push({ordinal: 0, frame_ms: heldTime, tick: game.committed_tick()});
  } else {
    record.scheduling = 'browser animation-frame callbacks at elapsed time';
    const duration = view.duration_seconds;
    if (!Number.isFinite(duration) || duration < 1 || duration > 60) fail('Cloud view duration must be 1 to 60 seconds');
    const start = performance.now();
    record.elapsed_origin_ms = start;
    game.set_paused(view.motion?.kind === 'frozen', heldTime);
    let timestamp = 0;
    let ordinal = 0;
    let discreteEditDone = false;
    let oppositeBearing = false;
    const motion = view.motion;
    if (motion && !['pan', 'walk', 'ridge_turn', 'lapse', 'preset', 'cut', 'profile', 'day', 'sweep', 'frozen', 'wind', 'vegetation_orbit', 'vegetation_two_sided', 'vegetation_canopy', 'vegetation_walk', 'vegetation_ridge_walk', 'vegetation_staging_forest', 'vegetation_ground_walk', 'vegetation_overlook_edit'].includes(motion.kind)) {
      fail('unknown cloud motion');
    }
    if (motion?.kind === 'ridge_turn' &&
        (!Number.isFinite(motion.from) || !Number.isFinite(motion.to) || duration < 8)) {
      fail('ridge turn requires two bearings and at least eight seconds');
    }
    if (motion?.kind === 'pan' && motion.seconds !== undefined &&
        (!Number.isFinite(motion.seconds) || motion.seconds <= 0 || motion.seconds > duration - 2)) {
      fail('pan duration must fit after the opening hold');
    }
    const phase = (seconds, start, span) => Math.min(1, Math.max(0, (seconds - start) / span));
    const originalEye = view.eye;
    while (timestamp < duration * 1000) {
      const rafMs = await new Promise(requestAnimationFrame);
      if (hidden) fail('cloud view became hidden during the recording');
      const requested = performance.now();
      timestamp = requested - start;
      const seconds = timestamp / 1000;
      let cloudEdit = null;
      if (motion?.kind === 'pan') {
        const yaw = motion.from + phase(seconds, 2, motion.seconds ?? 0.8) * (motion.to - motion.from);
        game.set_camera_yaw(yaw * Math.PI / 180);
        cloudEdit = { yaw };
      } else if (motion?.kind === 'vegetation_orbit') {
        game.vegetation_orbit(seconds);
      } else if (motion?.kind === 'vegetation_two_sided') {
        game.vegetation_two_sided(motion.route, seconds);
        cloudEdit = { route: motion.route };
      } else if (motion?.kind === 'vegetation_canopy') {
        game.vegetation_canopy(motion.route, seconds);
        cloudEdit = { route: motion.route };
      } else if (motion?.kind === 'vegetation_walk') {
        cloudEdit = { scale: motion.scale, render_scale: game.vegetation_walk(motion.scale, seconds) };
      } else if (motion?.kind === 'vegetation_ridge_walk') {
        game.vegetation_ridge_walk(seconds);
      } else if (motion?.kind === 'vegetation_staging_forest') {
        game.vegetation_staging_forest(seconds);
      } else if (motion?.kind === 'vegetation_ground_walk') {
        game.vegetation_ground_walk(seconds);
      } else if (motion?.kind === 'vegetation_overlook_edit') {
        if (seconds < 2.5) {
          game.set_vegetation_wind(9.5, 2.5);
        } else {
          game.set_vegetation_wind(-9.5, -2.5);
        }
        game.set_time_of_day((seconds < 5.0 ? 17.9 : 7.36) / 24.0);
      } else if (motion?.kind === 'walk') {
        const eye = [originalEye[0] + 40 * phase(seconds, 1, 5), originalEye[1], originalEye[2]];
        game.move_cloud_capture_eye(...eye, false);
        cloudEdit = { eye };
      } else if (motion?.kind === 'ridge_turn') {
        const progress = phase(seconds, 1, 4);
        const opposite = seconds >= 5.5 && seconds < 7;
        const eye = seconds >= 7 ? originalEye :
          [originalEye[0] + 40 * progress, originalEye[1], originalEye[2]];
        const bearing = seconds >= 7 ? motion.from : opposite ? motion.to + 180 :
          motion.from + (motion.to - motion.from) * progress;
        const yaw = ((bearing + 180) % 360 + 360) % 360 - 180;
        const cut = opposite !== oppositeBearing;
        game.move_cloud_capture_eye(...eye, cut);
        game.set_camera_yaw(yaw * Math.PI / 180);
        oppositeBearing = opposite;
        cloudEdit = { eye, yaw, cut };
      } else if (motion?.kind === 'sweep') {
        const progress = phase(seconds, 1, 20);
        if (motion.logarithmic && !(motion.from > 0 && motion.to > 0)) fail('a logarithmic sweep needs positive endpoints');
        const value = motion.logarithmic
          ? Math.exp(Math.log(motion.from) + progress * (Math.log(motion.to) - Math.log(motion.from)))
          : motion.from + progress * (motion.to - motion.from);
        cloudEdit = { [motion.key]: Math.min(Math.max(motion.from, motion.to), Math.max(Math.min(motion.from, motion.to), value)) };
        applyCaptureParameters(JSON.stringify(cloudEdit), heldTime + timestamp);
      } else if (motion && !discreteEditDone && seconds >= 2) {
        discreteEditDone = true;
        if (motion.kind === 'lapse') {
          cloudEdit = { 'clouds.time_lapse': 60 };
        } else if (motion.kind === 'wind') {
          cloudEdit = { 'clouds.wind_speed': motion.speed, 'clouds.wind_direction': motion.direction,
            'clouds.time_lapse': motion.rate };
        } else if (motion.kind === 'preset') {
          cloudEdit = { 'clouds.coverage': 100, 'clouds.type': 0, 'clouds.time_lapse': 1,
            'clouds.wind_speed': 10, 'clouds.wind_direction': 0 };
        } else if (motion.kind === 'cut') {
          const eye = [originalEye[0] + 350, originalEye[1] + 100, originalEye[2]];
          game.move_cloud_capture_eye(...eye, true);
          cloudEdit = { cut_eye: eye };
        } else if (motion.kind === 'profile') {
          game.cloud_capture_scale(75);
          cloudEdit = { layer_scale: 75 };
        }
        if (['lapse', 'preset', 'wind'].includes(motion.kind)) applyCaptureParameters(JSON.stringify(cloudEdit), heldTime + timestamp);
      }
      const before = game.presented();
      game.frame(heldTime + timestamp);
      const opportunity = { ordinal: ordinal++, requested_ms: requested, frame_ms: timestamp,
        returned_ms: performance.now(), tick: game.committed_tick(), raf_ms: rafMs };
      if (motion) {
        opportunity.cloud_edit = cloudEdit;
        if (game.presented() !== before) {
          // presented() is a count, while the capture IDs start at zero.
          opportunity.submission_id = Number(before);
          opportunity.cloud_history_valid = game.cloud_capture_history();
          const upload = game.cloud_capture_upload_bytes();
          opportunity.cloud_upload_bytes = upload === undefined ? null : Number(upload);
          opportunity.cloud_trace_stride = game.cloud_capture_trace_stride() ?? null;
          if (motion.kind === "day") opportunity.solar_hours = game.time_of_day() * 24;
          // VEGETATION WP21: the staged Sun casters of this frame's submission.
          // VEGETATION WP20: the staged tiers of this frame's submission.
          if (motion.kind === 'vegetation_walk') {
            opportunity.walk = JSON.parse(game.vegetation_report() ?? 'null')?.walk ?? null;
          }
          if (motion.kind === 'vegetation_canopy') {
            opportunity.sun_casters = JSON.parse(game.vegetation_report() ?? 'null')?.draws?.sun_casters ?? null;
          }
        }
      }
      record.opportunities.push(opportunity);
      if (view.pass_timings === true) {
        record.exit_frames.push(...JSON.parse(game.drain_exit_frame_timings()));
      }
      drain();
      opportunity.drain_finished_ms = performance.now();
    }
  }
  // Keep the identical weather, edits, frame scheduling and timing path
  // with no readback slots, exported images or asynchronous encoding.
  if (observing) {
    record.end_ms = performance.now();
    record.final_report = JSON.parse(game.route_report(0));
    record.final_cloud_settings = JSON.parse(game.cloud_capture_settings() ?? 'null');
    const selected = clouds === 'front'
      ? Number.isInteger(record.final_cloud_settings?.cloud_front_quality)
      : record.final_cloud_settings === null && record.cloud_settings === null && record.cloud_resource_bytes === null;
    if (!selected || record.images.length || !record.exit_frames.length ||
        record.final_report.presented <= record.initial_report.presented) fail('incomplete front timing run');
    record.complete = true;
    return;
  }
  await ready(() => {
    drain();
    return game.submitted_capture_pending() === 0;
  }, 'cloud view readback timed out');
  await Promise.all(inflight);
  record.renderer_omissions = game.submitted_capture_omissions();
  record.end_ms = performance.now();
  record.final_report = JSON.parse(game.route_report(0));
  if (query.has('cloud-view')) record.final_cloud_settings = JSON.parse(game.cloud_capture_settings() ?? 'null');
  if (scene === 'vegetation') record.vegetation = JSON.parse(game.vegetation_report());
  if ((mode === 'fixed' ? record.images.length !== 1 : record.images.length < 2)
      || record.renderer_omissions || record.export_omissions || exportError) {
    fail(`incomplete cloud view: ${record.images.length} images, renderer=${record.renderer_omissions}, export=${record.export_omissions ?? 0}, error=${exportError}`);
  }
  if (cloudSpool) await downloadSubmittedSpool(extent, 'cloud-view.rgba');
  record.complete = true;
}

try { await runCapture(); }
catch (error) { record.error = String(error); }
finally {
  uploadWorker?.close();
  game?.end_submitted_capture();
  record.done = true;
  document.querySelector('#status').textContent = JSON.stringify({ complete: record.complete, error: record.error });
  window.thrumCaptureDone?.('');
}
