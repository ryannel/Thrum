//! WP10.3: Routines joined to scored choice: start on win, done on succeed, failure reported to
//! next scoring, interruption by better score or event, holding choice by step or rule-started
//! routine, and options without routines unchanged.

use thrum_npc::{
    About, ActInput, ActOutbox, ActState, ActivityId, Arg, Cadence, CharacterWants, Commitment,
    Cursor, Curve, Ending, Entity, FailReason, Mind, OptionId, Reason, RouteStatus, Routine,
    RoutineFailure, RoutineId, RoutineSet, Scoring, Spots, Step, StepKind, ThinkCounter, Why,
    act_character, start_routine, think_with_routine,
};
use thrum_sim3d::Vector3 as V;

use crate::support::n;

const OPT_DRINK: OptionId = OptionId(0);
const OPT_SEARCH: OptionId = OptionId(1);
const OPT_GRAZE: OptionId = OptionId(2); // No routine!

fn dt() -> thrum_core::profile::Number {
    thrum_core::profile::Number::ONE / n(10)
}

#[test]
fn routine_starts_on_win_marks_done_on_success_and_reports_failure_to_next_scoring() {
    let mut set: RoutineSet = RoutineSet::new();
    set.declare(Routine::for_option(
        OPT_DRINK,
        "drink",
        vec![Step::new(
            "sip",
            StepKind::ActivityFor {
                activity: Arg::Value(ActivityId(1)),
                duration: Arg::Value(2),
            },
        )],
    ))
    .unwrap();
    set.declare(Routine::for_option(
        OPT_SEARCH,
        "search",
        vec![
            Step::new(
                "wait_long",
                StepKind::Wait {
                    duration: Arg::Value(10),
                },
            )
            .with_time_limit(1),
        ],
    ))
    .unwrap();

    let mind = Mind {
        cadence: Cadence::every(5).unwrap(),
        commitment: Commitment {
            bonus: n(1) / n(2),
            stay: 20,
        },
        events: &["alarm"],
    };
    let mut counter = ThinkCounter::default();
    let mut choice = counter.join(0);
    let mut cursor = Cursor::new();
    let mut wants = CharacterWants::default();
    let mut scoring = Scoring::default();
    let mut outbox = ActOutbox::default();
    let mut why = Why::default();
    let spots = Spots::new();
    let no_e = |_: Entity| None;

    // Tick 0: OPT_DRINK wins with target Point(5,0,0).
    let drink_point = About::Point {
        order: 0,
        place: V::new(n(5), n(0), n(0)),
    };
    assert!(think_with_routine(
        Entity(0),
        (&mut choice, &mut cursor),
        0,
        &mind,
        &mut scoring,
        |_, s| {
            let _ =
                s.score(OPT_DRINK)
                    .about(drink_point)
                    .by("thirst", n(8) / n(10), Curve::plain());
            let _ = s
                .score(OPT_GRAZE)
                .by("hunger", n(4) / n(10), Curve::plain());
        },
        Some(&mut why)
    ));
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
    act_character(
        &set,
        &mk(0),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox).with_choice(&mut choice),
    );
    assert_eq!(cursor.running_routine(), Some(RoutineId::Option(OPT_DRINK)));
    assert_eq!(cursor.active.as_ref().unwrap().about, drink_point);
    assert_eq!(wants.activity(), Some(ActivityId(1)));

    // Tick 1..=2: drink finishes at tick 2 -> choice.done(), no bonus/stay on tick 3!
    act_character(
        &set,
        &mk(1),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox).with_choice(&mut choice),
    );
    act_character(
        &set,
        &mk(2),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox).with_choice(&mut choice),
    );
    assert!(!cursor.is_running());

    // Tick 3 (inside stay=20!): because OPT_DRINK succeeded, next scoring applies NO bonus and NO stay.
    assert!(think_with_routine(
        Entity(0),
        (&mut choice, &mut cursor),
        3,
        &mind,
        &mut scoring,
        |view, s| {
            assert_eq!(view.last_failure, None);
            let _ = s
                .score(OPT_DRINK)
                .by("thirst", n(5) / n(10), Curve::plain());
            let _ = s
                .score(OPT_SEARCH)
                .by("alert", n(6) / n(10), Curve::plain());
        },
        Some(&mut why)
    ));
    assert_eq!(choice.option, Some(OPT_SEARCH));
    assert_eq!(why.reason, Some(Reason::Done));

    // Tick 3..=5: OPT_SEARCH times out on tick 5 (limit 1 -> tick 3 started, tick 4 elapsed 1, tick 5 elapsed 2 > 1).
    for t in 3..=5 {
        act_character(
            &set,
            &mk(t),
            &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
                .with_choice(&mut choice),
        );
    }
    assert!(!cursor.is_running());

    // Tick 6: next scoring is told the failed option, step, and reason (timed out).
    let mut seen_failure: Option<RoutineFailure> = None;
    assert!(think_with_routine(
        Entity(0),
        (&mut choice, &mut cursor),
        6,
        &mind,
        &mut scoring,
        |view, s| {
            seen_failure = view.last_failure;
            let _ = s
                .score(OPT_GRAZE)
                .by("hunger", n(5) / n(10), Curve::plain());
        },
        Some(&mut why)
    ));
    let failure = seen_failure.expect("next scoring must see the time-out");
    assert_eq!(failure.option, OPT_SEARCH);
    assert_eq!(set.step_name(failure.step_index), "wait_long");
    assert!(failure.timed_out);
    assert_eq!(failure.reason, None);
    // Option without a routine (OPT_GRAZE) leaves cursor idle.
    act_character(
        &set,
        &mk(6),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox).with_choice(&mut choice),
    );
    assert!(!cursor.is_running());
    assert_eq!(choice.option, Some(OPT_GRAZE));
}

