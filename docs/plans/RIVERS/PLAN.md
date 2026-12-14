# RIVERS plan

Streams, rivers and waterfalls in the one water system. [Design](DESIGN.md) · [done-when file](DONE.json) ·
[log](LOG.md) · [module list](../ARCHITECTURE.md) · [`WATERS`](../WATERS/DESIGN.md)

Before any work package, read [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff),
[the rulings](../ARCHITECTURE.md#seam-rulings-for-rivers) and [Exact baselines](../ARCHITECTURE.md#exact-baselines).

## Open for the human

- Assumption: WP19 reports the 30 fps floor as the lowest count of completed frames in a rolling second of each walk. Report whole-walk cadence and consecutive misses separately.
- Assumption: aim for about two seconds per fast test when run alone on a quiet Mac.
- Assumption: keep the island's river selection opt-in until `WATERS` closes.
- Assumption: RIVERS' river slice can close with the flow-band cadence control declared for the governor while waterfall rendering (WP6 and WP11) is parked; governor and MetalFX integration can follow.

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

## WP14 From under a shallow pool the surface overhead stays whole without the map's bed height colouring it, and the hourly GPU check passes again

`main` fails the hourly `gpu-tests` check until this merges. Read
[the unseen bed under a shallow reflection](DESIGN.md#the-unseen-bed-under-a-shallow-reflection-wp14) first.
The shader is `underside_light` in `crates/thrum-water/src/underwater.wgsl`, which `WATERS` owns and this
work package may edit; the guard test stays as it is. WP7's dive captures
(`examples/water/tests/river_wp7_capture.rs`) take WP14.2's sequences.

## WP15 The check that river controls rebuild nothing and keep the foam runs on a small world, and the hourly GPU check stops timing out on it

`main` fails the hourly `gpu-tests` check about one run in three until this merges. Read
[the river controls check on a small world](DESIGN.md#the-river-controls-check-on-a-small-world-wp15)
first. The failing log is
`.git/orchestrate/main-checks/gpu-tests/logs/20261210-004730-e359ed41a6d1-79818-723.stderr` in the main
checkout, and `main-check gpu-tests` lists each attempt's time and load. Shared test support under
`examples/water/tests/support/` may gain what the small world needs; leave the other tests' fixtures as
they are.

## WP16 A game can register a surveyed river and tell why its flow bands are inactive

After round one, use [one surveyed reach](DESIGN.md#one-surveyed-reach-wp16). Publish the
runnable recipe with SDK documentation. Hand the same input path to WATERS WP49.

## WP17 River Bend reads as flowing water at walking height with the camera still and through a pan

After WATERS WP49, complete [River Bend in motion](DESIGN.md#river-bend-in-motion-wp17).
The appearance clip and rejected still are `reels/river-bend.mp4` and `th-live2/00000.png`
under `/Users/ryannel/Workspace/asset-library/tmp/grove`. Keep both target videos in evidence.

## WP18 Two valley walks show where mapped water and mist spend a frame

Use [surveyed valley cost](DESIGN.md#surveyed-valley-cost-wp18-and-wp19). Supply the reusable `scripts/valley_cost.py`
guard and verify entry points. Guard runs the named CPU cases including the owning crate’s
tests. Verify reads the named package’s working-folder records without opening a device.
Reject absent, mismatched and partial runs. Keep collection separate under the device lock.
Give WATERS and ATMOSPHERE separate extensions for their checks so they can build in parallel.

## WP19 A player can walk both valleys with flowing water and drifting mist

Use [measurement and promotion](DESIGN.md#measurement-and-promotion) after ATMOSPHERE WP24, including WP27–28, WATERS WP51 and CLOUDS WP51. Publish the settings and measured limits with the SDK example. Keep the full choices available. Report target and floor separately.

## WP6 A waterfall rolls over the rock, breaks into accelerating white water and throws spray above a churning pool

Parked until after the forest valley showcase ships; reopen with a fresh approach resuming from
`park/rivers-wp6-post-wp13` (`9ec30d6ac`, also on `build/rivers-d8`) and the
[WP6 handoff](../../../.orchestrate/evidence/RIVERS/WP6-handoff.md), after re-planning the approach-to-sheet
shading transition, staggered-corner topology and receiver contact that failed WP6.14 on Metal and hardware Chrome.

## WP11 With the stream in flood the waterfall reads as heavy falling water from the side and the bank, with no curtain and no strand that ends hard at the pool, drawn the way shipped games draw a heavy fall today

Parked alongside WP6 until after the forest valley showcase ships; reopen after WP6's fresh approach delivers
an accepted base waterfall, and restore the flood fall's shade and dusk/night light proof (removed from WP7)
when reopened.

## WP7 A visitor raises the lake, sets the stream's flow and takes the day from dawn to night, and the rivers hold up in motion, in shade and from under water, on the Mac and in Chrome

Qualify the delivered river slice (`examples/water`'s river selection without falls: the spring stream, its
riffle, pool, sill, narrows and foam, and the lake-outlet river). If `WATERS` already applies the lent Sun
visibility on the river surface and foam, WP7.3 proves it without duplicating the read. A defect in the
reconstructor, and not in what the water writes, goes to `APPLE-PRESENTATION`'s log. Keep `water-scene`'s
device-requiring test count within `.config/shape-baseline.json` ([the GPU test count ratchet](../../../ORCHESTRATE.md#what-keeps-the-merge-tier-fast)),
testing pure control/parameter logic on CPU or folding redundant device cases where needed.
