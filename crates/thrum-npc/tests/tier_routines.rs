//! WP6.7: routines follow their character's tier (Full every tick, Reduced/Far at tier interval
//! with elapsed ticks, Dormant paused, expired waits/timeouts finish on wake, GoTo adopts rest of
//! route as itinerary and succeeds on arrival after waking, cursor restored by rewind).

use thrum_core::profile::{Number as N, StateDecode, StateReader};
use thrum_npc::{
    About, ActOutbox, ActState, Arg, CharacterWants, Cursor, Empty, Ending, Entity, GoTarget,
    OptionId, RouteStatus, Routine, RoutineId, RoutineSet, Spots, Step, StepKind, StepOutcome,
    ThinkCounter, Tier, TierConfig, TierCounts, TierEvent, TierInput, TierPass, TierState,
    act_character_tiered, start_routine,
};

use crate::support::{act_input, encode_bytes, executor, n, no_entity, tt, v};

#[derive(Clone, Debug, Default)]
struct CustomLog {
    calls: Vec<(u64, u64)>, // (tick, ticks_since)
}

fn log_run(
    ctx: &mut thrum_npc::CustomStepCtx<'_, (), CustomLog, Empty, ()>,
    _state: &mut Empty,
    ticks_since: u64,
) -> StepOutcome {
    let tick = ctx.view().tick;
    ctx.character_data.calls.push((tick, ticks_since));
    StepOutcome::Running
}

fn tier_cfg() -> TierConfig {
    TierConfig::new(n(10), n(25), n(50), n(2))
        .expect("cfg")
        .with_reduced(3, 2, 6)
        .expect("reduced")
        .with_far(5, 1, 10)
        .expect("far")
        .with_dormant(10, n(15))
        .expect("dormant")
}

#[test]
fn routine_step_cadence_and_elapsed_across_tiers() {
    let cfg = tier_cfg();
    let exec = executor(false);
    let mut set: RoutineSet<(), CustomLog, Empty, Empty, ()> = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "custom",
        vec![Step::new(
            "log",
            StepKind::Custom {
                run: log_run,
                end: None,
            },
        )],
    ))
    .expect("declare");

    let spots = Spots::new();
    let positions = [v(2, 0, 0), v(18, 0, 0), v(38, 0, 0), v(90, 0, 0)];
    let mut states = vec![TierState::new(); 4];
    let mut cursors = vec![Cursor::<Empty, Empty>::default(); 4];
    let mut wants = vec![CharacterWants::default(); 4];
    let mut logs = vec![CustomLog::default(); 4];
    let mut outbox = ActOutbox::default();
    let mut pass = TierPass::default();

    for i in 0..4 {
        let inp = act_input(
            Entity(u32::try_from(i).expect("u32")),
            positions[i],
            0,
            RouteStatus::default(),
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut cursors[i], &mut wants[i], &mut logs[i], &mut outbox);
        start_routine(
            &set,
            &inp,
            &mut st,
            RoutineId::Named(1),
            About::Nothing,
            Empty,
        )
        .expect("start");
    }

    let mut counts = TierCounts::default();
    for tick in 1..=15_u64 {
        let inputs: Vec<TierInput<'_>> = positions
            .iter()
            .enumerate()
            .map(|(i, &position)| TierInput {
                entity: Entity(u32::try_from(i).expect("u32")),
                position,
                number: u32::try_from(i).expect("u32"),
                remaining_path: &[],
                path_speed: N::ZERO,
            })
            .collect();
        pass.update(
            &cfg,
            tt(tick, None),
            &[v(0, 0, 0)],
            &inputs,
            &mut states,
            None,
            exec,
        )
        .expect("tiers");

        for i in 0..4 {
            let inp = act_input(
                Entity(u32::try_from(i).expect("u32")),
                positions[i],
                tick,
                RouteStatus::default(),
                &spots,
                &(),
                &no_entity,
            );
            let mut st = ActState::new(&mut cursors[i], &mut wants[i], &mut logs[i], &mut outbox);
            act_character_tiered(
                &set,
                &inp,
                &mut st,
                (states[i].tier(), &cfg, &mut counts),
                u32::try_from(i).expect("u32"),
                states[i].woke_this_tick,
            );
        }
    }

    // Full: runs on tick 0 (start_routine) + every tick 1..=15 (16 calls), elapsed 1 each time after first.
    assert_eq!(logs[0].calls.len(), 16);
    assert!(logs[0].calls[1..].iter().all(|&(_, e)| e == 1));
    // Reduced (number=1, interval=3): runs on tick 0 (start_routine) then ticks 1, 4, 7, 10, 13 -> elapsed 3 after tick 1.
    assert_eq!(
        logs[1].calls,
        vec![(0, 0), (1, 1), (4, 3), (7, 3), (10, 3), (13, 3)]
    );
    // Far (number=2, interval=5): runs on tick 0 (start_routine) then ticks 2, 7, 12 -> elapsed 5 after tick 2.
    assert_eq!(logs[2].calls, vec![(0, 0), (2, 2), (7, 5), (12, 5)]);
    // Dormant: never runs after start_routine at tick 0.
    assert_eq!(logs[3].calls, vec![(0, 0)]);
    assert_eq!(counts.act[Tier::Dormant.index()], 0);
}

