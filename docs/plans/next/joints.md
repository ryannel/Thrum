# Joints and vehicles
Doors, chains, cranes, bridges and what breaks are built ([their chapter](../../sdk/joints.md)), and so are
[cars](../../sdk/cars.md), the picture that draws both, and [people who
fall](../../sdk/acting.md#fall-and-get-up-again). [The solver's design](../DYNAMICS-3D/DESIGN.md) says how they hold
and drive. This page is the rest. Part 1 is a chapter as it reads when the work is done, and Part 2 is for the
builder.

# Part 1. Ropes and things to drive
Everything here moves with the [rigid bodies](../../sdk/bodies.md) of a 3D scene, in the one rule `physics3d::step`. It
is saved, rewound and replayed, and it sleeps when nothing moves.

## Hang a rope
**A rope** is one entity: `Rope3d::new(length)` hangs from its `Transform3d`, falls over things, piles up and is drawn as
a rope. `.from(entity, point)` and `.to(entity, point)` tie its ends, `.thick(0.03)`, `.mass(4)` and `.material(..)` say
what it is, and `rope.cut(metres)` parts it.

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

## See what holds it
**Joints and wheels** on the [tools page](../../sdk/tools.md) draws a craft's hold on its track too, beside
[what it draws now](../../sdk/joints.md#see-what-holds-what). In a match your own car or craft runs ahead on your screen, as
a character does. All else here is confirmed state.

| What you see | What to change |
| --- | --- |
| The craft scrapes in a dip | Its radius must be more than the speed squared over 300 metres |

# Part 2. Build notes
The numbers here were measured on a copy of `thrum-dynamics3d` with all of this in it, in release on an M3 Max at a load
of 11 to 61. A body on an entity with a parent is wrong, and nothing refuses it.

## What the joints already give
`thrum-dynamics3d` holds joints ([how](../DYNAMICS-3D/DESIGN.md#what-is-joined-is-solved-together)), and a rope is many
balls of them: a frame on each body, X the line that a ball leans from and twists about, and all that is joined solved as
one. [Limbs](../DYNAMICS-3D/DESIGN.md#somebody-who-falls-is-twelve-limbs-on-eleven-joints) show how one entity has many
bodies: they are made for a step and read back after it, and their identities name their owner.

## Craft and its camera
- Four rays find four points, and the craft is held to the **one plane** through them: height at 3 Hz, stiffer as the
  gap closes (`× height / gap`), tilt at 4 Hz, with at most 400 m/s² of push and `holds` of pull. In a loop of 40 m
  radius at 110 m/s it keeps 0.75 m of its 1.2. Side slip dies as `slides`, the nose follows the stick in 0.1 s, one
  airbrake doubles the slide, and both brake at 1.5 times the thrust. Test boxes before rays: it is six times faster.
- `chasing_my_character` keeps its place in the frame of what it follows, with the world's up. It goes on by the world's
  time, so a pause holds it, and a tool that steps sees what a driver would. Behind a `Hover` its up is the craft's,
  eased by 0.25 s. In loops of 40 m at 60 m/s and 90 m at 160 it stays within 34° of the craft's.
- A craft needs 41 of the 48 axis bits that an action map has. A `Pull` takes eight.

## Who owns what
- A joint's component keeps its frames, settings, kept impulses, angle and load, as `Body3d` keeps its body. `Car` and
  `Hover` keep their wheels and plane, and `Ragdoll` its limbs. Rope pieces, about 60 bytes each, are in
  `PhysicsParts3d` beside `PhysicsContacts3d`, named as limbs are, and their contacts name the rope. All of it is
  world state, so saves, rewind and late joiners need nothing more. The screen owns a rope's tube, the camera, and
  wheels between ticks. `step` has seven parameters, the joints' in one `#[derive(Params)]` group: add these to a
  group too. A component of the engine's that no entity holds is in no digest, so a recorded 3D run without one keeps
  its own.
- **Riders.** Adding a deck's shift to a step, as `levels3d.md` teaches, throws a rider out of a turning van. So the
  step moves each `Rider` after the bodies, by the deck's whole move, its turn included. In a van that banks at 80 m/s
  that drifts 0.00 m. In the air a rider keeps its deck until its feet find another floor or it leaves the deck's box.
- **In a match** a control function that takes `Car` or `Hover` runs ahead: the client steps that one body for each tick
  in flight, in a small world with the level and the bodies near it moving on from their last confirmed places. A rider
  is predicted in its deck's frame and drawn on the drawn deck.

## What it costs
| Each tick: median, worst | Mac | Headless Chromium |
| --- | --- | --- |
| 16 cars at 200 km/h; 8 craft in a loop | 0.4, 0.5 ms at worst | 0.4, 0.5 ms |

These scenes, cars and craft driven with every input, a chain cut over a beam, a sprung door and an arm of motors end
300 ticks on one digest natively, in Chromium and on the iOS simulator, also when saved at tick 107 and rewound.

## Slices
Slices 1 to 5, fast bodies, a door, chains, cranes and bridges, seeing them, and a car, are built, and so is slice 8,
falling and getting up. Each of the rest adds its scene to `scripts/dynamics3d_conformance.py`: saved, rewound and
replayed in the middle of the action, it ends on one digest on the Mac, in Chrome and on the simulator.

6. **A craft,** and the camera's lean. *Proof:* a closed track with a loop, a crest and a banked bend, flown at top
   speed without a scrape, then the same two people.
7. **Riders and seats.** *Proof:* a person walks and jumps in a turning van, takes the wheel, and gets out as it rolls.
9. **Your vehicle runs ahead.** *Proof:* at 150 ms a car answers at once, and two that touch do not jump.
10. **A rope.** *Proof:* tied at one end and dropped over a beam onto stairs, it is cut, and both halves lie still.

## Considered and dropped
**Joint by joint with more sub-steps** (Box2D, Box3D) holds no heavy load. **Reduced coordinates** do, but not a bridge
on two chains. **AVBD** would replace a proved contact solver. **A leak in the kept pushes,** for what is held twice,
lets a heavy chain part. **Factoring once a tick** explodes at a tonne. **Four springs under a craft** dip to 0.23 m.
**One `Joint3d` with a kind:** a slide stops at metres and a hinge at angles. **Gas and brake on one axis** cancel.

## Open
- **Feel.** The car's defaults were settled by a driver of code with a pad's reach and a person's delay, and by looking
  at its films. Two people who did not build it, one on a pad and one on keys, have still to want another lap. Slice 6
  settles the craft's.
- **Unmeasured:** what a tick costs on an iPhone. The simulator runs at the Mac's speed and says nothing about it.
- **Steering in a loop:** at 110 m/s round 40 m a simple pilot left a track 20 m wide. Slice 6 tries help or walls.
- **Bumps under a craft:** 10 cm every 4 m at 150 m/s is 11.8 g, and 5.5 on springs. Slice 6 tries a smoother plane.
- **Links over a beam** hold 130 kg at 1 kg each and slip at 1,300. Slice 10 tries contacts as rows of the same matrix.
- **A carried rider is not swept,** so a low bridge passes through somebody on a roof. Slice 7 decides whether to sweep.
