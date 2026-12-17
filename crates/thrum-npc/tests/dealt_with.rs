//! WP12.6: `StepKind::ForgetTarget` ("dealt with") and `RoutineEnded` carrying percept identity
//! and place for both `Succeeded` and `Failed(Lost)`.

use thrum_core::profile::Number as N;
use thrum_npc::{
    About, ActInput, ActOutbox, ActState, Arg, Cadence, CharacterWants, Commitment, Cursor, Empty,
    Ending, Entity, FailReason, GoTarget, Memory, MemoryConfig, Mind, OptionId, PerceptNote,
    RouteStatus, Routine, RoutineSet, Scoring, SenseKind, Spots, Step, StepKind, ThinkCounter,
    Wake, Want, act_character, think_with_routine_and_memory,
};

use crate::support::{dt, v};

const OPT_CHECK: OptionId = OptionId(0);

#[test]
fn forget_target_removes_percept_carries_on_and_succeeds_without_failure() {
    let mut routines = RoutineSet::<(), (), Empty, Empty, ()>::new();
    routines
        .declare(Routine::for_option(
            OPT_CHECK,
            "check disturbance",
            vec![
                Step::new("forget target", StepKind::ForgetTarget),
                Step::new(
                    "go to kept place",
                    StepKind::GoTo {
                        target: GoTarget::About,
                        arrival: N::ONE,
                        pace: None,
                        filter: None,
                        succeed_when_gone: false,
                    },
                ),
            ],
        ))
        .expect("routine");

    let config = MemoryConfig::new(8, 100);
    let mut memory = Memory::new();
    let walker = Entity(10);
    let place = v(6, 0, 0);
    let pid = memory
        .note(
            PerceptNote {
                subject: Some(walker),
                place,
                tick: 1,
                sense: SenseKind::Sight,
                strength: N::ONE,
                think_now: None,
            },
            &config,
            None,
        )
        .unwrap();

    let mind = Mind {
        cadence: Cadence::every(1).expect("cadence"),
        commitment: Commitment {
            bonus: N::ZERO,
            stay: 0,
        },
        events: &[],
    };
    let mut counter = ThinkCounter::default();
    let mut choice = counter.join(0);
    let mut cursor = Cursor::<Empty, Empty>::new();
    let mut wants = CharacterWants::default();
    let mut scoring = Scoring::default();
    let spots = Spots::new();
    let lookup = |_: Entity| Some(v(99, 0, 99)); // walker's true place, must never be used

    // Tick 1: choose OPT_CHECK about pid.
    think_with_routine_and_memory(
        Entity(0),
        &routines,
        (&mut choice, &mut cursor),
        (None, Some(&memory)),
        1,
        &mind,
        &mut scoring,
        |_, s| {
            for p in memory.percepts() {
                let _ = s.score(OPT_CHECK).about(About::from_percept(p));
            }
        },
        None,
    );
    let mut outbox = ActOutbox::default();
    let input = ActInput {
        character: Entity(0),
        position: v(0, 0, 0),
        tick: 1,
        dt: dt(),
        seed: 1,
        route_status: RouteStatus::None,
        spots: &spots,
        world: &(),
        entity_place: &lookup,
    };
    act_character(
        &routines,
        &input,
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
            .with_choice(&mut choice)
            .with_memory(&mut memory),
    );

    // On tick 1, ForgetTarget removed pid from memory, did NOT end as lost, and carried on to
    // step 1 ("go to kept place") heading for `place`!
    assert!(
        memory.by_id(pid).is_none(),
        "percept removed on the tick ForgetTarget ran"
    );
    assert!(cursor.is_running());
    assert_eq!(outbox.ended.len(), 0);
    assert_eq!(cursor.active.as_ref().unwrap().frames[0].step_slot, 1);
    assert_eq!(wants.steering().map(|s| s.want), Some(Want::Seek(place)));

    // Tick 2: arrives at `place` -> routine succeeds!
    outbox.clear();
    act_character(
        &routines,
        &ActInput {
            position: place,
            tick: 2,
            ..input
        },
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
            .with_choice(&mut choice)
            .with_memory(&mut memory),
    );
    assert!(!cursor.is_running());
    assert_eq!(choice.wake, Some(Wake::Done));
    assert!(cursor.last_failure.is_none(), "not marked failed");
    assert_eq!(outbox.ended.len(), 1);
    assert_eq!(outbox.ended[0].ending, Ending::Succeeded);
    assert_eq!(outbox.ended[0].about, About::percept(pid, place));
    assert_eq!(outbox.ended[0].about_place, Some(place));

    // Next scoring is offered no candidate about that percept.
    let mut offered = 0;
    think_with_routine_and_memory(
        Entity(0),
        &routines,
        (&mut choice, &mut cursor),
        (None, Some(&memory)),
        3,
        &mind,
        &mut scoring,
        |view, s| {
            assert!(view.last_failure.is_none());
            for p in memory.percepts() {
                offered += 1;
                let _ = s.score(OPT_CHECK).about(About::from_percept(p));
            }
        },
        None,
    );
    assert_eq!(offered, 0);

    // A percept of the same walker formed afresh afterwards is a new candidate.
    let fresh_id = memory
        .note(
            PerceptNote {
                subject: Some(walker),
                place: v(12, 0, 0),
                tick: 4,
                sense: SenseKind::Sight,
                strength: N::ONE,
                think_now: None,
            },
            &config,
            None,
        )
        .unwrap();
    assert_ne!(fresh_id, pid);
    think_with_routine_and_memory(
        Entity(0),
        &routines,
        (&mut choice, &mut cursor),
        (None, Some(&memory)),
        4,
        &mind,
        &mut scoring,
        |_, s| {
            for p in memory.percepts() {
                let _ = s.score(OPT_CHECK).about(About::from_percept(p));
            }
        },
        None,
    );
    assert!(choice.changed);
    assert_eq!(choice.about.percept_id(), Some(fresh_id));
}

