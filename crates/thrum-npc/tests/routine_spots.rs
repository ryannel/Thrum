//! WP10.10: Smart object spots inside routines: claim-and-go, no spot, spot lost, release on
//! leave or routine end, subroutine spot release, second claim releases first, kept spots,
//! AboutSpot, and narrowed finds.

use thrum_npc::{
    About, ActInput, ActOutbox, ActState, Arg, CharacterWants, ClaimEnd, ClaimTarget, Cursor,
    CustomStepCtx, Ending, Entity, FailReason, GoTarget, Owner, Pose, Repeat, RouteStatus, Routine,
    RoutineId, RoutineSet, Spot, SpotRef, SpotTag, Spots, Step, StepKind, StepOutcome, StepView,
    act_character, finish_character_claim, settle_act_pass, start_routine,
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

fn build_consecutive_claims_set(tag: SpotTag) -> RoutineSet {
    fn fail_step(
        _ctx: &mut CustomStepCtx<'_, (), (), (), ()>,
        _state: &mut (),
        _ticks_since: u64,
    ) -> StepOutcome {
        StepOutcome::Failed(FailReason::NoWay)
    }

    let mut set: RoutineSet = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "claim_then_claim",
        vec![
            Step::new(
                "first",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(tag),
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
                        tag: Arg::Value(tag),
                        radius: n(20),
                        least: n(0),
                        owner: Some(Owner::Piece(2)),
                        refuse: None,
                    },
                    keep: false,
                },
            ),
            Step::new(
                "wait",
                StepKind::Wait {
                    duration: Arg::Value(1),
                },
            ),
        ],
    ))
    .expect("declare routine");
    set.declare(Routine::named(
        2,
        "claim_then_claim_and_go",
        vec![
            Step::new(
                "first",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(tag),
                        radius: n(20),
                        least: n(0),
                        owner: Some(Owner::Piece(1)),
                        refuse: None,
                    },
                    keep: false,
                },
            ),
            Step::new(
                "second_go",
                StepKind::ClaimAndGo {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(tag),
                        radius: n(20),
                        least: n(0),
                        owner: Some(Owner::Piece(2)),
                        refuse: None,
                    },
                    arrival: n(1),
                    pace: None,
                    filter: None,
                    keep: false,
                },
            ),
            Step::new(
                "hold",
                StepKind::Wait {
                    duration: Arg::Value(1),
                },
            ),
        ],
    ))
    .expect("declare routine");
    set.declare(Routine::named(
        3,
        "go_first",
        vec![Step::new(
            "claim_go",
            StepKind::ClaimAndGo {
                target: ClaimTarget::Nearest {
                    tag: Arg::Value(tag),
                    radius: n(20),
                    least: n(0),
                    owner: Some(Owner::Piece(2)),
                    refuse: None,
                },
                arrival: n(1),
                pace: None,
                filter: None,
                keep: false,
            },
        )],
    ))
    .expect("declare routine");
    let keep_claim = || {
        Step::new(
            "claim_keep",
            StepKind::ClaimSpot {
                target: ClaimTarget::Nearest {
                    tag: Arg::Value(tag),
                    radius: n(20),
                    least: n(0),
                    owner: Some(Owner::Piece(1)),
                    refuse: None,
                },
                keep: true,
            },
        )
    };
    set.declare(Routine::named(
        4,
        "keep_fail",
        vec![
            keep_claim(),
            Step::new(
                "boom",
                StepKind::Custom {
                    run: fail_step,
                    end: None,
                },
            ),
        ],
    ))
    .expect("declare routine");
    set.declare(
        Routine::named(
            5,
            "keep_timeout",
            vec![
                keep_claim(),
                Step::new(
                    "long_wait",
                    StepKind::Wait {
                        duration: Arg::Value(10),
                    },
                ),
            ],
        )
        .with_time_limit(1),
    )
    .expect("declare keep_timeout");
    set.declare(Routine::named(
        6,
        "keep_interrupt",
        vec![
            keep_claim(),
            Step::new(
                "long_wait",
                StepKind::Wait {
                    duration: Arg::Value(10),
                },
            ),
        ],
    ))
    .expect("declare routine");
    set
}

fn step_claim_tick(
    set: &RoutineSet,
    spots: &mut Spots,
    cur: &mut Cursor,
    w: &mut CharacterWants,
    pos: V,
    tick: u64,
    start: Option<RoutineId>,
) -> ActOutbox<()> {
    let mut ob = ActOutbox::default();
    let mut ce = Vec::new();
    let inp = crate::support::act_input(
        Entity(1),
        pos,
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
            pos,
            tick,
            RouteStatus::None,
            s,
            &(),
            &crate::support::no_entity,
        );
        finish_character_claim(set, &inp_s, &mut ActState::new(cur, w, &mut (), ob));
    });
    ob
}

