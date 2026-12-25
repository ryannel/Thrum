//! Headless world-commit, rollback, deduplication, jump-parity and canopy-partition
//! guards for ENVIRONMENT WP2 (WP2.3 and WP2.4).

use std::num::NonZeroU32;
use std::sync::Arc;

use thrum_cloud_model::{
    DayChange, DayEdit, Fog, Ground as CloudGround, GroundProfile, GroundState, Parameters, State,
    WeatherSelection,
};
use thrum_core::{StableId, WorldEpoch};
use thrum_rain_model::{
    Account, ApplyOutcome, Canopy, Ground as RainGround, GroundClass, Profile as RainProfile,
    RainInterval, RainReceipt, RainState, Shelter, StreamCursor, Tree,
};
use v1_game::{
    FOREST_CLASS, FOREST_DRYING_FLUX, FOREST_RAIN_FLUX, ForestRain, VALLEY_PRODUCT_REVISIONS,
    simulation::{
        Command, ComponentEntity, Position, SimConfig, SimError, Simulation, Velocity, Weather,
    },
};

const DT: f64 = 1.0 / 60.0;

fn small_cloud_ground() -> Arc<CloudGround> {
    let profile = GroundProfile {
        shore_margin: 40.0,
        calm: [2.0, 8.0],
        twilight: [-6.0, 10.0],
        cooling_seconds: 10_800.0,
        warming_seconds: 320.0,
    };
    let radiative = Fog {
        liquid_water: 0.000_128,
        droplet_radius: 10e-6,
        depth: 65.0,
        depression: 12.0,
        softness: 9.0,
        pooling: 0.48,
        drifting: true,
        affinity: thrum_cloud_model::Affinity::Land,
        centre: [-214.0, -296.0],
        radius: [370.0, 139.0],
        noise: 0.98,
        noise_scale: 24.0,
        radiative: true,
    };
    let bank = Fog {
        liquid_water: 0.000_5,
        droplet_radius: 10e-6,
        depth: 32.0,
        depression: 0.0,
        softness: 11.0,
        pooling: 0.0,
        drifting: true,
        affinity: thrum_cloud_model::Affinity::Land,
        centre: [0.0, 8.0],
        radius: [60.0, 47.0],
        noise: 0.08,
        noise_scale: 30.0,
        radiative: false,
    };
    Arc::new(CloudGround::new(profile, vec![radiative, bank]).expect("valid cloud ground"))
}

fn small_rain_tree(canopy: &Canopy) -> Arc<Tree> {
    // 6x6 bed with a shallow central hollow surrounded by a rim.
    let mut heights = Vec::with_capacity(36);
    for z in 0..6 {
        for x in 0..6 {
            let edge = x == 0 || x == 5 || z == 0 || z == 5;
            heights.push(if edge { 1.0 } else { 0.95 });
        }
    }
    let bed = RainGround::new([0.0, 0.0], 0.5, [6, 6], heights).expect("valid rain bed");
    let profile = RainProfile {
        least_depth: 0.008,
        canopy_cell: 0.5,
        edge_width: 0.0,
        ..RainProfile::default()
    };
    Arc::new(Tree::prepare(&bed, canopy, &profile).expect("valid rain tree"))
}

fn flat_rain_tree(canopy: &Canopy) -> Arc<Tree> {
    let heights = vec![1.0; 16];
    let bed = RainGround::new([0.0, 0.0], 0.5, [4, 4], heights).expect("valid flat bed");
    let profile = RainProfile {
        least_depth: 0.008,
        canopy_cell: 0.5,
        edge_width: 0.0,
        ..RainProfile::default()
    };
    Arc::new(Tree::prepare(&bed, canopy, &profile).expect("valid flat tree"))
}

