import { initMix, maxPieceBytes, rowBuffer, rows, wireFloat } from './port.mjs';

class ThrumSoundOutput extends AudioWorkletProcessor {
    constructor({ processorOptions: options }) {
        super();
        this.live = false;
        this.started = false;
        this.received = 0;
        this.pieces = 0;
        this.rendered = 0;
        this.tapped = 0;
        this.quanta = 0;
        this.epoch = 0n;
        this.reference = false;
        this.observed = null;
        this.previousTiming = null;

        try {
            const module = new WebAssembly.Module(options.moduleBytes);
            this.wasm = new WebAssembly.Instance(module).exports;
            if (!initMix(this.wasm, true, options.config)) {
                throw new Error('invalid mix configuration');
            }
            if (options.priorRecord) {
                rows(this.wasm, 1).set(options.priorRecord);
                this.wasm.audio_web_worklet_seed_record();
            }
            this.tap = options.tapFrames ? new Float32Array(options.tapFrames * 2) : null;
            this.timeline = this.tap ? new Float64Array(options.tapFrames * 5) : null;
            this.refreshViews();
            this.port.onmessage = ({ data }) => this.receive(data);
            this.port.postMessage({ type: 'ready' });
        } catch (error) {
            this.port.postMessage({ type: 'failed', message: String(error) });
        }
    }

    refreshViews() {
        const wasm = this.wasm;
        this.memory = wasm.memory.buffer;
        this.bytes = new Uint8Array(this.memory, wasm.audio_web_bytes(), maxPieceBytes);
        this.samples = new Float32Array(this.memory, wasm.audio_web_samples(), 8192);
        this.referenceSamples = new Float32Array(this.memory, wasm.audio_output_samples(), 8192);
    }

