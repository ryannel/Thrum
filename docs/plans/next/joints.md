# Joints and vehicles
Part 1 is the book page `docs/sdk/joints.md` as it reads when the work is done. Part 2 is for the builder.

# Part 1. Doors, ropes, falls and things to drive
Everything here moves with the [rigid bodies](../../sdk/bodies.md) of a 3D scene, in the one rule `physics3d::step`. It
is saved, rewound and replayed, and it sleeps when nothing moves. You set an `Angle` and read a number of degrees.

## Hang a door
A joint is a component beside a body. This one hangs a door by its left edge, stops it at both ends and swings it shut:
```rust
use thrum::prelude::*;
#[derive(Event)] struct Creak { door: Entity }
fn build(mut entities: Entities) {
    let hinge = Hinge3d::new(vec3(-0.5, 0, 0), Vec3::UP).springs_to(Angle::ZERO, 0.5);
    let hinge = hinge.stops(Angle::degrees(-100), Angle::degrees(100));
    let door = (Body3d::dynamic().mass(25), Collider3d::cuboid(1, 2, 0.05), Model::cuboid(1, 2, 0.05));
    entities.spawn((Transform3d::at(0, 1.02, 0), door.0, door.1, door.2, hinge));
}
fn listen(doors: Query<(Entity, &Hinge3d)>, mut creaks: Emit<Creak>) {
    for (door, hinge) in &doors {
        if hinge.degrees().abs() > 5 && hinge.speed().abs() > 0.1 { creaks.send(Creak { door }); }
    }
}
```
The point and the axis are the body's own, and zero is where things stand when the joint is made. Without `.to(..)` a
joint holds on to the world, and with it to another body.

| Joint | Leaves free | Its own settings |
| --- | --- | --- |
| `Hinge3d::new(point, axis)` | Turning about the axis | `stops`, `springs_to` and `motor`, by angle |
| `Slide3d::new(point, axis)` | Moving along the axis: a lift, a drawer | The same, in metres |
| `Ball3d::new(point)` | Turning every way: a link, a tow hitch | `.along(axis)`, then `leans(most)`, `twists(most)` |
| `Weld3d::new()` | Nothing, until it breaks | |
| `Tether3d::new(point, length)` | All but going farther than `length` | `length()`, `set_length`, `taut()` |

- `.springs_to(rest, beats)` pulls back at that many swings a second, at any weight. `.damped(0.2)` lets it swing past.
- `.motor(most)` gives a hinge that many newton metres. A rule then says `turn_to(angle, speed)`, `turn_at(speed)` or
  `let_go()`, in turns a second. On a slide they are `move_to` and `move_at`, in metres and newtons.
- `.friction(0.002)`, an oiled pin, is what a hinge or a slide starts with. A ball starts with 0.02, so a chain comes to
  rest. With 0.02 this door would stay 3 degrees open. Two joined bodies do not meet each other, unless `.touching()`.
- An entity can have one joint of each kind. For more, give an entity with no body `Hinge3d::new(..).of(this).to(that)`.
  Two hinges on one door share its weight. Put them on one line, or the door cannot turn.

## Build a chain, a crane and a drawbridge
```rust
use thrum::prelude::*;
#[derive(Component)] struct Jib;
#[derive(Component)] struct Bridge;
#[derive(Resource, Default)] struct Works { swing: Num, winch: Num, raised: bool }
fn build(mut entities: Entities) {
    // Twelve links, the first hung on the world.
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
    entities.spawn((Transform3d::at(-6, 3.75, -5), hook.0, hook.1, hook.2, line));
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
Thirty links of a kilogram hold fifty tonnes without stretching. Crates on a hinged platform come to rest. **A rope** is
one entity: `Rope3d::new(length)` hangs from its `Transform3d`, falls over things, piles up and is drawn as a rope.
`.from(entity, point)` and `.to(entity, point)` tie its ends, `.thick(0.03)`, `.mass(4)` and `.material(..)` say what it
is, and `rope.cut(metres)` parts it. A `Tether3d` weighs nothing; draw it with `draw.line`.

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
        if !ragdoll.still() || guard.up_again.running(tick) { continue }
        let clip = if ragdoll.on_its_back() { art::person::RISE_BACK } else { art::person::RISE_FRONT };
        ragdoll.rise();
        model.play(clip.once(), tick);
    }
}
```
- It falls out of the pose it was in, at the speed it had. The muscles let go over 0.4 seconds, so a person crumples and
  lies still within eight. `.stiff(seconds(0))` just drops them. Plan for at most twenty falling at once.
