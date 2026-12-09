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

## Mechanisms

### 1. Presentation driven by committed motion

Each tick the world publishes, for an animated entity, what the animation needs: the displacement it achieved, its
velocity and turn rate, whether it is supported and by what, and an activity the game chose. Drawing samples
between two published ticks at the presentation fraction, as everything else does. So a pause holds the pose,
time-lapse does not speed up a stride, and a replay at a different frame rate shows the same pose at the same tick
and fraction. FAUNA WP2 proves those properties for the deer, and this module keeps them for every skeleton.

Whatever animation remembers from one moment to the next (a gait's phase, a transition's decaying difference, a
foot's lock, an eased correction, a smoothed look) advances with the published ticks and is sampled at the
fraction. None of it advances once for each drawn frame, because a pose that depended on how often it was drawn
would break the replay property above.

### 2. The locomotion set

A **locomotion set** is a cooked product that names one skeleton's gaits: an idle, each travelling gait from slow
to fast, a turn on the spot, and optional starts and stops. The cooker reads each loop and records what the runtime
needs, so nobody types it in:

- the **stride**: ground covered in one cycle, from the feet's travel while planted;
- the **contacts**: for each named foot, the part of the cycle it is on the ground, found from the foot's height and
  speed and open to an authored override;
- a **phase** for the cycle that lines the gaits up, so the same foot is down at the same phase in each.

It refuses a set whose clips do not share the skeleton's binding, a gait with a foot that never lands, and a
travelling root, under the same publication rule FAUNA WP1 uses.

At run time:

- **Pace.** The two gaits either side of the current speed are blended at the same phase, so their feet agree, and
  the blend's stride is the weighted stride. Changing gait has hysteresis.
- **Stride matching.** Phase advances by the distance the body achieved divided by the blended stride. A foot on
  the ground therefore stays put at any steady speed, and a blocked step consumes no stride.
- **Turning.** Turn rate adds a bend through the spine and neck and a lean, scaled by speed. Near zero speed a
  heading change plays the turn on the spot.
- **Transitions** are inertialised: on a change, the difference between the old and new pose is recorded and
  decayed over a short time on top of the new pose. Only one pose is evaluated, and feet are never averaged into a
  slide. This is the Gears of War technique, which Unreal also ships.

**Flight.** A set may name flying gaits: a flap loop and a glide, used while the body is unsupported. A wing has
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
transition. Motion matching is the modern shape for bipeds with capture data, which Thrum lacks. Phase-aligned
blending advanced by achieved distance needs only the loops an artist or a generator already makes, works for two
legs, four and wings, and is exact about foot contact by construction.

### 3. Meeting the ground

After the locomotion pose, a procedural layer adapts it to the ground under each foot:

- **Probe.** For each named foot, ask the published ground (terrain height and fixed collision) for the height and
  normal under where the clip puts the foot.
- **Legs.** Solve each leg analytically as a two-bone chain to its target and turn the foot or hoof to the ground's
  normal within a limit. A hind leg with a third segment keeps its authored hock angle and solves the other two.
- **Body.** Lower the hips so the lowest target is in reach, and pitch and roll a quadruped's body to the line
  between fore and hind ground.
- **Lock.** While a foot is in its contact part of the cycle it holds its world position. It releases at the end of
  contact or when the leg would overreach. The root is never moved.
- **Look.** A look target turns a chain of neck and head joints, each by a share and within its limit, with a
  smoothed approach.

Every correction is eased, so a step edge does not snap a leg. This is the layer FAUNA's clearing and bank scene
wrote for one animal, made a property of any skeleton that names its feet.

### 4. Cost that follows the view

How much animation an instance gets is decided for each view, not in the simulation:

| Tier | What it costs |
|---|---|
| **Near** | Locomotion, ground layer and look, every frame |
| **Mid** | Locomotion at a reduced rate with interpolation, no ground layer |
| **Far** | No pose is evaluated and no palette uploaded for the instance: its clip and phase index a **pose texture** baked at cook, and the vertex stage skins from it |

A pose texture holds a clip's joint matrices, one row for each sampled moment. A far instance carries a clip and a
phase, for this frame and the last so its motion vectors stay truthful under C07, in the instance record every
moving instance already has. Thousands of them draw as instances through CULLING's GPU-driven path. Its phase
still advances by achieved distance, which is one division for each instance. A far instance plays the dominant
gait of its blend. Tiers change at matching clip and phase, so the change does not pop, and the inspection is the
judge of that. One pose serves every view of an instance, so an instance takes the richest tier any view asks of
it, and one seen only in a mirror or a shadow takes the cheapest tier that view needs.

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
herd. Skinning once becomes a device's default only if it wins on the several-view scene in both runs. The herd,
whose far instances gain nothing from it, is recorded beside it as a tripwire, and a collapse there keeps vertex
skinning. A device whose capability record lacks what the compute pass needs, or that has no measurement, keeps
vertex skinning. Far instances are skinned
from the pose texture in the vertex stage on either path.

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

A clip may carry named **marks**, such as a footfall. The SDK's entry lets a frame function read the marks a
playing clip passed. Each mark is reported once for the committed moment it belongs to, never once per drawn
frame, as C03 requires of audio events. WP7 builds it, after GAME-SDK WP35 has chosen the SDK's words, because the
frame function that reads a mark is the SDK's.

- **Where marks come from.** A clip's source may author a mark: a name, a time in the clip and optionally a
  joint. For each gait of a locomotion set the cooker also derives a footfall mark for each named foot, at the
  start of that foot's contact, so a walking animal has footfalls nobody typed in. The cooker refuses, by name, a
  mark outside its clip's length, a mark on a joint the skeleton lacks, and an authored mark that takes a derived
  footfall's name.
- **When a mark is passed.** A mark needs no pose. It is found from where the clip stood before and after each
  published tick: the phase for a gait, which advances by achieved distance, and committed game time for a clip
  played by time. Its **moment** is the game time inside that tick at which the clip reached it. So a blocked
  step and a pause pass no mark, a loop passes its mark once each cycle, and a tick that covers several cycles
  passes each in order.
- **Blended gaits.** Gaits are blended at one phase and the same foot is down at the same phase in each, so a
  derived footfall is one mark of the blend. An authored mark is taken from the gait with the larger weight.
- **When it is reported.** A frame function reads a mark on the first drawn frame that presents the mark's
  moment or a later one, and never again. Delivery follows the SDK's frame events as they stand: a dropped
  picture, a missed count when the buffer overflows, and a tick published again after a correction, which reports
  no mark already reported for that entity, name and cycle.
- **What a report holds.** The entity, the mark's name, its moment and a place. The place is where the shown pose
  puts the mark's joint at that moment, after the ground layer. An instance with no pose, or a mark with no
  joint, gives the entity's place.
- **Cost.** Marks are found only for an instance a frame function asks about, in any tier. Nothing is found for
  the rest of a herd.

## Range

- **Skeletons.** Two-legged, four-legged and winged, from FAUNA WP1's twelve-joint fixture to a selected animal.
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
| **View tiers and pose textures** | `CULLING`, `SCENE-VIEWS`, the scene renderer | Mechanism 4 |
| **Marks** | `GAME-SDK`, `AUDIO` through it | Mechanism 7 |

**Used.** FAUNA WP1's cooked skeleton, skin and clip, its binding check and its skinned draw. CONTENT-LOOP's
publication rule. SIM-3D's ground through the published level. CULLING's indirect draws. C03, C05 and C07 as they
stand. No contract's text changes.

**For `GAME-SDK`'s planner.** The SDK's entry stands as written: a rig on a `Model`, `Shown<Model>` playing clips.
A locomotion set is one more thing a rig can be given, after which a game gives no speed, clip or blend by hand.
The SDK's names for it are chosen in the work package [track 10](../ARCHITECTURE.md#track-10-game-ai) names.

**For `FOREST-ASSETS`.** A selected animal needs at least an idle and two travelling gaits as in-place loops on one
skeleton, and its feet named. Asking for them is a change to that module's delivery, planned with FAUNA WP3.

**Tests.** The count of tests that need a GPU can only fall, by [the settings](../../../ORCHESTRATE.md#test-tiers).
So this module's new proofs are CPU tests, what a device alone can show is judged in the running scene on both
targets, and a device assertion that is still needed goes into a device case FAUNA WP1 left, without adding one.

## Risks

- **Too few clips to look alive.** Two gaits and an idle, blended well, still repeat. Variation by phase offset,
  small speed differences and the look layer help. The inspection judges against wildlife in a shipped game, and a
  failure here is an asset request, not an engine fault.
- **Contacts found wrong at cook.** A foot the cooker thinks is planted while it swings will lock in the air. The
  cooker's findings are shown in the clearing and can be overridden.
- **The ground layer fights the clip.** Easing that is too slow lags on steps and too fast pops. It is tuned by
  eye in the clearing on the named ground.
