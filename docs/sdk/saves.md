# Save progress and replays

A game keeps three kinds of thing between runs. A run save holds where a run stood, so the player can
continue it. Player progress, such as a best score, changes during play and is written as it changes.
A recording holds every input of a run, so the run can be played again exactly. All three work the
same on the Mac, in Chrome and in a test.

## Choose what a save keeps

Derive `Save` on a type that holds what the save must bring back. Its fields are portable data: the
SDK's numbers and clocks, your own `Data` types, lists and fixed arrays. The derive implements
`SaveType`, which carries the save's version and its size limit, 64 KiB unless you say
`#[save(max_kib = n)]`.

A save lives in a `Slot`. `Slot::AUTO` is the default run slot; name another with `Slot::new`, using
1 to 64 letters, digits, underscores or hyphens.

```rust
use thrum::prelude::*;

pub const BEST: Slot = Slot::new("best");

#[derive(Save)]
#[save(max_kib = 2)]
pub struct Checkpoint {
    pub wave: u32,
    pub health: u16,
    pub clock: PhaseClock,
}
```

## Save a checkpoint from a rule

Register a capture with `Game::save`. A capture is a function that reads the world, as a rule does,
and returns the save. It can't change anything. A rule asks for a save with `Saving`, and the capture
runs only if that tick commits, so a save never holds half a tick.

```rust
use thrum::prelude::*;

#[derive(Resource, Default)]
pub struct Run {
    pub wave: u32,
}

#[derive(Save)]
pub struct Checkpoint {
    pub wave: u32,
}

#[derive(Event)]
pub struct WaveCleared;

fn capture(run: Res<'_, Run>) -> Checkpoint {
    Checkpoint { wave: run.wave }
}

fn bank(cleared: Events<'_, WaveCleared>, mut saving: Saving<'_>) {
    if cleared.read().next().is_some() {
        saving.request::<Checkpoint>(Slot::AUTO);
    }
}

pub fn game() -> Game {
    Game::new("Waves")
        .resource(Run::default())
        .save(capture)
        .scene(|scene: &mut Scene| scene.rules(bank))
}
```

## Save from the pause menu

A frame function takes `Saves` to save the picture's committed world without stepping it.
`can_save` answers whether this screen may save that type now, and `status` reports the slot's last
write as a `SaveStatus`: `Idle`, `Writing`, `Written` with the tick it holds, or `Failed` with the
reason. Tell the player the game is saved only once it reads `Written`.

```rust
use thrum::prelude::*;

#[derive(Resource, Default)]
pub struct Run {
    pub wave: u32,
    pub fighting: bool,
}

#[derive(Save)]
pub struct Checkpoint {
    pub wave: u32,
}

fn capture(run: Res<'_, Run>) -> Checkpoint {
    Checkpoint { wave: run.wave }
}

fn between_fights(run: Res<'_, Run>) -> bool {
    !run.fighting
}

fn pause_menu(mut ui: Ui<'_>, saves: Saves<'_>) {
    ui.modal("Paused", |ui| {
        if saves.can_save::<Checkpoint>() && ui.button("Save").clicked() {
            saves.save::<Checkpoint>(Slot::AUTO);
        }
        match saves.status(Slot::AUTO) {
            SaveStatus::Writing => {
                ui.text("Saving");
            }
            SaveStatus::Written { .. } => {
                ui.text("Saved");
            }
            SaveStatus::Failed(why) => {
                ui.text(format!("Not saved: {why}"));
            }
            SaveStatus::Idle => {}
        }
    })
    .pausing();
}

pub fn game() -> Game {
    Game::new("Waves")
        .resource(Run::default())
        .save_if(capture, between_fights)
        .scene(|scene: &mut Scene| scene.each_frame(pause_menu))
}
```

Notice `save_if`: its condition holds for both routes, so `can_save` is false mid-fight and a rule's
request is skipped then too.

## Continue from a save

`Saves::peek` reads a slot as a `Loaded` value: `Loading` while Chrome is still reading it, `Missing`
for an empty slot, `Ready` with the save, `Newer` for a slot a later version of the game wrote, and
`Failed` with the reason for a damaged one. Show Continue only when it is `Ready`.

To continue, request the scene with `.restoring::<T>(slot)`. The scene's entry rules read the save
through `Restored`. `Restored::get` is `Some` only in the entry rules of a restoring entry, and `None`
for a fresh start and in every other rule.

