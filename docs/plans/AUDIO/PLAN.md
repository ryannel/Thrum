# AUDIO plan

A game's sounds and music are heard on the Mac, in Chrome and on the iPhone simulator, mixed in one place and
never stalling a frame. [Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria ·
[log](LOG.md) · [module list](../ARCHITECTURE.md#track-7-the-game-sdk)

Read [Mechanisms](DESIGN.md#mechanisms), [What AUDIO provides](DESIGN.md#what-audio-provides) and
[Rules for builders](DESIGN.md#rules-for-builders) before starting any work package. [The planning probe](../../../.orchestrate/evidence/AUDIO/planning-probe.md) says
what was measured before the design was written. Its code was thrown away on purpose, so build from the design.

## Open for the user

- Assumption: "audio in its small form" is sounds that happen, with a limit on how many of one play at once; looping sounds heard from a place; music that streams, loops and cross-fades; and three volumes. It is stereo, with no effects and no mixing graph.
- Assumption: you judge how the engine sounds once, in `GAME-SDK` WP19, with the games built on the SDK. Nothing in this module waits for you. If you hear a fault there, its fix is planned here from your words. A small listening program on the Mac and in Chrome comes with the engine's guide, for telling an engine fault from a game's, and nobody has to run it. Agents prove what was mixed and what the operating system was handed, with the output silenced so builds make no noise on your Mac. They cannot prove what a speaker played.
- Assumption: music is kept in a light compressed form, QOA, at about 2.3 MB a minute in stereo, because its small decoder runs the same way on every target. It is lossy. If you hear hiss or grit in music at that sitting, the codec is changed inside this module and no game changes.
- Assumption: the targets are the Mac, Chrome and the iPhone simulator, which proves function only. A physical iPhone, Safari, Firefox, Windows and Linux are designed for and not run.
- Assumption: in Chrome a game is silent until the player's first key press or click, because browsers start sound that way. Showing a player that is the game SDK's.
- Assumption: "layered music" means up to four recordings of one piece, cut to one length, that play in step while the game turns each up and down. Moving from one section of a piece to another on a beat is not built.
- Assumption: a saved music file is heard in the running game from its start, with a one-second cross-fade, and not from where the old one had reached.
- Assumption: a saved music file is swapped into the music that is playing only when it keeps its list of layers: a recording saved over, or a new loop point. A file saved with a layer added, removed, renamed or moved is not swapped in. The old music plays on until the game has been built again with the new list, because the game's code names its layers and would otherwise turn the wrong recording up or down.
- Assumption: "streamed music" means a track is played from its compressed form and never held decoded. In Chrome the game still downloads the whole compressed track before it can start, about 2.3 MB for each minute of stereo, so a track's first play waits for that download. Music that starts while it is still downloading is left out.

## WP1 A program plays sounds into a buffer with no device, placed, pitched, looped and limited, and a test reads exactly what would be heard: done
[review](../../../.orchestrate/evidence/AUDIO/WP1-review.md)

## WP2 A .wav or .ogg is cooked into a sound or a music track, and music plays from its compressed form, loops from its loop point and cross-fades: done
[review](../../../.orchestrate/evidence/AUDIO/WP2-review.md)

## WP3 A game's sound comes out of the Mac's output and the iPhone simulator's, and stops and starts with the app: done
[review](../../../.orchestrate/evidence/AUDIO/WP3-review.md)

## WP4 A game's sound comes out of a Chrome tab, keeps playing through a stalled frame, and the same script gives the same sound on all three targets: done
[review](../../../.orchestrate/evidence/AUDIO/WP4-review.md)

## WP5 Music plays in layers that stay in step, each brought in and out as the game asks, and a saved track is heard changed

WP2 left the music stream, the cook's music arm and the reference script. [Mechanism 13](DESIGN.md#13-music-in-layers)
keeps one stream for a track and gives it layers, so the three stream slots, the cross-fade and the loop
point stay as they are. The reference script gains a layered section after its existing ones, so the digest
of what was there before can still be read from the section boundaries; the kept digest changes on purpose,
and the log says so. Make layer fixtures by arithmetic or keep them to a second or less, and list each in
`docs/provenance/AUDIO.md`. WP3's and WP4's record drivers in the working folder show how the Mac's tap and
Chrome's worklet are read; keep WP5's there too. The SDK's spelling of a layered `Music(..)` file and its
catalog entries are `GAME-SDK` WP18's.

Three things the items rest on. `thrum-test-support`'s counter counts no frees and is `TEST-SUPPORT`'s, so
WP5.5 counts frees in the test binary's own allocator, which each test binary declares for itself.
`scripts/audio.py costs` was retired at WP4's closeout, so WP5.10's rows come from WP5's record driver in the
working folder; WP1's and WP2's cost sources are kept in `.orchestrate/evidence/AUDIO/WP4/retired-tools/`. WP4's `close-reopen` case in its Chrome driver
shows how an output is closed and opened again on one handle and how its close checkpoint is read, which
WP5.11 extends: today that checkpoint finds a stream's bytes by its track identity, which is the fault
[mechanism 13](DESIGN.md#13-music-in-layers) rules out.
