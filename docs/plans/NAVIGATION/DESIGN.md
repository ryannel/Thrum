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

**Commissioned.** The mechanisms below, in three places:

- `thrum-nav`, a new crate registered as a rule package, depending on `thrum-core` and `thrum-sim3d` alone until
  WP6 adds `thrum-sim2d` for 2D levels. It holds the nav build, the nav state, the queries, the nav links, the
  tile's byte form and identity, and the overlay's geometry (mechanisms 1 to 10).
- `thrum-nav-overlay`, a new crate that is not a rule package, depending on `thrum-nav` and `thrum-render`. It
  holds the one GPU pass that draws the navigation overlay (mechanism 7). WP2 builds it.
- A read-only reading of the fixed level inside `crates/thrum-sim3d`, which
  [track 10's seam ruling](../ARCHITECTURE.md#seam-rulings-for-track-10) allows WP1 to add (mechanism 2).
- The nav tile product, a new product kind in `crates/thrum-asset`, and the nav cook that writes it, in
  `crates/thrum-cook`, which the same seam ruling gives to this module's own work package. WP3 builds both
  (mechanism 8).

**Not built**, each a limit on what a builder may add:

- **No movement.** A path is advice. The game's movement rule asks SIM-3D's kinematic move to carry the body, as
  [C03](../../design/CONTRACTS.md#c03-authority-and-interaction-ordering--w1-and-p3p4p6) requires. Nothing here
  writes a transform.
- **No avoidance of moving things.** A moving body never enters the mesh. NPC's local avoidance and the kinematic
  move deal with it.
- **No flight or swimming volumes.** A flyer steers in open air with clearance queries, which is NPC's. A
  volumetric air mesh is not planned.
- **No GPU in the authoritative path.** Two devices' GPUs do not round alike, so mesh building and queries stay on
  the CPU in the profile's numbers. The GPU draws the navigation overlay.
- **No link the engine finds for itself.** A nav link is declared by the scene. Finding where a character could
  jump needs to know what its jump can do, which is the game's.
- **No 2D level with gravity.** A 2D level is navigated in its plane, as a top-down game's is. A side-on level,
  where a character falls and jumps, is not covered.
- **No request for a region.** In a streamed world navigation follows the collision that is active. It never asks
  for a region to be loaded or kept.
- **No dependency on a navigation crate.** A rule package is held to the profile, and the Rust ports lack tiles.
  Recast's method may be read and ported under its zlib licence, recorded in `docs/provenance/NAVIGATION.md`.

## What a consumer must be able to do

1. Declare a nav agent and get a mesh of everywhere that agent can stand.
2. Ask for the nearest standable point, a path, its next corner, its length and whether a place can be reached.
3. Follow a path with the kinematic move and arrive, without being stopped by ground the mesh called walkable.
4. Close or remove a gate and have every later answer respect it.
5. Do all of that in a level too large to build at once, and in a match where every machine must agree.
6. See the mesh and a path drawn over the level, on the Mac and in Chrome, to find out why a character went wrong.
7. Ship a level whose first visit builds no tile, from one cook for every device.
8. Declare a jump, a drop or a ladder and have paths take it, with the walker told so its game can play the move.
9. Do all of that where terrain streams in and out round a fast traveller.
10. Ask the same questions of a 2D level walked in its plane.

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
2. Mark the top of a span walkable when its slope is within the limit and the headroom above it fits the body.
   Join two neighbours whose height difference is within the step only when the lower ceiling of the two is at
   least the body's height above the lower floor lifted by the whole step height. SIM-3D's kinematic move lifts a
   mover by the whole step height before it crosses onto a step, so a step under a low lintel that the move
   refuses is not joined.
3. Pull the walkable area back from every edge by the body's radius.
4. Partition what is left into regions and trace their outlines.
5. Turn the outlines into convex polygons with a height for each corner.

Every step works in integers on the cell grid and in the profile's numbers, so a tile is a pure function of three
things: the tile's place on the grid, the nav agent, and the collision that reaches its padded bounds, which is
its tile input, defined below. A tile's **padded bounds** are its square widened on every side by the nav agent's
radius plus a border. A tile is
built from its padded bounds and only the part inside the tile is kept, so two neighbours built at different times
agree along their shared edge. Polygons that touch a shared edge are joined by portals when both tiles are present.

**Reading the fixed level.** Step 1 needs the level's placed triangles, terrain cells and boxes, and mechanism 4
needs each piece's bounds. SIM-3D's public queries return contacts and never geometry, and rays cast down cell
centres miss vertical walls and thin ones. So WP1 adds two read-only things to `crates/thrum-sim3d`, under
track 10's seam ruling: a visitor on the fixed level that gives every primitive reaching a box, for chosen layers,
in a fixed order, as its placed triangle, terrain cell or box; and a piece's world bounds and layer. A primitive
reaches a box when its own bounds do: the visitor tests each primitive's bounds against the box as they are, on
all three axes and with no tolerance, in the profile's numbers. It gives every primitive whose bounds reach the
box, once, and none whose bounds miss it. SIM-3D's index widens what it tests by a tolerance and finds terrain
cells by their ground position alone, so the visitor narrows what the index finds to that set and never passes
the index's candidates on as they come. Both read what the fixed level already holds. No existing SIM-3D function, result or retained vector changes, and SIM-3D's
own tests stay as they are. `thrum-nav` keeps no second copy of a level's geometry and takes no geometry from
anywhere else.

**The tile input.** A tile's **tile input** is the primitives whose own bounds reach the padded bounds, tested
against those bounds as they are, with no tolerance, in the profile's numbers, put in an order of their own.
In 3D that set is exactly what the visitor gives for the padded bounds. The visitor's order is not kept: it
comes from SIM-3D's index, which is built over the whole level, so it can change when a piece far from the
tile moves, arrives or leaves. The tile input's order depends on the primitives' own values alone: the kind,
every number of the placed triangle, terrain cell or box, and whether only navigation sees it. The visitor's
order, a piece's place in the level's list and a piece's name are never part of it. A zero is one value
whatever its sign, in the order and in every digest made from the tile input. Two primitives equal in every
value are interchangeable.

The rasterising of step 1 above, the admitted cost of mechanism 3 and the tile identity of mechanism 8 all work
from the tile input and from nothing else of the level. So a tile's bytes, cost and identity do not change when
anything outside its padded bounds does, however the index is rebuilt.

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

A large level builds tiles around **points of interest**: entities the scene marks as needing navigation near
them, each with a radius. Tiles inside any radius are wanted. Wanted tiles wait in a queue ordered by distance from
the nearest point of interest and then by grid position.

**Admitted cost.** The queue is charged in a unit known before any tile is built. A tile's **admitted cost** is a
whole number worked out when the tile is queued, from the level alone: the grid columns in its padded bounds, plus,
for each primitive of its tile input (mechanism 2), the columns that primitive's bounds cover. It is never the count of cells a
build went on to rasterise, because that is unknown until the build ends and is not known at all when the bytes
come from a store. The queue keeps a credit. Each tick the credit grows by the per-tick allowance, and while the
tile at the front costs no more than the credit, that tile is admitted and the credit falls by its cost. A tile
that costs more than one tick's allowance waits at the front while the credit grows. The credit returns to zero
when the queue empties. A tile is usable from the tick after the one that admitted it.

So the tick on which a tile becomes usable is a function of world state alone, and every machine in a match sees a
tile appear on the same tick, whatever its worker count and whatever its store holds. The tiles admitted in one
tick are built side by side on the job graph and joined in queue order. A machine may begin building a queued tile
before it is admitted, to spread the work, and that changes no answer: work admitted decides when a tile is
usable, and work executed decides only where the time goes.

**Nav state and the tile cache.** What navigation holds across ticks is in two parts, kept apart.

- The **nav state** is authority state. For each nav agent it holds the usable tiles, each tile's generation, the
  queue in its order and the credit. It is a few whole numbers for each tile and no geometry. It is a resource of
  the rule package, encoded and decoded with the rest of the world's state through the profile's `StateEncode` and
  `StateDecode`, so it is in every tick's world digest, and a rewind restores it with the rest of the history
  state. A tile that became usable, changed generation or was dropped in a tick that is rewound is as it was
  before that tick.
- The **tile cache** is derived state: the bytes of built tiles, each under the content identity of everything it
  is a function of plus the builder's version. Like SIM-3D's indexes, it is in no digest and no undo journal, and
  a rewind leaves it alone. A tile the nav state calls usable whose bytes the cache lacks, as after a rewind or on
  a machine that joined from a snapshot, is built before the tick's first query, outside the allowance, and that
  changes no answer because the bytes are a pure function of the identity.

A tile's bytes can also come from a store, under the same identity. A stored tile saves the work. It does not
change the tick the tile becomes usable or one bit of it, so a machine with a warm store and a machine without
agree. The nav build is handed its store by the host, as the **tile store**: something that returns the bytes
held under an identity, or nothing. WP2 builds that seam with a store held in memory. WP3 puts the game's cooked
store behind it ([mechanism 8](#8-the-cooked-tile-store)), so a shipped level pays for no build on first visit.

A tile that leaves every radius by more than a margin is dropped from the nav state. Its bytes may stay in the
cache and the store.

### 4. A level that changes

When a rule closes, opens or removes a piece of the level, every tile whose padded bounds the piece's bounds reach
gets a new generation and goes to the front of the queue. The padded bounds decide it, not the tile's own square,
because a tile is a function of everything inside its padded bounds: a gate just across a tile's edge still pulls
that tile's walkable ground back by the body's radius. Until a changed tile is usable again it answers as
absent: no path crosses it. So a path is never offered across ground that has changed, and the cost is a short
wait for a way that has just opened.

A path a character holds remembers the generation of each tile it crosses. Asking for its next corner after one of
them has changed reports the path stale, and the caller asks again. This is
[C03](../../design/CONTRACTS.md#c03-authority-and-interaction-ordering--w1-and-p3p4p6)'s rule for navigation
results, kept by construction.

### 5. Queries

All are read-only functions of the mesh as committed at the start of the tick, safe to call from many rules at
once, and each has a limit on the work it may do.

- **Nearest point.** The closest point on the mesh to a position, no further than the nav agent's own height
  above or below it and no further than that same distance from it across the ground, as the SDK's entry says: a
  hovering craft and a hero in mid-jump ask from where they are, and a question asked over a chasm is not answered
  from a far ledge.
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

### 6. Nav links

A **nav link** is a way between two places that the mesh does not join and that a character crosses by a move of
its game's own: a jump over a gap, a drop from a ledge, a ladder. A scene declares each with its level: two ends,
a kind, whether it is taken one way or both, a cost, and the nav agents that may take it. The kind is a number
the game chooses, which the engine carries and never reads. The cost is a distance in the units of a path's
length, and it is the straight distance between the ends unless the scene gives another.

- **Attaching.** Each end is put on the nearest point of the nav agent's mesh, by mechanism 5's rule. A link is
  usable while it is open, both its ends attach and the tiles they attach to are usable. Otherwise no path takes
  it. Links are kept apart from a tile's bytes and are attached as tiles are joined, in queue order. So a tile
  stays a pure function of collision, adding a link changes no tile's identity in the store, and a link becomes
  usable on the same tick on every machine. An end with no nearest point leaves the link unattached, and the
  overlay geometry says which end.
- **Searching.** A usable link is an edge between the polygons its ends lie in, at its cost, in the direction
  declared. The path search, reachable, path length and the coarse graph of mechanism 5 all count it. A straight
  walk never crosses one.
- **Following.** In a path's corners a link is two corners in a row, its near end and its far end. Next corner
  says when the corner ahead is a link's far end and gives the link's kind, and the game makes the move. Nothing
  here moves the body. A character part of the way along a link may be off the mesh, so its game finishes the
  move it began and asks again from the far end.
- **Closing.** A rule may close and open a link, as it does a gate. Whether each link is open, and a generation
  that rises with each change, are in the nav state, so they are in every tick's world digest and a rewind
  restores them. A held path remembers the generation of each link it takes and reports stale once one changes.

### 7. Seeing it

The **navigation overlay** draws the polygons, the portals, the tile grid with each tile's state, the nav links
with their direction and state from WP4, and any path asked for, over the level in the running game, on the Mac and in Chrome. An agent debugging a stuck character
captures it with T2. It reads the mesh and changes nothing.

It is made in two crates, because a rule package may not depend on the renderer or use the GPU's numbers, the game
SDK may not reach into the proving ground, and the SDK built without drawing may not pull the renderer in.

- `thrum-nav` gives the **overlay geometry**: the polygons, portals, tile squares with their states, nav links
  and a path's corners, as plain lists in the profile's numbers. A headless test or tool can read it with no GPU.
- `thrum-nav-overlay` turns that geometry into one pass drawn after the opaque scene, through `thrum-render`'s
  scene contributions, as the water and cloud crates sit beside their models. It is the only renderer of the
  overlay. The proving ground uses it in WP2, and the game SDK takes the same crate behind its rendered feature
  in GAME-SDK WP35, so `thrum` built without drawing depends on `thrum-nav` alone.

### 8. The cooked tile store

Mechanism 3 lets a tile's bytes come from a store. WP3 makes that store the game's cooked store under
[C05](../../design/CONTRACTS.md#c05-assets-streaming-and-retirement--f4-with-w2-v1-and-p7), which keeps cooking
apart from loading and has a product hash its actual inputs.

- **Tile identity.** A digest of everything the tile is a function of: its place on the grid, every number of the
  nav agent with its layers and cell size, each primitive of the tile input in the tile input's order
  (mechanism 2), with the pieces only navigation sees among them, and the builder's version. It is worked out
  from the level without building the tile, and it is the same bits on every device. Because the tile input
  leaves out everything beyond the padded bounds and has its own order, moving one piece changes the identity
  of no tile but those whose padded bounds a primitive of it reached or now reaches.
- **The nav tile product.** A new product kind in `thrum-asset`: the tile's bytes, named by the tile's identity,
  in one portable form. A tile is the same bytes on every device, so one cook serves the Mac, Chrome and the
  iPhone.
- **The nav cook.** An authoring step in `thrum-cook` takes a fixed level and its nav agents, builds each tile
  with `thrum-nav` and writes the products into the cooked store beside the game's others. A level is assembled
  in code, so the game's own cook step hands the cook the assembled level, and the cook reads no source file. A
  tile whose identity the store already holds is not built again, so a cook after an edit builds only the tiles
  the edit reaches. A cook may be handed a level in more than one state, such as a gate open and closed, and the
  store then holds the tiles of both.
- **Sharing the store with source cooks.** `thrum-cook`'s cooker publishes, each time it cooks, a manifest of
  the products its source files give. A nav tile product has no source file. So the cooker carries every nav
  tile product of the published manifest into each manifest it publishes: on a cook, on each cycle of a watch,
  and after it reopens the store. The nav cook carries the source products the same way. Only the nav cook adds
  a nav tile product, and a source cook with nothing changed still publishes nothing. Nothing in this plan
  removes a nav tile product from a store. A store cooked afresh holds only the tiles of its levels.
- **Reading.** `thrum-nav` depends on neither `thrum-asset` nor `thrum-cook`. The game connects the cooked store
  to the nav build's tile store, as it connects residency's handles. The nav build asks for a tile's bytes when
  the tile is queued, and for every tile of a small level when its scene is entered, and it uses what has arrived
  by the first query of the tick on which the tile is usable. What has not arrived is built, as a tile missing
  from the cache is.
- **Refusing.** Bytes from a store are input from outside. Decoding checks every length and index before it is
  used, and refuses bytes that are cut short, that come from another builder's version, that carry another tile's
  identity, or whose polygons or portals point outside the tile. A refused tile is built instead and the refusal
  is counted. No bytes a store returns can change an answer that a correct build would give, stop a tick or
  panic.
- **No switch.** A nav tile product is not a reader of a publication under
  [CONTENT-LOOP's rule](../CONTENT-LOOP/DESIGN.md#one-publication-one-switch-wp1-wp2). A tile is looked up by
  identity and an identity's bytes never change, so a store that publishes a new generation while the game runs
  changes no answer. A level edited while it runs has new identities for the tiles the edit reaches, and they
  are built, or come from the store once the cook has run again.

The nav build counts, for each nav agent, the tiles it took from the store, the tiles it built and the tiles it
refused. The counts are not world state and are in no digest.

### 9. Streamed worlds

Where [CONTENT-LOOP WP10](../CONTENT-LOOP/DESIGN.md#terrain-and-scenery-along-a-fast-route-wp10) streams a level
in regions, the fixed level holds the collision of the active regions only. Under C05 that module's region
activation admits a region's collision at a tick boundary and records the tick on the game timeline, and on the
way out it closes entry to a region before the region's collision retires. Navigation follows those events.

- **A tile is a function of the active collision.** Mechanism 2 holds as written, where "the collision pieces
  that reach its padded bounds" are those active on that tick. A tile at the edge of the active world ends a
  body's radius short of the edge, as it does at any drop. A tile whose tile input is the same with some
  regions active as with all of them has one identity in both, so a store cooked from the whole route serves
  it.
- **Admission is a change to the level.** On the tick a region is admitted, each tile whose padded bounds the
  region's pieces reach gets a new generation and goes to the front of the queue, by mechanism 4. Admission is
  world state, so this happens on the same tick on every machine, and a rewind across an admission restores the
  nav state with the rest.
- **Closing comes first.** From the tick a region's entry closes, its pieces count as gone for navigation, though
  they still hold up any body that stands on them. The tiles that reach them change as in mechanism 4. So held
  paths across them report stale, no new path enters, and no usable tile ever lies over collision that is
  retiring or has retired.
- **Nothing is pinned.** C05 lets a navigation traversal pin a region's products. This module holds no pin,
  because a path is advice. The floor under a body is pinned by its swept support, which is CONTENT-LOOP's and
  SIM-3D's.

One statement covers all four, and WP5 tests it: on every tick, each usable tile equals a fresh build from the
collision that is active and not closing on that tick.

The cost is mechanism 4's wait. A tile that stood at the edge is absent for at least one tick when the region
beside it is admitted. Regions are admitted ahead of the movers that need them, so edge tiles are normally ahead
of walkers too. WP5 records the wait on WP10's route at both of its speeds, with the cooked store and without.

### 10. 2D levels

A 2D level walked in its plane gets the same nav state, queries, nav links, tile store and overlay geometry. Only
the start of a tile's build differs, because there is one layer and no height.

- **The nav agent** is a radius alone.
- **The build.** SIM-2D's fixed collision is a list of boxes, circles and capsules with an index over their
  bounds. The 2D build asks that index for the shapes near a tile's padded bounds and reads each from the same
  list the level's collision was built from. That index too is built over the whole level, and it widens a
  question by a tolerance that grows with the level's largest coordinate. So the tile input is made as in
  mechanism 2: only the shapes whose own bounds reach the padded bounds, tested with no tolerance, in an order
  that depends on each shape's kind and numbers alone and never on the index's order or the shape's place in
  the list. The build marks the cells those shapes cover on a flat grid whose cell is the same fixed fraction
  of the radius as in 3D. Steps 3 to 5 of mechanism 2 then run as they are. SIM-2D does not change.
- **Agreement with SIM-2D.** Each leg of a returned path, swept through SIM-2D's fixed collision as a circle of
  the nav agent's radius less one cell, touches nothing.
- **Nearest point** looks no further than the body's width, twice the radius, from the position asked.
- **A level that changes.** SIM-2D's fixed collision is replaced whole when a gate changes. The host names the
  shapes that changed, and the tiles whose padded bounds their bounds reach get a new generation, as in
  mechanism 4.

The overlay geometry of a 2D level lies in the level's plane. Drawing it over a 2D game waits for the 2D game
that asks, with the SDK's work package that gives that game navigation.

## Range

- **Levels.** From one room to the forest valley, inside SIM-3D's query domain of 32,768 units from the origin.
- **2D levels.** Any level SIM-2D's fixed collision holds, walked in its plane.
- **Nav links.** As many as a scene declares. A link costs the search one more edge, so no count is set.
- **Nav agents.** Radius from a rabbit's to a large animal's. The smallest radius sets the cell size and so the
  cost, which WP1 measures.
- **Population.** V1's representative scene has 1,000 to 2,000 movers. NPC decides how often each asks. This
  module's cost per query and per tile is measured in WP1 and WP2 and kept as a tripwire record.

No number in this design is a budget. Where one is needed (the per-tick allowance, the search limit, the cell fraction) the
work package that needs it measures first and records what it chose and why.

## Hardware

Tile building and batches of queries run on every performance core through the engine's job graph, joined in a
fixed order. Rasterising into integer spans is written to vectorise. The store means a shipped game seldom builds
at all. The GPU is left out of the authoritative path on purpose, for the reason given under "Not built".

## Interfaces

**Provided.**

| Interface | To | What it is |
|---|---|---|
| **The nav build** | `GAME-SDK` | Nav agents, tiles from a fixed level's pieces, points of interest, the per-tick allowance, the nav state with its generations |
| **The queries** | `GAME-SDK`, `NPC` | Mechanism 5, each with its work limit and its counts of work done |
| **Nav links** | `GAME-SDK`, `NPC`, from WP4 | Mechanism 6: the declaration, the link a corner carries, and closing and opening |
| **The nav tile product** | a game's cook step and its cooked store, from WP3 | Mechanism 8: the byte form of a tile, the identity it is stored under, the nav cook and the tile store a host connects |
| **The navigation overlay** | `GAME-SDK`, tools | Mechanism 7: the overlay geometry from `thrum-nav`, and the pass that draws it from `thrum-nav-overlay` |
| **The conformance command** | builders, reviewers | `scripts/nav_conformance.py`, which reproduces the retained vectors on a target, as SIM-3D's does |

Results are promised equal across devices for one build of one rule set, as SIM-3D's are, and not across engine
versions.

**Used.** SIM-3D's fixed level, its pieces and their rebuild, the ground height and the kinematic move, as they
are, plus the read-only visitor and piece bounds that WP1 adds under track 10's seam ruling. `thrum-render`'s
scene contributions, as they are, from `thrum-nav-overlay` alone. The rules profile as SIM-2D left it. From WP3,
`thrum-asset`'s store and `thrum-cook`'s store writer, with one product kind added and the cooker carrying nav
tile products from one manifest to the next. From WP5, CONTENT-LOOP WP10's
region activation as it delivers it: the tick a region's collision is admitted and the tick its entry closes,
each as world state with the region's pieces. From WP6, SIM-2D's fixed collision and its sweeps, as they are. No
contract's text changes: C03 already says navigation results carry generations and are refused when stale, and
C05 already governs a cooked product.

**For `GAME-SDK`'s planner.** The SDK's entry stands as written. Its `scene.navigation(..)` is the nav build, its
`Level3d::path`, `next_corner` and `path_length` are the queries, and an incomplete or stale answer needs a name in
the SDK that this design does not choose. The SDK's work package for it is named in
[track 10](../ARCHITECTURE.md#track-10-game-ai). That work package takes `thrum-nav` always and
`thrum-nav-overlay` behind the SDK's rendered feature. The words a scene declares a nav link with, the way a rule
is told the corner ahead is a link, how a game's cook step reaches the nav cook, and the 2D level's queries are
the SDK's to name as well, each when a game asks.

## The valley in the proving ground

WP2 is judged on the proving ground's valley, which [TERRAIN](../TERRAIN/DESIGN.md) WP2 delivered with collision
from its heightfield alone: its bank boulders and logs are drawn and not solid, it has no trees, and its river
blocks nothing. Drawn meshes are never read, so WP2 adds a **navigation selection** to `examples/v1-game` that
assembles its own fixed level from the valley's heightfield piece and these pieces, each drawn where it is solid:

- a solid piece for each of the valley's twelve bank boulders, at the boulder's placement and size;
- a stand of at least fifty solid posts of a tree trunk's width on the valley floor, drawn as plain posts, which
  stand in for trunks until a module makes trees solid;
- a fallen log across the walker's way that a rule closes and opens: the gate;
- a piece only navigation sees over the river wherever its solved depth is more than the nav agent's step height.

The selection may add read-only accessors to the valley for its heightfield piece, boulder placements and river
depth. What `ForestValley::collision()` returns does not change, so no other selection of the proving ground sees
a difference, and WP2 does not wait for VEGETATION.

WP4 adds to the same selection, each drawn where it is solid or declared:

- a solid platform on the valley floor, taller than the nav agent's step height, whose top is walkable and joined
  to nothing;
- a nav link over the river where it is closed to walkers, taken both ways, of a kind the walker treats as a jump;
- a nav link from the ground to the platform's top, taken both ways, of a kind the walker treats as a ladder;
- a nav link from the platform's top to the ground on another side, taken one way, of a kind it treats as a drop.

The walker's rule carries it along each link in its own way. How that move looks is not this module's to judge.

## Risks

- **The mesh and the move disagree at an edge.** Then a character stalls on a path the mesh offered. Mechanism 1's
  named ground is the test, and the conservative rule decides every doubtful cell against walkability.
- **A tile costs more than a tick can spare.** Then the allowance is small and tiles arrive slowly around a fast
  point of interest. WP2 measures it on the valley, and the store removes it for shipped levels.
- **Admitted cost predicts time badly.** Then a tick that admits a cheap-looking tile runs long. WP2's cost record
  sets admitted cost beside cells rasterised and time for each kind of tile, so a poor fit shows there.
- **A store that is quietly never used.** If a tile's identity differed between the cook and a device, every tile
  would be built and nothing would look wrong. WP3 counts tiles taken from a Mac-cooked store on each device.
- **Edge tiles blink as regions arrive.** A walker on a tile at the edge of the active world loses it for a tick
  or more when the next region is admitted. WP5's record shows how often and for how long. If walkers stall,
  the next step is to stage the replacement tiles inside the region's activation so collision and tiles commit on
  one tick, which C05 allows and which is planned with CONTENT-LOOP's planner.
- **WP10 delivers no closing tick.** Mechanism 9 needs the tick a region's entry closes as world state. If WP10 as
  built gives none, WP5's builder stops and a planner settles the interface with CONTENT-LOOP.
- **Voxel steps show in paths.** Corners hug cell-sized notches. The funnel hides most of it, and WP2's inspection
  looks for it.
