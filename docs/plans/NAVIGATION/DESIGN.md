# Navigation: finding and following a way

NAVIGATION lets a walker cross a level it was not scripted for: over hills, round boulders, up steps, through doors,
across a jump or a ladder, and round again when a log falls over the path. The mesh is made from the level's own
collision, so there is nothing to paint. A game gives a goal, and each tick gets the next thing to do.

It does not move bodies ([SIM-3D](../SIM-3D/DESIGN.md)'s kinematic move does), avoid moving things or choose goals
([NPC](../NPC/DESIGN.md) does both). Flyers and swimmers have no volume to search. Paths below are inside
`crates/thrum-nav/src/`, and `tests/` is beside it, unless they start with a top-level folder. The method is Recast's
and Detour's, and [the provenance record](../../provenance/NAVIGATION.md) says what was ported.

**A 3D game made with the SDK uses it through `Walker3d`** ([the chapter](../../sdk/minds.md)). `crates/thrum`'s walkers
stand on `Ground` and share a `Tree` for each goal, both below, and use none of the state, routes, gates or links. Those
still wait for an SDK game ([what comes next](../next/minds.md)). Their users are the treks in
`examples/trek-3d` and `examples/trek-routes`, `examples/valley-walk-3d`, and the proving ground's navigation and
wildlife (`examples/v1-game/src/navigation/`, `src/wildlife/`).

## The shape

| Where | What it holds |
|---|---|
| `crates/thrum-nav` | The rule package: tile building, the mesh, queries, routes, and the overlay's geometry as plain lists |
| `crates/thrum-nav-overlay` | Draws that geometry over the running game, and the lines and dots a caller gives it, such as [joints and wheels](../../sdk/joints.md#see-what-holds-what). It is separate because a rule package may not use the GPU |
| `crates/thrum-cook/src/nav.rs` | Builds tiles ahead of time for a shipped level |

- **`NavAgent`** is a body: radius, height, step, slope and the layers it walks on. Its `move_settings` gives the
  kinematic move the same numbers, so they are written once. Each agent has its own `NavMesh`.
- **`NavLevel`** is what one build reads: SIM-3D's `FixedLevel`, plus boxes only navigation sees, **nav areas**, **nav
  gates** and **nav links**.
- **`NavMesh`** holds the square **nav tiles** built so far, answers queries over them and follows routes.
- **`NavFilter`** is who may go where, and at what cost, over one mesh.
- **`Ground`** is the polygons of made tiles joined flat, for whoever keeps only a place: `nearest` finds the polygon
  under him, `slide` takes a step that never leaves it, and `straight` says how far it goes on.
- **`Tree`** grows from one goal over a `Ground` and gives everybody bound for it the next two corners. A way out of a
  polygon is for the part of a gap that is seen from the way's next corner, so ways over open ground are straight whatever
  tiles they cross. Its length is always one that can be walked, so what is left falls with every step and nobody turns
  back at a seam. It settles ways against a count, so that a tick pays the same on every machine.
- **`RouteRequest`** is a standing wish to be somewhere, held under a character's id. `Next` is what it answers.

### A tick

The game calls these from its own rules, in this order (`examples/trek-routes/src/rules.rs` is the smallest whole
example):

1. Report changes: `piece_changed` for a piece of collision, `level_changed` for a box, area or gate that was added or
   moved, `set_gate_open` and `set_link_open` for doors and links.
2. `step` with the points of interest. It queues the tiles near them and admits as many as the tick's build allowance
   pays for. An admitted tile may be used **next** tick. A tile far from every point is dropped, so a `step` with no
   points drops them all, even after `build_whole`.
3. `ready` makes sure every usable tile really has its bytes: from the cache, else a store, else by building it now.
4. `route_pass` moves every route along its path, then serves the searches that fit the search allowance. A path found
   now is followed from the next pass.
5. `next_step` for each character: a corner, a gate, a link, arrived, searching or no way. The game's rule moves the
   body.

### Who owns each kind of state

| State | Owner | In the digest and the rewind |
|---|---|---|
| Which tiles are usable, their generations, the queue and its credit, gates, links, routes | `NavState` | yes |
| Tile bytes, the cache, joins between tiles, the coarse graph | `NavMesh`, derived | no; rebuilt from the state and the level |
| Where the body is, what it wants, whether a door's leaf is in the way | the game | as the game's own |

After a rewind or a join, call `restore` and then `ready`. Tiles whose bytes are missing are built there, outside the
allowance, and no answer changes.

## Decisions that bind

### Tiles are voxelised from collision

A tile is 64 cells square. A build marks collision into columns of cells, keeps tops a body can stand on, pulls back
from every edge by the body's radius, splits the rest into regions and turns them into convex polygons (`raster.rs`,
`field.rs`, `region.rs`, `contour.rs`, `poly.rs`). Its solid ground is
SIM-3D's fixed level and never what is drawn, so the mesh is about what bodies hit.

A plain grid lost because it costs memory and gives poor paths over a large valley, and a map made from terrain height
because it cannot hold a bridge or an overhang.

- **The cell is a quarter of the agent's radius** (`CELL_DIVISIONS`), and a 64th in height. Halves, thirds, quarters and
  sixths all handled the test ground. They found gaps down to 1.5, 1.35, 1.25 and 1.2 body widths, and a sixth took
  about three times a quarter's build time for the same area (Mac, 11 December 2026, on a busy machine, so only the
  ratio counts).
