//! WP10.2: The four forms of nesting (sequence, subroutine with repeats, first-that-can,
//! alongside) and the maximum nesting depth of four.

use thrum_npc::{
    About, ActInput, ActOutbox, ActState, ActivityId, Arg, CharacterWants, ClaimTarget, Cursor,
    CustomStepCtx, Doing, Ending, Entity, FailReason, GestureId, GoTarget, LookTarget, Owner, Pose,
    Repeat, RouteStatus, Routine, RoutineError, RoutineId, RoutineSet, Spot, SpotRef, SpotTag,
    Spots, Step, StepKind, StepOutcome, act_character, finish_character_claim, settle_act_pass,
    start_routine,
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
    .expect("declare routine");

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
    .expect("declare routine");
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
    .expect("declare routine");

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
    .expect("declare routine");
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
    .expect("declare routine");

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
    .expect("declare routine");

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
    .expect("declare routine");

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

fn build_alongside_nested_set(
    look_a: LookTarget,
    look_b: LookTarget,
    look_c: LookTarget,
    drink_tag: SpotTag,
) -> RoutineSet {
    fn always_fail(
        _ctx: &mut CustomStepCtx<'_, (), (), (), ()>,
        _state: &mut (),
        _ticks_since: u64,
    ) -> StepOutcome {
        StepOutcome::Failed(FailReason::NoWay)
    }

    let mut set: RoutineSet = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "side_sub",
        vec![Step::new(
            "along",
            StepKind::Alongside {
                main: Box::new(Step::new(
                    "wait_main",
                    StepKind::Wait {
                        duration: Arg::Value(4),
                    },
                )),
                side: Box::new(Step::new(
                    "look_seq",
                    StepKind::SubRoutine {
                        steps: vec![
                            Step::new(
                                "look_a",
                                StepKind::Look {
                                    target: Arg::Value(look_a),
                                    duration: Some(Arg::Value(1)),
                                },
                            ),
                            Step::new(
                                "look_b",
                                StepKind::Look {
                                    target: Arg::Value(look_b),
                                    duration: Some(Arg::Value(3)),
                                },
                            ),
                        ],
                        repeat: Repeat::Times(1),
                    },
                )),
            },
        )],
    ))
    .expect("declare routine");
    set.declare(Routine::named(
        2,
        "side_ftc",
        vec![Step::new(
            "along",
            StepKind::Alongside {
                main: Box::new(Step::new(
                    "wait_main",
                    StepKind::Wait {
                        duration: Arg::Value(2),
                    },
                )),
                side: Box::new(Step::new(
                    "pick",
                    StepKind::FirstThatCan {
                        alternatives: vec![
                            Step::new(
                                "fail_first",
                                StepKind::Custom {
                                    run: always_fail,
                                    end: None,
                                },
                            ),
                            Step::new(
                                "look_c",
                                StepKind::Look {
                                    target: Arg::Value(look_c),
                                    duration: None,
                                },
                            ),
                        ],
                    },
                )),
            },
        )],
    ))
    .expect("declare routine");
    set.declare(Routine::named(
        3,
        "nested_along",
        vec![Step::new(
            "outer",
            StepKind::Alongside {
                main: Box::new(Step::new(
                    "wait_outer",
                    StepKind::Wait {
                        duration: Arg::Value(2),
                    },
                )),
                side: Box::new(Step::new(
                    "inner",
                    StepKind::Alongside {
                        main: Box::new(Step::new(
                            "look_inner",
                            StepKind::Look {
                                target: Arg::Value(look_a),
                                duration: None,
                            },
                        )),
                        side: Box::new(Step::new(
                            "gest_inner",
                            StepKind::Gesture {
                                gesture: Arg::Value(GestureId(9)),
                                duration: None,
                            },
                        )),
                    },
                )),
            },
        )],
    ))
    .expect("declare routine");
    set.declare(Routine::named(
        4,
        "side_claim",
        vec![Step::new(
            "along",
            StepKind::Alongside {
                main: Box::new(Step::new(
                    "wait_main",
                    StepKind::Wait {
                        duration: Arg::Value(2),
                    },
                )),
                side: Box::new(Step::new(
                    "hold_spot",
                    StepKind::SubRoutine {
                        steps: vec![
                            Step::new(
                                "claim",
                                StepKind::ClaimSpot {
                                    target: ClaimTarget::Nearest {
                                        tag: Arg::Value(drink_tag),
                                        radius: n(20),
                                        least: n(0),
                                        owner: None,
                                        refuse: None,
                                    },
                                    keep: false,
                                },
                            ),
                            Step::new(
                                "stay",
                                StepKind::Wait {
                                    duration: Arg::Value(10),
                                },
                            ),
                        ],
                        repeat: Repeat::Times(1),
                    },
                )),
            },
        )],
    ))
    .expect("declare routine");
    set.declare(Routine::named(
        5,
        "side_goto",
        vec![Step::new(
            "along",
            StepKind::Alongside {
                main: Box::new(Step::new(
                    "wait_main",
                    StepKind::Wait {
                        duration: Arg::Value(2),
                    },
                )),
                side: Box::new(Step::new(
                    "walk",
                    StepKind::GoTo {
                        target: GoTarget::Point(V::new(n(10), n(0), n(0))),
                        arrival: n(1),
                        pace: None,
                        filter: None,
                        succeed_when_gone: false,
                    },
                )),
            },
        )],
    ))
    .expect("declare routine");
    set
}

