# Doors, chains and cranes

A joint holds two things together and leaves some ways free: a door on its hinge, a link in a chain, a hook on its line.
Joints work between the [rigid bodies](bodies.md) of a 3D scene and move in the same rule, `physics3d::step`. They are
saved, rewound and replayed with the bodies, and they sleep when nothing moves. You set an `Angle`, and read a number of
degrees.

## Hang a door

A joint is a component beside a body. This one hangs a door by its left edge, stops it at both ends and swings it shut:

```rust
use thrum::prelude::*;

#[derive(Event)]
struct Creak {
    door: Entity,
}

fn build(mut entities: Entities) {
    let hinge = Hinge3d::new(vec3(-0.5, 0, 0), Vec3::UP)
        .springs_to(Angle::ZERO, 0.5)
        .stops(Angle::degrees(-100), Angle::degrees(100));
    let door = (Body3d::dynamic().mass(25), Collider3d::cuboid(1, 2, 0.05), Model::cuboid(1, 2, 0.05));
    entities.spawn((Transform3d::at(0, 1.02, 0), door.0, door.1, door.2, hinge));
}

fn listen(doors: Query<(Entity, &Hinge3d)>, mut creaks: Emit<Creak>) {
    for (door, hinge) in &doors {
        if hinge.degrees().abs() > 5 && hinge.speed().abs() > 0.1 {
            creaks.send(Creak { door });
        }
    }
}

fn house(scene: &mut Scene) {
    scene.on_enter(build);
    scene.rules((physics3d::step, listen));
}
```

People do not open this door: it gives way to what bumps into it. One that walkers and players open is
[a `Door3d`](doors.md).

The point and the axis are the body's own, and zero is where things stand when the joint is made. Without `.to(..)` a
joint holds on to the world, and with it to another body.

| Joint | Leaves free | Its own settings |
|---|---|---|
| `Hinge3d::new(point, axis)` | Turning about the axis: a door, a lid, a wheel | `stops`, `springs_to` and `motor`, by angle |
| `Slide3d::new(point, axis)` | Moving along the axis: a lift, a drawer | The same, in metres |
| `Ball3d::new(point)` | Turning every way: a link, a tow hitch | `.along(axis)`, then `leans(most)` and `twists(most)` |
| `Weld3d::new()` | Nothing, until it breaks | |
| `Tether3d::new(point, length)` | All but going farther than `length` | `length()`, `set_length`, `taut()` |

- **A spring:** `.springs_to(rest, beats)` pulls back at that many swings a second, at any weight, and stops at its rest.
  `.damped(0.2)` lets it swing past and back.
- **A motor:** `.motor(most)` gives a hinge that many newton metres. A rule then says `turn_to(angle, speed)`,
  `turn_at(speed)` or `let_go()`, in turns a second. On a slide they are `move_to` and `move_at`, in metres a second, and
  the motor has newtons.
- **Friction:** `.friction(0.002)`, an oiled pin, is what a hinge or a slide starts with. A ball starts with 0.02, so a
  chain comes to rest, and a tether with 0.01, so a hook does. At 0 they swing for ever. With 0.02 the door above would
  stay three degrees open.
- **What holds what:** `.to(entity)` holds on to another body. Two joined bodies do not meet each other, unless you add
  `.touching()`. A joint may go to a fixed or a kinematic body too, and follows the kinematic one where a rule moves it.
- **More than one:** an entity has at most one joint of each kind. For more, spawn an entity with no body that holds
  `Hinge3d::new(..).of(this).to(that)`. Two hinges on one door share its weight. Put them on one line, or the door
  cannot turn.

## Build a chain, a crane and a drawbridge

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Jib;

#[derive(Component)]
struct Bridge;

/// What the levers ask for.
#[derive(Resource, Default)]
struct Works {
    swing: Num,
    winch: Num,
    raised: bool,
}

