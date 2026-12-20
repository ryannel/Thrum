# SIM-3D log

- 2026-11-27 Planned from the lead's task, after the owner's "I approve the sdk plan" took the game SDK's scope
  answer 1. Five work packages, WP1 and WP2 with items. Parry as a dependency was weighed and not chosen.
  [What was chosen and why](../../../.orchestrate/evidence/SIM-3D/planning-2026-11-27.md), with
  [the planning probe](../../../.orchestrate/evidence/SIM-3D/planning-probe.md).
- 2026-11-27 Left for a planner of the whole project: the module list still says `SIM-3D` is "to be planned",
  in its planning input and its list of assumptions, and `GAME-SDK` WP16's `depends_on` is not yet written.
  The work package that delivers the move is `SIM-3D:WP4`. Nothing in the module list's interface row needed
  to change.
- 2026-11-28 [Design review 1](../../../.orchestrate/evidence/SIM-3D/design-review-1.md) asked for changes, with
  eight Must Fix findings. The design and the items of WP1 and WP2 were revised for all eight, with new items
  WP1.10, WP1.11 and WP2.9, and the Suggestion was taken.
  [What changed for each finding](../../../.orchestrate/evidence/SIM-3D/design-revision-2026-11-28.md).
- 2026-11-28 For `GAME-SDK`'s planner, when WP16 gets its items: the rise and descent of a climbed step and a
  snap are legs of no duration; a move's contacts are what it began inside and what took part of its motion;
  a move of more than 4,096 units is refused. [The handoff](DESIGN.md#interfaces) lists them.
- 2026-11-28 Left for a planner of the whole project: the module list's interface row for `SIM-3D` names a
  contact's normal, the mover's place and the motion left, and not yet the depth and the legs, which the
  SDK's own design already asks for.
- 2026-11-28 [Design review 2](../../../.orchestrate/evidence/SIM-3D/design-review.md) asked for changes, with
  six Must Fix findings, all settled in the design and in WP1.4, WP1.10, WP1.11, WP2.3, WP2.6, WP2.8 and
  WP2.9. The Suggestion was taken. It was the last round, so the planner checked each fix against its finding.
  [What changed for each finding, and the check](../../../.orchestrate/evidence/SIM-3D/design-revision-2-2026-11-28.md).
- 2026-11-28 For `GAME-SDK`'s planner, when WP16 gets its items, in place of the entry above: no leg of a
  move's path has length and no time, so `approach_speed` is defined on a rise, a descent and a snap; a path
  box is cut back to the query domain; a ray's `depth` comes from the depth test.
  [The handoff](DESIGN.md#interfaces) lists them.
- 2026-11-28 WP1 built the pair tests on one closest-feature routine and a separating-axis depth test.
  The Mac sweep measurement selected a 1/128-unit contact tolerance and a 1/256-unit half gap.
  Hand-worked Mac cases and 12,471 retained vectors passed on the Mac (development and release),
  Chrome Wasm and the iPhone simulator (function). The changed-word control named its differing
  vector. [Item proofs and measurement](../../../.orchestrate/evidence/SIM-3D/WP1/).
- 2026-11-28 WP1 review fixes preserve rounding residuals in the domain, collinearity and ray predicates.
  The sweep fixtures now finish clear of thin targets and cover opposing full-domain motions.
  The revised Mac measurement selects a 1/64-unit contact tolerance and a 1/128-unit half gap.
  Mac development and release, Chrome Wasm and the iPhone simulator reproduce all 13,288 retained
  answers. [Review fixes and target proof](../../../.orchestrate/evidence/SIM-3D/WP1/review-fixes/README.md).
- 2026-11-28 WP1's second review added exact turned-cuboid vertex and face contacts, finite solid ray
  endpoints and short controls, and half-gap motion-length boundaries. The pair test preserves small
  closest-feature displacements and rejects witnesses that cross a separating plane. The ray and
  sweep guards compare their limits before rounding them to travel distances. The Mac release corpus was regenerated
  because these corrections change some contact words and add hand-worked cases.
  [Review fixes and target proofs](../../../.orchestrate/evidence/SIM-3D/WP1/review-2/README.md).
- 2026-11-28 Revised WP1.2–WP1.4 after the third WP1 review. The [named boundary cases](DESIGN.md#wp1-boundary-cases)
  cover tangent pairs, grazing rays, finite endpoints and turned-face normals.
  [Decision for each finding](../../../.orchestrate/evidence/SIM-3D/WP1-boundary-revision-2026-11-28.md).
- 2026-11-28 Revised [WP1.3’s finite endpoint cases](DESIGN.md#wp1-boundary-cases) after design review.
  The oblique sphere’s short control now ends at (127/128,1,4) and requires a miss. Its surface clearance
  is 1/128 unit, while first entry takes another 0.036013 units along the ray, beyond the 1/64 allowance.
- 2026-11-28 WP1 proves the revised boundary cases in all nine frames. Ray overruns are measured along
  the ray in an endpoint-local frame. Triangle vertices retain their rounding residuals, and face
  projections retain the signed plane displacement for the sweep normal. The Mac measurement kept
  the 1/64-unit tolerance after all 1,277 rows passed. Mac development and release, Chrome Wasm,
  and the iPhone simulator matched all 14,593 retained vectors.
  [Revised proofs](../../../.orchestrate/evidence/SIM-3D/WP1/boundary-revision/README.md).
- 2026-11-28 WP1 keeps the supplied ray direction for the triangle’s endpoint allowance.
  The coplanar centroid ray misses at the origin and in all eight corner frames. The
  transverse endpoint and allowed oblique overrun still hit. All 14,638 retained vectors
  match on Mac development and release, Chrome Wasm, and the iPhone simulator.
  [Regression replay and target proofs](../../../.orchestrate/evidence/SIM-3D/WP1/triangle-parallel/README.md).
- 2026-11-28 WP1 retains local subtraction residuals for triangle planes and point-target rays.
  The reviewed parallel and zero-area triangles miss in every cyclic order. Point targets
  admit forward entries within 1/64 unit of the endpoint. The solid allowance follows
  the supplied motion, updating only the normal components in 36 existing vectors.
  All 14,857 vectors match on Mac development and release, Chrome Wasm, and the iPhone simulator.
  [Review replay and target proofs](../../../.orchestrate/evidence/SIM-3D/WP1/profile-ray/README.md).
- 2026-11-28 WP1 resolves shallow sphere and capsule-side ray entries, including the
  inclusive cutoff on oblique rays. Zero-radius capsules and collapsed cuboids use a
  compensated segment intersection. The Mac review replay passes in development and release.
  Mac development and release, Chrome Wasm and iPhone simulator function reproduce all
  15,070 retained answers. The 27 revised answers are clamped sphere normals and optional
  grazes in nine frames. [Target proofs](../../../.orchestrate/evidence/SIM-3D/WP1/shallow-entry/README.md).
- 2026-11-28 WP1 conditions all terms of the finite sphere cutoff together. The
  reviewer’s 30 axial cases pass in Mac development and release, and the preceding review
  probe still passes. The 414 new axial and oblique regression cases preserve every
  prior answer. Mac development and release, Chrome Wasm, and iPhone simulator function
  match all 15,484 vectors. [Target proofs](../../../.orchestrate/evidence/SIM-3D/WP1/sub-unit-allowance/README.md).
- 2026-11-28 WP1 preserves local residuals through tilted capsule side intersections.
  The nearer wall, both endpoint orders and the small-radius normal pass the Mac review
  replay. The 15 new rays preserve all prior inputs. The revised calculation updates hit
  words in 122 existing capsule rays. Mac development and release, Chrome Wasm and
  iPhone simulator function match all 15,499 vectors.
  [Target proofs](../../../.orchestrate/evidence/SIM-3D/WP1/capsule-ray/README.md).
- 2026-11-28 WP2 builds a reusable median-split bounding-volume tree for collider layers. The index reuses
  build storage, fills caller-owned answer vectors, and orders by centre distance or fraction, then slot.
  Casts cull by the full swept box and use the original motion in each pair test.
  The Mac oracle matched on every scene, including 10,000 colliders. The largest narrowing counts were
  193 boxes and 27 pair tests. All seven warmed operations allocated zero times. Mac development and release
  and Chrome Wasm reproduced all 15,547 vectors, including 48 new index rows with deep initial contacts.
  [Target proofs and source inspection](../../../.orchestrate/evidence/SIM-3D/WP2/README.md).
- 2026-11-29 WP2.5 checks that the Mac allocation test reported each of the seven warmed operations.
  All seven reported zero allocations. Removing the sphere overlap or renaming any operation failed
  with the missing name. A deliberate ray allocation was reported and the test passed.
  [Mac allocation check](../../../.orchestrate/evidence/SIM-3D/WP2/allocations-review-fix.log) ·
  [Mac controls](../../../.orchestrate/evidence/SIM-3D/WP2/allocation-controls.log).
- 2026-11-29 Planned WP3 and WP4 against the approved SDK scope and WP1’s measured 1/64-unit
  contact tolerance. WP3 carries the finite-ray and coplanar-triangle regressions through a level
  query. WP4 checks the turned-face normal, the exact floor seam and the timing of climbs and snaps
  through a move. The existing pair and index cases remain the conformance baseline.
- 2026-11-29 Design review, Must Fix 1. The move compares eligible contacts across fixed collision and
  collider indexes. WP4.2 swaps the sources of the near and far faces and checks both the first contact
  and the stopping side in each run.
- 2026-11-29 Design review, Must Fix 2. The move rule and WP4.3 now cover a tick starting at the
  3/256-unit wall-slide clearance. A unit of inward motion yields a depth-zero contact at time zero
  with the full motion left and one stationary leg for the whole tick.
- 2026-11-29 WP3 adds fixed collision over placed meshes, heightfields and solid boxes. Level recipes share
  immutable pieces and queries keep the pair tests' ordering and contact words. Ground height uses a downward
  ray spanning the query domain. The Mac oracle, boundary, source and gate tests pass. Removing a gate built
  zero pieces and adding the replacement built one. Mac development and release and Chrome Wasm release
  reproduced all 15,613 retained rows bit for bit, including 66 fixed-collision rows.
  [Target proofs and source inspection](../../../.orchestrate/evidence/SIM-3D/WP3/README.md).
- 2026-11-29 WP3 review fixes cuboid rays that rounded a gap between slab limits away or lost a small
  origin offset before projection. Mesh placements and heightfield constructors check the unrounded
  extents at the closed domain faces. The Mac regressions cover both edges of the tilted ledge, the
  steep face at y = 4.5, and flush and sub-grid overruns in placement and source packets. Mac development,
  Mac release and Chrome Wasm matched all 15,639 rows. The 26 new rows preserve every earlier answer.
  [Review fix evidence](../../../.orchestrate/evidence/SIM-3D/WP3/review-fix/README.md).
- 2026-11-29 WP3 resolves a flat cuboid's plane and closed edges from its supplied half-edges.
  Mac ground queries and short rays now match the equivalent mesh at the reviewed edge and corner,
  and stationary rays hit points on the plane. Nearby outside probes still select terrain. The
  14 new conformance rows cover the edge, corner, outside, stationary and coplanar cases.
  [Target proofs and reviewer probe replay](../../../.orchestrate/evidence/SIM-3D/WP3/flat-cuboid/README.md).
- 2026-11-29 WP3 clips solid cuboids on the faces spanned by the supplied half-edges and
  compares ray crossings at their shared edge. The Mac review replay hits all 25 closed-edge
  cases and the nonuniformly scaled ledge, with nearby outside rays selecting terrain. The
  Mac ground guard also covers corner casts along oblique rays. Mac development and release
  and Chrome Wasm matched all 15,682 rows. The 29 new fixed rows preserve all prior answers.
  [Target proofs and reviewer probes](../../../.orchestrate/evidence/SIM-3D/WP3/solid-cuboid/README.md).
- 2026-11-29 Planned WP5's items: the reference walk on the three targets, the simulator arm of every vector
  family, the Mac and Chrome cost records beside `SIM-2D`'s, the guide and the ledger. Added
  [precision at boundaries](DESIGN.md#precision-at-boundaries) after WP1 and WP3 failed eleven reviews between
  them on last-bit binary32 incidence at closed edges: items from WP4 state a tolerance there, a slope-limit
  band of 2⁻¹² in cosine and a skin-wide band at the step height and the snap distance. WP4.4 and WP4.6 were
  rewritten to it, so WP4 waits for its design review again.
- 2026-11-29 Design review, Must Fix 1. WP4.4 checks a fall parallel to a wall face at 3/128 unit
  clearance, between the contact tolerance and the skin. It requires a resting wall there and none
  at the 3/64-unit control.
- 2026-11-29 Design review, Must Fix 2. WP4.4 uses slope cosines 4/5 and 3/5 about a 3/4 limit.
  WP4.6 puts the step tops and pre-snap gaps three tolerances on either side of their settings.
  WP5.1 counts witness probes strictly more than one tolerance from the tested edges and corners.
- 2026-11-29 Design review, Must Fix 3. WP5.6 and WP5.7 require final floor support in all 2,000
  public move results for each timed ground and run. Only that ground can supply the floor.
  The separate pair-test count measures the work.
- 2026-11-29 Design review, Must Fix 4. Both cost checks declare the showcase terrain's glTF and
  referenced binary in their reads, so changing either input invalidates a previous pass.
- 2026-11-29 Final design review, Must Fix 1. WP4.4 repeats the same uphill move on the 4/5 slope.
  It must advance on a floor at limit cosine 3/4 and stop at a wall at 7/8. The cosine margins are
  1/20 and 3/40, both outside the 2⁻¹² band. WP4.6 repeats the climb and the snap independently
  on the same 29/64-unit step and gap. Each must succeed at 1/2 unit and be refused at 13/32 unit,
  with 3/64 unit of margin in both directions against a 2/64-unit skin. A fixed 45° limit would
  climb in both slope runs, and a fixed 1/2-unit allowance would accept both distance runs for each
  setting. Each would fail the stricter run.
- 2026-11-29 WP4 exposes a kinematic move over fixed collision and collider indexes. It clips
  motion, reports the final floor, wall and ceiling, and returns timed paths through slides,
  steps and snaps. Mac geometry checks passed, including the 600-tick slope hold and the
  rounded-time leg join. Mac development and release and Chrome Wasm reproduced all 15,691
  retained vector rows, including nine complete move results. The largest observed path used
  four legs and the largest contact count was three. The public limits are 12 legs and
  16 contacts, with the latter exercised by an initial-overlap overflow test.
  [Target proofs and capacity counts](../../../.orchestrate/evidence/SIM-3D/WP4/README.md).
- 2026-11-29 WP5 runs a registered sphere, capsule and cuboid walk through fixed collision and a collider
  index. Mac development and release, Chrome Wasm and iPhone simulator function matched all 15,691 vectors
  and all 16 corrected walk digests. The Mac serial and forced-parallel walks match, and both digest guards
  identify the changed tick. The creator guide now includes a runnable move and ray example.
- 2026-11-29 For the SDK planner, each 2,000-move batch exceeded a 60 Hz tick on both targets. Two release
  runs taken under load measured 54.72–267.37 ms on Mac and 65.19–258.17 ms in Chrome, with
  2,000 final floor reports per ground and zero warmed allocations. The figures are for the recorded
  ground-contact workloads, with the visit counts and retained SIM-2D comparisons alongside.
  [Target proofs and cost records](../../../.orchestrate/evidence/SIM-3D/WP5/README.md).
- 2026-11-29 WP5 review follow-up. The Mac and Chrome cost commands require both retained SIM-2D repeats
  and compare successive mesh builds by vertex and triangle counts. The terrain build tripped the growth
  check in three of four release runs. All 2,000 timed moves per ground reported final floor support.
  The guide now gives strictly ascending collider slots and the half-tolerance sweep's relative-motion
  limit. The move-and-ray example, both input refusals and the seven package checks passed.
  [Target records and review controls](../../../.orchestrate/evidence/SIM-3D/WP5/review-follow-up.md).

- 2026-12-04 “track-constrained craft movement with collisions and damage” (planning request). WP6 supplies the guided move and contacts after SHOWCASE WP8. The outside game owns damage rules.
- 2026-12-04 Revised WP6 to retest rival paths after a stop, check intermediate steering and corridor taper,
  and verify the impact normal and relative closing speed delivered to the damage rule.
  [Changes for each review finding](../../../.orchestrate/evidence/SIM-3D/design-revision-2026-12-04.md).
- 2026-12-04 Design review, Must Fix 1. WP6 treats a fraction-zero contact as blocking only when the
  current legs are closing along its normal. WP6.1 continues the overtake from the committed impact poses.
  At 50 and 100 m/s the craft must finish their legs and gain 5/6 m of separation without another impact
  or damage. WP6.2 checks that outcome in both the Mac and Chrome traces.

- 2026-12-05 The [forest goal](../../design/NEXT-GOAL-FOREST-SHOWCASE.md) puts the racer after forest delivery. Added the SHOWCASE WP17 dependency.

- 2026-12-09 [Track 10's seam ruling](../ARCHITECTURE.md#seam-rulings-for-track-10), after NAVIGATION's design review: NAVIGATION WP1 may add two read-only things to `crates/thrum-sim3d`, a visitor on the fixed level that gives every primitive reaching a box (placed triangle, terrain cell or box, for chosen layers, in a fixed order) and a piece's world bounds and layer. No existing function, result, retained vector, work package or item of SIM-3D changes. NAVIGATION WP1.10 proves it.
- 2026-12-20 User, as the lead gave it: "Ok fold this all into the orchestrator plan". And the owner in chat that day: "3D rigid-body dynamics - no let's get this in. we need to build for 3d as a first class citizen and do it now." Rigid bodies in 3D are [`DYNAMICS-3D`'s](../DYNAMICS-3D/DESIGN.md) ([track 15](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics)). This module keeps shapes, queries, fixed collision and the kinematic move, still with no mass and no world state. The design's exclusion and the plan's first assumption now say so. WP7 (a test car's wheels on a course, the brief's H15) has items and stands ahead of WP6, which waits for the forest. WP8 (a character among bodies, H9) is a heading. Ruling 2 of track 15 lets `DYNAMICS-3D` add contact points and shapes of several parts to `thrum-sim3d`, additively. No existing item changed.
