# Characters with a mind of their own

Part 1 is the book page `docs/sdk/minds.md` as it reads when the work is done. Part 2 is for the builder.

# Part 1. The book page

You say what a character wants and when. The engine finds the way over the level you built, keeps people off the walls
and apart, and makes the far ones cheap. There is no map to make. Examples start with `use thrum::prelude::*;`.

## A guard

He walks a round, looks into noises, chases a thief round a corner, searches where he lost him and goes back. Run
`thrum new cloister --template first-person`. In its `src/rules.rs` put `.on(PEOPLE)` after the `.standing()` in
`walker`. In `cloister`, add `post_a_guard` after `hang` and `guard, walkers3d::step` after `again`. Then add:

```rust
const PEOPLE: Layer = Layer::new("people");
const POST: Mark = Mark::new("post");
#[derive(Component)] pub struct Guard;

fn post_a_guard(mut level: LevelMut3d, mut entities: Entities) {
    let posts = [vec3(-5, 0, -9), vec3(4, 0, -7), vec3(10, 1.5, -1), vec3(-5, 0, 8)];
    posts.into_iter().for_each(|post| level.set_mark(POST, post));
    entities.spawn((
        Transform3d::at(-5, 0, -9),
        Collider3d::capsule(0.35, 1.8).standing(),
        Model::capsule(0.25, 1.8).standing().material(PLUM),
        Walker3d::new().walks(1.4).runs(4),
        Senses3d::of(PEOPLE).sight(18, Angle::degrees(110)).remembers(seconds(12)),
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

A noise is what a rule makes: `noises.make(at.position, 12)`, with a `ResMut<Noises3d>`, is heard within 12 m.

- **The order of the questions is the guard's mind.** The first with an answer wins. All are asked again every tick, so
  what must run to its end once begun, such as a sword stroke, needs an enum of your own.
- **An order stands until you give another.** The same word again is the same order, and only its goal moves.
- He looks ten times a second, from his eyes at nine tenths of his height to the other's eyes and middle. One clear line
  is enough. 110 degrees is the whole cone, but within 1.5 m he notices anybody. `.hearing(2)` hears twice as far.
- `sees()` is the nearest, `lost()` whom he saw and no longer sees, `heard()` the last noise. Each has `who`, `place`,
  `distance` and `since`: ask for `thief.since > seconds(0.4)` and he takes a moment to be sure.
- **Give an order the whole of what he noticed,** and he does not forget it on the way: his 12 seconds start when he
  first gets there, can get no nearer or has gone for a minute. So a bell on a roof brings him under it, and then he
  goes back to his round. Given only `noise.place`, he counts from the noise. `run_to(entity)` needs no senses.

## What a walker can be told and asked

| Order | What it does | It chooses another place when |
|---|---|---|
| `walk_to(x)`, `run_to(x)` | Goes there and stands, a metre short of a person | `x` moves a step away |
| `follow(who, 2.5)` | Stays that near, runs when left behind, steps aside | `who` is farther off |
| `walk_round(MARK, rest)` | Goes from mark to mark, later from where it left off | It has rested and looked about |
| `wander(place, 12)` | Strolls about near a place | It has rested, or its stroll ends too far off |
| `search(place, 8)` | Goes there, then looks round the corners within 8 m | It has looked, or `place` is 8 m off |
| `flee(place, 40)` | Runs until that is 40 m of walking away | The danger would be there first |
| `take_place(MARK)` | Takes the nearest free one of these marks, or waits for one | Never, until another order |
| `take_cover(from, 12)` | Goes where its eyes and middle can't be seen from there | They could be |
| `peek(at)` | Steps out, or stands up, to where it sees that | It doesn't. It remembers its cover |
| `stop()`, `face(place)`, `push(velocity)` | Stands; looks there whatever it does; is thrown and lands | |

It walks unless you say `run_to`, `flee` or `walker.running()` before the order. After `walker.crouching()` it goes at
half its pace with its collider at 0.6 of the height, and a wall of 1 m hides it. Lower a player's collider when he
crouches and it hides him too. A walker turns the way it goes, a full turn a second at most. Its size is its collider's.

`walker.going()` says how it goes: `Walking`, `Arrived`, `Waiting`, `NoWay`, `Door(entity)`, `Climbing`, `Jumping`,
`Riding` or `Falling`. `walker.stood()` is how long it has been where it was sent. Whoever is stopped by those who have
arrived has arrived too. What it can do goes in the spawn: `Walker3d::new().climbs().jumps().opens(DOORS)`.
`.apart(0.5)` likes that much room round it, and `.keeps_with(DEER)` moves with others on that layer as a herd does.

- **What stops it, and what hides.** Every solid piece of the level is ground and wall to a walker, and every drawn one
  hides what is behind it. An unseen box at a yard's edge stops a walk and no look. To choose, name the layers, of
  unseen boxes too: `Walker3d::new().on((GROUND, GLASS))` as in a move, and
  `Senses3d::of(PEOPLE).walls((GROUND, HEDGE))` as in `Acoustics`. Now glass stops only a walk, and a hedge only a look.
- **Shoulders give.** Draw people 0.7 as wide as their colliders. A crowd stands that near, and nearer in a press.

## A square with two hundred people

```rust
const GROUND: Layer = Layer::new("ground");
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
        let at = Transform3d::from(walkable.somewhere(Vec3::ZERO, 20, &mut random));
        let body = (Collider3d::capsule(0.35, 1.8).standing(), Model::capsule(0.25, 1.8).standing());
        let walker = Walker3d::new().walks(random.between(num(1.1), num(1.6)));
        entities.spawn((at, body.0, body.1, walker, Shopper));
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

