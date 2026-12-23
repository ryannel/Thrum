# Joints and vehicles
Part 1 is the book page `docs/sdk/joints.md` as it reads when the work is done. Part 2 is for the builder.

# Part 1. Doors, ropes, falls and things to drive
Everything here moves with the [rigid bodies](../../sdk/bodies.md) of a 3D scene, in the same rule, `physics3d::step`.
It is saved, rewound and replayed with the rest of the world, and it sleeps when nothing moves. You set an angle as an
`Angle`; one you read is a number of degrees, so that you can compare it.

## Hang a door
A joint is a component beside a body. This one hangs a door by its left edge, stops it at both ends and swings it shut:
```rust
use thrum::prelude::*;
const GROUND: Layer = Layer::new("ground");
#[derive(Component)] struct Door;
#[derive(Event)] struct Creak { door: Entity }
fn hall(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.on_enter(build);
    scene.rules((physics3d::step, listen));
}
fn build(mut entities: Entities) {
    let hinge = Hinge3d::new(vec3(-0.5, 0, 0), Vec3::UP)
        .stops(Angle::degrees(-100), Angle::degrees(100))
        .springs_to(Angle::ZERO, 0.5);
    let door = (Body3d::dynamic().mass(25), Collider3d::cuboid(1, 2, 0.05), Model::cuboid(1, 2, 0.05));
    entities.spawn((Transform3d::at(0, 1.02, 0), door.0, door.1, door.2, hinge, Door));
}
fn listen(doors: Query<(Entity, &Hinge3d), With<Door>>, mut creaks: Emit<Creak>) {
    for (door, hinge) in &doors {
        if hinge.degrees().abs() > 5 && hinge.speed().abs() > 0.1 { creaks.send(Creak { door }); }
    }
}
```
The point and the axis are the body's own. Where things stand when the joint is made is zero degrees, or zero metres.
Without `.to(..)` a joint holds on to the world, and with it to another body.

| Joint | Leaves free | Its own settings |
| --- | --- | --- |
| `Hinge3d::new(point, axis)` | Turning about the axis | `stops`, `springs_to` and `motor`, by angle |
| `Slide3d::new(point, axis)` | Moving along the axis: a lift, a drawer | The same, in metres |
| `Ball3d::new(point)` | Turning every way: a link, a tow hitch | `.along(axis)`, then `leans(most)`, `twists(most)` |
| `Weld3d::new()` | Nothing, until it breaks | |
| `Tether3d::new(point, length)` | All but going farther than `length` | `length()`, `set_length`, `taut()` |

- `.springs_to(rest, beats)` swings back that many times a second, at any weight. `.damped(0.2)` swings on longer.
- `.motor(most)` gives a hinge that many newton metres. A rule then says `turn_to(angle, speed)`, `turn_at(speed)` or
  `let_go()`, in turns a second. On a slide they are `move_to` and `move_at`, in metres and newtons.
- `.friction(0.02)` rubs as a pin two centimetres thick would. Out of the box it is one, so a chain comes to rest.
- Two joined bodies do not meet each other. `.touching()` makes them.
- An entity can have one joint of each kind. For more, give an entity with no body `Hinge3d::new(..).of(this).to(that)`.

