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

The owner's second request of 9 December 2026, as the lead gave it: dogfood the game AI plan across several kinds
of game "so the SDK base design is solid and expands cleanly, without planning every feature". Six agents each
wrote a whole game against this design, NAVIGATION, ANIMATION and the game SDK: a wildlife game, a stealth game,
a 2D colony game, an online racer, a co-op horde game and a town-life game. All six kept the boundary and the
kernels. [What the six games changed](#what-the-six-games-changed) lists what this design took from them and
the report finding each change answers.

The owner's request of 10 December 2026, as the lead gave it: "the game-AI plan must become a modern, intuitive
and expressive SDK for 2026". The lead named four gaps. Two are answered here: behaviour that unfolds over time
is [mechanism 11](#11-routines), and the order of the engine's passes is the engine's to know
([the standard order](#the-standard-order-of-the-passes)). A third, characters driven by a language model, is
answered in the SDK and needs no type here ([Not built](#purpose-and-scope), below).
[What the owner's four gaps changed](#what-the-owners-four-gaps-changed) records each change against its gap.
The names in mechanism 11 are the planner's and have not been through a dogfood round, which follows this plan.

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

- **No visual editor, no behaviour asset, no script language.** Thrum's surface is Rust written by developers
  and coding agents. Engines ship trees and graphs as an editor for people who do not write code. A
  [routine](#11-routines) is a value a game writes in Rust, and its nesting stops at the four forms
  mechanism 11 names: it is not a general tree with blackboards, services and decorators.
- **No planner.** Goal-oriented and task-network planning suit games with long action chains. A game that needs
  one writes it on these kernels and hands each character its steps by starting a routine on it (mechanism
  11), and it comes here only when a second game asks.
- **No model runs here.** No learned policy and no language model is evaluated in a tick, by any crate of this
  module. A learned policy needs training infrastructure no proof of concept has. A language model is slow, is
  not deterministic, and its answer differs between machines. What such a model says reaches a character as
  **advice**, which the game SDK admits as input at a tick
  ([the SDK's entry](../GAME-SDK/DESIGN.md#advice-from-outside-the-tick)). A game's rule turns it into a
  consideration, a held choice or a started routine, all of which exist here already, so `thrum-npc` has no
  type for advice.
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
8. Say what a character does once it has chosen as steps over time (walk to the water, drink for ten seconds,
   lift the head, leave) without writing a timer or a sub-state, and have everything a step took given back
   when the character is interrupted.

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

**A group** is what a scene declares for this pass: which bodies are its members, how many neighbours each
gathers and within what radius. It is fixed for the scene. A herd, a band or a squad that forms and breaks while
the game runs is not a group. It is an entity of the game's own that its members name, and what they share, such
as a goal or an alarm, is that entity's components.

**Where a kernel runs.** Each kernel is a pass the host places in the tick's written order, as a game places a
rule. A pass reads what stands when it runs. For the member it is working on, that includes what the game's
rules above it wrote this tick, such as its goal. Of every other body it reads the place and velocity the
neighbour pass gathered. It writes only the output of the entity it is working on, which no kernel of the same
pass reads. So members can be processed in any order on any number of cores and the result is the same bits.

#### The standard order of the passes

The passes have one order in which each reads what the one before it wrote this tick, and the engine knows
it, so no game has to:

| Order | Pass | Why it stands here |
|---|---|---|
| 1 | Tiers | Every later pass skips the Dormant and stretches its interval by the tier |
| 2 | Neighbours | Gathers each group's lists after the tiers have cut a Reduced character's list and taken the Dormant out of every list, and before the proximity sense, steering and avoidance read them |
| 3 | Senses | Percepts are renewed before anything decides on them |
| 4 | Think | Scores on this tick's percepts |
| 5 | Act | Runs the step of the choice made this tick (mechanism 11) |
| 6 | Routes, which is NAVIGATION's and the host's | Serves the goal a step or a rule set this tick |
| 7 | Steer | Walks to this tick's corner |
| 8 | Avoid | Corrects this tick's wanted velocity |
| 9 | Walk, the game's movement rule or the host's standard one | Moves by the final intent |

`thrum-npc` gives this as data: for each pass, the passes it must follow and one sentence saying what goes
wrong when it does not, such as "avoidance before steering corrects last tick's wanted velocity, so every
character lags its goal by a tick", or "senses before the neighbour pass read last tick's lists, so a character
senses and steers round bodies where they were". A host uses it twice. It places all the passes in this order from one
declaration, and it refuses, before the first tick, a list written by hand that breaks the order, with that
sentence. A pass may be left out, and the same data says what needs each: a group needs the neighbour pass, a
group that declares avoidance the avoid pass, a character with senses the sense pass, a choice the think pass, a
routine the act pass. So the gather is a pass with a name of its own and is folded into no other: a scene that
leaves the senses out keeps its neighbour lists. A game that means to break the order says so for that pass, and
the host then lets it stand.

The flow-field settle (mechanism 7) and the course kernel (mechanism 8) are built on request and are not in
this order yet. Each joins it, with its row, its sentence and what needs it, in the work package that builds it,
WP7 and WP8.

### 2. Steering

The engine provides Reynolds' steering terms over the neighbour list and the level: seek, flee, pursue and evade
a moving body, arrive at a place with a facing, wander, follow a path's next corner, follow a flow field, keep
apart, match heading, keep together, follow a leader, and stay inside a region or an altitude band. A term is a
function of one member, its neighbour list and the level that returns a wanted velocity, so a term added later
changes no other. A game combines them with weights and gives speed, acceleration and turn-rate limits. The result
is a wanted velocity. Wander draws from the profile's keyed random function, so it replays.

Two compositions are named because the first games need them:

- **A herd** is ground characters with the flock terms, a shared goal reached through
  [NAVIGATION](../NAVIGATION/DESIGN.md)'s path corners, and local avoidance as the final word. The herd's
  shared state, such as a goal or an alarm, is on the game's own herd entity, as Horizon's herds carry theirs.
  The corner a member walks to is data on the entity. The host copies it there from the member's
  [route](../NAVIGATION/DESIGN.md#11-routes), which holds the path, asks again when the goal moves or the path
  goes stale or runs out, and says when the way ahead is a nav link or a gate. No game rule follows a path by
  hand.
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

A source holds one kind. Boundary edges are right for a body of the radius their mesh was built for. So a group
may be connected to more than one source, one for each nav agent its members walk as, and a member reads the
edges of its own nav agent: a brute and a creeper, or a wagon and a settler, share a group and each keeps to its
own mesh. A group connected to one source has members of that one radius. The listed edges of the headless reference scenes and of WP2's
density record are wall edges.

Avoidance is solved in a plane: the level's plane in 2D, and the horizontal plane for ground characters in a 3D
level, whose height the kinematic move settles. Flyers do not use it, and keep apart by the steering term. A
neighbour that runs no avoidance of its own is given no share, and the member takes the whole responsibility for
it: a player's walker, a body on another layer that the game says does not avoid, and a character that is standing
still, using a spot or crossing a nav link. A character crossing a nav link is moved by its game and runs no
steering until its route says it has landed.

**Why this and not another.** Each character's answer depends only on last tick's neighbours, so it runs on every
core and is deterministic by construction. It needs only the profile's add, multiply, divide and square root. It is
what Godot ships through RVO2, and a variant ships inside Photon Quantum's deterministic simulation. Force-based
avoidance, as in Unreal's Mass, is still marked experimental, needs tuning for each density and can oscillate.

Its known weakness is a dense crowd meeting head on in a narrow place, where it can lock. Ties are broken by entity
order so one side yields. Beyond that density the answer is a flow field (mechanism 7), not more avoidance. WP2
records where that density lies, on one doorway with opposing groups of growing size.

### 4. Smart objects

A **smart object** is a set of **spots** with one owner. A spot is a place and facing relative to its owner, and
tags that say what it is for. The owner is an entity, such as a stove, a kill or a hero ringed by eight melee
places, or a piece of the level, for a valley's hundreds of drinking places and the thousands of perches on trees
that are placements and never entities. A spot leaves with its owner.

- **Finding.** A character asks for the nearest spot with a tag within a radius of a point. It may narrow the
  question to one owner ("my own anvil", "this tavern"), give a least distance ("a fishing place at least 150 m
  from here") and leave out owners by a test of the game's own. The nearest is by squared distance, then by the
  owner's order, entities in entity order before level pieces in piece order, then by the spot's place on its
  owner. A spot another character holds is not offered. A spot the asker itself holds is offered as free, so an
  option to keep using what it holds does not collapse the tick after it begins.
- **Claiming.** Any entity may claim a spot, a player's character too. A claim made by a rule that runs
  serially is answered at once, in the order the calls are made: rules run in the written order and a query
  visits in entity order, so the same character gets the seat on every machine and it knows in the same tick.
  A claim made inside a parallel pass is a request, and the requests of one pass are settled in entity order
  when the pass ends, with an event for each one refused. A spot never has two holders.
- **Ending.** A holder releases its spot. When the owner despawns, is disabled or has its spots closed, its
  claims end and each holder gets an event. When a holder despawns, its claim ends and the spot is free. A rule
  may close an owner's spots and open them again, as a stall shuts for the night, without disabling the owner.
- **Claims are world state**, digested and restored by a rewind, and a tier changes none: a Dormant holder keeps
  its spot until its game releases it.

The reservation is the engine's part. What using a spot means (drink for a while, then lift the head) is the
game's rule.

### 5. Choosing

A character's current choice is plain data on the entity: which option, which target if the option has one,
since when, the option before it and whether it changed this tick. The engine adds these around the game's
own code:

- **A scored choice.** The game lists options, each with considerations: a number from the world (thirst,
  distance to water, light, alarm) passed through a response curve. An option may be scored once for each of
  several targets the game lists, such as each friend in sight or each disturbance heard, and each pairing is a
  candidate of its own, so "investigate that pebble" is weighed against "creep toward that thief" inside the
  scorer and in the record. A candidate's score is the product of its considerations, each first compensated
  for their number: with n considerations a value v counts as v + (1 − v) × (1 − 1/n) × v, as in Dave Mark's
  infinite axis utility system. That narrows the gap between an option described by many considerations and
  one described by few, and does not close it: at equal values of 0.5, six considerations score 0.126 against
  two's 0.391, where the plain products are 0.016 and 0.25. The scores are equal only when every value is 0 or
  1. A consideration of zero still gives zero. The highest wins, with a bonus for the current
  candidate and a minimum stay, so a character commits. Ties go to the earlier option, then the earlier target.
- **Held by the game.** A rule may hold a character to an option and target until it lets go: a player's
  order, a knock-out, a ridden horse, a role a pack's plan hands out. While held, nothing is scored and the
  record says the game holds it. This is where a planner plugs in: it is the game's code that calls the hold.
- **Done.** A rule may say the current option is finished or has failed. That ends its bonus and its minimum
  stay and marks the character to think now, and the record says so. A finished meal is not held for the rest
  of its minimum stay.
- **A think cadence.** Options are scored every so many ticks. Each character is given a **think number** when
  it joins its group, from a counter its group keeps in world state, and scores on the ticks that number falls
  on. So the work
  is even, and a spawn or a death moves no other character's turn. **Think now** is a mark on the character,
  which is world state: an event the game names sets it on the entity the event is about, and so do done and a
  sense that says so. The mark stays until the character's next think pass, which scores it whatever its turn.
  So it does not matter where in the tick's written order the rule that sent the event stands. Between thinks
  the current option's rules run.
- **Level of detail.** The cadence stretches with mechanism 6's tier. The game's scoring code is the same in
  every tier and is told how long it has been since it last ran.
- **A record.** The last scores of each character are kept where the dev link, the tools page, a test and a
  game's own frame function can show them, so a developer, an agent or a player can ask why the deer went to
  the river. For each candidate it holds the option, the target, the score and, for each consideration, the
  number read and what the curve made of it, then the candidate that won and the reason: highest score, kept by
  the bonus, held by the minimum stay, an event, done, or held by the game. `thrum-npc` gives it as plain data
  and as lines of text. It is not world state and is in no digest. Showing it is the SDK's.

This is the shape Unreal's StateTree settled on (states, selection when something changes, tasks with a lifetime)
with scored selection in place of a hand-ordered tree. The states and their selection are this mechanism. The
tasks with a lifetime are [mechanism 11](#11-routines): what a character does once it has chosen. A game with an
option that is one line, such as "flee from that", may still write it as a rule gated on the choice.

### 6. Simulation level of detail

Every character belongs to a tier, decided from its distance to the nearest **point of interest**: an entity the
game marks, normally each player's character, and the same marker NAVIGATION builds tiles round. The tiers are:

| Tier | What runs |
|---|---|
| **Full** | Every tick: steering, avoidance, senses and choice at their set cadence |
| **Reduced** | Steering and choice every few ticks, staggered. Fewer neighbours. Senses at a longer interval |
| **Far** | Follows its path without avoidance, and keeps apart from a short neighbour list so a far crowd does not pile into one line. Its wanted velocity is worked out at a long interval and held between, so the game's movement rule still moves it every tick |
| **Dormant** | Out of the collider index, and out of the game's queries unless a rule asks for the dormant. No kernel runs for it. Its place follows its itinerary |

The game sets the radii and may leave tiers out, and a character that would be in a tier left out is in the next
one outward. The pass reports how many times each kernel ran in each tier.

**Limits the game sets.** Distance is not the only reason. A game may set two limits on a character, and the
tier is the distance's tier held within them:

- **Kept awake.** The farthest tier the character may fall to, for a chief who must decide when his band routs
  though no player is near.
- **Made dormant.** The character is Dormant whatever its distance, until a tick the game names or until a rule
  wakes it: a townsperson indoors, a sleeper in a den, a traveller off the map.

**A Dormant character's place has one owner.** An **itinerary** is the game's data on the character: points in
order, a speed, a wait at each, and whether it loops. A character that falls Dormant while it follows a route
takes the rest of that route as its itinerary, and one with no itinerary stays where it is. At the Dormant
tier's long interval the tier pass works out where the itinerary puts the character after the ticks that have
passed, by arithmetic and never by stepping, and the host writes that place to its transform. So a rule that
asks for a Dormant character reads a place at most one interval old, and no game keeps a second account of where
its sleepers are. When the character wakes, because a point of interest came near, its limit ended or a rule
woke it, the host puts its place on the nearest point of the navigation mesh, it joins the collider index for
the next tick, and an event says it woke.

**Finding the dormant.** Dormant characters are kept in a coarse grid by place, so "the dormant within this
radius" is a question a rule can ask, as a scream wakes the dens near it, without walking every sleeper.

A tier is world state, changes with hysteresis and is the same on every machine. The character is the same
entity in every tier, as in Assassin's Creed Origins and Kingdom Come: Deliverance II, and the game's code does
not branch on the tier: its scoring is told the time passed, and its movement and sensing rules never meet a
Dormant character, because their queries do not.

How each tier is drawn is a separate matter, decided for each view by [ANIMATION](../ANIMATION/DESIGN.md).

### 7. Flow fields

Where thousands share a few goals, each character reads its direction from a field instead of searching. A **flow
field** holds, for every **node**, the cost of the cheapest way to the nearest of its goals and the neighbouring
node that is cheapest.

**Nodes come from the ground source** the host connects, with the edges between them and a cost for each:

- A node is a cell of a square grid on one floor a walker can stand on. In a 2D level a cell has one node. Over
  a 3D level a column of cells has a node for each such floor, so a quay and the roof above it are two nodes,
  and a usable nav link is an edge between the nodes at its ends.
- A node's cost is one for plain ground and more where the ground source says: costly ground, and a kind of
  obstacle the field is told may be crossed at a high cost. So a horde makes for the weakest wall, and a sealed
  colony is not a place with no way in.
- A field is built for one nav agent's ground, so a wide body reads a field of its own.

A read gives a character the direction, the cost left to the goal and what kind of node is ahead, so a raider
knows its next step is a wall to break.

**Settling.** The field is settled outward from its goals in order of cost, ties by node index, on a per-tick
allowance counted in nodes, as NAVIGATION's tiles are. Its goals, how many nodes it has settled and its
generation are world state, in the digest and restored by a rewind. The costs and directions are derived, as
SIM-3D's indexes are, and are worked out again from that state when they are missing. So a field is ready on the
same tick on every machine.

- **Goals that move.** New goals wait for the generation that is settling to finish, and the next generation
  starts from them. So a field follows moving heroes at the rate it can settle and always finishes. While a
  generation settles, the one before it stays readable for every node the new one has not reached. The goals of
  both are world state, so the older one is derived again like the newer.
- **Ground that changes.** When the host says nodes have changed, the field starts again at once, because the
  older generation is a function of ground that no longer exists. A character on a node the new generation has
  not reached keeps the direction it last read, which is world state on the character, and steers straight at
  its goal only when it has never read one.

Every character with the same goals reads the same field, and keep apart or local avoidance still has the final
word. This is the technique for a swarm, and it waits for a game that asks.

### 8. Senses and memory

A character's senses are declared as data:

- **Sight**: a range, a half-angle given as a cosine, and a line-of-sight ray against the level and chosen layers.
- **Hearing**: a rule emits a noise with a position, a radius, a kind of the game's own and the entity that made
  it, and characters within it hear it. An alarm bark and a snapped twig are two kinds.
- **Proximity**: anything in the neighbour list within a small radius.

Sight and proximity run on the think cadence. Line-of-sight rays are the cost, so each tick has an allowance of
rays, served round-robin in entity order. Range, cone and layer are tested first and cost no ray. A sense that is
not served this tick keeps what it knew. Hearing costs no ray and does not wait for the cadence: a noise reaches
every character in its radius in the first sense pass after it is made, found from the noise outward through the
index, and a character's senses may say that a kind of noise marks it to think now. So a bell turns every head
together.

**How visible a target is** is the target's own data: a factor the game writes on it, which scales the range it
is seen at. A photographer crouched in bracken and one on a skyline differ by that number, and a thief in the
dark beyond the scaled range costs no ray.

What a character knows is a short list of **percepts** on the entity: who or what, where it was last sensed, when,
by which sense and how strongly, and whether the last test that was actually made of it still sensed it. That
last part tells "behind a pillar now" from "the ray went to another guard this tick". Sensing the same thing
again renews its percept. A rule may also write a percept, with a sense kind of the game's own: scent on the
wind, a grudge from a ram, a position a shouting guard passes on. It is renewed, aged, forgotten, saved and read
like any other, so a game with a sense the engine lacks keeps no second memory. A percept of an entity that has
despawned is forgotten. The list has a size the game
sets, and when it is full the percept sensed longest ago gives way. A percept ages and is forgotten after a time the game sets. That list is the
memory. It is world state, so it is saved, digested and replayed. Who counts as friend or foe is a layer mask.
Awareness meters, light and stealth rules are a game's, built on percepts.

### 9. Bots and rivals

A racer's rival is a driven character: an entity whose action map a rule writes and whose craft the players'
own control function moves, which the SDK gives in any number. A bot is a player's seat whose input a rule
writes, and it stands in for a person who is away. The same kernels serve both. Following the course and
avoiding other craft give a wanted velocity, and the game's rule turns that into stick and throttle. The
racer's work package states avoidance along a course, in distance along it and offset across it, and waits for
[SIM-3D WP6](../SIM-3D/DESIGN.md#a-guided-move-at-speed-wp6)'s guided move.

**Along a course.** A rival reads its place from the guided move: its distance along the course, its offset across
it and the corridor's limits there. A **racing line** is the game's data: the offset to hold and the speed to
hold it at, at each distance along the course. The kernel gives a wanted speed and a wanted offset, and the game's rule turns them into the
guided move's lateral request and its own throttle. Alone, a rival closes on its line. A rival catching a slower
craft ahead, within a look-ahead the game sets, moves to the side with more room and passes, and equal room is
settled by entity order. Where neither side has room it matches the speed of the craft ahead until one does. The
craft being passed holds its line. Who is ahead is measured along the course through its authored connections, so
a craft on the other arm of a crossing is not ahead and the lap seam is not a gap. Neighbours come from
mechanism 1's pass over the craft's layer. The kernel works out each craft's view along the course to do this,
and gives it to the game as an output: for each neighbour its gap along the course, its offset across it, how
fast the gap is closing and which side it is on, and the room to the left and right. Defending, drafting, the
standings and a slipstream all read that view. Blocking, slipstreaming, difficulty and a rival's temper are the
game's.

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

### 11. Routines

A choice says what a character wants. What it then does usually takes time and several parts: walk to the
water, drink for ten seconds, lift the head, leave; or go to where the thief was last seen, look about, try
four hiding places, give up after forty-five seconds. Written by hand that is a timer, a sub-state and a
clean-up branch for each part, in every game, and the clean-up is where games go wrong: a deer startled on
its way to the water keeps the spot it claimed. A **routine** is that behaviour written once, as data.

**A routine is an ordered list of steps, and a step has a lifetime.** A step begins, runs on each tick until
it ends, and ends in exactly one of four ways:

| Ending | When |
|---|---|
| **Succeeded** | The step did what it was for: arrived, waited its time, finished its own work |
| **Failed** | It cannot: no way there, no free spot, the target is gone, or the game's own step says so. A failure carries a reason, one of the engine's or a name of the game's |
| **Timed out** | Its time limit passed. Any step and any routine may have one |
| **Interrupted** | Something outside ended it: the character chose again, a rule started another routine on it, or it despawned |

**Whatever a step took, its ending gives back, whichever ending it is, but for a spot it reached.** A begun
step ends exactly once. The engine's steps drop the route they asked for and clear the activity, the look and
the steering they set. A game's own step gets the ending and does the same for what it took. This one rule is
why a routine is the engine's and not a pattern in a guide.

**A claimed spot is the one thing that outlives its step, and the routine holds it.** The character drinks at
the spot in the steps after the one that claimed it, so the claim has to last through them:

- When "claim a spot and go to it" fails, times out or is interrupted, its ending releases the spot, as it
  gives back everything else.
- When it succeeds, the claim passes to the routine the step is written in, which is the list that step is
  in, whether directly, among "the first that can" or alongside. That routine holds the spot until a "leave the
  spot" step of its own, or until the routine itself ends, as succeeded, failed, timed out or interrupted.
  Either way the spot is released in that tick. So a bark in the middle of a drink frees the spot, and a
  routine that forgets its "leave the spot" still frees it at its end.
- A routine used as a step gives back the spot it holds when it ends, so a spot that later steps of the outer
  routine use is claimed in the outer routine.
- A routine holds one spot at a time: a claiming step that succeeds while its routine holds another releases
  the other. When a claim ends from outside (mechanism 4: the owner despawned, was disabled or had its spots
  closed) the routine holds nothing from then, and "leave the spot" with nothing held succeeds.

**The engine's steps** are data, with no code of the game's: go to a place, an entity, the choice's target or a
spot; claim a spot with a tag, go to it and stand on it facing its way; leave the spot held; wait for a time;
do an activity for a time or until a condition of the game's holds; face or look at something; steer by any of
mechanism 2's terms (flee, pursue, wander, follow a flow field or an itinerary) until a distance or a
condition; make a noise; send an event. A place may be given by a read-only function of the game's that runs
when the step begins, so "the next hiding place" needs no step of its own.

**A game's own step** is a function with the shape of a think function: the character's own components, any
read-only parameter, and the step's own small state, a plain data type of the game's that starts at its
default when the step begins. It is called when the step begins and on each tick it runs, is told the time
since it last ran, and answers running, succeeded or failed. It may name a second function for its ending.

**Nesting has four forms and no more**, each because a dogfood game hand-wrote it:

- **One after another.** The list itself. The first step that fails or times out ends the routine that way.
- **A routine as a step**, so a sweep is written once and used inside a search. It may repeat a number of
  times or until it fails. Repeating until it fails is a way to stop and not an error: the form ends as
  succeeded the first time the routine inside fails or times out.
- **The first that can.** Several steps tried in order until one succeeds: the near spot, else the far one,
  else wait. An alternative that times out is passed over as one that fails is, and the next is tried. The
  form fails when none succeeded, with the last one's reason.
- **Alongside.** One step runs beside a main step and is ended with it: look at the quarry while going to it.

Nesting is at most four deep, refused when the game is described. There are no conditions that re-test every
tick up the tree, no shared blackboard and no parallel branches that each move the body: those are what make
a behaviour tree hard to read and to debug, and a character that needs to reconsider does it by choosing
again.

**Joined to the choice.** A game gives an option its routine once, when it describes the scene.

- When the option wins, its routine begins, with the choice's target as the routine's.
- When the routine succeeds, the option is done, as if a rule had said so (mechanism 5). When it fails or
  times out the option is done and marked failed, with the step and the reason, and the next scoring is told,
  so a game's considerations can keep a character from walking straight back to the spot it could not reach.
- The choice is still scored on its cadence while a routine runs. When another candidate wins, by score past
  the bonus and the minimum stay or because an event marked the character to think now, the running step is
  interrupted and the new option's routine begins. So a bark ends a drink, with no line of the game's.
- **A step may hold the choice** until it ends: a jump that has left the ground, a door half open. The record
  says a step holds it.
- **A rule may start a routine on a character directly**: a player's order, a captain's plan, a scripted
  moment. It holds the choice until it ends, as mechanism 5's hold does. This is where a planner plugs in.
- An option with no routine works as before: rules of the game's gated on the choice.

**Where it runs.** The act pass, after the think pass and before routes and steering. It writes only the
entity it is working on: its steering want, the goal it wants a route to, its activity and look, and its
claim requests, which are settled in entity order when the pass ends as mechanism 4 says. The host connects
what is not this module's: it makes the route in NAVIGATION and gives back arrived, no way or the link
ahead, and it copies the activity and the look to the components ANIMATION reads. A game's own steps run
inside the pass on the same terms. So the pass runs on every core and gives the same bits. Routes run after
act, so a go-to step that asks for a route in one tick reads the host's answer in the next act pass: "no way"
ends the step a tick after it began, and the record dates the failure to that tick. That lag is the order
working and not a defect.

**What is world state.** The **cursor**: which routine, which step at each depth, the tick each began, the
repeats left, the spot each routine holds and the step's own small state. It is digested, restored by a rewind, sent
to a joiner and saved. The routines themselves are part of the description of the game, the same on every
machine, and are not state. **This is why a routine is a list and not a coroutine.** An `async` function or
a generator would read better still, but its progress lives in a suspended frame that cannot be digested,
compared with another machine's, rewound by eight ticks or written to a save.

**Tiers.** A Full character's step runs every tick. In the Reduced and Far tiers it runs at the tier's
interval and is told the time since. For a Dormant character no step runs. Waits and time limits are
comparisons of ticks, so they have passed when it wakes, and a character that fell Dormant on its way
somewhere follows the rest of that route as its itinerary (mechanism 6). The step that was running runs
again on waking, told the time since.

**The record.** Mechanism 5's record gains what a character is doing: its routine, the step at each depth,
how long the step has run against its limit, the spot its routine holds, and how the last few steps and
routines ended, with the reason.
"Drink: at the spot, drinking, 3.2 s of 10 s" and "Search: failed at go to, no way" are lines of it. Like
the scores, it is not world state.

**Why this and not another.** Three shapes were weighed. Timers and sub-states in the game's rules are what
all six dogfood games wrote: nothing to learn, and every game's clean-up is its own bug. A behaviour-tree
runtime is what Unity Behavior and Unreal's older trees ship: it expresses this, with an editor's worth of
node kinds, and it puts selection in the tree, where this design already has a scored choice that explains
itself. Tasks with a lifetime under a selected state is what Unreal's StateTree and Photon Quantum's
deterministic bot SDK settled on, and it is this mechanism, with the state held as plain data so that a
rewind and a joiner need nothing special.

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
| **Smart objects** | Mechanism 4: spots, owners, tags, find, claim, release, closing, the event that a claim ended |
| **Scored choice** | Mechanism 5: considerations, curves, targets, commitment, hold and done, cadence and the record of scores |
| **Routines** | Mechanism 11, from WP10: steps and their four endings, the engine's steps, a game's own step, the four forms of nesting, the cursor, and the record of what a character is doing |
| **The standard order** | Mechanism 1: for each pass, the passes it must follow, what needs it, and the sentence that says what goes wrong |
| **Tiers** | Mechanism 6: points of interest, radii, the limits a game sets, the tier of each character, the itinerary and the place of the dormant |
| **Senses and percepts** | Mechanism 8: sight, hearing by kind, proximity, how visible a target is, and percepts a rule writes |
| **Flow fields** | Mechanism 7, from WP7: goals, the ground source's nodes and costs, the allowance, the field a character reads |
| **Rivals on a course** | Mechanism 9, from WP8: the racing line, the wanted speed and offset, the view along the course |
| **Ambient swarms** | Mechanism 10, from WP9, in `thrum-npc-ambient`: a swarm's region, band, count and instance mesh |
| **The conformance command** | `scripts/npc_conformance.py`, which reproduces the retained digests on a target |

**Used.** SIM-2D's and SIM-3D's indexes, rays, ground height and kinematic move, as they are. NAVIGATION's queries
and boundary edges, connected by the host and never called from `thrum-npc`. From WP8, SIM-3D WP6's guided move
as it delivers it. From WP9, EFFECT-GRAPH's passes and `thrum-render`'s scene contributions, as they are, from
`thrum-npc-ambient` alone. The rules profile as SIM-2D left it. No contract's text changes: C03 already makes game and AI
the source of intent and physics the owner of the resolved pose.

**For `GAME-SDK`'s planner.** Each interface is a rule parameter at extension point 1 of
[the extension map](../GAME-SDK/DESIGN.md#the-extension-map), and smart objects and senses add components. A game
that uses none of it pays nothing. The names a game writes were settled from the six games and are in
[the SDK's entry for non-player characters](../GAME-SDK/DESIGN.md#non-player-characters). GAME-SDK WP35 and
WP36 build them as the kernels land, and no work package here waits for the SDK any longer: the six games did
what its three small programs were to do. Mechanism 11's routines and the standard order were added on
10 December 2026 and have not been through a dogfood round: their SDK words are in
[characters at a glance](../GAME-SDK/DESIGN.md#characters-at-a-glance), and GAME-SDK WP36 builds them after
WP10. The items of WP3 to WP8 were changed on 9 December 2026 from what the
six games found.

## What the host connects

`thrum-npc` reads the navigation mesh through nothing of its own. The host, which is a reference scene, the
proving ground or the game SDK, connects these:

- **The corner to walk to**, as data on the entity, copied by the host from the member's NAVIGATION route
  (mechanism 2). A reference scene with no mesh writes it from authored points.
- **The edge source**, which gives avoidance the fixed edges near a point and says whether they are wall edges
  or boundary edges (mechanism 3). NAVIGATION's boundary-edge query is connected as boundary edges.
- **The ground source**, which gives a flow field its nodes, their edges and their costs (mechanism 7): a grid
  over SIM-2D's fixed collision in a 2D level. In a 3D level the host builds it for one nav agent and one query
  filter, from queries NAVIGATION and SIM-3D already give and nothing new:
  - **Floors.** NAVIGATION's nearest point, asked from a cell's centre at steps of the nav agent's height up
    the level's height. Each answer reaches no further than that height, so the steps miss no floor, and each
    separate answer that lies in the cell is a node.
  - **Edges.** Two nodes in neighbouring cells are joined where NAVIGATION's straight walk between them
    succeeds under the filter, so a wall, a drop and an area the filter refuses all leave no edge. NAVIGATION's
    nav links near a point give an edge between the nodes at a link's ends, for the kinds the filter takes.
  - **Obstacles crossed at a cost.** A cell with no floor, where SIM-3D's fixed collision on a layer the field
    is told may be crossed stands beside a node, is a node of that kind at that layer's cost.
  - **Not given.** No NAVIGATION query says which nav area a point is in, so a 3D field does not apply a
    filter's cost multiplier for an area: every floor node costs one. It is a named expansion below.
- **The place of the dormant.** The tier pass gives where each Dormant character's itinerary puts it, and the
  host writes the transform, suspends the character's route, hands the pass the rest of that route as an
  itinerary, and puts a waking character on the mesh (mechanism 6). `thrum-npc` writes no transform.
- **What a step asks for.** The act pass writes, on the entity, the goal a step wants a route to, and the
  activity and look a step set (mechanism 11). The host makes or drops the route in NAVIGATION and writes back
  arrived, no way or the link ahead, and copies the activity and the look to the components ANIMATION reads. A
  reference scene with no mesh answers from authored points.
- **The order of the passes.** The host places the passes from the standard order's data, or checks a list the
  game wrote against it and refuses a wrong one before the first tick (mechanism 1).
- **The wanted motion ANIMATION reads.** After avoidance the host copies a character's intent, its wanted
  velocity and facing, to the wanted motion
  [ANIMATION](../ANIMATION/DESIGN.md#the-wanted-motion-and-the-wanted-path) builds a motion-matched body's
  path from, with the **stop ahead** where the character has one: the place of its arrive, or the corner its
  route gave when NAVIGATION says that corner is the last. Both are already the host's, so no kernel changes,
  `thrum-npc` writes nothing new, and a character with no motion database costs nothing. A reference scene
  writes it from its authored points.
- **The movement rule.** Every kernel ends at an intent. The game's rule moves the body, and the SDK offers a
  standard one for a game that wants no more than "walk by intent": the kinematic move near the players and a
  cheaper move that only holds the body to the ground for the Far tier. It is a rule in the tick's written
  order, so C03 holds.

So every kernel is tested with a list or a grid in place of the mesh, a 2D level needs no navigation mesh at all,
and NAVIGATION can change how it stores a mesh without touching this module.

## The reference scenes

**Headless.** One reference rule package, `examples/herd-3d`, and its runner, `examples/npc-run`, hold every
recorded trace of this module: the herd (WP1), the crowd (WP2), the bank (WP4), the visit (WP10), the watch
(WP5), the range (WP6), the pour (WP7) and the race (WP8). The visit is the bank's animals and a guard written
with routines: an animal walks to a drinking spot, drinks, lifts its head and leaves, and a guard goes to a
place, looks about and tries four more before giving up. Each is added beside the earlier ones and leaves their retained digests byte for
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

- **Routines grow into a behaviour tree.** Each form of nesting was asked for by a game, and the next one will
  be too. The four forms and the depth of four are limits a builder may not pass, and a fifth form is a
  planner's change with a game's report behind it.
- **A step that gives nothing back.** A game's own step that takes something and names no ending function
  leaks it on an interruption. The engine's steps cannot, and the record shows what a step holds, so a leak is
  visible on the character that has it.
- **A routine's names read badly in a real game.** The words of mechanism 11 are the planner's. The dogfood
  round that follows this plan tests them before GAME-SDK WP36 builds them.
- **The real mesh meets the kernels late.** WP2 proves avoidance against listed edges, and the navigation mesh's
  own edges arrive in WP3. WP3's headless guard holds every herd member to the mesh on a short crossing, so a
  mismatch shows there and not in a capture.
- **A crowd locks in a doorway.** Mechanism 3 names it. WP2's density record says at what size, and WP7 runs the
  same doorway on a flow field.
- **A swarm that reads as particles.** Flock terms with one weight for all give a ball of dots. WP9's inspection
  asks for travelling density and for birds out of step, against ABZÛ's schools.

- **Flocks that look mechanical.** Boids read as boids when every member has the same weights and speed. The first
  visible work package's scene varies them by a keyed random number for each member, in its own rule, because
  weights are the game's. The result is judged against wildlife in a shipped game.
- **Avoidance jitter at rest.** Reciprocal avoidance can make standing characters shuffle. Characters using a spot
  or standing still are fixed obstacles to their neighbours.
- **Scored choice that flaps.** Two options with close scores alternate. The commitment bonus and minimum stay are
  in the mechanism for that, and the record shows it when it happens.
- **A thin layer nobody uses.** This was the risk the SDK's programs were to test. All six games kept the scored
  choice and named it among what they would fight to keep, so it stays.
- **A field that lags its goals.** A field follows moving goals at the rate it can settle. On a level too large
  for the allowance, far readers act on goals several seconds old. WP7 records the settle time on its scenes,
  and repairing a field near a goal that moved is a named expansion below.
- **Dormant places that are wrong at waking.** A place worked out from an itinerary ignores what changed on the
  way, such as a gate that shut. Waking puts the character on the mesh and its route asks again from there.

## What the six games changed

The reports are in the main checkout under `tmp/sdk-dogfood-ai/<game>/REPORT.md`. A finding is written as the
game and the number of the friction in its report's section 3: W wildlife, S stealth, C colony, R racer,
H horde, T town.

| Change | Where | The findings it answers |
|---|---|---|
| "Slot" is now "spot": the SDK's `Slot` is a save slot | [4](#4-smart-objects) | W4, S10, C9, R9, H11, T3.3. Six of six |
| The engine follows the path: a member's corner comes from its NAVIGATION route | [2](#2-steering), [the host](#what-the-host-connects) | W1, S2, C3, H3, T3.8, R9 |
| A Dormant character is out of the game's queries, its place has one owner and follows an itinerary with waits, and it is put on the mesh at waking | [6](#6-simulation-level-of-detail) | W6, S6, C7, T3.2, H3. The town report named it the change that would raise its confidence most |
| A game keeps a character awake or makes it dormant for its own reasons, wakes it, and finds the dormant near a point | [6](#6-simulation-level-of-detail) | H4, T3.2, C7 |
| A Far crowd keeps apart | [6](#6-simulation-level-of-detail) | H3 |
| A flow field has nodes for each floor with nav links as edges, costly ground and obstacles crossed at a cost and not only walls, a generation that stays readable while the next settles, and readers that keep their last direction | [7](#7-flow-fields) | C2, H1. The horde report's top friction |
| A claim in a serial rule is answered at once; a spot the asker holds is offered to it; find narrows to an owner, a least distance and a test; spots close without disabling; a level piece owns spots; any entity claims | [4](#4-smart-objects) | C4, T3.3, S3, R9, H11, W4, S6 |
| An option is scored for each target, and the choice and the record hold the target | [5](#5-choosing) | S3, T3.4, R9 |
| The game holds a choice, and says an option is done | [5](#5-choosing) | W7, C5, S3, T3.4, H's siege planner |
| Scores are compensated for the number of considerations, by Dave Mark's formula as the report asked, which narrows the gap and does not close it | [5](#5-choosing) | C5 |
| A think number given at joining; think now is a mark that lasts to the next think; an event names the entity it is about | [5](#5-choosing) | S and H11 on the stagger, T3.1, R9, H11 |
| Kernels are passes in the written order, and what each reads is said | [1](#1-one-neighbour-pass-shared) | T3.1, C8, W9, R9 |
| A group is the scene's declaration; a herd, band or squad is the game's entity | [1](#1-one-neighbour-pass-shared) | W9, C9, H's squads |
| A member reads the boundary edges of its own nav agent | [3](#3-local-avoidance) | H7, C11, T3.8 |
| A noise has a kind and a maker, and is heard at once; a target has a visibility factor; a percept says whether its last test sensed it; a rule writes percepts | [8](#8-senses-and-memory) | W5, S4, S5, T3.6, R9 |
| A rival is a driven character; the course kernel gives its view along the course; a racing line holds speed | [9](#9-bots-and-rivals) | R1, R4, R6 |
| Pursue, evade and a facing on arrive; a body crossing a nav link stands aside | [2](#2-steering), [3](#3-local-avoidance) | W9, T3.5, H11 |
| The SDK offers a standard movement rule with a cheap far move | [the host](#what-the-host-connects) | H3 |
| The varied weights of a herd are the game's to vary | [Risks](#risks) | W9 |

## What the owner's four gaps changed

On 10 December 2026 the lead named four gaps in the plan the six games had tested. Gap 3, animation, is
[ANIMATION](../ANIMATION/DESIGN.md#what-the-owners-four-gaps-changed)'s.

| Gap | Change | Where |
|---|---|---|
| 1. Multi-step behaviour is hand-rolled | A routine: steps with a lifetime and four endings, the engine's own steps, four forms of nesting, joined to the scored choice, with its cursor as world state and its progress in the record | [11](#11-routines), [5](#5-choosing), WP10, and an item of WP6 for the tiers |
| 1 | The limit on trees is restated: no editor, asset or script, and a routine's nesting stops at four forms | [Not built](#purpose-and-scope) |
| 2. Too much plumbing shows | The order of the passes is the engine's data, with what each must follow, what needs each and what goes wrong otherwise, so a host places them all from one line and refuses a wrong order with a reason | [The standard order](#the-standard-order-of-the-passes), WP10 |
| 4. Language-model characters are absent | No model runs in a tick. A model's output is advice, admitted by the SDK as input, and reaches a character through a consideration, a hold or a started routine | [Not built](#purpose-and-scope), [the SDK's entry](../GAME-SDK/DESIGN.md#advice-from-outside-the-tick) |

The six reports already pointed at gap 1: the town game kept a paused timer on its own errand (T3.4), the
colony and stealth games named StateTree's tasks that can fail (C5, S3), and five games asked where a planner
plugs in.

**Named expansion points.** Each is a later feature a game asked for, with the place it plugs in. None is
planned, and none changes a mechanism above.

| Later feature | Where it plugs in | Asked by |
|---|---|---|
| A planner | The game's code above the scored choice, which starts a routine on each character (mechanism 11) | W, C, H, T, S's squad search |
| A routine made while the game runs | A planner's output as a list of steps held by the engine and reached through the cursor, as a route's path is. Until then a planner starts one declared routine after another | C's job chains, H's siege |
| A routine that carries on where it was interrupted | A step marked as a place to resume from, kept in the cursor when the routine is interrupted | T3.4 |
| A step that waits in a line for a spot | The waiting line below, as an engine's step | W4, C4, T3.3 |
| A character advised by a language model or a slow planner | The SDK's advice, read by a consideration, a hold or a started routine. Nothing here changes | The owner's gap 4 |
| A waiting line at a spot | A spot whose claim joins the back of a line and moves up as the front releases, in the claim table of mechanism 4 | W4, C4, T3.3 |
| Spots ranked by the way there | The game ranks the candidates a find returns by NAVIGATION's path length | C4 |
| Spots placed on the mesh | A spot's place put on the nearest point of a nav agent's mesh when it is found | S10 |
| Combining considerations by the highest | A consideration whose number is the larger of two, written by the game. The score stays a product | W7 |
| The choice as it was at an earlier tick | A choice is a function of committed state, so the tool scores a recorded tick again. Nothing is kept at run time | S, T3.10 |
| A record of senses: out of range, outside the cone, blocked, or not served | Beside the record of scores, from the sense pass, outside the digest | S |
| A record of steering, and of every kernel | The same record, kept only for a character being watched | H, R |
| More than one sight shape, and hearing that travels the mesh | A second sight entry in a character's senses; a hearing range measured by NAVIGATION's path length | S4, S |
| A rule of the game's on the think cadence | The cadence and its "time since" given to a rule that scores nothing, for needs that drift | T3.7, W6 |
| A Dormant herd that moves as one body | A member with no itinerary takes its herd entity's | C7 |
| A Dormant character that follows a flow field | An itinerary taken from the field's directions when it falls Dormant | C2 |
| A schedule the engine can skip ahead | The itinerary, advanced by a span of game time for every character at once | T's time skip |
| Nav area costs in a 3D flow field | The host's ground source gives each floor node its area's cost once NAVIGATION has a bounded query for the floors over a cell with each one's nav area. That query is NAVIGATION's to add | C2, H1 |
| A field repaired near a goal that moved, a field for each quarry, and a cost for crowding | Mechanism 7's settling, its goals, and a node cost from the neighbour pass's counts | H1, H10, C |
| A far mob as one entity carrying a count | Not planned: it breaks "the same entity in every tier". A game spawns from a den instead | H's 10,000 |
| Take-off, landing and climbing | ANIMATION's expansion points, with a steering term to match | W, S, H5 |
| A swarm a frame function can scare, and a 2D swarm | A few repeller points a frame function gives the ambient pass; a 2D draw for the same simulation | S, T, C |
| A cooked racing line | A content step that makes the racing line's data from the course | R6 |
| Learned rivals | A fourth writer of the same action map, evaluated on the CPU in the profile's numbers. Still not built here | R |
