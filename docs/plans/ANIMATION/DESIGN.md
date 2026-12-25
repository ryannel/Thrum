# Animation: bodies that move with weight

ANIMATION turns what the world says about a body into a pose. A game moves an entity and may say what it is doing, how
it stands and what it watches. The animal or person then walks, trots, stops, turns, drinks and lies down, with feet
that stay where they land, on flat ground or a slope. Nobody writes code to choose or blend clips. The same code draws a
herd of two thousand, where the distant ones cost the processor no pose at all.

Engine scenes use all of it. A game's `Figure` walks, jumps, lands, rides and climbs with it
([people who walk](../../sdk/figures.md)), and [what else people will do](../next/people.md) is designed. General terms are in
[the glossary](../GLOSSARY.md). Code paths are inside `crates/`. `animation/` stands for `thrum-animation/src/` and `skin/`
for `thrum-asset-gpu/src/skin/`.

## The shape

| Where | What it holds |
|---|---|
| `thrum-cook/src/{animation,locomotion,ragdoll,face}.rs` | Reads a rig's sources, works out strides and contacts, and refuses bad ones by name |
| `thrum-asset/src/animation.rs`, `animation/` | The cooked products and the checks made when one is opened |
| `animation/` | Poses on the processor. It has no graphics or collision dependency |
| `skin/`, `thrum-asset-gpu/src/skin.rs` | Drawing: which animals need a pose, palettes, the far crowd, motion vectors |
| `examples/clearing` | The scene to look at: gaits, a ground course, activities, a herd, a human, a ragdoll overlay |

**What the world publishes.** `Published` (`animation/lib.rs`) is one entity on one tick: position, heading, look
target, activity, stance and support. Support is `Ground`, `Air`, or `Held` for a bird on a perch or somebody being
carried. An activity or stance is a `Label`, the hash of a name.

**What a rig is.** A `LocomotionSet` belongs to one skeleton. It holds an idle, travelling gaits from slow to fast, and
optionally a turn on the spot to each side. It also names the legs, the joints that bend into a turn, and the neck and
head joints that look. It may hold a further set of gaits for each stance, and a clip for each activity.
`Locomotion::new` checks the set against its skeleton, and one `Locomotion` serves every body that plays it.

**What a body remembers.** `Body` keeps the last two ticks: gait, phase, the change being decayed, held feet and the fit
to the ground. `Animator` feeds a `Body` from any source of ticks.

### A tick

`Body::advance` (`animation/body.rs`) runs once for each published tick:

1. Measure the distance and heading the body achieved. A body in the air or held counts as having moved nowhere, and
   one in the air keeps its pace, so that it lands running.
2. Choose what plays. The stance picks the set, the speed picks the gait. A standing body plays its activity if it has
   one.
3. Advance the phase: a gait by distance over stride, a turn by heading over the clip's angle, anything else by game
   time.
4. If something different now plays, record the difference between the two poses once and let it decay.
5. Hold, release or step each foot, ask the ground about it, fit the body to the ground, and ease the look.

### A frame

`Body::pose` makes the pose at a fraction between the two ticks: the clip, the decaying difference, the lean and bend of
a turn, the fit to the ground, the look, and last the legs. It evaluates one clip, asks the ground nothing and changes
nothing.

The draw (`skin/draw.rs`) works in this order for each placement:

1. Find the entity's transform and test its bounds against every camera and Sun layer. If nothing sees it, stop here.
2. Choose one tier from the largest size any view asks for.
3. **Near** gets the full pose. **Mid** gets the clip alone, mixed from samples at 24 a second of clip time. **Far**
   gets a small record: transform, clip rows and phase. A rig with no baked texture is drawn as mid instead.
4. Upload the palette, or the record. The graphics processor picks the far records each view can see.

`SkinnedPlacement::moved_by` joins an entity to a rig, `on_ground` gives it ground, and `with_view_tiers` turns tiers
on. Without tiers every visible body gets the full pose.

### Who owns each kind of state

