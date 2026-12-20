# LIGHT-BAKING: optional baked lighting, made apart from the game

20 December 2026. [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) ·
[the brief](../../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md#dynamic-baked-and-hybrid-lighting), whose labels
I1 to I16 the work packages carry. C04, C05, C07 and C08 in [CONTRACTS](../../design/CONTRACTS.md) and
[the lighting decision](../../design/decisions/LIGHTING-AND-CAMERA.md) as amended bind it.

## The request

The owner, in chat on 20 December 2026: "Yes, let's get baked and hybrid lighting into the plan as well.
Dynamic by default and let the agents bake where it makes sense. I don't want baking to slow down the
development experience at all." [Decision 12](../VISION.md#decisions): "Dynamic lighting by default. Support
baked and hybrid lighting as optional optimisations. Agents may prepare them where they help. Starting,
editing, reloading, testing, capturing and playing a game must never wait for lighting to bake. Foreground
work takes priority over every bake."

## Purpose and scope

An agent that has profiled a scene with dynamic light may ask for a bake of the parts that do not change,
compare it with the dynamic scene and keep it only where it wins. The designer keeps editing and playing
the whole time. A game that never asks has none of this in its build, its cook or its frame.

**Consumers.** `LIGHTING`, which samples the products at run time (its WP10 to WP13). `CONTENT-LOOP`, which
lays out lightmap coordinates (its WP26) and later streams the products. Agents, through the tool (WP6).
`BENCHMARKS`, which measures that iteration is no slower (its WP3 and WP7).

**What exists.** `LIGHTING`'s dynamic methods, being built.
`CONTENT-LOOP`'s cook store, where a product is keyed by everything that made it.

**Commissioned.** A new crate, `thrum-lightbake`: a library and a worker program. Nothing depends on it.

**Not built:**

- **No bake that anything waits for.** No bake starts on save, build, cook, test, export, capture or a
  headless run. Only an explicit request starts one.
- **No baker in a game.** A shipped game has no baker and bakes nothing while it runs. A product that is
  missing or does not match is replaced by the scene's prepared dynamic lighting.
- **No upload and no paid job.** A worker on another machine is optional and provisioned by hand.
- **No inference of what is static.** Only declared mobility makes a thing eligible. A thing that stood
  still for a frame is not static, and a closed door that can open is a changing occluder.
- **No baked specular.** What depends on the view stays live.

## Mechanisms

### 1. The worker is another process, and nothing joins it (WP1)

A bake is a **bake job**: a worker process started for one immutable **scene snapshot**, with its own
scratch folder and a byte allowance, at the lowest scheduling priority the platform has. The requester gets
a job reference at once and reads status from the job's own record. It holds no handle it would wait on,
no lock the worker could keep, and no pipe the worker could fill.

- **Foreground progress after a request.** A status request reads the last available record once.
  Edits, reloads and play proceed with the prepared dynamic answer wherever an activated, matching
  product is unavailable. No foreground action polls, sleeps or waits even to a deadline for status,
  publication, cancellation or exit. Reaping the worker and cleaning up run off the foreground path.
- **The snapshot** is a copy by content hash of everything the bake reads: geometry, transforms, lightmap
  coordinates, materials, lights, environment, settings and the solver's version. Its hash is the job's
  **lighting revision**. An edit after the request does not reach the worker.
- **Products go to their own store**, beside the cook store and never inside it, so the worker never takes
  the cook store's lock. A product is published by one atomic rename, complete or not at all, under its
  lighting revision.
- **A late result is refused twice**: when it is published, if a newer request has replaced its revision,
  and when it would be activated, if the scene's lighting revision is not the product's.
- **The queue is one running and one pending for a scene.** A new request replaces the pending one. Cancel
  marks the job and ends the worker, and the caller does not wait for it to end.
- **Yielding.** The worker runs in bounded chunks and checks a foreground signal between them: input, a
  save, a compile, a cook, a simulation, a capture or measured resource pressure pauses it. Where a device
  cannot keep the worker from slowing the foreground, measured by `BENCHMARKS` WP3, local baking stays off
  on that device.
- **A crash, a stall or a full scratch folder** fails that job with its reason. Scratch is removed by the
  next request or by the tool's own cleanup, never by a game or a cook.

WP1 builds this with a controlled worker that does no light transport, so every failure can be forced.
With the worker stopped by a signal, an ordinary cook, a headless run with a reload, a capture and the
requester's exit all complete. WP1.3 traces those paths through the job service and its callers to catch
even a bounded wait that would let the run finish. `BENCHMARKS` measures contention separately.

### 2. What a bake may cover, and the coverage record (WP2)

A **coverage record** travels with every product. It lists, for each receiver, which sources' direct
diffuse and indirect diffuse terms the product holds, and which transport paths it followed. Eligibility
is read from what the scene declares: a source's and a receiver's mobility, scripted and procedural change,
whether a thing can break, emissive materials, and geometry that light passes on its way. An unknown is
dynamic. The record is what lets [`LIGHTING`](../LIGHTING/DESIGN.md#baked-and-hybrid-lighting-wp10-to-wp13)
answer each contribution once: a covered term is read from the product and not gathered live, and where a
receiver's terms cannot be split cleanly, the receiver stays wholly dynamic.

WP2 also writes the reference: a small room with a fixed lamp, a moving lamp, a lamp turned off and two
lamps that overlap, with each lamp's direct and indirect diffuse contribution at fixed sample points
computed on the CPU. `LIGHTING`'s run-time composition is later tested against the same room: each lamp
alone, both together, a moving occluder and all lights off.

### 3. Lightmaps and probes (WP3 and WP4)

Both products use the worker's own CPU path tracer. Once per snapshot it builds a bounding volume
hierarchy over each distinct mesh's triangles and one over the transformed instances. It includes
occluders outside the lightmap charts and the camera view. Missing geometry fails the job. A closest
hit identifies the instance, triangle, face and barycentric coordinates, so the worker can recover the
world position, normal, material UVs and material from the snapshot. A segment query against the same
geometry tests visibility to a sampled source. Neither query depends on frame residency or live shading.

From a texel's surface point or a probe, sample fixed lamps and emissive surfaces by source identity
and test visibility. Continue along sampled directions for several diffuse bounces, weighting each
by the hit material's diffuse reflectance and sampling the sources again at each bounce. Count emission
only through those source samples, even when a continuation ray hits the panel. Credit each source's
visible contribution as direct at the starting point and indirect after a bounce, retaining only terms
eligible under WP2. The receiver's own material response stays with `LIGHTING`. With the Sun down in I4,
the panel lights the coloured wall and the reflected colour reaches the corner under the panel's identity.
No live indirect answer enters the product.

Trace in bounded chunks with reusable scratch. Work scales with sample points, samples per point and
bounces. The acceleration structures are shared across chunks and the game pays no tracing cost for them.

- **Lightmaps** are directional: each texel holds irradiance as low-order spherical harmonics, so a normal
  map still shades. The sample count is a setting. Denoising stays inside each chart.
- **Baked probes** are irradiance probes placed in walkable space and refined where light changes, each
  with a validity and how far it sees, so a moving thing reads light without leaking through a wall, as
  Unity's adaptive probe volumes do. They are an alternative sample for the same term
  [`LIGHTING`'s probe volume](../LIGHTING/DESIGN.md#the-probe-volume-wp2-and-wp5-in-chrome) answers live.

Each is compared with a high-sample reference of the same scene as a diagnostic, and judged by a reviewer
for seams, leaks and lost contact detail.

### 4. Rebuilding what changed (WP5)

The snapshot records which charts and probes each source, occluder and surface can reach, as a dependency
graph. An edit invalidates every product its change can reach, through neighbouring rooms too. Where the
bound is uncertain, more is discarded, up to the whole bake. An incremental rebuild is compared with a
cold one of the same scene.

### 5. Agents ask through the tool (WP6)

The tool and MCP gain: eligibility with reasons, a plan with expected storage, request, status, cancel,
inspection, and staged comparison, activation and rollback of a product. Request returns the job
reference at once. The effective mode and why a bake was skipped are always readable. Activation is a
separate, reversible act: a finished candidate never becomes the scene's lighting by finishing.

## Range and proof

The three scenes of [the vision](../VISION.md#lighting-without-waiting) are the range: a gallery edited
while a bake is stalled, a tavern with fixed lamps and a carried torch, a streamed village where a wall
breaks. WP1's forced failures are a stall, a crash, an exhausted allowance, a superseded request and a
burst of five. Visual work is judged whole first, against the dynamic scene at the same views, ticks and
exposure. Any wait on a bake is a failure, with no tolerance.

## Interfaces

**Provided.**

| Interface | To | What it is |
|---|---|---|
| **Bake jobs** | The tool (WP6), `BENCHMARKS` | Mechanism 1: request, job reference, status, cancel |
| **Bake products and their coverage records** | `LIGHTING`, `CONTENT-LOOP` | Mechanisms 2 and 3: directional lightmaps and baked probes, each bound to a lighting revision |
| **The reference room** | `LIGHTING` | Mechanism 2's per-lamp contributions, as test data |

**Used.** `CONTENT-LOOP`'s content hashes and its lightmap layout.
`LIGHTING`'s scene and light descriptions. `GAME-SDK`'s command table for WP6. C05 and C08 gain the lines
that [track 15](../ARCHITECTURE.md#seam-rulings-for-track-15) records.

## Risks

- **A worker slows the foreground through a shared device**, the GPU above all. That is why isolation is
  measured before any local automatic schedule, and why off is the fallback.
- **The split of contributions cannot be made for a receiver.** It stays dynamic, and the plan says so.
- **Invalidation misses a path.** A stale product would light a changed room. The activation check and a
  conservative bound guard it, and WP5 tests a wall that blocks bounce into a second room.

## Proof and builder handoff

Register the crate in `.config/architecture.toml` with no dependant. The guard that nothing depends on it
stays in the tree from WP1. Write each landing's ledger line by
[the five rules](../../design/MATURITY.md#what-a-landing-writes).

## Open questions

Under [decision 98](../ARCHITECTURE.md#owner-decisions), only the owner can enable local automatic
baking for a device. It stays off unless `BENCHMARKS` WP3 (I9, controlled worker) and WP7 (I13, real
worker and product activation) show that editing there remains as fast as with baking disabled.
Those results establish eligibility only. Saving never starts a bake.
