//! WP10.12: Fixed contract for routine endings: RoutineEnded payload for Entity/Spot/Point,
//! despawn ending, second interrupt exit activity, and start refusal when a step holds choice.

use thrum_npc::{
    About, ActInput, ActOutbox, ActState, ActivityId, Arg, CharacterWants, ClaimTarget, Cursor,
    CustomStepCtx, Ending, Entity, FailReason, OptionId, Owner, Pose, RouteStatus, Routine,
    RoutineId, RoutineSet, Spot, SpotRef, SpotTag, Spots, StartRefused, Step, StepKind,
    StepOutcome, act_character, despawn_character, finish_character_claim, settle_act_pass,
    start_routine,
};
use thrum_sim3d::Vector3 as V;

use crate::support::n;

const DRINK: SpotTag = SpotTag::bit(0);

fn dt() -> thrum_core::profile::Number {
    thrum_core::profile::Number::ONE / n(10)
}

fn stay_running(
    _ctx: &mut CustomStepCtx<'_, (), Vec<Ending>, (), ()>,
    _s: &mut (),
    _dt: u64,
) -> StepOutcome {
    StepOutcome::Running
}

#[test]
fn routine_ended_carries_target_place_and_held_spot_for_entity_spot_and_point() {
    let mut set: RoutineSet = RoutineSet::new();
    set.declare(Routine::for_option(
        OptionId(0),
        "work",
        vec![
            Step::new(
                "claim",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(DRINK),
                        radius: n(20),
                        least: n(0),
                        owner: None,
                        refuse: None,
                    },
                    keep: false,
                },
            ),
            Step::new(
                "wait",
                StepKind::Wait {
                    duration: Arg::Value(5),
                },
            )
            .with_time_limit(1),
        ],
    ))
    .unwrap();

    let mut spots = Spots::new();
    spots
        .place(
            Owner::Piece(1),
            Pose::at(V::ZERO),
            &[Spot::at(V::new(n(3), n(0), n(4)), DRINK)],
        )
        .unwrap();
    let s0 = SpotRef {
        owner: Owner::Piece(1),
        index: 0,
    };
    let entity_pos = |e: Entity| (e == Entity(50)).then_some(V::new(n(7), n(0), n(8)));

    for (about, expected_place) in [
        (About::Entity(Entity(50)), Some(V::new(n(7), n(0), n(8)))),
        (About::Spot(s0), Some(V::new(n(3), n(0), n(4)))),
        (
            About::Point {
                order: 0,
                place: V::new(n(9), n(0), n(1)),
            },
            Some(V::new(n(9), n(0), n(1))),
        ),
    ] {
        let mut cur = Cursor::new();
        let mut w = CharacterWants::default();
        let mut ob = ActOutbox::default();
        let mut ce = Vec::new();
        start_routine(
            &set,
            &crate::support::act_input(
                Entity(1),
                V::ZERO,
                1,
                RouteStatus::None,
                &spots,
                &(),
                &entity_pos,
            ),
            &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
            RoutineId::Option(OptionId(0)),
            about,
            (),
        )
        .unwrap();
        settle_act_pass(&set, &mut spots, &mut ob, &mut ce, |s, ob| {
            finish_character_claim(
                &set,
                &crate::support::act_input(
                    Entity(1),
                    V::ZERO,
                    1,
                    RouteStatus::None,
                    s,
                    &(),
                    &entity_pos,
                ),
                &mut ActState::new(&mut cur, &mut w, &mut (), ob),
            );
        });
        for t in 2..=3 {
            act_character(
                &set,
                &crate::support::act_input(
                    Entity(1),
                    V::ZERO,
                    t,
                    RouteStatus::None,
                    &spots,
                    &(),
                    &entity_pos,
                ),
                &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
            );
            settle_act_pass(&set, &mut spots, &mut ob, &mut ce, |_, _| {});
        }
        assert_eq!(ob.ended.len(), 1);
        let ev = ob.ended[0];
        assert_eq!(ev.character, Entity(1));
        assert_eq!(ev.routine, RoutineId::Option(OptionId(0)));
        assert_eq!(ev.ending, Ending::TimedOut);
        assert_eq!(ev.step, Some("wait"));
        assert_eq!(ev.about, about);
        assert_eq!(ev.about_place, expected_place);
        assert_eq!(ev.held_spot, Some(s0));
        assert_eq!(spots.holder(s0), None, "spot freed on routine end");
    }
}

