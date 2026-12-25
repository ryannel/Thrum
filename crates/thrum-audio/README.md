# Thrum audio

`thrum-audio` mixes 48 kHz stereo PCM with no device required. Create a connection with
`Handle::new(Config::default())`, retain the handle on the game side and pass the mix to the
pulling side. Start the mix, register interleaved PCM, then call `Handle::play` or manage
emitters with the handle. Call `Handle::update` once per game frame to select emitter voices
and deliver pending state. Pull interleaved stereo samples using `Mix::pull`. Read play outcomes
by the returned play number. A pull while stopped writes silence and leaves the frame count
and loop positions unchanged. `Mix::pull_apart` writes the same frames and tells an `Ear` what each
play, emitter, layer of the music and the echo add to them, for a tool that measures a mix.

Use `Handle::play_speech` for dialogue. Ordinary plays and emitters use effects. Both follow
the effects volume. One or more audible speech voices lower the combined music to half over
10 ms by default. Music returns over 100 ms after the last line, including its release.
Use `Handle::set_buses` with `Buses` to change those steps, the floor, or each bus's gain and
optional stereo low-pass. Set the floor to 1 to disable ducking. In Chrome pass `speech: true`
to `play` and use `setBuses({ music: { gain: 0.5, lowPass: 0.5 } })` for example.

From the repository root, build the WebAssembly module and verify its reference script under
Node with this command.

```sh
python3 scripts/audio.py module
```

It requires the workspace Rust toolchain with `wasm32-unknown-unknown` installed, Python 3
and Node. The command prints the artifact path, SHA-256, import list and digest for each pull size.
The artifact is `target/wasm32-unknown-unknown/release/thrum_audio.wasm`.

For the frame-addressed proof, the host writes one sound and three tracks to
`audio_product_buffer` in that order, then passes their four lengths to `audio_product_lengths`.
Together the fixtures can occupy up to 16,384 bytes. Call `audio_reference_prepare`, then
`audio_reference_pull` for each block. A pull returns the number of frames written. Read twice
that many consecutive float32 samples from `audio_output_samples` before the next pull.
The module build checks the reference against memory buffers in silence.
See [the sound guide](../../docs/SOUND.md) for the Chrome adapter and both listening-room launches.

## Cooked sound and music

The cooker publishes `.wav` and Ogg Vorbis sources as portable sound products under their source
path without the extension. A source with an adjacent `<stem>.music.json` file becomes a music
product. Use `{}` to play through once or set `"loop_seconds"` to a nonnegative time that rounds to
a frame within the track.

Use `Handle::add_cooked_sound` or `Handle::add_music` with the bytes read from the asset store.
`Handle::say_music` selects a track or fades to silence. While three streams are active, a further
selection waits and only the most recent selection is kept. `Record` exposes the active stream
count, current track, next frame and output frames affected by missing data. `begin_music` and
`append_music` support an ordered transfer of compressed bytes. For bounded-memory progressive
streaming of cooked single- or multi-layer QOA tracks without reserving the full track up front,
use `Handle::open_progressive_music`, `Handle::feed_music_block` and
`Handle::progressive_music_status`.

Opt-in `Config` extensions enable the echo of a place for placed voices (`echo`, `Handle::set_echo`),
short-HRTF headphone spatialisation and radial Doppler (`SpatialConfig`), and crowded-mix priority
displacement with virtual-voice loop phase continuity (`CrowdConfig`). See
[the sound guide](../../docs/SOUND.md) for both the Rust and Chrome calls.

A stand-alone `<stem>.music.json` can instead list up to four named, equal-length recordings as
`"layers"`. Use `Handle::music_layers` for their order and `Handle::say_music_layers` to set their
gains without losing playback position. `Handle::replace_music` takes new cooked bytes with the
same layer names and order. The current recording cross-fades to the new one; outgoing streams
retain their original bytes until their fades end. The [sound guide](../../docs/SOUND.md) has both
the Rust and Chrome calls.

## Apple sound output

Pass the mix to `output::AppleOutput::new` with `OutputMode::Audible`, then call
`open` once on the shell's output owner and call `service` regularly from that
owner. Keep the game handle for the same play, update and outcome calls as the
buffer route. On macOS, an owner does not retry `open` itself: if the first
opening finds no device or a running device goes away, the output keeps listening
for a default device and opens it from `service` while the owner wants sound
(until `close` is called, and paused while suspended). The handle remains
available in the meantime.

Forward the app's suspend and resume events to the output owner. Call `service`
from that owner to process default-device and audio-session changes and, on
macOS, to find a replacement device when one is absent. `state` reports the
current state and epoch. Closing the unit retains the mix and its continuous
sources for a later `open`.

`OutputMode::Silenced` reserves a fixed-duration tap. It captures the samples written to
the audio unit's client buffer before zeroing that buffer. The Apple proof commands use
this mode for both the game handle run and the frame-addressed reference run.
