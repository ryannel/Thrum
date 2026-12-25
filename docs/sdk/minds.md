# Characters with a mind of their own

You say what a character wants and when. The engine finds his way over the level you built, keeps people off the walls
and apart, looks and listens for him and remembers what he noticed, and makes the far ones cheap. There is no map to
make: every solid piece of the level is ground and wall to a walker. The words here are for 3D games.

`thrum new night --template stealth` starts a game with two guards.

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
| `within(0.6).run_to(x)` | Stops so near to somebody instead, from middle to middle. With 0 he goes on until they touch |
| `walk_round(MARK, rest)` | Goes from one of these marks to the next, in the order they were set, and looks about at each for as long as `rest` says. He begins at the nearest, and later where he left off |
| `search(x, 8)` | Goes there and looks about, and then round the corners within 8 m, until another order. He begins anew when `x` is farther off than that |
| `stop()` | Stands where he is |
| `face(place)` | Looks there whatever he does, also when only the place he is sent to changes. `stop()` and a new order end it |
| `push(velocity)` | Throws him. He lands and goes on with his order. Without some lift, as in `away * 3 + vec3(0, 3, 0)`, his feet stop him at once |

- **An order stands until you give another.** The same word again is the same order, and only its goal moves. So a rule
  may give its orders every tick, and one who is sent to somebody follows him. `walker.running()` before an order makes
  it one to run. A `Goal3d` holds a place, somebody or what was noticed, for a component that keeps where he is to go.
- **He keeps his place.** Whoever is shouldered or moved more than a metre off where he stood walks back to it.
- **One who is to catch somebody** needs `within`. `if walker.arrived()` is then true when he has him, and a rule that
  waits for 0.8 m between two people waits for ever for one who stops at a metre.
- **He opens doors** that have a [`Door3d`](doors.md), and shuts, unlocks or forces them if you say so.
- **`walker.going()` says how it goes,** as a `Going`: `Walking`, `Arrived`, `Waiting`, `NoWay`, `AtDoor` or `Falling`.
  `walker.stood()` is how long he has been where he was sent.
- **No way there?** He goes as near as he can and stands, and `going()` is `NoWay`. He sets off by himself when a way
  opens. The terminal says once why: *Entity(3) finds no way to (12, 3, 4): a step of 0.5 m, and it climbs 0.3 m.*
- **Held up?** One who gets nowhere for five seconds is told of once, too: *Entity(3) has been held up on its way to
  (12, 3, 4) since tick 1204 by Entity(7), which stands in its way.*
- **He walks up steps of 0.3 m and slopes of 45 degrees,** as `move_shape` does with its `step_up`. His size is his
  collider's. He takes the way his body fits through, so somebody larger may have to go round.
- **To choose what is ground and wall,** name the layers: `Walker3d::new().on((GROUND, GLASS))`. Without it every solid
  piece counts, unseen boxes too.
- **He falls through the ground?** `Ground::flat()` is only drawn until it has a layer: `Ground::flat().on(GROUND)`.
- `walker.velocity()` with `going()` tells what draws him whether he stands, walks or runs. A
  [`Figure`](figures.md) needs none of it.

## A guard who looks and listens

He walks a round, looks into noises, chases a thief round a corner, searches where he lost him and goes back. Run
`thrum new cloister --template first-person`. In its `src/rules.rs` put `.on(PEOPLE)` after the `.standing()` in
`walker`. In `cloister`, add `post_a_guard` after `furnish` and `guard, walkers3d::step` after `again`. Then add this,
without its first line:

```rust
use thrum::prelude::*;

const PEOPLE: Layer = Layer::new("people");
const POST: Mark = Mark::new("post");

#[derive(Component)]
pub struct Guard;

fn post_a_guard(mut level: LevelMut3d, mut entities: Entities) {
    let posts = [
        vec3(-5, 0, -9),
        vec3(4, 0, -7),
        vec3(10, 1.5, -1),
        vec3(-5, 0, 8),
    ];
    for post in posts {
        level.set_mark(POST, post);
    }
    entities.spawn((
        Transform3d::at(-5, 0, -9),
        Collider3d::capsule(0.35, 1.8).standing(),
        Model::capsule(0.25, 1.8)
            .standing()
            .material(Color::hex(0x6d5078)),
        Walker3d::new().walks(1.4).runs(4),
        Senses3d::of(PEOPLE)
            .sight(18, Angle::degrees(110))
            .remembers(seconds(12)),
        Guard,
    ));
}

fn guard(mut guards: Query<(&mut Walker3d, &Senses3d), With<Guard>>) {
    for (walker, senses) in &mut guards {
        if let Some(thief) = senses.sees() {
            walker.run_to(thief);
        } else if let Some(thief) = senses.lost() {
            walker.running().search(thief, 8);
        } else if let Some(noise) = senses.heard() {
            walker.search(noise, 3);
        } else {
            walker.walk_round(POST, seconds(2));
        }
    }
}
```

- **The order of the questions is the guard's mind.** The first with an answer wins. All are asked again every tick, so
  what must run to its end once begun, such as a sword stroke, needs an enum of your own.
- **`Senses3d::of(PEOPLE)` looks for whoever has a collider on that layer,** and never for himself. He looks ten times a
  second, from his eyes at nine tenths of his height to the other's eyes and middle. One clear line is enough. 110
  degrees is the whole cone, but within 1.5 m he notices anybody.
- **`sees()` is the nearest, `lost()` whom he saw and no longer sees, `heard()` the last noise.** Each is a `Noticed3d`
  with `who`, `place`, `distance` and `since`: ask for `thief.since > seconds(0.4)` and he takes a moment to be sure. He
  follows whoever he loses for half a second more, so a chase turns the corner. He keeps four people apart in his mind.
