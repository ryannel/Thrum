// Wire rows are emitted and consumed by the same import-free Rust module.
export const defaults = Object.freeze({
    oneShots: 48, emitters: 16, commands: 256, outcomes: 512, sounds: 256, musicLayers: 4,
    rampFrames: 128, glideStep: 1 / 128, knee: 0.75, emitterMargin: 0.125,
});
export const portSettings = Object.freeze({ pieceBytes: 32 * 1024, messages: 3 });
export const maxPieceBytes = 256 * 1024;

export function initMix(wasm, worklet, config) {
    const { oneShots, emitters, commands, outcomes, sounds, rampFrames, glideStep, knee, emitterMargin, musicLayers } = config;
    const spatial = config.spatial;
    const headphonesSupport = spatial?.headphones === 'not-headphones' ? 1
        : spatial?.headphones === 'unsupported-output' ? 2 : 0;
    const dopplerSpeed = spatial?.soundSpeed === null ? 0 : (spatial?.soundSpeed ?? 343);
    const crowd = config.crowd;
    const defaultPriority = typeof crowd === 'object' && crowd ? (crowd.defaultPriority ?? 0) : 0;
    const speechPriority = typeof crowd === 'object' && crowd ? (crowd.speechPriority ?? 10) : 10;
    return wasm.audio_web_init(worklet, oneShots, emitters, commands, outcomes, sounds,
        rampFrames, glideStep, knee, emitterMargin, musicLayers,
        Boolean(config.rooms), config.rooms?.delayFrames ?? 1024,
        config.rooms?.speed ?? 343, config.rooms?.send ?? 0.5,
        Boolean(spatial), spatial?.mode === 'headphones', headphonesSupport, dopplerSpeed,
        Boolean(crowd), defaultPriority, speechPriority);
}

export function rows(wasm, count) {
    return new BigUint64Array(wasm.memory.buffer, wasm.audio_web_rows(), count * wasm.audio_web_row_words());
}

export function rowBuffer(wasm, count) {
    return rows(wasm, count).slice().buffer;
}

const floatBits = new DataView(new ArrayBuffer(4));
export function wireFloat(value) {
    floatBits.setUint32(0, Number(value), true);
    return floatBits.getFloat32(0, true);
}

export function dependency(row) {
    const column = soundColumn(row);
    if (column !== undefined) return Number(row[column]);
    if (row[0] === 5n && row[2] !== 0n) return -Number(row[2]);
}

export function soundColumn(row) {
    if (row[0] === 1n) return 2;
    if (row[0] === 6n && row[4] !== 0n) return 7;
}

export const fates = Object.freeze([
    'started', 'limit', 'pool', 'out of range', 'nothing pulling', 'interrupted', 'queue full', 'bad value',
]);
