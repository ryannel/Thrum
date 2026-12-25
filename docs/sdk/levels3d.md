# Levels and character moves in 3D

A 3D level is the fixed part of a 3D scene: its ground, its terrain, and the boxes and models that do
not move. Rules ask it where a moving character stops, what a ray meets and how high the ground is.
Everything here is the 2D call with a 3 on it and a `Vec3` for a `Vec2`, so
[levels in 2D](levels.md) is worth reading first. Lengths are in metres, `y` is up, and `-z` is ahead.

All of it is portable: a rule may use it in a match, a replay finds the same answers, and a test runs it
with no window.

## Give the scene something to stand on

`Ground::flat().on(layer)` is level ground at height zero, out to the horizon. `LevelMut3d` adds the
rest, in `on_enter` or in any later rule.

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");
const START: Mark = Mark::new("start");

fn build(mut level: LevelMut3d) {
    // Drawn, and solid by its own shape.
    let crate_model = Model::cuboid(1, 1, 1).material(Color::GREY);
    level.add(crate_model, Transform3d::at(3, 0.5, -4), GROUND);
    level.add(Model::cylinder(0.4, 6), Transform3d::at(-2, 3, -6), GROUND);
    // Drawn only, and solid only.
    level.place(Model::sphere(0.6).material(Color::hex(0x4f7a3a)), vec3(5, 0.4, 2));
    level.add_box(vec3(0, 5, -20), vec3(40, 10, 1), GROUND);
    level.set_mark(START, vec3(0, 0, 6));
}

fn yard(scene: &mut Scene) {
    scene.camera(Camera3d::looking_at([0.0, 8.0, 14.0], [0.0, 1.0, 0.0]));
    scene.ground(Ground::flat().on(GROUND));
    scene.on_enter(build);
}
```

Only a scene with a `Camera3d` shows its level. Without one, or in a 2D game, the level is solid and not
drawn, and `thrum check` and the log say so.

Bodies slide and bounce on a piece as its layer says: `GROUND.friction(0.02)` is ice and `GROUND.bounce(0.8)` rubber,
in the place of `GROUND` in any of these calls. [Ice, rubber and a moving deck](bodies.md#ice-rubber-and-a-moving-deck)
gives the rules.

A box is solid exactly. A sphere, a capsule and a cylinder are solid by a mesh of flat sides whose
corners lie on the round, from 12 sides for a small one to 64 for a large one. A ramp is a box that
faces up its slope: `Transform3d::at(0, 1, -6).facing(vec3(0, 1, -2))`. A [model from a file](models.md#say-how-solid-it-is) is
as solid as it looks, so what is open in it is open. A whole place can be [made in Blender](levelfiles.md) and brought in as one file.

Turn a piece about any axis with `Rot3::about(Vec3::X, Angle::degrees(90))`, which turns as a right hand
curls when its thumb points along the axis, and give it to a place with `rotated`:
`Transform3d::from(place).rotated(rotation)`.

A piece from `add`, or a terrain, also keeps an [orbiting camera](scenes3d.md#cameras) out of it. One from
`place` or `add_box` does not: a character and the camera go through what is only drawn, and nobody sees
the wall that is only solid.

Save a changed level while the game runs, and the pieces that changed show where they stand. The world goes
on: what play took out stays out, and what play added stays. A level that is refused, with T0607 or T0609,
leaves the one that stands as it was, and the reload says why. What is compared is the level that the
scene's `on_enter` rules make, so a level that a later rule has loaded in its place stays as it is.

Each call returns a `LevelPiece` for `remove`. A level is part of the world, so an edit is saved,
rewound and sent to a late joiner like any other change. The scene's `level_shapes` limit counts 3D
pieces too, and a [level file](levelfiles.md) has room of its own beside it.

Rolling ground is a `Terrain`: rows of heights in metres, a fixed distance apart, centred on the
origin. It is drawn in its `material` as well as solid. `load` replaces the level with it, so load it first and
add to it after.

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");

fn dunes(mut level: LevelMut3d) {
    let wave = |at: i32| Angle::turns(Num::from(at) / 16).sin();
    let heights = (0..65).map(|z| (0..65).map(move |x| wave(x) * wave(z) * 2));
    let sand = Terrain::from_heights(heights, 1).material(Color::hex(0xd8b47a));
    level.load(&sand, GROUND);
}
```

For a whole valley, shape the scene's own ground with a function and lay grass, rock and snow on it: see
[Hills with soils](worlds.md).

A `Terrain` can also be a field of a content record, written as `(cell: 1.0, heights: [[0.0, 1.0], [1.0, 2.0]])`.

## Move a character

