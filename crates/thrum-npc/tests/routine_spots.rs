//! WP10.10: Smart object spots inside routines: claim-and-go, no spot, spot lost, release on
//! leave or routine end, subroutine spot release, second claim releases first, kept spots,
//! AboutSpot, and narrowed finds.

use thrum_npc::{
    About, ActInput, ActOutbox, ActState, Arg, CharacterWants, ClaimEnd, ClaimTarget, Cursor,
    Ending, Entity, FailReason, Owner, Pose, Repeat, RouteStatus, Routine, RoutineId, RoutineSet,
    Spot, SpotRef, SpotTag, Spots, Step, StepKind, StepView, act_character, finish_character_claim,
    settle_act_pass, start_routine,
};
use thrum_sim3d::Vector3 as V;

use crate::support::n;

const DRINK: SpotTag = SpotTag::bit(0);

fn dt() -> thrum_core::profile::Number {
    thrum_core::profile::Number::ONE / n(10)
}

fn step_one<Ctx, Char, State, Val, Evt>(
    set: &RoutineSet<Ctx, Char, State, Val, Evt>,
    spots: &mut Spots,
    character: Entity,
    pos: V,
    tick: u64,
    cursor: &mut Cursor<State, Val>,
    wants: &mut CharacterWants,
    char_data: &mut Char,
    ctx: &Ctx,
    outbox: &mut ActOutbox<Evt>,
) where
    State: Default,
    Val: Default,
{
    let mut claim_ended = Vec::new();
    let no_e = |_: Entity| None;
    let input = ActInput {
        character,
        position: pos,
        tick,
        dt: dt(),
        seed: 1,
        route_status: RouteStatus::None,
        spots,
        world: ctx,
        entity_place: &no_e,
    };
    act_character(
        set,
        &input,
        &mut ActState::new(cursor, wants, char_data, outbox),
    );
    settle_act_pass(set, spots, outbox, &mut claim_ended, |s, ob| {
        let inp2 = ActInput {
            character,
            position: pos,
            tick,
            dt: dt(),
            seed: 1,
            route_status: RouteStatus::None,
            spots: s,
            world: ctx,
            entity_place: &no_e,
        };
        finish_character_claim(set, &inp2, &mut ActState::new(cursor, wants, char_data, ob));
    });
}

fn build_spot_set_a() -> RoutineSet {
    let mut set: RoutineSet = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "drink_and_leave",
        vec![
            Step::new(
                "claim_go",
                StepKind::ClaimAndGo {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(DRINK),
                        radius: n(10),
                        least: n(0),
                        owner: None,
                        refuse: None,
                    },
                    arrival: n(1),
                    pace: None,
                    filter: None,
                    keep: false,
                },
            ),
            Step::new(
                "wait",
                StepKind::Wait {
                    duration: Arg::Value(3),
                },
            ),
            Step::new("leave", StepKind::LeaveSpot),
            Step::new(
                "after",
                StepKind::Wait {
                    duration: Arg::Value(2),
                },
            ),
        ],
    ))
    .expect("drink_and_leave");
    set.declare(Routine::named(
        2,
        "drink_no_leave",
        vec![
            Step::new(
                "claim_go",
                StepKind::ClaimAndGo {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(DRINK),
                        radius: n(10),
                        least: n(0),
                        owner: None,
                        refuse: None,
                    },
                    arrival: n(1),
                    pace: None,
                    filter: None,
                    keep: false,
                },
            ),
            Step::new(
                "wait",
                StepKind::Wait {
                    duration: Arg::Value(2),
                },
            ),
        ],
    ))
    .expect("drink_no_leave");
    set.declare(Routine::named(
        3,
        "leave_empty",
        vec![Step::new("leave", StepKind::LeaveSpot)],
    ))
    .expect("leave_empty");
    set
}

