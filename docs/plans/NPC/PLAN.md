# NPC plan

Non-player characters steer, keep together, sense and choose on the committed tick. [Design](DESIGN.md) ·
[done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md#track-10-game-ai) ·
[research](../../design/research/GAME-AI-2026-12-09.md)

Every work package is parked until the owner approves the design. It then goes through independent design review
before WP1.

## Open for the user

- Assumption: a game writes its characters' decisions in Rust. The engine ships no visual editor, behaviour asset, planner or script language. Behaviour over time is a routine, whose nesting stops at four forms and four deep.
- Assumption: a routine's progress is plain world state, so it is a list of steps and not a coroutine. An interrupted routine starts again from its first step.
- Assumption: the names routine and step and the four endings are the planner's, to be tested by the next dogfood round.
- Assumption: no model runs in a tick. A language model's output reaches a character as the SDK's advice, and this module has no type for it.
- Assumption: how much simulation a character gets depends on its distance to points of interest, never on a camera. A Dormant character's place follows an itinerary, and a game may make a character dormant or keep it awake.
- Assumption: the devices are the Mac, Chrome and the iPhone simulator, agreeing for one build of one rule set.
- Assumption: WP7 waits for a game with a crowd that asks, and WP9 for a scene that asks.
- Assumption: a claim on a spot made in a rule is answered in the same tick. Only claims inside a parallel pass wait for the pass to end.
- Assumption: an option's score is compensated for its number of considerations by Dave Mark's formula, which narrows the handicap and does not remove it.
- Assumption: `thrum-npc` never depends on `thrum-nav`. The SDK hands it corners, edges and walkable ground.
- Assumption: until FAUNA WP3, the herd and flock are judged in the proving ground's valley with stand-in models, against Red Dead Redemption 2's wildlife, and the ambient swarm against ABZÛ's fish.
- Assumption: WP4 and WP5 are inspected on the Mac alone, and rivals (WP8) are proved headless.
- Assumption: a flow field's nodes are grid cells, one for each floor, with nav links as edges. A 3D field applies no nav area cost.
- Assumption: a member reads the boundary edges of its own nav agent's mesh.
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

It does not wait for GAME-SDK WP35. The dev link and the tools page
are the SDK's (GAME-SDK WP28 and WP29), and this work package adds nothing to them: the record is plain data and
text that they can show later. The drinking spots and perches go in the wildlife selection WP3 left.

## WP10 A character carries out what it chose as steps over time: an animal walks to the water, drinks, lifts its head and leaves, a guard searches and gives up, and each gives back what it took when interrupted

It builds [mechanism 11](DESIGN.md#11-routines) and [the standard order](DESIGN.md#the-standard-order-of-the-passes)
on what WP4 left, and changes nothing for an option with no routine. The visit is a new scene and trace in
`examples/herd-3d`, and earlier digests stay byte for byte. Its routes are authored points, so `thrum-nav` is
never a dependency, and the activity and look a step sets are plain data nothing here draws. The SDK's words
are GAME-SDK WP36's, so nothing under `crates/thrum` changes.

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