fn build_forest_sim(tree: Arc<Tree>, class: GroundClass) -> (Simulation, thrum_core::Handle) {
    let config = SimConfig {
        tick_hz: NonZeroU32::new(60).expect("60 Hz"),
        entity_capacity: 2,
        peer_capacity: 0,
        actions_per_frame: 4,
        movement_speed: 6.0,
    };
    let mut sim = Simulation::new_clouded(WorldEpoch(77), config).expect("clouded sim");
    let mover = sim
        .seed(ComponentEntity {
            id: StableId(1),
            position: Position([f64::MAX, 0.0, 0.0]),
            velocity: Velocity([f64::MAX, 0.0, 0.0]),
            health: 100,
            ownership: None,
            visual: Some(0),
        })
        .expect("mover entity");

    let cloud_ground = small_cloud_ground();
    let sky = Parameters {
        coverage: 0.0,
        kind: 0.66,
        wind: [2.0, 0.0],
        time_scale: 1.0,
        tower: None,
    };
    let mut state = State::new(sky, 12.0, 0).expect("cloud state");
    state.set_ground(
        GroundState::new(vec![0.0; cloud_ground.rows().len()], 0.0, 244_000.0)
            .expect("ground state"),
    );
    let rain = ForestRain::new(
        tree,
        class,
        VALLEY_PRODUCT_REVISIONS,
        FOREST_RAIN_FLUX,
        FOREST_DRYING_FLUX,
        DT,
    )
    .expect("forest rain");
    let weather = Weather::forest_with_rain(state, cloud_ground, 16.0 / 24.0, Some(rain))
        .expect("forest weather");
    sim.seed_weather(Some(weather)).expect("seed weather");
    (sim, mover)
}

#[derive(Clone, Debug, PartialEq)]
struct FiveCommitWitness {
    tick: u64,
    phase: thrum_cloud_model::DayPhase,
    source_interval: Option<RainInterval>,
    rain_state: RainState,
    stores_reaches: [[(f64, f64); 3]; 1],
    account: Account,
    receipt: RainReceipt,
    cursor: StreamCursor,
}

fn witness(sim: &mut Simulation) -> FiveCommitWitness {
    let page = sim.published_page().expect("published page");
    let phase = page.forest_phase().expect("forest phase");
    let rain = page.forest_rain().expect("forest rain");
    let ex = rain.exchange();
    let stores = ex.stores();
    let reaches = std::array::from_fn(|r| {
        let s = stores.store(0, r);
        (s.surface, s.fill)
    });
    FiveCommitWitness {
        tick: page.id().tick,
        phase,
        source_interval: ex.last_interval(),
        rain_state: ex.state().clone(),
        stores_reaches: [reaches],
        account: *ex.state().account(),
        receipt: ex.last_receipt(),
        cursor: ex.cursor(),
    }
}

fn edit(tick: u64, change: DayChange) -> Command {
    Command::EditForestDay(DayEdit { tick, change })
}

#[test]
fn failed_wet_jump_tick_rolls_back_all_five_and_agrees_with_retry_direct_and_replay() {
    let canopy = Canopy::open();
    let tree = small_rain_tree(&canopy);

    let (mut sim_retry, mover_retry) = build_forest_sim(Arc::clone(&tree), FOREST_CLASS);
    let (mut sim_direct, mover_direct) = build_forest_sim(Arc::clone(&tree), FOREST_CLASS);

    // Tick 1: select Rain and keep the mover safe so tick 1 commits wet state.
    let tick1_retry = [
        edit(1, DayChange::Weather(WeatherSelection::Rain)),
        Command::SetPosition(mover_retry, Position([f64::MAX, 0.0, 0.0])),
    ];
    let tick1_direct = [
        edit(1, DayChange::Weather(WeatherSelection::Rain)),
        Command::SetPosition(mover_direct, Position([f64::MAX, 0.0, 0.0])),
    ];
    sim_retry.step(&tick1_retry).expect("tick 1 commits");
    sim_direct.step(&tick1_direct).expect("tick 1 commits");

    let prior = witness(&mut sim_retry);
    assert_eq!(prior.tick, 1);
    assert!(prior.receipt.incident_kg > 0.0);
    assert_eq!(prior.cursor.applied_tick, 1);
    assert_eq!(prior, witness(&mut sim_direct));

    let checkpoint = sim_retry.capture();

    // Tick 2 (failing attempt): carry an hour jump while raining, WITHOUT overriding
    // the mover. Rules::weather stages the rain receipt into WorldTxn, then
    // Rules::simulate overflows to NonFinite and rolls back the whole transaction.
    let fail_err = sim_retry
        .step(&[edit(2, DayChange::Jump(0.75))])
        .expect_err("overflow in simulate must fail tick 2 after weather stages rain");
    assert_eq!(fail_err, SimError::NonFinite);

    // All five committed witnesses stay at the prior commit (tick 1).
    let after_fail = witness(&mut sim_retry);
    assert_eq!(after_fail, prior);

    // Retry tick 2 cleanly on sim_retry, succeed on first attempt on sim_direct,
    // and replay from checkpoint on a restored simulation.
    let tick2_retry = [
        edit(2, DayChange::Jump(0.75)),
        Command::SetPosition(mover_retry, Position([0.0, 0.0, 0.0])),
    ];
    let tick2_direct = [
        edit(2, DayChange::Jump(0.75)),
        Command::SetPosition(mover_direct, Position([0.0, 0.0, 0.0])),
    ];
    sim_retry.step(&tick2_retry).expect("tick 2 retry commits");
    sim_direct
        .step(&tick2_direct)
        .expect("tick 2 direct commits");

    let w_retry = witness(&mut sim_retry);
    let w_direct = witness(&mut sim_direct);

    sim_retry.restore(&checkpoint).expect("restore checkpoint");
    sim_retry.step(&tick2_retry).expect("tick 2 replay commits");
    let w_replay = witness(&mut sim_retry);

    assert_eq!(w_retry.tick, 2);
    assert_eq!(w_retry.cursor.applied_tick, 2);
    assert!(w_retry.receipt.incident_kg > 0.0);
    assert_eq!(w_retry, w_direct);
    assert_eq!(w_retry, w_replay);
}

