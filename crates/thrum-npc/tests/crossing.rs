//! WP11.2: Crossings and gates run inside GoTo, ClaimAndGo, and Pursue; default crossing and
//! default gate open; depth limit with crossings; exit activity refused inside crossing/gate.

use thrum_npc::{
    About, ActOutbox, ActState, ActivityId, Arg, BaseMover, BodyMover, CharacterWants, Choice,
    ClaimTarget, Cursor, CustomStepCtx, Ending, Entity, FailReason, GoTarget, NavGate, NavGateId,
    NavGateKind, NavLink, NavLinkKind, OptionId, Owner, Pose, Repeat, RouteStatus, Routine,
    RoutineError, RoutineId, RoutineSet, Spot, SpotTag, Spots, Step, StepKind, StepOutcome,
    act_character, decide_mover, finish_character_claim, settle_act_pass, start_routine,
};
use thrum_sim3d::Vector3 as V;

use crate::support::{act_input, n, no_entity, v};

const LADDER: NavLinkKind = NavLinkKind(1);
const BRIDGE: NavLinkKind = NavLinkKind(2);
const BARRED_GATE: NavGateKind = NavGateKind(1);
const PLAIN_GATE: NavGateKind = NavGateKind(2);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct ClimbData {
    seen_start: Option<V>,
    seen_end: Option<V>,
    seen_gate_open: Option<bool>,
    fail_on_tick: Option<u32>,
}

fn climb_run(
    ctx: &mut CustomStepCtx<'_, (), ClimbData, (), ()>,
    state: &mut u32,
    _ticks: u64,
) -> StepOutcome {
    *state += 1;
    let (link, gate) = {
        let view = ctx.view();
        (view.link, view.gate)
    };
    if let Some(link) = link {
        ctx.character_data.seen_start = Some(link.start);
        ctx.character_data.seen_end = Some(link.end);
    }
    if let Some(gate) = gate {
        ctx.character_data.seen_gate_open = Some(gate.open);
    }
    if ctx.character_data.fail_on_tick == Some(*state) {
        return StepOutcome::Failed(FailReason::Game(7));
    }
    if *state >= 3 {
        StepOutcome::Succeeded
    } else {
        StepOutcome::Running
    }
}

fn run_forever(
    _ctx: &mut CustomStepCtx<'_, (), ClimbData, (), ()>,
    _state: &mut u32,
    _ticks: u64,
) -> StepOutcome {
    StepOutcome::Running
}

fn build_crossing_set() -> RoutineSet<(), ClimbData, u32, (), ()> {
    let mut set = RoutineSet::new();
    set.declare(Routine::for_crossing(
        LADDER,
        "climb ladder",
        vec![Step::new(
            "climb",
            StepKind::Custom {
                run: climb_run,
                end: None,
            },
        )],
    ))
    .expect("declare ladder crossing");
    set.declare(Routine::for_gate(
        BARRED_GATE,
        "smash gate",
        vec![Step::new(
            "smash",
            StepKind::Custom {
                run: climb_run,
                end: None,
            },
        )],
    ))
    .expect("declare gate routine");
    set.declare(Routine::named(
        0,
        "go_errand",
        vec![Step::new(
            "walk",
            StepKind::GoTo {
                target: GoTarget::Point(v(20, 0, 0)),
                arrival: n(1),
                pace: None,
                filter: None,
                succeed_when_gone: false,
            },
        )],
    ))
    .expect("go_errand");
    set.declare(Routine::named(
        1,
        "claim_errand",
        vec![Step::new(
            "claim_walk",
            StepKind::ClaimAndGo {
                target: ClaimTarget::Nearest {
                    tag: Arg::Value(SpotTag::bit(0)),
                    radius: n(50),
                    least: thrum_core::profile::Number::ZERO,
                    owner: None,
                    refuse: None,
                },
                arrival: n(1),
                pace: None,
                filter: None,
                keep: false,
            },
        )],
    ))
    .expect("claim_errand");
    set.declare(Routine::named(
        2,
        "pursue_errand",
        vec![Step::new(
            "chase",
            StepKind::Pursue {
                target: GoTarget::Point(v(20, 0, 0)),
                arrival: n(1),
                horizon: n(1),
                pace: None,
                filter: None,
                succeed_when_gone: false,
            },
        )],
    ))
    .expect("pursue_errand");
    set
}