#[test]
fn claim_and_go_holds_through_wait_and_frees_on_leave_or_end() {
    let set = build_spot_set_a();

    let mut spots = Spots::new();
    spots
        .place(
            Owner::Piece(1),
            Pose::at(V::ZERO),
            &[Spot::at(V::new(n(5), n(0), n(0)), DRINK)],
        )
        .unwrap();
    let spot0 = SpotRef {
        owner: Owner::Piece(1),
        index: 0,
    };

    let no_e = |_: Entity| None;
    let mut cursor = Cursor::new();
    let mut wants = CharacterWants::default();
    let mut outbox = ActOutbox::default();
    let mut claim_ended = Vec::new();

    // 1. No free spot within radius -> fails with NoSpot.
    let inp_far = ActInput {
        character: Entity(1),
        position: V::new(n(100), n(0), n(0)),
        tick: 1,
        dt: dt(),
        seed: 1,
        route_status: RouteStatus::None,
        spots: &spots,
        world: &(),
        entity_place: &no_e,
    };
    start_routine(
        &set,
        &inp_far,
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox),
        RoutineId::Named(1),
        About::Nothing,
        (),
    )
    .unwrap();
    assert_eq!(outbox.ended[0].ending, Ending::Failed(FailReason::NoSpot));
    assert_eq!(spots.holder(spot0), None);

    // 2. Claim and go -> arrive -> holds through wait -> freed on LeaveSpot tick.
    outbox.clear();
    start_routine(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            2,
            RouteStatus::None,
            &spots,
            &(),
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox),
        RoutineId::Named(1),
        About::Nothing,
        (),
    )
    .unwrap();
    settle_act_pass(&set, &mut spots, &mut outbox, &mut claim_ended, |s, ob| {
        finish_character_claim(
            &set,
            &crate::support::act_input(
                Entity(1),
                V::ZERO,
                2,
                RouteStatus::None,
                s,
                &(),
                &crate::support::no_entity,
            ),
            &mut ActState::new(&mut cursor, &mut wants, &mut (), ob),
        );
    });
    assert_eq!(spots.holder(spot0), Some(Entity(1)));

    // Arrive at tick 3 -> holds through wait ticks 3, 4, 5.
    for t in 3..=5 {
        step_one(
            &set,
            &mut spots,
            Entity(1),
            V::new(n(5), n(0), n(0)),
            t,
            &mut cursor,
            &mut wants,
            &mut (),
            &(),
            &mut outbox,
        );
        assert_eq!(spots.holder(spot0), Some(Entity(1)), "held at tick {t}");
    }
    // Tick 6: wait ends -> LeaveSpot runs and frees spot0 on tick 6!
    step_one(
        &set,
        &mut spots,
        Entity(1),
        V::new(n(5), n(0), n(0)),
        6,
        &mut cursor,
        &mut wants,
        &mut (),
        &(),
        &mut outbox,
    );
    assert_eq!(spots.holder(spot0), None, "spot freed on LeaveSpot tick");
    assert!(cursor.is_running(), "still on 'after' wait step");

    // 3. Routine with no LeaveSpot frees spot on routine end.
    outbox.clear();
    cursor = Cursor::new();
    start_routine(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::new(n(5), n(0), n(0)),
            10,
            RouteStatus::None,
            &spots,
            &(),
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox),
        RoutineId::Named(2),
        About::Nothing,
        (),
    )
    .unwrap();
    settle_act_pass(&set, &mut spots, &mut outbox, &mut claim_ended, |s, ob| {
        finish_character_claim(
            &set,
            &crate::support::act_input(
                Entity(1),
                V::new(n(5), n(0), n(0)),
                10,
                RouteStatus::None,
                s,
                &(),
                &crate::support::no_entity,
            ),
            &mut ActState::new(&mut cursor, &mut wants, &mut (), ob),
        );
    });
    assert_eq!(spots.holder(spot0), Some(Entity(1)));
    step_one(
        &set,
        &mut spots,
        Entity(1),
        V::new(n(5), n(0), n(0)),
        11,
        &mut cursor,
        &mut wants,
        &mut (),
        &(),
        &mut outbox,
    );
    step_one(
        &set,
        &mut spots,
        Entity(1),
        V::new(n(5), n(0), n(0)),
        12,
        &mut cursor,
        &mut wants,
        &mut (),
        &(),
        &mut outbox,
    );
    assert!(!cursor.is_running());
    assert_eq!(spots.holder(spot0), None, "freed when routine ended");
}