#[test]
fn redelivering_committed_interval_adds_no_mass_and_refuses_conflict() {
    let canopy = Canopy::open();
    let tree = small_rain_tree(&canopy);
    let (mut sim, mover) = build_forest_sim(tree, FOREST_CLASS);

    sim.step(&[
        edit(1, DayChange::Weather(WeatherSelection::Rain)),
        Command::SetPosition(mover, Position([0.0, 0.0, 0.0])),
    ])
    .expect("wet tick 1");

    let page = sim.published_page().expect("page");
    let mut rain = page.forest_rain().expect("forest rain").clone();
    let before = rain.exchange().clone();
    let last_interval = before.last_interval().expect("committed interval");

    let outcome = rain
        .redeliver(last_interval)
        .expect("identical duplicate must succeed as no-op");
    assert_eq!(outcome, ApplyOutcome::Duplicate(before.last_receipt()));
    assert_eq!(rain.exchange(), &before);

    // Conflicting digest at the same tick is refused and leaves state unchanged.
    let mut conflicting = last_interval;
    conflicting.flux *= 2.0;
    assert!(rain.redeliver(conflicting).is_err());
    assert_eq!(rain.exchange(), &before);
}

#[test]
fn hour_jump_matches_ordinary_tick_in_rain_and_first_zero_input_tick() {
    let canopy = Canopy::open();
    let tree = small_rain_tree(&canopy);

    let (mut sim_ordinary, mover_ord) = build_forest_sim(Arc::clone(&tree), FOREST_CLASS);
    let (mut sim_jump, mover_jmp) = build_forest_sim(Arc::clone(&tree), FOREST_CLASS);

    // Establish identical wet tick 1.
    sim_ordinary
        .step(&[
            edit(1, DayChange::Weather(WeatherSelection::Rain)),
            Command::SetPosition(mover_ord, Position([0.0, 0.0, 0.0])),
        ])
        .expect("wet tick 1");
    sim_jump
        .step(&[
            edit(1, DayChange::Weather(WeatherSelection::Rain)),
            Command::SetPosition(mover_jmp, Position([0.0, 0.0, 0.0])),
        ])
        .expect("wet tick 1");

    // Tick 2 in rain: ordinary tick vs tick carrying an hour jump.
    sim_ordinary.step(&[]).expect("ordinary wet tick 2");
    sim_jump
        .step(&[edit(2, DayChange::Jump(0.85))])
        .expect("jumped wet tick 2");

    let w_ord_rain = witness(&mut sim_ordinary);
    let w_jmp_rain = witness(&mut sim_jump);
    assert_eq!(
        w_ord_rain.receipt.incident_kg,
        w_jmp_rain.receipt.incident_kg
    );
    assert_eq!(
        w_ord_rain.receipt.canopy_sink_kg,
        w_jmp_rain.receipt.canopy_sink_kg
    );
    assert_eq!(
        w_ord_rain.receipt.first_receiver_kg,
        w_jmp_rain.receipt.first_receiver_kg
    );
    assert_eq!(w_ord_rain.account, w_jmp_rain.account);
    assert_eq!(w_ord_rain.rain_state, w_jmp_rain.rain_state);
    assert_eq!(w_ord_rain.stores_reaches, w_jmp_rain.stores_reaches);

    // Tick 3: first zero-input tick over wet ground (switch to Overcast),
    // ordinary vs carrying an hour jump.
    sim_ordinary
        .step(&[edit(3, DayChange::Weather(WeatherSelection::Overcast))])
        .expect("ordinary dry tick 3");
    sim_jump
        .step(&[
            edit(3, DayChange::Weather(WeatherSelection::Overcast)),
            edit(3, DayChange::Jump(0.25)),
        ])
        .expect("jumped dry tick 3");

    let w_ord_dry = witness(&mut sim_ordinary);
    let w_jmp_dry = witness(&mut sim_jump);
    assert_eq!(w_ord_dry.receipt.incident_kg, 0.0);
    assert_eq!(w_ord_dry.receipt.canopy_sink_kg, 0.0);
    assert_eq!(w_ord_dry.receipt.first_receiver_kg, 0.0);
    assert_eq!(w_ord_dry.cursor.applied_tick, 3);
    assert_eq!(w_jmp_dry.cursor.applied_tick, 3);
    assert_eq!(w_ord_dry.receipt.incident_kg, w_jmp_dry.receipt.incident_kg);
    assert_eq!(w_ord_dry.account, w_jmp_dry.account);
    assert_eq!(w_ord_dry.rain_state, w_jmp_dry.rain_state);
    assert_eq!(w_ord_dry.stores_reaches, w_jmp_dry.stores_reaches);
}

