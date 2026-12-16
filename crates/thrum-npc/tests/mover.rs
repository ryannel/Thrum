//! WP11.1: A body has one mover, decided in one place, read by steering, avoidance, and the host
//! report; world state encodes and decodes it; one worker and many give the same bits.

use thrum_core::profile::{Number as N, StateDecode, StateReader, Vector};
use thrum_npc::{
    About, ActOutbox, ActState, AvoidRequest, AvoidSettings, AvoidancePass, Avoider, BaseMover,
    BodyMover, CharacterWants, Cursor, CustomStepCtx, EdgeKind, EdgeList, Entity, Group,
    HostMoverReport, Limits, Mover, MoverState, NeighbourPass, OptionId, RouteStatus, Routine,
    RoutineId, RoutineSet, Spots, SteeringOutput, SteeringWant, Step, StepKind, StepOutcome, Want,
    act_character, decide_mover, start_routine, steer_body,
};
use thrum_sim3d::{Collider, ColliderIndex, Shape, Vector3 as V};

use crate::support::{act_input, dt, encode_bytes, executor, n, no_entity, v};

fn half() -> N {
    N::ONE / n(2)
}

fn three_body_fixture(
    many: bool,
    wants: [Option<SteeringWant>; 3],
    bases: [BaseMover; 3],
) -> ([BodyMover; 3], [SteeringOutput; 3], [HostMoverReport; 3]) {
    let positions = [v(0, 0, 0), v(2, 0, 0), v(4, 0, 0)];
    let velocities = [v(1, 0, 0), v(0, 0, 0), v(-1, 0, 0)];
    let colliders: Vec<Collider> = positions
        .iter()
        .enumerate()
        .map(|(i, &pos)| Collider {
            slot: u32::try_from(i).expect("slot"),
            shape: Shape::Sphere {
                center: pos,
                radius: half(),
            },
        })
        .collect();
    let mut index = ColliderIndex::default();
    index.build(&colliders).expect("index");
    let members: Vec<(u32, V)> = positions
        .iter()
        .enumerate()
        .map(|(i, &pos)| (u32::try_from(i).expect("slot"), pos))
        .collect();

    let group = Group {
        radius: n(10),
        count: 8,
    };
    let mut pass = NeighbourPass::default();
    let exec = executor(many);
    let _ = pass
        .gather_3d(group, &index, &members, exec)
        .expect("gather");

    let limits = Limits::new(n(4), n(20), n(4), dt()).expect("limits");
    let prev_facing = V::new(N::ONE, N::ZERO, N::ZERO);

    let movers = [
        decide_mover(bases[0], wants[0], None),
        decide_mover(bases[1], wants[1], None),
        decide_mover(bases[2], wants[2], None),
    ];
    let reports = [
        movers[0].host_report(),
        movers[1].host_report(),
        movers[2].host_report(),
    ];

    let mut steer_outputs = [SteeringOutput::None; 3];
    let mut requests: Vec<Option<AvoidRequest>> = Vec::with_capacity(3);
    for i in 0..3 {
        let me = Mover {
            position: positions[i],
            velocity: velocities[i],
        };
        let out = steer_body(movers[i], me, prev_facing, wants[i], limits, dt());
        steer_outputs[i] = out;
        if let Some(intent) = out.any_intent() {
            requests.push(Some(AvoidRequest {
                me: Avoider {
                    position: Vector {
                        x: positions[i].x,
                        y: positions[i].z,
                    },
                    velocity: Vector {
                        x: velocities[i].x,
                        y: velocities[i].z,
                    },
                    radius: half(),
                    avoids: true,
                    priority: 0,
                    order: u32::try_from(i).expect("order"),
                    remaining: N::ZERO,
                },
                wanted: Vector {
                    x: intent.velocity.x,
                    y: intent.velocity.z,
                },
                speed: limits.speed(),
            }));
        } else {
            requests.push(None);
        }
    }

    let mut avoid_pass = AvoidancePass::default();
    let edges = EdgeList::new(EdgeKind::Wall, Vec::new());
    let settings = AvoidSettings::new(n(2), n(2), dt()).expect("settings");
    let _ = avoid_pass
        .solve_with_movers(
            &requests,
            &movers,
            &pass,
            |nb| {
                let idx = nb.slot as usize;
                (
                    Avoider {
                        position: Vector {
                            x: positions[idx].x,
                            y: positions[idx].z,
                        },
                        velocity: Vector {
                            x: velocities[idx].x,
                            y: velocities[idx].z,
                        },
                        radius: half(),
                        avoids: true,
                        priority: 0,
                        order: nb.slot,
                        remaining: N::ZERO,
                    },
                    movers[idx],
                )
            },
            &edges,
            settings,
            exec,
        )
        .expect("avoid");

    let final_outputs = [
        avoid_pass.output_for_3d(0, prev_facing),
        avoid_pass.output_for_3d(1, prev_facing),
        avoid_pass.output_for_3d(2, prev_facing),
    ];

    (movers, final_outputs, reports)
}