- While `limp()`, the entity goes where the hips go and its own body steps aside, so let the walking rule skip it.
  `rise` stands it up facing the way it lay, and the picture eases from the heap into the clip.

## Drive a car
```rust
use thrum::prelude::*;
const ROAD: Layer = Layer::new("road");
#[derive(Actions)] struct Drive {
    #[bind(Key::W, Pad::RIGHT_TRIGGER)] gas: Pull,
    #[bind(Key::S, Pad::LEFT_TRIGGER)] brake: Pull,
    #[bind(Keys::A_D, Pad::LEFT_STICK_X)] steer: Axis,
    #[bind(Key::Space, Pad::SOUTH)] slide: Button,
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
The wheels stand 1.5 metres apart and 2.6 from front to back, with a radius of 0.34. `.wheel(Model::new(art::WHEEL))`
draws your own. A `Pull` goes from 0 to 1, by a trigger or a key. At a stand the brake backs up. With nothing pressed
the car rolls out and stays put, on a hill too. On its roof it rolls back onto its wheels after two seconds. Steering is
a wish: the car turns its wheels as far as they grip and steers against a slide by itself. Pull the handbrake in a bend
and the back comes round; let go and it straightens.

| Setting | Out of the box |
| --- | --- |
| `.top_speed(70)` | 250 km/h. It pulls less the nearer it is to this, and has 95% of it after 18 s |
| `.to_hundred(seconds(4))` | 100 km/h, if the tyres can. For 2 s, add `.driven(Axle::BOTH)` and a grip of 2.2 |
| `.grip(1.6)` | Stops from 100 km/h in 27 m and bends in 25 m at 70. An old van is 0.8 (55 m, 49 m), ice 0.2 |
| `.keeps(0.8)` | The share of its grip a sliding tyre keeps. 0.95 comes straight sooner, 0.7 holds a long slide |
| `.steady(1)` | How much it helps: no wheel spins or locks, and a slide past 30° is caught. At 0 it spins round |
| `.travel(0.25)`, `.clearance(0.2)` | How far a wheel moves, twice as much for jumps; the gap under the body |
| `.driven(Axle::REAR)`, `.gears(6)` | Which wheels pull; what `gear()` and `revs()` count for the engine's sound |

**Give ramps, dips and crests a curve** with a radius in metres of at least the speed squared over 17: 100 m at 145
km/h, 400 m at 300. A sharp one is a wall. `speed()` is metres a second ahead, and `drift()` the degrees between where
it points and where it goes. `wheels()` says where each wheel touches, its load and its slip, for dust and squeal.

## Fly a craft
`Hover` holds a body over a track and lets it slide on it, up walls and round a loop:
```rust
use thrum::prelude::*;
const TRACK: Layer = Layer::new("track");
#[derive(Actions)] struct Fly {
    #[bind(Key::W, Pad::SOUTH)] gas: Pull,
    #[bind(Keys::A_D, Pad::LEFT_STICK_X)] steer: Axis,
    #[bind(Key::Q, Pad::LEFT_TRIGGER)] left: Pull,
    #[bind(Key::E, Pad::RIGHT_TRIGGER)] right: Pull,
}
fn course(scene: &mut Scene) {
    scene.ground(Ground::flat().on(TRACK));
    scene.camera(Camera3d::chasing_my_character().distance(9.0).height(2.6));
    scene.players().spawn(craft).control(fly);
    scene.rules(physics3d::step);
}
fn craft(_: Joined) -> impl Spawn {
    let body = (Body3d::dynamic().mass(900).friction(0.05), Collider3d::cuboid(2.2, 0.5, 4.4));
    (Transform3d::at(0, 1.2, 0), body.0, body.1, Model::cuboid(2.2, 0.5, 4.4), Hover::new(1.2).on(TRACK))
}
fn fly(craft: &mut Hover, fly: &Fly) {
    craft.fly(fly.gas, fly.steer);
    craft.airbrakes(fly.left, fly.right);
}
```
One airbrake turns the craft harder and lets it slide wider. Both together brake: from 610 to 215 km/h in two seconds.
`gap()` is how far off the track is, or `None` in the air. The camera keeps its distance at any speed and leans with the
track, up a wall and over the top of a loop. Every bend, crest and ramp wants a curve here too.

| Setting | Out of the box |
| --- | --- |
| `Hover::new(1.2)`, `.top_speed(170)` | How high it rides, and 610 km/h. Lower looks faster |
| `.thrust(30)` | Metres a second a second. It has nine tenths of its top speed after 8 s |
| `.turns(Angle::degrees(70))` | The most it turns in a second. An airbrake adds as much as 70% |
| `.slides(seconds(0.15))` | How long a sideways slide lasts. 0.25 drifts wide and slings out of the bend |
| `.carries(0.8)` | The share of its speed that a slide gives back. At 0 every bend costs speed |
| `.holds(60)` | How hard it clings, in metres a second a second. At 0 it leaves the track on a crest |

## Stand in a moving thing
The step carries a character that has a `Rider` with whatever it stands on, turns included:
```rust
use thrum::prelude::*;
const SOLID: Layer = Layer::new("solid");
#[derive(Actions)] struct Walk { #[bind(Keys::WASD, Pad::LEFT_STICK)] go: Stick }
fn walk(me: Entity, at: &mut Transform3d, rider: &mut Rider, walk: &Walk, space: Space3d, tick: Tick) {
    let going = if rider.standing() { vec3(walk.go.x * 4, 0, -walk.go.y * 4) } else { rider.velocity };
    let velocity = vec3(going.x, rider.velocity.y - tick.dt() * 20, going.z);
    let (body, step) = (Collider3d::capsule(0.35, 1.8).standing(), velocity * tick.dt());
    let moved = space.move_shape(at.position, &body, step).except(me).on(SOLID);
    rider.velocity = moved.slide(velocity);
    rider.stand_on(&moved, &space);
    at.follow(&moved);
}
```
`rider.velocity` counts from the thing it stands on, and `stand_on` puts it right when that changes: a jump off a moving
truck goes on with the truck's speed, and one inside a van lands where it left the floor. For somebody in a seat,
`entities.attach(driver).to(car).keep_local(seat)` is all; its own body steps aside while it is attached.

## See what holds what
**Joints and wheels** on the [tools page](../../sdk/tools.md) draws them over the picture: a dot at each joint and lines
to its bodies that go from white to red as it nears breaking, an arc for its stops, an arrow for each contact, each
wheel with its load, and a craft's hold on its track. An agent gets that from `picture` with `show` of `["physics"]`,
and in numbers from `resource` on `PhysicsContacts3d`, the most loaded joint first. In a match your own car or craft
runs ahead on your screen, as a character does. All else here is confirmed state.

| What you see | What to change |
| --- | --- |
| A door jams, or flies out as the scene starts | It overlaps its frame: leave 2 cm. Or its hinges are off line |
| Links slip through the bar they hang over | Make them heavier: a hundredth of the load or more |
| A spring shakes | `springs_to` counts swings a second and is no strength. A door wants 0.5 to 2 |
| A motor stops half way | It needs mass × 9.81 × metres from the hinge, and half as much again |
| The car spins, or will not turn | Put `steady` back to 1; brake before the bend, or raise `grip` |
| The craft scrapes in a dip | Its radius must be more than the speed squared over 300 metres |

# Part 2. Build notes
"Measured" means a copy of `thrum-dynamics3d` with all of this in it, in release on an M3 Max at a load of 11 to 61.
`thrum-dynamics3d` takes four soft sub-steps a tick over contacts, with islands, sleep and a sweep for fast bodies, in
portable arithmetic, and has no joints. A body on an entity with a parent is wrong, and nothing refuses it.
`thrum-animation` poses a ragdoll's shapes in floats, and nothing drives them.

## One joint in the kernel
A joint is a frame on each of two bodies, and three ways to slide and three to turn between them, with X the axis of a
hinge, a slide or a twist. Each way is held, stopped, driven or free. The SDK's joints are settings of that one thing, a
tether is one stopped row between two points, and a ragdoll and a rope are many joints. **What is held is solved
together, exactly, for each group of joined bodies.** Every sub-step writes the held rows where the bodies are now,
makes a block of at most 6 × 6 for each joint and each pair of joints that share a moving body, and factors that by
Cholesky, the joint with the fewest ties first. Both passes solve this last, after contacts.

Thirty links of 1 kg, let go level with 100 kg on the end, come apart joint by joint, with 4 sub-steps (35 µs a tick)
and with 16 (128). Together, for 51 µs, they open 0.12 cm at worst, and 0.02 with 1 to 50 tonnes. Under a tonne the top
joint reads 10,103 N, by hand 10,104. Ten crates of a tonne sleep on a hinged platform after 1.2 s, and with joints
before contacts never. What makes it hold, each found by leaving it out:
- **What is held twice is solved once.** Two hinges on a door, or a loop of welds, hold some ways twice, and that matrix
  has no inverse: solved as it is, each hinge soon reads millions of newtons and the door seizes. So a pivot under 2^-17
  of its row's own diagonal marks the row as spare, left out for the sub-step (2^-21 is too small). Once a tick, if any
  row is spare, two more solves move the kept pushes toward the least that do the same, a turning push counted 100 times
  a straight one, and a spare stop lets go. Then each hinge of Part 1's door reads 144 N, as by hand.
- **A tight joint adds inertia** to both its bodies for the tick: `2 h² × arm × last tick's pull`, `h` being a sub-step.
  With half as much, 5 tonnes come apart: light links swing faster than a sub-step can follow.
