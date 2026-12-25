# Test a game with no window

A game's rules run the same way in a Cargo test as on the Mac, in Chrome and on the iPhone. A test
starts the game with no window, steps it tick by tick, presses its controls and reads its world.
Nothing waits on a clock, so a minute of play takes a fraction of a second.

## Run the template's test

A game made with `thrum new starboard --template 2d` has one test, in `tests/game.rs`. It asserts
`starboard::game().test().is_ok()`. Here is the same test with the game written beside it:

```rust
use thrum::prelude::*;

pub fn game() -> Game {
    Game::new("Starboard").scene(|_: &mut Scene| {})
}

#[test]
fn game_starts() {
    assert!(game().test().is_ok());
}
```

`game()` is the function in `src/lib.rs` that describes the game. `Game::test` starts that game with
no window and returns a `TestGame`, or the `Error` that refused it: a scene that is not registered, a
prefab with a missing part, a setting with a bad default. Run every test of the game from its folder:

```sh
cargo test
```

A file in `tests/` sees only what the game crate makes `pub`. Mark the components, resources, scenes
and action maps a test reads `pub`, or put the test beside the code in a `#[cfg(test)]` module.

## Step a game in a test

A test moves the game on with `step`, which commits one tick. `step_ticks` commits several and
`step_for` commits as many as fit in a stretch of game time. `step_until` steps until a check passes,
and fails with a refusal if the time runs out first.

```rust
use thrum::prelude::*;

#[derive(Resource, Default)]
pub struct Clock {
    pub ticks: u32,
}

fn count(mut clock: ResMut<'_, Clock>) {
    clock.ticks += 1;
}

fn game() -> Game {
    Game::new("Clock").tick_rate(30).resource(Clock::default()).scene(|scene: &mut Scene| {
        scene.rules(count);
    })
}

#[test]
fn a_second_is_thirty_ticks() -> Result {
    let mut game = game().test()?;
    game.step()?;
    game.step_ticks(9)?;
    game.step_for(seconds(2))?;
    assert_eq!(game.resource::<Clock>()?.ticks, 70);
    game.step_until(seconds(5), |game| Ok(game.resource::<Clock>()?.ticks >= 100))?;
    Ok(())
}
```

Notice that the test returns `Result`, the SDK's `Result<(), Error>`, so `?` ends it with the
refusal's message. A rule runs once for each tick, so the count follows the tick rate the game set.

`TestGame` isn't in the prelude. A helper that several tests share names it with `use thrum::TestGame`:

```rust
use thrum::prelude::*;
use thrum::TestGame;

#[derive(Resource, Default)]
pub struct Clock {
    pub ticks: u32,
}

fn count(mut clock: ResMut<'_, Clock>) {
    clock.ticks += 1;
}

fn game() -> Game {
    Game::new("Clock").resource(Clock::default()).scene(|scene: &mut Scene| {
        scene.rules(count);
    })
}

fn play_a_second(game: &mut TestGame) -> Result<u32> {
    game.step_for(seconds(1))?;
    Ok(game.resource::<Clock>()?.ticks)
}

#[test]
fn each_second_counts_sixty() -> Result {
    let mut game = game().test()?;
    assert_eq!(play_a_second(&mut game)?, 60);
    assert_eq!(play_a_second(&mut game)?, 120);
    Ok(())
}
```

## Press the player's controls

A test plays the first player's controls on the next tick. `press` taps a button for one tick,
`hold` keeps it down until `release`, and `steer` sets an axis, a stick or a look: a number for an
axis, `Stick::RIGHT` or any `Vec2` for a stick, an `Angle` for a `Heading`, and a `(yaw, pitch)` pair of
angles or an `Aim` for an `Aim`. Each field of
an action map has a constant named after it in capitals: the field `steer` of `Pilot` is
`Pilot::STEER`.

