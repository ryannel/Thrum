# VEGETATION plan

The [design](DESIGN.md) goes through independent design review before WP1. WP1 and WP2 end in the running scene on native Mac and hardware Chrome.

## WP3 Reject incomplete shadow timings and substituted wind takes

While FOREST-ASSETS builds the fir, land the checker and capture-receipt repairs from `f14e6a816` and their device-free regression tests from `115bb9c5e`. Carry the checker, receipt writer and tests from those commits independently of the planting trials. The [historical replay](../../../.orchestrate/evidence/VEGETATION/WP1/review-repair/historical-replay-controls.log) exercises both target formats. The retained grove and store at `34c61cd0c62e` are available to rehearse the fixed and elapsed still-air and crosswind runs on both targets while WP5 is in production. WP1 owns the fresh visual takes and reserved measurements.

## WP1 Walk around a wind-bent conifer and through its understory

Resume from `build/vegetation-75c760b1` at `34c61cd0c62e`. Keep the grove, rooted placements, wind and caster paths and both targets’ capture setup. The [handoff](../../../.orchestrate/evidence/VEGETATION/WP1-handoff.md) locates those artifacts and the receipt controls.

Once FOREST-ASSETS WP5 passes, bind its accepted walking publication for each target, including the WP4 spruce and revised shoulder fir. Use that target’s exact pin in the capture and cost checker. Reinspect the turn and held view, root motion and ground shadows. Freeze the accepted publication, compiled plantings and target builds for all four takes per target. Measure the prepared geometry, cutout and off arms sequentially under the short foreground `lock quiet` reservation. WP1.3 reads the fresh matched production record. Keep the prior measurements as history.

## WP2 Travel from the forest floor to an unbroken distant canopy

## WP9 Leaves stay lit as the viewer turns past either side

