// The game SDK's own submitted image tap and world receipt, on the same clock as mac/capture.rs.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import { openMotionExport } from './submitted_pixels.mjs';

export async function captureJourney({ url, output, journey, run, evaluate, waitFor, device, version }) {
  const [width, height] = journey.extent;
  const pixels = await openMotionExport(new URL(url).origin, width * height * 4);
  const pictures = [], inputs = [], world = [];
  let stream;
  try {
    stream = await fs.open(path.join(output, 'passage.rgba'), 'w');
    await evaluate('window.thrumManualTime = 0; window.thrum.visible(true, 0); window.thrum.capture()');
    for (let frame = 0; frame < journey.frames; ++frame) {
      for (const { key: [key, down] } of journey.cues[frame] ?? []) {
        await run('Input.dispatchKeyEvent', {
          type: down ? 'rawKeyDown' : 'keyUp', code: 'Key' + key, key: key.toLowerCase(),
        });
        inputs.push({ frame, key, down });
      }
      const time = (frame * journey.step + 1) * 16666667 / 1e6;
      await waitFor(() => evaluate(`window.thrumManualTime = ${time}; window.thrum.frame(${time})`),
        'fixed SDK submission');
      const result = await waitFor(() => evaluate(`(async () => {
        const image = window.thrum.poll();
        if (!image) return null;
        const { pixels, ...meta } = image;
        const sent = await fetch(${JSON.stringify(pixels.url)}, {method:'POST', body:pixels});
        if (!sent.ok) throw new Error('SDK image export failed');
        return { meta, witness: JSON.parse(window.thrum.witness()) };
      })()`), 'submitted SDK pixels');
      assert.equal(result.meta.width, width);
      assert.equal(result.meta.height, height);
      assert.equal(result.meta.tick, result.witness.commit_tick);
      await stream.writeFile(pixels.take());
      pictures.push(result.meta);
      world.push(result.witness);
    }
    await evaluate('window.thrum.endCapture()');
    await fs.writeFile(path.join(output, 'frames.json'), JSON.stringify({
      pictures, inputs, world, extent: [width, height], device: device.deviceString, browser: version.product,
    }));
  } finally {
    await pixels.close();
    await stream?.close();
  }
}
