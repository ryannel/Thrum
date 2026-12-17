//! WP11.4: Overlays: own cadence/bonus/stay, never ends main routine or marks main to think,
//! disallowed steps refused, second overlay refused, 3-level resolution for look/gesture/reach,
//! world state cursor, and record printed under main choice.

use thrum_core::profile::{Number as N, StateDecode, StateReader};
use thrum_npc::{
    ActOutbox, ActState, ActivityId, Arg, Cadence, CharacterOverlay, CharacterWants, Choice,
    ClaimTarget, Commitment, Cursor, Curve, CustomStepCtx, Doing, Empty, Entity, EntityTarget,
    GestureId, GoTarget, LookTarget, Mind, Names, OptionId, Overlay, ReachTarget, RouteStatus,
    Routine, RoutineError, RoutineNames, RoutineSet, Scoring, Spots, StanceId, Step, StepKind,
    StepOutcome, Want, Why, act_character, act_overlay, default_entity_label, think_overlay,
    think_with_routine, why_and_doing_with_overlay_lines,
};

use crate::support::{act_input, encode_bytes, n, no_entity, v};

fn custom_overlay_step(
    _ctx: &mut CustomStepCtx<'_, (), (), Empty, ()>,
    _state: &mut Empty,
    _ticks: u64,
) -> StepOutcome {
    StepOutcome::Succeeded
}

#[test]
fn overlay_validation_refuses_disallowed_steps_and_admits_allowed_ones_and_refuses_second_overlay()
{
    type TestStep = Step<(), (), Empty, Empty, ()>;
    let mut set: RoutineSet<(), (), Empty, Empty, ()> = RoutineSet::new();

    // Every disallowed step kind / modifier is refused, naming routine and step.
    let bad_cases: Vec<(&'static str, TestStep)> = vec![
        (
            "bad_goto",
            Step::new(
                "walk",
                StepKind::GoTo {
                    target: GoTarget::Point(v(1, 0, 0)),
                    arrival: n(1),
                    pace: None,
                    filter: None,
                    succeed_when_gone: false,
                },
            ),
        ),
        (
            "bad_claim",
            Step::new(
                "claim",
                StepKind::ClaimSpot {
                    target: ClaimTarget::AboutSpot,
                    keep: false,
                },
            ),
        ),
        (
            "bad_pickup",
            Step::new(
                "pickup",
                StepKind::PickUp {
                    target: EntityTarget::Entity(Entity(10)),
                    arrival: n(1),
                    pace: None,
                    filter: None,
                },
            ),
        ),
        (
            "bad_activity",
            Step::new(
                "act",
                StepKind::ActivityFor {
                    activity: Arg::Value(ActivityId(0)),
                    duration: Arg::Value(5),
                },
            ),
        ),
        (
            "bad_stance",
            Step::new(
                "crouch",
                StepKind::Stance {
                    stance: Arg::Value(StanceId(0)),
                    duration: Some(Arg::Value(5)),
                },
            ),
        ),
        (
            "bad_steer",
            Step::new(
                "steer",
                StepKind::Steer {
                    want: Want::Stop,
                    pace: None,
                    until: |_| true,
                },
            ),
        ),
        (
            "bad_hold_choice",
            Step::new(
                "wait_hold",
                StepKind::Wait {
                    duration: Arg::Value(2),
                },
            )
            .holding_choice(),
        ),
    ];

    for (idx, (rname, step)) in bad_cases.into_iter().enumerate() {
        let sname = step.name;
        let err = set
            .declare_overlay(Routine::for_option(
                OptionId(u16::try_from(idx).expect("option")),
                rname,
                vec![step],
            ))
            .expect_err("disallowed overlay step must be refused");
        assert_eq!(
            err,
            RoutineError::DisallowedInOverlay {
                routine: rname,
                step: sname,
            }
        );
    }

    // Allowed steps: look, gesture, reach, noise, send event, wait, custom.
    let ok = Routine::for_option(
        OptionId(0),
        "glance_all",
        vec![
            Step::new(
                "look",
                StepKind::Look {
                    target: Arg::Value(LookTarget::Entity(Entity(9))),
                    duration: Some(Arg::Value(2)),
                },
            ),
            Step::new(
                "wave",
                StepKind::Gesture {
                    gesture: Arg::Value(GestureId(1)),
                    duration: Some(Arg::Value(2)),
                },
            ),
            Step::new(
                "reach",
                StepKind::Reach {
                    target: Arg::Value(ReachTarget::Point(v(1, 1, 0))),
                    duration: Some(Arg::Value(2)),
                },
            ),
            Step::new(
                "call",
                StepKind::Noise {
                    kind: 1,
                    radius: n(10),
                    tell_target: false,
                },
            ),
            Step::new("ping", StepKind::SendEvent { make: |_| Some(()) }),
            Step::new(
                "pause",
                StepKind::Wait {
                    duration: Arg::Value(1),
                },
            ),
            Step::new(
                "custom",
                StepKind::Custom {
                    run: custom_overlay_step,
                    end: None,
                },
            ),
        ],
    );
    assert!(set.declare_overlay(ok).is_ok());

    // Second overlay on one character is refused.
    let mut slot: CharacterOverlay<(), ()> = CharacterOverlay::new();
    slot.attach(Overlay::new()).expect("first overlay ok");
    assert_eq!(
        slot.attach(Overlay::new()),
        Err(RoutineError::SecondOverlay)
    );
}

