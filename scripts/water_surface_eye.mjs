// Fixed inspection reads the ordinary water-depth attachment and its frame view.
export const surfaceEyeObserver = `
  const depthTextures = new WeakMap();
  const createTexture = GPUDevice.prototype.createTexture;
  GPUDevice.prototype.createTexture = function(desc) {
    if (desc.format === 'depth32float') desc = {...desc, usage: desc.usage | GPUTextureUsage.COPY_SRC};
    return createTexture.call(this, desc);
  };
  const createView = GPUTexture.prototype.createView;
  GPUTexture.prototype.createView = function(...args) {
    const view = createView.apply(this, args);
    depthTextures.set(view, this);
    return view;
  };

  let viewWords, auxWords, probe, wanted = false;
  const write = GPUQueue.prototype.writeBuffer;
  GPUQueue.prototype.writeBuffer = function(buffer, offset, data, ...args) {
    if (buffer.label === 'synthetic ABI2 view' || buffer.label === 'synthetic target view aux') {
      const bytes = ArrayBuffer.isView(data)
        ? new Uint8Array(data.buffer, data.byteOffset, data.byteLength)
        : new Uint8Array(data);
      const words = new Float32Array(bytes.slice().buffer);
      if (buffer.label === 'synthetic ABI2 view') viewWords = words;
      else auxWords = words;
    }
    return write.call(this, buffer, offset, data, ...args);
  };
  const render = GPUCommandEncoder.prototype.beginRenderPass;
  GPUCommandEncoder.prototype.beginRenderPass = function(desc) {
    const pass = render.call(this, desc);
    if (!wanted || !desc.label?.endsWith('water surface')) return pass;
    wanted = false;
    const end = pass.end.bind(pass);
    pass.end = () => {
      end();
      const texture = depthTextures.get(desc.depthStencilAttachment.view);
      const stride = Math.ceil(texture.width * 4 / 256) * 256;
      const buffer = __devices.at(-1).createBuffer({
        size: stride * texture.height, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ,
      });
      this.copyTextureToBuffer({texture, aspect: 'depth-only'}, {buffer, bytesPerRow: stride},
        [texture.width, texture.height]);
      probe = {buffer, stride, view: viewWords, aux: auxWords};
    };
    return pass;
  };
  globalThis.__armWaterSurfaceEye = () => { wanted = true; probe = undefined; };
  globalThis.__readWaterSurfaceEye = async () => {
    if (!probe?.view || !probe.aux) throw Error('water depth or its submitted view is missing');
    const {buffer, stride, view, aux} = probe;
    await buffer.mapAsync(GPUMapMode.READ);
    const depths = new Float32Array(buffer.getMappedRange());
    const [width, height] = aux.slice(16, 18);
    const center = [Math.floor(width / 2), Math.floor(height / 2)];
    const pixels = [[center[0]-1, center[1]], center, [center[0], center[1]-1]];
    const samples = pixels.map(([x, y]) => depths[y * stride / 4 + x]);
    buffer.unmap(); buffer.destroy(); probe = undefined;
    return {width, height, pixels, samples, view: Array.from(view), aux: Array.from(aux)};
  };
  globalThis.__waterSurfaceEyeView = () => Array.from(viewWords.slice(32, 35));
`;

export function surfaceTop(probe) {
  const {width, height, pixels, samples, view, aux} = probe;
  // The view prefix carries the jittered raster transform and the later slot
  // the unjittered transform. Their differences in clip space
  // supply the raster shift even when a fixed view has disabled jitter.
  const shift = (row, size) => {
    const column = [0, 1, 2, 3].find(i => Math.abs(view[4*i+3]) > 0.2);
    if (column === undefined) throw Error('perspective raster shift is unavailable');
    return (view[4*column+row] - view[40+4*column+row]) / view[4*column+3] * size / 2;
  };
  const jx = shift(0, width), jy = -shift(1, height);
  const hits = pixels.map(([x, y], i) => {
    if (!(samples[i] > 0)) throw Error('the probe sees no water under the eye');
    const clip = [(x + 0.5 - jx) * 2 / width - 1, 1 - (y + 0.5 - jy) * 2 / height, samples[i], 1];
    const world = [0, 1, 2, 3].map(row => clip.reduce((sum, n, column) => sum + n * aux[column*4+row], 0));
    return world.slice(0, 3).map(n => n / world[3]);
  });
  const [a, b, c] = hits;
  const [bx, by, bz] = b.map((n, i) => n - a[i]);
  const [cx, cy, cz] = c.map((n, i) => n - a[i]);
  const [x, , z] = view.slice(32, 35);
  const normal = [by*cz-bz*cy, bz*cx-bx*cz, bx*cy-by*cx];
  if (Math.abs(normal[1]) <= 1e-8) throw Error('water surface plane is degenerate');
  return a[1] - (normal[0] * (x-a[0]) + normal[2] * (z-a[2])) / normal[1];
}