Its game needs `.max_entities(1_000)`. `Walkable3d` knows the ground: `somewhere(near, within, &mut random)`,
`nearest(place)` and `way(from, to)`, the metres to walk or `None`. Ask that one [in turns](lane.md#think-in-turns).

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
        deer.thirst = (deer.thirst + tick.dt() * if drinking { num(-0.06) } else { num(0.004) }).max(0);
        // Once at the water it drinks its fill.
        let drink = if drinking && deer.thirst > 0 { Num::ONE } else { deer.thirst };
        match deer.want.pick([(Want::Graze, num(0.4)), (Want::Drink, drink), (Want::Bolt, fear)]) {
            Want::Graze => walker.wander(middle, 12),
            Want::Drink => walker.take_place(WATERSIDE),
            Want::Bolt => walker.flee(danger.map_or(middle, |it| it.place), 40),
        }
    }
}
```

`pick` takes the highest score, never a zero, and what it wants already counts a fifth more, so it doesn't dither. What
has to be finished scores more while it lasts, as `drink` does. Give each deer a first `thirst` of its own, up to a
half, or all go at once. Left alone they graze nine tenths of the time and drink every two minutes.

## A squad, a friend and a swarm

```rust
fn squad(mut all: Query<(&Transform3d, &mut Soldier, &mut Walker3d, &Senses3d)>, mut cry: ResMut<Noises3d>, now: Tick) {
    for (at, soldier, walker, senses) in &mut all {
        let Some(foe) = senses.sees().or(senses.lost()) else { continue };
        if soldier.out.running(now) {
            walker.peek(foe); // Fire here when `senses.sees()`.
            cry.tell(at.position, 30, foe);
        } else {
            walker.running().take_cover(foe, 12);
            if walker.arrived() && walker.stood() > seconds(2) {
                soldier.out.start(now, seconds(1.5));
            }
        }
    }
}
```

`tell` is a cry that carries what the caller noticed: whoever hears it and watches for such people now knows where this
one was. A friend is one line, `walker.follow(*hero, 2.5)`, and with `.climbs().jumps()` he takes ladders and gaps after
you. So is a swarm in 2D, `bug.run_to(hero.position)` on a `Walker2d`. There the words have `2d` for `3d`, the rule is
`walkers::step`, solid tiles are walls and the ground is seen from above. A side-on platformer has none.

## When the level changes

- **A rule edits the level** and the ground follows, usually in the same tick. Whoever was going that way turns.
- **A crate, a cart or a lift** is a box or a compound with a `Body3d`. Still for a second, it is ground: people go
  round it, or over it when it is no higher than a step. While it moves they make room, and it carries whoever is on it.
- **People are never ground,** however long they stand. Walkers go round a player and never push him, and a walker in
  the way steps aside. If a player fills a doorway the others wait, and `going()` is `Waiting`.
- **A thrown crate** flies through a walker without a body. Give him `Body3d::kinematic()` and name `physics3d::step`
  after `walkers3d::step`: it bounces off him, light or heavy, he shoves what he walks into, and what falls on his head
  lies there. To knock him over, `push` him in a rule that reads `Contact3d`.
- **A ladder or a gap** is something you add: `level.ladder(foot, top, GROUND)`, `level.leap(from, to, GROUND)`.
- **A door** is an entity on a layer a walker `opens`. The walker stops with `Going::Door(door)`, your rule opens it,
  and the walker goes on once it is out of the way. A shut door hides what is behind it, and so does a crate.
- **No way there?** It goes as near as it can and stands, and `going()` is `NoWay`. It sets off by itself when a way
  opens. The terminal says once why: *guard 3 finds no way to (12, 3, 4): a step of 0.5 m, and it climbs 0.3 m.*

## What happens in a tick

Your rules run every tick for everyone. Then `walkers3d::step` takes in what changed in the level, finds the ways asked
for, steers and moves everyone, and last looks and listens. A rule before it gives orders and reads what was noticed a
tick ago. A rule after it sees where people are now, and a noise it makes is heard in the next tick. The 400 nearest a
player steer every tick, or as many as you say: `scene.walkers3d(Walkers3d::default().in_full(800))`. The rest steer 15
times a second and glide between. *Estimated, until slice 2 times it:* on a fast Mac the step takes 0.4 ms for 200
people, 1.5 for 2,000 and 3.5 for 10,000, and 2 more while ground is being made; in Chrome a third to a half more.

Up to 90 by 90 m the whole ground is made as the scene opens, behind your [loading screen](lane.md#enter-a-big-scene): a
quarter of a second at most, a third in Chrome. In a larger level the rest follows in play, nearest the walkers first.
At 200 by 200 m that takes 8 seconds, and whoever is sent farther is `Waiting` until then.

## See what it thinks, and test it

Press F1 and choose **Minds**, or ask `thrum mcp`'s `picture` with `minds: true`. The game shows the ground, each one's
way, its cone of sight, what it remembers and its scores. The tool `minds` answers in words for one entity:

```text
guard 3   order  running search (4.0, 0, 9.5) within 8, for 3.2 s, last given at src/rules.rs:320
          going  Walking, 6.1 m to go, held up 0.4 s by guard 5
          knows  hero, lost 3.2 s ago at (4.0, 0, 9.5), forgets 12 s after getting there
          before walk_round "post", src/rules.rs:324, until it saw hero at tick 1204
