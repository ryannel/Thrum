# Characters: noticing, choosing and moving

NPC makes a herd graze, take turns at the water, bolt from a noise and come back, and makes a guard chase a thief round
a corner and search where it lost sight of him. It gives a game steering, crowd avoidance, places to use, senses with a
memory, scored choices and routines, and it makes distant characters cheap. The options, scores, routines and speeds are
always the game's rules and data.

It does not find routes ([NAVIGATION](../NAVIGATION/DESIGN.md)), move bodies (the game's walk rule, with
[SIM-3D](../SIM-3D/DESIGN.md)'s kinematic move) or pose them ([ANIMATION](../ANIMATION/DESIGN.md)). Paths below are
inside `crates/thrum-npc/src/`, and `tests/` is beside it, unless they start with a top-level folder.

**A 3D game made with the SDK uses one part of it:** `Crowd` steers and moves everybody who has a `Walker3d`
([the chapter](../../sdk/minds.md)), without the passes below. Its `Senses3d` are the SDK's own
(`crates/thrum/src/walkers3d/notice.rs`), and `senses/` here serves only the hosts below. The rest still waits for an SDK
game ([what comes next](../next/minds.md)). Its users are the reference
scenes in `examples/herd-3d` (run by `examples/npc-run`) and the proving ground's wildlife in
`examples/v1-game/src/wildlife/`. Each is its own **host**: the code that calls the passes and connects them to the
level. No host joins it all yet. The wildlife uses neighbours, steering, avoidance, senses, choice and spots over a real
mesh, but no routines or tiers. The scenes run routines on scripted route answers. The tiered act and think
(`act_character_tiered`, `think_with_routine_tiered`) run only in tests.

## The shape

`thrum-npc` is a **rule package**: it depends on `thrum-core`, `thrum-sim2d` and `thrum-sim3d` only, and computes in the
profile's `Number`, so a tick gives the same bits on every device, worker count and replay. It is a set of kernels: it
owns no schedule, no entities and no level. **Every kernel reads what was committed before it ran and writes only its
own member's output**, so any split over workers gives the same answer. Steering ends at an `Intent`, a wanted velocity
and facing. No kernel moves a body.

### A tick

`STANDARD_ORDER` in `pass_order.rs` holds the nine passes, what each must follow and what goes wrong if it doesn't:

1. **Tiers** decide how much work each character gets, from its distance to the nearest point of interest.
2. **Neighbours** gather one list for each member, which every later pass shares.
3. **Senses** test sight, hearing and proximity, and write percepts into each character's memory.
4. **Think** scores the game's options for each character that is due, and picks one.
5. **Act** runs the routine that belongs to the choice, one step at a time, and writes what the body should do. It reads
   last tick's route answer.
6. **Routes** are the navigation mesh's pass. The host copies the next corner onto the character.
7. **Steer** turns the step's want, this tick's corner and the flock terms into a wanted velocity.
8. **Avoid** has the final word, so nobody walks into anybody or through an edge.
9. **Walk** is the game's rule, which moves the body.

The host runs them. `build_pass_schedule` makes a schedule with the game's rules tied beside a pass, and
`check_pass_schedule` refuses one that is out of order or lacks a pass the scene needs. A pass may stand early only if
it is marked `on_purpose`. The order is data because a wrong one still runs, only a tick late, and nobody finds that by
eye.

### Who owns each kind of state

| State | Owner | In the digest |
|---|---|---|
| Position, velocity, needs such as thirst, options, weights, limits | the game | yes, as the game's own |
| Current option and since when; percepts; the routine's cursor; tier and itinerary (`Choice`, `Memory`, `Cursor`, `TierState`) | the character | yes |
| Its mover, and a running overlay (`MoverState`, `CharacterOverlay`) | the character | yes |
| Whose spot it is; who carries or holds whom; whose turn it is for a sight ray (`Spots`, `Holds`, `SenseState`) | one table for the world | yes |
| Noises made in act, which next tick's senses hear | the host | yes |
| The time of day (`DayClock`) | the host, one for the world | yes |
| What the body should show or do (`CharacterWants`) | a rule, the routine's step, or an overlay, in layers | yes |
| Why it chose, what it is doing (`Why`, `Doing`), neighbour lists, pass counts | derived | no |

A rewind restores everything marked yes. A kernel that reads anything else outside the world is a bug.

## Decisions that bind

### Neighbours: one query, shared

Each member asks SIM-3D's or SIM-2D's index once a tick, and flocking, avoidance and proximity all read that list
(`neighbours.rs`). A query for each term would multiply the dearest step. Lists are ordered by squared distance, then
layer, then slot, and cut to the group's `count`, so a dense crowd has a bounded cost and every machine cuts alike.

### Steering: terms, then limits

A `Want` is one goal: stop, seek, flee, pursue, evade, arrive, or moved by the game. It is taken at a **pace** with a
rank (walk 1000, run 3000, up to eight, and speeds must rise with rank). A character without the pace asked for uses its
nearest slower one. The flock terms (`keep_apart` and others in `steering.rs`) are separate functions the game weighs,
because weights are where a species' character lives. Give members slightly different weights with a keyed draw, or the
flock reads as machinery. `Limits::apply` comes last and bounds speed, turning and acceleration.

### The SDK's crowd: time to contact, then a push

`crowd.rs` steers each walker by the time until he would touch somebody, as people do, and then pushes apart what still
touches. It works from one flat list and never promises that no contact happens, so two streams get through one door,
where the method below locks. In a place too narrow for two abreast the streams take turns of ten seconds. Everybody
faces between the way he moves and the way he wants to go, and turns the more slowly the less he moves either way, so
that nobody in a press turns his head to and fro.
[The measurements](../next/minds.md#decisions) that chose it are decisions 7 and 14.

### Avoidance: ORCA, not forces

`avoidance.rs` solves a small linear program for each body, after van den Berg and others' reciprocal method (ORCA).
Bodies share the effort equally unless their priorities differ, and then the lower one takes all of it. Force-based
avoidance, as in Unreal's Mass, needs tuning for each density and can oscillate.

- **Contact now and danger ahead are separate.** The gap that must hold this tick is a hard line. The look-ahead is
  soft. When nothing satisfies all of it, fixed edges are kept first, then gaps, and the look-ahead is broken the least.
- **A standing or non-avoiding body is an obstacle.** Its neighbours take the whole responsibility. Otherwise resting
  characters shuffle.
- **Ties are broken on purpose.** An exact head-on meeting turns both bodies to their own right. Bodies held up at an
  opening go in order of *distance left*, then entity order. Entity order alone locked a doorway for good.
- **An edge is a `Wall` or a `Boundary`, never guessed** (`edges.rs`). A wall keeps the body's radius away. A navigation
  mesh's outer edge has already been pulled back by the radius, so the body's centre may reach it. Treating one as the
  other closes doorways or lets bodies clip walls.
- **An edge source gives nothing for a body off the mesh.** Avoidance keeps a centre on the side where it stands, so an
  edge read from outside would hold the body out (`NavEdges` in `examples/v1-game/src/wildlife/herd.rs`).

### One mover for each body

`decide_mover` in `mover.rs` is the only place that decides who moves a character this tick: whoever holds it, else a
step that said "moved by the game", else the engine's walk or its control function. For a body with a control function,
steering's result is only a `SteeringAnswer` the function may read.

### Smart objects: places are claimed

A **smart object** is an entity or level piece with up to 256 **spots**, each with a place, a facing and tags
(`smart.rs`). A character finds one by tag, claims it and then goes, so two deer never walk to one drinking place. A
claim in a serial rule is answered at once. Claims from a parallel pass are collected and settled in entity order, and
the loser gets an event. `Holds` in `holds.rs` does the same for carried things and held bodies, and tells the host when
to attach or put down. Closing, disabling or despawning the owner ends its claims.

### Choosing: scores with commitment

An option's score is the product of its considerations, each a value from 0 to 1 through a curve, with a correction so
that options with many considerations are punished less (`choice.rs`). The game scores one candidate for each option and
target. Ties go to the earlier option, then the earlier target. A candidate that scores 0 can still win if nothing
scores more, so always list an idle option.

- **Commitment stops dithering.** The current option gets a bonus and a minimum stay, while the game still lists it. An
  event ends the stay but not the bonus. Saying the option is done, or letting it go, ends both.
- **Orders and planners plug in from outside.** A rule holds an option (`Choice::hold`) or starts a routine
  (`start_routine`), and the scoring stands aside.
- **Thinking is spread out.** A `Cadence` and a think number stagger characters over ticks. `think_now` makes one react
  on its next think pass. The game's own needs must grow by `ThinkView::elapsed`, never by one tick a think.
- **`Why` is a record and not state.** It lists what was scored and why the winner won.

### Tiers: the same mind, less often

| Tier | Neighbours | Senses, thinks, steers and acts | Avoids |
|---|---|---|---|
| Full | group's count | senses and thinks at the game's cadence, steers and acts every tick | yes |
| Reduced | at most 4 | senses every 8 ticks, the rest every 4 | yes |
| Far | at most 2 | senses every 24, the rest every 12, holding its velocity between | no |
| Dormant | none | never; its place is worked out from an itinerary | no |

The numbers are `TierConfig`'s defaults in `tiers.rs`, with hysteresis at each radius. A game's scoring never reads the
tier. A far mob as one counting entity was rejected, because its members could not be woken one by one.

- **A dormant place is arithmetic**, never stepped: where the itinerary puts the character after so many ticks. An
  adopted route lasts one dormant spell, and each new spell starts from where the character stands.
- **Things wake a sleeper:** a point of interest, a noise it listens for, or a rule. After a noise or a rule it stays
  awake for at least 60 ticks (`wake_hold`). `KeepAwake` and `ForceDormant` let a rule overrule distance.
- **With no point of interest, everyone goes to the outermost enabled tier.** A headless test must declare one.
- **`DayClock` only rises.** A change of rate starts a new segment, so "until dawn" can be answered without stepping. A
  scene with such a wait and no clock is refused when the routines are validated.

### Senses and memory: percepts, not the truth

A character acts on what it noticed. A **percept** has an identity, a subject if there is one, the last sensed place,
the tick, the sense, a strength, whether the last test still sensed it, and since when without a break
(`senses/memory.rs`). A meter such as suspicion is the game's to build from these. Memory has a capacity and a lifetime
for each sense, and a percept that ages out is forgotten.

- **Rays have a tick allowance**, served in turn over observer and target pairs from a cursor in the world's state. A
  pair whose turn has not come *keeps what it knew*. Treating "not tested" as "not seen" would make guards forget at
  random.
- **Noises are heard every tick** whatever the sense cadence, because they exist for one tick.
- **Hearsay** is a noise that tells of a percept. It replaces what the hearer knows only if it is newer, so a shout
  never overwrites a guard's own eyes. A sleeper it wakes does not get the percept.
- **An option may be about a percept** and then goes to where the target *was sensed*. A step that arrives and does not
  sense the subject fails as `Lost`, which is how "chase, lose him, search from the corner" is written without a special
  case. A percept of a mere place, such as a noise, is reached and the step succeeds.

### Routines: steps as data, with four endings

A **routine** is a list of steps an option runs: go there, claim and go, wait, do an activity, pick up, look, make a
noise, or the game's own (`StepKind` in `routine/types.rs`). It ends exactly one way: succeeded, failed with a reason,
timed out or interrupted. It is data with a `Cursor`, and not an async function, because a cursor can be digested,
rewound, saved and sent to a player who joins.

Two forms lost. Hand-written timers and sub-states leak: a deer frightened off its drink keeps the spot. A behaviour
tree puts the choice in the tree and its memory in a hidden blackboard. Here scoring chooses and a routine carries out.

- **What a step sets, its ending gives back.** `CharacterWants` layers a rule's wants, the step's, and an overlay's. A
  step's layer is dropped when it ends, whatever the ending, so nothing has to be cleaned up.
- **A spot belongs to the routine that claimed it** and is released when that routine ends, unless the step said `keep`.
  Losing the spot fails that routine, because the steps after a claim presume it. Losing a kept one fails nothing.
- **Act has two phases.** `act_character` runs in parallel and writes only its character and an outbox.
  `settle_act_pass_with_holds` then releases, and grants claims in entity order. Never grant a claim inside the first
  phase.
- **Four ways to nest and no more:** a list, a sub-routine that may repeat, the first that can, and one alongside. Depth
  is at most four (`MAX_ROUTINE_DEPTH`), counting link crossings. A fifth form needs a game that cannot be written
  without it.
- **A step kind runs in three places.** `exec.rs` and `steps.rs` run the main line, `side.rs` the side of an alongside,
  `crossing.rs` a link's or gate's routine. A kind is declared in `types.rs`, which also lists what an overlay may use.
  Declaring a routine does *not* refuse a kind its place cannot run. In a side, `Noise`, `Pursue`, `PickUp`, `PutDown`,
  `HoldBody`, `LetGo`, `ForgetTarget` and `Steer` do nothing and never end. In a crossing, a kind it lacks, such as
  `GoTo`, succeeds at once.
- **An overlay is a second, smaller routine** for glancing or calling while the main one works. It may look, gesture,
  reach, make a noise, send an event, wait or run a custom step, and never move, claim or hold the choice.
- **Bounds:** 32 instant steps a tick for each character. A `Forever` round that fails waits for the next think.
- **An exit activity**, such as getting up, plays before the next option starts.

## What the host connects

| The host gives | From |
|---|---|
| The next corner, and `RouteStatus` | NAVIGATION's route, or authored points. `RouteWant` says which goal and filter to ask for |
| The edge source | the mesh's boundary edges, or a list of walls |
| Where a dormant body is drawn | the tier pass's `DormantPlace`. The host also suspends the route, and puts a woken body on the mesh |
| Crossing a link, opening a gate | `default_crossings` and `open_gates` in the act pass's outbox, unless a routine is declared for the kind |
| Attaching and putting down carried things | `CarryCommand` |
| The day clock, the direction of a look, custom senses | its own state and functions |
| The end of a character | `despawn_character_with_holds`, called before the entity goes, so its claims are released |
| The movement itself | the walk rule, for bodies `decide_mover` gives to the engine |

`thrum-npc` has its own small link, gate and filter types and never names NAVIGATION's, so a list of points can test a
kernel and a 2D level needs no mesh.

## Rules that must hold

- **Same bits everywhere.** Each reference scene is run straight, rewound and in parallel, and compared with retained
  digests (`examples/npc-run/tests/`). `scripts/npc_conformance.py` does it on the Mac, in Chrome and on the iPhone
  simulator, and times the kernels. A change to any kernel's answer needs new ones:
  `scripts/npc_conformance.py retain --scene <name>`.
- **One neighbour query a member a tick** to each index its group reads, and no pass runs for a tier that leaves it out
  (`tests/tier_work.rs`).
- **Exact fits pass.** A corridor two bodies wide and a gap one body wide must let bodies through. The solver allows
  closing to 1/2048 of a unit from contact for this (`tests/avoid.rs`, `tests/edges.rs`).
- **An unserved ray changes nothing it knew** (`tests/rays.rs`), and older hearsay is refused (`tests/telling.rs`).
- **Every routine ending releases what the routine held** (`tests/routine_endings.rs`, `tests/routine_spots.rs`).
- **Both of avoidance's horizons are at least one tick.** Shorter ones are refused.

## Known limits

- **Not built:** flow fields for a horde with one goal, rivals that drive a course, and swarms drawn on the GPU. A horde
  asks for a route each.
- **Tiers change more than cost.** A tier's interval *replaces* the character's own cadence, so a slow thinker thinks
  more often in Reduced than in Full. An exit activity counts act passes and not ticks, so it lasts 4 to 12 times longer
  far away.
- **Routine steps seek and stop dead.** None brakes with `arrive`, and none turns a character to its spot's facing. A
  scene does that itself, as the wildlife does. The `Pursue` step does not lead its quarry. `PickUp` crosses no
  link or gate on its way, so put a `GoTo` before it.
- **Only sight or a custom sense can lose a target.** With hearing or proximity alone, a percept stays "sensed" until it
  ages out.
- **Tiers and holds do not combine in avoidance.** `solve_tiered` and `solve_with_movers` are separate, so a scene with
  distant characters and held bodies has no one call for both.
- **`Spots::find` looks at every spot in the level**, which suits dozens and not a forest of perches.
- **A default crossing is a straight line at a walk.** A leap needs a routine declared for that kind of link.
- **There is no planner, learned policy or language model in the tick**, and no visual editor.
