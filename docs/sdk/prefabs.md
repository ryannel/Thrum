# Make things from prefabs

A prefab is a named, reusable thing a game spawns: its components with their defaults, its children and
its variants. You write prefabs in Rust, give each one a name, and spawn it from rules wherever the game
needs one. Rules then work with the entities it made.

## Declare a prefab and spawn it

Declare each prefab's name with `prefabs!`, define it on the game with `Game::prefab`, and spawn it from
a rule with `Entities`.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Health(u32);

#[derive(Component)]
struct Speed(Num);

prefabs! {
    const BAT: Prefab = "bat";
}

fn game() -> Game {
    Game::new("Caves")
        .prefab(
            BAT,
            (
                Health(3),
                Speed(num(4.0)),
                Shape2d::circle(0.3).color(Color::hex(0x8c7ae6)),
            ),
        )
        .scene(cave)
}

fn cave(scene: &mut Scene) {
    scene.on_enter(release_bats);
}

fn release_bats(mut entities: Entities<'_>) {
    for x in 0..4 {
        let bat: Entity = entities.spawn(BAT.at(x * 2, 5));
        let _ = bat;
    }
}
```

Notice:

- `BAT` is a typed `Prefab`. A name declared in `prefabs!` but never defined is refused at startup, so a
  missing definition cannot wait for the branch that spawns it.
- `Color::hex` and `Color::srgb` take sRGB colours as an art tool gives them; `Color::rgb` takes
  linear light values.
- A tuple of components is a `Bundle`, and a bundle turns into a `PrefabDef`, so you can pass it to
  `Game::prefab` as it is.
- `BAT.at(x, y)` gives a `PrefabSpawn` placed at that point. `entities.spawn` returns the new `Entity`
  straight away. The entity appears when the rule finishes, so later rules see it.
- `Entity` is a handle. Keep it in a component or resource to reach the same thing in a later tick.

## Spawn a thing without a prefab

Anything that can be spawned implements `Spawn`: a tuple of up to eight components, or a prefab spawn.
A one-off thing needs no prefab.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Spark;

fn spark(at: Vec2) -> impl Spawn {
    (Spark, Transform2d::at(at.x, at.y), Shape2d::circle(0.05))
}

fn sparkle(mut entities: Entities<'_>) {
    entities.spawn(spark(vec2(1, 2)));
}

fn game() -> Game {
    Game::new("Sparks").scene(|scene: &mut Scene| {
        scene.camera(Camera2d::fit_height(6.0));
        scene.on_enter(sparkle);
    })
}
```

A component is in the world because something reads it: a rule or a frame function that names it, such as
`&Spark` in a `Query`, or a prefab that holds it. Nothing reads `Spark` here yet, so the world leaves it
out of what is spawned, and the terminal says so once. `Game::component::<Spark>()` keeps it all the same,
for a test or an agent to look at.

Use a prefab when the same thing is spawned in more than one place, when it has parts, or when content
records name it.

## Place, turn and scale a spawn

A prefab spawn starts at a point and can be turned and scaled before it is spawned.

```rust
use thrum::prelude::*;

prefabs! {
    const CRATE: Prefab = "crate";
}

fn stack(mut entities: Entities<'_>) {
    entities.spawn(CRATE.at(0, 0));
    entities.spawn(CRATE.at_point(vec2(0, 1)).turned(Angle::degrees(15)));
    entities.spawn(CRATE.at(3, 0).scaled(2));
}
```

`at` and `at_point` place the spawn in the world. Inside a prefab's children, `at_local` places a child
relative to its parent.

## Require what each spawn supplies

Some prefabs make no sense without a value that only the spawning rule knows, such as the damage of a
shot. Write the required component in the prefab's type. Every spawn must then supply it with `.with`,
or the game does not compile.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Shot {
    damage: u32,
}

#[derive(Component)]
struct Health(u32);

