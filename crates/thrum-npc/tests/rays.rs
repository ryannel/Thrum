//! WP5.2: line-of-sight ray allowance, round-robin fairness in entity order, preservation of
//! percepts when unserved, worker independence, and rewind determinism.

use thrum_core::profile::{Number as N, StateDecode, StateReader};
use thrum_npc::{
    Cadence, Entity, Memory, MemoryConfig, Observer3d, SensePass, SenseState, SenseTarget3d,
    SenseWorld3d, Senses, Sight,
};
use thrum_sim3d::{Collider, ColliderIndex, FixedLevel, Shape as Shape3d, Vector3 as V};

use crate::support::{encode_bytes, executor, n, v};

const WALL_LAYER: u64 = 1 << 0;
const TARGET_LAYER: u64 = 1 << 1;

fn run_budget_scenario(many: bool) -> (Vec<Vec<u64>>, Vec<Vec<usize>>, Vec<u8>) {
    let fixed = FixedLevel::assemble(&[]);
    let sight = Sight::new(n(20), N::ZERO, TARGET_LAYER, WALL_LAYER).expect("sight");
    let senses = Senses::new(MemoryConfig::new(8, 100)).with_sight(sight);

    // 7 observers (entities 0..7) all facing +z, 1 target at (0, 1, 5) visible to all 7.
    // Plus 1 target behind them at (0, 1, -5) (outside cone -> 0 rays) and 1 beyond range at (0, 1, 30) (0 rays).
    let targets = vec![
        SenseTarget3d {
            entity: Entity(100),
            position: v(0, 1, 5),
            layer: TARGET_LAYER,
            visibility: N::ONE,
        },
        SenseTarget3d {
            entity: Entity(101),
            position: v(0, 1, -5),
            layer: TARGET_LAYER,
            visibility: N::ONE,
        },
        SenseTarget3d {
            entity: Entity(102),
            position: v(0, 1, 30),
            layer: TARGET_LAYER,
            visibility: N::ONE,
        },
    ];
    let colliders: Vec<Collider> = targets
        .iter()
        .enumerate()
        .map(|(i, t)| Collider {
            slot: u32::try_from(i).expect("slot"),
            shape: Shape3d::Sphere {
                center: t.position,
                radius: N::ONE / n(2),
            },
        })
        .collect();
    let mut target_index = ColliderIndex::default();
    target_index.build(&colliders).expect("index");

    let observers: Vec<Observer3d<'_>> = (0..7_u32)
        .map(|i| Observer3d {
            entity: Entity(i),
            position: V::new(n(i32::try_from(i).expect("i") - 3), N::ONE, N::ZERO),
            facing: v(0, 0, 1),
            look: None,
            number: i,
            senses: &senses,
            neighbours: &[],
        })
        .collect();

    let mut memories = vec![Memory::new(); 7];
    let mut pass = SensePass::new();
    let mut state = SenseState::new();
    let exec = executor(many);

    // Allowance R = 3 for S = 7 checks: ceil(7 / 3) = 3 ticks must serve all 7!
    let mut served_per_tick = Vec::new();
    let mut counts_per_tick = Vec::new();
    let mut mid_snapshot = Vec::new();

    for tick in 1..=6_u64 {
        let world = SenseWorld3d {
            tick,
            think_cadence: Cadence::every(1).expect("cadence"),
            ray_allowance: 3,
            fixed: &fixed,
            target_index: &target_index,
            targets: &targets,
            observer_index: None,
            noises: &[],
            resolve_neighbour: None,
            custom_test: None,
        };
        let counts = pass
            .step_3d(&world, &mut state, &observers, &mut memories, &mut [], exec)
            .expect("step");
        assert_eq!(counts.sight_candidates, 7);
        assert_eq!(counts.rays_cast, 3);
        assert_eq!(counts.rays_deferred, 4);

        let served: Vec<usize> = memories
            .iter()
            .enumerate()
            .filter_map(|(i, m)| m.of(Entity(100)).filter(|p| p.tick == tick).map(|_| i))
            .collect();
        served_per_tick.push(served);
        counts_per_tick.push(vec![counts.rays_cast, counts.rays_deferred]);

        if tick == 2 {
            mid_snapshot = encode_bytes(&state);
        }
    }

    (counts_per_tick, served_per_tick, mid_snapshot)
}

