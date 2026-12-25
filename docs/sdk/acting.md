# Have people wave, carry, aim and fall

A [`Figure`](figures.md) walks by itself. This chapter gives it things to do on the way: a wave, a crouch, a torch
in its hand, somebody to look at, a rifle to aim, a blow to take and a stair to fall down. Your rules say what it does.
The figure does it without a jump, and its feet stay where they stand.

The third-person template's person has a clip for each of these, except a rifle.

## Wave, crouch and roll

```rust
use thrum::prelude::*;

mod art;
use art::person;

#[derive(Actions)]
struct Acts {
    #[bind(Key::C, Pad::EAST)]
    crouch: Button,
    #[bind(Key::G, Pad::NORTH)]
    wave: Button,
}

fn act(mut people: Query<(&Player, &mut Figure)>, input: Inputs<Acts>, tick: Tick) {
    for (player, figure) in &mut people {
        let acts = input.of(*player);
        figure.stance = if acts.crouch.held { person::CROUCHED } else { Stance::UPRIGHT };
        if acts.wave.pressed {
            figure.play(person::WAVE, tick);
        }
    }
}
```

| Say | And the figure |
|---|---|
| `figure.play(clip, tick)` | Plays the clip once over its walk: the back, the head and the arms do it and the legs go on. A wave, a swing, a reload. |
| `figure.perform(clip, tick)` | Plays it once with the whole body, legs too. A roll, a lunge, a vault. |
| `figure.rest()` | Breaks off what either began. |
| `figure.stance = person::CROUCHED` | Stands and goes by that stance's own idle and gaits until you say `Stance::UPRIGHT`. |
| `model.play(clip, tick)` on its `Model` | Plays over and over with the whole body, or once and holds its end, until `model.rest()`. Sitting, digging, dead. |

- Call `play` and `perform` in the one tick where it happens. Each call starts the clip again. `figure.acts(tick)` says
  whether the last one is still going. Both take a clip's [`.speed(1.5)`](models.md#play-a-clip).
- **A clip decides nothing.** When a blow lands 0.3 seconds into a swing, start a `Timer` with it. The steps of a roll
  come from your rule too: the figure never moves its entity.
