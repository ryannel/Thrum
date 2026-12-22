# SHOWCASE plan

The V1 exit is closed. WP19 to WP21 are this module's part of [the north star](../NORTH-STAR.md): the two teaching demos, the licences and the film.
River Bend is built by the owner and their agent in `/Users/ryannel/Workspace/valley-showcase`.
[What it needs to do there](../NORTH-STAR.md#what-river-bend-needs-to-do) is listed with the release.

The owner dropped WP12 to WP16 on 22 December 2026: the old desert scene's rock, and Thrum's own copy of the valley. WP17 stays parked,
because the racer's work points at it.

Use the [done-when file](DONE.json) for each package's criteria and the [module list](../ARCHITECTURE.md)
for its interfaces. Before building, read the [mechanisms](DESIGN.md#mechanisms),
[limits](DESIGN.md#limits-for-every-work-package), [proof and builder handoff](DESIGN.md#proof-and-builder-handoff)
and [exact baselines](../ARCHITECTURE.md#exact-baselines). Previous decisions and reviews are in the [log](LOG.md).

## Releasing the racer

Keep all eight `SHOWCASE:WP17` dependencies until the lead records [external acceptance](DESIGN.md#accepting-the-external-forest).
Then the lead commissions a project-wide planner to remove only that dependency from CONTENT-LOOP WP10,
SIM-3D WP6 and SPLIT-SCREEN WP1 through WP6 and update Track 9 in the module list in the same revision.
Verify that all eight retain WP8 and every other prerequisite before merging. The merge releases the forest
hold. WP17 and its item results stay parked and unchanged.

## Open for the human

- Assumption: agent reviews and records from the built-in display close the exit under brief decisions 2 and 4.
- Assumption: the exit has 8,500 desert props and 1,500 drifting hot-air balloons. Prop detail is sized for the Mac's 120 Hz interval at 1920×1080. Chrome's frame time is recorded separately.
- Assumption: MetalFX, EDR and the quality governor remain part of the exit, with the paired proof from APPLE-PRESENTATION WP11.
- Assumption: all three rows share the publication, layout, route and controls. The exit record identifies each row's texture variant, reconstructor and display range. Apply the [row comparison criteria](DESIGN.md#what-the-three-rows-are-held-to-wp75).
- Assumption: WP8 judges real-time stutter at 1× in the quiet sitting and resolves the identifiable late frames carried from WP7.
- Assumption: the exit record takes the iPhone simulator's status from the modules that proved it.
- Assumption: on the Mac the two demos open from this repository with one command, in a window with the control panel beside it. A signed app to download isn't part of this release.
- Assumption: the boat demo is on the open sea and not the lake, which is too small and shallow to show how a wake changes with speed.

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

## WP19 A visitor learns why a lake changes with the Sun and the mist, and how a hull makes its wake

Put both demos in one package of their own. [The design](DESIGN.md#the-two-demos-wp19) names each starting scene, its controls and what the Mac version is.
Judge the launch's hull in the water first, and measure the drawn wake's angle before writing its words. `PUDDLES` WP10 edits `examples/water` too.
WP19 doesn't wait for it: take `main` before the takes, and if WP10 lands afterwards, look at both demos again. Nothing is published.

## WP20 Everything the release publishes has a known source and licence, and what the owner must still decide is named

Start from the compiler's list of files for the demos' Wasm, then `docs/provenance/`. `import-manifest.json` lists imported documents and no assets.
`crates/thrum-render/src/atmosphere/harvard-1908.provenance.json` shows a good record. `night/earth.rg16f` comes from `scripts/generate_earth_night.c` and has none yet.
Give the lead the undecided rows as soon as they are known: the owner is asked for the terms by 8 January. [Design](DESIGN.md#licences-wp20)

## WP21 A short film shows a designer marking a moment of play and an agent finding the same frame

Film the course as `PLAY-REVIEW` WP3's script stages it, because `examples/helm-course` alone has no picture. [Design](DESIGN.md#the-working-loop-film-wp21)

## WP17 Run the finished forest at display refresh on Mac and Chrome (parked)

Before booking the sitting, use the retained Chrome trace and runtime counters to try the link from a canvas submission to a compositor presentation. Check the link on a fresh submission and on an opportunity where the presented counter held. Use the surface and display trace IDs as starting points. If that trace cannot distinguish a fresh scene from a repeated canvas frame, establish the link on a short capture-off Chrome run first. WP17 measures the finished forest in the sitting. [WP8 Chrome trace and runtime](../../../.orchestrate/evidence/SHOWCASE/WP8/integrated-release/visible-chrome/README.md)

