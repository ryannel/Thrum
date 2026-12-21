import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import { test } from 'node:test';
import { createContext, runInContext } from 'node:vm';
import { capturePassage, measurePassage, weatherRoute } from './weather_passage.mjs';

test('a passage holds the tick across a deferred drawable and waits for each image', async t => {
  await fs.mkdir('tmp', {recursive:true});
  const output = await fs.mkdtemp('tmp/sky-record-');
  t.after(() => fs.rm(output, {recursive:true, force:true}));
  const calls = [];
  let ended = false, pending = 0, submission = 9;
  const game = {
    begin_capture() {},
    frame_ready: () => true,
    frame_info: () => `generation=1 submission=${submission}`,
    frame(time) {
      assert.equal(pending, 0);
      if (calls.push(time) === 1) return;
      submission++;
      pending = 2;
    },
    capture() {
      if (--pending) return null;
      return {identity:'presented=true', frame:`tick=${(submission-10)*3} submission=${submission}`,
              rgba:new Uint8Array([submission]),exposure_words:new Uint32Array([1,1,1,1,0,submission,0,0])};
    },
    capture_omissions: () => 0,
    end_capture() { ended = true; },
  };
  let transfer;
  const receipts = [];
  const page = createContext({game, performance, setTimeout, waterWeatherFrame() {
    assert.equal(pending, 0);
    receipts.push(submission);
    return [480,270,2,submission/16,6,820,5];
  }, fetch: async (_url, init) => {
    transfer = init.body;
    return {ok:true};
  }});
  page.window = page;
  const result = {frames:[]};
  const passage = weatherRoute({THRUM_WEATHER_PASSAGE:'closing',THRUM_WEATHER_FRAMES:'2',THRUM_WEATHER_TICKS:'3'});
  await capturePassage({passage,now:34,evaluate:code=>runInContext(code,page),output,result,
    frameInfo:text=>Object.fromEntries(text.split(' ').map(item=>item.split('=')).map(([k,v])=>[k, Number(v)])),
    motionExport:{url:'local',take:()=>transfer},hash:bytes=>bytes[0]});
  assert.match(passage.route, /observe=weather/);
  assert.deepEqual(receipts, [10,11]);
  assert.deepEqual(JSON.parse(JSON.stringify(result.frames[1].clouds)),
    {extent:[480,270],quality:2,eye_rain:11/16,streaks:6,uploaded:820,parcels:5});
  assert.equal(ended, true);
  assert.deepEqual(result.frames.map(f=>f.exposure_words[5]),[10,11]);
  assert.deepEqual(calls, [34,34,34+3*16.666667]);
  assert.deepEqual(result.frames.map(f=>[f.tick,f.submission,f.deferrals]), [[0,10,1],[3,11,0]]);
  assert.deepEqual(await fs.readFile(output+'/passage.rgba'), Buffer.from([10,11]));
});

test('a live passage keeps missed animation frames and never arms a capture', async () => {
  const passage = weatherRoute({THRUM_WEATHER_PASSAGE:'clear.rate1',
    THRUM_WATER_CLOUD_CAPTURE:'cadence',THRUM_WEATHER_SECONDS:'1'});
  assert.match(passage.route, /measure=weather/);
  assert.doesNotMatch(passage.route, /observe=weather/);
  const result = {}, times = [];
  let i = 0, presented = 10, time = -500, draining = true;
  const game = {
    frame_info: () => `generation=1 presented=${presented} submission=${presented}`,
    frame(t) {
      times.push(t);
      if (i !== 5) presented++;
    },
    set_timing_requested: enabled => assert.equal(enabled,false),
    frame_observations: () => draining ? null :
      ({samples:Array.from({length:5},(_,k)=>({submission:k+11,extent:[1600,900]}))}),
  };
  const page = createContext({game,
    performance:{now:()=>time},
    waterWeatherReport:()=>[[[['sky',64]],800,450,1,0,0,48],'high','medium'],
    setTimeout: resolve=>{draining=false; resolve();},
    __requestCaptureFrame: callback=>{time+=500; i++; callback(time);},
  });
  const frameInfo=text=>Object.fromEntries(text.split(' ').map(item=>item.split('=')).map(([k,v])=>[k, Number(v)]));
  await measurePassage({passage,now:43,evaluate:code=>runInContext(code,page),result,frameInfo});
  assert.deepEqual(times,[43,543,1043,1543,2043,2543]);
  assert.equal(result.capture,false);
  assert.equal(result.calls.length,6);
  assert.equal(result.frames.length,5);
  assert.equal(result.calls[4].submission,null);
  assert(result.calls[4].dropped);
  assert.equal(result.calls[5].submission,15);
  assert.equal(result.trace.front_quality,1);
  assert.equal(result.quality.asked,'high');
  assert.equal(result.quality.runs,'medium');
});

test('only capture-off weather uses the requested budget extent', () => {
  const env = {THRUM_WEATHER_PASSAGE:'crossing.pair.rate1',THRUM_WEATHER_HEIGHT:'720'};
  const extent = mode => weatherRoute({...env,THRUM_WATER_CLOUD_CAPTURE:mode}).extent;
  for (const mode of ['cadence','passes']) assert.deepEqual(extent(mode),[1280,720]);
  assert.deepEqual(extent('scout'),[960,540]);
  assert.deepEqual(extent('fixed'),[2560,1440]);
  env.THRUM_WEATHER_HEIGHT = '900';
  assert.throws(() => extent('passes'));
});

test('fixed shore visits select the ordinary walk and keep the ride distinct', () => {
  const route = (name, mode = 'scout') => weatherRoute({
    THRUM_WEATHER_PASSAGE:name, THRUM_WATER_CLOUD_CAPTURE:mode,
    THRUM_WEATHER_WALK_EDITS:JSON.stringify(name.endsWith('.across') ? {'walk.across':true} : {})
  });
  const reef = route('walk.reef.across');
  assert.equal(reef.route, '?walk=reef&quality=high');
  assert.deepEqual(reef.edits, {'walk.across':true});
  assert.deepEqual(route('walk.sea').edits, {});
  assert.deepEqual(route('hollow.across').edits, {});
  assert.throws(() => route('walk.sea', 'passes'));
  assert.throws(() => route('walk.sea.unknown'));
  assert.throws(() => route('walk.missing'));
});