A character is an entity with a `Collider3d`. `capsule` takes a radius and a full height, and
`.standing()` puts the entity's position at the foot. Each tick a rule works out a velocity, moves the
shape that far, keeps what is left of the velocity and follows the move.

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");
const PEOPLE: Layer = Layer::new("people");

#[derive(Actions)]
struct Steer {
    #[bind(Keys::WASD, Pad::LEFT_STICK)]
    go: Stick,
    #[bind(Key::Space, Pad::SOUTH)]
    jump: Button,
}

#[derive(Component, Default)]
struct Walker {
    velocity: Vec3,
    on_floor: bool,
}

fn hero(joined: Joined) -> impl Spawn {
    (
        Transform3d::at(joined.player.index(), 0, 6),
        Collider3d::capsule(0.35, 1.8).standing().on(PEOPLE),
        Walker::default(),
    )
}

fn walk(
    at: &mut Transform3d,
    walker: &mut Walker,
    shape: &Collider3d,
    steer: &Steer,
    level: Level3d,
    tick: Tick,
) {
    let mut velocity = vec3(steer.go.x * 5, walker.velocity.y, -steer.go.y * 5);
    if steer.jump.pressed && walker.on_floor {
        velocity.y = num(7.0);
    }
    velocity.y -= tick.dt() * 20;

    let moved = level.move_shape(at.position, shape, velocity * tick.dt()).on(GROUND);

    walker.velocity = moved.slide(velocity);
    walker.on_floor = moved.on_floor();
    at.follow(&moved);
}

fn yard(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.players().spawn(hero).control(walk);
}
```

That one chain slides along walls, stands on slopes, climbs stairs and stays down when it walks down
them. Its defaults suit a person, and each can be set between `move_shape` and `on`:

| Setting | Unless said | What it does |
|---|---|---|
| `.max_slope(angle)` | 45 degrees | The steepest ground that is a floor. Steeper ground is a wall. |
| `.step_up(metres)` | 0.3 | The highest step climbed without a jump. Anything higher is a wall. Zero climbs none. |
| `.snap_down(metres)` | 0.3 | The deepest drop walked down instead of fallen off. Zero follows none. |
| `.up(direction)` | `Vec3::UP` | What counts as a floor and what as a ceiling. |

A move that rises is never held down, so a jump leaves the ground. `Moved3d` says what the move met:
`on_floor()`, `on_ceiling()`, `wall()` with the wall's normal, `blocked()`, and `contacts()` in the
order they were met.

Two sizes to build by:

- A character rides 12 mm above its floor, and its position is given at the floor. Leave a doorway or a
  low ceiling 2 cm more than its height: a character 1.8 m tall passes under 1.82 m and is stopped by
  1.81 m.
- A barrier needs to be higher than `step_up` and nothing more. At the default, 0.3 m is a step and
  0.35 m is a wall, at any speed and from any side.

A character put down in the ground by no more than `step_up`, or caught by a floor that rises, is lifted
to stand on it. Nothing else pushes a character out of something solid. One that begins inside a wall
can walk out and gets no deeper, and one that begins a metre under the ground walks about down there, so
take a start from a mark or from `level.ground_height`. A spawn function may ask the level. It then
borrows, so its return type is `-> impl Spawn + use<>`:

```rust
use thrum::prelude::*;

const PEOPLE: Layer = Layer::new("people");
const START: Mark = Mark::new("start");

fn hero(joined: Joined, level: Level3d) -> impl Spawn + use<> {
    let start = level.mark(START) + vec3(joined.player.index(), 0, 0);
    (
        Transform3d::from(start),
        Collider3d::capsule(0.35, 1.8).standing().on(PEOPLE),
    )
}
```

`Space3d::move_shape` is the same move, stopped by other entities' colliders too. Name the mover with
`except`. In a player's own control function, `Entity` is the character it moves. A rule takes eight
parameters at most, so a walk that needs more groups some in a struct that derives
[`Params`](rules.md#bundle-parameters-a-rule-needs):

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");
const PEOPLE: Layer = Layer::new("people");

#[derive(Actions)]
struct Steer {
    #[bind(Keys::WASD, Pad::LEFT_STICK)]
    go: Stick,
}

fn walk(me: Entity, at: &mut Transform3d, shape: &Collider3d, steer: &Steer, space: Space3d, tick: Tick) {
    let step = vec3(steer.go.x * 5, -5, -steer.go.y * 5) * tick.dt();
    let moved = space.move_shape(at.position, shape, step).except(me).on((GROUND, PEOPLE));
    at.follow(&moved);
}
```

A moving deck carries whoever stands on it when the rule adds the deck's own motion:

