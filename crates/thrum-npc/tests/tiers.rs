//! WP6.1: tier assignment by nearest point of interest, hysteresis, omitted tiers, no-POI
//! fallback, kept-awake and made-dormant limits, world-state encoding/decoding, and worker parity.

use thrum_core::profile::{Number as N, StateDecode, StateReader};
use thrum_npc::{Entity, ForceDormant, Tier, TierConfig, TierInput, TierPass, TierState};
use thrum_sim3d::Vector3 as V;

use crate::support::{encode_bytes, executor, n, tt, v};

fn base_config() -> TierConfig {
    TierConfig::new(n(10), n(25), n(50), n(2)).expect("valid tier config")
}

#[test]
fn radii_with_two_moving_pois() {
    let cfg = base_config();
    let mut pass = TierPass::default();
    let exec = executor(false);

    // Four characters along X: 5, 18, 40, 80.
    let positions = [v(5, 0, 0), v(18, 0, 0), v(40, 0, 0), v(80, 0, 0)];
    let mut states = vec![TierState::new(); 4];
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

    // POI 0 at origin, POI 1 far away at (200, 0, 0).
    let pois = [v(0, 0, 0), v(200, 0, 0)];
    let counts = pass
        .update(&cfg, tt(1, None), &pois, &inputs, &mut states, None, exec)
        .expect("tier update");
    assert_eq!(states[0].tier(), Tier::Full);
    assert_eq!(states[1].tier(), Tier::Reduced);
    assert_eq!(states[2].tier(), Tier::Far);
    assert_eq!(states[3].tier(), Tier::Dormant);
    assert_eq!(counts.characters, [1, 1, 1, 1]);

    // Move POI 1 to (78, 0, 0): character 3 is now inside Full radius of POI 1!
    let pois2 = [v(0, 0, 0), v(78, 0, 0)];
    pass.update(&cfg, tt(2, None), &pois2, &inputs, &mut states, None, exec)
        .expect("tier update 2");
    assert_eq!(states[0].tier(), Tier::Full);
    assert_eq!(states[3].tier(), Tier::Full);
    // Character 2 at x=40 is 38 from POI 1 and 40 from POI 0 -> Far.
    assert_eq!(states[2].tier(), Tier::Far);
}

#[test]
fn hysteresis_prevents_chatter_and_changes_once_beyond_margin() {
    let cfg = base_config(); // full=10, hysteresis=2 -> leaves Full > 12, enters Full < 8
    let mut pass = TierPass::default();
    let exec = executor(false);
    let poi = [v(0, 0, 0)];

    let mut states = vec![TierState::new()];
    let step = |pass: &mut TierPass, states: &mut [TierState], x: N, tick: u64| {
        let inp = [TierInput {
            entity: Entity(0),
            position: V::new(x, N::ZERO, N::ZERO),
            number: 0,
            remaining_path: &[],
            path_speed: N::ZERO,
        }];
        pass.update(&cfg, tt(tick, None), &poi, &inp, states, None, exec)
            .expect("update");
        states[0].tier()
    };

    // Start inside Full at 9.5.
    assert_eq!(step(&mut pass, &mut states, n(19) / n(2), 1), Tier::Full);

    // Oscillate back and forth across 10.0 within +/- 2.0 (9.0 <-> 11.5): tier stays Full.
    let mut changes = 0;
    let mut prev = states[0].tier();
    for (i, &x) in [n(23) / n(2), n(9), n(11), n(19) / n(2), n(23) / n(2)]
        .iter()
        .enumerate()
    {
        let now = step(&mut pass, &mut states, x, 2 + i as u64);
        if now != prev {
            changes += 1;
            prev = now;
        }
    }
    assert_eq!(
        changes, 0,
        "small oscillations across radius must not change tier"
    );
    assert_eq!(states[0].tier(), Tier::Full);

    // Cross beyond 10 + 2 = 12 (to 13): changes once to Reduced.
    assert_eq!(step(&mut pass, &mut states, n(13), 10), Tier::Reduced);
    // Move back to 9 (within 10 - 2 = 8): still Reduced.
    assert_eq!(step(&mut pass, &mut states, n(9), 11), Tier::Reduced);
    // Cross below 8 (to 7): changes once back to Full.
    assert_eq!(step(&mut pass, &mut states, n(7), 12), Tier::Full);
}

#[test]
fn omitted_tiers_and_no_poi_fallback() {
    let exec = executor(false);
    let mut pass = TierPass::default();

    // Leave Reduced out: inside reduced_radius gets Far (next outward).
    let cfg_no_reduced = base_config()
        .without_tier(Tier::Reduced)
        .expect("without Reduced");
    let positions = [v(5, 0, 0), v(18, 0, 0), v(40, 0, 0), v(80, 0, 0)];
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
    let mut states = vec![TierState::new(); 4];
    pass.update(
        &cfg_no_reduced,
        tt(1, None),
        &[v(0, 0, 0)],
        &inputs,
        &mut states,
        None,
        exec,
    )
    .expect("update");
    assert_eq!(states[0].tier(), Tier::Full);
    assert_eq!(states[1].tier(), Tier::Far);
    assert_eq!(states[2].tier(), Tier::Far);
    assert_eq!(states[3].tier(), Tier::Dormant);

    // No POI -> outermost kept tier.
    let mut states_no_poi = vec![TierState::new(); 4];
    pass.update(
        &cfg_no_reduced,
        tt(1, None),
        &[],
        &inputs,
        &mut states_no_poi,
        None,
        exec,
    )
    .expect("update no poi");
    assert!(states_no_poi.iter().all(|s| s.tier() == Tier::Dormant));

    // Leave Dormant out + no POI -> every character is Far (outermost kept).
    let cfg_no_dormant = base_config()
        .without_tier(Tier::Dormant)
        .expect("without Dormant");
    let mut states_far = vec![TierState::new(); 4];
    pass.update(
        &cfg_no_dormant,
        tt(1, None),
        &[],
        &inputs,
        &mut states_far,
        None,
        exec,
    )
    .expect("update no dormant no poi");
    assert!(states_far.iter().all(|s| s.tier() == Tier::Far));
}