#[test]
fn moved_by_game_gets_no_intent_and_passer_takes_whole_responsibility() {
    let wants = [
        Some(SteeringWant::new(Want::Seek(v(10, 0, 0)))),
        Some(SteeringWant::new(Want::MovedByGame)),
        Some(SteeringWant::new(Want::Seek(v(-10, 0, 0)))),
    ];
    let bases = [
        BaseMover::EngineWalk,
        BaseMover::EngineWalk,
        BaseMover::EngineWalk,
    ];
    let (movers_s, outs_s, reports_s) = three_body_fixture(false, wants, bases);
    let (movers_p, outs_p, reports_p) = three_body_fixture(true, wants, bases);

    assert_eq!(movers_s, movers_p);
    assert_eq!(outs_s, outs_p);
    assert_eq!(reports_s, reports_p);

    // Body 1 is moved by the game: no intent written, host told not to walk it.
    assert_eq!(movers_s[1], BodyMover::Game);
    assert_eq!(reports_s[1], HostMoverReport::MovedByGame);
    assert!(!reports_s[1].should_walk());
    assert_eq!(outs_s[1], SteeringOutput::None);

    // Body 0 passing body 1 must deflect sideways (taking the whole responsibility, as for a
    // non-avoiding body), not go straight through z=0.
    let passer = outs_s[0].walk_intent().expect("passer gets walk intent");
    assert_ne!(
        passer.velocity.z,
        N::ZERO,
        "passer must deflect around body moved by game"
    );

    // Replace MovedByGame with Seek: on that tick body 1 gets an intent again and is walked.
    let mut replaced = wants;
    replaced[1] = Some(SteeringWant::new(Want::Seek(v(2, 0, 10))));
    let (movers2, outs2, reports2) = three_body_fixture(false, replaced, bases);
    assert_eq!(movers2[1], BodyMover::EngineWalk);
    assert_eq!(reports2[1], HostMoverReport::Walk);
    assert!(reports2[1].should_walk());
    assert!(outs2[1].walk_intent().is_some());
}

#[test]
fn control_function_body_gets_intent_and_is_not_walked() {
    let wants = [
        Some(SteeringWant::new(Want::Seek(v(10, 0, 0)))),
        Some(SteeringWant::new(Want::Seek(v(2, 0, 10)))),
        Some(SteeringWant::new(Want::Seek(v(-10, 0, 0)))),
    ];
    let bases = [
        BaseMover::EngineWalk,
        BaseMover::ControlFunction,
        BaseMover::EngineWalk,
    ];
    let (movers, outs, reports) = three_body_fixture(false, wants, bases);
    assert_eq!(movers[1], BodyMover::ControlFunction);
    assert_eq!(reports[1], HostMoverReport::ControlFunction);
    assert!(!reports[1].should_walk());
    assert!(reports[1].should_run_control_function());
    assert!(outs[1].walk_intent().is_none());
    let answer = outs[1]
        .steering_answer()
        .expect("control-function body gets steering answer when it has a want");
    assert!(answer.velocity.z > N::ZERO);
    assert!(outs[1].any_intent().is_some());
}

fn run_climb_step(
    _ctx: &mut CustomStepCtx<'_, (), u32, (), ()>,
    state: &mut u32,
    _ticks: u64,
) -> StepOutcome {
    *state += 1;
    if *state >= 3 {
        StepOutcome::Succeeded
    } else {
        StepOutcome::Running
    }
}

fn run_fail_step(
    _ctx: &mut CustomStepCtx<'_, (), u32, (), ()>,
    state: &mut u32,
    _ticks: u64,
) -> StepOutcome {
    *state += 1;
    if *state >= 2 {
        StepOutcome::Failed(thrum_npc::FailReason::Game(1))
    } else {
        StepOutcome::Running
    }
}

fn run_forever_step(
    _ctx: &mut CustomStepCtx<'_, (), u32, (), ()>,
    _state: &mut u32,
    _ticks: u64,
) -> StepOutcome {
    StepOutcome::Running
}

