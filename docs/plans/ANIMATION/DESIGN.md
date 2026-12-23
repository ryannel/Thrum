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

The owner's request of 10 December 2026, as the lead gave it: "the game-AI plan must become a modern, intuitive
and expressive SDK for 2026". Of the four gaps the lead named, the third is this module's: "Animation is a
generation behind: locomotion blends a clip set and motion matching is parked until a game brings capture data.
Decide what expressive character motion should be in the base (motion matching, procedural layers,
inertialisation, look and reach) and how it gets data without spending". The answer is
[the base](#what-expressive-motion-is-in-the-base), [motion matching](#6-motion-matching-for-a-body-with-dense-motion)
unparked on [a motion library that costs nothing](#10-the-motion-library-and-what-it-may-hold), and
[gestures and reach](#9-gestures-and-reach).
[What the owner's four gaps changed](#what-the-owners-four-gaps-changed) records each change.

The second dogfood round of 10 December 2026: six agents again each wrote a whole game against the four
designs. All six kept the pose as world state a rule can read, and none wrote pose code. Two asked who writes
the look and the gesture when a routine and a rule both want them, which is settled in NPC and stated here.
[What the second round changed](#what-the-second-round-changed) lists it and what was left.

The third dogfood round of 10 December 2026: six agents once more, with no sight of the earlier rounds. None
wrote pose code, and all six kept the rig, the activity and the overlay's glance. What they asked of this
module is two sentences about who writes what a body shows, and a list of later features, each with its place.
[What the third round changed](#what-the-third-round-changed) lists both. The owner's words for the fold, as
the lead gave them: "fold this round in, then approve the game AI base and unpark its work."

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
- **No learned controller.** Learned motion matching and generative controllers need training infrastructure no
  proof of concept has. Motion matching itself is built, in mechanism 6, for a body that has dense motion.
- **No motion matching for animals.** No capture of a four-legged animal is free under the project's bounds
  ([mechanism 10](#10-the-motion-library-and-what-it-may-hold)), and a deer has a handful of authored and Tripo
  preset clips. Animals and birds keep the locomotion set, which was designed for exactly that much data.
- **No full-body solver.** Locomotion and reach need only the two-bone case and a short chain. Faces and
  ragdolls were excluded here until 20 December 2026, when the owner brought them into scope
  ([decisions 10 and 11](../VISION.md#decisions)): they are mechanisms [11](#11-the-ragdoll-rig-and-the-fall-wp12-and-wp16)
  and [12](#12-faces-wp14-and-wp15). Cloth is [`DEFORMABLES`'](../DEFORMABLES/DESIGN.md), pinned to the bones
  this module evaluates.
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
8. Give a two-legged character a library of captured motion and see it start, stop, turn and change pace as one
   continuous performance, with no clip named by the game and no money spent on data.
9. Have it wave, swing or throw while it walks, and put a hand on the handle it opens or a muzzle to the water
   it drinks.

## What expressive motion is in the base

Stated once, so a reader need not assemble it from the mechanisms. A body's pose is made by one stack, and
every body gets all of it that its data allows:

| Part | What it gives | For which bodies | Mechanism |
|---|---|---|---|
| **A motion source** | The whole-body pose from how the body moved and where it means to go. One of two: a locomotion set, from a few loops, or a motion database searched by motion matching, from dense motion | A locomotion set serves any skeleton with an idle and a gait: animals, birds, stylised characters. Motion matching serves a body with dense motion, which in the base is two-legged characters on the free library | 2, 6 |
| **Inertialised change** | Every change (of gait, clip, stance, activity, gesture or tier) decays the difference from the old pose over the new one. One pose is evaluated and no two are cross-faded | All | 2 |
| **Procedural layers** | Bend and lean in a turn, planted feet, feet and body fitted to the ground, a look that follows a target, a hand or muzzle that reaches one | All. A far instance drops them | 2, 3, 9 |
| **Activities and gestures** | What the character is doing, shown on the whole body or over the gait | All | 8, 9 |
| **Cost that follows the view** | Full pose near, reduced rate in the middle distance, GPU-only far | All | 4, 5 |

So the generation gap the lead named is closed in the base for the bodies that data exists for, and the
locomotion set stays, because it is the right answer for a deer with six clips and not a stand-in for motion
matching. Learned controllers are a named expansion. Faces and ragdolls are mechanisms 11 and 12 from
20 December 2026, and cloth is `DEFORMABLES`'.

## Mechanisms

### 1. Presentation driven by committed motion

Each tick the world publishes, for an animated entity, what the animation needs: the displacement it achieved, its
velocity and turn rate, its support, its wanted motion, and the activity and stance the game chose. The
**wanted motion** is where the body is being told to go: a wanted velocity, a wanted facing and, where whoever
steers it knows one, the **stop ahead**, the point it means to halt at. From it this module builds the
**wanted path** that motion matching needs, to pick a stop before the body stops
([who writes it and how the path is built](#the-wanted-motion-and-the-wanted-path)). A locomotion set ignores
both. The activity and the stance are
world state: components a rule writes, the same on every screen, which a rule and a test can read back. The
wanted motion is world state too, with the writers named below. What a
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

#### What a body shows has one writer

The activity, the stance, the look, the gesture, the reach target and the held support are each one component on
the entity, and each has one writer on any tick:

- **A character with no routine**: a rule of the game's writes them, as before.
- **A character on a routine**: [NPC](../NPC/DESIGN.md#11-routines)'s act pass sets each from the step that
  wants it and puts back what stood before when that step ends, whichever way it ends. A step's exit activity,
  such as getting up, is written the same way. The host copies them to these components.
- **A character with an overlay**: for the look, the gesture and the reach, the overlay's step is on top, then
  the main routine's step, then what a rule wrote, and when the one on top ends the one under it shows again.
- **A rule beside a step**: what a rule writes while a step holds the same component is kept under the step's
  and shows when the step ends. That holds for the activity, the stance and the support as it does for the
  look, the gesture and the reach, and what a rule reads back is always what the body shows.
- **A held body**: a character another holds ([NPC](../NPC/DESIGN.md#2-steering)) shows what its holder's step
  or rule sets for it, with the held support while it is carried.

This module reads the components and nothing else. It does not know which of the three wrote a value, every
change it sees is inertialised as any other, and a rule or a test that reads a component reads what the body is
showing. A sense that follows the look reads the same component, never the smoothed pose.

#### The wanted motion and the wanted path

No module hands animation a path. Each tick the world publishes an entity's wanted motion, and
`thrum-animation` builds the wanted path from it and from the achieved motion, so the path has one builder
whatever steers the body.

**Who writes the wanted motion.** It is one component on the entity with one writer for each entity:

| Character | Writer | From what |
|---|---|---|
| **Steered by the engine** | The host, in the tick's written order after [NPC](../NPC/DESIGN.md#what-the-host-connects)'s avoidance | The wanted velocity and facing are NPC's intent, copied. The stop ahead is the place of the character's arrive, or the corner its [route](../NAVIGATION/DESIGN.md#11-routes) gave when the route says that corner is the last one. A character walking to a corner that is not the last has no stop ahead |
| **A player's own** | The game's control function, in one line | The velocity and facing this tick's input asks for, before the game's own acceleration. The control function is not run for the future: the input of the next second does not exist yet, so the path is predicted from this tick's input and the achieved velocity, below |
| **Any other** | The rule that moves it | The velocity and facing the rule is moving it towards, and the stop ahead where the rule knows one |

A body with no wanted motion is given the velocity and turn rate it achieved as its wanted motion. Its path
is then its present motion carried on, so a stop is matched only as the body slows. That is the fallback for
a body nothing steers, and the SDK refuses a motion-matched character that would run on it
([for `GAME-SDK`'s planner](#interfaces)).

**How the path is built.** The wanted path is the body's predicted place and facing at a few moments over
the next second, relative to where it stands. It is the prediction motion matching has used since Clavet's
2016 talk, and the one Unreal's Game Animation Sample makes:

- **Velocity.** The predicted velocity leaves the achieved velocity and approaches the wanted one as a
  critically damped spring, with a half-life that is content of the motion database and has the cooker's
  default. The predicted places are its integral.
- **Facing.** The predicted facing approaches the wanted facing by the same spring, with its own half-life.
- **The stop ahead.** Where the predicted places would pass the stop ahead, the path ends there: the places
  after it are the stop and their velocity is nothing. So a character a second from the end of its route has
  a path that ends, and the search picks a slowing row while the body is still at full pace.
- **A turn.** A reversed stick, or an intent that swings at a corner, changes the wanted velocity on one
  tick while the achieved velocity still points the old way. The path bends on that tick, which is the
  sharp change that makes [the search](#6-motion-matching-for-a-body-with-dense-motion) run at once.

The path is built on the published tick from published values alone, so it replays as every other input of
this mechanism does. Nothing here reads a control function, a route or NPC's state: the crate takes the
wanted motion as plain values, and WP6.6 proves the path from them.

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
It also refuses a rig with no joints, and a foot whose leg [cannot be solved](#a-leg-that-cannot-be-solved).

At run time:

- **One gait at a time.** On every tick one gait of the set plays for an instance. Two gaits are never blended.
- **Pace within a gait.** A travelling gait's phase advances by the distance the body achieved divided by that
  gait's stride, and the stride and the gait's band of speeds are scaled by the instance's own scale, so a
  fawn that is a small hind takes a fawn's steps and breaks into a trot at a fawn's speed. The gait plays faster as the body moves faster, so at every speed a planted foot sweeps back in
  the clip exactly as far as the body went forward, and a blocked step consumes no stride. Each gait serves the
  band of speeds round its own. A set may name several loops with one footfall pattern, such as a slow and a fast
  walk, and each is a gait with its own band.
- **Changing gait.** The set changes gait at the edge of a band, with hysteresis. One travelling gait changes to
  another where in its cycle their legs come nearest, so within a cycle of the band's edge. The new gait starts at
  the matching phase, and the change is inertialised.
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
  decayed over a short time on top of the new pose. The speed a joint had decays sooner than its difference, so a
  fast limb is not flung past both poses, and a swinging leg's difference is gone by the time the new gait lands
  it. Only one pose is evaluated, and feet are never averaged into a slide. This is the Gears of War technique, which Unreal also ships.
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
one pattern a changing blend weight slides the planted foot. Motion matching is the modern shape where dense motion
exists, and mechanism 6 builds it for the bodies that have it. It needs minutes of continuous motion for a
skeleton, and a deer has six loops. One gait at a time, advanced by achieved distance, changed at a matching phase
under inertialisation and held by locked feet, needs only the loops an artist or a generator already makes and
works for two legs, four and wings. It is what Unreal's distance matching and stride warping do.

### 3. Meeting the ground

After the locomotion pose, a procedural layer keeps planted feet where they landed and fits the pose to the ground.
It has two parts, built in this order.

**Planted feet, on any ground.** WP1 builds this part, on the clearing's flat floor.

- **Lock.** While a foot is in its contact part of the cycle it holds the world position and heading it landed
  with, whatever the body does above it. It releases at the end of contact, when the leg would overreach, when
  a turn has carried the body well to one side of it and every other foot is down, or when a standing two-legged
  body settles a stale foot below. The root is never moved.
- **Step, never skim.** A change of gait can find a foot on the ground that the new gait has mid-swing, or leave
  one held away from where the new gait lifts it. That foot steps: it rises at once, clears the ground, and comes
  down as the gait's own cycle brings it to its landing, however the body speeds up or slows. A landing too near
  for a step is taken a little late. A foot near the ground never slides, held or not.
- **Legs.** Solve each leg analytically as a two-bone chain to its foot's target. A hind leg with a third segment
  keeps its authored hock angle and solves the other two. On flat ground the target is the locked position at the
  height the clip gives.

**The ground under them.** WP2 builds this part.

- **Probe.** For each named foot, ask the published ground (terrain height and fixed collision) for the height and
  normal under where the clip puts the foot, and move the foot's target to it.
- **Feet.** Turn the foot or hoof to the ground's normal within a limit.
- **Body.** Lower the hips so the lowest target is in reach, and pitch and roll a four-legged body to the plane
  through the ground under its fore, hind, left and right feet; a two-legged body keeps an upright torso on a
  slope even when its standing feet are staggered.
- **Look.** A look target turns a chain of neck and head joints, each by a share and within its limit, with a
  smoothed approach.

Every correction is eased, so a step edge does not snap a leg. This is the layer FAUNA's clearing and bank scene
wrote for one animal, made a property of any skeleton that names its feet.

#### Settling a two-legged stop (WP22)

When a walker on a locomotion set slows into a standing clip while both feet are in contact, neither clip lifts a
foot and a normal stride split does not overreach the leg, so pure contact locking leaves the mid-stride foot
positions frozen across long stops and standing stance changes, whereas releasing both locks together makes the
feet slide. A procedural gather step settles a standing two-legged body onto its standing pose with no stop clips
or new assets:

- **Two-legged bodies only.** Stop settling runs only on a two-legged rig (`legs.len() == 2`, left and right) on
  `Support::Ground`. Four-legged bodies do not run it and look as they do now: four planted hooves already form a
  stable support base where the stride halted, and activities such as drinking and bedding down rely on holding
  them there (WP1, WP2 and WP8). Airborne and held bodies hold no ground locks.
- **When a held foot is stale, and holding a deliberate staggered stance.** While a two-legged body stands on the
  ground — playing an `Idle` or standing `Activity` clip, never a `Travel` or `Turn` gait, after a short standing
  dwell so a brief hitch does not start a gather step — each foot the standing clip holds in contact has a
  **standing target**: the world position (with its sole placed on the ground directly under that point) and world
  heading (tilted to the ground's limited normal) where the playing standing clip itself puts that foot at the
  entity's committed transform, without any decaying gait-transition offset. A held foot is **stale** when its
  locked ground-plane position or heading departs from that standing target, or the pair's horizontal separation
  departs from the standing clip's foot separation, beyond a small scale-proportional deadband. Because staleness
  is measured against the active standing clip's own foot placement rather than forcing ankles abreast, a game
  holds a **deliberate staggered stance** through any stance's idle or standing activity clip that places one foot
  ahead of the other (as `human.thloco` does): feet already within the deadband take no step, and a stop out of
  phase settles into that staggered stance and holds it. Settling near-tier feet onto the standing clip's targets
  also aligns the near pose with mid and far tiers across long stops.
- **Which foot steps first, and one supporting foot planted throughout.** Both feet are never released or stepped
  together. While one foot is unheld — finishing a swing caught at the stop, releasing, or mid-settle — the other
  is the supporting foot and keeps its world lock. Once both feet are held, if both are stale (a double-support
  stop, or a standing change into a stance whose targets move beyond the deadband), the foot **further from its
  standing target** in weighted ground-plane offset and heading twist (breaking ties by the foot further
  horizontally from under the pelvis, then leg order) lifts first along a short arc onto its standing target while
  the other holds; the second foot steps only after the first has landed and locked.
- **Slopes.** Staleness compares against the grounded standing target, so elevation differences between uphill and
  downhill feet do not read as drift or re-trigger stepping once settled. Each settle step arcs from the old held
  ground point to the probed standing target, kept above the ground probed along its path so an uphill gather
  never cuts into the slope, and lands with its sole tilted to the ground's limited normal. The torso stays
  upright while the hips lower to keep the downhill foot in reach and the uphill knee bends.
- **A new move starting mid-settle.** If travel or a turn on the spot begins while one foot is mid-settle and the
  other is held, the held supporting foot keeps its lock into the new gait, the gait starts at a phase where that
  supporting foot is in contact and the already-lifted foot swings (whereas a start with both feet planted keeps
  its entity-keyed phase offset), and the mid-settle foot cancels its standing landing and eases continuously from
  its current world position and velocity into the gait's swing with no pop, double-airborne gap or floor slide.
  If the stance or activity changes while still standing mid-settle, the planted supporting foot holds until the
  stepping foot finishes landing on the active standing target.
- **Ownership.** `WP22` is built by the owner's visual battery Codex session, not by orchestrate's builders, and
  held by the lead for that session. It depends only on the completed `WP1`, `WP2` and `WP8` mechanisms in
  `thrum-animation` and proceeds independently of `WP13` to `WP7`.

#### A leg that cannot be solved

Added 13 December 2026 for the code review's finding AS4-1: a leg with a segment of no length passed the cooker
and the runtime's admission, and then stopped the program inside the pose. A two-bone solve needs two segments
of real length, a finite pose and a finite target. Three rules keep a leg without them from stopping a frame,
and each has its own job:

- **The solve is total.** For any pose, leg and target it returns. Where there is nothing to solve (a segment
  shorter than the solve's floor, two lengths no triangle joins, or a length or target that is not finite) it
  leaves the leg's joints as the pose gave them. It never asserts on what it was given. This is the rule the
  frame relies on, because a clip may move a joint onto its parent at one phase of a set whose rest pose is
  sound, and a body may be given a transform of no scale.
- **`Locomotion::new` refuses what could never solve.** It has the skeleton, so it refuses a leg whose chain is
  not a parent-to-child run in that skeleton, or which has a segment whose rest length is under the floor, or
  too short beside the next for the solve. This is the runtime's authority: a set reaches it from any cooker
  version.
- **The cooker refuses the same leg first, by name.** A chain that names a twist or helper joint sitting on its
  parent is an ordinary authoring mistake, and its author hears of it at the cook, with the foot named, not in
  the game.

The floor is one number, defined once and read by all three, so nothing the cooker and the admission pass is
skipped by the solve at rest. A skipped leg is not reported each frame.

**For WP11's builder.** The code review of 12 December (`tmp/code-review-2026-12-12/result.json` in the main
checkout, taken at `038917660`) found this as AS4-1, and the files it names had not changed on 13 December.
Read the finding there by its ID, beside this section. WP11 also takes the empty rig of AS3-3 and, as WP11.4,
the locomotion set's half of AS4-2. It starts after WP8's rework, which is in
`crates/thrum-animation/src/body.rs`. Left where they are, for the review's medium round: the second solver in
`crates/thrum-asset/src/animation/reach.rs` (AS4-5), unknown loop roles and the order of gait bands (AS4-7),
`crates/thrum-cook/tests/hostile_products.rs` and the fuzz example (the rest of AS4-2), and the cook loop's
panic isolation (the rest of AS3-3). WP11.4 may show a panic from a word the admission does not check: refuse
it in the admission. If it shows one outside the set's admission, the leg solve and the pose, write it in the
log and leave it.

### 4. Cost that follows the view

How much animation an instance gets is decided for each view, not in the simulation:

| Tier | What it costs |
|---|---|
| **Near** | Locomotion, planted feet, ground layer and look, every frame |
| **Mid** | Locomotion at a reduced rate with interpolation, no planted feet or ground layer |
| **Far** | No pose is evaluated and no palette uploaded for the instance: its clip and phase index a **pose texture** baked at cook, and the vertex stage skins from it |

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

At upload, test published bounds against each view's receiver extrusion and the lateral footprints from
[SCENE-VIEWS WP5](../SCENE-VIEWS/DESIGN.md#sun-layers-at-upload). For a contributing layer divide the
world diameter by its metres per texel. Combine those sizes with the camera sizes before advancing an
animator or staging a palette. Keep that pose through bounds collection and all draws. Match shadow lists
by the renderer's layer key, counting the shared height map once.

**Where far instances are drawn.** In `crates/thrum-asset-gpu`, beside the skinned draw this module took over
from FAUNA WP1 (`src/skin/`), as instances of the cooked skinned mesh:

- Each far instance has a small record of this module's own in that crate: its transform, clip and phase,
  where the clip is a gait of a set, an activity's clip or a loop the cooker cut for a database rig. The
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

### 6. Motion matching, for a body with dense motion

A rig names its motion source: a locomotion set, or a **motion database**. Either takes mechanism 1's inputs
and returns a whole-body pose, so the gesture, the turn, the feet, the ground, the reach, the look, the tiers
and the SDK's words apply to the result unchanged. A game changes one line of content to move a character
from one to the other, and a player's own character also needs its
[wanted motion](#the-wanted-motion-and-the-wanted-path) written. Until 10 December 2026 this was a place kept for a game that brought data. It is built
now, in WP6, on [the motion library](#10-the-motion-library-and-what-it-may-hold), because data that clears
the project's bounds exists for two-legged characters and costs nothing.

- **The database.** The cooker turns one skeleton's captured clips into one feature row for each sampled
  moment: the feet's positions and velocities, the hips' velocity, and the path the root takes over the next
  second. Captured clips travel, so the cooker reads each clip's root travel into those features and stores
  the pose in place, and the rule that a pose never moves a body holds. Each feature is scaled by its spread
  over the database, so no one of them rules the match, and rows too near a clip's end to have a path ahead
  are not candidates.
- **The search.** The runtime builds the same features from the pose it is showing, the achieved motion and
  the wanted path [built from the wanted motion](#the-wanted-motion-and-the-wanted-path), and takes the row
  with the lowest cost. It searches at a short interval and at once when
  the wanted path changes sharply, never once for each drawn frame, and between searches the playing clip
  plays on. It stays on the clip it is playing while that clip's next moment is close to the best, and a jump
  to another clip is inertialised.
- **Matching the ground covered.** The playing clip advances by the distance the body achieved over the
  distance the clip covers, within a band round the clip's own speed, as a gait does by its stride. Planted
  feet (mechanism 3) hold what is left. So a blocked body does not walk on the spot and a pause holds the pose.
  In a motion database, captured stopping clips lift and place the trailing foot themselves and captured
  staggered idles define their own staggered standing targets, so mechanism 3's two-legged stop settling leaves
  both untouched while still settling a leftover stride split when an abrupt or blocked stop, or a thin part of
  the library, jumps straight into a standing row (`WP6` needs no separate stop-settle work or wider scope).
- **Stances.** A row carries the stance of the clip it came from, and a search is over the rows of the
  stance the world published. An upright and a crouched character are two parts of one database.
- **Far instances.** A far instance of such a skeleton plays a loop from a pose texture, so the rig still
  names an idle and a travelling loop, which the cooker may cut from the same motion.
- **Cost.** A search is a scan of the database's rows, and its time is on record for the library's size
  (WP6.5). A faster search is a builder's choice when that record asks for it. Motion matching runs for near
  and mid instances only.

**Not built: learned motion matching**, which replaces the database with small networks to save memory, and
any generative controller. Both are named expansions for when a database is too large to ship.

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
  it travels plays its gait until it stands and then starts the clip from its beginning. Each change is
  inertialised: from the gait to an activity, from one activity to another, and back to the gait. A body that starts to travel or turn returns to its
  gait on that tick. Getting up is an activity like any other: a rule writes it, or a step names it as its exit activity, and holds the body still for
  as long as its own timer says. A step may name a second, shorter exit for an interruption, which is one more
  activity on the rig.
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
  | 1 | The motion source: the gait of the stance's locomotion set or the motion database's pose, or a whole-body activity | Mechanisms 2 and 6, and this one |
  | 2 | **A gesture over the gait**: a clip masked to some joints, such as a swing, a throw or a wave while walking | Mechanism 9, built in WP10 |
  | 3 | The bend and lean of a turn | Mechanism 2 |
  | 4 | Planted feet and the ground | Mechanism 3 |
  | 5 | **The reach**: a hand, a paw or a muzzle brought to a target | Mechanism 9, built in WP10 |
  | 6 | The look | Mechanism 3 |
  | 7 | Secondary motion: tails, ears and straps that lag and settle | The place is kept. No work package builds it |

  A gesture is above the motion source and below the feet, so a swing never moves a planted foot, and the
  motion source owns the legs whatever plays above it. The reach comes after the ground has placed the body,
  so a hand meets a handle from where the body really stands.

Where a seated pose must meet its seat, the body is brought there by steering before the activity begins:
[NPC](../NPC/DESIGN.md#2-steering)'s arrive takes a facing. A pose never moves a body.

### 9. Gestures and reach

Three of the six games asked for a character that does something with its arms while its legs carry on, and
the lead's request names reach. Both are layers of the pose stack, built in WP10.

- **A gesture is a clip over the gait.** The rig maps a gesture to a clip and a **joint mask**, as content:
  the arms and spine for a wave, one arm for a carried lantern. A rule writes which gesture a body makes, as
  world state, as it writes an activity. The gesture plays by committed game time from the tick it was
  written, over whatever the motion source gives, on the masked joints only, and is inertialised in and out.
  A gesture played once ends by itself and one that loops plays until a rule clears it. It never moves a
  planted foot and never the root. A far instance drops it.
- **A reach brings one joint to a target.** The rig names what can reach: a hand, a paw, a muzzle, each with
  its chain, two bones for an arm and a short chain for a neck. A rule writes a reach target, a point or a
  point on an entity, as world state. The chain is solved to it within the joints' limits and eased in and
  out, after the ground has placed the body. A target out of the chain's reach is approached as far as the
  limits allow and no further: the body is not pulled, because a pose never moves a body. Where a hand must
  meet a handle exactly, steering brings the body to the spot first, as for a seated pose.
- **With the look.** The look applies after the reach, so a character watches what it reaches for or
  something else.

A body makes one gesture at a time, and a new one takes the place of the one playing, inertialised.

A gesture is not an activity. An activity takes the whole body while it stands. A gesture is over the gait
and the body keeps walking. Aim is the look with more joints, as before.

### 10. The motion library, and what it may hold

Motion matching needs minutes of continuous motion for one skeleton. Buying or capturing it is spending, which
is the owner's. So the base's motion comes from sets that are free to use and to pass on, and every set was
checked on 10 December 2026 against the project's bounds: no GPL or share-alike, and a non-commercial licence
needs the owner.

A **motion library** is the captured clips a motion database is cooked from: clips of a named source,
retargeted to one rig and cooked with their contacts, root path and stance, with the source, its licence,
the text it asks to be credited with and the clips taken recorded in `docs/provenance/ANIMATION.md`. WP9
makes the first, the walker library, for the two-legged fixture, and WP6's cooker turns it into that rig's
motion database.

| Set | What it is | Licence | Verdict |
|---|---|---|---|
| **100STYLE** (Mason, Starke and Komura, [Zenodo 8127870](https://zenodo.org/records/8127870)) | Over four million frames of captured human locomotion in a hundred styles: idle, walking and running forwards, backwards and sideways, and the changes between them | CC BY 4.0, read on its page | **Used.** Credit is all it asks. The walker library is its neutral style and two more as stances |
| **Quaternius Universal Animation Library** ([its page](https://quaternius.com/packs/universalanimationlibrary.html)) | Over 120 authored clips on one humanoid rig: locomotion in eight directions, sitting, pushing, crawling. The free tier is part of the kit | CC0, read on its page | **Allowed**, and the source for a two-legged fixture's activity and gesture clips if the generator's are too plain. The paid tiers are spending |
| **CMU Graphics Lab Motion Capture Database** ([its page](https://mocap.cs.cmu.edu/)) | About 2,600 trials of everyday and sporting motion | Its own terms, read on its page: "free for all uses", and "You may include this data in commercially-sold products, but you may not resell this data directly, even in converted form" | **Within the bounds, and waits for the owner**, because the terms are its own and not a standard licence ([decision 58](../ARCHITECTURE.md#owner-decisions)). It is where sitting, reaching, carrying and sharp turns would come from |
| **LAFAN1** (Ubisoft La Forge, [its repository](https://github.com/ubisoft/ubisoft-laforge-animation-dataset)) | 4.6 hours of game-quality capture, the set most motion-matching papers use | CC BY-NC-ND 4.0, read in its README | **Not used.** Non-commercial needs the owner, and no-derivatives forbids passing on a retargeted or cooked form at all |
| **Bandai Namco Research Motiondataset 1 and 2** ([repository](https://github.com/BandaiNamcoResearchInc/Bandai-Namco-Research-Motiondataset)) | Styled locomotion and actions from three actors | CC BY-NC 4.0, read in its README | **Not used.** Needs the owner |
| **AI4Animation's dog capture** ([repository](https://github.com/sebastianstarke/AI4Animation)) | The one well-known dense capture of a four-legged animal | CC BY-NC 4.0 for the data, and the code for research and education only, read in its README | **Not used.** Needs the owner, and it is a dog, not a deer |
| **Vienna Horse Data Collection** | Horse gaits | CC BY-SA 3.0, from a search result and not read on its page | **Not used.** Share-alike |
| **Mixamo** | A large authored and captured humanoid library | Adobe's terms, from Adobe's forum and not read in the terms themselves: free in a product, the raw files not to be passed on | **Not used.** A public repository passes files on |
| **Epic's Game Animation Sample** | Five hundred clips made for motion matching | Unreal Engine content, licensed for use in Unreal Engine products. Not read on the day | **Not used** |
| **BONES-SEED** | A large 2026 capture set for robotics | Its own gated licence, with commercial use sold separately, from a search result | **Not used** |

**What follows from the table.**

- **Two-legged characters have data.** 100STYLE alone carries locomotion with starts, stops and changes of
  pace in several styles, which map onto stances. It was captured for style and not for games, so sharp
  turns and stops from a run are thinner than in a studio's set. WP6's inspection judges that, and its
  failure is a request for a second set, not an engine fault.
- **Four-legged animals do not.** Nothing free and within the bounds exists, so animals stay on locomotion
  sets and procedural layers, which is also what the forest's animals are delivered for.
- **The source is not in the repository.** A script fetches the set from its page at a recorded checksum,
  retargets the chosen clips to the rig and cooks them. What is tracked is the script, the record and the
  cooked library, under [the storage rules](../../ASSET-LIFECYCLE.md), and the cooked library is kept to the
  clips the walker needs.
- **A game brings its own.** A studio's capture, a bought pack or a set under terms only that game can
  accept is cooked by the same cooker into the same product. The engine ships one small library so that
  motion matching is proved and a new game has a character that moves well on its first day.

### 11. The ragdoll rig and the fall (WP12 and WP16)

20 December 2026, from [decision 11](../VISION.md#decisions): "Same for rag dolls and all the rest."

**The rig (WP12).** A **ragdoll rig** is a cooked product beside a skeleton: for each mapped bone a simple
solid (a capsule, a cuboid or a sphere of `SIM-3D`'s kinds, in the bone's frame) and a share of the body's
mass; for each joint its kind by [`DYNAMICS-3D`'s names](../DYNAMICS-3D/DESIGN.md#5-joints-wp8), a frame in
each of its two bones and its angular limits; and the pairs of solids that do not collide, every jointed
pair among them. Its source is a sibling of the rig's `.thanim`, as a `.thloco` is, and the cook refuses a
bad one by name. Unreal's physics asset and Jolt's ragdoll are this shape. The rig maps a pose to the
solids' places and turns, and the solids back to bones. This module owns the rig and the two mappings.
`DYNAMICS-3D` owns the bodies and joints made from it and every step they take.

**For WP12's builder.** The skeleton is the clearing's two-legged fixture, which WP8 made, and the rig's
source is a sibling of its `.thanim` as a `.thloco` is (`crates/thrum-cook/src/locomotion.rs` shows a source
bound to a rig and refused by name). No body generator and no file from outside the repository is used. Joint
kinds are [`DYNAMICS-3D`'s five names](../DYNAMICS-3D/DESIGN.md#5-joints-wp8), which this work package only
writes down: nothing here steps a body, and `thrum-animation` gains no dependency on a physics crate. The
overlay is drawn in the clearing's example.

**The fall (WP16, a heading).** At a tick boundary a rule switches a character, or part of it, to its
ragdoll. This module gives each body its place and velocity from the pose it was showing and the pose
before it. The character's kinematic shape is retired in the same tick, so nothing collides twice.
From then on `DYNAMICS-3D` solves the bodies and this module reads them back into bones each tick: the pose
has one writer at any tick, the pose stack before the switch and the bodies after it
([C03](../../design/CONTRACTS.md#c03-authority-and-interaction-ordering--w1-and-p3p4p6): "Ragdoll changes
authority explicitly"). A partial ragdoll leaves the rest of the stack running on the bones it keeps.
Getting up again is `GAME-SDK-3D`'s WP19, which blends from the bodies' pose to a get-up activity through
[inertialised change](#2-the-locomotion-set) once the capsule has room.

A body in a ragdoll is world state, so a rule may read it, which a bone is not. A game that never switches
a character has no ragdoll work in its tick.

### 12. Faces (WP14 and WP15)

From [the vision's fifth step](../VISION.md#creative-development-after-v1): "Test an animated face and a small
native rig independently."

A face is deformed by **shape weights** and joints together. A shape weight is a named number that moves a
set of vertices by a stored offset (a morph target in glTF, a blend shape elsewhere). A **corrective** is a
shape whose weight is the product of other weights, which repairs what two shapes do badly together. Each
frame: the clip's channels give the weights, a caller's override replaces any it names, correctives are
worked out, offsets are added, and then the skin is applied, in glTF's order. That is how glTF, ARKit's
fifty-two weights and Unreal's morph targets work, so a head from any of those tools cooks without a
translation layer.

WP14 cooks a head from glTF and proves the evaluation on the CPU against an independent evaluation of the
same source. WP15 draws it: offsets are applied on the GPU, with the recipe chosen by measurement as
[mechanism 5](#5-skinning-chosen-for-the-device) chooses skinning, and bounds, normals and motion vectors
follow the deformed surface. A face is presentation. No rule reads a weight.

The fixtures are generated in the repository. No portrait, scan or likeness of a person is an engine test
input.

**For WP14's builder.** `crates/thrum-cook/src/mesh.rs` flattens a static scene today, so the head's importer
is new beside it and that path keeps its results. The head is generated in the repository as glTF, with its
expected vertices worked out by a second evaluator kept with the fixture. Nothing is drawn: WP15 draws it.

### 13. A native human rig (WP13)

A small human rig is cooked from the engine's own `.thanim` and `.thloco` sources and proved against
samples an independent evaluator worked out from those sources: the bind pose, a rise from a chair, two
planted steps and a gaze. It adds no mechanism. It proves that mechanisms 2, 3 and 8 hold for a
person-shaped rig before a production character exists, and names what the cook reports: skin weights
dropped beyond four a vertex, and a source whose axes are not the engine's. The pelvis keeps the lift its
source gives it, and travel along the ground is applied once, by the world, as
[mechanism 1](#1-presentation-driven-by-committed-motion) says.

**For WP13's builder.** The rig, its mesh, its clips and the second evaluator's samples are generated in the
repository, as the clearing's fixtures are. The second evaluator is a short script kept with the fixture that
reads the same sources and shares no code with the cooker or `thrum-animation`. The chair rise is an activity
under mechanism 8, and the steps use the foot planting of mechanism 3.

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
| The pose stack is written down, with the place of a gesture over the gait, then called an action | [8](#8-activities-stances-and-the-pose-stack) | S7, H5, T3.5. The horde report asked for this before it would lock the shape |
| The SDK's entry no longer shows a clip played with a speed and a blend by hand | [the SDK's entry](../GAME-SDK/DESIGN.md#skeletal-animation) | W8 |

## What the owner's four gaps changed

On 10 December 2026 the lead named four gaps in the plan the six games had tested. The third is this
module's, and the others are [NPC](../NPC/DESIGN.md#what-the-owners-four-gaps-changed)'s and
[the SDK's](../GAME-SDK/DESIGN.md#what-the-owners-four-gaps-changed).

| Gap | Change | Where |
|---|---|---|
| 3. Animation is a generation behind | The base is stated as one stack: a motion source, inertialised change, procedural layers, activities and gestures, cost that follows the view | [The base](#what-expressive-motion-is-in-the-base) |
| 3 | Motion matching is built, not kept as a place: a rig names a locomotion set or a motion database, the wanted motion is published with the achieved motion, and this module builds the wanted path from it | [6](#6-motion-matching-for-a-body-with-dense-motion), [1](#1-presentation-driven-by-committed-motion), WP6 |
| 3 | Data without spending: a motion library from 100STYLE under CC BY 4.0, with every candidate set's licence checked against the bounds and what needs the owner named | [10](#10-the-motion-library-and-what-it-may-hold), WP9 |
| 3 | A gesture over the gait and a reach are built layers of the pose stack. "Action" became "gesture", because an action is a player's input in the SDK | [9](#9-gestures-and-reach), [8](#8-activities-stances-and-the-pose-stack), WP10 |
| 3 | The locomotion set stays as the source for animals and birds, for the stated reason that no free capture of them clears the bounds | [Not built](#purpose-and-scope), [10](#10-the-motion-library-and-what-it-may-hold) |

**Named expansion points.** Each is a later feature a game asked for, with the place it plugs in. None is
planned, and none changes a mechanism above.

| Later feature | Where it plugs in | Asked by |
|---|---|---|
| Learned motion matching | The motion database behind mechanism 6's search replaced by small networks, when a database is too large to ship | The owner's gap 3 |
| Motion matching for an animal | A motion database for a four-legged rig, when a game brings capture it may use | The owner's gap 3 |
| More motion for the walker: sitting, carrying, sharp turns | A second set in the motion library, such as CMU's once the owner confirms its terms | The owner's gap 3 |
| Secondary motion: tails, ears, straps | Layer 7 of the pose stack: a damped spring on named chains, advanced with the published ticks | The owner's gap 3 |
| A climbing gait | A gait of the held support whose phase advances by achieved height | S7, H5 |
| Take-off and landing | The optional starts and stops mechanism 2 names for a flying set, built with WP5 | W |
| A rule that reads a footfall | Mechanism 7 finds a mark from published ticks alone, so the same finding can be given to a rule as an event. Until then a rule keeps its own stride counter | S8 |
| An aim offset | More joints in the look chain of mechanism 3 | H |
| A reach with both hands, or a full-body reach that bends the spine and steps | More chains under one reach target, in layer 5 | The owner's gap 3 |
| A stride-matched walk for a 2D sprite | The same phase by achieved distance, choosing a frame of a sprite clip, in RENDER-2D's look | C |
| Ragdolls | Not planned when this was written. In scope from 20 December 2026: [mechanism 11](#11-the-ragdoll-rig-and-the-fall-wp12-and-wp16) | H |
| A rigid body's lean | The bend-and-lean layer of the pose stack for a model with no skeleton: roll, pitch and a bob from the same published achieved motion, advanced with the published ticks | R9 of the second round |
| A look or gesture on a part's rig | A part with a rig shows the look, the gesture and the activity of the entity it rides when that entity has no rig of its own | R8 of the second round |
| A time taken from a clip | A cooked clip's length as content in the rule-set identity, which a step may name in place of a number | W12 of the second round |
| Gestures on separate joint masks at once | More than one entry at layer 2 of the pose stack, each on joints no other holds | T10 of the second round |

## What the second round changed

The reports are in the main checkout under `tmp/sdk-dogfood-ai-2/<game>/REPORT.md`, and a finding is the game's
letter and the number of the friction in that report's section 3. [The module
list](../ARCHITECTURE.md#the-second-dogfood-round) has the whole round on one page.

| Change | Where | The findings it answers |
|---|---|---|
| What a body shows has one writer on any tick: a rule, a routine's step, or an overlay's step on top, with the one under it shown again when the top one ends | [1](#what-a-body-shows-has-one-writer) | T2 and TV, W5 |
| An exit activity is written by the step that named it, on every ending, so a lying body gets up before it moves | [8](#8-activities-stances-and-the-pose-stack) | W1 |
| The held support is set by a step: on a crossing, and on a spot that holds its user, such as a perch | [1](#1-presentation-driven-by-committed-motion) | W6, H3 |
| A body makes one gesture at a time | [9](#9-gestures-and-reach) | T10 |

**Left out or left for later**, each with the reason. None changes a mechanism above.

| Asked | By | Why not now |
|---|---|---|
| A rigid body's lean: roll into a bend, pitch under thrust, a hover bob | R9 | A craft has no skeleton and no game on the plan flies one yet. Named below, at the bend-and-lean layer |
| A look or a gesture shown on a rider's rig when the mind is on the mount or the craft | R8 | It wants a game with mounted bodies to shape it. Until then a rule copies the two components to the part |
| A step that lasts as long as its clip | W12 | A rule never reads a clip. The length is the game's number, and a length from content is named below |
| Two gestures at once on different joints | T10 | One gesture at a time keeps the stack as written. Named below |
| A 2D animation half: sprite clips from the activity | C10 | RENDER-2D's, already named as a stride-matched walk for a sprite |
| A cheering grandstand with no entities | R | The ambient swarm is for flyers and the far tier needs entities. It waits for a scene that asks |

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
- **Motion matching.** One two-legged rig with the walker library: three stances, from standing to a run, with
  starts, stops, turns and reversals.
- **Gestures and reach.** A gesture over any gait or idle, and a reach by one chain to a target within its
  joints' limits.
- **Targets.** Native Mac and hardware Chrome for every visible result.

## Hardware

Pose evaluation for near and mid instances runs on all performance cores. Far instances cost the CPU no pose and
no palette, and cost the GPU a texture fetch for each joint influence. Skinning once per frame for every view is selected where it wins.
Nothing here is read by a rule, so none of it is bound by the rules profile.

## What the third round changed

The reports are in the main checkout under `tmp/sdk-dogfood-ai-3/<game>/REPORT.md`, and a finding is the game's
letter and the number of the friction in that report's section 3. [The module
list](../ARCHITECTURE.md#the-third-dogfood-round) has the whole round on one page. No mechanism and no item
changed.

| Change | Where | The findings it answers |
|---|---|---|
| A rule's write stands under a step's for every component a body shows, and a rule reads back what shows | [1](#what-a-body-shows-has-one-writer) | T5, H6 |
| A held body shows what its holder sets, with the held support while carried | [1](#what-a-body-shows-has-one-writer) | H1, W3 |
| A second, shorter exit activity for an interruption is one more activity on the rig | [8](#8-activities-stances-and-the-pose-stack) | W5 |

**Left out or left for later**, each with the reason. None changes a mechanism above.

| Asked | By | Why not now |
|---|---|---|
| Sprite clips chosen from the activity, the stance and the gesture in 2D | C5 | The second time asked. It is RENDER-2D's, as a sprite's rig, and no 2D game with characters is on the plan. The activity and the stance are already world state a 2D frame function reads |
| Two gestures at once on different joints | T5 | One gesture at a time keeps the stack as written. Still named below, at layer 2 |
| A step or an exit that lasts as long as its clip | R10, C5 | The third time asked. A rule never reads a clip, because a clip is a drawn asset and a rule's world must not depend on one. A length kept beside the activity as content the rules may read is the named expansion, and it wants the cook to prove the two agree |
| A rigid craft's lean, and a look or gesture shown on a rider's rig | R, R11 | As in the second round: no skeleton, and no game on the plan flies one yet |
| Take-off and landing for a body that walks and flies | W2 | It wants a game with birds that walk. Named in NPC with the want that says which the body moves as |
| A clip whose time a rule paces, as a leap's | W | A gesture and an activity play by committed game time. A fraction a rule writes is a named expansion at the motion source |
| Two bodies' clips aligned, as two stags spar | W | It comes with NPC's meeting, and nothing in the stack changes for it |
| Ragdolls | H | Not planned when this was written, because it needs rigid bodies. The owner brought both into scope on 20 December 2026: [mechanism 11](#11-the-ragdoll-rig-and-the-fall-wp12-and-wp16) |
| A child drawn as a scaled adult's motion | T14 | The scaled stride of mechanism 2 is that. A child's own capture is data, and buying motion is the owner's |

## Interfaces

**Provided.**

| Interface | To | What it is |
|---|---|---|
| **The locomotion set** | `GAME-SDK`, `FAUNA`, `FOREST-ASSETS` | The product of mechanism 2 and what the cooker derives and refuses |
| **Motion-driven pose** | `GAME-SDK`, `FAUNA` | Mechanisms 1 to 3: the inputs published each tick and the pose they produce |
| **Activities and stances** | `GAME-SDK`, `FAUNA`, from WP8 | Mechanism 8: an activity's clip on the rig, a stance's locomotion set, and the order of the pose stack |
| **View tiers and pose textures** | `SCENE-VIEWS`, the scene renderer | Mechanism 4 |
| **Clip marks** | `GAME-SDK`, `AUDIO` through it | Mechanism 7 |
| **The motion database, the wanted motion and the wanted path** | `GAME-SDK`, from WP6 | Mechanisms 6 and 1: a rig's second kind of motion source, the wanted motion a host or a game writes for an entity, and the path this module builds from it |
| **Gestures and reach** | `GAME-SDK`, from WP10 | Mechanism 9: a gesture's clip and joint mask on the rig, what can reach, and the gesture and reach target a rule writes |
| **The motion library** | `GAME-SDK`'s templates and any game | Mechanism 10: the walker library, its cooker and its licence record |
| **The ragdoll rig, and the pose to and from bodies** | `DYNAMICS-3D`, `GAME-SDK`, from WP12 | Mechanism 11: the cooked rig and its two mappings. The bodies and joints are `DYNAMICS-3D`'s |
| **Shape weights and correctives** | `GAME-SDK`, `COOKED-DRAW`, from WP14 | Mechanism 12: a head's named weights, a caller's override and the deformed surface |

**Used.** FAUNA WP1's cooked skeleton, skin and clip, its binding check and its skinned draw. CONTENT-LOOP's
publication rule. SIM-3D's ground through the published level. SCENE-VIEWS's mirror and shadow views. The
draw-path selection `crates/thrum-asset-gpu` already has for its cooked draws. C03, C05 and C07 as they stand. No
contract's text changes, and nothing of CULLING's is used or changed.

**For `GAME-SDK`'s planner.** [The SDK's entry](../GAME-SDK/DESIGN.md#skeletal-animation) was rewritten from
the six games: a rig on a `Model` is given its locomotion sets and its activities, a rule writes `Activity`,
`Stance` and `LookAt`, and a game gives no speed, clip or blend by hand. A frame function still reads marks.
GAME-SDK WP35 builds the rig and its locomotion set, and WP36 the activities and stances. A motion database in
place of a locomotion set, `Gesture` and `ReachFor` were added to the entry on 10 December 2026, and the SDK
builds them when WP6 and WP10 here are Done. Who writes each of those components on a tick is
[settled above](#what-a-body-shows-has-one-writer), and the SDK's `Step` words for a stance, a gesture and a
reach are GAME-SDK WP36's and WP41's. The SDK is the host that writes
[the wanted motion](#the-wanted-motion-and-the-wanted-path), and GAME-SDK WP41 builds that: for a character
with `Steer` it copies `Intent` and the stop ahead after `npc::avoid`, a player's control function writes
`Intent` itself, and a prefab with a motion database that has neither is refused at startup. This module
builds the path and asks NPC and NAVIGATION for nothing they do not already give the host: the intent, the
arrive's place, and the route's corner with whether it is the last.

**For `FOREST-ASSETS`.** A selected animal needs at least an idle and two travelling gaits as in-place loops on one
skeleton, and its feet named. A turn on the spot to each side is welcome and not required. Asking for them is a change to that module's delivery, planned with FAUNA WP3.

**Tests.** The count of tests that need a GPU can only fall, by [the settings](../../../ORCHESTRATE.md#test-tiers).
So this module's new proofs are CPU tests, what a device alone can show is judged in the running scene on both
targets, and a device assertion that is still needed goes into a device case FAUNA WP1 left, without adding one.

## Risks

- **A style set is not a game set.** 100STYLE was captured to show styles, so its sharp turns and stops from a
  run are thin, and motion matching can only play what it holds. The search falls back to the nearest row and
  planted feet hide a little. WP6's inspection judges the result, and the cure is more data, named in
  mechanism 10.
- **Retargeting bends the motion.** A captured skeleton and the fixture's differ in proportion, and feet that
  were planted on the actor can slide on the rig. The cooker finds contacts on the retargeted clips, and WP9
  holds the retargeted feet to the source's within a stated distance.
- **A licence read wrong.** The table records what each page said on the day and which rows were not read at
  their source. WP9 records the licence text it fetched beside the data, and licensing stays the owner's.
- **A reach that drags the body's look.** A hand solved to a target on a walking body can swing the shoulder
  unnaturally. The reach is eased, limited by the joints and judged in WP10's inspection.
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