#[test]
fn spot_lost_on_close_despawn_evict_and_leave_empty_succeeds() {
    let set = build_spot_set_a();
    let spots = Spots::new();
    let no_e = |_: Entity| None;
    let mut cursor = Cursor::new();
    let mut wants = CharacterWants::default();
    let mut outbox = ActOutbox::default();

    // 4. Spot closed / evicted / owner despawned during wait -> fails with SpotLost.
    for kind in 0..3 {
        let mut spots_case = Spots::new();
        spots_case
            .place(
                Owner::Entity(Entity(99)),
                Pose::at(V::ZERO),
                &[Spot::at(V::ZERO, DRINK)],
            )
            .unwrap();
        let sref = SpotRef {
            owner: Owner::Entity(Entity(99)),
            index: 0,
        };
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
                &spots_case,
                &(),
                &crate::support::no_entity,
            ),
            &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
            RoutineId::Named(2),
            About::Nothing,
            (),
        )
        .unwrap();
        settle_act_pass(&set, &mut spots_case, &mut ob, &mut ce, |s, ob| {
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
                &mut ActState::new(&mut cur, &mut w, &mut (), ob),
            );
        });
        assert_eq!(spots_case.holder(sref), Some(Entity(1)));
        match kind {
            0 => {
                spots_case.close(Owner::Entity(Entity(99)), None, &mut ce);
            }
            1 => {
                spots_case.owner_despawned(Owner::Entity(Entity(99)), &mut ce);
            }
            _ => {
                spots_case.evict(sref, &mut ce);
            }
        }
        ob.clear();
        step_one(
            &set,
            &mut spots_case,
            Entity(1),
            V::ZERO,
            2,
            &mut cur,
            &mut w,
            &mut (),
            &(),
            &mut ob,
        );
        assert!(!cur.is_running(), "kind {kind}");
        assert_eq!(
            ob.ended[0].ending,
            Ending::Failed(FailReason::SpotLost),
            "kind {kind}"
        );
    }

    // 5. LeaveSpot with nothing held succeeds.
    outbox.clear();
    let inp20 = ActInput {
        character: Entity(1),
        position: V::ZERO,
        tick: 20,
        dt: dt(),
        seed: 1,
        route_status: RouteStatus::None,
        spots: &spots,
        world: &(),
        entity_place: &no_e,
    };
    start_routine(
        &set,
        &inp20,
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox),
        RoutineId::Named(3),
        About::Nothing,
        (),
    )
    .unwrap();
    assert!(!cursor.is_running());
    assert_eq!(outbox.ended[0].ending, Ending::Succeeded);
}

fn build_spot_set_b() -> RoutineSet {
    fn refuse_piece_1(_view: &StepView<'_, (), ()>, owner: Owner) -> bool {
        owner == Owner::Piece(1)
    }

    let mut set: RoutineSet = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "sub_spot",
        vec![
            Step::new(
                "sub",
                StepKind::SubRoutine {
                    steps: vec![Step::new(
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
                    )],
                    repeat: Repeat::Times(1),
                },
            ),
            Step::new(
                "after_sub",
                StepKind::Wait {
                    duration: Arg::Value(2),
                },
            ),
        ],
    ))
    .expect("sub_spot");
    set.declare(Routine::named(
        2,
        "two_claims",
        vec![
            Step::new(
                "first",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(DRINK),
                        radius: n(20),
                        least: n(0),
                        owner: Some(Owner::Piece(1)),
                        refuse: None,
                    },
                    keep: false,
                },
            ),
            Step::new(
                "second",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(DRINK),
                        radius: n(20),
                        least: n(0),
                        owner: Some(Owner::Piece(2)),
                        refuse: None,
                    },
                    keep: false,
                },
            ),
            Step::new(
                "hold",
                StepKind::Wait {
                    duration: Arg::Value(5),
                },
            ),
        ],
    ))
    .expect("two_claims");
    set.declare(Routine::named(
        3,
        "keep_spot",
        vec![Step::new(
            "claim_keep",
            StepKind::ClaimSpot {
                target: ClaimTarget::AboutSpot,
                keep: true,
            },
        )],
    ))
    .expect("keep_spot");
    set.declare(Routine::named(
        4,
        "leave_later",
        vec![Step::new("leave", StepKind::LeaveSpot)],
    ))
    .expect("leave_later");
    set.declare(Routine::named(
        5,
        "narrowed",
        vec![
            Step::new(
                "claim",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(DRINK),
                        radius: n(50),
                        least: n(4),
                        owner: None,
                        refuse: Some(refuse_piece_1),
                    },
                    keep: false,
                },
            ),
            Step::new(
                "wait",
                StepKind::Wait {
                    duration: Arg::Value(5),
                },
            ),
        ],
    ))
    .expect("narrowed");
    set
}

