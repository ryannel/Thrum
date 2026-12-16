//! WP5.8: game-defined custom sense in the sense pass — range & layer filtering, interval/cadence,
//! percept renewal, not-sensed marking on None, zero rays cast, and worker parity.

use thrum_core::profile::Number as N;
use thrum_npc::{
    Cadence, CustomSense, Entity, Memory, MemoryConfig, Observer3d, SenseKind, SensePass,
    SenseState, SenseTarget3d, SenseWorld3d, Senses, Sight,
};
use thrum_sim3d::{
    Collider, ColliderIndex, FixedLevel, PieceBuilder, Shape as Shape3d, Vector3 as V,
};

use crate::support::{encode_bytes, executor, n, v};

const WALL_LAYER: u64 = 1 << 0;
const SCENT_LAYER: u64 = 1 << 1;
const OTHER_LAYER: u64 = 1 << 2;
const SCENT_KIND: u16 = 42;

fn level_with_wall() -> FixedLevel {
    let piece = PieceBuilder::default()
        .solid_box(
            0,
            v(0, 1, 5),
            [
                V::new(n(4), N::ZERO, N::ZERO),
                V::new(N::ZERO, n(2), N::ZERO),
                V::new(N::ZERO, N::ZERO, N::ONE / n(2)),
            ],
        )
        .expect("wall");
    FixedLevel::assemble(&[piece])
}