Take the [lighting repair](DESIGN.md#two-sided-foliage-at-walking-height-wp9) first after
track 12 round one, ahead of unstarted features. It has no bank input or SDK prerequisite.
Reproduce on the generated card before changing the forward path.

## WP11 Branches stay in view as the eye passes the plant

Take the [near-plane repair](DESIGN.md#walking-past-a-plant-wp11) alongside WP9 in priority,
immediately after it behind track 12 round one and before WP5 or other unstarted features.
Keep selection separate from lighting. Show the banded failure and unbanded control before
the repair. Use only generated geometry and camera poses. Keep private valley inputs out of
qualification, fixtures and source control.

## WP21 Dappled sunlight under a canopy stays continuous across centimetre steps and turns on Mac and Chrome

Take [3D radial canopy distance and persistent Sun-caster hysteresis](DESIGN.md#canopy-shadow-continuity-across-small-steps-and-turns-wp21)
immediately after WP11 and ahead of WP19 behind track 12 round one. Extend `cooked_view_gpu::foliage_casters`
without adding a workspace device-test entry, and prove centimetre steps and camera turns under a
Thrum-owned canopy on Mac Metal and hardware Chrome WebGPU. Keep private valley inputs out of
qualification, fixtures and source control.

## WP19 Plants keep their range across render-scale changes and blend detail continuously

Take [scale-invariant selection and continuous transitions](DESIGN.md#stable-stand-across-render-scale-and-movement-wp19wp20)
immediately after WP11 behind track 12 round one, ahead of WP12, WP14, WP5 and all unstarted
features, keeping WP9 and the planned shading work intact. Extend the existing
`cooked_view_gpu` Metal test without adding a new device-test entry. Keep private valley
inputs out of qualification, fixtures and source control.

## WP20 A walking view keeps a stable stand across detail changes and half render scale on Mac and Chrome

Run the [paired before-and-after walk and cost proof](DESIGN.md#frame-budget-immediate-sdk-hooks-and-two-target-walk-proof-wp19wp20)
immediately after WP19 on a Thrum-owned meadow-and-canopy walk on Mac Metal and hardware
Chrome WebGPU. Record the `before` takes and cost receipts by running the same walk harness
against the pre-WP19 `thrum-asset-gpu` revision rather than retaining a legacy `render_extent`
selection branch on `main`. Return the before/after moving captures, target frame costs,
public hooks and verified replay revision to the lead for the valley handoff.

## WP12 Authored materials appear on solid and cutout plants

Take the [material repair](DESIGN.md#batch-materials-wp12) after WP11 in the same River Bend
repair group behind track 12 round one, before WP5 and all unstarted features. Reproduce the
silent failure before changing promotion. Use generated inputs only.

## WP14 Batch setup names and refuses unsupported detail normals

Take the [setup repair](DESIGN.md#batch-detail-normals-wp14) after WP12 behind track 12
round one, before WP5 and all unstarted features. Return the diagnostic and a supported
mixed placement example to the lead for the valley handoff.

## WP5 A forest view that has not changed costs no work for each plant

The code review's AS1-1. [Staging plants each frame](DESIGN.md#staging-plants-each-frame-wp5) Add the counts and
take the `before` half of the record on the otherwise unchanged stage paths before changing them, because it
cannot be taken afterwards. `scripts/prove_vegetation_ridge.py` already runs the four held ridge views and the
ridge walk on both targets, and `FoliageDraws` already reaches its records. The record's timings are taken
beside other builders and are a tripwire; the counts are what the check holds. Include the generated forest walk and its reduced
control in the baseline before changing admission. Keep the off-trail sites resident in
both. Return the visit counts and costs by target to the lead.

## Open for the user

- Assumption: the author can identify each independent scatter piece and supply a shared mesh and local pose for it. Contact preserves each piece’s shape and rotation, allowing its height to change independently.

- Assumption: the game can supply a linear transmission texture for each distinct leaf UV layout and a matching atlas where it uses far crowns. Direct Sun is the light source for this effect.

- Assumption: the flower needs RGB tint only. Retain any authored alpha in cooked data and leave cutout coverage texture-driven.

- Assumption: the converter can preserve a custom `_WIND` pair and supply signed MikkTSpace tangents for the chosen UV0 bake. Questions are in the shared valley handoff.

- Assumption: instance RGB is a static linear multiplier per planting in [0, 1], with white as the default.

- Assumption: foliage detail bands measure angular projected height against a 720-pixel reference vertical view by default so dynamic render scale and display pixel density do not move plant boundaries, while an explicit quality setting or scene configuration can still scale foliage detail range.

## WP13 Plants in one batch keep individual colours across detail changes

Take the [instance multiplier](DESIGN.md#instance-colour-wp13) first among features after WP5.
Use its staging counters and the unchanged ridge route. Return the public example, measured
cost and retest revision to the lead for the valley handoff, as for WP12's supported hook paths.

## WP15 Sunlight shows through thin leaves as the player walks past

Take [leaf transmission](DESIGN.md#leaf-transmission-wp15) immediately after WP13 in the
valley group, behind round one and the existing repairs, ahead of the bank work. Try the
public calls before settling the binding. Send the lead the examples, diagnostic output,
retest revision and costs for the valley handoff. Leave tint correction to the game and
stem visibility to WP11.

## WP16 Two clients try placing a twig and a cluster on a bank

Use the [trial](DESIGN.md#try-the-calls-wp16) before committing to a shipping interface. Log any proposed changes for planning before WP17.

## WP17 A tilted twig and separate pieces of litter settle on shared ground

Implement the [contact calculation](DESIGN.md#one-vertical-correction-per-independent-piece-wp17) and submission path. Keep the CPU guards small. WP18 holds the two device runs.

## WP18 Walk past grounded litter as the bank changes detail

Run the [crossing](DESIGN.md#edge-crossing-and-forest-cost-wp18) with independent generated inputs only. Return public calls, diagnostics, target costs and the verified retest revision to the lead for the valley handoff.

## WP6 Try the bank inputs from two glTF consumers

After WP5, track 12 round one and GAME-SDK WP64 (which includes WP46), take V07 before WP4.
Use the [bank inputs](DESIGN.md#external-bank-inputs-wp6wp8) in a trial outside the shipping API.
Return any changes to planning before providers commit to the format.

## WP7 Branches sharing UVs bend independently through a change of detail

The lead should link CONTENT-LOOP’s vertex delivery before release to build. Publish the wind
example and refusal diagnostics for GAME-SDK WP71. Prove the existing fern alongside the tree.

## WP8 Bark and stone relief follow the moving Sun

Keep behind WP7. Link CONTENT-LOOP’s tangent delivery and COOKED-DRAW’s evaluator before release
to build. Publish the combined example, channel convention and fallback report for GAME-SDK WP71–72.

## WP10 Stems and petals share a texture and keep their own colours

Link CONTENT-LOOP’s validated COLOR_0 delivery before release. Use the
[tint comparison](DESIGN.md#stem-and-petal-tint-wp10) independently of the wind selection.

## WP4 Walk an unbroken forest floor that thins away without an edge

SHOWCASE WP15 is blocked on this. [A continuous forest floor](DESIGN.md#a-continuous-forest-floor-wp4) · [WP15 handoff](../../../.orchestrate/evidence/SHOWCASE/WP15-handoff.md)

## WP22 Pin a windblown plant and follow the primitive and detail actually drawn