## Build a chain, a crane and a drawbridge
```rust
use thrum::prelude::*;
#[derive(Component)] struct Jib;
#[derive(Component)] struct Bridge;
#[derive(Resource, Default)] struct Works { swing: Num, winch: Num, raised: bool }
fn build(mut entities: Entities) {
    // Twelve links, each hung on the one above it, and the first on the world.
    let mut above: Option<Entity> = None;
    for link in 0..12 {
        let (body, at) = (Body3d::dynamic().mass(2), Transform3d::at(6, num(5.0) - Num::from(link) * 0.2, 0));
        let hold = Ball3d::new(vec3(0, 0.1, 0)).to(above);
        above = Some(entities.spawn((at, body, Collider3d::capsule(0.03, 0.2), Model::capsule(0.03, 0.2), hold)));
    }
    // A crane: an arm that turns, and a hook on a line that is let out and pulled in.
    let arm = (Body3d::dynamic().mass(900), Collider3d::cuboid(0.4, 0.4, 10), Model::cuboid(0.4, 0.4, 10));
    let turning = Hinge3d::new(vec3(0, 0, 4), Vec3::UP).motor(20_000);
    let jib = entities.spawn((Transform3d::at(-6, 8, 0), arm.0, arm.1, arm.2, turning, Jib));
    let hook = (Body3d::dynamic().mass(80), Collider3d::sphere(0.25), Model::sphere(0.25));
    let line = Tether3d::new(vec3(0, 0.25, 0), 4).to_point(jib, vec3(0, 0, -5));
    entities.spawn((Transform3d::at(-6, 4, -5), hook.0, hook.1, hook.2, line));
    // Two tonnes of drawbridge, hinged at its near end.
    let deck = (Body3d::dynamic().mass(2000), Collider3d::cuboid(4, 0.3, 6), Model::cuboid(4, 0.3, 6));
    let hinge = Hinge3d::new(vec3(0, 0, 3), vec3(1, 0, 0)).stops(Angle::ZERO, Angle::degrees(80)).motor(90_000);
    entities.spawn((Transform3d::at(0, 0, -3), deck.0, deck.1, deck.2, hinge, Bridge));
}
fn work(works: Res<Works>, mut jibs: Query<&mut Hinge3d, With<Jib>>, mut lines: Query<&mut Tether3d>, tick: Tick) {
    for jib in &mut jibs { jib.turn_at(works.swing * 0.05); }
    for line in &mut lines { line.set_length((line.length() + works.winch * tick.dt()).clamp(1, 7)); }
}
fn raise(works: Res<Works>, mut bridges: Query<&mut Hinge3d, With<Bridge>>) {
    for hinge in &mut bridges { hinge.turn_to(Angle::degrees(if works.raised { 80 } else { 0 }), 0.02); }
}
```
Thirty links of a kilogram hold five tonnes without stretching. Crates on a hinged platform come to rest.

**A rope** is one entity: `Rope3d::new(length)` hangs from its `Transform3d`, falls over things, piles up and is drawn
as a rope. `.from(entity, point)` and `.to(entity, point)` tie its ends, `.thick(0.03)`, `.mass(4)` and `.material(..)`
say what it is, and `rope.cut(metres)` parts it. A `Tether3d` weighs nothing; draw it with `draw.line`.

## Let it break
```rust
use thrum::prelude::*;
#[derive(Event)] struct Snap { at: Vec3 }
fn lamp() -> impl Spawn {
    let hook = Ball3d::new(vec3(0, 0.4, 0)).breaks_at(1_500);
    (Transform3d::at(0, 4, 0), Body3d::dynamic().mass(12), Collider3d::sphere(0.4), Model::sphere(0.4), hook)
}
fn snap(broken: Events<Broke3d>, mut snaps: Emit<Snap>) {
    for joint in broken.read() { snaps.send(Snap { at: joint.point }); }
}
```
`joint.load()` is the pull a joint carries in newtons, 118 for this lamp at rest, and `joint.torque()` what it bears
against turning. Past `breaks_at` or `breaks_at_torque` it holds nothing, `broken()` is true and one `Broke3d` says
where. `mend()` holds again from where things stand then. Despawning either body breaks it too.

## Fall down and get up
`Ragdoll::new()` beside a rigged `Model` lets a character go limp. `thrum check` names a skeleton it cannot read.
```rust
use thrum::prelude::*;
mod art;
#[derive(Component)] struct Guard { up_again: Timer }
#[derive(Event)] struct Blow { who: Entity, at: Vec3, impulse: Vec3 }
fn knock_down(blows: Events<Blow>, mut guards: Query<(&mut Ragdoll, &mut Guard)>, tick: Tick) {
    for blow in blows.read() {
        let Some((ragdoll, guard)) = guards.get_mut(blow.who) else { continue };
        ragdoll.fall(tick);
        ragdoll.hit(blow.at, blow.impulse);
        guard.up_again.start(tick, seconds(4));
    }
}
fn get_up(mut guards: Query<(&mut Ragdoll, &mut Model, &Guard)>, tick: Tick) {
    for (ragdoll, model, guard) in &mut guards {
        if ragdoll.still() && !guard.up_again.running(tick) {
            let clip = if ragdoll.on_its_back() { art::person::RISE_BACK } else { art::person::RISE_FRONT };
            ragdoll.rise();
            model.play(clip.once(), tick);
        }
    }
}
```
- It falls out of the pose it was in, at the speed it had. The muscles let go over 0.4 seconds, so a person crumples.
  With `.stiff(seconds(0))` it just drops.