#[test]
fn forget_target_on_entity_and_point_succeeds_and_changes_nothing() {
    let mut routines = RoutineSet::<(), (), Empty, Empty, ()>::new();
    routines
        .declare(Routine::for_option(
            OPT_CHECK,
            "check",
            vec![
                Step::new("forget", StepKind::ForgetTarget),
                Step::new(
                    "done wait",
                    StepKind::Wait {
                        duration: Arg::Value(0),
                    },
                ),
            ],
        ))
        .expect("routine");

    let config = MemoryConfig::new(8, 100);
    let mind = Mind {
        cadence: Cadence::every(1).expect("cadence"),
        commitment: Commitment {
            bonus: N::ZERO,
            stay: 0,
        },
        events: &[],
    };
    let spots = Spots::new();
    let walker = Entity(10);
    let lookup = |e: Entity| (e == walker).then_some(v(4, 0, 0));

    for about in [
        About::Entity(walker),
        About::Point {
            order: 0,
            place: v(4, 0, 0),
        },
    ] {
        let mut memory = Memory::new();
        let pid = memory
            .note(
                PerceptNote {
                    subject: Some(walker),
                    place: v(4, 0, 0),
                    tick: 1,
                    sense: SenseKind::Sight,
                    strength: N::ONE,
                    think_now: None,
                },
                &config,
                None,
            )
            .unwrap();
        let mut counter = ThinkCounter::default();
        let mut choice = counter.join(0);
        let mut cursor = Cursor::<Empty, Empty>::new();
        let mut wants = CharacterWants::default();
        let mut scoring = Scoring::default();
        think_with_routine_and_memory(
            Entity(0),
            &routines,
            (&mut choice, &mut cursor),
            (None, Some(&memory)),
            1,
            &mind,
            &mut scoring,
            |_, s| {
                let _ = s.score(OPT_CHECK).about(about);
            },
            None,
        );
        let mut outbox = ActOutbox::default();
        let input = ActInput {
            character: Entity(0),
            position: v(0, 0, 0),
            tick: 1,
            dt: dt(),
            seed: 1,
            route_status: RouteStatus::None,
            spots: &spots,
            world: &(),
            entity_place: &lookup,
        };
        act_character(
            &routines,
            &input,
            &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
                .with_choice(&mut choice)
                .with_memory(&mut memory),
        );
        assert_eq!(outbox.ended.len(), 1);
        assert_eq!(outbox.ended[0].ending, Ending::Succeeded);
        assert!(
            memory.by_id(pid).is_some(),
            "memory untouched for non-percept target"
        );
    }
}

