# 3D collision and kinematic movement

Making your own game? Start with [Make a game with Thrum](sdk/README.md).

Use `thrum-sim3d` with `thrum_core::profile::Number` in a registered rule. Keep character
poses in the world. Build a `ColliderIndex` for each layer from the poses the rule will
query. Assemble a `FixedLevel` for the solid pieces present at that tick. When a gate
changes, assemble a new level from the current piece handles and share the unchanged
pieces. Restore the corresponding level recipe and rebuild the indexes when replaying
a tick.

## Shapes and precision

- A sphere takes a centre and radius. A capsule takes the two ends of its inner
  segment and a radius. The capsule's first endpoint is its movement anchor.
- A cuboid takes a centre and three half-edge vectors. Each vector supplies a
  direction and a half-length. For example, `[(3, 0, 4), (0, 2, 0), (-8, 0, 6)]`
  gives a turned box with half-lengths 5, 2 and 10. Nonzero half-edges must be
  perpendicular. A zero edge collapses a dimension.
- A triangle takes three corners. Mesh and heightfield triangles are two-sided
  surfaces, and a triangle cannot be swept as a mover.

The query domain is the closed cube from −32,768 to +32,768 on each axis
(`DOMAIN_BOUND`). A shape's entire extent, a ray's start and end, and both
shapes along a two-motion sweep must fit. Invalid inputs return named errors.
These include non-finite numbers, out-of-domain coordinates or motion endpoints,
negative radii, skewed cuboids and oversized half-gap motions.

The contact tolerance **T** is **1/64 unit** (`CONTACT_TOLERANCE_DENOMINATOR`).
Two shapes touch for gameplay within T of separation or penetration.
`overlap` returns true when the computed gap is zero. Near tangency that gap
can be positive even when the two shapes count as touching.

Allow either incidence answer within T of a closed edge, corner or face boundary.
A slope whose cosine is within 2⁻¹² of the limit can fall in either class.
A step top or pre-snap gap within the 1/32-unit skin of its setting may be accepted
or refused. Keep authored triggers and acceptance checks clear of those bands.
An answer given by the profile is deterministic for identical input.

## Pair tests

| Call | Result |
| --- | --- |
| `distance(a, b)` | Nonnegative gap in world units |
| `overlap(a, b)` | Whether the measured gap is zero |
| `depth(a, b)` | Penetration and a unit normal pointing along a shallowest way out |
| `ray(start, motion, shape)` | First hit along a finite segment, with fraction, point, outward normal and initial depth where applicable |
| `sweep(a, motion, b, gap)` | First hit of a translated shape against a stationary shape |
| `sweep_two(a, motion, b, other_motion, gap)` | First hit with both shapes translated over the same interval |

Use `SweepGap::Tolerance` for a gameplay sweep. `SweepGap::HalfTolerance`
uses 1/128 unit. With this gap, the length of each motion must be at most 4,096
units (`MAX_HALF_GAP_MOTION`). In `sweep_two`, the length of their difference
must also be at most 4,096 units. Exceeding any of these limits returns
`QueryError::HalfGapMotionTooLong`. A sweep can meet its target in three ways.

| First contact | Fraction | Depth |
| --- | --- | --- |
| Starts inside, deeper than T | 0 | Measured initial penetration |
| Starts within the requested gap or overlaps by at most T | 0 | 0 |
| Meets the target along the motion | First reported approach within the requested gap | 0 |

A sweep reports starting contacts even when moving away or holding still. For
later hits, use `start + motion * hit.fraction` to reconstruct the mover's
anchor. The hit point is a witness on the struck shape. A finite ray can report a
forward entry up to T farther along the ray than the supplied endpoint, clamped
to fraction one.

## Collider indexes and fixed collision

Call `ColliderIndex::build` with spheres, capsules or cuboids in strictly
ascending logical slot order. A repeated or descending slot returns
`BuildError::SlotOrder`. Reuse the index storage and the output vectors. Each
query can omit one slot, typically the mover's. Query positions in this index
stay at the poses supplied to `build`.

| Query | Order and selection |
| --- | --- |
| `overlap` | All overlaps by squared centre distance, then slot |
| `nearest` | Up to *k* centres in the inclusive radius, by squared centre distance, then slot |
| `ray` | All hits or the first, by fraction, then slot |
| `sweep` | `All`, `First` or `FirstAlongPath` (starting contacts followed by the first later hit), by fraction, then slot |

Successful queries replace the caller's output and return `QueryCounts` with
`boxes_examined` for broad-phase work and `pair_tests` for candidate work.
In `nearest`, candidate work means centre-distance tests.

Use `PieceBuilder::solid_box`, `mesh` or `heightfield` to build immutable
pieces. `MeshSource::new` takes corners and indexed triangles.
`MeshPlacement` has an origin and the displacement per unit on each source
axis. Change the direction or length of those axes to turn or scale the mesh.

`Heightfield::new(width, depth, cell_size, origin, heights)` takes row-major
samples with x varying fastest. Each cell has two triangles on the diagonal from
`(i, j)` to `(i + 1, j + 1)`. Use `triangles()` for the same surfaces in
the drawn mesh. Solid boxes have interiors. Meshes and heightfields have only
their triangle surfaces.

