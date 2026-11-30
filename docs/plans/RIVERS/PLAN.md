# RIVERS plan

Streams, rivers and waterfalls in the one water system. [Design](DESIGN.md) · [done-when file](DONE.json) ·
[log](LOG.md) · [module list](../ARCHITECTURE.md) · [`WATERS`](../WATERS/DESIGN.md)

Before any work package, read [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff),
[the rulings](../ARCHITECTURE.md#seam-rulings-for-rivers) and [Exact baselines](../ARCHITECTURE.md#exact-baselines).

## Open for the human

- Assumption: aim for about two seconds per fast test when run alone on a quiet Mac.
- Assumption: keep the island's river selection opt-in until `WATERS` closes.
- Assumption: allow WP13 one diagnostic pass on the parked fall and at most one evidence-backed trial, with zero tuning rounds.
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

Each of the three `wetting::` cases solves the same 0.25 m lake valley from scratch in its own process.
All three passed the first workspace run on `f4096dc5fffe`. All three timed out in the second and took
16.45–23.38 s even in its serial retry. They check where water can reach as the gauge rises. Only the
ridge and notch, the hollow, the fall-fed terrace and the lower water that seeds the flood need to
participate.

Use a compact solved valley with those features and a single solver thread as in WP10. Keep cells on both
sides of the ridge and along the terrace beyond the join blend. The existing probes below, at and above
each wetting gauge must see both dry and wet cells, a continuous rise and exact agreement at the top
sample. Retain the independent flood, dry-cell wave and shore checks and both counterexamples from WP3.8.
The default suite still crosses the boundary from a real solve to the map.

Keep the three cases in the existing CPU integration target. Record the selected names, their
first-attempt times and the overlapping builder activity from one focused run under normal load.

## WP13 Explain the dry lip and boxy sides of the parked waterfall

Start on `park/rivers-wp6` at `90ba26415`. Reproduce the failed flank frames and capture the sheet and its
neighbours at the same pixels on Metal and hardware Chrome. Write the finding for each defect before changing
the look. The [diagnostic procedure](DESIGN.md#parked-waterfall-diagnostic) gives the channels, production
references and stop rule. [Parked takes and failing times](../../../.orchestrate/evidence/RIVERS/WP6/overlap/EVALUATOR.md)

If both causes support a small correction, try it once on an unmerged derivative. For each host and revision,
the lead judges the whole take by reviewing every submitted frame in order at its own presentation timestamp.
Record the method, its limits and the view and time that decided each verdict. A negative or inconclusive
finding closes the spike on its stopping evidence and leaves WP6 parked.

The parked fall and the single trial each received a no on Metal and hardware Chrome. The trial restored
water depth at the lip, but its overhanging ledge and straight sides remained visible from the flank.
The spike closes negative. WP6 stays parked. [Parked verdict and full-sequence addendum](../../../.orchestrate/evidence/RIVERS/WP13/lead-parked-verdict.md) · [Trial verdict](../../../.orchestrate/evidence/RIVERS/WP13/lead-trial-verdict.md)

## WP6 A waterfall rolls over the rock, breaks into accelerating white water and throws spray above a churning pool

Resume only on the revision identified by a positive WP13 finding and accepted by the lead on both hosts.
Give its two uninstrumented takes to the clean-context evaluator for WP6.14. The lead shares the takes and
verdicts with the owner for asynchronous steering. A no on either host ends the attempt unmerged.
[Waterfall inspection, point 1](DESIGN.md#waterfall-inspection)

After two WP6.14 passes, run the remaining station views and [contract checks](DESIGN.md#wp6-contract-checks).
Measure the accepted revision in [WP6.8's unloaded 67% comparison](DESIGN.md#cost-account).
A failed budget ends the attempt unmerged. An inconclusive measurement leaves WP6.8 open.

## WP11 With the stream in flood the waterfall reads as heavy falling water from the side and the bank, with no curtain and no strand that ends hard at the pool, drawn the way shipped games draw a heavy fall today

Follow the [heavy fall design and stop rule](DESIGN.md#the-heavy-fall-at-the-highest-gauge). Build the foot first (WP11.3), then the layers (WP11.2). If either cue still fails after two tuning rounds, record the failed view and end `BLOCKED` with WP6’s fall on main.

Before the first change to how the fall is drawn, record the fixture's plunge sources at the highest gauge as WP11.4's test data. WP11.4's cases go in WP6's `falls_gpu` and `plunge_gpu`, which join the package's one test binary, `it`, here ([the settings' rule](../../../ORCHESTRATE.md#test-tiers)).

Use `spring.stage` at 1 for the island flood (`THRUM_WATER_RIVER_GAUGE=1` for capture).

## WP7 A visitor raises the lake, sets the stream's flow and takes the day from dawn to night, and the rivers and the waterfall hold up in motion, in shade and from under water, on the Mac and in Chrome

If `WATERS` already takes the lent Sun visibility on its surface, WP7.3 adds only the sheet's and the heavy fall's. A defect in the reconstructor, and not in what the water writes, goes to `APPLE-PRESENTATION`'s log. WP7's views of the fall are at the middle gauge, except WP7.12's of the heavy fall.
