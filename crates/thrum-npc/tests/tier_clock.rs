//! WP6.9: day-clock waits (step WaitUntilMoment, itinerary UntilMoment, ForceDormant UntilMoment)
//! across steady, doubled, and halved clock rates; refusal when no clock is provided; kept-awake
//! until tick; wake hold duration; waking marks think now for all 4 wake reasons; AsleepUntil
//! step succeeding on limit or early noise wake; and Dormant tier left out matching Full routine
//! execution.

use thrum_core::profile::Number as N;
use thrum_npc::{
    About, ActOutbox, ActState, Arg, Cadence, CharacterWants, Choice, ClaimTarget, Commitment,
    Cursor, Curve, DayClock, Empty, Ending, Entity, ForceDormant, GoTarget, HearingEntry,
    Itinerary, ItineraryCursor, ItineraryStop, ItineraryWait, Memory, MemoryConfig, Mind, Noise,
    NpcError, Observer3d, OptionId, Owner, Pose, RouteStatus, Routine, RoutineError, RoutineId,
    RoutineSet, Scoring, SensePass, SenseState, SenseWorld3d, Senses, SleepUntil, Spot, SpotTag,
    Spots, Step, StepKind, ThinkCounter, Tier, TierConfig, TierCounts, TierInput, TierPass,
    TierState, WakeReason, act_character_tiered, evaluate_itinerary, finish_character_claim,
    settle_act_pass, start_routine, step_itinerary_one_tick, think_tiered,
};
use thrum_sim3d::{ColliderIndex, FixedLevel, Vector3 as V};

use crate::support::{act_input, dt, executor, n, no_entity, tt, v};

fn base_cfg() -> TierConfig {
    TierConfig::new(n(10), n(25), n(50), n(2))
        .expect("cfg")
        .with_far(4, 1, 8)
        .expect("far")
        .with_dormant(10, n(20))
        .expect("dormant")
        .with_wake_hold(12)
}

