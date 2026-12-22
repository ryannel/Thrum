# WATERS plan

[Items](DONE.json), [log](LOG.md). First read [handoff](DESIGN.md#proof-and-builder-handoff),
[baselines](../ARCHITECTURE.md#exact-baselines).

## Current delivery and remaining work

The first release takes WP36, WP53, WP49, WP50 and WP55, in that order. The rest of the queue is later, by [the north star](../NORTH-STAR.md).
WP43, WP47 and WP48 have their code and tests on `main` already, and their closing proof waits.

The checks a water session makes on hulls, taps, walks and surf are in
[what to compare on the water](DESIGN.md#what-to-compare-on-the-water). Use [the scene controls](../../../examples/water/README.md#walks-and-the-dock).

## Open for the human

- Assume about two quiet seconds per fast test. Keep travelling fronts, attached hull
  sheets, rising gas clouds, building shelter and submerged lamps outside this review.
- Keep four [presets](DESIGN.md#quality-settings-and-presets-wp36). The owner chooses
  defaults after WP37. WP11 follows at that preset, before WP38, WP40 and WP39.
- PARTICLES takes crest spray only at equal or better quality. Ray reflections remain
  Apple Ultra candidates. The two dominant levels keep mirrors, others use screen,
  ground and sky.
- Preserve the [cost account](DESIGN.md#cost-account) and WP20's unloaded 67% comparison
  after visual acceptance on both targets.

## WP1 The CPU works out where water lies: done

## WP12 On the CPU a swell turns, rises and breaks at a beach: done

## WP2 An open sea in a trade wind draws under the engine's sky: done

## WP3 The same sea draws in Chrome: done

## WP4 A lake lies in a hollow of the hills and the sea meets a beach: done

## WP5 A float and a small craft ride the waves: done

## WP6 The craft leaves a wake that spreads behind it, and a dropped stone sends rings: done

## WP7 Whitecaps, the craft's foam trail and foam on the beach: done

## WP18 Craft trail ageing in the fast suite: done

## WP17 Small water checks in the fast suite: done

## WP13 Swell breaks into white water on the beach, on the Mac and in Chrome: done

## WP22 The water scene's tests compile for Linux and Windows again

## WP21 With surf in view, a float gets the sea's height within two ticks: done

## WP19 Floats in a gale's surf get the crest's height in time: done

## WP23 The water's reflection and shade tests compile for Linux and Windows too

## WP8 Water reflects the sky, Sun, shores and craft, from dawn to night: done

## WP24 Calm chart water reflects the scene, and rough chart water copies only its shallows

## WP9 Water runs down a channel from the lake to the sea: done

## WP25 A few stations check the Metal surf query against the model

## WP15 The camera goes under water: done

## WP16 Light under water, the net on the bed and the shafts: done

## WP26 Restored underwater light on Metal and Chrome: done

## WP28 Early-time Metal sea comparison in the long tier: done

## WP27 Receiver caustic net, shallow shafts and keel shadow spike: done

## WP29 Ten-minute fleet checks in the long tier: done

## WP10 A visitor takes the water from glassy calm to gale and from dawn to night with the controls: done

## WP31 The powered craft stays in contact with the open sea through a ten-minute gale

Keep the [three-speed Metal check](../../../.orchestrate/evidence/CLOUDS/crossing-light/gale/README.md)
with the immersed-volume model. In particular run the 15 m/s head sea past tick 12,556.
The calm equilibrium and the CPU swell alone missed the loss of contact there.

## WP14 Still water mirrors what the camera cannot see: done

## WP33 Water in a gale holds still when time is held: done

## WP30 In a gale the open sea has sharp breaking crests, foam that grows at the lip and trails downwind, and coherent wave faces up close

When the racer needs exposed Gale, resume from the [handoff](../../../.orchestrate/evidence/WATERS/WP30-handoff.md).
Apply the [candidate and stop rule](DESIGN.md#gale-crests-and-whitewater-wp30) before WP35.

## WP32 Still-water silhouette polish under TAAU: done

## WP34 Reflected bank as the channel meets the sea: done

## WP52 Resizing the foam window checks resampled stocks instead of a cleared bank: done

## WP41 A water cost tripwire that trips is answered by what its builder found, and never by the script: done

## WP54 The water scene's tests wait for the island by the clock

Ahead of WP36. Change only the wait in `examples/water`.
[Design](DESIGN.md#the-scene-tests-wait-for-the-cooked-island-by-the-clock-wp54)

## WP36 Water has quality presets from Low to Ultra, chosen at launch or from the controls, and a float rides the same sea at every one

High prepares what the water prepares today. Level values are yours, by measurement and by eye. Keep
WP36.3's recordings: WP37 and WP40 are judged beside them.
[Design](DESIGN.md#quality-settings-and-presets-wp36)

## WP53 Flowing water meets an emergent rock without a moving dotted rim at Medium quality on Mac and Chrome

Take [reduced-gather rock contact](DESIGN.md#rock-waterline-contact-at-reduced-gather-resolution-wp53)
after round one and WP41, ahead of WP49.

## WP49 A sloping river keeps the trees and banks in its reflection as they leave the screen

Compare [River Bend](DESIGN.md#river-bend-mirrors-wp49) against WP36 High using the surveyed reach of RIVERS WP18.
Give RIVERS WP17 the replay and off-screen interval.

## WP50 A river costs less to draw, by refining less depth and skipping dry ground, and you still see the current

WP51 joined this package on 22 December 2026. Both mechanisms are on `main`; the matched records, the takes and the
public setting are left. [Design](DESIGN.md#surveyed-surface-cost-wp50-and-wp51)

## WP55 The river no longer shows a straight cut when your eye dips to the surface

For the first release, after `PUDDLES` WP10, which still edits the same files. A focused river lens and a bed that fades at the
horizon landed on 22 December. Judge what is left of the cut first. [Design](DESIGN.md#the-eye-passing-through-a-river-wp55)

## WP42 The water's window grows and goes full screen with the camera under water or the field overlay on

[Design](DESIGN.md#the-window-grows-with-the-lens-or-the-overlay-on-wp42)

## WP43 In rain and over a river, a camera well above the water does none of the underwater lens's work

Leave wake admission to WP37. [Design](DESIGN.md#a-dry-camera-in-rain-and-over-a-river-wp43)

## WP44 At night the water builds no net of light that nothing shows

[Design](DESIGN.md#no-net-of-light-at-night-wp44)

## WP45 Sampling the water map for a frame copies and floods only what a moved level changed, and every answer stays the same

No answer moves by a bit: change no expectation.
[Design](DESIGN.md#one-sample-of-the-map-shared-and-built-once-a-tick-wp45-wp46)

## WP46 While a tide or a lake's level moves, the bed is flooded once a tick and not once a frame, and the shoreline still creeps smoothly

[Design](DESIGN.md#one-sample-of-the-map-shared-and-built-once-a-tick-wp45-wp46)

## WP47 A wake over several depths and currents sums its sources once for each region, with the same waves

Record the gauge heights from main before changing the step.
[Design](DESIGN.md#a-wakes-sources-are-summed-once-a-region-wp47)

## WP48 A craft under way no longer re-labels its wake's windows on the frames that draw it

Measure release-profile labelling first. Log each level’s step and lead.
[Design](DESIGN.md#labelling-leaves-the-tick-that-uses-it-wp48)

## WP37 Water costs less at the same look, and how near each preset comes to the display's refresh and to 30 frames a second on this Mac is on record

Explain the portable recipe's present and tone-encode growth first. Three trials a pass, then move on. Ask
for no quiet machine. Profile whitewater before its trials (review finding W2-6). [Measured account](DESIGN.md#speed-at-each-preset-wp37)

## WP11 Water on the Mac qualifies under MetalFX and the governor, and both recipes have a measured built-in-panel cadence

After WP36 and WP37 land:

1. Re-establish .1, .3–.5 and .9–.10 from the [indexed proofs](../../../.orchestrate/evidence/WATERS/WP11-handoff.md)
   where their inputs still match, and confirm .2's and .8's views on the final merged revision.
2. Pin that revision for .6. The lead builds and cooks, runs both capture-off recipes together through
   `scripts/panel_sitting.py`, then attaches the device result to the ledger.
   [Sitting procedure](../../../.orchestrate/evidence/WATERS/WP11/attended-run.md)

## WP38 A hull throws spray from its bow and a rooster tail behind it, and what drops in raises a splash

[Design](DESIGN.md#thrown-water-spray-and-splashes-wp38)

## WP40 Breaking crests and the breaker on the beach throw spray that the wind carries, drawn as particles in place of the crest spray pass

Remove the crest spray pass only if WP40.2's second point passes; otherwise keep it and end `BLOCKED` with
the paired views. [Design](DESIGN.md#thrown-water-spray-and-splashes-wp38)

## WP39 On a Mac that traces rays, water reflects the scene by ray: rough water carries a broken image of its bank, and water at any level reflects what the camera cannot see

Set the levels' extents from `RAY-TRACING` WP8's cost record. Keep `RAY-TRACING` WP9's candidate preparation
working for what this adds. [Design](DESIGN.md#reflection-by-ray-wp39)

## WP35 The finished racer Gale holds up under MetalFX from the chase camera and from 40 m

WP35.1 takes the finished-Gale stills from WP11.2.
WP35.2 takes the low-Sun craft sequence from WP11.7. [Prior Apple views](../../../.orchestrate/evidence/WATERS/WP11/resumed-fresh-look.md)

## WP20 Lines of surf roll along the beach, curl and leave foam that washes back, on the Mac and in Chrome

[Builder handoff](../../../.orchestrate/evidence/WATERS/WP20-handoff.md)
