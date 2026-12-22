# DYNAMICS-3D plan

A 3D game gives a thing a body, and the engine moves it: it falls, collides, stacks, rests, hangs from
joints, rides on springs and breaks, the same on every device.
[Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) ·
[the brief](../../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md), whose label each work package below carries

Before any work package, read [Mechanisms](DESIGN.md#mechanisms), [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff)
and [the seam rulings for track 15](../ARCHITECTURE.md#seam-rulings-for-track-15).

## Open for the user

- Assumption: the solver is chosen by WP1's trial against the design's five gates, as the owner's brief asks. A kernel in the rules profile, the kind `SIM-2D` built, is the result the design expects, and Rapier and Jolt are measured beside it.
- Assumption: a body's shape is one or more of `SIM-3D`'s spheres, capsules and cuboids. A convex hull from a model is not in the first stretch.
- Assumption: in a match a 3D body is confirmed state and is not run ahead, as in 2D, until `SESSION` qualifies a coupled state.
- Assumption: WP5 gets its items once WP3 and WP4 land, and WP6 to WP12 get theirs after WP2's call trial reports.

## WP1 A crate is dropped, struck off-centre and hit by another under each solver that could carry 3D bodies, and one is chosen from what was measured: done

[Review](../../../.orchestrate/evidence/DYNAMICS-3D/WP1-review.md)

## WP2 Two small programs try the proposed 3D body calls

Brief label H10. `SIM-2D` WP10's trial is the pattern: its two programs and sketch are in that module's evidence folder, and [its result](../GAME-SDK/DESIGN.md#rigid-bodies-in-2d) shows what a trial settles. The pendulum's joint is a signature in the sketch, since joints are WP8's. No file under `crates/` changes.

## WP3 Static, kinematic and dynamic bodies fall, turn and answer forces, torques and impulses by their mass

Brief label H4. WP1 left the selected rules-profile kernel in `crates/thrum-dynamics3d` (currently spheres and unturned/turned single cuboids without capsules, compound parts or damping, and with grown bounding spheres in `BodyStep`'s internal `ColliderIndex`), and `crates/thrum-dynamics3d/tests/trial.rs` remains in `./dev check`. Replace the bounding-sphere stand-in in the tick-start `ColliderIndex` with every body's exact placed `SIM-3D` part shapes under [ruling 2](../ARCHITECTURE.md#seam-rulings-for-track-15), while leaving `Shape`, `Collider`, `ColliderIndex` and every existing retained vector in `examples/sim3d-run` and `scripts/sim3d_conformance.py` untouched (`SIM-3D` owns those files). Keep WP3.2's kinematic translation check near the origin so 32-bit `f32` position updates fit `2^-16` m. Build `DYNAMICS-3D`'s own three-target runner and `scripts/dynamics3d_conformance.py` after `examples/deformables-run` and `scripts/sim3d_conformance.py`, taking `chrome` and `simulator` inside the script around execution alone and timing only the warmed step loop for cost rows.

## WP4 Bodies slide, roll, bounce and rest on boxes, slopes and terrain, and a sensor says who came and went

Brief label H5. Add the four-point local-frame contact manifold with deterministic `u32` feature identities to `crates/thrum-sim3d` additively under [ruling 2](../ARCHITECTURE.md#seam-rulings-for-track-15), leaving `examples/sim3d-run` and `scripts/sim3d_conformance.py` untouched, and extend `scripts/dynamics3d_conformance.py` with the `manifold` vectors and `wp4` trace and cost cases. `crates/thrum-sim2d/src/bodies/` shows feature-matched soft-step warm starts, sub-step point alternation and `Begin`, `Pressed` and `End` reporting with `point`, `normal`, `speed` and `impulse`, while `FixedLevel::visit_primitives` in `crates/thrum-sim3d/src/fixed.rs` visits fixed boxes, mesh triangles and heightfield cells. Keep solver warm starts per part and level primitive in `Contacts`, while aggregating contact and sensor events per interacting partner — `(body_a, Body(body_b))` (`body_a < body_b`) or `(body_a, LevelPiece(piece))` for one `FixedLevel` piece (which WP6 maps to `b = None` in `Contact3d`, matching 2D). Keep sleeping islands for WP5 so WP4's ten-second rest is proved on awake bodies.

## WP5 A stack of crates settles, sleeps, wakes on an impact and replays the same from a save taken in contact

Brief label H6. After `DYNAMICS-3D` WP4.

## WP6 Drop a crate onto a stack in the SDK workshop, push it off-centre, vary floor friction, inspect the bodies and replay the first fall headlessly, on Mac and in Chrome

Brief label H11. After `DYNAMICS-3D` WP5, `DYNAMICS-3D` WP2.

## WP7 A thin panel stops a fast ball and a turning blade, and the workshop replays a fast shot at the stack from a save

Brief label H7. After `DYNAMICS-3D` WP6.

## WP8 Doors, hanging loads and motors turn on joints, a link breaks once and the workshop exposes live hinge limits to rules and inspection

Brief label H8. After `DYNAMICS-3D` WP6.

## WP9 A character grabs a crate, carries it through a doorway and lets go with its momentum

Brief label H2. After `SIM-3D` WP8, `DYNAMICS-3D` WP6.

## WP10 A car sits on its springs and settles after a bump

Brief label H16. After `SIM-3D` WP7, `DYNAMICS-3D` WP4.

## WP11 A car accelerates, brakes, slides and recovers by the grip under each wheel

Brief label H17. After `DYNAMICS-3D` WP10, `DYNAMICS-3D` WP7.

## WP12 Strikes at opposite ends of a wall open different holes and cutting the last support brings down the pieces above

Brief label H24. After `CONTENT-LOOP` WP25, `DYNAMICS-3D` WP7, `DYNAMICS-3D` WP8.
