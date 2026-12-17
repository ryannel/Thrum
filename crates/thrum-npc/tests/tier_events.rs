//! WP6.8: FellDormant event + rule-assigned itinerary on that tick, UntilTick itinerary waits
//! matching tick-by-tick stepping, waking Dormant characters by noise, and coarse-grid cell
//! examination counts with 1,000 Dormant characters.

use thrum_core::profile::Number as N;
use thrum_npc::{
    Cadence, Choice, Entity, HearingEntry, Itinerary, ItineraryCursor, ItineraryStop,
    ItineraryWait, Memory, MemoryConfig, Noise, Observer3d, SensePass, SenseState, SenseWorld3d,
    Senses, ThinkCounter, Tier, TierConfig, TierCounts, TierEvent, TierInput, TierPass, TierState,
    WakeReason, evaluate_itinerary, step_itinerary_one_tick,
};
use thrum_sim3d::{ColliderIndex, FixedLevel, Vector3 as V};

use crate::support::{dt, executor, n, tt, v};

fn tier_cfg() -> TierConfig {
    TierConfig::new(n(10), n(25), n(50), n(2))
        .expect("cfg")
        .with_dormant(10, n(20))
        .expect("dormant")
}

#[test]
fn fell_dormant_event_allows_rule_to_assign_itinerary_on_that_tick() {
    let cfg = tier_cfg();
    let exec = executor(false);
    let mut pass = TierPass::default();
    let mut states = [TierState::new()];
    let mut pos = v(0, 0, 0);

    // Tick 1: Full near POI.
    let inp = |p: V| {
        [TierInput {
            entity: Entity(7),
            position: p,
            number: 0,
            remaining_path: &[],
            path_speed: N::ZERO,
        }]
    };
    pass.update(
        &cfg,
        tt(1, None),
        &[v(0, 0, 0)],
        &inp(pos),
        &mut states,
        None,
        exec,
    )
    .expect("t1");
    assert_eq!(states[0].tier(), Tier::Full);

    // Tick 2: POI leaves -> character falls Dormant and emits exactly one FellDormant event.
    pass.update(
        &cfg,
        tt(2, None),
        &[v(500, 0, 0)],
        &inp(pos),
        &mut states,
        None,
        exec,
    )
    .expect("t2");
    assert_eq!(states[0].tier(), Tier::Dormant);
    assert_eq!(
        pass.events(),
        &[TierEvent::FellDormant {
            character: Entity(7),
            tick: 2,
        }]
    );

    // Rule placed after the tier pass sees FellDormant and assigns an itinerary on tick 2!
    let it = Itinerary::new(
        vec![ItineraryStop::new(v(20, 0, 0))],
        n(5), // 0.5 units/tick -> 8 ticks = 4 units at tick 10
        false,
    )
    .expect("itinerary");
    states[0].set_itinerary(it, pos, 2);

    // Tick 10 (dormant interval 10, number 0 -> due on tick 10): 8 ticks since tick 2 = 4 units!
    pass.update(
        &cfg,
        tt(10, None),
        &[v(500, 0, 0)],
        &inp(pos),
        &mut states,
        None,
        exec,
    )
    .expect("t10");
    assert_eq!(pass.dormant_places().len(), 1);
    pos = pass.dormant_places()[0].place;
    assert!(
        (pos - v(4, 0, 0)).length() <= N::ONE / n(1000),
        "expected (4,0,0), got {pos:?}"
    );
}

#[test]
fn itinerary_wait_until_tick_ends_on_that_tick_and_matches_stepping() {
    // Stop 0 at (10, 0, 0) with UntilTick(50), then Stop 1 at (20, 0, 0).
    // Starting from tick 0 (arrives at tick 20) and starting from tick 15 (arrives at tick 35):
    // both leave Stop 0 on tick 50 and reach (20, 0, 0) on tick 70!
    let it = Itinerary::new(
        vec![
            ItineraryStop::with_wait(v(10, 0, 0), ItineraryWait::UntilTick(50)),
            ItineraryStop::new(v(20, 0, 0)),
        ],
        n(5),
        false,
    )
    .expect("itinerary");

    for start_tick in [0_u64, 15_u64] {
        let mut arith = ItineraryCursor::new(v(0, 0, 0), start_tick);
        let mut stepped = ItineraryCursor::new(v(0, 0, 0), start_tick);
        for tick in (start_tick + 1)..=80_u64 {
            let p_step = step_itinerary_one_tick(&it, &mut stepped, tick, dt(), None);
            if tick % 10 == 0 || tick == 50 || tick == 51 || tick == 70 {
                let p_arith = evaluate_itinerary(&it, &mut arith, tick, dt(), None);
                let err = (p_arith - p_step).length();
                assert!(
                    err <= N::ONE / n(1000),
                    "start={start_tick} tick={tick}: arith={p_arith:?} vs stepped={p_step:?}"
                );
            }
        }
        // At tick 50 it was still at (10,0,0), by tick 70 it reached (20,0,0).
        let mut check50 = ItineraryCursor::new(v(0, 0, 0), start_tick);
        assert_eq!(
            evaluate_itinerary(&it, &mut check50, 50, dt(), None),
            v(10, 0, 0)
        );
        let mut check51 = ItineraryCursor::new(v(0, 0, 0), start_tick);
        assert!(evaluate_itinerary(&it, &mut check51, 51, dt(), None).x > n(10));
    }
}