fn run_alongside_tick(
    set: &RoutineSet,
    spots: &mut Spots,
    cur: &mut Cursor,
    w: &mut CharacterWants,
    tick: u64,
    start: Option<RoutineId>,
) {
    let mut ob = ActOutbox::default();
    let mut ce = Vec::new();
    let inp = crate::support::act_input(
        Entity(1),
        V::ZERO,
        tick,
        RouteStatus::None,
        spots,
        &(),
        &crate::support::no_entity,
    );
    if let Some(rid) = start {
        start_routine(
            set,
            &inp,
            &mut ActState::new(cur, w, &mut (), &mut ob),
            rid,
            About::Nothing,
            (),
        )
        .expect("start_routine");
    }
    act_character(set, &inp, &mut ActState::new(cur, w, &mut (), &mut ob));
    settle_act_pass(set, spots, &mut ob, &mut ce, |s, ob| {
        let inp_s = crate::support::act_input(
            Entity(1),
            V::ZERO,
            tick,
            RouteStatus::None,
            s,
            &(),
            &crate::support::no_entity,
        );
        finish_character_claim(set, &inp_s, &mut ActState::new(cur, w, &mut (), ob));
    });
}

#[test]
fn alongside_runs_nested_subroutine_first_that_can_alongside_and_spot_move_sides() {
    let look_a = LookTarget::Point(V::new(n(1), n(0), n(0)));
    let look_b = LookTarget::Point(V::new(n(0), n(0), n(1)));
    let look_c = LookTarget::Point(V::new(n(-1), n(0), n(0)));
    let drink_tag = SpotTag::bit(0);
    let set = build_alongside_nested_set(look_a, look_b, look_c, drink_tag);

    let mut spots = Spots::new();
    spots
        .place(
            Owner::Piece(1),
            Pose::at(V::ZERO),
            &[Spot::at(V::new(n(2), n(0), n(0)), drink_tag)],
        )
        .unwrap();
    let s1 = SpotRef {
        owner: Owner::Piece(1),
        index: 0,
    };

    // 1. SubRoutine of two Look steps on side.
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    let mut looks = Vec::new();
    for tick in 1..=4 {
        run_alongside_tick(
            &set,
            &mut spots,
            &mut cur,
            &mut w,
            tick,
            (tick == 1).then_some(RoutineId::Named(1)),
        );
        looks.push(w.look());
    }
    assert_eq!(looks[0], Some(look_a));
    assert_eq!(looks[1], Some(look_b));
    assert_eq!(looks[2], Some(look_b));

    // 2. FirstThatCan on side.
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    run_alongside_tick(
        &set,
        &mut spots,
        &mut cur,
        &mut w,
        1,
        Some(RoutineId::Named(2)),
    );
    assert_eq!(w.look(), Some(look_c));

    // 3. Nested Alongside inside side.
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    run_alongside_tick(
        &set,
        &mut spots,
        &mut cur,
        &mut w,
        1,
        Some(RoutineId::Named(3)),
    );
    assert_eq!(w.look(), Some(look_a));
    assert_eq!(w.gesture(), Some(GestureId(9)));
    for tick in 2..=3 {
        run_alongside_tick(&set, &mut spots, &mut cur, &mut w, tick, None);
    }
    assert_eq!(w.look(), None);
    assert_eq!(w.gesture(), None);

    // 4. ClaimSpot inside side claims s1 on tick 1 and releases it when main ends on tick 3.
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    for tick in 1..=3 {
        run_alongside_tick(
            &set,
            &mut spots,
            &mut cur,
            &mut w,
            tick,
            (tick == 1).then_some(RoutineId::Named(4)),
        );
        if tick == 1 || tick == 2 {
            assert_eq!(spots.holder(s1), Some(Entity(1)), "tick {tick}");
        } else {
            assert_eq!(spots.holder(s1), None, "spot must be freed when main ends");
        }
    }

    // 5. GoTo on side sets steering and route wants and clears them on main end.
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    run_alongside_tick(
        &set,
        &mut spots,
        &mut cur,
        &mut w,
        1,
        Some(RoutineId::Named(5)),
    );
    assert!(w.steering().is_some());
    assert!(w.route().is_some());
    for tick in 2..=3 {
        run_alongside_tick(&set, &mut spots, &mut cur, &mut w, tick, None);
    }
    assert_eq!(w.steering(), None);
    assert_eq!(w.route(), None);
}

