# RIVERS plan

Streams, rivers and waterfalls in the one water system. [Design](DESIGN.md) · [done-when file](DONE.json) ·
[log](LOG.md) · [module list](../ARCHITECTURE.md) · [`WATERS`](../WATERS/DESIGN.md)

Before any work package, read [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff),
[the rulings](../ARCHITECTURE.md#seam-rulings-for-rivers) and [Exact baselines](../ARCHITECTURE.md#exact-baselines).

## Current delivery and remaining work

[The routed reach](DESIGN.md#the-routed-reach) and the [engine walks](../../../examples/water/README.md#walks-and-the-dock)
extend the island checks. The two sources of evidence are independent of any outside showcase.

- WP18's last two items need the surveyed-current comparison with registration off and on and per-station
  receipts from the same clock, including dry, limited and disabled bands.
- WP17 needs an eye-height inspection of the moving stock, reflected banks, bed light and
  partly immersed rocks both stationary and through a pan. Inspect a full flood and recession
  from the Alder bank. Use this as the river check for the [waterline
  comparison](../CLOUDS/PLAN.md#next-session-on-water-air-and-light).
  Repeat under a cloud shadow and compare the refracted rock contours
  and glints against the clear pass with identical flow. Compare the surface integral of the columns with admitted and delivered
  volume at intermediate gauges. Follow a wading crossing with and without contact.
- WP18 has both surveys, a CPU guard and a paired Metal recorder. Run the entire
  matrix on the integrated revision. Check the real trace stride against the request,
  verify the separate work counts against both full controls and compare the
  compact draw with the rectangle through a crossing.
- WP19 still needs real-time Metal and Chrome runs with drifting mist. Report the lowest
  rolling-second completion count and longest gap alongside mean cadence. Retain the
  island checks, terrain owners and existing dependencies.

- The owner dropped the waterfall (WP6 and WP11) on 22 December 2026. River routing does not supply a tested waterfall
  renderer or a travelling flood front.

## Open for the human

- Assumption: WP19 reports the 30 fps floor as the lowest count of completed frames in a rolling second of each walk. Report whole-walk cadence and consecutive misses separately.
- Assumption: aim for about two seconds per fast test when run alone on a quiet Mac.
- Assumption: keep the island's river selection opt-in until `WATERS` closes.
- Assumption: RIVERS' river slice can close with the flow-band cadence control declared for the governor without waterfall rendering, which was dropped; governor and MetalFX integration can follow.

## WP1 On the CPU alone, a spring's water runs down a valley, fills a pool to its sill, quickens through a narrows and reaches a lake, and the solved flow is a chart the water map takes

[Review](../../../.orchestrate/evidence/RIVERS/WP1-review.md)

## WP2 On the CPU alone, where the ground drops away the stream leaves it as a waterfall: its path, speed and thickness are worked out, and its water lands in the pool below and runs on

[Review](../../../.orchestrate/evidence/RIVERS/WP2-review.md)

## WP3 On the CPU alone, the river answers its source: it runs deeper, wider and faster as its lake rises, rough in its riffles and smooth in its pools, in a calm as in a gale

[Review](../../../.orchestrate/evidence/RIVERS/WP3-review.md)

## WP8 Small river fixtures keep the solver checks fast

[Review](../../../.orchestrate/evidence/RIVERS/WP8-review.md)

## WP9 Chart gauges and solver determinism run within the fast-suite limit

[Review](../../../.orchestrate/evidence/RIVERS/WP9-review.md)

## WP10 The check that a river file keeps each sample's own gains runs on a small reach

[Review](../../../.orchestrate/evidence/RIVERS/WP10-review.md)

## WP4 On the island a stream runs from a spring through a pool and a narrows to the lake, and a river runs from the lake to the sea; raise the lake and the river swells, and a float rides from the spring to the sea

[Review](../../../.orchestrate/evidence/RIVERS/WP4-review.md)

## WP5 On a windless day the stream still reads as running water: its riffles are rough and glitter, its pools lie glassy, and foam forms below its ledges and behind its rocks and trails away downstream

[Review](../../../.orchestrate/evidence/RIVERS/WP5-review.md)

## WP12 A small solved valley keeps the three wetting checks fast

[Review](../../../.orchestrate/evidence/RIVERS/WP12-review.md)

## WP13 Explain the dry lip and boxy sides of the parked waterfall

[Review](../../../.orchestrate/evidence/RIVERS/WP13-review.md)

## WP14 From under a shallow pool the surface overhead stays whole without the map's bed height colouring it, and the hourly GPU check passes again: done

[Review](../../../.orchestrate/evidence/RIVERS/WP14-review.md)

## WP15 The check that river controls rebuild nothing and keep the foam runs on a small world, and the hourly GPU check stops timing out on it: done

[Review](../../../.orchestrate/evidence/RIVERS/WP15-review.md)

## WP20 The flow opt-out check accounts for hull clearance on shared crests, and the hourly GPU check passes again

The [original repair](DESIGN.md#hull-clearance-in-the-flow-opt-out-receipt-wp20) is in place.
Keep `examples/water/tests/fixtures/flow-opt-out-pre-wp5.json` frozen. Account for
subsequent shared surface lighting constants in both arms of the storage test.

## WP18 Two valley walks show where mapped water and mist spend a frame, and a game can tell why its river isn't moving

Use [surveyed valley cost](DESIGN.md#surveyed-valley-cost-wp18-and-wp19). Supply the reusable `scripts/valley_cost.py`
guard and verify entry points. Guard runs the named CPU cases including the owning crate’s
tests. Verify reads the named package’s working-folder records without opening a device.
Reject absent, mismatched and partial runs. Keep collection separate under the device lock.
Give WATERS and ATMOSPHERE separate extensions for their checks so they can build in parallel.
WP16 joined this package on 22 December 2026: its code, its CPU cases and most of its documentation are on `main`. What is left is the
example's two runs, with the river registered and without, under [one surveyed reach](DESIGN.md#one-surveyed-reach-wp16).

## WP17 River Bend reads as flowing water at walking height with the camera still and through a pan

After WATERS WP49, complete [River Bend in motion](DESIGN.md#river-bend-in-motion-wp17).
The appearance clip and rejected still are `reels/river-bend.mp4` and `th-live2/00000.png`
under `/Users/ryannel/Workspace/asset-library/tmp/grove`. Keep both target videos in evidence.

## WP19 A player can walk both valleys with flowing water and drifting mist

Use [measurement and promotion](DESIGN.md#measurement-and-promotion) after ATMOSPHERE WP24 and WP28, WATERS WP50 and CLOUDS WP51. ATMOSPHERE WP27 is later than the release. Publish the settings and measured limits with the SDK example. Keep the full choices available. Report target and floor separately. The
target is the first release's: a steady 60 frames a second and never below 30. The design's 120 Hz aim is later work.

## WP7 A visitor raises the lake, sets the stream's flow and takes the day from dawn to night, and the rivers hold up in motion, in shade and from under water, on the Mac and in Chrome

Qualify the delivered river slice (`examples/water`'s river selection without falls: the spring stream, its
riffle, pool, sill, narrows and foam, and the lake-outlet river). If `WATERS` already applies the lent Sun
visibility on the river surface and foam, WP7.3 proves it without duplicating the read. A defect in the
reconstructor, and not in what the water writes, goes to `APPLE-PRESENTATION`'s log. Keep `water-scene`'s
device-requiring test count within `.config/shape-baseline.json` ([the GPU test count ratchet](../../../ORCHESTRATE.md#what-keeps-the-merge-tier-fast)),
testing pure control/parameter logic on CPU or folding redundant device cases where needed.