#[test]
fn noise_wakes_only_matching_dormant_in_radius_and_examines_only_touched_cells() {
    let cfg = tier_cfg(); // cell_size = 20
    let exec = executor(false);
    let mut tier_pass = TierPass::default();
    let mut sense_pass = SensePass::new();
    let mut sense_state = SenseState::new();
    let fixed = FixedLevel::assemble(&[]);
    let target_index = ColliderIndex::default();

    // 1,000 Dormant characters spread over a 50x20 grid (spacing 25 units -> 1,250 x 500 level).
    // Cell size is 20, noise radius is 15 around (0, 0, 0) -> touches cells [-1..=0] x [-1..=0] x [-1..=0].
    let count = 1_000_usize;
    let mut positions = Vec::with_capacity(count);
    for i in 0..count {
        let gx = i32::try_from(i % 50).expect("i32");
        let gz = i32::try_from(i / 50).expect("i32");
        positions.push(v(gx * 25, 0, gz * 25));
    }
    // Put character 1 also near origin (5, 0, 0) so we can test a non-waking noise kind vs waking.
    positions[0] = v(4, 0, 0); // inside radius 15, listens to kind 1 (waking)
    positions[1] = v(6, 0, 0); // inside radius 15, listens to kind 1 (NOT waking)
    positions[2] = v(30, 0, 0); // outside radius 15, listens to kind 1 (waking)

    let senses_waking = Senses::new(MemoryConfig::new(4, 30))
        .with_hearing(HearingEntry::waking(1, 0).waking_dormant());
    let senses_non_waking =
        Senses::new(MemoryConfig::new(4, 30)).with_hearing(HearingEntry::waking(1, 0));

    let mut states = vec![TierState::new(); count];
    let mut counter = ThinkCounter::default();
    let mut choices: Vec<Choice> = (0..count).map(|_| counter.join(0)).collect();
    let mut memories = vec![Memory::new(); count];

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

    // No POI -> all 1,000 are Dormant and indexed in DormantGrid.
    tier_pass
        .update(&cfg, tt(1, None), &[], &inputs, &mut states, None, exec)
        .expect("tier update");
    assert_eq!(tier_pass.dormant_grid().len(), 1_000);

    // Emit noise of kind 1 at origin with radius 15.
    let noise = Noise::new(v(0, 0, 0), n(15), 1, None).expect("noise");
    let observers: Vec<Observer3d<'_>> = (0..count)
        .map(|i| Observer3d {
            entity: Entity(u32::try_from(i).expect("u32")),
            position: positions[i],
            facing: v(1, 0, 0),
            look: None,
            number: u32::try_from(i).expect("u32"),
            senses: if i == 1 {
                &senses_non_waking
            } else {
                &senses_waking
            },
            neighbours: &[],
        })
        .collect();
    let world = SenseWorld3d {
        tick: 1,
        think_cadence: Cadence::every(1).expect("1"),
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
    let mut tier_counts = TierCounts::default();

    let sc = sense_pass
        .step_3d_tiered(
            &world,
            &mut sense_state,
            &observers,
            (&mut memories, &mut choice_refs),
            (&mut states, &cfg, tier_pass.dormant_grid(), tt(1, None)),
            (&mut wake_events, &mut tier_counts),
            exec,
        )
        .expect("sense pass");

    // Only char 0 woke! Char 1 had non-waking senses; char 2 was outside radius.
    assert_eq!(sc.dormant_woken, 1);
    assert_eq!(wake_events.len(), 1);
    assert!(matches!(
        wake_events[0],
        TierEvent::Woke {
            character: Entity(0),
            tick: 1,
            reason: WakeReason::Noise,
            ..
        }
    ));
    assert_ne!(states[0].tier(), Tier::Dormant);
    assert_eq!(states[1].tier(), Tier::Dormant);
    assert_eq!(states[2].tier(), Tier::Dormant);

    // Grid cell pruning: only the 2 characters in cell (0, 0, 0) were examined out of 1,000!
    assert_eq!(
        sc.dormant_examined, 2,
        "must examine only characters in grid cells reached by radius 15, got {}",
        sc.dormant_examined
    );
}
