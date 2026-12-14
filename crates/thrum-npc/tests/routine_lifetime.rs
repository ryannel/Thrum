//! WP10.11: Exit activity (exact ticks, stop steering, second choice change does not shorten),
//! Repeat::Forever (waits for next think after failure), Gone (fail vs succeed_when_gone),
//! Events in entity order across 1 and many workers, RoutineEnded events, Named routines, and
//! holding an option that has a routine.

use thrum_npc::{
    About, ActInput, ActOutbox, ActState, ActivityId, Arg, Cadence, CharacterWants, Choice,
    Commitment, Cursor, Curve, CustomStepCtx, Doing, Ending, Entity, FailReason, GoTarget, Mind,
    OptionId, Repeat, RouteStatus, Routine, RoutineId, RoutineSet, Scoring, Spots, SteeringWant,
    Step, StepKind, StepOutcome, ThinkCounter, Want, act_character, settle_act_pass, start_routine,
    think_with_routine,
};
use thrum_sim3d::Vector3 as V;

use crate::support::n;

fn dt() -> thrum_core::profile::Number {
    thrum_core::profile::Number::ONE / n(10)
}

#[test]
fn exit_activity_holds_stop_for_exact_ticks_and_second_choice_does_not_shorten() {
    let mut set: RoutineSet = RoutineSet::new();
    set.declare(Routine::for_option(
        OptionId(0),
        "sit",
        vec![
            Step::new(
                "sitting",
                StepKind::Wait {
                    duration: Arg::Value(5),
                },
            )
            .with_exit(ActivityId(77), 3),
            Step::new(
                "after_sit",
                StepKind::ActivityFor {
                    activity: Arg::Value(ActivityId(88)),
                    duration: Arg::Value(5),
                },
            ),
        ],
    ))
    .unwrap();
    set.declare(Routine::for_option(
        OptionId(1),
        "walk",
        vec![Step::new(
            "walking",
            StepKind::ActivityFor {
                activity: Arg::Value(ActivityId(11)),
                duration: Arg::Value(5),
            },
        )],
    ))
    .unwrap();
    set.declare(Routine::for_option(
        OptionId(2),
        "run",
        vec![Step::new(
            "running",
            StepKind::ActivityFor {
                activity: Arg::Value(ActivityId(22)),
                duration: Arg::Value(5),
            },
        )],
    ))
    .unwrap();

    let spots = Spots::new();
    let no_e = |_: Entity| None;
    let mk = |tick| ActInput {
        character: Entity(0),
        position: V::ZERO,
        tick,
        dt: dt(),
        seed: 1,
        route_status: RouteStatus::None,
        spots: &spots,
        world: &(),
        entity_place: &no_e,
    };

    // Case A: normal succession -> exit runs for exact 3 ticks, next step begins on tick after.
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    let mut ob = ActOutbox::default();
    let mut choice = Choice::default();
    choice.hold(OptionId(0), About::Nothing, 1); // Holding an option that has a routine begins it!
    act_character(
        &set,
        &mk(1),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob).with_choice(&mut choice),
    );
    assert_eq!(cur.running_routine(), Some(RoutineId::Option(OptionId(0))));

    // Wait(5): runs ticks 1..5, ends on tick 6 -> exit runs ticks 6, 7, 8 (3 ticks), after_sit begins tick 9!
    for t in 2..=5 {
        act_character(
            &set,
            &mk(t),
            &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob).with_choice(&mut choice),
        );
        assert_eq!(w.activity(), None, "not exiting yet at tick {t}");
    }
    for t in 6..=8 {
        act_character(
            &set,
            &mk(t),
            &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob).with_choice(&mut choice),
        );
        assert_eq!(w.activity(), Some(ActivityId(77)), "exit at tick {t}");
        assert_eq!(
            w.steering(),
            Some(SteeringWant::new(Want::Stop)),
            "stop at tick {t}"
        );
    }
    act_character(
        &set,
        &mk(9),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob).with_choice(&mut choice),
    );
    assert_eq!(
        w.activity(),
        Some(ActivityId(88)),
        "after_sit begins tick 9"
    );

    // Case B: interrupted by Option 1 on tick 2, then choice changes AGAIN to Option 2 on tick 3.
    // Exit MUST last 3 ticks (ticks 2, 3, 4) and Option 2's routine begins on tick 5!
    cur = Cursor::new();
    w = CharacterWants::default();
    ob.clear();
    let mut ch = Choice::default();
    ch.hold(OptionId(0), About::Nothing, 1);
    act_character(
        &set,
        &mk(1),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob).with_choice(&mut ch),
    );

    ch.hold(OptionId(1), About::Nothing, 2);
    act_character(
        &set,
        &mk(2),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob).with_choice(&mut ch),
    );
    assert_eq!(w.activity(), Some(ActivityId(77)));

    ch.hold(OptionId(2), About::Nothing, 3);
    act_character(
        &set,
        &mk(3),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob).with_choice(&mut ch),
    );
    assert_eq!(w.activity(), Some(ActivityId(77)), "not shortened");

    act_character(
        &set,
        &mk(4),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob).with_choice(&mut ch),
    );
    assert_eq!(w.activity(), Some(ActivityId(77)), "third exit tick");

    act_character(
        &set,
        &mk(5),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob).with_choice(&mut ch),
    );
    assert_eq!(cur.running_routine(), Some(RoutineId::Option(OptionId(2))));
    assert_eq!(w.activity(), Some(ActivityId(22)));
}

