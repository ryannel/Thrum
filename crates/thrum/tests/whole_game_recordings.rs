//! WP104.1: a recording of a whole game replays and traces at any tick, past its scene changes and
//! when a test changed the world before it. A game of three scenes, written against the public API.

#![expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]

use thrum::{Recording, RulesModule, TestGame, prelude::*};

#[derive(Scene, Default)]
pub(crate) struct Shore;

#[derive(Scene, Default)]
pub(crate) struct Cave;

#[derive(Scene, Default)]
pub(crate) struct Summit;

#[derive(Phase)]
pub(crate) enum Stage {
    Climb,
    Rest,
}

#[derive(Component)]
pub(crate) struct Walker {
    x: i32,
    steps: u32,
}

#[derive(Resource, Default)]
pub(crate) struct Clock {
    ticks: u32,
    wander: Num,
    restored: u32,
}

#[derive(Save)]
pub(crate) struct Checkpoint(u32);

/// Where the run leaves the shore and the cave.
const CAVE_AT: u32 = 150;
const SUMMIT_AT: u32 = 400;

mod rules {
    use super::*;

    pub(super) fn walk(
        mut walkers: Query<'_, &mut Walker>,
        mut clock: ResMut<'_, Clock>,
        mut random: Random,
    ) {
        clock.ticks += 1;
        clock.wander = random.between(Num::ZERO, Num::ONE);
        for walker in &mut walkers {
            walker.x += 3;
            walker.steps += 1;
        }
    }

    pub(super) fn arrive(mut entities: Entities<'_>) {
        entities.spawn((Walker { x: 0, steps: 0 },));
    }

    pub(super) fn leave_shore(clock: Res<'_, Clock>, mut scenes: Scenes<'_>) {
        if clock.ticks >= CAVE_AT {
            scenes.go_to(Cave);
        }
    }

    pub(super) fn leave_cave(clock: Res<'_, Clock>, mut scenes: Scenes<'_>) {
        if clock.ticks >= SUMMIT_AT {
            scenes.go_to(Summit);
        }
    }

    pub(super) fn checkpoint(clock: Res<'_, Clock>) -> Checkpoint {
        Checkpoint(clock.ticks)
    }

    pub(super) fn resume(restored: Restored<'_, Checkpoint>, mut clock: ResMut<'_, Clock>) {
        if let Some(checkpoint) = restored.get() {
            clock.restored = checkpoint.0;
        }
    }
}

fn three_scenes() -> Game {
    game_under("whole-game rules")
}

fn game_under(rules: &'static str) -> Game {
    Game::new("Three scenes")
        .add(RulesModule::declared(
            module_path!(),
            "crate::whole_game_recordings::rules",
            Some(rules),
            None,
            (None, None, "it", None),
        ))
        .resource(Clock::default())
        .save(rules::checkpoint)
        .scene(|scene: &mut Scene<Shore>| {
            scene.on_enter((rules::arrive, rules::resume));
            scene.rules((rules::walk, rules::leave_shore));
        })
        .scene(|scene: &mut Scene<Cave>| {
            scene.accepts::<Summit>();
            scene.on_enter(rules::arrive);
            scene.phases(Stage::Climb);
            scene.phase(Stage::Climb);
            scene.phase(Stage::Rest);
            scene.rules((rules::walk, rules::leave_cave));
        })
        .scene(|scene: &mut Scene<Summit>| {
            scene.on_enter((rules::arrive, rules::resume));
            scene.rules(rules::walk);
        })
}

/// Step the game, keeping the digest it had at every committed tick.
fn play(game: &mut TestGame, ticks: u64, digests: &mut Vec<(u64, u64)>) -> Result {
    for _ in 0..ticks {
        game.step()?;
        digests.push((game.committed_tick(), game.digest()));
    }
    Ok(())
}

fn replay_file(run: &Recording, name: &str) -> Result<TestGame> {
    let place = thrum_test_support::Scratch::new("whole-game-recordings");
    let path = place.join(name);
    run.write(&path)?;
    three_scenes().play_recording(&path)
}

/// The test's own digests are the recording's, and the replay checks each of them as it goes:
/// `play_recording` refuses at the first tick whose digest differs.
fn replays_every_tick(run: &Recording, digests: &[(u64, u64)], name: &str) -> Result {
    assert_eq!(run.digests().collect::<Vec<_>>(), digests, "{name}");
    let replayed = replay_file(run, name)?;
    let (tick, digest) = *digests.last().expect("a tick");
    assert_eq!(replayed.committed_tick(), tick, "{name}");
    assert_eq!(replayed.digest(), digest, "{name}");
    Ok(())
}