fn make_sleep_routine_set() -> RoutineSet<(), CustomLog, Empty, Empty, ()> {
    let mut set = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "wait_then_custom",
        vec![
            Step::new(
                "wait10",
                StepKind::Wait {
                    duration: Arg::Value(10),
                },
            ),
            Step::new(
                "after_wait",
                StepKind::Custom {
                    run: log_run,
                    end: None,
                },
            ),
        ],
    ))
    .expect("declare 1");
    set.declare(Routine::named(
        2,
        "timed_custom",
        vec![
            Step::new(
                "limited",
                StepKind::Custom {
                    run: log_run,
                    end: None,
                },
            )
            .with_time_limit(10),
        ],
    ))
    .expect("declare 2");
    set.declare(Routine::named(
        3,
        "long_custom",
        vec![Step::new(
            "long",
            StepKind::Custom {
                run: log_run,
                end: None,
            },
        )],
    ))
    .expect("declare 3");
    set
}

#[test]
fn wait_timeout_and_custom_elapsed_across_dormant_sleep_and_rewind() {
    let cfg = tier_cfg();
    let exec = executor(false);
    let set = make_sleep_routine_set();

    let spots = Spots::new();
    let mut states = vec![TierState::new(); 3];
    let mut cursors = vec![Cursor::<Empty, Empty>::default(); 3];
    let mut wants = vec![CharacterWants::default(); 3];
    let mut logs = vec![CustomLog::default(); 3];
    let mut outbox = ActOutbox::default();
    let mut pass = TierPass::default();
    let mut counts = TierCounts::default();

    for i in 0..3 {
        let inp = act_input(
            Entity(u32::try_from(i).expect("u32")),
            v(0, 0, 0),
            0,
            RouteStatus::default(),
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut cursors[i], &mut wants[i], &mut logs[i], &mut outbox);
        start_routine(
            &set,
            &inp,
            &mut st,
            RoutineId::Named(u16::try_from(i + 1).expect("u16")),
            About::Nothing,
            Empty,
        )
        .expect("start");
    }

    let make_inputs = || {
        (0_u32..3)
            .map(|i| TierInput {
                entity: Entity(i),
                position: v(0, 0, 0),
                number: i,
                remaining_path: &[],
                path_speed: N::ZERO,
            })
            .collect::<Vec<_>>()
    };

    // Tick 1: POI at origin -> all Full, steps begin.
    let inp1 = make_inputs();
    pass.update(
        &cfg,
        tt(1, None),
        &[v(0, 0, 0)],
        &inp1,
        &mut states,
        None,
        exec,
    )
    .expect("t1");
    for i in 0..3 {
        let ai = act_input(
            Entity(u32::try_from(i).expect("u32")),
            v(0, 0, 0),
            1,
            RouteStatus::default(),
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut cursors[i], &mut wants[i], &mut logs[i], &mut outbox);
        act_character_tiered(
            &set,
            &ai,
            &mut st,
            (states[i].tier(), &cfg, &mut counts),
            u32::try_from(i).expect("u32"),
            false,
        );
    }

    // Ticks 2..=20: POI moves far away -> all Dormant. Save encoded cursor at tick 10 for rewind check.
    let mut saved_cursor_bytes = Vec::new();
    for tick in 2..=20_u64 {
        let inp = make_inputs();
        pass.update(
            &cfg,
            tt(tick, None),
            &[v(500, 0, 0)],
            &inp,
            &mut states,
            None,
            exec,
        )
        .expect("dormant tick");
        for i in 0..3 {
            assert_eq!(states[i].tier(), Tier::Dormant);
            let ai = act_input(
                Entity(u32::try_from(i).expect("u32")),
                v(0, 0, 0),
                tick,
                RouteStatus::default(),
                &spots,
                &(),
                &no_entity,
            );
            let mut st = ActState::new(&mut cursors[i], &mut wants[i], &mut logs[i], &mut outbox);
            let ran = act_character_tiered(
                &set,
                &ai,
                &mut st,
                (states[i].tier(), &cfg, &mut counts),
                u32::try_from(i).expect("u32"),
                false,
            );
            assert!(!ran);
        }
        if tick == 10 {
            saved_cursor_bytes = encode_bytes(&cursors[0]);
        }
    }

    // Tick 21: POI returns -> all wake!
    outbox.clear();
    let inp21 = make_inputs();
    pass.update(
        &cfg,
        tt(21, None),
        &[v(0, 0, 0)],
        &inp21,
        &mut states,
        None,
        exec,
    )
    .expect("wake tick");
    for i in 0..3 {
        assert_eq!(states[i].tier(), Tier::Full);
        assert!(states[i].woke_this_tick);
        let ai = act_input(
            Entity(u32::try_from(i).expect("u32")),
            v(0, 0, 0),
            21,
            RouteStatus::default(),
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(&mut cursors[i], &mut wants[i], &mut logs[i], &mut outbox);
        act_character_tiered(
            &set,
            &ai,
            &mut st,
            (states[i].tier(), &cfg, &mut counts),
            u32::try_from(i).expect("u32"),
            states[i].woke_this_tick,
        );
    }

    // Char 0: Wait(10) succeeded on tick 21 and "after_wait" custom step began on tick 21!
    assert_eq!(logs[0].calls, vec![(21, 0)]);
    // Char 1: Custom with timeout 10 timed out on tick 21!
    assert!(
        outbox
            .ended
            .iter()
            .any(|e| e.character == Entity(1) && e.ending == Ending::TimedOut)
    );
    // Char 2: Custom still running was told ticks_since = 21 - 1 = 20!
    assert_eq!(logs[2].calls, vec![(0, 0), (1, 1), (21, 20)]);

    // Rewind check: decode cursor saved while Dormant at tick 10 -> still on Wait step, not after_wait.
    let mut reader = StateReader::new(&saved_cursor_bytes, 1 << 16).expect("reader");
    let restored = Cursor::<Empty, Empty>::decode(&mut reader).expect("decode dormant cursor");
    assert_eq!(
        restored.active.as_ref().expect("active").frames[0].step_slot,
        0
    );
    assert_ne!(encode_bytes(&restored), encode_bytes(&cursors[0]));
}

#[test]
fn goto_falls_dormant_adopts_route_and_succeeds_on_wake() {
    let cfg = tier_cfg();
    let exec = executor(false);
    let mut set: RoutineSet<(), CustomLog, Empty, Empty, ()> = RoutineSet::new();
    set.declare(Routine::for_option(
        OptionId(0),
        "walk_there",
        vec![Step::new(
            "go",
            StepKind::GoTo {
                target: GoTarget::Point(v(20, 0, 0)),
                arrival: N::ONE / n(2),
                pace: None,
                filter: None,
                succeed_when_gone: false,
            },
        )],
    ))
    .expect("declare goto");

    let spots = Spots::new();
    let mut state = [TierState::new()];
    let mut cursor = Cursor::<Empty, Empty>::default();
    let mut counter = ThinkCounter::default();
    let mut choice = counter.join(0);
    choice.hold(OptionId(0), About::Nothing, 1);
    let mut wants = CharacterWants::default();
    let mut log = CustomLog::default();
    let mut outbox = ActOutbox::default();
    let mut pass = TierPass::default();
    let mut counts = TierCounts::default();

    let mut pos = v(0, 0, 0);
    let route = [v(10, 0, 0), v(20, 0, 0)];

    // Tick 1: Full, starts GoTo.
    let inp1 = [TierInput {
        entity: Entity(0),
        position: pos,
        number: 0,
        remaining_path: &route,
        path_speed: n(5),
    }];
    pass.update(
        &cfg,
        tt(1, None),
        &[v(0, 0, 0)],
        &inp1,
        &mut state,
        None,
        exec,
    )
    .expect("t1");
    let ai1 = act_input(
        Entity(0),
        pos,
        1,
        RouteStatus::default(),
        &spots,
        &(),
        &no_entity,
    );
    let mut st1 =
        ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox).with_choice(&mut choice);
    act_character_tiered(
        &set,
        &ai1,
        &mut st1,
        (state[0].tier(), &cfg, &mut counts),
        0,
        false,
    );
    assert!(cursor.active.is_some());

    // Tick 2: POI leaves -> falls Dormant, adopts `route` at speed 5 (20 units / 0.5 per tick = 40 ticks).
    let inp2 = [TierInput {
        entity: Entity(0),
        position: pos,
        number: 0,
        remaining_path: &route,
        path_speed: n(5),
    }];
    pass.update(
        &cfg,
        tt(2, None),
        &[v(500, 0, 0)],
        &inp2,
        &mut state,
        None,
        exec,
    )
    .expect("t2");
    assert_eq!(state[0].tier(), Tier::Dormant);

    // Step dormant ticks 3..=44 (host applies dormant_places on dormant intervals).
    for tick in 3..=44_u64 {
        let inp = [TierInput {
            entity: Entity(0),
            position: pos,
            number: 0,
            remaining_path: &[],
            path_speed: N::ZERO,
        }];
        pass.update(
            &cfg,
            tt(tick, None),
            &[v(500, 0, 0)],
            &inp,
            &mut state,
            None,
            exec,
        )
        .expect("dormant tick");
        for dp in pass.dormant_places() {
            pos = dp.place;
        }
    }

    // Tick 45 (43 ticks later, past the 40 ticks needed): POI arrives at (20, 0, 0) -> wakes!
    let inp45 = [TierInput {
        entity: Entity(0),
        position: pos,
        number: 0,
        remaining_path: &[],
        path_speed: N::ZERO,
    }];
    pass.update(
        &cfg,
        tt(45, None),
        &[v(20, 0, 0)],
        &inp45,
        &mut state,
        None,
        exec,
    )
    .expect("t45");
    assert_eq!(state[0].tier(), Tier::Full);
    // Host writes woke place to transform.
    for ev in pass.events() {
        if let TierEvent::Woke { place, .. } = *ev {
            pos = place;
        }
    }
    assert!((pos - v(20, 0, 0)).length() <= N::ONE / n(1000));

    // Act pass runs on tick 45 with updated pos -> GoTo immediately succeeds!
    outbox.clear();
    let ai45 = act_input(
        Entity(0),
        pos,
        45,
        RouteStatus::default(),
        &spots,
        &(),
        &no_entity,
    );
    let mut st45 =
        ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox).with_choice(&mut choice);
    act_character_tiered(
        &set,
        &ai45,
        &mut st45,
        (state[0].tier(), &cfg, &mut counts),
        0,
        state[0].woke_this_tick,
    );
    assert!(
        outbox
            .ended
            .iter()
            .any(|e| e.character == Entity(0) && e.ending == Ending::Succeeded),
        "GoTo must succeed upon waking at destination"
    );
}