#[test]
fn kept_awake_and_made_dormant_limits() {
    let cfg = base_config();
    let mut pass = TierPass::default();
    let exec = executor(false);
    let poi = [v(0, 0, 0)];

    // Character 0: kept awake at Reduced; starts at 100 (beyond far_radius) -> Reduced, then
    // moves to 5 (inside full_radius) -> Full.
    // Character 1: made dormant until tick 10 beside POI -> Dormant until 9, Full at 10.
    // Character 2: made dormant until woken beside POI -> Dormant until rule wakes it.
    let mut states = vec![TierState::new(); 3];
    states[0].keep_awake(Tier::Reduced, None);
    states[1].make_dormant(ForceDormant::Tick(10));
    states[2].make_dormant(ForceDormant::Woken);

    let make_inputs = |x0: i32| {
        [
            TierInput {
                entity: Entity(0),
                position: v(x0, 0, 0),
                number: 0,
                remaining_path: &[],
                path_speed: N::ZERO,
            },
            TierInput {
                entity: Entity(1),
                position: v(1, 0, 0),
                number: 1,
                remaining_path: &[],
                path_speed: N::ZERO,
            },
            TierInput {
                entity: Entity(2),
                position: v(1, 0, 0),
                number: 2,
                remaining_path: &[],
                path_speed: N::ZERO,
            },
        ]
    };

    for tick in 1..=9 {
        let inp = make_inputs(100);
        pass.update(&cfg, tt(tick, None), &poi, &inp, &mut states, None, exec)
            .expect("update");
        assert_eq!(states[0].tier(), Tier::Reduced);
        assert_eq!(states[1].tier(), Tier::Dormant);
        assert_eq!(states[2].tier(), Tier::Dormant);
    }

    // Tick 10: char 0 moves inside full_radius -> Full; char 1's limit ends -> Full; char 2 still Dormant.
    let inp10 = make_inputs(5);
    pass.update(&cfg, tt(10, None), &poi, &inp10, &mut states, None, exec)
        .expect("update 10");
    assert_eq!(states[0].tier(), Tier::Full);
    assert_eq!(states[1].tier(), Tier::Full);
    assert_eq!(states[2].tier(), Tier::Dormant);

    // Rule wakes char 2 on tick 11.
    let ev = states[2].wake_now(
        Entity(2),
        thrum_npc::WakeReason::Rule,
        tt(11, None),
        &cfg,
        v(1, 0, 0),
        None,
    );
    assert!(ev.is_some());
    pass.update(&cfg, tt(11, None), &poi, &inp10, &mut states, None, exec)
        .expect("update 11");
    assert_eq!(states[2].tier(), Tier::Full);
}

#[test]
fn tier_and_limits_are_world_state_and_match_across_workers() {
    let cfg = base_config();
    let poi = [v(0, 0, 0)];
    let positions: Vec<V> = (0..64).map(|i| v(i * 2, 0, (i % 5) * 3)).collect();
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

    let mut serial_states = vec![TierState::new(); 64];
    serial_states[50].keep_awake(Tier::Reduced, Some(20));
    serial_states[2].make_dormant(ForceDormant::Tick(15));
    let mut parallel_states = serial_states.clone();

    let mut serial_pass = TierPass::default();
    let mut parallel_pass = TierPass::default();

    // Encode state before a tier change.
    serial_pass
        .update(
            &cfg,
            tt(1, None),
            &poi,
            &inputs,
            &mut serial_states,
            None,
            executor(false),
        )
        .expect("serial 1");
    parallel_pass
        .update(
            &cfg,
            tt(1, None),
            &poi,
            &inputs,
            &mut parallel_states,
            None,
            executor(true),
        )
        .expect("parallel 1");
    assert_eq!(serial_states, parallel_states);

    let before_bytes = encode_bytes(&serial_states[0]);
    assert_eq!(serial_states[0].tier(), Tier::Full);

    // Move POI far away so char 0 changes from Full -> Dormant.
    serial_pass
        .update(
            &cfg,
            tt(2, None),
            &[v(500, 0, 0)],
            &inputs,
            &mut serial_states,
            None,
            executor(false),
        )
        .expect("serial 2");
    parallel_pass
        .update(
            &cfg,
            tt(2, None),
            &[v(500, 0, 0)],
            &inputs,
            &mut parallel_states,
            None,
            executor(true),
        )
        .expect("parallel 2");
    assert_eq!(serial_states, parallel_states);
    assert_eq!(serial_states[0].tier(), Tier::Dormant);

    let after_bytes = encode_bytes(&serial_states[0]);
    assert_ne!(before_bytes, after_bytes);

    let mut reader = StateReader::new(&before_bytes, 1 << 16).expect("reader");
    let decoded = TierState::decode(&mut reader).expect("decode before");
    assert_eq!(decoded.tier(), Tier::Full);

    // Also verify limits round-trip through StateEncode/StateDecode.
    let limit_bytes = encode_bytes(&serial_states[50]);
    let mut reader2 = StateReader::new(&limit_bytes, 1 << 16).expect("reader 2");
    let decoded_limit = TierState::decode(&mut reader2).expect("decode limit");
    assert_eq!(decoded_limit, serial_states[50]);
}
