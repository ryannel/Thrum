# SHOWCASE plan

Closes gate G7 and the V1 exit: the exit scene on the Mac's two recipes and in Chrome, reviewed, with its closing
record. Work packages run in the order WP5, WP6, WP9, WP7, WP11, WP10, WP8, then WP12 and WP13, which are
parked until after the exit. [Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md)

The launch, the six stops and the route check were built before the loop as work packages M1 to M4
([record](../../../.orchestrate/evidence/SHOWCASE/ROUTE-SLICE-RECORD.md)), so this plan starts at WP5. Read
[Mechanisms](DESIGN.md#mechanisms), [Limits for every work package](DESIGN.md#limits-for-every-work-package),
[Proof and builder handoff](DESIGN.md#proof-and-builder-handoff) and
[Exact baselines](../ARCHITECTURE.md#exact-baselines) before starting any work package.

## Open for the human

- Assumption: the exit closes on the agents' reviews and the records taken on the built-in display, as brief decisions 2 and 4 say, and the owner's own acceptance of the showcase's look is not an item. The other choice adds one item to WP8 that waits for the owner to walk the route and say yes.
- Assumption: the 8,500 still entities are desert props (boulders, scrub, cacti and standing rocks) and the 1,500 movers are hot-air balloons adrift over the valley. No entity is a character or an animal, because an entity cannot turn or animate in V1. The layout is generated data, so another concept that only translates swaps in by regenerating.
- Assumption: the exit scene holds exactly 10,000 entities and 1,500 movers, the counts the game already steps, inside the brief's "1,000–2,000 movers".
- Assumption: "MetalFX, EDR and a quality governor" stay in the exit, so WP7 and WP8 wait for `APPLE-PRESENTATION`'s paired proof, WP11, and through it for WP4 to WP12. Closing V1 without them would change the exit, which is the owner's call.
- Assumption: "the same scene in Chrome" means the same cooked publication, layout, route and controls. Texture variant, reconstructor and display range differ by row, and the exit record says how.
- Assumption: the three rows are held to showing the same scene and looking alike, not to the same pixels (the lead's ruling of 26 November 2026, on the owner's bar of 17 November). Between rows the median grid cell stays within one 8-bit code, and edges and fine detail may differ by three times what the reconstructors were measured to differ by at that stop. Each row is also held to its own baseline at one code. The other choice corrects MetalFX and TAAU until every row fits one code.
- Assumption: prop detail is sized to fit the Mac's 120 Hz refresh interval at 1920×1080. Chrome's frame time is recorded and sizes nothing.
- Assumption: before WP8 the movers' motion is judged tick by tick, from captures of every tick, and real-time takes are a tripwire record labelled with the machine's load (the lead's reading of the owner's bar of 17 November). Stutter at 1x is judged in WP8, with the other builders paused. A late frame in WP7's records that the load makes impossible to explain is listed as unresolved and answered in that WP8 sitting. The other choice judges real-time takes in WP5 and wants a cause for every late frame in WP7, and each waits for a quiet machine.
- Assumption: the exit scene is not run on the iPhone simulator, which gate G7 does not name. The exit record reports the simulator's status from the modules that proved it.
- Assumption: the V1 exit closes with the close form of the rock west of the lookout listed as a known defect, and that look is judged after the exit, in WP12 (the lead's ruling of 2 December 2026, under the owner's words that day to push the hard visual work till last). The other choice holds WP11, `ATMOSPHERE` WP18 and the exit until the rock passes review.
- Assumption: the land west of the lookout is reshaped in the exit scene alone, which gets its own terrain: a broken rock rim, mesas or buttes in the middle distance and dunes on the far floor. The bare valley, its baselines and the six stops' hours and views stay as they are. The other choice reshapes the valley itself, which moves five registered exact image sets and other modules' data authored on its ground, for a view only the exit is judged on.

## WP5 The valley is populated: 10,000 props drawn from cooked meshes, 1,500 of them adrift, on Mac and in Chrome: done

[review](../../../.orchestrate/evidence/SHOWCASE/WP5-review.md)

## WP6 The populated valley is culled on the GPU with no pixel changed, on Mac and in Chrome: done

[review](../../../.orchestrate/evidence/SHOWCASE/WP6-review.md)

## WP9 From the lookout at sunset the ground runs to its rim with no bright band along it, and at the sunrise stop the sphere and the rock cast long shadows: done

[review](../../../.orchestrate/evidence/SHOWCASE/WP9-review.md)

## WP7 One command runs the same showcase on the Mac's Apple recipe, on its portable recipe and in Chrome, and each run says exactly what it ran: done

[review](../../../.orchestrate/evidence/SHOWCASE/WP7-review.md)

## WP11 The exit scene draws its own terrain west of the lookout, and its props, balloons, Ground weather and setting Sun follow it

`ATMOSPHERE` WP18 waits for this. The terrain is built and on main at root `b33a5285…`, and these five items
passed [the third review](../../../.orchestrate/evidence/SHOWCASE/WP11-review.md). Change no land, generator
or look: [the ruling](DESIGN.md#the-west-views-rock-wp12-and-wp13) moved the look to WP12. Run the five
items' checks on main as it stands, record their evidence and hand over for review.

## WP10 Desert plants and rocks fill the near valley and hot-air balloons drift in groups over it

After CONTENT-LOOP WP9, resume the restored `51602ec83382` checkpoint on `build/showcase-7006581c`.
Use the two-slot material binding and ordinary departure A/B in the [exit content design](DESIGN.md#readable-scatter-and-balloons-wp10).
The checkpoint and its [handoff](../../../.orchestrate/evidence/SHOWCASE/WP10-handoff.md) retain the
geometry, layout, loops and diagnostics. Take the six stops, flythrough, held motion, calibration and
per-arm culling receipts on the selected textured cook. WP8.8 needs that publication's receipts.
Keep the saved WP8 day-sweep change available for the sitting.

## WP8 The showcase passes review on the Mac and in Chrome, its motion on the built-in display is on record, and the V1 exit record is written

Resume the useful day-sweep implementation from `347e88f58` on `build/showcase` (saved tip
`97e0be2b93c2`) on top of the landed plan and fixes. Preserve the sweep through integration and exercise
both native and browser captures on the new exit root. The 18 earlier stills and the storage record are
available in the builder worktree under `tmp/showcase-WP8/evidence/`. The stills document the failed look.

The handoff identifies main's failing `scripts/test_exact_baselines.py` bisect fixture at `52b6e34e4`.
BASELINE-GUARD WP5 already carries the repair. Before taking exit evidence, confirm its landing and the
passing `THRUM_MERGE_VERIFY=1 ./dev check` on integrated main, including the sweep, lighting and content.
Use the ordinary merge and release checks in the project settings. Start with fixed stills on the three rows
and the other work that needs neither a quiet machine nor the display.
Then request the one `BLOCKED needs_access` sitting from the lead for WP8.6, WP8.7 and WP8.14.
Wake the built-in display and hold it awake for the sitting, with the other builders paused.
In that one sitting take the real-time captures of WP8.2, WP8.3 and WP8.5, the three attended records of WP8.6,
WP8.7 and WP8.14 on the unlocked built-in display, and WP8.13's complete capture-off timing records.
Match surviving WP7 entries by row and route position. The WP7 evidence folder was pruned. State the gap as
[the frame-record design](DESIGN.md#frame-records-startup-and-hitches) describes. Read
[motion on the built-in display](DESIGN.md#motion-on-the-built-in-display) for the windowed 120 Hz proof
and the two recipes' full-screen cadence at the shipping settings. The exit record lists the full-screen
120 Hz run owed after V1. Update the existing storage record with the new cook, capture extents and
[storage allowance](DESIGN.md#open-questions) before the first day-cycle take.

Get a fresh opinion
against WP8.1 to WP8.5, fix what it finds, and repeat while it finds things that matter. Last, write
[the exit record](DESIGN.md#the-exit-record) and bring the maturity ledger's G7 rows and the README to match it.
List the close form of the rock west of the lookout among WP8.10's known defects, owned by WP12.

## WP12 From the lookout the cliff and banks to the west read as weathered desert rock, by day and at dusk

Parked until the lead takes up the hard visual work. Read [the west view's rock](DESIGN.md#the-west-views-rock-wp12-and-wp13)
and [WP11's third review](../../../.orchestrate/evidence/SHOWCASE/WP11-review.md) first. Write WP12.1's
research record and select a technique before changing any land. Judge the whole frame before any part of it.
Log the GPU time at `sunset-sun` before and after on both Mac recipes, with the load. Calibrate nothing and
run no culling command: WP13 does both.

## WP13 The exit's row comparisons and culling receipts are retaken on the reshaped rock's root

Parked with WP12. Follow WP10's calibration and culling steps on the root WP12 shipped, and bring the maturity
ledger's note of the west rock defect up to date.