#[test]
fn routine_ended_carries_percept_identity_and_place_for_succeeded_and_lost() {
    let mut routines = RoutineSet::<(), (), Empty, Empty, ()>::new();
    routines
        .declare(Routine::for_option(
            OPT_CHECK,
            "go",
            vec![Step::new(
                "go",
                StepKind::GoTo {
                    target: GoTarget::About,
                    arrival: N::ONE,
                    pace: None,
                    filter: None,
                    succeed_when_gone: false,
                },
            )],
        ))
        .expect("routine");

    let config = MemoryConfig::new(8, 100);
    let mind = Mind {
        cadence: Cadence::every(1).expect("cadence"),
        commitment: Commitment {
            bonus: N::ZERO,
            stay: 0,
        },
        events: &[],
    };
    let spots = Spots::new();
    let lookup = |_: Entity| None;

    // 1. Succeeded (place-only percept).
    let mut memory = Memory::new();
    let place = v(3, 0, 4);
    let pid = memory
        .note(
            PerceptNote {
                subject: None,
                place,
                tick: 1,
                sense: SenseKind::Noise(1),
                strength: N::ONE,
                think_now: None,
            },
            &config,
            None,
        )
        .unwrap();
    let mut counter = ThinkCounter::default();
    let mut choice = counter.join(0);
    let mut cursor = Cursor::<Empty, Empty>::new();
    let mut wants = CharacterWants::default();
    let mut scoring = Scoring::default();
    think_with_routine_and_memory(
        Entity(0),
        &routines,
        (&mut choice, &mut cursor),
        (None, Some(&memory)),
        1,
        &mind,
        &mut scoring,
        |_, s| {
            let _ = s.score(OPT_CHECK).about(About::percept(pid, place));
        },
        None,
    );
    let mut outbox = ActOutbox::default();
    let input = ActInput {
        character: Entity(0),
        position: place,
        tick: 1,
        dt: dt(),
        seed: 1,
        route_status: RouteStatus::None,
        spots: &spots,
        world: &(),
        entity_place: &lookup,
    };
    act_character(
        &routines,
        &input,
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
            .with_choice(&mut choice)
            .with_memory(&mut memory),
    );
    assert_eq!(outbox.ended.len(), 1);
    assert_eq!(outbox.ended[0].ending, Ending::Succeeded);
    assert_eq!(outbox.ended[0].about.percept_id(), Some(pid));
    assert_eq!(outbox.ended[0].about_place, Some(place));

    // 2. Lost (entity percept with sensed == false on arrival).
    let mut memory2 = Memory::new();
    let place2 = v(5, 0, 2);
    let pid2 = memory2
        .note(
            PerceptNote {
                subject: Some(Entity(7)),
                place: place2,
                tick: 1,
                sense: SenseKind::Sight,
                strength: N::ONE,
                think_now: None,
            },
            &config,
            None,
        )
        .unwrap();
    memory2.mark_not_sensed(Entity(7));
    let mut choice2 = counter.join(0);
    let mut cursor2 = Cursor::<Empty, Empty>::new();
    let mut wants2 = CharacterWants::default();
    think_with_routine_and_memory(
        Entity(1),
        &routines,
        (&mut choice2, &mut cursor2),
        (None, Some(&memory2)),
        1,
        &mind,
        &mut scoring,
        |_, s| {
            let _ = s.score(OPT_CHECK).about(About::percept(pid2, place2));
        },
        None,
    );
    outbox.clear();
    act_character(
        &routines,
        &ActInput {
            character: Entity(1),
            position: place2,
            ..input
        },
        &mut ActState::new(&mut cursor2, &mut wants2, &mut (), &mut outbox)
            .with_choice(&mut choice2)
            .with_memory(&mut memory2),
    );
    assert_eq!(outbox.ended.len(), 1);
    assert_eq!(outbox.ended[0].ending, Ending::Failed(FailReason::Lost));
    assert_eq!(outbox.ended[0].about.percept_id(), Some(pid2));
    assert_eq!(outbox.ended[0].about_place, Some(place2));
}

