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

The owner's second request of 9 December 2026, as the lead gave it: dogfood the game AI plan across several kinds
of game "so the SDK base design is solid and expands cleanly, without planning every feature". Six agents each
wrote a whole game against this design, NPC, ANIMATION and the game SDK: a wildlife game, a stealth game, a 2D
colony game, an online racer, a co-op horde game and a town-life game. [What the six games changed](#what-the-six-games-changed)
lists what this design took from them and the report finding each change answers.

The second dogfood round of 10 December 2026: six agents again each wrote a whole game against the four designs,
with no sight of the first round. All six kept this module's routes, nav areas, query filter and nav gates, and
two named the filter over one mesh and the route that stops at a gate among what they would fight to keep.
[What the second round changed](#what-the-second-round-changed) lists the little this design took and what it
left.

The third dogfood round of 10 December 2026: six agents once more, with no sight of the earlier rounds. All six
kept this module as it stands. Four of them built a door from a nav gate and a solid leaf kept in step by hand,
which the second round had left for later, and one needed a lock it could change while the game runs.
[What the third round changed](#what-the-third-round-changed) lists what mechanism 13 gained and what was left.
The owner's words for the fold, as the lead gave them: "fold this round in, then approve the game AI base and
unpark its work."

## Purpose and scope

**Consumers.** The game SDK, whose [navigation entry](../GAME-SDK/DESIGN.md#navigation-and-path-queries) names
the words a game writes for all of this. [NPC](../NPC/DESIGN.md), whose steering walks to the corner a route
gives and whose crowds stay on walkable ground. FAUNA's herd, as the first scene to use it.

**What exists.** [SIM-3D](../SIM-3D/DESIGN.md) gives fixed collision built from a level's pieces (models' triangles,
a terrain's heights and boxes), the height of the ground, and a kinematic move with a step height and a slope
limit, all in [the rules profile](../SIM-2D/DESIGN.md#mechanisms). When a rule opens a gate piece, SIM-3D
rebuilds that piece alone. Nothing answers "is there a way from here to there".

**Commissioned.** The mechanisms below, in three places:

- `thrum-nav`, a new crate registered as a rule package, depending on `thrum-core` and `thrum-sim3d` alone until
  WP6 adds `thrum-sim2d` for 2D levels. It holds the nav build, the nav state, the queries, the nav links, the
  tile's byte form and identity, the overlay's geometry (mechanisms 1 to 10), and routes, nav areas, the query
  filter and nav gates (mechanisms 11 to 13).
- `thrum-nav-overlay`, a new crate that is not a rule package, depending on `thrum-nav` and `thrum-render`. It
  holds the one GPU pass that draws the navigation overlay (mechanism 7). WP2 builds it.
- A read-only reading of the fixed level inside `crates/thrum-sim3d`, which
  [track 10's seam ruling](../ARCHITECTURE.md#seam-rulings-for-track-10) allows WP1 to add (mechanism 2).
- The nav tile product, a new product kind in `crates/thrum-asset`, and the nav cook that writes it, in
  `crates/thrum-cook`, which the same seam ruling gives to this module's own work package. WP3 builds both
  (mechanism 8).

**Not built**, each a limit on what a builder may add:

- **No movement.** A path is advice, and so is a route. The game's movement rule asks SIM-3D's kinematic move to
  carry the body, as
  [C03](../../design/CONTRACTS.md#c03-authority-and-interaction-ordering--w1-and-p3p4p6) requires. Nothing here
  writes a transform, and a character crosses a nav link or opens a gate by a move of its game's own.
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
11. Give a character a goal and read where to walk next, tick after tick, without holding a path, asking again
    or counting searches in game code.
12. Make some ground cost more than other ground, and let one character take a way another may not, on one mesh.
13. Put a door in a passage that opens and shuts often, that a guard plans through and a thief does not, with no
    tile rebuilt when it swings.

## Mechanisms

### 1. The nav agent, and agreement with the kinematic move

A **nav agent** is the body a mesh is built for: radius, height, step height and steepest slope. They are the same
numbers the character's kinematic move is given, so "walkable" means "where the move can stand and travel". One
scene may declare several, and each gets its own mesh, because a deer and a rabbit fit through different gaps.
A second nav agent is for a different body. A different permission for the same body, such as a creeper that may
climb where a husk may not or a guard who may pass a door, is a query filter over one mesh (mechanism 12) and
never a second nav agent. The host gives a character's kinematic move its numbers from the nav agent the
character names, so the two are written once.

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
only navigation sees, to keep walkers out of a place collision does not block, such as deep water. A piece that
only navigation sees may mark ground instead of removing it: an area box and a nav gate's box (mechanisms 12 and
13). Both are primitives of the tile input like any other.

The cell size is a fixed fraction of the nav agent's radius. It decides how narrow a gap the mesh can find and how
much a tile costs, so WP1 measures both on the named ground before it is fixed, and records the choice. It is part
of the rule-set identity, because it changes answers.

**Why this and not another.** A grid search over cells costs memory and path quality across a valley kilometres
wide. A walkability map made straight from terrain heights is cheaper and cannot hold a bridge, an overhang or a
model. Any-angle search needs the same polygon mesh first and solves a problem the funnel already handles well
enough. Voxelising collision accepts any level a game can build and is the one method with twenty years of shipped
use.

### 3. Tiles on demand, with readiness as world state

The scene says which of two ways its level is built. A level built whole builds every tile when its scene is
entered, before the first tick, as its fixed collision is built. That is the default, and it is right wherever
characters far from every player must still find a way, as a horde's does.

A level built on demand builds tiles around **points of interest**: entities the scene marks as needing navigation near
them, each with a radius. A point of interest is the one marker NPC's tiers also read, so a game marks its
players' characters once. The host refuses a scene whose navigation radius is smaller than the distance out to
which NPC keeps characters moving by a path, because a character past the built tiles has no mesh under it.
Tiles inside any radius are wanted. Wanted tiles wait in a queue ordered by distance from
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
gets a new generation and goes to the front of the queue. The one exception is a piece that lies wholly inside a nav
gate's box, which is that gate's leaf and is in no tile's input (mechanism 13). The padded bounds decide it, not the tile's own square,
because a tile is a function of everything inside its padded bounds: a gate just across a tile's edge still pulls
that tile's walkable ground back by the body's radius. Until a changed tile is usable again it answers as
absent: no path crosses it. So a path is never offered across ground that has changed, and the cost is a short
wait for a way that has just opened.

The wait is why two things are not done by changing the level. A door that swings every few seconds is a nav
gate, whose state changes no tile (mechanism 13). And a character does not handle the wait itself: its route
holds its last corner while the tile under it is absent and asks again when the tile returns (mechanism 11).
A tile does not keep answering from its old build while the new one waits, because the old build is a function
of collision that no longer exists, and a machine that joined or rewound in that window could not make it.

A path a character holds remembers the generation of each tile it crosses. Asking for its next corner after one of
them has changed reports the path stale, and the caller asks again. This is
[C03](../../design/CONTRACTS.md#c03-authority-and-interaction-ordering--w1-and-p3p4p6)'s rule for navigation
results, kept by construction.

### 5. Queries

All are read-only functions of the mesh as committed at the start of the tick, safe to call from many rules at
once, and each has a limit on the work it may do. Each names its nav agent, and each that searches takes a query
filter (mechanism 12), which is the default filter when none is given.

- **Nearest point.** The closest point on the mesh to a position, no further than the nav agent's own height
  above or below it and no further than that same distance from it across the ground, as the SDK's entry says: a
  hovering craft and a hero in mid-jump ask from where they are, and a question asked over a chasm is not answered
  from a far ledge. The answer also says which nav area the polygon it lies on has, and which nav gate's ground
  it is, if any. So a rule can ask what ground a body stands on, and a host can give a flow field each floor's
  cost (mechanism 12) with no second query.
- **Path.** A search over polygons from start to goal, ties broken by polygon identity, then a funnel pass that
  pulls the corridor into the corners a walker turns at. The answer is the corridor, the corners, the length and
  whether it is complete.
- **Long paths.** Each tile records which of its polygons are connected to which of its edges. Those components
  and the portals between them are a coarse graph of the whole built mesh. A long search first runs on the coarse
  graph from the goal backwards and uses that as its estimate, the way Factorio's does, so the fine search does not
  flood the valley to get round a lake. The graph's nodes and joins are derived from the usable tiles and kept
  with them, as the tile cache is: no part of the nav state, and no answer differs for it. When a tile becomes
  usable, is rebuilt or goes absent, only the joins along that tile's own four edges are worked out again. A
  search works out no join, so what it costs does not grow with the number of tiles loaded. Its backward search
  is its own, and is counted in coarse nodes settled.
- **Incomplete answers.** A search that reaches its work limit, or a goal beyond the built tiles, returns the best
  way towards the goal and says it is incomplete. The caller walks it and asks again. A goal that cannot be
  reached at all, which a finished search knows, returns the way to the reachable point nearest the goal and
  says there is no way, so a guard stops under the crate and does not stop dead. A goal with no nearest point
  that lies inside a built tile, such as one in the air or on top of the crate, is such a goal: it is off the
  mesh, and only a goal beyond the built tiles is waited for.
- **A random reachable point.** A point on the mesh within a radius of a place, reachable from it under the
  filter, chosen by a keyed random draw the caller passes in, so it replays. Wandering, searching and a
  director's spawns all ask it.
- **Nav links near a point.** The usable links with an end within a radius, with their kinds, for a player's
  control function that must know a ladder is in reach.
- **Next corner, length, reachable, straight walk.** Cheap questions over an existing corridor or between two
  points, for a rule that runs every tick.
- **Boundary edges near a point.** The mesh's outer edges within a radius, which NPC gives to local avoidance so a
  crowd does not push its members off walkable ground.

### 6. Nav links

A **nav link** is a way between two places that the mesh does not join and that a character crosses by a move of
its game's own: a jump over a gap, a drop from a ledge, a ladder. A scene declares each with its level, and a
rule may add one and take it away as it does any piece of the level, so a bridge that is built or a siege ladder
that is raised is a link added then: two ends,
a kind, whether it is taken one way or both, a cost, and the nav agents that may take it. A query filter may
also refuse a kind or scale its cost, which is how a creeper climbs a pipe that a husk of the same body does
not, and how a running guard weighs a ladder differently from a strolling one. The kind is a number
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
with their direction and state from WP4, any path asked for, and from WP7 each polygon's area, each nav gate
with its state and a named character's route with its status, over the level in the running game, on the Mac and in Chrome. An agent debugging a stuck character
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

- **The nav agent** is a radius and the layers of fixed collision that block it. In a top-down level the ground
  is everywhere, so the agent names what stops it and not what it walks on.
- **The build.** SIM-2D's fixed collision is a list of boxes, circles and capsules with an index over their
  bounds. The 2D build asks that index for the shapes near a tile's padded bounds and reads each from the same
  list the level's collision was built from. That index too is built over the whole level, and it widens a
  question by a tolerance that grows with the level's largest coordinate. So the tile input is made as in
  mechanism 2: only the shapes whose own bounds reach the padded bounds, tested with no tolerance, in an order
  that depends on each shape's kind and numbers alone and never on the index's order or the shape's place in
  the list. A shape that is a nav gate's leaf is left out of it, as below. The build marks the cells those
  shapes cover on a flat grid whose cell is the same fixed fraction of the radius as in 3D. Steps 3 to 5 of mechanism 2 then run as they are. SIM-2D does not change.
- **Agreement with SIM-2D.** Each leg of a returned path, swept through SIM-2D's fixed collision as a circle of
  the nav agent's radius less one cell, touches nothing.
- **Nearest point** looks no further than the body's width, twice the radius, from the position asked.
- **A level that changes.** SIM-2D's fixed collision is replaced whole when a piece of the level changes. The
  host names the shapes that changed, and the tiles whose padded bounds their bounds reach get a new
  generation, as in mechanism 4. The exception is mechanism 4's too: a shape whose bounds lie inside a nav
  gate's rectangle is that gate's leaf. It is in no tile's input, and adding, removing or moving it there
  gives no tile a new generation, though SIM-2D's collision was replaced to hold it. A nav gate's own state,
  open, shut or its lock, replaces no collision.

Routes, nav areas, the query filter and nav gates (mechanisms 11 to 13) hold in a 2D level as they stand. An
area box and a gate's box are rectangles in the plane, a gate's ground is the cells its rectangle reaches and
its leaf is judged by a shape's bounds against that rectangle, both as mechanism 13 says, a 2D nav agent may map a layer of fixed collision that
does not block it to an area, and a route's next step has the same six answers. The ground under a shape on a
mapped layer has that area, as the ground on a mapped layer has in 3D, and the nearest point says its ground's
nav area and nav gate as mechanism 5's does.

The overlay geometry of a 2D level lies in the level's plane. Drawing it over a 2D game waits for the 2D game
that asks, with the SDK's work package that gives that game navigation.

### 11. Routes

Every one of the six games wrote the same two hundred lines: hold a path, read its next corner, ask again when
it goes stale or runs out, ration the searches, and step over a link. Detour's crowd, Unreal's path following
and Godot's navigation agent all own that work, so the engine owns it here.

A **route** is a character's standing wish to reach a place: a goal with an arrival distance, a nav agent and a
query filter. The game sets it and clears it, by a rule or through a step of an
[NPC routine](../NPC/DESIGN.md#11-routines), and a character has one: the route a step asked for is the route a
rule of the game's reads. Everything else about it is the engine's and lives in the nav
state, keyed by the entity: the held corridor with the generations it remembers, how far along it the character
is, and a status. So a component never holds a path, and a held path needs no variable-length data on an
entity.

Each tick the **route pass** runs where the host places it, over the routes in entity order:

- **Searching.** A route searches when it is new, when its goal has moved by more than the tolerance the game
  gave, when its held path reports stale, and when the character reaches the end of an incomplete path.
  A route waiting for its turn keeps following the path it held as far as the first tile, link or nav gate
  whose change made the path stale. A route with no path yet gives no corner, and the character stands.
- **A route at rest.** A route never asks again for an answer that cannot have changed. A search is a function
  of where it starts, the goal, the filter and the mesh. So when a character stands at the end of a path that
  is not complete, and the search that gave the path began where it stands, the route rests: it asks for no
  search until its goal moves by more than the tolerance, its held path reports stale, or any tile becomes
  usable, is rebuilt or goes absent. At rest it gives Searching when the goal lies beyond the built tiles,
  because a tile may yet come, and No way with the point where it stands otherwise. A held No way from a
  finished search rests the same way, as it did before, except that a tile changing elsewhere does not wake
  it. What a route remembers of the mesh for this is route state.
- **The allowance.** Searches are served round robin in entity order on a per-tick allowance counted in work
  and not time, so the tick a route gets its path is the same on every machine. The work counted is what a
  search did: the polygons it visited and the coarse nodes it settled. Work that grows with the size of the
  loaded mesh is either done once when the mesh changes or counted here, and never done per search uncounted.
  Every search the pass runs is served and counted, and none is run and thrown away. The pass starts no search
  once the tick's count has reached the allowance. It may start several together, to run side by side, and
  chooses how many from the allowance left, the searches' work limits and what the tick's searches have cost so
  far, never from the number of workers or from time. A route's search limit stays its own: one search may
  take a tick past the allowance by up to its limit, so a game that sets a limit above the allowance has
  chosen that tick's cost. Capping the limit at the allowance was turned down, because a long way would then
  come back incomplete and be walked as a worse path.
- **The next step.** From the character's committed place the pass moves the route along its corridor and gives
  one of these, which is all a game reads. A character **stands at** a point of the mesh when it is within the
  nav agent's radius of it across the ground.

  | Next step | When it is given | What it means |
  |---|---|---|
  | **Corner** | The character walks on the mesh towards a point of its path | Walk to this point. It says when the corner is the last one |
  | **Link** | The character stands at a nav link's near end and the link is next on its path, and on every tick from then until it stands within nearest-point reach of the far end | The link's kind and both ends. The game makes the move |
  | **Nav gate** | The character stands at the gate stop of a nav gate that is shut and next on its path, and on every tick there until the gate is open | Which gate. The game opens it |
  | **Arrived** | The character is within the arrival distance of the goal | Stop |
  | **Searching** | The route is waiting for a search or for a tile | No corner this tick |
  | **No way** | A finished search found the goal cannot be reached under the filter, or the route is at rest short of a goal inside the built tiles | The route led to the reachable point nearest the goal that its searches found, and gives that point |

- **Walking up to a link or a nav gate.** Neither changes the next step until the character stands at it. A
  link is two corners in a row (mechanism 6), and its near end is a corner like any other: a walker fifty
  metres from a ladder is given Corner after Corner, the last of them the ladder's foot, and Link only once it
  stands there, which is where mechanism 6's next corner says the corner ahead is a link's far end. A shut nav
  gate on the path puts one more corner in it, the **gate stop**: the point where the path enters the gate's
  ground. The walker is given Corner up to the gate stop and Nav gate only once it stands there, so a door
  across the map is not opened when the guard sets out. An open nav gate adds no corner and is walked through.
- **Crossing a link.** A route never moves a body. While a character crosses a link it is off the mesh. The
  route goes on giving Link, which is how it reports that the character is on the link, and gives Corner again
  when the character stands within nearest-point reach of the far end. The game's own move knows whether it
  has begun.
  Who makes the move is settled outside this module: a crossing the game declared for the link's kind, or the
  host's default, which carries the body straight from one end to the other
  ([NPC](../NPC/DESIGN.md#11-routines)).
- **Passing a nav gate.** Once the gate is open the route gives the next Corner, beyond the gate. Opening the
  gate does not make the route's path stale (mechanism 13), so the character walks on without a search.
- **The corner is data.** The corner a route gives is what NPC's steering walks to. The host copies it onto the
  entity, so `thrum-npc` still never depends on this crate. While the next step is Nav gate the host leaves
  the gate stop copied, so steering holds the character there. While it is Link the host copies no corner,
  because the game's move carries the body. On every other tick without a Corner the character stands.
- **A route the host suspends** is not advanced and asks for no search. NPC's Dormant tier does that, and this
  crate knows nothing of tiers.

Route state is world state: it is in every tick's digest and a rewind restores it. Bytes that are not a route
the engine could have made are refused when the nav state is decoded, a held path with no corners among them,
so no decoded state can make the route pass panic. The pass reads committed
places and writes only route state, so it gives the same bits on any number of cores. It counts the searches it
ran, which are the searches it served, the routes left waiting, the polygons visited and the coarse nodes
settled. A path asked for directly by mechanism 5 stays, for a
rule's one-off question, a test and a game that wants to follow by hand.

### 12. Nav areas and the query filter

Four of the six games needed ground that costs more or a way only some may take, and each reached for a second
nav agent with the same body, which is a second mesh of the whole level. Recast's areas and query filter are
the established answer, and every engine built on it exposes them.

- **A nav area** is a small number on a polygon, from 0 to 63, where 0 is plain ground. Ground gets its area in
  two ways, both part of the tile input: a nav agent may map a collision layer to an area, so the ground on a
  `ROAD` layer is road, and a scene may add an **area box**, a piece only navigation sees that marks the ground
  inside it. The build never merges polygons of different areas.
- **A query filter** is plain data a query or a route is given: for each area a cost multiplier or a refusal,
  for each nav link kind whether it may be taken and a scale on its cost, and what the asker may do at a shut
  nav gate (mechanism 13). The default filter takes every area at a cost of one and every link kind, and
  passes open gates only.
- **One mesh, many filters.** A filter changes what a search costs and where it may go, and nothing about the
  mesh. So "may climb", "keeps off the flower beds", "prefers the road" and "holds the cellar key" are four
  filters and no second mesh.
- **A search stays bounded and right.** The coarse graph's estimate is scaled by the lowest number the filter
  holds among its area multipliers and its link scales, so it is still a lower bound and the long-path search
  of mechanism 5 still finds the cheapest way. A gate's cost only adds, so it does not lower the bound.
- **A straight walk and reachable** respect the filter too. The nearest point does not: a refused area is still
  mesh, and a character standing on it is on the mesh.

A cost that changes with time, such as a tide, is a filter the game replaces on its routes, which asks again.
Ground whose area changes while the game runs is a change to the level, by mechanism 4.

### 13. Nav gates

A door on the nav agent's layers changes the level every time it swings, and by mechanism 4 every tile near it
answers as absent until it is rebuilt. Two games worked round that with three hand-made pieces for each door.
A **nav gate** is a doorway whose state is nav state and never rebuilds a tile.

- **Declaring.** A scene, or a rule, adds a gate to the level as a box across a passage, with a kind of the
  game's and a lock number, where 0 means no lock. The kind says what sort of gate it is, for the routine a game
  runs at it, and the lock number is what a filter must hold to pass it shut: they are two things, and a
  boarded door and a cellar door may share a lock or a kind. The box lies along the level's axes, given by a
  centre and a size. The ground inside the box becomes polygons of the gate's
  own, so its box is in the tile input and a tile's bytes change only when a gate is added, moved or removed.
  Those polygons keep the nav area their ground has without the gate, so a doorway on a road still costs as
  road, and the nearest point there gives both the gate and that area.
- **The gate's ground.** The box marks ground by its outline on the ground, however thin the box is. Every
  cell that outline reaches, by however little, is the gate's where the cell's walkable surface lies between
  the box's lower face less the step height and its upper face, both ends counted. So a box thinner than a
  cell marks a strip at least one cell thick, and a box whose lower face lies on the floor, or a little above
  or below it, marks that floor. The build never drops a gate's ground for being small or thin, as it may drop
  a speck of plain ground. Where the box spans a passage from wall to wall, no path gets from one side of it
  to the other through that passage without crossing a polygon of the gate's.
- **State.** A gate is open or shut, and has its lock number. A rule sets either while the game runs, so a
  door is locked for the night and a doorway is boarded up, and a rule reads both, with the gate's kind. Whether
  each gate is open and its lock number, with a generation that
  rises on each change, are in the nav state beside the links', digested and restored by a rewind. A held path
  and a route remember the generation of each gate they cross. A change makes them stale only when the gate as
  it now stands refuses the filter they were found under. So a gate that opens makes no path stale, and a gate
  that shuts leaves the path of an asker who may open it, who is stopped at it by the route's next step. Such
  a path may no longer be the cheapest, and it is still a way.
- **Who passes.** Anyone crosses an open gate at no cost. A shut gate is crossed only by a search whose filter
  says it may open gates, at the added cost the filter gives, and a locked one only when the filter also holds
  its lock number. So a guard plans through the doors he will open, a captain through the locked one, and a
  thief through neither.
- **A leaf changes no tile.** Collision that lies wholly inside a gate's box is the gate's **leaf**. Inside is
  judged by the primitive's own bounds against the box as they are, with no tolerance, in the profile's
  numbers, and a face that lies on the box's face is inside. So a solid box whose bounds equal the gate's box
  is its leaf, which is the game SDK's door: one collider, with the nav gate across that collider's bounds. A
  leaf is left
  out of every tile's input, whatever layer it is on, and adding, removing or moving it there gives no tile a
  new generation. The gate's own polygons stand for that ground, and the gate's state says whether it can be
  crossed. So a door's leaf may stand on the same layer as the walls, where it stops a body, a ray and a thrown
  bottle, and its swing still rebuilds nothing. Collision that reaches outside the box is the level's, as
  before.
- **Opening is the game's.** A gate says nothing of collision. The leaf that stops a body is a piece or a solid
  entity inside the gate's box, or on a layer the nav agent does not walk on. A route says when its character stands at a shut gate on its path
  (mechanism 11), and the game's rule opens the gate and moves the leaf. The game SDK asks for the gate to be opened on
  behalf of a character on a routine whose filter may open it, unless the game declared a routine of its own for
  that kind of gate ([NPC](../NPC/DESIGN.md#11-routines)). Either way it is a rule that sets the state, and
  nothing in this crate opens a gate.

A wall that is built, falls or burns still changes the level by mechanism 4, which is right for it: it changes
where anyone can stand. A gate is for what opens and shuts.

## Range

- **Levels.** From one room to the forest valley, inside SIM-3D's query domain of 32,768 units from the origin.
- **2D levels.** Any level SIM-2D's fixed collision holds, walked in its plane.
- **Nav links.** As many as a scene declares. A link costs the search one more edge, so no count is set.
- **Routes.** One for each character that walks by a path, up to the population below. WP7 measures the searches
  a tick can serve and records the allowance it chose.
- **Nav areas and gates.** 63 areas beside plain ground, and as many gates as a level has doors.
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
| **Nav links** | `GAME-SDK`, `NPC`, from WP4 | Mechanism 6: the declaration, a link a rule adds, the link a corner carries, closing and opening, and the nav links near a point |
| **Routes** | `GAME-SDK`, and `NPC` through the corner the host copies, from WP7 | Mechanism 11: a goal, the route pass with its allowance, and the next step. The Link step comes with nav links, in WP4 |
| **Nav areas, the query filter and nav gates** | `GAME-SDK`, from WP7 | Mechanisms 12 and 13: area boxes and layer areas, the filter every search takes, and a gate's declaration, its state and lock that a rule sets and reads, and its leaf. What a filter says of nav link kinds comes with nav links, in WP4 |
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

**For `GAME-SDK`'s planner.** [The SDK's navigation entry](../GAME-SDK/DESIGN.md#navigation-and-path-queries)
was rewritten from the six games and now names every word: `scene.navigation(..)` is the nav build, `Route` is
mechanism 11 with `Next` as its next step, given when mechanism 11's table says: `Next::Link` is first read
with the character standing at the link's near end and `Next::Gate` with it standing at a shut nav gate, so the
entry's example starts its climb at the ladder's foot and opens the door it has reached, as written.
`ground.nav(AGENT)` gives the queries, `NavFilter` is the query filter, a character's nav agent and its usual
filter are named once on its `Steering`,
and a nav link, an area box and a nav gate are pieces a level adds. GAME-SDK WP35 builds those words. It takes
`thrum-nav` always and `thrum-nav-overlay` behind the SDK's rendered feature. How a game's cook step reaches the
nav cook is still the SDK's to name when a game ships a level.

## What the six games changed

The reports are in the main checkout under `tmp/sdk-dogfood-ai/<game>/REPORT.md`. A finding is written as the
game and the number of the friction in its report's section 3: W wildlife, S stealth, C colony, R racer,
H horde, T town.

| Change | Where | The findings it answers |
|---|---|---|
| The engine holds and follows a path: a route, a route pass on a search allowance, and a next step that names corner, link, gate, arrived, searching and no way | [11](#11-routes) | W1, S2, C3, H3, T3.8, R9, and C10 for the variable-length path. Six of six. The wildlife report named it the change that would raise its confidence most |
| Ground has an area and every search takes a query filter | [12](#12-nav-areas-and-the-query-filter) | S1, C6, H2, T3.8. The horde report named it the change that would raise its confidence most. It removes the second nav agent the colony and horde games declared |
| A door is a nav gate: state in the nav state, no tile rebuilt, crossed by filter | [13](#13-nav-gates) | S1, the stealth report's top change, and H2 |
| A tile still answers as absent while it is rebuilt, with the reason written down, and a route rides out the wait | [4](#4-a-level-that-changes) | S1 and H2 asked for the old tile to keep answering. It cannot, for the reason mechanism 4 now gives |
| A random reachable point, nav links near a point, and the reachable point nearest an unreachable goal | [5](#5-queries) | W9, S9, H10 |
| A rule adds and removes a nav link, and a filter refuses or scales a link kind | [6](#6-nav-links) | C's bridges and siege ladders, H2's climbers, S1's ladder cost by pace |
| One point of interest for navigation and NPC's tiers, the scene says whether a level is built whole, and the radii are checked | [3](#3-tiles-on-demand-with-readiness-as-world-state) | W2, H8, S's and C7's one marker |
| A nav agent's numbers are the kinematic move's, given once | [1](#1-the-nav-agent-and-agreement-with-the-kinematic-move) | H6 |
| A 2D nav agent names the layers that block it | [10](#10-2d-levels) | C6 |

**Named expansion points.** Each is a later feature a game asked for, with the place it plugs in. None is
planned, and none changes a mechanism above.

| Later feature | Where it plugs in | Asked by |
|---|---|---|
| Ground whose area changes while the game runs without a rebuild, such as a danger map | A second table beside the nav state that gives a cost for each polygon, read by the filter. Tiles and their identities do not change | C's danger field, H's tide |
| A path that avoids a crowd | A filter cost read from NPC's counts for each polygon, through the same table | H2's flank |
| A route across tiles nobody built, for a character far from every player | The coarse graph kept for unbuilt tiles from the cooked store (mechanism 8), read by the route as an incomplete path | T's streamed county |
| Tiles that arrive with their region so an edge tile never blinks | Staged inside CONTENT-LOOP's region activation, as [the risks](#risks) say | W2, H's streamed island |
| A late joiner's first tick bounded and shown | The cooked store of mechanism 8, and the counts the nav build already keeps | H9 |
| A mesh in a test and in a content validator | `thrum-nav` builds from a fixed level with no device, so the SDK's test harness and validators can be handed one | S10, H11 |
| Flight and swimming volumes | Not planned. A flyer steers by NPC's clearance queries | W9's flyers |
| A place to flee to | A bounded search outward from a threat that returns the reachable point whose way from the threat is longest, within the work limit and under the filter | W9 of the second round |
| Nav links found by the cook | A content step that proposes links at ledges and gaps from the cooked mesh, which the scene then declares | H of the second round |

## What the second round changed

The reports are in the main checkout under `tmp/sdk-dogfood-ai-2/<game>/REPORT.md`, and a finding is the game's
letter and the number of the friction in that report's section 3. [The module
list](../ARCHITECTURE.md#the-second-dogfood-round) has the whole round on one page.

| Change | Where | The findings it answers |
|---|---|---|
| The nearest point says its polygon's nav area and nav gate, so a host can give a 3D flow field each floor's cost and a rule can ask what ground a body is on | [5](#5-queries) | C3, H2, W11. It removes the gap NPC's design named in the first round |
| A character has one route, which a step or a rule sets, with a query filter either may give | [11](#11-routes) | T9, W4, S, H3 |
| Who moves a body over a link, and who opens a gate for a character on a routine, are settled in NPC with a default for each | [11](#11-routes), [13](#13-nav-gates) | S2, H3, and all six of the first round |
| Routes, nav areas, the query filter and nav gates are stated for 2D levels | [10](#10-2d-levels) | C6 |

**Left out or left for later**, each with the reason.

| Asked | By | Why not now |
|---|---|---|
| Hearing that travels the mesh | S, in the base for stealth | It is a path length for every noise and hearer. It stays NPC's named expansion and is the first to build for a stealth game |
| A place to flee to | W9 | A bounded search of its own. Named below |
| Nav links found by the cook | H | A scene declares its links. Finding them is a content step, named below |
| A door that is one solid entity and a nav gate | S8 | The game SDK's, as a named expansion of its solid entities. Two lines in one rule do it today |
| One `on` for the layers an agent stands on and the layers that block it in 3D | S8 | In 3D the mesh is built from what the agent stands on, and what blocks it is the same collision. No case needed the split |

## What the third round changed

The reports are in the main checkout under `tmp/sdk-dogfood-ai-3/<game>/REPORT.md`, and a finding is the game's
letter and the number of the friction in that report's section 3. [The module
list](../ARCHITECTURE.md#the-third-dogfood-round) has the whole round on one page.

| Change | Where | The findings it answers |
|---|---|---|
| A gate's lock number is state a rule sets while the game runs, and a rule reads a gate's kind, lock and whether it is open | [13](#13-nav-gates) | H3, T11, S1 |
| A gate's kind and its lock number are said to be two things | [13](#13-nav-gates) | H3, S9 |
| Collision wholly inside a gate's box is its leaf and changes no tile, so the game SDK can make a door one solid entity that is also the gate. A box equal to the gate's box is inside it, and a gate's box marks the ground under it however thin it is, in 3D and in 2D | [13](#13-nav-gates), [10](#10-2d-levels) | S1, C6, H3, T11, and S8 of the second round. Four of six |

**Left out or left for later**, each with the reason.

| Asked | By | Why not now |
|---|---|---|
| Hearing that travels the mesh | S4 | As in the second round: a path length for every noise and hearer, and no game on the plan is a stealth game. It stays NPC's named expansion |
| An itinerary that follows paths, and a coarse route across tiles nobody built | T1, T | A character on a route already takes the rest of it as its itinerary. The coarse graph is the named expansion of the first round |
| A point of interest that builds no tiles | W6 | Named in NPC, as a mark this module's build skips |
| A gate that shuts itself | T11 | The game SDK's, on its door, because only it knows what stands in the doorway. Nothing here opens or shuts a gate |
| What ground a body stands on, kept as a component | T10, C, W | The nearest point already says the area and the gate, and a route's corridor could give it free. It waits for a game that asks every tick for hundreds |
| A nav agent that never builds a mesh, for a level read only through flow fields | C11 | A 2D field's ground source is a grid over SIM-2D's collision and needs no agent's mesh. The game SDK says so |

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

WP7 is built before WP4 and adds to the same selection, each drawn where it is solid or declared:

- an area box, the marsh, over a stretch of the valley floor that lies on the straight way between two places
  the walkers go between, with a longer way round it on plain ground;
- a fence of solid pieces across the valley floor with one gap in it and a longer way round its end;
- a nav gate across the gap, with a leaf that stops a body: a solid piece on a layer the walkers' nav agent does
  not walk on, which the walker's rule moves when it opens the nav gate.

Two walkers of one nav agent each hold a route, and differ by query filter alone. The keeper's filter makes the
marsh cost more than the way round it and may open nav gates. The stray's takes the marsh at a cost of one and
may not open nav gates. So on one mesh the keeper skirts the marsh and passes the nav gate, and the stray wades
the marsh and walks round the fence. The fallen-log gate of WP2 stays a piece of the level, which changes tiles.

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
- **Routes starve under a small allowance.** A horde that all loses its path at once waits in turn. The pass
  counts the routes left waiting, WP7 records it on a crowd of the range's size, and a crowd that shares goals
  belongs on a flow field, which searches nothing.
- **Voxel steps show in paths.** Corners hug cell-sized notches. The funnel hides most of it, and WP2's inspection
  looks for it.