#[test]
fn day_clock_waits_for_steady_doubled_and_halved_rates() {
    let exec = executor(false);
    let cfg = base_cfg();

    // Target moment = 40.0, starting from 0.0 at tick 0 with rate 1.0:
    // - Steady (rate 1.0): reaches 40.0 on tick 40.
    // - Doubled at tick 20 (moment 20.0, rate 2.0): reaches 40.0 on tick 30.
    // - Halved at tick 20 (moment 20.0, rate 0.5): reaches 40.0 on tick 60.
    let scenarios = [
        ("steady", None, 40_u64),
        ("doubled", Some((20_u64, n(2))), 30_u64),
        ("halved", Some((20_u64, N::ONE / n(2))), 60_u64),
    ];

    for (label, change, expected_tick) in scenarios {
        let mut clock = DayClock::new(N::ZERO, N::ONE).expect("clock");
        let mut set: RoutineSet<(), (), Empty, Empty, ()> = RoutineSet::new();
        set.declare(Routine::named(
            1,
            "wait_moment",
            vec![Step::new(
                "wm",
                StepKind::WaitUntilMoment {
                    moment: Arg::Value(n(40)),
                },
            )],
        ))
        .expect("declare");
        set.validate_clock(true).expect("has clock");

        let spots = Spots::new();
        let mut cursor = Cursor::<Empty, Empty>::default();
        let mut wants = CharacterWants::default();
        let mut outbox = ActOutbox::default();
        let mut unit_data = ();
        let init_ai = act_input(
            Entity(0),
            v(0, 0, 0),
            0,
            RouteStatus::default(),
            &spots,
            &(),
            &no_entity,
        );
        let mut init_st = ActState::new(&mut cursor, &mut wants, &mut unit_data, &mut outbox);
        start_routine(
            &set,
            &init_ai,
            &mut init_st,
            RoutineId::Named(1),
            About::Nothing,
            Empty,
        )
        .expect("start");

        // Also test ForceDormant::Moment(40) beside POI.
        let mut tier_pass = TierPass::default();
        let mut dormant_state = [TierState::new()];
        dormant_state[0].make_dormant(ForceDormant::Moment(n(40)));

        // Also test ItineraryWait::UntilMoment(40).
        let it = Itinerary::new(
            vec![
                ItineraryStop::with_wait(v(5, 0, 0), ItineraryWait::UntilMoment(n(40))),
                ItineraryStop::new(v(15, 0, 0)),
            ],
            n(5), // arrives at (5,0,0) on tick 10
            false,
        )
        .expect("itinerary");
        let mut it_arith = ItineraryCursor::new(v(0, 0, 0), 0);
        let mut it_step = ItineraryCursor::new(v(0, 0, 0), 0);

        let mut step_done_tick = None;
        let mut dormant_wake_tick = None;

        for tick in 1..=80_u64 {
            if let Some((chg_tick, new_rate)) = change
                && tick == chg_tick
            {
                clock.set_rate(tick, new_rate).expect("set rate");
            }
            clock.advance(tick);

            // 1. Step WaitUntilMoment.
            if step_done_tick.is_none() {
                outbox.clear();
                let mut unit_data = ();
                let ai = act_input(
                    Entity(0),
                    v(0, 0, 0),
                    tick,
                    RouteStatus::default(),
                    &spots,
                    &(),
                    &no_entity,
                );
                let mut st = ActState::new(&mut cursor, &mut wants, &mut unit_data, &mut outbox)
                    .with_day_clock(Some(&clock));
                thrum_npc::act_character(&set, &ai, &mut st);
                if outbox.ended.iter().any(|e| e.ending == Ending::Succeeded) {
                    step_done_tick = Some(tick);
                }
            }

            // 2. ForceDormant::UntilMoment.
            let inp = [TierInput {
                entity: Entity(1),
                position: v(0, 0, 0),
                number: 0,
                remaining_path: &[],
                path_speed: N::ZERO,
            }];
            tier_pass
                .update(
                    &cfg,
                    tt(tick, Some(&clock)),
                    &[v(0, 0, 0)],
                    &inp,
                    &mut dormant_state,
                    None,
                    exec,
                )
                .expect("tiers");
            if dormant_wake_tick.is_none() && dormant_state[0].tier() != Tier::Dormant {
                dormant_wake_tick = Some(tick);
            }

            // 3. ItineraryWait::UntilMoment vs tick-by-tick stepping.
            let p_step = step_itinerary_one_tick(&it, &mut it_step, tick, dt(), Some(&clock));
            if tick % 15 == 0 || tick == expected_tick || tick == expected_tick + 1 || tick == 80 {
                let p_arith = evaluate_itinerary(&it, &mut it_arith, tick, dt(), Some(&clock));
                let err = (p_arith - p_step).length();
                assert!(
                    err <= N::ONE / n(1000),
                    "{label} tick {tick}: arith {p_arith:?} != step {p_step:?}"
                );
            }
        }

        assert_eq!(
            step_done_tick,
            Some(expected_tick),
            "{label}: WaitUntilMoment"
        );
        assert_eq!(
            dormant_wake_tick,
            Some(expected_tick),
            "{label}: ForceDormant::UntilMoment"
        );
        // Verify itinerary ended wait at expected_tick and moved on expected_tick + 1.
        let mut check_at = ItineraryCursor::new(v(0, 0, 0), 0);
        assert_eq!(
            evaluate_itinerary(&it, &mut check_at, expected_tick, dt(), Some(&clock)),
            v(5, 0, 0),
            "{label}: itinerary still at stop on expected_tick"
        );
        let mut check_after = ItineraryCursor::new(v(0, 0, 0), 0);
        assert!(
            evaluate_itinerary(&it, &mut check_after, expected_tick + 1, dt(), Some(&clock)).x
                > n(5),
            "{label}: itinerary moves on expected_tick + 1"
        );
    }

    // With rate held at 1, steady moment wait equals matching tick wait (40).
    let clock1 = {
        let mut c = DayClock::new(N::ZERO, N::ONE).expect("c");
        c.advance(70);
        c
    };
    let it_moment = Itinerary::new(
        vec![
            ItineraryStop::with_wait(v(5, 0, 0), ItineraryWait::UntilMoment(n(40))),
            ItineraryStop::new(v(15, 0, 0)),
        ],
        n(5),
        false,
    )
    .expect("it_m");
    let it_tick = Itinerary::new(
        vec![
            ItineraryStop::with_wait(v(5, 0, 0), ItineraryWait::UntilTick(40)),
            ItineraryStop::new(v(15, 0, 0)),
        ],
        n(5),
        false,
    )
    .expect("it_t");
    let mut cm = ItineraryCursor::new(v(0, 0, 0), 0);
    let mut ct = ItineraryCursor::new(v(0, 0, 0), 0);
    assert_eq!(
        evaluate_itinerary(&it_moment, &mut cm, 55, dt(), Some(&clock1)),
        evaluate_itinerary(&it_tick, &mut ct, 55, dt(), None),
    );
}

