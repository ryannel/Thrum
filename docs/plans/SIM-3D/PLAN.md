# SIM-3D plan

A 3D game's characters and shots find what is near them, what a ray meets and where they are stopped, the same
on every device, and a character walks over hills, steps and solid models.
[Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-7-the-game-sdk)

Read [Mechanisms](DESIGN.md#mechanisms) and [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff)
before any work package. [The planning probe](../../../.orchestrate/evidence/SIM-3D/planning-probe.md) says what
was measured before the design was written; its code is a stand-in, so build from the design.

## Open for the user

- Assumption: shapes are spheres, capsules and cuboids, and a level's fixed collision is models' triangles, terrain heights and boxes, as the game SDK's design names them. A cuboid can be turned and scaled. Nothing in this module has mass: a body that falls, spins and is pushed is [`DYNAMICS-3D`'s](../DYNAMICS-3D/DESIGN.md), from the owner's decision of 20 December 2026, and it reads these shapes and queries.
- Assumption: a model's triangles and a terrain stop a shape from both sides and have no inside. A box is solid through.
- Assumption: the sizes proved are 10,000 colliders with up to 2,000 of them asking each tick, V1's representative scene, and worlds within 32,768 units of the origin, which holds the showcase's 36 km terrain. A question asked farther out is refused, because a contact there would be coarser than the game is told it is.
- Assumption: the first release leaves exact real-number classification of arbitrary tangencies outside scope. WP1 judges boundary accuracy on its [named cases](DESIGN.md#wp1-boundary-cases). The same inputs still give identical answer bits on every target.
- Assumption: a character's move covers at most 4,096 units in one tick. Farther than that is a teleport, which the game writes.
- Assumption: a character that climbs a step, or is set back down on the ground, covers the climb at one even speed, within the time its travel over the step took. So a trigger on the way up or down is met at a moment and at a speed, and a plain slide or stop keeps the times the game SDK's design gives.
- Assumption: a character rides about 1 cm (three quarters of the measured 1/64-unit contact tolerance) off the ground and walls it moves along, so the joins between floor pieces never stop it. In a gap less than about 2 cm wider than the character it may stop at a join.
- Assumption: within the 1/64-unit contact tolerance (about 1.5 cm) of a box's or a model's edge or corner, a ray, the ground height or a move may hit or miss, the same on every device; within about 0.02° of the slope limit a surface may count as floor or wall; and a step or a drop within 1/32 unit of the step height or the snap distance may be taken or not. Farther than that each answers as the geometry says. [Why](DESIGN.md#precision-at-boundaries).
- Assumption: the devices are the Mac, Chrome and the iPhone simulator, and devices agree for one build of one rule set, as in `SIM-2D`. The simulator proves the code runs there, never speed.

## WP1 A rule asks whether two 3D shapes touch, where a ray meets one and where a moving one is stopped, and gets the same answer on the Mac, in Chrome and on the iPhone simulator: done

[Review](../../../.orchestrate/evidence/SIM-3D/WP1-review.md)

## WP2 A rule finds what is near a point, along a ray and in a moving shape's path among 10,000 colliders, and every answer matches a brute-force search: done

[Review](../../../.orchestrate/evidence/SIM-3D/WP2-review.md)

## WP3 A level built from models' triangles, a terrain's heights and boxes answers the same questions and the height of the ground, and opening a gate builds only the gate

WP2 left the tree in `crates/thrum-sim3d/src/tree.rs` and the ordered cast modes in `src/index.rs` of
that crate. The [reviewed ray inputs](../../../crates/thrum-sim3d/tests/cases.rs) include the finite
endpoint and coplanar cases used here. The runner in `examples/sim3d-run` already compares pair and
index vectors. Extend its conformance command so that asking for the new family fails if the target
returns only the old rows. The SDK owns the cooked container and the choice of which levels to retain.

## WP4 A character walks over hills, climbs steps, is stopped by walls and steep slopes, keeps to the ground downhill, and says what it touched

Use WP1's measured contact tolerance of 1/64 unit and its half-gap cast. The [second design
review](../../../.orchestrate/evidence/SIM-3D/design-review-2.md) explains the floor seam, initial-depth
tie and timed rise that the SDK handoff depends on. WP4.1 uses the path and contact counts from the
named moves to set the public limits. WP5 owns the reference walk, simulator run and cost comparison.

## WP5 A walk through a small 3D world steps the same on the Mac, in Chrome and on the iPhone simulator, its cost is on record, and a game maker can use 3D queries from the guide

`SIM-2D`'s reference crowd is the pattern for the walk: `examples/crowd-2d` holds its rules as a registered
rule package and `examples/crowd-2d-run` runs and retains its trace, and `scripts/sim2d_conformance.py`'s
`run` and `costs` commands are what `walk` and `costs` here mirror. Call `SIM-2D`'s helpers as they are and
change none of them. The walk's rules may not read files, so its retained-digest test lives in
`examples/sim3d-run` beside the vector families, and the items name the rule package `walk-3d`. The cost
command stays as the module's tooling, as `SIM-2D`'s does, so a later tripwire run has a baseline beside it;
its record is evidence, not test data. The simulator's run of every vector family is the arm WP2.7 left to
this work package.

## WP7 A test car's wheels read the road on a small course: a bump, a split-grip strip, a banked corner and a jump

Brief label H15. [The design](DESIGN.md#a-test-cars-wheels-on-a-course-wp7). It stands ahead of WP6, which waits
for the forest, so the physics work has a start that the racer does not hold. The course and the car are
tracked test data under `tests/fixtures/sim-3d/`, which [`DYNAMICS-3D`](../DYNAMICS-3D/DESIGN.md#6-vehicles-wp10-and-wp11)
reads when it adds springs and grip. The casts are the module's existing queries: no shape, query or public
item changes, and no retained vector of another family changes. `examples/sim3d-run` gains the `wheel`
family as it gained `move`.

## WP8 A character pushes a crate, rides a moving floor and steps off

Brief label H9. Waits for `DYNAMICS-3D` WP4. A planner writes its items then and keeps it ahead of WP6.

## WP6 A mover follows a banked course and reports high-speed impacts to game rules

This racer package starts after delivery of the forest in SHOWCASE WP17.