type MainSet = RoutineSet<(), (), (), (), ()>;
type OverlaySet = RoutineSet<(), (), Empty, Empty, ()>;

fn build_overlay_fixture_sets() -> (MainSet, OverlaySet) {
    let mut main_set: RoutineSet<(), (), (), (), ()> = RoutineSet::new();
    main_set
        .declare(Routine::for_option(
            OptionId(0),
            "Work",
            vec![Step::new(
                "look_main",
                StepKind::Alongside {
                    main: Box::new(Step::new(
                        "main_look",
                        StepKind::Look {
                            target: Arg::Value(LookTarget::Point(v(2, 0, 0))),
                            duration: Some(Arg::Value(4)),
                        },
                    )),
                    side: Box::new(Step::new(
                        "main_gesture_reach",
                        StepKind::Alongside {
                            main: Box::new(Step::new(
                                "main_gesture",
                                StepKind::Gesture {
                                    gesture: Arg::Value(GestureId(1)),
                                    duration: Some(Arg::Value(4)),
                                },
                            )),
                            side: Box::new(Step::new(
                                "main_reach",
                                StepKind::Reach {
                                    target: Arg::Value(ReachTarget::Point(v(2, 1, 0))),
                                    duration: Some(Arg::Value(4)),
                                },
                            )),
                        },
                    )),
                },
            )],
        ))
        .expect("main routine");

    let mut ov_set: RoutineSet<(), (), Empty, Empty, ()> = RoutineSet::new();
    ov_set
        .declare_overlay(Routine::for_option(
            OptionId(0),
            "Glance",
            vec![Step::new(
                "glance_all",
                StepKind::Alongside {
                    main: Box::new(Step::new(
                        "ov_look",
                        StepKind::Look {
                            target: Arg::Value(LookTarget::Point(v(9, 0, 0))),
                            duration: Some(Arg::Value(2)),
                        },
                    )),
                    side: Box::new(Step::new(
                        "ov_gesture_reach",
                        StepKind::Alongside {
                            main: Box::new(Step::new(
                                "ov_gesture",
                                StepKind::Gesture {
                                    gesture: Arg::Value(GestureId(2)),
                                    duration: Some(Arg::Value(2)),
                                },
                            )),
                            side: Box::new(Step::new(
                                "ov_reach",
                                StepKind::Reach {
                                    target: Arg::Value(ReachTarget::Point(v(9, 1, 0))),
                                    duration: Some(Arg::Value(2)),
                                },
                            )),
                        },
                    )),
                },
            )],
        ))
        .expect("overlay routine");
    ov_set
        .declare_overlay(Routine::for_option(
            OptionId(1),
            "Idle",
            vec![Step::new(
                "wait",
                StepKind::Wait {
                    duration: Arg::Value(10),
                },
            )],
        ))
        .expect("overlay idle");
    (main_set, ov_set)
}