`MeshSource` and `Heightfield` encode and decode versioned, fixed-width
little-endian source bytes. Decoding validates lengths, indices and source
geometry. A loaded level rebuilds its acceleration structures from the source.
Call `FixedLevel::assemble` with a recipe of piece handles in the order used
to break ties. Select fixed layers 0 through 63 with a `u64` mask. Fixed overlap,
ray and sweep use the same query order as the index, with piece order then source
triangle ID breaking ties. `ground_height(x, z, mask)` returns the first height
on a downward ray from the top of the domain, or `None` if it misses.

## Move a character and cast a ray

Call `move_shape` once per tick. Supply that tick's desired displacement and
the velocity to clip against contact planes. `MoveScene` takes a fixed level
and layer mask, plus an ordered slice of `MoveIndex` values with optional slot
exclusions. Use unit `up`, a slope-limit cosine in [0, 1], and nonnegative
step and snap distances. Defaults are +Y, 3/4, zero step and zero snap.

Here a sphere begins over a solid floor. Store the returned end and velocity
in the character's components, and use the ray hit for a ground probe.

```rust
use thrum_core::profile::Number as N;
use thrum_sim3d::{
    FixedLevel, MoveScene, MoveSettings, PieceBuilder, RayMode, Shape, Vector3,
    move_shape,
};

fn v(x: i32, y: i32, z: i32) -> Vector3 {
    Vector3::new(N::from_i32(x), N::from_i32(y), N::from_i32(z))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let floor = PieceBuilder::default().solid_box(
        0, v(0, -1, 0), [v(12, 0, 0), v(0, 1, 0), v(0, 0, 12)],
    )?;
    let level = FixedLevel::assemble(&[floor]);
    let half = N::ONE / N::from_i32(2);
    let start = v(0, 1, 0);
    let shape = Shape::Sphere { center: start, radius: N::ONE };
    let motion = v(2, 0, 0) - Vector3::AXES[1] * half;
    let moved = move_shape(
        shape, motion, motion,
        MoveScene { fixed: Some((&level, 1)), indexes: &[] },
        MoveSettings { step_height: half, snap_distance: half, ..MoveSettings::default() },
    )?;
    let mut hits = Vec::new();
    level.ray(moved.end, v(0, -3, 0), 1, RayMode::First, &mut hits)?;
    assert!(moved.resting.floor.is_some());
    assert_eq!(hits[0].hit.point.y, N::ZERO);
    Ok(())
}
```

`end` is the new anchor. Translate the original shape by `end - start`.
`blocked` reports curtailed motion and `velocity` has the inward components
clipped. `resting` reports the closest floor, wall and ceiling within the
**1/32-unit** skin (`MOVE_SKIN_DENOMINATOR`). A gameplay check that a shape
stands on a surface can also bound its penetration to T. The move stops within
a 1/128-unit gap on approach and rides a contacted surface at about 3/256 unit.

`contacts()` gives up to 16 contacts (`MAX_MOVE_CONTACTS`). Each includes the
surface and its identity, normal and witness point, plus depth, mover position,
fraction of the tick and motion left before clipping. `legs()` gives up to 12
accepted legs (`MAX_MOVE_LEGS`), ordered and joined from time zero to one. Each
leg supplies its endpoints and times. A slide uses the tick share left after
the contact. The rise and descent of an accepted step and the downward leg of a
snap share time with adjoining travel in proportion to distance. A leg with
length takes time. An early stop can leave a stationary final leg.

Climbing needs floor support and room above the step. Snapping needs a grounded
start and no upward request or velocity. Allow at least 3/128 unit of extra
width to ride between opposite faces. A tighter gap can catch a mover at a seam.
A step height is measured from the floor under the foot, and a rim above it is
a wall to rounded and flat feet alike. With step climbing disabled a rounded
foot still rolls over a lip within T. A floor that has risen into the foot, by
no more than a step, lifts the mover onto it, and nothing else pushes a mover
out of what it begins inside. The maximum motion is **4,096 units**
(`MAX_MOVE_MOTION`). Games supply teleports, turning and platform carrying.
This API handles translation and queries, with no rigid-body solver.

## Reproduce the reference

Run these commands from the repository root. Follow the [toolchain and target
setup](../CONTRIBUTING.md). Chrome needs Node, Chrome and the matching `wasm-bindgen`.
The simulator needs the configured Xcode simulator runtime and iPhone 18 Pro.
The command takes device locks around each invocation.

```sh
python3 scripts/sim3d_conformance.py vectors --require-family move --target mac-metal
python3 scripts/sim3d_conformance.py walk --target mac-metal
python3 scripts/sim3d_conformance.py vectors --require-family move --target chrome-webgpu
python3 scripts/sim3d_conformance.py walk --target chrome-webgpu
python3 scripts/sim3d_conformance.py vectors --require-family move --target ios-sim
python3 scripts/sim3d_conformance.py walk --target ios-sim
```

Mac compares development and release. It also checks the straight and
forced-parallel walks and rejects a deliberately changed digest. Chrome runs
release Wasm. The iPhone simulator runs a release executable for function.
The walk reports a digest per corrected tick and the witnessed behaviours.
A vector mismatch names the row and word, and a walk mismatch names the tick.
