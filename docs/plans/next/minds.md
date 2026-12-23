# Characters with a mind of their own

Part 1 is the book page `docs/sdk/minds.md` as it reads when the work is done. Part 2 is for the builder.

# Part 1. The book page

You say what a character wants and when. The engine finds the way over the level you built, keeps people out of walls
and each other, and makes the far ones cheap. There is no map to make. Examples start with `use thrum::prelude::*;`.

## A guard

He walks a round, goes to look at a noise, chases a thief round a corner, searches where he lost him and goes back.
Start from `thrum new yard --template 3d`, put `.on(PEOPLE)` on the hero's collider, and add:

```rust
const GROUND: Layer = Layer::new("ground");
const PEOPLE: Layer = Layer::new("people");
const POST: Mark = Mark::new("post");
#[derive(Component)] struct Guard;

fn yard(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.on_enter((build, post_the_guard));
    scene.rules((guard, walkers3d::step));
}

fn build(mut level: LevelMut3d) {
    level.add(Model::cuboid(8, 3, 6).standing().material(Color::hex(0xd9b38c)), vec3(0, 0, 0), GROUND);
    for post in [vec3(-7, 0, 6), vec3(7, 0, 6), vec3(7, 0, -6), vec3(-7, 0, -6)] {
        level.set_mark(POST, post);
    }
}

fn post_the_guard(mut entities: Entities) {
    entities.spawn((
        Transform3d::at(-7, 0, 6),
        Collider3d::capsule(0.35, 1.8).standing(),
        Model::capsule(0.35, 1.8).standing(),
        Walker3d::new().walks(1.4).runs(4.5),
        Senses3d::of(PEOPLE).sight(18, Angle::degrees(110)).hearing(1).remembers(seconds(12)),
        Guard,
    ));
}

fn guard(mut guards: Query<(&mut Walker3d, &Senses3d), With<Guard>>) {
    for (walker, senses) in &mut guards {
        if let Some(thief) = senses.sees() {
            walker.run_to(thief.place);
        } else if let Some(thief) = senses.lost() {
            walker.running().search(thief.place, 8);
        } else if let Some(noise) = senses.heard() {
            walker.search(noise.place, 3);
        } else {
            walker.walk_round(POST, seconds(2));
        }
    }
}
```

A noise is what a rule makes: `noises.make(at.position, 12)`, with a `ResMut<Noises3d>`, is heard within 12 m. Notice:

- **The order of the questions is the guard's mind.** The first with an answer wins. All are asked again every tick.
- **An order stands until you give another.** Giving the same one again changes nothing, so give it every tick.
- He looks ten times a second and sees what no wall or closed door hides. `sees()` is the nearest, `lost()` whom he saw
  and no longer sees, `heard()` the last noise. Each has `who`, `place`, `distance` and `since`: ask for
  `thief.since > seconds(0.4)` and he takes a moment to be sure.
- He forgets after 12 seconds, but not what he is on his way to: that clock starts when he gets there.
- Use an enum of your own for what must run to its end once begun, such as a sword stroke.

## What a walker can be told and asked

| Order | What it does |
|---|---|
| `walk_to(x)`, `run_to(x)` | Goes to a place or an entity and stands there |
| `follow(who, 2.5)` | Stays within that distance, runs when left behind, steps aside when `who` comes back |
| `walk_round(MARK, rest)`, `wander(place, 12)` | Goes from mark to mark in order; strolls about near a place |
| `search(place, 8)` | Goes there, then looks round the corners within 8 m |
| `flee(place)` | Runs to where it takes longest to be reached from there |
| `take_place(MARK)` | Goes to the nearest of these marks nobody has taken, or waits by it for a turn |
| `take_cover(from, 12)`, `peek(at)` | Goes where a wall hides it from there; steps out to where it sees |
| `stop()`, `face(place)`, `push(velocity)` | Stands; looks there whatever it does; is thrown and lands |

