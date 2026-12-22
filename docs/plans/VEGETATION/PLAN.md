# VEGETATION plan

[Design](DESIGN.md) · [done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md)

## WP3 Reject incomplete shadow timings and substituted wind takes: done

## WP1 Walk around a wind-bent conifer and through its understory: done

## WP2 Travel from the forest floor to an unbroken distant canopy: done

## WP9 Leaves stay lit as the viewer turns past either side: done
[review](../../../.orchestrate/evidence/VEGETATION/WP9-review.md)

## WP11 Branches stay in view as the eye passes the plant: done

## WP21 Dappled sunlight under a canopy stays continuous across centimetre steps and turns on Mac and Chrome: done
[review](../../../.orchestrate/evidence/VEGETATION/WP21-review.md)

## WP19 Plants keep their range across render-scale changes and blend detail continuously: done
[review](../../../.orchestrate/evidence/VEGETATION/WP19-review.md)

## WP20 A walking view keeps a stable stand across detail changes and half render scale on Mac and Chrome: done
[review](../../../.orchestrate/evidence/VEGETATION/WP20-review.md)

## WP12 Authored materials appear on solid and cutout plants: done
[review](../../../.orchestrate/evidence/VEGETATION/WP12-review.md)

## WP14 Batch setup names and refuses unsupported detail normals: done
[review](../../../.orchestrate/evidence/VEGETATION/WP14-review.md)

## WP5 A forest view that has not changed costs no work for each plant

The code review's AS1-1. [Staging plants each frame](DESIGN.md#staging-plants-each-frame-wp5) Add the counts and
take the `before` half of the record on the otherwise unchanged stage paths before changing them, because it
cannot be taken afterwards. `scripts/prove_vegetation_ridge.py` already runs the four held ridge views and the
ridge walk on both targets, and `FoliageDraws` already reaches its records. The record's timings are taken
beside other builders and are a tripwire; the counts are what the check holds. Include the generated forest walk and its reduced
control in the baseline before changing admission. Keep the off-trail sites resident in
both. Return the visit counts and costs by target to the lead.

## WP23 Foliage material and caster GPU checks build only the pipelines their claims need

Measure where wall and processor time go, how many `DeviceSite` pipelines (`--features draw-probe`)
each sub-section builds and which configurations each claim needs before editing code, following
[Fast foliage material and caster GPU checks](DESIGN.md#fast-foliage-material-and-caster-gpu-checks-wp23).
Check whether a real `MaterialReload` promotion in a game can stall the same way, and fix
`crates/thrum-asset-gpu/src/` if so rather than working around it in the test. Keep the exact
registered test names and `.config/device-tests.tsv` rows (`LIGHTING` WP3.2's check selects
`/translucent_closure_gpu/`, so leave `translucent_closure.rs` untouched while `LIGHTING` WP3 is
in progress; `COOKED-DRAW` WP6 builds foliage clock tests in `scripts/cooked_material_time.py` and
`examples/cooked-scroll`), keep every assertion across both draw paths and views, and raise no wait
limit, timeout or retry.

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
