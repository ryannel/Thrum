// Observe the display and history products of one submitted frame. Keeping the
// comparison within the encoder avoids comparing separate TAAU accumulations.
export const waterOverlayWitness = (width, height) => `
  const texturesByView = new WeakMap();
  const reconstructionGroups = new WeakMap();
  const displayGroups = new WeakMap();
  let overlayWitness;

  const createTextureForOverlay = GPUDevice.prototype.createTexture;
  GPUDevice.prototype.createTexture = function(desc) {
    const size = desc.size;
    const canCopy = size.width === ${width} && size.height === ${height}
      && (desc.usage & GPUTextureUsage.STORAGE_BINDING) !== 0
      && ['rgba16float', 'rgba32float', 'r32float'].includes(desc.format);
    return createTextureForOverlay.call(this, canCopy
      ? {...desc, usage: desc.usage | GPUTextureUsage.COPY_SRC}
      : desc);
  };
  const createViewForOverlay = GPUTexture.prototype.createView;
  GPUTexture.prototype.createView = function(...args) {
    const view = createViewForOverlay.apply(this, args);
    texturesByView.set(view, this);
    return view;
  };
  const createGroupForOverlay = GPUDevice.prototype.createBindGroup;
  GPUDevice.prototype.createBindGroup = function(desc) {
    const group = createGroupForOverlay.call(this, desc);
    const texture = binding => texturesByView.get(desc.entries.find(entry => entry.binding === binding)?.resource);
    if (desc.label === 'TAAU submitted sides') {
      // The reconstruction bind group names the output, written history
      // colour and written history depth at these three bindings.
      reconstructionGroups.set(group, [texture(6), texture(7), texture(8)]);
    } else if (desc.label === 'synthetic display inputs') {
      displayGroups.set(group, texture(0));
    }
    return group;
  };

  const snapshot = (encoder, textures) => textures.map(texture => {
    const bytesPerPixel = {rgba16float: 8, rgba32float: 16, r32float: 4}[texture.format];
    const pitch = Math.ceil(texture.width * bytesPerPixel / 256) * 256;
    const buffer = __devices.at(-1).createBuffer({
      size: pitch * texture.height, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ,
    });
    encoder.copyTextureToBuffer({texture}, {buffer, bytesPerRow: pitch},
      [texture.width, texture.height]);
    return {buffer, rowBytes: texture.width * bytesPerPixel, pitch, height: texture.height};
  });

  globalThis.__armWaterOverlay = () => { overlayWitness = {draws: 0}; };
  const beginReconstruction = GPUCommandEncoder.prototype.beginComputePass;
  GPUCommandEncoder.prototype.beginComputePass = function(desc) {
    const pass = beginReconstruction.call(this, desc);
    const witness = overlayWitness;
    if (!witness || desc.label !== 'portable TAAU') return pass;
    const bind = pass.setBindGroup.bind(pass), end = pass.end.bind(pass);
    pass.setBindGroup = (index, group, ...args) => {
      if (index === 0) witness.textures = reconstructionGroups.get(group);
      bind(index, group, ...args);
    };
    pass.end = () => {
      end();
      if (!witness.textures?.every(Boolean)) throw Error('missing TAAU output, history colour or history depth');
      witness.reconstructed = snapshot(this, witness.textures);
    };
    return pass;
  };
  const beginOverlayRender = GPUCommandEncoder.prototype.beginRenderPass;
  GPUCommandEncoder.prototype.beginRenderPass = function(desc) {
    const witness = overlayWitness;
    if (witness && desc.label?.endsWith(': water field overlay')) witness.draws++;
    if (!witness?.reconstructed || desc.label !== 'synthetic tone encode') {
      return beginOverlayRender.call(this, desc);
    }
    witness.display = snapshot(this, witness.textures);
    const pass = beginOverlayRender.call(this, desc);
    const bind = pass.setBindGroup.bind(pass);
    pass.setBindGroup = (index, group, ...args) => {
      if (displayGroups.has(group)) witness.displayUsesOutput = displayGroups.get(group) === witness.textures[0];
      bind(index, group, ...args);
    };
    return pass;
  };
  globalThis.__readWaterOverlay = async () => {
    const witness = overlayWitness;
    overlayWitness = null;
    if (!witness?.display || !witness.displayUsesOutput) throw Error('missing submitted display input witness');
    const hash = async ({buffer, rowBytes, pitch, height}) => {
      await buffer.mapAsync(GPUMapMode.READ);
      const mapped = new Uint8Array(buffer.getMappedRange());
      const pixels = new Uint8Array(rowBytes * height);
      for (let row = 0; row < height; row++) {
        pixels.set(mapped.subarray(row * pitch, row * pitch + rowBytes), row * rowBytes);
      }
      buffer.unmap();
      buffer.destroy();
      const digest = await crypto.subtle.digest('SHA-256', pixels);
      return Array.from(new Uint8Array(digest), byte => byte.toString(16).padStart(2, '0')).join('');
    };
    return {
      draws: witness.draws,
      reconstructed: await Promise.all(witness.reconstructed.map(hash)),
      display: await Promise.all(witness.display.map(hash)),
    };
  };
`;
