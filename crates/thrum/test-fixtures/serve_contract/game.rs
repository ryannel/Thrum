//! The two-seat game the launch contract's process tests host and join. The windowless host
//! binary and the SDK's native test peer both build it from this one description.

use thrum::prelude::*;

const RULES: &str = "serve-contract";

/// The match's one scene, entered from the standard lobby.
#[derive(Scene, Default)]
pub(crate) struct Arena;

/// The lobby's checkpoint: the run a hand-run host offers to continue.
#[derive(Save)]
pub(crate) struct Checkpoint(pub(crate) u32);

/// Saved progress, read at startup and written whenever it changes.
#[derive(Save, Default)]
pub(crate) struct Tally(pub(crate) u32);

/// The run's step: one more than the checkpoint it continued, or one for a new start.
#[derive(Resource, Default)]
pub(crate) struct Progress(pub(crate) u32);

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are value loans"
)]
fn enter(
    save: Restored<'_, Checkpoint>,
    mut progress: ResMut<'_, Progress>,
    mut tally: ResMut<'_, Tally>,
    mut saving: Saving<'_>,
) {
    progress.0 = save.get().map_or(1, |save| save.0 + 1);
    tally.0 += 1;
    saving.request::<Checkpoint>(Slot::AUTO);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are value loans"
)]
fn capture(progress: Res<'_, Progress>) -> Checkpoint {
    Checkpoint(progress.0)
}

/// Describe the game. A seat away for longer than three seconds is given up.
pub(crate) fn describe() -> Game {
    Game::new("Serve contract")
        .add(thrum::RulesModule::declared(
            module_path!(),
            module_path!(),
            Some(RULES),
            Some(RULES),
            (None, None, RULES, None),
        ))
        .multiplayer(Multiplayer::players(1..=2).grace(seconds(3)))
        .save(capture)
        .saved::<Tally>(Slot::new("tally"))
        .lobby(
            Lobby::standard()
                .starts(Arena)
                .continues::<Checkpoint>(Slot::AUTO),
        )
        .resource(Progress::default())
        .scene(|arena: &mut Scene<Arena>| {
            arena.accepts::<Arena>();
            arena.on_enter(enter);
        })
}

/// What a test reads of a player's game: the run's progress and its saved tally.
#[cfg_attr(
    not(target_os = "macos"),
    expect(
        dead_code,
        reason = "only the Mac's windowless host plays as a scripted peer"
    )
)]
pub(crate) fn probe(game: &thrum::TestGame) -> String {
    let progress = game.resource::<Progress>().map_or(0, |progress| progress.0);
    let tally = game.resource::<Tally>().map_or(0, |tally| tally.0);
    format!("{progress} {tally}")
}
