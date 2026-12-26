# 3D collision: what touches, what a ray meets, and how a character walks

This module lets a character walk a 3D level without falling through it, catching on it or passing through a wall. It
also answers a game's questions about 3D space: which things overlap, what a shot hits first, how high the ground is. It
moves one shape when asked and owns no bodies. [DYNAMICS-3D](../DYNAMICS-3D/DESIGN.md) builds rigid bodies over it, and
navigation and the SDK use the same shapes and level.

General terms are in [the glossary](../GLOSSARY.md). Every number here is a `Number` from
[the rules profile](../SIM-2D/DESIGN.md#the-rules-profile), so answers are the same bits on every device. Paths below
are inside `crates/thrum-sim3d/src/` unless they start with `crates/`.

## The shape

From the bottom up:

- **Shapes** (`shape.rs`): `Sphere`, `Capsule`, `Cuboid` (a centre and three half-edges, so it can be turned) and
  `Triangle`. A triangle has two sides and is only ever struck, never moved.
- **Pair tests** (`pair.rs`, `ray.rs`, `sweep.rs`): `distance`, `overlap`, `depth`, `ray`, `sweep` and `sweep_two`.
- **`ColliderIndex`** (`index.rs`, `tree.rs`): the moving things on one layer, in a tree of boxes.
- **`FixedLevel`** (`fixed.rs`, `fixed/`): the ground. It is assembled from shared, immutable `Piece`s, each a mesh, a
  heightfield or a solid box on one of 64 layers. `visit_primitives` hands its triangles, terrain cells and boxes to
  other modules.
- **`move_shape`** (`movement.rs`, `movement/`): the kinematic move.
- **Contact manifolds and compound shapes** (`manifold.rs`, `compound.rs`): up to four contact points for a pair, and
  several shapes on one body. Only the rigid-body step uses them.

### A tick

1. A rule, or the SDK for it, builds a `ColliderIndex` for each layer from the current poses. Slots must ascend, and a
   refused build leaves the old index.
2. The rule casts rays and sweeps, or asks for overlaps and the nearest few.
3. For each character it calls `move_shape` with the motion wanted this tick. The answer is where the character ends,
   the path it took, what it met, and what it now rests on.
4. The rule stores the new place and velocity. A later tick starts from those alone.

A gate that opens is a new `FixedLevel` assembled from the pieces that are left. Pieces are shared, so nothing is
rebuilt but the small tree over them.

### Who owns each kind of state

| State | Owner |
|---|---|
| A character's place and velocity | the game's world, written by the rule that called the move |
| Which level pieces stand, and in what order | the level's recipe, in the world |
| Triangles, heights and their trees | `Piece`, immutable and shared |
| Collider indexes and the assembled level | derived, never saved; a rewind rebuilds them |

The SDK's half is `crates/thrum/src/space3d/` and `level3d.rs`: `Space3d`, `Level3d` and `Move3d`. It defaults to a 45°
slope, a 0.3 m step and a 0.3 m snap. It moves a shape raised by the ride (3/256 unit, `ride` in `space3d/movement.rs`),
so an entity's foot is stored at the height of the floor, and it eases the slope, step and snap by a hair so that a
stair of exactly the height asked for is climbed. The book's page is [levels in 3D](../../sdk/levels3d.md).

## Decisions that bind

### One closest-feature test answers everything

Each shape is a small hull with a radius: a sphere is a point, a capsule a segment, a cuboid eight corners. One routine
finds the closest features of two hulls, and distance, overlap and sweeps are read from it. A closed form for each pair
of shapes would be faster and would be ten routines to get right on every edge case. `depth` is a separate test over
separating axes, not an expanding polytope, because a fixed list of axes gives the same answer in the same number of
steps and breaks ties by order in the list. Rays are closed forms.

**A `ConvexHull` has a routine of its own** (`convex/`), because a list of axes grows with the square of its edges. A
first guess by the closest points of the two solids (GJK) finds how far apart they are. Where they overlap, the axes
are the faces of both and only those pairs of edges whose cones of normals meet. The older shapes keep the first
routine and with it every kept answer. A hull has at most 32 corners, and a world keeps only a number worked out from
its corners and faces. Whoever reads the world brings the `Hulls` that it knows, because a rule package keeps nothing
between two calls.

**Parry lost** because it computes in raw `f32`, outside the profile's guard and its rules for ties.

**Subtract before you multiply.** Every test first takes one nearby point, the mover's own, from every coordinate
(`Hull::new`). A shape 30,000 units out is then tested as finely as it is stored. A product of world coordinates loses
that.

### The cheap test runs first and may only say "apart"

Most of the ground near a character is not touching it. `apart.rs` guesses a separating direction and proves the pair
out of reach in a few operations, and the exact test runs only on what is left. With the box tree and the move's cached
surroundings, this made collision about a tenth of its cost with the same retained answers. Keep the margin far wider
than rounding: debug builds check every "apart" against the exact test, so they are slow. A pair with anything over 512
units in it skips the cheap test.

### Sweeps never report a place that overlaps

A sweep steps forward by the distance that is certainly free, so it cannot skip a thin wall. It stops within the
**contact tolerance T = 1/64 unit** of the target, or half that for the move. T is as small as the numbers allow: at the
edge of the domain neighbouring positions are 2 mm apart, and a smaller tolerance could not be told from rounding.

### Order never comes from the tree

Answers are ordered by distance or fraction along the path, then by slot. Fixed ground comes before indexed things, in
piece order and then triangle order. The tree is rebuilt from the current poses each time, never adjusted, so a rewound
world and a straight one agree even if their trees differ in shape. A hashed grid like the 2D one lost: rays are long
and bodies differ in size by a hundred times.

**A faster search may skip only what cannot change the answer.** Test each candidate with the whole motion, never one
cut short at the nearest hit so far, or its answer depends on what else was found. Something that ties with the best hit
must still be tested, because the lower slot wins. `tests/oracle.rs` compares every query with a brute-force search.

### How the move walks

`move_shape` sweeps, stops at the first thing met, slides along it with the motion that is left, and repeats for at most
four rounds. A surface met where the character already stands spends no round, or a corner of the ground where six
triangles meet would use up the walk before it began; of several floors there, the one that lifts the motion most is
taken. A step is climbed and the floor is found again below. Moving first and pushing out afterwards is simpler and goes
through thin walls.

- **It rides just off the surface.** It stops within T/2, then rides at 3T/4, while anything within T counts as
  touching. The gap is why the next triangle in a floor never catches a foot.
- **A held character does not press into the floor.** One that starts on a floor, has snapping on and is not rising
  spends its motion along the ground, and the snap holds it down. Without this, gravity ate part of each step.
- **A slope steeper than the limit is a wall** to a character on the ground, and is treated as upright, so running at it
  cannot lift anyone.
- **A step must gain ground.** The move rises as far as there is headroom, crosses, and comes down. It is kept only if
  it lands on something that supports it and got further than the plain slide.
- **The step height is measured from the floor the step begins on.** The rim of anything higher is a wall, to a rounded
  foot too. Measured from the raised foot instead, a capsule climbed rims a radius higher than its step, a little each
  tick.
- **A rounded foot can stand on a stair's rim.** Within the step height, the edge of a walkable face counts as floor
  however steep the contact. Before that, capsules stalled at the edge or were thrown off it.
- **Starting inside something never traps you.** Only motion that goes deeper is blocked, and a second depth test a
  little way along decides that. The normal alone cannot: it is one way out of several. A shallow overlap is set out
  like a gap.
- **A floor that has risen into the foot lifts the character onto it**, by no more than a step. Nothing else pushes a
  character out of what it begins inside. Without this a rider lost its fall into the deck each tick and sank through
  it. A collider in the way gives way up to a step, since its own move lifts it in turn: two riders in each other's way
  would else hold each other down. The level does not give way. The 2D move does the same. It has no step, so it
  lifts by up to half the character's height a tick, and a collider overhead gives way however deep the character is in it.
- **`MoveResult::slide` gives the velocity to keep.** It removes what the contacts stopped and never adds a rise.
- **Every leg with length takes time.** A path has up to 12 legs and joins from 0 to 1 across the tick, so another
  mover's shot can be swept against it.

### Surfaces, not solids

A mesh and a heightfield are two-sided skins. Something wholly under the terrain is not inside it. Use a solid box where
being inside must count. A heightfield's cell is always split on the same diagonal, and `Heightfield::triangles` gives
that same split, so what is drawn is what is walked on.

## Numbers that must hold

| Rule | Value | Where |
|---|---|---|
| Every shape and every ray or sweep, end included, stays within ± | 32,768 units | `DOMAIN_BOUND`, `shape.rs` |
| Contact tolerance T | 1/64 unit | `sweep.rs` |
| Skin: what counts as resting on something | 1/32 unit | `movement.rs` |
| Longest motion in one move | 4,096 units | `MAX_MOVE_MOTION` |
| Contacts and legs a move reports | 16 and 12 | `movement.rs` |
| Layers in a level | 64 | `fixed.rs` |

- A bad shape, a motion out of the domain or a slot out of order is a named error before any work. Nothing is clamped.
- A cuboid's half-edges must be perpendicular. A zero edge flattens it, which is allowed.
- **Near a boundary either answer is right.** Within T of an edge, within 1/4,096 of the slope limit's cosine, and
  within the skin of the step height or snap distance, a test may fall either way. It falls the same way on every
  device. Keep a game's thresholds, and test scenes, clear of these bands.
- Leave at least 3/128 unit of spare width between two walls a character walks between.
- Up is a setting of the move, not of the module. A game may pass any unit direction.

`MeshSource` and `Heightfield` have versioned byte forms that check themselves when decoded. A loaded level rebuilds its
trees from them.

## Tried and failed

- **Chasing the last bit at a boundary.** Long rounds of review were spent on rays that graze a sphere or end on an
  edge. Each fix moved the edge of the problem. The bands above are the answer. Fix an answer outside a band; leave one
  inside it.
- **A smaller contact tolerance.** 1/128 looked right until sweeps ran at the far corners of the domain, where it could
  not be met.
- **Treating motion along a surface as motion into it.** A probe along a slope read as deeper by rounding, and a walker
  whose foot dipped a few micrometres into the ground stood still for good.
- **Judging a stair by the normal of its edge.** See the rim rule above.

## Known limits

- **Translation only.** A move does not turn its shape, and there is no sweep of a turning one.
- **One mover at a time.** Two characters that move in the same tick each see the other where the index has it. Movers
  do not push each other or share out motion.
- **No carrying.** Riding a lift or a train is the rule's job, and its deck moves first. A deck that slides leaves a
  rider that moved before it behind.
- **No holes in a heightfield and no one-way surfaces.** Use a mesh for a cave mouth.
- **Long diagonal rays among many colliders are slow.** `ColliderIndex::ray` asks for everything in the box around the ray,
  where `FixedLevel::ray` asks for what lies along it. Neither stops at the first hit.
- **`QueryCounts` undercounts terrain.** A heightfield adds nothing to `boxes_examined`, and `pair_tests` counts only
  the triangles that also passed the check on height, so cells visited for nothing show nowhere.

## Where it is proved

`scripts/sim3d_conformance.py` runs retained answers for pairs, indexes, levels and moves, and a long reference walk, on
the Mac, in Chrome and on the iPhone simulator. The answers are in `examples/sim3d-run/tests/fixtures/`.
`examples/course-3d` walks a crowd through a yard of corners, low ceilings, stairs, slopes and a moving gate using only
the SDK. If a change moves a retained answer, say which kind of answer moved and why before retaining the new one.
