# Rigid bodies

A rigid body is a thing the engine moves for you: it falls, meets other bodies and the level, bounces,
slides, spins, comes to rest and tells you how hard it met something. Rocks that tumble, crates a
character shoves and a lift that carries them are bodies. A prefab gets a body the same way a spawn does:
list `Body2d` among its components. This chapter gives a prefab a body, puts the step
among a scene's rules, moves bodies from rules and reads their contacts.

It is written for 2D. A 3D game has the same bodies under the same names, with `3d` for `2d`, and
[Bodies in 3D](#bodies-in-3d) says what differs.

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
slows a body down a little every tick, as air would, and a ball on level ground rolls for ever without it.
`.moving(velocity)` and `.spinning(turns_per_second)` start a body in motion. A piece of the level has a
friction and a bounce [on its layer](#ice-rubber-and-a-moving-deck), which says too how two of them meet.

The game refuses a body it cannot make, at startup by the prefab's name and in the tick by the rule's name:
a body with no collider, a body whose collider has an offset, a polygon of more than eight points or one
that is not convex, a density or mass that is not above zero, and a polygon on an entity with no body.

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
  read it; a spin is in turns a second, counterclockwise. For a kinematic body that a rule moves by its
  `Transform2d` they tell how it went in the last step.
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

## Ice, rubber and a moving deck

A piece of the level is as slippery and as bouncy as the layer you put it on says, and one that says nothing has
a friction of 0.6 and no bounce:

```rust
use thrum::prelude::*;

const TRACK: Layer = Layer::new("track");

fn course(mut level: LevelMut3d) {
    let slab = Model::cuboid(8, 0.5, 20);
    level.add(slab.material(Color::hex(0xcfe3ee)), vec3(0, 0, 0), TRACK.friction(0.02));
    level.add(Model::cuboid(0.4, 0.6, 20).material(Color::RED), vec3(4, 0.4, 0), TRACK.bounce(0.8));
}

fn pond(scene: &mut Scene) {
    scene.ground(Ground::flat().on(TRACK.friction(0.02)));
}
```

`add_box`, `load`, `add_rect`, `add_segment` and a tileset's `solid` and `one_way` take the same. A question still
asks for `TRACK`, and finds them all. The value is a `SolidLayer`, so a game with much ice
names it once, as `fn ice() -> SolidLayer { TRACK.friction(0.02) }`.

Two things that touch share one friction and one bounce, whichever of them is a body:

- **The friction** is the square root of the product of the two, so ice is slippery under everything. A crate of 0.6
  on ice of 0.02 slides as on 0.11: from 3 metres a second it goes 4.2 m, and on a floor of 0.6 it goes 0.8 m.
- **The bounce** is that of the bouncier of the two. A dead ball comes back from a kerb of 0.8 at eight tenths of the
  speed it came with, and from a drop to 0.64 of the height, which is the square. Under a metre a second nothing
  bounces, so that a ball comes to rest.

**What stands on a kinematic body goes with it.** Friction takes a crate along. A ball would only be set rolling, and
a real one is left behind with two sevenths of the speed that its deck gains. A player takes the deck for the ground, so
here a ball rides: it stays where it rests, goes round with a turntable, and rolls on a deck as it would if the deck
stood still, damped toward the deck's speed and not toward a standstill. A slippery deck slides away under it, a ball that
jumps takes the deck's speed along, and a deck that turns about at once leaves a ball as far behind as a crate. A wall or
a rope that stays behind holds a ball back as it does a crate, and the deck takes it again when it can.
`.rolls_free()` gives you the real ball.

Only the kinematic body itself takes a ball along, so one on a crate on the deck rolls off when the deck starts. A
turntable does not turn the way in which a ball rolls, so the ball's path over the table curves.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Ferry;

fn dock(mut entities: Entities) {
    entities.spawn((
        Transform3d::at(0, 0, 0),
        Body3d::kinematic(),
        Collider3d::cuboid(4, 0.4, 4),
        Model::cuboid(4, 0.4, 4),
        Ferry,
    ));
    entities.spawn((
        Transform3d::at(1, 0.7, 0),
        Body3d::dynamic(),
        Collider3d::sphere(0.5),
        Model::sphere(0.5),
    ));
}

fn sail(mut ferries: Query<&mut Transform3d, With<Ferry>>, tick: Tick) {
    for at in &mut ferries {
        at.position.x = 5 - Angle::turns(tick.in_scene() / seconds(8)).cos() * 5;
    }
}

fn harbour(scene: &mut Scene) {
    scene.on_enter(dock);
    scene.rules((sail, physics3d::step));
}

#[test]
fn the_ball_stays_on_the_ferry() -> Result {
    let mut game = Game::new("Harbour").component::<Ferry>().scene(harbour).test()?;
    game.step_for(seconds(8))?;
    let ferry = game.single::<With<Ferry>>()?;
    let ball = game.single::<(With<Body3d>, Without<Ferry>)>()?;
    let along = game.get::<Transform3d>(ball)?.position.x - game.get::<Transform3d>(ferry)?.position.x;
    assert!((along - 1).abs() < 0.1, "it is still a metre from the middle, not {along:?}");
    Ok(())
}
```

A rule that steers a ball reads how fast it goes over its floor as `ball.velocity() - ball.floor_velocity()`. The second
is how fast the floor takes the ball along: zero on a floor that stands still, in the air, and for a ball that a wall
holds. `set_velocity(Vec3::ZERO)` stops a ball, and a moving floor under it then takes it along anew.

A character moved by `move_shape` has no friction and slides on nothing. Its own rule reads the layer it stands on.
[How it rides a deck](levels3d.md#move-a-character) is in that rule too.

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
`Transform2d` back relative to its parent:

- A kinematic child goes where its parent takes it, and shoves what is in the way: a shield on a character's arm.
  Its own velocity and spin come on top. A lift with a velocity climbs the mast of a ship that sails, and a rotor
  with a spin turns on a helicopter that flies, at the rate they have on one that stands. You give the velocity in
  the world, as for any body, and it goes round with the parent as that turns. A rule that writes the child's own
  `Transform2d` moves it there in that tick instead.
- A dynamic child is carried by a parent that a rule moves, and falls and collides as it goes. A parent that moves
  by its own body carries it nowhere: the step moves each by itself. Nothing joins the two, so detach the child to
  throw it.

A body's shape takes the scale of its own `Transform2d` and of its parents, so it is as large to the step as
it looks, and `Space2d` agrees. One scaled to nothing leaves the world, so what stood on it falls, and it is
back, at rest, as it grows again.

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

## When a step is refused

A step that cannot be taken stops the game with T0252, the entity, the reason and what to do, and the world stays
as the last good tick left it. It happens to a body whose numbers are no longer finite and to one that left the
world: a body that falls past the level falls for ever, and after a minute or so it is out of reach. Despawn what
falls below the level, as this rule does, or catch it with a floor.

```rust
use thrum::prelude::*;

fn lost(bodies: Query<'_, (Entity, &Transform2d), With<Body2d>>, mut entities: Entities<'_>) {
    for (body, at) in &bodies {
        if at.position.y < -100 {
            entities.despawn(body);
        }
    }
}
```

## See what a pile is doing

`thrum mcp` reads a running game's bodies. Its `resource` tool reads `PhysicsContacts` in a 2D game and
`PhysicsContacts3d` in a 3D one: how many bodies the last step found awake and asleep, how many it woke and
put to sleep, how many contacts it solved and the deepest overlap it left, and then the pairs that touch, the
hardest pressed first, each with its two entities, its contact points and its impulse. In 3D it lists the
[joints](joints.md) too, the most loaded first. Its `entity` tool reads
one body's kind, velocity, spin, mass and whether it sleeps. What a step costs is the time of the rule
`physics::step` or `physics3d::step` in the `profile` tool.

## Bodies in 3D

`Body3d` goes beside a `Collider3d` and a `Transform3d`. `scene.physics3d(..)`, `Physics3d`, `physics3d::step`
and `Contact3d` do what this chapter says of their 2D twins, with the same defaults: gravity of 9.81 metres a
second a second down, four sub-steps, a density of 1, a friction of 0.6 and no bounce. Units are metres, and the
calls of a body are the same ones, by the same names.

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");

/// The hardest blow so far.
#[derive(Resource, Default)]
struct Hardest(Num);

fn yard(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.physics3d(Physics3d::default().report_above(20));
    scene.on_enter(stack);
    scene.rules((throw, physics3d::step, thump));
}

fn stack(mut entities: Entities) {
    for level in 0..10 {
        entities.spawn((
            Transform3d::at(0, Num::from(level) + num(0.5), 0),
            Body3d::dynamic(),
            Collider3d::cuboid(1, 1, 1),
            Model::cuboid(1, 1, 1),
        ));
    }
}

fn throw(mut entities: Entities, tick: Tick) {
    if tick.every(seconds(5)) {
        entities.spawn((
            Transform3d::at(-8, 3, 0),
            Body3d::dynamic().density(8).moving(vec3(20, 2, 0)),
            Collider3d::sphere(0.6),
            Model::sphere(0.6),
        ));
    }
}

fn thump(contacts: Events<Contact3d>, mut hardest: ResMut<Hardest>) {
    for contact in contacts.read().filter(|contact| contact.kind == ContactKind::Pressed) {
        hardest.0 = hardest.0.max(contact.impulse);
    }
}

#[test]
fn the_stack_comes_to_rest() -> Result {
    let mut game = Game::new("Yard").resource(Hardest::default()).scene(yard).test()?;
    game.step_for(seconds(2))?;
    for body in game.find::<With<Body3d>>() {
        assert!(game.get::<Body3d>(body)?.asleep());
    }
    Ok(())
}
```

What differs in 3D:

- **Shapes.** A body takes its collider as it is: a sphere, a capsule, a box, the hulls of a
  [model](models.md#say-how-solid-it-is) or a compound of up to eight of them, each with its offset and its turn, at the
  scale of the entity's `Transform3d`. A crate can stand on its entity's
  origin with `.standing()`, and a hammer is a compound with a heavy head: its centre of mass and how it turns
  come from where its parts are. `Collider3d` has no polygon.
- **Parts.** A child's body is stepped in the world and its `Transform3d` stays relative to its parent, as
  [in 2D](#bodies-and-parts). Its shape takes its parents' scale as well as its own, so a part of a grown
  machine is as large to the step as it looks. A part whose parent shrinks to nothing leaves the world until the
  parent grows. Its own scale may never be 0.
- **Spin** is a `Vec3`: the axis the body turns about, as long as the turns a second. `spinning(vec3(0, 0.5, 0))`
  turns a top half a turn a second.
- **Sensors.** A body whose collider is a `.sensor()` pushes nothing and nothing pushes it. Its contacts say who is
  in it: they begin and end like any other, with `contact.sensor` true and no impulse. Give a doorway that never
  moves `Body3d::fixed()`. A sensor does not report the level.
- **The level** is every solid piece of it: terrain, solid models, boxes and the scene's ground, which is solid once
  it is on a layer, as in `Ground::flat().on(GROUND)`. The layer says how slippery and how bouncy a piece
  [is](#ice-rubber-and-a-moving-deck). A body can roll over the seams of a terrain or a row of boxes without tripping on them.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Doorway;

#[derive(Resource, Default)]
struct Entered(u32);

fn hammer(at: Vec3) -> impl Spawn {
    let shape = Collider3d::compound(&[
        Collider3d::cuboid(0.1, 1, 0.1),
        Collider3d::cuboid(0.5, 0.25, 0.25).offset(0, 0.6, 0),
    ]);
    (
        Transform3d::at(at.x, at.y, at.z),
        Body3d::dynamic().mass(4).spinning(vec3(0, 0, 1)),
        shape,
    )
}

fn doorway() -> impl Spawn {
    (Transform3d::at(4, 1, 0), Body3d::fixed(), Collider3d::cuboid(1, 2, 2).sensor(), Doorway)
}

fn count(contacts: Events<Contact3d>, doors: Query<(), With<Doorway>>, mut entered: ResMut<Entered>) {
    for contact in contacts.read() {
        let door = contact.entities().any(|entity| doors.get(entity).is_some());
        if contact.sensor && door && contact.kind == ContactKind::Began {
            entered.0 += 1;
        }
    }
}
```

A character pushes crates in the same two ways as in 2D. An upright dynamic body is steered by its velocity and is
pushed back; a kinematic one goes where the level's `move_shape` lets it, and pushes whatever is in its way.

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Walk {
    #[bind(Keys::A_D)]
    x: Axis,
}

const GROUND: Layer = Layer::new("ground");

fn worker(_: Joined) -> impl Spawn {
    (
        Transform3d::at(0, 0, 0),
        Body3d::dynamic().mass(70).upright(),
        Collider3d::capsule(0.4, 1.8).standing(),
    )
}

fn walk(body: &mut Body3d, input: &Walk) {
    let fall = body.velocity().y;
    body.set_velocity(vec3(input.x * 4, fall, 0));
}

fn yard(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.players().spawn(worker).control(walk);
    scene.rules(physics3d::step);
}
```

### Fast bodies in 3D

A fast small body does not pass through a thin wall. The step sweeps each body along its way through the tick, so
a ball at 200 metres a second stops at a wall of four centimetres. It does not matter whether the ball was thrown,
pushed or struck, whether the wall is the level's, fixed, kinematic or dynamic, or which of the two moves. A ball
that only flies past the corner of a crate is not touched by it. Four limits remain:

- The sweep follows the way of a body and not its spin, so a corner of a thing that spins very fast can be through a
  thin wall for a tick, though never its middle.
- A thing that turns more than about two times a second, as the blade of a fan, is swept as if it did not turn, so it
  can pass over something small.
- A body pressed between a moving wall and one that stands has nowhere to go. It stays in front of the one that
  stands, and the moving one passes over it.
- A tick reports the places where bodies end, so a sensor thinner than a body's way in one tick can be missed. Make a
  gate as deep as the fastest thing goes in a tick, which is one metre at 60 metres a second.

## A character among bodies, in a match

In a match every machine steps the bodies alike, and [what a player does to them shows at
once](multiplayer.md#what-answers-at-once): the car they drive, the crate they push, the ball they throw. A character
can live among bodies in two ways, and both answer at once.

- **As a kinematic body.** Its control function moves it with the level's `move_shape` and `follow`, as in
  [the levels chapter](levels.md), and takes no `Body2d`. The step carries its body to that place, where it pushes
  crates and is not pushed.
- **As an upright dynamic body**, steered through its `Body2d` as above. It pushes and is pushed.

The choice matters in a crowd that is [too much to play ahead](multiplayer.md#a-crowd-is-too-much-to-play-ahead). A
kinematic character still runs ahead alone there, and a dynamic one answers when the host has confirmed it.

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

fn on_foot(scene: &mut Scene) {
    scene.players().spawn(walker).control(walk);
    scene.rules(physics::step);
}

fn riding(scene: &mut Scene) {
    scene.players().spawn(rider).control(drive);
    scene.rules(physics::step);
}
```

## What is not built

- Joints in 2D are not built. In 3D [doors, chains and cranes](joints.md) are.
- In 2D a body has one shape; a body of several shapes is not built. In 3D it is.
- Which bodies meet which, by layer, is not built: every body meets every other.
- A body's own report threshold is not built; the scene's threshold is the only one.
- A body cannot pass up through a one-way piece; to a body it is a thin solid shelf.
- `Space2d` does not meet a turned rect or capsule, or a polygon, exactly: it finds a turned rect or capsule
  as if it were not turned, and a polygon by the circle around it.
- In 2D nothing stops two small bodies moving fast from passing through each other. In 3D the step does.

[Run on the Mac, in Chrome and on the simulator](run.md)