- While `limp()`, the entity goes where the hips go and its own body steps aside, so let the walking rule skip it.
  `rise` stands it up facing the way it lay, and the picture eases from the heap into the clip.
- Plan for no more than twenty people falling at once. One that lies still costs nothing.

## Drive a car
```rust
use thrum::prelude::*;
const ROAD: Layer = Layer::new("road");
#[derive(Actions)]
struct Drive {
    #[bind(Keys::W_S, Pad::TRIGGERS)] gas: Axis,
    #[bind(Keys::A_D, Pad::LEFT_STICK_X)] steer: Axis,
    #[bind(Key::Space, Pad::SOUTH)] slide: Button,
}
fn track(scene: &mut Scene) {
    scene.ground(Ground::flat().on(ROAD));
    scene.camera(Camera3d::orbiting_my_character().distance(7.0).height(2.0).damping(seconds(0.12)));
    scene.players().spawn(racer).control(drive);
    scene.rules(physics3d::step);
}
fn racer(_: Joined) -> impl Spawn {
    let body = (Body3d::dynamic().mass(1200), Collider3d::cuboid(1.7, 0.7, 4), Model::cuboid(1.7, 0.7, 4));
    (Transform3d::at(0, 0.55, 0), body.0, body.1, body.2, Car::four_wheels(1.5, 2.6, 0.34))
}
fn drive(car: &mut Car, drive: &Drive) {
    car.drive(drive.gas, drive.steer);
    car.handbrake(drive.slide.held);
}
```
The wheels stand 1.5 metres apart and 2.6 from front to back, with a radius of 0.34, and the body clears the road by
`.clearance(0.2)`. `.wheel(Model::new(art::WHEEL))` draws your own. Gas from 1 to −1 speeds up, brakes, and at a stand
backs up; `Pad::TRIGGERS` is the right trigger less the left. Steering is a wish: the car turns its wheels as far as
they grip and steers against a slide by itself. Pull the handbrake in a bend and the back comes round; hold it there
with the gas; let go and it straightens.

| Setting | Out of the box |
| --- | --- |
| `.top_speed(70)` | 250 km/h. It pulls less the nearer it is to this |
| `.to_hundred(seconds(4))` | 100 km/h from a stand in 4 s. It stops again in 26 m |
| `.grip(1.6)` | A bend of 24 m at 70 km/h and of 75 m at 145 km/h. Ice is 0.2, an old van 0.8 |
| `.keeps(0.8)` | The share of its grip a sliding tyre keeps. 0.95 is easy to hold in a drift, 0.7 bites |
| `.travel(0.25)` | How far a wheel moves up and down. Give a car that jumps twice as much |
| `.driven(Axle::REAR)`, `.gears(6)` | Which wheels pull; what `gear()` and `revs()` count for the engine's sound |

`speed()` is metres a second ahead, and `drift()` the degrees between where it points and where it goes. `wheels()` says
where each wheel touches, its load and its slip: enough for skid marks, dust and squeal.

