# NAVIGATION: characters find a way across the level, the same on every device

A game says who must find a way, and the engine answers where they can walk and how to get from one place to
another. The answer follows the level as it loads, changes and streams, and is the same bits on every device that
steps the same rules.

## The request

The owner's request of 9 December 2026, as the lead gave it to the planner: "decide what Thrum, as a modern and
powerful game engine, should provide for game AI, and what stays as stand-alone code in the forest valley showcase."
The research is in [the game AI record](../../design/research/GAME-AI-2026-12-09.md), and
[track 10 of the module list](../ARCHITECTURE.md#track-10-game-ai) holds the boundary between engine and game.
**The owner approves this design before any builder starts.** Every work package is parked until then.

## Purpose and scope

**Consumers.** The game SDK, whose [navigation entry](../GAME-SDK/DESIGN.md#navigation-and-path-queries) already
names `scene.navigation(Nav::agent(..))`, `path`, `next_corner` and `path_length`. [NPC](../NPC/DESIGN.md), which
follows paths and keeps crowds on walkable ground. FAUNA's herd, as the first scene to use it.

**What exists.** [SIM-3D](../SIM-3D/DESIGN.md) gives fixed collision built from a level's pieces (models' triangles,
a terrain's heights and boxes), the height of the ground, and a kinematic move with a step height and a slope
limit, all in [the rules profile](../SIM-2D/DESIGN.md#mechanisms). Opening a gate rebuilds only the gate. Nothing
answers "is there a way from here to there".

**Commissioned.** The mechanisms below, in a new crate `thrum-nav`, registered as a rule package, depending on
`thrum-core` and `thrum-sim3d` alone.

**Not built**, each a limit on what a builder may add:

- **No movement.** A path is advice. The game's movement rule asks SIM-3D's kinematic move to carry the body, as
  [C03](../../design/CONTRACTS.md#c03-authority-and-interaction-ordering--w1-and-p3p4p6) requires. Nothing here
  writes a transform.
- **No avoidance of moving things.** A moving body never enters the mesh. NPC's local avoidance and the kinematic
  move deal with it.
- **No flight or swimming volumes.** A flyer steers in open air with clearance queries, which is NPC's. A
  volumetric air mesh is not planned.
- **No GPU in the authoritative path.** Two devices' GPUs do not round alike, so mesh building and queries stay on
  the CPU in the profile's numbers. The GPU draws the overlay.
- **No dependency on a navigation crate.** A rule package is held to the profile, and the Rust ports lack tiles.
  Recast's method may be read and ported under its zlib licence, recorded in `docs/provenance/NAVIGATION.md`.

## What a consumer must be able to do

1. Declare a nav agent and get a mesh of everywhere that agent can stand.
2. Ask for the nearest standable point, a path, its next corner, its length and whether a place can be reached.
3. Follow a path with the kinematic move and arrive, without being stopped by ground the mesh called walkable.
4. Close or remove a gate and have every later answer respect it.
5. Do all of that in a level too large to build at once, and in a match where every machine must agree.
6. See the mesh and a path drawn over the level, on the Mac and in Chrome, to find out why a character went wrong.

## Mechanisms

### 1. The nav agent, and agreement with the kinematic move

A **nav agent** is the body a mesh is built for: radius, height, step height and steepest slope. They are the same
numbers the character's kinematic move is given, so "walkable" means "where the move can stand and travel". One
scene may declare several, and each gets its own mesh, because a deer and a rabbit fit through different gaps.

The promise a consumer relies on: a mover with the nav agent's settings that walks from corner to corner of a
returned path arrives. It is tested on named ground, not left as a general claim: a slope just under and just over
the limit, a step just under and just over the step height, a gap narrower and wider than the body, a ceiling
lower and higher than the body, and a ledge with a drop beside it.

The mesh is conservative. Within one cell of an edge it may leave out ground a mover could stand on. It never
includes ground the mover cannot reach from the rest of the mesh.

### 2. Tiles, built by voxelising collision

The level is cut into square **nav tiles** on a fixed grid. One tile's mesh is built in five steps, which are
Recast's, the method Unreal, Unity, Godot and O3DE all use:

1. Rasterise every collision triangle, terrain cell and box that reaches the tile into columns of solid spans on a
   grid of cells.
2. Mark the top of a span walkable when its slope is within the limit and the headroom above it fits the body, and
   join neighbours whose height difference is within the step.
3. Pull the walkable area back from every edge by the body's radius.
4. Partition what is left into regions and trace their outlines.
5. Turn the outlines into convex polygons with a height for each corner.

Every step works in integers on the cell grid and in the profile's numbers, so a tile is a pure function of three
things: the tile's place on the grid, the nav agent, and the collision pieces that reach its padded bounds. A tile
is built from a margin wider than itself, the radius plus a border, and only the part inside the tile is kept, so
two neighbours built at different times agree along their shared edge. Polygons that touch a shared edge are joined
by portals when both tiles are present.

A nav agent names the collision layers it walks on, as the SDK's entry shows. A scene may also add pieces that
only navigation sees, to keep walkers out of a place collision does not block, such as deep water.

The cell size is a fixed fraction of the nav agent's radius. It decides how narrow a gap the mesh can find and how
much a tile costs, so WP1 measures both on the named ground before it is fixed, and records the choice. It is part
of the rule-set identity, because it changes answers.

**Why this and not another.** A grid search over cells costs memory and path quality across a valley kilometres
wide. A walkability map made straight from terrain heights is cheaper and cannot hold a bridge, an overhang or a
model. Any-angle search needs the same polygon mesh first and solves a problem the funnel already handles well
enough. Voxelising collision accepts any level a game can build and is the one method with twenty years of shipped
use.

### 3. Tiles on demand, with readiness as world state

A small level builds every tile when its scene is entered, before the first tick, as its fixed collision is built.

A large level builds tiles around **interest**: entities the scene marks as needing navigation near them, each with
a radius. Tiles inside any radius are wanted. Wanted tiles wait in a queue ordered by distance from interest and
then by grid position. Each tick the queue advances by a fixed amount of work counted in cells rasterised, never in
time. So the tick on which a tile becomes usable is a function of world state alone, and every machine in a match
sees a tile appear on the same tick. Tiles within one tick's allowance are built side by side on the job graph and
joined in queue order.

A tile's bytes can also come from a store, keyed by the content identity of everything it is a function of plus the
builder's version. A stored tile saves the work. It does not change the tick the tile becomes usable or one bit of
it, so a machine with a warm store and a machine without agree. WP3 makes that store a cooked product under
[C05](../../design/CONTRACTS.md#c05-assets-streaming-and-retirement--f4-with-w2-v1-and-p7), so a shipped level
pays for no build on first visit.

A tile that leaves every radius by more than a margin is dropped. Its place in the store remains.

### 4. A level that changes

When a rule closes, opens or removes a piece of the level, every tile its bounds reach gets a new generation and
goes to the front of the queue. Until a changed tile is rebuilt it answers as absent: no path crosses it. So a path
is never offered across ground that has changed, and the cost is a short wait for a way that has just opened.

A path a character holds remembers the generation of each tile it crosses. Asking for its next corner after one of
them has changed reports the path stale, and the caller asks again. This is
[C03](../../design/CONTRACTS.md#c03-authority-and-interaction-ordering--w1-and-p3p4p6)'s rule for navigation
results, kept by construction.

### 5. Queries

All are read-only functions of the mesh as committed at the start of the tick, safe to call from many rules at
once, and each has a limit on the work it may do.

- **Nearest point.** The closest point on the mesh to a position, within the nav agent's own height above or
  below, as the SDK's entry says: a hovering craft and a hero in mid-jump ask from where they are.
- **Path.** A search over polygons from start to goal, ties broken by polygon identity, then a funnel pass that
  pulls the corridor into the corners a walker turns at. The answer is the corridor, the corners, the length and
  whether it is complete.
- **Long paths.** Each tile records which of its polygons are connected to which of its edges. Those components
  and the portals between them are a coarse graph of the whole built mesh. A long search first runs on the coarse
  graph from the goal backwards and uses that as its estimate, the way Factorio's does, so the fine search does not
  flood the valley to get round a lake.
- **Incomplete answers.** A search that reaches its work limit, or a goal beyond the built tiles, returns the best
  way towards the goal and says it is incomplete. The caller walks it and asks again.
- **Next corner, length, reachable, straight walk.** Cheap questions over an existing corridor or between two
  points, for a rule that runs every tick.
- **Boundary edges near a point.** The mesh's outer edges within a radius, which NPC gives to local avoidance so a
  crowd does not push its members off walkable ground.

### 6. Links, 2D levels and streamed worlds

Named now so that nothing built earlier closes them off. Each is a later work package.

- **Links.** A scene declares a jump, a drop or a ladder between two points. It joins two polygons with an edge
  that has a kind, and a walker that reaches one is told so its game can play the move.
- **2D levels.** A tile level is already a grid, so a 2D game gets the same queries over a grid graph, with no
  voxels. It waits for a 2D game that asks.
- **Streamed worlds.** Where [CONTENT-LOOP WP10](../CONTENT-LOOP/DESIGN.md#terrain-and-scenery-along-a-fast-route-wp10)
  streams terrain, a tile can be built only where collision is active, and a tile is closed before the collision
  under it retires.

### 7. Seeing it

A debug look draws the polygons, the portals, the tile grid with each tile's state, and any path asked for, over
the level in the running game, through the same route as the engine's other overlays, on the Mac and in Chrome. An
agent debugging a stuck character captures it with T2. It reads the mesh and changes nothing.

## Range

- **Levels.** From one room to the forest valley, inside SIM-3D's query domain of 32,768 units from the origin.
- **Nav agents.** Radius from a rabbit's to a large animal's. The smallest radius sets the cell size and so the
  cost, which WP1 measures.
- **Population.** V1's representative scene has 1,000 to 2,000 movers. NPC decides how often each asks. This
  module's cost per query and per tile is measured in WP1 and WP2 and kept as a tripwire record.

No number in this design is a budget. Where one is needed (cells per tick, the search limit, the cell fraction) the
work package that needs it measures first and records what it chose and why.

## Hardware

Tile building and batches of queries run on every performance core through the engine's job graph, joined in a
fixed order. Rasterising into integer spans is written to vectorise. The store means a shipped game seldom builds
at all. The GPU is left out of the authoritative path on purpose, for the reason given under "Not built".

## Interfaces

**Provided.**

| Interface | To | What it is |
|---|---|---|
| **The nav build** | `GAME-SDK` | Nav agents, tiles from a fixed level's pieces, interest, the per-tick allowance, generations |
| **The queries** | `GAME-SDK`, `NPC` | Mechanism 5, each with its work limit and its counts of work done |
| **The nav tile product** | `CONTENT-LOOP`, from WP3 | The byte form of a tile and the identity it is stored under |
| **The debug look** | `GAME-SDK`, tools | Mechanism 7 |
| **The conformance command** | builders, reviewers | `scripts/nav_conformance.py`, which reproduces the retained vectors on a target, as SIM-3D's does |

Results are promised equal across devices for one build of one rule set, as SIM-3D's are, and not across engine
versions.

**Used.** SIM-3D's fixed level, its pieces and their rebuild, the ground height and the kinematic move, as they
are. The rules profile as SIM-2D left it. No contract's text changes: C03 already says navigation results carry
generations and are refused when stale, and C05 already governs a cooked product.

**For `GAME-SDK`'s planner.** The SDK's entry stands as written. Its `scene.navigation(..)` is the nav build, its
`Level3d::path`, `next_corner` and `path_length` are the queries, and an incomplete or stale answer needs a name in
the SDK that this design does not choose. The SDK's work package for it is named in
[track 10](../ARCHITECTURE.md#track-10-game-ai).

## Risks

- **The mesh and the move disagree at an edge.** Then a character stalls on a path the mesh offered. Mechanism 1's
  named ground is the test, and the conservative rule decides every doubtful cell against walkability.
- **A tile costs more than a tick can spare.** Then the allowance is small and tiles arrive slowly around fast
  interest. WP2 measures it on the valley, and the store removes it for shipped levels.
- **Voxel steps show in paths.** Corners hug cell-sized notches. The funnel hides most of it, and WP2's inspection
  looks for it.
