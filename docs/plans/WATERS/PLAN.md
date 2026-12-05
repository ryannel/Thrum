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

[Review](../../../.orchestrate/evidence/WATERS/WP29-review.md)

## WP10 A visitor takes the water from glassy calm to gale, raises and lowers the lake, and goes from dawn to night with the controls, and it holds up in motion, on the Mac and in Chrome

[Review](../../../.orchestrate/evidence/WATERS/WP10-review.md)

## WP31 The powered craft stays in contact with the open sea through a ten-minute gale

Land the [craft force repair](DESIGN.md#craft-contact-in-a-head-sea-wp31) before WP14 resumes.
Run the full Metal gale and the five CPU cases in the items. If the repair changes the 12 m/s Trade
craft's response to its own wake, repeat the [WP10 craft pass](../../../.orchestrate/evidence/WATERS/WP10/craft-stability/README.md).

## WP14 Still water mirrors the hills, trees and far shore that the camera cannot see, on the Mac and in Chrome

Ask `SCENE-VIEWS` through [its interface](../SCENE-VIEWS/DESIGN.md#what-the-consumer-reads), and log what it lacks as a proposal.
Use the retained [dawn hold and craft crossing](../../../.orchestrate/evidence/WATERS/WP14-review/b7526d52/hold.mp4),
[pan](../../../.orchestrate/evidence/WATERS/WP14-review/b7526d52/pan-dawn.mp4) and
[cut](../../../.orchestrate/evidence/WATERS/WP14-review/b7526d52/cut.mp4) with its
[history receipt](../../../.orchestrate/evidence/WATERS/WP14-review/b7526d52/cut.json) for WP14.6.

## WP33 Water in a gale holds still when time is held: the island submits the same picture on every frame at one time and camera

Main's `workspace-tests` fails on this now and then, so it goes first. Start from the
[design](DESIGN.md#held-frames-repeat-wp33) and the [planner's probes](../../../.orchestrate/evidence/WATERS/WP33/diagnosis.md):
they say what the fault is not. The next step is to read back, on a differing frame and a commonest frame of
one hold, what the surface's vertex stage reads and the surface's depth; if those are the same bits, the fault
arises in the draw. Write the held tests first, with their two fixtures a yard, and see them fail at the cost
route's yard camera 7. `PUDDLES` WP7 waits for this work package.

## WP30 In a gale the open sea has sharp breaking crests, foam that grows at the lip and trails downwind, and coherent wave faces up close

Parked until the racer needs exposed Gale. Resume `build/waters-wp33` at `2252dffbd6ff` with its
saved mixed-map regression and cleanup. WP30.1/.2/.5/.6 retain their passes. WP30.3/.4 remain open.
[Handoff, ablations and patch](../../../.orchestrate/evidence/WATERS/WP30-handoff.md)

Try one render-only candidate on portable Metal, with geometry and lighting independently switchable.

- Replace offshore lift with horizontal choppiness in the existing wave sum. Seed foam where the
  proposed horizontal map's signed determinant crosses zero, before limiting the draw to prevent
  folds. Register birth and spray to the drawn lip, carry aged stock downwind, and use the limited
  map for normals, motion and bounds. Preserve body queries, wind response and mixed-map ownership.
  [Whitecap deformation](https://liris.cnrs.fr/Documents/Liris-5812.pdf)
- The direct Sun dominates the turn lane. The shader reduces filtered slope covariance to a scalar
  GGX roughness. With geometry fixed, compare covariance before and after compression. Use the
  resolved mean for the face normal and unresolved footprint covariance, including sub-cascade
  variance once, for anisotropic GGX widths and orientation. Look for tight glints on resolved near
  faces and broader, stable glitter in the distance. Retain the direct Sun and reuse the existing
  field reads and passes. [Ocean lighting across footprints](https://www-evasion.imag.fr/Publications/2010/BNH10/)

Match the retained forcing, camera, tick and warm-up. Check the foam-hidden summit and stocks.
Judge the unmarked sea at 1× around ticks 400 and 620, at another break and at startup tick 1007.
Keep middle-distance caps and low-Sun glitter legible. Park on the first failed whole look.
Only a convincing candidate earns both production matrices and the integrated cost comparison.
[Inspection and shipped references](DESIGN.md#gale-crests-and-whitewater-wp30)

## WP32 Temporal polish for the moving staircase on a still-water silhouette under TAAU

Late in the seven-second dawn hold, a small staircase moves along the reflected ridge's right slope
beside the passing craft. The camera and ridge are stationary. Revisit that crossing on portable Metal
at 67% render scale and 2560×1440 output. The [full-speed hold](../../../.orchestrate/evidence/WATERS/WP14-review/b7526d52/hold.mp4)
shows the player view. The [frames 77 and 91](../../../.orchestrate/evidence/WATERS/WP14-review/b7526d52/ridge-crossing-detail.png)
locate the defect for diagnosis.

## WP11 On the Mac's Apple recipe the water runs with MetalFX and the governor, its cadence on the built-in display is measured, and the module is closed

Run WP11.1's check first; if it fails, end `BLOCKED needs_dependency`. WP11.6 needs the owner's attended sitting; do the others first.

## WP20 Lines of surf roll along the beach, curl and leave foam that washes back, on the Mac and in Chrome

Parked. For a later revisit, resume at `4643da8d1450` on `build/waters`. [Builder handoff](../../../.orchestrate/evidence/WATERS/WP20-handoff.md)
