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

## WP7 A game can read one sampled texture total across cooked draws

Take this after WP8, [round one](../ARCHITECTURE.md#river-bend-priority)
and CONTENT-LOOP WP24. Leave any running builder in place. Use [generated draws](DESIGN.md#sampled-texture-bytes-per-generation)
on both targets. Build the three modes of `scripts/check_draw_residency.py` in WP7.
Give the lead the verified revision, feature flag, query and profile results
for the external retest. Keep private inputs and receipts out of qualification and Git.

## WP5 Rigid material hooks scroll with world time

Stay in the same external valley group, before
WP4 and other unstarted features. Start with the [scroll example](DESIGN.md#world-time-in-cooked-material-hooks)
and a legacy hook. Use generated fixtures only. Give the lead the supported call, clock
setup, verified revision and target results for the private valley handoff.

## WP6 Solid and cutout plants share the rigid material clock

Follow WP5 and VEGETATION WP12 in the same priority group. Extend the
[submitted scroll proof](DESIGN.md#submitted-scroll-proof) to the batch variants.
Keep private inputs out of fixtures, qualification, evidence and Git.

## WP4 A shader samples the layers of the surface being drawn

[Design](DESIGN.md#sampling-the-current-surface). Extend WP2 and exercise both submissions with independent fixtures.
