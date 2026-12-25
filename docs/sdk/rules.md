# Write your first rule

Put world-changing functions in `src/rules.rs`. A rule receives just the data
it needs. This one moves the player-controlled ship horizontally. It uses
`Num` and the tick duration so the same input gives the same movement in a
test, on the Mac and in Chrome.

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Pilot {
    #[bind(Keys::A_D, Keys::LEFT_RIGHT)]
    steer: Axis,
}

fn steer(ship: &mut Transform2d, pilot: &Pilot, tick: Tick) {
    ship.position.x += pilot.steer * Num::from(9) * tick.dt();
}
```

The template declares the module with `rules_module!(crate::rules)` and
attaches the function with the scene player's `control` method.
Run the startup and portable-rules checks without opening a window.

```sh
thrum check
```

The rest of this chapter covers what a rule can take, how a game is split into scenes and phases,
and how rules are ordered.

## Keep state in components and resources

A rule changes only what it names in its parameters. Data that belongs to one thing, such as a ship's
fuel, is a component on that thing's entity. Data that belongs to the whole game or scene, such as the
score, is a resource. Each derive brings `Clone`, `PartialEq` and `Debug`, and `Component` brings `Copy` too; a
`Resource` or a [`Data`](errors.md) type says `Copy` itself, because it may hold a list. Keeping all changing state in components and resources is what lets the SDK rewind,
replay and save a game.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Fuel(u32);

#[derive(Resource, Default)]
struct Score(u32);

#[derive(Resource)]
struct Burn(u32);

fn arena(scene: &mut Scene) {
    scene.resource(Score::default());
    scene.resource(Burn(2));
    scene.rules(burn_fuel);
}

fn burn_fuel(mut tanks: Query<'_, &mut Fuel>, burn: Res<'_, Burn>, mut score: ResMut<'_, Score>) {
    for fuel in &mut tanks {
        fuel.0 = fuel.0.saturating_sub(burn.0);
    }
    score.0 += 1;
}
```