- **A stop that presses, a motor and a spring are held rows too.** A stop may only push. A spring adds its softness to
  its own diagonal. A motor asked for more than it has gives all of it and leaves the matrix, and the sub-step is solved
  again. So four motors in a row hold 500 kg without a sag, and one by one they sag 49 cm. In a heap a limb goes 10°
  past its stop, and one by one 80. Twist is about the line between the X axes.
- **Friction in the pin** is at most `friction × the pull held`, in a hinge only about its axis. Without it a chain hums
  for ever. It, muscles and stops not yet reached are solved one by one just before the held rows.
- **A spring finishes before it sleeps:** over 0.25° from its rest, its bodies sleep only at a tenth of the usual speed.
- Held rows correct their error at 60 Hz, ratio 2, as in Box2D, and start warm. Joined bodies are one island and find no
  contacts with each other. A new target, stop or length wakes them.

## Wheels
A wheel is a disc let down along its suspension, and no body. The triangles near it are gathered once a tick, along the
car's way. Each sub-step finds how far the disc drops: clip each polygon to the tread, then on each edge of slope `m`
put the circle over `x = m·r / √(1 + m²)`, held to the edge, and keep the highest.

| A car of 1.2 t | A 12 cm kerb at 14 m/s | At 40 m/s | A sharp 10° ramp at 83 m/s |
| --- | --- | --- | --- |
| A ray | 0.7 g: it misses most of the kerb | 0.4 g | 33 g |
| A ball swept down | 2.6 g; drifts 0.85 m along a pavement | 7.7 g | 39 g, and the body hits the road |
| A body of its own | 7.5 g and 10 m/s lost | 76 g and a somersault | |
| **A disc in each sub-step** | 2.6 g; drifts 0.06 m | 1.9 g, nose up 0.7° | 33 g |

