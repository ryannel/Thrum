import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import { test } from 'node:test';
import { createContext, runInContext } from 'node:vm';
import { capturePassage, weatherRoute } from './weather_passage.mjs';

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
  const page = createContext({game, performance, setTimeout, fetch: async (_url, init) => {
    transfer = init.body;
    return {ok:true};
  }});
  page.window = page;
  const result = {frames:[]};
  const passage = weatherRoute({THRUM_WEATHER_PASSAGE:'closing',THRUM_WEATHER_FRAMES:'2',THRUM_WEATHER_TICKS:'3'});
  await capturePassage({passage,now:34,evaluate:code=>runInContext(code,page),output,result,
    frameInfo:text=>Object.fromEntries(text.split(' ').map(item=>item.split('=')).map(([k,v])=>[k, Number(v)])),
    motionExport:{url:'local',take:()=>transfer},hash:bytes=>bytes[0]});
  assert.equal(ended, true);
  assert.deepEqual(result.frames.map(f=>f.exposure_words[5]),[10,11]);
  assert.deepEqual(calls, [34,34,34+3*16.666667]);
  assert.deepEqual(result.frames.map(f=>[f.tick,f.submission,f.deferrals]), [[0,10,1],[3,11,0]]);
  assert.deepEqual(await fs.readFile(output+'/passage.rgba'), Buffer.from([10,11]));
});