#[test]
fn declared_crossing_default_crossing_and_gates_work_for_goto_claim_and_pursue() {
    let set = build_crossing_set();
    let mut spots = Spots::new();
    spots
        .place(
            Owner::Piece(0),
            Pose::at(v(20, 0, 0)),
            &[Spot::at(v(0, 0, 0), SpotTag::bit(0))],
        )
        .expect("place spot");

    let link = NavLink {
        kind: LADDER,
        start: v(5, 0, 0),
        end: v(5, 4, 0),
    };
    let default_link = NavLink {
        kind: BRIDGE,
        start: v(10, 4, 0),
        end: v(14, 4, 0),
    };
    let custom_gate = NavGate {
        id: NavGateId(1),
        kind: BARRED_GATE,
        open: false,
        at_stop: true,
    };
    let plain_gate = NavGate {
        id: NavGateId(2),
        kind: PLAIN_GATE,
        open: false,
        at_stop: true,
    };

    for routine_id in [
        RoutineId::Named(0),
        RoutineId::Named(1),
        RoutineId::Named(2),
    ] {
        run_crossing_and_gate_sequence(
            &set,
            &spots,
            routine_id,
            link,
            default_link,
            custom_gate,
            plain_gate,
        );
    }
}

fn run_crossing_and_gate_sequence(
    set: &RoutineSet<(), ClimbData, u32, (), ()>,
    spots: &Spots,
    routine_id: RoutineId,
    link: NavLink,
    default_link: NavLink,
    custom_gate: NavGate,
    plain_gate: NavGate,
) {
    let mut spots_local = spots.clone();
    let mut cursor = Cursor::new();
    let mut wants = CharacterWants::default();
    let mut choice = Choice::default();
    let mut data = ClimbData::default();
    let mut outbox = ActOutbox::default();

    // Tick 1: start routine (for ClaimAndGo, settle claim in Phase 2).
    let inp1 = act_input(
        Entity(1),
        v(0, 0, 0),
        1,
        RouteStatus::None,
        &spots_local,
        &(),
        &no_entity,
    );
    let mut st =
        ActState::new(&mut cursor, &mut wants, &mut data, &mut outbox).with_choice(&mut choice);
    start_routine(set, &inp1, &mut st, routine_id, About::Nothing, ()).expect("start");
    let mut claim_ended = Vec::new();
    settle_act_pass(
        set,
        &mut spots_local,
        &mut outbox,
        &mut claim_ended,
        |sp, ob| {
            let inp = act_input(
                Entity(1),
                v(0, 0, 0),
                1,
                RouteStatus::None,
                sp,
                &(),
                &no_entity,
            );
            let mut st =
                ActState::new(&mut cursor, &mut wants, &mut data, ob).with_choice(&mut choice);
            finish_character_claim(set, &inp, &mut st);
        },
    );

    // Tick 2..4: meet LADDER link -> declared crossing runs 3 ticks, reads both ends, moves by game, holds choice.
    for tick in 2..=3 {
        outbox.clear();
        let inp = act_input(
            Entity(1),
            v(5, 0, 0),
            tick,
            RouteStatus::LinkAhead(link),
            &spots_local,
            &(),
            &no_entity,
        );
        let mut st =
            ActState::new(&mut cursor, &mut wants, &mut data, &mut outbox).with_choice(&mut choice);
        act_character(set, &inp, &mut st);
        assert_eq!(data.seen_start, Some(link.start));
        assert_eq!(data.seen_end, Some(link.end));
        assert_eq!(
            decide_mover(BaseMover::EngineWalk, wants.steering(), None),
            BodyMover::Game
        );
        assert!(cursor.step_holding_choice, "choice held during crossing");
    }
    // Tick 4: crossing finishes on its 3rd tick -> step carries on and choice hold releases.
    outbox.clear();
    let inp4 = act_input(
        Entity(1),
        v(5, 4, 0),
        4,
        RouteStatus::Following {
            corner: v(10, 4, 0),
        },
        &spots_local,
        &(),
        &no_entity,
    );
    let mut st =
        ActState::new(&mut cursor, &mut wants, &mut data, &mut outbox).with_choice(&mut choice);
    act_character(set, &inp4, &mut st);
    assert!(
        !cursor.step_holding_choice,
        "choice hold released after crossing"
    );
    assert_eq!(
        decide_mover(BaseMover::EngineWalk, wants.steering(), None),
        BodyMover::EngineWalk
    );

    // Tick 5..6: meet BRIDGE link (no crossing declared) -> asks default crossing every tick with choice held.
    for tick in 5..=6 {
        outbox.clear();
        let inp = act_input(
            Entity(1),
            v(10, 4, 0),
            tick,
            RouteStatus::LinkAhead(default_link),
            &spots_local,
            &(),
            &no_entity,
        );
        let mut st =
            ActState::new(&mut cursor, &mut wants, &mut data, &mut outbox).with_choice(&mut choice);
        act_character(set, &inp, &mut st);
        assert_eq!(outbox.default_crossings.len(), 1);
        assert_eq!(outbox.default_crossings[0].link, default_link);
        assert!(cursor.step_holding_choice);
    }
    // Tick 7: host says far end reached (Following) -> default crossing ends, carries on.
    outbox.clear();
    let inp7 = act_input(
        Entity(1),
        v(14, 4, 0),
        7,
        RouteStatus::Following {
            corner: v(16, 4, 0),
        },
        &spots_local,
        &(),
        &no_entity,
    );
    let mut st =
        ActState::new(&mut cursor, &mut wants, &mut data, &mut outbox).with_choice(&mut choice);
    act_character(set, &inp7, &mut st);
    assert_eq!(outbox.default_crossings, []);
    assert!(!cursor.step_holding_choice);

    // Tick 8..10: meet BARRED_GATE (declared gate routine).
    for tick in 8..=10 {
        outbox.clear();
        let inp = act_input(
            Entity(1),
            v(16, 4, 0),
            tick,
            RouteStatus::GateAhead(custom_gate),
            &spots_local,
            &(),
            &no_entity,
        );
        let mut st =
            ActState::new(&mut cursor, &mut wants, &mut data, &mut outbox).with_choice(&mut choice);
        act_character(set, &inp, &mut st);
        assert_eq!(data.seen_gate_open, Some(false));
    }

    // Tick 11..12: meet PLAIN_GATE (no gate routine) -> asks ONCE to open gate when at_stop.
    outbox.clear();
    let inp11 = act_input(
        Entity(1),
        v(18, 4, 0),
        11,
        RouteStatus::GateAhead(plain_gate),
        &spots_local,
        &(),
        &no_entity,
    );
    let mut st =
        ActState::new(&mut cursor, &mut wants, &mut data, &mut outbox).with_choice(&mut choice);
    act_character(set, &inp11, &mut st);
    assert_eq!(outbox.open_gates.len(), 1);
    assert_eq!(outbox.open_gates[0].gate, plain_gate.id);

    outbox.clear();
    let inp12 = act_input(
        Entity(1),
        v(18, 4, 0),
        12,
        RouteStatus::GateAhead(plain_gate),
        &spots_local,
        &(),
        &no_entity,
    );
    let mut st =
        ActState::new(&mut cursor, &mut wants, &mut data, &mut outbox).with_choice(&mut choice);
    act_character(set, &inp12, &mut st);
    assert!(
        outbox.open_gates.is_empty(),
        "open gate requested only once"
    );

    // Tick 13: host says gate is open -> step carries on and arrives at v(20, 0, 0).
    outbox.clear();
    let inp13 = act_input(
        Entity(1),
        v(20, 0, 0),
        13,
        RouteStatus::Arrived,
        &spots_local,
        &(),
        &no_entity,
    );
    let mut st =
        ActState::new(&mut cursor, &mut wants, &mut data, &mut outbox).with_choice(&mut choice);
    act_character(set, &inp13, &mut st);
    assert!(!cursor.is_running());
    assert_eq!(
        outbox.ended.last().map(|e| e.ending),
        Some(Ending::Succeeded)
    );
}

