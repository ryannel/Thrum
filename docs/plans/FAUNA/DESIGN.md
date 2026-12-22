# FAUNA: the forest's wildlife

A deer herd comes down from cover to the river, takes turns at the bank, grazes, beds down in rain and at night
and bolts from a visitor who walks into view. A small flock of hawks circles above the river and roosts on the
bank. FAUNA owns what is the forest's own: which animals there are, what they do through the day, how the herd
and the flock are made up, and where the drinking spots, perches and cover are. Everything those choices call on
is an engine module's.

## The request

The owner's forest goal of 5 December 2026 asks for "a little river flowing through the scene with animals moving
around". The owner's request of 9 December 2026, as the lead gave it: "decide what Thrum, as a modern and powerful
game engine, should provide for game AI, and what stays as stand-alone code in the forest valley showcase."
[Track 10 of the module list](../ARCHITECTURE.md#track-10-game-ai) answers it, and this design is FAUNA's side
of that boundary. The owner approved track 10's design on 10 December 2026 and reopened WP3 for
[the first release](../NORTH-STAR.md) on 22 December.

## What exists

- **WP1** delivered the skeletal path: cooked skeletons, skins and clips with a checked binding, in-place
  locomotion clips, a shared pose for the main view, the mirror and shadows, and motion vectors under C07. From
  ANIMATION WP1 that path is [ANIMATION](../ANIMATION/DESIGN.md)'s to extend, and nothing in this design changes
  it.
- **WP2** put FOREST-ASSETS WP3's deer and hawk on the dressed valley and running river: one deer that walks
  between a cover waypoint and the bank, drinks and takes cover in rain and darkness, and one hawk that takes off
  and crosses the skyline. Its code is `examples/v1-game/src/fauna.rs` with `fauna/`: a seeded scene rule, a
  waypoint walk, a gait advanced by achieved distance, hoof pins applied through `LimbReach`, and `FaunaFeed`,
  which hands the draw the state committed at the presented tick.
- **WP4** made the proving ground build for Linux and Windows with the wildlife in it.

WP3 replaces WP2's one deer and one hawk with the herd and the flock below. It keeps what WP2 proved of the
committed tick, listed under [the day](#the-day-on-the-committed-tick).

## If the herd does not pass

The owner's limit is two failed reviews, of FOREST-ASSETS WP6 or of WP3. The release then shows WP2's accepted
deer and hawk across the river, with their hooves planted on the bank. WP3 merges before its review, so its first
merge takes WP2's scene off `main`. Two things keep the accepted animals within reach:

- **The engine keeps what WP2's scene calls until WP3 is Done.** WP3 changes and deletes nothing in `crates/`.
  `LimbReach` in `crates/thrum-asset`, with the skinned draw's use of it and its tests, stays even while nothing in
  the proving ground calls it. WP2's pins stay restorable. Once WP3 is Done, retiring `LimbReach` is for ANIMATION
  to plan, because it owns the skeletal path.
- **WP2's scene code comes back from a named revision.** `bbd50d17b` holds it as accepted: `fauna.rs`, `fauna/` and
  their connections in the rest of `examples/v1-game/src`. Before its first merge, WP3's builder writes in the log
  the last commit of `main` without WP3's work, which holds the same scene on that day's engine. The log's revision
  is the one to restore from.

**Who puts it back.** After WP3's second failed review the lead parks WP3 and gives one builder the return as a
small change: WP2's scene in place of the herd's in the forest scene, on the release revision. It is finished when
WP2's own tests (`fauna::tests`) pass and one visit on the Mac and one in hardware Chrome show the deer walking,
drinking and leaving on planted hooves and the hawk crossing. River Bend then takes WP2's scene as its example.
If FOREST-ASSETS WP6 is what stops, WP3 never starts and WP2's scene is still in place.

## From cooked clip to draw

This is the record of the skeletal path as WP1 delivered it, kept because other designs point here. ANIMATION
owns it from its WP1, and [its design](../ANIMATION/DESIGN.md) says how it grows.

- **Products and binding.** C05 cooked products and COOKED-DRAW residency carry joint hierarchies, inverse bind
  transforms, normalised influences, animation tracks and conservative animated bounds. A skin and a clip each
  carry the content identity of their skeleton binding: joint identities in palette order, parentage and bind
  transforms. Draw admission checks both bindings against the selected skeleton and each vertex influence against
  the joint palette's length. A refused replacement leaves the last good resident generation drawing, under
  [CONTENT-LOOP's publication rule](../CONTENT-LOOP/DESIGN.md#one-publication-one-switch-wp1-wp2).
- **In-place clips.** A locomotion clip's root leaves route travel and heading to the world. The cook refuses a
  travelling root.
- **One pose for every view.** An instance is sampled once for the union of the main view, the requested
  secondary views, the river mirror among them, and the shadow casters they need, and its joint palette is
  uploaded only when it changed. Culling stays conservative over the supported clips and blends.
- **Motion under C07.** A view that writes motion projects the same material point at the current sample and at
  that view's history sample. An instance with no prior deformation reports invalid motion.
  [C07 render scene, views and temporal data](../../design/CONTRACTS.md#c07-render-scene-views-and-temporal-data--v2-with-p4v3v4).

## Where it runs

The proving ground's forest scene, the one WP2's bank scene uses: `examples/v1-game` with `THRUM_SCENE=forest`
and the wildlife's store, on TERRAIN WP2's dressed valley and running river. That scene has no trees, and making
trees solid is no part of this module.

The scene's fixed level for navigation is the valley's heightfield piece, a solid piece at each bank boulder and
the piece only navigation sees over the river where it is too deep to wade. All three come from the read-only
accessors NAVIGATION WP2 added to the valley. It takes none of the navigation selection's stand of posts, its
gate, its marsh or its links. What `ForestValley::collision()` returns does not change.

NPC WP3 to WP5 left a wildlife selection in the proving ground with stand-in animals. It stays as those
modules' proof. The forest scene uses the same connections between the engine's modules that the selection uses,
shared with it and not written a second time: the route's corner copied onto the entity, NAVIGATION's
boundary-edge query as avoidance's edge source, and the movement rule that turns intent into SIM-3D's kinematic
move.

## Who lives here

| Group | Make-up | Drawn with |
|---|---|---|
| **The herd** | Nine deer: one buck, six hinds and two fawns | FOREST-ASSETS WP6's deer rig. The buck is WP3's antlered deer, a hind is the hind skin on the same skeleton, and a fawn is a hind at a smaller scale, whose stride and gait speeds ANIMATION scales with it |
| **The flock** | Five hawks | FOREST-ASSETS WP6's hawk rig |

Each animal's scale, its thirst and its think number vary by the rules profile's keyed random function, so two
runs from one seed agree and no two animals are in step.

**Places**, authored in the scene and placed against the valley's landmarks:

- **Three drinking spots** on the bank, each a spot of a smart object owned by a piece of the level, facing the
  water where a deer can stand with its forehooves at the edge and reach the pool. There are fewer spots than
  deer, so the herd has to take turns.
- **Eight perches** on the bank boulders and deadwood, spots of the same kind, one for each hawk and three spare.
- **Cover**: a region of the valley floor above the bank where the herd rests, out of sight of the bank's open
  ground.
- **The meadow**: the open ground between cover and the bank, where the herd grazes and waits.
- **The circuit**: the region and altitude band above the river that the flock keeps to.

**The visitor** is a body in the world: a walker on the layer the herd's sight names, moved by the scene's input
commands on the committed tick. A view may ride it. No sense reads a camera, because two screens differ and the
simulation must not. The visitor makes no noise, so a deer notices it by sight alone and one hidden behind a boulder
alarms nobody.

## What an animal does, and which mechanism does it

FAUNA writes the left column as plain Rust rules of the scene. The right column is used as its owner delivers
it. If one cannot do what this design asks of it, the builder writes the proposal in the log and ends `BLOCKED`,
and does not write a substitute in the scene.

| The forest's choice (FAUNA) | The mechanism that carries it out |
|---|---|
| A deer's options: graze, go to drink, drink, wait for a spot, rest in cover, flee. A hawk's: circle, roost. The considerations each is scored on: thirst, daylight, rain, the herd's alarm | [NPC's scored choice](../NPC/DESIGN.md#5-choosing), with its think cadence, commitment and record of why |
| Where a deer goes for its option: a drinking spot, a place in the meadow, a place in cover | A [NAVIGATION route](../NAVIGATION/DESIGN.md#11-routes) to that place. The scene holds no path and follows none |
| The herd travels as a loose group and passes boulders and its own members | [NPC's herd](../NPC/DESIGN.md#2-steering): the flock terms, the route's corner, and local avoidance over NAVIGATION's boundary edges |
| One deer to a drinking spot and one hawk to a perch | [NPC's smart objects](../NPC/DESIGN.md#4-smart-objects): find by tag, claim, release |
| A deer sees the visitor and barks, the herd's alarm is raised on the herd's own entity, every member flees to cover, and the herd returns once the visitor is forgotten | [NPC's senses and percepts](../NPC/DESIGN.md#8-senses-and-memory): sight with line of sight against the level, the bark as a noise of the scene's own kind, percepts that age |
| How fast a deer travels in each option: a walk to graze and drink, a trot to gather, a gallop to flee | Walk, trot and gallop are the herd's [paces](../NPC/DESIGN.md#2-steering), each with the speed FAUNA gives it, and an option's steering want names one. [ANIMATION's locomotion set](../ANIMATION/DESIGN.md#2-the-locomotion-set) picks the gait from the motion the body achieved |
| What a standing deer is doing: grazing, drinking, lying down, lying, getting up. What a hawk is doing: perched, taking off, flapping, gliding, landing | An [activity](../ANIMATION/DESIGN.md#8-activities-stances-and-the-pose-stack) the rule writes as world state. The rig maps it to a clip |
| What a deer watches: the visitor it has a percept of | The look target the rule writes. [ANIMATION's look](../ANIMATION/DESIGN.md#3-meeting-the-ground) turns the neck and head |
| Hooves on the bank's slope, a lying body on the ground, a muzzle that meets the water | ANIMATION's planted feet and ground layer. The scene pins no hoof, solves no leg and samples no clip |
| The flock wheels over the river and lifts over rising ground | [NPC's flock](../NPC/DESIGN.md#2-steering) in three dimensions with its altitude band |
| A hawk's body faces along its flight and banks into its turn | The flock's movement rule, which integrates the intent and writes the body's transform. FAUNA writes that rule, as C03 gives a game its movement |
| A hawk on its perch | The held support of ANIMATION's mechanism 1, with the perched activity |

**The bird flies on activities.** ANIMATION's flying gaits, which choose flap or glide from the flight itself,
are its WP5 and are built on request. Until then the hawk's rule writes the flap, glide, take-off and landing
activities from its own climb and speed, and the rig plays them. If WP5 is built, that rule gives way to it and
nothing else here changes.

**Drinking.** A deer that holds a drinking spot walks to it by its route and arrives with the spot's facing,
which NPC's arrive gives. The drink activity starts once it stands. The spot is placed so the drink clip's
muzzle reaches the pool from there, and ANIMATION's ground layer fits the hooves to the bank. A pose never moves
a body, so a deer whose muzzle misses the water is a spot placed wrong.

## The day on the committed tick

The considerations read ENVIRONMENT's committed day phase, light and rain, so the wildlife follows the same
world the sky does. The behaviours, each across the range below:

- **Clear daylight.** The herd grazes in the meadow, and a thirsty deer goes to drink. Deer take the drinking
  spots in turn, the rest wait or graze, and every deer drinks.
- **Rain.** Rain that starts marks every animal to think now. A deer that is not in cover chooses cover on that
  think, and none goes to drink while it rains. The hawks roost.
- **Darkness.** The herd goes to cover and beds down: lies down, lies, and gets up at dawn. The hawks roost and
  lift off after dawn.
- **The visitor.** A deer that senses the visitor raises the herd's alarm. Every member flees to cover at a
  gallop and the herd comes back only after its percepts of the visitor have aged out. A deer that is lying down
  when the alarm is raised gets up first: its rule writes the getting-up activity and holds the body still until it
  ends, then lets it bolt.
- **A held solar hour.** The Sun stays in place while game ticks advance travel, activities and wingbeats.
- **A pause.** Activity, place and pose hold across draws, and resume continues from the same phase.
- **Time-lapse.** A faster solar schedule changes what the animals choose and leaves strides and wingbeats at
  their ordinary pace.
- **An hour jump.** Each animal thinks again where it stands. Its place is continuous and its pose changes
  through ANIMATION's transitions.
- **Replay.** The same seed and the same edits on the same effective ticks give the same world on every tick,
  at any draw cadence.

All of it is world state: choices, claims, percepts, the alarm, activities, places. Nothing the draw does
reaches it.

## Range

- **Time of day.** The whole day, at ordinary speed, held and in time-lapse.
- **Weather.** From clear to ENVIRONMENT's rain, starting and stopping at any tick.
- **The visitor.** Anywhere a walker can stand on the scene's navigation mesh, approaching hidden behind the
  bank boulders or in the open, standing still, and leaving.
- **Distance.** From beside the bank to the far side of the valley. Every animal takes ANIMATION's near or mid
  tier. The far tier's pose textures are ANIMATION WP3 and are not used or waited for.
- **Population.** The nine deer and five hawks above, and no more. Crowds are ANIMATION WP3's and NPC WP6's.
- **Targets.** Native Mac and hardware Chrome for the running scene. The rule's tests need no device.

## Not built

Each is a limit on what a builder may add to the scene:

- **No path, no steering arithmetic, no reservation and no sense written in the scene.** They are NAVIGATION's
  and NPC's.
- **No pose driver, leg solver, hoof pin or clip choice in the scene.** They are ANIMATION's. WP3 removes WP2's
  waypoint walk, its `LimbReach` use and `FaunaFeed` from the proving ground.
- **No change to the skeletal path**, to NAVIGATION's or NPC's crates, or to SIM-3D, and nothing deleted from them,
  because [the accepted deer and hawk](#if-the-herd-does-not-pass) still need `LimbReach`.
- **No predators, no other species and no trees made solid.** None is asked for.
- **Nothing in the external showcase.** River Bend's own project brings the animals into its scene
  ([what River Bend needs to do](../NORTH-STAR.md#what-river-bend-needs-to-do)), from what [WP3 hands it](#interfaces).

## Interfaces

**Provided.** Nothing another module builds on. FAUNA is the first user of track 10's three modules.

**Handed to River Bend.** That project builds on the engine's crates, not on the game SDK, and copies the scene's
rules as an example. WP3 leaves it a note at `.orchestrate/evidence/FAUNA/WP3/river-bend.md` naming the revision, the
crates the scene calls (`thrum-nav`, `thrum-npc`, `thrum-sim3d`, `thrum-animation` and the skinned draw in
`thrum-asset-gpu`), the example files to copy (the herd's and flock's rules, and the connections they share with the
wildlife selection in `examples/v1-game/src/wildlife/`), and the rigs' pins with how to restore them.

**Used.**

| From | What |
|---|---|
| NAVIGATION WP2 and WP7 | The valley's accessors for its heightfield piece, boulder placements and river depth; the mesh for the deer's nav agent; routes and their next step; boundary edges |
| NPC WP3 to WP5 | Herd and flock steering with avoidance, the connections the wildlife selection uses, smart objects, scored choice with its record, senses and percepts |
| ANIMATION WP1, WP2 and WP8 | The rig: locomotion sets, planted feet, the ground layer, the look, activities and the held support, and the skinned draw between published ticks |
| FOREST-ASSETS WP6 | The deer rig with its walk, trot and gallop, its hind skin and its activity clips, and the hawk rig with its activity clips |
| ENVIRONMENT WP2 | Committed day phase, light and rain |
| TERRAIN WP2 | The dressed valley, its landmarks and the running river |

## Cost and visual reference

One record on the Mac under the shared GPU lock, with the herd and the flock in view, taken while other builders
work and saying so: the tick time of the wildlife's rules and of the kernels they call, the poses evaluated,
animation CPU time, palette bytes uploaded and skinned-draw GPU time, beside WP2's record for one deer and one
hawk. A missing measurement or a collapse fails the tripwire. No figure is a budget. BENCHMARKS WP10 measures
River Bend's frames on a quiet Mac.

The look is judged in the running scene against Red Dead Redemption 2: a deer herd grazing and drinking at a
river, startled by the player and bolting together, and hawks soaring over a valley.
[Rockstar's wildlife reference](https://www.rockstargames.com/reddeadredemption2/features/wildlife).
