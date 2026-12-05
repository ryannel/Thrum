# VEGETATION log

- 2026-12-05 The [owner’s forest goal](../../design/NEXT-GOAL-FOREST-SHOWCASE.md) asks for “something properly beautiful with high end assets” Added WP1, WP2 for the running forest.

- 2026-12-05 FOREST-ASSETS design review, Must Fix 1 and 2. VEGETATION consumes the delivered octahedral views for stand transitions and reads the family's paired linear wind mask through each deforming mesh's first UV set. The same channel meanings apply to the WP1 specimen and the WP2 delivery.

## 2026-12-05 forest design review

1. WP2.1–2 now compare a reflection-only asymmetric crown to the same tree observed from the reflected eye on each target. The design specifies selection, projected size and atlas direction per requested view.
2. FOREST-ASSETS WP2 defines and bakes the pinned family. The cooked UV0 preserves each branch's wind-mask address through welding and reordering. The family supplies each atlas tile's direction, orientation, depth scale and normal encoding. FOREST-ASSETS WP2.3 checks the restore against the master. VEGETATION WP2.6 follows the same branches and crown views through the renderer.
3. WP2.1–2 trace a committed wind reversal to the stand and relight the same near and far crowns from sunset to morning.
4. WP2.3 compares the deformed tip and its low-Sun shadow with culling bypassed at their respective selection boundaries.
5. WP2.4 observes C07 motion or explicit invalidity after a skipped acquisition and invalidity for newly covered impostor pixels without prior correspondence.
6. WP2.5 opens a sightline through a terrain planting mask and an adjoining scene exclusion band, and checks tree and ground-cover roots and identities on the surviving slope.
7. WP1.3 compares repeated, overlapping crowns at walking height. WP2.7 records inside-stand, crossover, grazing ridge and reflected pool workloads on both targets, including host load and whole-frame cost. SHOWCASE WP17 retains cadence qualification.

Took the close-range reference suggestion. The evening walk towards Mount Shann in Red Dead Redemption 2 puts trunks, branches and shadows at the specimen's viewing distance. The trail-to-skyline reference remains in WP2.

## 2026-12-05 pool mirror review

Must Fix 1. A river chart alone supplies no candidate mirror plane. WP2 now uses a visible fixed-level basin in the vegetation proving ground. WP2.1 and WP2.2 identify the submitted slot at the basin’s level and compare the off-screen crown on the water with the same tree from the reflected eye. WP2.7 measures that camera on both targets, with the basin mirror submitted in both timing runs and foliage drawn into it in the enabled run.

## 2026-12-05 WP1 walking-height proving ground

The V1 game attaches a self-authored conifer and understory through cooked residency. Each cell's material batch has
one static instance stream. Its placements use the fixture ground surface; winding, scale and wind phase stay tied
to the planting rather than its draw order. The shared wind evaluator consumes the rendered tick and samples the
linear paired mask at cooked UV0 and base mip. Colour and Sun depth use the same positions and half-alpha rule.
The forward draw retains the submitted wind endpoint for motion; new or discontinuous placements do not claim a
prior correspondence. The batch bounds include the admitted wind displacement.

The WP1 fixture uses portable indexed instancing on both targets and compares explicit sprayed needles to cutouts
baked from the same outlines. A separate GPU raster replay measures projected coverage without depth rejection.
Capture-off measurements attribute the enabled/disabled difference in the shared forward and Sun depth passes.
The proof is limited to the walking-height stand. Production family delivery, distant selection, reflection-only
crowns, live weather integration and final display cadence are outside WP1.

## 2026-12-05 WP1 target checkpoint

The capture-off tripwire passed on Mac Metal and hardware Chrome. The portable cutout path used a
29.36 ms median GPU span on Metal and 32.64 ms on Chrome, against 48.98 and 54.53 ms for explicit
geometry. These were loaded-host measurements at 1280 × 720, not display cadence. Chrome occasionally
reports equal, quantized pass endpoints. The checker accepts those measured zero samples only when the
pass median is resolved, and still rejects a missing query or a nonpositive whole-frame span.
[Target receipts and visual studies](../../../.orchestrate/evidence/VEGETATION/WP1/index.md)

Both target captures reached the rooted stand. Visual qualification remains open. On the sculpted
candidate, two independent readings found that broad planar sprays still lacked the dense, uneven
silhouette of the Mount Shann conifers. The follow-up studies contrast filled envelopes with a bake of
fine individual needles along the supporting twigs, adapting the production technique of baking whole
twig clusters. No external model or image is used. [SpeedTree cluster technique](https://docs.unity.com/en-us/speedtree-modeler/10/clusters).

## 2026-12-05 WP1 native realtime startup retake

The rebuilt Metal take starts with the measured sculpted publication drawn. All 38 exact submissions completed
with no cooked-draw errors. The evidence driver now checks that retained images and capture-off receipts came from
the declared revision, binary and cooked publication. Repacking the measured comparison produced a byte-identical
timing record. The radial-shoot and dense-tuft art studies are unselected. The former still read as a thin screen
against the Mount Shann skyline, and the latter brought back flat leaves at walking distance.
[Native receipt and target studies](../../../.orchestrate/evidence/VEGETATION/WP1/index.md)

The repository guard caught shader source substitutions in the foliage pipeline. The forward pass now declares
pipeline overrides for two-sided lighting and alpha rejection. Ordinary materials retain their default behavior.
The foliage forward, Sun caster and coverage replay use the same Rust half-alpha threshold. The repository guard
passed after the substitutions were removed. The target rebuild and next visual candidate are not yet qualified.

The dynamic-scale check caught a thread-sharing regression from storing recording-only Sun volumes in the
prepared cascade. They now travel with the graph execution and are derived from the exact per-layer upload,
including each outline sample and the height map. No lock or per-frame allocation was added. The existing
dynamic-scale threading witness compiles under targeted Clippy with creation counters enabled.

## 2026-12-05 WP1 walking-stand qualification

The window layout keeps the rooted hero and opens eleven gaps in the repeated tree cover. All eight fixed
and elapsed takes completed on Metal and hardware Chrome. The planted base stays stable while the held
captures show bough and cast-shadow movement. The stand did not meet the Mount Shann layering bar. The
middle and rear crowns still read as one dark band, even after changing the crown taper, middle-tree
spacing and light. A curved-normal scout exposed a separate backface shading fault and was not promoted.

The two matched capture-off comparisons completed for this fixture. Loaded selected GPU spans were
47.50 ms on Metal and 50.17 ms on Chrome, against 10.88 and 11.89 ms off. The checker refused the newer
record. The earlier sculpted pass is historical and does not qualify this layout.

Propose that FOREST-ASSETS supply a production crown and a distinct shoulder group for another
walking-height qualification. Freeze the visual fixture before repeating the target timing pairs in
a reserved measurement window.
[Captures, cost and production references](../../../.orchestrate/evidence/VEGETATION/WP1/window-stand-inspection.md)
