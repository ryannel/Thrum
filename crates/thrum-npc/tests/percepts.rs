//! WP5.3: percept memory semantics — renewal, out-of-view state, unbroken sensing tick,
//! rule-written percepts, forgetting by subject/kind/lifetime, capacity eviction, despawn,
//! characters with no choice, and world-state encoding/decoding.

use thrum_core::profile::{Number as N, StateDecode, StateReader};
use thrum_npc::{
    Cadence, Entity, Memory, MemoryConfig, Observer3d, PerceptNote, SenseKind, SensePass,
    SenseState, SenseTarget3d, SenseWorld3d, Senses, Sight, ThinkCounter, Wake,
};
use thrum_sim3d::{
    Collider, ColliderIndex, FixedLevel, PieceBuilder, Shape as Shape3d, Vector3 as V,
};

use crate::support::{encode_bytes, executor, n, v};

const WALL_LAYER: u64 = 1 << 0;
const TARGET_LAYER: u64 = 1 << 1;
const SCENT_KIND: u16 = 4;
const GRUDGE_KIND: u16 = 5;

fn index_one(target: SenseTarget3d) -> ColliderIndex {
    let mut idx = ColliderIndex::default();
    idx.build(&[Collider {
        slot: 0,
        shape: Shape3d::Sphere {
            center: target.position,
            radius: N::ONE / n(2),
        },
    }])
    .expect("index");
    idx
}

#[test]
fn renewal_out_of_view_unserved_and_unbroken_since() {
    let piece = PieceBuilder::default()
        .solid_box(
            0,
            v(0, 1, 5),
            [
                V::new(n(3), N::ZERO, N::ZERO),
                V::new(N::ZERO, n(2), N::ZERO),
                V::new(N::ZERO, N::ZERO, N::ONE / n(2)),
            ],
        )
        .expect("wall");
    let fixed = FixedLevel::assemble(&[piece]);
    let sight = Sight::new(n(20), N::ZERO, TARGET_LAYER, WALL_LAYER).expect("sight");
    let senses = Senses::new(MemoryConfig::new(8, 50)).with_sight(sight);

    let observer = [Observer3d {
        entity: Entity(0),
        position: v(0, 1, 0),
        facing: v(0, 0, 1),
        look: None,
        number: 0,
        senses: &senses,
        neighbours: &[],
    }];
    let mut memories = [Memory::new()];
    let mut pass = SensePass::new();
    let mut state = SenseState::new();
    let exec = executor(false);

    // Tick 10: target in view at (0, 1, 3).
    let t1 = [SenseTarget3d {
        entity: Entity(5),
        position: v(0, 1, 3),
        layer: TARGET_LAYER,
        visibility: N::ONE,
    }];
    let idx1 = index_one(t1[0]);
    let w10 = SenseWorld3d {
        tick: 10,
        think_cadence: Cadence::every(1).expect("cadence"),
        ray_allowance: 4,
        fixed: &fixed,
        target_index: &idx1,
        targets: &t1,
        observer_index: None,
        noises: &[],
        resolve_neighbour: None,
        custom_test: None,
    };
    pass.step_3d(&w10, &mut state, &observer, &mut memories, &mut [], exec)
        .expect("tick 10");
    let p = memories[0].of(Entity(5)).copied().expect("seen at 10");
    let orig_id = p.id;
    assert_eq!(memories[0].percepts().len(), 1);
    assert_eq!(p.place, v(0, 1, 3));
    assert_eq!(p.tick, 10);
    assert!(p.sensed);
    assert_eq!(p.unbroken_since, 10);

    // Tick 11: target moves to (0, 1, 4), still in view -> renewed, no duplicate, unbroken_since stays 10.
    let t2 = [SenseTarget3d {
        position: v(0, 1, 4),
        ..t1[0]
    }];
    let idx2 = index_one(t2[0]);
    let w11 = SenseWorld3d {
        tick: 11,
        target_index: &idx2,
        targets: &t2,
        ..w10
    };
    pass.step_3d(&w11, &mut state, &observer, &mut memories, &mut [], exec)
        .expect("tick 11");
    assert_eq!(memories[0].percepts().len(), 1);
    let p = memories[0].of(Entity(5)).copied().expect("renewed at 11");
    assert_eq!(p.id, orig_id);
    assert_eq!(p.place, v(0, 1, 4));
    assert_eq!(p.tick, 11);
    assert!(p.sensed);
    assert_eq!(p.unbroken_since, 10);

    // Tick 12: allowance = 0 (test not served) -> sensed stays true, place & tick stay 11!
    let w12 = SenseWorld3d {
        tick: 12,
        ray_allowance: 0,
        ..w11
    };
    pass.step_3d(&w12, &mut state, &observer, &mut memories, &mut [], exec)
        .expect("tick 12");
    let p = memories[0].of(Entity(5)).copied().expect("unserved at 12");
    assert!(p.sensed);
    assert_eq!(p.tick, 11);
    assert_eq!(p.unbroken_since, 10);

    // Tick 13: target moves behind wall to (0, 1, 8), test made and blocked -> sensed becomes false,
    // place stays last-sensed (0, 1, 4).
    let t3 = [SenseTarget3d {
        position: v(0, 1, 8),
        ..t1[0]
    }];
    let idx3 = index_one(t3[0]);
    let w13 = SenseWorld3d {
        tick: 13,
        ray_allowance: 4,
        target_index: &idx3,
        targets: &t3,
        ..w10
    };
    pass.step_3d(&w13, &mut state, &observer, &mut memories, &mut [], exec)
        .expect("tick 13");
    let p = memories[0]
        .of(Entity(5))
        .copied()
        .expect("behind wall at 13");
    assert!(!p.sensed);
    assert_eq!(p.place, v(0, 1, 4));
    assert_eq!(p.tick, 11);

    // Tick 14: target steps back into view at (0, 1, 2) -> sensed true, unbroken_since resets to 14!
    let t4 = [SenseTarget3d {
        position: v(0, 1, 2),
        ..t1[0]
    }];
    let idx4 = index_one(t4[0]);
    let w14 = SenseWorld3d {
        tick: 14,
        target_index: &idx4,
        targets: &t4,
        ..w10
    };
    pass.step_3d(&w14, &mut state, &observer, &mut memories, &mut [], exec)
        .expect("tick 14");
    let p = memories[0]
        .of(Entity(5))
        .copied()
        .expect("seen again at 14");
    assert_eq!(p.id, orig_id);
    assert!(p.sensed);
    assert_eq!(p.place, v(0, 1, 2));
    assert_eq!(p.tick, 14);
    assert_eq!(p.unbroken_since, 14);
}

