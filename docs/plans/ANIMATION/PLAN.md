# ANIMATION plan

Bodies move with weight, from the motion the world committed. [Design](DESIGN.md) ·
[done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md#track-10-game-ai) ·
[research](../../design/research/GAME-AI-2026-12-09.md)

## Open for the user

- Assumption: motion matching is in the base for two-legged characters, on a free motion library from 100STYLE (CC BY 4.0): its neutral style and two more as stances. Animals and birds keep the locomotion set. Learned animation is not built, and buying or capturing motion stays the owner's.
- Assumption: a player's character that moves by motion matching has its wanted velocity and facing written by its control function, in one line, and the engine predicts the path from that. A character the engine steers needs nothing written.
- Assumption: CMU's set waits for the owner, and no non-commercial, no-derivatives or share-alike set is used.
- Assumption: a clip over the gait is a gesture, since an action is a player's input. A reach never pulls the body.
- Assumption: from WP1 the skeletal cook, products and skinned draw FAUNA WP1 delivered are this module's.
- Assumption: a game chooses what a character plays in Rust. The engine ships no animation graph editor. An activity and a stance are world state a rule writes, and the rig maps them to clips.
- Assumption: a clip played once with none to follow gives way to the idle, and a smaller instance changes gait at a proportionally lower speed.
- Assumption: a deliberate staggered stance is authored in the standing clip of a stance or activity, so two-legged stop settling compares each held foot with where the active standing clip places it rather than adding a separate hold-stride flag on the entity.

## WP1 A walking animal speeds up, slows, turns and stops in the clearing without its feet sliding, on the Mac and in Chrome: done
[review](../../../.orchestrate/evidence/ANIMATION/WP1-review.md)

## WP2 Hooves and feet meet slopes, steps and banks, the body pitches with the hill, and a head follows what it watches: done
[review](../../../.orchestrate/evidence/ANIMATION/WP2-review.md)

## WP8 An animal drinks, lies down and gets up, and a character crouches and stands, each from what a rule said it is doing: done
[review](../../../.orchestrate/evidence/ANIMATION/WP8-review.md)

## WP11 A rig with a leg bone of no length is refused when it is cooked, and no leg can stop a frame: done

## WP3 Two thousand animals animate in view at once, and the far ones are posed by the GPU alone: done
[review](../../../.orchestrate/evidence/ANIMATION/WP3-review.md)

## WP4 Each device skins the way that measured fastest for it: done
[review](../../../.orchestrate/evidence/ANIMATION/WP4-review.md)

## WP12 A test skeleton's ragdoll rig is cooked: a shape, a mass and a limited joint for each bone, shown over the body in two poses, and a bad rig is refused by name: done
[review](../../../.orchestrate/evidence/ANIMATION/WP12-review.md)

## WP13 A small human rig is cooked from its own sources and poses as they say: bind pose, rising from a chair, two planted steps and a gaze

[Mechanism 13](DESIGN.md#13-a-native-human-rig-wp13)

## WP14 A small animated head is cooked with its joints, named shape weights, correctives and clip channels, and evaluates as its source says

[Mechanism 12](DESIGN.md#12-faces-wp14-and-wp15)

## WP5 A bird flaps, glides and banks from the way it is flying

The bird is a winged fixture from the clearing's generator or the bird FAUNA WP2 flies, whichever has a flap loop
and a glide on one skeleton. Its flight path is a seeded rule in the example. WP3's far tier exists by now, so the flying clips are baked into the set's pose texture here.

## WP9 A two-legged character has a library of captured human motion that cost nothing and may be passed on, with its licence on record

Use 100STYLE and nothing [the design's table](DESIGN.md#10-the-motion-library-and-what-it-may-hold) marks as
not used or waiting for the owner. Fetch the source into `tmp/`, never a tracked folder, and record the licence
as fetched. If it is no longer CC BY 4.0, end `BLOCKED` with what it says. Choose the two further styles for
how different they read, one low to the ground. The two-legged fixture may take the source's skeleton, and
WP8's activity take must still pass. `scripts/motion_library.py check` needs no network. Say in the provenance
record whether the chosen styles hold each motion WP6.1 inspects: a stop from a run, a turn on the spot and a
reversal. If one is missing, say so in the log as well, so a planner settles WP6.1 before WP6 starts.

## WP6 A two-legged character starts, stops, turns and changes pace as one continuous performance, by motion matching on the free motion library

A seeded rule in the example moves the body and writes
[the wanted motion](DESIGN.md#the-wanted-motion-and-the-wanted-path), never a path: on one leg towards
authored points with the last as the stop ahead, on another from a scripted track of input. Copying NPC's
intent is GAME-SDK WP41's, so nothing of NPC, NAVIGATION or `crates/thrum` changes. The search is a plain scan first:
WP6.5's record says whether anything faster is needed. If the library has too little motion for a clean stop
or sharp turn, say which in the log: the cure is data, and adding a set is a planner's change.

## WP10 A character waves and throws while it walks, puts a hand on the handle it opens, and an animal lowers its muzzle to the water wherever the bank puts it

Gesture clips are the generator's, or from Quaternius's free tier under CC0, recorded in
`docs/provenance/ANIMATION.md` if used. A seeded rule in the example writes each gesture and reach target.
`Gesture` and `ReachFor` are the SDK's words, so nothing under `crates/thrum` changes.

## WP7 A game hears each footfall once, from marks a clip carries

It starts after GAME-SDK WP35, which builds the SDK's words for reading marks. This work package adds the
reading under those words in `crates/thrum` (the package `thrum-engine`), on the delivery the SDK's frame events
already have (`crates/thrum/tests/frame_events.rs`), and changes none of WP35's words: if a word is missing or
cannot carry what [the design](DESIGN.md#7-marks) says a report holds, write the proposal in the log and end
`BLOCKED`. The generator already authors the fixture's footfalls, and the pace take is WP1's. The clearing is not an SDK game, so its footfall witness reads marks from
`thrum-animation` directly.

## WP22 A two-legged walker that stops finishes its last step and settles into its standing pose on planted feet, on the Mac and in Chrome

Built by the owner's visual battery Codex session, not by orchestrate's builders; held by the lead for that
session. It builds [two-legged stop settling](DESIGN.md#settling-a-two-legged-stop-wp22) in `thrum-animation`
on the completed WP1, WP2 and WP8 mechanisms, so that session may build it at once without waiting on WP13 to
WP7. Reuse the clearing's existing two-legged and four-legged fixtures with no new assets, and add no device
test.

## WP15 The animated head is drawn in motion on the Mac and in Chrome: eyelids, lips, jaw and silhouette

## WP16 A running character falls into a ragdoll down steps, and the body follows its bones

After WP12, `DYNAMICS-3D` WP8.

## WP17 Hair guides follow a moving scalp, clear the ears and answer the wind

## WP18 A sleeve and hair are swapped on a paused actor and stay fitted through a head turn

## WP19 A walk and a stop are retargeted to two builds, and root motion is a request the committed move answers once

## WP20 A character moves, turns, aims, reaches and breaks off a gesture on a slope

## WP21 Clips are compressed and streamed, and one evicted mid-transition does not break the pose
