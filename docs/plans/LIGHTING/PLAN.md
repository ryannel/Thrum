# LIGHTING plan

Light that reaches a surface from other surfaces: bounced light, glossy reflections of the scene, and light
through thin things. Direct lamp shadows are WP8. [Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria ·
[log](LOG.md) · [module list](../ARCHITECTURE.md#track-14-lighting-and-the-camera-as-one-design)

Before any work package, read [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff),
[Shared files and exact baselines](DESIGN.md#shared-files-and-exact-baselines),
[the occlusion loss](DESIGN.md#where-the-query-sits-in-the-light-step-and-the-occlusion-loss) and
[the seam rulings for track 14](../ARCHITECTURE.md#seam-rulings-for-track-14).

## Open for the user

- Assumption: nothing here is on by default. A scene asks for each capability, as it asks for ambient occlusion, and whether the showcase turns any on is decided after WP6's record.
- Assumption: Chrome gets probe lighting after the Mac, through a compute tracer (WP5). Until then Chrome has the screen-space bounce over the sky's light.
- Assumption: lighting is dynamic by default and never waits for a bake. Probes are lit while the game runs, so a generated, streamed or edited scene needs no extra step. Baked and hybrid lighting are optional products of `LIGHT-BAKING` that a scene asks for (WP10 to WP13), from the owner's decision of 20 December 2026. WP1 to WP6 do not depend on them.
- Assumption: in WP1 to WP6, lamps and glowing surfaces bounce light only where they are on screen. A baked lightmap (WP11) can carry a lamp behind the camera.
- Assumption: thick subsurface scattering for skin, wax and snow waits for a game with a close-up that needs it (WP7).
- Assumption: `VEGETATION` adopts the translucent closure for its plants in a work package a later planner writes, because a builder is at work in that module on 20 December 2026.
- Assumption: WP8 covers point lamps in the main view and solid rigid casters. Lamps beyond the shadow count keep their ordinary unshadowed light. Area lights and the cap on how many lamps light a cluster belong to WP14.

## WP1 Shade takes the colour of the sunlit ground and walls beside it, on the Mac and in Chrome

Waits on the lead's build hold `crossing-frame`:
[the reason](DESIGN.md#files-shared-with-the-codex-session-and-the-hold-on-wp1).

Creates [the lighting example](DESIGN.md#proof-and-builder-handoff). The gather is `ATMOSPHERE`'s pass, edited
under ruling 1: `synthetic/screen_occlusion` and its history show how occlusion is filtered and how the next
frame's light step reads it. `ATMOSPHERE` WP14.2's test shows how a preparation failure is injected. The bounce
joins `AmbientResponse.indirect` and never its `loss`. It reaches [contact range](DESIGN.md#the-screen-space-bounce-wp1)
and no further: colour near where surfaces meet. A roof lit from the ground below is WP2's.

## WP2 A room is lit through its door and dark at the back, and light bounces round corners the camera cannot see, on the Mac

The hit's indirect term is edited in `RAY-TRACING`'s `raytrace/hit_radiance.wgsl` under ruling 2, and nothing
else of that module's. The far field replaces the environment's diffuse product inside the one environment
evaluation, so `AmbientResponse`'s two values read the same probes. `WATERS` is not a caller yet, so no water
reference moves. Majercik and others' [2021 paper](https://jcgt.org/published/0010/02/01/) covers probe
relocation, states and scrolling grids. The porch roof's underside lit from the sunlit ground below is this work
package's, because WP1's bounce reaches only contact range.

The code for WP2.1 to WP2.5 is on `main` in `b2d4285fe`, with its proof in `.orchestrate/evidence/LIGHTING/WP2/`.
Adding WP2.6 cleared the results in the done-when file, not the proof: a capture or cost record still stands if
your change leaves what the Mac draws and runs as it was.

`b2d4285fe` broke the `cross-target` main-branch check, which passed on `edd800f78`. In the two iPhone lints and the
shipped Mac lint, the expectation of `clippy::struct_excessive_bools` at `crates/thrum-render/src/capabilities.rs:309`
is unfulfilled. `thrum-render` stops there, so the crates that depend on it have not been linted yet and may hold more.

The `exact-images` failure on `chrome-day-scene-linear` is not this work package's. It came before WP2, at a
different frame each run, so don't re-record that reference here: a new recording would hide the fault.

## WP3 Light passes through leaves, cloth and paper: a leaf between the camera and the Sun glows with its own colour, on the Mac and in Chrome

`CookedSurface.occlusion` and `MeshPlacement::occlusion` (`CREATOR` WP7) show the route a cooked surface's
value takes to the light step. No plant family changes here. `opaque_radiance` keeps its parameters, because
the water example's shaders call it.

## WP4 Wet ground, polished floors and smooth metal mirror the scene around them, on the Mac and in Chrome

Wet the ground through the renderer's existing wetness provider, read only. Nothing under `crates/thrum-water`
or `examples/water` is edited: those files are held by the Codex session. A reflection hit takes no occlusion
loss.

## WP18 A surface turned away from the Sun costs nothing in Sun shadow, or a trial shows that nothing is gained

For the first release, ahead of WP5, once WP4's review ends. Take the trial before touching the other Sun paths, and follow
[the one rule](DESIGN.md#fragments-that-face-away-wp18) from there: every outcome it names passes. The guard lands in all of them.

## WP19 Grass, soil and leaves keep their own colour when you look toward a low Sun, or a trial shows that their reflection is not what takes it

For the first release. Take the trial before writing the factor, and follow [the one rule](DESIGN.md#porous-ground-and-leaves-wp19):
either answer passes, and the guard lands with both. The design's table says what draws the ground and leaves in each scene you are judged on. Put
the trial's switch there, and later the factor. [Ruling 8 for the first release](../ARCHITECTURE.md#rulings-for-the-first-release) says which files you may edit.
The joint judgement with the curve, the ground colour and the air is `POST-PROCESS`
WP7's: hand it the setting that restores the old reflection. If the trial stops the work there is no such setting, so say in the log
that WP7 has one change fewer to judge.

## WP8 A lamp behind a wall does not light through it, on the Mac and in Chrome without rays

Brief label L1. **Held for the owner's visual battery Codex session alone to build**, outside the
[first release's 40 places](../NORTH-STAR.md#the-40-places). Parked to keep unattended builders off it.
After independent approval that session can build on the existing light step, WP1's example, WP3's
closure and `RAY-TRACING` WP3. Neither WP2 nor WP5 supplies direct visibility. Take the current forward
composition before integrating and preserve the release work and WP4's changes.

Follow [lamp shadows without rays](DESIGN.md#lamp-shadows-without-rays-wp8). Take the missing Chrome
before and retain the original Metal evidence. The route has a fixed opening. Add the moving door and
moving lamp for a separate take in the lighting example. Use the existing scene source for live lights.

## WP5 The room is lit through its door in Chrome too

## WP6 A person picks a lighting quality from Low to Ultra for their machine, the governor can ease it, and the record shows how the valley looks and what it costs at each

`WATERS` WP36's presets and WP11.3's governed knob show the shapes to extend. Deletes any tracked script the
earlier records needed.

## WP7 Skin, wax and snow scatter light beneath their surface

Brief label F4: developed against a face in studio light and forest backlight, after `ANIMATION` WP15, with wax and snow as reuse checks.

## WP9 Smooth surfaces on the Mac reflect by ray what the screen cannot supply

Brief label L4. After `LIGHTING` WP4, `RAY-TRACING` WP8.

## WP10 A scene that asks for no bake keeps every request and buffer it had, and a covered light is answered once

Brief label I1, the run-time half. After `LIGHT-BAKING` WP2, `LIGHTING` WP6.

## WP11 A gallery is lit from its bake, with moving actors, live highlights and the dynamic scene as its fallback

Brief label I7. After `LIGHT-BAKING` WP3, `LIGHT-BAKING` WP4, `LIGHTING` WP10, `LIGHTING` WP1.

## WP12 A tavern mixes baked bounce with live lamps: a door swings, a torch passes and a lamp goes out

Brief label I8. After `LIGHT-BAKING` WP5, `LIGHTING` WP11, `LIGHTING` WP2, `LIGHTING` WP5.

## WP13 A scene keeps baked lighting for day, night and power loss and changes between them

Brief label I15. After `LIGHTING` WP12, `CONTENT-LOOP` WP30.

## WP14 A crowded row of lamps, a rectangular light and a bright sign each light the scene once, within a cap

Brief label L2. After `LIGHTING` WP8.

## WP15 Coated wood and brushed metal catch the light along their grain

Brief label M2. After `COOKED-DRAW` WP11.

## WP16 Cloth sheen, velvet and hair shade as cloth and hair

Brief label M3. After `COOKED-DRAW` WP11.

## WP17 Glass, a thin leaf and an iridescent sample pass and split light

Brief label M4. After `LIGHTING` WP3, `COOKED-DRAW` WP11.
