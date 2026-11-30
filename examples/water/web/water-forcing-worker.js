import init, { prepare_water_forcing } from './scene.js';

const ready = init();

self.onmessage = async ({data: [route, preset, values]}) => {
  try {
    await ready;
    const spectrum = prepare_water_forcing(route, preset, values ?? new Float32Array());
    self.postMessage(spectrum, [spectrum.buffer]);
  } catch (error) {
    self.postMessage(String(error));
  }
};
