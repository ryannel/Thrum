# Rigid bodies in 2D

A rigid body is a thing the engine moves for you: it falls, meets other bodies and the level, bounces,
slides, spins, comes to rest and tells you how hard it met something. Rocks that tumble, crates a
character shoves and a lift that carries them are bodies. A prefab gets a body the same way a spawn does:
list `Body2d` among its components. This chapter gives a prefab a body, puts the step
among a scene's rules, moves bodies from rules and reads their contacts.

The step is tuned for things near a metre across, measured in world units: a crate of 1, a rock of 0.5 to 2,
a person 1.8 tall. Much smaller or much larger things still work, but settle less well.

## Give a prefab a body

A body is one component, `Body2d`, beside the entity's `Collider2d`. The collider is the body's shape, and
the body says how it moves. One entity has one body and one shape, centred on the entity.

```rust
use thrum::prelude::*;

const ROCKS: Layer = Layer::new("rocks");

#[derive(Component)]
struct Rock;

fn rock(at: Vec2, radius: Num) -> impl Spawn {
    (
        Transform2d::at(at.x, at.y),
        Body2d::dynamic().density(2).bounce(0.4).friction(0.3),
        Collider2d::circle(radius).on(ROCKS),
        Rock,
    )
}

fn shard(at: Vec2) -> impl Spawn {
    let points = [vec2(-0.5, -0.3), vec2(0.5, -0.3), vec2(0.6, 0.1), vec2(0, 0.5), vec2(-0.6, 0.1)];
    (Transform2d::at(at.x, at.y), Body2d::dynamic(), Collider2d::polygon(&points))
}
```

A body's shape is any collider: `Collider2d::circle`, `rect`, `capsule` and `Collider2d::polygon`, a convex
polygon of three to eight points, which is for bodies only. A capsule lies along the entity's up, as it does
for a character move.

There are three kinds of body:

- `Body2d::dynamic()` is moved by the step: gravity, contacts and what rules apply move it.
- `Body2d::kinematic()` is moved by a rule. It pushes what is in its way and nothing pushes it: a lift, a
  moving platform, a door.
- `Body2d::fixed()` never moves. It is the static body of other engines; `static` is a word Rust keeps for
  itself, so the call says `fixed`. A level's solid pieces are fixed already, so give a fixed body to a
  thing that is an entity of its own, such as a post or a well.

`Body2d::is_dynamic` and `Body2d::is_kinematic` read the kind back.

A dynamic body's mass and turning inertia come from its shape and `.density(d)`, which is 1 unless you say
otherwise. `.mass(m)` sets the density that gives that mass instead. `mass_now()` reads the mass, and it is
right in the tick the body is spawned, before any step. `.bounce(b)` keeps that share of the speed of
approach, from 0 to 1, and `.friction(f)` is how much a sliding contact resists. `.damping(linear, angular)`
slows a body down a little every tick, as air would. `.moving(velocity)` and `.spinning(turns_per_second)`
start a body in motion.

The game refuses a body it cannot make, at startup by the prefab's name and in the tick by the rule's name:
a body with no collider, a body whose collider has an offset, a polygon of more than eight points or one
that is not convex, and a polygon on an entity with no body.

## Put the step in a scene

The step is a rule of the SDK's own, `physics::step`. Name it once in a scene's rules, where you want it in
the tick: a rule written before it can push bodies, and its push acts in that tick's step; a rule written
after it reads that tick's contacts. A scene whose rules do not name the step does no body work at all.

```rust
use thrum::prelude::*;

const SHATTER: Num = num(6.0);

fn pull(mut bodies: Query<'_, &mut Body2d>) {
    for body in &mut bodies {
        body.accelerate(vec2(1, 0));
    }
}

fn listen(contacts: Events<'_, Contact2d>) {
    for _contact in contacts.read() {}
}

fn field(scene: &mut Scene) {
    scene.physics2d(Physics2d::gravity(vec2(0, -9.81)).report_above(SHATTER).substeps(4));
    scene.rules((pull, physics::step, listen));
}
```

`scene.physics2d(..)` is the one line that says what the step steps with: `Physics2d::gravity(v)`, the
threshold `.report_above(impulse)` above which a contact is reported as pressed, and `.substeps(n)`, how
many smaller steps make each tick. A scene that names the step and has no such line gets gravity of 9.81
units a second a second downward, four sub-steps and no threshold, and with no threshold no press is ever
reported.

`Physics2d` is one resource. A rule reads it with `Res<Physics2d>` and changes it with `ResMut<Physics2d>`:

