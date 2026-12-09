# NPC: non-player characters steer, keep together, sense and choose on the committed tick

A game's animals, enemies, townspeople and rivals move as individuals and as groups, notice what is near them,
remember it and choose what to do. The engine supplies the costly, reusable parts as kernels that run over
thousands of entities on every core and give the same bits on every device. The game writes who the characters
are and what they want.

## The request

The owner's request of 9 December 2026, as the lead gave it to the planner: "decide what Thrum, as a modern and
powerful game engine, should provide for game AI, and what stays as stand-alone code in the forest valley showcase."
The research is in [the game AI record](../../design/research/GAME-AI-2026-12-09.md), and
[track 10 of the module list](../ARCHITECTURE.md#track-10-game-ai) holds the boundary between engine and game.
**The owner approves this design before any builder starts.** Every work package is parked until then.

## Purpose and scope

**Consumers.** The game SDK, which gives a game these kernels as rule parameters. FAUNA's herd and flock in the
forest. The racer's rivals, later. Any game with a crowd.

**What exists.** [SIM-2D](../SIM-2D/DESIGN.md) and [SIM-3D](../SIM-3D/DESIGN.md) find neighbours, cast rays and move
a body, in [the rules profile](../SIM-2D/DESIGN.md#mechanisms), with a random function keyed by seed, tick, stream
and entity. The reference crowd's enemies "chase the nearest player and push apart from neighbours", written by
hand in its rules. The SDK has bots: a player seat whose input a rule writes. FAUNA's deer follows waypoints a
scene rule chose. Nothing steers a group, avoids a neighbour properly, senses, remembers or reserves.

**Commissioned.** The mechanisms below, in a new crate `thrum-npc`, registered as a rule package, depending on
`thrum-core`, `thrum-sim2d` and `thrum-sim3d` alone. It never depends on `thrum-nav`: what it needs from the
navigation mesh reaches it as data on the entity or through a source the host connects
([below](#what-the-host-connects)). Mechanism 10's GPU part is a second crate, `thrum-npc-ambient`, which is not a
rule package.

**The engine's part and the game's.** The engine owns what is the same in every game and costly in the hot loop:
the neighbour pass, steering arithmetic, avoidance, the perception budget, reservations, the cadence of thinking
and its level of detail. The game owns everything that makes a deer a deer: which options it has, what it wants,
its schedule, its tuning weights, what it does in each state. Those are plain Rust rules in the game, and the
engine has no type for a species, a need or a tactic.

**Not built**, each a limit on what a builder may add:

- **No behaviour-tree runtime, no visual editor, no script language.** Thrum's surface is Rust written by
  developers and coding agents. Engines ship trees as an editor for people who do not write code.
- **No planner.** Goal-oriented and task-network planning suit games with long action chains. A game that needs
  one writes it on these kernels, and it comes here only when a second game asks.
- **No learned policies and no language-model characters.** The first needs training infrastructure no proof of
  concept has. The second is not deterministic and costs money to run.
- **No movement.** Every kernel produces an intent: a wanted velocity and facing. The game's movement rule passes
  it to SIM-3D's kinematic move or integrates it, as
  [C03](../../design/CONTRACTS.md#c03-authority-and-interaction-ordering--w1-and-p3p4p6) requires. Nothing here
  writes a transform.
- **No camera in the simulation.** What a screen shows never changes what a character does, because two players'
  screens differ. Level of detail here reads world state only.

## What a consumer must be able to do

1. Give a group of characters a goal and weights, and get a herd that keeps together over ground or a flock that
   wheels in the air.
2. Have characters pass one another and squeeze through a gap without overlapping or leaving walkable ground.
3. Place things characters use (a drinking spot, a perch, a seat) and have each used by one character at a time.
4. Score a character's options and have it commit to one, change its mind for a reason, and show why.
5. Have a character see, hear and remember, within a cost the game sets.
6. Keep thousands alive across a large level, spending effort where players are, with decision code that does not
   know the difference.
7. Get the same world on every device from the same inputs.

## Mechanisms

### 1. One neighbour pass, shared

Each tick, for each group the game declares, the engine gathers every member's nearest neighbours within a radius,
up to a fixed count, with one query for each member to SIM-2D's or SIM-3D's index. Flocking, avoidance and
proximity sensing all read that one list. It is the dominant cost of every crowd technique surveyed, so it is paid
once.

**The order.** A neighbour is within the radius when the distance between the two centres is no more than the
radius. A list holds the nearest first, by squared distance between centres, and equal distances by ascending
slot. It is cut to the count and leaves out the member itself. This is the order `CircleIndex::nearest` and
`ColliderIndex::nearest` already return, so the pass adds no sort of its own.

**The counts of work.** The pass reports, for each group, the queries it made and the neighbours it returned. For
a group in a 3D level it also sums the boxes examined and pair tests that `ColliderIndex::nearest` returns.
`CircleIndex` is a hashed grid that returns no counts and has no boxes, and it stays unchanged, so a group in a 2D
level reports queries and neighbours only.

**Other layers.** A list holds the group's own members first of all. From WP2 a group may also name other layers
of bodies its members keep clear of and sense, such as another species or the players' walkers. The pass then
makes one query for each member to each named layer's index and merges the answers into one list in the same
order: squared distance, then the order the group named the layers in, then slot, cut to the count. A body on a
layer the group did not name is in no list. The counts of work are summed over the layers. For each layer it names,
the game gives each body's radius and committed velocity, which avoidance needs.

Every kernel reads the world as committed at the start of the tick and writes only the intent of the entity it is
working on. So members can be processed in any order on any number of cores and the result is the same bits.

### 2. Steering

The engine provides Reynolds' steering terms over the neighbour list and the level: seek, flee, arrive, wander,
follow a path's next corner, keep apart, match heading, keep together, follow a leader, and stay inside a region or
an altitude band. A game combines them with weights and gives speed, acceleration and turn-rate limits. The result
is a wanted velocity. Wander draws from the profile's keyed random function, so it replays.

Two compositions are named because the first games need them:

- **A herd** is ground characters with the flock terms, a shared goal reached through
  [NAVIGATION](../NAVIGATION/DESIGN.md)'s path corners, and local avoidance as the final word. A group may carry
  shared state its members read, such as a goal or an alarm, as Horizon's herds do. The corner a member walks to
  is data on the entity. The game's rule writes it from NAVIGATION's next corner for the path that member holds,
  and asks for a path again when the goal moves or the path reports stale or incomplete.
- **A flock** is flyers with the flock terms in three dimensions, an altitude band measured from the ground height
  and from an authored canopy height, and a look-ahead ray on a budget so the flock lifts over a ridge.

### 3. Local avoidance

Ground characters use optimal reciprocal collision avoidance. Each takes half the responsibility for each
neighbour, which gives one half-plane of allowed velocities per neighbour, and picks the allowed velocity nearest
the one steering wanted by a small linear program. Fixed edges near the character enter as obstacles that take no
share of the responsibility, so a crowd does not shoulder its members off walkable ground. They come from an
**edge source** the host connects: something that gives the edge segments within a radius of a point, in a fixed
order.

An edge source says which of two kinds its edges are, because the two keep a body at different distances:

- **Wall edges** are the surfaces of solid things. Avoidance keeps the body's centre at least the body's radius
  from each, so the body's disc never overlaps one. A plain list of a level's walls is a source of wall edges.
- **Boundary edges** mark where a body's centre may stand, and NAVIGATION's boundary-edge query gives these: its
  mesh is already pulled back from every wall by the nav agent's radius. Avoidance keeps the centre on its side
  of each and adds no radius, so a centre may reach the edge. A path's corners lie on these edges, and a member
  can walk to each one and through any passage the mesh found open. A plain list can hold boundary edges too.

A source holds one kind. Boundary edges are right for a body of the radius their mesh was built for, so a group
that reads NAVIGATION's edges has that radius. The listed edges of the headless reference scenes and of WP2's
density record are wall edges.

Avoidance is solved in a plane: the level's plane in 2D, and the horizontal plane for ground characters in a 3D
level, whose height the kinematic move settles. Flyers do not use it, and keep apart by the steering term. A
neighbour that runs no avoidance of its own is given no share, and the member takes the whole responsibility for
it: a player's walker, a body on another layer that the game says does not avoid, and a character that is standing
still or using a slot.

**Why this and not another.** Each character's answer depends only on last tick's neighbours, so it runs on every
core and is deterministic by construction. It needs only the profile's add, multiply, divide and square root. It is
what Godot ships through RVO2, and a variant ships inside Photon Quantum's deterministic simulation. Force-based
avoidance, as in Unreal's Mass, is still marked experimental, needs tuning for each density and can oscillate.

Its known weakness is a dense crowd meeting head on in a narrow place, where it can lock. Ties are broken by entity
order so one side yields. Beyond that density the answer is a flow field (mechanism 7), not more avoidance. WP2
records where that density lies, on one doorway with opposing groups of growing size.

### 4. Smart objects

A **smart object** is an entity with one or more slots: a place and facing relative to it, and tags that say what
it is for. A character asks for the nearest free slot with a tag within a radius, claims it, walks to it, uses it
and releases it. The nearest is by squared distance, then by the object's entity order, then by the slot's place
on its object, and a claimed slot is not offered. Claims made in one tick are settled in entity order, so on every machine the same character gets
the seat and the others are refused that tick. When the object despawns or is disabled, its claims end and each
holder gets an event. When a holder despawns, its claim ends and the slot is free.

The reservation is the engine's part. What using a slot means (drink for a while, then lift the head) is the
game's rule.

### 5. Choosing

A character's current choice is plain data on the entity: which option, and since when. The engine adds four
things around the game's own code:

- **A scored choice.** The game lists options, each with considerations: a number from the world (thirst, distance
  to water, light, alarm) passed through a response curve. An option's score is the product. The highest wins,
  with a bonus for the current option and a minimum stay, so a character commits. Ties go to the earlier option.
- **A think cadence.** Options are scored every so many ticks, staggered across characters by each one's place in
  entity order among the characters, and not by its raw entity index, so the work is even whatever other entities
  lie between them, and at once when an event the game names arrives. Between thinks the current option's rules run.
- **Level of detail.** The cadence stretches with mechanism 6's tier. The game's scoring code is the same in every
  tier and is told how long it has been since it last ran.
- **A record.** The last scores of each character are kept where the dev link and the tools page can show them, so
  a developer or an agent can ask why the deer went to the river. For each option it holds the score and, for each
  consideration, the number read and what the curve made of it, then the option that won and the reason: highest
  score, kept by the bonus, held by the minimum stay, or an event. `thrum-npc` gives it as plain data and as lines
  of text. It is not world state and is in no digest. Showing it on the tools page is the SDK's.

This is the shape Unreal's StateTree settled on (states, selection when something changes, tasks with a lifetime)
with scored selection in place of a hand-ordered tree, written as a Rust enum and rules gated on it, which the
SDK already has.

### 6. Simulation level of detail

Every character belongs to a tier, decided from its distance to the nearest **point of interest**: an entity the
game marks, normally each player's character. The tiers are:

| Tier | What runs |
|---|---|
| **Full** | Every tick: steering, avoidance, senses and choice at their set cadence |
| **Reduced** | Steering and choice every few ticks, staggered. Fewer neighbours. Senses at a longer interval |
| **Far** | Follows its path without avoidance. Its wanted velocity is worked out at a long interval and held between, so the game's movement rule still moves it every tick |
| **Dormant** | Out of the collider index. Advanced along its route or schedule by arithmetic when a point of interest comes near or a rule queries it |

The game sets the radii and may leave tiers out, and a character that would be in a tier left out is in the next
one outward. A Dormant character's route or schedule is data the game gave it. Its place when it wakes is where
that route puts it after the ticks it slept, at the speed it held, worked out once and not stepped. The pass
reports how many times each kernel ran in each tier.

A tier is world state, changes with hysteresis and is the same on
every machine. The character is the same entity in every tier, as in Assassin's Creed Origins and Kingdom Come:
Deliverance II, and the game's code does not branch on the tier.

How each tier is drawn is a separate matter, decided for each view by [ANIMATION](../ANIMATION/DESIGN.md).

### 7. Flow fields

Where thousands share a few goals, each character reads its direction from a field instead of searching. A **flow
field** is a square grid of cells over a 2D level's plane or over the ground of a 3D level. For every cell it holds
the cost of the cheapest way to the nearest of its goals and the direction of the neighbouring cell that is
cheapest. Which cells can be walked comes from a **ground source** the host connects: SIM-2D's fixed collision in a
2D level, NAVIGATION's nearest point or SIM-3D's ground and slope in a 3D one.

The field is settled outward from its goals in order of cost, ties by cell index, on a per-tick allowance counted
in cells, as NAVIGATION's tiles are. How many cells it has settled, its goals and its generation are world state,
in the digest and restored by a rewind. The costs and directions are derived, as SIM-3D's indexes are, and are
worked out again from that state when they are missing. So a field is ready on the same tick on every machine. A
character in a cell the field has not reached steers straight at its goal until it does. When the host says cells
have changed, or a goal moves to another cell, the field starts again with a new generation. Every character with
the same goals reads the same field, and keep apart or local avoidance still has the final word. This is the
technique for a swarm, and it waits for a game that asks.

### 8. Senses and memory

A character's senses are declared as data:

- **Sight**: a range, a half-angle given as a cosine, and a line-of-sight ray against the level and chosen layers.
- **Hearing**: a rule emits a noise with a position and a radius, and characters within it hear it.
- **Proximity**: anything in the neighbour list within a small radius.

Senses run on the think cadence. Line-of-sight rays are the cost, so each tick has an allowance of rays, served
round-robin in entity order. Range, cone and layer are tested first and cost no ray. A sense that is not served
this tick keeps what it knew.

What a character knows is a short list of **percepts** on the entity: who or what, where it was last sensed, when,
by which sense and how strongly. Sensing the same thing again renews its percept. The list has a size the game
sets, and when it is full the percept sensed longest ago gives way. A percept ages and is forgotten after a time the game sets. That list is the
memory. It is world state, so it is saved, digested and replayed. Who counts as friend or foe is a layer mask.
Awareness meters, light and stealth rules are a game's, built on percepts.

### 9. Bots and rivals

A racer's rival is a bot: a player seat whose input a rule writes. The same kernels serve it. Following the course
and avoiding other craft give a wanted velocity, and the game's rule turns that into stick and throttle. The
racer's work package states avoidance along a course, in distance along it and offset across it, and waits for
[SIM-3D WP6](../SIM-3D/DESIGN.md#a-guided-move-at-speed-wp6)'s guided move.

**Along a course.** A rival reads its place from the guided move: its distance along the course, its offset across
it and the corridor's limits there. A **racing line** is the game's data: the offset to hold at each distance
along the course. The kernel gives a wanted speed and a wanted offset, and the game's rule turns them into the
guided move's lateral request and its own throttle. Alone, a rival closes on its line. A rival catching a slower
craft ahead, within a look-ahead the game sets, moves to the side with more room and passes, and equal room is
settled by entity order. Where neither side has room it matches the speed of the craft ahead until one does. The
craft being passed holds its line. Who is ahead is measured along the course through its authored connections, so
a craft on the other arm of a crossing is not ahead and the lap seam is not a gap. Neighbours come from
mechanism 1's pass over the craft's layer. Blocking, slipstreaming, difficulty and a rival's temper are the game's.

### 10. Ambient swarms

Distant birds, fish, insects and leaves that no rule reads are not NPCs. They are an effect: positions simulated
by a compute pass on the scene effect graph with the same flock terms, drawn as instances animated in the vertex
shader, as ABZÛ's fish are. This is where the GPU does the whole job, on the Mac and in Chrome. It is named here
because it shares the steering arithmetic, and it is the last work package because nothing waits for it. A rule
package may not depend on `thrum-render` or `wgpu`, so the compute pass and its drawing live in a presentation
crate outside `thrum-npc`, which shares only the steering constants and types.

That crate is `thrum-npc-ambient`. It depends on `thrum-npc` and `thrum-render` and uses
[EFFECT-GRAPH](../EFFECT-GRAPH/DESIGN.md)'s simulation and after-opaque passes as they are. Each simulation step
sorts the instances into a grid of cells on the GPU and finds neighbours through it, so the cost grows with the
count and not with its square. Nothing is read back, and the CPU does no work for an instance. A swarm stays
inside a region and an altitude band its scene gives and does not collide with the level. It is drawn through the
scene, hidden by nearer things, and hands its motion to reconstruction. A scene without a swarm declares no pass.
The crate keeps a plain statement of one step for its tests, and adds no test that needs a device: what a device
alone shows is judged in WP9's inspections.

## Range

- **Population.** V1's representative scene has 1,000 to 2,000 movers, and SIM-2D's reference crowd has 10,000
  bodies. WP1 measures the neighbour pass and steering at 2,000 in 3D and 10,000 in 2D and records them, under
  whatever load the machine has. No number here is a budget, and the record claims nothing about scaling with
  cores: steering alone at 2,000 bodies is too small a job for more cores to shorten.
- **Group size.** From a pair to the whole population in one group.
- **Density.** From scattered animals to bodies touching. The head-on narrow case is named as a limit.
- **Dimensions.** Ground characters in a 3D level, flyers in 3D, and bodies in a 2D level.
- **Tiers.** WP6 records a level's cost at the same two populations, with every character Full and with the four
  tiers round two points of interest.
- **Ambient swarms.** From a few hundred instances to 10,000 in one swarm. WP9 records the cost at 2,000 and at
  10,000, on the Mac and in Chrome.

## Hardware

Every kernel is a loop over component columns that reads committed state and writes one entity's intent, run on all
performance cores through the engine's job graph. The authoritative path uses no GPU, because rules read its
results and two devices' GPUs do not round alike. Ambient swarms, which no rule reads, run wholly on the GPU.

## Interfaces

**Provided**, to the game SDK and through it to games:

| Interface | What it is |
|---|---|
| **Groups and the neighbour pass** | Mechanism 1, with its order and its counts of work |
| **Steering and avoidance** | Mechanisms 2 and 3: terms, weights, limits, the wanted velocity |
| **Smart objects** | Mechanism 4: slots, tags, find, claim, use, release, the invalidation event |
| **Scored choice** | Mechanism 5: considerations, curves, commitment, cadence and the record of scores |
| **Tiers** | Mechanism 6: points of interest, radii, the tier of each character |
| **Senses and percepts** | Mechanism 8 |
| **Flow fields** | Mechanism 7, from WP7: goals, the ground source, the allowance, the field a character reads |
| **Rivals on a course** | Mechanism 9, from WP8: the racing line, the wanted speed and offset |
| **Ambient swarms** | Mechanism 10, from WP9, in `thrum-npc-ambient`: a swarm's region, band, count and instance mesh |
| **The conformance command** | `scripts/npc_conformance.py`, which reproduces the retained digests on a target |

**Used.** SIM-2D's and SIM-3D's indexes, rays, ground height and kinematic move, as they are. NAVIGATION's queries
and boundary edges, connected by the host and never called from `thrum-npc`. From WP8, SIM-3D WP6's guided move
as it delivers it. From WP9, EFFECT-GRAPH's passes and `thrum-render`'s scene contributions, as they are, from
`thrum-npc-ambient` alone. The rules profile as SIM-2D left it. No contract's text changes: C03 already makes game and AI
the source of intent and physics the owner of the resolved pose.

**For `GAME-SDK`'s planner.** Each interface is a rule parameter at extension point 1 of
[the extension map](../GAME-SDK/DESIGN.md#the-extension-map), and smart objects and senses add components. A game
that uses none of it pays nothing. The names a game writes are the SDK's to choose in the work package
[track 10](../ARCHITECTURE.md#track-10-game-ai) names, which writes three small programs against them before WP4
and the later work packages here are built. Those were given items on 9 December 2026 at the lead's task, WP4 waits
for that work package, and a planner changes them from what the three programs find.

## What the host connects

`thrum-npc` reads the navigation mesh through nothing of its own. The host, which is a reference scene, the
proving ground or the game SDK, connects three things:

- **The corner to walk to**, as data on the entity, written by the game's rule from NAVIGATION's next corner
  (mechanism 2).
- **The edge source**, which gives avoidance the fixed edges near a point and says whether they are wall edges
  or boundary edges (mechanism 3). NAVIGATION's boundary-edge query is connected as boundary edges.
- **The ground source**, which tells a flow field which cells can be walked (mechanism 7).

So every kernel is tested with a list or a grid in place of the mesh, a 2D level needs no navigation mesh at all,
and NAVIGATION can change how it stores a mesh without touching this module.

## The reference scenes

**Headless.** One reference rule package, `examples/herd-3d`, and its runner, `examples/npc-run`, hold every
recorded trace of this module: the herd (WP1), the crowd (WP2), the bank (WP4), the watch (WP5), the range (WP6),
the pour (WP7) and the race (WP8). Each is added beside the earlier ones and leaves their retained digests byte for
byte. A scene's options, needs, routes and weights are that scene's own rules and stand in for a game's. None of
them depends on `thrum-nav`: routes are authored points and edges are lists.

**In the proving ground.** WP3 adds a **wildlife selection** to `examples/v1-game`, built on the navigation
selection that [NAVIGATION WP2](../NAVIGATION/DESIGN.md#the-valley-in-the-proving-ground) delivers: the valley, its
solid bank boulders, its stand of posts, its fallen-log gate and its deep river closed to walkers. It is where the
real mesh first meets the kernels, and it holds:

- a herd that crosses from the ridge to the riverbank and a flock that circles above the stand, which stands in
  for trees until a module plants solid ones (WP3);
- three drinking spots on the bank and perches on the posts, as smart objects (WP4);
- a walker that comes down from the ridge and leaves (WP5);
- an ambient swarm over the far ridge (WP9).

The animals are drawn with the clearing's fixture animal on its walk loop and the birds with a simple mesh that
points the way it flies. Their models and how their legs and wings move are not this module's to judge:
[ANIMATION](../ANIMATION/DESIGN.md) owns the pose and FAUNA the forest's own animals. The selection changes
nothing in the skeletal path, in FAUNA's scene rule or in what `ForestValley::collision()` returns.

## Risks

- **The real mesh meets the kernels late.** WP2 proves avoidance against listed edges, and the navigation mesh's
  own edges arrive in WP3. WP3's headless guard holds every herd member to the mesh on a short crossing, so a
  mismatch shows there and not in a capture.
- **A crowd locks in a doorway.** Mechanism 3 names it. WP2's density record says at what size, and WP7 runs the
  same doorway on a flow field.
- **A swarm that reads as particles.** Flock terms with one weight for all give a ball of dots. WP9's inspection
  asks for travelling density and for birds out of step, against ABZÛ's schools.

- **Flocks that look mechanical.** Boids read as boids when every member has the same weights and speed. The first
  visible work package varies them by a keyed random number for each member and is judged against wildlife in a
  shipped game.
- **Avoidance jitter at rest.** Reciprocal avoidance can make standing characters shuffle. Characters using a slot
  or standing still are fixed obstacles to their neighbours.
- **Scored choice that flaps.** Two options with close scores alternate. The commitment bonus and minimum stay are
  in the mechanism for that, and the record shows it when it happens.
- **A thin layer nobody uses.** If the SDK's three programs find a game writes its decisions more easily without
  the scored choice, that part is dropped and the rest stands.
