# RIVERS plan

Streams, rivers and waterfalls in the one water system. [Design](DESIGN.md) · [done-when file](DONE.json) ·
[log](LOG.md) · [module list](../ARCHITECTURE.md) · [`WATERS`](../WATERS/DESIGN.md)

Before any work package, read [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff),
[the rulings](../ARCHITECTURE.md#seam-rulings-for-rivers) and [Exact baselines](../ARCHITECTURE.md#exact-baselines).

## Open for the human

- Assumption: aim for about 2 s per fast test when run alone on a quiet Mac. The owner can revise this target.
- Assumption: from the bank, the depth a river writes may stand 4 pixels of a 2560×1440 frame from the surface a float rides (about 2 cm at 6 to 7 m); [the design](DESIGN.md#proof-and-builder-handoff) gives the reasoning. From above the bound stays 1 cm.
- Assumption: local spray rising and returning to the plunge pool supplies the mist-like volume at impact. Suspended or drifting mist stays with the weather under [owner decision 24](../ARCHITECTURE.md#owner-decisions).
- Assumption: "built cohesively" reaches a river's link to its lake, so raising a lake swells its outlet river and its falls, by the outlet's own sill. The whole river answers at once: no rise travels downstream, and nothing floods or bursts.
- Assumption: a river's flow is still worked out ahead and stored, once for each of a few source levels, never while the game runs. A page in Chrome loads stored rivers and never solves one.
- Assumption: rivers are not fed by rain. Their sources are springs and lakes the game declares, and a spring's flow is a control.
- Assumption: rapids have no spray and no standing waves that overturn, and nothing in a river surges by itself: the flow is steady, and what moves is its ripples, its foam and what it carries.
- Assumption: from 0.75 m to 12 m the fall follows the recorded free or rock-bound paths. On the inspection island a short wet crest feeds separate moving masses at middle flow. WP11 adds the flood treatment. A lower drop is a chute in the stream.
- Assumption: the water a fall lands in stands right up to the rock under it, as a plunge pool does, and its waves wash that rock as they wash a bank. A fall whose foot the water could cover to the lip at any level in its range is refused, whether by its own rise or by a lake backing up the reach below, since a drowned fall is not built.
- Assumption: keep the [existing flood handoff to WP11](DESIGN.md#waterfall-inspection). WP6 owns the complete middle-gauge look on both hosts.
- Assumption: WP11 uses the [selected heavy fall technique](DESIGN.md#research-and-selection) at Horizon Forbidden West’s visual bar. Allow one build and two tuning rounds per flood cue. If either still fails, keep WP6’s fall on main and ask the owner whether to park the flood look.
- Assumption: how soon a fall turns white is set by eye for each game's water, and not by the laboratory figure for when a falling sheet breaks up, which draws the island's flood clearer than its middling flow.
- Assumption: the island shows the solved rivers and the waterfall only when a selection is turned on, until `WATERS` closes, so that `WATERS`' own reviews see the island they were written for.
- Assumption: this module builds inside `WATERS`' crates under seven rulings, and three of them replace what `WATERS`' design expected: a stream's ripples are made by its flow and not by the wind, a reach follows its source's level, and rings are carried at each water's own current where a pool meets a riffle.
- Assumption: the module closes without waiting for the governor and MetalFX, which `WATERS`' last work package waits for; its two quality controls are declared for the governor to use.
- Assumption: a float does not ground on the bed, and running water makes no sound, because the engine has no physics or audio owner.
- Assumption: use the established Mac cost series for the river. WP6 also measures the revised fall at the [67% workload](DESIGN.md#cost-account) on Metal and Chrome.
- Assumption: use the same quality bar as `WATERS`: what a game reads stays tested (the river in the map and the query, with the flow bands in its answers), and the look of the sheet, the flow bands and the river's caustics is judged by eye.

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

## WP6 A waterfall rolls over the rock, breaks into accelerating white water and throws spray above a churning pool

For WP6.1, compare each map and profile against its [fall-free baseline](DESIGN.md#capabilities-recipes-limits-and-knobs). Use the 0 and 0.65 m/s charts, WP6.10’s pool and riffle, and WP6.12’s one-cell cliff with a receiving reach (`receiver_bank(1, false)`). On the cliff, leave interaction off and reuse WP6.12’s Metal map readings at both receiving stages. Compare prepared shader text, pass lists and allocation sizes on all four maps, including changes inside existing passes and allocations.

For WP6.10, keep falls off and name the body the interaction windows follow. Attach the Metal run showing both five-second tests executed. To run them directly, use `THRUM_REQUIRE_GPU=1 cargo test --release --locked --offline -p water-scene --test current_ladder_gpu -- --ignored --nocapture --test-threads=1`.

Use the [review’s moving-foot reproduction](../../../.orchestrate/evidence/RIVERS/WP6-review.md) and a twin whose receiving water stays below the lip throughout the gauge interval. For WP6.1 the checkpoint's path-envelope depth witness still needs the independent nearest-face comparison specified in the design. Use the revised submitted geometry for that comparison.

Resume from the unmerged `build/rivers` checkpoint `3831eb794`. It restores the receiving-contact renderer after the three side-view trials. Use the [handoff](../../../.orchestrate/evidence/RIVERS/WP6-handoff.md) for the existing mechanical evidence and the Metal and Chrome failure times.

Build the [staggered brink and closed moving packets](DESIGN.md#middle-gauge-geometry) on the fall selection. Re-solve the authored bed and inspect the middle-gauge bank-to-side take at normal speed on each host before judging the crest, spray or pool in isolation. Keep the crest, descent and contact in frame through the side view. A common lower edge when a plume lifts fails the [whole fall](DESIGN.md#waterfall-inspection).

Use the whole-fall revision for [WP6.8's unloaded 67% sitting](DESIGN.md#cost-account). Compare both renderers on the revised island. Budget the quiet window for timing only and collect the separate projected spray-overlap replay outside the timed arms.

## WP11 With the stream in flood the waterfall reads as heavy falling water from the side and the bank, with no curtain and no strand that ends hard at the pool, drawn the way shipped games draw a heavy fall today

Follow the [heavy fall design and stop rule](DESIGN.md#the-heavy-fall-at-the-highest-gauge). Build the foot first (WP11.3), then the layers (WP11.2). If either cue still fails after two tuning rounds, record the failed view and end `BLOCKED` with WP6’s fall on main.

Before the first change to how the fall is drawn, record the fixture's plunge sources at the highest gauge as WP11.4's test data. WP11.4's cases go in WP6's `falls_gpu` and `plunge_gpu`, which join the package's one test binary, `it`, here ([the settings' rule](../../../ORCHESTRATE.md#test-tiers)).

Use `spring.stage` at 1 for the island flood (`THRUM_WATER_RIVER_GAUGE=1` for capture).

## WP7 A visitor raises the lake, sets the stream's flow and takes the day from dawn to night, and the rivers and the waterfall hold up in motion, in shade and from under water, on the Mac and in Chrome

If `WATERS` already takes the lent Sun visibility on its surface, WP7.3 adds only the sheet's and the heavy fall's. A defect in the reconstructor, and not in what the water writes, goes to `APPLE-PRESENTATION`'s log. WP7's views of the fall are at the middle gauge, except WP7.12's of the heavy fall.
