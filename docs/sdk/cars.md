# Drive a car

A `Car` is a component beside a [rigid body](bodies.md) that puts four wheels under it, with an engine, brakes and steering
that knows how far the tyres hold. It leans out of a bend, dips its nose as it brakes, slides when it is asked for too
much and comes back. A rule drives it, and `physics3d::step` moves it with the other bodies.

```rust
use thrum::prelude::*;

const ROAD: Layer = Layer::new("road");

#[derive(Actions)]
struct Drive {
    #[bind(Key::W, Pad::RIGHT_TRIGGER)]
    gas: Pull,
    #[bind(Key::S, Pad::LEFT_TRIGGER)]
    brake: Pull,
    #[bind(Keys::A_D, Pad::LEFT_STICK_X)]
    steer: Axis,
    #[bind(Key::Space, Pad::SOUTH)]
    slide: Button,
}

fn track(scene: &mut Scene) {
    scene.ground(Ground::flat().on(ROAD));
    scene.camera(Camera3d::chasing_my_character().distance(7.0).height(2.0));
    scene.players().spawn(racer).control(drive);
    scene.rules(physics3d::step);
}

fn racer(_: Joined) -> impl Spawn {
    let body = (Body3d::dynamic().mass(1200), Collider3d::cuboid(1.7, 0.7, 4), Model::cuboid(1.7, 0.7, 4));
    (Transform3d::at(0, 0.55, 0), body.0, body.1, body.2, Car::four_wheels(1.5, 2.6, 0.34))
}

fn drive(car: &mut Car, drive: &Drive) {
    car.drive(drive.gas, drive.brake, drive.steer);
    car.handbrake(drive.slide.held);
}
```

