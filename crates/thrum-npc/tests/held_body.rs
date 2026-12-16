//! WP11.9: Held bodies (parallel tie-break, interrupts target's routine, holds choice with record,
//! refuses start_routine with Held, Still/Carried/Led mover reports, release on LetGo/all 4 routine
//! endings/rule/despawn, world state) AND routines on a control-function character.

use thrum_core::profile::{Number as N, StateDecode, StateReader, Vector};
use thrum_npc::{
    About, ActOutbox, ActState, ActivityId, Arg, AvoidRequest, AvoidSettings, AvoidancePass,
    Avoider, BaseMover, BodyMover, BodyReleased, Cadence, CharacterWants, Choice, ClaimTarget,
    Commitment, Cursor, CustomStepCtx, EdgeKind, EdgeList, Ending, Entity, EntityTarget,
    FailReason, GestureId, GoTarget, Group, HoldMode, HoldRefused, Holds, HostMoverReport, Limits,
    Mind, Mover, NeighbourPass, Owner, Pose, Reason, RouteStatus, Routine, RoutineId, RoutineSet,
    Scoring, Spot, SpotTag, Spots, StartRefused, SteeringWant, Step, StepKind, StepOutcome, Want,
    Why, act_character, decide_mover, despawn_character_with_holds, finish_character_hold,
    interrupt_held_body, settle_act_pass_with_holds, start_routine, steer_body,
    think_with_routine_and_holds,
};
use thrum_sim3d::{Collider, ColliderIndex, Shape};

use crate::support::{act_input, dt, encode_bytes, executor, n, no_entity, v};

const HOLDER_1: Entity = Entity(1);
const HOLDER_2: Entity = Entity(2);
const VICTIM: Entity = Entity(3);
const PLAYER: Entity = Entity(4);

fn run_custom_move(
    _ctx: &mut CustomStepCtx<'_, (), (), (), ()>,
    _state: &mut (),
    _ticks: u64,
) -> StepOutcome {
    StepOutcome::Running
}

