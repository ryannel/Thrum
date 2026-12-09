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
`thrum-core`, `thrum-sim2d`, `thrum-sim3d` and, from the first work package that reads the nav mesh, `thrum-nav`.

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

In WP1 a list holds the group's own members. How bodies outside the group, such as another species or a player's
walker, reach avoidance and proximity sensing is settled when WP2 gets its items.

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
  shared state its members read, such as a goal or an alarm, as Horizon's herds do.
- **A flock** is flyers with the flock terms in three dimensions, an altitude band measured from the ground height
  and from an authored canopy height, and a look-ahead ray on a budget so the flock lifts over a ridge.

### 3. Local avoidance

Ground characters use optimal reciprocal collision avoidance. Each takes half the responsibility for each
neighbour, which gives one half-plane of allowed velocities per neighbour, and picks the allowed velocity nearest
the one steering wanted by a small linear program. The mesh's boundary edges near the character, from NAVIGATION,
enter as fixed obstacles, so a crowd does not shoulder its members off walkable ground. Boundary edges make
`thrum-nav` a dependency from WP2, unless the planner who gives WP2 its items has the game pass edge segments in.

**Why this and not another.** Each character's answer depends only on last tick's neighbours, so it runs on every
core and is deterministic by construction. It needs only the profile's add, multiply, divide and square root. It is
what Godot ships through RVO2, and a variant ships inside Photon Quantum's deterministic simulation. Force-based
avoidance, as in Unreal's Mass, is still marked experimental, needs tuning for each density and can oscillate.

Its known weakness is a dense crowd meeting head on in a narrow place, where it can lock. Ties are broken by entity
order so one side yields. Beyond that density the answer is a flow field (mechanism 7), not more avoidance.

### 4. Smart objects

A **smart object** is an entity with one or more slots: a place and facing relative to it, and tags that say what
it is for. A character asks for the nearest free slot with a tag within a radius, claims it, walks to it, uses it
and releases it. Claims made in one tick are settled in entity order, so on every machine the same character gets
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
- **A think cadence.** Options are scored every so many ticks, staggered across characters by entity index so the
  work is even, and at once when an event the game names arrives. Between thinks the current option's rules run.
- **Level of detail.** The cadence stretches with mechanism 6's tier. The game's scoring code is the same in every
  tier and is told how long it has been since it last ran.
- **A record.** The last scores of each character are kept where the dev link and the tools page can show them, so
  a developer or an agent can ask why the deer went to the river.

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

The game sets the radii and may leave tiers out. A tier is world state, changes with hysteresis and is the same on
every machine. The character is the same entity in every tier, as in Assassin's Creed Origins and Kingdom Come:
Deliverance II, and the game's code does not branch on the tier.

How each tier is drawn is a separate matter, decided for each view by [ANIMATION](../ANIMATION/DESIGN.md).

### 7. Flow fields

Where thousands share a few goals, each character reads its direction from a field instead of searching. A field
holds, for every cell or nav polygon, the direction of least cost to the goal. It is built outward from the goal on
a per-tick allowance counted in cells, as NAVIGATION's tiles are, and reused by every character with that goal.
This is the technique for a swarm, and it waits for a game that asks.

### 8. Senses and memory

A character's senses are declared as data:

- **Sight**: a range, a half-angle given as a cosine, and a line-of-sight ray against the level and chosen layers.
- **Hearing**: a rule emits a noise with a position and a radius, and characters within it hear it.
- **Proximity**: anything in the neighbour list within a small radius.

Senses run on the think cadence. Line-of-sight rays are the cost, so each tick has an allowance of rays, served
round-robin in entity order. A sense that is not served this tick keeps what it knew.

What a character knows is a short list of **percepts** on the entity: who or what, where it was last sensed, when,
by which sense and how strongly. A percept ages and is forgotten after a time the game sets. That list is the
memory. It is world state, so it is saved, digested and replayed. Who counts as friend or foe is a layer mask.
Awareness meters, light and stealth rules are a game's, built on percepts.

### 9. Bots and rivals

A racer's rival is a bot: a player seat whose input a rule writes. The same kernels serve it. Following the course
and avoiding other craft give a wanted velocity, and the game's rule turns that into stick and throttle. The
racer's work package states avoidance along a course, in distance along it and offset across it, and waits for
[SIM-3D WP6](../SIM-3D/DESIGN.md#a-guided-move-at-speed-wp6)'s guided move.

### 10. Ambient swarms

Distant birds, fish, insects and leaves that no rule reads are not NPCs. They are an effect: positions simulated
by a compute pass on the scene effect graph with the same flock terms, drawn as instances animated in the vertex
shader, as ABZÛ's fish are. This is where the GPU does the whole job, on the Mac and in Chrome. It is named here
because it shares the steering arithmetic, and it is the last work package because nothing waits for it. A rule
package may not depend on `thrum-render` or `wgpu`, so the compute pass and its drawing live in a presentation
crate outside `thrum-npc`, which shares only the steering constants and types.

## Range

- **Population.** V1's representative scene has 1,000 to 2,000 movers, and SIM-2D's reference crowd has 10,000
  bodies. WP1 measures the neighbour pass and steering at 2,000 in 3D and 10,000 in 2D and records them, under
  whatever load the machine has. No number here is a budget, and the record claims nothing about scaling with
  cores: steering alone at 2,000 bodies is too small a job for more cores to shorten.
- **Group size.** From a pair to the whole population in one group.
- **Density.** From scattered animals to bodies touching. The head-on narrow case is named as a limit.
- **Dimensions.** Ground characters in a 3D level, flyers in 3D, and bodies in a 2D level.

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
| **The conformance command** | `scripts/npc_conformance.py`, which reproduces the retained digests on a target |

**Used.** SIM-2D's and SIM-3D's indexes, rays, ground height and kinematic move, as they are. NAVIGATION's queries
and boundary edges. The rules profile as SIM-2D left it. No contract's text changes: C03 already makes game and AI
the source of intent and physics the owner of the resolved pose.

**For `GAME-SDK`'s planner.** Each interface is a rule parameter at extension point 1 of
[the extension map](../GAME-SDK/DESIGN.md#the-extension-map), and smart objects and senses add components. A game
that uses none of it pays nothing. The names a game writes are the SDK's to choose in the work package
[track 10](../ARCHITECTURE.md#track-10-game-ai) names, which writes three small programs against them before the
later work packages here are given items.

## Risks

- **Flocks that look mechanical.** Boids read as boids when every member has the same weights and speed. The first
  visible work package varies them by a keyed random number for each member and is judged against wildlife in a
  shipped game.
- **Avoidance jitter at rest.** Reciprocal avoidance can make standing characters shuffle. Characters using a slot
  or standing still are fixed obstacles to their neighbours.
- **Scored choice that flaps.** Two options with close scores alternate. The commitment bonus and minimum stay are
  in the mechanism for that, and the record shows it when it happens.
- **A thin layer nobody uses.** If the SDK's three programs find a game writes its decisions more easily without
  the scored choice, that part is dropped and the rest stands.
