# NAVIGATION plan

Characters find a way across the level, the same on every device. [Design](DESIGN.md) ·
[done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md#track-10-game-ai) ·
[research](../../design/research/GAME-AI-2026-12-09.md)

The owner approved the design on 10 December 2026. WP6 stays parked. WP8 to WP10 fix the must-fix findings of
[the code review of 12 December](../ARCHITECTURE.md#track-12-the-code-review-of-12-december) in the route pass,
and come before WP3.

## Open for the user

- Assumption: navigation is for bodies that walk. Flyers and swimmers steer without a mesh, through NPC.
- Assumption: the mesh is built from a level's collision and from pieces only navigation sees. Drawn meshes are never read.
- Assumption: the valley gets its obstacles from a navigation selection in the proving ground, with solid posts standing in for tree trunks. Real trees become obstacles only when a module makes them solid, which no plan does yet.
- Assumption: Recast's method is ported into the rules profile under its zlib licence, and no navigation crate is a dependency.
- Assumption: the devices are the Mac, Chrome and the iPhone simulator, and devices agree for one build of one rule set, as in SIM-3D.
- Assumption: a nav link is declared by the scene and never found by the engine, and a rule may close and open one as it does a gate.
- Assumption: navigation in a streamed world follows the regions that are loaded and never asks for one. A walker at the loaded world's edge may wait a tick or more for its tile, and WP5 records how long.
- Assumption: 2D navigation is for levels walked in their plane, as a top-down game's is. A side-on level with jumping and falling is not covered.
- Assumption: WP6 waits for a 2D game that asks.
- Assumption: the engine follows a path for a character, as a route, and a game may still follow one by hand. Walkers of one body share one mesh and differ by query filter. A character has one route, and the nearest point says its ground's nav area and gate.
- Assumption: a door that opens and shuts is a nav gate, which rebuilds no tile. A rule sets its lock, and collision wholly inside its box, its leaf, changes no tile, in 3D and in 2D. A gate's box lies along the level's axes, so a door set at an angle to them is not covered. A piece of the level that changes still makes the tiles near it answer as absent until rebuilt.
- Assumption: WP7's valley is judged on the Mac alone, as WP4's is, with two walkers, a marsh and a fence with a nav gate in its gap.

## WP1 A path across hills, round a boulder and up a step is found the same on the Mac, in Chrome and on the iPhone simulator, and a walking character follows it to the end: done

[review](../../../.orchestrate/evidence/NAVIGATION/WP1-review.md)

## WP2 See the navigation mesh over the valley and watch a walker find its way from the ridge to the riverbank, on the Mac and in Chrome: done

[review](../../../.orchestrate/evidence/NAVIGATION/WP2-review.md)

## WP7 A walker follows a route the engine holds, keeps to the cheap ground and passes a door that opens for it: done

[review](../../../.orchestrate/evidence/NAVIGATION/WP7-review.md)

## WP8 A route whose goal is off the mesh walks as near as it can and then stops searching, and a damaged saved route is refused

Findings S2a-3 and S2a-4 of the review (`tmp/code-review-2026-12-12/REVIEW.md` in the main checkout).
Mechanisms [5](DESIGN.md#5-queries) and [11](DESIGN.md#11-routes) say what an off-mesh goal answers and when a
route rests. Prove the rest rule over every outcome of a held path and not only the case the finding names. Do not restructure
`advance` beyond what the rule needs: its tidy-up is finding S2a-8, in the medium round. What a route remembers
of the mesh is route state, so the route trek's retained digests may move once, and a query vector with an
off-mesh goal may too: WP8.3 says how to retain them again.

## WP9 The route pass does only the work its allowance counts, and throws none away

Finding S2a-2, and the uncounted half of S2a-1. [Mechanism 11](DESIGN.md#11-routes) settles the rule: nothing
run is thrown away, the count is polygons visited plus coarse nodes settled, and a route's search limit is not
capped. How many searches start together is yours to choose within WP9.1's four runs. Keep `route_pass`'s
signature, and add to its report without renaming a field, because `examples/v1-game/src/wildlife/herd.rs` is
NPC's and calls it: change nothing there. The merge check runs NPC's `npc_valley` tests; if one fails for the
tick a herd route is now served on, say so in the log for NPC's planner and do not edit the herd. The coarse
graph is still built for each search here: that is WP10's, so name it in the log as left. The default
allowance keeps its number until WP10's record.

## WP10 A long search reuses the coarse graph, so its cost no longer grows with the size of the level

The other half of finding S2a-1. [Mechanism 5](DESIGN.md#5-queries) says what is kept and when it is worked
out again. Each search's backward search from its goal stays its own and stays counted, so no count and no
retained file moves: a retained vector or digest that changes here is a bug in the kept graph. Searches run
side by side read the kept graph, so bring it up to date where tiles change and not inside a search. The route
cost record comes last, from `scripts/nav_conformance.py routes`, whose checker gains WP10.2's counts.

## WP3 A shipped level loads its navigation tiles from the cooked store and builds none on first visit

WP2 leaves the tile store seam with a store held in memory, which WP2.3 runs warm and cold. Keep that seam and
put the cooked store behind it. `ProductKind` in `crates/thrum-asset/src/profile.rs` gets the nav tile kind at
the manifest code that is free when you land. The nav cook is handed an assembled level and uses the cooker's store writer. `Cooker::cycle` in `crates/thrum-cook/src/cooker.rs` builds
each manifest from the source files alone, so make the cooker carry the published nav tile products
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
record of this module has been made. WP6.9's leaf is the game SDK's 2D door. SIM-2D's collision is replaced whole to add it, so the host's list
of changed shapes is where a leaf is told from a piece of the level.