#[derive(Default)]
struct SideLog {
    calls: u32,
}

fn build_side_lifecycle_set(look_a: LookTarget) -> RoutineSet<(), SideLog, (), ()> {
    fn fail_once_then_look(
        ctx: &mut CustomStepCtx<'_, (), SideLog, (), ()>,
        _state: &mut (),
        _ticks_since: u64,
    ) -> StepOutcome {
        ctx.character_data.calls += 1;
        if ctx.character_data.calls == 1 {
            StepOutcome::Failed(FailReason::NoWay)
        } else {
            ctx.set_look(LookTarget::Point(V::new(n(9), n(0), n(0))));
            StepOutcome::Running
        }
    }

    let mut set: RoutineSet<(), SideLog, (), ()> = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "side_timed_sub",
        vec![Step::new(
            "along",
            StepKind::Alongside {
                main: Box::new(Step::new(
                    "wait_main",
                    StepKind::Wait {
                        duration: Arg::Value(5),
                    },
                )),
                side: Box::new(
                    Step::new(
                        "timed_sub",
                        StepKind::SubRoutine {
                            steps: vec![Step::new(
                                "inner_look",
                                StepKind::Look {
                                    target: Arg::Value(look_a),
                                    duration: Some(Arg::Value(10)),
                                },
                            )],
                            repeat: Repeat::Times(1),
                        },
                    )
                    .with_time_limit(1),
                ),
            },
        )],
    ))
    .expect("declare side_timed_sub");
    set.declare(Routine::named(
        2,
        "side_forever",
        vec![Step::new(
            "along",
            StepKind::Alongside {
                main: Box::new(Step::new(
                    "wait_main",
                    StepKind::Wait {
                        duration: Arg::Value(5),
                    },
                )),
                side: Box::new(Step::new(
                    "loop_side",
                    StepKind::SubRoutine {
                        steps: vec![Step::new(
                            "try_look",
                            StepKind::Custom {
                                run: fail_once_then_look,
                                end: None,
                            },
                        )],
                        repeat: Repeat::Forever,
                    },
                )),
            },
        )],
    ))
    .expect("declare side_forever");
    set.declare(Routine::named(
        3,
        "side_goto_stale",
        vec![Step::new(
            "along",
            StepKind::Alongside {
                main: Box::new(Step::new(
                    "wait_main",
                    StepKind::Wait {
                        duration: Arg::Value(4),
                    },
                )),
                side: Box::new(Step::new(
                    "side_go",
                    StepKind::GoTo {
                        target: GoTarget::Point(V::new(n(10), n(0), n(0))),
                        arrival: n(1),
                        pace: None,
                        filter: None,
                        succeed_when_gone: false,
                    },
                )),
            },
        )],
    ))
    .expect("declare side_goto_stale");
    set.declare(Routine::named(
        4,
        "side_goto_missing_spot",
        vec![Step::new(
            "along",
            StepKind::Alongside {
                main: Box::new(Step::new(
                    "wait_main",
                    StepKind::Wait {
                        duration: Arg::Value(3),
                    },
                )),
                side: Box::new(Step::new(
                    "go_missing",
                    StepKind::GoTo {
                        target: GoTarget::HeldSpot,
                        arrival: n(1),
                        pace: None,
                        filter: None,
                        succeed_when_gone: false,
                    },
                )),
            },
        )],
    ))
    .expect("declare side_goto_missing_spot");
    set
}