```rust
use thrum::prelude::*;

#[derive(Scene, Default)]
pub struct Title;

#[derive(Scene, Default)]
pub struct Play;

#[derive(Resource, Default)]
pub struct Run {
    pub wave: u32,
}

#[derive(Save)]
pub struct Checkpoint {
    pub wave: u32,
}

fn capture(run: Res<'_, Run>) -> Checkpoint {
    Checkpoint { wave: run.wave }
}

fn title(mut ui: Ui<'_>, saves: Saves<'_>, mut request: Request<'_>) {
    ui.modal("Waves", |ui| {
        if ui.button("New game").clicked() {
            request.scene(Play);
        }
        if let Loaded::Ready(save) = saves.peek::<Checkpoint>(Slot::AUTO)
            && ui.button(format!("Continue from wave {}", save.wave)).clicked()
        {
            request.scene(Play).restoring::<Checkpoint>(Slot::AUTO);
        }
    });
}

fn resume(save: Restored<'_, Checkpoint>, mut run: ResMut<'_, Run>) {
    if let Some(save) = save.get() {
        run.wave = save.wave;
    }
}

pub fn game() -> Game {
    Game::new("Waves")
        .resource(Run::default())
        .save(capture)
        .scene(|scene: &mut Scene<Title>| {
            scene.accepts::<Play>();
            scene.each_frame(title);
        })
        .scene(|scene: &mut Scene<Play>| scene.on_enter(resume))
}
```

Notice that the title scene `accepts` the play scene: a screen may only start the scenes its current
scene accepts. If an entry rule refuses the save, the game stays where it was and the slot's status
reads `Failed`.

A save is written while play goes on, on the Mac, on iPhone and in Chrome, so its status reads
`Writing` for a moment. If the same slot is saved again meanwhile, the last save wins. A game that stops
part way through leaves the old save or the new one, never half of either, and quitting waits for the
write.

## Keep the things in a level

A save can keep every spawned copy of some prefabs, such as the coins left in a level. Give the save a
`Kept` field and take `Keep` in the capture: `keep.all(COIN)` gathers each coin with the components
you name. On entry, `Entities::respawn` puts them back, replacing the coins the scene spawned.

```rust
use thrum::prelude::*;

prefabs! {
    pub const COIN: Prefab = "coin";
}

#[derive(Scene, Default)]
pub struct Course;

#[derive(Save)]
pub struct Level {
    pub coins: Kept<Transform2d>,
}

fn capture(keep: Keep<'_>) -> Level {
    Level { coins: keep.all(COIN) }
}

fn place_coins(mut entities: Entities<'_>, save: Restored<'_, Level>) {
    if let Some(save) = save.get() {
        entities.respawn(save);
    } else {
        for x in [2, 5, 8] {
            entities.spawn(COIN.at(x, 0));
        }
    }
}

pub fn game() -> Game {
    Game::new("Coins")
        .prefab(COIN, (Shape2d::circle(0.4),))
        .save(capture)
        .scene(|scene: &mut Scene<Course>| scene.on_enter(place_coins))
}
```

The types in `Kept<..>` must be components the prefab has. Name one, or a tuple such as
`Kept<(Transform2d, Coin)>`, and the compiler refuses a component the prefab lacks.

## Keep a player's progress

Progress is not a run save: it lives in the world as a resource, and the game writes it whenever a
committed tick changes it. `Game::saved::<T>(slot)` makes one shared resource that persists, such as a
table of records. `Game::profile::<T>(slot)` gives each player their own, as a `PerPlayer<T>`
resource that rules index by `Player`. Both types need `Default`, which an empty slot starts from.

```rust
use thrum::prelude::*;

#[derive(Save, Default)]
pub struct Best {
    pub wave: u32,
}

#[derive(Save, Default)]
pub struct Records {
    pub runs: u32,
}

#[derive(Event)]
pub struct Cleared {
    pub player: Player,
    pub wave: u32,
}

fn remember(
    cleared: Events<'_, Cleared>,
    mut best: ResMut<'_, PerPlayer<Best>>,
    mut records: ResMut<'_, Records>,
) {
    for cleared in cleared.read() {
        if let Some(best) = best.get_mut(cleared.player)
            && cleared.wave > best.wave
        {
            best.wave = cleared.wave;
        }
        records.runs += 1;
    }
}

pub fn game() -> Game {
    Game::new("Waves")
        .profile::<Best>(Slot::new("best"))
        .saved::<Records>(Slot::new("records"))
        .scene(|scene: &mut Scene| scene.rules(remember))
}
```