prefabs! {
    const SHOT: Prefab<Shot> = "shot";
    const GUARD: Prefab = "guard";
}

fn prefabs(game: Game) -> Game {
    game.prefab(SHOT, (Shape2d::circle(0.1),))
        .prefab(GUARD, (Health(5),))
}

fn fire(mut entities: Entities<'_>) {
    entities.spawn(SHOT.with(Shot { damage: 2 }).at(0, 1));
    entities.spawn(
        GUARD
            .at(4, 0)
            .with(Health(8))
            .tweak(|health: &mut Health| health.0 += 1),
    );
}
```

Notice:

- `Prefab<Shot>` requires a `Shot` on every spawn. A prefab that needs two components names a tuple,
  such as `Prefab<(Shot, Health)>`.
- `.with(value)` adds a component or replaces the prefab's default. `.tweak` changes one of the prefab's
  components in place.
- `fn prefabs(game: Game) -> Game` keeps the definitions together. Attach it with
  `Game::new(...).scene(...).add(prefabs)`.

## Make a variant of a prefab

A variant is a prefab that starts from another one and changes a few components. Changing the base
changes every variant.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Health(u32);

#[derive(Component)]
struct Speed(Num);

prefabs! {
    const BAT: Prefab = "bat";
    const ELDER_BAT: Prefab = "elder-bat";
}

fn prefabs(game: Game) -> Game {
    game.prefab(BAT, (Health(3), Speed(num(4.0))))
        .prefab(
            ELDER_BAT,
            BAT.variant()
                .with(Health(9))
                .tweak(|speed: &mut Speed| speed.0 /= 2),
        )
}
```

`variant` gives a `PrefabDef` based on `BAT`. `PrefabDef::new(bundle)` starts a definition from nothing,
and both take `.with`, `.tweak`, `.child` and `.part`.

## Build a thing from named parts

A prefab can have children: a tank's turret, a ship's engines, a hand that holds a sword. A child's
`Transform2d` is relative to its parent, so the children move when the parent moves. Name a child with a
`Part` when rules need to find it.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Tank;

#[derive(Component)]
struct Aim(Angle);

const TURRET: Part = Part::new("turret");

prefabs! {
    const TANK: Prefab = "tank";
}

fn prefabs(game: Game) -> Game {
    game.prefab(
        TANK,
        PrefabDef::new((Tank, Aim(Angle::degrees(0)), Shape2d::rect(2.0, 1.2)))
            .part(TURRET, (Transform2d::at(0, 0.5), Shape2d::rect(0.3, 1.0)))
            .child((Transform2d::at(-0.8, -0.6), Shape2d::circle(0.2)))
            .child((Transform2d::at(0.8, -0.6), Shape2d::circle(0.2))),
    )
}

fn aim_turrets(
    tanks: Query<'_, (Entity, &Aim), With<Tank>>,
    family: Family<'_>,
    mut poses: Query<'_, &mut Transform2d>,
) {
    for (tank, aim) in &tanks {
        let turret = family.part(tank, TURRET);
        if let Some(pose) = poses.get_mut(turret) {
            pose.turn = aim.0;
        }
    }
}

