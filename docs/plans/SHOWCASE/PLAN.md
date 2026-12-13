# SHOWCASE plan

The V1 exit is closed. WP12 to WP14 remain parked.

WP15 to WP17 are parked as of 13 December 2026. The owner and another agent are building the forest valley
showcase in `/Users/ryannel/Workspace/valley-showcase` using Thrum's SDK. The handoff and review instructions
below for these three packages are historical. Thrum builders must leave them parked when dependencies land.

Use the [done-when file](DONE.json) for each package's criteria and the [module list](../ARCHITECTURE.md)
for its interfaces. Before building, read the [mechanisms](DESIGN.md#mechanisms),
[limits](DESIGN.md#limits-for-every-work-package), [proof and builder handoff](DESIGN.md#proof-and-builder-handoff)
and [exact baselines](../ARCHITECTURE.md#exact-baselines). Previous decisions and reviews are in the [log](LOG.md).

## Releasing the racer

Keep all eight `SHOWCASE:WP17` dependencies until the lead records [external acceptance](DESIGN.md#accepting-the-external-forest).
Then the lead commissions a project-wide planner to remove only that dependency from CONTENT-LOOP WP10,
SIM-3D WP6 and SPLIT-SCREEN WP1 through WP6 and update Track 9 in the module list in the same revision.
Verify that all eight retain WP8 and every other prerequisite before merging. The merge releases the forest
hold. WP15 to WP17 and their item results stay parked and unchanged.

## Open for the human

- Assumption: agent reviews and records from the built-in display close the exit under brief decisions 2 and 4.
- Assumption: the exit has 8,500 desert props and 1,500 drifting hot-air balloons. Prop detail is sized for the Mac's 120 Hz interval at 1920×1080. Chrome's frame time is recorded separately.
- Assumption: MetalFX, EDR and the quality governor remain part of the exit, with the paired proof from APPLE-PRESENTATION WP11.
- Assumption: all three rows share the publication, layout, route and controls. The exit record identifies each row's texture variant, reconstructor and display range. Apply the [row comparison criteria](DESIGN.md#what-the-three-rows-are-held-to-wp75).
- Assumption: WP8 judges real-time stutter at 1× in the quiet sitting and resolves the identifiable late frames carried from WP7.
- Assumption: the exit record takes the iPhone simulator's status from the modules that proved it.

## WP5 The valley is populated: 10,000 props drawn from cooked meshes, 1,500 of them adrift, on Mac and in Chrome: done

[review](../../../.orchestrate/evidence/SHOWCASE/WP5-review.md)

## WP6 The populated valley is culled on the GPU with no pixel changed, on Mac and in Chrome: done

[review](../../../.orchestrate/evidence/SHOWCASE/WP6-review.md)

## WP9 From the lookout at sunset the ground runs to its rim with no bright band along it, and at the sunrise stop the sphere and the rock cast long shadows: done

[review](../../../.orchestrate/evidence/SHOWCASE/WP9-review.md)

## WP7 One command runs the same showcase on the Mac's Apple recipe, on its portable recipe and in Chrome, and each run says exactly what it ran: done

[review](../../../.orchestrate/evidence/SHOWCASE/WP7-review.md)

## WP11 The exit scene draws its own terrain west of the lookout, and its props, balloons, Ground weather and setting Sun follow it: done

[review](../../../.orchestrate/evidence/SHOWCASE/WP11-review.md)

## WP10 The retained textured exit passes its layout, binding, comparison and culling checks: done

## WP8 The showcase passes review on the Mac and in Chrome, its motion on the built-in display is on record, and the V1 exit record is written: done

[review](../../../.orchestrate/evidence/SHOWCASE/WP8-review.md)

## WP18 Sunlight dims inside fog again on WebGPU's portable limits, and the forest river still draws in Chrome: done

## WP15 Explore a forest river at sunset (parked)

Retain the bank and overlook takes with each viewer's resolved manifest and loaded product hashes from the same walk. [Forest design](DESIGN.md#the-forest-valley-after-the-v1-exit-wp15-to-wp17)

Three sessions tuned the game's own levers and stopped on four deliveries the game only composes
([handoff](../../../.orchestrate/evidence/SHOWCASE/WP15-handoff.md)). WP15 now waits for them: TERRAIN WP3 for a riffle that breaks white and the bank and
cliff materials, VEGETATION WP4 (on FOREST-ASSETS WP7's ground kit) for the continuous forest floor, and
FOREST-ASSETS WP8 for crowns that hold on the climb. Resume from `build/showcase-94b2264e` at `2aaf55ede394` and
game `3a193c1` with the handoff's tools. Move the forest manifest to the three new roots, give the carpet its mix
for each ground class, and retake both targets; WP15.3 is proved again at the new pin.

The flat low-Sun light is not a dependency, because its cause is unconfirmed. The design shades the bank and lights
the ridge, so settle it in the composition first: hold the Sun where it still reaches the far slope, the mist and
the upper crowns over the western ridge, and check that the forest selection requests ambient occlusion. If the
shaded floor still reads flat on the new ground and cover, name what is missing with a frame that shows it and end
blocked on its owner.

## WP16 Watch weather and wildlife change through a day in the forest (parked)

Use the bank viewpoint from WP15 for the [weather and time-lapse run](DESIGN.md#the-riverbank-weather-and-time-lapse-run). Supply the engine and game revisions, asset pins, camera and viewer edits with the native and browser launch instructions so the owner can repeat the transition.

## WP17 Run the finished forest at display refresh on Mac and Chrome (parked)

Before booking the sitting, use the retained Chrome trace and runtime counters to try the link from a canvas submission to a compositor presentation. Check the link on a fresh submission and on an opportunity where the presented counter held. Use the surface and display trace IDs as starting points. If that trace cannot distinguish a fresh scene from a repeated canvas frame, establish the link on a short capture-off Chrome run first. WP17 measures the finished forest in the sitting. [WP8 Chrome trace and runtime](../../../.orchestrate/evidence/SHOWCASE/WP8/integrated-release/visible-chrome/README.md)

## WP12 From the lookout the cliff and banks to the west read as weathered desert rock, by day and at dusk

Parked until the lead takes up the hard visual work. Read [the west view's rock](DESIGN.md#the-west-views-rock-wp12-and-wp13)
and [WP11's third review](../../../.orchestrate/evidence/SHOWCASE/WP11-review.md) first. Write WP12.1's
research record and select a technique before changing any land. Judge the whole frame before any part of it.
Log the GPU time at `sunset-sun` before and after on both Mac recipes, with the load. Calibrate nothing and
run no culling command: WP13 does both.

## WP13 The exit's row comparisons and culling receipts are retaken on the reshaped rock's root

Parked with WP12. Follow WP10's calibration and culling steps on the root WP12 shipped, and bring the maturity
ledger's note of the west rock defect up to date.

## WP14 The near slope reads as stony desert ground throughout the ordinary departure on both Mac recipes and in hardware Chrome

Parked after WP8 with the west-rock work. WP14.1 and WP14.2 carry the former WP10.2 and WP10.3
inspections in full. Judge the whole ordinary departure at playback size first on each row.
[Design and trial result](DESIGN.md#readable-scatter-and-balloons-wp10) ·
[Retained three-row evidence](../../../.orchestrate/evidence/SHOWCASE/WP10/final/README.md)