#[test]
fn crossing_failure_and_timeout_fail_enclosing_step_with_reason() {
    let mut set: RoutineSet<(), ClimbData, u32, (), ()> = RoutineSet::new();
    set.declare(Routine::for_crossing(
        LADDER,
        "climb",
        vec![Step::new(
            "climb",
            StepKind::Custom {
                run: climb_run,
                end: None,
            },
        )],
    ))
    .expect("crossing");
    set.declare(
        Routine::for_crossing(
            BRIDGE,
            "slow_bridge",
            vec![Step::new(
                "hang",
                StepKind::Custom {
                    run: run_forever,
                    end: None,
                },
            )],
        )
        .with_time_limit(2),
    )
    .expect("timeout crossing");
    set.declare(Routine::named(
        0,
        "go",
        vec![Step::new(
            "walk",
            StepKind::GoTo {
                target: GoTarget::Point(v(20, 0, 0)),
                arrival: n(1),
                pace: None,
                filter: None,
                succeed_when_gone: false,
            },
        )],
    ))
    .expect("go");

    let spots = Spots::new();
    // 1. Crossing fails with Game(7) -> GoTo fails with Game(7).
    {
        let mut cursor = Cursor::new();
        let mut wants = CharacterWants::default();
        let mut data = ClimbData {
            fail_on_tick: Some(2),
            ..ClimbData::default()
        };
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
        let mut st = ActState::new(&mut cursor, &mut wants, &mut data, &mut outbox);
        start_routine(
            &set,
            &inp1,
            &mut st,
            RoutineId::Named(0),
            About::Nothing,
            (),
        )
        .expect("start");
        let link = NavLink {
            kind: LADDER,
            start: v(1, 0, 0),
            end: v(2, 0, 0),
        };
        for tick in 2..=3 {
            let inp = act_input(
                Entity(1),
                v(1, 0, 0),
                tick,
                RouteStatus::LinkAhead(link),
                &spots,
                &(),
                &no_entity,
            );
            let mut st = ActState::new(&mut cursor, &mut wants, &mut data, &mut outbox);
            act_character(&set, &inp, &mut st);
        }
        assert!(!cursor.is_running());
        assert_eq!(
            outbox.ended.last().map(|e| e.ending),
            Some(Ending::Failed(FailReason::Game(7)))
        );
    }

    // 2. Crossing times out -> GoTo fails with FailReason::TimedOut.
    {
        let mut cursor = Cursor::new();
        let mut wants = CharacterWants::default();
        let mut data = ClimbData::default();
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
        let mut st = ActState::new(&mut cursor, &mut wants, &mut data, &mut outbox);
        start_routine(
            &set,
            &inp1,
            &mut st,
            RoutineId::Named(0),
            About::Nothing,
            (),
        )
        .expect("start");
        let link = NavLink {
            kind: BRIDGE,
            start: v(1, 0, 0),
            end: v(2, 0, 0),
        };
        for tick in 2..=6 {
            let inp = act_input(
                Entity(1),
                v(1, 0, 0),
                tick,
                RouteStatus::LinkAhead(link),
                &spots,
                &(),
                &no_entity,
            );
            let mut st = ActState::new(&mut cursor, &mut wants, &mut data, &mut outbox);
            act_character(&set, &inp, &mut st);
        }
        assert!(!cursor.is_running());
        assert_eq!(
            outbox.ended.last().map(|e| e.ending),
            Some(Ending::Failed(FailReason::TimedOut))
        );
    }
}

