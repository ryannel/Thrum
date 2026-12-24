//! A phase nobody declared, or a resource nobody registered, is refused before play.

use std::sync::atomic::{AtomicU32, Ordering};

use thrum::prelude::*;

#[derive(Phase)]
enum Stage {
    Ready,
    Rolling,
    Won,
}

#[derive(Phase)]
enum Round {
    Rest,
    Wave(u32),
}

#[derive(Resource, Default)]
struct Rolled(u32);

fn refused(describe: impl FnOnce(&mut Scene) + 'static, parts: &[&str]) {
    let game = Game::new("phases").resource(Rolled(0)).scene(describe);
    let error = game.test().err().expect("the scene is refused").to_string();
    for part in parts {
        assert!(error.contains(part), "missing {part:?} in {error}");
    }
}

fn roll(mut rolled: ResMut<'_, Rolled>) {
    rolled.0 += 1;
}

/// The marble game named only its first phase, and every other rule never ran.
#[test]
fn a_scene_has_every_plain_phase_of_its_type() -> Result {
    fn start(mut stage: PhaseMut<'_, Stage>) {
        assert!(stage.go_to(Stage::Rolling));
    }
    let mut game = Game::new("marble")
        .resource(Rolled(0))
        .scene(|scene: &mut Scene| {
            scene.phases(Stage::Ready);
            scene.rules((
                start.during(Stage::Ready),
                roll.during((Stage::Rolling, Stage::Won)),
            ));
        })
        .test()?;
    game.step_ticks(3)?;
    assert_eq!(game.phase::<Stage>()?, Stage::Rolling);
    assert_eq!(game.resource::<Rolled>()?.0, 2);
    Ok(())
}

#[test]
fn a_rule_in_a_phase_the_scene_never_has_is_refused() {
    refused(
        |scene| {
            scene.phases(Round::Rest);
            scene.rules(roll.during(Round::Wave(3)));
        },
        &[
            "T0219",
            "roll",
            ".during(Round::Wave(3))",
            "scene.phase(Round::Wave(3))",
        ],
    );
    refused(
        |scene| {
            scene.phases(Round::Rest);
            scene
                .phase(Round::Wave(1))
                .rules(roll.during((Round::Wave(1), Round::Wave(2))));
        },
        &["T0219", "scene.phase(Round::Wave(2))"],
    );
    refused(
        |scene| scene.rules(roll.during(Stage::Rolling)),
        &[
            "T0219",
            "roll",
            "the scene has no phases",
            "scene.phases(Stage::Rolling)",
        ],
    );
    refused(
        |scene| {
            scene.phases(Round::Rest);
            scene.rules(roll.during(Stage::Won));
        },
        &["T0219", ".during(Stage::Won)", "of type Round"],
    );
}

#[test]
fn a_phase_block_no_scene_enters_is_refused() {
    refused(
        |scene| {
            scene.phase(Stage::Rolling).rules(roll);
        },
        &[
            "T0219",
            "never says which phase it starts in",
            "scene.phases(Stage::Rolling)",
        ],
    );
    refused(
        |scene| {
            scene.phases(Round::Rest);
            scene.phase(Stage::Rolling).rules(roll);
        },
        &["T0219", "starts in a phase of type Round", "Stage::Rolling"],
    );
}

#[test]
fn a_phase_that_says_what_follows_says_how_long_it_lasts() {
    refused(
        |scene| {
            scene.phases(Stage::Ready);
            scene.phase(Stage::Ready).then(Stage::Rolling);
        },
        &[
            "T0220",
            "Stage::Ready says .then(..)",
            ".lasts(seconds(3)).then(..)",
        ],
    );
    refused(
        |scene| {
            scene.phases(Stage::Ready);
            scene.phase(Stage::Ready).then_run(roll);
        },
        &["T0220", ".then_run(..)"],
    );
}