/// The run of part (1): 600 ticks through both scene changes, recorded from the game's entry.
fn whole_run() -> Result<(Recording, Vec<(u64, u64)>)> {
    let mut game = three_scenes().test()?;
    game.start_recording()?;
    let mut digests = vec![(0, game.digest())];
    let mut changes = Vec::new();
    for _ in 0..600 {
        let before = (game.in_scene::<Shore>(), game.in_scene::<Cave>());
        game.step()?;
        digests.push((game.committed_tick(), game.digest()));
        if (game.in_scene::<Shore>(), game.in_scene::<Cave>()) != before {
            changes.push(game.committed_tick());
        }
    }
    assert!(game.in_scene::<Summit>());
    assert_eq!(changes.len(), 2, "both scene changes: {changes:?}");
    Ok((game.finish_recording().expect("recording"), digests))
}

#[test]
fn a_recording_through_both_scene_changes_replays_to_every_digest() -> Result {
    let (run, digests) = whole_run()?;
    assert_eq!(run.first_tick(), 0);
    assert!(!run.starts_from_image());
    replays_every_tick(&run, &digests, "whole.run")
}

#[test]
fn a_go_to_before_the_first_step_is_in_the_recording() -> Result {
    // Recording begun before the change, as a test writes it.
    let mut game = three_scenes().test()?;
    game.start_recording()?;
    game.go_to(Cave)?;
    let mut digests = vec![(0, game.digest())];
    play(&mut game, 450, &mut digests)?;
    assert!(game.in_scene::<Summit>());
    let run = game.finish_recording().expect("recording");
    assert_eq!(run.first_tick(), 0);
    assert!(run.starts_from_image());
    replays_every_tick(&run, &digests, "go-to-first.run")?;

    // And begun after it.
    let mut game = three_scenes().test()?;
    game.go_to(Summit)?;
    game.start_recording()?;
    let mut digests = vec![(0, game.digest())];
    play(&mut game, 50, &mut digests)?;
    replays_every_tick(
        &game.finish_recording().expect("recording"),
        &digests,
        "go-to-then-record.run",
    )
}

/// Part (2)'s second test: set_resource, then go_to at tick 200, then 300 ticks more.
fn changed_at_200() -> Result<(Recording, Vec<(u64, u64)>)> {
    let mut game = three_scenes().test()?;
    game.start_recording()?;
    game.step_ticks(200)?;
    game.set_resource(Clock {
        ticks: 1000,
        wander: Num::ZERO,
        restored: 0,
    })?;
    game.go_to(Cave)?;
    let mut digests = vec![(200, game.digest())];
    play(&mut game, 300, &mut digests)?;
    assert!(game.in_scene::<Summit>(), "the changed clock left the cave");
    Ok((game.finish_recording().expect("recording"), digests))
}

#[test]
fn a_change_at_tick_200_starts_the_recording_there() -> Result {
    let (run, digests) = changed_at_200()?;
    assert_eq!(run.first_tick(), 200);
    assert_eq!(run.digests().next().map(|(tick, _)| tick), Some(200));
    replays_every_tick(&run, &digests, "changed-at-200.run")
}