## Fly a craft
`Hover` holds a body over a track and lets it slide on it, up walls and round a loop:
```rust
use thrum::prelude::*;
const TRACK: Layer = Layer::new("track");
#[derive(Actions)]
struct Fly {
    #[bind(Key::W, Pad::SOUTH)] gas: Button,
    #[bind(Keys::A_D, Pad::LEFT_STICK_X)] steer: Axis,
    #[bind(Keys::LEFT_RIGHT, Pad::TRIGGERS)] airbrake: Axis,
}
fn craft(_: Joined) -> impl Spawn {
    let body = (Body3d::dynamic().mass(900).friction(0.05), Collider3d::cuboid(2.2, 0.5, 4.4));
    (Transform3d::at(0, 1.2, 0), body.0, body.1, Hover::new(1.2).on(TRACK))
}
fn fly(craft: &mut Hover, fly: &Fly) {
    craft.fly(if fly.gas.held { 1 } else { 0 }, fly.steer);
    craft.airbrake(fly.airbrake);
}
```
| Setting | Out of the box |
| --- | --- |
| `Hover::new(1.2)`, `.top_speed(170)` | How high it rides, and 610 km/h. Lower looks faster |
| `.pull(30)` | Metres a second a second. It has nine tenths of its top speed after 8 s |
| `.turns(Angle::degrees(70))` | The most it turns in a second. An airbrake adds as much as 70% |
| `.slides(seconds(0.15))` | How long a sideways slide lasts. 0.25 drifts wide and slings out of the bend |
| `.carries(0.8)` | The share of its speed that a slide gives back. At 0 every bend costs speed |
| `.holds(60)` | How hard it clings, in metres a second a second. At 0 it leaves the track on a crest |

`gap()` is how far off the track is, or `None` in the air, and `up()` is the track's own up, for a camera that rolls
with it. **Give bends, crests and ramps a curve.** At 600 km/h a sharp edge is a wall.

## Stand in a moving thing
The step carries a character that has a `Rider` with whatever it stands on, turns included:
```rust
use thrum::prelude::*;
const SOLID: Layer = Layer::new("solid");
#[derive(Actions)] struct Walk { #[bind(Keys::WASD, Pad::LEFT_STICK)] go: Stick }
fn walk(me: Entity, at: &mut Transform3d, rider: &mut Rider, walk: &Walk, space: Space3d, tick: Tick) {
    let going = if rider.standing() { vec3(walk.go.x * 4, 0, -walk.go.y * 4) } else { rider.velocity };
    let velocity = vec3(going.x, rider.velocity.y - tick.dt() * 20, going.z);
    let body = Collider3d::capsule(0.35, 1.8).standing();
    let moved = space.move_shape(at.position, &body, velocity * tick.dt()).except(me).on(SOLID);
    rider.velocity = moved.slide(velocity);
    rider.stand_on(&moved, &space);
    at.follow(&moved);
}
```
`rider.velocity` counts from the thing it stands on, and `stand_on` puts it right when that changes: a jump off a moving
truck goes on with the truck's speed. A jump inside a van lands where it left the floor. For a driver or a passenger in
a seat, `entities.attach(driver).to(car).keep_local(seat)` is all; its own body steps aside while it is attached.

## See what holds what
**Joints and wheels** on the [tools page](../../sdk/tools.md) draws them over the picture: a dot at each joint and lines
to its bodies that go from white to red as it nears breaking, an arc for its stops, an arrow for each contact, each
wheel with its load, and a craft's hold on its track. An agent gets that picture from `picture` with `show` of
`["physics"]`, and the same in numbers from `resource` on `PhysicsContacts3d`, the most loaded joint first.

| What you see | What to change |
| --- | --- |
| A door jams, or flies out as the scene starts | It overlaps its frame. Leave 2 cm |
| Links slip through the bar they hang over | Make them heavier: a hundredth of the load or more |
| A spring shakes | `springs_to` counts swings a second and is no strength. A door wants 0.5 to 2 |
| A motor stops half way | It needs mass × 9.81 × metres from the hinge, and half as much again |
| The car spins, or will not turn | Raise `keeps`; brake before the bend, or raise `grip` |
| The craft scrapes in a dip | Its radius must be more than the speed squared over 300 metres |

In a match your own car or craft runs ahead on your screen, as a character does. All else here is confirmed state.

# Part 2. Build notes
"Measured" means a copy of `thrum-dynamics3d` with these joints, wheels and craft in it, a release build on an M3 Max
shared with other builds, at a load of 32 to 99. Take the costs again when a slice lands.

