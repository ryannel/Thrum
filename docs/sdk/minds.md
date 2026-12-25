# Characters who find their own way

You say where a character goes. The engine finds the way over the level you built, keeps people off the walls and apart,
and makes the far ones cheap. There is no map to make: every solid piece of the level is ground and wall to a walker.
The words here are for 3D games.

## A guard who goes where he is told

Give an entity an upright capsule and a `Walker3d`, name `walkers3d::step` among the scene's rules, and tell him where
to go in a rule before it.

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");
const POST: Mark = Mark::new("post");

#[derive(Component)]
struct Guard;

fn build(mut level: LevelMut3d, mut entities: Entities) {
    let wall = Model::cuboid(1, 3, 8).standing().material(Color::hex(0xe0b088));
    level.add(wall, Vec3::ZERO, GROUND);
    level.set_mark(POST, vec3(-5, 0, 0));
    level.set_mark(POST, vec3(5, 0, 0));
    entities.spawn((
        Transform3d::at(-5, 0, 0),
        Collider3d::capsule(0.35, 1.8).standing(),
        Model::capsule(0.25, 1.8).standing().material(Color::hex(0x6d5078)),
        Walker3d::new().walks(1.4).runs(4),
        Guard,
    ));
}

/// When he has stood at a post for two seconds he walks to the one farther away.
fn guard(mut guards: Query<(&mut Walker3d, &Transform3d), With<Guard>>, level: Level3d) {
    for (walker, at) in &mut guards {
        let away = |post: &Vec3| post.distance(at.position) > 5;
        if walker.stood() > seconds(2) && let Some(post) = level.marks(POST).find(away) {
            walker.walk_to(post);
        }
    }
}

fn yard(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.on_enter(build);
    scene.rules((guard, walkers3d::step));
}
```

| Order | What it does |
|---|---|
| `walk_to(x)`, `run_to(x)` | Goes there and stands. `x` is a place, or somebody, and then he stops a metre short |
| `stop()` | Stands where he is |
| `face(place)` | Looks there whatever he does, also when only the place he is sent to changes. `stop()` and a new order end it |
| `push(velocity)` | Throws him. He lands and goes on with his order. Without some lift, as in `away * 3 + vec3(0, 3, 0)`, his feet stop him at once |

- **An order stands until you give another.** The same word again is the same order, and only its goal moves. So a rule
  may give its orders every tick, and one who is sent to somebody follows him. `walker.running()` before an order makes
  it one to run. A `Goal3d` holds a place or somebody, for a component that keeps where he is to go.
- **He keeps his place.** Whoever is shouldered or moved more than a metre off where he stood walks back to it.
- **`walker.going()` says how it goes,** as a `Going`: `Walking`, `Arrived`, `Waiting`, `NoWay` or `Falling`.
  `walker.stood()` is how long he has been where he was sent.
- **No way there?** He goes as near as he can and stands, and `going()` is `NoWay`. He sets off by himself when a way
  opens. The terminal says once why: *Entity(3) finds no way to (12, 3, 4): a step of 0.5 m, and it climbs 0.3 m.*
- **He walks up steps of 0.3 m and slopes of 45 degrees,** as `move_shape` does with its `step_up`. His size is his
  collider's. He takes the way his body fits through, so somebody larger may have to go round.
- **To choose what is ground and wall,** name the layers: `Walker3d::new().on((GROUND, GLASS))`. Without it every solid
  piece counts, unseen boxes too.
- **He falls through the ground?** `Ground::flat()` is only drawn until it has a layer: `Ground::flat().on(GROUND)`.
- `walker.velocity()` with `going()` tells what draws him whether he stands, walks or runs.

## A square with two hundred people

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");
const STALL: Mark = Mark::new("stall");

#[derive(Component)]
struct Shopper;

fn square(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.on_enter((build, fill));
    scene.rules((shop, walkers3d::step));
}

fn build(mut level: LevelMut3d) {
    for i in 0..12 {
        let out = Angle::turns(Num::from(i) / 12).direction_xz() * 14;
        let stall = Model::cuboid(3, 2.4, 2).standing().material(Color::hex(0xb8604a));
        level.add(stall, out, GROUND);
        level.set_mark(STALL, out * num(0.8));
    }
}

fn fill(walkable: Walkable3d, mut entities: Entities, mut random: Random) {
    for _ in 0..200 {
        entities.spawn((
            Transform3d::from(walkable.somewhere(Vec3::ZERO, 20, &mut random)),
            Collider3d::capsule(0.35, 1.8).standing(),
            Model::capsule(0.25, 1.8).standing(),
            Walker3d::new().walks(random.between(num(1.1), num(1.6))),
            Shopper,
        ));
    }
}

fn shop(mut people: Query<(Entity, &mut Walker3d), With<Shopper>>, level: Level3d, random: Random) {
    let stalls: Vec<Vec3> = level.marks(STALL).collect();
    for (me, walker) in &mut people {
        if walker.stood() > seconds(4)
            && let Some(&stall) = random.for_entity(me).pick(&stalls)
        {
            walker.walk_to(stall);
        }
    }
}

fn main() -> Result {
    let mut game = Game::new("Square").max_entities(1_000).scene(square).test()?;
    game.step_ticks(60)
}
```

