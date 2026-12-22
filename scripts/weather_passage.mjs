// The normal scene host owns the page, renderer and capture tap. Drive it
// from the first visibility timestamp so both targets present identical ticks.
import fs from 'node:fs/promises';
import path from 'node:path';
import assert from 'node:assert/strict';

export function weatherRoute(env, replay) {
  const name = env.THRUM_WEATHER_PASSAGE;
  assert(name && /^[a-z0-9.]+$/.test(name), 'select a weather passage');
  const walk = name.startsWith('walk.');
  const mode = env.THRUM_WATER_CLOUD_CAPTURE;
  if (walk) {
    assert(/^walk\.(sea|river|lake|reef)(\.across(\.low)?)?$/.test(name));
    assert(['fixed','scout'].includes(mode) && env.THRUM_WATER_CLOUD_CONTROL === undefined);
  }
  const query = new URLSearchParams(walk ? {walk:name.split('.')[1]} : {passage:name});
  query.set('quality',env.THRUM_WATER_QUALITY || 'high');
  if (env.THRUM_WATER_CLOUD_CONTROL !== undefined) query.set('cloud-control','off');
  const count = Number(env.THRUM_WEATHER_FRAMES ?? 1);
  const step = Number(env.THRUM_WEATHER_TICKS ?? 1);
  assert(Number.isInteger(count) && count > 0 && count <= 21601);
  assert(Number.isInteger(step) && step > 0 && step <= 3600);
  let extent = env.THRUM_WATER_CLOUD_CAPTURE === 'scout' ? [960,540] : [2560,1440];
  const seconds = Number(env.THRUM_WEATHER_SECONDS ?? 4);
  if (replay) {
    assert(['fixed','scout'].includes(mode) && env.THRUM_WATER_CLOUD_CONTROL === undefined);
    assert.equal(replay.passage, name);
    assert.deepEqual(replay.extent, extent);
    assert.equal(replay.step, step);
    assert.equal(replay.edits.length, count);
    assert(['lighting','clearing','water'].includes(replay.example));
    return {route:replay.route, walk:true, edits:{}, count, step, extent, mode, seconds, replay};
  }
  if (mode === 'cadence' || mode === 'passes') {
    const height = Number(env.THRUM_WEATHER_HEIGHT ?? 1440);
    assert([720,1080,1440].includes(height));
    extent = [height*16/9,height];
    query.set('measure','weather');
    // Keep within the shell's 600 frames at the headless 60 Hz rate.
    assert(Number.isInteger(seconds) && seconds >= 1 && seconds <= 7);
  } else if (!walk) {
    query.set('observe','weather');
  }
  return {route:'?'+query.toString(), walk, edits:walk ? JSON.parse(env.THRUM_WEATHER_WALK_EDITS) : {}, count, step, extent, mode, seconds};
}

// An ordinary elapsed run never waits for a slot between animation
// callbacks. A callback without a drawable counts as a missed view.
// Export the bounded completion history once, after the last callback.
export async function playWeather(now, warmup, duration, timed) {
  game.set_timing_requested(timed);
  const calls = [];
  const before = game.frame_info();
  const next = () => new Promise(resolve => __requestCaptureFrame(resolve));
  let origin, start;
  while (true) {
    const timestamp = await next();
    origin ??= timestamp;
    const time = timestamp - origin;
    if (time >= warmup + duration) break;
    const begin = performance.now();
    start ??= begin;
    game.frame(now + time);
    const end = performance.now();
    calls.push({timestamp_ms:time,start_ms:begin-start,end_ms:end-start,info:game.frame_info()});
  }
  // A queue fence can complete before the timestamp maps. Drain both.
  const limit = performance.now() + 30000;
  let history;
  while (!(history = game.frame_observations())) {
    if (performance.now() > limit) throw Error('WebGPU frame observations did not complete');
    await new Promise(resolve => setTimeout(resolve,1));
  }
  const [weather, asked, runs] = waterWeatherReport();
  const quality = asked ? {asked,runs} : null;
  const [cloud_resources=[], x, y, front_quality, rain, streaks, upload_bytes, parcels] = weather;
  const trace = x ? {active_extent:[x,y],front_quality,rain,streaks,upload_bytes,parcels} : null;
  return {calls, before, trace, quality, cloud_resources, ...history};
}