#[test]
fn overlay_runs_beside_main_with_three_level_look_gesture_reach_and_record() {
    let (main_set, ov_set) = build_overlay_fixture_sets();

    let spots = Spots::new();
    let main_mind = Mind {
        cadence: Cadence::every(5).expect("cadence"),
        commitment: Commitment {
            bonus: N::ONE / n(5),
            stay: 10,
        },
        events: &[],
    };
    let ov_mind = Mind {
        cadence: Cadence::every(1).expect("cadence"),
        commitment: Commitment {
            bonus: N::ONE / n(10),
            stay: 1,
        },
        events: &[],
    };

    let mut main_choice = Choice {
        wake: Some(thrum_npc::Wake::Event(0)),
        ..Choice::default()
    };
    let mut main_cursor = Cursor::new();
    let mut overlay: Overlay<Empty, Empty> = Overlay::new();
    let mut wants = CharacterWants::default();

    // Rule layer values written before act pass.
    let rule_look = LookTarget::Point(v(1, 0, 0));
    let rule_gesture = GestureId(0);
    let rule_reach = ReachTarget::Point(v(1, 1, 0));
    wants.write_look(Some(rule_look));
    wants.write_gesture(Some(rule_gesture));
    wants.write_reach(Some(rule_reach));

    let mut scoring = Scoring::default();
    let mut main_why = Why::default();
    let mut ov_why = Why::default();
    let mut main_doing = Doing::default();
    let mut ov_doing = Doing::default();
    let mut outbox = ActOutbox::default();

    // Tick 1: both main ("Work") and overlay ("Glance") start -> overlay wins all three!
    think_with_routine(
        Entity(1),
        (&mut main_choice, &mut main_cursor),
        1,
        &main_mind,
        &mut scoring,
        |_, s| {
            let _ = s.score(OptionId(0)).by("duty", N::ONE, Curve::plain());
        },
        Some(&mut main_why),
    );
    think_overlay(
        Entity(1),
        &mut overlay,
        1,
        &ov_mind,
        &mut scoring,
        |_, s| {
            let _ = s.score(OptionId(0)).by("passerby", N::ONE, Curve::plain());
        },
        Some(&mut ov_why),
    );
    {
        let mut d = ();
        let inp = act_input(
            Entity(1),
            v(0, 0, 0),
            1,
            RouteStatus::None,
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut main_cursor, &mut wants, &mut d, &mut outbox)
            .with_choice(&mut main_choice)
            .with_doing(Some(&mut main_doing));
        act_character(&main_set, &inp, &mut st);
        act_overlay(
            &ov_set,
            &inp,
            &mut overlay,
            &mut wants,
            (&mut d, &mut outbox, Some(&mut ov_doing)),
        );
    }

    assert_eq!(wants.look(), Some(LookTarget::Point(v(9, 0, 0))));
    assert_eq!(wants.gesture(), Some(GestureId(2)));
    assert_eq!(wants.reach(), Some(ReachTarget::Point(v(9, 1, 0))));

    // Overlay cursor is world state (encodes and decodes).
    let enc = encode_bytes(&overlay);
    let mut reader = StateReader::new(&enc, 1 << 16).expect("reader");
    let dec = Overlay::<Empty, Empty>::decode(&mut reader).expect("decode overlay");
    assert_eq!(dec, overlay);

    // Record shows overlay scores and routine under main choice's.
    let main_names = Names {
        options: &["Work"],
        about: &|_| String::new(),
    };
    let ov_names = Names {
        options: &["Glance", "Idle"],
        about: &|_| String::new(),
    };
    let rnames = RoutineNames {
        activities: &[],
        fail_reasons: &[],
        spot: &|_| String::new(),
        entity: &default_entity_label,
    };
    let lines = why_and_doing_with_overlay_lines(
        (Some(&main_why), Some(&main_doing), &main_names, &rnames),
        (Some(&ov_why), Some(&ov_doing), &ov_names, &rnames),
    );
    let joined = lines.join("\n");
    assert!(joined.contains("Work"), "{joined}");
    assert!(joined.contains("Overlay:"), "{joined}");
    assert!(joined.contains("Glance"), "{joined}");

    // Tick 3: overlay step ends (duration 2, started tick 1 -> ends tick 3) & overlay switches to Idle;
    // main routine is NOT ended and NOT marked to think, and look/gesture/reach fall back to main step!
    think_overlay(
        Entity(1),
        &mut overlay,
        3,
        &ov_mind,
        &mut scoring,
        |_, s| {
            let _ = s.score(OptionId(1)).by("calm", N::ONE, Curve::plain());
        },
        None,
    );
    assert!(
        main_choice.wake.is_none(),
        "overlay change must not mark main to think"
    );
    {
        let mut d = ();
        let inp = act_input(
            Entity(1),
            v(0, 0, 0),
            3,
            RouteStatus::None,
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut main_cursor, &mut wants, &mut d, &mut outbox)
            .with_choice(&mut main_choice);
        act_character(&main_set, &inp, &mut st);
        act_overlay(
            &ov_set,
            &inp,
            &mut overlay,
            &mut wants,
            (&mut d, &mut outbox, None),
        );
    }
    assert!(main_cursor.is_running(), "main routine keeps running");
    assert_eq!(wants.look(), Some(LookTarget::Point(v(2, 0, 0))));
    assert_eq!(wants.gesture(), Some(GestureId(1)));
    assert_eq!(wants.reach(), Some(ReachTarget::Point(v(2, 1, 0))));

    // Tick 5: main step ends (duration 4, started tick 1 -> ends tick 5) -> falls back to rule layer!
    {
        let mut d = ();
        let inp = act_input(
            Entity(1),
            v(0, 0, 0),
            5,
            RouteStatus::None,
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut main_cursor, &mut wants, &mut d, &mut outbox)
            .with_choice(&mut main_choice);
        act_character(&main_set, &inp, &mut st);
        act_overlay(
            &ov_set,
            &inp,
            &mut overlay,
            &mut wants,
            (&mut d, &mut outbox, None),
        );
    }
    assert!(!main_cursor.is_running());
    assert_eq!(wants.look(), Some(rule_look));
    assert_eq!(wants.gesture(), Some(rule_gesture));
    assert_eq!(wants.reach(), Some(rule_reach));
}
