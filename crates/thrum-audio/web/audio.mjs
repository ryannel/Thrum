import { defaults, dependency, fates, initMix, maxPieceBytes, portSettings, rows, soundColumn } from './port.mjs';

/** A browser sound-output setup or operation failure. */
export class AudioOutputError extends Error {
    constructor(code, cause) {
        super(`Chrome sound output: ${code}`, { cause });
        this.name = 'AudioOutputError';
        this.code = code;
    }
}

/** A rejected cooked product or invalid handle argument. */
export class AudioHandleError extends Error {
    constructor(message, code) {
        super(message);
        this.name = 'AudioHandleError';
        this.code = code;
    }
}

/** Says once in the page's console why the sound stopped by itself. */
function report(error) {
    const cause = error.cause === undefined ? '' : ` (${error.cause})`;
    console.error(`${error.message}${cause}. The page plays on without sound.`);
}

/**
 * The page module's exports, whose traps all reach `stopped`, whoever made the call. A module that has
 * trapped is not entered again: Rust gives no state to go on from.
 */
function watched(exports, stopped) {
    let fault;
    const watch = call => (...values) => {
        if (fault) throw fault;
        try {
            return call(...values);
        } catch (error) {
            // A value of the wrong type is refused before the module runs.
            if (error instanceof TypeError) throw error;
            fault = error;
            stopped(error);
            throw error;
        }
    };
    return Object.fromEntries(Object.entries(exports).map(([name, value]) =>
        [name, typeof value === 'function' ? watch(value) : value]));
}

/** The public game-side handle. The two Wasm instances do not share memory. */
export class AudioHandle {
    static async create(moduleBytes, config = {}) {
        const bytes = new Uint8Array(moduleBytes).slice();
        const module = await WebAssembly.compile(bytes);
        if (WebAssembly.Module.imports(module).length) throw new AudioHandleError('mix module has imports');
        const { exports: wasm } = await WebAssembly.instantiate(module);
        const options = { ...defaults, ...config };
        for (const key of ['oneShots', 'emitters', 'commands', 'outcomes', 'sounds', 'rampFrames', 'musicLayers']) {
            const minimum = ['commands', 'outcomes', 'rampFrames', 'musicLayers'].includes(key) ? 1 : 0;
            const maximum = {rampFrames: 0xffffffff, musicLayers: defaults.musicLayers}[key] ?? 65536;
            if (!Number.isSafeInteger(options[key]) || options[key] < minimum || options[key] > maximum) {
                throw new AudioHandleError(`invalid ${key} capacity`);
            }
        }
        if (options.rooms && (!Number.isSafeInteger(options.rooms.delayFrames ?? 1024) ||
            (options.rooms.delayFrames ?? 1024) < 0 || (options.rooms.delayFrames ?? 1024) > 48000)) {
            throw new AudioHandleError('invalid room delay');
        }
        if (['glideStep', 'knee', 'emitterMargin'].some(key => !Number.isFinite(options[key])) ||
            !initMix(wasm, false, options)) {
            throw new AudioHandleError('invalid mix configuration');
        }
        return new AudioHandle(wasm, bytes, options);
    }

    #wasm;
    #moduleBytes;
    #config;
    #device;
    #epoch = 0n;
    #priorRecord;
    #continuity;
    #assets = new Map();
    #retired = new Set();
    #slots = new Map();
    #soundKeys = new Map();
    #nextSoundKey = 0;
    #music = new Map();
    #progressiveTracks = new Map();
    #fault;

    constructor(wasm, bytes, config) {
        this.#wasm = watched(wasm, error => this.#stopped(error));
        this.#moduleBytes = bytes;
        this.#config = config;
    }

