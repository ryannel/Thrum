# Sound in a Thrum game

Making your own game? Start with [Make a game with Thrum](sdk/README.md).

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
the two tracks in half a second. Enter `layers` to start the two-layer track and `L` to bring its
answer layer in or out in step. Enter `silence` to fade the music out, and `quit` to close. The example uses the
Mac's default sound output. For a silenced run with a tap, add
`-- --silenced --script --tap tmp/listening-room.f32le` after creating `tmp`.

### Walk through the doorway on Mac

Enter these commands one at a time. Leave the motor running and listen for a click at each change.
Start with `outside` beside the motor, then `open` to cross the doorway. Stay there and alternate
`shut` (quieter and duller) with `side` (a short route round the wall) and `long` (the far opening).
Try `unload` to hear distance alone after the last reflection, then `shut` to restore the wall.
The terminal reports each path and its length in metres when known. Use `park` to stop the loop.

For a game, opt in with `Config.rooms = Some(RoomConfig::default())`. After changing the listener,
source or scene, call `Handle::update_room` for each placed emitter before `update`. Implement
`RoomScene` over one committed revision. Return `None` for incomplete coverage, missing candidates
or a failed ray. An empty complete list means there are no side openings. Unknown uses distance
alone with no new reflections. The default allows eight openings, 343 metres per second and
1,024 frames of extra delay. An opening passes 65% with a 20% previous-sample weight, a wall
22% with a 46% previous-sample weight. The default send is half. Reflections return at 10, 22,
36 and 52 ms with gains of 1/4, 1/8, 1/16 and 1/32. A change fades over `ramp_frames`.
On Chrome pass a `rooms` object with optional `delayFrames`, `speed` and `send` to `AudioHandle.create`.
Forward the game-side result with `setRoomPath(emitter, kind, length)` before updating. Kinds
are `direct`, `opening`, `occluded` and `unknown`. Length is the full route in placement units.

### Follow a moving pass in stereo or on headphones

In the Mac listening room, enter `stereo` or `headphones` to choose the output mode, then enter
`front` or `rear` to sweep the motor left to right past the listener in front (`z = -2`) or behind
(`z = +2`) with radial Doppler enabled. Enter `turn` to turn the listener 180° (swapping left with
right and front with rear) and `park` to stop the loop.

For a game, opt in with `Config.spatial = Some(SpatialConfig::default())`. Declare headphone support
at setup via `SpatialConfig.headphones` (`HeadphoneSupport::Available` or
`HeadphoneSupport::Unavailable`); requesting `SpatialMode::Headphones` when unavailable falls back
to ordinary stereo and reports the reason through `Handle::headphone_fallback`. Supply the selected
listener's forward vector with `Handle::set_listener_oriented`, `Handle::select_listener`, or
`Handle::update_listener_view` (a second view makes no update). Mark discontinuities with
`Handle::teleport_emitter` or `Handle::teleport_listener`, and call `Handle::update_with_dt` once
per game update to apply radial Doppler. On headphones each placed emitter uses a four-tap short-HRTF
per ear (up to 24 frames of interaural delay, head-shadow low-pass on the far ear, and a front/rear
outer-ear notch at 8 kHz in front, 6 kHz at centre and 4.8 kHz behind) with 32 frames of history per
emitter slot and linear cross-fades over `ramp_frames`. On Chrome pass a `spatial` object (`mode`,
`headphones`, `soundSpeed`) to `AudioHandle.create` and use `setListenerOriented`, `selectListener`,
`teleportEmitter`, `setSpatialMode`, and `updateWithDt`.

### Crowded speech, virtual loops and progressive music

In the Mac listening room, enter `stream` to open the layered track progressively with a bounded
two-block queue and start streaming before the rest of the track arrives. Enter `crowd` to fire a
burst of louder default-priority effects alongside a quieter speech line so you can hear speech
survive the crowd and duck the music. Enter `distant` to move the looping motor outside its audible
radius (turning it virtual) and enter `distant` again to bring it back in range at its elapsed
phase. Enter `park` or `silence` to stop.

