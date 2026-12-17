// The normal scene host owns the page, renderer and capture tap. Drive it
// from the first visibility timestamp so both targets present identical ticks.
import fs from 'node:fs/promises';
import path from 'node:path';
import assert from 'node:assert/strict';

export function weatherRoute(env) {
  const name = env.THRUM_WEATHER_PASSAGE;
  assert(name && /^[a-z0-9.]+$/.test(name), 'select a weather passage');
  const query = new URLSearchParams({passage:name, quality:env.THRUM_WATER_QUALITY || 'high'});
  if (env.THRUM_WATER_CLOUD_CONTROL !== undefined) query.set('cloud-control','off');
  const count = Number(env.THRUM_WEATHER_FRAMES ?? 1);
  const step = Number(env.THRUM_WEATHER_TICKS ?? 1);
  assert(Number.isInteger(count) && count > 0 && count <= 21601);
  assert(Number.isInteger(step) && step > 0 && step <= 3600);
  const extent = env.THRUM_WATER_CLOUD_CAPTURE === 'scout' ? [960,540] : [2560,1440];
  return {route:'?'+query.toString(), count, step, extent};
}

// Send only one submitted image at a time, with back pressure from the
// consumer. This also supports a pipe to an encoder for the six-hour front.
async function submittedImage(timestamp, url) {
  const until = async probe => {
    const end = performance.now() + 30000;
    while (performance.now() < end) {
      const value = probe();
      if (value) return value;
      await new Promise(resolve => setTimeout(resolve, 1));
    }
    throw Error('Timed out waiting for passage submission or image');
  };
  await until(() => game.frame_ready());
  game.frame(timestamp);
  const image = await until(() => game.capture());
  const sent = await fetch(url, {method:'POST', body:image.rgba});
  if (!sent.ok) throw Error('Passage export failed');
  return {identity:image.identity, frame:image.frame, omissions:game.capture_omissions()};
}

export async function capturePassage({passage,now,evaluate,output,result,frameInfo,motionExport,hash}) {
  const stream = await fs.open(path.join(output,'passage.rgba'), 'w');
  try {
    await evaluate('game.begin_capture()');
    let previous;
    for (let i=0; i<passage.count; i++) {
      const tick = i*passage.step;
      const timestamp = now + tick*16.666667;
      const image = await evaluate(`(${submittedImage})(${timestamp},${JSON.stringify(motionExport.url)})`);
      const rgba = motionExport.take();
      const info = frameInfo(image.frame);
      assert.equal(image.omissions, 0);
      assert(image.identity.includes('presented=true'));
      assert.equal(info.tick, tick, image.frame);
      if (previous !== undefined) assert.equal(info.submission, previous+1);
      previous = info.submission;
      await stream.writeFile(rgba);
      result.frames.push({...info, identity:image.identity, sha256_rgba:hash(rgba)});
    }
    await evaluate('game.end_capture()');
  } finally {
    await stream.close();
  }
}