It walks unless you say `run_to`, `flee` or `walker.running()` before the order. `walker.going()` says how it goes:
`Walking`, `Arrived`, `Waiting`, `NoWay`, `Door(entity)`, `Climbing`, `Jumping`, `Riding` or `Falling`. `walker.stood()`
is how long it has been where it was sent. In a crowd sent to one place, whoever is stopped by those there has arrived.

What it can do goes in the spawn: `Walker3d::new().climbs().jumps().opens(DOORS)`. `.apart(0.5)` likes that much room
round it, and `.keeps_with(DEER)` moves with others on that layer as a herd does. Its size is its collider's.

## A square with two hundred people

```rust
const STALL: Mark = Mark::new("stall");
#[derive(Component)] struct Shopper;

fn square(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.on_enter((build, fill));
    scene.rules((shop, walkers3d::step));
}

fn build(mut level: LevelMut3d) {
    for i in 0..12 {
        let out = Angle::turns(Num::from(i) / 12).direction_xz() * 14;
        level.add(Model::cuboid(3, 2.4, 2).standing().material(Color::hex(0xb8604a)), out, GROUND);
        level.set_mark(STALL, out * num(0.8));
    }
}

fn fill(walkable: Walkable3d, mut entities: Entities, mut random: Random) {
    for _ in 0..200 {
        entities.spawn((
            Transform3d::from(walkable.somewhere(Vec3::ZERO, 20, &mut random)),
            Collider3d::capsule(0.35, 1.8).standing(),
            Model::capsule(0.25, 1.75).standing(),
            Walker3d::new().walks(random.between(num(1.1), num(1.6))),
            Shopper,
        ));
    }
}

fn shop(mut people: Query<(Entity, &mut Walker3d), With<Shopper>>, level: Level3d, random: Random) {
    let stalls: Vec<Vec3> = level.marks(STALL).collect();
    for (me, walker) in &mut people {
        if walker.stood() > seconds(4) && let Some(&stall) = random.for_entity(me).pick(&stalls) {
            walker.walk_to(stall);
        }
    }
}
```