`Res` reads a resource and `ResMut` changes it. `scene.resource` provides a resource each time the scene
is entered. `Game::resource` provides one that lasts across scenes. A rule returns nothing or a
`Result`; an error refuses the tick and names the rule. A rule cannot keep its own state in a captured
variable, because that state would not rewind. Rules take at most eight parameters, and
[a struct of them](#bundle-parameters-a-rule-needs) counts as one.

A rule that several scenes share asks for `Option<Res<T>>`, `Option<ResMut<T>>` or `Option<Phase<T>>`. It is `None`
where the scene has no such resource or phases, and so is the same question in a frame function.

## Describe a game and its scenes

A game is a list of scenes, such as a title, a level or a results page. One scene runs at a time.
A scene is a Rust type whose fields are what the scene is entered with, and a function that
describes its rules and look. The type derives `Scene`, which implements `SceneType`.

`Game::new` gives a `NewGame`. Its first `.scene(...)` must be a scene whose type has a `Default`, because
that is where the game starts, and it gives a `Game` you can add more scenes to. In a game you check
with `thrum check`, the game declares its rules module with `rules_module!`. The macro gives a
`RulesModule`, which `.add` attaches. The checker then makes sure every rule the game registers is a
named function in that module and that the module keeps to the portable rules.

```rust
// src/lib.rs
use thrum::prelude::*;

mod rules;

pub fn game() -> Game {
    let new_game: thrum::NewGame = Game::new("Caves").add(rules_module!(crate::rules));
    new_game
        .resource(rules::Best::default())
        .scene(rules::title)
        .scene(rules::cave)
}
```

```rust
// src/rules.rs
use thrum::prelude::*;

#[derive(Scene, Default)]
pub struct Title;

#[derive(Scene)]
pub struct Cave {
    pub depth: u32,
}

#[derive(Resource, Default)]
pub struct Best(u32);

#[derive(Resource)]
struct Air(u32);

pub fn title(scene: &mut Scene<Title>) {
    scene.rules(begin);
}

fn begin(tick: Tick, mut scenes: Scenes<'_>) {
    if tick.seconds() > seconds(2) {
        scenes.go_to(Cave { depth: 1 });
    }
}

pub fn cave(scene: &mut Scene<Cave>) {
    scene.resource(Air(600));
    scene.on_enter(record_depth);
    scene.rules((breathe, surface));
}

fn record_depth(cave: Res<'_, Cave>, mut best: ResMut<'_, Best>) {
    best.0 = best.0.max(cave.depth);
}

fn breathe(mut air: ResMut<'_, Air>) {
    air.0 = air.0.saturating_sub(1);
}

fn surface(air: Res<'_, Air>, mut scenes: Scenes<'_>) {
    if air.0 == 0 {
        scenes.go_to(Title);
    }
}
```

Notice:

- A rule reads the running scene's value with `Res`, here `Res<'_, Cave>`.
- `Scenes::go_to` asks for a scene change that lands after the tick's rules finish. The first request
  in a tick wins, and later ones return `false`.
- `scene.on_enter` and `scene.on_exit` add rules that run as the scene is entered and left.
- A frame function, which runs for one screen, asks for a scene with `Request::scene` instead. That
  gives a `SceneRequest`, and its `restoring` enters the scene from a save
  ([Save progress and replays](saves.md)). The running scene must list the target with
  `scene.accepts::<Results>()`.
- `scene.add(part)` runs another function on the same scene, so a long scene can be described in parts.

## Split a scene into phases

A phase is one stage of a scene, such as a countdown, a round or an intermission. A scene is in one
phase at a time. Each phase can have its own rules, its own entry and exit rules and a length.
Derive `Phase` on an enum; the derive implements `PhaseType`.

```rust
use thrum::prelude::*;

#[derive(Phase)]
enum Round {
    Countdown,
    Fight,
    Over,
}

#[derive(Component)]
struct Health(u32);

#[derive(Resource, Default)]
struct Shown {
    left: Option<Seconds>,
}

fn arena(scene: &mut Scene) {
    scene.resource(Shown::default());
    scene.phases(Round::Countdown);
    scene.phase(Round::Countdown).lasts(seconds(3)).then(Round::Fight);
    scene
        .phase(Round::Fight)
        .lasts(seconds(90))
        .then(Round::Over)
        .rules(last_one_standing);
    scene.phase(Round::Over).on_enter(freeze_clock);
    scene.rules(show_clock);
    scene.each_frame(announce);
}

fn last_one_standing(fighters: Query<'_, &Health>, mut round: PhaseMut<'_, Round>) {
    if fighters.iter().filter(|health| health.0 > 0).count() <= 1 {
        round.go_to(Round::Over);
    }
}

fn show_clock(round: Phase<'_, Round>, mut shown: ResMut<'_, Shown>) {
    let clock: PhaseClock = round.clock();
    shown.left = clock.left();
}

fn freeze_clock(mut shown: ResMut<'_, Shown>) {
    shown.left = None;
}

fn announce(round: Phase<'_, Round>, mut ui: Ui<'_>) {
    if round.is(Round::Over) {
        ui.top_center(|ui| ui.title("It is over"));
    }
}
```

Notice:

- `scene.phases(first)` names the phase the scene starts in, and declares every phase of the enum that
  has no fields. Call it once. A phase with fields, such as `Wave(3)`, or a phase that is a struct is
  declared by its own `scene.phase(Wave(3))`, and a move to one that isn't declared is refused with
  `T0219`.
- `scene.phase(value)` gives a `PhaseBlock`. Its `rules`, `on_enter` and `on_exit` add rules to that
  phase, and its rules run at the block's place in the scene's written order.
- `.lasts(seconds(90))` sets the phase's length, and `.then(next)` is the phase it moves to when time is
  up. `.lasts` also takes a read-only function that returns `Seconds`, so a length can come from a
  resource. `.then_run(rule)` runs a rule once at the deadline instead.
- The `Phase` reader gives the phase with `get`, checks it with `is`, and gives the time in the phase
  with `time`. A frame function can take it too. Its `clock` is a `PhaseClock`, whose `left` is the time remaining, or `None` for a phase
  with no length.
- `PhaseMut` reads the same and asks for a change with `go_to`, which lands at the end of the tick.
  From a scene-enter rule, `resume(phase, PhaseClock::at(seconds(4)))` starts in a phase with time
  already spent, which is how a loaded game picks up where it stopped.

## Order rules and run them only sometimes

Rules run in the order the scene function writes them. What one rule did is what the next one sees.
Group rules in a tuple to keep them together, and configure a rule or a group to run only in some
phases, only when a condition holds, or at a fixed interval.

```rust
use thrum::ConfiguredRules;
use thrum::prelude::*;

#[derive(Phase)]
enum Wave {
    Fight,
    Rest,
}

#[derive(Resource, Default)]
struct Spawner {
    due: u32,
    wounded: u32,
}

fn queue_enemy(mut spawner: ResMut<'_, Spawner>) {
    spawner.due += 1;
}

fn move_enemies() {}

fn heal(mut spawner: ResMut<'_, Spawner>) {
    spawner.wounded = spawner.wounded.saturating_sub(1);
}

fn anyone_wounded(spawner: Res<'_, Spawner>) -> bool {
    spawner.wounded > 0
}

fn combat() -> ConfiguredRules {
    (queue_enemy.every(seconds(2)), move_enemies).during(Wave::Fight)
}

fn arena(scene: &mut Scene) {
    scene.resource(Spawner::default());
    scene.phases(Wave::Fight);
    scene.rules((combat(), heal.during(Wave::Rest).when(anyone_wounded)));
}
```

Notice:

- `Rules` is what `scene.rules` takes: a named function, a tuple of rules, or a configured rule. A
  tuple holds up to seven rules, and tuples nest, so group more than seven as
  `((a, b, c, d), (e, f, g, h))`.
- `.during(phase)` takes one phase or a tuple of phases. `.when(condition)` takes a read-only function
  that returns `bool`. `.every(seconds(2))` runs once at the end of each interval.
- Each of these returns a `ConfiguredRules`, which can be configured again or returned from a function
  to share a group between scenes.
- `.even_when_paused()` lets a rule run in a paused tick that admits input, such as one that accepts a
  player's menu choice.

## Bundle parameters a rule needs

When a rule needs more than eight parameters, or several rules need the same set, derive `Params` on a
struct of them. The struct is itself one parameter.

```rust
use thrum::prelude::*;

#[derive(Resource)]
struct Gravity(Num);

#[derive(Component)]
struct Fall(Num);

#[derive(Component)]
struct Wind(Vec2);

#[derive(Params)]
struct World<'t> {
    gravity: Res<'t, Gravity>,
    winds: Query<'t, &'t Wind>,
    tick: Tick,
}

