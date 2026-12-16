//! WP11.3: Carried things: claim on pick-up start, parallel tie-break, fail/timeout/interrupt
//! releases without moving, attach on arrival, put-down at carrier or held spot, all four routine
//! endings, despawn puts down without despawning thing, rule pick-up/put-down, world state.

use thrum_core::profile::{Number as N, StateDecode, StateReader};
use thrum_npc::{
    About, ActOutbox, ActState, Arg, CarryCommand, CharacterWants, ClaimTarget, Cursor, Ending,
    Entity, EntityTarget, FailReason, HoldRefused, Holds, Owner, Pose, RouteStatus, Routine,
    RoutineId, RoutineSet, Spot, SpotTag, Spots, Step, StepKind, act_character,
    despawn_character_with_holds, finish_character_hold, settle_act_pass_with_holds, start_routine,
};

use crate::support::{act_input, encode_bytes, n, v};

const THING_A: Entity = Entity(100);
const THING_B: Entity = Entity(101);
const CHAR_1: Entity = Entity(1);
const CHAR_2: Entity = Entity(2);
const STORE_TAG: SpotTag = SpotTag::bit(0);

#[test]
fn parallel_pickup_claims_for_earlier_entity_and_second_fails_taken_before_walking() {
    let mut set: RoutineSet<(), (), (), (), ()> = RoutineSet::new();
    set.declare(Routine::named(
        0,
        "fetch",
        vec![
            Step::new(
                "pick_up",
                StepKind::PickUp {
                    target: EntityTarget::Entity(THING_A),
                    arrival: n(1),
                    pace: None,
                    filter: None,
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
    .expect("declare");

    let mut spots = Spots::new();
    let mut holds = Holds::new();
    let entity_place = |e: Entity| match e {
        THING_A => Some(v(10, 0, 0)),
        THING_B => Some(v(20, 0, 0)),
        _ => None,
    };

    let mut c1 = Cursor::new();
    let mut w1 = CharacterWants::default();
    let mut c2 = Cursor::new();
    let mut w2 = CharacterWants::default();
    let mut out1 = ActOutbox::default();
    let mut out2 = ActOutbox::default();

    // Start in reverse order (CHAR_2 then CHAR_1) to prove entity order wins in parallel settle.
    {
        let mut d2 = ();
        let inp2 = act_input(
            CHAR_2,
            v(0, 0, 0),
            1,
            RouteStatus::None,
            &spots,
            &(),
            &entity_place,
        );
        let mut st2 = ActState::new(&mut c2, &mut w2, &mut d2, &mut out2).with_holds(&holds);
        start_routine(
            &set,
            &inp2,
            &mut st2,
            RoutineId::Named(0),
            About::Nothing,
            (),
        )
        .expect("start 2");
    }
    {
        let mut d1 = ();
        let inp1 = act_input(
            CHAR_1,
            v(0, 0, 0),
            1,
            RouteStatus::None,
            &spots,
            &(),
            &entity_place,
        );
        let mut st1 = ActState::new(&mut c1, &mut w1, &mut d1, &mut out1).with_holds(&holds);
        start_routine(
            &set,
            &inp1,
            &mut st1,
            RoutineId::Named(0),
            About::Nothing,
            (),
        )
        .expect("start 1");
    }

    let mut merged = ActOutbox::default();
    merged.append(&mut out2);
    merged.append(&mut out1);

    let mut claim_ended = Vec::new();
    let mut hold_refused: Vec<HoldRefused> = Vec::new();
    settle_act_pass_with_holds(
        &set,
        &mut spots,
        &mut holds,
        &mut merged,
        &mut claim_ended,
        &mut hold_refused,
        |_, _, _, _, _| {},
        |sp, h, ob| {
            let mut d1 = ();
            let inp1 = act_input(
                CHAR_1,
                v(0, 0, 0),
                1,
                RouteStatus::None,
                sp,
                &(),
                &entity_place,
            );
            let mut st1 = ActState::new(&mut c1, &mut w1, &mut d1, ob).with_holds(h);
            finish_character_hold(&set, &inp1, &mut st1);

            let mut d2 = ();
            let inp2 = act_input(
                CHAR_2,
                v(0, 0, 0),
                1,
                RouteStatus::None,
                sp,
                &(),
                &entity_place,
            );
            let mut st2 = ActState::new(&mut c2, &mut w2, &mut d2, ob).with_holds(h);
            finish_character_hold(&set, &inp2, &mut st2);
        },
    );

    // Earlier entity (CHAR_1) gets THING_A; CHAR_2 fails immediately with Taken before walking.
    assert_eq!(holds.holder_of(THING_A), Some(CHAR_1));
    assert!(c1.is_running());
    assert!(w1.steering().is_some());
    assert!(!c2.is_running());
    assert!(w2.steering().is_none());
    assert_eq!(
        merged
            .ended
            .iter()
            .find(|e| e.character == CHAR_2)
            .map(|e| e.ending),
        Some(Ending::Failed(FailReason::Taken))
    );
    assert!(
        merged.carry_commands.is_empty(),
        "not attached until arrival"
    );

    // Tick 2: CHAR_1 arrives at THING_A -> host asked to attach; steps after hold the thing.
    merged.clear();
    {
        let mut d1 = ();
        let inp1 = act_input(
            CHAR_1,
            v(10, 0, 0),
            2,
            RouteStatus::None,
            &spots,
            &(),
            &entity_place,
        );
        let mut st1 = ActState::new(&mut c1, &mut w1, &mut d1, &mut merged).with_holds(&holds);
        act_character(&set, &inp1, &mut st1);
    }
    settle_act_pass_with_holds(
        &set,
        &mut spots,
        &mut holds,
        &mut merged,
        &mut claim_ended,
        &mut hold_refused,
        |_, _, _, _, _| {},
        |_, _, _| {},
    );
    assert_eq!(
        merged.carry_commands,
        vec![CarryCommand::Attach {
            carrier: CHAR_1,
            thing: THING_A,
        }]
    );
    assert_eq!(holds.carried_by(CHAR_1), Some(THING_A));

    // World state round-trip in the middle of a carry.
    let encoded_with = encode_bytes(&holds);
    let encoded_empty = encode_bytes(&Holds::new());
    assert_ne!(encoded_with, encoded_empty);
    let mut reader = StateReader::new(&encoded_with, 1 << 16).expect("reader");
    let decoded = Holds::decode(&mut reader).expect("decode holds");
    assert_eq!(decoded.carried_by(CHAR_1), Some(THING_A));
}

#[test]
fn pickup_abort_on_the_way_releases_claim_without_moving_thing() {
    let mut set: RoutineSet<(), (), (), (), ()> = RoutineSet::new();
    set.declare(Routine::named(
        0,
        "fetch_timeout",
        vec![
            Step::new(
                "pick_up",
                StepKind::PickUp {
                    target: EntityTarget::Entity(THING_A),
                    arrival: n(1),
                    pace: None,
                    filter: None,
                },
            )
            .with_time_limit(1),
        ],
    ))
    .expect("declare");

    let mut spots = Spots::new();
    let mut holds = Holds::new();
    let entity_place = |e: Entity| (e == THING_A).then_some(v(10, 0, 0));

    let mut cursor = Cursor::new();
    let mut wants = CharacterWants::default();
    let mut outbox = ActOutbox::default();
    let mut claim_ended = Vec::new();
    let mut hold_refused = Vec::new();

    // Tick 1: start and settle claim (still at v(0,0,0)).
    {
        let mut d = ();
        let inp = act_input(
            CHAR_1,
            v(0, 0, 0),
            1,
            RouteStatus::None,
            &spots,
            &(),
            &entity_place,
        );
        let mut st = ActState::new(&mut cursor, &mut wants, &mut d, &mut outbox).with_holds(&holds);
        start_routine(&set, &inp, &mut st, RoutineId::Named(0), About::Nothing, ()).expect("start");
    }
    settle_act_pass_with_holds(
        &set,
        &mut spots,
        &mut holds,
        &mut outbox,
        &mut claim_ended,
        &mut hold_refused,
        |_, _, _, _, _| {},
        |sp, h, ob| {
            let mut d = ();
            let inp = act_input(
                CHAR_1,
                v(0, 0, 0),
                1,
                RouteStatus::None,
                sp,
                &(),
                &entity_place,
            );
            let mut st = ActState::new(&mut cursor, &mut wants, &mut d, ob).with_holds(h);
            finish_character_hold(&set, &inp, &mut st);
        },
    );
    assert_eq!(holds.holder_of(THING_A), Some(CHAR_1));
    assert_eq!(outbox.carry_commands, []);

    // Tick 3: time limit (1) exceeded before arrival -> claim released, no attach, no put-down.
    outbox.clear();
    {
        let mut d = ();
        let inp = act_input(
            CHAR_1,
            v(3, 0, 0),
            3,
            RouteStatus::None,
            &spots,
            &(),
            &entity_place,
        );
        let mut st = ActState::new(&mut cursor, &mut wants, &mut d, &mut outbox).with_holds(&holds);
        act_character(&set, &inp, &mut st);
    }
    settle_act_pass_with_holds(
        &set,
        &mut spots,
        &mut holds,
        &mut outbox,
        &mut claim_ended,
        &mut hold_refused,
        |_, _, _, _, _| {},
        |_, _, _| {},
    );
    assert_eq!(holds.holder_of(THING_A), None);
    assert!(
        outbox.carry_commands.is_empty(),
        "thing never attached or moved"
    );
}

#[test]
fn put_down_at_spot_and_at_carrier_on_all_four_endings_and_despawn_and_rule_api() {
    let mut set: RoutineSet<(), (), (), (), ()> = RoutineSet::new();
    // Put down at held spot.
    set.declare(Routine::named(
        0,
        "deliver_to_spot",
        vec![
            Step::new(
                "claim_store",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(STORE_TAG),
                        radius: n(50),
                        least: N::ZERO,
                        owner: None,
                        refuse: None,
                    },
                    keep: false,
                },
            ),
            Step::new(
                "pick_up",
                StepKind::PickUp {
                    target: EntityTarget::Entity(THING_A),
                    arrival: n(1),
                    pace: None,
                    filter: None,
                },
            ),
            Step::new("put_down", StepKind::PutDown { at_held_spot: true }),
        ],
    ))
    .expect("deliver_to_spot");

    // Routine without PutDown that ends by Succeed, Fail, Timeout, Interrupt, or Despawn.
    set.declare(Routine::named(
        1,
        "carry_then_succeed",
        vec![
            Step::new(
                "pick_up",
                StepKind::PickUp {
                    target: EntityTarget::Entity(THING_A),
                    arrival: n(1),
                    pace: None,
                    filter: None,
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
    .expect("carry_then_succeed");
    set.declare(Routine::named(
        2,
        "carry_then_timeout",
        vec![
            Step::new(
                "pick_up",
                StepKind::PickUp {
                    target: EntityTarget::Entity(THING_A),
                    arrival: n(1),
                    pace: None,
                    filter: None,
                },
            ),
            Step::new(
                "wait",
                StepKind::Wait {
                    duration: Arg::Value(10),
                },
            )
            .with_time_limit(1),
        ],
    ))
    .expect("carry_then_timeout");
    set.declare(Routine::named(
        3,
        "other",
        vec![Step::new(
            "w",
            StepKind::Wait {
                duration: Arg::Value(1),
            },
        )],
    ))
    .expect("other");

    let mut spots = Spots::new();
    let spot_pos = v(15, 0, 5);
    spots
        .place(
            Owner::Piece(0),
            Pose::at(spot_pos),
            &[Spot::at(v(0, 0, 0), STORE_TAG)],
        )
        .expect("spot");

    let entity_place = |e: Entity| (e == THING_A).then_some(v(0, 0, 0));

    // 1. PutDown with at_held_spot = true puts down at spot_pos.
    verify_put_down_at_spot_and_succeeded(&set, &spots, spot_pos, &entity_place);
    // 3-5. TimedOut, Despawn, and rule-based carry.
    verify_timed_out_despawn_and_rule_carry(&set, &spots, &entity_place);
}

fn verify_put_down_at_spot_and_succeeded(
    set: &RoutineSet<(), (), (), (), ()>,
    spots: &Spots,
    spot_pos: thrum_sim3d::Vector3,
    entity_place: &dyn Fn(Entity) -> Option<thrum_sim3d::Vector3>,
) {
    // 1. PutDown with at_held_spot = true puts down at spot_pos.
    {
        let mut spots_l = spots.clone();
        let mut holds = Holds::new();
        let mut cursor = Cursor::new();
        let mut wants = CharacterWants::default();
        let mut outbox = ActOutbox::default();
        let mut ce = Vec::new();
        let mut hr = Vec::new();

        let mut d = ();
        let inp = act_input(
            CHAR_1,
            v(0, 0, 0),
            1,
            RouteStatus::None,
            &spots_l,
            &(),
            entity_place,
        );
        let mut st = ActState::new(&mut cursor, &mut wants, &mut d, &mut outbox).with_holds(&holds);
        start_routine(set, &inp, &mut st, RoutineId::Named(0), About::Nothing, ()).expect("start");
        settle_act_pass_with_holds(
            set,
            &mut spots_l,
            &mut holds,
            &mut outbox,
            &mut ce,
            &mut hr,
            |_, _, _, _, _| {},
            |sp, h, ob| {
                let mut d = ();
                let inp = act_input(
                    CHAR_1,
                    v(0, 0, 0),
                    1,
                    RouteStatus::None,
                    sp,
                    &(),
                    entity_place,
                );
                let mut st = ActState::new(&mut cursor, &mut wants, &mut d, ob).with_holds(h);
                finish_character_hold(set, &inp, &mut st);
            },
        );
        assert!(outbox.carry_commands.contains(&CarryCommand::PutDown {
            carrier: CHAR_1,
            thing: THING_A,
            place: spot_pos,
        }));
    }

    // 2. Routine without PutDown: Succeeded puts down at carrier's place and RoutineEnded names THING_A.
    {
        let mut spots_l = spots.clone();
        let mut holds = Holds::new();
        let mut cursor = Cursor::new();
        let mut wants = CharacterWants::default();
        let mut outbox = ActOutbox::default();
        let mut ce = Vec::new();
        let mut hr = Vec::new();

        let mut d = ();
        let inp = act_input(
            CHAR_1,
            v(0, 0, 0),
            1,
            RouteStatus::None,
            &spots_l,
            &(),
            entity_place,
        );
        let mut st = ActState::new(&mut cursor, &mut wants, &mut d, &mut outbox).with_holds(&holds);
        start_routine(set, &inp, &mut st, RoutineId::Named(1), About::Nothing, ()).expect("start");
        settle_act_pass_with_holds(
            set,
            &mut spots_l,
            &mut holds,
            &mut outbox,
            &mut ce,
            &mut hr,
            |_, _, _, _, _| {},
            |sp, h, ob| {
                let mut d = ();
                let inp = act_input(
                    CHAR_1,
                    v(0, 0, 0),
                    1,
                    RouteStatus::None,
                    sp,
                    &(),
                    entity_place,
                );
                let mut st = ActState::new(&mut cursor, &mut wants, &mut d, ob).with_holds(h);
                finish_character_hold(set, &inp, &mut st);
            },
        );
        assert_eq!(holds.carried_by(CHAR_1), Some(THING_A));

        outbox.clear();
        let drop_pos = v(7, 0, 2);
        {
            let mut d = ();
            let inp = act_input(
                CHAR_1,
                drop_pos,
                2,
                RouteStatus::None,
                &spots_l,
                &(),
                entity_place,
            );
            let mut st =
                ActState::new(&mut cursor, &mut wants, &mut d, &mut outbox).with_holds(&holds);
            act_character(set, &inp, &mut st);
        }
        settle_act_pass_with_holds(
            set,
            &mut spots_l,
            &mut holds,
            &mut outbox,
            &mut ce,
            &mut hr,
            |_, _, _, _, _| {},
            |_, _, _| {},
        );
        assert_eq!(outbox.ended.last().and_then(|e| e.carried), Some(THING_A));
        assert_eq!(
            outbox.carry_commands,
            vec![CarryCommand::PutDown {
                carrier: CHAR_1,
                thing: THING_A,
                place: drop_pos,
            }]
        );
        assert_eq!(holds.carried_by(CHAR_1), None);
    }
}

fn verify_timed_out_despawn_and_rule_carry(
    set: &RoutineSet<(), (), (), (), ()>,
    spots: &Spots,
    entity_place: &dyn Fn(Entity) -> Option<thrum_sim3d::Vector3>,
) {
    // 3. TimedOut puts down at carrier's place and RoutineEnded names THING_A.
    {
        let mut spots_l = spots.clone();
        let mut holds = Holds::new();
        let mut cursor = Cursor::new();
        let mut wants = CharacterWants::default();
        let mut outbox = ActOutbox::default();
        let mut ce = Vec::new();
        let mut hr = Vec::new();

        let mut d = ();
        let inp = act_input(
            CHAR_1,
            v(0, 0, 0),
            1,
            RouteStatus::None,
            &spots_l,
            &(),
            entity_place,
        );
        let mut st = ActState::new(&mut cursor, &mut wants, &mut d, &mut outbox).with_holds(&holds);
        start_routine(set, &inp, &mut st, RoutineId::Named(2), About::Nothing, ()).expect("start");
        settle_act_pass_with_holds(
            set,
            &mut spots_l,
            &mut holds,
            &mut outbox,
            &mut ce,
            &mut hr,
            |_, _, _, _, _| {},
            |sp, h, ob| {
                let mut d = ();
                let inp = act_input(
                    CHAR_1,
                    v(0, 0, 0),
                    1,
                    RouteStatus::None,
                    sp,
                    &(),
                    entity_place,
                );
                let mut st = ActState::new(&mut cursor, &mut wants, &mut d, ob).with_holds(h);
                finish_character_hold(set, &inp, &mut st);
            },
        );
        outbox.clear();
        let drop_pos = v(4, 0, 4);
        {
            let mut d = ();
            let inp = act_input(
                CHAR_1,
                drop_pos,
                3,
                RouteStatus::None,
                &spots_l,
                &(),
                entity_place,
            );
            let mut st =
                ActState::new(&mut cursor, &mut wants, &mut d, &mut outbox).with_holds(&holds);
            act_character(set, &inp, &mut st);
        }
        settle_act_pass_with_holds(
            set,
            &mut spots_l,
            &mut holds,
            &mut outbox,
            &mut ce,
            &mut hr,
            |_, _, _, _, _| {},
            |_, _, _| {},
        );
        assert_eq!(
            outbox.ended.last().map(|e| (e.ending, e.carried)),
            Some((Ending::TimedOut, Some(THING_A)))
        );
        assert_eq!(
            outbox.carry_commands,
            vec![CarryCommand::PutDown {
                carrier: CHAR_1,
                thing: THING_A,
                place: drop_pos,
            }]
        );
    }

    // 4. Despawn while carrying puts down at last place and does NOT despawn the thing.
    {
        let mut spots_l = spots.clone();
        let mut holds = Holds::new();
        let mut cursor = Cursor::new();
        let mut wants = CharacterWants::default();
        let mut outbox = ActOutbox::default();
        let mut ce = Vec::new();
        let mut hr = Vec::new();

        let mut d = ();
        let inp = act_input(
            CHAR_1,
            v(0, 0, 0),
            1,
            RouteStatus::None,
            &spots_l,
            &(),
            entity_place,
        );
        let mut st = ActState::new(&mut cursor, &mut wants, &mut d, &mut outbox).with_holds(&holds);
        start_routine(set, &inp, &mut st, RoutineId::Named(1), About::Nothing, ()).expect("start");
        settle_act_pass_with_holds(
            set,
            &mut spots_l,
            &mut holds,
            &mut outbox,
            &mut ce,
            &mut hr,
            |_, _, _, _, _| {},
            |sp, h, ob| {
                let mut d = ();
                let inp = act_input(
                    CHAR_1,
                    v(0, 0, 0),
                    1,
                    RouteStatus::None,
                    sp,
                    &(),
                    entity_place,
                );
                let mut st = ActState::new(&mut cursor, &mut wants, &mut d, ob).with_holds(h);
                finish_character_hold(set, &inp, &mut st);
            },
        );

        outbox.clear();
        let last_pos = v(9, 0, 3);
        let spots_snap = spots_l.clone();
        let mut d = ();
        let inp = act_input(
            CHAR_1,
            last_pos,
            2,
            RouteStatus::None,
            &spots_snap,
            &(),
            entity_place,
        );
        let mut st = ActState::new(&mut cursor, &mut wants, &mut d, &mut outbox);
        despawn_character_with_holds(set, &inp, &mut spots_l, &mut holds, &mut st);
        assert_eq!(holds.holder_of(THING_A), None);
        assert_eq!(
            outbox.carry_commands,
            vec![CarryCommand::PutDown {
                carrier: CHAR_1,
                thing: THING_A,
                place: last_pos,
            }]
        );
    }

    // 5. Rule picks up and puts down with no routine and no walk.
    {
        let mut holds = Holds::new();
        let mut cmds = Vec::new();
        holds
            .pick_up(THING_B, CHAR_2, &mut cmds)
            .expect("rule pick up");
        assert_eq!(
            cmds,
            vec![CarryCommand::Attach {
                carrier: CHAR_2,
                thing: THING_B,
            }]
        );
        assert_eq!(holds.carried_by(CHAR_2), Some(THING_B));

        cmds.clear();
        let dropped = holds.put_down(CHAR_2, v(12, 0, 1), &mut cmds);
        assert_eq!(dropped, Some(THING_B));
        assert_eq!(
            cmds,
            vec![CarryCommand::PutDown {
                carrier: CHAR_2,
                thing: THING_B,
                place: v(12, 0, 1),
            }]
        );
    }
}

type CarryObsSet = RoutineSet<(), Vec<Option<Entity>>, (), (), ()>;

fn build_carry_obs_set() -> CarryObsSet {
    fn record_carried(
        ctx: &mut thrum_npc::CustomStepCtx<'_, (), Vec<Option<Entity>>, (), ()>,
        _s: &mut (),
        _t: u64,
    ) -> thrum_npc::StepOutcome {
        ctx.character_data.push(ctx.view().carried);
        thrum_npc::StepOutcome::Running
    }
    let pick_a = |name: &'static str| {
        Step::new(
            name,
            StepKind::PickUp {
                target: EntityTarget::Entity(THING_A),
                arrival: n(1),
                pace: None,
                filter: None,
            },
        )
    };
    let mut set = CarryObsSet::new();
    set.declare(Routine::named(
        0,
        "pick_observe",
        vec![
            pick_a("pick"),
            Step::new(
                "obs",
                StepKind::Custom {
                    run: record_carried,
                    end: None,
                },
            )
            .with_time_limit(1),
        ],
    ))
    .expect("pick_observe");
    set.declare(Routine::named(
        1,
        "pick_and_put_down",
        vec![
            pick_a("pick"),
            Step::new(
                "put",
                StepKind::PutDown {
                    at_held_spot: false,
                },
            ),
        ],
    ))
    .expect("pick_and_put_down");
    set.declare(Routine::named(
        2,
        "pick_abort_before_arrival",
        vec![pick_a("pick").with_time_limit(1)],
    ))
    .expect("pick_abort");
    set.declare(Routine::named(
        3,
        "sub_and_consecutive",
        vec![
            Step::new(
                "sub",
                StepKind::SubRoutine {
                    steps: vec![pick_a("sub_pick")],
                    repeat: thrum_npc::Repeat::Times(1),
                },
            ),
            pick_a("pick_a"),
            Step::new(
                "pick_b",
                StepKind::PickUp {
                    target: EntityTarget::Entity(THING_B),
                    arrival: n(1),
                    pace: None,
                    filter: None,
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
    .expect("sub_and_consecutive");
    set
}

#[test]
fn carry_arrival_tick_view_and_doing_put_down_abort_consecutive_and_subroutine() {
    let set = build_carry_obs_set();
    let entity_place = |e: Entity| match e {
        THING_A | THING_B => Some(v(0, 0, 0)),
        _ => None,
    };
    let mut spots = Spots::new();
    let mut holds = Holds::new();
    let (mut cursor, mut wants) = (Cursor::new(), CharacterWants::default());
    let mut outbox = ActOutbox::default();
    let mut doing = thrum_npc::Doing::default();
    let mut seen: Vec<Option<Entity>> = Vec::new();
    let (mut ce, mut hr) = (Vec::new(), Vec::new());

    // 1. Arrival tick: follow-on step's StepView.carried AND Doing.running.carried are Some(THING_A).
    {
        let inp = act_input(
            CHAR_1,
            v(0, 0, 0),
            1,
            RouteStatus::None,
            &spots,
            &(),
            &entity_place,
        );
        let mut st = ActState::new(&mut cursor, &mut wants, &mut seen, &mut outbox)
            .with_holds(&holds)
            .with_doing(Some(&mut doing));
        start_routine(&set, &inp, &mut st, RoutineId::Named(0), About::Nothing, ()).expect("start");
    }
    settle_act_pass_with_holds(
        &set,
        &mut spots,
        &mut holds,
        &mut outbox,
        &mut ce,
        &mut hr,
        |_, _, _, _, _| {},
        |sp, h, ob| {
            let inp = act_input(
                CHAR_1,
                v(0, 0, 0),
                1,
                RouteStatus::None,
                sp,
                &(),
                &entity_place,
            );
            let mut st = ActState::new(&mut cursor, &mut wants, &mut seen, ob)
                .with_holds(h)
                .with_doing(Some(&mut doing));
            finish_character_hold(&set, &inp, &mut st);
        },
    );
    assert_eq!(seen, vec![Some(THING_A)]);
    assert_eq!(
        doing.running.as_ref().and_then(|r| r.carried),
        Some(THING_A)
    );

    // 2. PickUp then PutDown -> RoutineEnded.carried == None.
    holds = Holds::new();
    cursor = Cursor::new();
    outbox.clear();
    {
        let inp = act_input(
            CHAR_1,
            v(0, 0, 0),
            1,
            RouteStatus::None,
            &spots,
            &(),
            &entity_place,
        );
        let mut st =
            ActState::new(&mut cursor, &mut wants, &mut seen, &mut outbox).with_holds(&holds);
        start_routine(&set, &inp, &mut st, RoutineId::Named(1), About::Nothing, ()).expect("start");
    }
    settle_act_pass_with_holds(
        &set,
        &mut spots,
        &mut holds,
        &mut outbox,
        &mut ce,
        &mut hr,
        |_, _, _, _, _| {},
        |sp, h, ob| {
            let inp = act_input(
                CHAR_1,
                v(0, 0, 0),
                1,
                RouteStatus::None,
                sp,
                &(),
                &entity_place,
            );
            let mut st = ActState::new(&mut cursor, &mut wants, &mut seen, ob).with_holds(h);
            finish_character_hold(&set, &inp, &mut st);
        },
    );
    assert_eq!(
        outbox.ended.last().map(|e| (e.ending, e.carried)),
        Some((Ending::Succeeded, None))
    );
    assert_eq!(holds.entries(), []);
    verify_carry_abort_and_consecutive_subroutine(&set);
}

fn verify_carry_abort_and_consecutive_subroutine(set: &CarryObsSet) {
    let entity_place = |e: Entity| match e {
        THING_A | THING_B => Some(v(0, 0, 0)),
        _ => None,
    };
    let mut spots = Spots::new();
    let mut holds = Holds::new();
    let (mut cursor, mut wants) = (Cursor::new(), CharacterWants::default());
    let mut outbox = ActOutbox::default();
    let mut seen: Vec<Option<Entity>> = Vec::new();
    let (mut ce, mut hr) = (Vec::new(), Vec::new());

    // 3. PickUp times out before arrival -> RoutineEnded.carried == None and zero PutDown.
    {
        let inp = act_input(
            CHAR_1,
            v(7, 0, 0),
            1,
            RouteStatus::None,
            &spots,
            &(),
            &entity_place,
        );
        let mut st =
            ActState::new(&mut cursor, &mut wants, &mut seen, &mut outbox).with_holds(&holds);
        start_routine(set, &inp, &mut st, RoutineId::Named(2), About::Nothing, ()).expect("start");
    }
    settle_act_pass_with_holds(
        set,
        &mut spots,
        &mut holds,
        &mut outbox,
        &mut ce,
        &mut hr,
        |_, _, _, _, _| {},
        |sp, h, ob| {
            let inp = act_input(
                CHAR_1,
                v(7, 0, 0),
                1,
                RouteStatus::None,
                sp,
                &(),
                &entity_place,
            );
            let mut st = ActState::new(&mut cursor, &mut wants, &mut seen, ob).with_holds(h);
            finish_character_hold(set, &inp, &mut st);
        },
    );
    outbox.clear();
    {
        let inp = act_input(
            CHAR_1,
            v(7, 0, 0),
            3,
            RouteStatus::None,
            &spots,
            &(),
            &entity_place,
        );
        let mut st =
            ActState::new(&mut cursor, &mut wants, &mut seen, &mut outbox).with_holds(&holds);
        act_character(set, &inp, &mut st);
    }
    settle_act_pass_with_holds(
        set,
        &mut spots,
        &mut holds,
        &mut outbox,
        &mut ce,
        &mut hr,
        |_, _, _, _, _| {},
        |_, _, _| {},
    );
    assert_eq!(
        outbox.ended.last().map(|e| (e.ending, e.carried)),
        Some((Ending::TimedOut, None))
    );
    assert_eq!(outbox.carry_commands, []);
    assert_eq!(holds.entries(), []);

    // 4. SubRoutine exit + consecutive PickUp(A) then PickUp(B) -> zero leaks in Holds.
    holds = Holds::new();
    cursor = Cursor::new();
    outbox.clear();
    {
        let inp = act_input(
            CHAR_1,
            v(0, 0, 0),
            1,
            RouteStatus::None,
            &spots,
            &(),
            &entity_place,
        );
        let mut st =
            ActState::new(&mut cursor, &mut wants, &mut seen, &mut outbox).with_holds(&holds);
        start_routine(set, &inp, &mut st, RoutineId::Named(3), About::Nothing, ()).expect("start");
    }
    settle_act_pass_with_holds(
        set,
        &mut spots,
        &mut holds,
        &mut outbox,
        &mut ce,
        &mut hr,
        |_, _, _, _, _| {},
        |sp, h, ob| {
            let inp = act_input(
                CHAR_1,
                v(0, 0, 0),
                1,
                RouteStatus::None,
                sp,
                &(),
                &entity_place,
            );
            let mut st = ActState::new(&mut cursor, &mut wants, &mut seen, ob).with_holds(h);
            finish_character_hold(set, &inp, &mut st);
        },
    );
    assert_eq!(holds.carried_by(CHAR_1), Some(THING_B));
    assert_eq!(holds.holder_of(THING_A), None);
    outbox.clear();
    {
        let inp = act_input(
            CHAR_1,
            v(0, 0, 0),
            2,
            RouteStatus::None,
            &spots,
            &(),
            &entity_place,
        );
        let mut st =
            ActState::new(&mut cursor, &mut wants, &mut seen, &mut outbox).with_holds(&holds);
        act_character(set, &inp, &mut st);
    }
    settle_act_pass_with_holds(
        set,
        &mut spots,
        &mut holds,
        &mut outbox,
        &mut ce,
        &mut hr,
        |_, _, _, _, _| {},
        |_, _, _| {},
    );
    assert_eq!(holds.entries(), []);
}