#[test]
fn despawn_interrupts_running_routine_frees_spot_calls_ending_once_and_idle_sends_none() {
    let mut set: RoutineSet<(), Vec<Ending>, (), (), ()> = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "hold_and_run",
        vec![
            Step::new(
                "claim",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(DRINK),
                        radius: n(10),
                        least: n(0),
                        owner: None,
                        refuse: None,
                    },
                    keep: false,
                },
            ),
            Step::new(
                "custom",
                StepKind::Custom {
                    run: stay_running,
                    end: Some(|ctx, ending, ()| ctx.character_data.push(ending)),
                },
            ),
        ],
    ))
    .unwrap();

    let mut spots = Spots::new();
    spots
        .place(
            Owner::Piece(1),
            Pose::at(V::ZERO),
            &[Spot::at(V::ZERO, DRINK)],
        )
        .unwrap();
    let s0 = SpotRef {
        owner: Owner::Piece(1),
        index: 0,
    };
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    let mut endings = Vec::new();
    let mut ob = ActOutbox::default();
    let mut ce = Vec::new();
    start_routine(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            1,
            RouteStatus::None,
            &spots,
            &(),
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cur, &mut w, &mut endings, &mut ob),
        RoutineId::Named(1),
        About::Nothing,
        (),
    )
    .unwrap();
    settle_act_pass(&set, &mut spots, &mut ob, &mut ce, |s, ob| {
        finish_character_claim(
            &set,
            &crate::support::act_input(
                Entity(1),
                V::ZERO,
                1,
                RouteStatus::None,
                s,
                &(),
                &crate::support::no_entity,
            ),
            &mut ActState::new(&mut cur, &mut w, &mut endings, ob),
        );
    });
    assert_eq!(spots.holder(s0), Some(Entity(1)));

    // Despawn character 1 in the middle of the routine.
    let spots_snap = spots.clone();
    despawn_character(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            2,
            RouteStatus::None,
            &spots_snap,
            &(),
            &crate::support::no_entity,
        ),
        &mut spots,
        &mut ActState::new(&mut cur, &mut w, &mut endings, &mut ob),
    );
    assert_eq!(spots.holder(s0), None);
    assert_eq!(endings, vec![Ending::Interrupted]);
    assert_eq!(ob.ended.len(), 1);
    assert_eq!(ob.ended[0].ending, Ending::Interrupted);
    assert_eq!(ob.ended[0].held_spot, Some(s0));

    // Character 2 despawns with no routine -> sends NO event!
    ob.clear();
    let mut idle_cur = Cursor::new();
    let mut idle_w = CharacterWants::default();
    let mut idle_endings = Vec::new();
    despawn_character(
        &set,
        &crate::support::act_input(
            Entity(2),
            V::ZERO,
            2,
            RouteStatus::None,
            &spots_snap,
            &(),
            &crate::support::no_entity,
        ),
        &mut spots,
        &mut ActState::new(&mut idle_cur, &mut idle_w, &mut idle_endings, &mut ob),
    );
    assert_eq!(ob.ended, vec![]);
}

#[test]
fn second_interrupt_exit_and_start_refused_when_step_holds_choice() {
    let mut set: RoutineSet = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "rest",
        vec![
            Step::new(
                "bed_down",
                StepKind::Wait {
                    duration: Arg::Value(3),
                },
            )
            .with_exit(ActivityId(10), 4)
            .with_interrupt_exit(ActivityId(20), 2),
        ],
    ))
    .unwrap();
    set.declare(Routine::named(
        2,
        "locked",
        vec![
            Step::new(
                "mid_jump",
                StepKind::Wait {
                    duration: Arg::Value(5),
                },
            )
            .holding_choice(),
        ],
    ))
    .unwrap();
    set.declare(Routine::named(
        3,
        "interruptor",
        vec![Step::new(
            "wait",
            StepKind::Wait {
                duration: Arg::Value(1),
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

    // Normal ending (Succeeded) uses first exit: ActivityId(10) for 4 ticks.
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    let mut ob = ActOutbox::default();
    start_routine(
        &set,
        &mk(1),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
        RoutineId::Named(1),
        About::Nothing,
        (),
    )
    .unwrap();
    for t in 2..=4 {
        act_character(
            &set,
            &mk(t),
            &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
        );
    }
    // Ended on tick 4 -> exit ticks 4, 5, 6, 7.
    assert_eq!(w.activity(), Some(ActivityId(10)));
    for t in 5..=7 {
        act_character(
            &set,
            &mk(t),
            &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
        );
        assert_eq!(w.activity(), Some(ActivityId(10)));
    }
    act_character(
        &set,
        &mk(8),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
    );
    assert_eq!(w.activity(), None);

    // Interrupted ending uses second exit: ActivityId(20) for 2 ticks!
    cur = Cursor::new();
    w = CharacterWants::default();
    ob.clear();
    start_routine(
        &set,
        &mk(10),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
        RoutineId::Named(1),
        About::Nothing,
        (),
    )
    .unwrap();
    start_routine(
        &set,
        &mk(11),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
        RoutineId::Named(3),
        About::Nothing,
        (),
    )
    .unwrap();
    assert_eq!(w.activity(), Some(ActivityId(20)));
    act_character(
        &set,
        &mk(12),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
    );
    assert_eq!(w.activity(), Some(ActivityId(20)));
    act_character(
        &set,
        &mk(13),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
    );
    assert_eq!(cur.running_routine(), Some(RoutineId::Named(3)));

    // Start refused when running step holds choice, leaving running routine untouched.
    cur = Cursor::new();
    w = CharacterWants::default();
    ob.clear();
    start_routine(
        &set,
        &mk(20),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
        RoutineId::Named(2),
        About::Nothing,
        (),
    )
    .unwrap();
    let err = start_routine(
        &set,
        &mk(21),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
        RoutineId::Named(3),
        About::Nothing,
        (),
    )
    .expect_err("must refuse while step holds choice");
    assert_eq!(err, StartRefused::StepHoldsChoice);
    assert_eq!(cur.running_routine(), Some(RoutineId::Named(2)));
    let _ = FailReason::NoWay;
}