fn fall(mut bodies: Query<'_, (&mut Fall, &mut Transform2d)>, world: World<'_>) {
    let wind: Vec2 = world.winds.iter().map(|wind| wind.0).sum();
    for (fall, at) in &mut bodies {
        fall.0 -= world.gravity.0 * world.tick.dt();
        at.position += (wind + Vec2::Y * fall.0) * world.tick.dt();
    }
}
```

The struct takes one lifetime and its fields are ordinary rule parameters. A borrow in a field takes the
struct's lifetime too, as in `&'t Wind`.

A frame function takes such a struct too, with `Ui`, `Me`, `Shown` or `Screen` among its fields:

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Health(i32);

#[derive(Params)]
struct Mine<'t> {
    me: Me,
    healths: Query<'t, &'t Health>,
}

fn status(mine: Mine<'_>, mut ui: Ui<'_>) {
    if let Some(health) = mine.healths.get(mine.me.character()) {
        ui.top_left(|ui| ui.text(format!("Health {}", health.0)));
    }
}
```

`Me` is the player at this screen, so a rule cannot take it, nor can a struct that a rule takes. A rule that
runs for one player's character writes `me: Entity`.

## Tell later rules what happened

A rule sends an event with `Emit`, and rules later in the same tick read it with `Events`. Use an
event when one rule notices something and others act on it, such as a hit that changes the score
and plays a sound.

```rust
use thrum::prelude::*;

#[derive(Event)]
struct Scored {
    points: u32,
}

#[derive(Resource, Default)]
struct Score(u32);

fn arena(scene: &mut Scene) {
    scene.resource(Score::default());
    scene.rules((goal, add_points));
}

fn goal(mut scored: Emit<'_, Scored>) {
    scored.send(Scored { points: 3 });
}

