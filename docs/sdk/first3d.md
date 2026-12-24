# Put a 3D game together

This chapter makes a small game out of [a 3D scene](scenes3d.md) and [a level](levels3d.md): walk up some
steps and touch the lamp at the top. Two templates start further on, with sounds, a display and more to do:

| Template | What it is |
|---|---|
| `thrum new island --template 3d` | Seen from behind: climb an island, gather its embers and light the beacon. |
| `thrum new cloister --template first-person` | Seen through the eyes, with a lighter in the hand: throw sparks to light the lanterns of a courtyard. |

## The whole game

Make a folder with `thrum new yard`, and put these two files over the ones it has. `src/lib.rs` is what a
player sees, and the test. `src/rules.rs` is the world and everything that changes it, which
`rules_module!` declares:

```rust
// src/lib.rs
use thrum::prelude::*;

mod rules;

use rules::{GROUND, Walk, Won};

pub fn game() -> Game {
    Game::new("Yard")
        .add(rules_module!(crate::rules))
        .scene((rules::yard, screen))
}

fn screen(scene: &mut Scene) {
    scene.sky(Sky::clear().sun(18.0, 130.0));
    scene.ground(Ground::flat().on(GROUND).material(Color::hex(0x8a9a5b)));
    scene.camera(Camera3d::orbiting_my_character().look(Walk::LOOK).distance(6.0));
    scene.each_frame(display);
}

fn display(mut ui: Ui, won: Res<Won>) {
    if won.0 {
        ui.center(|ui| ui.title("The lamp is yours"));
    }
}

#[test]
fn walking_north_wins() -> Result {
    let mut game = game().test()?;
    game.steer(Walk::GO, Stick::UP);
    game.step_until(seconds(5), |game| Ok(game.resource::<Won>()?.0))?;
    game.screen().advance(seconds(0.02))?;
    assert!(game.screen().has_text("The lamp is yours"));
    Ok(())
}
```

```rust
// src/rules.rs
use thrum::prelude::*;

pub const GROUND: Layer = Layer::new("ground");
const LAMP: Vec3 = Vec3::lit(0.0, 1.8, -6.0);

#[derive(Actions)]
pub struct Walk {
    #[bind(Keys::WASD, Pad::LEFT_STICK, Touch::stick())]
    pub go: Stick,
    #[bind(Mouse::look(), Pad::RIGHT_STICK, Touch::look())]
    #[aim(pitch = -60.0..=30.0)]
    pub look: Aim,
}

#[derive(Component, Default)]
pub struct Walker {
    fall: Num,
}

#[derive(Resource, Default)]
pub struct Won(pub bool);

pub fn yard(scene: &mut Scene) {
    scene.resource(Won::default());
    scene.on_enter(build);
    scene.players().spawn(walker).control(walk);
    scene.rules(touch_the_lamp);
}

fn build(mut level: LevelMut3d) {
    for step in 1..=6 {
        let tread = Model::cuboid(3, num(0.3) * step, 0.6).standing();
        level.add(tread.material(Color::hex(0xd9b38c)), vec3(0, 0, num(-0.6) * step), GROUND);
    }
    let landing = Model::cuboid(5, 1.8, 4).standing().material(Color::hex(0xc4664a));
    level.add(landing, vec3(0, 0, -5.9), GROUND);
    let lamp = Model::sphere(0.3).material(Material::glowing(Color::GOLD));
    level.place(lamp, LAMP + Vec3::UP);
}

fn walker() -> impl Spawn {
    let body = Model::capsule(0.35, 1.7).standing().material(Color::hex(0x2f6f9f));
    (Transform3d::at(0, 0, 5), body, Collider3d::capsule(0.35, 1.7).standing(), Walker::default())
}

fn walk(
    at: &mut Transform3d,
    walker: &mut Walker,
    body: &Collider3d,
    walk: &Walk,
    level: Level3d,
    tick: Tick,
) {
    walker.fall -= tick.dt() * 20;
    let velocity = walk.look.walk(walk.go) * 5 + Vec3::UP * walker.fall;
    let moved = level.move_shape(at.position, body, velocity * tick.dt()).on(GROUND);
    at.follow(&moved);
    walker.fall = moved.slide(velocity).y;
}

fn touch_the_lamp(walkers: Query<&Transform3d, With<Walker>>, mut won: ResMut<Won>) {
    won.0 |= walkers.iter().any(|at| at.position.distance(LAMP) < 1);
}
```