fn wheel_count(family: Family<'_>, tank: Entity) -> usize {
    family.children(tank).count()
}
```

Notice:

- `family.part(tank, TURRET)` finds the named child. A missing part refuses the tick, which points at the
  prefab that lost it.
- `Family` reads the hierarchy as it stood when the rule began: `parent`, `children` in attachment order,
  `part`, `alive` and `world2d` or `world3d`, the transform composed through every parent. `Entities` has
  the same reads for a rule that also changes things. Its `part`, `world2d` and `world3d` know what the
  rule has just spawned too, so the next thing can be put where the last one stands.
- Everything a player sees and hears goes with the parent, in 2D and 3D: a child's sprite, shape or model, a
  lamp or a sound on it, a camera that follows it and a name tag read from its `Pose2d` or `Pose3d`. It turns
  and scales with the parent, jumps when the parent teleports, and is moved, squashed or hidden by what a
  frame function does to the parent through `Shown<Sprite>` or `Shown<Model>`. A tint, an `alpha` and a flip
  stay with the parent's own picture.
  Hiding the parent that way does not silence a sound on a child: turn it down through `Shown<Sound>` too.
- A child is drawn over the parent it is on, whichever way the two are turned, as long as both are on one
  `layer`. Give it a lower `layer` to put it behind, such as a wheel or a cape.
- Children of one parent on its `layer` keep a fixed order among themselves, wherever they stand. To have
  the crew of a ship pass in front of and behind each other as they walk, draw the ship on a lower `layer`.
- `Query::under(parent)` walks the matching children of one entity.
- `.part(name, ())` makes an empty socket: a named place to attach things later.
- A spawn can add children of its own with `.child(...)`, and `.under(entity)` spawns it as a child of an
  entity that already exists.

## Attach and detach things

Pick up a sword, dock a ship, drop a crate: move an entity under a new parent, or out from under its
parent, while the game runs.

```rust
use thrum::prelude::*;
use thrum::{Attach, Detach, Reparenting};

const HAND: Part = Part::new("hand");

fn pick_up(mut entities: Entities<'_>, hero: Entity, sword: Entity) {
    let hand = entities.part(hero, HAND);
    let attach: Attach<'_> = entities.attach(sword);
    let placing: Reparenting<'_> = attach.to(hand);
    placing.keep_local(Transform2d::ORIGIN);
}

fn put_down(mut entities: Entities<'_>, sword: Entity) {
    let detach: Detach<'_> = entities.detach(sword);
    detach.keep_world();
}

fn throw(mut entities: Entities<'_>, sword: Entity) {
    entities.detach(sword).at(Transform2d::at(6, 0));
}
```

Notice:

- `attach(child)` gives an `Attach`, `.to(parent)` a `Reparenting`, and the last call places the child:
  `keep_world` leaves it where it stands in the world, and `keep_local` sets its place relative to the new
  parent.
- `detach(child)` gives a `Detach`. `keep_world` leaves the child where it stands, `keep_local` uses its old
  local transform as its new world transform, and `at` puts it somewhere new.
- The change lands when the rule finishes. Attaching a thing under one of its own children is refused.

## Despawn things

`Entities::despawn` removes an entity when the rule finishes and returns whether this call retired it.
Despawning a parent despawns its children too. Detach a child first to keep it.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Health(u32);

#[derive(Component)]
struct Poisoned;

fn remove_the_dead(bodies: Query<'_, (Entity, &Health)>, mut entities: Entities<'_>) {
    for (entity, health) in &bodies {
        if health.0 == 0 {
            entities.despawn(entity);
        }
    }
}

fn cure(patients: Query<'_, Entity, With<Poisoned>>, mut entities: Entities<'_>) {
    for patient in &patients {
        entities.remove::<Poisoned>(patient);
        entities.insert(patient, Health(10));
    }
}
```

`despawn` returns `false` for an entity already gone or already despawned this tick, so two rules that
both see a dead thing cannot count it twice. `insert` and `remove` add, replace and take away components.
`alive` tells whether an entity was alive when the rule began.

## When something goes wrong

| Code | Example | Fix |
| --- | --- | --- |
| `T0210` | `prefabs!` declares a name that no `Game::prefab` defines. | Define it, or remove the declaration. |
| `T0211` | Two declarations share a name, or one prefab is defined twice. | Give each prefab one name and one definition. |
| `T0110` | A spawn of `Prefab<Shot>` lacks its `Shot`. | Supply it with `.with(...)` before spawning. |
| `T0603` | A content field names a prefab that has no matching declaration. | Use a declared prefab with the field's required type. |

[Levels and character moves in 2D](levels.md)