#[test]
fn custom_sense_calls_in_range_on_layer_renews_marks_missed_casts_no_ray() {
    let fixed = level_with_wall();

    // 3 targets on SCENT_LAYER:
    // - Entity(10) at z=3 (within range 8) -> test returns Some(0.75)
    // - Entity(11) at z=7 (within range 8, behind wall — custom sense casts no ray!) -> test returns Some(0.5) on tick 3, None on tick 6
    // - Entity(12) at z=12 (beyond range 8) -> NOT called
    // Plus 1 target on OTHER_LAYER at z=2 (within range 8, wrong layer) -> NOT called
    let targets = vec![
        SenseTarget3d {
            entity: Entity(10),
            position: v(0, 1, 3),
            layer: SCENT_LAYER,
            visibility: N::ONE,
        },
        SenseTarget3d {
            entity: Entity(11),
            position: v(0, 1, 7),
            layer: SCENT_LAYER,
            visibility: N::ONE,
        },
        SenseTarget3d {
            entity: Entity(12),
            position: v(0, 1, 12),
            layer: SCENT_LAYER,
            visibility: N::ONE,
        },
        SenseTarget3d {
            entity: Entity(13),
            position: v(0, 1, 2),
            layer: OTHER_LAYER,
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

    let sight = Sight::new(n(10), N::ZERO, SCENT_LAYER, WALL_LAYER).expect("sight");
    let custom = CustomSense::new(SCENT_KIND, n(8), SCENT_LAYER).expect("custom");

    // Senses with no interval of its own -> runs on think cadence (3).
    let senses_with_custom = Senses::new(MemoryConfig::new(8, 50))
        .with_sight(sight)
        .with_custom(custom);
    let senses_without_custom = Senses::new(MemoryConfig::new(8, 50)).with_sight(sight);

    let observer_with = [Observer3d {
        entity: Entity(0),
        position: v(0, 1, 0),
        facing: v(0, 0, 1),
        look: None,
        number: 0,
        senses: &senses_with_custom,
        neighbours: &[],
    }];
    let observer_without = [Observer3d {
        senses: &senses_without_custom,
        ..observer_with[0]
    }];

    // Tick 1: off cadence (3) -> test function must NOT be called.
    let test_tick_1 = |_kind: u16, _obs: Entity, _tgt: Entity| -> Option<N> {
        panic!("custom sense must not run off cadence");
    };

    let mut pass = SensePass::new();
    let mut state = SenseState::new();
    let mut mem = [Memory::new()];
    let w1 = SenseWorld3d {
        tick: 1,
        think_cadence: Cadence::every(3).expect("cadence"),
        ray_allowance: 16,
        fixed: &fixed,
        target_index: &target_index,
        targets: &targets,
        observer_index: None,
        noises: &[],
        resolve_neighbour: None,
        custom_test: Some(&test_tick_1),
    };
    pass.step_3d(
        &w1,
        &mut state,
        &observer_with,
        &mut mem,
        &mut [],
        executor(false),
    )
    .expect("tick 1");
    assert_eq!(mem[0].percepts(), []);

    // Tick 3 (on cadence): test called once for Entity(10) and once for Entity(11), NOT for Entity(12) or Entity(13).
    // Compare ray count with custom sense left out: must be identical!
    let mut mem_no_custom = [Memory::new()];
    let mut state_no_custom = SenseState::new();
    let w3_no_custom = SenseWorld3d {
        tick: 3,
        custom_test: None,
        ..w1
    };
    let counts_without = pass
        .step_3d(
            &w3_no_custom,
            &mut state_no_custom,
            &observer_without,
            &mut mem_no_custom,
            &mut [],
            executor(false),
        )
        .expect("tick 3 without custom");

    let test_tick_3 = |kind: u16, obs: Entity, tgt: Entity| -> Option<N> {
        assert_eq!(kind, SCENT_KIND);
        assert_eq!(obs, Entity(0));
        match tgt {
            Entity(10) => Some(n(3) / n(4)),
            Entity(11) => Some(N::ONE / n(2)),
            _ => panic!("unexpected target {tgt:?}"),
        }
    };
    let w3 = SenseWorld3d {
        tick: 3,
        custom_test: Some(&test_tick_3),
        ..w1
    };
    let counts_with = pass
        .step_3d(
            &w3,
            &mut state,
            &observer_with,
            &mut mem,
            &mut [],
            executor(false),
        )
        .expect("tick 3 with custom");

    assert_eq!(counts_with.rays_cast, counts_without.rays_cast);
    assert_eq!(counts_with.custom_formed, 2);

    // Entity(11) is behind the wall, so sight did not see it — custom sense formed its percept!
    let p11 = mem[0]
        .of(Entity(11))
        .copied()
        .expect("custom percept for 11");
    assert_eq!(p11.sense, SenseKind::Custom(SCENT_KIND));
    assert_eq!(p11.strength, N::ONE / n(2));
    assert_eq!(p11.place, v(0, 1, 7));
    assert_eq!(p11.tick, 3);
    assert!(p11.sensed);

    // Tick 6: Entity(11) now returns None -> percept stays in memory, reads sensed == false!
    // Entity(10) returns Some(0.8) -> renewed with no second percept.
    let test_tick_6 = |_kind: u16, _obs: Entity, tgt: Entity| -> Option<N> {
        match tgt {
            Entity(10) => Some(n(4) / n(5)),
            _ => None,
        }
    };
    let w6 = SenseWorld3d {
        tick: 6,
        custom_test: Some(&test_tick_6),
        ..w1
    };
    pass.step_3d(
        &w6,
        &mut state,
        &observer_with,
        &mut mem,
        &mut [],
        executor(false),
    )
    .expect("tick 6");
    assert_eq!(mem[0].percepts().len(), 2);
    let p11_after = mem[0].of(Entity(11)).copied().expect("still held");
    assert_eq!(p11_after.id, p11.id);
    assert!(!p11_after.sensed, "missed custom sense marks not sensed");
}

#[test]
fn custom_sense_worker_parity() {
    let fixed = FixedLevel::assemble(&[]);
    let custom = CustomSense::new(SCENT_KIND, n(15), SCENT_LAYER).expect("custom");
    let senses = Senses::new(MemoryConfig::new(8, 50)).with_custom(custom);

    let targets: Vec<SenseTarget3d> = (10..16_u32)
        .map(|i| SenseTarget3d {
            entity: Entity(i),
            position: V::new(n(i32::try_from(i).expect("i") - 12), N::ONE, n(4)),
            layer: SCENT_LAYER,
            visibility: N::ONE,
        })
        .collect();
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

    let observers: Vec<Observer3d<'_>> = (0..8_u32)
        .map(|i| Observer3d {
            entity: Entity(i),
            position: V::new(n(i32::try_from(i).expect("i") - 4), N::ONE, N::ZERO),
            facing: v(0, 0, 1),
            look: None,
            number: i,
            senses: &senses,
            neighbours: &[],
        })
        .collect();

    let test_fn = |_kind: u16, obs: Entity, tgt: Entity| -> Option<N> {
        if (obs.0 + tgt.0).is_multiple_of(2) {
            Some(N::ONE / n(2))
        } else {
            None
        }
    };

    let run = |many: bool| -> Vec<Vec<u8>> {
        let mut memories = vec![Memory::new(); observers.len()];
        let mut pass = SensePass::new();
        let mut state = SenseState::new();
        let world = SenseWorld3d {
            tick: 1,
            think_cadence: Cadence::every(1).expect("cadence"),
            ray_allowance: 0,
            fixed: &fixed,
            target_index: &target_index,
            targets: &targets,
            observer_index: None,
            noises: &[],
            resolve_neighbour: None,
            custom_test: Some(&test_fn),
        };
        let counts = pass
            .step_3d(
                &world,
                &mut state,
                &observers,
                &mut memories,
                &mut [],
                executor(many),
            )
            .expect("step");
        assert_eq!(counts.rays_cast, 0);
        memories.iter().map(encode_bytes).collect()
    };

    assert_eq!(run(false), run(true));
}
