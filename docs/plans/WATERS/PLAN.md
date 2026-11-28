# WATERS plan

[Items](DONE.json), [log](LOG.md). First read [handoff](DESIGN.md#proof-and-builder-handoff),
[baselines](../ARCHITECTURE.md#exact-baselines).

## Open for the human

- Assumption: a fast test aims for about 2 s, run alone on a quiet Mac.
- Assumption: "thinking about water as a whole ... built cohesively" (14 November) is met by one design for all water, built by `SEA`, this module, `RIVERS` and `PUDDLES`.
- Assumption: a river's flow is solved once and stored, with no floods, dam breaks or travelling levels, setting aside the water decision's rule that all water simulation runs on the GPU.
- Assumption: "breaking waves" (14 November) is met by the sea's own swell shaped into a breaker and a swash profile ([surf](DESIGN.md#surf-the-shore-transform-and-the-breaker)): neither baked nor a live solver, with no spray, splash, ride inside a barrel or current from surf.
- Assumption: the island's exposed beach gets a swell set for the look: several lines at once, and a period inside the surf cue's 6 s to 14 s.
- Assumption: from 1 km the surf is judged for fronts starting at different distances and running in; a set's taller crest breaking farther out is held on the model (WP12.4), not by eye.
- Assumption: WP20's close crest finish and WP26's beams and keel shadow are not foundational; WP20 precedes WP10's motion review, and WP26's light may outshine the model's.
- Assumption: wet long-wave loss keeps WP7.5's distributed foam wherever no breaking face is available, swash included; an eligible crest concentrates part on its face and under a resolved lip; distant beaches take steady cover from the same loss.
- Assumption: as part of surf an island shelters its lee: a lee beach laps with short waves only.
- Assumption: the surf query's age is proved for the example's eight floats in a gale on the Mac (nine answers in ten within two ticks), not for 2,048 points in breakers or in Chrome; the coarse-cell rule is measured, not proved.
- Assumption: delivery, not a view's time, decides two-tick answers; no second path past the view is built; with no new answer a float rides its last one, to the maximum age.
- Assumption: surf on a lake is proved against the model, not by eye: the example's lake raises no long waves.
- Assumption: "scenery reflections" is met by drawing the scene mirrored for the two water levels with most water in view; a third reflects only what is on screen, and otherwise the sky or the ground beside it.
- Assumption: under water there are no lens drops, particles or bubbles, the sky window shows a far shore as sky, and the picture darkens with depth by a quarter of the light lost.
- Assumption: the owner's "it should start from first principles", said of clouds, governs water too, and "bring that across when it makes sense" (13 November) lets work packages start once their dependencies are Done, even before G7.
- Assumption: "you can copy that code out and reuse as is if it's useful" licenses what Broadsides' authors wrote; third-party material keeps its own licence, and nothing GPL or share-alike is copied.
- Assumption: every part beyond open water (surf, the mirror, the underwater view) is a capability a scene can leave out at no cost.
- Assumption: the three sea cues the 10 November spikes left open stay parked.
- Assumption: "persists after the hull stops or turns" is met inside windows that follow the craft: short waves to about 30 m behind, longer to about 250 m.
- Assumption: cost is recorded on the Mac only, at 2560×1440 until the showcase's extent exists; no timing figure decides an item.
- Assumption: under the owner's bar of 17 November, tests cover what a game reads, the frame contract and what one pass hands another; wakes, foam and underwater light are judged by eye, and a defect found only by enlarging, reading pixels or instrumenting fails no inspection.
- Assumption: "move Waters WP26 forward now" (27 November) means next after WP16, so `RIVERS` WP7 and `PUDDLES` WP7 wait on it.

## WP1 Where water lies is worked out on the CPU alone: a sea, a lake in a hollow and a channel with a current each have a level, a depth and a flow at every point

[Review](../../../.orchestrate/evidence/WATERS/WP1-review.md)

## WP12 On the CPU alone, a swell turns to face a beach, closes up, rises and breaks where the depth says, and an island calms its lee

[Review](../../../.orchestrate/evidence/WATERS/WP12-review.md)

## WP2 An open sea in a trade wind draws from the waterline to the horizon under the engine's own sky, and what it costs is on record against the display's refresh

[Review](../../../.orchestrate/evidence/WATERS/WP2-review.md)

## WP3 The same sea draws in Chrome from one command

[Review](../../../.orchestrate/evidence/WATERS/WP3-review.md)

## WP4 A lake lies in a hollow of the hills and the sea meets a beach: each ends where the ground rises, the lake stays calm while the sea runs, and waves fade as the water shallows and run the waterline up and down the sand

[Review](../../../.orchestrate/evidence/WATERS/WP4-review.md)

## WP5 A float and a small craft ride the waves they sit on, at sea and on the lake, from rest to 15 m/s, and a float in a current is carried by it

[Review](../../../.orchestrate/evidence/WATERS/WP5-review.md)

## WP6 The craft leaves a wake that spreads behind it, outlives it and lifts a float it crosses, and a stone dropped in the lake sends rings that slow in the shallows and die at the shore

[Review](../../../.orchestrate/evidence/WATERS/WP6-review.md)

## WP7 Whitecaps form as the wind rises, the craft leaves a foam trail that drifts, spreads and fades, and foam forms where the sea dies on the beach

[Review](../../../.orchestrate/evidence/WATERS/WP7-review.md)

## WP18 The submitted craft trail is checked through a minute of ageing in the fast suite

[Review](../../../.orchestrate/evidence/WATERS/WP18-review.md)

## WP17 Small water checks leave the full sea grids to the long tier

[Review](../../../.orchestrate/evidence/WATERS/WP17-review.md)

## WP13 Swell turns to face the beach, rises and breaks into white water that runs up the sand, on the Mac and in Chrome

[Review](../../../.orchestrate/evidence/WATERS/WP13-review.md)

## WP22 The water scene's tests compile for Linux and Windows again

## WP21 With surf in view, a float gets the sea's height within two ticks and rides a hitch on its last answer

[Review](../../../.orchestrate/evidence/WATERS/WP21-review.md)

## WP19 Floats in a gale's breaking surf get the height of the crest they ride in time to ride it, with the game running

[Review](../../../.orchestrate/evidence/WATERS/WP19-review.md)

## WP23 The water's reflection and shade tests compile for Linux and Windows too

## WP8 Water reflects the sky, the Sun, its shores and the craft, shows the ground and hulls beneath it, glitters and dims under a cloud's shade, from dawn to night

[Review](../../../.orchestrate/evidence/WATERS/WP8-review.md)

## WP24 Calm chart water reflects the scene, and rough chart water copies only its shallows

[Review](../../../.orchestrate/evidence/WATERS/WP24-review.md)

## WP9 Water runs down a channel from the lake to the sea: its surface follows the slope, its ripples and foam travel with the current, and a float is carried down to the sea

[Review](../../../.orchestrate/evidence/WATERS/WP9-review.md)

## WP25 A few stations check the Metal surf query against the model

## WP15 The camera goes under water: the waterline crosses the lens, and the surface overhead shows the sky through a bright window

[Review](../../../.orchestrate/evidence/WATERS/WP15-review.md)

## WP16 Under water the Sun casts a moving net of light on the bed and plays on the hull, shafts of light stand in the water, and the picture stays readable as the camera goes down

WP16.6 and WP16.7 changed ([log](LOG.md#wp16-bed-net-and-keel-parked)). Resume at `da0e65a1d`.

## WP26 Shallow sunbeams and the water shadow beside the keel read in motion on Metal and in Chrome

Resume on WP16 with the support work in the [handoff](../../../.orchestrate/evidence/WATERS/WP26-handoff.md).
Begin with the [receiver diagnostic](DESIGN.md#the-net-on-the-hull-and-a-sunk-float).

## WP20 A pitching crest seen close is drawn whole, with no tabs, strands, bands or flashing patch on its face, on the Mac and in Chrome

Begin with WP20.1 and WP20.4. [WP13's reading](LOG.md#wp13-face-finish-parked) is a lead only. Repair only a stage a diagnosis names ([risk 18](DESIGN.md#risks)), on the
target and in the wind that show the cue. Without one, or after three failed looks, end `BLOCKED`.

## WP10 A visitor takes the water from glassy calm to gale, raises and lowers the lake, and goes from dawn to night with the controls, and it holds up in motion, on the Mac and in Chrome

A defect in `APPLE-PRESENTATION`'s reconstructor, not the water's inputs, goes to that module's log.

## WP14 Still water mirrors the hills, trees and far shore that the camera cannot see, on the Mac and in Chrome

Ask `SCENE-VIEWS` through [its interface](../SCENE-VIEWS/DESIGN.md#what-the-consumer-reads), and log what it lacks as a proposal.

## WP11 On the Mac's Apple recipe the water runs with MetalFX and the governor, its cadence on the built-in display is measured, and the module is closed

Run WP11.1's check first; if it fails, end `BLOCKED needs_dependency`. WP11.6 needs the owner's attended sitting; do the others first.

## WP27 A spike settles whether local refinement can recover a joined net on submerged receivers at game speed

[Spike decision](DESIGN.md#the-net-on-the-deeper-beds).