#[test]
fn crossing_depth_and_exit_activity_validation() {
    let mut set: RoutineSet<(), (), (), (), ()> = RoutineSet::new();
    set.declare(Routine::for_crossing(
        LADDER,
        "climb",
        vec![Step::new(
            "up",
            StepKind::Wait {
                duration: Arg::Value(2),
            },
        )],
    ))
    .expect("declare crossing");

    // GoTo four deep is refused when a crossing is declared (4 + 1 = 5 > 4).
    let deep_goto = Routine::for_option(
        OptionId(0),
        "too_deep",
        vec![Step::new(
            "d1",
            StepKind::SubRoutine {
                repeat: Repeat::Times(1),
                steps: vec![Step::new(
                    "d2",
                    StepKind::SubRoutine {
                        repeat: Repeat::Times(1),
                        steps: vec![Step::new(
                            "d3",
                            StepKind::SubRoutine {
                                repeat: Repeat::Times(1),
                                steps: vec![Step::new(
                                    "d4_goto",
                                    StepKind::GoTo {
                                        target: GoTarget::Point(v(1, 0, 0)),
                                        arrival: n(1),
                                        pace: None,
                                        filter: None,
                                        succeed_when_gone: false,
                                    },
                                )],
                            },
                        )],
                    },
                )],
            },
        )],
    );
    let err = set.declare(deep_goto).expect_err("depth 5 refused");
    assert_eq!(
        err,
        RoutineError::TooDeep {
            name: "too_deep",
            depth: 5
        }
    );

    // Crossing or gate routine naming an exit activity is refused with routine & step names.
    let bad_crossing = Routine::for_crossing(
        BRIDGE,
        "bad_bridge",
        vec![
            Step::new(
                "step_with_exit",
                StepKind::Wait {
                    duration: Arg::Value(2),
                },
            )
            .with_exit(ActivityId(0), 5),
        ],
    );
    assert_eq!(
        set.declare(bad_crossing),
        Err(RoutineError::ExitInCrossing {
            routine: "bad_bridge",
            step: "step_with_exit",
        })
    );

    let bad_gate = Routine::for_gate(
        BARRED_GATE,
        "bad_gate",
        vec![
            Step::new(
                "gate_exit",
                StepKind::Wait {
                    duration: Arg::Value(2),
                },
            )
            .with_interrupt_exit(ActivityId(0), 3),
        ],
    );
    assert_eq!(
        set.declare(bad_gate),
        Err(RoutineError::ExitInCrossing {
            routine: "bad_gate",
            step: "gate_exit",
        })
    );

    // A GoTo step itself MAY name an exit activity even when a crossing is declared.
    let goto_with_exit = Routine::for_option(
        OptionId(1),
        "walk_with_exit",
        vec![
            Step::new(
                "go",
                StepKind::GoTo {
                    target: GoTarget::Point(v(5, 0, 0)),
                    arrival: n(1),
                    pace: None,
                    filter: None,
                    succeed_when_gone: false,
                },
            )
            .with_exit(ActivityId(0), 4),
        ],
    );
    assert!(set.declare(goto_with_exit).is_ok());
}

