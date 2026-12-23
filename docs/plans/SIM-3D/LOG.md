# SIM-3D log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/SIM-3D/LOG.md`).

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