Notice that no rule asks for a write. Solo play reads both slots before the first tick and writes
whatever a committed tick changed.

In a match each player's own machine keeps their profile, and the host's machine keeps the shared
resource. A player who leaves goes back to the solo world as it was before the match, with the progress
the match gave them.

## Change what a save holds

A later build may need a different layout. Keep the old type, give the new one a higher version and
say which type it replaces; the game then converts an old slot with your `From`. A `validate`
function refuses a value that can't be right, such as progress no one could have earned.

```rust
use thrum::prelude::*;

#[derive(Save, Default)]
pub struct BestV1(pub u32);

#[derive(Save, Default)]
#[save(version = 2, from = BestV1, validate = Best::check)]
pub struct Best {
    pub wave: u32,
    pub runs: u32,
}

impl From<BestV1> for Best {
    fn from(old: BestV1) -> Self {
        Self { wave: old.0, runs: 0 }
    }
}

impl Best {
    fn check(&self) -> Result {
        if self.wave <= 500 {
            Ok(())
        } else {
            Err(Error::invalid("best", "a wave beyond the last"))
        }
    }
}
```

Keep save types and their conversions in the rules module, so every later build carries the whole
chain.

A save is known by the names and types of its fields, in order. Raise the version when you add, remove,
rename, reorder or retype one, in the save or in a `Data` type inside it. You can edit a comment, an
attribute or a field's visibility, and rename or move the save type itself, and old slots still open. A
`Data` type inside it can move, but keeps its name.

Slots written by a Thrum older than this rule carry an identity that covered comments and the type's module
too. They still open while the save type reads as it did, where it did, when they were written, and the game writes a progress slot again
the new way when it opens it. So open an old game's saves once with the new Thrum before you edit its save
types.

## A slot the game can't read

A slot can be damaged, written by a newer build, or laid out in a way this build doesn't know. The game
starts without it, as it would from an empty slot, and never writes over it. When it next saves that slot,
the old contents move to a name beside it: `best.save` becomes `best.unreadable.save`, or
`best.unreadable-2.save` if that is taken. The game prints one `T0314` line for the slot with the reason
and the name, and in a test the line is in `diagnostics`. To try the old save again, quit the game and
give the file its first name back.

## Saves of a game that went back