The wheels stand 1.5 metres apart and 2.6 from front to back, and have a radius of 0.34. Ahead is -Z. A `Pull` is an
[action](input.md#bind-keys-to-an-action) that goes from 0 to 1, by a trigger or a key.

- **Steering is a wish.** The car turns its wheels as far as they grip, so all of the stick is right at any speed. In a
  slide it steers against it by itself.
- **At a stand the brake backs up.** With nothing pressed the car rolls out and stays put, on a hill too.
- **Pull the handbrake in a bend** for a third of a second and the back comes round by some thirty degrees. Keep the gas
  down and the wheel over and it holds that for a second. Straighten the wheel and it comes back at once.
- **On its roof** it rolls back onto its wheels after two seconds.
- **It tows** a second car on a [`Ball3d`](joints.md) if a rule gives that a touch of gas, `trailer.drive(0.02, 0, 0)`. One
  that nobody asks for anything holds its brakes.

## Set what kind of car it is

| Setting | Out of the box |
|---|---|
| `.top_speed(70)` | 250 km/h. It pulls less the nearer it is to this, and has 95% of it after 18 s |
| `.to_hundred(seconds(4))` | 100 km/h, if the tyres can. For 2 s, add `.driven(Axle::BOTH)` and a grip of 2.2 |
| `.grip(1.6)` | Stops from 100 km/h in 22 m and bends in 25 m at 70. An old van is 0.8 (47 m, 49 m), ice 0.2 |
| `.keeps(0.8)` | The share of its grip a sliding tyre keeps. 0.95 comes straight sooner, 0.7 holds a long slide |
| `.steady(1)` | How much it helps: no wheel spins or locks, and a slide past 30° is caught. At 0 it spins round |
| `.travel(0.25)` | How far a wheel moves up and down. Twice as much takes a jump softly |
| `.clearance(0.2)` | The gap under the body |
| `.driven(Axle::REAR)`, `.gears(6)` | Which wheels pull. What `gear()` and `revs()` count |

A road that is slippery itself, as `ROAD.friction(0.02)` where the level takes its layer, takes grip from every car on it:
of all it had at 0.6, that leaves a fifth.

Start with `grip` and `to_hundred`, then `steady`: a player on keys wants 1, and one who likes a slide wants 0.5. A rule
may change a setting as the car goes. This one lets it slip on the grass and slows it there:

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Racer {
    off_the_road: bool,
}

fn grass(mut cars: Query<(&mut Car, &mut Body3d, &Racer)>) {
    for (car, body, racer) in &mut cars {
        *car = car.grip(if racer.off_the_road { 0.9 } else { 1.6 });
        if racer.off_the_road {
            let slows = body.velocity() * num(-0.35);
            body.accelerate(slows);
        }
    }
}
```

## Build the road

A car drives on whatever is solid: the ground, boxes, [terrain](levels3d.md), meshes, and other bodies, which it pushes back
on. It climbs a kerb and takes rolling ground without a tremble.

**Give dips and the feet of ramps a curve** with a radius in metres of at least the speed squared over 17: 100 m at 145
km/h, 400 m at 300. A sharp one is a wall. A crest needs the speed squared over 10, or the car leaves the ground.

That is a jump. Let the road rise by one in ten to a crest with a radius of 60 m and fall away nearly as steeply, and at 145
km/h the car flies for a second and comes down on the slope. In the air it points its nose along its flight.

Bank a bend by up to nine degrees and it is quicker and easier. A road 12 metres wide leaves room to slide.

## Show it

`Camera3d::chasing_my_character()` keeps behind the car. It eases the car's turn and nothing else, so the car does not run
away from it. In a slide it looks part of the way to where the car goes, so you see the car's side. Under the brakes the car
comes nearer, and with speed the view widens. `.distance(m)`, `.height(m)` and `.pitch(degrees)` place it, and
`.damping(seconds(0.25))` lets the car turn further before the camera follows. It goes by the car's own time, so a pause
holds the picture as it is.

Without a word the wheels are drawn by the engine, for the first 64 cars of a scene. `.wheel(Model::new(art::WHEEL))`
draws your own for any number, lying as `Model::cylinder` does, with its axle up. The car's own model stands with its middle at the entity, 0.55 m over the road for the
car above.

| Ask | For |
|---|---|
| `speed()` | Metres a second ahead. Times 3.6 for km/h |
| `gear()`, `revs()` | The dial, and the pitch of the engine's [sound](sound.md) |
| `drift()` | The degrees between where it points and where it goes. Some 180 as it backs up, so ask `speed()` too |
| `wheels()` | A `Wheel` for each: where it touches, on whom, its load in newtons and its slip. Past 1.2 it squeals |

```rust
use thrum::prelude::*;

#[derive(Event)]
struct Smoke {
    at: Vec3,
}

fn squeal(cars: Query<&Car>, mut smoke: Emit<Smoke>) {
    for wheel in cars.iter().flat_map(|car| car.wheels()) {
        if let Some(at) = wheel.touches.filter(|_| wheel.slip > 1.2) {
            smoke.send(Smoke { at });
        }
    }
}

fn dial(mut ui: Ui, me: Me, cars: Query<&Car>) {
    if let Some(car) = cars.get(me.character()) {
        ui.bottom_right(|ui| {
            ui.banner(format!("{:.0}", car.speed().f32() * 3.6));
            ui.bar(car.revs().f32());
        });
    }
}
```

## Drive it from a rule, and test it

`car.drive(gas, brake, steer)` in any rule drives a car with nobody in it. It counts for one step, so ask each tick.
A test pulls a trigger as a player does:

```rust
use thrum::prelude::*;

const ROAD: Layer = Layer::new("road");

#[derive(Actions)]
struct Drive {
    #[bind(Key::W, Pad::RIGHT_TRIGGER)]
    gas: Pull,
}

fn racer(_: Joined) -> impl Spawn {
    let body = (Body3d::dynamic().mass(1200), Collider3d::cuboid(1.7, 0.7, 4));
    (Transform3d::at(0, 0.55, 0), body.0, body.1, Car::four_wheels(1.5, 2.6, 0.34))
}

fn go(car: &mut Car, drive: &Drive) {
    car.drive(drive.gas, 0, 0);
}

fn game() -> Game {
    Game::new("Road").scene(|scene: &mut Scene| {
        scene.ground(Ground::flat().on(ROAD));
        scene.players().spawn(racer).control(go);
        scene.rules(physics3d::step);
    })
}

#[test]
fn it_is_at_a_hundred_in_four_seconds() -> Result {
    let mut game = game().test()?;
    game.step()?;
    game.screen().pad_axis(Pad::RIGHT_TRIGGER, 1.0);
    game.step_for(seconds(4.4))?;
    let car = game.find::<With<Car>>()[0];
    assert!(game.get::<Car>(car)?.speed() > 27);
    Ok(())
}
```

An agent drives through [`thrum mcp`](agent.md): `screen` with `{"triggers":[0,1],"left_stick":[-0.4,0],"ticks":6}` holds
a pad for a tenth of a second. The next request goes on from there, and `picture` with `show` of `["physics"]`
[draws each wheel's grip and load](joints.md#see-what-holds-what). `entity` with the `Car` reads them out, with what the last
tick `asked` of it.

## When it does not drive well

| What you see | What to change |
|---|---|
| It spins, or will not turn | Put `steady` back to 1. Brake before the bend, or raise `grip` |
| It slides wide with the gas down | Lift. The help keeps a wheel from spinning, not the car from going too fast |
| It hits its nose at the foot of a ramp, or is thrown | The road's curve is too tight for its speed |
| It crashes down from a jump | Let the road fall away where it lands, or raise `travel` |
| It falls over in a bend | It can only at `steady(0)`. Set its wheels further apart, or make its collider lower |
| It is refused with T0252 | It needs a dynamic `Body3d` and a `Collider3d` on its own entity, and sizes above zero. Before a rule makes the body kinematic, it takes the `Car` off |

The step keeps a car upright and fast, and it is an arcade car: there is no clutch, no fuel and no damage. A car costs about
12 µs a tick on the Mac. In a [match](multiplayer.md#what-answers-at-once) it answers its driver at once, on a guest's machine too.

[Doors, chains and cranes](joints.md)
