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

## WP9 The water example's floats draw again after a cooked island

Take this first: main's hourly `gpu-tests` check fails until it lands, and it waits on no
other work package. WP5 changed the group a rigid cooked draw leaves at index 2, and the
water example's float pipeline inherits that group.
[Cause, what must hold and its cost](DESIGN.md#group-2-after-a-cooked-draw-wp9)

- **Reproduce first** with WP9.1's check; the validation error names the pipeline and the
  missing binding 12.
- **Change `crates/thrum-asset-gpu` only.** `examples/water` and `crates/thrum-water` are the
  owner's. If the two cases cannot pass without editing them or `crates/thrum-render`, end
  `BLOCKED` naming what stands in the way.
- **WP5's proofs are rerun, not rebuilt.** WP9.2 to WP9.4 are WP5's commands; leave
  `scripts/cooked_material_time.py` and `examples/cooked-scroll` as they are unless one fails
  for a reason the fix caused.

## WP6 Solid and cutout plants share the rigid material clock

Follow WP5 and VEGETATION WP12 in the same priority group. Extend the
[submitted scroll proof](DESIGN.md#submitted-scroll-proof) to the batch variants.
Keep private inputs out of fixtures, qualification, evidence and Git.

## WP4 A shader samples the layers of the surface being drawn

[Design](DESIGN.md#sampling-the-current-surface). Extend WP2 and exercise both submissions with independent fixtures.

## WP10 Trace a submitted primitive to one placement and count shared geometry once

## WP11 Edit and undo wetness, a scuff and weathering on one layered surface

## WP12 Two actors sharing one material blink and wrinkle independently as the view turns