## What exists
- `thrum-dynamics3d` takes four soft sub-steps a tick over contacts, with islands, sleep and a sweep for fast bodies, in
  portable arithmetic. It has no joints. A body on an entity with a parent is wrong, and nothing refuses it.
- `thrum-cook/src/ragdoll.rs` cooks limbs from our own `.thragdoll` only, and `thrum-animation/src/ragdoll.rs` turns
  poses into shapes and back, in floats. The clearing draws them. Nothing drives them.

## One joint in the kernel
A joint is a frame on each of two bodies, and three ways to slide and three to turn between them, with X the axis of a
hinge, a slide or a twist. Each way is held, stopped, driven or free. The SDK's joints are settings of that one thing, a
tether is one stopped row between two points, and a ragdoll and a rope are many joints.

**What is held is solved together, exactly, for each group of joined bodies.** Every sub-step writes the held rows where
the bodies are now, makes one block of at most 6 × 6 for each joint and for each pair of joints that share a moving
body, and factors that sparse matrix: Cholesky, the joint with the fewest ties first, so a loop adds only a few blocks.
Both passes of a sub-step solve contacts first and this last, so a tick ends with what is held in its place.

| 30 links of 1 kg, let go level | Joint by joint, 4 sub-steps | Joint by joint, 16 | Together, 4 |
| --- | --- | --- | --- |
| 100 kg on the end | 47 cm too long | 47 cm | 0.02 cm at worst |
| 1,000 and 5,000 kg | Comes apart | Comes apart | 0.02 cm at worst |
| Each tick | 35 µs | 128 µs | 34 to 50 µs |

At 20,000 kg this comes apart too. The top joint reads 1,275 N under a weight of 1,275, so `load` can break things. Ten
crates of a tonne on a hinged platform of 200 kg open no gap and sleep after 1.3 s, five on a drawbridge with two chains
after 0.9. With joints before contacts the platform never sleeps. Joint by joint the bridge falls apart.

What makes it hold, each found by leaving it out:
- **A tight joint adds inertia** to both its bodies for the tick: `h × arm × the pull it held last tick`. Light links
  under a heavy load swing faster than a sub-step can follow, and without this they explode at 100 to 1.
- **A stop that presses becomes a held row** for that sub-step, one that may only push. Apart, held rows push a limb 64
  to 135° past its stop; together 0.6° for one person, 5° in a heap. Twist is about the line between the X axes.
- **Friction in the pin** is at most `friction × the pull held`. Without it a chain hums for ever.
- Held rows correct their error at Box2D's joint rate (60 Hz, ratio 2). Springs, motors, friction and stops not yet
  reached are solved one by one just before them. All start warm from kept impulses.
- Joined bodies are one island. A new target, stop or length wakes it. A joined pair finds no contacts.

## Wheels
A wheel is a disc let down along its suspension, and no body. The triangles near it are gathered once a tick, along the
car's way. Each sub-step finds how far the disc drops: clip each polygon to the tread, then on each edge of slope `m`
put the circle over `x = m·r / √(1 + m²)`, held to the edge, and keep the highest. It needs only a square root.

| Kerb of 12 cm, car of 1.2 t | At 14 m/s | At 40 m/s |
| --- | --- | --- |
| A ray | 0.7 g: it misses most of the kerb | 0.4 g |
| A ball swept down | 2.6 g; drifts 0.85 m along a pavement | 7.7 g |
| A body of its own | 7.5 g and 10 m/s lost | 76 g and a somersault |
| **A disc in each sub-step** | 2.6 g; drifts 0.06 m | 1.9 g, nose up 0.7° |

Over triangle seams at 300 km/h it feels nothing; a wheel that is a body feels 0.65 g. Between bars 20 cm apart only a
ray falls through. Found once a tick, it takes 14 g at 14 m/s. A car costs 12 µs, with rays 54, with balls 180.
- **Suspension** is a soft row at 2 Hz, ratio 0.6, that rests half way down. It pushes at most 8 times the wheel's
  resting load, so a kerb at 300 km/h is 1.3 g and not 19. A bump stop acts past full bump.