On the tools page you can [send the open game back](tools.md#go-back-and-keep-what-just-happened) to a tick it has played.
Going there, looking about and playing the same ticks again writes nothing: the slots keep what the later ticks saved.
Once you play on another way the game saves from there, as ever. A slot that held something from a later tick then keeps it
beside the new one, so `best.save` becomes `best.later.save`, or `best.later-2.save` if that is taken, and the game prints a line with
the name. To have that progress back, quit the game and give the file its first name.

## Test a save

A test keeps its slots in memory. `test_setup` puts a value in a slot before the game starts:
`with_save` for a run save, `with_saved` and `with_profile` for progress. `slot` reads a slot back,
`save_status` reports its last write, `save` runs a capture without writing, and `restore` enters a
scene with a save the way Continue does.

```rust
use thrum::prelude::*;

#[derive(Scene, Default)]
pub struct Play;

#[derive(Resource, Default)]
pub struct Run {
    pub wave: u32,
}

#[derive(Save)]
pub struct Checkpoint {
    pub wave: u32,
}

fn capture(run: Res<'_, Run>) -> Checkpoint {
    Checkpoint { wave: run.wave }
}

fn resume(save: Restored<'_, Checkpoint>, mut run: ResMut<'_, Run>) {
    if let Some(save) = save.get() {
        run.wave = save.wave;
    }
}

fn game() -> Game {
    Game::new("Waves")
        .resource(Run::default())
        .save(capture)
        .scene(|scene: &mut Scene<Play>| scene.on_enter(resume))
}

#[test]
fn continue_brings_the_wave_back() -> Result {
    let mut game = game().test_setup().with_save(Slot::AUTO, Checkpoint { wave: 4 }).start()?;
    assert!(matches!(game.slot::<Checkpoint>(Slot::AUTO), Loaded::Ready(Checkpoint { wave: 4 })));
    game.restore(Play, Checkpoint { wave: 4 })?;
    assert_eq!(game.resource::<Run>()?.wave, 4);
    assert_eq!(game.save::<Checkpoint>()?.wave, 4);
    assert_eq!(game.save_status(Slot::AUTO), SaveStatus::Idle);
    Ok(())
}
```

`with_save_bytes` and `save_bytes` put and read a slot's raw file, so a test can keep an old build's
slot as a fixture and check that the conversion still reads it.

## Where the slots are kept

On the Mac a game keeps its slots as files in `~/Library/Application Support/Thrum/<package>`, named
after the slot with `.save` added. `thrum run --slot-directory fresh-saves` uses another folder, such as
an empty one for a fresh start. A run without a window keeps its own in the project's `target/sdk/<package>/slots`, and
[a game that an agent starts](agent.md) has an empty folder of its own each time.
An iPhone keeps them in the app's `Documents/Thrum/<package>`. Chrome keeps
the slots in the page's storage for that address. A test keeps them in memory and writes nothing.

The player's options and changed controls are kept beside the slots, in `settings.json` and
`bindings.json`, and written the same way. The next start has them before its first tick. If one can't
be read, the game opens on its defaults, prints `T0315`, and keeps the old file as
`settings.unreadable.json` or `bindings.unreadable.json`. A stored option outside today's range moves to
the nearest value in it. The values you tune, which `Game::settings` and `Game::local_settings`
register, are not kept: they start as your source says.

## Record a run and replay it

A recording keeps every input the rules admitted and a digest of the world at each committed tick.
Replaying it under the same rules must give the same digests, so a recording reproduces a bug exactly
and proves a fix. Recording needs rules that passed `thrum check`; `thrum run` runs the check itself.

Record solo play on the Mac, then replay it on the Mac or in Chrome:

```sh
thrum run --mac --record roof.run
thrum run --mac --replay roof.run
thrum run --web --replay roof.run
```

Chrome can't record, and a replay can't be combined with `--scene` or `--record`: it starts where the
recording started. A replay reads the recording's starting slots and never writes to the live ones.
To start watching later in a long replay on the Mac, add `--replay-start <tick>` after the replay:
`thrum run --replay roof.run --replay-start 1800` jumps to committed tick 1800.

A recording is written tick by tick, so one from a game that was stopped still opens: it plays up to the last
whole tick, prints `T0904`, and `Recording::cut_off` says so. If the disk fills while a game records, the
recording ends there with `T0905` and play goes on. A recording made by an older Thrum opens as before.

In a test, `Game::play_recording` replays a file and returns the `TestGame` at its last tick. Under
the rules that recorded it, it checks the digest at every tick and refuses at the first difference.
After a rule change, the same inputs show what the new rules do with them. A replay or recording in
a test needs the game's own `game()`, which declares its rules module with `rules_module!`, and a
passing `thrum check`: without the module it is refused with `T0209`, and without the check with
`T0211`. Start recording before the test changes the world. The short `game()` below stands in for
yours.

```rust
use thrum::prelude::*;
use thrum::Recording;

#[derive(Resource, Default)]
pub struct Score(pub u32);

fn game() -> Game {
    Game::new("Roof").resource(Score::default()).scene(|_: &mut Scene| {})
}

#[test]
fn the_roof_run_still_scores() -> Result {
    let game = game().play_recording("tests/roof.run")?;
    assert!(game.resource::<Score>()?.0 > 0);
    Ok(())
}

#[test]
fn a_recorded_test_replays() -> Result {
    let mut played = game().test()?;
    played.start_recording()?;
    played.step_ticks(30)?;
    let run: Recording = played.finish_recording().expect("recording");
    let (last_tick, _digest) = run.digests().last().expect("a tick");
    assert_eq!(last_tick, 30);
    let file = std::env::temp_dir().join("thirty.run");
    run.write(&file)?;
    let replayed = game().play_run(Recording::read(&file)?)?;
    assert_eq!(replayed.committed_tick(), 30);
    Ok(())
}
```

Notice that `start_recording` records a test's own run, `finish_recording` returns it as a `Recording`,
and `play_run` replays one held in memory. `write` and `read` move a recording to and from a file.

[Tune a running game](tools.md)