#[test]
fn rule_written_forgetting_lifetimes_capacity_despawn_and_encoding() {
    let config = MemoryConfig::new(2, 10).with_kind_lifetime(SenseKind::Custom(GRUDGE_KIND), 25);
    let mut mem = Memory::new();
    let empty_bytes = encode_bytes(&mem);

    let mut counter = ThinkCounter::default();
    let mut choice = counter.join(0);

    // Rule writes a custom percept with think_now mark.
    let id_a = mem
        .note(
            PerceptNote {
                subject: Some(Entity(1)),
                place: v(1, 0, 2),
                tick: 10,
                sense: SenseKind::Custom(SCENT_KIND),
                strength: N::ONE / n(2),
                think_now: Some(3),
            },
            &config,
            Some(&mut choice),
        )
        .expect("id_a");
    assert_eq!(choice.wake, Some(Wake::Event(3)));
    let with_percept_bytes = encode_bytes(&mem);
    assert_ne!(empty_bytes, with_percept_bytes);

    // Decoded state from before sensing has no percepts.
    let mut reader = StateReader::new(&empty_bytes, empty_bytes.len()).expect("reader");
    let decoded_empty = Memory::decode(&mut reader).expect("decode empty");
    assert_eq!(decoded_empty.percepts(), []);

    // Decoded state with percept round-trips identically.
    let mut reader =
        StateReader::new(&with_percept_bytes, with_percept_bytes.len()).expect("reader");
    let decoded_full = Memory::decode(&mut reader).expect("decode full");
    assert_eq!(decoded_full, mem);

    // Older tick written for same subject changes nothing.
    let id_old = mem
        .note(
            PerceptNote {
                subject: Some(Entity(1)),
                place: v(99, 0, 99),
                tick: 5,
                sense: SenseKind::Custom(SCENT_KIND),
                strength: N::ONE,
                think_now: None,
            },
            &config,
            None,
        )
        .expect("id_old");
    assert_eq!(id_old, id_a);
    assert_eq!(mem.of(Entity(1)).expect("unchanged").place, v(1, 0, 2));
    assert_eq!(mem.of(Entity(1)).expect("unchanged").tick, 10);

    // Add a second percept with custom lifetime 25 (grudge) at tick 12.
    mem.note(
        PerceptNote {
            subject: Some(Entity(2)),
            place: v(3, 0, 4),
            tick: 12,
            sense: SenseKind::Custom(GRUDGE_KIND),
            strength: N::ONE,
            think_now: None,
        },
        &config,
        None,
    );
    assert_eq!(mem.percepts().len(), 2);

    // Capacity is 2: adding Entity(3) at tick 15 evicts Entity(1) (sensed longest ago at tick 10).
    mem.note(
        PerceptNote {
            subject: Some(Entity(3)),
            place: v(5, 0, 6),
            tick: 15,
            sense: SenseKind::Sight,
            strength: N::ONE,
            think_now: None,
        },
        &config,
        None,
    );
    assert_eq!(mem.percepts().len(), 2);
    assert!(mem.of(Entity(1)).is_none(), "oldest evicted");
    assert!(mem.of(Entity(2)).is_some());
    assert!(mem.of(Entity(3)).is_some());

    // Despawn Entity(3): keeps place & tick, subject becomes None, ages out at tick 15 + 10 = 25.
    assert_eq!(mem.on_despawn(Entity(3)), 1);
    assert!(mem.of(Entity(3)).is_none());
    let orphan = mem
        .percepts()
        .iter()
        .find(|p| p.subject.is_none())
        .copied()
        .expect("despawned percept kept");
    assert_eq!(orphan.place, v(5, 0, 6));
    assert_eq!(orphan.tick, 15);
    assert!(!orphan.sensed);

    // At tick 24 (age 9 < 10): still present!
    assert_eq!(mem.age_out(24, &config), 0);
    assert_eq!(mem.percepts().len(), 2);

    // At tick 25 (age 10 == 10 for orphan, age 13 < 25 for grudge): orphan forgotten, grudge kept!
    assert_eq!(mem.age_out(25, &config), 1);
    assert_eq!(mem.percepts().len(), 1);
    assert!(mem.of(Entity(2)).is_some());

    // At tick 36 (age 24 < 25): grudge still kept. At tick 37 (age 25 == 25): grudge forgotten!
    assert_eq!(mem.age_out(36, &config), 0);
    assert_eq!(mem.percepts().len(), 1);
    assert_eq!(mem.age_out(37, &config), 1);
    assert_eq!(mem.percepts(), []);

    // Forget by subject and by kind remove only matching percepts.
    let big = MemoryConfig::new(8, 100);
    mem.note(
        PerceptNote {
            subject: Some(Entity(10)),
            place: v(1, 0, 0),
            tick: 1,
            sense: SenseKind::Custom(SCENT_KIND),
            strength: N::ONE,
            think_now: None,
        },
        &big,
        None,
    );
    mem.note(
        PerceptNote {
            subject: Some(Entity(11)),
            place: v(2, 0, 0),
            tick: 1,
            sense: SenseKind::Custom(GRUDGE_KIND),
            strength: N::ONE,
            think_now: None,
        },
        &big,
        None,
    );
    mem.note(
        PerceptNote {
            subject: Some(Entity(12)),
            place: v(3, 0, 0),
            tick: 1,
            sense: SenseKind::Custom(SCENT_KIND),
            strength: N::ONE,
            think_now: None,
        },
        &big,
        None,
    );
    assert_eq!(mem.forget_subject(Entity(10)), 1);
    assert!(mem.of(Entity(10)).is_none());
    assert_eq!(mem.percepts().len(), 2);

    assert_eq!(mem.forget_kind(SenseKind::Custom(SCENT_KIND)), 1);
    assert!(mem.of(Entity(12)).is_none());
    assert!(mem.of(Entity(11)).is_some());
}
