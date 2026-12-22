# COOKED-DRAW plan

Cooked draw paths and surface materials belong to G5 under
[the G5 decision](../../design/decisions/G5-CONTENT-ADDRESSED-LOOP.md). [Design](DESIGN.md) · [brief](BRIEF.md) ·
[done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md)

## WP1 Cooked scene draws on adapters without indirect execution, selected from the capability record: done
[review](../../../.orchestrate/evidence/COOKED-DRAW/WP1-review.md)

## WP3 Prove material promotion on the first mesh submission: done
[review](../../../.orchestrate/evidence/COOKED-DRAW/WP3-review.md)

## WP2 Light the relief of near rock on a cooked slope: done
[review](../../../.orchestrate/evidence/COOKED-DRAW/WP2-review.md)

## WP8 Static meshes outside the camera cost no main-view work while keeping shadows and reflections: done
[review](../../../.orchestrate/evidence/COOKED-DRAW/WP8-review.md)

## WP7 A game can read one sampled texture total across cooked draws: done
[review](../../../.orchestrate/evidence/COOKED-DRAW/WP7-review.md)

## WP5 Rigid material hooks scroll with world time: done
[review](../../../.orchestrate/evidence/COOKED-DRAW/WP5-review.md)

## WP9 The water example's floats draw again after a cooked island: done
[review](../../../.orchestrate/evidence/COOKED-DRAW/WP9-review.md)

## WP13 The hooked material compile test finishes well within the merge processor-time bound: done
[review](../../../.orchestrate/evidence/COOKED-DRAW/WP13-review.md)

## WP6 Solid and cutout plants share the rigid material clock: done
[summary](../../../.orchestrate/evidence/COOKED-DRAW/WP6/summary.md)

## WP14 A rock or wall is drawn only into the Sun shadow maps it can darken

Ahead of WP10. `Pipelines::draw_shadow` in `crates/thrum-asset-gpu/src/draw.rs` passes no volume for rigid casters. Count first: if
the pass volumes would reject few triangles on the forest walk, stop and report. [Design](DESIGN.md#sun-shadow-casters-by-pass-wp14)

## WP10 Trace a submitted primitive to one placement and count shared geometry once

Brief label D2 ([submitted placements](DESIGN.md#submitted-placements-wp10)). Take this ahead of WP4: it waits only on `T2-CAPTURE` WP6 (`APPLE-TILE` WP20's four-target `SceneSurface::forward_identity`, demand/grant and `draw_with_identity` hooks are already live in `crates/thrum-render/src/contribution.rs` and `synthetic/forward_observation.rs`) and needs neither `CONTENT-LOOP` WP23 nor WP4. Leave `crates/thrum-render`, `crates/thrum-asset`'s cooked manifest container format and `crates/thrum-cook`'s ordinary cook bytes untouched. Validate four-target WGSL variants over WP13's reduced scene-seam classes in `crates/thrum-asset-gpu/src/material/clock_tests.rs` so single-threaded merge tests stay under 3.0 s, register only `cpu` `workspace` rows in `.config/device-tests.tsv` without raising the workspace device-test ceiling or stacking extra `FrameHost` builds onto existing `cooked_view_gpu` cases, and register any new example package in `.config/architecture.toml`.

## WP4 A shader samples the layers of the surface being drawn

[Design](DESIGN.md#sampling-the-current-surface). Waits on `CONTENT-LOOP` WP23. Extend WP2 and exercise both submissions with independent fixtures.

## WP11 Edit and undo wetness, a scuff and weathering on one layered surface

Brief label M1 ([editing a layered material](DESIGN.md#editing-a-layered-material-wp11)). Runs after WP4 (and transitively `CONTENT-LOOP` WP23) and `GAME-SDK` WP76, because the material stack evaluates over WP4's layered surface blend and preserves its `cooked_surface` and `terrain_surface` order before C08. Try the typed parameter and per-placement override schema in both generated scenes first (`WP11.1`) before freezing the `crates/thrum-asset-gpu` interface and building `scripts/layered_material.py`, add no new public spellings to `crates/thrum` (`LIGHTING` WP15–WP17 consume this crate's stack inputs), validate stacked WGSL variants over WP13's reduced scene-seam classes within the 3.0 s single-threaded merge budget, and register only `cpu` `workspace` rows in `.config/device-tests.tsv` with no private external inputs.

## WP12 Two actors sharing one material blink and wrinkle independently as the view turns
