# NAVIGATION plan

Characters find a way across the level, the same on every device. [Design](DESIGN.md) ·
[done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md#track-10-game-ai) ·
[research](../../design/research/GAME-AI-2026-12-09.md)

Every work package is parked until the owner approves the design.

## Open for the user

- Assumption: navigation is for bodies that walk. Flyers and swimmers steer without a mesh, through NPC.
- Assumption: the mesh is built from a level's collision and from pieces only navigation sees. Drawn meshes are never read.
- Assumption: the valley gets its obstacles from a navigation selection in the proving ground, with solid posts standing in for tree trunks. Real trees become obstacles only when a module makes them solid, which no plan does yet.
- Assumption: Recast's method is ported into the rules profile under its zlib licence, and no navigation crate is a dependency.
- Assumption: the devices are the Mac, Chrome and the iPhone simulator, and devices agree for one build of one rule set, as in SIM-3D.
- Assumption: a nav link is declared by the scene and never found by the engine, and a rule may close and open one as it does a gate.
- Assumption: navigation in a streamed world follows the regions that are loaded and never asks for one. A walker at the loaded world's edge may wait a tick or more for its tile, and WP5 records how long.
- Assumption: 2D navigation is for levels walked in their plane, as a top-down game's is. A side-on level with jumping and falling is not covered.
- Assumption: WP3 to WP6 were given items before WP1 and WP2 were built. WP6 waits for a 2D game that asks.
- Assumption: the engine follows a path for a character, as a route, and a game may still follow one by hand. Walkers of one body share one mesh and differ by query filter. A character has one route, and the nearest point says its ground's nav area and gate.
- Assumption: a door that opens and shuts is a nav gate, which rebuilds no tile. A rule sets its lock, and collision wholly inside its box, its leaf, changes no tile. A piece of the level that changes still makes the tiles near it answer as absent until rebuilt.
- Assumption: WP7's valley is judged on the Mac alone, as WP4's is, with two walkers, a marsh and a fence with a nav gate in its gap.

## WP1 A path across hills, round a boulder and up a step is found the same on the Mac, in Chrome and on the iPhone simulator, and a walking character follows it to the end

`crates/thrum-sim3d` is the pattern for the crate, its one test binary and its registration as a rule package in
`.config/architecture.toml`. `scripts/sim3d_conformance.py` and `examples/sim3d-run` are the pattern for the
conformance command and its runner. Call SIM-3D's and SIM-2D's helpers as they are and change none of them. The one
exception is [track 10's seam ruling](../ARCHITECTURE.md#seam-rulings-for-track-10): add the read-only visitor and
the piece's bounds and layer to `crates/thrum-sim3d` (WP1.10), and touch nothing else there. `FixedLevel::visit`
in `crates/thrum-sim3d/src/fixed.rs` is the index's traversal and is not the visitor as it stands: its tree widens
bounds by a tolerance and `Heightfield::visit` never tests height, so the public visitor narrows those candidates
to the primitives whose own bounds reach the box, as [mechanism 2](DESIGN.md#2-tiles-built-by-voxelising-collision)
says. Give a tile's polygon a nav area (0 everywhere) and a nav gate index (none) in its byte form from the
start, so WP7 does not change every retained tile vector. WP1.5's comparison
comes first, because the cell fraction it chooses is in every retained vector.

## WP2 See the navigation mesh over the valley and watch a walker find its way from the ridge to the riverbank, on the Mac and in Chrome

The proving ground's valley comes from TERRAIN WP2, whose collision is its heightfield alone.
[The design](DESIGN.md#the-valley-in-the-proving-ground) says what the navigation selection adds to it, and WP2.10
guards that before the inspections. Do not wait for VEGETATION's trees or edit `examples/v1-game/src/vegetation.rs`.
The overlay's pass goes in the new crate `thrum-nav-overlay`, not in the proving ground and not in `thrum-nav`.
The walker is a reference rule package beside `examples/walk-3d`, moved by SIM-3D's kinematic move. NPC and
ANIMATION are not needed: a plain capsule or the clearing's fixture animal on its walk loop is enough to judge
the path.

## WP7 A walker follows a route the engine holds, keeps to the cheap ground and passes a door that opens for it

Nav links come after this, in WP4, and WP4.9 proves the route's Link step and a filter's say over link kinds.
Build no link here, and shape the next step, the query filter and the held corridor so one fits later. WP1's
retained tile vectors must reproduce as they are, which WP7.3 checks. Route and nav gate state are new parts of
the nav state, so the reference trek's retained digests may change once: if they do, retain them again from a
straight release run and say so in the evidence. The route trek is a new trace in `examples/nav-run`, with its
rule package beside `examples/trek-3d`. WP7.10's record comes before the allowance gets a default, and each test
sets its own. [The design](DESIGN.md#the-valley-in-the-proving-ground) names what the navigation selection
gains. The walkers' rule reads the next step, asks SIM-3D's kinematic move to carry the body, and opens the nav
gate and moves its leaf. NPC is not needed. WP7.13 judges "wholly inside a gate's box" by a primitive's own bounds, and the valley's leaf keeps its layer.

## WP3 A shipped level loads its navigation tiles from the cooked store and builds none on first visit

WP2 leaves the tile store seam with a store held in memory, which WP2.3 runs warm and cold. Keep that seam and
put the cooked store behind it. `ProductKind` in `crates/thrum-asset/src/profile.rs` gets the nav tile kind at
the next free manifest code, as FAUNA WP1 added its three, and ANIMATION adds kinds of its own, so take the code
that is free when you land. The nav cook is handed an assembled level and uses the cooker's store writer. `Cooker::cycle` in `crates/thrum-cook/src/cooker.rs` builds
each manifest from the source files alone, so as it stands the next source cook would publish a manifest
without the nav tiles. Make the cooker carry the published nav tile products
into every manifest it publishes, which WP3.3 proves. A manifest the nav cook publishes keeps the published
manifest's font inputs (`Manifest::font_inputs`) along with its source products, so a reopened cooker still
finds its font bindings. Change nothing else in CONTENT-LOOP's loader, residency or
publication. The proving ground's cook step and its fetched store in Chrome are where WP3.7 and WP3.8 run.
`ForestValley::prepare` refuses a fetched store whose head is not the one `valley.json` pins, so cook the
navigation selection into a store of its own, fetched in Chrome beside the terrain's as the cloud and sprite
stores are, and leave the terrain store's head where it is. WP3.1's cases where something outside the padded
bounds changes test [the tile input](DESIGN.md#2-tiles-built-by-voxelising-collision): build them so SIM-3D's
visitor really does give the tile's primitives in another order, or the test passes by luck.

## WP4 A walker takes a jump, a drop and a ladder that the scene declared

[The design](DESIGN.md#the-valley-in-the-proving-ground) names what the navigation selection gains. The link trek
is a second trace: the reference trek's trace and retained digests stay byte for byte as WP7 left them. The
walker's rule, not `thrum-nav`, moves the body along a link. WP4.9 adds the Link step and the link kinds to
WP7's routes and query filter, and the link trek's walkers may still follow a path by hand.

## WP5 Navigation follows terrain as it streams in ahead of a fast traveller and closes before it streams out

CONTENT-LOOP WP10 owns region activation, the route and its cooked regions. Use the admission tick and the
closing tick as it delivers them, and change nothing of its code. WP5.1 and the region trek feed those two events
from a stand-in, and WP5.5 alone runs on the real route. If WP10 gives no tick for a region's entry closing as
world state, end `BLOCKED` naming that, and a planner settles the interface.

## WP6 A 2D tile level answers the same path questions

`crates/thrum-sim2d/src/fixed.rs` identifies shapes by their position in the list its caller built it from, and
its `visit` gives those positions for a box. Read the level through those two and change nothing in SIM-2D.
Neither a position nor `visit`'s order may reach a tile's bytes, cost or identity, and
`visit` widens its box, so make the tile input as [mechanism 10](DESIGN.md#10-2d-levels) says.
`examples/crowd-2d` is the pattern for a 2D rule package, and the flat trek's rule package is
`examples/trek-2d`, beside `examples/trek-3d` and run by `examples/nav-run`. WP6.7 removes the record commands only after every
record of this module has been made.
