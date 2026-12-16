# WATERS plan

[Items](DONE.json), [log](LOG.md). First read [handoff](DESIGN.md#proof-and-builder-handoff),
[baselines](../ARCHITECTURE.md#exact-baselines).

## Current delivery and remaining work

Use [Water in play](DESIGN.md#water-in-play-16-december-2026) for the system under test and
[the engine scenes](../../../examples/water/README.md#walks-and-the-dock) to run it.
Retain existing review IDs and dependencies. A builder result, a comparison under load and
a signed-off work package mean different things.

1. WP41 stays first. Preserve the command line and record identity for Content Loop, Game SDK,
   Terrain, Vegetation and Platform Runtime Web. The merged tool requires a written disposition
   for each finding. Its separate review remains outstanding.
2. Check the vented barrel at several sill heights and the launch through puncture, asymmetric
   flooding, overtopping and full immersion. Compare volume receipts, hull motion, jet contact
   and visible cut-outs together on both devices. Keep these cases beside the WP36 preset
   comparisons and the WP38 impact and hull work.
3. Check all three banks and the reef in approach, at contact and on exit. WP53 covers the
   partly submerged silhouette. WP49 covers off-screen scenery on a grade. WP20's old beach
   evidence cannot qualify the new transect solver. Inspect a full incident cycle, first contact,
   hollow, spray and the post-break surge, with a second view facing along the crest. Change
   one physical input at a time and verify that no camera edit changes the break.
   Include the new beach section and compare reflected sunlight, moving bed detail and
   the wet edge through a full cycle. Repeat the walk under cloud shadow with a clear
   control. Check bright crests for clipping and the inside wall for lost detail.
   Include the second-interface and cheaper plane modes. Look for abrupt switches at
   the chart limits. Check agitation beneath the lip against the subsequent wash,
   sample the last row of the viewport and compare a still camera with a walking one.
4. Qualify the cost and continuity work in WP42–WP48, WP50 and WP51 against the same
   controls and device recipes. WP37 needs the measured settings matrix, tail intervals,
   real-time recordings and cost dispositions. Attribute any run below the 30 fps floor and
   preserve more expensive settings. A 960×540 diagnostic alone cannot close WP37 or WP11.
5. The shared-particle handoff in WP38 and WP40, hardware rays in WP39 and attended panel
   qualification in WP11 retain their declared dependencies. The existing bounded spray path
   stays available while those dependencies are outstanding.

## Open for the human

- Assumption: a fast test aims for about 2 s alone on a quiet Mac.
- Assumption: WATERS reads prepared river flow at a live gauge. Dam breaks and travelling fronts are outside scope. [Water map](DESIGN.md#the-water-map)
- Assumption: the attached sheet at the hull and a rising gas cloud remain parked. [Scope](DESIGN.md#purpose-and-scope)
- Assumption: water quality is four presets, Low to Ultra, over seven settings. High is today's water and the default; this Mac's default is the owner's choice from WP37's record. [Quality settings](DESIGN.md#quality-settings-and-presets-wp36)
- Assumption: spray and splashes are drawn by a new module, `PARTICLES`. Spray off breaking waves (WP40) replaces the present crest spray only if it looks at least as good. [Thrown water](DESIGN.md#thrown-water-spray-and-splashes-wp38)
- Assumption: reflection by ray runs on the Apple recipe only, in Ultra and not in High, and a default is the owner's choice. Off screen it shows flat-coloured stand-ins. [Reflection by ray](DESIGN.md#reflection-by-ray-wp39)
- Assumption: shelter behind buildings, lamps under water and many waters in one large map are not planned here. [The bar](DESIGN.md#the-bar-of-12-december-2026-grand-theft-auto-vi)
- Assumption: WP11's one panel sitting follows WP36 and WP37 and runs at the default preset. WP38, WP40 and WP39 follow it.
- Assumption: WP14 mirrors the two water levels covering the most screen area. Other levels use the screen, sky or ground reflection. [Mirror views](DESIGN.md#mirror-views-scenery-the-camera-cannot-see)
- Assumption: record routine cost on Mac at 2560×1440 until the showcase extent exists. WP20’s unloaded 67% comparison requires visual acceptance on both targets. [Cost account](DESIGN.md#cost-account) · [WP20](DESIGN.md#breaking-surf-seen-from-the-beach-wp20)
- Assumption: a cost tripwire that trips needs the builder's written finding before its record checks. No figure fails by its size. [Cost records](DESIGN.md#a-cost-tripwire-that-trips-is-answered-by-the-builder-not-by-the-script-wp41)

## WP1 The CPU works out where water lies: done

[Review](../../../.orchestrate/evidence/WATERS/WP1-review.md)

## WP12 On the CPU a swell turns, rises and breaks at a beach: done

[Review](../../../.orchestrate/evidence/WATERS/WP12-review.md)

## WP2 An open sea in a trade wind draws under the engine's sky: done

[Review](../../../.orchestrate/evidence/WATERS/WP2-review.md)

## WP3 The same sea draws in Chrome: done

[Review](../../../.orchestrate/evidence/WATERS/WP3-review.md)

## WP4 A lake lies in a hollow of the hills and the sea meets a beach: done

[Review](../../../.orchestrate/evidence/WATERS/WP4-review.md)

## WP5 A float and a small craft ride the waves: done

[Review](../../../.orchestrate/evidence/WATERS/WP5-review.md)

## WP6 The craft leaves a wake that spreads behind it, and a dropped stone sends rings: done

[Review](../../../.orchestrate/evidence/WATERS/WP6-review.md)

## WP7 Whitecaps, the craft's foam trail and foam on the beach: done

[Review](../../../.orchestrate/evidence/WATERS/WP7-review.md)

## WP18 Craft trail ageing in the fast suite: done

[Review](../../../.orchestrate/evidence/WATERS/WP18-review.md)

## WP17 Small water checks in the fast suite: done

[Review](../../../.orchestrate/evidence/WATERS/WP17-review.md)

## WP13 Swell breaks into white water on the beach, on the Mac and in Chrome: done

[Review](../../../.orchestrate/evidence/WATERS/WP13-review.md)

## WP22 The water scene's tests compile for Linux and Windows again

## WP21 With surf in view, a float gets the sea's height within two ticks: done

[Review](../../../.orchestrate/evidence/WATERS/WP21-review.md)

## WP19 Floats in a gale's surf get the crest's height in time: done

[Review](../../../.orchestrate/evidence/WATERS/WP19-review.md)

## WP23 The water's reflection and shade tests compile for Linux and Windows too

## WP8 Water reflects the sky, Sun, shores and craft, from dawn to night: done

[Review](../../../.orchestrate/evidence/WATERS/WP8-review.md)

## WP24 Calm chart water reflects the scene, and rough chart water copies only its shallows

[Review](../../../.orchestrate/evidence/WATERS/WP24-review.md)

## WP9 Water runs down a channel from the lake to the sea: done

[Review](../../../.orchestrate/evidence/WATERS/WP9-review.md)

## WP25 A few stations check the Metal surf query against the model

## WP15 The camera goes under water: done

[Review](../../../.orchestrate/evidence/WATERS/WP15-review.md)

## WP16 Light under water, the net on the bed and the shafts: done

[Review](../../../.orchestrate/evidence/WATERS/WP16-review.md)

## WP26 Restored underwater light on Metal and Chrome: done

[Review](../../../.orchestrate/evidence/WATERS/WP26-review.md)

## WP28 Early-time Metal sea comparison in the long tier: done

[Review](../../../.orchestrate/evidence/WATERS/WP28-review.md)

## WP27 Receiver caustic net, shallow shafts and keel shadow spike: done

[Review](../../../.orchestrate/evidence/WATERS/WP27-review.md)

## WP29 Ten-minute fleet checks in the long tier: done

[Review](../../../.orchestrate/evidence/WATERS/WP29-review.md)

## WP10 A visitor takes the water from glassy calm to gale and from dawn to night with the controls: done

[Review](../../../.orchestrate/evidence/WATERS/WP10-review.md)

## WP31 The powered craft stays in contact with the open sea through a ten-minute gale

## WP14 Still water mirrors what the camera cannot see: done

[Review](../../../.orchestrate/evidence/WATERS/WP14-review.md)

## WP33 Water in a gale holds still when time is held: done

[Review](../../../.orchestrate/evidence/WATERS/WP33-review.md)

## WP30 In a gale the open sea has sharp breaking crests, foam that grows at the lip and trails downwind, and coherent wave faces up close

When the racer needs exposed Gale, resume from the [handoff](../../../.orchestrate/evidence/WATERS/WP30-handoff.md).
Apply the [candidate and stop rule](DESIGN.md#gale-crests-and-whitewater-wp30) before WP35.

## WP32 Still-water silhouette polish under TAAU: done

[Review](../../../.orchestrate/evidence/WATERS/WP32-review.md)

## WP34 Reflected bank as the channel meets the sea: done

[Review](../../../.orchestrate/evidence/WATERS/WP34-review.md)

## WP52 Resizing the foam window checks resampled stocks instead of a cleared bank: done

[Review](../../../.orchestrate/evidence/WATERS/WP52-review.md)

## WP41 A water cost tripwire that trips is answered by what its builder found, and never by the script

This check can be reviewed independently of WP36. Content Loop, Game SDK, Terrain,
Vegetation and Platform Runtime Web use WP41 as their dependency. WP37.1 uses the same
command line.
[Design](DESIGN.md#a-cost-tripwire-that-trips-is-answered-by-the-builder-not-by-the-script-wp41)

## WP36 Water has quality presets from Low to Ultra, chosen at launch or from the controls, and a float rides the same sea at every one

High prepares what the water prepares today. Level values are yours, by measurement and by eye. Keep
WP36.3's recordings: WP37 and WP40 are judged beside them.
[Design](DESIGN.md#quality-settings-and-presets-wp36)

## WP53 Flowing water meets an emergent rock without a moving dotted rim at Medium quality on Mac and Chrome

Take [reduced-gather rock contact](DESIGN.md#rock-waterline-contact-at-reduced-gather-resolution-wp53)
after round one and WP41, ahead of WP49.

## WP49 A sloping river keeps the trees and banks in its reflection as they leave the screen

Compare [River Bend](DESIGN.md#river-bend-mirrors-wp49) against WP36 High using RIVERS WP16.
Give RIVERS WP17 the replay and off-screen interval.

## WP50 A player can spend less time refining river depth and still see the current

[Design](DESIGN.md#surveyed-surface-cost-wp50-and-wp51)

## WP51 The bend draws less dry ground without cutting into its banks

[Design](DESIGN.md#surveyed-surface-cost-wp50-and-wp51)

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

Parked for the racer, after WP30. WP35.1 takes the finished-Gale stills from WP11.2.
WP35.2 takes the low-Sun craft sequence from WP11.7. [Prior Apple views](../../../.orchestrate/evidence/WATERS/WP11/resumed-fresh-look.md)

## WP20 Lines of surf roll along the beach, curl and leave foam that washes back, on the Mac and in Chrome

Parked. [Builder handoff](../../../.orchestrate/evidence/WATERS/WP20-handoff.md)