- **They see one another coming** and give way in time, as people do. Whoever is stopped by those who already stand where
  he was sent has arrived too.
- **Draw people 0.7 as wide as their colliders,** as here. Shoulders give, so a crowd stands that near, and nearer in a
  press. `.apart(0.5)` likes more room round it.
- **At a narrow door they take turns,** one side for ten seconds and then the other.
- **They go round a player and never push him.** If he fills a doorway, those who want to pass wait, `going()` is
  `Waiting`, and they go on when he leaves. When he shoulders into one, that one steps aside.

`Walkable3d` answers a rule's own questions about the ground: `somewhere(near, within, &mut random)`, `nearest(place)`
and `way(from, to)`, the metres to walk or `None`. It means a body of 0.35 by 1.8 m. Ask for another with
`walkable.sized(0.6, 1.1)`, and for layers with `.on(GROUND)`. A way costs a search, so do not ask for many in one tick.

## When the level changes

- **A rule edits the level** and the ground follows, usually in the same tick. Whoever was going that way turns.
- **A crate or a cart** is a box or a compound with a `Body3d`. Once it has lain still for a second it is ground: people
  go round it, or over it when it is no higher than a step. While it moves they make room.
- **A thrown crate** flies through a walker without a body. Give him `Body3d::kinematic()` and name `physics3d::step`
  after `walkers3d::step`: it bounces off him, light or heavy. To knock him over, `push` him in a rule that reads
  `Contact3d`.

## What it costs

What a tick pays for `walkers3d::step`, by how many walk: 200 in the square, and more in a town of 200 by 200 m with
eighty houses. These are medians on an M3 Max that built other programs meanwhile. The simulator runs on that Mac too,
and no phone has been timed yet.

| | 200 | 2,000 | 10,000 |
|---|---|---|---|
| Each tick on the Mac | 0.4 ms | 3 ms | 15 ms |
| Each tick in Chrome | 0.5 ms | 4 ms | 20 ms |
| Each tick in the iPhone simulator | 0.4 ms | 4 ms | 18 ms |
| Entering the scene, on the Mac and in Chrome | 0.05 and 0.13 s | 0.05 and 0.4 s | 0.1 and 0.5 s |

The engine makes the ground near the walkers and the marks before the first picture and the rest of a big level while
the game runs. Entering a scene again takes a quarter of the time.

- **Until the ground is made and the ways are found, a tick costs more,** however few walk: about 10 ms on the Mac for
  the first 8 seconds in the town when 200 set off for 200 places. Those who go to one place share its cost.
- **Keep a level to a few hundred metres.** Each tile costs more the more there are: 1 by 1 km still had ground to make
  after 80 seconds, at 3 to 10 ms a tick. Whoever is sent there says `Waiting` until his is made.
- **Beyond 5 km from the middle of the world** `Ground::flat()` gives no ground to walk on, and `going()` is `NoWay`.

The 400 walkers nearest a player steer every tick, or as many as you say:
`scene.walkers3d(Walkers3d::default().in_full(800))`. The rest steer 15 times a second and glide between.

## See it, and test it

Choose **Ground and ways** on the [tools page](tools.md#draw-over-the-game), or ask `thrum mcp`'s [`picture`](agent.md)
with `show` of `["minds"]`, and the game is drawn with the ground its walkers know and
everybody's way over it. The tile of ground that is missing, or the way that ends at a wall, shows at once.

A test steps the game until somebody has got there:

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");

#[derive(Component)]
struct Guard;

fn post(mut entities: Entities) {
    let body = Collider3d::capsule(0.35, 1.8).standing();
    entities.spawn((Transform3d::ORIGIN, body, Walker3d::new(), Guard));
}

fn send(mut guards: Query<&mut Walker3d, With<Guard>>) {
    for walker in &mut guards {
        walker.run_to(vec3(6, 0, 0));
    }
}

fn yard(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.on_enter(post);
    scene.rules((send, walkers3d::step));
}

fn main() -> Result {
    let mut game = Game::new("Guard").scene(yard).test()?;
    game.step()?;
    let guard = game.single::<With<Guard>>()?;
    game.step_until(seconds(4), |game| Ok(game.get::<Walker3d>(guard)?.arrived()))?;
    let at = game.get::<Transform3d>(guard)?.position;
    assert!(at.distance(vec3(6, 0, 0)) < 0.2);
    Ok(())
}
```
