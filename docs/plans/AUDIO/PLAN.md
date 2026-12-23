# AUDIO plan

A game's sounds and music are heard on the Mac, in Chrome and on the iPhone simulator, mixed in one place and
never stalling a frame. [Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria ·
[log](LOG.md) · [module list](../ARCHITECTURE.md#track-7-the-game-sdk)

Read [Mechanisms](DESIGN.md#mechanisms), [What AUDIO provides](DESIGN.md#what-audio-provides) and
[Rules for builders](DESIGN.md#rules-for-builders) before starting any work package. [The planning probe](../../../.orchestrate/evidence/AUDIO/planning-probe.md) says
what was measured before the design was written. Its code was thrown away on purpose, so build from the design.

## Open for the user

- Assumption: through WP6, "audio in its small form" is sounds that happen, with a limit on how many of one play at once; looping sounds heard from a place; music that streams, loops and cross-fades; and three volumes. It is stereo, with no effects and no mixing graph.
- Assumption: you judge how the engine sounds once, in `GAME-SDK` WP19, with the games built on the SDK. Nothing in this module waits for you. If you hear a fault there, its fix is planned here from your words. A small listening program on the Mac and in Chrome comes with the engine's guide, for telling an engine fault from a game's, and nobody has to run it. Agents prove what was mixed and what the operating system was handed, with the output silenced so builds make no noise on your Mac. They cannot prove what a speaker played.
- Assumption: music is kept in a light compressed form, QOA, at about 2.3 MB a minute in stereo, because its small decoder runs the same way on every target. It is lossy. If you hear hiss or grit in music at that sitting, the codec is changed inside this module and no game changes.
- Assumption: the targets are the Mac, Chrome and the iPhone simulator, which proves function only. A physical iPhone, Safari, Firefox, Windows and Linux are designed for and not run.
- Assumption: in Chrome a game is silent until the player's first key press or click, because browsers start sound that way. Showing a player that is the game SDK's.
- Assumption: "layered music" means up to four recordings of one piece, cut to one length, that play in step while the game turns each up and down. Moving from one section of a piece to another on a beat is not built.
- Assumption: a saved music file is heard in the running game from its start, with a one-second cross-fade, and not from where the old one had reached.
- Assumption: a saved music file is swapped into the music that is playing only when it keeps its list of layers: a recording saved over, or a new loop point. A file saved with a layer added, removed, renamed or moved is not swapped in. The old music plays on until the game has been built again with the new list, because the game's code names its layers and would otherwise turn the wrong recording up or down.
- Assumption: "streamed music" means a track is played from its compressed form and never held decoded. In Chrome the game still downloads the whole compressed track before it can start, about 2.3 MB for each minute of stereo, so a track's first play waits for that download. WP10 adds progressive playback as an option.
- Assumption: for the door crossing, the game supplies the openings between two rooms. Sound can bend through one opening on its way to the listener. The moving-source comparison uses a generic headphone response shared by listeners.

## WP1 A program plays sounds into a buffer with no device, placed, pitched, looped and limited, and a test reads exactly what would be heard: done
[review](../../../.orchestrate/evidence/AUDIO/WP1-review.md)

## WP2 A .wav or .ogg is cooked into a sound or a music track, and music plays from its compressed form, loops from its loop point and cross-fades: done
[review](../../../.orchestrate/evidence/AUDIO/WP2-review.md)

## WP3 A game's sound comes out of the Mac's output and the iPhone simulator's, and stops and starts with the app: done
[review](../../../.orchestrate/evidence/AUDIO/WP3-review.md)

## WP4 A game's sound comes out of a Chrome tab, keeps playing through a stalled frame, and the same script gives the same sound on all three targets: done
[review](../../../.orchestrate/evidence/AUDIO/WP4-review.md)

## WP5 Music plays in layers that stay in step, each brought in and out as the game asks, and a saved track is heard changed: done
[review](../../../.orchestrate/evidence/AUDIO/WP5-review.md)

## WP6 A game whose headphones are pulled out, or that starts before a sound device is there, is heard again on the Mac without being restarted

From the code review of 12 December, finding AU1-1, which stands on main as written: no audio code has changed
since the review's revision. [A lost device is found again](DESIGN.md#a-lost-device-is-found-again) settles the
mechanism. The work is in `crates/thrum-audio`'s Apple output, its tests and its `audio-proof` example, with
`crates/thrum-audio/README.md` and the Apple part of `docs/SOUND.md`.

The SDK's owner, `crates/thrum/src/sound/output/apple.rs`, is `GAME-SDK`'s and is the consumer this is fixed
for: it opens once and then calls `service` every 20 ms. It needs no change, so make none. If the fix seems to
need one, that is a proposal for the log.

WP3's tests in `output_open` drive the stand-in by a route signal that arrives after the output has closed and
by calling `open` again themselves. The narrowed stand-in ends the first, so rewrite those tests on it and keep
what each one claims: the epoch closed once, what a working opening restores, and a suspended output not
restarted. WP6's own tests are named under `output_found::` in the same test binary, which is why the two
checks fail until they exist. The iPhone output is not in this work package: it must still compile, and its
session path is left as it is.

## WP7 Speech lowers music without silencing effects or losing the beat

Use the [offline mix](DESIGN.md#named-buses-wp7) from WP1 and WP5. In the existing integration target, put the reference and continuity cases under `buses::reference` and `buses::continuity`. Keep the old reference script unchanged.

## WP8 A closing door muffles a source and an opening carries sound round the corner

Use [the two rooms](DESIGN.md#the-door-between-two-rooms-wp8) to size the delay and reflection history before comparing samples. `FixedLevel::ray` in `thrum-sim3d` supplies the fixture's segment hits. The fixture knows which rooms are loaded. Keep the simulation dependency on the test and example side and register that edge in the architecture rules.

## WP9 Follow a moving source past the listener in stereo or on headphones

The existing `Listener` carries only right, position and near. [The pass](DESIGN.md#a-pass-in-front-or-behind-wp9) adds forward for the headphone calculation. Isolate direction with Doppler off before measuring pitch on the same loop. Keep listening in the existing Mac example.

## WP10 Speech survives a crowd and a distant loop returns in phase while music streams

`Handle::begin_music` and `Transfer` in `crates/thrum-audio/src/tracks.rs` currently reserve the entire track length up front, whereas [the crowd design](DESIGN.md#a-crowd-wp10) bounds progressive storage by block capacity while keeping `thrum-audio-format`'s cooked headers and QOA stretches unchanged (`thrum-asset` and `thrum-cook` belong to `CONTENT-LOOP` and need no format change). `AppleOutput::stand_in` in `crates/thrum-audio/src/output/apple.rs` (used in `tests/output_found.rs` behind `cfg(target_os = "macos")`) drives WP6's automatic `service` recovery without physical output; keep the offline `crowd::` cases in the existing `it` test binary cross-platform so the Windows merge type-check passes. `crates/thrum/src/sound/` belongs to `GAME-SDK`, so leave it alone and keep the audible crowded-speech comparison in `examples/listening-room` and `docs/SOUND.md`.

## WP11 A far shot arrives dull and comes back from the hills