The disc wins on kerbs, bars and triangle seams. On a ramp only a curve helps: at 83 m/s a radius of 100 m gives 12 g
and 400 m 3.4. Where the ground rolls 40 cm every 30 m it is no better than a ray: 8 g at 40 m/s and 34 at 83, in the
air half the time, but upright and within 2° of its way. A car costs 12 µs, with rays 54, with balls 180.
- **Suspension** is a soft row at 2 Hz, ratio 0.6, that rests half way down. It pushes at most 8 times the wheel's
  resting load, so a kerb at 300 km/h is 1.3 g and not 19. A drop of 3 m takes 20 g, and 7 with twice the travel.
- **The tyre** is a row ahead and one sideways, as soft as `speed × peak slip / limit`, in one ellipse, with the peak at
  0.12 ahead and 0.14 sideways. At `o` beyond the peak, grip is `keeps + (1 − keeps) / (1 + o²)`. The rear grips 1.1
  times the front. The push acts 0.35 m above the road, or 1.6 g rolls the car over.
- **The brake is in the tyre's row.** Try the wheel as locked, without its own inertia. If that takes more than the
  brake has, let it turn with the brake at its most. Keep both pushes between sub-steps. With nothing pressed the car
  slows by 1 m/s², and below 1 m/s the brakes hold: on 25° it stands still and sleeps within a second.