#[test]
fn consecutive_claims_claim_and_go_start_before_act_and_keep_all_four_endings() {
    let tag = DRINK;
    let set = build_consecutive_claims_set(tag);
    let mut spots = Spots::new();
    spots
        .place(
            Owner::Piece(1),
            Pose::at(V::ZERO),
            &[Spot::at(V::new(n(1), n(0), n(0)), tag)],
        )
        .unwrap();
    let s1 = SpotRef {
        owner: Owner::Piece(1),
        index: 0,
    };
    spots
        .place(
            Owner::Piece(2),
            Pose::at(V::ZERO),
            &[Spot::at(V::new(n(5), n(0), n(0)), tag)],
        )
        .unwrap();
    let s2 = SpotRef {
        owner: Owner::Piece(2),
        index: 0,
    };

    // 1. ClaimSpot -> ClaimSpot with fresh ActOutbox each tick.
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    let ob1 = step_claim_tick(
        &set,
        &mut spots,
        &mut cur,
        &mut w,
        V::ZERO,
        1,
        Some(RoutineId::Named(1)),
    );
    assert_eq!(ob1.ended.len(), 0);
    assert_eq!(spots.holder(s1), None);
    assert_eq!(spots.holder(s2), Some(Entity(1)));
    let ob2 = step_claim_tick(&set, &mut spots, &mut cur, &mut w, V::ZERO, 2, None);
    assert!(!cur.is_running());
    assert_eq!(ob2.ended[0].ending, Ending::Succeeded);
    assert_eq!(spots.holder(s2), None);

    // 2. ClaimSpot -> ClaimAndGo (5m away) with fresh ActOutbox each tick.
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    for (tick, pos) in [
        (10, V::ZERO),
        (11, V::new(n(2), n(0), n(0))),
        (12, V::new(n(5), n(0), n(0))),
        (13, V::new(n(5), n(0), n(0))),
    ] {
        let start = (tick == 10).then_some(RoutineId::Named(2));
        let ob = step_claim_tick(&set, &mut spots, &mut cur, &mut w, pos, tick, start);
        if tick < 13 {
            assert!(
                cur.is_running(),
                "must not abort on tick {tick}: {:?}",
                ob.ended
            );
            assert_eq!(spots.holder(s2), Some(Entity(1)), "s2 held on tick {tick}");
        } else {
            assert!(!cur.is_running());
            assert_eq!(ob.ended[0].ending, Ending::Succeeded);
            assert_eq!(spots.holder(s1), None);
            assert_eq!(spots.holder(s2), None);
        }
    }

    // 3. start_routine(ClaimAndGo) before act_character on the same tick.
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    let ob20 = step_claim_tick(
        &set,
        &mut spots,
        &mut cur,
        &mut w,
        V::ZERO,
        20,
        Some(RoutineId::Named(3)),
    );
    assert_eq!(ob20.ended.len(), 0);
    assert!(cur.is_running(), "ClaimAndGo must not fail with SpotLost");
    assert_eq!(spots.holder(s2), Some(Entity(1)));
    spots.release(s2, Entity(1));

    // 4. keep: true keeps the spot on Failed, TimedOut, and Interrupted endings.
    for (rid, expected) in [
        (4_u16, Ending::Failed(FailReason::NoWay)),
        (5_u16, Ending::TimedOut),
        (6_u16, Ending::Interrupted),
    ] {
        let mut cur = Cursor::new();
        let mut w = CharacterWants::default();
        let mut ended = None;
        for tick in 30..=32 {
            let start = if tick == 30 {
                Some(RoutineId::Named(rid))
            } else if rid == 6 && tick == 31 {
                Some(RoutineId::Named(3))
            } else {
                None
            };
            let ob = step_claim_tick(&set, &mut spots, &mut cur, &mut w, V::ZERO, tick, start);
            if let Some(ev) = ob.ended.first() {
                ended = Some(ev.ending);
                break;
            }
        }
        assert_eq!(ended, Some(expected), "routine {rid}");
        assert_eq!(
            spots.holder(s1),
            Some(Entity(1)),
            "keep: true must keep s1 on {expected:?}"
        );
        spots.release(s1, Entity(1));
        spots.release(s2, Entity(1));
    }
}