`GROUND` is the guard's, and the game needs `.max_entities(1_000)`. `Walkable3d` answers about the ground:
`somewhere(near, within, &mut random)`, `nearest(place)`, and `way(from, to)`, the metres to walk or `None`. The last is
a search, so ask it [in turns](lane.md#think-in-turns).

## A herd that weighs what it wants

Put questions in order when one thing always matters more. Score them when it depends:

```rust
const WATERSIDE: Mark = Mark::new("waterside");
#[derive(Data, Copy)] enum Want { Graze, Drink, Bolt }
#[derive(Component)] struct Deer { thirst: Num, want: Choice<Want> }

fn herd(mut herd: Query<(&Transform3d, &mut Deer, &mut Walker3d, &Senses3d)>, tick: Tick) {
    let sum = herd.iter().fold(Vec3::ZERO, |sum, (at, ..)| sum + at.position);
    let middle = sum / (herd.iter().count().max(1) as i32);
    for (_, deer, walker, senses) in &mut herd {
        let danger = senses.sees().or(senses.lost()).or(senses.heard());
        let fear = danger.map_or(Num::ZERO, |it| Num::from(20) / it.distance.max(1));
        let drinking = deer.want.is(Want::Drink) && walker.arrived();
        deer.thirst = (deer.thirst + tick.dt() * if drinking { num(-0.2) } else { num(0.01) }).max(0);
        match deer.want.pick([(Want::Graze, num(0.4)), (Want::Drink, deer.thirst), (Want::Bolt, fear)]) {
            Want::Graze => walker.wander(middle, 12),
            Want::Drink => walker.take_place(WATERSIDE),
            Want::Bolt => walker.flee(danger.map_or(middle, |it| it.place)),
        }
    }
}
```

`pick` takes the highest score, never a zero, and what it wants already counts a fifth more, so it doesn't dither. A
rule can ask why: `deer.want.scores()` is what it last weighed.

## A squad, a friend and a swarm

```rust
fn squad(mut all: Query<(&Transform3d, &mut Soldier, &mut Walker3d, &Senses3d)>, mut cry: ResMut<Noises3d>, now: Tick) {
    for (at, soldier, walker, senses) in &mut all {
        let Some(foe) = senses.sees().or(senses.lost()) else { continue };
        if soldier.out.running(now) {
            walker.peek(foe.place); // Fire here when `senses.sees()`.
            cry.tell(at.position, 30, foe);
        } else {
            walker.running().take_cover(foe.place, 12);
            if walker.stood() > seconds(2) {
                soldier.out.start(now, seconds(1.5));
            }
        }
    }
}

fn friend(mut friends: Query<&mut Walker3d, With<Friend>>, hero: Single<Entity, With<Hero>>) {
    friends.iter_mut().for_each(|walker| walker.follow(*hero, 2.5));
}

fn swarm(mut bugs: Query<&mut Walker2d, With<Bug>>, hero: Single<&Transform2d, With<Hero>>) {
    bugs.iter_mut().for_each(|bug| bug.run_to(hero.position));
}
```

`tell` is a cry that carries what the caller noticed: whoever hears it and watches for such people now knows where this
one was. A friend spawned with `.climbs().jumps()` takes ladders and gaps after you. In 2D the words have `2d` for `3d`,
the rule is `walkers::step`, solid tiles are walls and the ground is seen from above. A side-on platformer has none.

## When the level changes

- **A rule edits the level** and the ground follows, usually in the same tick. Whoever was going that way turns.
- **A crate or a stopped lift** is ground once it has been still for a second: people go round it, or over it when it is
  no higher than a step. While it moves they make room for it, and it carries whoever is on it.
- **The player** is never pushed. Walkers go round, and one who stands in the way steps aside.
- **A ladder or a gap** is something you add: `level.ladder(foot, top, GROUND)`, `level.leap(from, to, GROUND)`.
- **A door** is an entity on a layer a walker `opens`. The walker stops with `Going::Door(door)`, your rule opens it as
  you like, and the walker goes on once it is out of the way.
- **No way there?** It goes as near as it can and stands, and `going()` is `NoWay`. It sets off by itself when a way
  opens. The terminal says once why: *guard 3 finds no way to (12, 3, 4): a step of 0.5 m, and it climbs 0.3 m.*

## What happens in a tick

Your rules run every tick for everyone. Then `walkers3d::step` takes in what changed in the level, finds the ways asked
for, steers and moves everyone, and last looks and listens. So a rule before it gives orders and reads what was noticed
a tick ago. A rule after it sees where people are now, and a noise it makes is heard in the next tick.

The 400 nearest a player steer every tick. The rest steer 15 times a second and glide between, unless you ask for more
with `scene.walkers3d(Walkers3d::default().in_full(800))`. On a fast Mac the step takes about 0.4 ms for 200 people, 1.5
ms for 2,000 and 3.5 ms for 10,000, and a third more in Chrome. Drawing them costs more than thinking for them.

## See what it thinks, and test it

Press F1 and choose **Minds**, or ask `thrum mcp`'s `picture` with `minds: true`. The game shows the ground, each one's
way, its cone of sight, what it remembers and its scores. The tool `minds` answers in words for one entity:

```text
guard 3   order  running search (4.0, 0, 9.5) within 8, given at src/rules.rs:47, 3.2 s ago
          going  Walking, 6.1 m to go, held up 0.4 s by guard 5
          knows  hero, lost 3.2 s ago at (4.0, 0, 9.5), forgets after 8.8 s
          before walk_round "post", src/rules.rs:51, until it saw hero at tick 1204
```

```rust
#[test]
fn a_noise_brings_the_guard() -> Result {
    let mut game = game().test()?;
    game.step()?;
    let guard = game.single::<With<Guard>>()?;
    let bell = vec3(0, 0, 9);
    game.run(move |mut noises: ResMut<Noises3d>| noises.make(bell, 30))?;
    game.step_until(seconds(12), |game| Ok((game.get::<Transform3d>(guard)?.position - bell).length() < 3))
}
```

| Code | Why | What to do |
|---|---|---|
| T0627 | A `Walker3d` in a scene whose rules don't name `walkers3d::step` | Add it after the rules that give orders |
| T0628 | A walker with no standing capsule | `Collider3d::capsule(0.35, 1.8).standing()` |
| T0629 | A fifth size of walker in one scene | Share four colliders, and scale the model instead |
| T0630 | An order names a mark the level hasn't got | Set it with `level.set_mark` |

# Part 2. Build notes

Timings are from an M3 Max, one worker, at a load average of 15 to 60: medians, or the best of four builds. "V8" is the
same program as WebAssembly without SIMD in Node 24, Chrome's engine; 10,000 final places had the same digest in both.
**Nothing has run on an iPhone.** The page's examples compile against today's SDK with empty stubs.

## What exists, and what becomes of it

`thrum-nav` (8,300 lines) makes tiles of ground from a `FixedLevel` and finds ways. `thrum-npc` (20,000, and 23,000 of
tests) has the parts of a character and leaves nine passes, their order and all storage to its host. No SDK game reaches
them. `thrum-npc` serves only `herd-3d` and `npc-run` (12,500 lines) and the wildlife of `examples/v1-game`.

| Part | Becomes |
|---|---|
| Nav: tiles, readiness counted in work, gates, links, overlay geometry | Kept. Add a flat graph, trees, sliding |
| Nav: a search for each character (`route.rs`), `coarse.rs`, the cooked file | Left to `trek-3d` and the valley walk |
| NPC: steering and flock terms, senses, scoring, spots | Kept behind the page's words. Mend hearing: it never forgets |
| NPC: ORCA, neighbour search, tiers, cadence, wake | Replaced: decisions 6, 8 and 11 |
| NPC: routines, day clock, itineraries, holds, mover, pass order, custom senses | Deleted, 13,000 lines |

## The shape

```text
walkers3d::step
  1 ground   this tick's level recipe against the last one's, and things come to rest -> tiles to make -> flat graph
  2 ways     new (goal polygon, size, abilities) -> one tree from the goal, shared by all who want it
  3 move     rank by distance to a player, grid, next corner, steer, push apart, stay on the ground, height
  4 notice   who is in reach and in the cone -> rays, longest waiting first; noises; memory
```

It is an ordinary public rule over a hidden provided resource, as `physics3d::step` is over `PhysicsContacts3d`, in
`crates/thrum/src/walkers3d.rs`, with the arithmetic in the two crates. A game that names no step must ship none of it.

| State | Owner | In the digest and a save |
|---|---|---|
| Order, place held, going, velocity, when it asked for its way | `Walker3d` | Yes |
| What was noticed and when; noises not yet heard | `Senses3d`; `Noises3d` | Yes |
| Which tiles are done, which wait and their old polygons, things at rest | Hidden resource | Yes, a few KB |
| Tiles, flat graph, trees, grid | Hidden resource, shared by `Arc` with a rewind's copies | No, made again |
| The line that gave an order, the order before, what holds it up | Hidden resource, `dev` only | No |

A tick pays for every tree asked for in it, in memory or not. Otherwise a restored game finds its ways in other ticks.

## Decisions

1. **One rule with a stated order.** Nobody can put nine passes in the wrong order if there is one. `profile` times its
   four parts. *Turned down:* a step that runs unasked. Then nothing says whether a rule reads old places or new ones.
2. **Rules run for everyone every tick; only the engine's work gives way.** With tiers, a host's rules went wrong when a
   character changed tier. A costly rule uses `tick.turn_of`.
3. **Ordered questions make a mind.** The guard was written four ways over the same calls:

   | | Lines | |
   |---|---|---|
   | Questions in order | 13 | Answers anything at once. Has no stages: the engine keeps memory and rounds |
   | An enum of states | 28 | Has stages. Every new state needs its ways in and out, and it keeps a second memory |
   | Scores | 29 | Four invented numbers that mean only their order |
   | A behaviour tree | 23, and 26 to run it | The questions again, and a board to carry each answer to the next node |

   So the book teaches questions, scores for needs that compete, and an enum for what must finish. *Turned down:* trees
   as data and scripts that wait, which need an editor or a saved stack. `Choice<T>` is a field, as `Timer` is.
4. **Memory belongs to the senses.** The place of somebody just lost stays true for half a second, so a chase turns the
   corner. Noises are a resource, because an event sent after the step is gone before the next one listens.
5. **One tree for each goal.** Grown from the goal over the flat graph, it gives everyone their next polygon, and a
   funnel along it their next corner. A tree over a town of 5,300 polygons takes 0.23 ms (V8 0.32) for any number of
   people, and one that covers 50 m 0.03 ms (0.04). Today's search takes 1.7 ms (2.0) for one person going 110 m. A tick
   settles 20,000 polygons at most, about 1 ms, longest waiting first. *Turned down:* flow fields (160,000 cells).
6. **Steer by the time until contact, then push apart what still touches,** both by half. People do the
   [first](https://arxiv.org/abs/1412.1082). Bodies keep 0.7 of their colliders' width, because shoulders give. ORCA
   promises no contact, so it locks. Seconds until two groups of 30 have passed through one opening, "–" for not in 180:

   | Width of the opening | 0.9 m | 1.2 m | 1.5 m | 2.2 m |
   |---|---|---|---|---|
   | ORCA at full width; at 0.7 | –; – | –; – | –; – | –; 160 |
   | Time to contact at 0.7; two groups of 8 | 163; 37 | 95; 25 | 64; 13 | 36; 11 |

   In a square of 200 ORCA left up to 78 stuck in three minutes, and this at most 4, no middles nearer than 0.499 m.
7. **Who is stopped by those who have arrived has arrived.** Without it 2,000 sent to one spot press for a minute until
   871 stand 15 cm or more inside a neighbour. With it, 5 do.
8. **Walkers ride the ground's surface,** whose edge already keeps a body's width from every wall. The kinematic move
   takes 10 to 16 µs each, or 24 ms for 2,000; all of part 3 takes 1.5 µs. `move_shape` is for the air and lost ground.
9. **Ground is made from the level as the game runs,** in cells of a quarter of the radius, which a 0.9 m door needs.
   Cells twice as big take a quarter of the time and close gaps under 1.5 bodies. Entering a scene makes 300 tiles,
   nearest the walkers first, then 3 a tick; changed tiles go first, 6 a tick. The counts are fixed, so machines agree,
   and native builds share them between cores. `Ground::flat` has no end, so tiles are made round the level's pieces,
   walkers and goals. A walker with none yet is `Waiting`. *Turned down:* a cooked file. A rule's level has none.

   | Body 0.35 by 1.8 m | Tiles | Mac | V8 |
   |---|---|---|---|
   | The first-person cloister, the largest template level, 44 m: ready on entry | 64 | 55 ms | 82 ms |
   | A town of 200 by 200 m, 80 houses, flat; on hills: ready 6 s after entry | 1,296 | 0.94; 0.72 s | 1.5; 1.2 s |
   | One tile, median and worst | 1 | 0.7, 4 ms | 1.1, 3.3 ms |
   | A door of 1.2 m changes; a wall of 12 m | 2; 8 | 1.4; 4.9 ms | 2.3; 7.2 ms |

10. **What is still for a second is ground.** It goes to the tile builder as a solid, so it blocks or its top joins the
    floor, as a wall or a stair does. On a layer somebody `opens` it is a gate instead. What moves is steered round, and
    a player's overlap is taken out by moving the walker alone. Unity too carves only what is
    [stationary](https://docs.unity3d.com/Packages/com.unity.ai.navigation@2.0/manual/AboutObstacles.html) by default.
11. **What gives way is counted in people, never in milliseconds:** first the steering of those beyond the 400 nearest a
    player, then looks (64 rays a tick, 4 to 13 µs each), new ways, new ground. Never your rules, nor the walls.

    | A tick, whole town: median | 200 | 2,000 | 10,000 |
    |---|---|---|---|
    | Part 3 with everyone in full, Mac; V8 | 0.33; 0.37 ms | 3.2; 3.8 ms | 17; 22 ms |
    | Part 3 with 400 in full, Mac; V8 | the same | 0.8; 0.97 ms | 1.8; 2.2 ms |
    | Its columns read and written through the SDK, Mac | 0.02 ms | 0.2 ms | 1.0 ms |
    | A rule of questions; the `Space3d` index for a later rule, Mac | 0.02; 0.04 ms | 0.1; 0.4 ms | 0.6; 2.2 ms |

    After 5 s, 146 of 10,000 were 5 cm or more into a neighbour, against 27 with everyone in full. The page's figures
    are parts 3 and 4 plus the columns, added up. Slice 2 measures the real step.
12. **The size is the collider's, four a scene,** as each is a ground of its own. Those within a tenth share one.
13. **Orders are `#[track_caller]`.** The line rides in the walker, in a `dev` field that encodes to nothing, until the
    step takes it into the hidden resource. A live reload passes the world on encoded, so nothing points into old code.
14. **2D lays its level flat** and shares all but heights. *Turned down:* a search over cells, in 8 directions.

## The template

`thrum new night --template stealth`: a walled court with a house, a door, a ladder to the roof and two guards. Carry
the bell out past them. About 300 lines, with the page's guard and test as written. `top-down`'s 32 followers become
walkers who go round two walls. The first-person cloister stays empty: its evening is quiet by design.

## Slices

1. **Somebody finds the way.** Delete the 13,000 lines and the `herd-3d` scenes that need them. Ground, trees,
   `walk_to`, `run_to`, `NoWay`, `Walkable3d`, ground and way in the picture. *Proof:* one walker visits 200 random
   places in the cloister and enters no wall, while a rule raises and drops one across its way. One digest on the Mac,
   in Chrome and on an iPhone, also after a save, a rewind and a replay taken while tiles and ways wait. Time it on all
   three.
2. **A square of two hundred.** Decisions 6, 7, 10 and 11. *Proof:* the page's square for ten minutes with a player
   walking through: nobody 10 cm into another or stuck for 20 s, judged in motion by somebody who did not build it. The
   openings again, and the costs at 200, 2,000 and 10,000 on three devices.
3. **A guard who looks and listens.** Senses, noises, `walk_round`, `search`, `minds`, the F1 view. *Proof:* the page's
   game and test. An agent with `thrum mcp` alone finds why a guard with a planted fault ignores the thief.
4. **The `stealth` template,** without door and ladder. *Proof:* somebody with only the book adds one who heeds a cry.
5. **A herd.** `Choice`, `take_place`, `wander`, `flee`, `keeps_with`. *Proof:* twenty deer and three marks for ten
   minutes: all drink, never two at a mark, and they are together again within a minute of each fright.
6. **2D.** *Proof:* 2,000 in `top-down` at the 3D cost, and a copy of the outside swarm game steers by orders.
7. **Cover, doors, lifts, ladders, leaps, `follow`.** *Proof:* a friend follows through a door, round a pushed crate, up
   a ladder, over a gap and onto a lift. Five soldiers in hiding are never in the player's sight. Finish the template.
8. **One set of parts.** Move `examples/v1-game`'s wildlife over, delete `herd-3d`, `npc-run`, ORCA and
   `npc_conformance.py`, and rewrite both designs. *Proof:* `./dev check` and the wildlife's visual round pass.

## Still open

- **Flat tiles.** Half the town's tiles are bare level ground. One polygon each, without cells, should halve its time.
- **Hearing round corners.** A noise goes straight through walls. The way there would be fairer. Play it in slice 3.
- **Cover from several enemies,** and how many places are worth a ray. Slice 7 starts with 16 for each order.
- **Water too deep to wade** should cut the ground once [lakes](world.md) land. **Fliers** have no ground: steer them
  and leave the moving to a rule. **Finding ladders and gaps unasked** waits until somebody tires of placing them.
- An empty tick costs 0.25 ms more at `max_entities(20_000)` than at 256, for slots nobody uses. Look at it in slice 2.
