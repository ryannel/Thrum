# People and creatures
A person walks: [the book's page](../../sdk/figures.md) teaches the `Figure`, and the third-person template's hero is one. Part 1 is what that page
says next. Part 2 is for the builder.

# Part 1. What the page adds
Facing: leave `at.face(go)` out and it walks sideways and backwards, which suits a character that aims. `Figure::new()` then stands on everything
solid but other figures, entities' colliders among them.

## Name the clips
Beside the idle and the gaits, the tool finds these by name:

| It becomes | Names it knows |
|---|---|
| Walking backwards | `Walk_Back`, `Walking_Backwards` |
| Turning on the spot | `Turn_Left`, `Turn_Right` |
| In the air | `Jump_Start`; then `Fall`, `Jump_Loop` or `Jump_Idle`; then `Land` or `Jump_Land` |
| Climbing | `Climb` |
| `art::person::CROUCHED` | `Crouch_Idle` with `Crouch_Walk` or `Crouch_Fwd` |

Without them it does as now: it tucks its legs in the air and steps round to turn.

When the names say something else, write `person.figure.ron` beside `person.glb`. Every field is optional.
```ron
Figure(idle: "Breathing", gaits: ["Stroll", "Hurry", "Dash"], back: "Retreat",
    turns: ("Pivot_L", "Pivot_R"), jump: "Leap", fall: "Airborne", land: "Touchdown", climb: "Ladder",
    stances: { "SNEAKING": (idle: "Lurk", gaits: ["Creep"]) }, sockets: { "BACK": "spine_03" })
```
`thrum figure person` prints what the tool found:
```text
person: 24 joints, 2 legs (thigh_l > calf_l > foot_l, thigh_r > calf_r > foot_r), looks with neck, head
clip      used as    seconds  speed     feet slide    note
Idle      idle       2.40     -         0 mm
Walk      gait       1.05     1.4 m/s   3 mm
Run       gait       0.66     4.3 m/s   41 mm         left foot slides at 0.12-0.18 s: it lands before the body reaches it
Wave      own clip   1.60     -         -
Not found: fall, land. The figure tucks its legs in the air and bends its knees as it lands.
```

## Crouch, wave, roll and climb
```rust
fn act(mut people: Query<(&Player, &mut Figure)>, input: Inputs<Walk>, tick: Tick) {
    for (player, figure) in &mut people {
        let walk = input.of(*player);
        figure.stance = if walk.crouch.held { art::person::CROUCHED } else { Stance::UPRIGHT };
        if walk.wave.pressed { figure.play(art::person::WAVE, tick); }
    }
}
```
`walk.crouch` and `walk.wave` are two more buttons, and the scene runs it with `scene.rules(act)`. In a match a player sees the answer to such a rule
after the trip to the host and back. For a swing that must answer at once, say it in the control function, with `level` and `tick` in one
[`Params`](../../sdk/rules.md#bundle-parameters-a-rule-needs) struct to make room for the figure.

| Call | What the figure does |
|---|---|
| `figure.play(clip, tick)` | Plays the clip once, on top of the walking: while the body moves, its legs walk. A wave, a swing, a reload. |
| `figure.perform(clip, tick)` | Plays it once with the whole body, however the body moves. A roll, a lunge, a vault, getting up. |
| `model.play(clip, tick)` | Plays it over and over with the whole body, until `model.rest()` gives the body back. Sitting, digging. |
| `model.play(clip.once(), tick)` | Plays it once and stays in its last pose until `model.rest()`. Dead. |
| `figure.climbing = true` | Plays the climb at the pace the body goes up or down, until you set it to `false`. |

- One clip plays at a time, and a new one takes over smoothly. `figure.play` and `figure.perform` start again each time you call them, so a second
  shot kicks again. `model.play` may be called every tick, as without a figure. Each takes a clip's `.speed(1.5)`.
- With the last four the figure does not place its feet on the ground, so a body that slides or lies on a lift stays as it is. The place, and
  every step of a roll, still come from your rule.
- **A clip decides nothing in the rules.** When a blow must land 0.3 seconds into a swing, start a `Timer` with it. `art::person::SWING.length()` is a
  clip's length, for a rule that must wait for its end.

A clip constant is a `ModelClip` and belongs to its model. To share one rule between two kinds of enemy, keep the clips in a component:
```rust
#[derive(Component)] struct Moves { swing: ModelClip, die: ModelClip }
const ORC: Moves = Moves { swing: art::orc::SWING, die: art::orc::DIE };
```
Their rules then say `figure.play(moves.swing, tick)` and `model.play(moves.die.once(), tick)`. A rule may give the entity another `Model` at any
time, and its new body walks on from there. A clip or a stance of the old model is then left out, with T0626 naming both models.

## Look and aim
```rust
#[derive(Component)] struct Guard;

fn notice(space: Space3d, mut guards: Query<(&Transform3d, &mut Figure), With<Guard>>) {
    for (at, figure) in &mut guards {
        let near = space.nearest(at.position).on(PEOPLE).within(8).first();
        figure.look_at(near.map(|person| person.entity));
    }
}
```
`figure.look_at(target)` turns the neck and head as far as they go. The target is an entity, a point, or an `Option` of either, and `None` lets go. A
figure that looks at another figure looks it in the face. When something passes behind it, the head waits on the side it was on. When the target is
despawned, the head comes back to the front. `figure.aim_at(target)` turns the chest too, and both arms with it. Give the arms a pose that points
straight ahead, as below. It reaches 70 degrees to each side; turn the body with `at.face` for the rest.

## Hold something
A hand is a named part of the figure's prefab, and a thing is held by attaching it there. The tool writes `RIGHT_HAND`, `LEFT_HAND` and `HEAD` for
every person, and each name under `sockets:` in the `.figure.ron`.
```rust
const HAND: Part = Part::new("hand");
prefabs! { const HERO: Prefab = "hero"; const TORCH: Prefab = "torch"; }

fn prefabs(game: Game) -> Game {
    let hero = (Transform3d::ORIGIN, Model::new(art::PERSON), Figure::new());
    let light = Light3d::point(Color::rgb(1.0, 0.7, 0.4), 8);
    let torch = (Transform3d::ORIGIN, Model::new(art::TORCH), light);
    game.prefab(HERO, PrefabDef::new(hero).part(HAND, art::person::RIGHT_HAND)).prefab(TORCH, torch)
}

fn take(mut entities: Entities, mut figures: Query<&mut Figure>, hero: Entity, torch: Entity) {
    let hand = entities.part(hero, HAND);
    entities.attach(torch).to(hand).keep_local(Transform3d::ORIGIN);
    if let Some(figure) = figures.get_mut(hero) { figure.right_arm = Some(art::person::CARRY); }
}

fn let_go(mut entities: Entities, torch: Entity) { entities.detach(torch).keep_world(); }
```
- The model's origin sits in the palm. `-z` points the way the fingers do and `y` toward the thumb, so a pistol and a sword both fit as they are. Give
  `keep_local` another transform to change the grip.
- `right_arm` and `left_arm` hold an arm in the pose of a clip while everything else walks. Leave them at `None` for a thing that hangs from a
  swinging arm, and set both for a rifle.
- Everything on the thing goes with the hand: its lamp, its sound, its effects and its own children.
- **To a rule the hand is where it is while the figure stands**, whatever the arm is doing. So a dropped torch falls from hand height, and the picture
  carries it over from where it was drawn. Measure a sword's reach from the holder.

The same parts let a person ride. With `sockets: { "SADDLE": "spine_02" }` on a deer, attach the rider to that part and say
`model.play(art::person::SIT, tick)` on the rider. A figure that is attached to something is carried, so it takes no steps. In first person your own
figure is in the way. Hide it with `shown.of(character).hide()` in a frame function, and hold the gun [in front of the
eye](../../sdk/feel.md#hold-something-in-first-person).

## Take a hit, and hear the steps
Both belong to the screen, like a flash, so they go in frame functions:
```rust
#[derive(Event)] struct Hurt { who: Entity, push: Vec3 }

fn hurt(hits: Events<Hurt>, mut shown: Shown<Model>) {
    for hit in hits.read() { shown.of(hit.who).flinch(hit.push); }
}

fn steps(steps: Footsteps, mut audio: Audio) {
    for step in steps.read() {
        audio.play(STEP).at(step.place).volume(0.3 + 0.1 * step.speed);
    }
}
```
`flinch` knocks the upper body the way the push points and lets it swing back. The push is in metres a second: a length of 1 is a slap and 4 folds a
person. `Footsteps` has each foot that landed since the last picture, with `who`, `place` and the `speed` of the body.

## Get motion you may ship
A model that comes with clips needs nothing more. **A model whose clips are in another file** borrows them. Both files need the same skeleton: the
same bone names, in the same rest pose. The size may differ. `clips:` lists what to ship besides the ones the figure walks with.
```ron
Figure(motion: ["../motion/Rig_Medium_General.glb", "../motion/Rig_Medium_MovementBasic.glb"], clips: ["PickUp"])
```
| Set | Good for | Terms |
|---|---|---|
| [Quaternius Universal Animation Library](https://quaternius.com/packs/universalanimationlibrary.html), free tiers | Everyday human movement, crouching, swords and pistols | CC0 |
| [KayKit](https://kaylousberg.itch.io/kaykit-character-animations) | Stylised people that share one skeleton | CC0 |
| [Mesh2Motion](https://github.com/Mesh2Motion/mesh2motion-app) | Putting a skeleton and clips on a mesh that has none | Tool MIT, its art CC0 |

Check the terms on the page on the day you download. Keep Mixamo's files out of a public repository. Most research capture sets forbid commercial use.
**With no motion at all, write it.** `assets/person.py` writes gaits from a few numbers. Its other clips become a few poses:
```python
WAVE = Poses(1.6, [(0.0, REST), (0.3, UP), (0.5, UP | OUT), (0.7, UP), (0.9, UP | OUT), (1.6, REST)])
```
For a realistic person use captured motion.

## When a step looks wrong
1. **Look at the clip.** `thrum figure person` gives each clip's speed, and where a foot slides in the clip itself.
2. **Look at the game.** In `thrum mcp`, `figure` with an entity answers for the shown tick: the clip, its pace, and for each foot whether it is
   planted, how far it has slid, how far it is off the ground and why it was last let go. With `worst: 5` it gives the five worst steps of the last
   eight seconds, each with its tick.
3. **Go back to it.** Pause, give `time` the operation `rewind` with that tick, then step on and take pictures.

A motion file with another skeleton is T0625 from `thrum check`, with the first bones that differ. Birds do not fly yet.

# Part 2. Build notes

## What exists
| Piece | Where |
|---|---|
| One gait at a time, phase by distance, inertialised change, bend and lean, foot lock, two-bone legs, stop settling, legs drawn up in the air | `crates/thrum-animation/src/body.rs`, `body/settle.rs`, `inertial.rs`, `leg.rs` |
| Feet to the ground, hip drop, pitch and roll; a look chain with limits | `ground.rs`, asked through `Ground::probe(x, z, top)`; `look.rs` |
| The figure product: clips by name, legs, front, strides, contacts and matching phases from a glTF | `crates/thrum-cook/src/figure.rs`, over `locomotion.rs` and `rig.rs` |
| `Figure` and what a test reads of it | `crates/thrum/src/frame/figure.rs` |
| The figure host, the queue of samples, the floor and the reader without a window | `crates/thrum/src/game/figures.rs` and `figures/host.rs` |
| Skinned copies in joints that the caller gives | `crates/thrum-asset-gpu/src/instances.rs`, `InstancePose::Joints` |
| Children drawn where their parent is drawn | `crates/thrum/src/frame/standing.rs` |
| The course the first slice passes, with no window | `tools/thrum-cli/tests/figures.rs` |

## What is wrong or missing
1. **The foot is one joint.** Contact is the ankle within 5 mm of its lowest height and under 5 cm/s (`locomotion.rs`), and the lock holds the
   ankle's place and turn. A person's heel lifts in the last third of a step, so a captured walk loses contact early and the toe skates. Our own
   scripts write clips that hide this. **This is the most important fix.** On steps it also lets a toe hang over an edge.
2. **A body stands on the level alone.** On an entity's collider it is in the air, and on one that moves its distance would count against the world.
3. **One leg solve rebuilds every joint twice** (`leg.rs`), and the look once for each joint (`look.rs`). Recompute only those below the one that
   changed.
4. **A clip played on the `Model` takes the whole body at once,** and gives it back at once: the body is posed by the renderer while it plays.
5. **A code reload starts each body again,** because it builds a new `TestGame` and the host is not handed over. So does a saved model whose gaits
   changed.

Take the next free error codes if T0625 or T0626 is gone.

## The shape
```text
rule (tick)              Transform3d, Figure, Model            world state, portable numbers
  commit                 -> one FigureSample for each figure   queued until the next picture
picture                  figures.advance(samples, level)       floats, this screen only
  frame functions        Shown<Model>: flinch, hide; Footsteps
  size in each view      Body::pose or MidPose                 joint matrices
  stood()                socket = drawn joint; children, lamps, sounds, effects compose from it
renderer                 ModelInstance { pose: joints }        skinned draw, shadows, motion vectors
```
- **`Figure` is one component.** It holds the layers it stands on. Added to it are `stance`, `climbing`, `right_arm`, `left_arm`, the look and aim
  targets, and the clip of `play` or `perform` with the tick it started. It holds nothing about the floor. A whole-body clip is the one `Model`
  already keeps (`Played`).
- **The figure finds its own floor.** At each new tick the host casts a short ray under the middle of the entity's collider, and sweeps the collider
  only where the ray finds nothing: at an edge and on a slope. A surface within 60 degrees of level is a floor. The walking rule, the network and
  saves carry nothing. Slice 3 adds entities' colliders from the page, without sensors, the figure's own family or other figures. A floor that is an
  entity is the deck; its two last places come from the page.
- **An unseen figure advances only its phase** (`Playback`), so a footstep behind the camera is still heard. When seen, its body is seeded from that
  phase, speed and place. This replaces the catch-up loop.
- **Forward or backward is chosen from the rules' facing against the travel, never from the drawn heading, and only as a gait starts from slow,** or
  once the two have been opposed for 0.35 s. So neither an instant reversal nor an eased one plays a backward step, and a character that backs away
  from standing does so at once. Between the two, the hips turn up to 60 degrees under an upright chest and the strides are aimed along the travel for
  the rest.
- **On a deck** the body runs in the deck's frame. `Body` gains one call that moves its state from one frame to another.

## Work in the cook and `thrum-animation`
- **Hands, head and look chain** come from names, then from shape, and join the figure product.
- **Rebuild the foot.** Each foot has a heel point and a toe point: the lowest vertices weighted to the foot and toe joints, or the joint's end where
  there is no skin. Contact is found for each from its height and speed, with hysteresis and thresholds that scale with the leg. The lock holds
  whichever point is down and lets the ankle turn about it as the clip does. A hoof is one point.
- **Air clips:** `jump` on take-off, `fall` while the height drops, and `land` only if the body then stands. The dip of the hips
  stays in every case. **Climb** is a gait whose phase follows height and that locks no hands or feet.
- **One clip layer.** For `play`, the lower body is the legs and every joint above them to the root, and it yields to a gait. The upper body is turned
  in body space, so a swaying hip does not tip the arm. `perform` and a clip on the `Model` take every joint and switch off foot locks and ground
  fitting. Look, aim and arm poses stay on over `play` and a looping clip, and are eased out for `perform` and a `once` clip. Every handover is
  inertialised. **Aim** is the look solver with a second chain, from the first spine joint to the chest.
- **Longer steps, not only faster ones.** Off a gait's own speed, the square root of the ratio scales the stride about the hips, and the same again
  scales the rate. Unreal calls this stride warping.
- **Borrowed motion** takes the turns from the file and the places from the model's own rest pose, with the hips' path scaled by leg length. Refuse a
  rest pose more than 5 degrees off. A file named under `motion:` is not made into a model.
- **A socket** is the type `Socket`: a joint and its place in the idle's first frame, at the file's own size. It is a component, and spawning it also
  adds that place as the `Transform3d`, so rules, `Space3d`, `Family::world3d` and `keep_world` need no change. `stood` puts the drawn joint in its
  place. When an entity's socket changes, the picture eases the difference away over 0.15 s.

## Who owns what
| State | Owner | Copied to others |
|---|---|---|
| Place, facing, stance, arms, targets, clips and start ticks | The world: `Transform3d`, `Figure`, `Model`, written by rules | Saves, matches, replays |
| Floor and deck, gait phase, foot locks, easing, springs, landings | The screen's figure host | No. Every screen has its own |
| Flinch, tint and hiding; joint matrices and those of the last picture | `Shown<Model>`; `ModelInstances` | No |
| Strides, contacts, legs, sockets | The cooked figure product | Ships with the model |

## What must not break
- **Replay and tests.** A body advances by samples, never by pictures. A figure that stays near and in view has the same pose at 60 and 120 pictures a
  second at one tick and fraction. One that comes into view is seeded then, so its feet depend on when it was first seen.
- **Rewind.** Nothing in the host is rewound. In a `dev` build it keeps the last 480 samples of each figure, about 40 KB, seeds a body 60 ticks before
  the tick asked for and advances it. Its feet stand close to where they stood, not exactly. The dev link rewinds only to a `mark` at most 120 ticks
  back (`game/recording/live.rs:82`); slice 5 lets it go to any tick the history holds.
- **Late joiners and restores** seed from the world. A running person arrives running, not always on the foot another screen shows. A body
  that is teleported (`state.cuts`) goes on there in the stride it was in, as its [cloak](../../sdk/cloth.md) does in its folds.
- **Live reload.** The host should be handed over with the world. A `.figure.ron` cooks beside the running one. If `src/art.rs` changed, because a
  length or a speed did, the old figure keeps drawing until the rules built with the new constants arrive, and both change between two frames.
  Phase carries over by role. A refused cook keeps the old figure.
- **A game without figures ships no host.** The asset catalogue installs it with `__figures!` when it has a model with gaits, and nothing else names
  it. What every 3D game does carry is the component itself, so that a `Figure` on a model that cannot walk is told with T0624: the exported
  first-person template's wasm grew by 88 KB, to 10.4 MB. Look there first if that size matters.
- **The clearing and the valley** keep their sets, `Animator` and looks. The new foot must leave a one-point foot as it is.

## Cost
Records are from `git show c719b002b^:docs/plans/ANIMATION/LOG.md` (11 and 14 December, M3 Max, 1280 by 720).

| What | Number | Source |
|---|---|---|
| Ground layer for two near deer, 17 joints and 4 legs each | 121 µs median, 203 µs p95, 24.1 ground queries a frame | WP2 rework, `7f4b2c648`, load 6 |
| The same two without it | 26 µs median, 36 µs p95 | WP2, `96b835c29`, load near 100 |
| So one near body | About 75 µs median and 120 µs p95 | Estimate: the two rows added and halved |
| 2,000 deer in all sizes, far ones from a pose texture | 7.8 ms processor p95, 5.4 ms graphics p95 | WP3.5, `6b0f43716` |
| Matrices for a person of 65 joints | 6.2 KB a picture | 96 bytes a joint for two poses, `instances/live.wgsl` |
| Clips of 65 joints | 78 KB a second, so 1.2 MB for 12 clips of 1.3 s | 40 bytes a joint a key at 30 a second |
| The template's near person, 22 joints, on open ground, release build on the Mac | 42 to 64 µs a picture, 5 to 12 of it finding the floor and 20 to 47 in 6 to 9 rays under the feet | Slice 1, 24 December, load 86 |
| The same in headless Chrome, as `thrum mcp` builds it | 356 µs a picture, 44 of it the floor and 145 in 9.5 rays | Slice 1, 24 December, load near 60 |
| The floor by sweeping the collider at every tick, before the ray | 42 to 89 µs on the Mac, 508 µs in Chrome | The same |

The rays are half the cost on both. Ask once for each foot as it lifts and keep the plane it lands on. The SDK builds no pose texture, so small
figures use `MidPose` on the processor. Slice 2 records 50 and 200 people on both targets, and the book then says how many are fine. Mac, iPhone and
Chrome run the same code and clips. The windowless match host carries `Figure` as data and loads no clips.

## Slices, each judged on the Mac and in Chrome by somebody who did not build it
1. **A person walks in the template.** Built.
2. **Feet that hold on anyone's clips.** Heel and toe, longer steps, backing and strafing, cheaper solving, `thrum figure`, borrowed motion. *Proof:*
   a KayKit person on its separate motion files and Quaternius's own mannequin walk the same course and pass the same test, and the cost of 1, 50 and
   200 is recorded.
3. **Jump, land, ride and climb.** *Proof:* a jump from a run and from standing, an idle person on a lift, a walking one on a moving deck, and a
   ladder.
4. **Do and hold.** `play`, `perform` and clips on the `Model`, stances, sockets, arms, `look_at`, `aim_at`, `flinch`, `Footsteps`. *Proof:* a person
   takes a torch past a guard, waves, rolls, is hit, drops the torch and dies on a lift. The guard's head follows, the lamp stays on the torch, and
   nothing jumps.
5. **Find the bad step.** The `figure` tool with `worst`, rewind to a tick. *Proof:* a planted fault in a clip is found, revisited at its tick and
   named by an agent using `thrum mcp` alone.
6. **A creature.** *Proof:* a deer in a glTF written by a script trots beside the person as an SDK `Figure` and carries a rider.

**Later, each with its own proof:** port the clearing and the valley, then delete `Animator`'s closures, `SkinnedPlacement::moved_by` and `driven_by`,
`LimbReach` and the `.thanim` and `.thloco` JSON; pack clips when a game's download hurts; fit motion between different skeletons.

## Motion sources, checked 23 December 2026
- **Quaternius.** CC0 on its page. A [listing of the free files](https://github.com/Sunghwan0112/spritecast) gives 42 clips in each of two libraries:
  `Idle_Loop`, `Walk_Loop`, `Jog_Fwd_Loop`, `Sprint_Loop`, `Jump_Start`, `Jump_Loop`, `Jump_Land`, `Crouch_Idle_Loop`, `Crouch_Fwd_Loop`,
  `Sitting_Idle_Loop`, `Roll`, `Death01`, `Sword_Attack`. The name table fits them.
- **KayKit.** CC0, with characters and motion in separate files on one skeleton, by [PlayCanvas's
  tutorial](https://github.com/playcanvas/developer-site/blob/main/docs/tutorials/importing-first-model-and-animation.md). Clips seen in a project
  that uses it: `Idle_A`, `Walking_A` to `_C`, `Running_A`, `Jump_Start`, `Jump_Idle`, `Jump_Land`, `Walking_Backwards`, `Dodge_Forward`, `Death_A`.
  The name table fits them. Neither listing has a ladder climb, so `person.py` writes that one.
- **Mesh2Motion.** MIT code and CC0 art by its README. It also carries licence notes for single variations, so check each file. The rest, and why each
  is or is not usable, is in `docs/plans/ANIMATION/DESIGN.md`, mechanism 10.

No file was downloaded, so slice 2 starts by checking the table on the real ones. Downloading them needs the owner's leave, and one used in a test
needs a line in `docs/provenance/ANIMATION.md`.

## Considered and dropped
- **A call in the walking rule that passes the move on.** The rule already has six parameters, the most allowed. The floor under it says the same.
- **Motion matching now.** It suits a realistic person and is on the roadmap, but needs minutes of capture for one skeleton. It can come later as
  another source of the lower body, and nothing on the page changes.
- **A state machine or blend tree.** It hides state from an agent, and blending two gaits slides the planted foot.
- **A component on the held thing.** An attached part already is a hand, and only a part gives the rules a place to drop from.
- **Until a game asks:** hands on rungs and handles, ragdolls, faces, flight, two clips at once, tails and straps.