#[test]
fn every_kind_of_test_change_starts_a_recording_that_replays() -> Result {
    type Change = fn(&mut TestGame) -> Result;
    let walker = |game: &TestGame| game.single::<With<Walker>>();
    let changes: [(&str, Change); 6] = [
        ("go_to_phase", |game| game.go_to_phase(Stage::Rest)),
        ("spawn", |game| {
            game.spawn((Walker { x: 7, steps: 0 },)).map(drop)
        }),
        ("despawn", |game| {
            let entity = game.single::<With<Walker>>()?;
            game.despawn(entity).map(drop)
        }),
        ("set", |game| {
            let entity = game.single::<With<Walker>>()?;
            game.set(entity, Walker { x: -40, steps: 9 })
        }),
        ("restore", |game| game.restore(Summit, Checkpoint(77))),
        ("run", |game| {
            game.run(|mut clock: ResMut<'_, Clock>| clock.ticks += 5)
        }),
    ];
    for (name, change) in changes {
        let mut game = three_scenes().test()?;
        game.start_recording()?;
        game.go_to(Cave)?;
        game.step_ticks(40)?;
        assert!(walker(&game).is_ok(), "{name}");
        let before = game.digest();
        change(&mut game)?;
        assert_ne!(game.digest(), before, "{name} changed the world");
        let mut digests = vec![(game.committed_tick(), game.digest())];
        play(&mut game, 60, &mut digests)?;
        let run = game.finish_recording().expect("recording");
        if name == "restore" {
            // A restore is admitted as the input of the ticks that carry it, so the recording
            // keeps those ticks and starts where the test's go_to left the world.
            assert_eq!(run.first_tick(), 0, "{name}");
            assert_eq!(
                game.resource::<Clock>()?.restored,
                77,
                "{:?}",
                game.save_status(Slot::AUTO)
            );
            let (last, digest) = *digests.last().expect("a tick");
            let replayed = game_replay(&run, name)?;
            assert_eq!(
                (replayed.committed_tick(), replayed.digest()),
                (last, digest)
            );
            continue;
        }
        assert_eq!(run.first_tick(), 40, "{name}");
        replays_every_tick(&run, &digests, &format!("{name}.run"))?;
    }
    // A run that changed nothing leaves the recording where it began.
    let mut game = three_scenes().test()?;
    game.start_recording()?;
    game.step_ticks(10)?;
    game.run(|clock: Res<'_, Clock>| clock.ticks)?;
    game.step_ticks(10)?;
    let run = game.finish_recording().expect("recording");
    assert_eq!(run.first_tick(), 0);
    assert_eq!(run.digests().count(), 21);
    Ok(())
}

fn game_replay(run: &Recording, name: &str) -> Result<TestGame> {
    replay_file(run, &format!("{name}.run"))
}

#[cfg(all(feature = "dev", feature = "ui"))]
mod traces {
    use super::*;
    use serde_json::Value;

    /// Write the recording to a file and read it back, as a test hands one to another.
    fn through_file(run: &Recording, name: &str) -> Result<Recording> {
        let place = thrum_test_support::Scratch::new("whole-game-recordings");
        let path = place.join(name);
        run.write(&path)?;
        Recording::read(&path)
    }

    fn trace(run: &Recording, tick: u64) -> Result<Value> {
        let run = through_file(run, &format!("trace-{tick}.run"))?;
        let report = three_scenes().trace_input(run, tick, None, [960, 540])?;
        Ok(serde_json::from_str(&report).expect("trace JSON"))
    }

    fn hex(digest: u64) -> String {
        format!("{digest:016x}")
    }

    #[test]
    fn a_trace_with_no_device_commits_any_tick_with_the_runs_digest() -> Result {
        let (run, digests) = whole_run()?;
        let mut game = three_scenes().test()?;
        let mut changes = Vec::new();
        for _ in 0..600 {
            let before = game.in_scene::<Shore>();
            let cave = game.in_scene::<Cave>();
            game.step()?;
            if game.in_scene::<Shore>() != before || game.in_scene::<Cave>() != cave {
                changes.push(game.committed_tick());
            }
        }
        let ticks = [50, changes[0] + 1, changes[1] + 1, 590];
        for tick in ticks {
            let report = trace(&run, tick)?;
            let digest = digests[usize::try_from(tick).expect("tick")].1;
            assert_eq!(report["tick"], tick, "{report}");
            assert_eq!(report["digest"], hex(digest), "tick {tick}");
            assert_eq!(report["recorded_digest"], hex(digest), "tick {tick}");
        }
        Ok(())
    }

    #[test]
    fn a_trace_before_a_recordings_first_tick_names_that_tick() -> Result {
        let (run, digests) = changed_at_200()?;
        let report = trace(&run, 201)?;
        assert_eq!(report["digest"], hex(digests[1].1));
        let refused = trace(&run, 100).expect_err("tick 100 is before the recording");
        let message = refused.to_string();
        assert!(message.contains("tick 100"), "{message}");
        assert!(message.contains("first tick is 200"), "{message}");
        Ok(())
    }

    #[test]
    fn a_trace_under_other_rules_names_both_identities() -> Result {
        let (run, _) = changed_at_200()?;
        let refused = game_under("edited rules")
            .trace_input(run, 250, None, [960, 540])
            .expect_err("other rules");
        let message = refused.to_string();
        for part in [
            "whole-game rules",
            "edited rules",
            "Record the run again",
            "play_recording",
        ] {
            assert!(message.contains(part), "{message}");
        }
        Ok(())
    }
}
