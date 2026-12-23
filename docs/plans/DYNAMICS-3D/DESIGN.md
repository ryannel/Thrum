# DYNAMICS-3D: rigid bodies in 3D that step the same on every device

20 December 2026. [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) ·
[the brief](../../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md#first-class-3d-physics), whose labels H2 to H30
the work packages carry. C01, C02, C03, C09, C10 and C13 in [CONTRACTS](../../design/CONTRACTS.md),
[the play systems design](../../design/modules/PLAY-SYSTEMS.md#p3-physical-representation-queries-and-environmental-exchange)
and [the performance policy](../../design/AI-PERFORMANCE.md#performance-investment-from-the-first-design)
bind it.

## The request

The owner, in chat on 20 December 2026, correcting a proposal to defer it: "3D rigid-body dynamics - no let's
get this in. we need to build for 3d as a first class citizen and do it now. Same for rag dolls and all the
rest." [Decision 11](../VISION.md#decisions) of the vision and scope document: "Start 3D physics now. Build
it alongside 2D. Keep existing queries and kinematic movement available. Make dynamic bodies, contacts,
joints and the systems they drive part of the public SDK, with the same authoritative simulation in headless
tests, play and replay. The 2D body packages, forest acceptance, guided racer and a finished human character
are independent of this start. This changes the physics scope in decisions 38 and 44. Preserve the existing
rules for cross-device agreement, authority and performance."

## Purpose and scope

A 3D game gives a thing a body. The engine moves it: it falls, meets other bodies and the level, bounces,
slides, rolls, stacks, rests and sleeps, hangs from joints, rides on springs and breaks apart, and a rule
reads how hard two things met. Every device that steps the same rules from the same inputs gets the same
world, tick for tick, in a headless test, in play, after a rewind and in a peer that joined late.

**Consumers.** The game SDK, which gives a game the names ([the trial](#through-the-sdk-wp2-wp6-and-wp9)
settles them). `ANIMATION`, whose ragdoll drives bodies from a pose and reads them back
([H13](../ANIMATION/DESIGN.md#11-the-ragdoll-rig-and-the-fall-wp12-and-wp16)). `DEFORMABLES`, whose ropes
and cloth pull on bodies. `SIM-3D`, whose kinematic character meets bodies (its WP8). `PLAYTEST`, `SESSION`,
`CONTENT-LOOP`, `WATERS` and `BENCHMARKS` for the shared proofs H26 to H30.

**What exists.** [`SIM-3D`](../SIM-3D/DESIGN.md) answers what touches, what a ray meets and where a moving
shape is stopped, in the rules profile's numbers, equal on the three targets, and moves a kinematic
character. [`SIM-2D`](../SIM-2D/DESIGN.md#rigid-bodies-in-2d-wp10-to-wp13) steps rigid bodies in 2D with a
soft-constraint solver, contacts as world state, sleeping islands and contact events. Nothing in 3D has
mass.

**Commissioned.** A new crate, `thrum-dynamics3d`, registered as a rule package. It depends on `thrum-core`
and `thrum-sim3d`. The proving ground gains a workshop, `examples/workshop-3d`, and a runner beside it.

**Not built**, each a limit on what a builder may add:

- **No second set of shapes, index or pair tests.** A body's shape is one or more of `SIM-3D`'s shapes, and
  a body is found by a ray, a kinematic move and the step through the same collider index at a named tick.
  [Ruling 2 of track 15](../ARCHITECTURE.md#seam-rulings-for-track-15) allows two additions to
  `thrum-sim3d` here, contact manifolds with feature identities and shapes of several parts.
- **No body state outside the game's world.** A body, a pair's contacts, a joint and what sleeps are world
  state, so the digest, the undo journal, a recording and a late joiner's image cover them with no further
  code.
- **No rule of damage, control or response.** A rule reads a contact and decides. The engine has no health,
  no handling model and no break threshold of its own: a joint's and a bond's thresholds are values the game
  gives.
- **No step for a camera, a render frame or an inspection.** A body advances once a tick. Drawing between
  ticks interpolates.
- **No deforming shape.** Ropes, cloth and soft bodies are [`DEFORMABLES`'](../DEFORMABLES/DESIGN.md).
- **No rendering detail that a rule reads.** Cosmetic debris and dust are `PARTICLES`' and a game's.

## What a consumer must be able to do

| Need | Range it must hold over | Plausible wrong substitute, and what rejects it |
|---|---|---|
| **N1 One result on every device** | Every body, contact, joint and event below, on `mac-metal`, `chrome-webgpu` and `ios-sim`, development and release builds, straight, after a rewind and from a baseline taken in contact | Equality between the Mac and the simulator only, which share a processor. Rejected by the Wasm run, and by a run with one retained value changed |
| **N2 Bodies that answer forces** | Static, kinematic and dynamic; a mass from a density or given; a centre of mass off the shape's centre; a body of several shapes turned any way; force, torque and impulse at the centre and at a point | A body that turns about its shape's centre whatever its mass. Rejected by an off-centre impulse against `ω = I⁻¹(r × J)` |
| **N3 Contacts that settle** | Boxes, spheres, capsules, slopes and terrain; friction and bounce from 0 to 1; a stack of ten and a pile of hundreds; ten seconds at rest | A stack that stands by being put to sleep early. Rejected by drift, penetration and energy measured while awake |
| **N4 Nothing fast passes through** | A ball and a turning blade against a panel thinner than a tick's travel; two moving bodies that cross | Sub-stepping the whole world until the case passes. Rejected by bounded work on repeated impacts |
| **N5 Joints** | Fixed, ball, hinge, slider and swing-and-twist, with limits, drives and a break threshold | A joint that holds by teleporting its child. Rejected by momentum through the joint and one break event after a restore |
| **N6 The rest of the scope** | A kinematic character among bodies, a carried crate, a sprung vehicle that loses traction, a structure that breaks | Each has its own work package and its own failure case |
| **N7 Know what it costs** | Empty, sleeping, an active pile and dense joints, at rising loads, on the Mac and in Chrome | A figure for a sparse world. Each row names pairs, constraints and iterations beside its time |

## Mechanisms

### 1. Numbers and identity

Every operation on a body's state is one [the rules profile](../SIM-2D/DESIGN.md#1-the-profile-number-f32-held-to-exactly-rounded-operations)
allows: add, subtract, multiply, divide and square root, each rounded once. A body's turn is a unit
quaternion, normalised on construction, advanced by multiplication and renormalised with a square
root, so the step calls no sine or cosine, as `SIM-2D`'s unit pair does; `BodyStep` and state
decoding refuse a non-unit turn written onto raw fields. Bodies, shapes, joints, contacts and
fragments have stable identities that do not depend on the order they were added in, and every loop
that could change a result walks them in identity order.

### 2. Which solver, decided by a trial (WP1)

The owner's brief asks for the choice to be made from a running trial, so this design fixes the gates and
WP1 measures against them. Three candidates:

| Candidate | What it is | Known before the trial |
|---|---|---|
| **A kernel in the profile** | The soft-constraint solver with sub-steps that Box2D 3 publishes ("soft step"; Rapier and Avian use the same family), written over `SIM-3D`'s shapes in the profile's numbers, as [`SIM-2D`'s is](../SIM-2D/DESIGN.md#how-bodies-work) | The 2D kernel stands a ten-box stack at four sub-steps and holds the digest on three targets. Nothing in 3D is written |
| **Rapier** (`rapier3d`, Apache-2.0) | A Rust solver with an `enhanced-determinism` mode | `SIM-2D` did not take `rapier2d`: its bodies and contacts live in its own sets, outside the undo journal and digest, its arithmetic is outside the profile's check, and it brings a second index and second shapes |
| **Jolt** (MIT, C++) | The solver of Horizon Forbidden West, with a cross-platform deterministic build | Needs a C++ toolchain for every target, the browser included. [`SIM-3D`](../SIM-3D/DESIGN.md#2-shapes-and-the-pair-tests) read it as a source for its pair tests |

**The gates.** A candidate is taken only if it passes every one:

- **G1** Per-tick body and contact state is bit-equal on `mac-metal`, `chrome-webgpu` and `ios-sim` for
  one build of the candidate.
- **G2** A snapshot taken while bodies touch, restored into a fresh process, matches the uninterrupted
  run before the next step and at every later tick, warm-start impulses included.
- **G3** It builds for native, `wasm32-unknown-unknown` and the iPhone simulator from `./dev`, and an SDK
  game needs no toolchain the SDK does not already ask for.
- **G4** Its licence is permissive (MIT, Apache-2.0, BSD or zlib), under the settings' licence rule.
- **G5** Everything the next tick depends on lives in the game's world, or is rebuilt from it by a function
  of the world alone, so a rewind copies only what changed.

**What the trial compares.** Keep a digest per candidate and tick for each of WP1.1's three cases over
600 ticks. Read live body values and the contact state used by the next step in stable identity order,
including pair and feature matches and cached impulses. In the zero-bounce collision save at the touching
tick after the solve, while the impulse is still present if the solver carries it forward. Compare the
restored solver directly with the uninterrupted solver, including any reconstruction, before either steps
again. Comparing the save bytes or waiting for the bodies to separate would miss a lost impulse. If no
contact state persists, show under G5 how the next solve starts from world values alone.

**Decision.** For each candidate record each gate's pass or failure and its evidence. Mark a result
unavailable only where a demonstrated failure prevents it. For example, a Wasm build error fails G3 and
prevents the Chrome run, its timings and a three-target pass for G1. Keep the native results and licence
evidence. A mismatch is a failure even if another run is unavailable.

Only a candidate passing G1–G5 can win, including the kernel. Compare those that pass by measured step
cost and the code to maintain. Record why each eligible alternative lost. Timings carry no pass mark.
If none qualifies, correct the portable kernel and rerun it before choosing. WP1 writes the evidence and
choice in the log. A planner then writes WP3 to WP5's items against that path. Game calls stay independent
of the choice.

**Outcome (21 December 2026).** WP1 selected the portable rules-profile kernel in `thrum-dynamics3d`,
the sole candidate passing G1–G5 across `mac-metal`, `chrome-webgpu` and `ios-sim` ([the log](LOG.md)).
WP3 onward build on that kernel.

### 3. Bodies, the step and contacts (WP3 to WP5)

Built in the `thrum-dynamics3d` rules-profile kernel selected by WP1, with additive shapes-of-parts and
contact-manifold support in `thrum-sim3d` under [ruling 2 of track 15](../ARCHITECTURE.md#seam-rulings-for-track-15):

- **A body** is static, kinematic or dynamic, with one shape (`Sphere`, `Capsule` or `Cuboid`) or a
  [compound shape](../GLOSSARY.md#compound-shape) of several parts, each carrying a stable `u32`
  part identity, a local offset and a local unit turn in the body's frame. Under ruling 2,
  `thrum-sim3d` places a body's parts into world `Shape`s in ascending part-identity order and maps
  ascending `ColliderIndex` slots back to `(body, part)` without changing `Shape`, `Collider`,
  `ColliderIndex` or any existing retained `SIM-3D` vector. A dynamic body has a mass, a centre of
  mass and a symmetric 3×3 inertia tensor about that centre of mass — combined from its parts and a
  positive density by rotation and the parallel-axis theorem, or given directly — together with
  linear and angular velocity, non-negative linear and angular damping, non-negative friction,
  bounce (`restitution` in `[0, 1]`) and a share of gravity. Torque-free spin omits the gyroscopic
  `ω × (I ω)` term, as Jolt and PhysX do by default, keeping fast asymmetric spin unconditionally
  stable across sub-steps. WP6 adds world-axis rotation locks on a validated dynamic body —
  `upright` (pitch and roll locked, yaw about Y free) and `lock_rotation` (all three axes locked) —
  applied by zeroing locked world angular components and inverse-inertia projections while `Mass`
  still requires a positive-definite tensor. Invalid mass, density, inertia, damping, friction,
  bounce, shape sizes or pose are refused by name on construction or before the step mutates state.
- **The step is one function, placed by the game as a rule** in its written order, so forces applied before
  it act in the same tick and contacts are read after it ([C03](../../design/CONTRACTS.md#c03-authority-and-interaction-ordering--w1-and-p3p4p6)).
  It registers every body's exact placed `SIM-3D` part shapes in the tick-start `ColliderIndex` (so
  spatial queries before the step, and on a rebuilt index after the step, meet the exact geometry),
  finds candidate body-body pairs by querying that index with motion- and margin-widened boxes clipped
  to the query domain, visits any supplied `FixedLevel` on the selected layers through
  `FixedLevel::visit_primitives`, and solves active constraints in canonical identity order.
- **[Contact manifolds](../GLOSSARY.md#contact-manifold) in `Contacts` are world state**, kept per
  touching or speculative sub-shape pair: `((StableId, part_a), (StableId, part_b))` with `a < b`
  for two bodies (parts of one body never collide with each other), and
  `((StableId, part), (piece, primitive))` for a body part against a `FixedLevel` box, mesh
  triangle or heightfield cell, encoded in canonical fixed-width key order (`u64` piece identity —
  defaulting to the `FixedLevel` piece's zero-based ordinal only when the `FixedLevel` is immutable;
  a `FixedLevel` whose pieces can be added or removed between ticks supplies `LevelInput::piece_ids`
  with one unique `u64` per piece that stays attached to that piece across edits, so removing an
  earlier piece never shifts a surviving piece's identity, drops its warm-start impulses, emits a
  spurious `End`/`Begin` pair or wakes an unrelated island resting on it — and `u32` part and
  primitive identities, with no `usize`). Each entry holds up to four
  points from `thrum-sim3d`'s additive local-frame manifold routine (`Sphere`, `Capsule` and
  `Cuboid` against each other and against `Triangle` and `FixedPrimitive`), matched from tick to
  tick by deterministic `u32` feature identities, then by the nearest kept point, because two equal
  faces swap features from tick to tick. With them go the cached normal and tangent impulses that
  warm-start the next solve and the tick's solved normal impulse (read per struck part by WP12).
  Where surfaces meet, a triangle's edge may push a body only along a direction that points into
  none of them, and a box only from where it stands clear of the surface the body is on. So a
  sliding or rolling body crosses the joins between mesh triangles, heightfield cells, and level,
  static and kinematic boxes without a spurious kick, and a floor still holds a body that fills the
  space between two walls. Boxes count as one floor up to a lip of 4 mm. The collider index stays
  derived.
- **[Sleeping islands](../GLOSSARY.md#sleeping-island).** Dynamic bodies joined by non-sensor
  contacts, touching or about to, or by intact joints (WP8) form islands partitioned in canonical
  `StableId` order; static bodies, kinematic bodies, `FixedLevel` pieces and sensors never bridge
  islands, so two stacks standing apart on the same floor are two islands. Islands are independent,
  so they are the unit of sleep and the unit a parallel recipe may split by. An awake dynamic body
  is still while its furthest point keeps to within `sleep_speed * sleep_delay` (defaults `0.05 m/s`
  and `0.5 s`) of where it was; world state holds that place and the seconds since. Distance is
  judged rather than speed, so a crate that rocks by a hair on rough ground still rests. An island
  sleeps whole once every body in it has been still for `sleep_delay`. A sleeping body keeps its
  placed shapes in the tick-start `ColliderIndex`, retains its `Contacts` and `Joints` warm-start
  entries in world state without running narrow-phase manifold updates or constraint rows, has zero
  velocity and emits no `Begin`, `Pressed` or `End` while asleep. A sleeping island wakes whole in
  the same tick, with its warm-start impulses, on a touch from an awake dynamic or moving kinematic
  body; when a rule changes a member's pose, velocities or settings, pushes it with anything but
  zero, puts another body in its place or calls `wake` (never on a read or a bare mutable borrow);
  when gravity or the level's friction, bounce or layers change; or when a static body, kinematic
  body, `FixedLevel` piece or joint that supported or constrained any member moves, changes or is
  removed. `Contacts` keeps a copy of each sleeping, static and kinematic body as the last step left
  it, and a body that differs from its copy or has none is changed or new; the mark cannot travel
  with a body that is swapped in or put back. A level piece that changes takes a new identity in
  `LevelInput::piece_ids`, and no two pieces share one; without identities only a change in the
  number of pieces is seen, and it wakes every sleeper. A sensor overlap wakes nothing. Any
  parallel or accelerated recipe is compared with the serial result and promoted only by a measured win, under
  [the hardware-native decision](../../design/decisions/HARDWARE-NATIVE-ENGINE.md).
- **Sensors** test exact `SIM-3D` overlap (`gap == 0`, never the solver's speculative margin) across
  part pairs against non-static bodies, add no solver constraint and never push. Active sensor
  overlaps are kept in `Contacts` so a restore while overlapping does not emit a second entry.
  Sensor events follow the body pair `(a, Body(b))` with `a < b`, never an individual part: `Begin`
  on the first tick any part pair overlaps, `End` on the tick the last overlapping part pair
  separates or an endpoint is removed, and never `Pressed`, with zero `point`, `normal`, `speed`
  and `impulse` (nested overlaps have no unique outward normal).
- **[Contact events](../GLOSSARY.md#contact-event) group by partner, as shipped gameplay engines do.**
  Low-level solver callbacks (Jolt's `SubShapeID` manifolds, Box2D 3's per-shape touch events) fire per
  sub-shape or triangle, forcing callers to filter triangle seams, while grouping the entire static
  level as one partner hides a wall hit whenever the body already touches the floor. Shipped game
  engines — Unity/PhysX (`OnCollisionEnter`/`Stay`/`Exit` with summed `Collision.impulse`), Godot 4
  (`body_entered`/`body_exited`), Rapier (`CollisionEvent` per collider plus thresholded
  `ContactForceEvent` summing force magnitudes with dominant force direction) and Thrum's 2D bodies
  (`level_bodies` in `crates/thrum/src/physics.rs`) — group `Begin`/`End` transitions by **partner**:
  two bodies `(a, Body(b))` with `a < b` (merging compound parts), or one body and one `FixedLevel`
  piece `(a, LevelPiece(piece))` (merging all triangles and cells of that piece, and mapped in the
  SDK's `Contact3d` to `b = None` just as `Contact2d` maps 2D level pieces). A pair is touching in a
  tick when at least one of its part-part or part-primitive entries touches (`total_impulse > 0` or
  `min_separation <= SLOP`), or has exact `SIM-3D` overlap for a sensor pair. Events emit in
  canonical `(a, partner)` order (`Body(b)` by `b` before `LevelPiece(piece)` by `piece`), and
  `Begin`, `Pressed`, `End` within a pair: one `Begin` on the first tick the pair touches, one
  `Pressed` on each touching tick of a non-sensor pair whose total solved normal impulse summed
  across all touching entries of that pair exceeds the non-negative `report_threshold`, and one
  `End` when the pair's last touch separates or either endpoint is removed. Each event carries a
  deterministic identity derived from `(tick, a, partner, kind)` — including `piece` for
  `LevelPiece(piece)`, so touching two level pieces in one tick yields distinct identities and a
  replay, correction or skipped frame emits each once.
  - **Fields.** Every sensor event (`Begin`, `End`) and every `End` event carries
    `point = (0, 0, 0)`, `normal = (0, 0, 0)`, `speed = 0` and `impulse = 0`, so `Contacts` retains
    no dead event geometry for removed or restored pairs. (Unlike 2D's `Contact2d`, which keeps the
    last contact's `point` and `normal` on `Ended` and groups solid tile runs per span, 3D clears
    geometry on `End` across multi-part and multi-triangle pairs and groups `FixedLevel` contacts per
    piece; WP6 documents both on `Contact3d`.) Every non-sensor `Begin` and `Pressed`
    carries `impulse` equal to the sum of the tick's solved normal impulses $J_e$ across all
    touching entries of the pair, while `point`, the unit `normal` (from `a` toward `b`, or from `a`
    into `LevelPiece(piece)`) and the non-negative approach `speed` along `normal` come from the
    pair's **dominant touching entry** $e^*$: the touching entry maximising directional normal
    impulse $D_e = \sum_{f:\, n_f \cdot n_e > 0} (n_f \cdot n_e)\, J_f$ over the pair's touching
    entries (so subdividing a flat wall or floor into coplanar triangles never dilutes its rank
    against an unsubdivided surface), breaking ties by entry impulse $J_e$, then entry approach
    speed, then canonical entry key. From $e^*$, `point` is the arithmetic mean of $e^*$'s touching
    points (`point.total_impulse > 0` or `point.separation <= SLOP`, always on $e^*$'s contact
    surface rather than in empty air between separated compound parts), and `speed` is the maximum
    non-negative approach speed along `normal` across $e^*$'s touching points (tick-start relative
    speed along `normal`, quickened by gravity across any remaining positive gap).

  | Case | Partner key(s) (`Contact3d.b`) | Events a game rule gets | `point`, `normal`, `speed` and `impulse` |
  |---|---|---|---|
  | **1. Rolling across a triangle or heightfield-cell seam** (one piece `p`) | `(ball, LevelPiece(p))` (`None`) | `Begin` once on touchdown (plus `Pressed` on touchdown if touchdown impulse `> report_threshold`); **none** at any triangle or cell seam; `End` once on lift-off | Touchdown: bottom contact `point` on `p`, floor unit `normal` into `p`, downward touchdown `speed`, touchdown `impulse`. Seam ticks: no event (or if `report_threshold < m g dt`, one `Pressed` with seam `point`, floor `normal`, near-zero `speed`, `impulse ≈ m g dt`). `End`: all `0` |
  | **2. Rolling across a seam between two level pieces** (`p0` to `p1`) | `(ball, LevelPiece(p0))` and `(ball, LevelPiece(p1))` (both `None`, distinct event IDs) | `Begin` for `p1` on first touch of `p1`; **no `Pressed`** when `report_threshold >= m g dt`; `End` for `p0` once clear of `p0` | `Begin` on `p1`: seam `point` on `p1`, `p1`'s unit `normal`, tangential-roll normal `speed` (near zero; cycloidal rim descent only on a speculative boundary edge), resting share `impulse <= m g dt`. `End` on `p0`: all `0` |
  | **3. Landing across a mesh diagonal** (one piece `p`, two coplanar floor triangles) | `(body, LevelPiece(p))` (`None`) | **One `Begin`** on impact, and **one `Pressed`** when combined impulse `J_0 + J_1 > report_threshold` | `point` = mean of touching points on dominant triangle $e^*$ (on the landing footprint), `normal` = shared floor unit normal into `p`, `speed` = downward landing speed, `impulse = J_0 + J_1` (the whole landing impulse) |
  | **4. Sliding on a floor into a wall — separate pieces** (`p_floor`, `p_wall`) | `(body, LevelPiece(p_floor))` and `(body, LevelPiece(p_wall))` (both `None`) | Nothing new for `p_floor` (when `report_threshold >= m g dt` or unset); **one `Begin`** for `p_wall` even with no threshold set, plus **`Pressed`** for `p_wall` on each stop tick with `J_wall > report_threshold` | `Begin` and `Pressed` on `p_wall`: wall contact `point`, **wall unit `normal`**, wall approach `speed` (`v_wall` on first impact tick), `impulse = J_wall` alone (no floor weight mixed in) |
  | **5. Sliding on a floor into a wall — one mesh piece** (`p_room`) | `(body, LevelPiece(p_room))` (`None`, already touching via floor) | **No `Begin`** on wall strike; with `report_threshold` set between `J_floor` (`m g dt`) and `J_wall + J_floor`, **`Pressed`** on the wall stop; with no threshold set, **no event** | When `J_wall > J_floor`, $D_{\text{wall}} > D_{\text{floor}}$ picks a wall triangle $e^*$ regardless of wall triangulation: `Pressed` carries wall `point`, **wall unit `normal`**, wall approach `speed` (`v_wall` on first impact tick), and `impulse = J_wall + J_floor` |
  | **6. Compound body whose two parts touch the same thing** (body `b` or piece `p`) | `(a, Body(b))` (`Some(b)`) or `(a, LevelPiece(p))` (`None`) | **One `Begin`** when the first (or both) parts touch; **no extra `Begin` or `End`** while any part stays touching (solid or sensor); **one `Pressed`** when summed part impulses exceed `report_threshold`; **one `End`** when the last part separates | Solid `Begin`/`Pressed`: `point`, `normal` and `speed` from dominant part entry $e^*$ (on an actual touching part's surface, never in empty air between parts; wall-striking part wins on an L-compound wall hit with `J_wall > J_floor`), `impulse` = sum over all touching part entries. Sensor or `End`: all `0` |
  | **7. Resting contact** (awake or sleeping) | `(a, Body(b))` or `(a, LevelPiece(p))` | **No `Begin` and no `End`** across resting ticks, sleep, wake, rewind or mid-contact restore; **no `Pressed`** when `report_threshold` is unset or `>= m g dt` (one `Pressed` per awake tick only if `report_threshold < m g dt`, and none while asleep) | Ordinary threshold (`>= m g dt` or unset): no event. If `report_threshold < m g dt` while awake: support `point` on $e^*$, support unit `normal`, `speed ≈ 0`, `impulse ≈ m g dt` |
  | **8. Two bodies touching at several points** (e.g. four-point face-on-face or two-point edge) | `(a, Body(b))` (`Some(b)`, `a < b`) | **One `Begin`** on first touch, **one `Pressed`** when sum of point impulses exceeds `report_threshold`, **one `End`** on separation or removal | `Begin`/`Pressed`: `point` = mean of $e^*$'s touching points (face centre for flat four-corner touch, edge midpoint for two-point touch, touching corner when tilted), unit `normal` from `a` toward `b`, max point approach `speed` along `normal`, `impulse` = sum over all touching points. `End`: all `0` |

  - **Where this rule does not guess intent.** Two boundaries follow directly from partner grouping and
    match Unity, Godot and Rapier: (1) in **row 2**, two separate `FixedLevel` floor pieces are two
    partners, so rolling across their seam emits a low-impulse `Begin`/`End` pair with `b = None`; rules
    that trigger impact effects use `Pressed` (`report_above`) or check `speed` / `impulse` on `Begin`,
    and continuous ground that wants no seam transitions is built as one mesh or heightfield piece; (2)
    in **row 5** (and the matching L-compound case in row 6), striking a second surface of a partner the
    body already touches emits **no `Begin`**, so a scene leaving `report_above` unset (`None`, the SDK
    default) gets no event for that wall hit, and when `report_above` is set above resting weight `m g dt`
    the `Pressed` event's `impulse` includes that tick's `J_floor` beside `J_wall` (while a graze gentler
    than `J_floor` keeps the floor normal). Games that read wall impacts inside a single room mesh set
    `report_above`, and walls or triggers that need their own `Begin` without a threshold are placed as
    separate pieces or bodies.
- **Capacity.** A world that would exceed a declared limit of bodies, pairs, contacts, joints or
  events refuses the step or addition by name and commits no partial state.
- **A lower visual quality changes no contact.** Quality settings reach drawing only.

### 4. Fast bodies (WP7)

For a body marked fast, find candidates over the full remaining motion. Enclose its centre of mass path
in a box expanded by the farthest reach of any part from that centre plus the contact tolerance. This
covers a blade even when its centre stands still. Visit fixed primitives in that box with
`FixedLevel::visit_primitives`. For the tick-start collider index, expand the box again by the greatest
distance any other body's point can have travelled from tick start through the interval, turn included.
Query `ColliderIndex::overlap` with that box and discard pairs whose individual swept boxes are disjoint.
Compute the maximum once per motion update and reuse the candidate buffers. Clip query boxes to the
query domain.

For translation alone use `SIM-3D`'s existing sweeps. For turn, the step uses conservative advancement.
At a common time evaluate both poses along the step's actual translation and quaternion integration,
including part offsets. Ask `SIM-3D` for each candidate part pair's distance. Bound the closing speed
by the relative linear speed plus each body's angular speed bound times its farthest reach (zero motion
for fixed geometry). With a gap above contact tolerance, advance by at most the gap divided by that
bound, allowing for rounding, then measure again. A gap larger than the remaining possible travel plus
tolerance rules out the pair. A gap within tolerance gives a contact at that pose. A box alone never
gives a hit.

Take the earliest contact across pairs, breaking ties by stable identity. Report sensor crossings without
stopping motion. Solve the first blocking contact there and reconsider the remaining time with the new
velocities. `Body` carries `fast: bool` in `StateEncode`/`StateDecode`, and the step bounds and counts
advancement iterations, time-of-impact sub-impacts and bound-exhaustion stops in `StepStats`. If the bound
runs out, report the limit and stop at the last proven safe time without panicking or losing replay
identity. WP7 must resolve the ball, a blade whose ends of travel both clear the thin panel, and two
crossing movers without exhausting that bound. Check the nearer of two panels, a swing clearing by more
than tolerance inside the swept box, a short sensor crossing and repeated impacts. Existing query and
kinematic results stay unchanged.

### 5. Joints (WP8)

A [joint](../GLOSSARY.md#joint) is world state in `Joints` (`StateEncode`/`StateDecode` with fixed-width
profile types and no `usize`), keyed by a stable `JointId(u64)` and solved in ascending `JointId` order
inside each sub-step alongside contact rows, warm-started from cached impulses stored in `Joints` so a
restore taken under load or while sleeping matches the uninterrupted run before the next step and through
wake. `ANIMATION`'s [ragdoll rig](../ANIMATION/DESIGN.md#11-the-ragdoll-rig-and-the-fall-wp12-and-wp16)
fixes the five kind names: `fixed`, `ball`, `hinge`, `slider`, `swing_twist`.

- **Local frames, primary axis and units.** Each joint connects `(body_a, local_anchor_a, local_frame_a)`
  and `(body_b, local_anchor_b, local_frame_b)`, where each `local_frame` is a unit turn in its body's
  frame whose local `+X` axis is the primary hinge, slider or twist axis and whose zero angle and zero
  translation are where the two world joint frames coincide (matching `RagdollJoint` in
  `crates/thrum-asset/src/animation/ragdoll.rs`). In `thrum-dynamics3d`, angular limits, achieved angles
  and angular drive targets/speeds use radians and `rad/s` (`Number`), while slider limits, offsets and
  linear speeds use metres and `m/s`: `fixed` locks all six degrees of freedom; `ball` locks anchor
  translation with an optional symmetric cone half-angle in `[0, π]`; `hinge` locks anchor translation
  and both swing axes with optional `[lower, upper]` angle limits in `[-π, π]` about `+X` and an optional
  soft-constraint position or speed drive capped by `max_torque`; `slider` locks lateral translations and
  all three rotations with optional `[lower, upper]` linear limits along `+X` and an optional position or
  speed drive capped by `max_force`; and `swing_twist` locks anchor translation with elliptical swing
  cone half-angles `[swing_y, swing_z]` in `[0, π]` and twist `[twist_lower, twist_upper]` in `[-π, π]`
  about `+X`. Quaternion swing-twist decomposition, angle readouts and limit clamps use only rules-profile
  operations and `thrum_core::profile::{direction_turn, rotate_vector}`, calling zero platform trig
  functions.
- **Collision, breaking and removal.** Jointed body pairs do not collide unless `collide_connected` is
  `true` on the joint, and `Joints` also holds explicit excluded `(StableId, StableId)` body pairs in
  canonical `a < b` order for a ragdoll rig's non-colliding solids, skipped before contact and sensor
  generation. An intact joint bridges two dynamic bodies into one sleeping island. When `break_threshold`
  is set and the tick's solved joint impulse magnitude exceeds it, the step removes the joint in that
  same tick, wakes both endpoints' islands and emits one `JointBrokenEvent` with a deterministic identity
  derived from `(tick, joint_id)`. Removing either endpoint body removes its incident joints and wakes
  any surviving dynamic endpoint without emitting a break event. Self-joints, missing endpoints, non-unit
  local frames, inverted or non-finite limits, negative `max_force`, `max_torque` or `break_threshold`,
  or exceeding `Settings.max_joints` refuses construction or the step by name and commits no partial
  state.

### 6. Vehicles (WP10 and WP11)

A wheel is a probe down its suspension axis, read from [`SIM-3D`'s course](../SIM-3D/DESIGN.md#a-test-cars-wheels-on-a-course-wp7),
and a spring and damper force applied to the chassis at the contact point. Traction is a force at the
contact from slip along and across the wheel, bounded by the load on it and the surface's grip. The step
records each wheel's load and slip, so an agent can tune handling. The steering law, the gears and what a
skid costs are the game's.

### 7. Destruction (WP12)

A [breakable](../CONTENT-LOOP/DESIGN.md#breakable-models-wp25) starts as one compound body. Each collision
part keeps its cooked piece identity, so each impact point names the piece it struck. At placement the game
names the pieces fixed to the world, such as the wall's foundation. These anchors and the broken bonds
are world state.

Sum the tick's solved normal impact impulses per struck piece from `Contacts`' part-level entries
(not from the aggregated pair event). Divide each sum among only its intact incident
bonds in proportion to their shared areas. Add contributions from both ends in identity order and break
together the bonds whose load exceeds their strength. Use the graph before that impact for the division.
After each break batch follow surviving bonds from the anchors. Pieces still connected to an anchor stay
fixed. Each unsupported connected group becomes a dynamic body and can break again. Replace collision
atomically in the step, emit one event per broken bond and preserve instantaneous linear and angular
momentum across the split (between impacts, free fragments spin under §3's torque-free rule). Account
for the support reaction on a fixed wall.

On the same wall with equal bonds, a weak hit leaves it intact. Equal strong hits on matching left and
right pieces in separate runs open holes at the respective strikes while the supported side stands.
A later hit severing the last path to the foundation drops the group above it.

### Through the SDK (WP2, WP6 and WP9)

The names a game writes are `GAME-SDK`'s, and these work packages add them in `crates/thrum` under
[ruling 3 of track 15](../ARCHITECTURE.md#seam-rulings-for-track-15), as `SIM-2D` WP13 added the 2D ones.
WP2 tried the calls in two small programs against an external signature sketch ([the log](LOG.md)), and
WP6 and WP8 build the settled names below:

- **`Collider3d` and `ShapePart3d` (WP6).** `Collider3d::sphere(radius)`, `::capsule(radius, length)`
  (full end-to-end height along local `+Y` with `length > 2 * radius`, matching `Collider2d::capsule`),
  `::cuboid(x, y, z)` (full side lengths, matching `Collider2d::rect`) and
  `::compound(&[ShapePart3d])`, with `.offset(x, y, z)`, `.turned(Rot3)`, `.on(Layer)` and `.sensor()`.
  Because every `thrum` `Component` is `Copy`, `Collider3d::compound` stores up to eight `ShapePart3d`
  parts inline (matching `Collider2d::polygon`'s eight-point inline array) and refuses an empty or
  `> 8`-part slice with `T0251`, while `thrum-dynamics3d::Body` itself keeps arbitrary part counts for
  WP12 breakables. `Collider3d` is pre-registered in `thrum` like `Collider2d` so a scene without
  `physics3d::step` never hits `T0301`, and [`GAME-SDK` WP16](../GAME-SDK/DESIGN.md#3d-space-and-a-kinematic-character)
  reuses this `Collider3d` for `Space3d` and `Level3d`. Unlike `Body2d`, a `Body3d`'s single
  `Collider3d` may carry `.offset(..)` and `.turned(..)`, mapped to a one-part body shape.
- **`Body3d` (WP6, `.fast()` active in WP7).** `Body3d::dynamic()`, `::kinematic()` and `::fixed()`,
  configured with `.density(d)` (default `1`), `.mass(m)`, `.center_of_mass(Vec3)`, `.bounce(b)`,
  `.friction(f)`, `.damping(linear, angular)`, `.gravity_scale(s)`, `.upright()` (pitch and roll locked,
  yaw about `+Y` free), `.lock_rotation()` (all three world axes locked), `.fast()`, `.moving(Vec3)` and
  `.spinning(Vec3)` (turns per second around world axes, matching `Body2d::spinning`). Rules and
  inspection read `velocity()`, `spin()`, `mass_now()`, `center_of_mass_now()`, `inertia_now()` (local
  3×3 inertia rows in `kg·m²`), `friction_now()`, `asleep()`, `is_dynamic()`, `is_kinematic()` and
  `applied_forces()` (up to eight per-tick `(force, Option<Vec3>)` and torque entries kept inline on
  `Copy` `Body3d` — coalescing any further calls in the same tick into the eighth slot's net force and
  centre-of-mass torque so integration drops nothing — and kept readable after `physics3d::step`
  consumes them until the next step starts). Mutators `set_velocity`, `set_spin`,
  `set_friction`, `push`, `push_at(force, world_point)`, `torque`, `impulse`,
  `impulse_at(impulse, world_point)`, `angular_impulse`, `accelerate` and `wake` wake a sleeping island;
  a bare `&mut Body3d` borrow never wakes. Queued `push_at` and `impulse_at` evaluate their lever arm
  against the body's world centre of mass after any `Transform3d` write made earlier in the same tick.
  `entities.remove::<Body3d>(entity)` retires the body on the next `physics3d::step` — emitting
  `ContactKind::Ended` for active contact and sensor pairs, dropping retained manifolds, removing
  incident joints without `JointBroken` and waking supported islands — while leaving the entity and its
  `Transform3d` standing in the world.
- **`Physics3d`, `physics3d::step` and `Contact3d` (WP6; `Level3d` wired in `GAME-SDK` WP16).**
  `scene.physics3d(Physics3d::gravity(Vec3).report_above(impulse).substeps(n))`
  (auto-inserted with `gravity = (0, -9.81, 0)`, `report_above = None`, `substeps = 4` clamped to
  `1..=64` when `physics3d::step` is named once; naming `physics3d::step` twice refuses startup with
  `T0250`). `Physics3d`'s settings, `substeps` and scene joint/exclusion definitions fold into rule-set
  identity so `SESSION` refuses mismatched peers. `Contact3d` reuses `ContactKind` (`Began`, `Pressed`,
  `Ended`) with `b: Option<Entity>`, `sensor: bool`, `point: Vec3`, `normal: Vec3`, `speed: Num` and
  `impulse: Num`, documenting that `Ended` and `sensor` events carry zero geometry and impulse and
  distinguishing a `Body3d::fixed()` entity partner (`b: Some(partner)`, used for fixed floors in WP6
  before `Level3d` exists) from `Level3d` fixed-collision piece contacts (`b: None`, translated from
  `ContactPartner::LevelPiece` in `crates/thrum/src/physics3d.rs` and wired end to end with `Level3d`'s
  `FixedLevel` and stable `LevelPiece` IDs in [`GAME-SDK` WP16](../GAME-SDK/DESIGN.md#3d-space-and-a-kinematic-character)).
  The rules of [`SIM-2D`'s entry](../SIM-2D/DESIGN.md#through-the-sdk-wp13) carry over: the SDK keeps no
  body state outside the world, a body moves its entity's `Transform3d`, a rule's write to `Transform3d`
  moves the body, a scene that does not name `physics3d::step` does no body work, and in a match taking
  `Body3d` in a control function without `.unpredicted()` is refused under `thrum`'s unified control-prediction
  code (`T0241`) until `SESSION`'s H27 qualifies coupled state.
- **`Joint3d` and `JointBroken` (WP8).** `Joint3d::fixed(a, b)`, `::ball(a, b)`, `::hinge(a, b)`,
  `::slider(a, b)` and `::swing_twist(a, b)` spawn on a joint entity with `.anchors(local_a, local_b)`,
  `.axis(local_axis)` / `.frames(rot_a, rot_b)` (defining aligned zero-angle frames on `a` and `b`),
  `.limits(lower, upper)`, `.cone(half_angle)`, `.swing_limits(y, z)`, `.twist_limits(lower, upper)`,
  `.drive_target(target, stiffness, damping, max_load)`, `.drive_speed(speed, max_load)`,
  `.break_above(impulse)` and `.collide_connected(bool)`, plus runtime mutators (`set_limits`,
  `set_cone`, `set_swing_limits`, `set_drive_target`, `set_drive_speed`, `wake`), readers (`kind()`,
  `endpoints()`, `limits_now()`, `cone_now()`, `swing_limits_now()`, `angle_now()`, `offset_now()`,
  `at_limit()`), and `Physics3d::exclude_collision(a, b)` for non-colliding pairs. `limits_now()`
  returns `Some((lower, upper))` on `hinge` (signed degrees), `slider` (world units) and `swing_twist`'s
  twist range (signed degrees) when configured, and `None` when unlimited or on `fixed` and `ball`;
  `cone_now()` and `swing_limits_now()` return `ball`'s cone half-angle and `swing_twist`'s `(y, z)`
  swing half-angles in degrees (`None` on other kinds or when unlimited); `set_limits`, `set_cone` and
  `set_swing_limits` update the matching kind's range (`set_limits` updating `hinge`, `slider` or
  `swing_twist`'s twist), wake the island, and refuse invalid ranges or inapplicable joint kinds by rule
  name leaving world state unchanged; `angle_now()` returns signed degrees about `+X` on `hinge` and
  `swing_twist`, non-negative swing degrees from `+X` on `ball`, and `0` on `fixed` and `slider`;
  `offset_now()` returns signed world-unit displacement along `+X` on `slider` and `0` on the other
  kinds; and `at_limit()` reports whether any active limit or cone on the joint is engaged within solver
  tolerance. Because `thrum::Angle` wraps to `[0, 1)`, all `Joint3d` angular limits, cone half-angles,
  `angle_now()` and angular drive speeds use signed **degrees** (`Num`, converted to and from radians in
  profile arithmetic), while slider limits, `offset_now()` and linear drive speeds use world units
  (`Num`), documented explicitly on every method. Exceeding `break_above` emits one
  `JointBroken { joint, a, b, impulse }` and removes `Joint3d` in that tick; despawning an endpoint or
  removing its `Body3d` removes `Joint3d` on the next `physics3d::step` and wakes any surviving dynamic
  endpoint without emitting `JointBroken`.

**One workshop in three stages.** Keep primitive geometry, a fixed camera and the same SDK rules and
inputs headlessly, on the Mac and in Chrome. When hosted with no `Camera2d`, `Hosted` draws the scene's
3D collider primitives (and joint links in WP8) under a fixed 3D camera through `FrameHost::new`
(`SceneKind::ThreeD`) and a `SceneContribution` solids pass without pre-empting `GAME-SDK` WP4's
`Camera3d`, `Model` or `Sky`. Game code and the inspection tool read the same named tick. Inspection
never advances the world.

- **WP6** opens a playable floor, stack and ramp. Drop a crate onto the stack, push the top crate
  off-centre and change floor friction. Repeat the same shove on low and high friction to see the
  difference in sliding. Pause and replay the first fall from a save. Expose mass, inertia, applied
  forces and their points, linear and angular velocities, contacts with normals and impulses, and sleep
  to rules and inspection. Keep the tick's applied forces readable after the step consumes them.
- **WP7** adds a fast ball the player fires at the stack. Save before impact, reload and replay the
  shot. The first struck crate, contact tick, impulse and subsequent body digests match the original.
- **WP8** puts WP2's limited hinge on a real suspended load in this workshop. Vary its limits, swing
  it to a stop and read the configured limits and achieved angle from game code and inspection. The
  workshop now supplies the impact, mass ratio, friction and joint limits for `PLAYTEST` WP9.

## Range and proof

Each work package repeats, for what it adds: step, pause, save, reload and replay with equal digests; the
three targets; insertion order reversed; a restore taken in contact; a failure case that must be refused or
reported; and a cost record with what was visited. Physical plausibility is judged apart from replay
identity: against a closed-form result where one exists (a fall, an elastic impact, a static sag), and by a
reviewer watching the motion where none does. Costs are baselines and tripwires. No budget is set.

A new proof is a CPU test in the crate on the smallest world that shows the behaviour. The three-target
runs go through a conformance command, as `scripts/sim3d_conformance.py` does for `SIM-3D`.

## Interfaces

**Provided.**

| Interface | To | What it is |
|---|---|---|
| **The physics step in 3D** | `GAME-SDK`; `SIM-3D` for its character among bodies | Mechanism 3: bodies, the step as a rule, contacts as world state, sleep, sensors and contact events |
| **Joints** | `GAME-SDK`, `ANIMATION`, `DEFORMABLES` | Mechanism 5, with the five kinds' names |
| **Body handoff** | `ANIMATION` | A set of bodies takes its poses and velocities from a pose at a tick boundary, and gives solved poses back each tick (C03) |
| **Forces from outside** | `DEFORMABLES`, `WATERS` | An impulse or force at a point on a body, applied once before the step, with the body's state at the tick's start to compute it from |
| **Wheel loads and slip** | `GAME-SDK`, a game's tuning | Mechanism 6's record |
| **Breaking** | `GAME-SDK`, `CONTENT-LOOP` | Mechanism 7: which bonds are broken, and the bodies that replaced the whole |

**Used.** The rules profile and the world as `SIM-2D` left them. `SIM-3D`'s shapes, pair tests, collider
index and fixed collision, and what ruling 2 adds. `CONTENT-LOOP`'s breakable product. `ANIMATION`'s ragdoll
rig. C03's text gains two sentences, in [CONTRACTS](../../design/CONTRACTS.md#c03-authority-and-interaction-ordering--w1-and-p3p4p6).

## Cost

The step is the frequent work: a broad phase over every awake body, a narrow phase for each candidate pair
and solver rows for each contact point and joint, each sub-step. A sleeping body costs a tick
only its place in the index and a check that nothing touched it.
The record of N7 is taken at 100, 1,000 and 5,000 awake bodies and for a settled pile, with pair tests,
constraints and iterations beside each time, on the Mac and in Chrome. `SIM-2D`'s figures for the same
counts are written beside them.

## Risks

- **A tall stack does not stand in the profile's `f32`.** The 2D kernel's did. If WP5's cannot be made to
  in its session, the builder stops and a planner weighs the trial's runner-up behind the same interface.
- **A crate passes the trial and fails later**, on a joint or a restore the three cases did not reach. The
  gates are run again on each work package's cases, and the interface hides the path from games.
- **Contact points from `SIM-3D`'s tests are too few for a face resting on a face.** Ruling 2 lets WP4 add
  the manifold to `thrum-sim3d`, with its own vectors on the three targets.
- **The step in a browser is several times slower.** It is recorded, and the capacity a game can declare is
  stated from the record.

## Proof and builder handoff

Read the mechanisms above and [`SIM-2D`'s body design](../SIM-2D/DESIGN.md#rigid-bodies-in-2d-wp10-to-wp13),
which this follows. Register the crate and its permitted dependencies in `.config/architecture.toml` as a
rule package. Leave `thrum-core`, `thrum-sim2d` and the profile's lints as they are. A change to
`thrum-sim3d` is made only under ruling 2, additively, and no retained `SIM-3D` vector changes.
Write each landing's ledger line by [the five rules](../../design/MATURITY.md#what-a-landing-writes).

## Open questions

None for the owner. The solver path is WP1's to measure, and the SDK's names are WP2's to try.