```rust
use thrum::prelude::*;

fn flip(mut physics: ResMut<'_, Physics2d>, tick: Tick) {
    if tick.every(seconds(5)) {
        let up = physics.gravity_now() * -1;
        physics.set_gravity(up);
        let threshold = physics.report_above_now();
        physics.set_report_above(threshold.unwrap_or(num(10.0)));
    }
}

fn sub_steps(physics: Res<'_, Physics2d>) -> u8 {
    physics.substeps_now()
}
```

`gravity_now()` and `set_gravity` read and change gravity; `report_above_now()` and `set_report_above` the
threshold. A rule reads the sub-steps with `substeps_now()` and cannot change them: they are part of what
makes two machines step alike, so only the scene sets them.

Each dynamic body takes its share of gravity: `.gravity_scale(share)` is 1 unless you say otherwise, and a
body with a share of 0 floats.

## Move a body from a rule

A rule changes a body by calling it. Each of these acts in the next step:

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Ball;

fn kick(mut balls: Query<'_, (&mut Body2d, &Transform2d), With<Ball>>, tick: Tick) {
    for (body, at) in &mut balls {
        let top = at.position + vec2(0, 0.5);
        if tick.every(seconds(2)) {
            body.set_velocity(vec2(3, 0));
            body.set_spin(0.5);
        }
        body.push(vec2(0, 2));
        body.push_at(vec2(1, 0), top);
        body.impulse(vec2(0, 1));
        body.impulse_at(vec2(1, 0), top);
        body.accelerate(vec2(0, 2));
        let (_velocity, _spin) = (body.velocity(), body.spin());
    }
}
```

- `set_velocity(v)` and `set_spin(turns_per_second)` set the motion outright. `velocity()` and `spin()`
  read it; a spin is in turns a second, counterclockwise.
- `push(force)` applies a force at the body's centre for this tick, and `push_at(force, point)` at a point
  in the world, which also turns the body.
- `impulse(i)` and `impulse_at(i, point)` change the velocity at once, by the impulse over the mass.
- `accelerate(a)` changes the velocity as gravity does, whatever the body weighs, so a well that pulls
  every rock alike needs no mass.

A rule's write to a body's `Transform2d` means a different thing for each kind:

- For a dynamic body it is a teleport: the body stands where you put it, with the velocity it had.
- For a kinematic body it is a move the step carries out across the tick. The body pushes what is in its
  way and ends the tick exactly where the rule put it, with the turn the rule gave it.
- For a fixed body it moves the body, and wakes what rests on it.

After the step, every body's entity holds the body's place and turn in its `Transform2d`, so its sprite
is drawn where the body is, and a rolling ball turns as it rolls.

## An upright body for a character

`.upright()` makes a dynamic body that never turns: contacts and forces move it and do not tip it over, as
a character standing on its feet should.

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Walk {
    #[bind(Keys::A_D)]
    x: Axis,
}

fn worker(joined: Joined) -> impl Spawn + use<> {
    (
        Transform2d::at(Num::from(joined.player.index()) * 2, 1),
        Body2d::dynamic().mass(70).friction(0.9).upright(),
        Collider2d::capsule(0.4, 1.8),
    )
}

fn walk(body: &mut Body2d, input: &Walk) {
    let fall = body.velocity().y;
    body.set_velocity(vec2(*input.x * num(4.0), fall));
}

fn yard(scene: &mut Scene) {
    scene.players().spawn(worker).control(walk);
    scene.rules(physics::step);
}
```

## Read a contact

The step reports what touched as `Contact2d` events, read with `Events<Contact2d>` in a rule after it.
A contact's `kind` is a `ContactKind`:

- `ContactKind::Began` when a pair begins to touch,
- `ContactKind::Pressed` in each tick the pair's normal impulse is above the scene's threshold,
- `ContactKind::Ended` when the pair stops touching, or one of them is gone.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Crate;

#[derive(Resource, Default)]
struct Thumps {
    loud: u32,
    on_the_ground: u32,
}