    receive(message) {
        const started = this.tap ? Date.now() : 0;
        const wasm = this.wasm;
        const { type, id } = message;
        let captured, checkpoint;
        try {
            switch (type) {
                case 'frame': {
                    const { commands, snapshot, epoch, buffer, retire, continuity } = message;
                    if (continuity) {
                        const words = new BigUint64Array(continuity);
                        const count = words.length / wasm.audio_web_row_words();
                        rows(wasm, count).set(words);
                        wasm.audio_web_worklet_restore(count);
                    }
                    if (buffer) rows(wasm, commands + snapshot).set(new BigUint64Array(buffer));
                    wasm.audio_web_worklet_frame(commands, snapshot, epoch);
                    this.received += commands;
                    if (snapshot) {
                        this.live = true;
                        this.started = true;
                        this.epoch = epoch;
                    }
                    for (const key of retire) wasm.audio_web_worklet_release(Math.abs(key), key < 0);
                    break;
                }
                case 'piece': {
                    const { key, buffer, total, first, last } = message;
                    this.bytes.set(new Uint8Array(buffer));
                    const ok = key < 0
                        ? wasm.audio_web_worklet_music(-key, buffer.byteLength, first)
                        : wasm.audio_web_worklet_sound(key, buffer.byteLength, total, first, last);
                    if (!ok) throw new Error('worklet rejected an audio product piece');
                    this.pieces++;
                    break;
                }
                case 'progressiveHeader': {
                    const { key, buffer, blockCapacity } = message;
                    this.bytes.set(new Uint8Array(buffer));
                    if (!wasm.audio_web_worklet_open_progressive_music(-key, buffer.byteLength, blockCapacity)) {
                        throw new Error('worklet rejected a progressive music header');
                    }
                    this.pieces++;
                    break;
                }
                case 'musicBlock': {
                    const { key, startFrame, buffer } = message;
                    this.bytes.set(new Uint8Array(buffer));
                    if (!wasm.audio_web_worklet_feed_music_block(-key, startFrame, buffer.byteLength)) {
                        throw new Error('worklet rejected a progressive music block');
                    }
                    this.pieces++;
                    break;
                }
                case 'close':
                case 'stop':
                    if (this.started) wasm.audio_web_worklet_stop(message.epoch);
                    this.live = false;
                    this.epoch = message.epoch;
                    if (type === 'close' && this.started) {
                        const count = wasm.audio_web_worklet_checkpoint();
                        checkpoint = rowBuffer(wasm, count);
                    }
                    break;
                case 'observe':
                    if (!this.tap) throw new Error('play observation requires a silenced output');
                    wasm.audio_web_worklet_observe(message.number);
                    this.observed = message.number;
                    break;
                case 'capture':
                    if (!this.tap) throw new Error('an output tap requires a silenced output');
                    captured = {
                        samples: this.tap.slice(0, this.tapped * 2),
                        timeline: this.timeline.slice(0, this.quanta * 5),
                    };
                    break;
                case 'reference': {
                    if (!this.tap || this.live) throw new Error('reference requires a fresh silenced output');
                    const products = message.products.map(buffer => new Uint8Array(buffer));
                    if (!wasm.audio_product_lengths(...products.map(product => product.length))) {
                        throw new Error('reference products exceed their reserved buffer');
                    }
                    let pointer = wasm.audio_product_buffer();
                    for (const product of products) {
                        new Uint8Array(wasm.memory.buffer, pointer, product.length).set(product);
                        pointer += product.length;
                    }
                    wasm.audio_reference_prepare();
                    this.reference = true;
                    break;
                }
                default:
                    throw new Error('unknown audio message');
            }
            if (wasm.memory.buffer !== this.memory) this.refreshViews();

            let observed;
            if (this.observed !== null && wasm.audio_web_worklet_observed()) {
                const [frame, pitch, limit] = rows(wasm, 1);
                observed = { number: this.observed, frame: Number(frame), pitch: wireFloat(pitch), limit: Number(limit) };
            }
            const count = wasm.audio_web_worklet_reply();
            const buffer = rowBuffer(wasm, 1 + count);
            const transfers = [buffer];
            const releasedCount = wasm.audio_web_worklet_released();
            const released = releasedCount
                ? new BigUint64Array(wasm.memory.buffer, wasm.audio_web_rows(), releasedCount).slice()
                : undefined;
            if (released) transfers.push(released.buffer);
            const progressiveCount = wasm.audio_web_worklet_progressive_consumed();
            const progressiveConsumed = progressiveCount
                ? Array.from(new BigUint64Array(wasm.memory.buffer, wasm.audio_web_rows(), progressiveCount * 2), Number)
                : undefined;
            if (captured) transfers.push(captured.samples.buffer, captured.timeline.buffer);
            if (checkpoint) transfers.push(checkpoint);
            const messageMs = this.tap ? Date.now() - started : undefined;
            this.port.postMessage({
                type: 'reply', id, buffer, count, observed, captured, checkpoint, released, progressiveConsumed, messageMs,
                previousTiming: this.previousTiming,
                applied: this.received - wasm.audio_web_worklet_pending(), pieces: this.pieces,
                rendered: this.rendered, currentFrame, epoch: this.epoch,
            }, transfers);
            if (this.tap) this.previousTiming = { id, milliseconds: Date.now() - started };
        } catch (error) {
            this.port.postMessage({ type: 'failed', message: String(error) });
        }
    }

    process(_inputs, outputs) {
        const output = outputs[0];
        if (!output || !this.wasm || (!this.live && !this.reference)) return true;
        const left = output[0];
        const right = output[1];
        const frames = left.length;
        const wasm = this.wasm;
        const count = this.reference ? wasm.audio_reference_pull(frames) : wasm.audio_web_pull(frames);
        const samples = this.reference ? this.referenceSamples : this.samples;
        for (let i = 0; i < count; i++) {
            left[i] = samples[i * 2];
            right[i] = samples[i * 2 + 1];
        }
        if (this.tap) {
            const end = Math.min(count, this.tap.length / 2 - this.tapped);
            if (end > 0) {
                const at = this.quanta * 5;
                this.timeline[at] = currentFrame;
                this.timeline[at + 1] = this.rendered;
                this.timeline[at + 2] = count;
                for (let i = 0; i < end; i++) {
                    this.tap[(this.tapped + i) * 2] = left[i];
                    this.tap[(this.tapped + i) * 2 + 1] = right[i];
                }
                this.timeline[at + 3] = Date.now();
                this.timeline[at + 4] = Number(this.epoch);
                this.tapped += end;
                this.quanta++;
            }
            left.fill(0);
            right.fill(0);
        }
        this.rendered += count;
        return true;
    }
}

registerProcessor('thrum-sound-output', ThrumSoundOutput);