- **Steering** turns the wheels up to 35° under 4 m/s. Over 12 it asks for `stick × 0.14` beyond the way the front axle
  is going, which is what countersteers. Turning is damped by 0.75 a second, and 1 g presses the body down at top speed.
- **`steady`** holds spin and lock to what the tyre has left, at least 0.45 and 0.35 of its grip. Unless the handbrake
  is held, it turns the car back from a slide past 30°, or 10° at 80 m/s. From 20 to 60 m/s it damps turning against the
  path's own turn, up to 4 a second, or it weaves over waves. In the air it points the nose along the flight. At every
  setting Part 1 names, 0.8 s of handbrake slides the car 89° at worst and it comes back. Without this, 137°.
- **The engine** gives `a × (1 − (v / top)²)`, `a` found from the two settings in 32 steps. Gears shape `revs`.
- A wheel on a body pushes back on it. On a sphere or a capsule, sweep a ball. `Pull` is a new action of 8 bits that
  buttons may fill (T0244 refuses them an `Axis`). A map has 48 axis bits: a car needs 36 and a craft 41.

## Craft and the chase camera
- Four rays find four points, and the craft is held to the **one plane** through them: height at 3 Hz, stiffer as the
  gap closes (`× height / gap`), tilt at 4 Hz, with at most 400 m/s² of push and `holds` of pull. In a loop of 40 m
  radius at 110 m/s it keeps 0.75 m of its 1.2. Side slip dies as `slides`, the nose follows the stick in 0.1 s, one
  airbrake doubles the slide, and both brake at 1.5 times the thrust. Test boxes before rays: it is six times faster.
- An orbiting camera knows only a heading and the world's up, so in a loop its eye goes through the track, and at 70 m/s
  it lags 8 m. `chasing_my_character` is a new `Rig` that keeps its place in the followed thing's own frame and eases
  only that frame's turn, by 0.12 s, and its roll, by 0.25. Its up is a `Hover`'s, and behind anything else the world's.
  In loops of 40 m at 60 m/s and 90 m at 160 its up stays within 34° of the craft's.

## People who fall
- **The rules own the fall, and they know no drawn pose.** So the cook adds to each rigged model a `#ragdoll` product:
  12 shapes, 11 joints, and where the shapes stand 15 times a second in each clip, in portable numbers, about 5 KB a
  second. `fall` reads the clip in play at its tick, or for a `Figure` the gait nearest its speed. Each screen eases
  from what it drew into the shapes over 0.2 s, and out in 0.3.
- **Twelve and round:** a ball for the head, and capsules for hips, belly, chest, upper arms, forearms with hands,
  thighs, shins with feet. Sixteen with boxes cost three times as much and may never rest.
