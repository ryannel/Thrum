# Sound in a Thrum game

Make one `thrum-audio` connection for the game. The game keeps its handle and updates it once per frame. The
sound output owns the pulling side. It runs at 48 kHz with two float channels. A buffer mix is also available for
headless runs and tests.

## Start with the listening room

Run from the repository root on macOS.

```sh
cargo run --locked --release -p thrum-audio --example listening-room
```

Enter `knock` or `chime` for a one-shot. Enter `left`, `center`, and `right` to move a looping
emitter through the listener. `park` stops the emitter. Enter `disco` and `swamp` to cross-fade between
the two tracks in half a second, `silence` to fade the music out, and `quit` to close. The example uses the
Mac's default sound output. For a silenced run with a tap, add
`-- --silenced --script --tap tmp/listening-room.f32le` after creating `tmp`.

On Chrome, build the mixer and serve the checkout over loopback.

```sh
python3 scripts/audio.py module
python3 -m http.server 8000 --bind 127.0.0.1
```

Open [the listening room](http://127.0.0.1:8000/crates/thrum-audio/examples/listening-room/) in Chrome. Press
any key or click the page once to enable the sound output. **Cross the room** moves the emitter continuously
from left to right. The individual positions, one-shots and tracks have their own buttons. Append
`?silenced=1` to run a silenced room with its tap available to diagnostics.

## Cook and register sounds

Give `thrum-cook` PCM WAV or Ogg Vorbis sources. The cooker registers an ordinary source as a sound and a
source beside `<stem>.music.json` as a music track. Set `"loop_seconds"` to the track's loop start in
seconds, or use `{}` for a track that plays through once. Load cooked product bytes from the asset store.

| Work | Rust handle | Chrome handle |
|---|---|---|
| Register a cooked sound or track | `add_cooked_sound`, `add_music` | `addSound`, `addMusic` |
| Request a one-shot and match its outcome by number | `play`, `read_outcomes` | `play`, `outcomes` |
| Create, move, hold or end a continuous sound | `start_emitter`, `set_emitter`, `hold_emitter`, `end_emitter` | `startEmitter`, `setEmitter`, `holdEmitter`, `endEmitter` |
| Set player-relative position, gain and music | `set_listener`, `set_volumes`, `say_music` | `setListener`, `setVolumes`, `sayMusic` |
| Publish a frame of changes and read the device record | `update`, `record` | `update`, `record` |

A one-shot can carry an event identity and simulation tick. Each call returns an independent play number.
Its outcome arrives later and carries the number together with the event identity, tick, output epoch and
fate. While the output is waiting or suspended, a one-shot ends with `nothing pulling`. The handle retains
emitter and music requests. Calls stay synchronous while the output works through a bounded queue. A
`queue full` outcome means a one-shot was dropped. The handle retries deferred changes to continuous state.

## Connect the platform output

On Mac and iOS, create the Rust pair with `Handle::new(Config::default())`. Give the mix to
`AppleOutput::new(mix, OutputMode::Audible)`, then call `open` and `service` from the output owner.
Forward app suspend and resume to the owner. Retry a failed opening on that same owner.

On Chrome, the module command builds `target/wasm32-unknown-unknown/release/thrum_audio.wasm`. It
requires Python 3, Node, and the stable Rust toolchain with `wasm32-unknown-unknown` installed. The command
checks the empty import list and retained reference digest, and prints the artifact's path and SHA-256.
Copy the module beside the game's files and serve the three modules in
[`crates/thrum-audio/web/`](../crates/thrum-audio/web/). Keep them together so their relative imports resolve.

```js
import { AudioHandle } from './audio/audio.mjs';

const moduleBytes = await (await fetch('./thrum_audio.wasm')).arrayBuffer();
const handle = await AudioHandle.create(moduleBytes);
const sound = handle.addSound(await (await fetch('./click.sound')).arrayBuffer());
const output = await handle.open({ followVisibility: true });
```

Call `handle.play(sound, { event: 1n })` when the game wants the cue, and `handle.update()` during every
game frame. Serve from a secure context such as HTTPS or loopback. The worklet owns its own instance of the
import-free module and accepts ordinary pages without cross-origin isolation. The adapter installs the
first trusted key or pointer handler before loading the worklet. With `followVisibility: true`, it also
follows the document's visibility from the start of setup. A hidden tab stays suspended even if setup
finishes there. A holder with its own lifecycle can call `output.suspend()` and `output.resume()`.
An already activated page can reopen
on the same handle without another press. On a rejected opening, `handle.open` rejects with an `AudioOutputError`
and can be retried on the same handle. For diagnostics, select
`handle.open({ mode: 'silenced', tapFrames: 48000 })` and read the fixed tap with `await output.tap()`
after the run. Await `output.close()` to collect the final outcomes and release the context. An
orderly reopen preserves counters and resumes the continuing sources from their stopped positions.

`AudioHandle.create(moduleBytes, config)` accepts the mix settings `oneShots`, `emitters`,
`commands`, `outcomes`, `sounds`, `rampFrames`, `glideStep`, `knee` and `emitterMargin`.
Omitted values use the default mix configuration. The browser uses the same settings for both
its game-side handle and the worklet.

The [crate README](../crates/thrum-audio/README.md) covers the device-free mix, full product API and
frame-addressed reference exports. The [provenance record](provenance/AUDIO.md#listening-room) names the
listening-room sources.
