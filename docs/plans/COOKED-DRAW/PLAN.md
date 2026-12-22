# COOKED-DRAW plan

Cooked draw paths and surface materials belong to G5 under
[the G5 decision](../../design/decisions/G5-CONTENT-ADDRESSED-LOOP.md). [Design](DESIGN.md) · [brief](BRIEF.md) ·
[done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md)

## WP1 Cooked scene draws on adapters without indirect execution, selected from the capability record: done
[review](../../../.orchestrate/evidence/COOKED-DRAW/WP1-review.md)

## WP3 Prove material promotion on the first mesh submission

Build this next, before WP2. Replace the ordering assertion in the existing ready-before-content
GPU test with observations taken after each frame on both cooked draw paths.
[Cause and submission contract](DESIGN.md#wp3-material-promotion-on-the-first-mesh-submission)

## WP2 Light the relief of near rock on a cooked slope

Use the [authored rock witness](DESIGN.md#wp2-shading-normals-on-cooked-rock) in a small ordinary cooked scene on main. The terrain handoff identifies a CC0 rock-face scan with pinned inputs suitable for baking the witness. [Scan and provenance](../../../.orchestrate/evidence/TERRAIN/WP1/ledge-scree/README.md)

Once CONTENT-LOOP WP11 supplies the texture binding, use one hooked rock placement for the three near views on Mac and hardware Chrome. Keep the camera, grazing Sun and detail texture fixed.

| Placement binding | What to compare in the same near view |
| --- | --- |
| Authored scale and strength | Use the known face span to read the distance in metres between repeats of an identifiable ridge. |
| Double metres per repeat, keep authored strength | The distance between repeats of that ridge doubles. |
| Restore authored scale, lower strength to a smaller positive value | The ridge returns to its original spacing and position, with weaker relief lighting. |

For WP2.3, follow the shader selected for that detail-enabled placement from the G6 hook to shared lighting. Its base colour and roughness must reach the light step together with its perturbed normal. [WP2 acceptance items](DONE.json)

TERRAIN WP1 owns the valley integration and its final walk. The witness and the material binding can be built independently of the unmerged terrain branch.

## WP8 Static meshes outside the camera cost no main-view work while keeping shadows and reflections

Take [main-view frustum culling and single-level surface support](DESIGN.md#off-camera-static-meshes-and-single-level-surfaces-wp8)
first among unstarted `COOKED-DRAW` packages immediately behind [round one](../ARCHITECTURE.md#river-bend-priority),
ahead of WP7, WP5, WP6 and WP4. Register WP8.1's new device-free `thrum-asset-gpu` test cases as
`cpu` rows in `.config/device-tests.tsv`, extend an existing `cooked_view_gpu` Metal case without
adding a workspace device-test entry, and prove a Thrum-owned scene on Mac Metal and hardware
Chrome WebGPU across `Indirect` and `Direct`. Keep private diagnostic inputs out of qualification
and Git.

The code is merged (b5f70e81f) and `build/cooked-draw` at 9b34fadba holds the rest; only WP8.2's
cost tripwire is unrecorded. [The handoff](../../../.orchestrate/evidence/COOKED-DRAW/WP8-handoff.md)
says how the scene is served and the arms are run.

- **No quiet window.** Record the repeats under the `gpu` lock for the Mac arms and the `chrome`
  lock for the Chrome arms while other builders work, and don't end `BLOCKED` asking for a quiet
  machine. Load only adds time, so the fast end of a repeat is what the code can do, and a cost
  that culling really adds lifts it in every repeat; the tripwire compares that, not medians.
- **Chrome needs animation frames**, which stop when the display sleeps. Wake the display as
  AGENTS.md says for a stalled run and hold it for the Chrome arms only. A run without frames is a
  missing measurement to record again, not a result.
- **The verifier** in the working folder still applies the earlier median rule to the first run's
  records. Change it to WP8.2's rule and leave its other claims as they are.
- **A culled arm that fails twice** is a real cost: find it, starting with the per-frame cull and
  uniform work on the `Indirect` path, before recording again.

## WP7 A game can read one sampled texture total across cooked draws

Take this after WP8, [round one](../ARCHITECTURE.md#river-bend-priority)
and CONTENT-LOOP WP24. Leave any running builder in place. Use [generated draws](DESIGN.md#sampled-texture-bytes-per-generation)
on both targets. Build the three modes of `scripts/check_draw_residency.py` in WP7.
Give the lead the verified revision, feature flag, query and profile results
for the external retest. Keep private inputs and receipts out of qualification and Git.

## WP5 Rigid material hooks scroll with world time: done
[review](../../../.orchestrate/evidence/COOKED-DRAW/WP5-review.md)

## WP9 The water example's floats draw again after a cooked island: done
[review](../../../.orchestrate/evidence/COOKED-DRAW/WP9-review.md)

## WP13 The hooked material compile test finishes well within the merge processor-time bound

Take this first, ahead of WP6; it waits on no other work package. WP5's
`material::clock_tests::the_documented_scroll_and_a_legacy_hook_compile_in_every_hooked_variant`
uses 13.6 s of processor time across its worker threads when `./dev check` retries it serially
against the 10 s single-thread bound, refusing merges whenever a busy Mac sends it to retry.
[Cause, measurement and what must hold](DESIGN.md#hooked-variant-compile-check-in-the-merge-tier-wp13)

- **Measure before choosing a fix** on the workspace test binary `./dev check` builds: record
  where wall and user-plus-system processor time go (`thrum_render::composed_sources()`, string
  assembly, `naga` parsing and validation, and worker threads) and how many hook-bearing
  composed scene sources reach the compiler as distinct text or seam structure for what the test
  proves. Keep the before/after breakdown in `.orchestrate/evidence/COOKED-DRAW/WP13/`.
- **Keep full protection on one thread.** Run single-threaded (no undeclared worker pool), keep
  the live rustdoc `cooked_simulation_seconds()` example and the three-argument
  `CookedSurfacePoint` legacy hook `naga`-validated across every hooked variant, and verify
  every hook-bearing composed scene source through the reduction rather than sampling a fixed
  subset.
- **Change `crates/thrum-asset-gpu` only** (plus `scripts/cooked_material_time.py` if helpful).
  Leave `crates/thrum-render` (`TEST-SUPPORT` owns `wgsl_records` and
  `wgsl_single_declaration`), `.config/nextest.toml` and `.config/long-tests.txt` untouched.

## WP6 Solid and cutout plants share the rigid material clock

Follow WP13 and VEGETATION WP12 in the same priority group. Extend the
[submitted scroll proof](DESIGN.md#submitted-scroll-proof) to the batch variants.
If WP6 extends `material::clock_tests::the_documented_scroll_and_a_legacy_hook_compile_in_every_hooked_variant`
(and the unhooked clock check) to `combine_foliage` main and secondary variants, validate them
over WP13's reduced scene-seam representatives rather than per composed scene string so the test
stays single-threaded and at or below WP13's 3.0 s processor-time bound
([merge-tier compile check](DESIGN.md#hooked-variant-compile-check-in-the-merge-tier-wp13)).
Keep private inputs out of fixtures, qualification, evidence and Git.

## WP4 A shader samples the layers of the surface being drawn

[Design](DESIGN.md#sampling-the-current-surface). Extend WP2 and exercise both submissions with independent fixtures.

## WP10 Trace a submitted primitive to one placement and count shared geometry once

## WP11 Edit and undo wetness, a scuff and weathering on one layered surface

## WP12 Two actors sharing one material blink and wrinkle independently as the view turns