#[test]
fn equal_area_open_and_half_transmitting_canopy_partition_and_five_selections() {
    // WP2.3: equal projected areas (4x4 cells at 0.5 m spacing = 4.0 m²).
    let open_canopy = Canopy::open();
    let half_shelter = Shelter {
        name: "half-transmitting-canopy".to_owned(),
        triangles: vec![
            [[0.0, 10.0, 0.0], [2.0, 10.0, 0.0], [2.0, 10.0, 2.0]],
            [[0.0, 10.0, 0.0], [2.0, 10.0, 2.0], [0.0, 10.0, 2.0]],
        ],
        share: 0.5,
    };
    let half_canopy = Canopy::prepare(
        [0.0, 0.0],
        [4, 4],
        &[half_shelter],
        &RainProfile {
            canopy_cell: 0.5,
            edge_width: 0.0,
            ..RainProfile::default()
        },
    )
    .expect("half canopy");

    let (mut sim_open, mover_open) = build_forest_sim(flat_rain_tree(&open_canopy), FOREST_CLASS);
    let (mut sim_half, mover_half) = build_forest_sim(flat_rain_tree(&half_canopy), FOREST_CLASS);

    sim_open
        .step(&[
            edit(1, DayChange::Weather(WeatherSelection::Rain)),
            Command::SetPosition(mover_open, Position([0.0, 0.0, 0.0])),
        ])
        .expect("open wet tick");
    sim_half
        .step(&[
            edit(1, DayChange::Weather(WeatherSelection::Rain)),
            Command::SetPosition(mover_half, Position([0.0, 0.0, 0.0])),
        ])
        .expect("half canopy wet tick");

    let w_open = witness(&mut sim_open);
    let w_half = witness(&mut sim_half);
    let projected_area_m2 = 4.0 * 4.0 * 0.5 * 0.5;
    let expected_incident_kg = FOREST_RAIN_FLUX * DT * projected_area_m2;

    assert!((w_open.receipt.incident_kg - expected_incident_kg).abs() < 1e-12);
    assert_eq!(w_open.receipt.canopy_sink_kg, 0.0);
    assert!((w_open.receipt.first_receiver_kg - expected_incident_kg).abs() < 1e-12);

    assert!((w_half.receipt.incident_kg - expected_incident_kg).abs() < 1e-12);
    assert!((w_half.receipt.canopy_sink_kg - 0.5 * expected_incident_kg).abs() < 1e-12);
    assert!((w_half.receipt.first_receiver_kg - 0.5 * expected_incident_kg).abs() < 1e-12);

    // Verify all five public selections report on their accepting tick.
    for (offset, selection) in [
        WeatherSelection::Clear,
        WeatherSelection::LowMist,
        WeatherSelection::Fog,
        WeatherSelection::Overcast,
        WeatherSelection::Rain,
    ]
    .into_iter()
    .enumerate()
    {
        let tick = 2 + offset as u64;
        sim_open
            .step(&[edit(tick, DayChange::Weather(selection))])
            .expect("selection edit");
        let page = sim_open.published_page().expect("page");
        assert_eq!(page.forest_phase().expect("phase").weather(), selection);
    }
}