/// Step one character through the tier pass with a point of interest at `poi` and the host's
/// remaining `route`, writing any Dormant or waking place back to `pos`.
fn tier_step(
    pass: &mut TierPass,
    state: &mut [TierState; 1],
    pos: &mut thrum_sim3d::Vector3,
    tick: u64,
    poi: thrum_sim3d::Vector3,
    route: &[thrum_sim3d::Vector3],
) {
    let inputs = [TierInput {
        entity: Entity(0),
        position: *pos,
        number: 0,
        remaining_path: route,
        path_speed: if route.is_empty() { N::ZERO } else { n(5) },
    }];
    pass.update(
        &tier_cfg(),
        tt(tick, None),
        &[poi],
        &inputs,
        state,
        None,
        executor(false),
    )
    .expect("tier pass");
    if let Some(dp) = pass.dormant_places().first() {
        *pos = dp.place;
    }
}

#[test]
fn second_goto_after_an_earlier_dormant_spell_follows_its_own_route() {
    let cfg = tier_cfg();
    let far = v(500, 0, 0);
    let mut set: RoutineSet<(), CustomLog, Empty, Empty, ()> = RoutineSet::new();
    let go = |name, x, z| {
        Step::new(
            name,
            StepKind::GoTo {
                target: GoTarget::Point(v(x, 0, z)),
                arrival: N::ONE / n(2),
                pace: None,
                filter: None,
                succeed_when_gone: false,
            },
        )
    };
    set.declare(Routine::for_option(
        OptionId(0),
        "two_errands",
        vec![go("first", 20, 0), go("second", 20, -20)],
    ))
    .expect("declare");

    let spots = Spots::new();
    let mut state = [TierState::new()];
    let mut cursor = Cursor::<Empty, Empty>::default();
    let mut counter = ThinkCounter::default();
    let mut choice = counter.join(0);
    choice.hold(OptionId(0), About::Nothing, 1);
    let mut wants = CharacterWants::default();
    let mut log = CustomLog::default();
    let mut outbox = ActOutbox::default();
    let mut pass = TierPass::default();
    let mut counts = TierCounts::default();
    let mut pos = v(0, 0, 0);

    let mut act = |tick: u64,
                   pos: thrum_sim3d::Vector3,
                   state: &[TierState; 1],
                   outbox: &mut ActOutbox|
     -> (bool, bool) {
        outbox.clear();
        let input = act_input(
            Entity(0),
            pos,
            tick,
            RouteStatus::default(),
            &spots,
            &(),
            &no_entity,
        );
        let mut st =
            ActState::new(&mut cursor, &mut wants, &mut log, outbox).with_choice(&mut choice);
        act_character_tiered(
            &set,
            &input,
            &mut st,
            (state[0].tier(), &cfg, &mut counts),
            0,
            state[0].woke_this_tick,
        );
        let succeeded = outbox
            .ended
            .iter()
            .any(|e| e.character == Entity(0) && e.ending == Ending::Succeeded);
        (succeeded, cursor.active.is_some())
    };

    // First go to: Full on tick 1, falls Dormant on tick 2 with route A, wakes at its end on 45.
    let route_a = [v(10, 0, 0), v(20, 0, 0)];
    tier_step(&mut pass, &mut state, &mut pos, 1, v(0, 0, 0), &route_a);
    assert!(!act(1, pos, &state, &mut outbox).0);
    tier_step(&mut pass, &mut state, &mut pos, 2, far, &route_a);
    assert_eq!(state[0].tier(), Tier::Dormant);
    for tick in 3..=44 {
        tier_step(&mut pass, &mut state, &mut pos, tick, far, &[]);
    }
    tier_step(&mut pass, &mut state, &mut pos, 45, v(20, 0, 0), &[]);
    assert_eq!(state[0].tier(), Tier::Full);
    assert!((pos - v(20, 0, 0)).length() <= N::ONE / n(1000));
    // The first go to succeeds on waking; the second starts and the routine runs on.
    assert_eq!(
        act(45, pos, &state, &mut outbox),
        (false, true),
        "second go to running"
    );
    assert!(!state[0].has_itinerary(), "route A dropped on waking");

    // Awake, the host walks it 5 units toward the second target.
    for tick in 46..=55_u64 {
        pos = pos + v(0, 0, -1) / n(2);
        let poi = pos;
        tier_step(&mut pass, &mut state, &mut pos, tick, poi, &[]);
        assert!(!act(tick, pos, &state, &mut outbox).0);
    }
    let fell_at = pos;

    // Second fall on tick 56 during the second go to: it takes route B, not route A's remains.
    let route_b = [v(20, 0, -20)];
    tier_step(&mut pass, &mut state, &mut pos, 56, far, &route_b);
    assert_eq!(state[0].tier(), Tier::Dormant);
    let mut previous = fell_at;
    for tick in 57..=95 {
        tier_step(&mut pass, &mut state, &mut pos, tick, far, &[]);
        assert!(
            pos.z <= previous.z,
            "tick {tick}: walked back along route A to {pos:?}"
        );
        assert!((pos - fell_at).length() <= n(5) * N::ONE / n(10) * n(40));
        previous = pos;
    }
    // 15 units at 0.5 a tick take 30 ticks; woken on tick 96 it has arrived and the step succeeds.
    tier_step(&mut pass, &mut state, &mut pos, 96, v(20, 0, -20), &[]);
    assert_eq!(state[0].tier(), Tier::Full);
    assert!(
        (pos - v(20, 0, -20)).length() <= N::ONE / n(1000),
        "woke at {pos:?}"
    );
    assert!(
        act(96, pos, &state, &mut outbox).0,
        "second go to succeeded on waking"
    );
}
