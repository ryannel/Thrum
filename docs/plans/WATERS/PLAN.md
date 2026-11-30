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

Resume at `796ea49acafe` on `build/waters-wp28`. Start with the surface-relative twilight Gale retake and
the noon 10 m crest section in [Gale crests and whitewater](DESIGN.md#gale-crests-and-whitewater-wp10).
The [builder handoff](../../../.orchestrate/evidence/WATERS/WP10-handoff.md) records passes for WP10.6 and
WP10.10–12 and identifies the unfinished high-lake publication and replay work under the
[live wind and swell interface](DESIGN.md#live-wind-and-swell-wp10).

- **WP10.1, .2.** Exercise a multi-key file and all five presets on both hosts. On the high-lake dive with the craft, switch between Trade and Strong while the five physical values stay fixed. Compare the three committed target powers and the lake band gain with each authored startup endpoint, then repeat via named parameter files.
- **WP10.6, .15.** Capture the 30-second wind sweep. For replay, retarget mid-response with a sheltered float, a stage edit and a query in flight. Choose a station with a nonzero long-wave gain and distinct wind targets. Compare the CPU fallback at the float's use ticks for the two preparation schedules in WP10.15.
- **WP10.3–5, .8.** Compare live endpoints with the five startup winds. Judge the complete exposed gale
  and its motion against the references, with the 1 m clearance recorded. Inspect the sheltered lake's
  short steep waves and the sea's whitecaps at 1, 5 and 20 km. Apply the three-look stop in the design.
- **WP10.7, .8, .14.** Inspect the portable TAAU routes on both targets at 1440p output. For stability use consecutive submissions with valid history. For a cut or profile rebuild inspect the first submitted frame. If tick gaps dominate, reduce internal scale and record it alongside source ticks and history validity. Isolate persistent defects with matched reconstruction-on/off takes.
- **WP10.9.** Compare each [field overlay](DESIGN.md#field-overlay-wp10) on both hosts. At matching fixed checkpoints verify that switching it off restores the overlay-off replay exactly.
- **WP10.10–12.** Preserve the [force-band admission and prepared capabilities](DESIGN.md#capabilities-recipes-limits-and-knobs). Repeat the paired sea/lake gale cost on the finished path against the same-view prior. WP14.7 covers mirror-view count and extent.

## WP14 Still water mirrors the hills, trees and far shore that the camera cannot see, on the Mac and in Chrome

Ask `SCENE-VIEWS` through [its interface](../SCENE-VIEWS/DESIGN.md#what-the-consumer-reads), and log what it lacks as a proposal.

## WP11 On the Mac's Apple recipe the water runs with MetalFX and the governor, its cadence on the built-in display is measured, and the module is closed

Run WP11.1's check first; if it fails, end `BLOCKED needs_dependency`. WP11.6 needs the owner's attended sitting; do the others first.

## WP20 Lines of surf roll along the beach, curl and leave foam that washes back, on the Mac and in Chrome

Parked. For a later revisit, resume at `4643da8d1450` on `build/waters`. [Builder handoff](../../../.orchestrate/evidence/WATERS/WP20-handoff.md)