fn add_points(scored: Events<'_, Scored>, mut score: ResMut<'_, Score>) {
    for event in scored.read() {
        score.0 += event.points;
    }
}
```

`Events` sees only what rules before it sent this tick, so the reader must come after the sender.
A frame function can read the same events to show or play them, and it reads each event once. A picture
stands between two ticks, on the way from one to the next, so what a tick did is told as the picture gets
there: a blow sounds and sparks in the picture where the hammer lands. What a rule sends because of a button,
a key or a command it read in that tick is told at once, in the first picture after it, so that a press is
never answered late. That holds for the rule that reads the button. What another rule sends when it reads that
event, and what follows a trigger, a stick or an axis, is told at the end of the tick like the rest.

When a scene ends, its frame functions still read what its ticks before the last one told, once and at the
latest just before the next scene's first picture. What a rule sends in the tick that calls `go_to` belongs to a
world that no picture shows, and no frame function reads it. So let the scene go on for a moment after the
blow that ends it, in [a phase](#split-a-scene-into-phases) that lasts as long as the sound.

## See what nothing reads

`thrum check` ends with a note for each thing the game describes and nothing in it uses: an event that is
sent and never read, or read and never sent, a resource or a setting that no function takes, records that no
function reads or that the game never loads, offers that no frame function shows, an action map whose input
context nothing enters, and a scene that nothing enters. A note stops nothing, because the rule that reads it
may be the next one you write.

```text
note: event Bump is sent, and no rule or frame function reads it. Read it with Events<Bump>, or take it out.
```

A layer name is only text, so a misspelt one would let a thing fall through the floor in silence. The check
also reads the names in your source and says which layer only one side uses:

```text
note: layer "coin" is asked for at rules/src/play.rs:31, and nothing in the game is put on it, so nothing is found there. "coins" is nearly the same name.
```

It reads a name written in `Layer::new` or kept in a constant. It says nothing of a layer it cannot follow, such
as one handed to a function or named by a record, nor of one you keep for later in a constant. A name worked out
while the game runs, as in `Layer::new(kind)`, may be any, so once a collider is put on such a layer the check
no longer says that nothing is on one, and once a query asks for one, no longer that nothing asks. Give each
layer a constant, and the compiler finds a misspelt name.

What can never do anything is refused instead, such as a rule for a phase of another scene
([T0219](errors.md)) or a background colour in a 3D scene ([T0221](errors.md)). What only shows once the
game runs is said once in its log and in a test screen's `diagnostics`: an entity or a 3D level that no picture shows, a
body in a scene that never steps, a dressing on an entity without the look it dresses, a clip on a model that
doesn't have it, a command that no rule reads, or a `ui.prompt` for an action map that nothing reads.

Some things are left unsaid, because a finished game does them on purpose: a prefab that nothing spawns, one
action of a map whose others are read, and an input context with no controls in it.

## Draw random numbers

`Random` gives the same draws for the same game seed, rule and tick, on every device. A rule that
takes it must be a named function, not a closure.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Rock {
    speed: Num,
}

fn tumble(mut rocks: Query<'_, (Entity, &mut Rock)>, random: Random) {
    for (entity, rock) in &mut rocks {
        let mut draws = random.for_entity(entity);
        if draws.chance(0.1) {
            rock.speed = draws.between(4, 9);
        }
    }
}

fn roll(mut random: Random, mut sides: ResMut<'_, Sides>) {
    sides.last = 1 + random.below(6);
    sides.colour = random.pick(&[1, 2, 3]).copied().unwrap_or(0);
}

#[derive(Resource, Default)]
struct Sides {
    last: u32,
    colour: u32,
}
```

`between`, `below`, `chance` and `pick` draw numbers, whole numbers, yes or no, and an item.
`for_entity` gives each entity its own stream, so the draws do not depend on the order of the loop.

## Read entities with queries

A `Query` names the components a rule reads or changes and which entities count. The first type is
what each match gives: `&T` to read, `&mut T` to change, `Option<&T>` for a component some matches
lack, `Entity` for the entity itself, or a tuple of these. The second type, if any, is a `Filter`:
`With<T>` or `Without<T>` for entities that have or lack a component, `Disabled` or `WithDisabled` for
disabled entities, or a tuple of filters that must all hold.