`thrum check` compiles it and checks its rules, `cargo test` plays it, `thrum shot target/yard.png` takes its
picture and `thrum run` opens it.

## The level

What stands still goes in the level, and what moves is an entity. `level.add` takes a model, a place and a
layer, so a block is described once: it is drawn with its material, stops a walker and holds the camera
off. `level.remove` takes it out of all three. `level.place` is for what is only looked at, which the walker
and the camera go through, and `level.add_box` for a wall nobody sees.

A flight of steps is a row of standing blocks. A walk climbs a step of up to 0.3 m by itself, and a jump at
7 m/s under a gravity of 20 clears a block of 1.2 m.

## The move

`walk.look.walk(walk.go)` turns the push of a stick or of W, A, S and D into the way it means to somebody who
looks along `look`: up is ahead. It has no height in it, so looking down does not slow the walk.

`move_shape` slides along walls, climbs steps and stands on slopes. Keep what `slide` leaves of the velocity,
or a fall goes on growing under a character who stands.

To put a person in place of the capsule, give the walker a [`Figure`](figures.md), and call `at.face(way)`
instead of what follows: the figure turns by itself. To turn any other body the way it goes, ease its rotation toward `Rot3::facing(way)` whenever `way` is not zero:

```rust
use thrum::prelude::*;

fn turn(at: &mut Transform3d, way: Vec3) {
    if way != Vec3::ZERO {
        at.rotation = at.rotation.interpolate(Rot3::facing(way), 0.2);
    }
}
```

## The camera

`Camera3d::orbiting_my_character()` stands behind, and comes closer by itself while a wall or the ground is in
its way. For a first-person game change that one line to
`Camera3d::eyes_of_my_character().look(Walk::LOOK).height(1.6)` and leave the `Model` off the character, or the
player sees the inside of it. The rules stay as they are, because they read the look and not the camera.

## The light

The Sun does most of the work. From 10 to 25 degrees up it is warm and draws long shadows that show how high a
step is; at 60 it is a plain noon. Its compass bearing is measured from north, which is `-z`: a Sun at 180 is
behind a camera that looks north, and one at 90 or 270 lights a scene from the side, which shows its shapes
best. Give the ground and the blocks a few colours that differ in brightness, and keep the brightest for what
the player should find.

## The test

The test holds the stick up until the game is won. Nothing opens a window, so five seconds of walking take a
few milliseconds. To walk another way, steer the look as well:
`game.steer(Walk::LOOK, (Angle::degrees(90), Angle::ZERO))` turns left. To start somewhere else, put the
character there with `game.set(hero, Transform3d::at(0, 0, 2))`, where `hero` is
`game.character(Player::FIRST)?`. `game.level3d()` answers the questions a rule can ask, such as
`game.level3d().ground_height(0, -6)`.

To look at a test's world, run `thrum shot target/yard.png`, or give an agent the running game with
[`thrum mcp`](agent.md).

## When it does not look right

Nothing refuses these, because each can be what a game wants:

| What you see | What to look at |
|---|---|
| The character falls through the floor | The ground or the piece is on no layer, or not on the one `move_shape(..).on(..)` names: `Ground::flat().on(GROUND)`. |
| A block is drawn and the character walks through it | It was put in with `level.place`, or it is an entity. Use `level.add`. |
| The screen shows the inside of a shape | A first-person character has a `Model`. Leave it off, or hide it in a frame function with `shown.of(hero).hide()`. |
| W walks toward the camera or to one side | The rule uses `walk.go` as it is. Use `walk.look.walk(walk.go)`, and give the camera the same look with `.look(Walk::LOOK)`. |
| A step stops the character | It is higher than 0.3 m. Lower it, or set `.step_up(metres)` on the move. |
| The view stays where it is while the character walks off | The scene has no camera of its own. Add `scene.camera(Camera3d::orbiting_my_character().look(Walk::LOOK))`. |
| Everything is dark | The Sun is under the horizon or behind a wall. Raise it with `Sky::clear().sun(height, bearing)`. |
| The jump works now and then | The rule asks `moved.on_floor()` in the tick of the press. Start a `Timer` of 0.1 s on the floor and ask `timer.running(tick)`, as the templates do. |
