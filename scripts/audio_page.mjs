// Runs the page's sound handle and its worklet in Node, with a stand-in AudioContext and the real mix
// module, and traps the module: whichever call meets the trap, the output closes and says so once.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { MessageChannel } from 'node:worker_threads';

const [, , path, fixtures] = process.argv;
const module = await readFile(path);
const effect = await readFile(join(fixtures, 'effect.sound'));

// The page's own instance, so that a case can trap it from outside the handle.
let page;
const instantiate = WebAssembly.instantiate;
WebAssembly.instantiate = async compiled => {
    const instance = await instantiate(compiled);
    page = instance.exports;
    return instance;
};

let Processor, workletPort, node;
Object.assign(globalThis, {
    sampleRate: 48000,
    currentFrame: 0,
    addEventListener() {},
    document: Object.assign(new EventTarget(), { hidden: false }),
    registerProcessor: (_, processor) => { Processor = processor; },
    AudioWorkletProcessor: class { port = workletPort; },
    AudioContext: class extends EventTarget {
        sampleRate = 48000;
        state = 'running';
        destination = {};
        audioWorklet = { addModule: url => import(url) };
        async resume() { this.state = 'running'; }
        async suspend() { this.state = 'suspended'; }
        async close() { this.state = 'closed'; }
    },
    AudioWorkletNode: class {
        constructor(context, _, { processorOptions }) {
            const { port1, port2 } = new MessageChannel();
            this.port = port1;
            workletPort = port2;
            this.context = context;
            this.processor = new Processor({ processorOptions });
            node = this;
        }
        connect() { this.connected = true; }
        disconnect() { this.connected = false; }
        /** The loudest sample the device gets in the next quanta. */
        peak(quanta = 40) {
            let peak = 0;
            for (let i = 0; i < quanta && this.connected && this.context.state === 'running'; i++) {
                const output = [new Float32Array(128), new Float32Array(128)];
                this.processor.process([], [output]);
                globalThis.currentFrame += 128;
                peak = Math.max(peak, ...output[0].map(Math.abs));
            }
            return peak;
        }
    },
});
Object.defineProperty(globalThis, 'navigator', { value: { userActivation: { hasBeenActive: true } } });

const said = [];
console.error = line => said.push(line);

const { AudioHandle } = await import('../crates/thrum-audio/web/audio.mjs');

async function until(what, done) {
    const since = Date.now();
    while (!done()) {
        assert(Date.now() - since < 5000, `${what} did not happen`);
        await new Promise(resolve => setTimeout(resolve, 2));
    }
}

/** A handle with a loop that is heard, or one that has no output yet. */
async function sounding({ open = true } = {}) {
    said.length = 0;
    const handle = await AudioHandle.create(module, { emitters: 48, echo: true });
    const sound = handle.addSound(effect);
    const loop = handle.startEmitter(sound, { volume: 0.5 });
    if (open) {
        await handle.open();
        await until('the loop', () => { handle.update(); return node.peak() > 0.01; });
    }
    return { handle, sound, loop };
}

/** Leaves the page's module as a trap in the middle of a call does. */
function trap() {
    assert.throws(() => page.audio_web_page_sound(99999999, 0n), WebAssembly.RuntimeError);
}

async function closed(handle, line) {
    const { context } = node;
    await until('the close', () => handle.state === 'without a device' && context.state === 'closed');
    assert.equal(node.connected, false);
    assert.equal(node.peak(), 0);
    assert.equal(said.length, 1, said.join('\n'));
    assert.match(said[0], line);
}

const calls = {
    update: ({ handle }) => handle.update(),
    play: ({ handle, sound }) => handle.play(sound, { event: 1n }),
    setEmitter: ({ handle, loop }) => handle.setEmitter(loop, { volume: 0.2 }),
    outcomes: ({ handle }) => handle.outcomes(),
};
for (const [name, call] of Object.entries(calls)) {
    const sound = await sounding();
    // Every message is answered, so nothing but the call itself can meet the trap.
    await new Promise(resolve => setTimeout(resolve, 30));
    trap();
    assert.equal(sound.handle.state, 'running');
    assert.throws(() => call(sound), WebAssembly.RuntimeError, name);
    for (let picture = 0; picture < 5; picture++) assert.throws(() => sound.handle.update());
    await closed(sound.handle, /page module stopped/);
    await assert.rejects(sound.handle.open(), /page module stopped/);
    assert.equal(said.length, 1);
}

{
    const { handle } = await sounding();
    handle.update();
    trap();
    await closed(handle, /page module stopped/); // By the reply that was on its way.
}

{
    const { handle } = await sounding({ open: false });
    trap();
    assert.throws(() => handle.update());
    assert.throws(() => handle.update());
    assert.equal(said.length, 1);
    await assert.rejects(handle.open(), /page module stopped/);
}

{
    // The worklet's own fault leaves the page's module sound, so another output can open.
    const { handle } = await sounding();
    node.processor.receive({ type: 'no such message', id: 0 });
    await closed(handle, /worklet operation rejected/);
    await handle.open();
    await until('the loop again', () => { handle.update(); return node.peak() > 0.01; });
}

console.log('a trap in the page module closes the output and is said once');
process.exit(0);