```rust
use thrum::Filter;
use thrum::prelude::*;

#[derive(Component)]
struct Health(u32);

#[derive(Component)]
struct Hero;

#[derive(Component)]
struct Shield;

fn heal_unshielded(mut wounded: Query<'_, &mut Health, Without<Shield>>) {
    for health in wounded.iter_mut() {
        health.0 += 1;
    }
}

fn count_heroes(heroes: Query<'_, Entity, With<Hero>>, mut total: ResMut<'_, Total>) {
    total.0 = heroes.count();
}

fn hurt_hero(mut hero: Single<'_, &mut Health, With<Hero>>) {
    hero.0 = hero.0.saturating_sub(1);
}

fn count_matches<F: Filter>(query: &Query<'_, Entity, F>) -> u32 {
    query.count()
}

fn count_wounded(wounded: Query<'_, Entity, (With<Health>, Without<Shield>)>, mut total: ResMut<'_, Total>) {
    total.0 = count_matches(&wounded);
}

fn swap(mut health: Query<'_, &mut Health>, pair: Res<'_, Pair>) {
    if let Some((a, b)) = health.pair_mut(pair.0, pair.1) {
        std::mem::swap(&mut a.0, &mut b.0);
    }
}

#[derive(Resource, Default)]
struct Total(u32);

#[derive(Resource)]
struct Pair(Entity, Entity);
```

Notice:

- `for x in &query` walks the matches with `Iter`, and `for x in &mut query` with `IterMut`. `iter` and
  `iter_mut` give the same. Matches come in spawn order.
- `get(entity)` and `get_mut(entity)` reach one entity, and `pair_mut` two different ones at once.
  `count` and `is_empty` count matches.
- A helper that takes a query with any filter names it with a `Filter` bound, as `count_matches` does.
  `Filter` is not in the prelude, so import it with `use thrum::Filter;`. Only the SDK defines filters.
- `Single` is a query that must match exactly one entity. The SDK checks before the rule runs and
  refuses the tick otherwise. Take `Option<Single<...>>` when there may be none.
- A query takes one filter: `With<T>`, `Without<T>`, `Disabled` or `WithDisabled`.
- `QueryData` is the trait for what a query can give. You need it only to write a function that is
  generic over queries, such as `fn count<D: QueryData>(query: Query<'_, D>) -> u32`.

## Put things to sleep with disabled entities

A disabled entity keeps its components but drops out of ordinary queries, along with its children.
Use it for things that wait off stage, such as a pool of bullets or a door that is not yet open.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Door;

fn close_doors(doors: Query<'_, Entity, With<Door>>, mut entities: Entities<'_>) {
    for door in &doors {
        entities.disable(door);
    }
}

fn open_doors(sleeping: Query<'_, Entity, Disabled>, mut entities: Entities<'_>) {
    for door in &sleeping {
        entities.enable(door);
    }
}

fn count_all(all: Query<'_, Entity, WithDisabled>, mut total: ResMut<'_, Total>) {
    total.0 = all.count();
}

#[derive(Resource, Default)]
struct Total(u32);
```

`Disabled` finds only disabled entities and `WithDisabled` finds both. The change lands when the
rule finishes. A prefab spawn can start disabled with `.disabled()` ([Make things from prefabs](prefabs.md)).

## Read records from content files

Content is typed data the rules read and never change, such as levels, waves and enemy numbers. Each
record is a RON file named by a stable ID. Derive `Content` on the record's type, which implements
`ContentType`, register its folder, and read it in a rule with `Content`.

```rust
use thrum::prelude::*;

#[derive(Content)]
#[content(validate = check_enemy)]
struct Enemy {
    name: String,
    speed: Num,
    health: u32,
}

fn check_enemy(enemy: &Enemy) -> Result {
    if enemy.health == 0 {
        return Err(Error::invalid("health", "an enemy needs some health"));
    }
    Ok(())
}

ids! {
    const BAT: Id<Enemy> = "bat";
}

#[derive(Resource, Default)]
struct Fastest(Num);

fn game() -> Game {
    Game::new("Caves")
        .content::<Enemy>("enemies")
        .scene(|scene: &mut Scene| scene.rules(fastest))
}

fn fastest(enemies: Content<'_, Enemy>, mut fastest: ResMut<'_, Fastest>) {
    fastest.0 = enemies.get(BAT).speed;
    for (_id, enemy) in enemies.iter() {
        fastest.0 = fastest.0.max(enemy.speed);
    }
}
```

The record for `BAT` lives in `assets/content/enemies/bat.ron`:

```ron
Enemy(name: "Bat", speed: 6.5, health: 3)
```

Notice:

- An `Id<Enemy>` names a record and is checked at startup. `ids!` declares IDs used in Rust, and the
  check covers them even in branches that have not run. A field of type `Id<T>` in another record is
  checked the same way.
- `get` reads a record by ID, `find` turns a name read at run time into an ID, and `iter` visits the
  records in name order.
- `#[content(validate = ...)]` runs a check on each record at startup. The function can also take
  other tables, as in `fn check(wave: &Wave, enemies: Content<'_, Enemy>) -> Result`.