| State | Owner |
|---|---|
| Position, heading, activity, stance, look target, support | the world, written by rules |
| Gait, phase, held feet, easing | `Body`, rebuilt from the published ticks |
| Clips, strides, contacts, matching phases | the cooked set, never changed at run time |
| Ground height and normal | whoever implements the `Ground` trait |
| Tier of each view, last submitted pose | `skin/draw/requests.rs` and `skin/draw.rs`, accepted only when a frame is submitted |

Comments in the code number the parts: 1 to 3 are motion, gaits and ground, 4 is tiers, 5 the skinning path, 8
activities and stances, 11 the ragdoll rig and 12 faces.

## Decisions that bind

### The pose follows the body

The world moves the entity, and the pose adapts to what it achieved
([C03](../../design/CONTRACTS.md#c03-authority-and-interaction-ordering--w1-and-p3p4p6)). A clip that carries travel or
turning is refused by the cooker, which is the only check on the clips inside a locomotion set (`Clip::bind` repeats it
for a `name/clip`). Letting the clip move the body lost, because the two disagree the first time the body meets a wall.
So a leg may bend and the hips may sink, but the entity stays put.

No rule reads a bone. If play depends on a moment in a clip, the rule keeps its own timer.

### Memory advances on ticks, never on draws

A pose depends only on the published ticks and the fraction. A pause therefore holds it, and another frame rate shows
the same pose at the same moment. Easing once a drawn frame would break replays, captures and Chrome's agreement with
the Mac. Asked for an earlier tick, `Animator` starts again from its first.

### One gait at a time, and changes that decay

Two gaits are never mixed. A walk and a trot put different feet down, so a mix of them steps twice or slides a planted
foot. A cross-fade evaluates two poses and slides in every change.

- **Phase follows distance.** The cooker measures the stride, and the phase advances by achieved distance over it. A
  foot on the ground moves back in the clip as far as the body moves forward, and a blocked step uses no stride.
- **The new gait starts at the matching phase**, where the most of the same feet are down. Within a set it also waits,
  for less than a cycle, for the point where the two gaits' legs come nearest (`Locomotion::eases`).
- **The difference decays** along a quintic that starts at the old pose and speed (`animation/inertial.rs`), after
  Bollo's Gears of War talk (GDC 2018). It takes 0.3 s, or up to 0.8 s when a joint turns a long way. At a fixed 0.3 s,
  rising from a crouch snapped up with no weight. Between gaits it is always 0.3 s, because a longer one adds one gait's
  swing to the other's.
- **A leg about to land sheds its difference first**, and a joint sheds its old speed within 0.12 s. Otherwise a foot is
  set down from mid-air and a fast limb is flung past both poses.

Each entity starts at its own phase, keyed by its identity, so a herd does not step in unison.

### Planted feet hold a world position

A foot in the contact part of its cycle keeps the position and heading it landed with. It lets go when the contact ends,
when the leg would overreach, or when a turn has carried the body too far to one side of it and the other feet are down.

- **It steps, never skims.** A foot found on the ground in mid-swing, or held away from where the new gait lifts it,
  rises and lands where the gait lands it. A foot caught in the air by a change comes down first and locks after.
- **Legs are solved exactly**, as two bones with a third segment riding on the lower one at its authored angle
  (`animation/leg.rs`). A leg posed straight bends about a hinge learnt from its clips, because rounding would flip the
  knee from frame to frame.
- **A leg that cannot be solved is refused**, by name in the cooker and again in `Locomotion::new`. The solver still
  accepts anything and leaves the leg as it was, because a clip can fold a sound leg flat and that must not stop a
  frame. All three use `Leg::solve_lengths`.

### The sole meets the ground, not the joint

A rig's foot joint is above its sole. `Body::joint_over` is the only place that turns a ground height into a joint
height. Measuring to the joint buried every hoof 7 cm, and a test rig whose joint was its sole hid it.

Four-legged bodies pitch and roll with the ground, taking 60% of its roll. Two-legged ones stay upright, since a
staggered pair of feet does not define a slope. When the ground is lower than a leg can comfortably reach, the hips take
most of it. Letting the legs reach first made them straight poles going down a bank. A swinging foot aims for the ground
where it will land and rises before a step's edge, not at it.

### A two-legged stop finishes its last step

A walker can stop with both feet down and far apart, and neither the idle nor the reach test ever moves them. So a
standing two-legged body moves a misplaced foot to where the standing clip has it, one foot at a time, while the hips
shift over the other (`animation/body/settle.rs`). The goal is the clip's own stance, so a clip that stands staggered
keeps its stagger. If the body sets off mid-step, the raised foot carries on into the new gait. Four-legged bodies don't
do this, because four planted hooves already look right and drinking and lying down rely on them.

A body halted out of a run hurries through this. Its gait's clock stands still with it, so its raised leg would hang for
as long as its pace took to fall and the largest joint took to turn, which was over half a second. The pace falls sooner
from a run than from a walk, and the raised leg comes down within 0.3 s while the rest of the body takes longer.

### A body in the air draws its legs up

A gait holds the stride it left the ground with, or the idle plays, and each leg folds under the hips until the ground is
near. The knees then give by the speed it fell at, on a spring, so a drop from a height lands with weight. It needs no
jump clip.

### The rig maps names to clips

A rule writes `drink`, and the rig says which clip that is, whether it loops, and what follows it. No frame function
visits every entity to pick clips, and there is no animation graph to edit.

- An activity plays only while the body stands, and standing on the ground means the idle would play. A set with no idle,
  such as the hawk's, is cooked without complaint and plays activities only in the air or held. One given on the move
  starts when the body stops, and one that is playing ends when the body sets off or turns. Getting up is an activity
  too: the rule holds the body still until its timer ends.
- A clip played once gives way to the clip that follows it, or to the idle.
- A stance or activity the rig does not name is ignored: the default set plays.
- A scaled body takes scaled strides and changes gait at scaled speeds, so a hind drawn at 0.6 walks like a fawn.

### Cost follows the view

One pose serves every view of an animal, so it takes the richest tier any view asks for, mirrors and Sun layers
included. The choice is made before any joint is worked out. `Playback` makes the same gait decisions as a near body
with no joints, so a far animal is in the same gait at the same phase.

The cooker bakes every clip into a texture of joint matrices, and the vertex shader skins a far animal from it. A far
animal loses the lean, the ground, held feet, the look and the decay of a change. The rigid instance path in
`thrum-render` was not used, because it has no joints and its history has no gait. For 2,000 roe at 1280×720 on 14
December 2026, on a shared M3 Max, tiers cut uploads to an eighth, with 7.8 ms of processor time and 5.4 ms of drawing
at the 95th percentile.

### Skinning in the vertex shader

`SkinningPath::ComputeOnce` skins each animal once into a buffer that all views share. In two paired runs on an M3 Max
and in Chrome it did not beat skinning in every draw, so `has_recorded_win` (`skin/selection.rs`) returns false for
every device and the vertex shader is the default. `ForceComputeOnce` selects it for a new measurement. Both paths must
give the same picture and motion (`thrum-asset-gpu/tests/skinned_motion.rs`).

## From cooked clip to draw

| Source | Products |
|---|---|
| `name.thanim` | `name/skeleton`, `name/skin`, `name/clip` |
| `name.thloco`, beside its `.thanim` | `name/locomotion` |
| `name.thragdoll`, beside its `.thanim` | `name/ragdoll` |
| `name.face.gltf` or `.glb` | `name/skeleton`, `name/skin`, `name/face` |

- **One skeleton, one binding.** A skeleton's identity is the hash of its joint names, order, parents and rest pose.
  Skins, clips and sets carry it and are refused for any other. A refused replacement leaves the last good one drawing
  ([CONTENT-LOOP](../CONTENT-LOOP/DESIGN.md)).
- **Forward is +X and up is +Y.** A Z-up source is turned over and the cook report says so. It also counts skin weights
  dropped beyond four a vertex.
- **The cooker finds contacts** from each foot's height and speed, and the stride from how far planted feet travel. If
  it gets one wrong the foot locks in the air, so check the clip first, then set the contact in the source's `contacts`.
- **Motion vectors** need the same instance at the same tier in the last submitted main view. Otherwise the pixel is
  marked as having no past ([C07](../../design/CONTRACTS.md#c07-render-scene-views-and-temporal-data--v2-with-p4v3v4)).
  Far animals keep a past for each view, swapped on the graphics processor, so a skipped view does not lose it.

**The older way to pose.** `SkinnedPlacement::driven_by` takes clip times, a cross-fade and up to four `LimbReach` leg
targets from the scene, and updates poses beyond 32 m at 12 Hz. It is there for the one deer and one hawk by the proving
ground's river (`examples/v1-game/src/fauna.rs`). The deer walks to the bank, drinks, and goes to cover in rain and
after dark. The scene works out its strides, held hooves and slope by hand. Don't build on it: the newer deer and hawk
in `examples/v1-game/assets/forest-herd-source` pose with `moved_by` and none of that code, as the clearing's fauna take
shows. NPC's herd and flock (`examples/v1-game/src/wildlife/`) are not animated.

## Faces

`Face` (`animation/face.rs`) works out a head's surface. A clip gives named shape weights and joints, a caller may
`hold` any weight, each corrective takes the product of its drivers, the shapes' offsets are added, and the skin comes
last. That is glTF's order, so heads from the usual tools need no translation. A corrective can't be held or drive
another corrective.

`eval_head.py` in `examples/clearing` reads the same source with no engine code, and `tests/face_eval.rs` compares the
two. The cooker wants one mesh, whose rest pose is its bind pose, and no cubic keys. Join a head made of separate teeth
and eye meshes first.

## The ragdoll rig

A `.thragdoll` gives bones a capsule, box or sphere and a share of the mass, limited joints between them, and pairs that
don't collide. `RagdollMap` (`animation/ragdoll.rs`) turns a pose into the solids' placements and back, and lists joints
outside their limits. Bones with no solid keep the pose they are given. Nothing simulates one of these. A figure of the
SDK falls on limbs that the cook finds in its own skeleton
([how](../DYNAMICS-3D/DESIGN.md#somebody-who-falls-is-twelve-limbs-on-eleven-joints)): the world steps them,
`animation/fallen.rs` poses the skeleton where they are, `rise.rs` gets it up, and the change from one to the next is
inertialised like a change of gait.

## Numbers that must hold

| Rule | Where |
|---|---|
| 256 joints, 8 feet, legs of 2 or 3 segments, 8 look joints, 8,192 baked frames a rig | `thrum-asset/src/animation.rs`, `animation/locomotion.rs` |
| Contact: within 5 mm of the lowest foot, moving under 0.03 m/s up or down and, in a gait, 0.05 m/s forwards | `thrum-cook/src/locomotion.rs` |
| Gaits meet at the geometric mean of their speeds, or at the source's `band`, with 8% of hysteresis | `thrum-cook/src/locomotion.rs`, `HYSTERESIS` in `animation/body.rs` |
| A held foot moves under 1 mm | `thrum-animation/tests/footing.rs`, `tests/ground.rs` |
| No foot within 10 mm of the floor drifts 35 mm, held or not | `thrum-animation/tests/footing.rs` |
| Hips sink at most 30% of a leg, body pitch 0.5 rad, roll 0.3 rad, foot tilt 0.6 rad | `animation/ground.rs` |
| Near from bounds 160 pixels across, mid from 96, each with 10% of hysteresis | `Tier::select` in `animation/tiers.rs` |

Times and shares at the top of `body.rs`, `ground.rs` and `inertial.rs` were set by eye in the clearing. Watch it after
changing one: the tests catch slides and jumps, not stiffness.

## Before you change it

- **Both tiers run `Body::step`.** Anything that decides the clip or its phase goes outside its `POSE` branches.
  Otherwise an animal changes gait when its tier does. `thrum-animation/tests/tiers.rs` compares them
  only in steady straight travel.
- **A palette is reused while its `PoseKey` is the same** (`skin/draw.rs`). For a `moved_by` body that is the tick, the
  fraction and the tier, so anything else that alters a pose must join the key.
- **A skinning change touches three vertex paths**: near and mid, compute-once, and far. Each has a colour, a shadow and
  a masked shadow shader in `skin/`.
- **A new cooked field** goes through `LocomotionParts` and `LocomotionSet::open`. Changed cooked bytes need a new recipe
  version in `thrum-cook/src/cooker/identity.rs`, or a store keeps serving the old product.
- **Watch it move.** `examples/clearing/README.md` lists the shots, and the switches for the herd, animals and views.

## What was tried and failed

- *Swapping a leg's hold for a new one a few millimetres on, each time it overreached.* The feet crept. It now takes one
  short step.
- *Testing overreach exactly.* A clip that stands on straight legs tripped it by rounding, and the feet stepped on the
  spot. There is now 1% of slack.
- *Moving a swinging foot's target down over a riser with the usual easing.* The hoof cut through the step for two
  ticks. It now stays above the ground 70 ms ahead.
- *Changing gait the moment the speed asked.* Legs that were far apart had to cross, and the difference carried feet
  along the ground.
- *Fixing the knee flip of a restarting walker by timing alone.* The decaying difference carries the knee through
  straight, so the solver now measures from the rig's side of the hinge (`solve_about`).

## Known limits

- **A body seen late catches up in one frame.** Bodies advance only when something sees them. A placement first seen, or
  seen again after a long time, replays every tick it missed, from `start` if it is new. Near bodies do that with ground
  queries. The source must also answer for any tick since `start`, and for the one after the tick being shown.
- **All poses are worked out on the render thread**, one after another (`sample_skins` in
  `thrum-asset-gpu/src/draw.rs`).
- **A change of tier is not eased.** Held feet, slope, lean and look go or come back in one frame. `Playback` also skips
  the two-legged stop, so a walker that sets off mid-step is at another phase near than far until it next stands.
- **A glTF's gaits belong to the public SDK.** Its `Figure` walks a skinned model there
  ([the book](../../sdk/figures.md)), with a host that is told where each body was. An engine scene still lists its rigs in
  `CookedConfig::skinned`.
- **Speed has no direction.** A body moving backwards or sideways plays its forward gait and drags its feet until they
  step.
- **There is no way to say "this was a teleport".** The body is drawn sliding across for one tick. Its smoothed speed
  then keeps it in its fastest gait for up to about half a second, frozen mid-stride because it covers no ground.
- **Animated bodies are fixed when the scene is made.** `CookedConfig::skinned` is read once, so a game can't add or
  remove one while it runs.
- **Nothing flies.** A body in the air draws up its legs and lands, so a bird's rule names flap and glide itself.
- **Bounds come from the placement's own clips**, plus 0.42 m at unit scale, and not from the set's. Give the placement
  a clip that reaches as far as the set does.
- **An engine scene has no gesture over a gait and no footfall event.** A figure of the SDK has both
  ([the book](../../sdk/acting.md)): `animation/acts.rs` lays a clip, held arms, a look, an aim and a flinch over the pose
  that the feet are already fitted to, so a swing never moves a planted foot. `thrum-npc` carries gesture values that
  nothing here reads.
- **No hand reaches for a handle.** A reach belongs after the fit to the ground, from where the body really stands.
- **Nothing draws a face's shapes.**
- **A crouched stop still looks a little stiff.**

### Motion matching

It is not built. It suits people, for whom minutes of varied motion exist; a deer has a few loops, which is what a
locomotion set is for. The data decides it, and the licences were read on 10 December 2026. 100STYLE (CC BY 4.0) may be
used and passed on, though it is thin on sharp turns and stops from a run. Quaternius's free clips are CC0. CMU's set
has terms of its own, so the owner decides. LAFAN1, the Bandai Namco sets and AI4Animation's dog are non-commercial. No
set of a four-legged animal was found on terms Thrum accepts. The matcher will need to know where a body means to go,
which `Published` does not carry.