#[test]
fn missing_day_clock_is_refused() {
    let mut set: RoutineSet<(), (), Empty, Empty, ()> = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "r",
        vec![Step::new(
            "w",
            StepKind::WaitUntilMoment {
                moment: Arg::Value(n(10)),
            },
        )],
    ))
    .expect("declare");
    assert_eq!(
        set.validate_clock(false),
        Err(RoutineError::MissingDayClock {
            routine: "r",
            step: "w",
        })
    );

    let it = Itinerary::new(
        vec![ItineraryStop::with_wait(
            v(1, 0, 0),
            ItineraryWait::UntilMoment(n(10)),
        )],
        n(2),
        false,
    )
    .expect("it");
    assert_eq!(it.validate_clock(false), Err(NpcError::MissingDayClock));

    let cfg = base_cfg();
    let mut pass = TierPass::default();
    let mut states = [TierState::new()];
    states[0].make_dormant(ForceDormant::Moment(n(10)));
    let inp = [TierInput {
        entity: Entity(0),
        position: v(0, 0, 0),
        number: 0,
        remaining_path: &[],
        path_speed: N::ZERO,
    }];
    assert_eq!(
        pass.update(
            &cfg,
            tt(1, None),
            &[],
            &inp,
            &mut states,
            None,
            executor(false)
        ),
        Err(NpcError::MissingDayClock)
    );
}

