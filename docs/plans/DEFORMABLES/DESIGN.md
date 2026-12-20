# DEFORMABLES: ropes, cloth and soft bodies that step with the world

20 December 2026. [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) ·
[the brief](../../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md#deformable-bodies-and-destruction), whose labels
H18 to H22 the work packages carry. C02, C03, C09 and C10 in [CONTRACTS](../../design/CONTRACTS.md) and
[the performance policy](../../design/AI-PERFORMANCE.md#performance-investment-from-the-first-design) bind
it.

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
`thrum-core` and `thrum-sim3d`, and on `thrum-dynamics3d` from WP2.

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
| **Authoritative** | In the tick, as a rule the game places | The rules profile's | World state: particle positions and velocities, each constraint's multiplier where the next tick needs it, pins and cuts. In the digest, the undo journal and a baseline | Anything a rule, a query or a match reads: a rope that holds a load, a soft body something stands on |
| **Presentation** | Between ticks, from the published ticks | Any | Frame state, rebuilt after a cut or a seek | A cape, a banner, hair: what no rule reads |

A deformable is made on one tier and stays there. A lower visual quality may thin a presentation
deformable or drop it. It never changes an authoritative one, so game-visible state is the same at every
quality.

### 3. Meeting the level and bodies (WP1 to WP4)

A particle has a radius and is kept outside `SIM-3D`'s fixed collision by a contact constraint found with
its queries. Against a rigid body the contact is two-way on the authoritative tier: the particle is pushed
out, and the impulse that did it is given to the body once, through
[`DYNAMICS-3D`'s force at a point](../DYNAMICS-3D/DESIGN.md#interfaces), before that module's step of the
same tick. One order holds for every scene: forces from deformables are computed from the state at the
tick's start, the rigid step runs, then the deformables step against the bodies' new poses. That is C03's
"derive forces from a stated state, integrate, publish": no solve crosses the two modules within a tick.
Cloth meets itself through particle contacts between particles that are not neighbours, found with a
spatial hash rebuilt each sub-step.

### 4. Ropes, cloth and volumes

- **A rope** (WP2) is a chain of distance constraints with a bend limit. An end is free, pinned to a point
  or pinned to a body. Tension reaches both ends once. A cut at a particle leaves two ropes, each with the
  momentum its particles had.
- **Cloth** (WP3) is distance, bend and pin constraints over a triangle mesh. Wind is the world's wind
  field as a force on each triangle by its area and facing. A cape's pins follow the bones `ANIMATION`
  evaluated for the frame.
- **A soft body** (WP4) is a tetrahedral mesh with a distance constraint on each edge and a volume
  constraint on each tetrahedron. A tetrahedron that would invert is refused when it is built and reported
  when it happens. The drawn surface, its normals and its bounds follow the particles.

## Range and proof

WP1's three fixtures set the pattern: a pinned strand, a hanging patch and a compressed volume, against
fixed obstacles. Each is run at 1, 2, 4, 8 and 16 sub-steps, and the stretch, bend and volume error at each
is the record that the documented default is chosen from. The bounds the items hold are tripwires for a
collapse, set wide of what small-step solvers achieve, and the record is the baseline. Each fixture also
proves stable identities, a pause, a restore taken mid-motion, a reversed build order and the three
targets. Later work packages add their own worst case to the same set.

How it looks, folds and hangs is judged in motion by a reviewer from WP3, against a shipped game named in
that work package. Costs are taken at 1,000 and 10,000 particles as baselines.

## Interfaces

**Provided.**

| Interface | To | What it is |
|---|---|---|
| **Deformables on the authoritative tier** | `GAME-SDK` | A rope, a cloth and a soft body as world state, stepped by a rule the game places after the rigid step |
| **Deformables on the presentation tier** | `GAME-SDK`, `ANIMATION` | The same model advanced from published ticks, pinned to evaluated bones or entities |
| **Constraint error and cost** | Agents, through the SDK's inspection | Per deformable: worst stretch, bend and volume error this tick, particles, constraints and sub-steps |

**Used.** The rules profile and the world. `SIM-3D`'s queries and fixed collision. `DYNAMICS-3D`'s bodies,
joints and force at a point. `ANIMATION`'s evaluated pose. The world's wind as `ENVIRONMENT` publishes it.
No contract's text changes.

## Risks

- **Coupling order shows as lag**: a load on a rope sags a tick late. It is bounded by one tick and
  measured in WP2. A joint solve across the two modules is the alternative, and C03 asks for a declared
  solver before one is built.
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
