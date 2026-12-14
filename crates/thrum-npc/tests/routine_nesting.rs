//! WP10.2: The four forms of nesting (sequence, subroutine with repeats, first-that-can,
//! alongside) and the maximum nesting depth of four.

use thrum_npc::{
    About, ActInput, ActOutbox, ActState, ActivityId, Arg, CharacterWants, Cursor, CustomStepCtx,
    Ending, Entity, FailReason, LookTarget, Repeat, RouteStatus, Routine, RoutineError, RoutineId,
    RoutineSet, Spots, Step, StepKind, StepOutcome, act_character, start_routine,
};
use thrum_sim3d::Vector3 as V;

use crate::support::n;

fn dt() -> thrum_core::profile::Number {
    thrum_core::profile::Number::ONE / n(10)
}

#[derive(Default)]
struct Log {
    events: Vec<(&'static str, Ending)>,
    side_runs: u32,
    sub_count: u32,
}

fn fail_with_7(
    _ctx: &mut CustomStepCtx<'_, (), Log, (), ()>,
    _state: &mut (),
    _dt: u64,
) -> StepOutcome {
    StepOutcome::Failed(FailReason::Game(7))
}

fn fail_with_9(
    _ctx: &mut CustomStepCtx<'_, (), Log, (), ()>,
    _state: &mut (),
    _dt: u64,
) -> StepOutcome {
    StepOutcome::Failed(FailReason::Game(9))
}

fn succeed_after_two(
    ctx: &mut CustomStepCtx<'_, (), Log, (), ()>,
    _state: &mut (),
    _dt: u64,
) -> StepOutcome {
    if ctx.view().elapsed_ticks >= 2 {
        StepOutcome::Succeeded
    } else {
        StepOutcome::Running
    }
}

fn fail_on_third_sub(
    ctx: &mut CustomStepCtx<'_, (), Log, (), ()>,
    _state: &mut (),
    _dt: u64,
) -> StepOutcome {
    ctx.character_data.sub_count += 1;
    if ctx.character_data.sub_count >= 3 {
        StepOutcome::Failed(FailReason::Game(3))
    } else {
        StepOutcome::Succeeded
    }
}

fn side_step_run(
    ctx: &mut CustomStepCtx<'_, (), Log, (), ()>,
    _state: &mut (),
    _dt: u64,
) -> StepOutcome {
    ctx.character_data.side_runs += 1;
    ctx.set_look(LookTarget::Point(V::new(n(1), n(0), n(0))));
    StepOutcome::Running
}

#[test]
fn sequence_runs_in_order_and_stops_at_first_failure_or_timeout() {
    let mut set: RoutineSet<(), Log, (), (), ()> = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "seq_fail",
        vec![
            Step::new(
                "first",
                StepKind::Wait {
                    duration: Arg::Value(1),
                },
            ),
            Step::new(
                "second_fails",
                StepKind::Custom {
                    run: fail_with_7,
                    end: None,
                },
            ),
            Step::new(
                "never_reached",
                StepKind::Wait {
                    duration: Arg::Value(5),
                },
            ),
        ],
    ))
    .unwrap();

    let spots = Spots::new();
    let no_e = |_: Entity| None;
    let mut cursor = Cursor::new();
    let mut wants = CharacterWants::default();
    let mut log = Log::default();
    let mut outbox = ActOutbox::default();

    let mk = |tick| ActInput {
        character: Entity(1),
        position: V::ZERO,
        tick,
        dt: dt(),
        seed: 1,
        route_status: RouteStatus::None,
        spots: &spots,
        world: &(),
        entity_place: &no_e,
    };
    start_routine(
        &set,
        &mk(1),
        &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
        RoutineId::Named(1),
        About::Nothing,
        (),
    )
    .unwrap();
    assert!(cursor.is_running());
    act_character(
        &set,
        &mk(2),
        &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
    );
    assert!(!cursor.is_running());
    assert_eq!(outbox.ended.len(), 1);
    assert_eq!(outbox.ended[0].ending, Ending::Failed(FailReason::Game(7)));
    assert_eq!(outbox.ended[0].step, Some("second_fails"));
}