#[test]
fn alongside_side_container_timeout_repeat_forever_and_first_tick_goto_no_way() {
    let look_a = LookTarget::Point(V::new(n(1), n(0), n(0)));
    let set = build_side_lifecycle_set(look_a);
    let spots = Spots::new();

    // B4: timed_sub times out on tick 3 (elapsed = 2 > 1), clearing wants.look().
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    let mut log = SideLog::default();
    let mut ob = ActOutbox::default();
    for tick in 1..=4 {
        let inp = crate::support::act_input(
            Entity(1),
            V::ZERO,
            tick,
            RouteStatus::None,
            &spots,
            &(),
            &crate::support::no_entity,
        );
        if tick == 1 {
            start_routine(
                &set,
                &inp,
                &mut ActState::new(&mut cur, &mut w, &mut log, &mut ob),
                RoutineId::Named(1),
                About::Nothing,
                (),
            )
            .unwrap();
        }
        act_character(
            &set,
            &inp,
            &mut ActState::new(&mut cur, &mut w, &mut log, &mut ob),
        );
        if tick <= 2 {
            assert_eq!(w.look(), Some(look_a), "B4 tick {tick}");
        } else {
            assert_eq!(w.look(), None, "B4 timed_sub must time out by tick {tick}");
        }
    }

    // B5: Repeat::Forever on side waits until last_think_tick > fail_tick, then restarts.
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    let mut log = SideLog::default();
    let mut ob = ActOutbox::default();
    for tick in 1..=3 {
        if tick == 3 {
            cur.last_think_tick = 3;
        }
        let inp = crate::support::act_input(
            Entity(1),
            V::ZERO,
            tick,
            RouteStatus::None,
            &spots,
            &(),
            &crate::support::no_entity,
        );
        if tick == 1 {
            start_routine(
                &set,
                &inp,
                &mut ActState::new(&mut cur, &mut w, &mut log, &mut ob),
                RoutineId::Named(2),
                About::Nothing,
                (),
            )
            .unwrap();
        }
        act_character(
            &set,
            &inp,
            &mut ActState::new(&mut cur, &mut w, &mut log, &mut ob),
        );
        if tick <= 2 {
            assert_eq!(log.calls, 1, "B5 waits for next think on tick {tick}");
            assert_eq!(w.look(), None);
        } else {
            assert_eq!(log.calls, 2, "B5 restarts after think on tick 3");
            assert_eq!(w.look(), Some(LookTarget::Point(V::new(n(9), n(0), n(0)))));
        }
    }

    // B6: First-tick GoTo on side ignores stale RouteStatus::NoWay, then fails on tick 2.
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    let mut log = SideLog::default();
    let mut ob = ActOutbox::default();
    let inp1 = crate::support::act_input(
        Entity(1),
        V::ZERO,
        1,
        RouteStatus::NoWay,
        &spots,
        &(),
        &crate::support::no_entity,
    );
    start_routine(
        &set,
        &inp1,
        &mut ActState::new(&mut cur, &mut w, &mut log, &mut ob),
        RoutineId::Named(3),
        About::Nothing,
        (),
    )
    .unwrap();
    assert!(
        w.route().is_some(),
        "B6 first-tick GoTo on side must ignore stale NoWay"
    );
    let inp2 = crate::support::act_input(
        Entity(1),
        V::ZERO,
        2,
        RouteStatus::NoWay,
        &spots,
        &(),
        &crate::support::no_entity,
    );
    act_character(
        &set,
        &inp2,
        &mut ActState::new(&mut cur, &mut w, &mut log, &mut ob),
    );
    assert_eq!(w.route(), None, "B6 tick 2 NoWay ends GoTo on side");

    // B6b: GoTo(HeldSpot) with no held spot fails with SpotLost (not Gone).
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    let mut log = SideLog::default();
    let mut ob = ActOutbox::default();
    let mut doing = Doing::default();
    let inp1 = crate::support::act_input(
        Entity(1),
        V::ZERO,
        1,
        RouteStatus::None,
        &spots,
        &(),
        &crate::support::no_entity,
    );
    start_routine(
        &set,
        &inp1,
        &mut ActState::new(&mut cur, &mut w, &mut log, &mut ob).with_doing(Some(&mut doing)),
        RoutineId::Named(4),
        About::Nothing,
        (),
    )
    .unwrap();
    assert!(
        doing
            .recent_steps
            .iter()
            .any(|r| r.name == "go_missing" && r.ending == Ending::Failed(FailReason::SpotLost)),
        "expected SpotLost in Doing: {:?}",
        doing.recent_steps
    );
}