- **Give an order the whole of what he noticed,** and he does not forget it on the way: his 12 seconds start when he
  first gets there, can get no nearer or has gone for a minute. So a bell on a roof brings him under it, and then he
  goes back to his round. Given only `noise.place`, he counts from the noise. `run_to(entity)` needs no senses.

**What hides.** Every solid piece of the level that is drawn hides what is behind it, and so do a crate and a shut door,
which are entities with a collider. An unseen box at a yard's edge stops a walk and no look. To choose, name the layers,
of unseen boxes too: `Senses3d::of(PEOPLE).walls((GROUND, HEDGE))`, as in `Acoustics`. With
`Walker3d::new().on((GROUND, GLASS))` glass then stops only a walk, and a hedge only a look. People hide nobody.

**What he hears** is a noise that a rule makes, through walls too:

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Runner {
    fast: bool,
}

fn footsteps(runners: Query<(&Transform3d, &Runner)>, tick: Tick, mut noises: ResMut<Noises3d>) {
    for (at, runner) in &runners {
        if runner.fast && tick.every(seconds(0.3)) {
            noises.make(at.position, 12);
        }
    }
}
```

It is heard within 12 m, and twice as far by one with `.hearing(2)`. That is everybody, so name whoever listens and
makes a noise himself: `noises.make_by(guard, at.position, 6)` is one that this guard does not hear. What comes through
a shut [door](doors.md) is heard half as far. A cry says more: it carries what the caller noticed. Name this rule beside
`guard`, and one who sees a thief brings the others within 30 m:

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Guard;

fn cry(guards: Query<(&Transform3d, &Senses3d), With<Guard>>, mut noises: ResMut<Noises3d>) {
    for (at, senses) in &guards {
        if let Some(thief) = senses.sees() {
            noises.tell(at.position, 30, thief);
        }
    }
}
```

Whoever hears it and looks for such people has then `lost()` that one there, unless he knows better, and the guard above
runs to search the place. News grows old as it is passed on. So guards may also tell what they were told, as
`senses.sees().or(senses.lost())` does, and all forget the thief in time and go back to their rounds.

**A guard who sleeps** or is stunned sees 0 metres far, `*senses = senses.sight(0, cone).hearing(0)`, and loses whom he
saw. Give him his sight back in the same way.

`Senses3d` needs no `Walker3d`. On an entity that stands still, such as a camera on a wall, it looks along the entity's
own direction, up and down as well, from its `Transform3d`.

**In a tick** your rules run first, every tick for everyone. Then `walkers3d::step` takes in what changed in the level,
finds the ways, steers and moves everyone, and last looks and listens. So a rule before it reads what was noticed a tick
ago, and a noise that a rule after it makes is heard in the next tick.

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
the game runs. Entering a scene again takes a quarter of the time. A place that a
[level file](levelfiles.md) brings may be a town, so its ground is all made while the game runs, and the pictures go on.

- **Until the ground is made and the ways are found, a tick costs more,** however few walk: about 10 ms on the Mac for
  the first 8 seconds in the town when 200 set off for 200 places. Those who go to one place share its cost.
- **Keep a level to a few hundred metres.** Each tile costs more the more there are: 1 by 1 km still had ground to make
  after 80 seconds, at 3 to 10 ms a tick. Whoever is sent there says `Waiting` until his is made.
- **Beyond 5 km from the middle of the world** `Ground::flat()` gives no ground to walk on, and `going()` is `NoWay`.

The 400 walkers nearest a player steer every tick, or as many as you say:
`scene.walkers3d(Walkers3d::default().in_full(800))`. The rest steer 15 times a second and glide between.

- **Looking gives way too, and never your rules.** A tick has 64 looks, one for each watcher and body, and those who have
  waited longest come first. Senses for everybody in a town of eighty houses add about 0.2 ms to a tick of 200 people
  and 2 ms to one of 2,000. Those are the quickest of 600 ticks on the Mac, which was busy with other programs.

## See what they think, and test it

Press F1 in the running game and choose [**Minds**](tools.md), or ask `thrum mcp`'s [`picture`](agent.md) with `show` of
`["minds"]`. The game is then drawn with the ground its walkers know, everybody's way over it, what each one sees and
the places he remembers. The tile of ground that is missing, the way that ends at a wall and the hedge that hides nobody
show at once.

The tool `minds` answers in words. For the guard who chased the player round a corner:

```text
"name":   "guard"
"order":  "running search (4, 0, 9.5) within 8, for 3.2 s, last given at src/rules.rs:320"
"going":  "Walking, 6.1 m to go in a line to (4, 0, 9.5)"
"knows":  ["walker, lost 3.2 s ago at (4, 0, 9.5), forgets 12 s after getting there"]
"looks":  "18 m far in 110 degrees, walker 9.4 m off is hidden"
"before": "run_to walker at (3.1, 0, 8.8), src/rules.rs:318, until it lost walker and a rule gave another at tick 1204"
```

An order names the line of your rule that gave it last, and `looks` says why he does not see the nearest of those he looks
for. When nothing in the scene is on the layers he looks for, it says that.

In the tests of the cloister's `src/lib.rs`, with `Guard` added to what they use from `rules`:

```text
#[test]
fn a_noise_brings_the_guard() -> Result {
    let mut game = game().test()?;
    game.step()?;
    let guard = game.single::<With<Guard>>()?;
    let bell = vec3(-10, 0, -4);
    game.run(move |mut noises: ResMut<Noises3d>| noises.make(bell, 30))?;
    game.step_until(seconds(12), |game| Ok((game.get::<Transform3d>(guard)?.position - bell).length() < 2))
}
```

A game of its own, stepped until somebody has got there:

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