- **The tyre** is a row ahead and one sideways, as soft as `speed × peak slip / limit` with the peak at 0.14, inside one
  ellipse. Push grows with slip, and a parked car stays on a hill. At `o` beyond the peak, grip is `keeps + (1 − keeps)
  / (1 + o²)`. The rear grips 1.1 times the front. The push acts 0.35 m above the road, or 1.6 g rolls the car over.
- **Steering** turns the wheels up to 35° under 4 m/s. Over 12 it asks for `stick × peak slip` beyond the way the front
  axle is going, which is what countersteers. Turning is damped by 0.75 a second, and the body is pressed down by 1 g at
  top speed. Without the damping, or with equal grip front and rear, it spins.
- **The engine's** launch pull and power come from the two settings, and drag is power over top speed cubed. Gears only
  shape `revs`. The wheel's spin is a number that the tyre and the brakes act on.
- Measured so: 4.1 s to 100 km/h, 90% of a turn's rate in 0.13 s, a drift held at 23 to 40° and straight 0.67 s after.
- A wheel on a body pushes back on it. On a sphere or a capsule, sweep a ball. `Pad::TRIGGERS` is new: an action map has
  48 axis bits and an `Axis` takes 16, so gas, brake, steering and a button do not fit.

## Craft
Four rays find four points, and the craft is held to the **one plane** through them: height at 3 Hz, stiffer as the gap
closes (`× height / gap`), tilt at 4 Hz, with at most 400 m/s² of push and `holds` of pull. In a loop of 40 m radius at
110 m/s it keeps 0.75 m of its 1.2. Four springs dip to 0.23 and fly off a crest. Side slip dies as `slides`, the nose
follows the stick in 0.1 s, and an airbrake doubles the slide. It scrapes a wall at 20° without a spin.

## People who fall
- **The rules own the fall, and they know no drawn pose.** So the cook adds to each rigged model a `#ragdoll` product:
  at most 16 shapes and 15 joints, and where the shapes stand 15 times a second in each clip, in portable numbers, about
  7 KB a second. Rules load it as content, also without a window. `fall` reads the clip in play at its tick, or for a
  `Figure` the gait nearest its speed. Each screen eases from what it drew into the shapes over 0.2 s, and out in 0.3.