#[test]
fn subroutine_spot_and_second_claim_frees_first() {
    let set = build_spot_set_b();

    let mut spots = Spots::new();
    spots
        .place(
            Owner::Piece(1),
            Pose::at(V::ZERO),
            &[Spot::at(V::new(n(1), n(0), n(0)), DRINK)],
        )
        .unwrap();
    spots
        .place(
            Owner::Piece(2),
            Pose::at(V::ZERO),
            &[
                Spot::at(V::new(n(2), n(0), n(0)), DRINK),
                Spot::at(V::new(n(6), n(0), n(0)), DRINK),
            ],
        )
        .unwrap();
    let s1 = SpotRef {
        owner: Owner::Piece(1),
        index: 0,
    };
    let s2_0 = SpotRef {
        owner: Owner::Piece(2),
        index: 0,
    };

    // 1. SubRoutine gives spot back before outer next step.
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
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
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
            &mut ActState::new(&mut cur, &mut w, &mut (), ob),
        );
    });
    assert!(cur.is_running());
    assert_eq!(
        spots.holder(s1),
        None,
        "subroutine released spot before after_sub"
    );

    // 2. Second claim frees the first.
    cur = Cursor::new();
    ob.clear();
    start_routine(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            2,
            RouteStatus::None,
            &spots,
            &(),
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
        RoutineId::Named(2),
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
                2,
                RouteStatus::None,
                s,
                &(),
                &crate::support::no_entity,
            ),
            &mut ActState::new(&mut cur, &mut w, &mut (), ob),
        );
    });
    // Now on second ClaimSpot -> settle again on tick 3.
    step_one(
        &set,
        &mut spots,
        Entity(1),
        V::ZERO,
        3,
        &mut cur,
        &mut w,
        &mut (),
        &(),
        &mut ob,
    );
    assert_eq!(spots.holder(s1), None, "first spot released");
    assert_eq!(spots.holder(s2_0), Some(Entity(1)), "second spot held");
}

#[test]
fn kept_spot_about_spot_and_narrowed_find() {
    let set = build_spot_set_b();
    let mut spots = Spots::new();
    spots
        .place(
            Owner::Piece(1),
            Pose::at(V::ZERO),
            &[Spot::at(V::new(n(1), n(0), n(0)), DRINK)],
        )
        .unwrap();
    spots
        .place(
            Owner::Piece(2),
            Pose::at(V::ZERO),
            &[
                Spot::at(V::new(n(2), n(0), n(0)), DRINK),
                Spot::at(V::new(n(6), n(0), n(0)), DRINK),
            ],
        )
        .unwrap();
    let s2_1 = SpotRef {
        owner: Owner::Piece(2),
        index: 1,
    };
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    let mut ob = ActOutbox::default();
    let mut ce = Vec::new();

    // 3. AboutSpot + kept spot: takes s2_1 even though s1 is nearer; survives routine end; LeaveSpot frees it.
    ob.clear();
    start_routine(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            10,
            RouteStatus::None,
            &spots,
            &(),
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
        RoutineId::Named(3),
        About::Spot(s2_1),
        (),
    )
    .unwrap();
    settle_act_pass(&set, &mut spots, &mut ob, &mut ce, |s, ob| {
        finish_character_claim(
            &set,
            &crate::support::act_input(
                Entity(1),
                V::ZERO,
                10,
                RouteStatus::None,
                s,
                &(),
                &crate::support::no_entity,
            ),
            &mut ActState::new(&mut cur, &mut w, &mut (), ob),
        );
    });
    assert!(!cur.is_running());
    assert_eq!(
        spots.holder(s2_1),
        Some(Entity(1)),
        "kept spot survives routine end"
    );
    // LeaveSpot of a later routine frees the kept spot.
    start_routine(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            11,
            RouteStatus::None,
            &spots,
            &(),
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
        RoutineId::Named(4),
        About::Nothing,
        (),
    )
    .unwrap();
    settle_act_pass(&set, &mut spots, &mut ob, &mut ce, |_, _| {});
    assert_eq!(spots.holder(s2_1), None);

    // Kept spot closed fails no routine and emits ClaimEnded.
    cur = Cursor::new();
    ob.clear();
    ce.clear();
    start_routine(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            12,
            RouteStatus::None,
            &spots,
            &(),
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
        RoutineId::Named(3),
        About::Spot(s2_1),
        (),
    )
    .unwrap();
    settle_act_pass(&set, &mut spots, &mut ob, &mut ce, |s, ob| {
        finish_character_claim(
            &set,
            &crate::support::act_input(
                Entity(1),
                V::ZERO,
                12,
                RouteStatus::None,
                s,
                &(),
                &crate::support::no_entity,
            ),
            &mut ActState::new(&mut cur, &mut w, &mut (), ob),
        );
    });
    spots.close(Owner::Piece(2), None, &mut ce);
    assert!(
        ce.iter()
            .any(|e| e.spot == s2_1 && e.why == ClaimEnd::Closed)
    );
    spots.open(Owner::Piece(2), None);

    // 4. Narrowed find: refuses Piece(1), skips s2_0 (dist 2 < least 4), claims s2_1 (dist 6).
    cur = Cursor::new();
    ob.clear();
    start_routine(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            20,
            RouteStatus::None,
            &spots,
            &(),
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
        RoutineId::Named(5),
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
                20,
                RouteStatus::None,
                s,
                &(),
                &crate::support::no_entity,
            ),
            &mut ActState::new(&mut cur, &mut w, &mut (), ob),
        );
    });
    assert_eq!(spots.holder(s2_1), Some(Entity(1)));
}