fn build(mut entities: Entities) {
    // Twelve links, the first hung on the world.
    let mut above: Option<Entity> = None;
    for link in 0..12 {
        let at = Transform3d::at(6, num(5.0) - Num::from(link) * 0.2, 0);
        let body = (Body3d::dynamic().mass(2), Collider3d::capsule(0.03, 0.2), Model::capsule(0.03, 0.2));
        let hold = Ball3d::new(vec3(0, 0.1, 0)).to(above);
        above = Some(entities.spawn((at, body.0, body.1, body.2, hold)));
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
    let hinge = Hinge3d::new(vec3(0, 0, 3), vec3(1, 0, 0))
        .stops(Angle::ZERO, Angle::degrees(80))
        .motor(90_000);
    entities.spawn((Transform3d::at(0, 0, -3), deck.0, deck.1, deck.2, hinge, Bridge));
}

fn work(
    works: Res<Works>,
    mut jibs: Query<&mut Hinge3d, With<Jib>>,
    mut lines: Query<&mut Tether3d>,
    tick: Tick,
) {
    for jib in &mut jibs {
        jib.turn_at(works.swing * 0.05);
    }
    for line in &mut lines {
        line.set_length((line.length() + works.winch * tick.dt()).clamp(1, 7));
    }
}

fn raise(works: Res<Works>, mut bridges: Query<&mut Hinge3d, With<Bridge>>) {
    for hinge in &mut bridges {
        hinge.turn_to(Angle::degrees(if works.raised { 80 } else { 0 }), 0.02);
    }
}

fn yard(scene: &mut Scene) {
    scene.on_enter(build);
    scene.rules((work, raise, physics3d::step));
}

pub fn game() -> Game {
    Game::new("Yard").resource(Works::default()).scene(yard)
}
```

A heavy load does not stretch a chain: thirty links of a kilogram each hold fifty tonnes. Crates on a hinged platform come
to rest.

A `Tether3d` holds and draws nothing, and it goes slack when the hook is set down. To draw it, stretch a thin model from
one end to the other, in a rule after the step:

```rust
use thrum::prelude::*;

/// What a line is drawn between.
#[derive(Component)]
struct Cable {
    jib: Entity,
    hook: Entity,
}

fn stretch(mut places: Query<&mut Transform3d>, mut cables: Query<(Entity, &Cable, &mut Model)>) {
    for (me, cable, model) in &mut cables {
        let (Some(jib), Some(hook)) = (places.get(cable.jib), places.get(cable.hook)) else {
            continue;
        };
        let top = jib.position + jib.rotation.rotate(vec3(0, 0, -5));
        let end = hook.position + hook.rotation.rotate(vec3(0, 0.25, 0));
        *model = Model::cuboid(0.04, 0.04, (end - top).length());
        if let Some(place) = places.get_mut(me) {
            place.position = (top + end) / 2;
            place.rotation = Rot3::facing(end - top);
        }
    }
}
```

Spawn it once beside the crane: `(Transform3d::at(0, 0, 0), Model::cuboid(0.04, 0.04, 1), Cable { jib, hook })`.

## Let it break

```rust
use thrum::prelude::*;

#[derive(Event)]
struct Snap {
    at: Vec3,
}

fn lamp() -> impl Spawn {
    let hook = Ball3d::new(vec3(0, 0.4, 0)).breaks_at(1_500);
    (Transform3d::at(0, 4, 0), Body3d::dynamic().mass(12), Collider3d::sphere(0.4), Model::sphere(0.4), hook)
}

fn snap(broken: Events<Broke3d>, mut snaps: Emit<Snap>) {
    for joint in broken.read() {
        snaps.send(Snap { at: joint.point });
    }
}
```

`joint.load()` is the pull a joint carries in newtons, 118 for this lamp at rest, and `joint.torque()` what it bears
against turning, in newton metres. Past `breaks_at` or `breaks_at_torque` it holds nothing, `broken()` is true, and one
`Broke3d` names the entity, the place, the load and the torque. `mend()` takes hold again from where things stand then.
What is still falling fast when it is mended breaks it again.

Despawning the other body breaks a joint too, and the event says so. So does a [fall](acting.md#fall-and-get-up-again): a joint
lets go of somebody who falls, and one made to him before he is up again lets go at once. A joint goes without an event when the entity that
has it is despawned.

## See what holds what

**Joints and wheels** on the [tools page](tools.md#draw-over-the-game) draws them over the game, in its own window. Things
in front of a mark make it fainter and do not hide it.

- **A dot** stands where each joint holds, with a line to each body. Both go from white over yellow to red as the joint
  nears what breaks it. A broken one is grey. A red line joins two points that should be one and are pulled apart.
- **Blue** is how a joint may move: the pin and the arc between the stops of a hinge, the way of a slide, the cone a
  ball leans in. **The needle** shows where it is now, and is red while its motor gives all it has.
- **A tether** is grey while it is slack.
- **A green arrow** stands at each contact, along the push. It is 12 cm longer for ten times the newtons. A body that
  sleeps shows none.
- **A ring** is a [car's](cars.md) wheel: white as it rolls, yellow where its tyre grips best, red as it slides and grey
  in the air. The arrow in it is its load.

An agent gets the same from `thrum mcp`'s [`picture`](agent.md) with `show` of `["physics"]`. The reply lists the joints in
sight, the most loaded first: whose each is, its load, `of_what_breaks_it`, `motor_gives`, and the `pixel` it is drawn at. So a
hinge in the wrong place is a dot away from the edge of its door, a weak motor is a `motor_gives` of 1 on a hinge that has
not got there, and an overloaded chain is red before it parts.

`thrum mcp` also reads every joint of a running game in words. Its `resource` tool on `PhysicsContacts3d` lists them under `joints`: how many
hold, and up to 32 of them, the most loaded first, each with its kind, its entity, whom it holds, its load and torque, and
where it breaks. Its `entity` tool reads one joint's angle or place, its
speed, its stops, and what its motor gives of the most it has.

A joint cannot be made without two things to hold: a `Body3d` on its own entity or on the one `.of(..)` names, and one on
the entity `.to(..)` names. The step refuses it with T0252, which names the entity. It refuses an axis of no length, stops
the wrong way round, and a strength or a friction below zero in the same way.

| What you see | What to change |
|---|---|
| A door jams, or flies out as the scene starts | It overlaps its frame: leave 2 cm. Or its two hinges are not on one line. |
| A sprung door stays a few degrees open | Its pin rubs too much, or its spring is weak: lower `friction`, or raise the beats. |
| A spring shakes | `springs_to` counts swings a second and is no strength. A door wants 0.5 to 2. |
| A motor stops half way | It needs mass × 9.81 × metres from the hinge, and half as much again. |
| Links slip through the bar they hang over | Make them heavier: a hundredth of the load or more. |
| A chain comes apart with no `Broke3d`, or the game stops with T0252 because what hung on it is outside the world | The load weighs over 100,000 times a link, more than the step can hold. Make the links heavier. |
| Joints on one body are slow | They cost with the cube of their number: ten crates welded to a hull take 0.1 ms a tick, a hundred over 30. Weld them to ten ribs and the ribs to the hull, and it is 1.3. Or make one body of up to eight shapes with `Collider3d::compound`. |

## What is not built

Ropes and craft that fly are not built. [Cars](cars.md) are, and [people who fall](acting.md#fall-and-get-up-again). In 2D there are no joints.

[Run on the Mac, in Chrome and on the simulator](run.md)