- Limbs come from the bones that [the people chapter's](people.md) cook finds, and a `.ragdoll.ron` beside the model
  corrects them. One that cannot be read is T0627, or the next free code. A muscle has 8 Hz and 150 N·m.
- **A heap always ends.** A limb 2 cm out of its socket for a quarter of a second touches no other body until it is
  back. From four seconds after the last blow a person's sleep speeds grow, by twice themselves a second. Of 288 falls
  of 1 to 20 people, on a floor and on stairs, the last lay still after 5.3 s.

## Who owns what
- A joint's component keeps its frames, settings, kept impulses, angle and load, as `Body3d` keeps its body. `Car` and
  `Hover` keep their wheels and plane. Limbs and rope pieces, about 60 bytes each, are in `PhysicsParts3d` beside
  `PhysicsContacts3d`; limb `n` has its entity's `StableId` with `n + 1` above bit 64, and its contacts name the entity.
  All of it is world state, so saves, rewind and late joiners need nothing more. The screen owns the easing of a heap, a
  rope's tube, the camera, and wheels between ticks. `step` already has six parameters: put these into one
  `#[derive(Params)]` group. A joint to an entity with no body is T0252.
- **Riders.** Adding a deck's shift to a step, as `levels3d.md` teaches, throws a rider out of a turning van. So the
  step moves each `Rider` after the bodies, by the deck's whole move, its turn included. In a van that banks at 80 m/s
  that drifts 0.00 m. In the air a rider keeps its deck until its feet find another floor or it leaves the deck's box.
- **In a match** a control function that takes `Car` or `Hover` runs ahead: the client steps that one body for each tick
  in flight, in a small world with the level and the bodies near it moving on from their last confirmed places. A rider
  is predicted in its deck's frame and drawn on the drawn deck.

## What it costs
| Each tick: median, worst | Mac | Headless Chromium |
| --- | --- | --- |
| 16 cars at 200 km/h; 8 craft in a loop; 8 chains with a tonne each | 0.4, 0.5, 0.8 ms at worst | 0.4, 0.5, 1.1 ms |
| 20 people in one heap: 240 bodies, 220 joints | 1.2, 4.2 ms | 1.6, 5.0 ms |
| That heap, the 16 cars and the 8 chains | 2.2, 5.4 ms | 2.9, 6.5 ms |

These scenes, cars and craft driven with every input, a chain cut over a beam, a sprung door and an arm of motors end
300 ticks on one digest natively, in Chromium and on the iOS simulator, also when saved at tick 107 and rewound.

## Slices
From slice 2 on, each adds its scene to `scripts/dynamics3d_conformance.py`: saved, rewound and replayed in the middle
of the action, it ends on one digest on the Mac, in Chrome and on the simulator.
1. **Fast bodies look only where they go.** `surfaces_near` gathers the level out to a body's travel on every side.
   Gather along its way, plus its spin's reach. *Proof:* 16 cars at 80 m/s go from 1.4 to 0.15 ms, and nothing gets
   through a wall in the `fast.rs` tests or out of a closed room at 200 m/s. Fast bodies that bounce inside a tick end
   elsewhere, so retake the conformance digests once, here.
2. **A door.** The kernel joint, `Hinge3d`, `Broke3d`, and joints in the `resource` tool. *Proof:* ten crates of a tonne
   sleep on a hinged platform, and Part 1's door shuts to half a degree; on two hinges each reads 144 N after a minute.
3. **Chains, cranes and bridges.** The other joints, and loops. *Proof:* the chains and the arm of motors above as
   tests, and somebody works Part 1's crane and bridge for five minutes without breaking them.
4. **Seeing it.** The overlay, from the lists the `resource` tool reads, in the `dev` host only; `show`. *Proof:* with
   `thrum mcp` alone, an agent finds the misplaced hinge, the weak motor and the overloaded chain in a yard of them.
5. **A car,** `Pull` and the chase camera. *Proof:* tests hold the numbers above at every setting Part 1 names, over
   kerbs, ramps, a jump and rolling ground. Parked on 25° for a minute it moves under 1 cm and sleeps. Two people who
   did not build it, one on a pad and one on keys, want another lap.
6. **A craft,** and the camera's lean. *Proof:* a closed track with a loop, a crest and a banked bend, flown at top
   speed without a scrape, then the same two people.
7. **Riders and seats.** *Proof:* a person walks and jumps in a turning van, takes the wheel, and gets out as it rolls.
8. **Falling and getting up.** After the people chapter's first slice. *Proof:* from each of 24 starts, twenty people
   knocked down stairs lie still within eight seconds, with no tick over 8 ms in Chrome. Somebody else judges the film.
9. **Your vehicle runs ahead.** *Proof:* at 150 ms a car answers at once, and two that touch do not jump.
10. **A rope.** *Proof:* tied at one end and dropped over a beam onto stairs, it is cut, and both halves lie still.

## Considered and dropped
**Joint by joint with more sub-steps** (Box2D, Box3D) holds no heavy load. **Reduced coordinates** do, but not a bridge
on two chains. **AVBD** would replace a proved contact solver. **A leak in the kept pushes,** for what is held twice,
lets a heavy chain part. **Factoring once a tick** explodes at a tonne. **Four springs under a craft** dip to 0.23 m.
**One `Joint3d` with a kind:** a slide stops at metres and a hinge at angles. **Gas and brake on one axis** cancel.

## Open
- **Feel** was judged by numbers and by no hand. Slices 5 and 6 settle the defaults in play.
- **Unmeasured:** costs on an iPhone, and what joints add to a browser game with none. Slice 2 takes both.
- **Steering in a loop:** at 110 m/s round 40 m a simple pilot left a track 20 m wide. Slice 6 tries help or walls.
- **Bumps under a craft:** 10 cm every 4 m at 150 m/s is 11.8 g, and 5.5 on springs. Slice 6 tries a smoother plane.
- **Links over a beam** hold 130 kg at 1 kg each and slip at 1,300. Slice 10 tries contacts as rows of the same matrix.
- **A carried rider is not swept,** so a low bridge passes through somebody on a roof. Slice 7 decides whether to sweep.
