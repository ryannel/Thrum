import { AudioHandle } from '../../web/audio.mjs';

const state = document.querySelector('#state');
const silenced = new URL(location.href).searchParams.get('silenced') === '1';
const paths = ['knock.sound', 'chime.sound', 'motor.sound', 'disco.music', 'swamp.music', 'layers.music'];

async function load(path) {
    const response = await fetch(path);
    if (!response.ok) throw new Error(`Cannot load ${path}`);
    return await response.arrayBuffer();
}

async function startRoom() {
    const [bytes, knock, chime, motor, disco, swamp, layered] = await Promise.all([
        load('../../../../target/wasm32-unknown-unknown/release/thrum_audio.wasm'),
        ...paths.map(path => load('assets/' + path)),
    ]);
    const handle = await AudioHandle.create(bytes);
    const shots = { knock: handle.addSound(knock), chime: handle.addSound(chime) };
    const loop = handle.addSound(motor);
    const tracks = { disco: handle.addMusic(disco), swamp: handle.addMusic(swamp) };
    const layers = handle.addMusic(layered);
    let answer = false;
    const output = await handle.open({
        followVisibility: true,
        ...(silenced ? { mode: 'silenced', tapFrames: 288000 } : {}),
    });
    let event = 0n;
    let emitter;
    let crossing;
    let previousState;
    const controls = silenced ? [] : null;
    const outcomes = silenced ? [] : null;
    const remember = (action, number) => {
        if (controls) controls.push({ action, number, frame: handle.record().frames });
    };
    const placeEmitter = x => {
        const voice = { place: { position: [x, 0, 0], radius: 4 } };
        if (emitter) handle.setEmitter(emitter, voice);
        else emitter = handle.startEmitter(loop, voice);
    };
    const action = name => {
        let number;
        if (name in shots) number = handle.play(shots[name], { event: ++event });
        else if (name in tracks) handle.sayMusic(tracks[name], 0.5);
        else if (name === 'layers' || name === 'answer') {
            answer = name === 'answer' && !answer;
            handle.sayMusic(layers, 0.5, [1, Number(answer)]);
            document.querySelector('#answer').setAttribute('aria-pressed', String(answer));
        }
        else if (name === 'silence') handle.sayMusic(null, 0.5);
        else if (name === 'cross') crossing = performance.now();
        else {
            crossing = undefined;
            if (name === 'park') {
                if (emitter) handle.endEmitter(emitter);
                emitter = undefined;
            } else placeEmitter({ left: -1.25, center: 0, right: 1.25 }[name]);
        }
        remember(name, number);
    };
    for (const button of document.querySelectorAll('button')) button.onclick = () => action(button.id);
    addEventListener('keydown', event => {
        if (event.key.toLowerCase() === 'l' && !event.repeat && output.state === 'running') action('answer');
    });
    const frame = now => {
        if (crossing !== undefined) {
            const progress = Math.min(Math.max((now - crossing) / 900, 0), 1);
            placeEmitter((progress * 2 - 1) * 1.25);
            if (progress === 1) crossing = undefined;
        }
        handle.update();
        if (outcomes) outcomes.push(...handle.outcomes());
        if (output.state !== previousState) {
            previousState = output.state;
            state.textContent = previousState === 'waiting for a press'
                ? 'Press a key or click to start sound.'
                : previousState === 'running' ? (silenced ? 'Running with the output tap' : 'Sound ready')
                    : previousState;
            for (const group of document.querySelectorAll('fieldset')) group.disabled = previousState !== 'running';
        }
        requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
    if (silenced) window.thrumListeningRoom = { handle, output, controls, outcomes };
}

startRoom().catch(error => { state.textContent = error.message; });
