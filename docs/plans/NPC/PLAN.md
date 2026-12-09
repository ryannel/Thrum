# NPC plan

Non-player characters steer, keep together, sense and choose on the committed tick. [Design](DESIGN.md) ·
[done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md#track-10-game-ai) ·
[research](../../design/research/GAME-AI-2026-12-09.md)

Every work package is parked until the owner approves the design. It then goes through independent design review
before WP1.

## Open for the user

- Assumption: a game writes its characters' decisions in Rust. The engine ships no behaviour-tree runtime, visual editor, planner or script language.
- Assumption: how much simulation a character gets depends on its distance to points of interest in the world, normally players' characters, and never on a camera.
- Assumption: characters trained by machine learning and characters driven by a language model are not part of this.
- Assumption: the devices are the Mac, Chrome and the iPhone simulator, and devices agree for one build of one rule set, as in SIM-3D.
- Assumption: WP2 to WP9 were given items before WP1 was built. The items of WP3 to WP8 were changed on 9 December 2026 from six dogfood games, and WP4 no longer waits for GAME-SDK WP35. WP7 waits for a game with a crowd that asks, and WP9 for a scene that asks.
- Assumption: a Dormant character's place is worked out from an itinerary the game gave it, and the game SDK writes it. A game may also make a character dormant, or keep it awake, for reasons of its own.
- Assumption: a claim on a spot made in a rule is answered in the same tick, in the order the calls are made. Only claims made inside a parallel pass wait for the pass to end.
- Assumption: an option's score is compensated for how many considerations it has, as in Dave Mark's infinite axis utility system.
- Assumption: `thrum-npc` never depends on `thrum-nav`. The game, through the SDK, hands it the navigation mesh's corners, edges and walkable ground.
- Assumption: until the forest's own animals arrive with FAUNA WP3, the herd and flock are judged in the proving ground's valley on how they move as groups, drawn with a stand-in animal and bird and with posts standing in for trees.
- Assumption: the look is judged against Red Dead Redemption 2's herds, drinking animals, startled deer and bird flocks, and the ambient swarm against ABZÛ's schools of fish.
- Assumption: taking turns (WP4) and noticing a walker (WP5) are inspected on the Mac alone. Chrome and the iPhone simulator prove the same bits headless.
- Assumption: rivals (WP8) are proved headless: they hold a line, pass and never collide. How racing against them feels is judged in the racer.
- Assumption: a flow field's nodes are grid cells, one for each floor a walker can stand on, with nav links as edges, and not nav polygons. It follows goals that move at the rate it can settle.
- Assumption: a member reads the boundary edges of its own nav agent's mesh, so bodies of more than one size can share a group.
- Assumption: an ambient swarm does not collide with the level and holds up to 10,000 instances.

## WP1 A herd keeps together over hills and a flock wheels above a ridge, stepped the same on the Mac, in Chrome and on the iPhone simulator

`crates/thrum-sim3d` is the pattern for the crate, its one test binary and its registration as a rule package.
`examples/crowd-2d` with `examples/crowd-2d-run` and `examples/walk-3d` with `examples/sim3d-run` are the pattern
for the reference herd and flock and their runner, and `scripts/sim3d_conformance.py` for the conformance command.
Call SIM-2D's and SIM-3D's helpers as they are and change none of them. `CircleIndex::nearest` returns no work
counts and takes no body to leave out, so the pass leaves the member out itself and counts only what it can see. The herd walks toward its goal directly
here: paths come in WP3, so this work package does not need `thrum-nav`.

## WP2 Ground characters pass one another, squeeze through a gap and stay on walkable ground without touching

Everything here is tested against listed edges and needs no navigation mesh: `thrum-nav` may not exist yet and is
never a dependency. `ColliderIndex` and `CircleIndex` each hold one layer, so a second layer is a second index the
group queries. Mechanism 3 names two kinds of edge: the crowd's gap and WP2.7's doorway are wall edges, and
WP2.2 tests both kinds. The crowd is a second scene in `examples/herd-3d` with its own trace, and the herd's trace and
retained digests stay byte for byte. WP2.7's rows are taken after the kernels pass.

## WP3 Watch a herd cross the valley to the river and a flock circle over the trees, on the Mac and in Chrome

[The design](DESIGN.md#the-reference-scenes) says what the wildlife selection holds and what it must leave alone.
NAVIGATION WP2 delivers the navigation selection, its walker and `thrum-nav-overlay` in `examples/v1-game`: build
on that selection and change none of its pieces. `examples/clearing` has the fixture animal and its walk loop.
VEGETATION's trees are not solid and are not waited for. Each herd member holds a route, which NAVIGATION WP7
delivers, and the selection follows no path in code of its own. The headless guard (WP3.3) comes before the
captures, because it is where the mesh's own edges first meet avoidance.

## WP4 Animals take turns at the drinking spots and perches, and a developer sees why each chose what it did

Its items were changed on 9 December 2026 from six dogfood games: spots in place of slots, claims answered at
once in a serial rule, options scored for each target, hold and done, and think numbers. It no longer waits for
GAME-SDK WP35. The dev link and the tools page
are the SDK's (GAME-SDK WP28 and WP29), and this work package adds nothing to them: the record is plain data and
text that they can show later. The drinking spots and perches go in the wildlife selection WP3 left.

## WP5 A character sees and hears a walker, remembers where it went and forgets in time

SIM-3D's and SIM-2D's rays are used as they are. The walker in the valley is the wildlife selection's own, on a
layer the herd names, and may reuse the walker NAVIGATION WP2 left. Fleeing and returning are rules of the scene,
written on percepts and the group's shared alarm.

## WP6 Thousands of characters live across a large level, with effort spent near the players and the cost on record

Nothing here is drawn. ANIMATION decides how much a character is animated for each view and neither module reads
the other's tier. The range scene's itineraries are authored points with waits, so it needs no navigation mesh,
and where the design says the host writes a Dormant character's place, the scene's own rule does.

## WP7 A crowd of thousands pours toward shared goals along flow fields, in 2D and in 3D

Parked beyond the owner's approval: it waits for a game with a crowd that shares goals. `examples/crowd-2d` is
SIM-2D's reference and stays as it is. The pour's 2D scene is this module's own. The ground source of each
test is a grid or a list of nodes and edges of the test's own, so `thrum-nav` is still never a dependency. WP7.6 runs WP2.7's doorway again,
so read that record first.

## WP8 Rival craft hold a line on a course and pass each other without colliding

For the racer. It starts after SIM-3D WP6 delivers the guided move, and uses that work package's fixture course,
its corridor limits and its impacts as delivered, changing nothing in SIM-3D. If that fixture course lives in
`thrum-sim3d`'s own tests, build a course of the same geometry through the crate's public guided-move types and
do not reach into its test files. If the guided move gives no distance
along the course through authored connections for a craft, or no corridor limits at a place, write the proposal
in the log and end `BLOCKED`. A driven character is the SDK's word. Here a rule of the reference scene writes
each rival's request.

## WP9 Thousands of distant birds, fish or insects that no rule reads swarm on the GPU

Parked beyond the owner's approval: it waits for a scene that asks. EFFECT-GRAPH's `simulate` and `after-opaque`
stages and its test effect are the pattern, and `thrum-water` beside `thrum-water-model` is the pattern for a
presentation crate beside its model. The count of device-requiring test cases can only fall, so add none. The
conformance command keeps its `costs` command, because every work package's cost record is checked by it and WP7
may be built after this one.