#[test]
fn event_interrupts_routine_step_hold_blocks_change_and_rule_start_holds_choice() {
    let mut set: RoutineSet = RoutineSet::new();
    set.declare(Routine::for_option(
        OPT_DRINK,
        "drink",
        vec![Step::new(
            "sip",
            StepKind::Wait {
                duration: Arg::Value(50),
            },
        )],
    ))
    .unwrap();
    set.declare(Routine::for_option(
        OPT_SEARCH,
        "search",
        vec![
            Step::new(
                "locked_step",
                StepKind::Wait {
                    duration: Arg::Value(2),
                },
            )
            .holding_choice(),
            Step::new(
                "free_step",
                StepKind::Wait {
                    duration: Arg::Value(50),
                },
            ),
        ],
    ))
    .unwrap();
    set.declare(Routine::named(
        7,
        "scripted",
        vec![Step::new(
            "act",
            StepKind::Wait {
                duration: Arg::Value(2),
            },
        )],
    ))
    .unwrap();

    let mind = Mind {
        cadence: Cadence::every(1).unwrap(),
        commitment: Commitment {
            bonus: n(1) / n(10),
            stay: 20,
        },
        events: &["alarm"],
    };
    let mut counter = ThinkCounter::default();
    let mut choice = counter.join(0);
    let mut cursor = Cursor::new();
    let mut wants = CharacterWants::default();
    let mut scoring = Scoring::default();
    let mut outbox = ActOutbox::default();
    let mut why = Why::default();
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

    // Tick 0: OPT_DRINK wins and begins.
    think_with_routine(
        Entity(0),
        (&mut choice, &mut cursor),
        0,
        &mind,
        &mut scoring,
        |_, s| {
            let _ = s.score(OPT_DRINK).by("a", n(8) / n(10), Curve::plain());
        },
        None,
    );
    act_character(
        &set,
        &mk(0),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox).with_choice(&mut choice),
    );
    assert_eq!(cursor.running_routine(), Some(RoutineId::Option(OPT_DRINK)));

    // Tick 1: alarm wakes character -> OPT_SEARCH wins -> OPT_DRINK interrupted, OPT_SEARCH starts!
    choice.think_now(0);
    think_with_routine(
        Entity(0),
        (&mut choice, &mut cursor),
        1,
        &mind,
        &mut scoring,
        |_, s| {
            let _ = s.score(OPT_DRINK).by("a", n(2) / n(10), Curve::plain());
            let _ = s.score(OPT_SEARCH).by("b", n(9) / n(10), Curve::plain());
        },
        None,
    );
    act_character(
        &set,
        &mk(1),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox).with_choice(&mut choice),
    );
    assert_eq!(outbox.ended.len(), 1);
    assert_eq!(outbox.ended[0].ending, Ending::Interrupted);
    assert_eq!(
        cursor.running_routine(),
        Some(RoutineId::Option(OPT_SEARCH))
    );
    assert!(cursor.holds_choice(), "locked_step holds the choice");

    // Tick 2: while locked_step runs, even an alarm cannot change the choice!
    choice.think_now(0);
    think_with_routine(
        Entity(0),
        (&mut choice, &mut cursor),
        2,
        &mind,
        &mut scoring,
        |_, s| {
            let _ = s.score(OPT_DRINK).by("a", n(1), Curve::plain());
        },
        Some(&mut why),
    );
    assert_eq!(why.reason, Some(Reason::HeldByStep));
    assert_eq!(choice.option, Some(OPT_SEARCH));
    act_character(
        &set,
        &mk(2),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox).with_choice(&mut choice),
    );

    // Tick 3: locked_step finishes -> free_step runs -> holds_choice() is false.
    act_character(
        &set,
        &mk(3),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox).with_choice(&mut choice),
    );
    assert!(!cursor.holds_choice());

    // Rule starts named routine 7 -> interrupts OPT_SEARCH and holds choice until it ends!
    outbox.clear();
    start_routine(
        &set,
        &mk(4),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox).with_choice(&mut choice),
        RoutineId::Named(7),
        About::Nothing,
        (),
    )
    .unwrap();
    assert_eq!(outbox.ended[0].routine, RoutineId::Option(OPT_SEARCH));
    assert_eq!(outbox.ended[0].ending, Ending::Interrupted);
    assert!(cursor.holds_choice());

    // Tick 5: still held by rule-started routine.
    think_with_routine(
        Entity(0),
        (&mut choice, &mut cursor),
        5,
        &mind,
        &mut scoring,
        |_, _| panic!("must not score while rule-started routine holds choice"),
        Some(&mut why),
    );
    assert_eq!(why.reason, Some(Reason::Held));
    act_character(
        &set,
        &mk(5),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox).with_choice(&mut choice),
    );

    // Tick 6: rule-started routine ends -> lets go of choice!
    act_character(
        &set,
        &mk(6),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox).with_choice(&mut choice),
    );
    assert!(!cursor.is_running());
    assert!(!cursor.holds_choice());
    let _ = FailReason::NoWay;
}