```

In the tests of `src/lib.rs`, with `Guard` added to what they use from `rules`:

```rust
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

T0627 says that no rule of a scene with walkers is the step, T0628 that a walker has no standing capsule, T0629 that a
scene has a fifth sort of walker, by size or by `on`, and T0630 that an order names a mark not set.

# Part 2. Build notes

Timings are from an M3 Max, one worker unless said, at a load average of 15 to 60: medians, or the best of four. "V8" is
the same code as WebAssembly without SIMD in Node 24, and gave the same digests. **Nothing has run on an iPhone, and the
real step is not built.** The page's code compiles and ran over a throwaway step: in the real template the guard climbs
to the terrace, stands under a bell on the gate tower, goes back to his round and chases the hero into the gallery. Not
tried: `crouching`, `on`, `walls`, doors, lifts, ladders, 2D.

## What exists, and what becomes of it

`thrum-nav` (8,300 lines) makes tiles of ground from a `FixedLevel` and finds ways. `thrum-npc` (20,000) has the parts
of a character and leaves nine passes, their order and all storage to its host. No SDK game reaches them.

| Part | Becomes |
|---|---|
| Nav: tiles and their price, gates, links, overlay geometry | Kept. Add a flat graph, trees, sliding |
| Nav: a search for each character (`route.rs`), `coarse.rs`, the cooked file | Left to `trek-3d` and the valley walk |
| NPC: steering and flock terms, senses, scoring, spots | Kept behind the page's words. Mend hearing: it never forgets |
| NPC: ORCA, neighbour search, tiers, cadence, wake | Replaced: decisions 7 and 14 |
| NPC: routines, day clock, itineraries, holds, mover, pass order, custom senses | Unused: see Still open |