#[test]
fn kept_awake_until_tick_wake_hold_and_think_on_all_four_wakes() {
    let cfg = base_cfg(); // wake_hold = 12
    let exec = executor(false);
    let mut tier_pass = TierPass::default();
    let mut sense_pass = SensePass::new();
    let mut sense_state = SenseState::new();
    let fixed = FixedLevel::assemble(&[]);
    let target_index = ColliderIndex::default();
    let mind = Mind {
        cadence: Cadence::every(100).expect("100"), // long cadence so off-turn wake scoring is proven
        commitment: Commitment {
            bonus: N::ZERO,
            stay: 0,
        },
        events: &["wake"],
    };
    let mut scoring = Scoring::default();
    let mut counts = TierCounts::default();

    // 1. Kept awake until tick 10: holds Reduced at x=200 until tick 9, falls Dormant at tick 10.
    let mut ka_state = [TierState::new()];
    ka_state[0].keep_awake(Tier::Reduced, Some(10));
    let ka_inp = [TierInput {
        entity: Entity(0),
        position: v(200, 0, 0),
        number: 5,
        remaining_path: &[],
        path_speed: N::ZERO,
    }];
    for tick in 1..=10_u64 {
        tier_pass
            .update(
                &cfg,
                tt(tick, None),
                &[v(0, 0, 0)],
                &ka_inp,
                &mut ka_state,
                None,
                exec,
            )
            .expect("ka");
        if tick < 10 {
            assert_eq!(ka_state[0].tier(), Tier::Reduced);
        } else {
            assert_eq!(ka_state[0].tier(), Tier::Dormant);
        }
    }

    // 2. Wake hold & off-turn think for all 4 wake reasons:
    // - Char 0: woken by rule beyond far_radius (wake_hold = 12 -> awake ticks 5..16, Dormant at 17)
    // - Char 1: woken by noise beyond far_radius (wake_hold = 12 -> awake ticks 5..16, Dormant at 17)
    // - Char 2: woken by POI
    // - Char 3: woken by ForceDormant::Tick(5)
    let positions = [v(200, 0, 0), v(205, 0, 0), v(300, 0, 0), v(2, 0, 0)];
    let mut states = vec![TierState::new(); 4];
    states[3].make_dormant(ForceDormant::Tick(5));
    let mut counter = ThinkCounter::default();
    let mut choices: Vec<Choice> = (0_u32..4)
        .map(|i| {
            let mut ch = counter.join(0);
            ch.number = 50 + i;
            ch
        })
        .collect();
    let mut memories = vec![Memory::new(); 4];
    let senses_wake =
        Senses::new(MemoryConfig::new(4, 30)).with_hearing(HearingEntry::new(1).waking_dormant());

    let inputs: Vec<TierInput<'_>> = positions
        .iter()
        .enumerate()
        .map(|(i, &position)| TierInput {
            entity: Entity(u32::try_from(i).expect("u32")),
            position,
            number: choices[i].number,
            remaining_path: &[],
            path_speed: N::ZERO,
        })
        .collect();

    // Ticks 1..=4: POI at origin -> all 4 are Dormant (char 3 forced dormant beside POI).
    for tick in 1..=4_u64 {
        tier_pass
            .update(
                &cfg,
                tt(tick, None),
                &[v(0, 0, 0)],
                &inputs,
                &mut states,
                Some(&mut choices),
                exec,
            )
            .expect("setup");
        assert!(states.iter().all(|s| s.tier() == Tier::Dormant));
    }

    // Tick 5: POI moves to include char 2 (at 300) and origin (for char 3 whose limit ends);
    // rule wakes char 0; noise at (205, 0, 0) wakes char 1!
    tier_pass
        .update(
            &cfg,
            tt(5, None),
            &[v(0, 0, 0), v(300, 0, 0)],
            &inputs,
            &mut states,
            Some(&mut choices),
            exec,
        )
        .expect("t5 tiers");
    assert_eq!(states[2].tier(), Tier::Full); // woke by POI
    assert_eq!(states[3].tier(), Tier::Full); // woke by limit

    // Rule wakes char 0.
    let ev0 = states[0].wake_now(
        Entity(0),
        WakeReason::Rule,
        tt(5, None),
        &cfg,
        positions[0],
        Some(&mut choices[0]),
    );
    assert!(ev0.is_some());

    // Noise wakes char 1 in sense pass.
    let noise = Noise::new(v(205, 0, 0), n(3), 1, None).expect("noise");
    let observers: Vec<Observer3d<'_>> = (0..4)
        .map(|i| Observer3d {
            entity: Entity(u32::try_from(i).expect("u32")),
            position: positions[i],
            facing: v(1, 0, 0),
            look: None,
            number: choices[i].number,
            senses: &senses_wake,
            neighbours: &[],
        })
        .collect();
    let world = SenseWorld3d {
        tick: 5,
        think_cadence: mind.cadence,
        ray_allowance: 0,
        fixed: &fixed,
        target_index: &target_index,
        targets: &[],
        observer_index: None,
        noises: &[noise],
        resolve_neighbour: None,
        custom_test: None,
    };
    let mut choice_refs: Vec<Option<&mut Choice>> = choices.iter_mut().map(Some).collect();
    let mut wake_events = Vec::new();
    sense_pass
        .step_3d_tiered(
            &world,
            &mut sense_state,
            &observers,
            (&mut memories, &mut choice_refs),
            (&mut states, &cfg, tier_pass.dormant_grid(), tt(5, None)),
            (&mut wake_events, &mut counts),
            exec,
        )
        .expect("sense wake");
    assert_eq!(wake_events.len(), 1);
    assert_ne!(states[1].tier(), Tier::Dormant);

    // Every single one of the 4 woken characters scores on tick 5 despite cadence 100 and number 50..53!
    for i in 0..4 {
        let scored = think_tiered(
            Entity(u32::try_from(i).expect("u32")),
            &mut choices[i],
            (states[i].tier(), &cfg, &mut counts),
            5,
            &mind,
            (&mut scoring, None),
            |_v, s| {
                let _ = s.score(OptionId(0)).by("a", N::ONE, Curve::plain());
            },
        );
        assert!(
            scored,
            "character {i} must score on wake tick regardless of turn"
        );
    }

    // Check wake_hold = 12 for char 0 (rule) and char 1 (noise): awake ticks 6..=16, Dormant at tick 17!
    for tick in 6..=17_u64 {
        tier_pass
            .update(
                &cfg,
                tt(tick, None),
                &[v(0, 0, 0)],
                &inputs,
                &mut states,
                Some(&mut choices),
                exec,
            )
            .expect("hold tick");
        if tick < 17 {
            assert_ne!(
                states[0].tier(),
                Tier::Dormant,
                "rule wake held at tick {tick}"
            );
            assert_ne!(
                states[1].tier(),
                Tier::Dormant,
                "noise wake held at tick {tick}"
            );
        } else {
            assert_eq!(
                states[0].tier(),
                Tier::Dormant,
                "rule wake expires at tick 17"
            );
            assert_eq!(
                states[1].tier(),
                Tier::Dormant,
                "noise wake expires at tick 17"
            );
        }
    }
}

