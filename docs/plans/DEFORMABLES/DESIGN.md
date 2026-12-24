# Deformables: ropes, cloth and soft blocks that agree on every device

`thrum-deformables` steps things made of particles held together: a strand that hangs, a patch that drapes, a block that
squashes and springs back. It is a small, proved kernel that nothing in a game uses yet. It has no SDK calls and draws
nothing. [The design for cloth](../next/cloth.md) puts another kernel in its place, made for cloaks on people.

General terms are in [the glossary](../GLOSSARY.md). It computes in
[the rules profile](../SIM-2D/DESIGN.md#the-rules-profile) and collides with
[SIM-3D's fixed level](../SIM-3D/DESIGN.md). Paths below are inside `crates/thrum-deformables/src/`.

## The shape

`DeformableWorld` (`world.rs`) holds every particle and constraint, in the order of their ids. A particle has a place,
velocity, mass and radius. A constraint is a pin, a distance, a limit on the bend along a strand or across a fold of
cloth, or the volume of a tetrahedron. A bend inside its limit meets no resistance. The game's world owns this value,
and it encodes, digests and restores like any other state.

`DeformableWorld::step` runs one tick over an optional `FixedLevel`. Each of 8 sub-steps:

1. moves each free particle by gravity and its damped velocity;
2. solves every constraint once, in id order;
3. sweeps each particle from its old place to its new one and slides it along what it meets;
4. sets each velocity to the distance moved over the time taken.

`StepMetrics` reports the worst stretch, bend, volume change and overlap, for tests and tuning.

## Decisions that bind

- **Constraints are solved on positions, with a stiffness that does not depend on the step** (XPBD). Springs as forces
  lost because their stiffness changes with the tick, and they blow up when stiff. Vertex block descent, a newer method
  made for the GPU, lost because no shipped game had shown it under rewinds. It is the first to weigh if cost becomes
  the problem.
- **Many sub-steps, one pass each.** It holds stiff rope better than one step with many passes. The default of 8 came
  from comparing the error of 1, 2, 4, 8 and 16 on the three test shapes. The count changes results, so it is part of
  the rule set.
- **Order is by id, everywhere.** A solve in another order gives another answer.
- **A pin with no give holds its particle still.** Nothing else may move it, so collision skips it.
- **A tick of zero length changes nothing**, down to the digest.

## Tried and failed

- **Pushing particles out of the ground where they end up.** Terrain and meshes are thin skins, and a fast particle
  landed on the far side. Particles are swept instead, with a small push for overlap that is left.
- **Treating every touch in a sweep as a hit.** A particle resting on the ground, or leaving it, then stuck there. Only
  motion into the surface counts.

## Known limits

- **No contact with rigid bodies, characters or itself.** It meets the fixed level only, as spheres at the particles, so
  a thin post can pass between two particles of cloth.
- **A pin cannot be moved or let go,** and nothing can be cut or removed once added. A flag on a moving pole needs that
  first.
- **No wind and no force from a rule.**
- **A refused step can leave the world half moved.** `DeformableWorld::step` works in place, and a particle that leaves
  the collision domain is refused partway through. Step a copy, as `runtime.rs` does with a tick's candidate.
- `fixtures.rs` and `DeformableGame` in `runtime.rs` are the test scenes and their harness. They are not an example of
  how a game should hold a `DeformableWorld`.

`scripts/deformables_conformance.py` compares digests of the strand, patch and block, tick by tick, on the Mac, in
Chrome and on the iPhone simulator. `tests/fixtures.rs` holds the behaviour tests.
