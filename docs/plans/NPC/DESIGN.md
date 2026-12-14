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
The names in mechanism 11 then went through that round.

The second dogfood round of 10 December 2026: six agents again each wrote a whole game against these designs,
with no sight of the first round, the same six kinds of game. All six kept the boundary, and all six named
routines, the scored choice, spots, the record and determinism among what they would fight to keep. Five gave
the base 7 out of 10 and one 6, and each named changes to settle before it is locked. [What the second round
changed](#what-the-second-round-changed) lists what this design took, what it left and why. The owner's
instruction for the fold, as the lead gave it: "Take what makes the base right and small; reject or defer the
rest, with a sentence why. Settle the base-type decisions now, because they are cheap now and breaking later.
Keep the common case small: a default character should still be one line."

The third dogfood round of 10 December 2026: six agents again each wrote a whole game against these designs,
the same six kinds, with no sight of the earlier rounds. All six gave the base 7 out of 10, kept the boundary
and would lock the base, and what they praised most was what the second round added: course wants, known
targets, the overlay and exit activities. What was left was mostly contracts not yet written at the edges.
[What the third round changed](#what-the-third-round-changed) lists what this design took, what it left and
why. The owner's words for the fold, as the lead gave them: "fold this round in, then approve the game AI base
and unpark its work."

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
9. Take a body over for a move of the game's own, a climb, a leap or a ride, and hand it back, with one writer
   of its place at every moment.
10. Send a character after what it knows, not after where a thing truly is.
11. Have a character glance, wave or call out beside what it is doing, without leaving it.
12. Have one character hold, carry or lead another's body, a player's included, and have it given back however
    that ends.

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

**A game's rules among the passes.** An awareness meter stands between the senses and the think pass, and a
pack's plan between think and act, in half the games written against this design. So the data lets a host tie a
game's rule to a pass: directly after it or directly before it. A list made from the standard order with such
rules tied in is accepted, the tied rule keeps its place when a pass nobody needs is left out round it, and a
rule tied to a pass the list lacks is refused with both names. A game therefore never lists nine passes to place
one rule.

The flow-field settle (mechanism 7) and the two course passes (mechanism 9) are built on request and are not in
this order yet. Each joins it, with its row, its sentence and what needs it, in the work package that builds it,
WP7 and WP8. The course view stands with the neighbour pass, before the senses, and the course want stands with
steer.

### 2. Steering

The engine provides Reynolds' steering terms over the neighbour list and the level: seek, flee, pursue and evade
a moving body, arrive at a place with a facing, wander, follow a path's next corner, follow a flow field, keep
apart, match heading, keep together, follow a leader, and stay inside a region or an altitude band. A term is a
function of one member, its neighbour list and the level that returns a wanted velocity, so a term added later
changes no other. A game combines them with weights and gives speed, acceleration and turn-rate limits. The result
is a wanted velocity. Wander draws from the profile's keyed random function, so it replays.

**The want and its pace.** What a character is told to do is its **steering want**: one term or composition with
its target, such as arrive there, flee that, follow the route. A character's limits hold a speed for each
**pace** the game names. Two are the engine's, walk and run, and a game adds its own, as a deer's amble and
trot. Every want is at one pace: the walk when none is said, and the run for flee, evade and pursue. A want at a
pace the limits do not hold moves at the nearest slower one they hold. The pace is part of the want, so whatever
sets the want sets the pace and whatever gives the want back gives the pace back.

**Who moves a body.** A body has one **mover** at a time, and which it is is world state:

- **The engine's walk**, for a character with a steering want. Steering and avoidance give its intent and the
  host's movement rule moves it by that.
- **The game**, while the character's want is "moved by the game". No steering term and no avoidance runs for
  it, no intent is written for it, the movement rule leaves its place alone, and its neighbours give it no share of the responsibility, as they give none to a body that runs no avoidance. A rule
  sets that want and takes it away. A step of the game's that moves the body has it for as long as the step
  runs, and a crossing has it (mechanism 11).
- **A control function**, for a player's character, a bot's and a driven character. The movement rule never
  moves one. If it has a steering want, steering and avoidance still work out its wanted velocity and facing,
  and give them as its **steering answer**: the same two values under a name of their own, as a course answer
  is, for the rule that writes its input to read. So a bot follows a route and keeps apart as any character
  does, and where a control function writes an intent of its own for motion matching, that intent keeps its one
  writer.
- **Its holder**, while another character or a rule holds the body (below).

So a climb, a leap, a pin, a charge, a rise from the ground and a ridden horse each take the body by the one
declared way, and nothing writes a place beside the walk. This module still writes no transform: it says who the
mover is and the host and the game act on it.

**A held body.** A pin, an arrest, a rescue and a rider in the saddle each take a body from whatever moved it,
and three games of the third round wrote that as a flag the body's own code had to remember to obey. A character
or a rule may **hold** another character's body, a player's character included. The hold is a claim in the table
a carried thing is claimed in (mechanism 4), so a body has one holder and a second hold is refused. While it
stands:

- **The body's own movers stand aside.** Its control function is not run for it, the routine it was on is ended
  as interrupted, its choice is held as mechanism 5's hold does, and a routine a rule starts on it is refused.
- **What moves it is its holder's to say**, one of three: nothing, so it stays where it is, as under a pin; its
  holder, which carries it as a carried thing rides; or the engine's walk, by a steering want the holder gives
  it, as a prisoner is led to the cells.
- **It ends as a carried thing's claim ends**: by a step or a rule, when the routine whose step took it ends in
  any of its four ways, and when the holder despawns. The body then goes back to the mover it had, an event
  says so, and it is marked to think now.

So a pin always lets go, whatever becomes of the creature that made it, and no game keeps a restraint of its
own. Who holds a body is world state.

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
still, using a spot or moved by the game (mechanism 2), which a character crossing a nav link is.

**Priority.** A character's limits hold an avoidance priority, a small number that is zero unless the game says.
Of two neighbours that both avoid, the one with the lower priority takes the whole responsibility and the other
none, and equal priorities share it by halves as above. So a brute is not held up by the shamblers round it and
a wagon is given the road. It changes which half-planes a member builds and nothing else, so the answer still
depends only on last tick's neighbours.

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
  owner. A spot another character holds is not offered, unless the question asks for held spots too, which come
  with their holders. A spot the asker itself holds is offered as free, so an option to keep using what it holds
  does not collapse the tick after it begins. What a find returns is the spot itself: the scored choice may
  weigh a candidate about that spot (mechanism 5) and a step then claims exactly it, so the spot a character
  scored is the spot it walks to. A rule may read a spot's owner, tags and holder.
- **Claiming.** Any entity may claim a spot, a player's character too. A claim made by a rule that runs
  serially is answered at once, in the order the calls are made: rules run in the written order and a query
  visits in entity order, so the same character gets the seat on every machine and it knows in the same tick.
  A claim made inside a parallel pass is a request, and the requests of one pass are settled in entity order
  when the pass ends, with an event for each one refused. A spot never has two holders.
- **Ending.** A holder releases its spot. When the owner despawns, is disabled or has its spots closed, its
  claims end and each holder gets an event. When a holder despawns, its claim ends and the spot is free. A rule
  may close an owner's spots and open them again, all of them or those with a tag, as a stall shuts its counter
  for the night and keeps its keeper's place, without disabling the owner. A
  rule may also end the claim on one spot, as a stag turns a hind off the bank, and claim it in the same rule.
- **Who holds a claim.** A claim made by a rule is the character's, until a rule releases it. A claim made by a
  routine's step is that routine's, and ends with it (mechanism 11), unless the step says the character keeps
  it: a roost a howler returns to between screams outlives the routine that found it.
- **Claims are world state**, digested and restored by a rewind, and a tier changes none: a Dormant holder keeps
  its spot until its game releases it.

**Carrying.** A character may carry a **carried thing**: an entity of the game's, such as a log, a letter or a
body. Picking one up is a claim in the same table, answered and settled as a spot's is. A thing has one carrier,
and picking up a thing another character carries is refused. The host attaches a carried thing to its carrier,
so it rides there. It is put down when the claim ends: by a rule or a step, when the routine whose step picked
it up ends in any of its four ways, and when its carrier despawns. Put down, it is detached and stands at its
carrier's place, or on the spot the carrier's routine holds when the step says so. So a load never leaves the
world with the porter who was killed under it, and no game writes the attach, the detach and the clean-up that
go with a haul. What is carried is world state. A carried thing may be a character: it is then a held body
(mechanism 2), which rides its carrier.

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
  scorer and in the record. What a candidate is about is one of four things, and the kind says where its place
  is:

  | About | Its place | For |
  |---|---|---|
  | **An entity** | Where the entity truly is, each tick | A friend, an owner, a thing the character is entitled to find |
  | **A percept**, which makes a **known target** | Where the percept last sensed the thing, renewed while it is sensed, or the place it is of when it is a percept of a place | Anything the character must find by its own senses: a thief, a wolf, a noise |
  | **A spot** | The spot's place | The spot the scorer weighed, which a step then claims |
  | **A point** | The point, read again at each scoring | A place with no entity |

  Two candidates are the same candidate, for the bonus and the minimum stay, when they have the same option and
  are about the same entity, the same percept or the same spot. A percept is the same percept for as long as it
  is in its character's list (mechanism 8), with a subject or without one, so a candidate about a noise with no
  maker, or about a thief who despawned in the middle of a chase, is still its candidate at the next scoring and
  its routine does not start again. Candidates about points are told apart
  by the order they were scored in, so a point that moves between two scorings is still its candidate and the
  routine does not start again. A candidate's score is the product of its considerations, each first compensated
  for their number: with n considerations a value v counts as v + (1 − v) × (1 − 1/n) × v, as in Dave Mark's
  infinite axis utility system. That narrows the gap between an option described by many considerations and
  one described by few, and does not close it: at equal values of 0.5, six considerations score 0.126 against
  two's 0.391, where the plain products are 0.016 and 0.25. The scores are equal only when every value is 0 or
  1. A consideration of zero still gives zero. The highest wins, with a bonus for the current
  candidate and a minimum stay, so a character commits. Ties go to the earlier option, then the earlier target.
- **Held by the game.** A rule may hold a character to an option and target until it lets go: a player's
  order, a knock-out, a ridden horse, a role a pack's plan hands out. While held, nothing is scored and the
  record says the game holds it. Holding an option that has a routine begins that routine. This is where a
  planner plugs in: it is the game's code that calls the hold.
- **Done.** A rule may say the current option is finished or has failed. That ends its bonus and its minimum
  stay and marks the character to think now, and the record says so. A finished meal is not held for the rest
  of its minimum stay.
- **A think cadence.** Options are scored every so many ticks. Each character is given a **think number** when
  it joins its group, from a counter its group keeps in world state, and scores on the ticks that number falls
  on. So the work
  is even, and a spawn or a death moves no other character's turn. **Think now** is a mark on the character,
  which is world state: an event the game names sets it on the entity the event is about, and so do done, a
  sense that says so, a waking (mechanism 6) and a rule that marks the character directly. The mark stays until the character's next think pass, which scores it whatever its turn.
  So it does not matter where in the tick's written order the rule that sent the event stands. Between thinks
  the current option's rules run.
- **Level of detail.** The cadence stretches with mechanism 6's tier. The game's scoring code is the same in
  every tier and is told how long it has been since it last ran.
- **A record.** The last scores of each character are kept where the dev link, the tools page, a test and a
  game's own frame function can show them, so a developer, an agent or a player can ask why the deer went to
  the river. For each candidate it holds the option, the target, the score and, for each consideration, the
  number read and what the curve made of it, then the candidate that won and the reason: highest score, kept by
  the bonus, held by the minimum stay, an event, done, or held by the game. `thrum-npc` gives it as plain data,
  with each of those parts under a name of its own so a test asserts on a value and not on wording, and as lines
  of text made from that data. It is not world state and is in no digest. Showing it is the SDK's.
- **A mind needs no body.** An entity with a choice and no place, such as a herd or a director, is scored like
  any other. Its steps may wait, do the game's own work and send events, and may not move, look or claim.
- **A person in the seat.** While a person controls a character that has a choice, as a friend who joins a race
  takes a rival's craft, the choice is held, its routine is ended as interrupted and gives back what it took,
  and the record says a person holds it. When the person lets go the hold ends and the character thinks at its
  next pass. A rule may still start a routine on it meanwhile (mechanism 11).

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
  though no player is near. It may last until a tick. A character woken by a noise or by a rule is kept awake
  for a time the game gives, so a sleeper woken far from every player is not put back to sleep by its distance
  on the next tick.
- **Made dormant.** The character is Dormant whatever its distance, until a tick or a moment of the day clock
  (below) the game names, or until a rule wakes it: a townsperson indoors, a sleeper in a den, a traveller off
  the map.

**Which tiers have a mind.** Full, Reduced and Far characters think and run their routines, each at its tier's
interval. A Dormant character does neither. Dormant is for a character with nothing to decide while nobody is
near: a sleeper, a husk in a drain, a traveller between two towns. A game whose people must carry on their day
out of sight leaves the Dormant tier out, in one line, and they stay Far: the same think function and the same
routines at a long interval, on bodies that follow their routes. So a day is written once. The town game of the
third round asked instead for a Dormant tier that scores and runs routines coarsely, and
[what was left](#what-the-third-round-changed) says why Far is that tier.

**The day clock.** The host may give the passes the [day clock](../GLOSSARY.md#day-clock): a count in world state that only rises,
at a rate a rule may change, such as a game's time of day. An itinerary's wait, a made-dormant limit and a
step's wait (mechanism 11) may each last until a moment of the day clock in place of a tick. The moment is compared
with the day clock at each run, so a change of rate moves when it comes and breaks nothing. `thrum-npc` knows
nothing more of the day clock: its hours and days are the game SDK's.

**A Dormant character's place has one owner.** An **itinerary** is the game's data on the character: points in
order, a speed, a wait at each, and whether it loops. A character that falls Dormant while it follows a route
takes the rest of that route as its itinerary, and one with no itinerary stays where it is. A wait is a length
of time, or lasts until a tick or a moment of the day clock the game names. On the tick a character falls Dormant an
event says so, and a rule placed after the tier pass may give it an itinerary then, as a town gives each
resident the rest of her day. At the Dormant
tier's long interval the tier pass works out where the itinerary puts the character after the ticks that have
passed, by arithmetic and never by stepping, and the host writes that place to its transform. So a rule that
asks for a Dormant character reads a place at most one interval old, and no game keeps a second account of where
its sleepers are. When the character wakes, because a point of interest came near, its limit ended or a rule
woke it, the host puts its place on the nearest point of the navigation mesh, it joins the collider index for
the next tick, an event says it woke, and it is marked to think now.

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

- A shut nav gate is an edge at a cost the field gives, where the ground source says a gate lies between two
  nodes. A field given no gate cost has no edge there while the gate is shut. A cell that a gate's ground covers
  is that gate's edge and never also an obstacle, whatever solid leaf stands in it, so a door is counted once.
- A field says its cell size, which need not be a nav tile's, and may say how far from its goals it reaches.
  It holds no node beyond that reach, and a character there reads nothing and steers at its goal. So a field
  over a kilometre of harbour is as large as the crowd near the players needs.

A read gives a character the direction, the cost left to the goal and what is ahead: plain ground, a nav link
with its kind, an obstacle
crossed at a cost with the solid entity it belongs to where it has one, or a shut gate with which gate. So a
raider knows its next step is a wall to break and which wall, and a husk which door to claw.

**Settling.** The field is settled outward from its goals in order of cost, ties by node index, on a per-tick
allowance counted in nodes, as NAVIGATION's tiles are. Its goals, how many nodes it has settled and its
generation are world state, in the digest and restored by a rewind. The costs and directions are derived, as
SIM-3D's indexes are, and are worked out again from that state when they are missing. So a field is ready on the
same tick on every machine.

- **Goals that move.** New goals wait for the generation that is settling to finish, and the next generation
  starts from them. So a field follows moving heroes at the rate it can settle and always finishes. While a
  generation settles, the one before it stays readable for every node the new one has not reached. The goals of
  both are world state, so the older one is derived again like the newer.
- **Costs that change.** When the host says only costs have changed, the nodes and edges being what they were,
  the field does as it does for goals that move: the next generation starts from the new costs when the one
  settling has finished, and the one before stays readable meanwhile, because every direction it holds is still
  a way over ground that exists. A gate that opens or shuts, a wall crossed at a cost that falls and leaves
  plain ground, and fire that spreads are all changes of cost. So a siege in which a wall falls every few
  seconds never leaves a reader without a direction.
- **Ground that changes.** When the host says nodes or edges have changed, as when a wall no field may cross is
  built or removed, the field starts again at once, because the older generation is a function of ground that no
  longer exists. A character on a node the new generation has not reached keeps the direction it last read,
  which is world state on the character, and steers straight at its goal only when it has never read one.

Every character with the same goals reads the same field, and keep apart or local avoidance still has the final
word. This is the technique for a swarm, and it waits for a game that asks.

### 8. Senses and memory

A character's senses are declared as data:

- **Sight**: a range, a half-angle given as a cosine, and a line-of-sight ray against the level and chosen
  layers. The cone points the way the body faces, or, where the senses say so, the way the character looks: the
  direction of the look it has as world state (mechanism 11), never of a drawn pose. A guard who sweeps a room
  with his head then sees what his head is turned to.
- **Hearing**: a rule emits a noise with a position, a radius, a kind of the game's own and, where it has one,
  the entity that made it, and characters within it hear it. An alarm bark and a snapped twig are two kinds, and
  a bottle that breaks where nobody stands has no maker.
- **Proximity**: anything in the neighbour list within a small radius.
- **A sense of the game's own**: a kind, a range, the layers it senses and a read-only test of the game's for
  one character and one thing, which answers a strength or nothing. Scent on the wind is a range, the layers of
  what has a scent, and a test that reads the wind. It runs in the sense pass as sight does: what stands within
  the range on those layers is gathered through the index, the test is called for each at the senses' interval
  and the tier's, on every core, and what it answers is a percept under that kind. It costs no ray. So a game
  with a sense the engine lacks writes one function, and no loop of its own over every pair.

Sight and proximity run at an interval the senses give, which is the think cadence when they give none, so a
meter that must fill smoothly does not make its character think more often. Line-of-sight rays are the cost, so each tick has an allowance of
rays, served round-robin in entity order. Range, cone and layer are tested first and cost no ray. A sense that is
not served this tick keeps what it knew. Hearing costs no ray and does not wait for the cadence: a noise reaches
every character in its radius in the first sense pass after it is made, found from the noise outward through the
index, and a character's senses may say that a kind of noise marks it to think now. So a bell turns every head
together. A character's senses may also say that a kind of noise wakes it: the sense pass then asks mechanism
6's grid for the Dormant within the noise's radius and wakes those whose senses name the kind, so a scream wakes
the nests near it and a bell the sleepers, with no rule of the game's.

**A noise may tell.** A noise may carry one percept its maker holds: a bark carries the wolf, a shout the place
the thief was last seen. Each hearer then gets two percepts, one of the maker by hearing and one of the subject,
at the place and tick the maker knew it, under the noise's kind. So calling for help is one line, and the watch
walks to the thief's last known place and not to the guard who shouted.

**How visible a target is** is the target's own data: a factor the game writes on it, which scales the range it
is seen at. A photographer crouched in bracken and one on a skyline differ by that number, and a thief in the
dark beyond the scaled range costs no ray.

What a character knows is a short list of **percepts** on the entity: who or what, where it was last sensed,
when, by which sense and how strongly, whether the last test that was actually made of it still sensed it, and
the tick its present unbroken sensing began. The test result tells "behind a pillar now" from "the ray went to
another guard this tick". The last part is how long the thing has been in view without a break, which is what
every awareness meter is built from.

- **Strength** is a number from 0 to 1: for sight, one less the distance over the range the target's visibility
  scaled; for hearing, one less the distance over the noise's radius; for proximity, one less the distance over
  the sense's radius. A percept a rule writes carries the strength the rule gives.
- **A heard percept** names the noise's kind as its sense, so a bugle and a twig are told apart in memory.
- **A percept may be of a place alone**, with no entity: a bell that rang at the gatehouse, a pebble that
  landed. A percept of an entity that despawns keeps its place and its time and loses its subject, so it becomes
  a percept of a place and ages out like one. The watch still walks to where the bottle broke.
- **A percept is one percept from the tick it enters the list until the tick it leaves it.** The list gives it
  an identity when it enters, which is world state and is what a choice about it holds. Being renewed, being
  replaced by newer hearsay of the same subject and losing its subject all leave it the same percept. A percept
  that is forgotten and whose subject is sensed afresh is a new one. A percept of a place is renewed by nothing:
  each noise with no maker and each place a rule notes enters as a percept of its own.
- **Renewing.** Sensing the same thing again renews its percept. A percept that arrives from elsewhere, written
  by a rule or told by a noise, replaces the one held of the same subject only when its tick is newer, so
  hearsay never overwrites what a character saw more recently.
- **A rule may write a percept**, with a sense kind of the game's own: scent on the wind, a grudge from a ram.
  It may say that the percept marks its character to think now, as a noise can. It is renewed, aged, forgotten,
  saved and read like any other, so a game with a sense the engine lacks keeps no second memory. The rule is
  given the percept's identity in the same call, though the percept lands when the rule ends, so one rule may
  tell a wolf of the quarry and start its routine about it. A rule may also
  make a character forget what it holds of a subject or of a kind.
- **Forgetting.** The list has a size the game sets, and when it is full the percept sensed longest ago gives
  way. A percept ages and is forgotten after a time the game sets, and the game may give a sense kind a time of
  its own, so a grudge lasts the race and a glance a few seconds. A percept that leaves the list while its
  character's choice is about it ends that choice as lost (mechanism 11).

That list is the memory. It is world state, so it is saved, digested and replayed. Who counts as friend or foe
is a layer mask. Awareness meters, light and stealth rules are a game's, built on percepts. A character with
senses needs no choice: a member of a horde with no mind may hear, and a rule reads its percepts.

### 9. Bots and rivals

A racer's rival is a driven character: an entity whose action map a rule writes and whose craft the players'
own control function moves, which the SDK gives in any number. A bot is a player's seat whose input a rule
writes, and it stands in for a person who is away. Both are moved by a control function (mechanism 2), so the
engine gives each an answer and never moves it, and the game's rule turns the answer into stick and throttle.
The racer's work package states steering along a course, in distance along it and offset across it, and waits
for [SIM-3D WP6](../SIM-3D/DESIGN.md#a-guided-move-at-speed-wp6)'s guided move.

**Along a course.** A rival reads its place from the guided move: its distance along the course, its offset
across it and the corridor's limits there. A **racing line** is the game's data: the offset to hold and the
speed to hold it at, at each distance along the course. The engine's part is to see along the course and to make
a want safe. Deciding to pass, on which side and when to defend is the game's, as every shipped racer splits it.
It is two passes, because seeing is perception and wanting is steering:

- **The course view** stands with the neighbour pass, before the senses and the think pass. A **course group**
  gathers each member's neighbours by distance along the course, through its authored connections, within a
  reach ahead and a reach behind the game sets and up to a count, nearest along the course first. So at a
  hairpin the craft across the wall is not a neighbour, a craft on the other arm of a crossing is not ahead, and
  the lap seam is not a gap. The view is each craft's output: for each neighbour its gap along the course, its
  offset across it, how fast the gap is closing, which side it is on and the room to its left and right, and
  the room to the craft's own left and right. A pass is judged on the room beside the craft being passed. The
  think function, a game's steps, defending, drafting and the standings all read it.
- **The course want** stands with steer. A craft's steering want is one of the course's: hold the racing line;
  tuck in behind a named craft; pass a named craft on a named side; cover a side against a named craft; hold an
  offset. Each may carry a cap on speed. The pass turns the want into a **course answer**, a wanted speed and a
  wanted offset, that is safe: inside the corridor's limits, never across a neighbour's nose, slowed to the
  craft ahead where the side asked for has no room. The answer's speed looks ahead: it is the most the craft
  can hold and still slow, at the deceleration its limits give, to the line's speed at every distance within its
  reach ahead, so no game writes a braking point. The game's rule turns the answer into the guided move's
  lateral request and its own throttle.
- **What the game gives the course.** The course group names where its racing line comes from: the game's data
  for the course, which a content step may cook. A craft may carry two numbers a rule writes, which the want
  pass reads before it makes the want safe: a **pace scale** on the line's speed, above one or below it, for a
  rival's skill and a game's catch-up, and a **line bias** added to the line's offset, so five rivals on one
  line are not a train. Both go through the same safety as the want, so a rival that is pushed still never
  crosses a nose or leaves the corridor.

Hold the racing line is the want of a craft told nothing else, and with it a rival alone closes on its line and
holds it. It does not pass of its own accord: it matches the speed of a slower craft ahead until a step or a
rule of the game's asks for a pass. A want is given back like any other when the step that set it ends, so an
overtake that is interrupted returns the craft to its line.

The record gains, for a craft being watched, what the course want pass did: the want, the room it saw on each
side, the line's offset there and what capped the speed. Blocking, slipstreaming, difficulty and a rival's
temper are the game's.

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
| **Failed** | It cannot: no way there, no free spot, the spot was lost, the target is gone, the known target is lost, or the game's own step says so. A failure carries a reason, one of the engine's or a name of the game's |
| **Timed out** | Its time limit passed. Any step and any routine may have one |
| **Interrupted** | Something outside ended it: the character chose again, a rule started another routine on it, or it despawned |

**Whatever a step took, its ending gives back, whichever ending it is, but for a spot it reached and a thing it
picked up.** A begun step ends exactly once. What a step may set on its character is a fixed list of **wants**:
the route it asked for, the steering want with its pace, the activity, the stance, the look, the gesture, the
reach, the held support, and the body itself when the step moves it. Each is set through the step and is the
step's until it ends, and its ending puts back what stood before.

- **The engine's steps** set them as data.
- **A game's own step sets them the same way**, by asking the step, and so gets the same give-back with no line
  of its own. The game SDK refuses, when the game is described, a step function that would write one of those
  components directly, and names the want to ask for in its place. So a game's step cannot leak a steering want or a look on an
  interruption, which was the one way the first design let a routine go wrong quietly.
- **What a game's step changes of the game's own**, such as a component of its own, it puts back in its ending
  function, which is called once with the ending, whichever it is.
- **A rule's write stands under a step's.** While a step holds a want, what a rule writes to the same component
  is kept under it and shows when the step ends, and what the rule reads back is what shows. So a rule that
  points a horde at a noise does not steal a step's steering, and a rule and a step never fight over one
  component.

This one rule is why a routine is the engine's and not a pattern in a guide.

**An exit activity.** A body that is lying, sitting, kneeling or perched cannot be made to stand in one tick
without a pop. A step may name an **exit activity** and its length: get up, 1.4 seconds. When that step ends in
any of the four ways, the character does the exit activity for that time, with its steering want at stop, before
the next step or the next routine begins. The choice has already changed and the record says the character is
getting up to do it. An exit is not interrupted by a further change of choice: the newest choice's routine
begins when it is over. A despawn ends it. The length is the game's number, because no rule reads a clip. So a
bedded deer that hears a bark gets up and then bolts, and a townsperson who leaves a bench in the rain stands
before she runs. A step may name a second, shorter exit for an ending as interrupted, so a deer that has rested
rises in its own time and one startled out of its rest scrambles up.

**A claimed spot outlives its step, and the routine holds it.** The character drinks at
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
- A routine holds one spot at a time: a claiming step that succeeds while its routine holds another releases the
  other. "Leave the spot" with nothing held succeeds.
- **A spot that is lost ends the routine that holds it.** When a claim ends from outside (mechanism 4: the owner
  despawned, was disabled or had its spots closed, or a rule ended the claim) the routine that held it fails on
  its next act pass with the reason spot lost, because the steps after a claim presume the spot. A shopper is
  not left browsing at a counter that has shut. A game that closes a spot its own character has finished with
  releases it first.
- **A spot the character keeps.** A claiming step may say the character keeps the spot. On success the claim is
  then the character's and not the routine's: it outlives the routine, is not released by its ending, and is
  freed by a "leave the spot" step of any later routine, by a rule, or when the character despawns. Losing a
  kept spot fails nothing: an event says so.
- **A spot may be claimed before it is gone to.** A "claim a spot" step claims and does not walk, and the
  routine holds the spot from then. A later "go to the spot held and stand on it" step uses it. So a smith
  reserves the anvil, fetches the iron and then works, and nobody takes the anvil meanwhile. This is the split
  of claim from use that Unreal's Smart Objects make. "Claim a spot, go to it and stand on it" stays one step
  for the common case.
- **A routine used as a step reads the spot of the routine round it** as the spot held, when it holds none of
  its own, so a fetch written once goes back to the spot of whichever job used it.
- **A carried thing is held the same way.** A "pick up" step claims the thing when it begins (mechanism 4),
  goes to it and takes it on arriving. The claim comes before the walk, so two characters never set out for one
  meal, and a failure, a time-out or an interruption on the way releases it. Its routine
  holds it until a "put down" step of its own or until that routine ends, in any of its four ways. Either way it
  is put down in that tick. A routine holds one carried thing at a time, besides its spot.
- **A held body is held the same way** (mechanism 2). A "hold" step claims another character's body when it
  begins, and its routine holds it until a "let go" step or its own end, in any of its four ways.

**The engine's steps** are data, with no code of the game's: go to a place, an entity, the choice's target or a
spot; claim a spot, go to it and stand on it facing its way, where the spot is the nearest with a tag, narrowed
in every way a find is (mechanism 4), or the very spot the choice is about; claim a spot without going to it,
and go to the spot held; leave the spot held; pick up a thing
and put it down; hold another character's body, carry it or lead it, and let it go; forget what the routine is
about; wait for a time or until a moment of the day clock (mechanism 6); do an activity for a time or until a condition of the game's holds; take a
stance; make a gesture; reach for something; face or look at something; steer by any of mechanism 2's terms
(flee, pursue, wander, follow a flow field or an itinerary) until a distance or a condition; make a noise, which
may tell what the character knows of its target (mechanism 8); send an event. A step that moves may name a pace
and a query filter, so a calm deer keeps out of the ford and a fleeing one swims it. A filter a step names takes
the place of the character's usual one for that step.

**Any argument of an engine's step may be given by a read-only function of the game's**, asked once, when the
step begins: a place, an activity, an event, a length of time, a pace, a query filter, a spot's tag, a flow
field. So "the next hiding place", "the work this bench is for", "this rival's reaction time" and "the field my
kind follows" need no step of their own.

**A place that moves is followed.** A place that is an entity, a spot or a known target is read on each tick, so
a step that goes to it or steers by it follows it, and its route asks again as NAVIGATION's tolerance says. A
spot's place is relative to its owner, so a melee place round a hero and a spot on a walking animal move with
them. A point, and a place a function gave, are fixed when the step begins.

**What a step's functions are given.** Every function of the game's that a step calls is given the same **step
view**, read-only: the character; what the routine is about, as the kind mechanism 5 gave it, with its place;
the spot and the carried thing or body the routine holds; in a crossing, the link, or the gate with whether it
is open; the tick the step began and the time it has run; and the routine's value (below). Beside it the
function takes the character's own components and any read-only parameter, as a think function does. A keyed
random draw inside one is keyed by the character, so it never depends on which character was asked first.

| Function | Asked | What it answers or may do |
|---|---|---|
| An argument: a place, an activity, a length and the rest | Once, when the step begins | The value |
| A condition, for "until" | On each tick the step runs | Whether it holds |
| A function that makes an event | When a send-an-event step runs | The event, or none |
| A game's own step | When it begins and on each tick it runs | Running, succeeded or failed. It has its own state, and may set wants, send events, note a percept and write the routine's value |
| An ending function | Once, with the ending | It is given the ending, the step view as the step left it and the step's state. It may write its character's own components and the routine's value, and send events |

**A value the steps share.** A routine may declare one **routine value**: a small plain data type of the game's,
such as the lamp chosen, the moves made or the material to fetch. It starts at its default, or at the value the
rule that started the routine gave. It lives in the cursor for as long as the routine runs, is read through the
step view by every function the routine's steps call, and is written by a game's own step and by an ending
function. A routine used as a step shares the value of the routine round it. Three games of the third round
kept this as a component, an event and a clean-up, in three places. It is one value and not a blackboard: a
routine has one, of one type, nothing outside the routine writes it, and a rule reads it with the routine.

**A target that is known.** When the choice is about a percept (mechanism 5), the choice's target is a known
target, and a step that goes to it or pursues it goes to where the character last sensed the thing, renewed on
each tick that it is sensed. When the character arrives there and the last test did not sense the thing, the
step fails with the reason **lost**. So "chase, he went round the corner, search from the corner" is the data of
two routines and a failed option, and no guard follows a thief through a wall. A step about an entity that
despawns fails with the reason gone, unless the step says that gone is its success, as a fight is won when the
raider is dead.

- **A percept of a place is reached, not lost.** It has no subject to sense, so a step that goes to it or
  pursues it succeeds on arriving, and the steps after it run: go to where the bottle broke, look about, go
  back. That holds for a percept whose entity despawned, which is a percept of a place from that tick: the
  guard in the middle of a chase carries on to where he last sensed the thief, in the same routine, and arrives.
- **A forgotten percept ends what was about it, as lost.** When the percept a character's choice is about
  leaves the list, because it aged out, gave way in a full list or was forgotten by a rule, the option is done
  and marked failed with the reason lost, and its routine ends as failed with that reason and gives back what it
  took, whichever step was running. That happens at the character's next think pass or act pass, whichever
  comes first, so the ending is the same whether or not its turn to think fell in between: the next scoring is
  told of it, and a routine that the scoring replaces has still ended as failed and not as interrupted. A
  routine a rule started about the percept fails the same way. A choice the game holds with no routine stays
  held, about the place the percept last had, until its rule lets go. So a game sets a percept's time to outlast
  the routine that acts on it.

**A game's own step** is a function with the shape of a think function: the character's own components, any
read-only parameter, and the step's own small state, a plain data type of the game's that starts at its
default when the step begins. It is called when the step begins and on each tick it runs, is told the time
since it last ran, and answers running, succeeded or failed. It may name a second function for its ending. It
writes only its own character. What it wants done to anything else it says as an event, which it may send while
it runs: the events of one act pass are joined in entity order when the pass ends, as claim requests are, and a
rule of the game's below acts on them. It may note a percept on its own character.

**A step that moves the body.** A game's own step that takes its character's place to write is a step that moves
the body: while it runs the character is moved by the game (mechanism 2), and its ending gives the body back to
the walk. A leap, a pin and a charge are each such a step, and none needs a flag and a rule beside it.

**Nesting has four forms and no more**, each because a dogfood game hand-wrote it:

- **One after another.** The list itself. The first step that fails or times out ends the routine that way.
- **A routine as a step**, so a sweep is written once and used inside a search. It may repeat a number of times,
  until it fails, or without end. Repeating until it fails is a way to stop and not an error: the form ends as
  succeeded the first time the routine inside fails or times out. Repeating without end begins the routine
  inside again however it ended, for a round that must go on past a stop it could not reach: after a pass that
  failed or timed out it begins again at the character's next think and not on the next tick, and the record
  keeps the failure.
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
- **A rule may start a routine on a character directly**: a player's order, a captain's plan, a scripted moment.
  It may be an option's routine or one the game declared under a name of its own, and the rule may give it a
  target, of any of mechanism 5's four kinds. It holds the choice until it ends, as mechanism 5's hold does. A
  character with no choice at all may be given one this way, as a husk rises from the ground before it walks.
  This is where a planner plugs in.
- **A rule hears how a routine ended.** The act pass sends one event for each routine that ends, and what it
  carries is fixed: the character; the routine, as the option or the name it was declared under; the ending;
  where it failed or timed out, the step and the reason; what the routine was about, with the place that had
  when it ended; and the spot and the carried thing or body it held as it ended. The think function is
  still told of its own character's failure. The event is for a rule that must act for someone else: light the
  lamp, count the kill, free the survivor.
- **A despawn is an ending.** A character that despawns in the middle of a routine has it ended as interrupted
  before the entity is gone: its spot is released, what it carried is put down, a body it held is let go, each
  running step's ending function is called once, and the event is sent. The host reports a despawn when the
  rule that asked for it finishes, so the ending falls in the same tick. A pin lets go when the creature that
  made it is shot.
- **Forgetting what it was about.** A "forget the target" step makes the character forget the percept its
  routine is about. The routine carries on, about the place the percept had, and does not end as lost. The step
  is how a routine says the thing is dealt with, so a guard who has looked at the broken bottle is not sent
  back to it by the next scoring.
- **A start may be refused.** A rule that starts a routine is told whether it began. It is refused, with the
  reason, on a character whose running step holds the choice, as a crossing does, on a held body, and where the
  routine holds a step that moves the body and a control function moves the character.
- **A routine on a player's character.** A character a control function moves may run a routine a rule starts:
  reviving a friend, boarding a door. Its steps claim, carry, hold, wait, act and gesture as any character's do.
  A step that steers sets the steering want, and the steering answer is the control function's to follow, which
  is how a bot walks an errand. A step that moves the body itself, and a default crossing, are refused on it,
  because that body is neither the engine's nor the game's to move. The control function goes on moving the
  body through the routine, and a condition of the game's ends a step when its player walks away.
- An option with no routine works as before: rules of the game's gated on the choice.

**Crossings.** A route's next step may be a nav link or a shut nav gate, and a character that is in the middle
of a routine has to cross it without leaving the routine. All six games of the first round wrote that as a state
machine beside their routines, and two of the second round's wrote it again.

- **A crossing is a routine the game declares for a kind of nav link**: climb, leap, drop. When a step that
  follows a route is given a link of that kind, the crossing runs as a routine inside that step, with the link's
  two ends for its steps to read. It holds the choice until it ends, because a character half way up a ladder is
  off the mesh, and for as long as it runs the character is moved by the game.
- **With no crossing declared for the kind, the character crosses by the default**: the step asks the host to
  carry the body in a straight line from the link's near end to its far end at the walk's pace, with the held
  support. So a ladder or a drop works with no line of the game's, as it does in Unity and Godot, and a game
  writes a crossing only for a move with a shape of its own.
- **A gate is the same.** A game may declare a routine for a kind of nav gate, as a brute smashes boards. With
  none declared, a character whose filter may open the gate asks the host to open it once it stands at the gate
  stop, and an event says who opened which gate, so the game's rule moves the leaf.
- A crossing that fails or times out fails the step it ran inside, with its reason. It is one use of "a routine
  as a step" and counts towards the depth of four.
- **No step of a crossing or of a gate's routine names an exit activity**, refused when the game is described:
  an exit stands the body still under the walk, and in the middle of a crossing the body is off the mesh and
  the game's to move. The step a crossing runs inside may name one, which begins when that step ends, with the
  body back with the walk.

**Overlays.** A head that turns to a passer-by while the hands keep working, a wave, a nod, a called word: these
run beside what the character chose and must not end it. Writing them as options of the main choice churns forty
workplaces a minute, and writing them as a rule gives the look two writers.

- **An overlay is a second choice on the same character**, with its own options, scoring, cadence and routines,
  declared as an overlay. A character has at most one.
- **An overlay's steps may look, gesture, reach, make a noise, send an event, wait and do the game's own work,
  and nothing else.** A routine of an overlay that holds a step which moves, claims, carries, sets an activity
  or a stance, or holds the choice is refused when the game is described. So an overlay never moves the body and
  never ends what the character is doing.
- **The look, the gesture and the reach each have one writer and three levels.** The act pass writes each from
  the wants that stand: an overlay's step first, then the main routine's step, then what a rule of the game's
  wrote. When the one on top ends, the one under it shows again, so a glance ends and the eyes go back to the
  work. A rule still writes the look of a character none of whose steps wants one, as before.
- The record shows the overlay under the main choice: its scores, its routine and what it has taken.

**Where it runs.** The act pass, after the think pass and before routes and steering. It writes only the
entity it is working on: its wants (the goal it wants a route to, its steering want, its activity, stance,
look, gesture, reach and support, and whether the game moves it), its claim requests and its events, which
are settled and joined in entity order when the pass ends as mechanism 4 says. The host connects
what is not this module's: it makes the route in NAVIGATION and gives back arrived, no way, the link or the
gate ahead, it copies the activity, stance, look, gesture, reach and support to the components ANIMATION
reads, it attaches and puts down a carried thing, and it carries a body over a default crossing. A game's own steps run
inside the pass on the same terms. So the pass runs on every core and gives the same bits. Routes run after
act, so a go-to step that asks for a route in one tick reads the host's answer in the next act pass: "no way"
ends the step a tick after it began, and the record dates the failure to that tick. That lag is the order
working and not a defect.

**What is world state.** The **cursor**: which routine, which step at each depth, the tick each began, the
repeats left, the spot, the carried thing and the body each routine holds, the routine's value, what each
running step set and what stood
before it, an exit activity under way and the step's own small state. An overlay has a cursor of its own. It is digested, restored by a rewind, sent
to a joiner and saved. The routines themselves are part of the description of the game, the same on every
machine, and are not state. **This is why a routine is a list and not a coroutine.** An `async` function or
a generator would read better still, but its progress lives in a suspended frame that cannot be digested,
compared with another machine's, rewound by eight ticks or written to a save.

**Tiers.** A Full character's step runs every tick. In the Reduced and Far tiers it runs at the tier's
interval and is told the time since. For a Dormant character no step runs. Waits and time limits are
comparisons of ticks, so they have passed when it wakes, and a character that fell Dormant on its way
somewhere follows the rest of that route as its itinerary (mechanism 6). The step that was running runs
again on waking, told the time since, and the character thinks at its next pass. So a game that gives a Dormant
character an itinerary of its own stops its routine first, or the step that runs again walks it back to where
that step was going.

**A sleep step.** "Asleep until" makes its character Dormant until a tick or a moment of the day clock (mechanism
6). It ends as succeeded when the character wakes, whether its limit came or a noise or a rule woke it early.
Waking marks the character to think now, so a bell that should change its mind does, and one that should not
leaves the routine's next step to run.

**The record.** Mechanism 5's record gains what a character is doing: its routine, the step at each depth,
how long the step has run against its limit, the spot and the carried thing its routine holds, who moves its
body, an exit activity under way, its overlay, and how the last few steps and routines ended, with the reason.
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
| **Steering and avoidance** | Mechanisms 2 and 3: terms, weights, limits, the steering want with its pace, the avoidance priority, the wanted velocity, who moves a body, and the steering answer of a body a control function moves |
| **Smart objects** | Mechanism 4: spots, owners, tags, find, claim, release, closing by owner or by tag, ending one claim, the event that a claim ended, and carried things |
| **Scored choice** | Mechanism 5: considerations, curves, targets of four kinds, commitment, hold and done, cadence and the record of scores as named data |
| **Routines** | Mechanism 11, from WP10: steps and their four endings, the wants a step sets and gives back, the exit activity, the engine's steps, a game's own step and its events, the four forms of nesting, the cursor, the step view every function of a step is given, the routine's value, the event that a routine ended with what it carries, the ending a despawn makes, and the record of what a character is doing |
| **Crossings, carrying and overlays** | Mechanisms 11, 4 and 2, from WP11: a crossing for a kind of nav link or gate and the default, a step that moves the body, pick up and put down, a held body, a routine on a character a control function moves, and an overlay with the three levels of the look, the gesture and the reach |
| **Known targets** | Mechanisms 5, 8 and 11, from WP12: a candidate about a percept, a percept's identity while it is in the list, the step that fails as lost, a forgotten percept that ends its routine as lost, a noise that tells, and a percept of a place, which is reached |
| **The standard order** | Mechanism 1: for each pass, the passes it must follow, what needs it, the sentence that says what goes wrong, and a game's rule tied to a pass |
| **Tiers** | Mechanism 6: points of interest, radii, the limits a game sets, the tier of each character, the itinerary, the place of the dormant, the event that a character fell Dormant, and waits until a moment of the day clock the host gives |
| **Senses and percepts** | Mechanism 8: sight by the body or the look, hearing by kind, proximity, a sense of the game's own, the senses' own interval, how visible a target is, what a percept holds, and percepts a rule writes and forgets |
| **Flow fields** | Mechanism 7, from WP7: goals, the ground source's nodes, edges and costs, the allowance, a change of cost, and the field a character reads with what is ahead |
| **Rivals on a course** | Mechanism 9, from WP8: the racing line and where it comes from, the course group and its view, the course wants, a craft's pace scale and line bias, and the course answer |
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
10 December 2026 and went through the second dogfood round the same day, which kept both and their names: their
SDK words are in [characters at a glance](../GAME-SDK/DESIGN.md#characters-at-a-glance), and GAME-SDK WP36
builds them after WP10, WP11 and WP12. The items of WP3 to WP8 were changed on 9 December 2026 from what the
six games found. The third round's words, `StepView`, `SteerAnswer`, `Step::hold`, the routine value and
the rest, are in [the SDK's table](../GAME-SDK/DESIGN.md#what-the-third-game-ai-round-found), and the clock a
wait may last until a moment of is [the SDK's day clock](../GAME-SDK/DESIGN.md#game-speed-and-a-day-clock).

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
  - **Costs.** NAVIGATION's nearest point says which nav area its polygon has and whether it is a nav gate's
    ground, so a floor node costs its area's multiplier under the filter, and two nodes either side of a shut
    gate are joined by an edge at the field's gate cost.
- **The place of the dormant.** The tier pass gives where each Dormant character's itinerary puts it, and the
  host writes the transform, suspends the character's route, hands the pass the rest of that route as an
  itinerary, and puts a waking character on the mesh (mechanism 6). `thrum-npc` writes no transform.
- **What a step asks for.** The act pass writes, on the entity, the goal a step wants a route to with its query
  filter, and the other wants a step set (mechanism 11). The host makes or drops the route in NAVIGATION, for
  the nav agent the character's limits name, and writes back arrived, no way, the link ahead or the gate ahead.
  The route a step asked for is the character's one route, so a rule of the game's reads the same next step. The
  host copies the activity, the stance, the look, the gesture, the reach and the support to the components
  ANIMATION reads, and those are the values a rule reads back. A reference scene with no mesh answers from
  authored points.
- **A default crossing and a gate that opens.** Where a step asks for the default crossing, the host's movement
  rule carries the body from the link's near end to its far end in a straight line at the walk's pace. Where a
  step asks for a gate to be opened, the host opens it in NAVIGATION and sends the event. A reference scene does
  both in its own rule.
- **A carried thing.** The host attaches a thing to its carrier when the step that claimed it arrives, or when
  a rule's claim is made, and detaches and places it when the claim ends (mechanism 4).
- **A held body.** The host stops running a held body's control function, attaches one that is carried, moves
  one that is led by the walk, and hands the body back when the hold ends (mechanism 2).
- **The steering answer.** For a character a control function moves, the host gives the wanted velocity and
  facing the passes worked out as its steering answer, and never as the intent its control function may write.
- **A despawn.** The host reports a character's despawn before the entity is gone, when the rule that asked for
  it finishes, so the routine's ending runs with the character's components still there (mechanism 11).
- **The day clock.** The host gives the passes the one count a wait may last until a moment of (mechanism 6). A
  scene with no day clock gives none, and such a wait is refused when the scene is described.
- **A sense of the game's own.** The host hands the sense pass the game's test for each kind (mechanism 8).
- **The way a character looks**, for a sight that follows it: the host gives the sense pass the direction of the
  look the character has as world state.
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
  order, so C03 holds. It moves a character only while the engine's walk is its mover (mechanism 2): never one
  moved by the game or by a control function.

So every kernel is tested with a list or a grid in place of the mesh, a 2D level needs no navigation mesh at all,
and NAVIGATION can change how it stores a mesh without touching this module.

## The reference scenes

**Headless.** One reference rule package, `examples/herd-3d`, and its runner, `examples/npc-run`, hold every
recorded trace of this module: the herd (WP1), the crowd (WP2), the bank (WP4), the visit (WP10), the errand
(WP11), the watch (WP5), the chase (WP12), the range (WP6), the pour (WP7) and the race (WP8). The errand is a
porter who carries a load across a ladder and a gate and glances at a passer-by on the way, and the chase is a
guard who loses a walker round a corner, searches from the corner and is told where it went by a shout. The visit is the bank's animals and a guard written
with routines: an animal walks to a drinking spot, drinks, lifts its head and leaves, and a guard goes to a
place, looks about and tries four more before giving up. Each is added beside the earlier ones and leaves their retained digests byte for
byte. A scene's options, needs, routes and weights are that scene's own rules and stand in for a game's. None of
them depends on `thrum-nav`: routes are authored points and edges are lists.

In the reference bank, a mistaken call at tick 1200 grants a deer a spot on the abandoned run.
Four ticks later an eight-tick rewind removes the call. The replay must drop the claim and match
the straight run on all 1,800 ticks. WP13 changes only whom the recorded input calls, so the same
case exercises both keyed draws across the SIM-2D WP8 migration.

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
- **A step that gives nothing back.** A game's own step can no longer leak one of the engine's wants, because it
  sets them through the step. It can still leave a component of the game's own changed if it names no ending
  function. The record shows what a step has set, so a leak is visible on the character that has it.
- **A routine's value grows into a blackboard.** It is one value of one type for each routine, written only by
  that routine's steps. A second value, or a write from outside, is a planner's change with a game's report
  behind it.
- **An overlay grows into a second brain.** Its steps are limited to looking, gesturing, reaching, calling and
  the game's own work, a character has one, and it never holds the choice. A step that moves or claims in an
  overlay is refused, and widening that list is a planner's change with a game's report behind it.
- **The default crossing looks wrong.** A straight line at walking pace is right for a ladder and a step down
  and wrong for a leap. It is a default that makes links work on the first day, and a crossing of the game's
  replaces it for one kind in one line.
- **An exit activity that delays a reaction.** A deer that must get up before it bolts is slower to bolt, which
  is the point, and a game that wants an instant reaction names no exit on that step.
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

## What the second round changed

The reports are in the main checkout under `tmp/sdk-dogfood-ai-2/<game>/REPORT.md`. A finding is written as the
game and the number of the friction in that report's section 3, with the same letters: W wildlife, S stealth, C
colony, R racer, H horde, T town. "V" is a report's verdict. [The module
list](../ARCHITECTURE.md#the-second-dogfood-round) has the whole round on one page, for all four designs. This
table is this module's part.

| Change | Where | The findings it answers |
|---|---|---|
| A step sets its wants through the step, the engine's and a game's alike, and every ending gives them back. A game's step that writes one directly is refused | [11](#11-routines) | W1, R3, S6 |
| An exit activity: a step names what the body does on the way out, on every ending, before the next thing begins | [11](#11-routines) | W1 and WV. The wildlife report named it the change that would raise its confidence most |
| A body has one mover: the engine's walk, the game or a control function. A step that moves the body takes it and gives it back | [2](#2-steering), [11](#11-routines) | HV, H3, H8, W8, S2. The horde report named it the change that would raise its confidence most |
| Crossings: a routine for a kind of nav link or gate, run inside the step that met it, with a default that crosses a link and opens a gate with no line of the game's | [11](#11-routines) | S2, H3, T9, and all six of the first round |
| A candidate may be about a percept, which makes a known target: steps go to where the character last sensed it and fail as lost | [5](#5-choosing), [11](#11-routines) | S1 and SV. The stealth report named it the change that would raise its confidence most |
| A noise tells what its maker knows; a percept may be of a place; a percept outlives its entity as a place; newer knowledge is never overwritten by older | [8](#8-senses-and-memory) | S4, W9 |
| A routine holds a carried thing and puts it down however it ends, and when its carrier dies | [4](#4-smart-objects), [11](#11-routines) | C1 and CV. The colony report named it the change that would raise its confidence most |
| A character may keep a spot beyond the routine that claimed it; a lost spot fails the routine that holds it; a rule ends one claim | [4](#4-smart-objects), [11](#11-routines) | H6 and HV, T4 and TV, W7 |
| A candidate may be about a spot, and a step claims that very spot; a find may include held spots; a rule reads a spot's owner and tags | [4](#4-smart-objects), [5](#5-choosing) | C5, T6, S7 |
| An overlay: a second, light choice beside the chosen routine that may only look, gesture, reach and call. The look, the gesture and the reach have one writer and three levels | [11](#11-routines) | T2 and TV, W5, R3. The town report named it the change that would raise its confidence most |
| A pace on every want; a query filter on a step; an avoidance priority; a game's rule tied to a pass of the standard order | [2](#2-steering), [3](#3-local-avoidance), [the standard order](#the-standard-order-of-the-passes) | W2, S7, H; W4, T9; H7; H5, S5, W3 |
| The course kernel is two passes. The game writes a course want and the engine makes it safe; neighbours are gathered along the course; the record says what capped the speed | [9](#9-bots-and-rivals) | R1, R2, R4, R10 and RV. The racer's report named it the change that would raise its confidence most |
| A routine under a name of the game's own, started with a target, on a character with or without a choice; holding an option begins its routine | [11](#11-routines), [5](#5-choosing) | C10, H, S7, T |
| A rule hears how a routine ended; a step sends events, made by a function where they must name what was found; a step may succeed when its target is gone; a round may repeat without end | [11](#11-routines) | C8, T7, H4, S6, C2 in part, S7 |
| A step takes a stance, gestures and reaches, as it sets an activity and a look | [11](#11-routines) | W5, T |
| Sight may follow the look; senses have their own interval; strength is defined; a percept holds how long it has been in view; a kind of percept has its own lifetime and a rule may forget one | [8](#8-senses-and-memory) | S3, W11, R12, T10 |
| A kind of noise may wake the Dormant who would hear it; an event says a character fell Dormant; an itinerary may wait until a tick | [8](#8-senses-and-memory), [6](#6-simulation-level-of-detail) | H9, C7, T3 |
| A flow field tells a change of cost from a change of ground and keeps answering through the first; a shut gate is an edge at a cost; a read names the wall or the gate ahead; a 3D field applies nav area costs | [7](#7-flow-fields), [the host](#what-the-host-connects) | C3, H2 and HV |
| The record is named data as well as lines; a person in the seat holds the choice; a mind needs no body | [5](#5-choosing) | S9, R10, C10; R5; W12 |

**Left out or left for later**, each with the reason. None changes a mechanism above.

| Asked | By | Why not now |
|---|---|---|
| A value a routine's steps share, kept in the cursor | R3 | It can be added without changing anything, and a component of the game's does it today. The wants a step sets removed most of what it was asked for. Taken in the third round |
| A step that edits other entities through a deferred list | C2, H4 | A step's event and a rule below keep every write to another entity in the scene's written order, where a reader finds it |
| A routine that runs inside another option's routine | H6 | A spot the character keeps does what it was asked for, and nesting stays at four forms |
| One step that brings two characters together with a role each | T1 | A named routine started on the other character, an event from the step and the event that a routine ended make it short. A meeting is a named expansion |
| A point of interest that follows a view, and radii for each entity | C4 | No camera reaches the simulation. A focus entity moved by a command is the pattern, and it is deterministic |
| A sleeper that keeps its body | C7 | A sleeper someone must find sleeps as an activity. A noise that wakes covers the bell |
| Times in a game clock's hours | T8, C | Every length is committed ticks. A clock with a rate is one game's until the SDK has one, and an itinerary now waits until a tick. The third round gave the SDK a day clock and these waits a moment of it |
| Hearing along the mesh, more test points on a target, a scale on the observer's own sight, a trail of percepts of one thing | S3, S, W11 | Each costs a path or more rays for every pair. They stay named expansions, hearing along the mesh first |
| A bot steered and kept apart as a character while its body moves by motion matching | H8 | The intent has one writer. A bot's rule reads the intent of a body whose control function does not write it. Taken in the third round, as the steering answer |
| A field settled by sector, a cost taken from the entity on a cell, a field drawn on screen, a Dormant follower of a field | C3, H10, H11 | WP7 waits for a game with a crowd. Each plugs in behind the read as it stands |
| A lowered score for a candidate that failed; a spot not held before; an event for every claim; a think function for some characters only | R13, S7, T7, H8 | A consideration, a filter of the game's, a send-an-event step and the choice component already do each |
| A history of choices | W10 | Already a named expansion: the choice is a function of committed state |
| A budget of Full characters for a crowd that is all near | C | Named below. Tiers go by distance, and a siege wants a count |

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
| A field repaired near a goal that moved, a field for each quarry, and a cost for crowding | Mechanism 7's settling, its goals, and a node cost from the neighbour pass's counts | H1, H10, C |
| A far mob as one entity carrying a count | Not planned: it breaks "the same entity in every tier". A game spawns from a den instead | H's 10,000 |
| Take-off, landing and climbing | ANIMATION's expansion points, with a steering term to match | W, S, H5 |
| A swarm a frame function can scare, and a 2D swarm | A few repeller points a frame function gives the ambient pass; a 2D draw for the same simulation | S, T, C |
| A cooked racing line | A content step that makes the racing line's data from the course | R6 |
| Learned rivals | A fourth writer of the same action map, evaluated on the CPU in the profile's numbers. Still not built here | R |
| A meeting: several characters at one thing, each with a role | A smart object a step spawns with a spot for each member, which starts each member's named routine | T1 of the second round |
| A budget of Full characters | A count for each tier beside its radius, filled nearest first | C of the second round |
| A field settled by sector, and a cost from the entity on a cell | Behind mechanism 7's read, and in the host's ground source | C3 of the second round |
| A place to flee to | NAVIGATION's named expansion, asked by a flee step in place of a straight flight | W9 of the second round |

## What the third round changed

The reports are in the main checkout under `tmp/sdk-dogfood-ai-3/<game>/REPORT.md`. A finding is the game's
letter and the number of the friction in that report's section 3, with the same letters, and "V" is its
verdict. [The module list](../ARCHITECTURE.md#the-third-dogfood-round) has the whole round on one page, for all
four designs. This table is this module's part. Nothing here changes what a base word means: each row writes
down a contract the designs left open, or adds a word beside the ones that stand.

| Change | Where | The findings it answers |
|---|---|---|
| Every function of a step is given one step view, and a table says when each is asked and what it may do. A keyed draw inside one is keyed by the character | [11](#11-routines) | T9, H9, S9, W9, W10 |
| The event that a routine ended carries a fixed list, target and spot included. A despawn is an ending as interrupted. A start may be refused | [11](#11-routines) | S2 and SV, H1, H5, W9, T14 |
| A "forget the target" step, so a routine can say the thing is dealt with | [11](#11-routines) | S2 and SV. The stealth report named the ending contract the change that would raise its confidence most |
| A routine value: one plain value of the game's that a routine's steps share, in the cursor | [11](#11-routines) | R9, T6, C4, and R3 of the second round |
| Any argument of an engine's step may be given by a function. A place that is an entity, a spot or a known target is followed | [11](#11-routines) | R10, T9, C4, H7, W7, T14 |
| A rule's write stands under a step's, for every want | [11](#11-routines) | H6, T5, C7 |
| A second, shorter exit for an interruption | [11](#11-routines) | W5 |
| A spot may be claimed before it is gone to, a routine used as a step reads the outer routine's spot, and a pick-up claims before it walks | [11](#11-routines), [4](#4-smart-objects) | C1 and CV, C3 in part. The colony report named it the change that would raise its confidence most |
| The steering answer: what the passes work out for a body a control function moves, under a name of its own | [2](#2-steering) | H1 and HV. The horde report named a player's character as a full body the change that would raise its confidence most |
| A held body: one character holds, carries or leads another's, and every ending gives it back, a despawn included | [2](#2-steering), [4](#4-smart-objects), [11](#11-routines) | H1 and HV, S7, W3 |
| A routine on a character a control function moves | [11](#11-routines) | H1, T3 |
| Waits until a moment of the day clock the host gives. A sleep step that ends when its character wakes. A waking marks the character to think now | [6](#6-simulation-level-of-detail), [11](#11-routines) | T2, T4, C2, W4 |
| Which tiers have a mind is said, and a kept-awake limit may last until a tick, so a wake holds | [6](#6-simulation-level-of-detail) | T1 in part, H8 |
| A sense of the game's own in the sense pass. A rule that notes a percept is given its identity at once | [8](#8-senses-and-memory) | W1 and WV. The wildlife report named it the change that would raise its confidence most |
| The course group's inputs: where the racing line comes from, a pace scale and a line bias on each craft, the room beside each neighbour, and an answer that brakes for the bend ahead | [9](#9-bots-and-rivals) | R2, R3, R7, R8 and RV. The racer's report named the first three the change that would raise its confidence most |
| A flow field says its cell size and its reach, a read names a link ahead, and a gate's leaf is counted once | [7](#7-flow-fields) | H4, C11, C6 |
| Spots closed by tag. A rule marks a character to think now | [4](#4-smart-objects), [5](#5-choosing) | T8, S5, T |

**Left out or left for later**, each with the reason. None changes a mechanism above.

| Asked | By | Why not now |
|---|---|---|
| A Dormant tier that goes on scoring and runs routines coarsely | T1 and TV | The Far tier is that: a mind at a long interval on a body that follows its route, with the game's code unchanged. Dormant stays mindless so five thousand sleepers cost nothing. A town leaves Dormant out in one line. If WP6's cost record shows Far too dear for a town of thousands, a Far body out of the index is the named expansion below, and no word of a game's changes |
| A pick-up that takes part of a stack | C3 | A stack and its count are the game's component, and the engine cannot split an entity it does not understand. The pick-up now claims before it walks, which was the half that let two settlers set out for one meal |
| Hearing along the mesh, in the base | S4 | A path length for every noise and hearer. No game on the plan is a stealth game, and it plugs in at the hearing's range as before. It stays the first expansion a stealth game should ask for |
| One step that brings two characters together | T3, W | The third time asked. A hold, a named routine started on the other and the ended event's fixed list make it shorter than it was. It stays a named expansion until a game on the plan has a conversation |
| A squad that shares out a noise before anyone sets out | S6 | A spot on the squad's own entity, found by the scorer and scored as a candidate about that spot, is the claim at scoring time |
| A percept for each sense of one subject | T7 | One percept for a subject keeps one candidate about it. A greeting is a noise that marks its hearer to think now, or an event about them |
| Components a rule-started routine gives back, and senses switched off by a step | S8 | The ending function is where a game puts back its own. A rule takes the senses off a knocked-out guard and puts them back |
| One call that retires a body | H5 | A despawn is now an ending that cleans up, and a corpse is a thing the game spawns |
| A crossing for each nav agent | H11, W | A crossing's step reads its character's own components, so one crossing serves a slow climber and a fast one |
| One body that walks and flies | W2 | It needs a game with birds that walk. The forest's hawk perches by a spot. It stays with take-off and landing below |
| A point of interest for tiers alone, with no navigation round it | W6 | One marker with one set of radii keeps the check simple. Named below |
| A second subject in a record's line | C9 | A consideration's name and the number it read already say which raider sent a defender to the wall |
| The way a percept's subject faces | H9 | A thing in view is read where it stands, and a thing out of view has no facing a character could know |
| Worlds stepped in batches for training | R | No learned policy is built or planned |
| What ground a body stands on, as a component | T10, C, W | NAVIGATION's nearest point already says the area and the gate |
| A step that succeeds when its spot's owner is gone | C8 | A step that ends is followed in the same tick, so a "leave the spot" step runs before the rule that turns the finished blueprint into a wall |

**Named expansion points** added by this round. Those of the earlier rounds stand, but for the routine value
and the steering answer, which are now built.

| Later feature | Where it plugs in | Asked by |
|---|---|---|
| A Far body kept out of the index, its place worked out from its route | Behind the Far tier, chosen by the tier's own setting. The think function and the routines do not change | T1 of the third round |
| A pick-up that asks the game what to take | A function of the game's that the pick-up step asks for the thing, which may spawn the portion by an event first | C3 of the third round |
| A point of interest for tiers alone | A mark on the point of interest that NAVIGATION's build skips | W6 of the third round |
| A crossing chosen by nav agent | A second key beside the link's kind where a crossing is declared | H11, W of the third round |
| A body that walks and flies | A want that says which the body moves as, given back like any other, with ANIMATION's take-off and landing | W2 of the third round |
| A field drawn on screen and read at a point | Beside the navigation overlay, from the field's derived costs | C, H of the third round |
