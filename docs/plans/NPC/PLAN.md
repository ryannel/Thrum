# NPC plan

Non-player characters steer, keep together, sense and choose on the committed tick. [Design](DESIGN.md) ·
[done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md#track-10-game-ai) ·
[research](../../design/research/GAME-AI-2026-12-09.md)

Every work package is parked until the owner approves the design.

## Open for the user

- Assumption: a game writes its characters' decisions in Rust, with no editor, behaviour asset, planner or script language. A routine nests in four forms, four deep, and its progress is world state.
- Assumption: a body has one mover: the engine's walk, the game, a control function or its holder, who gives it back however the hold ends. A nav link with no crossing is crossed straight at walking pace, and a shut gate is opened for a character whose filter allows it.
- Assumption: a candidate about a percept is a known target, one candidate while the percept is listed. A place is reached, a thing can be lost, and a forgotten percept ends its routine as lost. One about an entity reads the true place.
- Assumption: a character has at most one overlay, which looks, gestures, reaches, calls and waits. Its step outranks the main routine's, which outranks a rule's.
- Assumption: a routine holds one spot and one carried thing, puts the thing down however it ends, and fails when its spot is lost. A step may leave a spot with the character. A pick-up claims before it walks, its steps share one value, and a despawn interrupts it.
- Assumption: a rival passes only when its game asks.
- Assumption: simulation level of detail follows distance to points of interest, never a camera. A Dormant character follows an itinerary and has no mind: people who carry on out of sight stay Far.
- Assumption: a wait may last until a moment of the SDK's clock, and a game's own sense is one test function in the sense pass.
- Assumption: the devices are the Mac, Chrome and the iPhone simulator, agreeing for one build of one rule set.
- Assumption: until FAUNA WP3, the herd and flock are judged in the proving ground's valley with stand-in models, against Red Dead Redemption 2's wildlife, and the ambient swarm against ABZÛ's fish.
- Assumption: WP4 and WP5 are inspected on the Mac alone, and rivals (WP8) are proved headless.
- Assumption: a flow field's nodes are grid cells, one for each floor. A change of cost keeps it readable and a change of ground restarts it.

## WP1 A herd keeps together over hills and a flock wheels above a ridge, stepped the same on the Mac, in Chrome and on the iPhone simulator

`crates/thrum-sim3d` is the pattern for the crate, its one test binary and its registration as a rule package.
`examples/crowd-2d` with `examples/crowd-2d-run` and `examples/walk-3d` with `examples/sim3d-run` are the pattern
for the reference herd and flock and their runner, and `scripts/sim3d_conformance.py` for the conformance command.
Call SIM-2D's and SIM-3D's helpers unchanged. `CircleIndex::nearest` returns no work counts and takes no body to leave out, so the pass leaves the member out
itself. The herd walks straight toward its goal: paths come in WP3.

## WP2 Ground characters pass one another, squeeze through a gap and stay on walkable ground without touching

Everything here is tested against listed edges: `thrum-nav` is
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

It adds nothing to the SDK's dev link or tools page. The
drinking spots and perches go in the wildlife selection WP3 left.

## WP10 A character carries out what it chose as steps over time: an animal walks to the water, drinks, lifts its head and leaves, a guard searches and gives up, and each gives back what it took when interrupted

It builds [mechanism 11](DESIGN.md#11-routines) and [the standard order](DESIGN.md#the-standard-order-of-the-passes)
on what WP4 left, and changes nothing for an option with no routine. The visit is a new scene and trace in
`examples/herd-3d`, and earlier digests stay byte for byte. Its routes are authored points, so `thrum-nav` is
never a dependency, and the activity and look a step sets are plain data nothing here draws. The SDK's words
are GAME-SDK WP36's, so nothing under `crates/thrum` changes.

## WP11 A porter climbs a ladder in the middle of an errand, sets its load down however it is stopped, and glances at a passer-by without stopping work

It builds on WP10 the mover, crossings, carried things, overlays and a rule tied to a pass (mechanisms 2, 4
and 11). The errand is a new trace in `examples/herd-3d`. The scene's own rules stand in for the host: they
carry out the default crossing, attach and put down a load and open a gate, from authored points. WP11.1's ask
comes first. Nothing under `crates/thrum` changes.

## WP5 A character sees and hears a walker, remembers where it went and forgets in time

SIM-3D's and SIM-2D's rays are used as they are. The walker in the valley is the wildlife selection's own, on a
layer the herd names, and may reuse the walker NAVIGATION WP2 left. Fleeing and returning are rules of the scene,
written on percepts and the group's shared alarm.

## WP12 A guard chases what it knows: round a corner it searches from where it last saw the walker, and a shout sends the watch to that place

The chase is a new trace in `examples/herd-3d`, with authored corners in place of a mesh. The scene's rule
hands each guard's look to the sense pass, as a host would.

## WP6 Thousands of characters live across a large level, with effort spent near the players and the cost on record

Nothing here is drawn. The range scene's itineraries are authored points with waits, so it needs no navigation mesh,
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
each rival's request and asks for each pass. The course view and the course want are two passes, which join
the standard order's data here with their rows and sentences.

## WP9 Thousands of distant birds, fish or insects that no rule reads swarm on the GPU

Parked beyond the owner's approval: it waits for a scene that asks. EFFECT-GRAPH's `simulate` and `after-opaque`
stages and its test effect are the pattern, and `thrum-water` beside `thrum-water-model` is the pattern for a
presentation crate beside its model. The count of device-requiring test cases can only fall, so add none.