#[test]
fn moving_body_step_sets_moved_by_game_and_restores_want_on_all_four_endings() {
    let mut set: RoutineSet<(), u32, u32, (), ()> = RoutineSet::new();
    set.declare(Routine::named(
        0,
        "succeed",
        vec![
            Step::new(
                "climb",
                StepKind::Custom {
                    run: run_climb_step,
                    end: None,
                },
            )
            .moving_body(),
        ],
    ))
    .expect("declare");
    set.declare(Routine::named(
        1,
        "fail",
        vec![
            Step::new(
                "slip",
                StepKind::Custom {
                    run: run_fail_step,
                    end: None,
                },
            )
            .moving_body(),
        ],
    ))
    .expect("declare");
    set.declare(Routine::named(
        2,
        "timeout",
        vec![
            Step::new(
                "hang",
                StepKind::Custom {
                    run: run_forever_step,
                    end: None,
                },
            )
            .moving_body()
            .with_time_limit(2),
        ],
    ))
    .expect("declare");
    set.declare(Routine::named(
        3,
        "interrupt",
        vec![
            Step::new(
                "leap",
                StepKind::Custom {
                    run: run_forever_step,
                    end: None,
                },
            )
            .moving_body(),
        ],
    ))
    .expect("declare");
    set.declare(Routine::for_option(
        OptionId(0),
        "other",
        vec![Step::new(
            "wait",
            StepKind::Wait {
                duration: thrum_npc::Arg::Value(5),
            },
        )],
    ))
    .expect("declare");

    let prior = SteeringWant::new(Want::Seek(v(9, 0, 0)));
    let spots = Spots::new();

    // 1. Succeeded, 2. Failed, 3. TimedOut
    for routine_id in [
        RoutineId::Named(0),
        RoutineId::Named(1),
        RoutineId::Named(2),
    ] {
        let mut cursor = Cursor::new();
        let mut wants = CharacterWants::default();
        wants.write_steering(Some(prior));
        let mut cdata = 0_u32;
        let mut outbox = ActOutbox::default();

        let inp1 = act_input(
            Entity(1),
            v(0, 0, 0),
            1,
            RouteStatus::None,
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut cursor, &mut wants, &mut cdata, &mut outbox);
        start_routine(&set, &inp1, &mut st, routine_id, About::Nothing, ()).expect("start");
        assert_eq!(
            decide_mover(BaseMover::EngineWalk, wants.steering(), None),
            BodyMover::Game,
            "moved by game on start tick for {routine_id:?}"
        );

        for tick in 2..=6 {
            let inp = act_input(
                Entity(1),
                v(0, 0, 0),
                tick,
                RouteStatus::None,
                &spots,
                &(),
                &no_entity,
            );
            let mut st = ActState::new(&mut cursor, &mut wants, &mut cdata, &mut outbox);
            act_character(&set, &inp, &mut st);
            if cursor.is_running() {
                assert_eq!(
                    decide_mover(BaseMover::EngineWalk, wants.steering(), None),
                    BodyMover::Game
                );
            }
        }
        assert!(!cursor.is_running());
        assert_eq!(wants.steering(), Some(prior));
        assert_eq!(
            decide_mover(BaseMover::EngineWalk, wants.steering(), None),
            BodyMover::EngineWalk
        );
    }

    // 4. Interrupted (by starting another routine)
    {
        let mut cursor = Cursor::new();
        let mut wants = CharacterWants::default();
        wants.write_steering(Some(prior));
        let mut cdata = 0_u32;
        let mut outbox = ActOutbox::default();

        let inp1 = act_input(
            Entity(1),
            v(0, 0, 0),
            1,
            RouteStatus::None,
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut cursor, &mut wants, &mut cdata, &mut outbox);
        start_routine(
            &set,
            &inp1,
            &mut st,
            RoutineId::Named(3),
            About::Nothing,
            (),
        )
        .expect("start");
        assert_eq!(
            decide_mover(BaseMover::EngineWalk, wants.steering(), None),
            BodyMover::Game
        );

        let inp2 = act_input(
            Entity(1),
            v(0, 0, 0),
            2,
            RouteStatus::None,
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut cursor, &mut wants, &mut cdata, &mut outbox);
        start_routine(
            &set,
            &inp2,
            &mut st,
            RoutineId::Option(OptionId(0)),
            About::Nothing,
            (),
        )
        .expect("interrupt with wait routine");
        assert_eq!(wants.steering(), Some(prior));
        assert_eq!(
            decide_mover(BaseMover::EngineWalk, wants.steering(), None),
            BodyMover::EngineWalk
        );
    }
}

#[test]
fn mover_is_world_state_and_round_trips() {
    let mut state = MoverState::new(BaseMover::EngineWalk);
    let before = encode_bytes(&state);

    state.resolve(Some(SteeringWant::new(Want::MovedByGame)), None);
    let during = encode_bytes(&state);
    assert_ne!(before, during);

    let mut reader = StateReader::new(&before, 1 << 16).expect("reader");
    let decoded = MoverState::decode(&mut reader).expect("decode before");
    assert_eq!(decoded.current, BodyMover::EngineWalk);
    assert_eq!(decoded.host_report(), HostMoverReport::Walk);

    let mut reader2 = StateReader::new(&during, 1 << 16).expect("reader");
    let decoded2 = MoverState::decode(&mut reader2).expect("decode during");
    assert_eq!(decoded2.current, BodyMover::Game);
    assert_eq!(decoded2.host_report(), HostMoverReport::MovedByGame);
}