fn build_hold_body_set() -> RoutineSet<(), (), (), (), ()> {
    let mut set: RoutineSet<(), (), (), (), ()> = RoutineSet::new();
    set.declare(Routine::named(
        0,
        "pin_and_let_go",
        vec![
            Step::new(
                "hold",
                StepKind::HoldBody {
                    target: EntityTarget::Entity(VICTIM),
                    mode: HoldMode::Still,
                },
            ),
            Step::new(
                "wait",
                StepKind::Wait {
                    duration: Arg::Value(2),
                },
            ),
            Step::new("let_go", StepKind::LetGo),
        ],
    ))
    .expect("pin_and_let_go");
    set.declare(Routine::named(
        1,
        "victim_routine",
        vec![Step::new(
            "wait",
            StepKind::Wait {
                duration: Arg::Value(20),
            },
        )],
    ))
    .expect("victim_routine");
    set.declare(Routine::named(
        2,
        "hold_no_letgo",
        vec![
            Step::new(
                "hold",
                StepKind::HoldBody {
                    target: EntityTarget::Entity(VICTIM),
                    mode: HoldMode::Carried,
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
    .expect("hold_no_letgo");
    set
}

#[test]
fn hold_body_parallel_tie_interrupts_victim_holds_choice_modes_and_releases() {
    let set = build_hold_body_set();

    let mut spots = Spots::new();
    let mut holds = Holds::new();
    let mut c1 = Cursor::new();
    let mut w1 = CharacterWants::default();
    let mut c2 = Cursor::new();
    let mut w2 = CharacterWants::default();
    let mut cv = Cursor::new();
    let mut wv = CharacterWants::default();
    let mut chv = Choice::default();
    let mut outbox = ActOutbox::default();
    let mut ce = Vec::new();
    let mut hr: Vec<HoldRefused> = Vec::new();

    // Victim starts its own routine on tick 1.
    {
        let mut d = ();
        let inp = act_input(
            VICTIM,
            v(0, 0, 0),
            1,
            RouteStatus::None,
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut cv, &mut wv, &mut d, &mut outbox).with_choice(&mut chv);
        start_routine(&set, &inp, &mut st, RoutineId::Named(1), About::Nothing, ())
            .expect("victim start");
    }
    assert!(cv.is_running());

    // Tick 2: HOLDER_2 and HOLDER_1 both request HoldBody(VICTIM) in parallel -> HOLDER_1 wins,
    // HOLDER_2 fails with Taken, and VICTIM's routine ends as Interrupted on the same tick!
    outbox.clear();
    {
        let mut d2 = ();
        let inp2 = act_input(
            HOLDER_2,
            v(0, 0, 0),
            2,
            RouteStatus::None,
            &spots,
            &(),
            &no_entity,
        );
        let mut st2 = ActState::new(&mut c2, &mut w2, &mut d2, &mut outbox).with_holds(&holds);
        start_routine(
            &set,
            &inp2,
            &mut st2,
            RoutineId::Named(0),
            About::Nothing,
            (),
        )
        .expect("h2 start");

        let mut d1 = ();
        let inp1 = act_input(
            HOLDER_1,
            v(0, 0, 0),
            2,
            RouteStatus::None,
            &spots,
            &(),
            &no_entity,
        );
        let mut st1 = ActState::new(&mut c1, &mut w1, &mut d1, &mut outbox).with_holds(&holds);
        start_routine(
            &set,
            &inp1,
            &mut st1,
            RoutineId::Named(0),
            About::Nothing,
            (),
        )
        .expect("h1 start");
    }
    settle_act_pass_with_holds(
        &set,
        &mut spots,
        &mut holds,
        &mut outbox,
        &mut ce,
        &mut hr,
        |body, _holder, sp, h, ob| {
            if body == VICTIM {
                let mut d = ();
                let inp = act_input(
                    VICTIM,
                    v(0, 0, 0),
                    2,
                    RouteStatus::None,
                    sp,
                    &(),
                    &no_entity,
                );
                let mut st = ActState::new(&mut cv, &mut wv, &mut d, ob)
                    .with_choice(&mut chv)
                    .with_holds(h);
                interrupt_held_body(&set, &inp, &mut st);
            }
        },
        |sp, h, ob| {
            let mut d1 = ();
            let inp1 = act_input(
                HOLDER_1,
                v(0, 0, 0),
                2,
                RouteStatus::None,
                sp,
                &(),
                &no_entity,
            );
            let mut st1 = ActState::new(&mut c1, &mut w1, &mut d1, ob).with_holds(h);
            finish_character_hold(&set, &inp1, &mut st1);

            let mut d2 = ();
            let inp2 = act_input(
                HOLDER_2,
                v(0, 0, 0),
                2,
                RouteStatus::None,
                sp,
                &(),
                &no_entity,
            );
            let mut st2 = ActState::new(&mut c2, &mut w2, &mut d2, ob).with_holds(h);
            finish_character_hold(&set, &inp2, &mut st2);
        },
    );

    assert_eq!(
        holds.body_held_by(VICTIM),
        Some((HOLDER_1, HoldMode::Still))
    );
    assert!(c1.is_running());
    assert!(!c2.is_running());
    assert_eq!(
        outbox
            .ended
            .iter()
            .find(|e| e.character == HOLDER_2)
            .map(|e| e.ending),
        Some(Ending::Failed(FailReason::Taken))
    );
    assert!(
        !cv.is_running(),
        "victim's routine interrupted on tick held"
    );
    assert_eq!(
        outbox
            .ended
            .iter()
            .find(|e| e.character == VICTIM)
            .map(|e| e.ending),
        Some(Ending::Interrupted)
    );

    // Victim's choice is held with Why record saying holder has its body.
    verify_hold_modes_and_let_go(
        &set,
        &mut spots,
        &mut holds,
        (&mut c1, &mut w1),
        (&mut cv, &mut chv),
        &mut outbox,
    );

    // Routine ending without LetGo: RoutineEnded names VICTIM, and despawn releases too.
    verify_routine_end_without_let_go_and_despawn(&set, &mut spots, &mut holds, &mut outbox);
}

fn verify_hold_modes_and_let_go(
    set: &RoutineSet<(), (), (), (), ()>,
    spots: &mut Spots,
    holds: &mut Holds,
    holder_state: (&mut Cursor<(), ()>, &mut CharacterWants),
    victim_state: (&mut Cursor<(), ()>, &mut Choice),
    outbox: &mut ActOutbox<()>,
) {
    let (c1, w1) = holder_state;
    let (cv, chv) = victim_state;
    let mut ce: Vec<thrum_npc::ClaimEnded> = Vec::new();
    let mut hr: Vec<HoldRefused> = Vec::new();
    let mut wv = CharacterWants::default();

    // Victim's choice is held with Why record saying holder has its body.
    let mind = Mind {
        cadence: Cadence::every(1).expect("cadence"),
        commitment: Commitment {
            bonus: N::ZERO,
            stay: 0,
        },
        events: &[],
    };
    let mut scoring = Scoring::default();
    let mut why_v = Why::default();
    think_with_routine_and_holds(
        VICTIM,
        (chv, cv),
        Some(holds),
        3,
        &mind,
        &mut scoring,
        |_, _| {},
        Some(&mut why_v),
    );
    assert_eq!(why_v.reason, Some(Reason::HeldByHolder(HOLDER_1)));

    // Starting a routine on a held body is refused with StartRefused::Held.
    {
        let mut d = ();
        let inp = act_input(
            VICTIM,
            v(0, 0, 0),
            3,
            RouteStatus::None,
            spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(cv, &mut wv, &mut d, outbox).with_holds(holds);
        assert_eq!(
            start_routine(set, &inp, &mut st, RoutineId::Named(1), About::Nothing, ()),
            Err(StartRefused::Held)
        );
    }

    // Mover reports for Still, Carried, and Led (even if base mover was ControlFunction!).
    let m_still = decide_mover(BaseMover::ControlFunction, None, holds.body_held_by(VICTIM));
    assert_eq!(
        m_still.host_report(),
        HostMoverReport::HeldStill { holder: HOLDER_1 }
    );
    assert!(!m_still.host_report().should_walk());
    assert!(!m_still.host_report().should_run_control_function());
    let limits = Limits::new(n(4), n(20), n(4), dt()).expect("limits");
    assert!(
        !steer_body(
            m_still,
            Mover::default(),
            v(1, 0, 0),
            Some(SteeringWant::new(Want::Seek(v(5, 0, 0)))),
            limits,
            dt(),
        )
        .is_some()
    );

    // World state round-trip across a hold.
    let enc_held = encode_bytes(holds);
    assert_ne!(enc_held, encode_bytes(&Holds::new()));
    let mut rdr = StateReader::new(&enc_held, 1 << 16).expect("reader");
    let dec = Holds::decode(&mut rdr).expect("decode holds");
    assert_eq!(dec.body_held_by(VICTIM), Some((HOLDER_1, HoldMode::Still)));

    // Carried mode -> HeldAttached, no intent.
    assert!(holds.set_body_mode(VICTIM, HOLDER_1, HoldMode::Carried));
    let m_carried = decide_mover(BaseMover::EngineWalk, None, holds.body_held_by(VICTIM));
    assert_eq!(
        m_carried.host_report(),
        HostMoverReport::HeldAttached { holder: HOLDER_1 }
    );
    assert_eq!(m_carried.host_report().attached_to(), Some(HOLDER_1));
    assert!(!m_carried.runs_steering());

    // Led mode -> HeldWalk, gets intent from holder's steering want.
    assert!(holds.set_body_mode(VICTIM, HOLDER_1, HoldMode::Led));
    let m_led = decide_mover(BaseMover::ControlFunction, None, holds.body_held_by(VICTIM));
    assert_eq!(
        m_led.host_report(),
        HostMoverReport::HeldWalk { holder: HOLDER_1 }
    );
    assert!(m_led.host_report().should_walk());
    assert!(!m_led.host_report().should_run_control_function());
    let led_out = steer_body(
        m_led,
        Mover::default(),
        v(1, 0, 0),
        Some(SteeringWant::new(Want::Seek(v(5, 0, 0)))),
        limits,
        dt(),
    );
    assert!(led_out.walk_intent().is_some());

    // Tick 4: HOLDER_1 finishes wait (2 ticks from tick 2) and runs LetGo -> BodyReleased!
    outbox.clear();
    {
        let mut d1 = ();
        let inp1 = act_input(
            HOLDER_1,
            v(0, 0, 0),
            4,
            RouteStatus::None,
            spots,
            &(),
            &no_entity,
        );
        let mut st1 = ActState::new(c1, w1, &mut d1, outbox).with_holds(holds);
        act_character(set, &inp1, &mut st1);
    }
    settle_act_pass_with_holds(
        set,
        spots,
        holds,
        outbox,
        &mut ce,
        &mut hr,
        |_, _, _, _, _| {},
        |_, _, _| {},
    );
    assert_eq!(holds.body_held_by(VICTIM), None);
    assert_eq!(
        outbox.body_released,
        vec![BodyReleased {
            body: VICTIM,
            former_holder: HOLDER_1,
        }]
    );
    // Victim returns to its earlier mover and wakes to think at its next think pass automatically.
    let mut scored_after = false;
    think_with_routine_and_holds(
        VICTIM,
        (chv, cv),
        Some(holds),
        5,
        &mind,
        &mut scoring,
        |_, _| {
            scored_after = true;
        },
        None,
    );
    assert!(
        scored_after,
        "victim is scored at its next think pass after let-go"
    );
    let m_after = decide_mover(BaseMover::ControlFunction, None, holds.body_held_by(VICTIM));
    assert_eq!(m_after, BodyMover::ControlFunction);
}

fn verify_routine_end_without_let_go_and_despawn(
    set: &RoutineSet<(), (), (), (), ()>,
    spots: &mut Spots,
    holds: &mut Holds,
    outbox: &mut ActOutbox<()>,
) {
    let mut c1 = Cursor::new();
    let mut w1 = CharacterWants::default();
    let mut ce: Vec<thrum_npc::ClaimEnded> = Vec::new();
    let mut hr: Vec<HoldRefused> = Vec::new();

    // Routine ending without LetGo: RoutineEnded names VICTIM, and despawn releases too.
    outbox.clear();
    {
        let mut d1 = ();
        let inp1 = act_input(
            HOLDER_1,
            v(0, 0, 0),
            5,
            RouteStatus::None,
            spots,
            &(),
            &no_entity,
        );
        let mut st1 = ActState::new(&mut c1, &mut w1, &mut d1, outbox).with_holds(holds);
        start_routine(
            set,
            &inp1,
            &mut st1,
            RoutineId::Named(2),
            About::Nothing,
            (),
        )
        .expect("start");
    }
    settle_act_pass_with_holds(
        set,
        spots,
        holds,
        outbox,
        &mut ce,
        &mut hr,
        |_, _, _, _, _| {},
        |sp, h, ob| {
            let mut d1 = ();
            let inp1 = act_input(
                HOLDER_1,
                v(0, 0, 0),
                5,
                RouteStatus::None,
                sp,
                &(),
                &no_entity,
            );
            let mut st1 = ActState::new(&mut c1, &mut w1, &mut d1, ob).with_holds(h);
            finish_character_hold(set, &inp1, &mut st1);
        },
    );
    assert_eq!(
        holds.body_held_by(VICTIM),
        Some((HOLDER_1, HoldMode::Carried))
    );

    outbox.clear();
    {
        let mut d1 = ();
        let inp1 = act_input(
            HOLDER_1,
            v(0, 0, 0),
            6,
            RouteStatus::None,
            spots,
            &(),
            &no_entity,
        );
        let mut st1 = ActState::new(&mut c1, &mut w1, &mut d1, outbox).with_holds(holds);
        act_character(set, &inp1, &mut st1);
    }
    settle_act_pass_with_holds(
        set,
        spots,
        holds,
        outbox,
        &mut ce,
        &mut hr,
        |_, _, _, _, _| {},
        |_, _, _| {},
    );
    assert_eq!(outbox.ended.last().and_then(|e| e.held_body), Some(VICTIM));
    assert_eq!(holds.body_held_by(VICTIM), None);

    // Rule hold + holder despawn releases the held body.
    holds
        .hold_body(VICTIM, HOLDER_1, HoldMode::Still)
        .expect("rule hold");
    outbox.clear();
    {
        let spots_snap = spots.clone();
        let mut d1 = ();
        let inp1 = act_input(
            HOLDER_1,
            v(0, 0, 0),
            7,
            RouteStatus::None,
            &spots_snap,
            &(),
            &no_entity,
        );
        let mut st1 = ActState::new(&mut c1, &mut w1, &mut d1, outbox);
        despawn_character_with_holds(set, &inp1, spots, holds, &mut st1);
    }
    assert_eq!(holds.body_held_by(VICTIM), None);
    assert_eq!(
        outbox.body_released,
        vec![BodyReleased {
            body: VICTIM,
            former_holder: HOLDER_1,
        }]
    );
}

#[test]
fn control_function_character_runs_routine_gets_matching_steering_answer_and_refuses_moving_body() {
    let mut set: RoutineSet<(), (), (), (), ()> = RoutineSet::new();
    set.declare(Routine::named(
        0,
        "bot_errand",
        vec![
            Step::new(
                "claim",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(SpotTag::bit(0)),
                        radius: n(50),
                        least: N::ZERO,
                        owner: None,
                        refuse: None,
                    },
                    keep: false,
                },
            ),
            Step::new(
                "act",
                StepKind::ActivityFor {
                    activity: Arg::Value(ActivityId(1)),
                    duration: Arg::Value(1),
                },
            ),
            Step::new(
                "wave",
                StepKind::Gesture {
                    gesture: Arg::Value(GestureId(2)),
                    duration: Arg::Value(1).into(),
                },
            ),
            Step::new(
                "walk",
                StepKind::GoTo {
                    target: GoTarget::Point(v(10, 0, 0)),
                    arrival: n(1),
                    pace: None,
                    filter: None,
                    succeed_when_gone: false,
                },
            ),
        ],
    ))
    .expect("bot_errand");
    set.declare(Routine::named(
        1,
        "leap_routine",
        vec![
            Step::new(
                "leap",
                StepKind::Custom {
                    run: run_custom_move,
                    end: None,
                },
            )
            .moving_body(),
        ],
    ))
    .expect("leap_routine");

    let mut spots = Spots::new();
    spots
        .place(
            Owner::Piece(0),
            Pose::at(v(10, 0, 0)),
            &[Spot::at(v(0, 0, 0), SpotTag::bit(0))],
        )
        .expect("spot");

    let mut cursor = Cursor::new();
    let mut wants = CharacterWants::default();
    let mut outbox = ActOutbox::default();
    let mut holds = Holds::new();
    let mut ce = Vec::new();
    let mut hr = Vec::new();

    // Routine holding a moves_body step is refused on a ControlFunction character.
    {
        let mut d = ();
        let inp = act_input(
            PLAYER,
            v(0, 0, 0),
            1,
            RouteStatus::None,
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut cursor, &mut wants, &mut d, &mut outbox)
            .with_base_mover(BaseMover::ControlFunction);
        assert_eq!(
            start_routine(&set, &inp, &mut st, RoutineId::Named(1), About::Nothing, ()),
            Err(StartRefused::ControlFunctionCannotMoveBody)
        );
    }

    // Normal routine runs claim, activity, gesture, and go-to on ControlFunction character.
    {
        let mut d = ();
        let inp = act_input(
            PLAYER,
            v(0, 0, 0),
            1,
            RouteStatus::None,
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut cursor, &mut wants, &mut d, &mut outbox)
            .with_base_mover(BaseMover::ControlFunction);
        start_routine(&set, &inp, &mut st, RoutineId::Named(0), About::Nothing, ())
            .expect("start bot");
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
            let mut d = ();
            let inp = act_input(
                PLAYER,
                v(0, 0, 0),
                1,
                RouteStatus::None,
                sp,
                &(),
                &no_entity,
            );
            let mut st = ActState::new(&mut cursor, &mut wants, &mut d, ob)
                .with_holds(h)
                .with_base_mover(BaseMover::ControlFunction);
            finish_character_hold(&set, &inp, &mut st);
        },
    );
    assert_eq!(wants.activity(), Some(ActivityId(1)));

    // Tick 2 -> gesture, Tick 3 -> go-to sets steering want.
    for tick in 2..=3 {
        let mut d = ();
        let inp = act_input(
            PLAYER,
            v(0, 0, 0),
            tick,
            RouteStatus::None,
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut cursor, &mut wants, &mut d, &mut outbox)
            .with_base_mover(BaseMover::ControlFunction);
        act_character(&set, &inp, &mut st);
    }
    let go_want = wants.steering().expect("go-to sets steering want");
    verify_control_function_steering_matches_engine_walk(go_want);
}

fn verify_control_function_steering_matches_engine_walk(go_want: SteeringWant) {
    // Compare SteeringAnswer for ControlFunction vs Intent for EngineWalk with an obstacle body
    // standing directly in the way: they must be identical!
    let half = N::ONE / n(2);
    let colliders = [
        Collider {
            slot: 0,
            shape: Shape::Sphere {
                center: v(0, 0, 0),
                radius: half,
            },
        },
        Collider {
            slot: 1,
            shape: Shape::Sphere {
                center: v(2, 0, 0),
                radius: half,
            },
        },
    ];
    let mut index = ColliderIndex::default();
    index.build(&colliders).expect("index");
    let members = [(0, v(0, 0, 0)), (1, v(2, 0, 0))];
    let group = Group {
        radius: n(10),
        count: 8,
    };
    let mut np = NeighbourPass::default();
    let exec = executor(false);
    let _ = np.gather_3d(group, &index, &members, exec).expect("gather");
    let limits = Limits::new(n(4), n(20), n(4), dt()).expect("limits");
    let prev_facing = v(1, 0, 0);
    let edges = EdgeList::new(EdgeKind::Wall, Vec::new());
    let settings = AvoidSettings::new(n(2), n(2), dt()).expect("settings");

    let run_with_base = |base: BaseMover| {
        let mover0 = decide_mover(base, Some(go_want), None);
        let mover1 = decide_mover(
            BaseMover::EngineWalk,
            Some(SteeringWant::new(Want::Stop)),
            None,
        );
        let out0 = steer_body(
            mover0,
            Mover {
                position: v(0, 0, 0),
                velocity: v(1, 0, 0),
            },
            prev_facing,
            Some(go_want),
            limits,
            dt(),
        );
        let v0 = out0.any_intent().expect("intent").velocity;
        let req0 = AvoidRequest {
            me: Avoider {
                position: Vector {
                    x: N::ZERO,
                    y: N::ZERO,
                },
                velocity: Vector {
                    x: N::ONE,
                    y: N::ZERO,
                },
                radius: half,
                avoids: true,
                priority: 0,
                order: 0,
                remaining: N::ZERO,
            },
            wanted: Vector { x: v0.x, y: v0.z },
            speed: limits.speed(),
        };
        let req1 = AvoidRequest {
            me: Avoider {
                position: Vector {
                    x: n(2),
                    y: N::ZERO,
                },
                velocity: Vector {
                    x: N::ZERO,
                    y: N::ZERO,
                },
                radius: half,
                avoids: false,
                priority: 0,
                order: 1,
                remaining: N::ZERO,
            },
            wanted: Vector {
                x: N::ZERO,
                y: N::ZERO,
            },
            speed: limits.speed(),
        };
        let mut ap = AvoidancePass::default();
        let _ = ap
            .solve_with_movers(
                &[Some(req0), Some(req1)],
                &[mover0, mover1],
                &np,
                |nb| {
                    if nb.slot == 0 {
                        (req0.me, mover0)
                    } else {
                        (req1.me, mover1)
                    }
                },
                &edges,
                settings,
                exec,
            )
            .expect("avoid");
        (mover0.host_report(), ap.output_for_3d(0, prev_facing))
    };

    let (rep_ctrl, out_ctrl) = run_with_base(BaseMover::ControlFunction);
    let (rep_walk, out_walk) = run_with_base(BaseMover::EngineWalk);

    assert!(!rep_ctrl.should_walk());
    assert!(rep_walk.should_walk());
    let ans = out_ctrl.steering_answer().expect("steering answer");
    let walk = out_walk.walk_intent().expect("walk intent");
    assert_eq!(ans.velocity, walk.velocity);
    assert_eq!(ans.facing, walk.facing);
}

#[test]
fn held_body_wakes_on_release_clears_after_let_go_no_leaks_and_refuses_control_fn_crossing() {
    let mut set: RoutineSet<(), (), (), (), ()> = RoutineSet::new();
    set.declare(Routine::named(
        0,
        "pin_and_let_go",
        vec![
            Step::new(
                "hold",
                StepKind::HoldBody {
                    target: EntityTarget::Entity(VICTIM),
                    mode: HoldMode::Still,
                },
            ),
            Step::new(
                "wait",
                StepKind::Wait {
                    duration: Arg::Value(1),
                },
            ),
            Step::new("let_go", StepKind::LetGo),
        ],
    ))
    .expect("pin_and_let_go");
    set.declare(Routine::for_option(
        thrum_npc::OptionId(0),
        "opt0",
        vec![Step::new(
            "wait",
            StepKind::Wait {
                duration: Arg::Value(20),
            },
        )],
    ))
    .expect("opt0");
    set.declare(Routine::named(
        1,
        "consecutive_and_sub_holds",
        vec![
            Step::new(
                "sub",
                StepKind::SubRoutine {
                    steps: vec![Step::new(
                        "sub_hold",
                        StepKind::HoldBody {
                            target: EntityTarget::Entity(VICTIM),
                            mode: HoldMode::Still,
                        },
                    )],
                    repeat: thrum_npc::Repeat::Times(1),
                },
            ),
            Step::new(
                "hold_a",
                StepKind::HoldBody {
                    target: EntityTarget::Entity(VICTIM),
                    mode: HoldMode::Still,
                },
            ),
            Step::new(
                "hold_b",
                StepKind::HoldBody {
                    target: EntityTarget::Entity(Entity(99)),
                    mode: HoldMode::Still,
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
    .expect("consecutive_and_sub_holds");
    set.declare(Routine::named(
        2,
        "go_cf",
        vec![Step::new(
            "go",
            StepKind::GoTo {
                target: GoTarget::Point(v(20, 0, 0)),
                arrival: n(1),
                pace: None,
                filter: None,
                succeed_when_gone: false,
            },
        )],
    ))
    .expect("go_cf");

    verify_off_cadence_wake_and_let_go_payload(&set);
    verify_subroutine_and_consecutive_hold_body_no_leaks(&set);
    verify_control_fn_refuses_link_crossing(&set);
}

fn verify_off_cadence_wake_and_let_go_payload(set: &RoutineSet<(), (), (), (), ()>) {
    let mut spots = Spots::new();
    let mut holds = Holds::new();
    let (mut c1, mut w1) = (Cursor::new(), CharacterWants::default());
    let (mut cv, mut wv) = (Cursor::new(), CharacterWants::default());
    let mut chv = Choice {
        number: 1,
        option: Some(thrum_npc::OptionId(0)),
        since: 1,
        ..Choice::default()
    };
    let mut outbox = ActOutbox::default();
    let (mut ce, mut hr) = (Vec::new(), Vec::new());

    {
        let mut d = ();
        let inp = act_input(
            VICTIM,
            v(0, 0, 0),
            1,
            RouteStatus::None,
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut cv, &mut wv, &mut d, &mut outbox).with_choice(&mut chv);
        act_character(set, &inp, &mut st);
    }
    outbox.clear();
    {
        let mut d = ();
        let inp = act_input(
            HOLDER_1,
            v(0, 0, 0),
            2,
            RouteStatus::None,
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut c1, &mut w1, &mut d, &mut outbox).with_holds(&holds);
        start_routine(set, &inp, &mut st, RoutineId::Named(0), About::Nothing, ()).expect("start");
    }
    settle_act_pass_with_holds(
        set,
        &mut spots,
        &mut holds,
        &mut outbox,
        &mut ce,
        &mut hr,
        |body, _, sp, h, ob| {
            if body == VICTIM {
                let mut dv = ();
                let inp = act_input(
                    VICTIM,
                    v(0, 0, 0),
                    2,
                    RouteStatus::None,
                    sp,
                    &(),
                    &no_entity,
                );
                let mut st = ActState::new(&mut cv, &mut wv, &mut dv, ob)
                    .with_choice(&mut chv)
                    .with_holds(h);
                interrupt_held_body(set, &inp, &mut st);
            }
        },
        |sp, h, ob| {
            let mut d = ();
            let inp = act_input(
                HOLDER_1,
                v(0, 0, 0),
                2,
                RouteStatus::None,
                sp,
                &(),
                &no_entity,
            );
            let mut st = ActState::new(&mut c1, &mut w1, &mut d, ob).with_holds(h);
            finish_character_hold(set, &inp, &mut st);
        },
    );
    outbox.clear();
    {
        let mut d = ();
        let inp = act_input(
            HOLDER_1,
            v(0, 0, 0),
            3,
            RouteStatus::None,
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut c1, &mut w1, &mut d, &mut outbox).with_holds(&holds);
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
    assert_eq!(holds.body_held_by(VICTIM), None);
    assert_eq!(
        outbox.ended.last().map(|e| (e.ending, e.held_body)),
        Some((Ending::Succeeded, None)),
        "RoutineEnded.held_body must be None after LetGo"
    );

    let mind = Mind {
        cadence: Cadence::every(5).expect("cadence"),
        commitment: Commitment {
            bonus: N::ONE / n(2),
            stay: 10,
        },
        events: &[],
    };
    let mut scoring = Scoring::default();
    let mut scored = false;
    let ran = think_with_routine_and_holds(
        VICTIM,
        (&mut chv, &mut cv),
        Some(&holds),
        4,
        &mind,
        &mut scoring,
        |_, s| {
            scored = true;
            let _ =
                s.score(thrum_npc::OptionId(0))
                    .by("old", N::ONE / n(2), thrum_npc::Curve::plain());
            let _ =
                s.score(thrum_npc::OptionId(1))
                    .by("new", n(3) / n(4), thrum_npc::Curve::plain());
        },
        None,
    );
    assert!(
        ran && scored,
        "released body must score automatically on its next think pass"
    );
    assert_eq!(chv.option, Some(thrum_npc::OptionId(1)));
}

fn verify_subroutine_and_consecutive_hold_body_no_leaks(set: &RoutineSet<(), (), (), (), ()>) {
    let mut spots = Spots::new();
    let mut holds = Holds::new();
    let (mut c1, mut w1) = (Cursor::new(), CharacterWants::default());
    let mut outbox = ActOutbox::default();
    let (mut ce, mut hr) = (Vec::new(), Vec::new());

    {
        let mut d = ();
        let inp = act_input(
            HOLDER_1,
            v(0, 0, 0),
            5,
            RouteStatus::None,
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut c1, &mut w1, &mut d, &mut outbox).with_holds(&holds);
        start_routine(set, &inp, &mut st, RoutineId::Named(1), About::Nothing, ()).expect("start");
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
            let mut d = ();
            let inp = act_input(
                HOLDER_1,
                v(0, 0, 0),
                5,
                RouteStatus::None,
                sp,
                &(),
                &no_entity,
            );
            let mut st = ActState::new(&mut c1, &mut w1, &mut d, ob).with_holds(h);
            finish_character_hold(set, &inp, &mut st);
        },
    );
    assert_eq!(holds.body_held_by(VICTIM), None);
    assert_eq!(
        holds.body_held_by(Entity(99)),
        Some((HOLDER_1, HoldMode::Still))
    );
    outbox.clear();
    {
        let mut d = ();
        let inp = act_input(
            HOLDER_1,
            v(0, 0, 0),
            6,
            RouteStatus::None,
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut c1, &mut w1, &mut d, &mut outbox).with_holds(&holds);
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

fn verify_control_fn_refuses_link_crossing(set: &RoutineSet<(), (), (), (), ()>) {
    let spots = Spots::new();
    let (mut cf_c, mut cf_w) = (Cursor::new(), CharacterWants::default());
    let mut outbox = ActOutbox::default();
    let mut d = ();
    let inp = act_input(
        PLAYER,
        v(0, 0, 0),
        1,
        RouteStatus::LinkAhead(thrum_npc::NavLink {
            kind: thrum_npc::NavLinkKind(0),
            start: v(5, 0, 0),
            end: v(10, 0, 0),
        }),
        &spots,
        &(),
        &no_entity,
    );
    let mut st = ActState::new(&mut cf_c, &mut cf_w, &mut d, &mut outbox)
        .with_base_mover(BaseMover::ControlFunction);
    start_routine(set, &inp, &mut st, RoutineId::Named(2), About::Nothing, ()).expect("start");
    assert_eq!(
        outbox.ended.last().map(|e| e.ending),
        Some(Ending::Failed(FailReason::NoWay))
    );
    assert_eq!(outbox.default_crossings, []);
    assert_ne!(cf_w.steering().map(|s| s.want), Some(Want::MovedByGame));
}