fn record_next_tick(
    ctx: &mut thrum_npc::CustomStepCtx<'_, (), Vec<u64>, Empty, ()>,
    _: &mut Empty,
    _: u64,
) -> thrum_npc::StepOutcome {
    let tick = ctx.view().tick;
    ctx.character_data.push(tick);
    thrum_npc::StepOutcome::Succeeded
}

#[test]
fn asleep_until_step_succeeds_on_limit_and_on_early_noise_wake() {
    let cfg = base_cfg();
    let exec = executor(false);
    let mut set: RoutineSet<(), Vec<u64>, Empty, Empty, ()> = RoutineSet::new();

    set.declare(Routine::named(
        1,
        "sleep_then_act",
        vec![
            Step::new(
                "sleep",
                StepKind::AsleepUntil {
                    until: SleepUntil::Tick(Arg::Value(20)),
                },
            ),
            Step::new(
                "next",
                StepKind::Custom {
                    run: record_next_tick,
                    end: None,
                },
            ),
        ],
    ))
    .expect("declare");

    let spots = Spots::new();
    let fixed = FixedLevel::assemble(&[]);
    let target_index = ColliderIndex::default();
    let senses_wake =
        Senses::new(MemoryConfig::new(4, 30)).with_hearing(HearingEntry::new(1).waking_dormant());

    // Two characters: char 0 wakes at limit tick 20; char 1 woken early by noise at tick 10.
    let positions = [v(0, 0, 0), v(2, 0, 0)];
    let mut states = vec![TierState::new(); 2];
    let mut cursors = vec![Cursor::<Empty, Empty>::default(); 2];
    let mut wants = vec![CharacterWants::default(); 2];
    let mut next_ticks = vec![Vec::<u64>::new(); 2];
    let mut memories = vec![Memory::new(); 2];
    let mut outbox = ActOutbox::default();
    let mut tier_pass = TierPass::default();
    let mut sense_pass = SensePass::new();
    let mut sense_state = SenseState::new();
    let mut counts = TierCounts::default();

    for i in 0..2 {
        let ai = act_input(
            Entity(u32::try_from(i).expect("u32")),
            positions[i],
            0,
            RouteStatus::default(),
            &spots,
            &(),
            &no_entity,
        );
        let mut st = ActState::new(
            &mut cursors[i],
            &mut wants[i],
            &mut next_ticks[i],
            &mut outbox,
        );
        start_routine(
            &set,
            &ai,
            &mut st,
            RoutineId::Named(1),
            About::Nothing,
            Empty,
        )
        .expect("start");
    }
    for req in &outbox.sleep_requests {
        states[req.character.0 as usize].make_dormant(req.until);
    }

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

    for tick in 1..=22_u64 {
        tier_pass
            .update(
                &cfg,
                tt(tick, None),
                &[v(0, 0, 0)],
                &inputs,
                &mut states,
                None,
                exec,
            )
            .expect("tiers");

        // On tick 10, emit a waking noise near char 1 (at (2,0,0)) with radius 1 (misses char 0 at origin).
        let noises = if tick == 10 {
            vec![Noise::new(v(2, 0, 0), n(1), 1, None).expect("noise")]
        } else {
            vec![]
        };
        let observers: Vec<Observer3d<'_>> = (0..2)
            .map(|i| Observer3d {
                entity: Entity(u32::try_from(i).expect("u32")),
                position: positions[i],
                facing: v(1, 0, 0),
                look: None,
                number: u32::try_from(i).expect("u32"),
                senses: &senses_wake,
                neighbours: &[],
            })
            .collect();
        let world = SenseWorld3d {
            tick,
            think_cadence: Cadence::every(1).expect("1"),
            ray_allowance: 0,
            fixed: &fixed,
            target_index: &target_index,
            targets: &[],
            observer_index: None,
            noises: &noises,
            resolve_neighbour: None,
            custom_test: None,
        };
        let mut choice_refs: Vec<Option<&mut Choice>> = vec![None, None];
        let mut wake_events = Vec::new();
        sense_pass
            .step_3d_tiered(
                &world,
                &mut sense_state,
                &observers,
                (&mut memories, &mut choice_refs),
                (&mut states, &cfg, tier_pass.dormant_grid(), tt(tick, None)),
                (&mut wake_events, &mut counts),
                exec,
            )
            .expect("senses");

        outbox.clear();
        for i in 0..2 {
            let ai = act_input(
                Entity(u32::try_from(i).expect("u32")),
                positions[i],
                tick,
                RouteStatus::default(),
                &spots,
                &(),
                &no_entity,
            );
            let mut st = ActState::new(
                &mut cursors[i],
                &mut wants[i],
                &mut next_ticks[i],
                &mut outbox,
            );
            act_character_tiered(
                &set,
                &ai,
                &mut st,
                (states[i].tier(), &cfg, &mut counts),
                u32::try_from(i).expect("u32"),
                states[i].woke_this_tick,
            );
        }
        for req in &outbox.sleep_requests {
            states[req.character.0 as usize].make_dormant(req.until);
        }
    }

    // Char 0's next step ran on tick 20 (when its limit ended).
    assert_eq!(next_ticks[0], vec![20]);
    // Char 1's next step ran on tick 10 (when noise woke it early).
    assert_eq!(next_ticks[1], vec![10]);
}