export async function measurePassage({passage,now,evaluate,result,frameInfo}) {
  const ordinary = passage.mode === 'cadence';
  const warmup = 2000, duration = passage.seconds * 1000;
  const report = await evaluate(`(${playWeather})(${now},${warmup},${duration},${!ordinary})`);
  let previous = frameInfo(report.before);
  const submitted = new Set();
  for (const call of report.calls) {
    const current = frameInfo(call.info);
    assert.equal(current.generation, previous.generation, 'device changed');
    assert([0,1].includes(current.submission-previous.submission), 'unexpected submission order');
    call.dropped = current.presented === previous.presented;
    if (current.submission > previous.submission) {
      call.submission = current.submission;
      submitted.add(current.submission);
    } else call.submission = null;
    delete call.info;
    previous = current;
  }
  const frames = report.samples.filter(f => submitted.has(f.submission)).map(f => ({
    tick:f.tick,submission:f.submission,render_extent:f.extent,
    timing_requested:f.timing_requested,timing_fault:f.timing_fault,
    wall_ms:f.wall_ms,render_cpu_ms:f.render_cpu_ms,tick_cpu_ms:f.tick_cpu_ms,
    whole_timed_gpu_ms:f.gpu_span_ns == null ? null : f.gpu_span_ns/1e6,
    passes_ms:Object.entries(f.gpu_passes ?? {}).map(([n,ns])=>[n,ns/1e6]),
  }));
  assert(frames.length > 0 && frames.length === submitted.size, 'incomplete Web frame samples');
  Object.assign(result, {clock:'requestAnimationFrame',capture:false,instrumented:!ordinary,
    enabled:!passage.route.includes('cloud-control=off'),warmup_ms:warmup,end_ms:warmup+duration,
    storage:report.storage,trace:report.trace,quality:report.quality,cloud_resources:report.cloud_resources,
    reconstruction:report.reconstruction,calls:report.calls,frames});
}

// Send only one submitted image at a time, with back pressure from the
// consumer. This also supports a pipe to an encoder for the six-hour front.
async function submittedImage(timestamp, url, walk) {
  const status = () => Object.fromEntries(game.frame_info().split(' ').map(item => item.split('=')));
  const until = async (label, probe) => {
    const end = performance.now() + 30000;
    while (performance.now() < end) {
      const value = probe();
      if (value) return value;
      await new Promise(resolve => setTimeout(resolve, 1));
    }
    throw Error(`Timed out waiting for ${label} at ${timestamp} ms, ${game.frame_info()}, ${game.report()}`);
  };
  // A free slot is no guarantee of a drawable. As for the still tap,
  // advance to this timestamp once and hold it until a submission.
  // Never resubmit a view whose readback has yet to complete.
  const before = status();
  let deferrals = 0;
  await until('passage submission', () => {
    if (!game.frame_ready()) return false;
    game.frame(timestamp);
    const current = status();
    if (current.generation !== before.generation) throw Error('Device changed during the passage');
    if (current.submission !== before.submission) return true;
    deferrals++;
    return false;
  });
  const image = await until('passage image', () => {
    if (game.capture_omissions()) throw Error('Passage capture omitted a submitted image');
    return game.capture();
  });
  const [x,y,quality,eye_rain,streaks,uploaded,parcels,ground_peak,air_wakes] = walk ? [] : waterWeatherFrame();
  const clouds = x ? {extent:[x,y],quality,eye_rain,streaks,uploaded,parcels} : null;
  if (clouds && ground_peak !== undefined) Object.assign(clouds, {ground_peak,air_wakes});
  const sent = await fetch(url, {method:'POST', body:image.rgba});
  if (!sent.ok) throw Error('Passage export failed');
  return {identity:image.identity, frame:image.frame, clouds, deferrals, omissions:game.capture_omissions(),
          exposure_words:image.exposure_words ? Array.from(image.exposure_words) : null};
}

export async function applyReplayEdit(evaluate, edit, now) {
  if (!Object.keys(edit).length) return;
  const text = JSON.stringify(JSON.stringify(edit));
  const report = await evaluate(`JSON.parse(game.apply_parameters(${text},${now}))`);
  assert.deepEqual(report.problems, [], 'refused scene input');
}

export async function capturePassage({passage,now,evaluate,output,result,frameInfo,motionExport,hash}) {
  const stream = await fs.open(path.join(output,'passage.rgba'), 'w');
  try {
    for (const [key,value] of Object.entries(passage.edits)) {
      await evaluate(`game.edit_control(${JSON.stringify(key)},${JSON.stringify(value)})`);
    }
    if (passage.replay) result.replay = passage.replay;
    else result.walk_edits = passage.edits;
    await evaluate('game.begin_capture()');
    // Keep one compiled function for the whole visit, including long fronts.
    await evaluate(`window.__passageFrame=(${submittedImage}); true`);
    let previous = frameInfo(await evaluate('game.frame_info()')).submission;
    for (let i=0; i<passage.count; i++) {
      const tick = i*passage.step;
      const timestamp = now + tick*16.666667;
      if (passage.replay && i) await applyReplayEdit(evaluate, passage.replay.edits[i], timestamp);
      const image = await evaluate(`__passageFrame(${timestamp},${JSON.stringify(motionExport.url)},${passage.walk})`);
      const rgba = motionExport.take();
      const info = frameInfo(image.frame);
      assert.equal(image.omissions, 0);
      assert(image.identity.includes('presented=true'));
      assert.equal(info.tick, tick, image.frame);
      assert.equal(info.submission, previous+1);
      previous = info.submission;
      await stream.writeFile(rgba);
      assert.equal(image.exposure_words?.length, 8, 'missing weather exposure readback');
      assert.equal(image.clouds != null, !passage.walk && !passage.route.includes('cloud-control=off'),
                   'missing or unexpected submitted clouds');
      result.frames.push({...info, clouds:image.clouds, deferrals:image.deferrals, identity:image.identity,
                          exposure_words:image.exposure_words, sha256_rgba:hash(rgba)});
    }
  } finally {
    await stream.close();
    await evaluate('game.end_capture()');
  }
}
