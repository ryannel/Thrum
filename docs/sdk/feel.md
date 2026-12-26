# Make a 3D game feel good

A rule says what happened with an event. A frame function makes it felt: it kicks the camera, holds the
gun and draws the flash, the smoke and the hole in the wall. All of that belongs to one screen and never
changes play, so a match, a replay and a save know nothing of it. Only [the hit stop](#stop-for-a-blow) is
a rule's.

`thrum new cloister --template first-person` starts with a thing in the hand and a kick for each throw.

## Kick the camera

```rust
use thrum::prelude::*;

#[derive(Event)]
struct Shot {
    by: Player,
}

fn range(scene: &mut Scene) {
    scene.camera(Camera3d::eyes_of_my_character().height(1.6));
    scene.each_frame(recoil);
}

fn recoil(shots: Events<Shot>, me: Me, mut camera: Screen<Camera3d>) {
    for shot in shots.read() {
        if shot.by == me.player() {
            camera.kick(Kick::up(1.5).side_between(-0.4, 0.4).back(0.02));
        }
    }
}
```

`Me` is this screen's player: `me.player()`, and `me.character()`, which is `None` while they have none.

A `Kick` jumps to its peak and settles by itself. `up`, `side` and `roll` are degrees, and a positive
`side` or `roll` goes left. `shift`, `lift` and `back` are metres to the right, up and back. Any of them
starts a kick, as `Kick::lift(-0.06)` for a landing, and the others add to it. `side_between` turns by
another angle in each kick.

- `.lasting(seconds(0.5))` is how long it takes to settle, 0.25 seconds unless you say.
- `.bounce(0.3)` is how far it swings past, here 0.3 of its peak. It is 0.1 unless you say, and 0 for none.
- Kicks add up. Three quick shots climb higher than one, the same at 30 pictures a second as at 120. For
  a quick push with a slow rock, kick twice. The camera, and each model, keeps the last 16.

| To move the camera | Say | How long |
|---|---|---|
| A shot, a landing, a blow | `camera.kick(Kick::up(2.0))` | Settles by itself, adds up |
| An explosion, an engine | `camera.shake(0.1)` | Dies away; the strongest one shows |
| A step, a breath, a lean | `camera.nudge(Kick::lift(0.01).roll(0.5))` | This picture, at its peak; several functions add up |
| A recoil that moves the aim | `camera.pitch` and `camera.yaw`, in degrees on top of the look | Until you change them |

The first three are only seen. `camera.ray(..)` and `camera.eye()` answer as if they were not there, so a
shot goes where the player aims.

## Make the player pull against a recoil

Keep that recoil in a component and add it in both places, the rule that aims and the camera that shows:

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Walk {
    #[bind(Mouse::look(), Pad::RIGHT_STICK)]
    look: Aim,
    #[bind(Mouse::LEFT, Pad::RIGHT_TRIGGER)]
    fire: Button,
}

/// How far the gun has climbed, in degrees, and the way a shot flies.
#[derive(Component, Default)]
struct Recoil {
    climb: Num,
    toward: Vec3,
}

#[derive(Default)]
struct Climb(Spring);

fn range(scene: &mut Scene) {
    scene.camera(Camera3d::eyes_of_my_character().look(Walk::LOOK).height(1.6));
    scene.players().spawn(|| (Transform3d::ORIGIN, Recoil::default())).control(aim);
    scene.each_frame(climb);
}

fn aim(recoil: &mut Recoil, walk: &Walk, tick: Tick) {
    recoil.toward = walk.look.lifted(Angle::degrees(recoil.climb)).direction();
    recoil.climb = (recoil.climb - tick.dt() * 6).max(0);
    if walk.fire.pressed {
        recoil.climb += num(2.0);
    }
}

fn climb(
    me: Me,
    recoils: Query<&Recoil>,
    mut shown: Screen<Climb>,
    mut camera: Screen<Camera3d>,
    frame: Frame,
) {
    if let Some(recoil) = recoils.get(me.character()) {
        camera.pitch = shown.0.toward(recoil.climb.f32(), seconds(0.06), frame);
    }
}
```

A `Spring` moves a number of your own to a target without a jump, the same at any picture rate, and is
there after the time you give. Here it turns the rule's steps into a smooth climb. `Spring::at(70.0)`
starts one elsewhere than at zero, `value()` reads it, and `spring.bounce = 0.2` makes it swing past.
`lifted` stops short of straight up, as the camera does.

## Stop for a blow

A few still moments make a blow land. The rule that knows it landed asks for them:

```rust
use thrum::prelude::*;

const SPARKS: EffectAsset = EffectAsset::new("effects/sparks");

#[derive(Component)]
struct Hammer {
    landed: bool,
}

#[derive(Event)]
struct Struck {
    at: Vec3,
}

fn forge(scene: &mut Scene) {
    scene.rules(strike);
    scene.each_frame(sparks);
}

fn strike(hammer: &mut Hammer, at: &Transform3d, mut stop: HitStop, mut struck: Emit<Struck>) {
    if std::mem::take(&mut hammer.landed) {
        stop.hold(seconds(0.06));
        struck.send(Struck { at: at.position });
    }
}

fn sparks(struck: Events<Struck>, mut draw: Draw3d, mut camera: Screen<Camera3d>) {
    for blow in struck.read() {
        draw.burst(SPARKS, blow.at);
        camera.shake(0.03);
    }
}
```

From the next tick the scene's rules wait, and everything they move stands still, with `frame.in_scene()`
and every timer. The camera, the particles, the sound and the interface go on. The longest hold asked for wins,
and none lasts more than half a second. A hold ends with its scene, so a last blow that also wins the fight
leads straight on.

- A button pressed meanwhile counts when the rules go on. Its `presses` go up to 3: a fourth in one hold starts the
  count again at none.
- The sparks begin in the picture where the hammer is seen to land, at any rate of the screen. An event that
  [answers a button](rules.md#tell-later-rules-what-happened) shows at once instead.

| A blow | Hold for |
|---|---|
| A light hit, a parry | 0.03 to 0.05 seconds |
| A heavy hit, a kill | 0.06 to 0.12 |
| The last blow of a fight | up to 0.3 |

It is part of the world, so it stops everybody, and a save, a replay and a player who joins in the middle of
one have it too. That suits one player, or several at one machine. In an online match the others would get it
a round trip late, as a jerk: there, use `flash` and `kick` on the two who fight. The game says so in the
terminal if a match holds.

## Look through a lens

```rust
use thrum::prelude::*;

#[derive(Event)]
struct Blast;

fn alley(scene: &mut Scene) {
    scene.camera(Camera3d::eyes_of_my_character().height(1.6));
    scene.lens(Lens::clean().vignette(0.4).grain(0.4).fringe(0.3).bend(0.4));
    scene.each_frame(dazzle);
}

fn dazzle(blasts: Events<Blast>, mut lens: Screen<Lens>) {
    for _ in blasts.read() {
        lens.flash(2.0, seconds(0.4));
    }
}
```

| Part | At 1 | What it does |
|---|---|---|
| `vignette` | The corners are black | Darkens toward the edges |
| `grain` | Heavy film grain | New in each picture, and still in one shown again |
| `fringe` | Colours part by a hundredth at the corners | Red and blue edges |
| `bend` | A door viewer | Straight lines bow outward, and `camera.ray` bends with them |
| `exposure` | One stop: twice as bright | −1 is half as bright. It goes to 12 either way: at −4 a blink, at −12 black even at noon |

Each is also a field, as `lens.vignette = 0.8`, so a frame function can darken the edges as the player's
health falls. `lens.flash(stops, time)` is an exposure that dies away, and flashes add up. A player can turn
flashes down [in the menu](menus.md#give-the-game-its-options-menu). The interface lies in front of the lens and stays straight and clean.

- What the lens bends, a click bends with it: `camera.ray(pointer.position())` finds what is under the pointer.
- A bent picture brings its middle nearer, by a tenth at 0.4 and a quarter at 1. Widen `camera.fov` if that
  is too near.
- A scene without `scene.lens` pays nothing, and a `Screen<Lens>` in one is refused with T0218. Put in
  `Lens::clean()` for a lens that only a flash or a wound changes. That costs nothing until it does.

## Hold something in first person

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Gun {
    owner: Player,
}

fn hold(me: Me, guns: Query<(Entity, &Gun)>, mut shown: Shown<Model>) {
    for (entity, gun) in &guns {
        if gun.owner == me.player() {
            shown.of(entity).hold_at([0.14, -0.16, -0.45]);
        }
    }
}
```

`hold_at` shows an entity's model in front of the eye, its origin that many metres to the right, up and
back, so ahead is negative. Say it in every picture. The model's own ahead, `-z`, points ahead, whichever
way the entity is turned in the world. Any model will do: a shape, a glTF gun, a pair of hands. What is
attached to it comes along, and so do its `Light3d` and its `Sound`: a held torch lights what the player
looks at. Give its flame `Light3d::glow`, or the flame looks black beside its own light:
[Carry a lamp](light3d.md#carry-a-lamp) has the whole recipe.

The entity itself stays where your rules put it, which is where other players see it. A clip a rule plays
on it, such as a reload, shows in the hand too.

`hold_at` returns a `HeldModel` to say more:

| After `hold_at(..)` | Unless you say | What it does |
|---|---|---|
| `.turn([up, left, roll])` | none | Turns it in the hand, in degrees |
| `.fov(degrees)` | 50 | Its own field of view, so a wide view of the world does not stretch it |
| `.sway(amount)` | 1 | How much it lags a turn, breathes and swings with the steps. Say 0 for a dashboard or a helmet |
| `.pivot([right, up, back])` | its origin | The point of the model that turns, kicks and sway go about, such as the butt of a rifle |

`shown.of(gun).kick(Kick::back(0.05).up(4.0))` kicks one thing and leaves the camera and the other hand
alone. It works on any model, held or not, so everyone can see the gun jump.

**Walls.** A held model never cuts into a wall while a quarter of its reach is free round the eye. A rifle
that ends 1.2 metres away needs 0.3 metres, so give the character a radius of 0.35 and eyes 0.3 below the
top of its collider. If the camera is inside your own character's model, say
`shown.of(character).hide()`: what you hold still shows. A held model casts no shadow.

## Raise it, aim it and swap it

Raise a gun, aim down its sights and put it away with a `Spring`. Here a rule changes `InHand`, the old
gun goes down and the new one comes up. Narrow `camera.fov` by the same `aim` to look closer:

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Gun {
    owner: Player,
}

/// What a character has in its hand.
#[derive(Component)]
struct InHand(Entity);

#[derive(LocalActions)]
struct Sight {
    #[bind(Mouse::RIGHT, Pad::LEFT_TRIGGER)]
    aim: Button,
}

#[derive(Default)]
struct Hand {
    gun: Option<Entity>,
    up: Spring,
    aim: Spring,
}

fn swap(
    me: Me,
    wanted: Query<&InHand>,
    guns: Query<(Entity, &Gun)>,
    keys: MyInput<Sight>,
    mut hand: Screen<Hand>,
    mut shown: Shown<Model>,
    frame: Frame,
) {
    let wanted = wanted.get(me.character()).map(|hand| hand.0);
    let ready = wanted == hand.gun;
    let up = hand.up.toward(if ready { 1.0 } else { 0.0 }, seconds(0.2), frame);
    if !ready && up < 0.03 {
        hand.gun = wanted;
    }
    let sighting = ready && keys.aim.held;
    let aim = hand.aim.toward(if sighting { 1.0 } else { 0.0 }, seconds(0.12), frame);
    for (entity, _) in guns.iter().filter(|(_, gun)| gun.owner == me.player()) {
        if Some(entity) == hand.gun {
            let place = [0.14 * (1.0 - aim), -0.56 + 0.4 * up + 0.05 * aim, -0.45];
            shown.of(entity).hold_at(place).sway(1.0 - 0.7 * aim);
        } else {
            shown.of(entity).hide();
        }
    }
}
```

## Name a point of a model

`Spot3d::on(gun, [0.0, 0.02, -0.32])` is a point of the gun, in metres to its right, up and back from its
middle, wherever the picture has it: in the world or in the hand. A `Vec3` or three numbers, such as
`pose.position`, are a `Spot3d` too, a place in the world. If the entity is gone, as a rocket is in the
tick it bursts, the spot is where it last stood, for as long as a frame function can read that tick's
events.

What `Draw3d` draws takes a `Spot3d`, and so does [a sound's `at`](sound.md#hear-a-3d-scene).

## Show a burst, a stream and a flash of light

`Draw3d` is [`Draw2d`](effects.md) with a depth to it. `burst` throws particles once, `emit` keeps a
stream going while you ask in each picture, and `light` draws a light that is no entity:

```rust
use thrum::prelude::*;

const SMOKE: EffectAsset = EffectAsset::new("effects/smoke");
const DUST: EffectAsset = EffectAsset::new("effects/dust");
const EXHAUST: EffectAsset = EffectAsset::new("effects/exhaust");
const MUZZLE: [f32; 3] = [0.0, 0.02, -0.32];

#[derive(Component)]
struct Engine;

#[derive(Event)]
struct Shot {
    gun: Entity,
    to: Vec3,
    /// The way out of the wall it hit, from the ray's hit.
    wall: Option<Vec3>,
}

fn flash(shots: Events<Shot>, mut draw: Draw3d) {
    for shot in shots.read() {
        let muzzle = Spot3d::on(shot.gun, MUZZLE);
        draw.burst(SMOKE, muzzle);
        let warm = Color::rgb(1.0, 0.7, 0.4);
        draw.light(Light3d::point(warm, 9).lumens(2_500), muzzle).lasting(seconds(0.05));
        if let Some(wall) = shot.wall {
            draw.burst(DUST, shot.to).toward(wall);
        }
    }
}

fn engines(engines: Query<(Entity, &Pose3d), With<Engine>>, mut draw: Draw3d) {
    for (engine, pose) in &engines {
        let tail = Spot3d::on(engine, [0.0, 0.0, 1.2]);
        draw.emit(EXHAUST, tail).toward(-pose.rotation.forward());
    }
}
```

Particles and a `Light3d::cone` go ahead from a spot on an entity and up from a plain place, unless
`.toward(direction)` says another way. `burst` returns a `BurstDraw3d`, `emit` an `EmitDraw3d` and `light` a
`LightDraw3d`, whose `.color`, `.scale`, `.rate` and `.lasting` mean what they mean in 2D.
`.drift([1.0, 0.0, 0.2])` blows a burst or a stream along with the wind, in metres a second. When the wind
of a stream changes, the smoke in the air turns with it from where it is. A stream on an entity's spot
needs no `.key(..)`, because each entity has its own.

An effect is a file such as `assets/effects/smoke.effect.ron`, which `src/art.rs` names as
`art::effects::SMOKE`. Saving it changes the running game, the particles that already fly included. A 3D
one says `Effect3d`:

```ron
Effect3d(
    look: Puff, count: 14, from: Sphere(0.03), life: (0.6, 1.4), speed: (1.0, 5.0), cone: 40.0, drag: 4.0,
    gravity: (0.0, 0.4, 0.0), size: [(0.0, 0.06), (1.0, 0.7)],
    color: [(0.0, (0.7, 0.7, 0.7, 0.5)), (1.0, (0.7, 0.7, 0.7, 0.0))],
)
```

- `look` is `Dot`, a soft dot; `Puff`, a ragged cloud of smoke or dust; or `Flame`. None needs any art.
  `sprite` draws a frame or a clip of a sheet instead, as in 2D.
- `from` is `Point`, `Sphere(radius)` or `Disc(radius)`. A wide `Disc` over the camera makes snow.
- `cone` is how wide they spread, in degrees from side to side. Leave it out for every direction.
- `size` is in metres. `stretch: 0.01` draws each particle as a streak as long as it flies in 0.01
  seconds: a spark, a raindrop. `flat: true` lays it across its way in place of facing the camera: a ring
  on water.
- `glow: 8.0` makes it shine by itself, eight times as bright as white paper looks in the same picture. A
  `Flame` glows at 3 unless you say. The sky, the Sun, the lamps and the light that comes back from the
  walls light everything else, and smoke under a roof of the level does not get the light of the sky.
- `follows: true` keeps the particles on their spot as it moves. On a held gun the flash should follow
  and the smoke stay behind.
- `count`, `rate`, `life`, `speed`, `spin`, `drag`, `gravity` and `color` are as in
  [a 2D effect](effects.md#play-particle-effects-from-files), with a third number where there is a place.

Particles fade where they meet a surface, so smoke has no hard edge at a wall. A scene holds 4,096 of
them, or what `scene.max_particles(..)` says, and no more are born past that. What the camera does not
see is not drawn. The cost is in how much of the picture they cover, one over another: on an M3 Max at
1920 by 1080, 4,096 snowflakes took 0.4 ms of the GPU, and a column of 1,000 wide puffs 5 ms. Make thick
smoke from a few big puffs. A picture shows 8 lights from `draw.light` on top of the scene's own lamps, the
strongest first, and they throw no shadow.

## Draw tracers, trails and bullet holes

```rust
use thrum::prelude::*;

const HOLE: SpriteAsset = SpriteAsset::new("marks/hole");

#[derive(Component)]
struct Rocket;

#[derive(Component)]
struct Car;

#[derive(Event)]
struct Shot {
    gun: Entity,
    to: Vec3,
    wall: Option<Vec3>,
    hit: Option<Entity>,
}

fn marks(shots: Events<Shot>, rockets: Query<Entity, With<Rocket>>, mut draw: Draw3d) {
    for shot in shots.read() {
        draw.tracer(Spot3d::on(shot.gun, [0.0, 0.02, -0.32]), shot.to);
        if let Some(wall) = shot.wall {
            draw.decal(HOLE, shot.to, wall).size(0.08).on(shot.hit);
        }
    }
    for rocket in &rockets {
        let tail = Spot3d::on(rocket, [0.0, 0.0, 0.4]);
        draw.trail(tail).width(0.12).lasting(seconds(0.6));
    }
}

fn skid(cars: Query<Entity, With<Car>>, mut draw: Draw3d) {
    for car in &cars {
        for (wheel, side) in [(0, -0.7), (1, 0.7)] {
            draw.trail(Spot3d::on(car, [side, 0.0, 1.3]))
                .key(wheel)
                .flat()
                .width(0.2)
                .lasting(seconds(20))
                .color(Color::rgba(0.03, 0.03, 0.03, 0.8));
        }
    }
}
```

| Call | Draws | Unless you say |
|---|---|---|
| `tracer(from, to)` | A bright streak that flies once | `.speed(300.0)`, `.length(6.0)`, `.width(0.02)`, a warm `.color` |
| `trail(at)` | A ribbon behind a moving point, while you ask in each picture | `.width(0.05)`, `.lasting(seconds(0.3))`, white |
| `line(from, to)` | A straight line: a laser, a rope | `.width(0.01)`, white, for this picture |
| `decal(sprite, at, normal)` | A flat picture on whatever is there: a hole, a scorch, blood | `.size(0.2)`, `.turn(0.0)`, `.lasting(seconds(60))` |

They return a `TracerDraw`, a `TrailDraw`, a `LineDraw3d` and a `DecalDraw`, which a function of your own
can take to dress them.

- A tracer, a trail and a line glow with their colour. `trail(..).flat()` lies on the ground instead, lit
  as the ground is: a skid mark, a snail's track. It follows the bumps of the level within half a metre
  over or under its spot, and does not climb a wall.
- Two trails from one line of code on one entity each need their own `.key(..)`.
- A decal's `sprite` is a frame of [a sheet](sprites.md). `.on(entity)` takes an entity, or the `entity` of
  a ray's hit, which is `None` for the level. The decal then moves with what it hit and goes when that
  goes. Every decal fades in its last second.
- A screen keeps 256 decals and 2,048 bends of its trails, and the oldest gives way.

All of this is for show, on this screen alone, and a player who joins later does not see it. What everyone
must see, or what must push something, is an entity. Going back in time clears the decals and the trails.

## Check it in a test

`screen().model_pose(gun)`, `spot(..)`, `camera3d()`, `lens()` and `lights3d()` answer as the last picture had
them, kicks and flashes included: `lens().stops()` is how much brighter the lens made it. `bursts3d()`, `particles3d()`, `lines3d()` and `decals()` list what `Draw3d` drew, each
as a `DrawnBurst3d`, a `DrawnParticle3d`, a `DrawnLine3d` or a `DrawnDecal`. The `kind` of a line is a
`DrawnLineKind3d`: a tracer, a trail or a plain line.

```rust
use thrum::prelude::*;

#[derive(Event)]
struct Shot;

fn range(scene: &mut Scene) {
    scene.camera(Camera3d::looking_at([0.0, 1.6, 0.0], [0.0, 1.6, -5.0]));
    scene.on_enter(|mut shots: Emit<Shot>| shots.send(Shot));
    scene.each_frame(|shots: Events<Shot>, mut camera: Screen<Camera3d>, mut draw: Draw3d| {
        for _ in shots.read() {
            camera.kick(Kick::up(1.5));
            draw.decal(SpriteAsset::new("marks/hole"), [0.0, 1.6, -5.0], [0.0, 0.0, 1.0]);
        }
    });
}

#[test]
fn a_shot_lifts_the_view_for_a_moment_and_leaves_a_hole() -> Result {
    let mut game = Game::new("Range").scene(range).test()?;
    game.step()?;
    game.screen().advance(seconds(0.02))?;
    game.screen().advance(seconds(0.04))?;
    assert!(game.screen().camera3d().direction()[1] > 0.02);
    game.screen().advance(seconds(1))?;
    assert_eq!(game.screen().camera3d().direction()[1], 0.0);
    assert_eq!(game.screen().decals().len(), 1);
    Ok(())
}
```

In `thrum mcp`, [a trace](why.md) lists a held model with the place it has in the hand and the box it
has on the screen, marked `held`, and `effects`, `lines` and `decals` with what `Draw3d` drew and where it
is on the screen.
