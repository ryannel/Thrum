# COOKED-DRAW log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/COOKED-DRAW/LOG.md`).

- 2026-12-22 Planned WP10 (track 15 D2) and WP11 (track 15 M1) with done-when items, leaving WP4's authorised items unchanged. WP10 needs only `T2-CAPTURE` WP6 and neither `CONTENT-LOOP` WP23 nor WP4, so it moves ahead of WP4; WP11 edits a layered surface over WP4's `terrain_surface` order and `GAME-SDK` WP76, so it follows WP4. Refined [submitted placements](DESIGN.md#submitted-placements-wp10) (separating per-code primitive records from sample-specific final world normals and using vertex-pulled/mesh-stage primitive codes without `PRIMITIVE_INDEX`), [layered material edits](DESIGN.md#editing-a-layered-material-wp11) and the [transmission seam](DESIGN.md#transmission-on-cooked-surfaces-lighting-wp3-seam), and marked Done WP2, WP3, WP6, WP7, WP8 and WP13 `: done` in [PLAN.md](PLAN.md).

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  WP14 (the review's item 4) goes ahead of WP10. WP10, WP4 and WP11 keep their items and are marked later.

- 2026-12-22 Revised WP14 after its [design review](../../../.orchestrate/evidence/COOKED-DRAW/design-review.md) asked for four changes.
  1. Near layers: dropped the skip. Air reads those layers whatever surfaces are near, and nothing reports receivers to the processor. WP14 now only culls, and `crates/thrum-render` keeps drawing every layer.
  2. Trial: it is now the first item, WP14.1, with a no defined as less than a tenth of the Sun passes' triangles rejected on the forest walk. The others pass on a no, and their checks accept `trial-stop.md`.
  3. Picture check: WP14.3 now draws real cooked placements in `thrum-asset-gpu`, with and without the culling.
  4. Terrain: the design says cooked terrain tiles are culled too, the question about unchanged lists names only plants and skinned models, and the valley's 6 to 7% is put down to later meshlet culling.
  Suggestions taken: the CPU cases use `--lib`, the "refreshed on a later frame" case went with the skip, the design says the fitted volume already reaches the Sun, and the unsourced claim about release scenes went. River Bend's ground is built in 16 m plates (`plates.mjs` in the valley project's installed tools), so the culling applies there.

- 2026-12-22 Revised WP14 after its [design review](../../../.orchestrate/evidence/COOKED-DRAW/design-review.md) asked for one change: the forest walk has a single
  rigid caster, so the trial there could only say no. The trial (WP14.1), the expected fall (WP14.4) and the assumption in PLAN.md now name River Bend's
  32-second walk, run from a scratch copy. A [rough count](../../../.orchestrate/evidence/COOKED-DRAW/WP14/planner-count.md) there rejects about a third of the triangles.
  [Full entry](../../../.orchestrate/evidence/COOKED-DRAW/WP14/plan-revision-2.md).
- 2026-12-23 New heading WP15, from [River Gun](../ARCHITECTURE.md#the-fourth-batch-from-river-gun): a cooked model is shaded with its own normal, roughness and metalness maps. `CONTENT-LOOP` WP22 cooks the normals and tangents and
  nobody owned the drawing. Later than the first release. The design is untouched, so its approval stands for WP14.