- Limbs come from the bones that [the people chapter's](people.md) cook finds, and a `.ragdoll.ron` beside the model
  corrects them. A skeleton that cannot be read is T0627, or the next free code.
- The muscles are a spring of 8 Hz and at most 150 N·m in each joint. With them a fall sleeps after 1.9 s and not 3.7.
- It stays one entity. Limb `n` has the entity's `StableId` with `n + 1` above bit 64, and its contacts name the entity.

## Riders
Adding a deck's shift to a step, as `levels3d.md` teaches, throws a rider out of a van that turns at 30 m/s within a
second, and a control function runs before the van has moved at all. So the step moves each `Rider` with its deck after
the bodies, by the deck's whole move, its turn included. In a van that banks and turns at 80 m/s that drifts 0.00 m in
four seconds. In the air a rider keeps its deck until its feet find another floor or it leaves the deck's box.

## Who owns what
A joint's component keeps its frames, settings, kept impulses, angle and load, as `Body3d` keeps its body. `Car` and
`Hover` keep their wheels and plane. Limbs and rope pieces, about 60 bytes each, are in `PhysicsParts3d` beside
`PhysicsContacts3d`. All of it is world state, so saves, rewind, replay and late joiners need nothing more. The screen
owns the easing in and out of a heap, a rope's tube, and wheels between ticks.

`step` already has six parameters: put joints, wheels, craft, riders and parts into one `#[derive(Params)]` group. A
joint to an entity that has no body is T0252. Slice 2 records what all this adds to a browser game that has no joint.

**In a match** a control function that takes `Car` or `Hover` runs ahead. The client steps that one body in a small
world of its own, with the level and with the bodies near it moving on from their last confirmed places, for each tick
in flight. A rider is predicted in its deck's frame and drawn on the drawn deck.

## What it costs
| 60 ticks a second | Mac, each tick | WebAssembly in V8 |
| --- | --- | --- |
| A person falling; 16 cars at 90 km/h | 0.09 ms; 0.20 ms | 16 cars 0.25 ms |
| 8 craft in a loop | 0.69 ms | 0.75 ms |
| 20 people in one heap: 320 bodies, 300 joints | 3.2 to 4.5 ms | 4.7 ms |
| That, 16 cars and 8 chains of 30 with a tonne each | 5.2 to 5.6 ms | 6.7 ms |

These are medians, and in V8 the quiet quarter. A heap costs what its contacts cost today, 3,400 pair tests in the worst
tick; solving takes 1.1 ms. All end 300 ticks on the same digest natively and in WebAssembly.

## Slices
1. **Fast bodies look only where they go.** `surfaces_near` gathers the level out to a body's travel on every side.
   Gather along its way, plus its spin's reach. *Proof:* 16 cars at 80 m/s go from 1.4 to 0.15 ms, and no digest moves.
2. **A door.** The kernel joint, `Hinge3d`, `Broke3d`, and joints in the `resource` tool. *Proof:* ten crates of a tonne
   sleep on a hinged platform, and a door that is saved, rewound and replayed in mid-swing ends on one digest on the
   Mac, in Chrome and on the simulator: a new case in `scripts/dynamics3d_conformance.py`.
3. **Chains, cranes and bridges.** The other joints, and loops. *Proof:* the table of chains as tests, and somebody
   works the crane and the bridge of Part 1 for five minutes without breaking them.
4. **Seeing it.** The overlay, from the lists the `resource` tool reads, in the `dev` host only; `show`. *Proof:* with
   `thrum mcp` alone, an agent finds the misplaced hinge, the weak motor and the overloaded chain in a yard of them.
5. **A car,** and `Pad::TRIGGERS`. *Proof:* tests hold Part 1's table on the flat, and the kerbs, bars and seams above.
   Then two people who did not build it drive a track, one with a pad and one with keys, and want another lap.
6. **A craft.** *Proof:* a closed track with a loop, a crest and a banked bend, flown at top speed without a scrape,
   then the same two people. It is the racer's first playable.
7. **Riders and seats.** *Proof:* a person walks and jumps in a turning van, takes the wheel, and gets out as it rolls.
8. **Falling and getting up.** After the people chapter's first slice. *Proof:* twenty people knocked down on stairs lie
   still within five seconds, no limb past its stop, and get up. Somebody else judges the film.
9. **Your vehicle runs ahead.** Until then it is `.unpredicted()`. *Proof:* at 150 ms a car answers at once, and two
   that touch do not jump.
10. **A rope.** *Proof:* tied at one end and dropped over a beam onto stairs, it is cut, and both halves lie still.

## Considered and dropped
- **Joint by joint with more sub-steps,** as Box2D and Box3D do: see the table. **Reduced coordinates** hold a load too,
  but want a tree, so no bridge on two chains. **AVBD** would replace a contact solver that is proved.
- **Factoring once a tick** explodes at a tonne. **Handing the drawn pose to the rules:** every screen has another one.
- **One `Joint3d` with a kind:** a slide stops at metres and a hinge at angles, and this way the compiler can say so.
- **A clutch, tyre heat and a real gearbox:** a simulation writes its own on `push_at` and `wheels()`.

## Open
- **Feel** was judged by numbers and by no hand. Slices 5 and 6 settle the defaults in play.
- **iPhone** is unmeasured. Slice 2 times the heap there. Above 8 ms, the book says ten people.
- **Bumps under a craft:** 10 cm every 4 m at 150 m/s is 11.8 g, and 5.5 on springs. Slice 6 tries a smoother plane.
- **A drop of 3 m** hits the bump stop at 28 g. Try a softer stop and more travel in slice 5.
- **Links over a beam** hold 130 kg at 1 kg each and slip at 1,300. Try contacts as rows of the same matrix in slice 10.
- **A carried rider is not swept,** so a low bridge passes through somebody on a roof. Slice 7 decides whether to sweep.