#[test]
fn repeat_forever_waits_for_next_think_after_failure_and_records_it() {
    fn fail_once(
        ctx: &mut CustomStepCtx<'_, (), u32, (), ()>,
        _s: &mut (),
        _dt: u64,
    ) -> StepOutcome {
        *ctx.character_data += 1;
        if *ctx.character_data == 2 {
            StepOutcome::Failed(FailReason::Game(1))
        } else {
            StepOutcome::Succeeded
        }
    }

    let mut set: RoutineSet<(), u32, (), (), ()> = RoutineSet::new();
    set.declare(Routine::for_option(
        OptionId(0),
        "patrol",
        vec![Step::new(
            "round",
            StepKind::SubRoutine {
                steps: vec![
                    Step::new(
                        "pause",
                        StepKind::Wait {
                            duration: Arg::Value(1),
                        },
                    ),
                    Step::new(
                        "check",
                        StepKind::Custom {
                            run: fail_once,
                            end: None,
                        },
                    ),
                ],
                repeat: Repeat::Forever,
            },
        )],
    ))
    .unwrap();

    let mind = Mind {
        cadence: Cadence::every(10).unwrap(),
        commitment: Commitment {
            bonus: n(0),
            stay: 0,
        },
        events: &[],
    };
    let mut counter = ThinkCounter::default();
    let mut choice = counter.join(0);
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    let mut doing = Doing::default();
    let mut scoring = Scoring::default();
    let mut ob = ActOutbox::default();
    let mut calls = 0_u32;
    let spots = Spots::new();
    let no_e = |_: Entity| None;

    // Tick 0: Option 0 wins.
    think_with_routine(
        Entity(0),
        (&mut choice, &mut cur),
        0,
        &mind,
        &mut scoring,
        |_, s| {
            let _ = s.score(OptionId(0)).by("a", n(1), Curve::plain());
        },
        None,
    );
    for t in 0..=11 {
        if t > 0 {
            think_with_routine(
                Entity(0),
                (&mut choice, &mut cur),
                t,
                &mind,
                &mut scoring,
                |_, s| {
                    let _ = s.score(OptionId(0)).by("a", n(1), Curve::plain());
                },
                None,
            );
        }
        let inp = ActInput {
            character: Entity(0),
            position: V::ZERO,
            tick: t,
            dt: dt(),
            seed: 1,
            route_status: RouteStatus::None,
            spots: &spots,
            world: &(),
            entity_place: &no_e,
        };
        act_character(
            &set,
            &inp,
            &mut ActState::new(&mut cur, &mut w, &mut calls, &mut ob)
                .with_choice(&mut choice)
                .with_doing(Some(&mut doing)),
        );
        if (2..10).contains(&t) {
            // Failed on tick 2 -> must NOT run again until tick 10 (next think)!
            assert_eq!(calls, 2, "must wait for next think at tick {t}");
        }
    }
    assert!(calls >= 3, "resumed after tick 10 think: calls={calls}");
    assert!(
        doing
            .recent_routines
            .iter()
            .any(|r| r.ending == Ending::Failed(FailReason::Game(1))),
        "failure in record: {:?}",
        doing.recent_routines
    );
}