```rust
use thrum::prelude::*;

#[derive(Actions)]
pub struct Pilot {
    #[bind(Keys::A_D)]
    steer: Axis,
    #[bind(Key::Space)]
    fire: Button,
}

#[derive(Event)]
pub struct Fired;

fn ship() -> impl Spawn {
    (Transform2d::at(0, 0),)
}

fn fly(at: &mut Transform2d, pilot: &Pilot, tick: Tick, mut fired: Emit<'_, Fired>) {
    at.position.x += pilot.steer * Num::from(9) * tick.dt();
    if pilot.fire.pressed {
        fired.send(Fired);
    }
}

fn game() -> Game {
    Game::new("Starboard").scene(|scene: &mut Scene| {
        scene.players().spawn(ship).control(fly);
    })
}

#[test]
fn the_ship_steers_and_fires() -> Result {
    let mut game = game().test()?;
    game.steer(Pilot::STEER, 1);
    game.step_for(seconds(1))?;
    let ship = game.character(Player::FIRST)?;
    assert!(game.get::<Transform2d>(ship)?.position.x > Num::ZERO);

    game.press(Pilot::FIRE);
    game.step()?;
    assert_eq!(game.events::<Fired>().len(), 1);
    Ok(())
}
```

Notice that the test never names a key. It plays the action, so a change of binding doesn't break it.
`character` finds the entity the scene spawned for a player.