fn build_alongside_spot_set(tag: SpotTag) -> RoutineSet {
    let mut set: RoutineSet = RoutineSet::new();
    // B1: Alongside { Wait(3), ClaimSpot(Piece 1) } -> GoTo(HeldSpot)
    set.declare(Routine::named(
        1,
        "along_claim_then_go",
        vec![
            Step::new(
                "along_claim",
                StepKind::Alongside {
                    main: Box::new(Step::new(
                        "wait_main",
                        StepKind::Wait {
                            duration: Arg::Value(3),
                        },
                    )),
                    side: Box::new(Step::new(
                        "claim_side",
                        StepKind::ClaimSpot {
                            target: ClaimTarget::Nearest {
                                tag: Arg::Value(tag),
                                radius: n(20),
                                least: n(0),
                                owner: Some(Owner::Piece(1)),
                                refuse: None,
                            },
                            keep: false,
                        },
                    )),
                },
            ),
            Step::new(
                "go_held",
                StepKind::GoTo {
                    target: GoTarget::HeldSpot,
                    arrival: n(1),
                    pace: None,
                    filter: None,
                    succeed_when_gone: false,
                },
            ),
        ],
    ))
    .expect("declare along_claim_then_go");
    // B2: Alongside { Wait(4), ClaimAndGo(Piece 1) } -> Wait(2)
    set.declare(Routine::named(
        2,
        "along_claim_and_go",
        vec![
            Step::new(
                "along_go",
                StepKind::Alongside {
                    main: Box::new(Step::new(
                        "wait_main",
                        StepKind::Wait {
                            duration: Arg::Value(4),
                        },
                    )),
                    side: Box::new(Step::new(
                        "claim_go_side",
                        StepKind::ClaimAndGo {
                            target: ClaimTarget::Nearest {
                                tag: Arg::Value(tag),
                                radius: n(20),
                                least: n(0),
                                owner: Some(Owner::Piece(1)),
                                refuse: None,
                            },
                            arrival: n(1),
                            pace: None,
                            filter: None,
                            keep: false,
                        },
                    )),
                },
            ),
            Step::new(
                "use_spot",
                StepKind::Wait {
                    duration: Arg::Value(2),
                },
            ),
        ],
    ))
    .expect("declare along_claim_and_go");
    // B3: ClaimSpot(Piece 1) -> Alongside { Wait(3), LeaveSpot }
    set.declare(Routine::named(
        3,
        "claim_then_along_leave",
        vec![
            Step::new(
                "claim",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(tag),
                        radius: n(20),
                        least: n(0),
                        owner: Some(Owner::Piece(1)),
                        refuse: None,
                    },
                    keep: false,
                },
            ),
            Step::new(
                "along_leave",
                StepKind::Alongside {
                    main: Box::new(Step::new(
                        "wait_main",
                        StepKind::Wait {
                            duration: Arg::Value(3),
                        },
                    )),
                    side: Box::new(Step::new("leave_side", StepKind::LeaveSpot)),
                },
            ),
        ],
    ))
    .expect("declare claim_then_along_leave");
    set
}

#[test]
fn alongside_claim_transfers_spot_to_enclosing_routine_and_leave_frees_it() {
    let tag = DRINK;
    let set = build_alongside_spot_set(tag);
    let mut spots = Spots::new();
    spots
        .place(
            Owner::Piece(1),
            Pose::at(V::ZERO),
            &[Spot::at(V::ZERO, tag)],
        )
        .unwrap();
    let s1 = SpotRef {
        owner: Owner::Piece(1),
        index: 0,
    };

    // B1: ClaimSpot alongside transfers s1 to the enclosing routine; GoTo(HeldSpot) arrives.
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    for tick in 1..=4 {
        let start = (tick == 1).then_some(RoutineId::Named(1));
        let ob = step_claim_tick(&set, &mut spots, &mut cur, &mut w, V::ZERO, tick, start);
        if tick <= 3 {
            assert!(cur.is_running(), "B1 tick {tick}");
            assert_eq!(spots.holder(s1), Some(Entity(1)), "B1 holder tick {tick}");
            assert_eq!(cur.held_spot(), Some(s1), "B1 cursor spot tick {tick}");
        } else {
            assert!(!cur.is_running(), "B1 finishes on tick 4");
            assert_eq!(ob.ended[0].ending, Ending::Succeeded);
            assert_eq!(spots.holder(s1), None, "B1 frees s1 at routine end");
        }
    }

    // B2: ClaimAndGo alongside transfers s1 to the enclosing routine through Wait(2).
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    for tick in 10..=16 {
        let start = (tick == 10).then_some(RoutineId::Named(2));
        let ob = step_claim_tick(&set, &mut spots, &mut cur, &mut w, V::ZERO, tick, start);
        if tick < 16 {
            assert!(cur.is_running(), "B2 tick {tick}");
            assert_eq!(spots.holder(s1), Some(Entity(1)), "B2 holder tick {tick}");
            assert_eq!(cur.held_spot(), Some(s1), "B2 cursor spot tick {tick}");
        } else {
            assert!(!cur.is_running(), "B2 finishes on tick 16");
            assert_eq!(ob.ended[0].ending, Ending::Succeeded);
            assert_eq!(spots.holder(s1), None, "B2 frees s1 at routine end");
        }
    }

    // B3: LeaveSpot alongside frees the enclosing routine's spot immediately.
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    let ob20 = step_claim_tick(
        &set,
        &mut spots,
        &mut cur,
        &mut w,
        V::ZERO,
        20,
        Some(RoutineId::Named(3)),
    );
    assert_eq!(ob20.ended.len(), 0);
    assert!(cur.is_running());
    assert_eq!(
        spots.holder(s1),
        None,
        "B3 LeaveSpot alongside must free s1"
    );
    assert_eq!(cur.held_spot(), None, "B3 cursor held_spot must clear");
}