For a game, opt in with `Config.crowd = Some(CrowdConfig::default())`. Ordinary effects and emitters
default to `default_priority` (`0`) while `Handle::play_speech` defaults to `speech_priority` (`10`);
use `Handle::play_with_priority`, `Handle::play_speech_with_priority`,
`Handle::start_emitter_with_priority` and `Handle::set_emitter_priority` for explicit tiers. Under
a full one-shot share, higher priority (or equal priority with strictly greater loudness) displaces
the lowest-ranked active one-shot without breaking the separate one-shot and emitter caps or
per-sound limits. Outranked or out-of-range emitters stay virtual with zero per-frame work in the
pull and return at their accumulated unheld loop phase. For progressive layered music without
reserving the whole track, open a cooked header with `Handle::open_progressive_music(header, blocks)`,
feed validated multi-layer QOA stretches using `Handle::progressive_music_status(track).next_range`
and `Handle::feed_music_block`, and play the returned `MusicId` with `say_music` or
`say_music_layers`. On Chrome pass `crowd: true` (or `{ defaultPriority, speechPriority }`) to
`AudioHandle.create`, pass `priority` to `play` / `startEmitter` or call `setEmitterPriority`, and
use `openProgressiveMusic`, `feedMusicBlock` and `progressiveMusicStatus` over the bounded port.

### Chrome listening room

On Chrome, build the mixer and serve the checkout over loopback.

```sh
python3 scripts/audio.py module
python3 -m http.server 8000 --bind 127.0.0.1
```

Open [the listening room](http://127.0.0.1:8000/crates/thrum-audio/examples/listening-room/) in Chrome. Press
any key or click the page once to enable the sound output. **Cross the room** moves the emitter continuously
from left to right. The individual positions, one-shots and tracks have their own buttons. Choose **Layered track** and press
**L** to bring its answer layer in or out. Append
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

## Layer music and replace a saved track

For a layered track, make `hunt.music.json` the source of the track named `hunt`.

```json
{"loop_seconds": 0, "layers": ["bed.wav", "percussion.wav", "lead.ogg"]}
```

Name one to four recordings relative to the description. They must have different file stems, the same
channel count and the same length after resampling to 48 kHz. The cooker records the stems in the order
listed and recooks the track when any named recording changes. The loop point applies to all of them.

```rust
use thrum_audio::{Error, Handle};

fn play_hunt(handle: &mut Handle, cooked: &[u8], saved: &[u8]) -> Result<(), Error> {
    let hunt = handle.add_music(cooked)?;
    handle.say_music_layers(Some(hunt), &[1.0, 0.5, 0.0], 0.0)?;
    handle.update();

    // In a later update, bring the lead in over a second at its current position.
    handle.say_music_layers(Some(hunt), &[1.0, 0.5, 1.0], 1.0)?;
    handle.update();

    // When the store publishes revised bytes, update the existing track identity.
    handle.replace_music(hunt, saved)?;
    handle.update();
    Ok(())
}
```

With a Chrome handle the same calls are:

```js
export function playHunt(handle, cooked, saved) {
    const hunt = handle.addMusic(cooked);
    handle.sayMusic(hunt, 0, [1, 0.5, 0]);
    handle.update();

    // In a later update.
    handle.sayMusic(hunt, 1, [1, 0.5, 1]);
    handle.update();

    // After the store publishes revised bytes.
    handle.replaceMusic(hunt, saved);
    handle.update();
}
```

Pass gains in the order returned by `music_layers` in Rust or `musicLayers` in Chrome. Omit the
gains (or pass an empty list) for all ones. Saying the same track and target again doesn't restart
the recording or a layer's move. A replacement must have the same names in the same order. If the
track is current, the replacement starts at frame zero and cross-fades over one second. A track
that isn't sounding uses the new recording the next time it plays.

## Connect the platform output

On Mac and iOS, create the Rust pair with `Handle::new(Config::default())`. Give the mix to
`AppleOutput::new(mix, OutputMode::Audible)`, then call `open` once and `service` regularly from
the output owner. Forward app suspend and resume to the owner. On Mac, the output keeps listening
for a default device and opens it from `service` if the first opening finds no device or a running
device goes away, so the owner does not retry `open` itself.

On Chrome, the module command builds `target/wasm32-unknown-unknown/release/thrum_audio.wasm`. It
requires Python 3, Node, and the stable Rust toolchain with `wasm32-unknown-unknown` installed. The command
checks the empty import list and the retained digests of a reference script and of a turning camera, and prints the artifact's path and SHA-256.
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
`commands`, `outcomes`, `sounds`, `musicLayers` (one to four), `rampFrames`, `glideStep`, `knee` and `emitterMargin`.
Omitted values use the default mix configuration. The browser uses the same settings for both
its game-side handle and the worklet.

The [crate README](../crates/thrum-audio/README.md) covers the device-free mix, full product API and
frame-addressed reference exports. The [provenance record](provenance/AUDIO.md#listening-room) names the
listening-room sources.