The test's controls work whether or not it has used the screen ([Check what the screen
shows](#check-what-the-screen-shows)). They are one more device bound to every action, beside the keys
and pad the screen offers, and they combine as a keyboard and a pad bound to one action do: a button is
held while either holds it and each press counts, and an axis or a stick adds the two, held to its
range. A heading or an aim the test steers stands in for the screen's. To test the mouse or a stick, with
the player's sensitivity and inversion, move the device instead: see
[Look up, down and around](input.md#look-up-down-and-around).

To play a second player, admit one with `join` and take their controls with `player`, which returns a
`TestPlayer` with the same `press`, `hold`, `release` and `steer`:

```rust
use thrum::prelude::*;

#[derive(Actions)]
pub struct Pilot {
    #[bind(Key::Space)]
    fire: Button,
}

#[test]
fn a_second_player_fires() -> Result {
    let mut game = Game::new("Duel").scene(|_: &mut Scene| {}).test()?;
    let second = game.join()?;
    game.step()?;
    game.player(second).press(Pilot::FIRE);
    game.step()?;
    assert_eq!(game.players().status(second), PlayerStatus::Here);
    Ok(())
}
```

`stall_input` loses a number of a player's frames, as a slow connection would, so a test can check
that a held button survives a gap.

## Read the world

A `TestGame` reads the committed world after each step. Each read returns a copy, so holding one never
blocks the game.

| Read | What it returns |
| --- | --- |
| `resource::<T>()` | A copy of a resource. |
| `get::<T>(entity)` | A copy of one entity's component. |
| `find::<F>()`, `count::<F>()`, `single::<F>()` | The entities a filter such as `With<Enemy>` matches as a `Vec<Entity>`, how many as a `u32`, or the only one. |
| `alive(entity)` | Whether an entity still exists. |
| `events::<E>()` | The events sent since the last read. |
| `in_scene::<S>()`, `scene::<S>()`, `phase::<P>()` | The running scene and phase. |
| `players()`, `character(player)` | The seated players and each player's character. |
| `digest()` | One number for the whole world, equal when two worlds are equal. |

```rust
use thrum::prelude::*;

#[derive(Component)]
pub struct Enemy {
    pub health: u32,
}

#[derive(Resource, Default)]
pub struct Score(pub u32);

fn defeat(enemies: Query<'_, (Entity, &Enemy)>, mut entities: Entities<'_>, mut score: ResMut<'_, Score>) {
    for (entity, enemy) in &enemies {
        if enemy.health == 0 {
            entities.despawn(entity);
            score.0 += 1;
        }
    }
}

#[test]
fn a_spent_enemy_scores() -> Result {
    let mut game = Game::new("Arena")
        .resource(Score::default())
        .component::<Enemy>()
        .scene(|scene: &mut Scene| scene.rules(defeat))
        .test()?;
    let bat = game.spawn((Enemy { health: 2 },))?;
    let rat = game.spawn((Enemy { health: 0 },))?;
    assert_eq!(game.count::<With<Enemy>>(), 2);

    game.step()?;
    assert!(game.alive(bat));
    assert!(!game.alive(rat));
    assert_eq!(game.single::<With<Enemy>>()?, bat);
    assert_eq!(game.resource::<Score>()?.0, 1);
    Ok(())
}
```

Notice that `spawn` put the enemies straight into the world. `set`, `set_resource` and `despawn` change
the world the same way between steps, and `go_to` and `go_to_phase` enter a scene or a phase at once.
`run` calls one rule or closure now, which reads anything a rule can. It takes the game as `&mut`, so
it cannot be called inside `step_until`'s check, which sees the game only through `&TestGame`; read the
world there with the reads in the table, or call `step` in a loop and `run` between steps:

```rust
use thrum::prelude::*;

#[derive(Resource, Default)]
pub struct Score(pub u32);

#[test]
fn a_rule_runs_on_demand() -> Result {
    let mut game = Game::new("Arena").resource(Score(4)).scene(|_: &mut Scene| {}).test()?;
    let doubled = game.run(|score: Res<'_, Score>| score.0 * 2)?;
    assert_eq!(doubled, 8);
    Ok(())
}
```

## Start from authored content

A game that reads content records has none in a test unless the test brings them. `test_setup`
returns a `TestSetup`, which takes records in memory with `with_content`, then `start` gives the
`TestGame`. `test_id` names a record the test supplied.

```rust
use thrum::prelude::*;

#[derive(Content)]
pub struct Enemy {
    pub speed: Num,
}

#[test]
fn a_bat_is_fast() -> Result {
    let game = Game::new("Arena")
        .scene(|_: &mut Scene| {})
        .test_setup()
        .with_content("bat", Enemy { speed: num(4.0) })
        .seed(7)
        .start()?;
    assert_eq!(game.content(test_id::<Enemy>("bat"))?.speed, 4);
    Ok(())
}
```

`seed` fixes the starting draw of `Random`, so a test of chance gives the same answer every run. Start
in another scene with `test_in`, as in `game().test_in(Results { points: 3 })`.

## Check what the screen shows

`screen` returns the first player's `TestScreen`. `advance` runs the frame functions for a picture, a
stretch of screen time later. The screen then answers what the picture showed, and works its
interface the way a player would.

```rust
use thrum::prelude::*;

#[derive(Resource)]
pub struct Run {
    pub wave: u32,
}

fn status(mut ui: Ui<'_>, run: Res<'_, Run>) {
    ui.top_left(|ui| {
        ui.text(format!("Wave {}", run.wave));
    });
}

fn menu(mut ui: Ui<'_>, mut open: Screen<'_, bool>) {
    if *open {
        ui.modal("Paused", |ui| {
            if ui.button("Resume").clicked() {
                *open = false;
            }
        });
    } else {
        *open = true;
    }
}

#[test]
fn the_menu_resumes() -> Result {
    let mut game = Game::new("Arena")
        .resource(Run { wave: 2 })
        .scene(|scene: &mut Scene| {
            scene.each_frame(status);
            scene.each_frame(menu);
        })
        .test()?;
    game.step()?;
    let mut screen = game.screen();
    screen.advance(seconds(0.02))?;
    screen.advance(seconds(0.02))?;
    assert!(screen.has_text("Wave 2"));
    assert!(screen.has_text("Paused"));
    screen.click("Resume")?;
    Ok(())
}
```

Notice that `click` names the button by its label and refuses one that is missing, disabled or behind
a modal, just as a player couldn't press it. `set("Music volume", "40%")` gives a slider, a toggle or a choice a value by
the words a player reads, and `shown("Music volume")` reads them back, so a test can open
[the options menu](menus.md#give-the-game-its-options-menu) with `key(Key::Escape, true)` and change what a
player would. `choose` picks a card by its key. `key` offers a raw key
press, `pad` a pad button and `touch_down` a touch. `sounds`, `sounding` and `music` report what the
picture played ([Give a game sound](sound.md)), `bursts` the effects it drew
([Add effects](effects.md)), `sprite_look` an entity's sprite as a `SpriteLook` with the turn,
scale, mirrors, tint, alpha and layer the picture gave it, `sprite_pose` an entity's drawn world
place and turn as a `Pose2d`, and `drawn_sprites` each sprite drawn with
no entity as a `DrawnSprite`. `texts` lists each text, title and button label in the picture as a
`ShownText`, in the order they are painted, with the colour, opacity, alignment, size, digits and
panel its style gave it, whether it adds to the picture at all and how many of its characters the font
lacks ([Style a line and fade it in](interface.md#style-a-line-and-fade-it-in)).

## Record a test's run

A test can keep what it played as a recording, to replay later or to look into one of its ticks
with a trace. A recording holds where the run starts and every input the rules admitted, with
the digest of the world after each tick. Recording needs the game's own `game()`, which declares its
rules module, and a passing `thrum check`, as [Save progress and replays](saves.md) explains.

Where the recording starts depends on what the test did first:

- `start_recording` before the test changes anything starts it from the game's seed and first
  scene, at tick 0.
- A change the test makes between ticks is not an input, so it starts the recording again from an
  image of the world as the change left it. That is `go_to`, `go_to_phase`, `spawn`, `despawn`,
  `set`, `set_resource`, or a `run` that changed the world. The ticks before the change are dropped,
  and the recording's first tick is the tick of the change. `restore` is kept: it steps ticks with
  the save as their input.
- `first_tick` says where a recording starts. So a test may `go_to` a late scene and record from
  there.

```rust
use thrum::prelude::*;
use thrum::Recording;

#[derive(Scene, Default)]
pub struct Shore;

#[derive(Scene, Default)]
pub struct Summit;

fn game() -> Game {
    Game::new("Climb")
        .scene(|_: &mut Scene<Shore>| {})
        .scene(|_: &mut Scene<Summit>| {})
}

#[test]
fn the_summit_run_is_kept() -> Result {
    let mut played = game().test()?;
    played.start_recording()?;
    played.step_ticks(30)?;
    played.go_to(Summit)?;
    played.step_ticks(60)?;
    let run: Recording = played.finish_recording().expect("recording");
    assert_eq!(run.first_tick(), 30);
    run.write("summit.thrum-rec")?;
    Ok(())
}
```

Notice that the recording starts at tick 30, where `go_to` left the world, so its replay starts at
the summit.

`thrum trace summit.thrum-rec --tick 75` replays the recording to the tick before 75, then commits
tick 75 and explains it. A replay of thousands of ticks takes as long as it takes: the tool gives
up only if the replay commits no tick for 15 seconds, and then names the tick it reached. A tick
before the recording's first is refused with the first tick. Two traces of one game started
together both run: the second waits for the first's cooked content and says so on one line.

A recording replays to its digests only under the rules that made it. After a rules edit,
a trace of it is refused, naming both rule sets. Record the run again, or replay its inputs under
the new rules with `play_recording` in a test, which shows what the new rules do with them.

## Play it a thousand times

A test says whether a rule does what you meant. It cannot say whether a higher jump makes the game
easier, or how often anyone reaches the end. `thrum playtest` plays the game over and over with no
window, each time from another seed, and says what happened.

What it plays is a **scenario**: a function in your game that takes a `Playtest` and says who plays,
when the play is over and which numbers are worth reading. Register it with `.playtest(..)`. It is
known by its function's name. This is a whole game, the scenario first and then its rules:

```rust
// src/lib.rs
use thrum::{Playtest, TestGame, prelude::*};

mod rules;

use rules::{Helm, Pilot, Rock, Trip};

/// Someone who sees a rock when it is close, and steps out of its way.
fn dodge(test: &mut Playtest) {
    test.lasts(seconds(30));
    test.bot(|game, random| {
        let ship = place(game, game.character(Player::FIRST)?)?;
        let sees = random.between(num(2.0), num(4.0));
        let mut steer = -(ship.x / 3).clamp(num(-1.0), num(1.0));
        for rock in game.find::<With<Rock>>() {
            let away = ship - place(game, rock)?;
            if away.length() < sees {
                steer = if away.x < 0 { num(-1.0) } else { num(1.0) };
            }
        }
        game.steer(Pilot::STEER, steer);
        Ok(())
    });
    test.number("hits", |game| Ok(game.resource::<Trip>()?.hits)).less_is_better();
}

fn place(game: &TestGame, entity: Entity) -> Result<Vec2> {
    Ok(game.get::<Transform2d>(entity)?.position)
}

pub fn game() -> Game {
    Game::new("Rocks")
        .add(rules_module!(crate::rules))
        .settings::<Helm>()
        .resource(Trip::default())
        .scene(rules::river)
        .playtest(dodge)
}

#[test]
fn rocks_fall_on_a_ship_that_stays() -> Result {
    let mut game = game().test_setup().seed(1).start()?;
    game.step_for(seconds(30))?;
    assert!(game.resource::<Trip>()?.hits > 0);
    Ok(())
}
```

```rust
// src/rules.rs
use thrum::prelude::*;

#[derive(Actions)]
pub struct Pilot {
    #[bind(Keys::A_D)]
    pub steer: Axis,
}

#[derive(Settings)]
pub struct Helm {
    #[slider(2.0..=12.0, default = 6.0)]
    pub speed: Num,
}

#[derive(Component)]
pub struct Rock;

#[derive(Resource, Default)]
pub struct Trip {
    pub hits: u32,
}

pub fn river(scene: &mut Scene) {
    scene.players().spawn(ship).control(fly);
    scene.rules((drop_rocks, fall));
}

fn ship() -> impl Spawn {
    (Transform2d::at(0, 0),)
}

fn fly(at: &mut Transform2d, pilot: &Pilot, helm: Res<'_, Helm>, tick: Tick) {
    at.position.x += pilot.steer * helm.speed * tick.dt();
}

fn drop_rocks(mut random: Random, tick: Tick, mut entities: Entities<'_>) {
    if tick.every(seconds(0.5)) {
        entities.spawn((Transform2d::at(random.between(num(-3.0), num(3.0)), 8), Rock));
    }
}

fn fall(
    mut rocks: Query<'_, (Entity, &mut Transform2d), With<Rock>>,
    ships: Query<'_, &Transform2d, Without<Rock>>,
    mut trip: ResMut<'_, Trip>,
    mut entities: Entities<'_>,
    tick: Tick,
) {
    for (rock, at) in &mut rocks {
        at.position.y -= Num::from(5) * tick.dt();
        let hit = ships.iter().any(|ship| ship.position.distance(at.position) < 1);
        trip.hits += u32::from(hit);
        if hit || at.position.y < -2 {
            entities.despawn(rock);
        }
    }
}
```

Run `thrum playtest --compare helm.speed=3,6` in it, and a slow ship turns out to be hit six times as
often.

Notice that the bot is a player and no more. It is called before every tick, reads the game as a test
does, and works the controls with `press`, `hold`, `release` and `steer`. A bot that changes the world
itself is refused, because nobody could play that turn again. It draws its hesitations from the
`Random` it is given, which follows the play's seed and leaves the world's own chances alone.

A play is over when its `goal` is reached, when something you name with `ends_when` holds, when the time
in `lasts` is up, or when a rule refuses or panics. Read what matters with these:

| Reading | What it says of a play |
| --- | --- |
| `goal(name, check)` | Whether it got there. The report shows the share of plays that did. |
| `number(name, read)` | A number when the play is over. |
| `count::<E>(name)` | How many events of one type the rules sent. |
| `times(name, check)` | How many times something became true. |

The tick that ends the play counts in all of them. Every play has `seconds` as well. The last three
return a `PlaytestNumber`: call `more_is_better` or `less_is_better` on those that should choose
between two variants.

`scene` starts a play in another scene, and `seed` tells a scenario which seed it is playing.
`recording` plays the input of a run in place of a bot. Give it one you kept with
`thrum run --record best.thrum-rec`: a playtest's own recording under changed settings starts from an
image of the world, not from a scene, and is refused.

### Compare two values

The [platformer template](new.md) has a scenario in `src/playtests.rs`: someone runs for the end and
leaps the spikes, now a little early and now a little late. Its jump speed is a
[setting](tools.md), so nothing has to be edited to ask whether 14 would do:

```sh
thrum playtest --compare feel.jump_speed=14,16
```

```text
rooftops  1000 seeds x 2 variants, 293049 ticks in 1.3 s, rules 4020518c0681

                           cleared      reached         coins   jumps       seconds
feel.jump_speed=14   38.1% (35-41)   21.9 ±7.23   1.38 ±0.486    1 ±0   2.27 ±0.803
feel.jump_speed=16   59.5% (56-63)   25.1 ±7.28   1.59 ±0.491    1 ±0   2.62 ±0.809

feel.jump_speed=16 is better than feel.jump_speed=14: cleared +21.4 points (95%: +18.9 to +23.9), over 1000 seeds
```

Each seed is played once under each value, with the same chances, and the two are compared seed by seed.
So the change is known far more closely than either share is. The interval holds the true change 95
times in 100. When it includes no change at all, the report names no winner. Play more seeds then, with
`--seeds 5000`, or take it that the setting does not matter.

Give more than two values and only the best two are judged against each other. The best of many has
often been lucky as well, and the interval does not allow for that. So play a narrow winner again
against the runner-up, on seeds it has not seen.

`--set key=value` holds a setting for every play. `--compare` with one value compares it with the
game's own, and given twice it plays every combination. `--seeds 1000..1999` plays those seeds, and
`--jobs 4` leaves the other cores free. An agent asks the same of MCP `playtest`, with
`{"compare":{"feel.jump_speed":[14,16]}}`, or with more said:

```json
{"scenario":"rooftops","first_seed":1000,"seeds":1000,"settings":{"feel.gravity":40},"compare":{"feel.jump_speed":[14,16]},"jobs":4,"stuck_after":30}
```

### Open the play that went wrong

Under the table come the seeds worth opening: where the two variants part, a goal that was missed, the
worst of each number and every way a play broke. Each is kept as an ordinary recording, which ends at the
tick and the digest the play did:

```sh
thrum trace "target/playtest/rooftops/feel.jump_speed-14-seed-1.thrum-rec" --tick 106
```

To see it, and the same seed under the other value beside it, keep both as [takes](compare.md#record-a-turn-as-motion):

```sh
thrum playtest --compare feel.jump_speed=14,16 --watch 1
```

This pictures four seconds of the seed under each variant, around the end of the shorter play. `--from`
names another tick to start at. An agent calls `playtest` with `{"watch":1,"watch_from":60}`. The tools
page's **Review** tab plays the two side by side.

The next playtest of a scenario clears away the recordings of the last one. Copy a file you want to keep.

A rule that panics ends its own play and no other. `log!` is quiet in a playtest, because a thousand plays
would say it a thousand times: the trace above lists what its tick said. The report gives its words, its line, the tick and
every seed it happened on. A tick that takes ten seconds is taken to hang, and its play is stopped and
named; `--stuck-after` changes the ten, down to one. Plays that broke are counted apart and never as a
missed goal, so a bug doesn't look like a hard game.

They don't make a variant look good either. A play often breaks when it is going badly, so the ones
left over flatter it. The report says how many plays of each variant broke, and what the change would
be had those seeds gone against the variant ahead. It names a winner only if that one still wins.

A shipped game contains none of this. `.playtest(..)` does nothing in an exported build.

## Find out what nobody asked

A test and a scenario answer the question you thought of. Nobody thinks to ask whether a player can run off the
left end of the first level. `thrum playtest --explore` needs no question and no scenario. It is a player that knows only
what your game declares: it tries the [actions](input.md), keeps every place that is somewhere new, and goes back to
one to try something else. A world can be put back exactly as it was in microseconds, so it plays hours in seconds.

```sh
thrum playtest --explore
```

This is some of what it says of a new [platformer](new.md) in which somebody took three bricks out of the ground:

```text
Platformer  1,949,593 ticks in 17.0 s, 9,560 attempts, seed 0, version b5778e2fb7e8
It worked Controls.run, Controls.jump, Controls.relight, Controls.restart and watched the player's character
...
  2  falls out of the world: the player falls and nothing stops it
     at (21.4, 0.1), tick 229, 1,106 times, a careful player gets here
     thrum trace "target/explore/finding-2.thrum-rec" --tick 229
...
How far it got, in the game's own words
  phase: Cleared at tick 252 (attempt 1,487)
     thrum trace "target/explore/milestone-1.thrum-rec" --tick 252
  Run.coins: 1 at tick 52, 11 more, 128 or more at tick 1604 (attempt 1,407)
     thrum trace "target/explore/milestone-2.thrum-rec" --tick 1604
...
Where the player gets to
  The level 32 by 9: 37 of the 37 places it would stand in, each 0.8 wide
     Map: target/explore/map-1.png
```

An end of the game that nothing leads on from is told apart, under *Where the game stops*, because most games mean to
have one.

Run the line under a finding to open the play that shows it, at the tick. The map is a picture of the level: blue is
where the player was at once and yellow what took longest, orange is where its body would stand and never did, white is a thing
it never touched, the red numbers are the findings, and a pink ring is where the game puts the player back, or, larger,
what an edit put out of reach. The colours are named under the picture.

An agent asks MCP `playtest` with `{"explore": true}` and gets the same as JSON, with the maps as files. The full report is in
`target/explore/report.json`. That folder holds the last search alone. The next one clears it, and is refused while
another is still running in the same game.

### What it looks for

| Finding | When it is told |
| --- | --- |
| panicked, refused, stuck, stopped | A rule broke, or a frame function as it drew the screen, with its words and its line. The recording ends at the last tick that was whole, and whose picture was. A tick that never ends and one that ends the whole program are found as well, and the search goes on without them. |
| does not repeat | The same input came to another world. A rule reads the clock, a file, or something kept outside the world. |
| is nowhere | Something stands at a place that is no number, or a million units away. |
| falls out of the world | The player fell under the level and went on falling. |
| shut in | A part of a level lets the player in, and at least 160 attempts from inside found no way out but being put back to a start. |
| leaves the level | The player is over the edge of the level and stands there. |
| slow | A tick takes longer than a tick lasts, each time it is played again. This depends on your computer. |

Two players take turns. A **careful** one does one thing at a time and holds it. A **reckless** one presses everything at
once. A finding says which of them had it, so what only the reckless one found can wait.

Beside the findings the report says how far the game went in the game's own **words**. Those are its scene, its phase, and
everything countable in its resources and components, such as `Run.coins` or `Climb.lit`. If you keep how far a player is in a
resource, the search sees it, and a new value there is somewhere new to go on from. Then come the places: how many of
those where the player's body would stand it did stand in, which parts it never got to and how far the nearest place was,
and where the game keeps putting it back.

Nothing has to be said, and three things may be:

- `--goal Climb.lit` or `--goal phase=Cleared` names the end of the game. The report then begins with whether anybody got
  there: `goal phase=Cleared: never reached. phase was Playing`. A place from which it is out of reach says so.
- Naming a scenario starts from its `scene` and takes each `goal` it has as an end: `thrum playtest --explore rooftops`. Its
  bot does not play.
- `--ticks 5000000` looks for longer. Without it a search looks for up to 3,000,000 ticks, stops early when nothing new
  comes of trying more, and stops after two minutes in any case and says so. Looking again at what seems wrong is extra: a
  few hundred thousand ticks, which is more than a very short search itself. `--seed 7` is another world and another player.

The same seed gives the same report, however many `--jobs` there are, unless the clock stopped it.

### What broke since you last asked

Every search leaves its ways behind. When you edit a rule or a level and search again, the report compares the two. Here
somebody raised a ledge by one row, and nobody can jump on it now:

```text
Since the version 0470d7dfa0c8
  lost: 8 places near (22.1, 3.7), which the player got to at tick 176
     The way there goes otherwise from tick 176, at (22.8, 1.5)
     thrum trace "target/explore/lost-1.thrum-rec" --tick 176
...
     never: 6 places near (24, 4.7), where coin is. The nearest it stood is (22, 1.7), 0.0 across and 3.0 up from there
```

Whatever the player got to before and not now is tried again, by the old way and from beside it. Its recording plays the old
input in the new version. It is `lost` when the old way goes otherwise now, and the report names the tick. It is `not found
again` when the old way still goes where it went, so that only chance may have kept this search away. Findings that were not
there before are marked `new`. Searching twice without an edit keeps the comparison.

A level may grow: a row or a column more moves nothing out of reach, wherever you add it. Two searches are compared when
they began at the same scenario with the same settings. With another `--seed`, or when a rule that breaks every play sent
one of them to another world, only the findings are compared. The report says so, with the reason.

### What it cannot do

- **It does not know what you meant.** It cannot tell a wall you meant from one you did not, so read the parts it never got to.
- **It does not see or hear.** A missing picture, a dark room and a silent jump are nothing to it. Look at a picture of it, as [an agent does](agent.md).
- **Not found is not proof.** It plays by chance. A place that takes a long run of exact jumps, or a puzzle with one answer among
  thousands, can stay unreached in a game that is right. On a 3D climb of a dozen jumps the end came after two million ticks. More `--ticks` help, and a scenario with a bot settles it.
- **It plays one player.** A match of several, and what an opponent does to a level, it does not try.
- **It reads what rules can read.** What only a frame function knows, such as an open menu, is no word of the game. It does
  press the buttons on the screen, by their labels, and the pointer where a frame function reads `Pointer`. It types no text.
- **Shut in is told of places.** A player who can walk everywhere and has lost the only key is not found, unless you name a
  goal and look at how rarely it is met.
- **Dying is a way out.** A room that only dying leaves is told as a place where the game puts the player back.
- **Many things to count are slow to learn.** A game with a dozen counters has more states than a search has ticks. It then
  tells fewer of them apart, and leaves out those that go to and fro or never end.

## Read a refusal

A rule that fails in a step is that step's error, and says [which rule, where and with what in
hand](rules.md#when-a-rule-fails). One that never comes back is named after a second and a half, and ends the
test's program after a minute, because nothing else in it can.

Every refusal is an `Error`. `Error::Invalid` names a value a rule refused with `Error::invalid`;
`Error::Refused` carries a `Diagnostic`, the SDK's own refusal with a stable code and what to do about
it. `code` returns that code, and printing the error gives the whole message.

```rust
use thrum::prelude::*;
use thrum::Diagnostic;

#[derive(Component)]
pub struct Enemy;

#[test]
fn no_enemy_is_a_refusal() -> Result {
    let game = Game::new("Arena").component::<Enemy>().scene(|_: &mut Scene| {}).test()?;
    let error = game.single::<With<Enemy>>().unwrap_err();
    assert_eq!(error.code(), "T0304");
    let Error::Refused(diagnostic) = error else {
        panic!("expected the SDK's refusal");
    };
    let _: Diagnostic = diagnostic;
    Ok(())
}
```

Notice that the test checks the code, not the words: the code stays the same when the message is
improved. [When something goes wrong](errors.md) lists every code.

[Show a game's interface](interface.md)