- **A stance needs an idle and a gait** with its word in their names: `Crouch_Idle` and `Crouch_Walk` make `CROUCHED`,
  `Idle_Torch` and `Walk_Torch` make `TORCH`. When the names say something else,
  [say it in the `.figure.ron`](figures.md#say-which-clip-is-which).

## Hold a torch

A hand is a part of the figure's prefab. What it holds is attached to that part:

```rust
use thrum::prelude::*;

mod art;
use art::person;

const HAND: Part = Part::new("hand");

prefabs! {
    const HERO: Prefab = "hero";
    const TORCH: Prefab = "torch";
}

fn prefabs(game: Game) -> Game {
    let hero = (Transform3d::ORIGIN, Model::new(art::PERSON), Figure::new());
    let light = Light3d::point(Color::rgb(1.0, 0.7, 0.4), 8.0);
    let torch = (Transform3d::ORIGIN, Model::new(art::TORCH), light);
    game.prefab(HERO, PrefabDef::new(hero).part(HAND, person::RIGHT_HAND))
        .prefab(TORCH, torch)
}

fn take(mut entities: Entities, mut figures: Query<&mut Figure>, hero: Entity, torch: Entity) {
    let hand = entities.part(hero, HAND);
    entities.attach(torch).to(hand).keep_local(Transform3d::ORIGIN);
    if let Some(figure) = figures.get_mut(hero) {
        figure.right_arm = Some(person::CARRY);
    }
}

fn throw(mut entities: Entities, mut figures: Query<&mut Figure>, hero: Entity, torch: Entity) {
    entities.detach(torch).keep_world();
    if let Some(figure) = figures.get_mut(hero) {
        figure.right_arm = None;
    }
}
```

- **The catalog has `RIGHT_HAND`, `LEFT_HAND` and `HEAD` for every person,** each a `Socket`, and one for every other
  place that [a `.figure.ron` names](figures.md#say-which-clip-is-which): a back, a belt, a saddle.
- **What it holds lies in the palm.** Its `-z` points the way the fingers do and its `y` the way the thumb does. Give
  `keep_local` another transform to change the grip.
- **`right_arm` and `left_arm` hold an arm in a clip's first pose** while the rest of the body walks, waves or crouches.
  Leave them at `None` for a thing that swings with the arm.
- **Everything on the thing goes with the hand,** in every picture: its lamp, its sound, its own parts. Whoever
  [carries a lamp](light3d.md#carry-a-lamp) throws no shadow of its light. On its way into
  the hand and out of it, it does not jump.
- **To your rules the hand is where it is while the figure stands,** whatever the arm does. So a thing that is let go
  falls from the height of a hand. Give it a [`Body3d`](bodies.md) in the same tick to throw it. Measure a sword's
  reach from who swings it.

## Look at who passes, and aim

```rust
use thrum::prelude::*;

mod art;
use art::soldier;

const PEOPLE: Layer = Layer::new("people");

#[derive(Component)]
struct Guard;

fn watch(space: Space3d, mut guards: Query<(Entity, &Transform3d, &mut Figure), With<Guard>>) {
    for (guard, at, figure) in &mut guards {
        let near = space.within(at.position, 8).on(PEOPLE);
        let passes = near.iter().find(|near| near.entity != guard);
        figure.look_at(passes.map(|near| near.entity));
    }
}

fn cover(mut guards: Query<&mut Figure, With<Guard>>, thief: Single<Entity, With<Player>>) {
    for figure in &mut guards {
        figure.right_arm = Some(soldier::AIM);
        figure.left_arm = Some(soldier::AIM);
        figure.aim_at(*thief);
    }
}
```

`look_at` turns the neck and the head as far as they go, 70 degrees to each side. It takes an entity, a point of the
world, or an `Option` of either, and `None` lets go. Another figure is looked in the face. What passes behind is watched
on the side it was on.

`aim_at` turns the back too, and with it the arms that are held in a pose. Give them a pose that points straight ahead.
With one clip on both arms, the left hand stays on what the right one holds. The aim reaches 70 degrees to each side:
turn the entity with `at.face(..)` for the rest.

## Take a blow

```rust
use thrum::prelude::*;

#[derive(Event)]
struct Hurt {
    who: Entity,
    push: Vec3,
}

fn hurt(blows: Events<Hurt>, mut shown: Shown<Model>) {
    for blow in blows.read() {
        shown.of(blow.who).flinch(blow.push);
    }
}
```

`flinch` bends the back the way the push went and lets it swing upright, over whatever else the figure does. 2 metres a
second is a slap and 6 a club. It belongs to the screen, like a flash, so call it in a frame function. A rule that
knocks somebody back moves the entity.

## Fall, and get up again

A `Ragdoll` beside the figure lets it fall. Its limbs come from the model's own skeleton:

```rust
use thrum::prelude::*;

mod art;
use art::person;

#[derive(Component)]
struct Walks {
    velocity: Vec3,
}

#[derive(Event)]
struct Blow {
    who: Entity,
    at: Vec3,
    push: Vec3,
}

fn guard() -> impl Spawn {
    let body = (Model::new(art::PERSON), Figure::new(), Ragdoll::new(person::LIMBS));
    (Transform3d::ORIGIN, body.0, body.1, body.2, Walks { velocity: Vec3::ZERO })
}

fn strike(blows: Events<Blow>, mut guards: Query<(&Walks, &mut Ragdoll)>) {
    for blow in blows.read() {
        if let Some((walks, body)) = guards.get_mut(blow.who) {
            body.fall(walks.velocity);
            body.push(blow.at, blow.push);
        }
    }
}

fn walk(mut guards: Query<(&mut Transform3d, &Walks, &mut Ragdoll)>, tick: Tick) {
    for (at, walks, body) in &mut guards {
        if body.is_up() {
            at.position += walks.velocity * tick.dt();
        } else if body.is_still() {
            body.rise();
        }
    }
}

fn yard(scene: &mut Scene) {
    scene.rules((walk, strike, physics3d::step));
}
```

- **`fall(velocity)`** hands the body to the physics step at the speed it walked, limbs and all. For half a second its
  muscles still curl it up, as somebody who is hit does. `Ragdoll::new(..).limp_after(0)` drops it like a cloth.
- **`push(at, impulse)`** strikes the limb nearest to a point, in newton seconds: 50 is a shove and 100 a kick. It works
  on one who is down already, and does nothing to one who stands and is not told to fall.
- **`rise()`** has it get up from its back or its front, however it lies, in `Ragdoll::RISE` seconds. It then faces the
  way it got up.
- **While it is not up, leave its walking be.** The step puts the entity on the ground under its hips. A `Walker3d`
  waits by itself, sees nothing and hears nothing, and goes on with its order once it is up.
- **It falls on what is there:** the level, crates, doors and other people, whom it pushes. A contact names the entity
  and not the limb. A `Body3d` of its own is out of the world until it is up, and comes back where it stands.
- **Its `Collider3d` stays upright over it.** So a shot that passes above it hits, and a guard sees it as if it stood.
  Put it on another layer meanwhile: `*shape = shape.on(if body.is_up() { PEOPLE } else { FALLEN })`.
- **What it held, it still holds.** Detach it in the tick of the fall and give it a `Body3d`, and it drops. A shield that
  has a `Body3d` on the arm stays at the height of the arm, and its owner falls over it: detach it, or take its `Body3d`
  off until its owner is up.
- **Somebody less than half a metre tall may twitch on and on.** Ask for `body.is_still() || body.seconds() > 5` where
  you wait for one of those.
- It is saved, rewound and replayed with everything else.
- **Forty can fall at once.** They cost the step 3 to 4 milliseconds of an M3 Max while they move, 7 in the worst tick
  when they fall in one tight heap, and nothing once they lie still. In a browser this has not been measured.

## Hear every step

`Footsteps` has each foot that came down since the last picture, and what it came down on:

```rust
use thrum::prelude::*;

mod art;
use art::{marks, sounds};

const STONE: Layer = Layer::new("stone");

fn steps(steps: Footsteps, mut audio: Audio, mut draw: Draw3d) {
    for step in steps.read() {
        let stone = step.under.layer == Some(STONE);
        let sound = if stone { sounds::CLICK } else { sounds::THUD };
        let loud = 0.2 + 0.1 * step.speed.f32() + 0.1 * step.fell.f32();
        audio.play(sound).at(step.place).volume(loud.min(1.0));
        if step.under.soil == Some(SoilAsset::MUD) {
            let print = draw.decal(marks::SHOE, step.place, step.normal);
            print.size(0.12).towards(step.facing);
        }
    }
}
```

`under` names the layer, the [soil](worlds.md) of a terrain and the entity where it is one. `speed` is how fast the
figure went, and `fell` how fast it came down when it lands from a jump. Each foot is told once, however many pictures a
second there are, and feet behind the camera are too. For a noise that guards hear, use
[`Noises3d`](minds.md#a-guard-who-looks-and-listens) in a rule.

## Find what went wrong

In a test, `game.screen().figure(entity)` says by `act` what the last picture had it doing, and
[`model_pose`](testing.md) of what it holds says where the hand is.

| What you see | Usual cause |
|---|---|
| It does nothing, and [T0626](errors.md) is in the terminal | The clip, the stance, the socket or the limbs are of another model. Use the constants of its own module. |
| It waves for ever, or stays at the start of the wave | A rule calls `play` in every tick. Call it where the wave begins. |
| Its legs slide while it acts | `perform` and `model.play` have the whole body. Use `figure.play` for what it does while it walks. |
| The arm does not hold its pose | A clip that moves that arm has it until the clip is over. |
| It aims past its target | The pose does not point straight ahead, or the target is more than 70 degrees to the side. |
| It falls through the floor or hangs in the air | The scene's rules lack `physics3d::step`, or the floor is only drawn: give it a layer. |
| It slides about while it lies | A rule goes on moving it. Ask `body.is_up()` first. |