    /** The page's module trapped in some call, so its output closes and no other can open. */
    #stopped(cause) {
        this.#fault = new AudioOutputError('page module stopped', cause);
        if (this.#device) this.#device.fail(this.#fault);
        else report(this.#fault);
    }

    get state() { return this.#device?.state ?? 'without a device'; }
    get epoch() { return this.#epoch; }

    /** Open an audible output, or reserve a fixed tap in explicit silenced mode. */
    async open(options = {}) {
        if (this.#fault) throw this.#fault;
        if (this.#device) throw new AudioOutputError('an output is already attached');
        const { mode = 'audible', tapFrames = 0, worklet = new URL('./worklet.mjs', import.meta.url),
            port = portSettings, trace, reference = false, followVisibility = false } = options;
        if (!['audible', 'silenced'].includes(mode) ||
            (mode === 'silenced' && (!Number.isSafeInteger(tapFrames) || tapFrames < 1)) ||
            (reference && mode !== 'silenced')) {
            throw new AudioOutputError('invalid output mode or tap length');
        }
        if (!Number.isSafeInteger(port.pieceBytes) || port.pieceBytes < 40 ||
            port.pieceBytes > maxPieceBytes || !Number.isSafeInteger(port.messages) ||
            port.messages < 2 || port.messages > 16) {
            throw new AudioOutputError('invalid port settings');
        }
        const device = new ChromeOutput({
            wasm: this.#wasm, moduleBytes: this.#moduleBytes, config: this.#config,
            assets: this.#assets, worklet, tapFrames: mode === 'silenced' ? tapFrames : 0,
            port, trace, reference, followVisibility, epoch: this.#epoch, priorRecord: this.#priorRecord,
            continuity: this.#continuity,
            soundKeys: this.#soundKeys,
            retired: this.#retired,
            progressiveTracks: this.#progressiveTracks,
            setEpoch: epoch => { this.#epoch = epoch; },
            detach: (record, continuity) => {
                this.#priorRecord = record;
                this.#continuity = continuity;
                this.#device = null;
                this.#pruneRetired();
            },
        });
        this.#device = device;
        try {
            await device.setup();
            return device;
        } catch (error) {
            await device.close().catch(() => {});
            throw error instanceof AudioOutputError ? error : new AudioOutputError('opening failed', error);
        }
    }

    #product(product) {
        const bytes = new Uint8Array(product).slice();
        const wasm = this.#wasm;
        if (!wasm.audio_web_page_reserve(bytes.length)) throw new AudioHandleError('product is too large');
        new Uint8Array(wasm.memory.buffer, wasm.audio_web_bytes(), bytes.length).set(bytes);
        return bytes;
    }

    #sound(product, replacement) {
        if (this.#nextSoundKey === 0xffffffff) throw new AudioHandleError('sound product keys exhausted');
        const bytes = this.#product(product);
        const wasm = this.#wasm;
        const sound = wasm.audio_web_page_sound(bytes.length, replacement);
        if (!sound) throw new AudioHandleError('sound product, identity or table capacity was rejected');
        const slot = wasm.audio_web_page_sound_slot(sound) - 1;
        if (replacement) this.#retire(replacement);
        const key = ++this.#nextSoundKey;
        this.#slots.set(sound, key);
        this.#soundKeys.set(slot, key);
        this.#assets.set(key, { bytes, slot });
        return sound;
    }

    #retire(sound) {
        const key = this.#slots.get(sound);
        this.#slots.delete(sound);
        this.#retired.add(key);
        if (this.#device) this.#device.pruneRetired();
        else this.#pruneRetired();
    }

    #pruneRetired() {
        for (const key of this.#retired) {
            if (this.#continuity?.sounds.has(key) || this.#continuity?.tracks.has(key)) continue;
            this.#assets.delete(key);
            this.#retired.delete(key);
        }
    }

    addSound(product) { return this.#sound(product, 0n); }
    replaceSound(sound, product) { this.#sound(product, sound); }
    removeSound(sound) {
        if (!this.#wasm.audio_web_page_remove(sound)) throw new AudioHandleError('unknown sound');
        this.#retire(sound);
    }

    addMusic(product) {
        const bytes = this.#product(product);
        const track = this.#wasm.audio_web_page_music(bytes.length);
        if (!track) throw new AudioHandleError('music product or table capacity was rejected');
        this.#registerMusic(track, bytes);
        return track;
    }

    /** A progressive track said again starts over, as a new version with an empty queue. */
    #restarted(track) {
        const old = this.#music.get(track)?.key;
        const { progressive, bytes, blockCapacity } = this.#assets.get(old) ?? {};
        if (!progressive || -(this.#wasm.audio_web_page_music_version(track) >>> 0) === old) return;
        this.#registerProgressive(track, bytes, blockCapacity);
        this.#progressiveTracks.delete(old);
        this.#retired.add(old);
        if (this.#device) this.#device.pruneRetired();
        else this.#pruneRetired();
    }

    #registerProgressive(track, bytes, blockCapacity) {
        const key = this.#registerMusic(track, bytes, {
            progressive: true, blockCapacity, retainedBlocks: [], nextOrdinal: 0, consumedOrdinal: 0, sentOrdinal: 0,
        });
        this.#progressiveTracks.set(key, track);
    }

    openProgressiveMusic(headerBytes, blockCapacity) {
        if (!Number.isSafeInteger(blockCapacity) || blockCapacity < 1) {
            throw new AudioHandleError('invalid progressive block capacity');
        }
        const bytes = this.#product(headerBytes);
        const track = this.#wasm.audio_web_page_open_progressive_music(bytes.length, blockCapacity);
        if (!track) throw new AudioHandleError('progressive music header or table capacity was rejected');
        this.#registerProgressive(track, bytes, blockCapacity);
        return track;
    }

    feedMusicBlock(track, blockBytes) {
        if (!this.#music.has(track)) throw new AudioHandleError('unknown music track');
        const bytes = this.#product(blockBytes);
        const code = this.#wasm.audio_web_page_feed_music_block(track, bytes.length);
        if (code === 0) throw new AudioHandleError('progressive music block was rejected');
        if (code === 2) return 'full';
        if (code === 3) return 'complete';
        const startFrame = Number(rows(this.#wasm, 1)[0]);
        const key = this.#music.get(track).key;
        const asset = this.#assets.get(key);
        asset.retainedBlocks.push({ ordinal: asset.nextOrdinal++, startFrame, bytes });
        return 'accepted';
    }

    progressiveMusicStatus(track) {
        if (!this.#wasm.audio_web_page_progressive_status(track)) {
            throw new AudioHandleError('unknown or non-progressive music track');
        }
        const [capacity, queued, highWater, retainedBytes, hasNext, nextStart, nextEnd] =
            Array.from(rows(this.#wasm, 1).subarray(0, 7), Number);
        return {
            capacity, queued, highWater, retainedBytes,
            nextRange: hasNext ? [nextStart, nextEnd] : null,
        };
    }

    replaceMusic(track, product) {
        if (!this.#music.has(track)) throw new AudioHandleError('unknown music track');
        const bytes = this.#product(product);
        const result = this.#wasm.audio_web_page_replace_music(track, bytes.length);
        if (result === 2) throw new AudioHandleError('replacement has a different list of music layers', 'music layer names');
        if (result) throw new AudioHandleError('music replacement was rejected');
        const old = this.#music.get(track).key;
        this.#registerMusic(track, bytes);
        this.#retired.add(old);
        if (this.#device) this.#device.pruneRetired();
        else this.#pruneRetired();
    }

    /** The ordered layer names of a validated music product. */
    musicLayers(track) {
        const asset = this.#music.get(track);
        if (!asset) throw new AudioHandleError('unknown music track');
        return asset.names.slice();
    }

    #registerMusic(track, bytes, extra = {}) {
        const key = -(this.#wasm.audio_web_page_music_version(track) >>> 0);
        const [slot, header, count, ...lengths] = Array.from(rows(this.#wasm, 1), Number);
        const decoder = new TextDecoder('utf-8', { ignoreBOM: true });
        const names = [];
        let at = this.#wasm.audio_web_bytes();
        for (const length of lengths.slice(0, count)) {
            names.push(decoder.decode(new Uint8Array(this.#wasm.memory.buffer, at, length)));
            at += length;
        }
        this.#assets.set(key, { bytes, slot, header, ...extra });
        this.#music.set(track, { key, names });
        return key;
    }

    #settings(values) {
        const wasm = this.#wasm;
        new Float32Array(wasm.memory.buffer, wasm.audio_web_settings(), 8).set(values);
    }

    #voice({ volume = 1, pitch = 1, place = null, muffle = 0 } = {}) {
        this.#settings([volume, pitch, ...(place?.position ?? [0, 0, 0]), place?.radius ?? 0, Number(!!place), muffle]);
    }

    play(sound, { event = 0n, tick = null, limit = 0, speech = false, priority = null, ...voice } = {}) {
        if (!Number.isSafeInteger(limit) || limit < 0 || limit > 0xffffffff) {
            throw new AudioHandleError('invalid simultaneous voice limit');
        }
        this.#voice(voice);
        return this.#wasm.audio_web_play(
            sound, BigInt(event), BigInt(tick ?? 0), tick !== null, limit, speech,
            priority ?? 0, priority !== null,
        );
    }

    stopPlay(number) { return Boolean(this.#wasm.audio_web_stop_play(number)); }

    startEmitter(sound, { priority = null, ...voice } = {}) {
        this.#voice(voice);
        const id = this.#wasm.audio_web_emitter(sound, priority ?? 0, priority !== null);
        if (!id) throw new AudioHandleError('unknown sound or invalid emitter settings');
        return [Number(rows(this.#wasm, 1)[0]), id];
    }

    /** Lets at most this many emitters sound together, up to the `emitters` the handle was made with. */
    setEmitterLimit(limit) { this.#wasm.audio_web_emitter_limit(limit); }

    setEmitterPriority([slot, id], priority) {
        this.#wasm.audio_web_set_emitter_priority(slot, id, priority);
    }

    setEmitter([slot, id], voice) {
        this.#voice(voice);
        this.#wasm.audio_web_set_emitter(slot, id);
    }

    teleportEmitter([slot, id], place = null) {
        this.#voice({ place });
        this.#wasm.audio_web_teleport_emitter(slot, id);
    }

    // A game running its scene queries in Wasm forwards its RoomPath here.
    setRoomPath([slot, id], kind, length) {
        const tag = ['unknown', 'direct', 'opening', 'occluded'].indexOf(kind);
        this.#wasm.audio_web_room(slot, id, tag, length);
    }

    holdEmitter([slot, id], held) { this.#wasm.audio_web_hold_emitter(slot, id, held); }
    endEmitter([slot, id]) { this.#wasm.audio_web_end_emitter(slot, id); }

    setListener({ position = [0, 0, 0], right = [1, 0, 0], near = 0.25, air = 0 } = {}) {
        this.#settings([...position, ...right, near, air]);
        this.#wasm.audio_web_listener();
    }

    setListenerOriented({ position = [0, 0, 0], right = [1, 0, 0], near = 0.25, air = 0, forward = [0, 0, -1], teleport = false } = {}) {
        this.#settings([...position, ...right, near, air]);
        this.#wasm.audio_web_listener_oriented(...forward, teleport);
    }

    selectListener(id, { position = [0, 0, 0], right = [1, 0, 0], near = 0.25, air = 0, forward = [0, 0, -1], viewOnly = false } = {}) {
        this.#settings([...position, ...right, near, air]);
        return Boolean(this.#wasm.audio_web_select_listener(BigInt(id), ...forward, viewOnly));
    }

    setSpatialMode(mode) {
        const code = this.#wasm.audio_web_spatial_mode(mode === 'headphones');
        return {
            mode: code === 1 ? 'headphones' : 'stereo',
            fallback: [null, null, 'disabled', 'not-headphones', 'unsupported-output'][code] ?? null,
        };
    }

    updateWithDt(dtSeconds) {
        this.#device?.beforeUpdate();
        this.#wasm.audio_web_update_dt(dtSeconds);
        this.#device?.afterUpdate();
    }

    setVolumes({ master = 1, music = 1, effects = 1 } = {}) {
        this.#settings([master, music, effects]);
        this.#wasm.audio_web_volumes();
    }

    setBuses({ speech, effects, music, ducking = {} } = {}) {
        const { floor = 0.5, attack = 0.5 / 480, release = 0.5 / 4800 } = ducking;
        const pair = ({ gain = 1, lowPass = null } = {}) => [gain, lowPass ?? 0];
        this.#settings([...pair(speech), ...pair(effects), ...pair(music), floor]);
        this.#wasm.audio_web_buses(attack, release);
    }

    sayMusic(track, fadeSeconds = 0, gains = []) {
        if (gains.length > 4 || (track != null && !this.#music.has(track))) {
            throw new AudioHandleError('unknown track or invalid layer gains');
        }
        this.#settings(gains);
        if (!this.#wasm.audio_web_say_music(track ?? 0, fadeSeconds, gains.length)) {
            throw new AudioHandleError('unknown track, invalid fade or invalid layer gains');
        }
        this.#restarted(track);
    }

    update() {
        this.#device?.beforeUpdate();
        this.#wasm.audio_web_update();
        this.#device?.afterUpdate();
    }

    outcomes() {
        const count = this.#wasm.audio_web_outcomes();
        const words = this.#wasm.audio_web_row_words();
        const view = rows(this.#wasm, count);
        return Array.from({ length: count }, (_, i) => {
            const [number, event, tick, hasTick, epoch, fate] = view.subarray(i * words, i * words + 6);
            return { number, event, tick: hasTick ? tick : null, epoch, fate: fates[Number(fate)] };
        });
    }

    record() {
        const wasm = this.#wasm;
        wasm.audio_web_page_record();
        const view = rows(wasm, 2);
        const [voices, peakVoices, displaced, interruptedVoices, clippedFrames, frames,
            musicStreams, currentTrack, musicPosition, musicUnderrunFrames, ...counts] =
            Array.from(view.subarray(0, wasm.audio_web_row_words()), Number);
        const [epoch, pulling, queueHighWater, emitters, eligibleEmitters, voicedEmitters,
            outcomesLost, clamped, badValues, musicBlockHighWater] = view.subarray(wasm.audio_web_row_words());
        return {
            voices, peakVoices, displaced, interruptedVoices, clippedFrames, frames, musicStreams,
            currentTrack: currentTrack || null, musicPosition: currentTrack ? musicPosition : null,
            musicUnderrunFrames, epoch, pulling: Boolean(pulling), queueHighWater: Number(queueHighWater),
            emitters: Number(emitters), eligibleEmitters: Number(eligibleEmitters), voicedEmitters: Number(voicedEmitters),
            outcomesLost: Number(outcomesLost), clamped: Number(clamped), badValues: Number(badValues),
            musicBlockHighWater: Number(musicBlockHighWater),
            fates: Object.fromEntries(fates.map((fate, i) => [fate, counts[i]])),
        };
    }
}

class ChromeOutput {
    #wasm;
    #options;
    #context;
    #node;
    #state = 'starting';
    #epoch;
    #abort = new AbortController();
    #ready = new Map();
    #uploads = new Map();
    #releasing = new Set();
    #pending = new Map();
    #inFlight = new Map();
    #sequence = 0;
    #sentCommands = 0;
    #applied = 0;
    #piece;
    #pieceDue = false;
    #pressed = false;
    #wantRunning = false;
    #starting = null;
    #live = false;
    #stopWaiting = false;
    #control;
    #setupReady = false;
    #closePromise;
    #finish;
    #fault;
    #closed = false;
    #clock;
    #lastRecord;
    #continuity;
    #progressiveBase = new Map();
    #water = { commands: 0, pieces: 0, messages: 0 };

    constructor(options) {
        this.#options = options;
        this.#wasm = options.wasm;
        this.#epoch = options.epoch;
        this.#lastRecord = options.priorRecord;
        this.#continuity = options.continuity;
        for (const [key, asset] of options.assets.entries()) {
            if (asset.progressive) {
                asset.sentOrdinal = asset.consumedOrdinal;
                this.#progressiveBase.set(key, asset.consumedOrdinal);
            }
        }
    }

    get state() { return this.#state; }
    get epoch() { return this.#epoch; }
    get context() { return this.#context; }
    get clock() { return this.#clock; }
    get highWater() { return { ...this.#water }; }

    #transition(state) {
        if (state !== this.#state) this.#options.trace?.({ kind: 'state', start: this.#state, end: state, epoch: this.#epoch });
        this.#state = state;
    }

    get #hidden() { return this.#options.followVisibility && document.hidden; }

    #visibilityChanged() {
        const operation = this.#hidden ? this.suspend() : this.resume();
        operation.catch(error => this.fail(error));
    }

    async setup() {
        let activation;
        try {
            this.#context = new AudioContext({ sampleRate: 48000, latencyHint: 'interactive' });
            if (this.#context.sampleRate !== 48000) throw new AudioOutputError('48 kHz context unavailable');
            this.#context.destination.channelCount = 2;
            const signal = this.#abort.signal;
            const press = event => {
                if (!event.isTrusted || this.#pressed) return;
                this.#pressed = true;
                this.#options.trace?.({ kind: 'press', type: event.type, trusted: event.isTrusted });
                this.resume().catch(error => this.fail(error));
            };
            addEventListener('pointerdown', press, { signal });
            addEventListener('keydown', press, { signal });
            if (this.#options.followVisibility) {
                document.addEventListener('visibilitychange', () => this.#visibilityChanged(), { signal });
            }
            if (navigator.userActivation.hasBeenActive || this.#context.state === 'running') {
                this.#pressed = true;
                activation = this.#hidden ? this.suspend() : this.resume();
                // Setup joins this operation once the node is ready.
                void activation.catch(() => {});
            }
            await this.#context.audioWorklet.addModule(this.#options.worklet);
            const { moduleBytes, tapFrames, config } = this.#options;
            this.#node = new AudioWorkletNode(this.#context, 'thrum-sound-output', {
                numberOfInputs: 0, outputChannelCount: [2],
                processorOptions: { moduleBytes, tapFrames, config, priorRecord: this.#lastRecord },
            });
            await new Promise((resolve, reject) => {
                const timeout = setTimeout(() => reject(new AudioOutputError('worklet setup timed out')), 15000);
                const finish = error => {
                    clearTimeout(timeout);
                    if (error) reject(error);
                    else resolve();
                };
                this.#node.onprocessorerror = event => finish(new AudioOutputError('worklet setup rejected', event));
                this.#node.port.onmessage = ({ data }) => finish(data.type === 'ready'
                    ? null : new AudioOutputError('worklet setup rejected', data.message));
                this.#node.connect(this.#context.destination);
            });
            await activation;
            if (this.#closing) throw this.#fault ?? new AudioOutputError('output closed');
        } catch (cause) {
            if (cause instanceof AudioOutputError) throw cause;
            throw new AudioOutputError('worklet setup rejected', cause);
        }

        this.#node.onprocessorerror = event => this.fail(new AudioOutputError('worklet stopped', event));
        this.#node.port.onmessage = ({ data }) => {
            try {
                this.#reply(data);
            } catch (error) {
                this.fail(new AudioOutputError('page module stopped', error));
            }
        };
        this.#setupReady = true;
        const signal = this.#abort.signal;
        this.#context.addEventListener('statechange', () => {
            this.#options.trace?.({ kind: 'context', state: this.#context.state });
            if (this.#context.state === 'closed') this.close().catch(() => {});
            else if (this.#context.state !== 'running' && (this.#live || this.#starting)) {
                this.#wantRunning = false;
                this.#stop();
            }
        }, { signal });
        if (!this.#pressed) this.#transition('waiting for a press');
        this.#prepareStart();
        this.#pump(false);
    }

    async resume() {
        if (!this.#pressed || this.#closing || this.#hidden) return;
        this.#wantRunning = true;
        await this.#context.resume();
        if (this.#state === 'waiting for a press') this.#transition('starting');
        this.#prepareStart();
    }

    async suspend() {
        if (this.#closing || !this.#pressed) return;
        this.#wantRunning = false;
        this.#stop();
        // Context operations are ordered by Web Audio even when the owner rapidly toggles visibility.
        await this.#context.suspend();
    }

    #stop() {
        if (this.#live || this.#starting) {
            this.#epoch++;
            this.#options.setEpoch(this.#epoch);
            this.#wasm.audio_web_page_stop(this.#epoch);
            this.#live = false;
            this.#starting = null;
            this.#stopWaiting = true;
            this.#pump(false);
        }
        this.#transition('suspended');
    }

    get #closing() { return this.#closePromise !== undefined; }

    close() {
        if (!this.#closePromise) {
            const { promise, resolve, reject } = Promise.withResolvers();
            this.#closePromise = promise;
            this.#close().then(resolve, reject);
        }
        return this.#closePromise;
    }

    async #close() {
        this.#abort.abort();
        if (this.#live || this.#starting) {
            this.#epoch++;
            this.#options.setEpoch(this.#epoch);
        }
        this.#orderly(() => this.#wasm.audio_web_page_stop(this.#epoch));
        this.#live = false;
        this.#starting = null;
        this.#stopWaiting = false;
        this.#transition('suspended');
        let failure;
        if (this.#setupReady && !this.#fault && this.#context.state !== 'closed') {
            // Close is ordered on the same port as frame packets. Read the mix's terminal
            // outcomes before releasing the port, including starts since the last poll.
            try {
                await new Promise((resolve, reject) => {
                    const timer = setTimeout(() => reject(new AudioOutputError('worklet close timed out')), 5000);
                    this.#finish = {
                        resolve: () => { clearTimeout(timer); resolve(); },
                        reject: error => { clearTimeout(timer); reject(error); },
                    };
                    this.#postClose();
                });
            } catch (error) {
                failure = error;
            }
        }
        this.#closed = true;
        this.#finish = null;
        this.#orderly(() => {
            this.#wasm.audio_web_page_obligations(0);
            for (const { play } of this.#inFlight.values()) {
                rows(this.#wasm, 1).set(play);
                this.#wasm.audio_web_page_expire();
            }
        });
        this.#inFlight.clear();
        // Once the port is closed no further worklet outcomes can arrive.
        for (const pending of this.#pending.values()) pending.reject?.(new AudioOutputError('output closed'));
        this.#pending.clear();
        this.#control?.reject(new AudioOutputError('output closed'));
        this.#control = null;
        this.#node?.disconnect();
        this.#node?.port.close();
        this.#transition('without a device');
        try {
            if (this.#context && this.#context.state !== 'closed') await this.#context.close();
        } finally {
            this.#options.detach(this.#lastRecord, this.#continuity);
        }
        if (failure) throw failure;
    }

    /** Runs a closing step in the page's module. If it has stopped, the output still lets go of the page's sound. */
    #orderly(step) {
        try {
            step();
        } catch (error) {
            this.fail(error);
        }
    }

    /** Closes the output because of a fault, and says so. The first fault is the reason. */
    fail(error) {
        if (this.#fault || this.#closed) return;
        this.#options.trace?.({ kind: 'error', error: String(error), cause: String(error.cause) });
        report(error);
        this.#fault = error;
        this.#finish?.reject(error);
        this.close().catch(() => {});
    }

    #postClose() {
        const finish = this.#finish;
        if (finish && !finish.posted && this.#pending.size < this.#options.port.messages) {
            finish.posted = true;
            this.#post('close', { epoch: this.#epoch }, [], finish);
        }
    }

    beforeUpdate() { this.#prepareStart(); }
    afterUpdate() {
        this.#pieceDue = true;
        this.#pump(true);
    }

    #snapshot() {
        for (const key of this.#continuity?.tracks ?? []) {
            const asset = this.#options.assets.get(key);
            if (!this.#available(key) || this.#uploads.has(key) ||
                (asset?.progressive && asset.sentOrdinal < asset.nextOrdinal)) return { missing: key };
        }
        const count = this.#wasm.audio_web_page_snapshot();
        const words = this.#wasm.audio_web_row_words();
        const view = rows(this.#wasm, count);
        for (let offset = 0; offset < view.length; offset += words) {
            const row = view.subarray(offset, offset + words);
            this.#encodeSound(row, this.#continuity?.emitters);
            const key = dependency(row);
            const asset = key !== undefined ? this.#options.assets.get(key) : undefined;
            if (!this.#available(key) || (asset?.progressive && asset.sentOrdinal < asset.nextOrdinal)) {
                return { missing: key };
            }
        }
        return { count, data: view.slice() };
    }

    #encodeSound(row, emitters) {
        const column = soundColumn(row);
        if (column === undefined) return;
        // Page slot indices are reusable. A worklet key identifies one version for
        // as long as anything can still refer to its samples.
        const retained = emitters?.get(row[5]);
        row[column] = BigInt(retained ?? this.#options.soundKeys.get(Number(row[column])));
    }

    #prepareStart() {
        if (this.#closing || !this.#setupReady || this.#options.reference || this.#starting || this.#live || this.#stopWaiting || !this.#wantRunning ||
            this.#hidden || this.#context?.state !== 'running') return;
        const snapshot = this.#snapshot();
        if (snapshot.missing !== undefined) return;
        this.#wasm.audio_web_page_start(this.#epoch);
        this.#starting = snapshot;
        this.#transition('running');
    }

    #available(key) {
        return key === undefined || (this.#ready.has(key) && this.#ready.get(key) === this.#options.assets.get(key));
    }

    #post(type, body = {}, transfers = [], promise = {}) {
        const id = ++this.#sequence;
        const sentAt = Date.now();
        this.#pending.set(id, { type, sentAt, ...promise });
        const bytes = body.buffer?.byteLength ?? promise.bytes;
        this.#node.port.postMessage({ type, id, ...body }, transfers);
        this.#water.messages = Math.max(this.#water.messages, this.#pending.size);
        this.#options.trace?.({
            kind: 'post', id, type, commands: body.commands ?? 0, snapshot: body.snapshot ?? 0,
            key: body.key, bytes, sentAt,
            outstanding: this.#sentCommands - this.#applied, messages: this.#pending.size, pieces: Number(!!this.#piece),
        });
    }

    #frame() {
        const wasm = this.#wasm;
        const snapshot = this.#starting;
        const credit = this.#options.config.commands - this.#sentCommands + this.#applied;
        const words = wasm.audio_web_row_words();
        let count = 0;
        let batch;
        while (count < credit && wasm.audio_web_page_peek()) {
            const row = rows(wasm, 1);
            this.#encodeSound(row);
            if (!this.#available(dependency(row))) break;
            batch ??= new BigUint64Array((credit + (snapshot?.count ?? 0)) * words);
            batch.set(row, count++ * words);
            if (row[0] === 1n) this.#inFlight.set(row[12], { play: row.slice(), ordinal: this.#sentCommands + count });
            wasm.audio_web_page_pop();
        }
        const retire = this.pruneRetired(true);
        if (snapshot) {
            batch ??= new BigUint64Array(snapshot.data.length);
            batch.set(snapshot.data, count * words);
            this.#starting = null;
            this.#live = true;
        }
        const hasCommands = count || snapshot || retire.length;
        if (!hasCommands && [...this.#pending.values()].some(message => message.poll)) return false;
        const buffer = batch?.slice(0, (count + (snapshot?.count ?? 0)) * words).buffer;
        const continuity = snapshot && this.#continuity?.buffer;
        if (continuity) this.#continuity = undefined;
        this.#sentCommands += count;
        this.#wasm.audio_web_page_obligations(this.#sentCommands - this.#applied);
        this.#water.commands = Math.max(this.#water.commands, this.#sentCommands - this.#applied);
        const transfers = buffer ? [buffer] : [];
        if (continuity) transfers.push(continuity);
        this.#post('frame', { buffer, retire, commands: count, snapshot: snapshot?.count ?? 0, epoch: this.#epoch, continuity },
            transfers, { poll: !hasCommands });
        return true;
    }

    #nextCommandReady() {
        return this.#commandDependency().ready;
    }

    #commandDependency() {
        if (!this.#wasm.audio_web_page_peek()) return {};
        const row = rows(this.#wasm, 1);
        this.#encodeSound(row);
        const key = dependency(row);
        return { ready: this.#available(key), key };
    }

    pruneRetired(posting = false) {
        const retire = [];
        // A prepared snapshot is a copy of the page mailbox. Keep any of its
        // products until the frame carrying it is posted ahead of retirement.
        if (this.#starting && !posting) return retire;
        const { assets, retired, soundKeys } = this.#options;
        for (const key of retired) {
            if (this.#releasing.has(key) || this.#piece?.key === key) continue;
            const asset = assets.get(key);
            if (key < 0) {
                if (this.#wasm.audio_web_page_music_pinned(asset.slot, -key) || this.#uploads.has(key)) continue;
            } else if (soundKeys.get(asset.slot) === key &&
                this.#wasm.audio_web_page_sound_pinned(asset.slot)) continue;
            if (!this.#starting && (this.#continuity?.sounds.has(key) || this.#continuity?.tracks.has(key))) continue;
            const ready = this.#ready.has(key);
            const partial = this.#uploads.has(key);
            if (!posting && (ready || partial)) continue;
            if (ready || partial) {
                retire.push(key);
                this.#ready.delete(key);
                this.#uploads.delete(key);
            }
            if (ready) this.#releasing.add(key);
            else {
                assets.delete(key);
                retired.delete(key);
            }
        }
        return retire;
    }

    #sendPiece() {
        if (this.#piece) return;
        const blocked = this.#live ? this.#commandDependency().key : undefined;
        const needed = this.#live || this.#starting ? blocked : this.#snapshot().missing;
        const key = needed === undefined ? this.#backgroundPiece() : needed;
        if (key === undefined) return;
        const asset = this.#options.assets.get(key);
        if (asset.progressive) {
            this.#pieceDue = false;
            if (!this.#ready.has(key)) {
                this.#progressiveBase.set(key, asset.consumedOrdinal);
                asset.sentOrdinal = asset.consumedOrdinal;
                const buffer = asset.bytes.slice(0, asset.header).buffer;
                this.#piece = { key, asset, progressiveHeader: true };
                this.#water.pieces = 1;
                this.#post('progressiveHeader', { key, buffer, blockCapacity: asset.blockCapacity }, [buffer], { bytes: buffer.byteLength });
            } else if (asset.sentOrdinal < asset.nextOrdinal) {
                const block = asset.retainedBlocks.find(entry => entry.ordinal === asset.sentOrdinal);
                if (!block) return;
                const buffer = block.bytes.slice().buffer;
                this.#piece = { key, asset, progressiveBlock: true, ordinal: block.ordinal };
                this.#water.pieces = 1;
                this.#post('musicBlock', { key, startFrame: block.startFrame, buffer }, [buffer], { bytes: buffer.byteLength });
            }
            return;
        }
        const progress = this.#uploads.get(key);
        const offset = progress?.offset ?? 0;
        this.#pieceDue = false;
        const { bytes } = asset;
        // The first piece must carry the complete named header, even with a small diagnostic piece size.
        const width = Math.max(this.#options.port.pieceBytes, offset === 0 ? asset.header ?? 0 : 0);
        const end = Math.min(offset + width, bytes.length);
        const buffer = bytes.slice(offset, end).buffer;
        const first = offset === 0;
        const last = end === bytes.length;
        this.#piece = { key, asset, end, first, last };
        this.#water.pieces = 1;
        this.#post('piece', { key, buffer, total: bytes.length, first, last }, [buffer], { bytes: end - offset });
    }

    #backgroundPiece() {
        const { assets, retired } = this.#options;
        for (const key of this.#uploads.keys()) {
            if (!retired.has(key)) return key;
        }
        for (const key of assets.keys()) {
            if (!retired.has(key) && !this.#available(key)) return key;
        }
        for (const [key, asset] of assets.entries()) {
            if (!retired.has(key) && asset.progressive && this.#ready.has(key) && asset.sentOrdinal < asset.nextOrdinal) return key;
        }
        for (const key of this.#uploads.keys()) {
            if (key < 0) return key; // An outgoing recording can still need its tail.
        }
    }

    #pump(frame) {
        if (this.#closed || !this.#setupReady) return;
        if (this.#closing) {
            this.#postClose();
            return;
        }
        const bound = this.#options.port.messages;
        if (this.#stopWaiting && this.#pending.size < bound) {
            this.#post('stop', { epoch: this.#epoch });
            this.#stopWaiting = false;
        }
        if (this.#pending.size >= bound - 1) return; // Reserve one place for a stop.
        if (frame && (this.#live || this.#starting)) this.#frame();
        if (!this.#live && !this.#starting) {
            const retire = this.pruneRetired(true);
            if (retire.length) this.#post('frame', { retire, commands: 0, snapshot: 0, epoch: this.#epoch });
        }
        if (this.#pending.size >= bound - 1) return;
        if (this.#control) {
            const { type, body, transfers, ...promise } = this.#control;
            this.#control = null;
            this.#post(type, body, transfers, promise);
        }
        if (this.#pending.size >= bound - 1) return;
        // Once live, only a frame can send data. Ready commands always go ahead of it.
        if ((!this.#live && !this.#starting) ||
            (this.#pieceDue && !this.#nextCommandReady())) this.#sendPiece();
    }

    #reply(data) {
        if (this.#closed) return;
        if (data.type === 'failed') {
            this.fail(new AudioOutputError('worklet operation rejected', data.message));
            return;
        }
        const pending = this.#pending.get(data.id);
        if (!pending) return;
        this.#pending.delete(data.id);
        this.#applied = data.applied;
        this.#wasm.audio_web_page_obligations(this.#sentCommands - this.#applied);
        const reply = new BigUint64Array(data.buffer);
        const words = this.#wasm.audio_web_row_words();
        for (let i = 1; i <= data.count; i++) this.#inFlight.delete(reply[i * words]);
        for (const [number, entry] of this.#inFlight) {
            if (entry.ordinal > this.#applied) break;
            this.#inFlight.delete(number);
        }
        const outcomeLossIndex = words - 1;
        reply[outcomeLossIndex] += this.#options.priorRecord?.[outcomeLossIndex] ?? 0n;
        this.#lastRecord = reply.slice(0, words);
        rows(this.#wasm, 1 + data.count).set(reply);
        this.#wasm.audio_web_page_receive(data.count);
        this.#clock = { frames: data.rendered, contextFrame: data.currentFrame, epoch: data.epoch };
        if (pending.type === 'piece') {
            const { key, asset, first, last, end } = this.#piece;
            if ((key < 0 && first) || last) this.#ready.set(key, asset);
            this.#uploads.delete(key);
            if (!last) this.#uploads.set(key, { asset, offset: end });
            this.#piece = null;
        } else if (pending.type === 'progressiveHeader') {
            const { key, asset } = this.#piece;
            this.#ready.set(key, asset);
            this.#piece = null;
        } else if (pending.type === 'musicBlock') {
            const { asset, ordinal } = this.#piece;
            asset.sentOrdinal = Math.max(asset.sentOrdinal, ordinal + 1);
            this.#piece = null;
        }
        if (data.progressiveConsumed) {
            for (let i = 0; i < data.progressiveConsumed.length; i += 2) {
                const key = -data.progressiveConsumed[i];
                const workletConsumed = data.progressiveConsumed[i + 1];
                const track = this.#options.progressiveTracks.get(key);
                const asset = this.#options.assets.get(key);
                if (track !== undefined && asset?.progressive) {
                    const totalConsumed = (this.#progressiveBase.get(key) ?? 0) + workletConsumed;
                    if (totalConsumed > asset.consumedOrdinal) {
                        asset.consumedOrdinal = totalConsumed;
                        asset.retainedBlocks = asset.retainedBlocks.filter(entry => entry.ordinal >= totalConsumed);
                        this.#wasm.audio_web_page_progressive_advance(track, totalConsumed);
                    }
                }
            }
        }
        if (data.checkpoint) {
            const state = new BigUint64Array(data.checkpoint);
            const tracks = [state[4], state[words], state[2 * words], state[3 * words]]
                .filter(id => id !== 0n).map(id => -Number(id));
            const emitters = new Map();
            for (let offset = 4 * words; offset < state.length; offset += words) {
                emitters.set(state[offset], Number(state[offset + 2]));
            }
            this.#continuity = {
                buffer: data.checkpoint, tracks: new Set(tracks), emitters, sounds: new Set(emitters.values()),
            };
        }
        for (const released of data.released ?? []) {
            const key = released >> 32n ? -Number(released & 0xffffffffn) : Number(released);
            this.#releasing.delete(key);
            this.#options.assets.delete(key);
            this.#options.retired.delete(key);
        }
        this.#options.trace?.({
            kind: 'reply', id: data.id, type: pending.type, sentAt: pending.sentAt, at: Date.now(),
            workletMs: data.messageMs, previousTiming: data.previousTiming, applied: data.applied, copied: data.pieces,
            outstanding: this.#sentCommands - this.#applied, messages: this.#pending.size,
            pieces: Number(!!this.#piece), frames: data.rendered, contextFrame: data.currentFrame,
        });
        pending.resolve?.(data);
        this.#prepareStart();
        this.#pump(false);
    }

    #request(type, body = {}, transfers = []) {
        if (this.#closing) return Promise.reject(new AudioOutputError('output closed'));
        if (this.#control) return Promise.reject(new AudioOutputError('a diagnostic is already waiting'));
        return new Promise((resolve, reject) => {
            this.#control = { type, body, transfers, resolve, reject };
            this.#pump(false);
        });
    }

    async tap() {
        if (!this.#options.tapFrames) throw new AudioOutputError('tap requires a silenced output');
        const { captured, rendered, currentFrame, epoch, observed } = await this.#request('capture');
        return { ...captured, rendered, currentFrame, epoch, observed };
    }

    async observePlay(number) {
        if (!this.#options.tapFrames) throw new AudioOutputError('play observation requires a silenced output');
        await this.#request('observe', { number });
    }

    async prepareReference(products) {
        if (!this.#options.reference) throw new AudioOutputError('reference output was not selected');
        const copies = products.map(bytes => new Uint8Array(bytes).slice().buffer);
        await this.#request('reference', { products: copies }, copies);
    }
}
