# People and creatures
A person walks: [the book's page](../../sdk/figures.md) teaches the `Figure`, and the third-person template's hero is one. Part 1 is what that page
says next. Part 2 is for the builder.

# Part 1. What the page adds
It says how a person walks, jumps, rides and climbs, how the tool names clips, what a `.figure.ron` may say and how motion is borrowed. Still to
come in that file:
```ron
Figure(stances: { "SNEAKING": (idle: "Lurk", gaits: ["Creep"]) }, sockets: { "BACK": "spine_03" })
```
`Crouch_Idle` with `Crouch_Walk` or `Crouch_Fwd` becomes `art::person::CROUCHED` by name.

## Crouch, wave and roll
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
at once, except [in a crowd](../../sdk/multiplayer.md#a-crowd-is-too-much-to-play-ahead). For a swing that must answer at once there too, say it in the control function, with `level` and `tick` in one
[`Params`](../../sdk/rules.md#bundle-parameters-a-rule-needs) struct to make room for the figure.

| Call | What the figure does |
|---|---|
| `figure.play(clip, tick)` | Plays the clip once, on top of the walking: while the body moves, its legs walk. A wave, a swing, a reload. |
| `figure.perform(clip, tick)` | Plays it once with the whole body, however the body moves. A roll, a lunge, a vault, getting up. |
| `model.play(clip, tick)` | Plays it over and over with the whole body, until `model.rest()` gives the body back. Sitting, digging. |
| `model.play(clip.once(), tick)` | Plays it once and stays in its last pose until `model.rest()`. Dead. |

- One clip plays at a time, and a new one takes over smoothly. `figure.play` and `figure.perform` start again each time you call them, so a second
  shot kicks again. `model.play` may be called every tick, as without a figure. Each takes a clip's `.speed(1.5)`.
- With the last three the figure does not place its feet on the ground, so a body that slides or lies on a lift stays as it is. The place, and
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
A person whose clips are in another file [borrows them](../../sdk/figures.md#borrow-motion-from-another-file).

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
1. **Look at the game.** In `thrum mcp`, `figure` with an entity answers for the shown tick: the clip, its pace, and for each foot whether it is
   planted, how far it has slid, how far it is off the ground and why it was last let go. With `worst: 5` it gives the five worst steps of the last
   eight seconds, each with its tick.
2. **Go back to it.** Pause, give `time` the operation `rewind` with that tick, then step on and take pictures.

Birds do not fly yet.

# Part 2. Build notes

## What exists
| Piece | Where |
|---|---|
| One gait at a time, phase by distance, inertialised change, bend and lean, two-bone legs, stop settling | `crates/thrum-animation/src/body.rs`, `body/settle.rs`, `inertial.rs`, `leg.rs` |
| A foot held by its heel or its ball, whichever is lower, on the plane that each has under it | `body/sole.rs` |
| Longer and shorter steps, hips turned under the chest, backing and strafing | `body/stride.rs` |
| Leaving the ground, falling, landing and climbing | `body/air.rs` |
| A climb for a person whose files hold none, written from the idle | `crates/thrum-cook/src/figure/climb.rs` |
| Feet to the ground, hip drop, pitch and roll; a look chain with limits | `ground.rs`, asked through `Ground::probe(x, z, top)`; `look.rs` |
| The figure product: clips by name, legs, front, strides, contacts and matching phases from a glTF | `crates/thrum-cook/src/figure.rs`, over `locomotion.rs` and `rig.rs` |
| Names, `.figure.ron`, heel and ball from the skin, when each is down, clips in the air, what `thrum figure` prints | `figure/names.rs`, `file.rs`, `sole.rs`, `step.rs`, `air.rs`, `report.rs` |
| Motion from another file on the same skeleton | `crates/thrum-cook/src/rig/borrowed.rs` |
| `Figure` and what a test reads of it | `crates/thrum/src/frame/figure.rs` |
| The figure host, the queue of samples, the floor and the reader without a window | `crates/thrum/src/game/figures.rs` and `figures/host.rs` |
| What a figure stands on: the level, and the colliders of entities where each was at the last ticks | `figures/stage.rs` |
| Skinned copies in joints that the caller gives | `crates/thrum-asset-gpu/src/instances.rs`, `InstancePose::Joints` |
| Children drawn where their parent is drawn | `crates/thrum/src/frame/standing.rs` |
| The course that three people walk, turns from standing, a lift, a deck, a ladder and jumps, with no window | `tools/thrum-cli/tests/figures.rs`, `figures/people.rs`, `figures/turns.rs`, `figures/rides.rs`; the people are written by `tests/fixtures/people/people.py` |

## What is wrong or missing
1. **No file of a real pack has been walked yet.** [The two people in the tests](../../provenance/ANIMATION.md) have the traits of KayKit's and
   Quaternius's, and the page says what only the real ones can show.
2. **Clips that turn on the spot are found by name and nothing here has walked one.** `Turn_Left` and `Turn_Right` become `LoopRole::Turn`, as a
   deer's do. No person in the repository has such a clip.
3. **A clip played on the `Model` takes the whole body at once,** and gives it back at once: the body is posed by the renderer while it plays.
4. **A code reload starts each body again,** because it builds a new `TestGame` and the host is not handed over. So does a saved model whose gaits
   changed.
5. **A person that runs again within a second of stopping can trail both feet.** In one such start of nine they were more than 20 cm behind the body
   for a few pictures, because one was still far behind when it set off. From standing on both feet, whichever way it turns, one is under it.

Take the next free error code if T0626 is gone.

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
  saves carry nothing. Entities' colliders come from the page, without sensors, the figure's own family or other figures. A floor that is an
  entity is the deck; its two last places come from the page.
- **An unseen figure advances only its phase** (`Playback`), so a footstep behind the camera is still heard. When seen, its body is seeded from that
  phase, speed and place. This replaces the catch-up loop.
- **Forward or backward is chosen from the rules' facing against the travel, never from the drawn heading, and only as a gait starts from slow,** or
  once the two have been opposed for 0.35 s. So neither an instant reversal nor an eased one plays a backward step, and a character that backs away
  from standing does so at once. Between the two, the hips turn up to 60 degrees under an upright chest and the strides are aimed along the travel for
  the rest.
- **On a deck** `Body::ride` moves the body's state by what the deck went, at every tick, and only the rest counts as walking.

## Work in the cook and `thrum-animation`
- **Hands, head and look chain** come from names, then from shape, and join the figure product.
- **One clip layer.** For `play`, the lower body is the legs and every joint above them to the root, and it yields to a gait. The upper body is turned
  in body space, so a swaying hip does not tip the arm. `perform` and a clip on the `Model` take every joint and switch off foot locks and ground
  fitting. Look, aim and arm poses stay on over `play` and a looping clip, and are eased out for `perform` and a `once` clip. Every handover is
  inertialised. **Aim** is the look solver with a second chain, from the first spine joint to the chest.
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
| A crowd that walks in circles, release build on the Mac, with 1, 50 and 200 people of 67 joints | 14 µs, 0.65 ms and 2.6 ms a tick and picture | Slices 2 and 3, 24 December, processor time of the thread, load 20 to 40 |
| The same with people of 24 joints | 16 µs, 0.43 ms and 1.8 ms | The same |
| The same with the template's person and her cloak | 0.2 ms, 12 ms and 49 ms, nearly all of it the cloak | The same |
| All processor work of a picture in headless Chrome, 1, 50 and 200 people of 67 joints | 1.4, 3.3 and 6.1 ms | The same day, `thrum mcp`'s `host.wall_ns`, load 56 to 65 |
| The same with cloaks, which follow the bones on small figures | 1.7, 15.6 and 20.2 ms | The same day, load 45 to 55 |

A foot that stands asks for no ground, which is most of what a person cost before. The SDK builds no pose texture, so small figures use `MidPose` on
the processor. Mac, iPhone and Chrome run the same code and clips. The windowless match host carries `Figure` as data and loads no clips.

## Slices, each judged on the Mac and in Chrome by somebody who did not build it
1. **A person walks in the template.** Built.
2. **Feet that hold on anyone's clips.** Built, on people written with the traits of the packs. Left: a KayKit person on its separate motion files
   and Quaternius's own mannequin walk the same course and pass the same test.
3. **Jump, land, ride and climb.** Built.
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
  The name table fits them. Neither listing has a ladder climb, so the tool writes one, and `person.py` its own.
- **Mesh2Motion.** MIT code and CC0 art by its README. It also carries licence notes for single variations, so check each file. The rest, and why each
  is or is not usable, is in `docs/plans/ANIMATION/DESIGN.md`, mechanism 10.

No file was downloaded, so the table has not been checked on the real ones. Downloading them needs the owner's leave, and one used in a test
needs a line in `docs/provenance/ANIMATION.md`.

## Considered and dropped
- **A call in the walking rule that passes the move on.** The rule already has six parameters of the eight allowed. The floor under it says the same.
- **Motion matching now.** It suits a realistic person and is on the roadmap, but needs minutes of capture for one skeleton. It can come later as
  another source of the lower body, and nothing on the page changes.
- **A state machine or blend tree.** It hides state from an agent, and blending two gaits slides the planted foot.
- **A component on the held thing.** An attached part already is a hand, and only a part gives the rules a place to drop from.
- **Until a game asks:** hands on rungs and handles, ragdolls, faces, flight, two clips at once, tails and straps.
