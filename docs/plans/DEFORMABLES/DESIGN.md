# DEFORMABLES: ropes, cloth and soft bodies that step with the world

20 December 2026. [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) ·
[the brief](../../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md#deformable-bodies-and-destruction), whose labels
H18 to H22 the work packages carry. C02, C03, C09 and C10 in [CONTRACTS](../../design/CONTRACTS.md) and
[the performance policy](../../design/AI-PERFORMANCE.md#performance-investment-from-the-first-design) bind
it. The fixtures use engine content throughout, as [decision 13](../VISION.md#decisions) requires.

## The request

The owner, in chat on 20 December 2026: "3D rigid-body dynamics - no let's get this in. we need to build for
3d as a first class citizen and do it now. Same for rag dolls and all the rest." The vision and scope
document names what "the rest" covers under [decision 11](../VISION.md#decisions): "joints, vehicle
suspension and traction, ragdoll transitions, soft bodies, cloth, ropes and destruction", and asks for "a
suspended load", "a cloth drape" and "a compressible object" tested in motion, each with "a reproducible
interaction, failure case, cost record and player-visible result".

## Purpose and scope

A game hangs a load on a rope, drapes a cloth over a moving thing, pins a cape to a character and drops
something soft. Each deforms, meets the level and the bodies round it, and pulls back on what it is tied to.
Where a rule reads the result, such as a rope that holds a load, every device gets the same result.

**Consumers.** The game SDK (WP5 here). `ANIMATION`, for a cape on a rig and hair guides (its F6 and F8).
`GAME-SDK`'s Tavern and Workshop scenes (Q2 and Q4 of the brief).

**What exists.** `SIM-3D`'s fixed collision and queries. From [`DYNAMICS-3D`](../DYNAMICS-3D/DESIGN.md), as
it is built: bodies, joints and a force at a point. Nothing deforms.

**Commissioned.** A new crate, `thrum-deformables`, registered as a rule package, which depends on
`thrum-core` and `thrum-sim3d`, and on `thrum-dynamics3d` from WP2. The fixture passes evaluated
transforms and wind samples to the solver. Animation and weather stay outside the rules package.

**Not built:**

- **No fluid, no tearing mesh and no fracture.** Destruction of rigid things is `DYNAMICS-3D`'s. A rope is
  cut at a particle a rule names, which is the one topology change.
- **No authoring tool.** A rope is two anchors and a length, a cloth is a grid or a cooked mesh with pins,
  a soft body is a cooked tetrahedral mesh. Grooming and garment fitting stay outside the engine.
- **No deformable that a rule reads on the presentation tier** (below).
- **No change to `thrum-sim3d` or `thrum-dynamics3d`** beyond what their designs give this module.

## Mechanisms

### 1. Particles and constraints, solved by position with small steps

A deformable is particles with mass and constraints between them: a distance for a rope segment and a cloth
edge, a bend across two triangles, a volume for a tetrahedron, a pin to a point or a body. The solver is
extended position-based dynamics with a compliance on each constraint, run as several small sub-steps of
one iteration each ([Macklin and others, 2016](https://matthias-research.github.io/pages/publications/XPBD.pdf)
and [2019](https://mmacklin.com/smallsteps.pdf)). It is what PhysX 5, Unreal's Chaos Cloth and Jolt's soft
bodies run. Compliance makes stiffness a material value that does not change with the sub-step count, which
is what lets an agent tune it.

- *Not taken: a mass-spring system with forces.* Stiff cloth needs a time step no game can afford, and its
  stiffness changes with the step.
- *Not taken: vertex block descent* (Chen and others, 2024). Newer, built for the GPU, and no shipped game
  shows it under a rollback. It is the first thing to weigh if WP1's costs are poor.

Constraints are solved in the order of their stable identities. A parallel recipe (graph colouring, or the
GPU for the presentation tier) is compared with the serial result before it is promoted.

### 2. Two tiers, one model

| Tier | Runs | Numbers | State | For |
|---|---|---|---|---|
| **Authoritative** | In the tick, around the rigid step when coupled | The rules profile's | World state includes particle positions and velocities, constraint multipliers needed next tick, pins, cuts and pending reactions on bodies. All enter the digest, undo journal and baseline | Anything a rule, a query or a match reads: a rope that holds a load, a soft body something stands on |
| **Presentation** | Between ticks, from the published ticks | Any | Frame state, rebuilt after a cut or a seek | A cape, a banner, hair: what no rule reads |

A deformable is made on one tier and stays there. A lower visual quality may thin a presentation
deformable or drop it. It never changes an authoritative one, so game-visible state is the same at every
quality.

### 3. Meeting the level and bodies (WP1 to WP4)

A particle has a radius. A contact constraint from `SIM-3D`'s queries keeps it outside fixed collision.
Cloth meets itself through contacts between particles that are not neighbours, found with a spatial hash
rebuilt each sub-step. Only authoritative deformables send reactions to dynamic bodies.

Under C03, tick n starts with the reactions left by tick n−1 (initially none). Before the one rigid
step, apply each once in stable order through [`DYNAMICS-3D`'s impulse at a point](../DYNAMICS-3D/DESIGN.md#interfaces)
and consume it. Then solve the particles against the resulting body poses. For each sub-step's contact
or pin correction, save the opposite of the impulse imparted to the particle, the body's stable identity
and the point of application for tick n+1. This includes tension at each attached rope end. A pause
consumes nothing. A restore resumes with the saved reactions even if the contact has already separated.

WP2 checks delivery at both rope ends. In WP4 a body starts clear and moves into the block during the
rigid step. Save after the first correction. The straight run, rewind and baseline restore must each
show the matching reaction at its point once before the next rigid step, with the same body motion.

### 4. Ropes, cloth and volumes

- **A rope** (WP2) is a chain of distance constraints with a bend limit. An end is free, pinned to a point
  or pinned to a body. Spare length hangs in bends. Only a stretched span pulls its ends together.
  At a tick boundary a rule names an interior particle. Split the chain there, leaving a free tip on
  each side with the velocity at the cut and sharing the original mass between them. Retire constraints
  across the cut, including bends. The outer pins and reactions already earned survive the split.
- **Cloth** (WP3) is distance, bend and pin constraints over a triangle mesh. Wind is the world's wind
  field as a force on each triangle by its area and facing. A cape's pins follow the bones `ANIMATION`
  evaluated for the frame. The outfit supplies a collision surface in the same bone frames as the drawn
  garment. On a swap, replace that surface and fit the cape to it before the first new frame. A seek or
  camera cut rebuilds the cape from the destination pose. Neither operation writes a body or bone.
- **A soft body** (WP4) is a tetrahedral mesh with a distance constraint on each edge and a volume
  constraint on each tetrahedron. A tetrahedron that would invert is refused when it is built and reported
  when it happens. The drawn surface, its normals and its bounds follow the particles.

## Range and proof

WP1 runs the same three fixtures for 600 ticks at 60 Hz with 1, 2, 4, 8 and 16 sub-steps per tick.
Keep geometry, loads and compliance fixed across the comparison. Each run must show the response to load.

- Release the level strand from rest. Its free end swings past the vertical through the pin and the
  segments bend as tension checks the fall.
- Drop the flat patch from clear of a triangulated sphere and a box edge, with one edge pinned.
  Both supports deflect it. Measure the fold between adjacent triangles while the patch is supported.
- Press the block between two boxes for 120 ticks, then release it. Change fixed collision at tick
  boundaries. Measure thickness as the mean distance between corresponding particles on opposite
  loaded faces. Sliding or rotating the whole block leaves that distance unchanged.

Record the worst tick-end errors over all elements and ticks. Stretch is excess length over rest length
as a fraction of rest length. Bend is the turn between successive strand segments or between consistently
oriented normals of adjacent patch triangles, zero when straight or flat. Only the excess over the
fixtures' 90° bend limit counts as error. Volume error is the absolute change in each tetrahedron's
signed volume divided by its positive rest volume. WP1.1 bounds these peaks independently at each
setting. Damping can change their order. Choose and document the default from the table, then check
the final shape, pause, restore, reversed build order and three targets at that setting.

### The suspended load (H19)

Run from slack through arrest, a swing under tension and a cut during the swing. One end pulls off
centre on a dynamic arm held by a limited hinge. The other holds a free dynamic load across a fixed
box support. Only the rope connects them. The support has a flat top wide enough for a run of particles
across it, with both strands clear of the sides below the bends. Size the spacing so a span cannot
skip the support. Compare with the load in free fall and with the same swing left uncut. These controls
show whether the rope actually carried weight and whether the release came from the cut.

### Drape and cape (H20)

Let a flat authoritative patch fall onto a moving dynamic body. Carry the middle, leaving the edges
free to fall down its sides. Turn the body and bring two non-neighbouring parts of the cloth together.
The contacts use the solved shape at that tick, even on first touch. Compare with the body moving
without cloth to expose the reaction. Particle contact covers folds resolved by the mesh. Keep sample
spacing close enough for opposing layers to meet before they cross.

On the presentation tier, the same character steps, turns both ways and stops in calm and opposing
crosswinds. Use the committed world wind in m/s at cloth height and display time under C09. A uniform
layer suffices for this fixture. Compare the same shoulder attachments on a full and a coarser mesh,
in a close outfit and one with bulk at the back. The two outfits are local fixture shapes. Changing
them tests the collision surface independently of the wardrobe tools.

### Cost and appearance

Each sub-step visits the active constraints and local contact candidates. Reuse the spatial hash and
contact storage. A deep fold can put many particles in one cell, so count candidate pairs separately
from solved contacts. Pending reactions cost a body identity, point and impulse per correction until
delivery. Keep static mesh topology resident across frames and transfer only changed particle data.
Dropping the cape removes its solve and upload. Neither tier waits for a GPU readback to advance.

Costs at 1,000 and 10,000 particles are baselines. Judge the rope's slack, arrest and release in motion
from WP2, then the drape, folds and cape from WP3, against the shipped games named in the items.

## Interfaces

**Provided.**

| Interface | To | What it is |
|---|---|---|
| **Deformables on the authoritative tier** | `GAME-SDK` | World state for ropes, cloth and soft bodies. The game places delivery of pending reactions before the rigid step and the particle solve after it |
| **Deformables on the presentation tier** | `GAME-SDK`, `ANIMATION` | The same model advanced from published ticks, pinned to evaluated bones or entities |
| **Constraint error and cost** | Agents, through the SDK's inspection | Per deformable: worst stretch, bend and volume error this tick, particles, constraints and sub-steps |

**Used.** The rules profile and the world. `SIM-3D`'s queries and fixed collision. `DYNAMICS-3D`'s bodies,
joints and force at a point. `ANIMATION`'s evaluated pose. The world's wind as `ENVIRONMENT` publishes it.
No contract's text changes.

## Risks

- **Coupling delays reactions by one tick.** WP2 measures the lag under tension and WP4 checks first impact.
- **Self-contact is the cost.** WP3 records it apart, and a presentation cloth may turn it off.
- **Authoritative cloth in a match** is a large state to confirm. It stays unpredicted until `SESSION`'s
  H27 qualifies a coupled state.

## Proof and builder handoff

Register the crate in `.config/architecture.toml` as a rule package. New proofs are CPU tests on the
smallest fixture that shows the behaviour, and the three-target runs go through a conformance command as
`SIM-3D`'s do. Write each landing's ledger line by
[the five rules](../../design/MATURITY.md#what-a-landing-writes).

## Open questions

None for the owner.