#[test]
fn subroutine_repeats_fixed_count_and_until_fails() {
    let mut set: RoutineSet<(), Log, (), (), ()> = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "repeat_three",
        vec![Step::new(
            "loop3",
            StepKind::SubRoutine {
                steps: vec![Step::new(
                    "tick_one",
                    StepKind::Wait {
                        duration: Arg::Value(1),
                    },
                )],
                repeat: Repeat::Times(3),
            },
        )],
    ))
    .unwrap();
    set.declare(Routine::named(
        2,
        "repeat_until_fail",
        vec![Step::new(
            "until_fail",
            StepKind::SubRoutine {
                steps: vec![Step::new(
                    "check",
                    StepKind::Custom {
                        run: fail_on_third_sub,
                        end: None,
                    },
                )],
                repeat: Repeat::UntilFails,
            },
        )],
    ))
    .unwrap();

    let spots = Spots::new();
    let no_e = |_: Entity| None;
    let mk = |tick| ActInput {
        character: Entity(1),
        position: V::ZERO,
        tick,
        dt: dt(),
        seed: 1,
        route_status: RouteStatus::None,
        spots: &spots,
        world: &(),
        entity_place: &no_e,
    };

    // Repeat::Times(3) of 1-tick wait: starts tick 1, ends tick 4.
    let mut cursor = Cursor::new();
    let mut wants = CharacterWants::default();
    let mut log = Log::default();
    let mut outbox = ActOutbox::default();
    start_routine(
        &set,
        &mk(1),
        &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
        RoutineId::Named(1),
        About::Nothing,
        (),
    )
    .unwrap();
    for t in 2..=3 {
        act_character(
            &set,
            &mk(t),
            &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
        );
        assert!(cursor.is_running(), "still repeating at tick {t}");
    }
    act_character(
        &set,
        &mk(4),
        &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
    );
    assert!(!cursor.is_running());
    assert_eq!(outbox.ended[0].ending, Ending::Succeeded);

    // Repeat::UntilFails succeeds the first time inner fails.
    outbox.clear();
    start_routine(
        &set,
        &mk(10),
        &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
        RoutineId::Named(2),
        About::Nothing,
        (),
    )
    .unwrap();
    assert!(!cursor.is_running());
    assert_eq!(log.sub_count, 3);
    assert_eq!(outbox.ended[0].ending, Ending::Succeeded);
}

#[test]
fn first_that_can_skips_failed_and_timed_out_and_fails_with_last_reason() {
    let mut set: RoutineSet<(), Log, (), (), ()> = RoutineSet::new();
    // Alt 1 fails, Alt 2 times out, Alt 3 succeeds.
    set.declare(Routine::named(
        1,
        "fallback_ok",
        vec![Step::new(
            "choose",
            StepKind::FirstThatCan {
                alternatives: vec![
                    Step::new(
                        "alt1",
                        StepKind::Custom {
                            run: fail_with_7,
                            end: None,
                        },
                    ),
                    Step::new(
                        "alt2_timeout",
                        StepKind::Wait {
                            duration: Arg::Value(10),
                        },
                    )
                    .with_time_limit(1),
                    Step::new(
                        "alt3_ok",
                        StepKind::Wait {
                            duration: Arg::Value(1),
                        },
                    ),
                ],
            },
        )],
    ))
    .unwrap();
    // All fail -> fails with last alternative's reason (Game(9)).
    set.declare(Routine::named(
        2,
        "fallback_fail",
        vec![Step::new(
            "choose",
            StepKind::FirstThatCan {
                alternatives: vec![
                    Step::new(
                        "alt1",
                        StepKind::Custom {
                            run: fail_with_7,
                            end: None,
                        },
                    ),
                    Step::new(
                        "alt2",
                        StepKind::Custom {
                            run: fail_with_9,
                            end: None,
                        },
                    ),
                ],
            },
        )],
    ))
    .unwrap();

    let spots = Spots::new();
    let no_e = |_: Entity| None;
    let mk = |tick| ActInput {
        character: Entity(1),
        position: V::ZERO,
        tick,
        dt: dt(),
        seed: 1,
        route_status: RouteStatus::None,
        spots: &spots,
        world: &(),
        entity_place: &no_e,
    };

    let mut cursor = Cursor::new();
    let mut wants = CharacterWants::default();
    let mut log = Log::default();
    let mut outbox = ActOutbox::default();
    start_routine(
        &set,
        &mk(1),
        &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
        RoutineId::Named(1),
        About::Nothing,
        (),
    )
    .unwrap();
    // Tick 1: alt1 fails -> alt2 starts. Tick 2: alt2 elapsed 1 (<=1). Tick 3: alt2 times out -> alt3 starts.
    // Tick 4: alt3 finishes!
    for t in 2..=4 {
        act_character(
            &set,
            &mk(t),
            &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
        );
    }
    assert!(!cursor.is_running());
    assert_eq!(outbox.ended[0].ending, Ending::Succeeded);

    outbox.clear();
    start_routine(
        &set,
        &mk(10),
        &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
        RoutineId::Named(2),
        About::Nothing,
        (),
    )
    .unwrap();
    assert!(!cursor.is_running());
    assert_eq!(outbox.ended[0].ending, Ending::Failed(FailReason::Game(9)));
}