#[test]
fn gone_target_fails_or_succeeds_and_events_arrive_in_entity_order() {
    fn emit_from_custom(
        ctx: &mut CustomStepCtx<'_, (), (), (), u32>,
        _s: &mut (),
        _dt: u64,
    ) -> StepOutcome {
        ctx.send_event(100 + ctx.view().character.0);
        StepOutcome::Succeeded
    }

    let mut set: RoutineSet<(), (), (), (), u32> = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "chase_fail",
        vec![Step::new(
            "go",
            StepKind::GoTo {
                target: GoTarget::Entity(Entity(99)),
                arrival: n(1),
                pace: None,
                filter: None,
                succeed_when_gone: false,
            },
        )],
    ))
    .unwrap();
    set.declare(Routine::named(
        2,
        "chase_succeed",
        vec![Step::new(
            "go",
            StepKind::GoTo {
                target: GoTarget::Entity(Entity(99)),
                arrival: n(1),
                pace: None,
                filter: None,
                succeed_when_gone: true,
            },
        )],
    ))
    .unwrap();
    set.declare(Routine::named(
        3,
        "send_both",
        vec![
            Step::new(
                "custom_ev",
                StepKind::Custom {
                    run: emit_from_custom,
                    end: None,
                },
            ),
            Step::new(
                "step_ev",
                StepKind::SendEvent {
                    make: |view| Some(200 + view.character.0),
                },
            ),
        ],
    ))
    .unwrap();

    let spots = Spots::new();
    let gone = |_: Entity| None;

    // Gone -> Failed(Gone) vs Succeeded.
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    let mut ob = ActOutbox::default();
    let inp = ActInput {
        character: Entity(1),
        position: V::ZERO,
        tick: 1,
        dt: dt(),
        seed: 1,
        route_status: RouteStatus::None,
        spots: &spots,
        world: &(),
        entity_place: &gone,
    };
    start_routine(
        &set,
        &inp,
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
        RoutineId::Named(1),
        About::Nothing,
        (),
    )
    .unwrap();
    assert_eq!(ob.ended[0].ending, Ending::Failed(FailReason::Gone));

    ob.clear();
    start_routine(
        &set,
        &inp,
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
        RoutineId::Named(2),
        About::Nothing,
        (),
    )
    .unwrap();
    assert_eq!(ob.ended[0].ending, Ending::Succeeded);

    // Events in entity order regardless of worker processing order (reverse vs forward).
    let run_events = |reverse: bool| -> (Vec<(Entity, u32)>, Vec<Entity>) {
        let mut s = Spots::new();
        let mut merged = ActOutbox::default();
        let mut ce = Vec::new();
        let order: Vec<u32> = if reverse { vec![2, 1] } else { vec![1, 2] };
        for id in order {
            let mut c = Cursor::new();
            let mut cw = CharacterWants::default();
            let mut wo = ActOutbox::default();
            let inp_i = crate::support::act_input(
                Entity(id),
                V::ZERO,
                1,
                RouteStatus::None,
                &s,
                &(),
                &crate::support::no_entity,
            );
            start_routine(
                &set,
                &inp_i,
                &mut ActState::new(&mut c, &mut cw, &mut (), &mut wo),
                RoutineId::Named(3),
                About::Nothing,
                (),
            )
            .unwrap();
            merged.append(&mut wo);
        }
        settle_act_pass(&set, &mut s, &mut merged, &mut ce, |_, _| {});
        (
            merged.step_events,
            merged.ended.iter().map(|e| e.character).collect(),
        )
    };
    let fwd = run_events(false);
    let rev = run_events(true);
    assert_eq!(fwd, rev);
    assert_eq!(
        fwd.0,
        vec![
            (Entity(1), 101),
            (Entity(1), 201),
            (Entity(2), 102),
            (Entity(2), 202),
        ]
    );
    assert_eq!(fwd.1, vec![Entity(1), Entity(2)]);
}
