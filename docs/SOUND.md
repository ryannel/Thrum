# Play sound without the SDK

Making your own game? Start with [Make a game with Thrum](sdk/README.md).

This page is for an engine scene, a tool or a page that uses `thrum-audio` itself, or needs what the SDK does not offer
yet: an echo of your own numbers, headphones, crowds, buses and streamed music. [The design](plans/AUDIO/DESIGN.md) says how the mix works and
what must hold. [The crate's README](../crates/thrum-audio/README.md) covers the mix without a device and the reference
build.

One call makes a pair. The game keeps the **handle** and calls `update` once a frame. The output owns the **mix** and pulls
samples from it, at 48 kHz in stereo, on the device's own thread.

## Hear it first

```sh
./dev cargo run --release -p thrum-audio --example listening-room
```

Type a word and press Enter.

| Words | What you hear |
|---|---|
| `knock`, `chime` | A one-shot |
| `left`, `center`, `right`, `park` | A looping motor moved past you, then stopped |
| `disco`, `swamp`, `silence` | Two tracks that cross-fade, then nothing |
| `layers`, then `L` | A track in two layers. `L` brings the answer in and out, in step |
| `outside`, `open`, `shut`, `side`, `long`, `unload` | The motor through a doorway: open, shut, round the wall, by the far opening, and by distance alone |
| `stereo`, `headphones`, then `front`, `rear`, `turn` | The motor passing before or behind you, with Doppler. `turn` faces you the other way |
| `crowd`, `distant`, `stream` | Speech over a burst of louder effects; the motor out of earshot and back; a track fed in blocks |

For a silent run that writes what the device got, create `tmp` and add `-- --silenced --script --tap tmp/room.f32le`.

In Chrome, build the module, serve the checkout and open the room. Press a key or click once to start the sound, and add
`?silenced=1` for a silent run.

```sh
python3 scripts/audio.py module
python3 -m http.server 8000 --bind 127.0.0.1
# http://127.0.0.1:8000/crates/thrum-audio/examples/listening-room/
```

## Make the sounds

`thrum-cook` turns WAV and Ogg Vorbis files into sounds. A source with `<name>.music.json` beside it becomes a track: `{}`
plays once, and `"loop_seconds"` says where a loop starts again. To make one track of up to four layers, write the JSON
alone. The recordings must have the same length and channels.

```json
{"loop_seconds": 0, "layers": ["bed.wav", "percussion.wav", "lead.ogg"]}
```

## Connect an output

**Mac and iPhone.** `Handle::new(Config::default())` returns the handle and the mix. Give the mix to
`AppleOutput::new(mix, OutputMode::Audible)`, call `open` once, call `service` often, and pass on suspend and resume. Never
retry `open`: on the Mac the output finds a lost device by itself.

**Chrome.** Copy `target/wasm32-unknown-unknown/release/thrum_audio.wasm` and the three modules in
`crates/thrum-audio/web/` beside your page, and keep the modules together. The page must be a secure context, which
loopback is.

```js
import { AudioHandle } from './audio/audio.mjs';

const module = await (await fetch('./thrum_audio.wasm')).arrayBuffer();
const handle = await AudioHandle.create(module);        // a second argument changes the mix settings
const click = handle.addSound(await (await fetch('./click.sound')).arrayBuffer());
const output = await handle.open({ followVisibility: true });
```

The sound starts at the first key or click, and with `followVisibility` it follows the tab. If `open` is refused, call it
again on the same handle. `output.suspend()`, `resume()` and `close()` are there for a page that runs its own lifecycle.
A fault in the sound closes the output with one line in the page's console, and `handle.state` is then `without a device`.

## Play

| To | Rust | Chrome |
|---|---|---|
| Register a cooked sound or track | `add_cooked_sound`, `add_music` | `addSound`, `addMusic` |
| Play once, and learn what became of it | `play`, `read_outcomes` | `play`, `outcomes` |
| Run a continuous sound | `start_emitter`, `set_emitter`, `hold_emitter`, `end_emitter` | `startEmitter`, `setEmitter`, `holdEmitter`, `endEmitter` |
| Place the listener, set volumes | `set_listener`, `set_volumes` | `setListener`, `setVolumes` |
| Choose the music | `say_music`, `say_music_layers`, `replace_music` | `sayMusic(track, fade, gains)`, `replaceMusic` |
| Send the frame's changes, read the counters | `update`, `record` | `update`, `record` |

Emitters and music are **state**: say what you want, as often as you like, and the handle keeps trying. A one-shot is an
**event**: if nothing is pulling, or the queue is full, it is dropped and its outcome says so. Keep the number `play`
returns to match them. Layer gains follow the order `music_layers` gives, and a replaced recording must have the same
layers in the same order.

## Turn on more

Each is a part of `Config`, off by default. In Chrome, pass the lower-case name in the second argument of `create`.

- **Buses** need no setting. `play_speech` (`speech: true`) lowers the music while somebody talks. `set_buses` changes the
  gains, the filters and how far the music drops.
- **The echo of a place:** `echo: true`, then `set_echo(Some(Echo { .. }))` with the metres to the nearest wall, how loud
  the answers and the tail are, how long the tail lasts, the treble it keeps and how ragged the walls are. `None` is open
  air. Every placed voice sends to it and a voice without a place stays dry. A change takes half a second. Chrome takes
  the same six numbers: `setEcho({ size, answers, wash, tail, treble, ragged })`, or `setEcho(null)`.
- **Headphones and Doppler:** `spatial: Some(SpatialConfig::default())`, with `headphones` saying whether they are there.
  `set_spatial_mode` switches between them and stereo. Give the listener a direction with `set_listener_oriented`, call
  `update_with_dt` instead of `update`, and report every jump with `teleport_emitter` or `teleport_listener`, or it is
  heard as a swoop. If headphones are asked for and missing, you get stereo, and `headphone_fallback` says why.
- **Crowds:** `crowd: Some(CrowdConfig::default())`. When voices run out, the higher priority wins, then the louder. Speech
  starts at 10 and everything else at 0; the calls ending in `_with_priority` choose. A loop out of earshot costs nothing
  and comes back where it would have been.
- **Streamed music:** open a track with `open_progressive_music(header, blocks)`, then feed the bytes that
  `progressive_music_status(track).next_range` names to `feed_music_block`. The whole track is never in memory.

Where the listening-room recordings came from is in [the provenance record](provenance/AUDIO.md#listening-room).
