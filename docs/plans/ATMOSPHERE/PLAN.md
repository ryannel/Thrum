# ATMOSPHERE plan

[Design](DESIGN.md) · [Done-when file](DONE.json) · [Log](LOG.md) · [Module list](../ARCHITECTURE.md)

## Open for the owner

- Assumption: WP14.8 judges the 1 m radius by visible contact and the two-step smooth-ground allowance. An exact world-space cutoff for every depth-buffer sample is outside its scope.
- Assumption: WP14.6 records paired costs and ways to reduce them. `APPLE-PRESENTATION` WP17 owns the full-screen 120 Hz judgement. If WP14 slows the frame measured at its closing sitting, the builder asks the lead to repeat that sitting.
- Assumption: the valley and exit showcase request screen-space ambient occlusion on Mac and Chrome. Other engine scenes opt in. `CREATOR` and `GAME-SDK` own their scenes’ defaults.
- Assumption: a one-frame delay is acceptable if the darkening follows an object that arrives or leaves within a few frames.
- Assumption: off-screen and hidden objects contribute no screen-space occlusion, and mirrors show none. The traced method covers those cases.
- Assumption: a scene requesting occlusion falls back to screen space where rays cannot run. A device with insufficient bindings refuses the scene.
- Assumption: at the `sunset-sun` stop, where the west ridge shades the whole view, the land may read in one even tone at the V1 exit. Light cannot separate it. The other choice is evening haze lying in the exit's valley, which is weather and would be planned across `CLOUDS` and `SHOWCASE`.

## WP5 Other modules read the one sky and Sun, and one cloud optical depth dims direct sunlight once

## WP9 Haze near sea level deepens evenly to the horizon: it no longer thins just above the horizon or lies in bands across low ground and water, on the Mac and in Chrome

## WP10 A balloon adrift over the valley no longer lays a dark bar across the far ground or blinks one on and off: beyond the Sun's shadow maps, only the ground and what stands on it cast shadow

## WP11 Small Metal probes keep the atmospheric lookup checks fast

## WP6 The valley's sky and sunlight pass the route in motion on Mac and Chrome, and G3s closes

## WP7 Haze thickens from crisp air to murk and takes the colour of its kind under a control, and shafts of sunlight stand in it below ridges and broken cloud, on the Mac and in Chrome

## WP8 A test bank of fog stands in the valley: the land fades into it, sunlight dims inside it, and the camera walks in and out of it, on the Mac and in Chrome

## WP3 A renderer developer can reproduce the shadow sampling failure and assess one filter offline

## WP4 A renderer developer can locate finite-disk shadow errors on reproducible terrain and caster cases

## WP12 The sky's charts are rebuilt over several frames under the governor, so they cost each frame a fraction of what they did and nothing in the sky is seen to update

## WP13 Sun shadows hold still as the Sun moves, start at the foot of what casts them, and thin out with distance with no line where they stop, on the Mac and in Chrome

[WP13 review](../../../.orchestrate/evidence/ATMOSPHERE/WP13-review.md)

## WP15 The native valley references reproduce the merged Sun cascades