#[test]
fn dormant_left_out_runs_far_routine_in_same_step_order_as_full() {
    let cfg_no_dormant = base_cfg().without_tier(Tier::Dormant).expect("no dormant");
    let cfg_full_only = base_cfg().only_full();
    let exec = executor(false);

    let tag = SpotTag(1);
    let mut set: RoutineSet<(), (), Empty, Empty, ()> = RoutineSet::new();
    set.declare(Routine::for_option(
        OptionId(0),
        "errand",
        vec![
            Step::new(
                "go",
                StepKind::GoTo {
                    target: GoTarget::Point(v(10, 0, 0)),
                    arrival: N::ONE / n(2),
                    pace: None,
                    filter: None,
                    succeed_when_gone: false,
                },
            ),
            Step::new(
                "wait",
                StepKind::Wait {
                    duration: Arg::Value(8),
                },
            ),
            Step::new(
                "claim",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(tag),
                        radius: n(20),
                        least: N::ZERO,
                        owner: None,
                        refuse: None,
                    },
                    keep: false,
                },
            ),
        ],
    ))
    .expect("declare");

    let run_with_cfg = |cfg: &TierConfig| -> (Vec<u16>, Ending, Tier, u64) {
        let mut spots = Spots::new();
        spots
            .place(
                Owner::Piece(1),
                Pose::at(v(10, 0, 0)),
                &[Spot::at(v(0, 0, 0), tag)],
            )
            .expect("place");

        let mut pass = TierPass::default();
        let mut state = [TierState::new()];
        let mut counter = ThinkCounter::default();
        let mut choice = counter.join(0);
        let mut cursor = Cursor::<Empty, Empty>::default();
        let mut wants = CharacterWants::default();
        let mut outbox = ActOutbox::default();
        let mut scoring = Scoring::default();
        let mut counts = TierCounts::default();
        let mind = Mind {
            cadence: Cadence::every(1).expect("1"),
            commitment: Commitment {
                bonus: N::ZERO,
                stay: 0,
            },
            events: &["wake"],
        };

        let mut pos = v(0, 0, 0);
        let mut steps_seen = Vec::new();
        let mut ending = None;
        let mut observed_tier = Tier::Full;

        for tick in 1..=60_u64 {
            let inp = [TierInput {
                entity: Entity(0),
                position: pos,
                number: 0,
                remaining_path: &[],
                path_speed: N::ZERO,
            }];
            // POI far away at (500, 0, 0) so character is beyond far_radius.
            pass.update(
                cfg,
                tt(tick, None),
                &[v(500, 0, 0)],
                &inp,
                &mut state,
                Some(&mut [choice]),
                exec,
            )
            .expect("tiers");
            observed_tier = state[0].tier();

            think_tiered(
                Entity(0),
                &mut choice,
                (observed_tier, cfg, &mut counts),
                tick,
                &mind,
                (&mut scoring, None),
                |_v, s| {
                    let _ = s.score(OptionId(0)).by("go", N::ONE, Curve::plain());
                },
            );

            outbox.clear();
            let mut unit_data = ();
            let ai = act_input(
                Entity(0),
                pos,
                tick,
                RouteStatus::default(),
                &spots,
                &(),
                &no_entity,
            );
            let mut st = ActState::new(&mut cursor, &mut wants, &mut unit_data, &mut outbox)
                .with_choice(&mut choice);
            act_character_tiered(
                &set,
                &ai,
                &mut st,
                (observed_tier, cfg, &mut counts),
                0,
                state[0].woke_this_tick,
            );
            if let Some(ref active) = cursor.active
                && let Some(top) = active.frames.last()
                && steps_seen.last().copied() != Some(top.step_slot)
            {
                steps_seen.push(top.step_slot);
            }
            let mut claim_ended = Vec::new();
            settle_act_pass(&set, &mut spots, &mut outbox, &mut claim_ended, |sp, ob| {
                let mut unit_data2 = ();
                let ai2 = act_input(
                    Entity(0),
                    pos,
                    tick,
                    RouteStatus::default(),
                    sp,
                    &(),
                    &no_entity,
                );
                let mut st2 = ActState::new(&mut cursor, &mut wants, &mut unit_data2, ob)
                    .with_choice(&mut choice);
                finish_character_claim(&set, &ai2, &mut st2);
            });
            if let Some(ev) = outbox.ended.first() {
                ending = Some(ev.ending);
                break;
            }
            // Move toward (10, 0, 0) at 5 units/s when GoTo wants movement.
            if wants.steering().is_some() && pos.x < n(10) {
                pos = V::new((pos.x + n(5) * dt()).min(n(10)), N::ZERO, N::ZERO);
            }
        }
        (
            steps_seen,
            ending.expect("routine ended"),
            observed_tier,
            counts.think[observed_tier.index()],
        )
    };

    let (far_steps, far_end, far_tier, far_thinks) = run_with_cfg(&cfg_no_dormant);
    let (full_steps, full_end, full_tier, full_thinks) = run_with_cfg(&cfg_full_only);

    assert_eq!(far_tier, Tier::Far);
    assert_eq!(full_tier, Tier::Full);
    assert_eq!(far_steps, vec![0, 1, 2]);
    assert_eq!(far_steps, full_steps);
    assert_eq!(far_end, Ending::Succeeded);
    assert_eq!(full_end, Ending::Succeeded);
    assert!(
        far_thinks < full_thinks,
        "Far scores at Far interval, fewer times than Full"
    );
}
