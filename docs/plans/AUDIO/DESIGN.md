# Audio: a game's sounds and music

AUDIO makes a game heard: sounds that happen, loops that things make, and music that follows play. One mix written in
Rust sums all of it, on the Mac, in Chrome and on the iPhone, and a test can pull the same frames with no device. Sound
and pictures never wait for each other. Nothing heard changes the world.

[Give a game sound](../../sdk/sound.md) teaches the game's calls. [The sound guide](../../SOUND.md) covers the engine
crate's own handle, its optional features and the listening room. [The glossary](../GLOSSARY.md) has the terms,
[C11](../../design/CONTRACTS.md#c11-input-audio-and-ui-lifecycle--p1a1u1-with-f1) the shared contract, and [the
provenance record](../../provenance/AUDIO.md) what was copied. Code paths below are inside `crates/`. `audio/` stands
for `thrum-audio/`, and paths such as `mix/` are inside `audio/src/`.

## The shape

**`thrum-audio-format` is the cooked form**: a sound as 16-bit samples, a music track as QOA frames, both at 48 kHz in
one or two channels. It validates a product before it exposes any frame and holds the QOA decoder.
`thrum-cook/src/audio.rs` makes the products from `.wav`, Ogg Vorbis and the numbers of a
[stand-in](../../sdk/sound.md#start-before-you-have-recordings).

**`thrum-audio` is the mix.** `Handle::new(Config)` gives two halves:

- **`Handle`** (`handle.rs`) is the game's half. It holds what *should* be heard: the sounds and tracks added, every
  emitter, the music, the volumes and the listener.
- **`Mix`** (`mix.rs`) is the pulling half. It holds what *is* sounding: voices (`mix/voice.rs`), music streams
  (`mix/music.rs`), positions and gains. It never runs by itself. `Mix::pull` fills a buffer of stereo `f32` frames.

**An output** pulls the mix for a device: `AppleOutput` (`output/apple.rs`) on the Mac and iOS, and an audio worklet in
Chrome (`audio/web/`). Linux and Windows have no output and can only pull into a buffer. A Mac run without a window opens
none either: its mix is pulled up to the screen's clock into `Kept` (`sound/output/kept.rs`), which holds the last two
minutes for whoever asks what was heard. A window with a dev link keeps the same mix beside the one the device plays.

**`thrum-hearing` listens.** `Mix::pull_apart` gives an `Ear` each voice's, emitter's, music layer's and the echo's own
share of the frames, whose sum is the mix. The recorder reads their loudness by ITU-R BS.1770, their true peak, and in 24
bands for each ear how far each stands over all the others, which is what an ear can tell apart. Its report has names,
places and lines of code, travels inside the WAV file, and is what `thrum listen`, `thrum mcp`'s `listen`, `TestGame::heard`
and a playtest's numbers all read. It keeps the whole of a run that somebody listens to, and of a running game the last two
minutes. It is an estimate of an average listener, not a standard: loudness and peaks are measured, and what hides what is
a model.

**`thrum` gives it to a game** (`thrum/src/sound.rs`). `Audio`, `Sound`, `Screen<Music>` and `Mix`, the volume setting,
fill a `Speaker` during a picture. `sound/output.rs` then makes the handle's calls through its `Backend` trait: `Mixer`
serves the Mac, the iPhone and tests, and `WebMixer` (`sound/output/web.rs`) calls the page's JavaScript handle.

**A new engine call must be carried to Chrome by hand.** It needs an export in `audio/src/web.rs`, a row in
`web/wire.rs` if it reaches the mix, and a method in `audio/web/audio.mjs`. A new `Config` field also needs `defaults`
and `initMix` in `audio/web/port.mjs`.

### A picture

1. Frame functions say plays, looks and music. `Speaker::finish` adds an emitter for each enabled entity with a `Sound`.
2. `Output::picture` registers products that loaded, sends the plays, then says only what changed in the emitters, the
   music, the volumes and the listener, in that order.
3. `Handle::update` decides which emitters hold a voice and sends the state the queue has room for.

### A pull

A pull applies the commands that were waiting when it began, in order, so a sound starts at the next pull: up to 512
frames later on the owner's Mac and 128 in Chrome. Then, for each frame, it sums the voices into effects and speech,
adds the music streams, applies the bus controls if any are in use, the three volumes and the resume ramp, and clips.
Last it publishes its counters.

### Who owns each kind of state

| State | Owner |
|---|---|
| Which events happened, what a pause holds, which sounds an entity makes | the game's world |
| What should be heard | `Handle`, set each picture |
| Voices, streams, phases, present gains, frames pulled | `Mix` |
| The device, and whether it is pulling | the output |
| The output epoch | `Mix::stop_pulling`; in Chrome, the page's half of the output |
| Cooked bytes a voice or stream is reading | a slot in `lease.rs`, pinned while in use and freed by the handle |
| The player's volumes | the `Mix` setting of `thrum`, kept on the machine |

## Decisions that bind

### One mix, and equal bits everywhere

The browser runs the same Rust as the Mac. The alternative was a graph of Web Audio nodes in Chrome and a native mixer
elsewhere, which is two mixers to keep equal by ear.

**The frames depend only on the commands and the frame each was applied at**, never on how a pull was split. The frames
are the same bits on every target. An agent has no ears, so a digest is the one check of "Chrome plays what the Mac plays"
that needs no ear and no tolerance. Code in the pull uses add, subtract, multiply, divide, square root and compare, and
may round. It uses no `sin`, `exp` or `pow`, no fused multiply-add and no table made with one. Voices are summed in slot
order, so freeing one cannot reorder the sum (`VoiceSlots`).

`audio/tests/mix.rs` renders the reference script (`diagnostics/reference.rs`) at several pull sizes and compares it
with `tests/reference.digest`. `tests/open_air.rs` does the same for a camera that turns past a sound
(`diagnostics/turning.rs`), and `tests/echo.rs` for that camera in a cave and a room. `./dev slow audio-module` renders
all three in the browser's module. That a game's page sends its
sound to the speakers at all is `./dev slow pages`, which plays one in Chrome. A digest changes only when the
arithmetic or the script is changed on purpose. If a target differs, find the first different frame. Do not add a
tolerance. A wrong curve is stable too, so the other tests state what the frames must be.

### A pull never waits, allocates or frees

It takes no lock and reads no file or clock, because a late pull is a gap the player hears. Its work grows with the
voices sounding and the frames asked for. Storage is made with the mix and sized for the worst case, including the
fading tails of voices already replaced (`tail_capacity`), so a longer ramp or a smaller glide step costs memory.
Samples are pinned by leases, and the handle frees them once the last one is dropped (`lease.rs`).
`audio/tests/allocations.rs` counts the heap work.

### State is kept, events are dropped

The two halves talk through a queue of fixed size (`rtrb`) with one writer and one reader. When it is full:

- a **play** is dropped at once, because a late hit sounds wrong;
- **state**, meaning emitters, listener, volumes and music, keeps its latest value and is sent when there is room.

After setup, sound does not fail a frame. A play that can't be heard is counted, and a volume out of range is clamped. A
value that is not finite is dropped and counted, and asserts in a debug build. Every play gets a number and ends in one
`Fate`: `Started`, or the reason it did not. Match an outcome to its call by the number, never by the event identity,
since two plays may serve one event.

A deferred state gets a turn before any new play (`blocked_state` in `handle.rs`). Without that, a game that plays a
sound every frame kept a master mute waiting for three seconds.

### An interruption starts a new epoch

A hidden tab, a lost device or an audio-session interruption stops an output. Each stop ends an **epoch**. At the next
start, plays from the old epoch end as `Interrupted` and are never heard late. Emitters and music go on from where they
stopped, with the handle's present state, and the whole output rises from silence over one ramp.

The present state does not travel in the queue. The handle also writes every change to a snapshot in a three-slot
mailbox (`mix/snapshot.rs`), and a start reads the newest. Each state command carries a revision, so one older than the
snapshot is ignored. `audio/tests/interruption.rs` holds the cases that went wrong.

### Voices, limits and the pool

A sound that happens takes one voice, and two plays are two voices. The pool has two fixed shares, so a crowd of hits
cannot silence the loops.

- **A limit is counted in the mix**, because only the mix knows when a voice ended. It counts every voice of that sound,
  including an emitter's and one still fading out.
- **A full one-shot share** gives up its quietest voice to a louder play. A play that is not louder is dropped.
- **Emitters are chosen by the handle**, once an update (`handle/emitters.rs`). An emitter inside its radius, or with no
  place, is eligible. The loudest hold the voices, and a challenger must beat a holder by a margin, or two nearly equal
  loops would swap every frame. Loudness is volume times distance gain and nothing else.

A voice reads its sound through a four-point cubic at a pitch from 0.5 to 2. At pitch 1 it gives the sound's own
samples. The range stops there because the cubic has no filter, and above an octave the folded high notes are heard.

### Place

Distance gain is `(1 − distance / radius)²` (`spatial.rs`). It meets zero with no step, so crossing the radius makes no
click. Pan keeps the power heard the same on every side, and the listener's `near` length carries a passing sound
through the centre instead of flipping it. A placed stereo sound is summed to mono first. Being on screen has no part in it.
A radius without end is full level everywhere.

**One low-pass a voice carries the air and a wall** (`tone` in `spatial.rs`). `Listener::air` is the distance that
halves a corner of 20 kHz; the SDK says 40 metres in a 3D scene and none in a 2D one. `VoiceSettings::muffle` is how
much of a voice something solid takes: at 1 its level falls to 0.22 and its corner to 800 Hz, about 13 dB and dull. The
share glides as a gain does, and a voice with neither is passed through untouched, so 2D keeps its bits.

### No gain changes in one step

A **glide** moves a gain, pan or pitch by at most a fixed step a frame. A **ramp** takes a voice to silence over a fixed
number of frames when it is stopped, held or replaced. Holding freezes the loop's position, and releasing it continues
from that sample. A pause holds emitters and leaves music playing. A voice that leaves its radius may need a longer ramp
than usual to respect the glide step.

The **clip** is last. Below the knee a sample passes unchanged, and above it bends towards 1 and never reaches it
(`clip` in `mix.rs`). `Record::clipped_frames` says how often a game runs that hot. A new play starts at its full gain,
because its attack is part of the sound.

### Music is decoded inside the pull

A track stays compressed, and each stream decodes only the frames asked for. That needs a codec cheap enough for a
callback, with no allocation and an exact loop point. **QOA** is one: integer arithmetic of a few operations a sample.
Vorbis and Opus files are smaller, but their decoders need a thread and a buffer that can run dry, and must decode ahead
of a loop point to settle. The price is size, about 2.3 MB a minute for stereo. The header names its codec, so another
can be added without changing a game.

**A change of track** (`mix/music.rs`) falls by `√(1 − t)` and rises by `√t`, so the power stays level. There are three
stream slots. A change during a fade sends both sounding streams down from the gain each had reached, and the squares
still sum to one. A change while three sound waits, and only the last one asked for is kept. Saying the current track
again does nothing.

**Layers are one stream.** A layered track decodes up to four recordings from one position, so they can't drift, and a
silent layer keeps its place. The alternative, a cross-fade between separate tracks, starts each at its first frame.
Each layer is judged by its own target: an unchanged target keeps the move under way, or a gain said every frame would
never arrive on time. The product interleaves the layers, so they arrive in Chrome together.

**A saved recording** replaces the old one under the same identity and fades in from its first frame over one second.
The old bytes stay until the last stream using them ends. The layers' names must match in order, because gains are said
by position and would turn down the wrong recording (`Error::MusicLayerNames`). The SDK reports that as T0615 and keeps
the old track until the rebuilt game starts.

### The Apple output

`AppleOutput` is a default output unit on the Mac and Remote I/O on iOS, with the ambient session, which obeys the
silent switch. The usual crate, `cpal`, was read at 0.18.2 and rejected: on the Mac it changes the device's sample rate
for every program, and in a browser it mixes on the page's thread or needs cross-origin isolation. `kira` and `rodio`
reach the browser through it. `cpal` is still the likely choice if Windows or Linux needs an output.

**On the Mac, the output finds a lost device itself.** The owner calls `open` once and `service` often, and nothing
else. Until `close`, an output without a device listens for a new default and also retries every half second, since a
Bluetooth device can become the default before it is ready. A change of route while the old device lives is no loss.

The tests' stand-in (`output/apple/mac.rs`) replaces the calls into Core Audio and nothing else. An earlier one took the
owner's decisions as well, and passed while the real path stayed silent. Never branch on the stand-in elsewhere.

### The Chrome output

The page and the worklet each hold an instance of the same WebAssembly module, which imports nothing. The page's runs
the handle and the worklet's runs the mix. They share no memory, so a page needs no cross-origin isolation. On 27
November 2026, on the owner's M3 Max, a page held for 500 ms lost no frame.

**The port is bounded by answers** (`audio/web/audio.mjs`). Each message is work on the audio thread, and only the
sender can limit it. The worklet answers every message. The page never sends more commands than the queue has room for,
has at most one piece of sound data in flight and at most three messages unanswered, one of which is kept for a stop. A
ready command goes ahead of data. A command whose data has not arrived holds back those behind it, and its data goes
first. Pieces are 32 KiB, a quarter of the messages 8 KiB needed (Chrome, owner's Mac, 29 November 2026).

A sound's key on the port names one version of its bytes. The page's slot numbers are reused, and a replaced sound once
played another's samples. Closing an output ends its worklet, so it sends back a checkpoint of every stream and loop for
the next one to go on from.

A browser starts sound only after a key or a click. Music said before that starts with the press, and one-shots are
dropped. The game pages (`tools/thrum-cli/support/play.html` and `export.html`) open the output with `followVisibility`.
It follows the tab from the start of setup, or a tab hidden during setup would play.

### What the SDK decides

- **Sounds come from frame functions**, which run for one screen. A predicted event and its confirmation are one sound.
  A rule can't take `Audio` or the `Mix` setting.
- **The picture's listener goes first**, then its plays, loops and music, so a play is judged from where the picture is
  seen (`Output::finish`). In 3D that is the camera's eye before any shake.
- **A wall is one ray** from the eye to 0.3 m short of the sound, against the level's `.walls` layers
  (`sound/acoustics.rs`). A ray that is stopped is cast once more to 5 cm above its end, or a foot that sinks into the
  ground would go dull with distance. A piece that contains the sound is passed by. New plays get eight rays a picture and are clear
  after that; loops share eight more in turn and move to the answer over 0.15 s.
- **The echo is said, never traced.** `Acoustics` holds six numbers for the place, with a preset for a room, a hall, a
  cave and a valley. The speaker hands them to the output when they change. `size` moves the first answer and stretches
  the tail with it.
- **A sound that travels** waits on the screen's clock and is judged when it arrives. It goes with the scene or a rewind.
  One played at more than twice its radius is judged at once, so it takes no place from one that will be heard.
- **Every play is answered.** `Speaker` keeps a play until the mix says it started or why not, says the first of each
  sound and reason, and counts the rest for `status`. `TestScreen::sounds` lists only what was not refused.
- **A live reload keeps the output**, the handle and what sounds, and gives them the new game's names
  (`Output::catalogue`).
- **Files are read off the game's thread** on the Mac and iPhone. `sound/output/store.rs` looks at the store four times
  a second, so a saved recording is heard at its next play. The picture that receives a product validates it. The device
  has a thread of its own (`sound/output/apple.rs`). In Chrome products come from the page's cooked store.
- **A game without the `sound` feature** keeps the types and links no sound code (`thrum/tests/feature_closure.rs`).

### The cook

Only authoring tools link the decoders and the resampler. The cook refuses more than two channels, a damaged file, a
loop point past the end, and layers that differ in length by one frame after resampling. The last good product stays.
Every recording a music file names is an input, or a saved layer would not be heard. The resampler has a number to meet
because a poor one keeps length, pitch and level right and adds a tone: images and aliases stay 40 dB down
(`thrum-cook/tests/sound_source.rs`).

## Optional features

Each is off by default, and off keeps the arithmetic and the digest. [The sound guide](../../SOUND.md) has the calls.

- **Buses** (`buses.rs`): speech, effects and music each have a gain and a low-pass. Speech lowers the music once,
  however many lines overlap, by an envelope that a second line does not restart. Speech follows the effects volume.
- **Echo** (`echo.rs`, `mix/echo.rs`): one for every placed voice, whose send falls as the square root of its own level,
  so a far sound is mostly echo. A line of 2.7 seconds gives six answers, spread by all-passes as a wooded slope spreads
  them. They have fixed bearings in the world, so they stay put when the listener turns. Eight delays that feed one
  another make the tail. Their lengths never change, only their gains, so one place can become another without a click.
  It costs nothing without an echo and nothing once the tail has died. Its arithmetic is the same on a page and a Mac.
- **Headphones and Doppler** (`spatial.rs`, `mix/headphones.rs`): stereo pan can't tell front from back, so a filter of
  four taps for each ear adds a delay, a head shadow and a notch that moves with direction. Doppler needs
  `update_with_dt` and one selected listener. Report a jump as a teleport, or it is heard as a swoop.
- **Crowds** (`CrowdConfig`): priority ranks before loudness, and speech ranks above effects. A loop without a voice
  keeps its phase on the handle at no cost to the pull. With crowds off, it starts again from its first frame.
- **Progressive music** (`tracks.rs`): a track is fed in checked blocks through a queue of fixed size, so memory does
  not grow with its length. A missing block stops all layers at one frame, and they resume together.

## Numbers that must hold

| Rule | Where it is held |
|---|---|
| 48 kHz, stereo, 32-bit float; at most four layers | `thrum-audio-format/src/lib.rs`, `music.rs` |
| Defaults: 48 one-shots, 16 emitters, 256 commands, 512 outcomes, 256 sounds and 256 tracks | `Config` in `types.rs`, repeated in `audio/web/port.mjs` |
| The SDK's 48 emitters, of which a 2D scene lets 16 sound | `LOOPS` in `thrum/src/sound/output.rs`, repeated in the CLI's `play.html` and `export.html` |
| Ramp 128 frames, glide 1/128 a frame, knee 0.75, emitter margin 0.125 | the same two files; not yet tuned by ear |
| Every truncation of a product is refused, and seeded byte changes are refused or read safely | `thrum-cook/tests/sound_hostile.rs`, `music_layers_hostile.rs` |
| The decoder matches the QOA reference sample for sample | `audio/tests/codec.rs` |

Automated runs make no noise. `OutputMode::Silenced`, or `mode: 'silenced'` in Chrome, copies what was written to the
device's buffer into a tap, then zeroes the buffer. A tap shows that a game's calls reach the device; the digest alone
would pass an output that ignored them. Set `THRUM_SOUND_TAP` for `thrum run` or `thrum mcp`, or add
`?sound-tap=<seconds>` to a page. An offscreen run without it is heard.

## Known limits

- **Nobody has judged it by ear.** The maturity ledger still waits for the owner's listening. Question the glide, ramp,
  knee, distance curve and QOA's noise in quiet music first.
- **The SDK reaches only the small form.** Buses, headphones, crowds and progressive music need `thrum-audio`
  directly. It can't stop a one-shot.
- **A play is muffled as it starts and stays so**, since only loops ask the level again. Headphones and Doppler apply
  to emitters.
- **There is one place at a time.** A shot heard through a cave's mouth echoes as where the listener stands.
- **A track in Chrome is downloaded whole** and held several times: by the page, its module and the worklet.
- **No physical iPhone has been run.** The shell tells the output when the app leaves the screen
  (`MobileControls::on_screen`), which only the tests' stand-in device has shown.
- **A code save in Chrome starts a new page**, so the music starts again.
- **A fault in a pull ends the sound of that run.** The callback catches it (`apple/callback.rs`), the output closes
  and says so, and the game plays on. In Chrome a trap in the page's module, met by any call, or a fault in the worklet
  does the same (`fail` in `audio.mjs`). A page whose own module has trapped can't open another output.
- **Tracks can't be removed.** Transitions on a beat, surround and a second listener are not built.
