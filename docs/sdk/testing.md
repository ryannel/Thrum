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
a modal, just as a player couldn't press it. `choose` picks a card by its key. `key` offers a raw key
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

## Read a refusal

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