#[test]
fn forget_target_survives_think_passes_through_remaining_steps() {
    const OPT_IDLE: OptionId = OptionId(1);
    let mut routines = RoutineSet::<(), (), Empty, Empty, ()>::new();
    routines
        .declare(Routine::for_option(
            OPT_CHECK,
            "check disturbance",
            vec![
                Step::new("forget target", StepKind::ForgetTarget),
                Step::new(
                    "go to kept place",
                    StepKind::GoTo {
                        target: GoTarget::About,
                        arrival: N::literal(0.5),
                        pace: None,
                        filter: None,
                        succeed_when_gone: false,
                    },
                ),
                Step::new(
                    "look about",
                    StepKind::Wait {
                        duration: Arg::Value(4),
                    },
                ),
            ],
        ))
        .expect("routine");

    let config = MemoryConfig::new(8, 100);
    let spots = Spots::new();
    let walker = Entity(10);
    let place = v(3, 0, 0);
    let lookup = |_: Entity| Some(v(99, 0, 99));

    for (cadence_n, offer_idle) in [(1, true), (1, false), (2, true), (2, false)] {
        let mut memory = Memory::new();
        let pid = memory
            .note(
                PerceptNote {
                    subject: Some(walker),
                    place,
                    tick: 1,
                    sense: SenseKind::Sight,
                    strength: N::ONE,
                    think_now: None,
                },
                &config,
                None,
            )
            .expect("note");

        let mind = Mind {
            cadence: Cadence::every(cadence_n).expect("cadence"),
            commitment: Commitment {
                bonus: N::ZERO,
                stay: 0,
            },
            events: &[],
        };
        let mut counter = ThinkCounter::default();
        let mut choice = counter.join(0);
        let mut cursor = Cursor::<Empty, Empty>::new();
        let mut wants = CharacterWants::default();
        let mut scoring = Scoring::default();
        let mut pos = v(0, 0, 0);
        let mut ended_at = None;

        for tick in 0..=20 {
            think_with_routine_and_memory(
                Entity(0),
                &routines,
                (&mut choice, &mut cursor),
                (None, Some(&memory)),
                tick,
                &mind,
                &mut scoring,
                |_, s| {
                    if offer_idle {
                        let _ = s.score(OPT_IDLE).by(
                            "idle",
                            N::literal(0.2),
                            thrum_npc::Curve::plain(),
                        );
                    }
                    for p in memory.percepts() {
                        let _ = s.score(OPT_CHECK).about(About::from_percept(p)).by(
                            "check",
                            N::literal(0.8),
                            thrum_npc::Curve::plain(),
                        );
                    }
                },
                None,
            );

            let mut outbox = ActOutbox::default();
            let input = ActInput {
                character: Entity(0),
                position: pos,
                tick,
                dt: dt(),
                seed: tick,
                route_status: RouteStatus::None,
                spots: &spots,
                world: &(),
                entity_place: &lookup,
            };
            act_character(
                &routines,
                &input,
                &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
                    .with_choice(&mut choice)
                    .with_memory(&mut memory),
            );

            if tick == 0 {
                assert!(
                    memory.by_id(pid).is_none(),
                    "percept must be removed on tick 0"
                );
            }

            if !outbox.ended.is_empty() {
                assert_eq!(outbox.ended.len(), 1);
                assert_eq!(
                    outbox.ended[0].ending,
                    Ending::Succeeded,
                    "cadence={cadence_n} offer_idle={offer_idle}: must finish without interrupt"
                );
                assert_eq!(outbox.ended[0].about, About::percept(pid, place));
                assert_eq!(outbox.ended[0].about_place, Some(place));
                assert_eq!(choice.wake, Some(Wake::Done));
                assert!(cursor.last_failure.is_none());
                ended_at = Some(tick);
                break;
            }

            if let Some(st) = wants.steering() {
                assert_eq!(
                    st.want,
                    Want::Seek(place),
                    "must steer to kept place, never true place"
                );
                pos.x = pos.x + N::literal(0.5);
            }
        }

        let finish_tick = ended_at.expect("routine must finish within 20 ticks");
        assert!(
            (pos - place).length() <= N::literal(0.5),
            "must have arrived at kept place before succeeding"
        );

        // Next scoring after completion offers no candidate for the forgotten percept.
        let mut percept_candidates = 0;
        think_with_routine_and_memory(
            Entity(0),
            &routines,
            (&mut choice, &mut cursor),
            (None, Some(&memory)),
            finish_tick + 1,
            &mind,
            &mut scoring,
            |view, s| {
                assert!(view.last_failure.is_none());
                if offer_idle {
                    let _ =
                        s.score(OPT_IDLE)
                            .by("idle", N::literal(0.2), thrum_npc::Curve::plain());
                }
                for p in memory.percepts() {
                    percept_candidates += 1;
                    let _ = s.score(OPT_CHECK).about(About::from_percept(p)).by(
                        "check",
                        N::literal(0.8),
                        thrum_npc::Curve::plain(),
                    );
                }
            },
            None,
        );
        assert_eq!(percept_candidates, 0);
        if offer_idle {
            assert_eq!(choice.option, Some(OPT_IDLE));
        } else {
            assert_eq!(choice.option, None);
        }
    }
}