Build from main before applying the saved WP14 branch. Use the [WP15 reference ruling](../ARCHITECTURE.md#ruling-on-atmosphere-wp15)
and the [clean-build procedure](DESIGN.md#reproducing-the-native-sun-references-wp15). The
[diagnosis](../../../.orchestrate/evidence/ATMOSPHERE/WP15-plan/README.md) identifies the source commit and the two
failing checkpoints. Keep any difference between the repair candidate and clean WP13 for diagnosis.

## WP14 Things standing in shade look grounded: a soft darkening where they meet the ground, steady while flying, on the Mac and in Chrome

Rebase the saved WP14 work after WP15 lands. Read [ambient occlusion on the default path](DESIGN.md#ambient-occlusion-on-the-default-path-wp14) first, then
the module list's [seam ruling](../ARCHITECTURE.md#seam-ruling-for-atmosphere-wp14) and
[baseline ruling](../ARCHITECTURE.md#ruling-on-atmosphere-wp14).

Start from `RAY-TRACING` WP5's occlusion in `thrum-render`'s `synthetic/raytrace/ambient*`. Record each file
ported from XeGTAO or Bevy in `docs/provenance/ATMOSPHERE.md`.

WP14.1, WP14.2 and WP14.10 select tests by name: `ambient_occlusion_selection`, `screen_occlusion_gpu` and
`occlusion_launch`. [The design](DESIGN.md#ray-tracings-tests-of-the-old-fallback) restates two assertions
of `RAY-TRACING`'s. List any other you find in the log.

Keep the route copies in `.orchestrate/evidence/ATMOSPHERE/WP14/routes/`: the four dusk copies, the two
poses you cut and an off copy of each of the eleven routes in
[the design's two tables](DESIGN.md#what-occlusion-adds). The originals beside the exit's props are in
[their own folder](../../../.orchestrate/evidence/ATMOSPHERE/exit-near-props/README.md). Run WP14.8's five
comparisons with occlusion off before you regenerate a reference, while the tree still holds the old ones. The cost record goes to
`.orchestrate/evidence/ATMOSPHERE/WP14/cost.md` and ends with
[the hand-off to WP17](DESIGN.md#wp14-hand-off-to-wp17). Its full-screen takes force the 67% output scale
and 120 Hz by launch setting, and only they hold the display awake. If `GAME-SPLIT` WP4 has moved the game,
the game's request for occlusion is made where the game lives.

## WP16 Updating the sky and reflection charts costs less on the governed valley and exit

Work in the atmosphere producer, chart scheduler, reflection shaders and their tests. Use WP12’s existing
governor knob and prove currency under both even and uneven submissions. Compare both complete governed 67%
routes and keep the group of passes for each long submission together. [Producer design](DESIGN.md#chart-and-reflection-cost-on-the-governed-routes-wp16)

## WP17 The portable Sun filter reproduces Chrome’s retained day scene-linear frames

Start from the [controlled Sun filter comparison](../../../.orchestrate/evidence/BASELINE-GUARD/WP4-plan-chrome/diagnosis.md).
Build the correction in the [shared mapped Sun lookup](DESIGN.md#the-portable-mapped-sun-filter-wp17).
Hand BASELINE-GUARD the landed revision and the 481-record hardware Chrome comparison.

## WP18 The exit valley has a daylight sky, a dark night, balloons that recede into haze and a clear setting Sun on all three rows

The six-stop review at `build/showcase` checkpoint `97e0be2b93c2` names the affected views. WP18 owns the visible
Sun on the Mac portable row through diagnosis and repair. WP17's mapped Sun filter concerns shadows on receivers.
Hand SHOWCASE the reviewed commit and the affected stops. [Exit lighting](DESIGN.md#light-on-the-populated-exit-wp18)

The work is on `build/showcase-f0db5a7d` at `2905cb95b4d1`, unmerged
([handoff](../../../.orchestrate/evidence/ATMOSPHERE/WP18-handoff.md)). Resume it on main. Its air, exposure
and disk repair stand, and the planner settled the three things it stopped on
([design](DESIGN.md#what-the-builder-settled-and-what-is-left)):

1. **The shade at `sunset-sun` is not a fault of the light.** Run no further occlusion, sky-visibility,
   exposure or air trial for that stop. WP18.1 and WP18.2 now ask there for one even shade with no cut across
   it, and `SHOWCASE` WP12 judges how the drop and the dunes read.
2. **Start with the square shadows at `sunset-clear-sun`.** Their cause is open. At 17.4 h the horizon
   march does not shade the ground the blocks lie on, so find the stage that draws them in matched frames
   at that stop before changing anything, then correct that stage. Change the horizon march only if an
   isolating frame shows it drawing blocks, later in the sunset or on farther ground
   ([design](DESIGN.md#shadows-cast-across-the-land-at-a-low-sun)). A repair that moves registered frames
   has WP18.3 proved again on the new covered source.
3. **Record the game's five graph texts again** for the exit's air, after the last change to the graph
   ([design](DESIGN.md#the-exits-air-and-the-games-graph-snapshots)).

Take the three rows' captures at the six stops and through sunset again on the finished source, and pass the
full package check before WP18.1 and WP18.2 are claimed.

`SHOWCASE` WP11 closed on its data and row checks and judged no look (the lead's ruling of 2 December 2026).
It handed over the terrain at root `b33a5285…`, and WP18 changes none of it.

Two faults in the rock's close form are already on record and belong to `SHOWCASE` WP12, parked until after
the V1 exit: thin plates where the cliff tops meet their faces at the headings 20° either side of west, and
banks beside the wash whose outlines repeat the dunes' slopes at dusk
([third WP11 review](../../../.orchestrate/evidence/SHOWCASE/WP11-review.md),
[design](../SHOWCASE/DESIGN.md#the-west-views-rock-wp12-and-wp13)). That review read the drop and the dunes
at `sunset-sun` in this branch's light on both Mac recipes, with those banks in the frame. Neither fault is
a WP18 finding or a cause to block, and WP18 changes no land for them.

End `BLOCKED needs_dependency` only for a fault of the terrain that an item cannot be judged past, such as a
level line across the frame at a stop. Name the stop, the row and the form. A planner then places the terrain
correction in `SHOWCASE` ahead of WP18.
`SHOWCASE` WP10 waits for WP18, so only a change of land that WP18 does not need in order to pass goes to
WP10 in the log.

## WP19 The metered clear Sun retains its scene-linear detail from bright sky to shaded ground

Use the [meter policy and matched controls](DESIGN.md#scene-storage-for-the-clear-sun-wp19). The WP8
checkpoint `build/showcase-f70e1611` at `ed06237cfac9` identifies generation 1 of
`3e048177f1de58d8a1d1893bd035817be7027b18d1ea863f352450f4a7d6ef08`. Use the retained cook
and the checkpoint’s capture driver for matching views while building on current main. Hand APPLE-TILE the candidate selection and receipts for all three rows.

## WP20 Ground and props light continuously as the low Sun crosses the lookout

Start with the paired dawn and dusk submissions in [the isolation record](../../../.orchestrate/evidence/SHOWCASE/WP8/solar-stages/README.md).
Trace the first differing caster/receiver operation and compare the candidate with and without that
correction on the same WP19 storage. Hand APPLE-TILE the selection and affected sample identities.
[Shadow repair](DESIGN.md#dawn-and-dusk-surface-shadows-wp20)