- **A step under a low lintel is not joined.** The kinematic move lifts the body by the whole step height before it
  crosses, so the headroom must allow for that, or the mesh offers a step the body refuses (`connect` in `field.rs`).

### A tile depends only on what is near it

A tile's input is every primitive whose own bounds reach the tile's square, widened by the body's radius and three cells
(`input.rs`). They are sorted by their own values and not by the order SIM-3D gives, because that order changes when a
piece on the far side of the level moves. The tile's `TileId` is a digest of this input, the agent and
`BUILDER_VERSION`.

Everything else rests on this. Neighbours built at different times meet exactly, a tile built on a Mac matches one built
in Chrome, and a cooked tile is found by identity. **Raise `BUILDER_VERSION` (`tile.rs`) with any change that can alter
a tile's bytes**, or a stale cooked tile is taken as good. Then retain new vectors and digests with
`scripts/nav_conformance.py retain` and `retain-trek` (once for each `--trace`), and cook again.

### Readiness is world state, counted in work

Whether a tile can be used is decided by an allowance in **admitted cost**, a number worked out from the level before
anything is built. It is never decided by time or by which machine finished first, so everyone in a match sees a tile
appear on the same tick. A store saves the work and moves no tick. A tile dearer than one tick's allowance waits while
credit builds up. A small level can skip all this with `build_whole`.

### A changed tile is absent until rebuilt

When collision changes, each tile it reaches gets a new generation, goes to the front of the queue and answers nothing
meanwhile. The old tile does not keep answering, because it is made from collision that no longer exists: a player who
joined in that moment could not build it. The cost is a short wait. A path remembers the generation of every tile, link
and gate it uses, and is **stale** once one no longer holds.

### Doors are gates, not changes to the level

A door that rebuilt tiles at each swing would blank the ground around it. So a **nav gate** is a box across a passage
whose ground becomes polygons of its own, and open, shut and locked are nav state. Adding or moving a gate changes
tiles, and must be reported with `level_changed`, because `piece_changed` takes the gate's own box for a leaf and does
nothing. Opening one changes no tile.

- **Collision wholly inside the gate's box is its leaf** and is in no tile. So the door may stand on the walls' layer.
  Report its swing with `piece_changed`; `level_changed` rebuilds tiles even for a leaf. A leaf that sticks out of the
  box, even slightly, is level collision again.
- **A gate never opens itself.** A shut gate is crossed only by a search whose filter opens gates and, if it is
  locked, holds its lock number. The route brings the character to the **gate stop** and waits there until a game rule
  opens it.
- **Opening makes no path stale.** Shutting does so only for a filter the gate now refuses.
- **The SDK's walkers keep no nav state.** `Ground::walled` gives them the same ground with some gates walled up, for
  whoever those doors are shut to, and `Ground::gate` says whose doorway a polygon is.

### Links are kept apart from tiles

A **nav link** joins two places the mesh does not: a jump, a drop, a ladder. Its ends attach to the nearest ground as
tiles become usable, so adding one changes no tile's identity, and the link works from the same tick everywhere. The
kind is a number the engine carries and never reads. The route gives `Next::Link` once the character stands at the near
end and until it stands at the far one. The game makes the move between them, and must finish one it began, since the
body is off the mesh.

### Another body is a mesh; another permission is a filter

A horse and a fox need two agents and two sets of tiles. A guard who may open doors and a stray who dislikes the marsh
share one mesh with two filters. More filters build no more tiles (`tests/areas.rs`). An **area** is a number from 0 to
63 put on ground by a box or a collision layer. The filter scales its cost or refuses it.

### Searches: fine, guided by coarse

