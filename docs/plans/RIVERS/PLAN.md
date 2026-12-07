# RIVERS plan

Streams, rivers and waterfalls in the one water system. [Design](DESIGN.md) · [done-when file](DONE.json) ·
[log](LOG.md) · [module list](../ARCHITECTURE.md) · [`WATERS`](../WATERS/DESIGN.md)

Before any work package, read [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff),
[the rulings](../ARCHITECTURE.md#seam-rulings-for-rivers) and [Exact baselines](../ARCHITECTURE.md#exact-baselines).

## Open for the human

- Assumption: aim for about two seconds per fast test when run alone on a quiet Mac.
- Assumption: keep the island's river selection opt-in until `WATERS` closes.
- Assumption: allow WP6 one shared-transition, rock-occluded waterfall candidate after WP13 with prerequisite transect and spray-lull checks and at most one bounded repair round, stopping unmerged for an owner park decision if either host still fails the plausible shipped-game bar while the forest valley showcase uses WP5's delivered stream.
- Assumption: use the [WP6 candidate budget](DESIGN.md#cost-account) at the 67% workload on both hosts.
- Assumption: allow WP11 one build and two tuning rounds per flood cue. If either cue still fails, ask the owner whether to park the flood look.
- Assumption: RIVERS can close when its two quality controls are declared for the governor. Governor and MetalFX integration can follow.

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

## WP6 A waterfall rolls over the rock, breaks into accelerating white water and throws spray above a churning pool

Build one bounded post-WP13 candidate on current `main`, adapting the unmerged fall work from
`park/rivers-wp13-trial` (`6b3937d8e`) while keeping the existing water map, solved hydraulic bed, river
keys, tick births, impulses and `water-scene::falls_gpu`'s four-case GPU test ceiling
([the GPU test count ratchet](../../../ORCHESTRATE.md#what-keeps-the-merge-tier-fast)). Apply the
vertex-geometry approach marker repair first, make the post-gather chart-material approach and pre-gather
airborne sheet sample one shared 3D transition curve, tuck both outer lateral seams behind opaque bank or
flank rock along the five-second bank-to-flank camera track, and capture airborne coverage and pool foam
separately during a spray lull before finalizing the foot ([middle-gauge geometry](DESIGN.md#middle-gauge-geometry)).

Verify the three prerequisite checks on Metal (`3.726 s`, submission 34, tick 389) and hardware Chrome
(`3.183 s`, submission 31, tick 1219) and at the spray-lull contact before commissioning WP6.14's
clean-context evaluator on both uninstrumented five-second takes. Follow the
[waterfall inspection and bounded stop rule](DESIGN.md#waterfall-inspection): at most one bounded repair
round is authorized. After two WP6.14 passes at the plausible shipped-game bar, run the station views,
[contract checks](DESIGN.md#wp6-contract-checks) and [WP6.8's unloaded 67% comparison](DESIGN.md#cost-account),
and share takes and verdicts asynchronously with the owner. A failed prerequisite, a WP6.14 rejection on
either host or a failed WP6.8 budget ends the candidate unmerged on a `park/` branch, records the
deciding transect or timestamp in `.orchestrate/evidence/RIVERS/WP6-handoff.md` and ends `BLOCKED`
(`needs_context`) for the owner's park decision.

## WP11 With the stream in flood the waterfall reads as heavy falling water from the side and the bank, with no curtain and no strand that ends hard at the pool, drawn the way shipped games draw a heavy fall today

Follow the [heavy fall design and stop rule](DESIGN.md#the-heavy-fall-at-the-highest-gauge). Build the foot first (WP11.3), then the layers (WP11.2). If either cue still fails after two tuning rounds, record the failed view and end `BLOCKED` with WP6’s fall on main.

Before the first change to how the fall is drawn, record the fixture's plunge sources at the highest gauge as WP11.4's test data. WP11.4's cases go in WP6's `falls_gpu` and `plunge_gpu`, which join the package's one test binary, `it`, here ([the settings' rule](../../../ORCHESTRATE.md#test-tiers)).

Use `spring.stage` at 1 for the island flood (`THRUM_WATER_RIVER_GAUGE=1` for capture).

## WP7 A visitor raises the lake, sets the stream's flow and takes the day from dawn to night, and the rivers and the waterfall hold up in motion, in shade and from under water, on the Mac and in Chrome

If `WATERS` already takes the lent Sun visibility on its surface, WP7.3 adds only the sheet's and the heavy fall's. A defect in the reconstructor, and not in what the water writes, goes to `APPLE-PRESENTATION`'s log. WP7's views of the fall are at the middle gauge, except WP7.12's of the heavy fall.
