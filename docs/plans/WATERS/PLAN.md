# WATERS plan

[Items](DONE.json), [log](LOG.md). First read [handoff](DESIGN.md#proof-and-builder-handoff),
[baselines](../ARCHITECTURE.md#exact-baselines).

## Open for the human

- Assumption: a fast test aims for about 2 s alone on a quiet Mac.
- Assumption: WATERS reads prepared river flow. Floods, dam breaks and travelling levels are outside scope. [Water map](DESIGN.md#the-water-map)
- Assumption: hull spray at chase distance, the attached sheet at the hull and a rising gas cloud remain parked. [Scope](DESIGN.md#purpose-and-scope)
- Assumption: WP14 mirrors the two water levels covering the most screen area. Other levels use the screen, sky or ground reflection. [Mirror views](DESIGN.md#mirror-views-scenery-the-camera-cannot-see)
- Assumption: record routine cost on Mac at 2560×1440 until the showcase extent exists. WP20’s unloaded 67% comparison requires visual acceptance on both targets. [Cost account](DESIGN.md#cost-account) · [WP20](DESIGN.md#breaking-surf-seen-from-the-beach-wp20)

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

[Review](../../../.orchestrate/evidence/WATERS/WP16-review.md)

## WP26 The restored WP16 underwater light is verified on Metal and in Chrome

[Review](../../../.orchestrate/evidence/WATERS/WP26-review.md)

## WP28 The full early-time Metal sea comparison runs in the long tier

[Review](../../../.orchestrate/evidence/WATERS/WP28-review.md)

## WP27 One spike diagnoses the receiver caustic net, shallow shafts and water shadow beside the keel

[Review](../../../.orchestrate/evidence/WATERS/WP27-review.md)

## WP29 The ten-minute fleet checks run in the long tier on main

Follow WP28's tier change. Run the three ignored CPU cases in the main-tier build on the branch and keep
the case names and results.

## WP10 A visitor takes the water from glassy calm to gale, raises and lowers the lake, and goes from dawn to night with the controls, and it holds up in motion, on the Mac and in Chrome

Resume the unmerged `build/waters-wp28` at `c31e686e4094`. The checkpoint records builder passes
for WP10.1, .2, .4–.6, .9–.12 and .15. Carry their evidence forward from that branch. The
[handoff](../../../.orchestrate/evidence/WATERS/WP10-handoff.md) records the remaining motion gaps
and the outstanding full workspace check.

- **WP10.3 and .8.** Inspect the settled live and startup views of Calm, Breeze, Trade and Strong at
  1, 10 and 40 m. Use noon, low Sun and twilight on portable Metal, and noon on hardware Chrome.
  Verify the [low-eye receipts](DESIGN.md#above-water-inspection-views-wp10). The Gale crest and foam
  have reached their stop in WP10 and resume in WP30.
- **WP10.7, .14 and the motion part of .8.** Start with continuous portable Metal takes under TAAU at
  1440p output, then complete the missing Chrome routes, particularly the low beach and undersea takes.
  The Gale pan still tests shimmer and glitter stability. Record internal scale, source ticks and
  submitted history validity. Judge each cut or profile reset on its first submitted image and recovery
  on the next continuous image. Use consecutive valid history for the motion and lens inspections;
  isolate a persistent defect with matched reconstruction-on/off takes.
  [Metal receipts](../../../.orchestrate/evidence/WATERS/WP10/continuation/metal-temporal/review.md) ·
  [Chrome counts](../../../.orchestrate/evidence/WATERS/WP10/continuation/chrome-temporal/counts.json)

## WP14 Still water mirrors the hills, trees and far shore that the camera cannot see, on the Mac and in Chrome

Ask `SCENE-VIEWS` through [its interface](../SCENE-VIEWS/DESIGN.md#what-the-consumer-reads), and log what it lacks as a proposal.

## WP30 In a gale the open sea has sharp breaking crests, foam that grows at the lip and trails downwind, and coherent wave faces up close

Start with the [research spike and isolated prototype](DESIGN.md#gale-crests-and-whitewater-wp30).
Use the lead's [noon 10 m frame](../../../.orchestrate/evidence/WATERS/WP10/gale-look-3/metal/noon-10m.png)
as the baseline. Build the selected treatment into the normal sea route once the prototype demonstrates
it. Use the noon 10 m view to compare startup Gale with a settled live selection from Trade, then
continue the wind turn from that selection. Repeat the low-Sun pan on both hosts. Use the retained
WP10 checkpoint for body-query answers and WP10.11's same-view measurements for frame cost.
WP30 follows WP14 so PUDDLES WP7 can proceed on its existing prerequisites.

## WP11 On the Mac's Apple recipe the water runs with MetalFX and the governor, its cadence on the built-in display is measured, and the module is closed

Run WP11.1's check first; if it fails, end `BLOCKED needs_dependency`. WP11.6 needs the owner's attended sitting; do the others first.

## WP20 Lines of surf roll along the beach, curl and leave foam that washes back, on the Mac and in Chrome

Parked. For a later revisit, resume at `4643da8d1450` on `build/waters`. [Builder handoff](../../../.orchestrate/evidence/WATERS/WP20-handoff.md)
