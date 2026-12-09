# ANIMATION: bodies move with weight, from the motion the world committed

A character or animal changes pace, turns, climbs a slope and looks at what it is watching, and its body follows:
the gait matches the ground it actually covered, feet land where the ground is, the spine leans into the turn.
Near the camera that is a full pose every frame. Across the valley it is thousands of instances the GPU animates
alone.

## The request

The owner's request of 9 December 2026, as the lead gave it to the planner: "decide what Thrum, as a modern and
powerful game engine, should provide for game AI, and what stays as stand-alone code in the forest valley showcase."
The research is in [the game AI record](../../design/research/GAME-AI-2026-12-09.md), and
[track 10 of the module list](../ARCHITECTURE.md#track-10-game-ai) holds the boundary between engine and game.
**The owner approves this design before any builder starts.** Every work package is parked until then.

The owner's second request of 9 December 2026, as the lead gave it: dogfood the game AI plan across several kinds
of game "so the SDK base design is solid and expands cleanly, without planning every feature". Six agents each
wrote a whole game against this design, NAVIGATION, NPC and the game SDK. All six kept gait from achieved motion
and wrote no pose code. [What the six games changed](#what-the-six-games-changed) lists what this design took
from them and the report finding each change answers.

## Purpose and scope

**Consumers.** The game SDK, whose [skeletal animation entry](../GAME-SDK/DESIGN.md#skeletal-animation) makes a pose
presentation that no rule reads. FAUNA's deer and birds. Any game with a character on legs.

**What exists.** [FAUNA](../FAUNA/DESIGN.md) WP1 delivered the reusable path from cooked clip to draw: skeletons,
skins and clips as cooked products with a checked binding, in-place locomotion clips whose root leaves travel to the
world, sampling and a joint palette (`crates/thrum-asset/src/animation.rs`, `crates/thrum-cook/src/animation.rs`,
skinned draws in `crates/thrum-asset-gpu`), one pose shared by the main view, the mirror and shadows, reduced
sampling at distance, and truthful motion vectors under C07. Its clearing, `examples/clearing`, walks a fixture
animal with a pose driver and a leg solver written in the example. FAUNA WP2 advances the deer's walk by achieved
ground distance and holds a hoof through a shortened step, again in scene code.

So one animal on one authored route moves well, by code written for that animal. Nothing in the engine turns "this
body moved this far, this fast, turning this much, over this ground" into a pose for any skeleton.

**Commissioned.** The mechanisms below. New pose-evaluation code lives in a new crate, `thrum-animation`, which
reads cooked skeletons and clips from `thrum-asset` and has no GPU dependency. FAUNA WP1's cook, products and
skinned draw stay where they are and are extended there. From this module's first work package, further change to
that path is this module's.

**Not built**, each a limit on what a builder may add:

- **A pose never moves a body.** The world's transform comes from the committed tick. Animation reads the achieved
  motion and contacts that [C03](../../design/CONTRACTS.md#c03-authority-and-interaction-ordering--w1-and-p3p4p6)
  says physics returns, and adapts to them. Foot locking may bend a leg. It may not shift the root.
- **No rule reads a bone**, as the SDK's entry says. A moment a rule depends on is a timer the rule owns.
- **No motion matching and no learned controller yet.** Both need dense captured motion for each skeleton, hundreds
  of clips for one biped in Epic's own sample. Thrum's animals have a handful of authored and Tripo preset clips.
  Mechanism 6 keeps the place for them.
- **No cloth, faces, ragdolls or full-body solver.** None is asked for. Locomotion needs only the two-bone case.
- **No animation graph editor or state-machine asset.** A game picks what plays in Rust, through the SDK.

## What a consumer must be able to do

1. Give an animal a set of gaits and have it walk, trot and stop at any speed in between with feet that do not
   slide.
2. Turn it, on the spot and at speed, and see the body lead the turn.
3. Walk it over slopes, steps and banks and see feet meet the ground and the body pitch with it.
4. Tell it what to look at and see the head and neck follow within their limits.
5. Fill a valley with animated animals and keep the frame rate.
6. Do none of this by writing a pose driver for the animal.
7. Have it drink, sit, work or lie down when the game says so, and return to its gait, without a frame function
   that picks clips.

## Mechanisms

### 1. Presentation driven by committed motion

Each tick the world publishes, for an animated entity, what the animation needs: the displacement it achieved, its
velocity and turn rate, its support, and the activity and stance the game chose. The activity and the stance are
world state: components a rule writes, the same on every screen, which a rule and a test can read back. What a
screen does with them is presentation. The support is one of three: on the ground, in the air, or **held**,
which a rule says of a body that neither stands nor flies, such as a bird on a perch that is a placement or a
character on a ladder. Drawing samples
between two published ticks at the presentation fraction, as everything else does. So a pause holds the pose,
time-lapse does not speed up a stride, and a replay at a different frame rate shows the same pose at the same tick
and fraction. FAUNA WP2 proves those properties for the deer, and this module keeps them for every skeleton.

Whatever animation remembers from one moment to the next (a gait's phase, a transition's decaying difference, a
foot's lock, an eased correction, a smoothed look) advances with the published ticks and is sampled at the
fraction. None of it advances once for each drawn frame, because a pose that depended on how often it was drawn
would break the replay property above.

### 2. The locomotion set

A **locomotion set** is a cooked product that names one skeleton's gaits: an idle, each travelling gait from slow
to fast, and optionally a turn on the spot to each side, starts and stops. The cooker reads each loop and records
what the runtime needs, so nobody types it in:

- the **stride** of a travelling gait: ground covered in one cycle, from the feet's travel while planted;
- the turn angle of a turn on the spot: heading covered in one cycle, from the planted feet's sweep round the
  root, and the side it turns to;
- the **contacts**: for each named foot, the part of the cycle it is on the ground, found from the foot's height and
  speed and open to an authored override;
- the **phase** of each gait's cycle, and for each pair of travelling gaits the matching phase: for a phase of one,
  the phase of the other at which the most of the same feet are down.

Gaits do not share a footfall pattern. A walk lands four feet in turn and a trot lands diagonal pairs together, so
no one offset lines a walk up with a trot, and the cooker does not look for one.

It refuses a set whose clips do not share the skeleton's binding, a gait with a foot that never lands, a
travelling root, and a turn on the spot that covers no heading, under the same publication rule FAUNA WP1 uses.

At run time:

- **One gait at a time.** On every tick one gait of the set plays for an instance. Two gaits are never blended.
- **Pace within a gait.** A travelling gait's phase advances by the distance the body achieved divided by that
  gait's stride, and the stride and the gait's band of speeds are scaled by the instance's own scale, so a
  fawn that is a small hind takes a fawn's steps and breaks into a trot at a fawn's speed. The gait plays faster as the body moves faster, so at every speed a planted foot sweeps back in
  the clip exactly as far as the body went forward, and a blocked step consumes no stride. Each gait serves the
  band of speeds round its own. A set may name several loops with one footfall pattern, such as a slow and a fast
  walk, and each is a gait with its own band.
- **Changing gait.** The set changes gait at the edge of a band, with hysteresis. The new gait starts at the
  matching phase, and the change is inertialised.
- **Turn on the spot.** Near zero speed a heading change plays the turn to that side, and its phase advances by the
  heading the body achieved divided by the turn angle. A tick with no achieved distance and no achieved heading
  advances neither. A set with no turn on the spot holds its idle through the heading change.
- **Turning at speed.** Turn rate adds a bend through the joints the set names for it, the spine and neck, each by
  a share and within a limit, and a lean of the body scaled by speed. Both are applied below the root and before
  the leg solve of mechanism 3, so neither moves a planted foot.
- **Idle** plays by committed game time.
- **Out of step.** Each instance starts its gaits and its idle at a phase offset keyed by its entity, so a
  hundred townspeople who walked the same distance do not step in unison. The offset is the same on every
  screen and in every tier.
- **Transitions** are inertialised: on a change, the difference between the old and new pose is recorded and
  decayed over a short time on top of the new pose. Only one pose is evaluated, and feet are never averaged into a
  slide. This is the Gears of War technique, which Unreal also ships.
- **Planted feet.** Stride matching alone holds a foot on a straight run. In an arc, in a turn on the spot, under a
  lean and through a change of gait it is the lock and leg solve of mechanism 3 that hold it, and they run on
  every near pose from WP1.

**Flight.** A set may name flying gaits: a flap loop and a glide, used while the body is in the air. A body in
the air whose set names none, and a body that is held, plays its activity, or its idle when it has none, and
advances no gait. A wing has
no ground contact, so stride matching does not apply. Instead:

- **Wingbeat.** The flap's phase advances by committed game time, at a rate between the limits the set gives,
  faster the harder the bird is climbing or accelerating.
- **Flap or glide.** The bird flaps while it climbs or gains speed and glides while it holds or loses height
  without gaining speed, with hysteresis, and the change is inertialised like any other.
- **Bank and pitch.** The body rolls into a turn by the angle its speed and turn rate imply, up to the set's
  limit, and pitches with its climb angle. Both are applied below the root, as the lean of a walking turn is.

The cooker does not ask a flying gait for foot contacts. Taking off and landing are optional starts and stops,
and no work package here builds them.

**Why this and not another.** A hand-wired blend tree with cross-fades is the old shape and slides feet in every
transition. Blending two gaits at a shared phase is ruled out for the same reason: a walk and a trot have
different footfall patterns, so their blend steps twice or lifts a planted foot, and even between two gaits with
one pattern a changing blend weight slides the planted foot. Motion matching is the modern shape for bipeds with
capture data, which Thrum lacks. One gait at a time, advanced by achieved distance, changed at a matching phase
under inertialisation and held by locked feet, needs only the loops an artist or a generator already makes and
works for two legs, four and wings. It is what Unreal's distance matching and stride warping do.

### 3. Meeting the ground

After the locomotion pose, a procedural layer keeps planted feet where they landed and fits the pose to the ground.
It has two parts, built in this order.

**Planted feet, on any ground.** WP1 builds this part, on the clearing's flat floor.

- **Lock.** While a foot is in its contact part of the cycle it holds the world position and heading it landed
  with, whatever the body does above it. It releases at the end of contact or when the leg would overreach. The
  root is never moved.
- **Legs.** Solve each leg analytically as a two-bone chain to its foot's target. A hind leg with a third segment
  keeps its authored hock angle and solves the other two. On flat ground the target is the locked position at the
  height the clip gives.

**The ground under them.** WP2 builds this part.

- **Probe.** For each named foot, ask the published ground (terrain height and fixed collision) for the height and
  normal under where the clip puts the foot, and move the foot's target to it.
- **Feet.** Turn the foot or hoof to the ground's normal within a limit.
- **Body.** Lower the hips so the lowest target is in reach, and pitch and roll a quadruped's body to the plane
  through the ground under its fore, hind, left and right feet.
- **Look.** A look target turns a chain of neck and head joints, each by a share and within its limit, with a
  smoothed approach.

Every correction is eased, so a step edge does not snap a leg. This is the layer FAUNA's clearing and bank scene
wrote for one animal, made a property of any skeleton that names its feet.

### 4. Cost that follows the view

How much animation an instance gets is decided for each view, not in the simulation:

| Tier | What it costs |
|---|---|
| **Near** | Locomotion, planted feet, ground layer and look, every frame |
| **Mid** | Locomotion at a reduced rate with interpolation, no planted feet or ground layer |
| **Far** | No pose is evaluated and no palette uploaded for the instance: its gait and phase index a **pose texture** baked at cook, and the vertex stage skins from it |

A pose texture holds a rig's clips, the gaits of each of its locomotion sets and the clips of its activities,
as joint matrices, one row for each sampled moment. A far instance plays the
same one gait at the same phase as it would near, which mechanism 2 makes possible because no pose is ever a blend
of two gaits. Its phase still advances by achieved distance or heading, which is one division for each instance.
So a tier changes at matching gait and phase at any speed and does not pop, and the inspection is the judge of
that. A far instance drops what the texture cannot hold: the bend and lean of a turn, planted feet, the ground
layer, the look, and the inertialisation of a gait change. A far bird plays its flap or glide rows by committed
game time, and its bank and pitch, which are rigid, go into the transform it is drawn with and never into the
committed one. One pose serves every view of an instance, so an instance takes the richest tier any view asks of
it, and one seen only in a mirror or a shadow takes the cheapest tier that view needs.

**Where far instances are drawn.** In `crates/thrum-asset-gpu`, beside the skinned draw this module took over
from FAUNA WP1 (`src/skin/`), as instances of the cooked skinned mesh:

- Each far instance has a small record of this module's own in that crate: its transform, gait and phase. The
  vertex stage reads the record and the pose texture and skins the mesh's own joint indices and weights.
- The instances a view can see are chosen on the GPU for that view, and the draw is indirect where the capability
  record has what that needs and direct elsewhere, as the cooked meshlet and foliage draws in the same crate
  already select theirs.
- CULLING's instance path in `crates/thrum-render` is not used and not changed. Its vertices carry no joints, its
  `InstanceRecord` and history record hold no gait or phase, and its upload refuses a skinned instance. No file of
  `crates/thrum-render`'s synthetic path changes for a far instance.

**Motion vectors under C07.** For each view, the path keeps every far instance's record from the sample that view
last submitted, and the vertex stage skins the history position from that kept record. That sample is not always
the frame before: a view skipped for a frame keeps its older one. An instance with no kept record in a view, as
when the view first sees it or its tier changed, is drawn there with no correspondence, never with a made-up
vector.

This is how the City Sample's crowds and ABZÛ's fish are drawn, and it is what makes a herd on the far bank and a
crowd of two thousand affordable.

### 5. Skinning chosen for the device

FAUNA WP1 skins in the vertex stage for each draw, which is the portable recipe. An instance drawn in the main view,
the mirror and several shadow cascades is skinned once per draw. The alternative is to skin once into a buffer with
a compute pass and draw that buffer in every view. Under
[the hardware-native decision](../../design/decisions/HARDWARE-NATIVE-ENGINE.md) the second is a registry-selected
path, promoted on a device only by a measured win, with vertex skinning as the fallback the same tests exercise.

The rule for promotion is the one [CULLING](../CULLING/DESIGN.md) used for its default mode: paired rows for both
paths, taken in two separate runs with the load recorded, on a scene with several views of each animal and on the
herd.

- **The several-view scene is the clearing's views take**, which WP4 adds: several near and mid animals, each
  drawn at once in the main view, in the pool's mirror view and in a shadow cascade of each. FAUNA WP1's mirror
  shot is not that scene and stays as it is: it draws one animal in the mirror alone with shadows off, as that
  module's witness of a reflection-only animal.
- **What a row holds.** The draws of each animal in each view, the GPU time of the skinning pass and of the
  skinned draws over every view, the frame's GPU and CPU time beside them, and the resolution of the timer that
  gave them. Chrome's WebGPU timestamps come in steps of 100 µs.
- **A win** is a lower sum of skinning and skinned-draw GPU time on the views take, in both runs, by more than the
  timer's resolution. Skinning once becomes a device's default only on a win.
- **The herd**, whose far instances gain nothing from skinning once, is recorded beside it as a tripwire, and a
  collapse of frame time on either take keeps vertex skinning.

A device whose capability record lacks what the compute pass needs, or that has no measurement, keeps vertex
skinning. Far instances are skinned from the pose texture in the vertex stage on either path.

### 6. The place kept for motion matching and learned controllers

Both take the same inputs as mechanism 2 (achieved motion and a wanted future path) and return a pose, so either
could replace the locomotion set for one skeleton without changing the ground layer, the tiers or the SDK's words.
Neither is built until a game brings the motion data, which is a spending decision for the owner
([decision 58](../ARCHITECTURE.md#owner-decisions)). WP6 has items so the place is exact, and stays parked.

When it is built, motion matching works like this. The cooker turns one skeleton's captured clips into a
**motion database**: one feature row for each sampled moment, holding the feet's positions and velocities, the
hips' velocity, and the path the root takes over the next second. Captured clips travel, so the cooker reads each
clip's root travel into those features and stores the pose in place, and the rule that a pose never moves a body
holds. Each published tick the runtime builds the same features from the pose it is showing and from the
achieved motion and the wanted path, and takes the row with the lowest cost. It stays on the clip it is playing
while that clip's next moment is close to the best, and a jump to another clip is inertialised. The ground layer,
the look, the tiers and the SDK's words apply to the result unchanged. A far instance of such a skeleton plays a
loop from a pose texture, so the skeleton still names an idle and a travelling loop.

### 7. Marks

A clip may carry named **clip marks**, such as a footfall, called marks below. The SDK's entry lets a frame
function read the marks a playing clip passed. Each mark is reported once for the committed moment it belongs to,
never once per drawn frame, as C03 requires of audio events. WP7 builds it, after GAME-SDK WP35 has built the
SDK's words, because the frame function that reads a mark is the SDK's.

- **Where marks come from.** A clip's source may author a mark: a name, a time in the clip and optionally a
  joint. For each gait of a locomotion set the cooker also derives a footfall mark for each named foot, at the
  start of that foot's contact, so a walking animal has footfalls nobody typed in. The cooker refuses, by name, a
  mark outside its clip's length, a mark on a joint the skeleton lacks, and an authored mark that takes a derived
  footfall's name.
- **When a mark is passed.** A mark needs no pose. It is found from where the clip stood before and after each
  published tick: the phase for a gait, which advances by achieved distance or, in a turn on the spot, achieved
  heading, and committed game time for a clip played by time. Its **moment** is the game time inside that tick at
  which the clip reached it. So a blocked step and a pause pass no mark, a loop passes its mark once each cycle,
  and a tick that covers several cycles passes each in order.
- **Across a change of gait.** One gait plays at a time, so a mark is the playing gait's own. The new gait starts
  at its matching phase, which can fall inside a foot's contact. A foot the new gait has down and the old one had
  in the air passes its footfall at the moment of the change. A foot down in both passes none, because it has
  not landed again.
- **When it is reported.** Whether a mark was passed, and its moment, are decided from published ticks alone. A
  frame function reads a mark on the first drawn frame that presents the mark's moment or a later one, and never
  again: a reader's place moves on when it reads, so a second frame drawn inside the same tick reads none of them
  twice. Delivery follows the SDK's frame events as they stand: a dropped picture, a missed count when the buffer
  overflows, and a tick published again after a correction, which reports no mark already reported for that
  entity, name and cycle.
- **What a report holds.** The entity, the mark's name, its moment and a place. The place is where the shown pose
  puts the mark's joint at that moment, after the ground layer. An instance with no pose, or a mark with no
  joint, gives the entity's place.
- **Cost.** Marks are found only for an instance a frame function asks about, in any tier. Nothing is found for
  the rest of a herd.

### 8. Activities, stances and the pose stack

A town is mostly people standing at things, and a deer spends more of its day drinking and grazing than
walking. Mechanism 1 publishes an activity, and this is how it reaches a pose. The six games each guessed a
different answer, most of them a frame function that visits every entity every frame to find the dozen that
are doing something. WP8 builds this mechanism, with the activity, stance and held support of mechanism 1 and
the scaled stride and phase offset of mechanism 2.

- **An activity is mapped to a clip on the rig**, as content: this activity plays this clip, as a loop or once,
  and a clip played once may name the clip that follows it, as lying down is followed by lying. A clip played
  once with none to follow gives way to the idle when it ends. No frame function picks it, so nothing is
  scanned each frame and a far instance plays the same clip from its pose texture.
- **A whole-body activity takes the place of the gait** while the body stands: drink, sit, hammer, sleep. Its
  clip plays by committed game time from the tick it took the gait's place, so a body given an activity while
  it travels plays its gait until it stands and then starts the clip from its beginning. The change to it,
  from one activity to another and back is inertialised. A body that starts to travel or turn returns to its
  gait on that tick. Getting up is an activity like any other: a rule writes it and holds the body still for
  as long as its own timer says.
- **Feet through an activity.** The cooker finds an activity clip's contacts as it finds a gait's. A foot the
  clip has in contact is locked and meets the ground as mechanism 3 says, so a drinking animal's hooves stay
  where it stopped and a body lying on a slope lies on the slope. The look applies over the activity's pose.
- **A stance chooses the locomotion set.** A rig has a default set and may name further sets under stances,
  with different gaits over the same speeds: upright, crouched, stalking, alert. The stance says which is in
  use, and a stance the rig does not name plays the default set. A change of stance is a change of gait, at
  the matching phase and inertialised, so the rule that one gait plays at a time holds. The cooker therefore
  records the matching phase for each pair of travelling gaits across a rig's sets, not only within one. A
  body moving faster than the fastest band of its stance's set plays that set's fastest gait.
- **What the cooker refuses of a rig**, each by name: a stance or an activity named twice, a set or an
  activity clip that does not share the skeleton's binding, an activity clip with a travelling root, a
  following clip the rig does not hold, and a clip named to follow a loop.
- **The pose stack.** A pose is made in this order, and a later feature is a layer at a named place in it:

  | Order | Layer | State |
  |---|---|---|
  | 1 | The gait of the stance's locomotion set, or a whole-body activity | Mechanism 2, and this one |
  | 2 | **An action over the gait**: a clip masked to some joints, such as a swing, a throw or a wave while walking | The place is kept. No work package builds it |
  | 3 | The bend and lean of a turn | Mechanism 2 |
  | 4 | Planted feet and the ground | Mechanism 3 |
  | 5 | The look | Mechanism 3 |

  An action is above the gait and below the feet, so a swing never moves a planted foot, and the locomotion set
  owns the legs whatever plays above it.

Where a seated pose must meet its seat, the body is brought there by steering before the activity begins:
[NPC](../NPC/DESIGN.md#2-steering)'s arrive takes a facing. A pose never moves a body.

## What the six games changed

The reports are in the main checkout under `tmp/sdk-dogfood-ai/<game>/REPORT.md`. A finding is written as the
game and the number of the friction in its report's section 3: W wildlife, S stealth, C colony, R racer,
H horde, T town.

| Change | Where | The findings it answers |
|---|---|---|
| The activity and the stance are world state a rule writes, and the rig maps an activity to a clip | [1](#1-presentation-driven-by-committed-motion), [8](#8-activities-stances-and-the-pose-stack) | S7, T3.5, H5, R9 |
| A whole-body activity takes the place of the gait while the body stands | [8](#8-activities-stances-and-the-pose-stack) | T3.5, R9, W's drinking and feeding |
| A stance chooses among a rig's locomotion sets | [8](#8-activities-stances-and-the-pose-stack) | W8, S7 |
| Support is ground, air or held, and a body with no gait for its support plays its activity or idle | [1](#1-presentation-driven-by-committed-motion), [2](#2-the-locomotion-set) | W8's perched rook, H5's and S7's climber |
| A stride scales with the instance, and instances are out of step by a keyed offset | [2](#2-the-locomotion-set) | W8, T3.5 |
| The pose stack is written down, with the place of an action over the gait | [8](#8-activities-stances-and-the-pose-stack) | S7, H5, T3.5. The horde report asked for this before it would lock the shape |
| The SDK's entry no longer shows a clip played with a speed and a blend by hand | [the SDK's entry](../GAME-SDK/DESIGN.md#skeletal-animation) | W8 |

**Named expansion points.** Each is a later feature a game asked for, with the place it plugs in. None is
planned, and none changes a mechanism above.

| Later feature | Where it plugs in | Asked by |
|---|---|---|
| An action over the gait: a swing, a throw, a wave, a carried umbrella | Layer 2 of the pose stack, with a joint mask on the rig. A far instance drops it | S7, H5, T3.5 |
| A climbing gait | A gait of the held support whose phase advances by achieved height | S7, H5 |
| Take-off and landing | The optional starts and stops mechanism 2 names for a flying set, built with WP5 | W |
| A rule that reads a footfall | Mechanism 7 finds a mark from published ticks alone, so the same finding can be given to a rule as an event. Until then a rule keeps its own stride counter | S8 |
| Motion matching's wanted path | The entity's intent and the corners of its route, published with mechanism 1's inputs | W, S, T, H |
| An aim offset | More joints in the look chain of mechanism 3 | H |
| A stride-matched walk for a 2D sprite | The same phase by achieved distance, choosing a frame of a sprite clip, in RENDER-2D's look | C |
| Ragdolls | Not planned. A body that outlives its entity on one screen is a new idea for the SDK | H |

## Range

- **Skeletons.** Two-legged, four-legged and winged, from FAUNA WP1's twelve-joint fixture to a selected animal.
  The four-legged fixture carries WP1 and WP2, WP8 adds a two-legged fixture and WP5 a winged one.
- **Speed.** From standing to the fastest gait in the set, and turning from on the spot to the turn rate the game's
  movement allows.
- **Ground.** Slopes up to the nav agent's limit and steps up to its step height. Until NAVIGATION names a nav
  agent these are the slope limit and step height of SIM-3D's kinematic move, which are the same numbers.
- **Flight.** Climbing, level, descending and circling, between the slowest and fastest airspeed the game's
  movement gives the bird.
- **Population.** V1's representative scene has 1,000 to 2,000 movers. The crowd work package shows 2,000 animated
  instances and records what each tier costs. No number here is a budget.
- **Motion matching.** One two-legged skeleton with dense captured motion, when a game brings it.
- **Targets.** Native Mac and hardware Chrome for every visible result.

## Hardware

Pose evaluation for near and mid instances runs on all performance cores. Far instances cost the CPU no pose and
no palette, and cost the GPU a texture fetch for each joint influence. Skinning once per frame for every view is selected where it wins.
Nothing here is read by a rule, so none of it is bound by the rules profile.

## Interfaces

**Provided.**

| Interface | To | What it is |
|---|---|---|
| **The locomotion set** | `GAME-SDK`, `FAUNA`, `FOREST-ASSETS` | The product of mechanism 2 and what the cooker derives and refuses |
| **Motion-driven pose** | `GAME-SDK`, `FAUNA` | Mechanisms 1 to 3: the inputs published each tick and the pose they produce |
| **Activities and stances** | `GAME-SDK`, `FAUNA`, from WP8 | Mechanism 8: an activity's clip on the rig, a stance's locomotion set, and the order of the pose stack |
| **View tiers and pose textures** | `SCENE-VIEWS`, the scene renderer | Mechanism 4 |
| **Clip marks** | `GAME-SDK`, `AUDIO` through it | Mechanism 7 |

**Used.** FAUNA WP1's cooked skeleton, skin and clip, its binding check and its skinned draw. CONTENT-LOOP's
publication rule. SIM-3D's ground through the published level. SCENE-VIEWS's mirror and shadow views. The
draw-path selection `crates/thrum-asset-gpu` already has for its cooked draws. C03, C05 and C07 as they stand. No
contract's text changes, and nothing of CULLING's is used or changed.

**For `GAME-SDK`'s planner.** [The SDK's entry](../GAME-SDK/DESIGN.md#skeletal-animation) was rewritten from
the six games: a rig on a `Model` is given its locomotion sets and its activities, a rule writes `Activity`,
`Stance` and `LookAt`, and a game gives no speed, clip or blend by hand. A frame function still reads marks.
GAME-SDK WP35 builds the rig and its locomotion set, and WP36 the activities and stances.

**For `FOREST-ASSETS`.** A selected animal needs at least an idle and two travelling gaits as in-place loops on one
skeleton, and its feet named. A turn on the spot to each side is welcome and not required. Asking for them is a change to that module's delivery, planned with FAUNA WP3.

**Tests.** The count of tests that need a GPU can only fall, by [the settings](../../../ORCHESTRATE.md#test-tiers).
So this module's new proofs are CPU tests, what a device alone can show is judged in the running scene on both
targets, and a device assertion that is still needed goes into a device case FAUNA WP1 left, without adding one.

## Risks

- **Too few clips to look alive.** Two gaits and an idle, however well changed between, still repeat. The keyed phase offset
  of mechanism 2, small speed differences and the look layer help. The inspection judges against wildlife in a shipped game, and a
  failure here is an asset request, not an engine fault.
- **One gait stretched over a wide band of speeds.** A walk played much faster than it was made looks hurried
  before the trot takes over. The bands are tuned by eye in the pace take, and a set can name a second loop of the
  same pattern to narrow them.
- **Contacts found wrong at cook.** A foot the cooker thinks is planted while it swings will lock in the air. The
  cooker's findings are shown in the clearing and can be overridden.
- **The ground layer fights the clip.** Easing that is too slow lags on steps and too fast pops. It is tuned by
  eye in the clearing on the named ground.