## The shape

```text
walkers3d::step
  1 ground   this tick's level recipe against the last one's, and things come to rest -> tiles to make -> flat graph
  2 ways     new (goal polygon, sort of walker) -> one tree from the goal, shared by all who want it
  3 move     rank by distance to a player, grid, next corner, steer, push apart, stay on the ground, height, turn
  4 notice   who is in reach and in the cone -> rays, longest waiting first; noises; memory
```

It is an ordinary public rule over a hidden provided resource, as `physics3d::step` is over `PhysicsContacts3d`, in
`crates/thrum/src/walkers3d.rs`, with the arithmetic in the two crates. A game that names no step must ship none of it.

| State | Owner | In the digest and a world image |
|---|---|---|
| Order and since when, the memory it is for, places chosen, going, velocity | `Walker3d` | Yes |
| What was noticed and when; noises not yet heard | `Senses3d`; `Noises3d` | Yes |
| Which tiles are done, which wait and their old polygons, things at rest | Hidden resource | Yes, a few KB |
| Tiles, flat graph, trees, grid | Hidden resource, shared by `Arc` with a rewind's copies | No, made again |

A tick pays for every tree asked for in it, in memory or not. Otherwise a restored game finds its ways in other ticks.
What only `minds` shows, such as an order's line (`#[track_caller]`), is kept in `dev` builds and encodes to nothing.

## Decisions

1. **One rule with a stated order.** Nobody can put nine passes in the wrong order if there is one. `profile` times its
   parts. A step that ran unasked would not say whether a rule reads old places or new ones.
2. **Rules run for everyone every tick; only the engine's work gives way.** Tiers broke rules at every change of tier.
3. **Ordered questions make a mind.** The guard, written four ways over the same calls: questions in order, 13 lines,
   answer anything at once and have no stages, so the engine keeps memory and rounds. An enum of states, 28, has them,
   but each needs its ways in and out. Scores, 29, are four invented numbers that mean only their order. A behaviour
   tree, 23 and 26 to run it, asks the same questions and needs a board to carry each answer on. So the book teaches
   questions, scores where needs compete and an enum for what must finish.
4. **The same verb is the same order.** Only another verb, or a search outside the old circle, starts its clock and its
   history again. Against a moving foe each of five soldiers chose 2 to 10 places a minute, and 27 to 50 when a moved
   goal began anew.
5. **Memory belongs to the senses, and an order says which memory it is for:** a `Noticed` turns into a goal that
   carries when it began. That memory's clock waits until the walker first stops for the order, not at each corner of a
   search. Somebody just lost is followed for half a second more, so a chase turns the corner.
6. **One tree for each goal.** Grown from the goal over the flat graph, it gives all their next polygon, and a funnel
   along it the next corner. Over a town of 5,300 polygons it takes 0.23 ms (V8 0.32) for any number of people; today's
   search takes 1.7 ms (2.0) for one who goes 110 m. A tick settles 20,000 polygons at most, oldest order first.