- A test adds records in memory with `TestSetup::with_content` and names them with `test_id`
  ([Test a game with no window](testing.md)).

Write numbers as RON decimals into `Num` fields. Write a `Mark`, `Layer` or `Part` as its quoted name,
such as `"start"`. Write `Text<N>` as a quoted string; it keeps up to `N` bytes. Write a `TickNumber`
as a whole tick count, such as `120`. Write a `PhaseClock` as `(elapsed: 2.5, remaining: Some(4.25))`
in seconds, with `None` for no end. Write an idle `Timer` as `Idle` and a ready `Cooldown` as `Ready`.

## Say something from a rule

`log!` says a line of your own, from a rule or a frame function. It takes what `println!` takes, and may
begin with the entity it is about:

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Barrel {
    held: u32,
}

fn leak(mut barrels: Query<'_, (Entity, &mut Barrel)>) {
    for (entity, barrel) in &mut barrels {
        barrel.held = barrel.held.saturating_sub(1);
        log!(entity, "holds {}", barrel.held);
    }
    log!("{} barrels", barrels.count());
}
```

The terminal of `thrum run` shows the line of your source, the tick, the rule and the entity:

```text
src/rules.rs:11:9: tick 412, leak, entity c: holds 7 (the newest of 60)
```

A rule runs sixty times a second, so the terminal shows each line of your source at most once a second,
with its newest words and how many there were. Everything it said is in the
[tools' **Log** tab](tools.md#read-what-the-game-says) and in an agent's [`log`](agent.md#read-what-the-game-says), by
rule, entity and tick, and `thrum trace --live --tick 412` lists what that one tick said. In a test it goes where
a test's output goes, which `cargo test -- --nocapture` shows.

It is no part of the world. A replay says nothing twice, and a finished game has none of it: `log!` does
nothing there, and what it would say is never worked out.

`println!` and `dbg!` work too, in a program on your Mac. `thrum run` shows them as they come and the tools
keep them, without a tick or a rule. A page in Chrome shows nowhere what they print, so `thrum run --web`
names the lines that do it, and only `log!` is heard there.

## When a rule fails

A rule that panics or returns an error ends its tick, and the world stays as the tick before left it. The
message names the rule and its tick, your file and line, the entity that a loop over a query was at, what
happened, and what to do:

```text
T0307: rule marsh::rules::fall_in at tick 31, src/rules.rs:277:33, with entity 6 in hand: panicked: index
out of bounds: the len is 3 but the index is 3. Take it with `.get(..)`, which gives an Option, or correct
what the index is made from.
```

`Error::invalid("hero", "sank")` is a refusal of your own, with the same places in it. `assert!` says that
something in the rule has to hold.

Under `thrum run`, `thrum mcp` and `thrum tools` the game then waits at the last tick that worked. It keeps
drawing, and saving a correction takes the game on from there. A frame function that fails is left out of
the picture until then. [When a game stops](errors.md#when-a-rule-fails-hangs-or-crashes) tells the same of a
rule that never comes back.

## When something goes wrong

| Code | Example | Fix |
| --- | --- | --- |
| `T0204` | A closure takes `Random`. | Make the rule a named function. |
| `T0205` | `scene.phases(..)` is called twice. | Name the first phase once. |
| `T0208` | A registered rule is defined outside the declared rules module. | Move it into `src/rules.rs`. |
| `T0304` | A `Single` matched no entity or two. The message names those it matched. | Make exactly one match, or use `Query` or `Option<Single<...>>`. |
| `T0305` | A rule asks for a scene the game never registered. | Add it with `Game::scene`. |
| `T0600` | A content folder is missing or two files have the same record name. | Correct the path or rename the duplicate. |
| `T0601` | A numeric field has text in RON or is declared as `f32` in Rust. | Use a RON decimal and a `Num` field. |
| `T0602` | An ID says `"bta"` but the file is `bat.ron`. | Use the existing name or add the file. |
| `T0605` | A content validator refuses a record. | Correct the record so the validator accepts it. |

[Read the player's controls](input.md)
