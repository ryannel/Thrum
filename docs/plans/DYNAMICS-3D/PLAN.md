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
- Assumption: WP3 to WP12 get their items from a planner after WP1 and WP2, because both are trials whose results the items rest on.

## WP1 A crate is dropped, struck off-centre and hit by another under each solver that could carry 3D bodies, and one is chosen from what was measured

Brief label H3. `SIM-2D`'s step in `crates/thrum-sim2d` shows a soft-step kernel in the profile's numbers, with contacts in the world's digest and undo journal, and `examples/bodies-2d` with `scripts/sim2d_conformance.py` show a rule package stepped on the three targets. The kernel needs only the free crate and the sphere pair of WP1.1. Use the zero-bounce contact for the restore comparison in [the trial](DESIGN.md#2-which-solver-decided-by-a-trial-wp1). Each crate candidate is a dependency of the trial alone, behind a feature or in the trial's own folder, and is not registered for the workspace until the decision takes it. Write the decision in the log once one candidate passes all five gates.

## WP2 Two small programs try the proposed 3D body calls

Brief label H10. `SIM-2D` WP10's trial is the pattern: its two programs and sketch are in that module's evidence folder, and [its result](../GAME-SDK/DESIGN.md#rigid-bodies-in-2d) shows what a trial settles. The pendulum's joint is a signature in the sketch, since joints are WP8's. No file under `crates/` changes.

## WP3 Static, kinematic and dynamic bodies fall, turn and answer forces, torques and impulses by their mass

Brief label H4. After `DYNAMICS-3D` WP1, `SIM-3D` WP3.

## WP4 Bodies slide, roll, bounce and rest on boxes, slopes and terrain, and a sensor says who came and went

Brief label H5. After `DYNAMICS-3D` WP3.

## WP5 A stack of crates settles, sleeps, wakes on an impact and replays the same from a save taken in contact

Brief label H6. After `DYNAMICS-3D` WP4.

## WP6 Drop a crate onto a stack in the SDK workshop, push it off-centre, vary floor friction, inspect the bodies and replay the first fall headlessly, on Mac and in Chrome

Brief label H11. After `DYNAMICS-3D` WP5, `DYNAMICS-3D` WP2.

## WP7 A thin panel stops a fast ball and a turning blade, and the workshop replays a fast shot at the stack from a save

Brief label H7. After `DYNAMICS-3D` WP4.

## WP8 Doors, hanging loads and motors turn on joints, a link breaks once and the workshop exposes live hinge limits to rules and inspection

Brief label H8. After `DYNAMICS-3D` WP4.

## WP9 A character grabs a crate, carries it through a doorway and lets go with its momentum

Brief label H2. After `SIM-3D` WP8, `DYNAMICS-3D` WP6.

## WP10 A car sits on its springs and settles after a bump

Brief label H16. After `SIM-3D` WP7, `DYNAMICS-3D` WP4.

## WP11 A car accelerates, brakes, slides and recovers by the grip under each wheel

Brief label H17. After `DYNAMICS-3D` WP10, `DYNAMICS-3D` WP7.

## WP12 Strikes at opposite ends of a wall open different holes and cutting the last support brings down the pieces above

Brief label H24. After `CONTENT-LOOP` WP25, `DYNAMICS-3D` WP7, `DYNAMICS-3D` WP8.