A path search runs over polygons, then a funnel pulls it into corners. When the goal is more than two tiles away, a
search over the **coarse graph**, whose nodes are the openings between tiles, first runs backwards from the goal and
guides the fine one (`coarse.rs`). Without it a search floods the valley to get round a lake.

- **The coarse graph is mended, never rebuilt.** Only a changed tile's own four edges are joined again. Joining inside
  each search made its cost grow with the size of the loaded mesh.
- **The coarse search may spend at most half the work limit.** When it could spend it all, a walker at a lake got
  guidance and no path, and stood still. If it runs out, the fine search runs without it on the full limit
  (`tests/route_allowance.rs`).
- **Three outcomes.** *Complete*. *Incomplete*: the work limit or the edge of the built tiles was reached, so walk this
  and ask again. *No way*: the goal cannot be reached, and the path leads to the nearest point that can. A goal in the
  air or on a crate inside built tiles is No way, because waiting would not help.

### Routes: the engine keeps asking so games don't

A caller that holds a bare path must ask again when it goes stale, when the goal moves and when it ends short, as
`examples/trek-3d/src/rules.rs` does by hand. `route.rs` does it once for every character.

- **Searches are rationed in work, not time.** `DEFAULT_ROUTE_ALLOWANCE` is 8,000 polygons and coarse nodes a tick.
  Routes are served in turn, up to eight side by side. Each reserves its worst case first, so the number of workers
  cannot change who is served.
- **One search may pass the allowance**, up to its own limit (4,096 by default). Cutting it to fit was turned down,
  because a long way would come back incomplete and be walked as a worse one.
- **A stale path is still walked up to the first changed tile** while its search waits, so a herd does not freeze.
- **A goal may drift within a tolerance** without a search. The character goes straight to where the goal is now if the
  way is open. Arrival is always judged against the goal as it is. Judging it against the goal as searched gave Arrived
  in the wrong place.
- **A route at rest asks for nothing.** No way stays until the goal leaves the tolerance or its path goes stale. A route
  that ended short searches again only when a tile changes. Without this a few unreachable goals use up every tick's
  allowance.
- **Bad bytes are refused.** A decoded route that this code could not have made is an error or is dropped, so no save or
  snapshot can make the route pass panic (`tests/route_bytes.rs`).

### The CPU answers, never the GPU

Two GPUs do not round alike, and a path is part of the rules. Builds and searches use the profile's `Number` on worker
threads.

## Rules that must hold

- **The mesh and the move agree.** A body carried along any path the mesh offers arrives, for each kind of test ground
  and two agents (`tests/walkable.rs`, over the levels in `crates/thrum-nav-fixtures`). In doubt, ground is not
  walkable.
- **Same bytes and answers everywhere:** any order of pieces, any worker count, built alone or with neighbours
  (`tests/tiles.rs`, `tests/tile_bytes.rs`). `scripts/nav_conformance.py` compares retained vectors and three rewound
  treks on the Mac, in Chrome and on the iPhone simulator.
- **Emptying the cache or adding a store changes no answer** (`tests/interest.rs`, `tests/store.rs`).
- **`nearest_point` reaches the body's height and no further**, up, down or sideways.
- **Random points use a keyed draw** the caller passes in, so wandering replays.
- **The overlay changes nothing.** It reads the mesh and draws one pass. `THRUM_NAVIGATION=1` shows it in the proving
  ground.

A cook builds only tiles whose identity the store lacks, for every level state and agent it is given, and one cook
serves all devices. A store that is never hit looks just like a working one, only slower, so watch `ReadyCounts`
(`cached`, `stored`, `built`, `refused`).

## Known limits

- **A point on the mesh may be up to a step off hilly ground.** Polygons carry corner heights only. Use the kinematic
  move or a ground query for the height to draw at.
- **No streamed worlds.** Nothing ties tiles to CONTENT-LOOP's regions, so the caller must report collision that comes
  and goes.
- **No 2D levels.** Only SIM-3D's collision is read.
- **No shared field for a horde.** A thousand characters that lose their path together wait in turn.
- **Moving bodies are not in the mesh.** A parked cart blocks no path until the game makes it a piece of the level.
- **A declared gate or link keeps its first values.** Declaring the same id again with a new lock, kind or ends changes
  nothing in the nav state. Use `set_gate_lock`, or `add_link`, which replaces a link; for a gate's kind, step once
  without the gate.
- **The engine finds no links.** Every jump, drop and ladder is declared by the game.
- **The box of a gate lies along the level's axes**, so a door in a slanted wall needs a box larger than its leaf.