7. **Steer by the time until contact, then push apart what still touches,** by half each. People do the
   [first](https://arxiv.org/abs/1412.1082). ORCA promises no contact, so it locks: two groups of 30 did not pass each
   other within 180 s in openings of 0.9, 1.2 and 1.5 m, and this took 163, 95 and 64. Bodies count as 0.7 of their
   colliders' width: in a square of 200 no two middles came nearer than 0.499 m. **Who is stopped by those who have
   arrived has arrived.** Of 2,000 sent to one spot 5 then end 15 cm or more inside a neighbour, and 871 without it.
8. **Walkers ride the ground's surface,** whose edge already keeps a body's width from every wall. The kinematic move
   takes 10 to 16 µs each, all of part 3 only 1.5. `move_shape` is for the air and lost ground. **Round the mesh's
   `climb` up** (`thrum-nav/src/agent.rs:221`). Rounded down it shuts steps of exactly 0.3 m, such as the cloister's.
9. **Ground is made as the game runs, and paid for by `tile_price`,** known before a tile is built: 12,000 to 23,000 a
   ms on the Mac, 10,000 to 17,000 in V8, over floors, hills and 0.25 m terrain. Entering a scene spends 4 million,
   nearest the marks and walkers first, or where an `on_enter` rule asks. A tick spends 30,000, and 120,000 more on
   tiles that changed; a dearer tile saves up. Fixed counts keep machines in step. Native builds use every core. Cells
   are a quarter of the radius, or a 0.9 m door shuts. `Ground::flat` gets tiles round pieces, walkers, goals.

   | Body 0.35 by 1.8 m, load 17 to 25 | Tiles | Price | Mac; on 8 cores | V8 |
   |---|---|---|---|---|
   | The first-person cloister, the largest template level, 44 m | 64 | 1.0 M | 53; 13 ms | 81 ms |
   | A town of 200 by 200 m, 80 houses, flat; on hills | 1,332 | 18.6; 20 M | 1.1, 0.95; 0.2 s | 1.7; 1.4 s |
   | One tile, median and worst; on 0.25 m terrain | 1 | 14; 18 k | 0.7, 3.5; 1.6, 2.3 ms | 1.2, 3.9; 1.9, 2.9 ms |
   | A door of 1.2 m changes; a wall of 12 m | 2; 8 | 29; 116 k | 1.4; 4.9 ms | 2.3; 7.2 ms |

10. **A restored world needs all its done tiles before its next tick.** A code reload hands them over beside the world
    image (`ReloadHandoff`, `NavTile::to_stored`): 485 KB and 55 ms for the town, not a second. The game keeps 16 MB of
    them by identity for a scene entered again. Loading a player's save is entering. Whoever joins a match makes his own
    behind the joining screen, 0.2 s on eight cores and 1.7 s in Chrome, and need not believe a host's. A cooked file
    would not know a rule's level.
11. **Only boxes and compounds with a `Body3d` become ground,** solids to the tile builder: still for a second, no
    sensor, no player's character. A door is a gate. All else is steered round, or a man standing in a 1.8 m opening
    would shut it. [Unity](https://docs.unity3d.com/Packages/com.unity.ai.navigation@2.0/manual/AboutObstacles.html)
    spares characters too.
12. **Flight never runs through the danger.** Grow the danger's tree, then one from the runner that enters a polygon
    only if he is there before a danger at three quarters of his speed. Take the nearest place `length` from the danger,
    else the farthest. In a yard of 40 m with one opening and a danger in chase, "the farthest place" passed within 2 m
    of it in 55 of 61 runs, and this in 5. Each choice takes 0.1 to 0.3 ms, paid from the polygons of decision 6.
13. **Walkers move before `physics3d::step`,** which sweeps their kinematic bodies through the crates. Tried: a cube of
    100 kg or 5 t thrown at 12 m/s stops at him. Spawn tuples end at six parts, which the guard fills: let `bundle!`
    (`entity.rs`) go to eight.
14. **What gives way is counted in people, never in milliseconds:** first the steering of those beyond the 400 nearest a
    player, then looks (64 a tick, two rays of 4 to 13 µs each), new ways, new ground. Never your rules, nor the walls.

    | A tick, whole town: median | 200 | 2,000 | 10,000 |
    |---|---|---|---|
    | Part 3 with everyone in full, Mac; V8 | 0.33; 0.37 ms | 3.2; 3.8 ms | 17; 22 ms |
    | Part 3 with 400 in full, Mac; V8 | the same | 0.8; 0.97 ms | 1.8; 2.2 ms |
    | Its columns through the SDK, Mac | 0.02 ms | 0.2 ms | 1.0 ms |

    The page's figures add up parts 3 and 4, the columns and 30,000 of ground. New ways can add 1 ms, a changed wall 5.
    The price of 400: of 2,000 pressing on one spot 541 stood 5 cm or more into a neighbour, and 10 with all in full.
15. **Four sorts of ground a scene,** by collider size and `on`; sizes within a tenth share one, and a crouch keeps its
    own. 2D lays its level flat and shares all but heights and eyes.

## Slices

1. **Somebody finds the way.** Ground, trees, `walk_to`, `run_to`, `on`, `NoWay`, `Walkable3d`, the reload, ground and
   way in the picture. *Proof:* one walker visits 200 random places in the cloister, terrace too, and enters no wall,
   while a rule raises and drops one across its way. One digest on the Mac, in Chrome and on an iPhone, also after a
   world image, a rewind and a replay taken while tiles and ways wait. Entry, the town and its reload timed on each.
2. **A square of two hundred.** Decisions 7, 11, 13 and 14. *Proof:* the page's square for ten minutes with a player who
   walks through, then stands in a doorway for a minute: no two middles nearer than 0.4 m, nobody stuck for 20 s but at
   that door, and all through once he leaves. A thrown crate bounces. Somebody else judges it in motion. The page's
   costs, timed on each device.
3. **A guard who looks and listens.** Senses, noises, `walk_round`, `search`, `walls`, `minds`, the F1 view. *Proof:*
   somebody with only the page types it into a new cloister and is chased. The page's test, and one with a bell on the
   gate tower, after which he is on his round within 30 s. An agent with `thrum mcp` alone finds a planted fault.
4. **`thrum new night --template stealth`:** carry a bell out of a walled court with a house and two guards. Its door
   and its ladder wait for slice 7. *Proof:* somebody with only the book adds a guard who heeds a cry.
5. **A herd.** `Choice`, `take_place`, `wander`, `flee`, `keeps_with`. *Proof:* twenty deer and three marks for ten
   minutes: each grazes three quarters of the time and drinks, never two at a mark, and they are together again within a
   minute of each fright. In the yard of decision 12 none that has a way out runs past the danger.
6. **2D.** *Proof:* 2,000 in `top-down` go round two walls at the 3D cost, and so does a copy of the outside swarm game.
7. **Cover, `crouching`, doors, lifts, ladders, leaps, `follow`.** *Proof:* a friend follows through a door, round a
   pushed crate, up a ladder, over a gap and onto a lift. Five soldiers, two of them behind walls of 1 m, show a player
   who walks neither eyes nor middle from cover, and each takes his turns. Finish `stealth`.
8. **One set of parts.** Move `examples/v1-game`'s wildlife over, delete what decisions 7 and 14 replaced, and rewrite
   both designs. *Proof:* `./dev check` and the wildlife's visual round pass.

## Still open

- **For the owner: may the routines and the day clock go?** They should: 13,000 lines, for characters who live through a
  day unseen, which only the scenes `herd-3d` and `npc-run` use. Slice 8 would delete them and both scenes. If a town
  that lives while you are away is wanted soon, they stay. No slice waits for this.
- **Bare tiles.** A quarter of the flat town's tiles are only floor and take a fifth of its time. Give each one polygon.
- **Another door** when a player fills this one: a price for the polygon he stands in (slice 2). **Hearing round
  corners:** noise goes through walls, the way there would be fairer (slice 3). **Cover** from several enemies, and how
  many places are worth a ray: slice 7 starts with 16.
- **Water too deep to wade** should cut the ground once [lakes](world.md) land. **Fliers** have no ground: steer them
  and leave the moving to a rule. **Finding ladders unasked** waits until somebody tires of placing them.
