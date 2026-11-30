# WATERS plan

[Items](DONE.json), [log](LOG.md). First read [handoff](DESIGN.md#proof-and-builder-handoff),
[baselines](../ARCHITECTURE.md#exact-baselines).

## Open for the human

- Assumption: a fast test aims for about 2 s alone on a quiet Mac.
- Assumption: WATERS reads prepared river flow. Floods, dam breaks and travelling levels are outside scope. [Water map](DESIGN.md#the-water-map)
- Assumption: hull spray at chase distance, the attached sheet at the hull and a rising gas cloud remain parked. [Scope](DESIGN.md#purpose-and-scope)
- Assumption: WP14 mirrors the two water levels covering the most screen area. Other levels use the screen, sky or ground reflection. [Mirror views](DESIGN.md#mirror-views-scenery-the-camera-cannot-see)
- Assumption: record routine cost on Mac at 2560×1440 until the showcase extent exists. WP20’s unloaded 67% comparison requires visual acceptance on both targets. WP27’s promotion decision also uses paired 67% measurements. [Cost account](DESIGN.md#cost-account) · [WP20](DESIGN.md#breaking-surf-seen-from-the-beach-wp20) · [WP27](DESIGN.md#underwater-light-spike-wp27)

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

Resume `build/waters` at `4a94a3cdd370`. Use the four accepted studies and WP16’s reviewed views.
Verify the retained tooling and repair the Metal and Chrome probes. [Handoff](../../../.orchestrate/evidence/WATERS/WP26-handoff.md) · [Proof for WP26](DESIGN.md#proof-for-wp26).

## WP28 The full early-time Metal sea comparison runs in the long tier

The full-grid check in `crates/thrum-sea/tests/ambient_gpu.rs` already waits for the submitted frame’s
readback. Its production-size f64 comparison shares the fast runner’s deadline. At `17eb0a5b0165`
it passed in 6.004 s on attempt one, then timed out at 10.009 s in parallel and 30.020 s in the serial
retry. Move that one check intact under the [test tiers](../../../ORCHESTRATE.md#test-tiers).
[Coverage and deferred fault](DESIGN.md#early-time-native-ambient-comparison-wp28).

## WP27 One spike diagnoses the receiver caustic net, shallow shafts and water shadow beside the keel

After the WP28 test repair, start from
the merged WP26 renderer and its sealed studies. Diagnose the receiver caustic net, shallow shafts
and shadow beside the keel together. The diagnosis can close the spike. At most one prototype
follows if the evidence and cost justify it. [Decision and stopping conditions](DESIGN.md#underwater-light-spike-wp27).

## WP10 A visitor takes the water from glassy calm to gale, raises and lowers the lake, and goes from dawn to night with the controls, and it holds up in motion, on the Mac and in Chrome

A defect in `APPLE-PRESENTATION`'s reconstructor, not the water's inputs, goes to that module's log.
Resume from the [WP10 handoff](../../../.orchestrate/evidence/WATERS/WP10-handoff.md) and the builder's
checkpoint `33c45f199faa` on `build/waters-wp28`. For WP10.10, apply the
[physical profile's cascade admission](DESIGN.md#capabilities-recipes-limits-and-knobs) first. In the
running example, compare complete same-tick body answers at zero and positive radius across both cadence
settings, including a held view with power in the finest band. Check the omitted-cutoff default with
that band active as well. WP10.10 includes the screen-space reflection controls.
WP14.7 exercises mirror-view count and extent once water requests views from the scene.

## WP14 Still water mirrors the hills, trees and far shore that the camera cannot see, on the Mac and in Chrome

Ask `SCENE-VIEWS` through [its interface](../SCENE-VIEWS/DESIGN.md#what-the-consumer-reads), and log what it lacks as a proposal.

## WP11 On the Mac's Apple recipe the water runs with MetalFX and the governor, its cadence on the built-in display is measured, and the module is closed

Run WP11.1's check first; if it fails, end `BLOCKED needs_dependency`. WP11.6 needs the owner's attended sitting; do the others first.

## WP20 Lines of surf roll along the beach, curl and leave foam that washes back, on the Mac and in Chrome

Parked after the bounded candidate’s first whole-beach look on portable Metal at 1×. At the gale
handoff, isolated folded white sheets broke up the surf line along the shore. Speckles covered the
shallows, and the wash could not be followed from impact up the beach and back. The lead agreed
with the rejection.

A later revisit starts from the unmerged `build/waters` checkpoint `4643da8d1450` and the
tested renderer `4907a7425f26`. The handoff retains the whole-beach movie, foam-hidden controls,
depth and cut records, and reproducers. WP20.4 passed locally. WP20.1, WP20.2, WP20.3 and WP20.5
remain open. The first-look stop ended this attempt before the candidate’s Chrome review or
unloaded 67% comparison. [Builder handoff](../../../.orchestrate/evidence/WATERS/WP20-handoff.md) ·
[Decision evidence](../../../.orchestrate/evidence/WATERS/WP20/bounded-strip/README.md).