#[test]
fn ray_allowance_round_robin_worker_parity_and_rewind() {
    let (counts_one, served_one, snap) = run_budget_scenario(false);
    let (counts_many, served_many, snap_many) = run_budget_scenario(true);

    assert_eq!(counts_one, counts_many);
    assert_eq!(served_one, served_many);
    assert_eq!(snap, snap_many);

    // Exact round-robin order for S=7, R=3:
    // tick 1: [0, 1, 2], tick 2: [3, 4, 5], tick 3: [6, 0, 1] -> all 7 served within ceil(7/3) = 3 ticks!
    assert_eq!(served_one[0], vec![0, 1, 2]);
    assert_eq!(served_one[1], vec![3, 4, 5]);
    assert_eq!(served_one[2], vec![0, 1, 6]);
    assert_eq!(served_one[3], vec![2, 3, 4]);
    assert_eq!(served_one[4], vec![0, 5, 6]);
    assert_eq!(served_one[5], vec![1, 2, 3]);

    // Rewind to tick 2 snapshot and replay ticks 3..=6: must serve the exact same entities!
    let mut reader = StateReader::new(&snap, snap.len()).expect("reader");
    let mut rewound_state = SenseState::decode(&mut reader).expect("decode SenseState");
    let fixed = FixedLevel::assemble(&[]);
    let sight = Sight::new(n(20), N::ZERO, TARGET_LAYER, WALL_LAYER).expect("sight");
    let senses = Senses::new(MemoryConfig::new(8, 100)).with_sight(sight);
    let targets = vec![SenseTarget3d {
        entity: Entity(100),
        position: v(0, 1, 5),
        layer: TARGET_LAYER,
        visibility: N::ONE,
    }];
    let mut target_index = ColliderIndex::default();
    target_index
        .build(&[Collider {
            slot: 0,
            shape: Shape3d::Sphere {
                center: targets[0].position,
                radius: N::ONE / n(2),
            },
        }])
        .expect("index");
    let observers: Vec<Observer3d<'_>> = (0..7_u32)
        .map(|i| Observer3d {
            entity: Entity(i),
            position: V::new(n(i32::try_from(i).expect("i") - 3), N::ONE, N::ZERO),
            facing: v(0, 0, 1),
            look: None,
            number: i,
            senses: &senses,
            neighbours: &[],
        })
        .collect();
    let mut memories = vec![Memory::new(); 7];
    let mut pass = SensePass::new();
    for (idx, tick) in (3..=6_u64).enumerate() {
        let world = SenseWorld3d {
            tick,
            think_cadence: Cadence::every(1).expect("cadence"),
            ray_allowance: 3,
            fixed: &fixed,
            target_index: &target_index,
            targets: &targets,
            observer_index: None,
            noises: &[],
            resolve_neighbour: None,
            custom_test: None,
        };
        pass.step_3d(
            &world,
            &mut rewound_state,
            &observers,
            &mut memories,
            &mut [],
            executor(false),
        )
        .expect("replay");
        let served: Vec<usize> = memories
            .iter()
            .enumerate()
            .filter_map(|(i, m)| m.of(Entity(100)).filter(|p| p.tick == tick).map(|_| i))
            .collect();
        assert_eq!(served, served_one[idx + 2], "rewind tick {tick}");
    }
}

#[test]
fn unserved_character_keeps_existing_percepts() {
    let fixed = FixedLevel::assemble(&[]);
    let sight = Sight::new(n(20), N::ZERO, TARGET_LAYER, WALL_LAYER).expect("sight");
    let senses = Senses::new(MemoryConfig::new(8, 100)).with_sight(sight);
    let targets = vec![SenseTarget3d {
        entity: Entity(100),
        position: v(0, 1, 5),
        layer: TARGET_LAYER,
        visibility: N::ONE,
    }];
    let mut target_index = ColliderIndex::default();
    target_index
        .build(&[Collider {
            slot: 0,
            shape: Shape3d::Sphere {
                center: targets[0].position,
                radius: N::ONE / n(2),
            },
        }])
        .expect("index");
    let observers = [
        Observer3d {
            entity: Entity(0),
            position: v(-1, 1, 0),
            facing: v(0, 0, 1),
            look: None,
            number: 0,
            senses: &senses,
            neighbours: &[],
        },
        Observer3d {
            entity: Entity(1),
            position: v(1, 1, 0),
            facing: v(0, 0, 1),
            look: None,
            number: 1,
            senses: &senses,
            neighbours: &[],
        },
    ];
    let mut memories = [Memory::new(), Memory::new()];
    let mut pass = SensePass::new();
    let mut state = SenseState::new();

    // Tick 1: allowance 2 -> both see Entity(100).
    let w1 = SenseWorld3d {
        tick: 1,
        think_cadence: Cadence::every(1).expect("cadence"),
        ray_allowance: 2,
        fixed: &fixed,
        target_index: &target_index,
        targets: &targets,
        observer_index: None,
        noises: &[],
        resolve_neighbour: None,
        custom_test: None,
    };
    pass.step_3d(
        &w1,
        &mut state,
        &observers,
        &mut memories,
        &mut [],
        executor(false),
    )
    .expect("tick 1");
    let before = memories[1]
        .of(Entity(100))
        .copied()
        .expect("seen at tick 1");
    assert!(before.sensed);

    // Tick 2: allowance 1 -> observer 0 is served, observer 1 is NOT served; observer 1 keeps its percept unchanged!
    let w2 = SenseWorld3d {
        tick: 2,
        ray_allowance: 1,
        ..w1
    };
    pass.step_3d(
        &w2,
        &mut state,
        &observers,
        &mut memories,
        &mut [],
        executor(false),
    )
    .expect("tick 2");
    assert_eq!(memories[0].of(Entity(100)).expect("obs 0").tick, 2);
    assert_eq!(memories[1].of(Entity(100)).copied(), Some(before));
}