#[test]
fn declared_crossing_runs_support_and_nested_containers_and_gate_waits_for_at_stop_with_stop_want()
{
    let mut set: RoutineSet<(), (), (), (), ()> = RoutineSet::new();
    set.declare(Routine::for_crossing(
        LADDER,
        "support_ladder",
        vec![Step::new(
            "climb_sub",
            StepKind::SubRoutine {
                steps: vec![Step::new(
                    "hold_and_look",
                    StepKind::Alongside {
                        main: Box::new(Step::new(
                            "grip",
                            StepKind::Support {
                                support: Arg::Value(thrum_npc::SupportId(7)),
                                duration: Some(Arg::Value(3)),
                            },
                        )),
                        side: Box::new(Step::new(
                            "look_up",
                            StepKind::Look {
                                target: Arg::Value(thrum_npc::LookTarget::Point(v(5, 8, 0))),
                                duration: Some(Arg::Value(5)),
                            },
                        )),
                    },
                )],
                repeat: Repeat::Times(1),
            },
        )],
    ))
    .expect("support crossing");
    set.declare(Routine::for_gate(
        BARRED_GATE,
        "smash_gate",
        vec![Step::new(
            "smash",
            StepKind::ActivityFor {
                activity: Arg::Value(ActivityId(9)),
                duration: Arg::Value(3),
            },
        )],
    ))
    .expect("gate routine");
    set.declare(Routine::named(
        0,
        "errand",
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
    .expect("errand");

    let spots = Spots::new();
    let (mut cursor, mut wants) = (Cursor::new(), CharacterWants::default());
    let mut outbox = ActOutbox::default();
    let mut d = ();

    let link = NavLink {
        kind: LADDER,
        start: v(5, 0, 0),
        end: v(5, 4, 0),
    };
    let inp1 = act_input(
        Entity(1),
        v(5, 0, 0),
        1,
        RouteStatus::LinkAhead(link),
        &spots,
        &(),
        &no_entity,
    );
    let mut st = ActState::new(&mut cursor, &mut wants, &mut d, &mut outbox);
    start_routine(
        &set,
        &inp1,
        &mut st,
        RoutineId::Named(0),
        About::Nothing,
        (),
    )
    .expect("start");
    assert_eq!(wants.support(), Some(thrum_npc::SupportId(7)));
    assert_eq!(wants.look(), Some(thrum_npc::LookTarget::Point(v(5, 8, 0))));
    assert_eq!(
        wants.steering().map(|s| s.want),
        Some(thrum_npc::Want::MovedByGame)
    );
    assert!(cursor.step_holding_choice);

    for tick in 2..=3 {
        let inp = act_input(
            Entity(1),
            v(5, 2, 0),
            tick,
            RouteStatus::LinkAhead(link),
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut cursor, &mut wants, &mut d, &mut outbox);
        act_character(&set, &inp, &mut st);
        assert_eq!(wants.support(), Some(thrum_npc::SupportId(7)));
    }
    let inp4 = act_input(
        Entity(1),
        v(5, 4, 0),
        4,
        RouteStatus::Following {
            corner: v(12, 4, 0),
        },
        &spots,
        &(),
        &no_entity,
    );
    let mut st = ActState::new(&mut cursor, &mut wants, &mut d, &mut outbox);
    act_character(&set, &inp4, &mut st);
    assert_eq!(wants.support(), None);
    assert_eq!(wants.look(), None);
    assert!(!cursor.step_holding_choice);

    let gate_far = NavGate {
        id: NavGateId(1),
        kind: BARRED_GATE,
        open: false,
        at_stop: false,
    };
    let inp5 = act_input(
        Entity(1),
        v(10, 4, 0),
        5,
        RouteStatus::GateAhead(gate_far),
        &spots,
        &(),
        &no_entity,
    );
    let mut st = ActState::new(&mut cursor, &mut wants, &mut d, &mut outbox);
    act_character(&set, &inp5, &mut st);
    assert_eq!(wants.activity(), None);
    assert!(matches!(
        wants.steering().map(|s| s.want),
        Some(thrum_npc::Want::Seek(_))
    ));

    let gate_stop = NavGate {
        at_stop: true,
        ..gate_far
    };
    let inp6 = act_input(
        Entity(1),
        v(14, 4, 0),
        6,
        RouteStatus::GateAhead(gate_stop),
        &spots,
        &(),
        &no_entity,
    );
    let mut st = ActState::new(&mut cursor, &mut wants, &mut d, &mut outbox);
    act_character(&set, &inp6, &mut st);
    assert_eq!(wants.activity(), Some(ActivityId(9)));
    assert_eq!(
        wants.steering().map(|s| s.want),
        Some(thrum_npc::Want::Stop)
    );
}