#[test]
fn a_function_reading_a_phase_its_scene_lacks_is_refused() {
    fn rule(_: Phase<'_, Stage>) {}
    fn writer(_: PhaseMut<'_, Stage>) {}
    #[expect(
        clippy::needless_pass_by_value,
        reason = "the SDK lends parameters by value"
    )]
    fn condition(stage: Phase<'_, Stage>) -> bool {
        stage.is(Stage::Won)
    }
    fn picture(_: Phase<'_, Stage>) {}
    let words = &[
        "T0219",
        "no phases of type Stage",
        "scene.phases(Stage::..)",
    ];
    refused(|scene| scene.rules(rule), words);
    refused(|scene| scene.rules(writer), words);
    refused(|scene| scene.rules(roll.when(condition)), words);
    refused(|scene| scene.each_frame(picture), words);
}

#[test]
fn going_to_an_undeclared_phase_refuses_the_tick_by_name() -> Result {
    fn far(mut round: PhaseMut<'_, Round>) {
        round.go_to(Round::Wave(9));
    }
    fn late(mut round: PhaseMut<'_, Round>) {
        round.resume(Round::Rest, PhaseClock::at(seconds(1)));
    }
    fn lost(mut round: PhaseMut<'_, Round>) {
        round.resume(Round::Wave(9), PhaseClock::at(seconds(1)));
    }
    let told = |scene: fn(&mut Scene), parts: &[&str]| -> Result {
        let error = match Game::new("rounds").scene(scene).test() {
            Ok(mut game) => game.step().expect_err("the tick is refused"),
            Err(error) => error,
        }
        .to_string();
        for part in parts {
            assert!(error.contains(part), "missing {part:?} in {error}");
        }
        Ok(())
    };
    told(
        |scene| {
            scene.phases(Round::Rest);
            scene.rules(far);
        },
        &[
            "T0219",
            "phase.go_to(Round::Wave(9))",
            "scene.phase(Round::Wave(9))",
        ],
    )?;
    told(
        |scene| {
            scene.phases(Round::Rest);
            scene.rules(late);
        },
        &[
            "T0219",
            "phase.resume",
            "scene.on_enter(..)",
            "phase.go_to(..)",
        ],
    )?;
    told(
        |scene| {
            scene.phases(Round::Rest);
            scene.on_enter(lost);
        },
        &["T0219", "phase.resume(Round::Wave(9))"],
    )
}

/// A picture shows the phase without a component that copies it.
#[test]
fn a_frame_function_reads_the_phase_and_its_clock() -> Result {
    static SEEN: AtomicU32 = AtomicU32::new(0);
    #[expect(
        clippy::needless_pass_by_value,
        reason = "the SDK lends parameters by value"
    )]
    fn picture(stage: Phase<'_, Stage>) {
        assert!(!stage.is(Stage::Won));
        if stage.get() == Stage::Rolling && stage.time() == seconds(1) {
            SEEN.fetch_add(1, Ordering::Relaxed);
        }
    }
    let mut game = Game::new("marble")
        .tick_rate(1)
        .scene(|scene: &mut Scene| {
            scene.phases(Stage::Ready);
            scene
                .phase(Stage::Ready)
                .lasts(seconds(1))
                .then(Stage::Rolling);
            scene.each_frame(picture);
        })
        .test()?;
    game.screen().advance(seconds(0))?;
    assert_eq!(SEEN.load(Ordering::Relaxed), 0);
    game.step_ticks(2)?;
    game.screen().advance(seconds(0))?;
    assert_eq!(SEEN.load(Ordering::Relaxed), 1);
    Ok(())
}

#[test]
fn a_frame_function_reading_an_unregistered_resource_is_refused_at_startup() {
    #[derive(Resource)]
    struct Lost;
    fn picture(_: Res<'_, Lost>) {}
    refused(
        |scene| scene.each_frame(picture),
        &["T0201", "picture", "Lost", "scene.resource(..)"],
    );
}

#[test]
fn a_control_line_says_its_phase_after_its_function() {
    fn steer() {}
    refused(
        |scene| {
            scene.phases(Stage::Ready);
            scene.players().during(Stage::Rolling).control(steer);
        },
        &["T0239", ".during(..)", ".control(..)"],
    );
}