```rust
use thrum::prelude::*;

const SOLID: Layer = Layer::new("solid");

#[derive(Component, Default)]
struct Rider {
    fall: Num,
    deck: Option<Entity>,
}

fn ride(
    space: Space3d,
    mut riders: Query<(Entity, &mut Transform3d, &mut Rider, &Collider3d)>,
    tick: Tick,
) {
    // Runs after the rule that moves the decks.
    for (me, at, rider, shape) in &mut riders {
        rider.fall -= tick.dt() * 20;
        let carried = rider.deck.map_or(Vec3::ZERO, |deck| space.motion_of(deck).delta());
        let step = Vec3::UP * rider.fall * tick.dt() + carried;
        let moved = space.move_shape(at.position, shape, step).except(me).on(SOLID);
        rider.deck = moved.floor().and_then(|floor| floor.entity);
        rider.fall = moved.slide(Vec3::UP * rider.fall).y;
        at.follow(&moved);
    }
}
```

Move the decks first, as in `scene.rules((sail, ride))`: `motion_of` tells how far a deck has gone this
tick, and that is nothing until its own rule has run. A rider that runs first is still lifted by a rising
deck, a tick behind it, and is left behind by one that slides. Riders in each other's way, or on
each other's shoulders, rise together, and only the level holds one down.

`Collider3d` has `sphere`, `capsule`, `cuboid` and `compound`, which joins up to eight of them into one
answer. `Model::collider()` gives the hulls of a [model from a file](models.md#say-how-solid-it-is). `offset` and `turned` place a shape about its entity and act in the order they are written.
`sensor` makes a collider that is found and never stops a move. Only a single sphere, capsule or cuboid
can be moved.

## Ask what is near, in sight and underfoot

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");
const PEOPLE: Layer = Layer::new("people");

#[derive(Component)]
struct Guard {
    alarmed: bool,
}

fn watch(space: Space3d, mut guards: Query<(Entity, &Transform3d, &mut Guard)>) {
    for (me, at, guard) in &mut guards {
        let eye = at.position + Vec3::UP * num(1.6);
        let seen = space.nearest(eye).on(PEOPLE).except(me).within(12).first();
        guard.alarmed = seen.is_some_and(|person| {
            let hidden = space.ray(eye, person.position + Vec3::UP).on(GROUND).first_hit();
            hidden.is_none()
        });
    }
}

fn settle(level: Level3d, mut things: Query<&mut Transform3d, With<Guard>>) {
    for at in &mut things {
        if let Some(height) = level.ground_height(at.position.x, at.position.z) {
            at.position.y = height;
        }
    }
}
```

| Question | Call |
|---|---|
| Which entities overlap this one | `space.touching(entity)` |
| Which are within a distance of a point | `space.within(point, radius)` |
| Which is nearest | `space.nearest(point)` |
| What a line of sight or a thrown ball meets | `space.ray(from, to)`, `space.sweep_sphere(from, to, radius)` |
| What an entity ran into on its way this tick | `space.motion_of(entity).sweep()` |
| Where things were as the tick began | `space.at_tick_start()` |
| How high the ground is here | `level.ground_height(x, z)` |
| Whether a point is inside something solid | `level.solid_at(point)` |
| Whether a shape would stand here | `level.standing(at, &shape)` |

Narrow an answer with `.on(layers)` and `.except(entity)`. Read it with `first()`, `any()`, `count()` or
`iter()` for entities, and `first_hit()` or `hits()` along a path. A `Hit3d` has the point, the normal,
the `surface` as `Surface::Floor`, `Surface::Wall` or `Surface::Ceiling`, and the entity, or none for the
level.

These are the types to name when a helper function takes an answer:

| Type | What gives it |
|---|---|
| `Found3d`, `Near3d` | `within`, `touching` and `nearest`; each entity found, with its `position` and `distance` |
| `Swept3d`, `Hit3d` | `ray` and `sweep_sphere`; each thing met on the way |
| `Motion3d` | `motion_of`, with `delta()`, how far the entity moved this tick |
| `Moved3d` | `move_shape` |
| `FoundPieces3d`, `Touched3d` | `level.touching(at, &shape)`; each piece and its layer |
| `Bounds3d` | `level.bounds()`, the box around everything solid, with `min` and `max` |

`turn_y`, `follow` and `teleport` change a `Transform3d` where it is. `moved` and `scaled` give a new one,
to use while building a pose.

Rays and moves meet exact shapes and are priced for characters, not for thousands of particles. A
hundred walking characters are a few milliseconds of a tick on a Mac.

A character with a rigged model walks with its feet on this level when it has a
[`Figure`](figures.md).

## When something goes wrong

A move or a question that makes no sense refuses the tick and names the argument at fault, such as
`Space3d::move_shape, step`: [T0310](errors.md). A level with too many pieces is T0607, a mark that is
missing or repeated is T0608, and a shape with no size or outside the world is T0609.
