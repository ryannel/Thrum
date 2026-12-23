# Game feel in 3D
Part 1 is the book as it will read when this is built. Part 2 is for the builder. Paths and line numbers are those of commit `777a587cc`, under `crates/` unless they start with `docs/`. `kit3d`, `models3d`, `bodies3d` and `light3d` are the branches `vision/kit3d` and so on, which were being built when this was written.

# Part 1. The book: `docs/sdk/feel.md`, and a section for `sound.md`
# Make a 3D game feel good
A rule says what happened with an event. A frame function makes it felt: it kicks the camera, holds the gun, throws the smoke. All of that belongs to one screen and never changes play. Only the [hit stop](#stop-for-a-blow) is a rule's. [The last example](#a-whole-range) is a whole game, and the ones between use its names, such as `Walk`, `Gun`, `Shot` and `MUZZLE`.

## Kick the camera
```rust
use thrum::prelude::*;
#[derive(Event)] struct Shot { by: Player, gun: Entity, to: Vec3, wall: Option<Vec3>, hit: Option<Entity> }
fn range(scene: &mut Scene) { scene.each_frame(recoil); }
fn recoil(shots: Events<Shot>, me: Me, mut camera: Screen<Camera3d>) {
    for shot in shots.read() {
        if shot.by == me.player() { camera.kick(Kick::up(1.5).side_between(-0.4, 0.4).back(0.02)); }
    }
}
```
`Me` is this screen's player: `me.player()`, and `me.character()`, which is `None` while they have none.

A `Kick` jumps to its peak and settles by itself. `up`, `side` and `roll` are degrees, and a positive `side` or `roll` goes left. `shift`, `lift` and `back` are metres to the right, up and back. Any of them starts a kick, as `Kick::lift(-0.06)` for a landing, and the others add to it.

- `.lasting(seconds(0.5))` is how long it takes to settle, 0.25 seconds unless you say.
- `.bounce(0.3)` is how far it swings past, here 0.3 of its peak. It is 0.1 unless you say, and 0 for none.
- Kicks add up. Three quick shots climb higher than one, the same at 30 pictures a second as at 120. For a quick push with a slow rock, kick twice. The camera, and each model, keeps the last 16.

| To move the camera | Say | How long |
| --- | --- | --- |
| A shot, a landing, a blow | `camera.kick(Kick::up(2.0))` | Settles by itself, adds up |
| An explosion, an engine | `camera.shake(0.1)` | Dies away; the strongest one shows |
| A step, a breath, a lean | `camera.nudge(Kick::lift(0.01).roll(0.5))` | This picture, at its peak; several functions add up |
| A recoil that moves the aim | `camera.pitch` and `camera.yaw`, in degrees on top of the look | Until you change them |

The first three are only seen. `camera.ray(..)` and `camera.eye()` answer as if they were not there, so a shot goes where the player aims. For a recoil that the player must pull against, keep it in a component and add it in both places:
```rust
#[derive(Component, Default)] struct Recoil { climb: Num, toward: Vec3 }
#[derive(Default)] struct Climb(Spring);
fn aim(recoil: &mut Recoil, walk: &Walk, tick: Tick) { // A control rule of the character.
    recoil.toward = walk.look.lifted(Angle::degrees(recoil.climb)).direction(); // The way a shot flies.
    recoil.climb = (recoil.climb - tick.dt() * 6).max(0);
    if walk.fire.pressed { recoil.climb += num(2.0); }
}
fn climb(me: Me, recoils: Query<&Recoil>, mut shown: Screen<Climb>, mut camera: Screen<Camera3d>, frame: Frame) {
    if let Some(recoil) = recoils.get(me.character()) { camera.pitch = shown.0.toward(recoil.climb.f32(), seconds(0.06), frame); }
}
```
A `Spring` moves a number of your own to a target without a jump, the same at any picture rate, and is there after the time you give. Here it turns the rule's steps into a smooth climb. `spring.bounce = 0.2` makes it swing past. `lifted` stops short of straight up, as the camera does.

## Hold something in first person
```rust
fn hold(me: Me, guns: Query<(Entity, &Gun)>, mut shown: Shown<Model>) {
    for (entity, gun) in &guns {
        if gun.owner == me.player() { shown.of(entity).hold_at([0.14, -0.16, -0.45]); }
    }
}
```
`hold_at` shows an entity's model in front of the eye, its origin that many metres to the right, up and back, so ahead is negative. Say it every picture. The model's own ahead, `-z`, points ahead, whichever way the entity is turned in the world. Any model will do: a shape, a glTF gun, a pair of hands. Its children come with it, and so do its `Light3d` and its `Sound`: a held torch lights what the player looks at.

The entity itself stays where your rules put it, which is where other players see it. A clip a rule plays on it, such as a reload, shows in the hand too.

| After `hold_at(..)` | Unless you say | What it does |
| --- | --- | --- |
| `.turn([up, left, roll])` | none | Turns it in the hand, in degrees |
| `.fov(degrees)` | 50 | Its own field of view, so a wide view of the world does not stretch it |
| `.sway(amount)` | 1 | How much it lags a turn, breathes and swings with the steps. Say 0 for a dashboard or a helmet |
| `.pivot([right, up, back])` | its origin | The point of the model that turns, kicks and sway go about, such as the butt of a rifle |

`shown.of(gun).kick(Kick::back(0.05).up(4.0))` kicks one thing and leaves the camera and the other hand alone. It works on any model, held or not, so everyone sees the gun jump.

**Walls.** A held model never cuts into a wall while a quarter of its reach is free round the eye. A rifle that ends 1.2 metres away needs 0.3 metres, so give the character a radius of 0.35 and eyes 0.3 below the top of its collider. If the camera is inside your own character's model, say `shown.of(character).hide()`: what you hold still shows. A held model casts no shadow.

Raise it, aim down its sights and put it away with a `Spring`. Here a rule changes `InHand`, the old gun goes down and the new one comes up. Narrow `camera.fov` by the same `aim` to look closer:
```rust
#[derive(Component)] struct InHand(Entity); // On the character.
#[derive(LocalActions)] struct Sight { #[bind(Mouse::RIGHT, Pad::LEFT_TRIGGER)] aim: Button }
#[derive(Default)] struct Hand { gun: Option<Entity>, up: Spring, aim: Spring }
fn swap(me: Me, wanted: Query<&InHand>, guns: Query<(Entity, &Gun)>, keys: MyInput<Sight>, mut hand: Screen<Hand>, mut shown: Shown<Model>, frame: Frame) {
    let wanted = wanted.get(me.character()).map(|hand| hand.0);
    let ready = wanted == hand.gun;
    let up = hand.up.toward(if ready { 1.0 } else { 0.0 }, seconds(0.2), frame);
    if !ready && up < 0.03 { hand.gun = wanted; }
    let aim = hand.aim.toward(if ready && keys.aim.held { 1.0 } else { 0.0 }, seconds(0.12), frame);
    for (entity, _) in guns.iter().filter(|(_, gun)| gun.owner == me.player()) {
        if Some(entity) != hand.gun { shown.of(entity).hide(); continue; }
        shown.of(entity).hold_at([0.14 * (1.0 - aim), -0.56 + 0.4 * up + 0.05 * aim, -0.45]).sway(1.0 - 0.7 * aim);
    }
}
```
## Show a burst, a stream and a flash of light
`Draw3d` is [`Draw2d`](../../sdk/effects.md) with a depth to it. `burst` throws particles once, `emit` keeps a stream going while you ask, `light` draws a light that is no entity, and `lasting`, `color`, `scale`, `rate` and `key` mean what they mean there.
```rust
fn flash(shots: Events<Shot>, mut draw: Draw3d) {
    for shot in shots.read() {
        let muzzle = Spot3d::on(shot.gun, MUZZLE);
        draw.burst(SMOKE, muzzle);
        draw.light(Light3d::point(Color::rgb(1.0, 0.7, 0.4), 12).lumens(40_000), muzzle).lasting(seconds(0.05));
        if let Some(wall) = shot.wall { draw.burst(SMOKE, shot.to).toward(wall); }
    }
}
```
A place is a `Vec3`, a `[f32; 3]` such as `pose.position`, or `Spot3d::on(entity, [right, up, back])`: a point of that entity's model, where this picture shows it. For a held gun that is the muzzle on the screen. If the entity is gone, as a rocket is in the tick it bursts, it is the place where it last stood.

Particles and a `Light3d::cone` go ahead from a spot on an entity and up from a plain place, unless `.toward(direction)` says another way.

An effect is a file under `assets/effects/`, and saving it changes the running game. A 3D one says `Effect3d`:
```ron
Effect3d(
    look: Puff, count: 14, from: Sphere(0.03), life: (0.6, 1.4), speed: (1.0, 5.0), cone: 40.0, drag: 4.0,
    gravity: (0.0, 0.4, 0.0), size: [(0.0, 0.06), (1.0, 0.7)],
    color: [(0.0, (0.7, 0.7, 0.7, 0.5)), (1.0, (0.7, 0.7, 0.7, 0.0))],
)
```
- `look` is `Dot`, a soft dot; `Puff`, a ragged cloud of smoke or dust; or `Flame`. None needs any art. `sprite` draws a frame or a clip of a sheet instead, as in 2D.
- `from` is `Point`, `Sphere(radius)` or `Disc(radius)`. A wide `Disc` over the camera makes snow.
- `cone` is how wide they spread, in degrees from side to side. Leave it out for every direction.
- `size` is in metres. `stretch: 0.01` draws each particle as a streak as long as it flies in 0.01 seconds: a spark, a raindrop. `flat: true` lays it across its way in place of facing the camera: a ring on water.
- The scene's sky, Sun and lamps light a particle. `glow: 8.0` makes it shine by itself, eight times as bright as white paper in the same picture. A `Flame` glows at 8 unless you say.
- `follows: true` keeps the particles on their spot as it moves. On a held gun the flash should follow and the smoke stay behind.
- `count`, `rate`, `life`, `speed`, `spin`, `drag`, `gravity` and `color` are as in [a 2D effect](../../sdk/effects.md#play-particle-effects-from-files).

`.drift([1.0, 0.0, 0.2])` blows them along with the wind, in metres a second. They fade where they meet a surface, so smoke has no hard edge at a wall. A stream or trail on an entity's spot needs no `key`: each entity has its own.

## Draw tracers, trails, bullet holes and empty cases
```rust
#[derive(Component)] struct Rocket;
fn marks(shots: Events<Shot>, rockets: Query<Entity, With<Rocket>>, mut draw: Draw3d) {
    for shot in shots.read() {
        draw.tracer(Spot3d::on(shot.gun, MUZZLE), shot.to);
        if let Some(wall) = shot.wall { draw.decal(HOLE, shot.to, wall).size(0.08).on(shot.hit); }
        let case = Model::cylinder(0.006, 0.05).material(Material::metal(Color::GOLD));
        draw.model(case, Spot3d::on(shot.gun, [0.03, 0.03, 0.0])).thrown([1.8, 1.4, 0.3]).lasting(seconds(20));
    }
    for rocket in &rockets { draw.trail(Spot3d::on(rocket, [0.0, 0.0, 0.4])).width(0.12).lasting(seconds(0.6)); }
}
```
| Call | Draws | Unless you say |
| --- | --- | --- |
| `tracer(from, to)` | A bright streak that flies once | `.speed(300.0)`, `.length(6.0)`, `.width(0.02)`, a warm `.color` |
| `trail(at)` | A ribbon behind a moving point, while you ask each picture | `.width(0.05)`, `.lasting(seconds(0.3))`, white |
| `line(from, to)` | A line for this picture: a laser, a rope | `.width(0.01)` |
| `decal(sprite, at, normal)` | A flat picture on whatever is there: a hole, a scorch, blood | `.size(0.2)`, `.turn(0.0)`, `.lasting(seconds(60))` |
| `model(model, at)` | A model that is no entity | This picture; it takes `lasting`, `scale` and `material` |

A tracer, a trail and a line glow with their colour. `trail(..).flat()` lies on the ground instead, lit as the ground is: a skid mark, a snail's track. A decal is lit too, and `.on(entity)` makes it move with what it hit and go when that goes. `.thrown([right, up, back])` tumbles a model from its spot at that many metres a second, and it stays where it first meets the level. All of this is for show, on this screen alone, and a player who joins later does not see it. What everyone must see, or what must push something, is an entity.

A scene holds 4,096 particles, or what `scene.max_particles(..)` says, and no more are born past that. It holds 256 decals, 64 drawn models and 2,048 trail points, where the oldest gives way. A picture shows 8 lights from `draw.light` on top of the scene's own lamps, the strongest first.

## Stop for a blow
A few still moments make a blow land. The rule that knows it landed asks for them:
```rust
#[derive(Component)] struct Hammer { landed: bool }
fn strike(hammer: &mut Hammer, mut stop: HitStop) {
    if std::mem::take(&mut hammer.landed) { stop.hold(seconds(0.06)); }
}
```
From the next tick the scene's rules wait, and everything they move stands still, with `frame.in_scene()` and every timer. The camera, particles, sound and interface go on. A button pressed meanwhile counts when the rules go on. The longest hold asked for wins, and none lasts more than half a second.

It is part of the world, so it stops everybody. That suits one player, or several at one machine. In an online match the others would get it a round trip late, as a jerk: there, use `flash` and `kick` on the two who fight. The game says so in the terminal if a match holds.

## Look through a lens
```rust
#[derive(Event)] struct Blast;
fn alley(scene: &mut Scene) {
    scene.lens(Lens::clean().vignette(0.4).grain(0.4).fringe(0.3).bend(0.4));
    scene.each_frame(dazzle);
}
fn dazzle(blasts: Events<Blast>, mut lens: Screen<Lens>) {
    for _ in blasts.read() { lens.flash(2.0, seconds(0.4)); }
}
```
| Part | At 1 | What it does |
| --- | --- | --- |
| `vignette` | The corners are black | Darkens toward the edges |
| `grain` | Heavy film grain | New in each picture |
| `fringe` | Colours part by 1% at the corners | Red and blue edges |
| `bend` | A door viewer | Straight lines bow outward, and `camera.ray` bends with them |
| `exposure` | One stop: twice as bright | −1 is half as bright |

Each is also a field, as `lens.vignette = 0.8`. `lens.flash(stops, time)` is an exposure that dies away, and flashes add up. The interface stays straight and clean. A scene without `scene.lens` pays nothing, and a frame function that takes `Screen<Lens>` in one is refused at startup with T0218: *`dazzle` changes the lens, and this scene has none. Add `scene.lens(Lens::clean())`.*

## Check it in a test
```rust
#[test]
fn a_shot_marks_the_wall() -> Result {
    let mut game = Game::new("Range").scene(range).test()?;
    game.press(Walk::FIRE);
    game.step()?;
    game.screen().advance(seconds(0.02))?;
    assert_eq!(game.screen().decals().len(), 1);
    Ok(())
}
```
`screen().particles3d()`, `bursts3d()`, `lines3d()`, `lights3d()`, `lens()`, `camera3d()` and `model_pose(gun)` answer the same way. In `thrum mcp`, a picture lists a held model with the place and box it has on the screen, marked `held`.

## A whole range
```rust
use thrum::prelude::*;
const SOLID: Layer = Layer::new("solid");
const PEOPLE: Layer = Layer::new("people");
const SMOKE: EffectAsset = EffectAsset::new("effects/smoke"); // The file above.
const MUZZLE: [f32; 3] = [0.0, 0.02, -0.32]; // From the middle of the gun.
const HOLE: SpriteAsset = SpriteAsset::new("marks/hole");
const BANG: SoundAsset = SoundAsset::new("sounds/bang");
#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD, Pad::LEFT_STICK)] go: Stick,
    #[bind(Mouse::look(), Pad::RIGHT_STICK)] look: Aim,
    #[bind(Mouse::LEFT, Pad::RIGHT_TRIGGER)] fire: Button,
}
#[derive(Component)] struct Gun { owner: Player }
#[derive(Event)] struct Shot { by: Player, gun: Entity, to: Vec3, wall: Option<Vec3>, hit: Option<Entity> }
fn range(scene: &mut Scene) {
    scene.ground(Ground::flat().on(SOLID));
    scene.camera(Camera3d::eyes_of_my_character().look(Walk::LOOK).height(1.6).fov(70.0));
    scene.acoustics(Acoustics::valley());
    scene.on_enter(build);
    scene.players().spawn(|| (Transform3d::at(0, 0, 6), Collider3d::capsule(0.35, 1.9).standing().on(PEOPLE))).control(walk);
    scene.rules(shoot);
    scene.each_frame(hold);
    scene.each_frame(fire);
}
fn build(mut level: LevelMut3d, mut entities: Entities) {
    level.add(Model::cuboid(8, 3, 0.3).standing(), vec3(0, 0, -12), SOLID);
    let gun = Model::cuboid(0.05, 0.09, 0.6).material(Material::metal(Color::GREY));
    entities.spawn((Transform3d::ORIGIN, gun, Gun { owner: Player::FIRST }));
}
fn walk(at: &mut Transform3d, shape: &Collider3d, walk: &Walk, level: Level3d, tick: Tick) {
    let step = walk.look.walk(walk.go) * (tick.dt() * 4);
    at.follow(&level.move_shape(at.position, shape, step).on(SOLID));
}
fn shoot(guns: Query<(Entity, &Gun)>, people: Query<&Transform3d>, input: Inputs<Walk>, space: Space3d, mut shots: Emit<Shot>) {
    for (gun, &Gun { owner: by }) in &guns {
        let (Some(at), walk) = (people.of_player(by), input.of(by)) else { continue };
        if !walk.fire.pressed { continue; }
        let eye = at.position + Vec3::UP * num(1.6);
        let far = eye + walk.look.direction() * 100;
        let hit = space.ray(eye, far).on(SOLID).first_hit();
        let (to, wall) = hit.map_or((far, None), |hit| (hit.point, Some(hit.normal)));
        shots.send(Shot { by, gun, to, wall, hit: hit.and_then(|hit| hit.entity) });
    }
}
fn hold(me: Me, guns: Query<(Entity, &Gun)>, mut shown: Shown<Model>) {
    for (entity, gun) in &guns {
        if gun.owner == me.player() { shown.of(entity).hold_at([0.14, -0.16, -0.45]); }
    }
}
fn fire(shots: Events<Shot>, me: Me, mut camera: Screen<Camera3d>, mut shown: Shown<Model>, mut draw: Draw3d, mut audio: Audio) {
    for shot in shots.read() {
        let muzzle = Spot3d::on(shot.gun, MUZZLE);
        draw.burst(SMOKE, muzzle);
        draw.light(Light3d::point(Color::rgb(1.0, 0.7, 0.4), 12).lumens(40_000), muzzle).lasting(seconds(0.05));
        draw.tracer(muzzle, shot.to);
        if let Some(wall) = shot.wall { draw.decal(HOLE, shot.to, wall).size(0.08).on(shot.hit); }
        audio.play(BANG).at(muzzle).radius(600.0);
        shown.of(shot.gun).kick(Kick::back(0.05).up(4.0));
        if shot.by == me.player() { camera.kick(Kick::up(1.5)); }
    }
}
```

# For `sound.md`: Hear a 3D scene
```rust
use thrum::prelude::*;
const CLIFF: SoundAsset = SoundAsset::new("sounds/shot_far");
const STEPS: [SoundAsset; 2] = [SoundAsset::new("sounds/step_1"), SoundAsset::new("sounds/step_2")];
const ROCK: Layer = Layer::new("rock");
#[derive(Event)] struct Step { at: Vec3 }
#[derive(Event)] struct Bang;
#[derive(Component)] struct Door { open: bool }
fn quarry(scene: &mut Scene) {
    scene.acoustics(Acoustics::valley().walls(ROCK));
    scene.each_frame(noises);
}
fn noises(steps: Events<Step>, bangs: Events<Bang>, doors: Query<(Entity, &Door)>, mut shown: Shown<Sound>, mut audio: Audio) {
    for step in steps.read() { audio.play_any(&STEPS).at(step.at).radius(15.0).pitch_between(0.95, 1.05); }
    // A cliff 120 metres off answers as if from twice as far, 0.7 seconds later.
    for _ in bangs.read() { audio.play(CLIFF).at([90.0, 10.0, -222.0]).radius(900.0).muffled(0.0).travels(); }
    // Each door has the `Sound` of the machine behind it.
    for (entity, door) in &doors { shown.of(entity).muffled(if door.open { 0.0 } else { 0.7 }); }
}
```
In a 3D scene `at` takes the same places as `Draw3d`, and a `Sound` on an entity follows its `Transform3d`. The camera hears. Without a word from you a sound falls off with distance, comes from its side, loses treble as it gets farther away, and is muffled while the level stands in between.
- Every layer of the level muffles. `.walls(ROCK)` names the ones that do, so glass and hedges let sound through.
- `.muffled(0.7)`, on a play or a `Shown<Sound>`, takes the place of what the level says; 0 is clear. Use it for a door, a crate or anything else that is an entity, which the level does not know.
- `.travels()` makes a sound arrive late, as thunder does: 343 metres take a second. At most 128 wait at once.
- `play_any(&TAKES)` picks one of several recordings and never the same twice running.
- `Acoustics::valley()`, `room()`, `hall()` and `cave()` give the place its echo, and `open()` has none. `.echo(0.5)` makes it half as loud and `.size(metres)` moves the walls, up to 170. `Screen<Acoustics>` changes it as the player walks indoors. A scene that does not say `scene.acoustics` is open. For one known cliff, play its answer yourself, as above.

# Part 2. Build notes
## What exists
| Need | Today | Where |
| --- | --- | --- |
| Camera roll, near plane, `pitch`, `offset`, `shake` | Built. A shake is laid on after the frame functions; `ray` and `eye` come before it | `thrum/src/frame/camera3d.rs:69-130`, `:494`, `:578`, `:777`; `thrum/src/game/camera3d.rs:98-126` |
| A model moved for one picture | A placed row is not blended between ticks, and its motion runs from the last submitted picture of the same slot and generation | `thrum/src/frame/model.rs:229-287`; `thrum/src/game/play/hosted/solids.rs:355-420`; `thrum-render/src/synthetic/scene_apply.rs:258-314` |
| 2D particles | Closed form from birth, exact drag and gravity, streams by call site and key, limit, amount setting, live reload. Every place is `[f32; 2]` | `thrum/src/frame/particle.rs:510-1010` |
| Children under their parent; glTF models and clips; lamps | Being built: `stood`; `ModelInstances`; `Light3d`, `ScreenLights3d::gather`, 64 shown unless `Look::lamps` says | `kit3d` `thrum/src/game/models.rs`; `models3d` `hosted/props.rs`; `light3d` `frame/light3d.rs` |
| A pass over the opaque picture | `AfterOpaqueKind::Render` with depth sampled; writes colour, motion and reactive, before MetalFX or TAAU, in contribution order | `thrum-render/src/contribution/after_opaque.rs:7-60`; `docs/EFFECTS.md` |
| Sky light and Sun visibility for an effect | `environment_products`, `point_sun_visibility_shader` | `thrum-render/src/contribution.rs:444`, `:527` |
| Exposure in stops | `meter_daylight(view, compensation_ev, darkest)`; the SDK passes 0 | `thrum-app/src/device_picture.rs`; `solids.rs:462` |
| Placed sound | The mixer has 3D places and an oriented listener | `thrum-audio/src/spatial.rs`, `handle.rs:590-740` |
| Pause; who this screen is | Rules skip and `game_tick` stands still; `FrameContext::player`, which no argument shows | `thrum/src/runtime.rs:567-583`; `thrum/src/scene/program.rs:1762-1865`; `thrum/src/frame.rs:366` |

Missing: `Me`, a held model, kicks, springs, `Draw3d`, decals, a lens, hit stop, and all 3D sound in the SDK. `PlaySound::at` takes a `Vec2` (`thrum/src/sound.rs:449`), `Speaker::finish` visits `Transform2d` only (`:845`), and the listener comes from `Camera2d` (`thrum/src/game/screen.rs:1716`). `report_flat_drawing` (`:1738`) says "use `Draw3d`" from now on.

**Pages.** `effects.md`, `scenes3d.md` and `howto.md` link to `feel.md`; `errors.md` gets T0218, free today, or the next free code; `agent.md` gets `held`. The compile check gives every block a module of its own (`scripts/test_sdk_guides.py:492`). Nest a block that has no `use thrum::prelude::*;` inside the module of its page's last whole block, with `use super::*;`: then it sees `Gun`, `Shot` and the rest, and may define its own `hold`.

What River Gun patched or wrote by hand, against this design:

| River Gun | Here |
| --- | --- |
| `engine/camera.patch`: roll, near plane 0.02 m | Built; `hold_at` lowers the near plane itself |
| `engine/lens.patch`: bend 0.105, fringe 0.0045, vignette 0.42, grain 0.045 | `Lens`, slice 6 |
| `src/fx`: smoke, flame, sparks, drops, rings, a muzzle light made from depth; hulls in `src/game.rs` | `Draw3d`, slices 3, 4 and 9, with a real lamp |
| `src/gun.rs`, `rig.rs`: springs with damping 0.42 to 0.92 about the butt and the wrist | `Kick`, `Spring`, `bounce` and `.pivot`, slices 1 and 2. Its slip and cheek weld are its own numbers in `hold_at` and `.turn` |
| `src/audio.rs`: delay queue, takes, distance and echo baked into recordings, returns from named slopes at 112 to 540 m | Slices 5 and 7; the slopes are `.at(..).travels()` |
| `src/hero`: its own model pass; `engine/fit-bridge.sh` | `models3d`; a game on the public crate has no bridge |
## Order of one picture
1. `settle_before_frame`, then the frame functions, as today.
2. `finish_after_frame`: re-settle if the rig changed, then nudges, kicks and shake about the view's own axes. The view is final.
3. The pose of each held model in view axes, from `hold_at`, `turn`, sway and its kicks about its pivot; its children follow through `stood`.
4. Every `Spot3d` is resolved against the final view and poses. So it is kept as data, `At([f32; 3])` or `On(Entity, [f32; 3])`, and no call answers with a place. For an entity that is gone, `EntityWriter::submit` (`thrum/src/entity.rs:842`), which still sees the row, adds its last world place to the tick's entry in `EventRing`, so the place lives as long as the events that can name it. A spot with no answer draws nothing and prints a notice once.
5. `Draw3d` settles. Lights join `ScreenLights3d::gather`, and sound takes its places.
6. `frame`, `sample_rows` and `sample_local_lights` read the results, and the contribution's `encode_upload` copies the quads.
## A held model
In `Solids::rows` a held row goes last through one affine about the eye. With `R` the view's axes, and `w` and `h` the world's and the model's vertical fields of view: `k = tan(w/2) / tan(h/2)`, `s = 0.25 / max(k, 1)`, `A = R · diag(s·k, s·k, s) · Rᵀ`, `position' = eye + A · (position − eye)`, `basis' = A · basis`. Dividing by depth cancels `s`, so the picture is the one the model's field of view gives. No axis is longer than a quarter, so a point 1.2 m from the eye lands within 0.3 m of it at every field of view and place on the screen. [Unreal](https://dev.epicgames.com/documentation/en-us/unreal-engine/first-person-rendering) does the same. There is no second pass, camera or depth clear.
- **Normals** come from the basis before `A`, or a gun that is not turning would change its highlights as `camera.fov` zooms. `RenderRow` gets `with_normals(basis)`, and `set_basis` (`thrum-render/src/abi.rs:329`) uses it. The instances of `models3d` need the same.
- **Pose.** `ShownModel::hold_at` returns a `HeldModel` that edits the same `ModelDressing`. It replaces what `stood` finds for the entity, so neither its world turn nor a hidden parent counts. Children inherit the pose, the field of view and `A`. When the people chapter's `Held` is on the same entity, `hold_at` wins on this screen; that chapter must also put a model's `-z` ahead.
- **A new life.** A held row's generation is `life(..)` with one fixed bit pattern mixed in (`solids.rs`, `life`). Taking up, putting down and swapping are then cuts to the renderer, and the first picture has no smear.
- **Near plane.** While something is held it is `0.02 · s` metres, so what is 2 cm ahead in the hand still shows. The lamp grid's depth slices follow the near plane (`thrum-render/src/synthetic/cluster.rs:65`) and get a little thicker.
- **No shadow.** Add `RenderRow::without_shadow()`. `set_cast_width` (`thrum-render/src/synthetic/upload.rs:381`) then writes −1, which `shadow_rejects_width` (`records/shadow_view.wgsl:11`) refuses at every minimum, zero included. Keep a held row out of the ray structure too.
- **A spot on it** is not shrunk. Its point `(x, y, z)` in view axes becomes `(k·x, k·y, z)`, the world point seen at the same place on the screen. A particle that `follows` one goes through `A`, size included. The others are born into the world. `model_pose` gives the pose before `A`.
- **Its lamp and drawn lights** stand on the line from the eye to that spot, at most 0.3 m out, so a wall in front of the gun is lit and not passed. A cone shines along the held `-z`. In `light3d`, `shown()` places a lamp with `ModelDressing::place`; it takes the held pose here instead. **Its sound** comes from the spot and is never muffled by the level.
- **Sway**, first values: it trails the view's turn by a critically damped follow of 0.08 s, held to 4 degrees; it swings 8 mm sideways and 5 mm up over each 1.5 m walked; it breathes 2 mm at 0.25 Hz. The swing fades out above 1 m/s of climb or fall and from 8 to 12 m/s of travel. A camera cut resets it.
- **Occlusion.** The screen-space radius is `1/s` times too wide on a shrunken model. If the gun looks dirty, scale `frame.radius` in `synthetic/screen_occlusion.wgsl` by `depth / 0.5` for what is nearer than half a metre.
- **The tool.** `drawn_models` (`thrum/src/game/recording/trace/solids.rs`) writes `held: true`, the held pose, and `bounds` from the corners after `A`.
## Kicks and springs
Both are the exact answer of a damped oscillator, so they are functions of age and the picture rate cannot matter. A bounce `b` gives the damping `ζ = −ln b / √(π² + ln² b)`, and 1 for `b = 0`. A kick of peak `P` over `T` seconds is `P · n · e^(−ζωt) · sin(ω√(1−ζ²)·t)`, or `P · ωt · e^(1−ωt)` at `ζ = 1`, with `ωT = max(4/ζ, 7)` and `n` set so that the first peak is `P`. Checked by arithmetic: the swing past is `b`, and at `T` no more than 4% is left. It is dropped at `2T`. A `Spring { at, speed, bounce }` takes the exact step for a target that holds still during the picture, with `ωT = max(4/ζ, 5.8)`.

The camera and each `ModelDressing` keep `(Kick, start)` on the screen clock, as `flash_until` is kept. `side_between` stays a range in the value and `kick` draws it from a count that the camera or the dressing keeps, hashed as particle seeds are. Nudges are summed and cleared each picture. `yaw` joins `pitch` in the rig and in `same_rig` (`camera3d.rs:608`). `Aim::lifted` and the camera share one limit of 89 degrees, in place of 89.9 in `STEEPEST`.
## `Draw3d`
**One store.** `ScreenParticles` keeps `[f32; 3]` for origin, offset and velocity. 2D has a third axis of zero and keeps its own birth sampler, so its drawn values stay bit for bit. `Effect(..)` and `Effect3d(..)` files load into one catalogue. Air that moves at `w` changes the closed form to `x = w·t + (v − w)·a + g·b`, with the `a` and `b` of `evaluate`. An effect of the other kind plays nothing and prints: *effects/dust is a 2D effect. Write `Effect3d(..)` in its file to play it with `Draw3d`.* The entity of a `Spot3d` joins the stream's key.

**One contribution**, a new `thrum/src/game/play/hosted/drawn3d.rs`, last in the `SceneContributions` list, after clouds and water. Water writes depth, so what is under the surface is hidden, and nothing else in a 3D game is see-through: a glTF material that blends is cut out by the cook. Each quad takes the air's haze at its distance. One after-opaque `Render` pass samples depth, with two pipelines:
- *Decals* draw a box each, turned to the normal and 5 cm deep to each side. The pixel's place comes from depth. It is dropped outside the box, or where the surface found from depth leans more than 60 degrees from it. They blend over colour and leave motion and reactive alone. `on(entity)` carries the box with the shown pose. A decal fades in its last second. A foot that crosses the box wears the mark meanwhile.
- *Quads* draw every particle, streak, tracer, line and trail, premultiplied, so a glow is alpha zero and one pipeline does both. A record is 64 bytes: two ends, two widths, colour, light, look, seed. The CPU sorts quads far to near. `Puff` and `Flame` are noise in the shader.

A quad fades over a tenth of its size where it nears a surface, and over 0.3 m at the eye unless it is held. It writes reactive as its opacity, so TAAU and MetalFX do not smear it, and motion for streaks and `follows`. It is lit by the sky's diffuse light and one Sun visibility read, in the fragment stage as water does, plus the eight strongest lamps at the middle of its burst or stream, added on the CPU once for each burst and without shadows.

*Trails* add a point when the way has bent by 3 degrees, so a straight one stays cheap. Neighbours share their joint's side vector and meet without a gap. A flat one takes its width along the entity's own `x`, does not fade near surfaces, and shows where the opaque surface is at most 5 cm in front of it.

**Drawn lights** have 8 places of their own after the scene's, so a flash never puts out a room's lamp. The host prepares them with `asked.lamps` when a game takes `Draw3d`. **Drawn models** are instances in the list `models3d` writes each picture, or, for built-in shapes, 64 more rows in each of the pools of `Solids`. A thrown one finds its landing once, when thrown: eight level rays along its parabola. It then lies with its longest side along the surface.

**Sheets.** The 3D host loads none today. When a 3D game takes `Draw3d` and has sheets, the contribution loads them as the 2D host's scene does and batches quads by sheet in drawn order. A decal with no such sprite draws a soft dark spot, and a notice names the sprite.

**Linking.** `Draw3d`'s `FrameArgument::screen()` returns the function that makes the contribution, as `uses_sound` does for the mixer (`thrum/src/sound.rs:530`). A game where no frame function takes `Draw3d` links none of it. `docs/plans/PARTICLES/DESIGN.md`, not started, stays the home of tens of thousands on the GPU. Its rule is the same, a function of birth and age, so it can take over behind these calls.
## Lens
`Lens` is a screen value like `Sky`. `scene.lens` puts it in the definition with a function that lends the shader text, which is why `Screen<Lens>` alone is refused. `Screen<Acoustics>` without `scene.acoustics` is refused in the same way, by the same code.
- `exposure` and `flash` go to `meter_daylight`'s compensation. A flash falls straight to 0 in stops. Neither needs the lens shader.
- `vignette`, `fringe`, `bend` and `grain` go into the display pass that already runs. Both texts at `thrum-render/src/synthetic/display.rs:78-90` call one function for the scene's colour in place of their `textureLoad`, in `sdr_pixel` and `edr_fragment`. With no lens it is today's load, and a test holds the composed text to today's bytes. The lens variant adds a filtering sampler and a 32-byte uniform.
- The bend is River Gun's `(1 + b·r²)/(1 + b)` about the middle, with `r` 1 at a corner, so corners stay corners and no black shows; `b` is a quarter of `bend`. Fringe scales red and blue by ±1% times `fringe`. Light is multiplied by `1 − vignette · smoothstep(0.16, 1.05, r²)` before the tone curve. Grain adds up to ±10% times `grain` after it, on cells of 1.25 pixels, seeded by the picture's number, so a held or replayed picture repeats.
- `View` carries the bend its picture began with. `Camera3d::ray` applies it, and `View::pixel` (`camera3d.rs:183`), which tells the tool where a thing is on the screen, applies its inverse by four Newton steps. They land together, and a test sends a grid of points through both.
## Hit stop
`PauseState` gains `still: u16`, the ticks left. `HitStop::hold` is a request, as a scene change is. The end of the tick makes the record if there is none and keeps the longest, at most half a second. Today's one question splits in two:
- `paused()` stays the switch and the modals. The tick clock, sounds on entities, menus and device sampling read it, `drive.rs:269` included.
- `rules_wait()` is `paused() || still > 0`. The places that skip rules read it: `scene/program.rs:1602`, `:1794`, `:1939`, `:2142`, `:2157`, `:2323`; `scene/program/prediction.rs:92`; `game/multiplayer/prediction.rs:178`, which counts `still` down too. So does `game/screen.rs:425`, where `adjacent` decides whether `Frame` counts part of a tick: left on `paused()`, `in_scene`, timers and the shaders' scene time would run on and jump back at every tick of the hold. The world's clips in `models3d` sample the tick and `alpha`, and must hold in the same way.

So ticks go on, and each one that is not paused counts `still` down before the early return at `scene/program.rs:1804`. A waiting tick samples the devices and does not call `state.input.admit`. `presses` is a running count of two bits (`input.rs:567`), so the first running tick sees the presses of the whole hold; only four in half a second would read as none. Commands already wait for the next running tick (`scene/program.rs:1909`). `still` goes into the state image as tags 3 and 4 of the pause record (`runtime/image.rs:172`, `:355`), so older saves read as before, and digest, save, rewind, replay and late joiners have it. `even_when_paused` rules wait too. A screen in an online match prints the notice once when it first sees `still`.
## Sound
- **Places.** `PlaySound::at` takes `impl Into<SoundSpot>`: `Vec2`, `Vec3`, `[f32; 3]` or `Spot3d`. `EntityVoice.place` and `Surroundings.listener` become `[f32; 3]`; 2D fills z with zero and keeps its gains. `PlayedSound` and `SoundingEntity` gain `at3d` and `muffle`. The 3D listener is the view's eye, right and forward before kicks and shakes.
- **One filter for each voice**, plays and loops: a one-pole low-pass and a gain, glided as gains are. First values: the corner is `20 kHz · 40/(40 + d)`, so 10 kHz at 40 m and 3.3 kHz at 200 m; a muffle `m` multiplies the gain by `1 − 0.78·m` and moves the corner toward 800 Hz. A voice with neither skips it, so 2D and the reference digest do not change.
- **Walls.** `finish_sound` casts `Level3d::ray` (`thrum/src/level3d.rs:593`), on the layers of `.walls`, from the eye to 0.3 m short of the place, and sets `m` to 0 or 1, softened over 0.15 s. It stops short because a ray also counts a surface up to 1/64 m past its end (`thrum-sim3d/src/ray.rs:31`), and a footstep or a ricochet lies on a surface. A hit on a model or box that contains the place is passed by; a terrain is not, since a hill does hide what stands behind it. Within 0.3 m, or for a held thing, `m` is 0. At most 8 rays a picture for new plays, beyond which one starts clear, and 8 for loops, in turn. Once rules leave the frame thread these rays read the published level, as `kit3d`'s orbiting camera does.
- **Echo.** One stereo line of a second gives six early returns, and a four-line feedback network the tail. Every placed voice feeds it, so a menu click stays dry. The send falls as the square root of the direct gain, so a far shot is mostly echo. A preset is a size, a loudness, a tail and a treble loss; the first return comes at `2·size/343` seconds. A change fades over half a second.
- **Delete** `thrum-audio/src/rooms.rs`, `mix/rooms.rs` and `RoomConfig` in the same change. They muffle loops only and have four fixed taps, and only the crate's own tests, web module and listening-room example use them.
- **The rest.** `travels` waits in the speaker on the screen clock and dies with the scene. `play_any` keeps the last take of each call site. The mixer's default of 16 loops (`thrum-audio/src/types.rs:41`) becomes 48 in 3D: River Gun places over 40. The SDK leaves the mixer's Doppler off.
## Who owns what
| State | Owner | Lives |
| --- | --- | --- |
| Hit stop | The world, in `PauseState` | Until it runs out; saved, replayed, sent to joiners |
| Camera kicks, sway, lens, acoustics; a maker's `Spring` | The screen's values | Until a scene entry, as `Camera3d` (`thrum/src/game/screen.rs:26-45`) |
| Kicks on models, particles, trails, decals, drawn lights and models | `Looks`, on the screen clock | Until they die or a scene entry |
| This picture's quads and boxes; echo lines and filters | `drawn3d.rs`, in buffers sized at startup; the mix | One picture; until the acoustics change |
## What it costs
Nothing was measured for this design. A held model, a kick and a spot cost one row write each. Where there is no record, the builder takes one when the slice lands. `evidence/` is `.orchestrate/evidence/` in the main checkout.

| Part | Time | Memory |
| --- | --- | --- |
| Particles, CPU | Record, 2D, under load: 1,000, 4,096 and 16,384 settle in 0.11, 0.44 and 1.74 ms on the Mac and 0.2, 0.6 and 2.2 ms in Chrome (`evidence/RENDER-2D/WP17-review.md:71-76`). Estimate for 3D with its sort: up to twice that | 64 B × (4,096 + 2,048 + 1,024 others) = 459 KB |
| Particles, GPU | Set by blended pixels. Record: water's crest spray took 5.6 ms of a 21.8 ms frame (`docs/plans/PARTICLES/DESIGN.md:100`). The player's **Particle amount** is the lever | Nothing more |
| Decals; lens | No record. One depth read and one sprite read for each pixel a box covers; one filtered read in a pass that already runs, three with fringe | 256 × 96 B = 25 KB; 32 B |
| Sound | No record. The budget is a pull: 128 frames, 2.7 ms, in Chrome; 512, 10.7 ms, on the Mac (`evidence/AUDIO/planning-probe.md`) | Echo about 0.5 MB, only with acoustics |

All of it works on the Mac and in Chrome alike, on portable WebGPU: the quads need one storage buffer, one uniform, depth, one sheet and the lent sky products. Chrome has the slower settle, the smaller pull and no EDR. Headless tests see every value. iPhone runs the same Metal path, unproved.
## What must not break
- **Digest and replay.** Only hit stop touches the world. A test runs one recording with and without this chapter's frame functions and compares digests.
- **Rewind.** Going back to an earlier tick clears decals, trails, drawn models, kicks and waiting sounds, where `rewind` finds it (`thrum/src/frame.rs:717`). Particles live out their lives, as in 2D. A match's correction clears nothing.
- **Live reload and matches.** A saved effect file changes the next picture, living particles included, and a saved sheet changes decals. Predicted events play once, as now. A match with a hit stop stays in step, though it does not look good.
- **2D and size.** 2D particle values, the audio reference digest and the plain display shader stay as they are. A game that uses none of this ships none: look for the noise, lens and echo code in a built starter's Wasm.
## Slices
Each lands alone with its pages, compiled examples, tests and one proof, looked at on the Mac and in Chrome. 1 waits for `kit3d` and `models3d`, which change `solids.rs`, and 3 for `light3d`. 2, 3 and 4 follow 1. 5 to 8 need only `Spot3d`, and can run beside them.
1. **Held things and `Me`.** `hold_at` with `fov`, `turn` and `pivot`, children, lamp, near plane, no shadow, `Spot3d`, the tool's `held`. *Proof:* a film of a box gun 1.2 m long at the side of the picture as the character walks into a corner and turns, at `camera.fov` 50 and 90: nothing is cut and the gun keeps its size. Then it takes up a torch and lights a wall it touches. Tests hold every corner within 0.3 m of the eye, and no motion in the first held picture.
2. **Kicks.** `Kick`, `nudge`, `yaw`, `lifted`, `Spring`, sway. *Proof:* ten shots filmed at 30 and at 120 pictures a second climb and rock alike; a test holds the kicked views at equal times to 0.001 degrees, and one the swing past to `bounce`.
3. **Particles and drawn lights.** *Proof:* a muzzle flash, smoke and dust in a dim room with 64 lamps: the flash lights the smoke, no lamp goes out, no hard edge at the wall, clean while the camera turns. A test bursts a rocket in the tick that despawns it.
4. **Ribbons and decals.** *Proof:* a wall and a moving crate shot twenty times: holes stay on both, tracers leave the muzzle, a turning rocket's trail has no gaps, and a car's skid marks lie on a bumpy road.
5. **Placed 3D sound.** Places, listener, filter, `Acoustics::open()` with `.walls`, `.muffled`, `travels`, `play_any`. *Proof:* a recorded walk round a wall past a humming box, with each channel's level and treble plotted under it. Tests: a footstep on open ground and a ricochet in plain sight are clear, both behind a wall are not.
6. **Lens.** *Proof:* a brick wall and a horizon with each part at 0.4; a click under a bent crosshair hits what it covers.
7. **Echo**, and `rooms` deleted. *Proof:* one shot in the open, a valley, a room and a cave, four plots side by side; the valley's first return is when `size` says.
8. **Hit stop.** *Proof:* a hammer blow filmed at 120 pictures a second: the world holds, the sparks fly. Tests: `in_scene` is the same in every picture of a hold; a jump pressed during one is one jump; a save, a rewind, a replay and a late joiner in the middle of one agree.
9. **Drawn models.** *Proof:* thirty cases thrown over a step and a slope lie on them, and the digest is that of a run without them.
10. **The range.** The last example grown into a first-person range in its own folder, from the public crate: a glTF gun with a reload clip, sights, a second weapon, recoil, smoke, holes, cases, valley echo, lens. *Proof:* its film beside River Gun's, and River Gun's table above ticked row by row with no engine patch.
## Considered and dropped
- **A second camera and a cleared depth for held things.** It costs another pass, motion and history, and the gun loses the scene's light. Squeezing its depth range spoils every effect that reads depth.
- **One `Hand` that holds everything**: two hands, or a cab and a gun, need their own sway and kick. **A world component for the first-person view**: where a thing floats in one player's view is that screen's business, and `Held` serves everyone else.
- **Springs stepped at a fixed rate**, as River Gun has them: the exact answer needs no steps. **Shakes that add up** run away under automatic fire.
- **Decals in the forward pass's light clusters** would suit wet and rough marks better, but add bindings near the portable limits and a cost to every pixel.
- **Particles that bounce** (what must bounce is a `Body3d`), **GPU particles now** (4,096 cover this chapter), **an echo traced from the level** (a preset, one ray and a cliff said by hand give most of it).
- **Hit stop smoothed over a network**: a held world cannot arrive before its round trip. **Slow motion** asks what every timer, sound and match should do.
- **Focus, motion blur and eye adaptation** stay with POST-PROCESS. River Gun ships without them. Focus becomes `lens.focus` when that module has it.