fn thump(contacts: Events<'_, Contact2d>, crates: Query<'_, (), With<Crate>>, mut thumps: ResMut<'_, Thumps>) {
    for contact in contacts.read() {
        if contact.kind == ContactKind::Pressed && contact.impulse > num(20.0) {
            thumps.loud += 1;
        }
        if contact.kind == ContactKind::Began && contact.b.is_none() && contact.speed > num(1.0) {
            thumps.on_the_ground += 1;
        }
        for hit in contact.entities().filter(|&entity| crates.get(entity).is_some()) {
            let _partner = contact.other(hit);
            let _ = contact.involves(hit);
        }
        let _ = (contact.a, contact.point, contact.normal);
    }
}
```

`a` is the entity with the lower identity and `b` the other, or `None` where `a` met the level. Each
contact carries the `point` where they met, the `normal` pointing from `a`, the `speed` of approach along
it and the `impulse` of the tick, which is how hard they met. `entities()` gives the one or two entities,
`involves(e)` says whether `e` is one of them, and `other(e)` gives the entity `e` met, or `None` for the
level.

## Bodies and the level

Every body meets every other body and the level's solid pieces, whatever their layers. A collider's layer
is for `Space2d`, which finds a body as it finds any collider. A one-way piece of the level is a thin solid
shelf to a body: a body lands on it from above.

A collider on an entity with no body detects and never pushes: `Space2d` finds it, the step
does not move it and bodies pass through it. Use one for a trigger zone or a pickup.

## Bodies and parts

A collider on a child goes where its parent takes it, turned and scaled, and `Space2d` finds it there. It
adds nothing to the parent's body: a body has the one shape on its own entity.

A child can have a body of its own. The step moves it in the world, among the other bodies, and writes its
`Transform2d` back relative to its parent. A kinematic body on a character's arm is a shield that shoves what
the arm swings it into. A dynamic body on a moving parent is carried with it and falls and collides as it
goes; nothing joins the two, so detach it to throw it.

The step takes a body's place and turn and not its scale. Size a body with its collider, and keep the
`scale` of a body and of what it is attached to at 1, so that `Space2d` and the picture agree with it.

## Sleep

A body that has been still for half a second falls asleep with everything it rests on and against, its
island, and the step does no work for it until something wakes it. `asleep()` reads it. Every call that
moves a body wakes its whole island, and so does `wake()` and a write to its `Transform2d`. A rule that
only borrows a body mutably, and calls none of these, wakes nothing, so a rule may visit every body every
tick and a settled pile still sleeps.

```rust
use thrum::prelude::*;

fn stir(mut bodies: Query<'_, &mut Body2d>, tick: Tick) {
    for body in &mut bodies {
        if body.asleep() && tick.every(seconds(4)) {
            body.wake();
        }
    }
}
```

## A character among bodies, in a match

In a match, bodies are confirmed state, as a crowd is: every machine steps them alike and no dynamic body is
run ahead. A character can live among bodies in two ways.

- **As a kinematic body.** Its control function moves it with the level's `move_shape` and `follow`, as in
  [the levels chapter](levels.md), and takes no `Body2d`. It runs ahead on the player's own screen as any
  character does, and on every machine the step carries its body to the confirmed place, where it pushes
  crates and is not pushed.
- **As an upright dynamic body**, steered through its `Body2d` as above. Such a control function cannot run
  ahead, so with multiplayer on its line says `.unpredicted()`, and the character answers at the confirmed
  tick. Alone, the same game needs no such mark.

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Walk {
    #[bind(Keys::A_D)]
    x: Axis,
}

const GROUND: Layer = Layer::new("ground");

fn walker(_: Joined) -> impl Spawn + use<> {
    (Transform2d::at(0, 1), Body2d::kinematic(), Collider2d::rect(0.8, 1.6))
}

fn walk(at: &mut Transform2d, input: &Walk, level: Level2d<'_>, tick: Tick) {
    let moved = level
        .move_shape(at.position, &Collider2d::rect(0.8, 1.6), vec2(*input.x * 4 * tick.dt(), 0))
        .on(GROUND);
    at.follow(&moved);
}

fn rider(_: Joined) -> impl Spawn + use<> {
    (Transform2d::at(0, 1), Body2d::dynamic().mass(70).upright(), Collider2d::capsule(0.4, 1.6))
}

fn drive(body: &mut Body2d, input: &Walk) {
    let fall = body.velocity().y;
    body.set_velocity(vec2(*input.x * 4, fall));
}

fn ahead(scene: &mut Scene) {
    scene.players().spawn(walker).control(walk);
    scene.rules(physics::step);
}

fn confirmed(scene: &mut Scene) {
    scene.players().spawn(rider).control(drive).unpredicted();
    scene.rules(physics::step);
}
```

## What is not built

- Joints, which pin two bodies together, are not built.
- A body has one shape; a body of several shapes is not built.
- Which bodies meet which, by layer, is not built: every body meets every other.
- A body's own report threshold is not built; the scene's threshold is the only one.
- A body cannot pass up through a one-way piece; to a body it is a thin solid shelf.
- `Space2d` does not meet a turned rect or capsule, or a polygon, exactly: it finds a turned rect or capsule
  as if it were not turned, and a polygon by the circle around it.
- Nothing stops two small bodies moving fast from passing through each other.

[Run on the Mac, in Chrome and on the simulator](run.md)
