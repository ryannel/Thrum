import fs from 'node:fs/promises';
import path from 'node:path';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';

export const taauCases = ['taau-reveal', 'taau-light', 'taau-crossing'];

const crossingDepths = [
  { depth: .95, transpose: false, dark: false },
  { depth: .84, transpose: true, dark: false },
  { depth: .81, transpose: false, dark: true },
];
const crossingName = ({ transpose, dark, moving }) => {
  const action = moving ? 'crosses' : 'already-across';
  return transpose ? `close-beam-${action}-bar` : `${dark ? 'dark-' : ''}beam-${action}-post`;
};
const arms = ['spatial', 'stock', 'selected-spatial', 'selected'];

export async function qualifyTaau({ cdp, origin, output, mode, repo, timeout, waitFor, unloadGamePage }) {
  // The same WGSL and record declarations included by the engine's shader registry.
  const source = path.join(repo, 'crates/thrum-render/src');
  const code = 'const VOLUME_RECONSTRUCTION: bool = false;\n' +
    (await Promise.all(['records/reconstruction.wgsl', 'records/exposure.wgsl', 'synthetic/taau/skyline.wgsl',
    'synthetic/taau.wgsl'].map(file => fs.readFile(path.join(source, file), 'utf8')))).join('\n');
  const { targetId } = await cdp.call('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await cdp.call('Target.attachToTarget', { targetId, flatten: true });
  try {
    await cdp.call('Page.navigate', { url: origin }, sessionId);
    await waitFor(async () => (await cdp.call('Runtime.evaluate', {
      expression: 'document.title', returnByValue: true,
    }, sessionId)).result.value === 'TAAU fixture', 10000, 'secure TAAU fixture page');
    const reply = await cdp.call('Runtime.evaluate', {
      expression: `(${runFixtures})(${JSON.stringify(code)},${JSON.stringify(mode)},
        ${JSON.stringify(crossingDepths.flatMap(shape => [true, false].map(moving => ({
          ...shape, moving, name: crossingName({ ...shape, moving }),
        }))))},${JSON.stringify(arms)})`,
      awaitPromise: true, returnByValue: true,
    }, sessionId, timeout);
    if (reply.exceptionDetails) throw new Error(JSON.stringify(reply.exceptionDetails));
    const record = {
      case: mode, target: 'chrome-webgpu',
      commit: execFileSync('git', ['rev-parse', 'HEAD'], { cwd: repo, encoding: 'utf8' }).trim(),
      shader: createHash('sha256').update(code).digest('hex'),
      ...reply.result.value,
    };
    await fs.writeFile(path.join(output, `${mode}.json`), JSON.stringify(record, null, 2));
    const expectedFixtures = mode === 'taau-reveal'
      ? ['broad', '2x2', 'upright', 'beam', 'diagonal-forward', 'diagonal-back', 'inclined-1:4', 'adjacent-post',
        'bright-upright', 'bright-beam', 'bright-incline', 'bright-dot',
        'beam-crosses-post', 'beam-already-across-post', 'close-beam-crosses-bar', 'close-beam-already-across-bar']
      : ['flat', 'incline', 'step', 'warm-corner', 'cool-corner'];
    const expected = mode === 'taau-crossing'
      ? crossingDepths.flatMap(shape => [true, false].flatMap(moving =>
        (shape.dark ? [64] : [32, 64]).flatMap(side => arms.map(arm =>
          `${crossingName({ ...shape, moving })}/${side}/${arm}`))))
      : expectedFixtures.flatMap(fixture => [32, 64].flatMap(side =>
        arms.map(arm => `${fixture}/${side}/${arm}`)));
    const ran = record.runs.map(r => `${r.fixture}/${r.output}/${r.arm}`);
    if (ran.length !== expected.length || expected.some(key => !ran.includes(key))) {
      throw new Error(`Incomplete hardware fixture matrix (see ${output})`);
    }
    if (record.failures.length) throw new Error(`${record.failures.join('; ')} (see ${output})`);
    // Let the renderer retire its WebGPU document before closing the target.
    // A close request alone can race the browser's subsequent shutdown.
    await unloadGamePage(cdp, sessionId, timeout);
    return { case: mode, target: record.target, commit: record.commit, shader: record.shader, runs: record.runs.length };
  } finally { await cdp.call('Target.closeTarget', { targetId }); }
}

// Runs in Chrome, with the production pass driving its own ping-pong colour
// and depth. The only other pass is a procedural jittered opaque input.
async function runFixtures(code, mode, crossingScenes, arms) {
  const reveal = mode === 'taau-reveal';
  const crossingOnly = mode === 'taau-crossing';
  const adapter = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' });
  if (!adapter || adapter.info.isFallbackAdapter || adapter.info.vendor !== 'apple') {
    throw new Error('Hardware Apple WebGPU adapter required');
  }
  const d = await adapter.requestDevice({ requiredFeatures: ['float32-filterable'] });
  const T = GPUTextureUsage, B = GPUBufferUsage;
  const draw = 32;
  // The spatial aperture reaches past the beam at some phases. Allow
  // its small current-colour variation, not a second pale surface.
  const beamColourLimit = .035;
  const matchedColourLimit = .025;
  const halton = (i, b) => {
    let v = 0, w = 1;
    for (let n = i % 32 + 1; n > 0; n = Math.floor(n / b)) { w /= b; v += (n % b) * w; }
    return v - .5;
  };
  const phases = Array.from({ length: 32 }, (_, i) => [halton(i, 2), halton(i, 3)]);
  const cases = crossingOnly ? [] : reveal ? [
    ['broad', 'all(abs(p-vec2f(16.)) < vec2f(8.))'],
    ['2x2', 'all(abs(p-vec2f(17.)) < vec2f(1.))'],
    ['upright', 'abs(p.x-16.5) < .5 && abs(p.y-16.) < 10.'],
    ['beam', 'abs(p.y-16.5) < .5 && abs(p.x-16.) < 10.'],
    ['diagonal-forward', 'abs(p.x-p.y) < .5 && abs(p.y-16.) < 10.'],
    ['diagonal-back', 'abs(p.x+p.y-33.) < .5 && abs(p.y-16.) < 10.'],
    ['inclined-1:4', 'abs(p.x-(16.5+.25*(p.y-16.5))) < .5 && p.y>5. && p.y<27.'],
    ['adjacent-post', 'abs(p.x-16.5) < .5 && abs(p.y-16.) < 10.'],
    ['bright-upright', 'abs(p.x-16.5) < .5 && abs(p.y-16.) < 10.', [.6, .6, .6], [.03, .03, .03]],
    ['bright-beam', 'abs(p.y-16.5) < .5 && abs(p.x-16.) < 10.', [.9, .8, .65], [.12, .12, .12]],
    ['bright-incline', 'abs(p.x-(16.5+.25*(p.y-16.5))) < .5 && p.y>5. && p.y<27.', [.4, .45, .6], [.05, .06, .08]],
    // One foreground texel in every phase. This has temporal support
    // but no group of simultaneous taps to bypass coverage warmup.
    ['bright-dot', 'all(abs(p-vec2f(16.5)) < vec2f(.5))', [.68, .68, .68], [.04, .04, .04]],
  ].map(([name, shape, bright, wall]) => ({ name, shape, bright, wall })) : [
    { name: 'flat', depth: '.30', tint: '.85,.055,.01' },
    { name: 'incline', depth: '.30 + dot(p/32.-.5,vec2f(.26,-.16))', tint: '.85,.055,.01' },
    { name: 'step', depth: 'select(.30,.45,p.x < 16.5)', tint: '.85,.055,.01' },
    { name: 'warm-corner', depth: '.30+.025*abs(p.x-16.5)', tint: '.85,.055,.01' },
    { name: 'cool-corner', depth: '.30+.025*abs(p.x-16.5)', tint: '.015,.15,.85' },
  ];
  if (reveal || crossingOnly) {
    // A three-texel opaque beam covers a one-texel background upright.
    // The transposed case reverses motion and narrows the depth separation.
    for (const { name, ...crossing } of crossingScenes) {
      if (crossingOnly || !crossing.dark) cases.push({ name, crossing });
    }
  }
  const texture = (n, format, usage) => d.createTexture({ size: [n, n], format, usage });
  const uniform = size => d.createBuffer({ size, usage: B.UNIFORM | B.COPY_DST });
  const module = async src => {
    const shader = d.createShaderModule({ code: src });
    const errors = (await shader.getCompilationInfo()).messages.filter(m => m.type === 'error');
    if (errors.length) throw new Error(errors.map(m => `${m.lineNum}:${m.linePos} ${m.message}`).join('\n'));
    return shader;
  };
  const pipelines = [];
  for (const selection of [0, 1]) {
    const shader = await module(`const MAX_FINITE_HALF=65504.0; const RECONSTRUCTION_WORKGROUP_EDGE=8u;
const STATIONARY_COVERAGE=${selection}u;\n${code}`);
    pipelines.push(await d.createComputePipelineAsync({
      layout: 'auto', compute: { module: shader, entryPoint: 'reconstruct' },
    }));
  }
  const runs = [], failures = [];
  try {
    for (const fixture of cases) {
      const wall = fixture.wall ?? [0, 0, 1];
      const foreground = fixture.bright ?? [1, 0, 0];
      const luminance = ([r, g, b]) => (r + 2 * g + b) / 4;
      const wallLuminance = luminance(wall);
      const contrast = luminance(foreground) - wallLuminance;
      const crossing = fixture.crossing;
      const beamColour = crossing?.dark ? [.015, .10, .02] : [.03, .60, .03];
      const field = crossing ? `
        let xy = ${crossing.transpose ? 'p.yx' : 'p'};
        let post = abs(xy.x - 16.5) < .5 && abs(xy.y - 16.) < 10.;
        if abs(xy.y - frame.z) < 1.5 {
          return Surface(vec4f(${beamColour.join(',')},1.), ${crossing.depth});
        }
        return Surface(vec4f(vec3f(select(.03,.60,post)),1.),select(.20,.80,post));
      ` : reveal ? `
        let removed = frame.z != 0. && (${fixture.shape});
        let post = ${fixture.name === 'adjacent-post'
          ? 'abs(p.x-17.5) < .5 && abs(p.y-16.) < 12.' : 'false'};
        let wall = vec3f(${wall.map(x => x.toFixed(3))});
        let foreground = vec3f(${foreground.map(x => x.toFixed(3))});
        return Surface(vec4f(select(wall,foreground,removed),1.), select(.2,.8,removed || post));
      ` : `
        let lamp = vec2f(frame.z,16.5);
        let light = 1.-smoothstep(4.,8.,distance(p,lamp));
        return Surface(vec4f(vec3f(.15)+light*vec3f(${fixture.tint}),1.),${fixture.depth});
      `;
      const scene = await module(`
        @group(0) @binding(0) var<uniform> frame: vec4f;
        @vertex fn vertex(@builtin(vertex_index) n:u32)->@builtin(position) vec4f {
          return vec4f(array(vec2f(-1,-1),vec2f(3,-1),vec2f(-1,3))[n],.5,1.);
        }
        struct Surface { @location(0) rgb: vec4f, @builtin(frag_depth) depth: f32 }
        @fragment fn fragment(@builtin(position) pos:vec4f)->Surface {
          let p=pos.xy-frame.xy;
          ${field}
        }
      `);
      const raster = await d.createRenderPipelineAsync({
        layout: 'auto', vertex: { module: scene, entryPoint: 'vertex' },
        fragment: { module: scene, entryPoint: 'fragment', targets: [{ format: 'rgba16float' }] },
        depthStencil: { format: 'depth32float', depthWriteEnabled: true, depthCompare: 'always' },
      });
      const selectedSpatial = new Map();
      for (const side of crossing?.dark ? [64] : [32, 64]) for (const arm of arms) {
        const selected = arm.startsWith('selected');
        const useHistory = arm === 'stock' || arm === 'selected';
        const pipe = pipelines[Number(selected)];
        const col = texture(draw, 'rgba16float', T.RENDER_ATTACHMENT | T.TEXTURE_BINDING);
        const z = texture(draw, 'depth32float', T.RENDER_ATTACHMENT | T.TEXTURE_BINDING);
        const motion = texture(draw, 'rg16float', T.TEXTURE_BINDING | T.COPY_DST);
        const reactive = texture(draw, 'r8unorm', T.TEXTURE_BINDING);
        const out = texture(side, 'rgba16float', T.STORAGE_BINDING | T.COPY_SRC);
        const pair = (n, format) => [0, 1].map(() => texture(n, format, T.STORAGE_BINDING | T.TEXTURE_BINDING));
        const H = pair(side, 'rgba16float'), Z = [0, 1].map(() =>
          texture(draw, 'r32float', T.STORAGE_BINDING | T.TEXTURE_BINDING | T.COPY_SRC));
        const postDepth = fixture.name === 'adjacent-post' || crossing?.dark
          ? d.createBuffer({ size: 8, usage: B.COPY_DST | B.MAP_READ }) : null;
        const params = uniform(240), exposure = uniform(32), frame = uniform(16);
        const read = d.createBuffer({ size: side * side * 8, usage: B.COPY_DST | B.MAP_READ });
        d.queue.writeBuffer(exposure, 0, new Float32Array([1, 1, 1, 1, 0, 0, 0, 0]));
        const views = [col, z, motion, reactive, out, ...H, ...Z].map(t => t.createView());
        const groups = [0, 1].map(i => {
          const v = [...views.slice(0, 4), views[5 + i], views[7 + i], views[4], views[6 - i], views[8 - i]];
          const entries = v.map((resource, binding) => ({ binding, resource }));
          [params, exposure, exposure].forEach((buffer, k) => entries.push({ binding: k + 9, resource: { buffer } }));
          return d.createBindGroup({ layout: pipe.getBindGroupLayout(0), entries });
        });
        const sceneGroup = d.createBindGroup({
          layout: raster.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: frame } }],
        });
        const I = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
        const inverse = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0, -1, 0];
        const revealFrame = fixture.bright ? 64 : 39;
        const reset = crossing ? 100 : reveal ? revealFrame + 9 : 27;
        const motionValues = crossing ? new Float16Array(draw * draw * 2) : null;
        const frames = [];
        const everLit = new Uint8Array(side * side);
        const beamAt = n => !crossing.moving ? 16
          : 16 + (crossing.transpose ? 1 : -1) * Math.max(0, 11 - Math.max(0, n - 43));
        for (let i = 0; i <= reset; i++) {
          const valid = i > 0 && i < reset && useHistory;
          const jitter = phases[i % 32], previous = phases[(i + 31) % 32];
          const lamp = 16.5 + Math.max(0, i - 2) * 2;
          const beam = crossing ? beamAt(i) : 0;
          if (crossing) {
            motionValues.fill(0);
            const axis = crossing.transpose ? 0 : 1;
            const delta = i > 0 ? beamAt(i - 1) - beam : 0;
            for (let y = 0; y < draw; y++) for (let x = 0; x < draw; x++) {
              const along = (axis === 0 ? x : y) + .5 - jitter[axis];
              if (Math.abs(along - beam) < 1.5) motionValues[(y * draw + x) * 2 + axis] = delta;
            }
            d.queue.writeTexture({ texture: motion }, motionValues, { bytesPerRow: draw * 4 }, [draw, draw, 1]);
          }
          const sceneValue = crossing ? beam : reveal ? Number(i < revealFrame) : lamp;
          d.queue.writeBuffer(frame, 0, new Float32Array([...jitter, sceneValue, 0]));
          d.queue.writeBuffer(params, 0, new Float32Array([
            ...inverse, ...I, ...I, Number(valid), 1, draw, draw, ...jitter, ...previous, draw, draw, 0, 0,
          ]));
          const enc = d.createCommandEncoder();
          const scenePass = enc.beginRenderPass({
            colorAttachments: [{ view: views[0], loadOp: 'clear', clearValue: [0, 0, 0, 1], storeOp: 'store' }],
            depthStencilAttachment: { view: views[1], depthLoadOp: 'clear', depthClearValue: 0, depthStoreOp: 'store' },
          });
          scenePass.setPipeline(raster);
          scenePass.setBindGroup(0, sceneGroup);
          scenePass.draw(3);
          scenePass.end();
          const resolve = enc.beginComputePass();
          resolve.setPipeline(pipe);
          resolve.setBindGroup(0, groups[i % 2]);
          resolve.dispatchWorkgroups(side / 8, side / 8);
          resolve.end();
          enc.copyTextureToBuffer({ texture: out }, { buffer: read, bytesPerRow: side * 8 }, [side, side, 1]);
          if (postDepth) {
            enc.copyTextureToBuffer({ texture: Z[1 - i % 2], origin: [16, 16] },
              { buffer: postDepth }, [2, 1, 1]);
          }
          d.queue.submit([enc.finish()]);
          await read.mapAsync(GPUMapMode.READ);
          const pixels = new Float16Array(read.getMappedRange());
          let lit = 0, assessed = 0, vacated = 0, wrong = 0, maxError = 0, peak = 0;
          let extraFilterPixels = 0;
          let crossingPixels = 0, crossingWrong = 0, minGreenMargin = 1, postPeak = 0;
          let beamError = 0;
          const core = [];
          const key = side * 100 + i;
          const spatialNeutral = arm === 'selected-spatial'
            ? new Uint8Array(side * side) : selectedSpatial.get(key);
          for (let k = 0; k < side * side; k++) {
            const r = pixels[4 * k], g = pixels[4 * k + 1], b = pixels[4 * k + 2];
            if (![r, g, b].every(Number.isFinite)) throw new Error('Non-finite TAAU readback');
            if (crossing) {
              const x = (k % side + .5) * draw / side, y = (Math.floor(k / side) + .5) * draw / side;
              const [across, along] = crossing.transpose ? [y, x] : [x, y];
              const radius = crossing.dark ? .25 : .75;
              if (Math.abs(across - 16.5) <= radius && Math.abs(along - beam) <= radius) {
                crossingPixels++;
                const greenMargin = g - Math.max(r, b);
                minGreenMargin = Math.min(minGreenMargin, greenMargin);
                if (crossing.dark) {
                  const error = Math.max(...[r, g, b].map((v, j) => Math.abs(v - beamColour[j])));
                  beamError = Math.max(beamError, error);
                  if (error > beamColourLimit) crossingWrong++;
                  core.push([r, g, b]);
                } else if (greenMargin < .36 || g < .44 || Math.abs(r - b) > .005) crossingWrong++;
              }
              if (Math.abs(across - 16.5) <= .75 && Math.abs(along - 16.) <= 1.) {
                postPeak = Math.max(postPeak, Math.min(r, g, b));
              }
              continue;
            }
            const err = reveal ? Math.max(Math.abs(r - wall[0]), Math.abs(g - wall[1]), Math.abs(b - wall[2])) :
              Math.max(Math.abs(r - .15), Math.abs(g - .15), Math.abs(b - .15));
            if (reveal) {
              if (i < revealFrame) {
                // A single observed texel starts in the coarse aperture.
                // Presence here only qualifies the input; the steady-cycle
                // contrast assertion below sets the stronger requirement.
                if (r - wall[0] > (fixture.bright ? .05 * contrast : .08)) lit++;
                if (fixture.bright) peak = Math.max(peak, (r + 2 * g + b) / 4 - wallLuminance);
              } else assessed++;
            } else {
              const x = (k % side + .5) * draw / side, y = (Math.floor(k / side) + .5) * draw / side;
              const distance = Math.hypot(x - lamp, y - 16.5);
              // Test the authored light against the current raster's compact
              // support, with jitter in raster rather than output pixels. Only
              // a held depth step or corner can use a fourth filter tap.
              const px = Math.floor(x), py = Math.floor(y);
              const crossedEdge = (fixture.name === 'step' || fixture.name.endsWith('corner'))
                && px - .5 - jitter[0] < 16.5 && px + 1.5 - jitter[0] > 16.5;
              const sx0 = selected && crossedEdge ? Math.floor(x - .5 - px + jitter[0]) - 1 : -1;
              const sy0 = selected && crossedEdge ? Math.floor(y - .5 - py + jitter[1]) - 1 : -1;
              const count = selected && crossedEdge ? 4 : 3;
              let inSupport = false, inThree = false;
              for (let dy = sy0; dy < sy0 + count; dy++) for (let dx = sx0; dx < sx0 + count; dx++) {
                const rx = px + dx + .5 - jitter[0], ry = py + dy + .5 - jitter[1];
                if (Math.abs(rx - x) >= 2 || Math.abs(ry - y) >= 2) continue;
                const sx = Math.max(0, Math.min(31, px + dx)) + .5 - jitter[0];
                const sy = Math.max(0, Math.min(31, py + dy)) + .5 - jitter[1];
                const supported = Math.hypot(sx - lamp, sy - 16.5) < 8;
                inSupport ||= supported;
                inThree ||= supported && Math.abs(dx) <= 1 && Math.abs(dy) <= 1;
              }
              if (arm === 'selected-spatial') spatialNeutral[k] = Number(err <= .00015);
              if (inSupport && !inThree) extraFilterPixels++;
              // Even inside the wider analytic bound, a current-only
              // neutral readback can rule out a visible spatial contribution.
              if (arm === 'selected' && !inThree && spatialNeutral[k]) inSupport = false;
              if (distance < 3) { peak = Math.max(peak, err); if (err > .20) lit++; }
              if (distance < 7) everLit[k] = 1;
              if (!inSupport) { assessed++; vacated += everLit[k]; }
              else continue;
            }
            if (!reveal || i >= revealFrame) { maxError = Math.max(maxError, err); if (err > .001) wrong++; }
          }
          const rgba16 = crossing?.dark && [43, 52, 54, 55, 75, 99].includes(i) && selected
            ? btoa(String.fromCharCode(...new Uint8Array(pixels.buffer))) : undefined;
          read.unmap();
          if (arm === 'selected-spatial') selectedSpatial.set(key, spatialNeutral);
          let depth;
          if (postDepth) {
            await postDepth.mapAsync(GPUMapMode.READ);
            depth = Array.from(new Float32Array(postDepth.getMappedRange()));
            postDepth.unmap();
          }
          frames.push(crossing
            ? { i, valid, jitter, beam, crossingPixels, crossingWrong, minGreenMargin, postPeak,
              ...(crossing.dark && { core, beamError, rgba16, depth: depth[0],
                motion: i > 0 ? beamAt(i - 1) - beam : 0 }) }
            : { i, valid, jitter, lit, assessed, vacated, wrong, maxError, peak, depth, extraFilterPixels });
        }
        const check = (condition, name) => { if (!condition) failures.push(`${fixture.name}/${side}/${arm}: ${name}`); };
        check(frames.length === reset + 1 && !frames[reset].valid && (crossing ? frames[reset].crossingWrong === 0 : frames[reset].wrong === 0),
          'missing sequence or non-current forced-reset control');
        check(frames.slice(1, reset).every(f => f.valid === useHistory), 'history admission differs from the arm');
        if (crossing) {
          if (crossing.moving) {
            const warmup = frames.slice(12, 44);
            check(new Set(warmup.map(f => f.jitter.join(','))).size === 32
              && warmup.every(f => f.postPeak > .20), 'upright absent in the 32-phase warmup');
          }
          // Score the fully covered intersection from the final moving
          // submission through a further cycle, without a forced reset.
          // Current-only and already-in-place controls use exactly this core.
          const overlap = frames.slice(54, reset);
          if (crossing.dark) {
            const atDepth = (f, expected) => Math.abs(f.depth - 1 / expected) < .001;
            if (crossing.moving) {
              check(frames.slice(12, 44).every(f => atDepth(f, .80)), 'jittered warm-up depth is not the post');
            }
            check(overlap.every(f => atDepth(f, crossing.depth)), 'jittered intersection depth is not the beam');
          }
          check(overlap.every(f => (crossing.dark ? f.crossingPixels === 4 : f.crossingPixels > 0)
              && f.crossingWrong === 0),
            'near opaque beam lost its colour on ' +
              overlap.filter(f => f.crossingWrong || !f.crossingPixels).map(f => f.i).join(','));
        } else if (reveal) {
          check(new Set(frames.slice(0, revealFrame).map(f => f.jitter.join(','))).size === 32
            && frames.slice(0, revealFrame).every(f => f.lit > 0), 'foreground or jitter warmup missing');
          if (fixture.bright && arm === 'selected') {
            // Validate contrast on a second whole jitter cycle with valid
            // history. A one-draw-pixel feature covers multiple output
            // pixels at half scale, even after the positive filter attenuates
            // its peak. A surviving outline must not have wall radiance.
            const peaks = frames.slice(revealFrame - 32, revealFrame).map(f => f.peak);
            check(Math.min(...peaks) >= .35 * contrast, 'held bright detail lost its contrast');
            check(Math.max(...peaks) - Math.min(...peaks) <= .25 * contrast,
              'held bright detail pulses across jitter phases');
          }
          if (postDepth) {
            // In this inverse projection linear depth is 1/raster depth.
            // Verify the blue post actually remains at the removed red
            // pole's original depth, rather than a second patch of wall.
            const atDepth = (z, expected) => Math.abs(z - expected) < .001;
            check(frames.slice(0, revealFrame).every(f => f.depth.every(z => atDepth(z, 1.25)))
              && frames.slice(revealFrame).every(f => atDepth(f.depth[0], 5) && atDepth(f.depth[1], 1.25)),
            'adjacent post missing or at the wrong depth');
          }
          check(frames.slice(revealFrame, reset).every(f => f.assessed === side * side && f.wrong === 0),
            'exposed wall contains stale colour on ' + frames.slice(revealFrame, reset).filter(f => f.wrong).map(f => `${f.i} (${f.wrong})`).join(','));
        } else {
          check(frames.slice(2, 9).every(f => f.lit > 0), 'current lit footprint missing');
          check(frames.slice(5, 10).some(f => f.vacated > 0 && f.lit > 0), 'no vacated pixels while light is moving');
          check(frames.slice(1, reset).every(f => f.assessed > 0 && f.wrong === 0),
            'vacated receiver contains stale radiance on ' + frames.slice(1, reset).filter(f => f.wrong).map(f => `${f.i} (${f.wrong})`).join(','));
        }
        runs.push({ fixture: fixture.name, draw, output: side, arm, crossing, frames });
        [col, z, motion, reactive, out, ...H, ...Z, params, exposure, frame, read].forEach(r => r.destroy());
        postDepth?.destroy();
      }
    }
    if (crossingOnly) {
      const arm = (moving, name) => runs.find(r => r.crossing.dark && r.crossing.moving === moving && r.arm === name);
      const arrival = arm(true, 'selected');
      const controls = [arm(true, 'selected-spatial'), arm(false, 'selected')];
      const mismatches = [];
      for (let i = 54; i < 100; i++) {
        const f = arrival.frames[i];
        if (controls.some(({ frames, arm }) => {
          const c = frames[i];
          return c.valid !== (arm === 'selected') || f.beam !== c.beam
            || f.jitter.some((v, j) => v !== c.jitter[j]) || f.core.length !== c.core.length
            || f.core.some((rgb, k) => rgb.some((v, j) => Math.abs(v - c.core[k][j]) > matchedColourLimit));
        }) || !f.valid || f.motion !== (i === 54 ? -1 : 0)) mismatches.push(i);
      }
      if (mismatches.length) failures.push(`dark beam differs from matched controls on frames ${mismatches.join(',')}`);
    }
    return { adapter: { vendor: adapter.info.vendor, architecture: adapter.info.architecture }, runs, failures };
  } finally {
    d.destroy();
    await d.lost;
  }
}