#[test]
fn alongside_interrupts_side_when_main_ends_and_side_ending_does_not_end_main() {
    let mut set: RoutineSet<(), Log, (), (), ()> = RoutineSet::new();
    // Case 1: side runs forever, main finishes after 2 ticks -> side is interrupted on tick 3.
    set.declare(Routine::named(
        1,
        "main_ends_side",
        vec![Step::new(
            "pair",
            StepKind::Alongside {
                main: Box::new(Step::new(
                    "main",
                    StepKind::Custom {
                        run: succeed_after_two,
                        end: Some(|ctx, ending, ()| {
                            ctx.character_data.events.push(("main", ending));
                        }),
                    },
                )),
                side: Box::new(Step::new(
                    "side",
                    StepKind::Custom {
                        run: side_step_run,
                        end: Some(|ctx, ending, ()| {
                            ctx.character_data.events.push(("side", ending));
                        }),
                    },
                )),
            },
        )],
    ))
    .unwrap();

    // Case 2: side finishes on tick 1, main continues until tick 3.
    set.declare(Routine::named(
        2,
        "side_ends_early",
        vec![Step::new(
            "pair",
            StepKind::Alongside {
                main: Box::new(Step::new(
                    "main",
                    StepKind::ActivityFor {
                        activity: Arg::Value(ActivityId(1)),
                        duration: Arg::Value(3),
                    },
                )),
                side: Box::new(Step::new(
                    "short_side",
                    StepKind::Look {
                        target: Arg::Value(LookTarget::Point(V::ZERO)),
                        duration: Some(Arg::Value(1)),
                    },
                )),
            },
        )],
    ))
    .unwrap();

    let spots = Spots::new();
    let no_e = |_: Entity| None;
    let mk = |tick| ActInput {
        character: Entity(1),
        position: V::ZERO,
        tick,
        dt: dt(),
        seed: 1,
        route_status: RouteStatus::None,
        spots: &spots,
        world: &(),
        entity_place: &no_e,
    };

    let mut cursor = Cursor::new();
    let mut wants = CharacterWants::default();
    let mut log = Log::default();
    let mut outbox = ActOutbox::default();
    start_routine(
        &set,
        &mk(1),
        &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
        RoutineId::Named(1),
        About::Nothing,
        (),
    )
    .unwrap();
    assert!(wants.look().is_some());
    act_character(
        &set,
        &mk(2),
        &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
    );
    act_character(
        &set,
        &mk(3),
        &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
    );
    assert!(!cursor.is_running());
    assert_eq!(wants.look(), None, "side's look was given back");
    assert_eq!(
        log.events,
        vec![("main", Ending::Succeeded), ("side", Ending::Interrupted)]
    );

    // Case 2: side ends at tick 11, main keeps running until tick 13.
    outbox.clear();
    start_routine(
        &set,
        &mk(10),
        &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
        RoutineId::Named(2),
        About::Nothing,
        (),
    )
    .unwrap();
    assert_eq!(wants.look(), Some(LookTarget::Point(V::ZERO)));
    assert_eq!(wants.activity(), Some(ActivityId(1)));
    act_character(
        &set,
        &mk(11),
        &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
    );
    assert!(cursor.is_running(), "main did not end when side ended");
    assert_eq!(wants.look(), None, "side's look given back when side ended");
    assert_eq!(wants.activity(), Some(ActivityId(1)));
    act_character(
        &set,
        &mk(12),
        &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
    );
    act_character(
        &set,
        &mk(13),
        &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
    );
    assert!(!cursor.is_running());
    assert_eq!(outbox.ended[0].ending, Ending::Succeeded);
}

#[test]
fn depth_four_is_admitted_and_depth_five_is_refused_with_name_and_depth() {
    fn nest(depth: usize) -> Step {
        let mut step = Step::new(
            "leaf",
            StepKind::Wait {
                duration: Arg::Value(1),
            },
        );
        for _ in 1..depth {
            step = Step::new(
                "sub",
                StepKind::SubRoutine {
                    steps: vec![step],
                    repeat: Repeat::Times(1),
                },
            );
        }
        step
    }

    let mut set: RoutineSet = RoutineSet::new();
    set.declare(Routine::named(1, "four_deep", vec![nest(4)]))
        .expect("depth 4 must be admitted");
    let err = set
        .declare(Routine::named(2, "five_deep", vec![nest(5)]))
        .expect_err("depth 5 must be refused");
    assert_eq!(
        err,
        RoutineError::TooDeep {
            name: "five_deep",
            depth: 5,
        }
    );
    let msg = err.to_string();
    assert!(msg.contains("five_deep"), "{msg}");
    assert!(msg.contains('5'), "{msg}");
}
