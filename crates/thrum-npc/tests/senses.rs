//! WP5.1: sight, hearing, proximity, visibility scaling, look-following cones, sense intervals,
//! and percept strength on 3D and 2D levels.

use thrum_core::profile::{Number as N, Vector};
use thrum_npc::{
    Cadence, Entity, Group, HearingEntry, Memory, MemoryConfig, NeighbourPass, Noise, Observer2d,
    Observer3d, Proximity, SenseKind, SensePass, SenseState, SenseTarget2d, SenseTarget3d,
    SenseWorld2d, SenseWorld3d, Senses, Sight, ThinkCounter, Wake,
};
use thrum_sim2d::{Circle, CircleIndex, FixedCollision as Fixed2d, Shape as Shape2d};
use thrum_sim3d::{
    Collider, ColliderIndex, FixedLevel, PieceBuilder, Shape as Shape3d, Vector3 as V,
};

use crate::support::{executor, n, v};

const WALL_LAYER: u64 = 1 << 0;
const TARGET_LAYER: u64 = 1 << 1;
const OTHER_LAYER: u64 = 1 << 2;

const NOISE_BARK: u16 = 1;
const NOISE_TWIG: u16 = 2;
const WAKE_EVENT: u16 = 7;

fn frac(num: i32, den: i32) -> N {
    n(num) / n(den)
}

fn level_3d_with_wall() -> FixedLevel {
    // Wall centred at (0, 1, 5), spanning x in [-1.5, 1.5], y in [-0.5, 2.5], z in [4.5, 5.5].
    let piece = PieceBuilder::default()
        .solid_box(
            0,
            V::new(N::ZERO, N::ONE, n(5)),
            [
                V::new(frac(3, 2), N::ZERO, N::ZERO),
                V::new(N::ZERO, frac(3, 2), N::ZERO),
                V::new(N::ZERO, N::ZERO, frac(1, 2)),
            ],
        )
        .expect("wall shape");
    FixedLevel::assemble(&[piece])
}

fn level_2d_with_wall() -> (Fixed2d, Vec<Shape2d>) {
    let shapes = vec![Shape2d::Box {
        minimum: Vector {
            x: frac(-3, 2),
            y: frac(9, 2),
        },
        maximum: Vector {
            x: frac(3, 2),
            y: frac(11, 2),
        },
    }];
    let fixed = Fixed2d::new(shapes.iter().copied()).expect("2d wall");
    (fixed, shapes)
}

fn index_3d(targets: &[SenseTarget3d]) -> ColliderIndex {
    let colliders: Vec<Collider> = targets
        .iter()
        .enumerate()
        .map(|(i, t)| Collider {
            slot: u32::try_from(i).expect("slot"),
            shape: Shape3d::Sphere {
                center: t.position,
                radius: frac(1, 2),
            },
        })
        .collect();
    let mut idx = ColliderIndex::default();
    idx.build(&colliders).expect("3d target index");
    idx
}

fn index_2d(targets: &[SenseTarget2d]) -> CircleIndex {
    let circles: Vec<Circle> = targets
        .iter()
        .enumerate()
        .map(|(i, t)| Circle {
            slot: u32::try_from(i).expect("slot"),
            centre: t.position,
            radius: frac(1, 2),
        })
        .collect();
    let mut idx = CircleIndex::new(n(4)).expect("2d cell size");
    idx.build(&circles).expect("2d target index");
    idx
}

fn tol() -> N {
    frac(1, 1000)
}

#[test]
fn sight_3d_range_cone_wall_layer_visibility_and_strength() {
    let fixed = level_3d_with_wall();
    // Sight range = 10, half-angle = 60 deg (cos = 0.5), looking along +z.
    let sight = Sight::new(n(10), frac(1, 2), TARGET_LAYER, WALL_LAYER).expect("sight");
    let senses = Senses::new(MemoryConfig::new(16, 60)).with_sight(sight);

    // 0: just inside range (z = 9.9), clear line -> SEEN
    // 1: just beyond range (z = 10.1), clear line -> NOT SEEN, no ray
    // 2: just inside cone (cos ~ 0.55 at x=6.6, z=4.5 -> dist ~ 8, z/dist ~ 0.56) -> SEEN
    // 3: just outside cone (x=8, z=4 -> dist ~ 8.94, z/dist ~ 0.447 < 0.5) -> NOT SEEN, no ray
    // 4: behind wall at (0, 1, 7) -> NOT SEEN (ray blocked by wall at z=5)
    // 5: on OTHER_LAYER at (0, 1, 3) -> NOT SEEN, no ray
    // 6: visibility 0.5, just inside half range (z = 4.9 -> dist 4.9 <= 5.0) -> SEEN
    //    (placed at x = 4.9, z = 0? No, keep in cone: x = 0, z = 4.0 -> before wall at z=5, dist 4.0 <= 5.0)
    //    Wait: wall is at z in [4.5, 5.5], x in [-4, 4]. Place visibility targets at (0, 1, 4.9) -> hits wall!
    //    So put observer at (10, 1, 0) for clear line or put clear-line targets at x = 5? Better: wall is at z in [4.5, 5.5], x in [-4, 4].
    //    Let's put observer at (0, 1, 0) facing +z, and move wall to x in [-2, 2], z in [4.5, 5.5] or put clear targets off-wall.
    // Actually: let's place clear-line targets at z = 3.0..9.9 with x offset > 4? No, x=5, z=8 has cos = 8/9.43 = 0.85 > 0.5 and misses wall [-4, 4]!
    // Even cleaner: wall at x in [-1, 1], z in [4.5, 5.5] or test each target clearly. Let's place targets carefully:
    let targets = vec![
        // 0: just inside range (x=4.5, z=8.8 -> dist = sqrt(20.25+77.44) = 9.884 <= 10, cos=0.89, misses wall)
        SenseTarget3d {
            entity: Entity(10),
            position: V::new(frac(9, 2), N::ONE, frac(44, 5)),
            layer: TARGET_LAYER,
            visibility: N::ONE,
        },
        // 1: just beyond range (x=4.5, z=9.2 -> dist = sqrt(20.25+84.64) = 10.24 > 10)
        SenseTarget3d {
            entity: Entity(11),
            position: V::new(frac(9, 2), N::ONE, frac(46, 5)),
            layer: TARGET_LAYER,
            visibility: N::ONE,
        },
        // 2: just inside cone (x=5.0, z=3.2 -> dist=5.936, cos=0.539 >= 0.5, misses wall)
        SenseTarget3d {
            entity: Entity(12),
            position: V::new(n(5), N::ONE, frac(16, 5)),
            layer: TARGET_LAYER,
            visibility: N::ONE,
        },
        // 3: just outside cone (x=5.0, z=2.5 -> dist=5.59, cos=0.447 < 0.5)
        SenseTarget3d {
            entity: Entity(13),
            position: V::new(n(5), N::ONE, frac(5, 2)),
            layer: TARGET_LAYER,
            visibility: N::ONE,
        },
        // 4: behind wall (x=0, z=7 -> blocked by wall at z=5)
        SenseTarget3d {
            entity: Entity(14),
            position: V::new(N::ZERO, N::ONE, n(7)),
            layer: TARGET_LAYER,
            visibility: N::ONE,
        },
        // 5: wrong layer (x=0, z=3, OTHER_LAYER)
        SenseTarget3d {
            entity: Entity(15),
            position: V::new(N::ZERO, N::ONE, n(3)),
            layer: OTHER_LAYER,
            visibility: N::ONE,
        },
        // 6: half visibility, just inside half range (x=0, z=4.2 -> dist 4.2 <= 5.0, in front of wall)
        SenseTarget3d {
            entity: Entity(16),
            position: V::new(N::ZERO, N::ONE, frac(21, 5)),
            layer: TARGET_LAYER,
            visibility: frac(1, 2),
        },
        // 7: half visibility, just beyond half range (x=4.5, z=2.8 -> dist=5.30 > 5.0, cos=0.528 >= 0.5)
        SenseTarget3d {
            entity: Entity(17),
            position: V::new(frac(9, 2), N::ONE, frac(14, 5)),
            layer: TARGET_LAYER,
            visibility: frac(1, 2),
        },
    ];
    let target_index = index_3d(&targets);
    let observers = [Observer3d {
        entity: Entity(0),
        position: V::new(N::ZERO, N::ONE, N::ZERO),
        facing: V::new(N::ZERO, N::ZERO, N::ONE),
        look: None,
        number: 0,
        senses: &senses,
        neighbours: &[],
    }];
    let mut memories = [Memory::new()];
    let mut pass = SensePass::new();
    let mut state = SenseState::new();
    let world = SenseWorld3d {
        tick: 1,
        think_cadence: Cadence::every(1).expect("cadence"),
        ray_allowance: 32,
        fixed: &fixed,
        target_index: &target_index,
        targets: &targets,
        observer_index: None,
        noises: &[],
        resolve_neighbour: None,
        custom_test: None,
    };
    let counts = pass
        .step_3d(
            &world,
            &mut state,
            &observers,
            &mut memories,
            &mut [],
            executor(false),
        )
        .expect("sense pass");

    // Rays should be cast ONLY for targets 0, 2, 4 (blocked), and 6 = 4 rays total!
    // Targets 1 (beyond range), 3 (outside cone), 5 (wrong layer), 7 (beyond half-vis range) cast NO ray.
    assert_eq!(counts.rays_cast, 4);
    assert_eq!(counts.rays_blocked, 1);

    let mem = &memories[0];
    assert!(mem.of(Entity(10)).is_some(), "just inside range seen");
    assert!(mem.of(Entity(11)).is_none(), "just beyond range not seen");
    assert!(mem.of(Entity(12)).is_some(), "just inside cone seen");
    assert!(mem.of(Entity(13)).is_none(), "just outside cone not seen");
    assert!(mem.of(Entity(14)).is_none(), "behind wall not seen");
    assert!(mem.of(Entity(15)).is_none(), "wrong layer not seen");
    assert!(
        mem.of(Entity(16)).is_some(),
        "half vis inside half range seen"
    );
    assert!(
        mem.of(Entity(17)).is_none(),
        "half vis beyond half range not seen"
    );

    // Check percept fields and strength = 1 - dist / scaled_range.
    let p16 = mem.of(Entity(16)).expect("half vis percept");
    assert_eq!(p16.subject, Some(Entity(16)));
    assert_eq!(p16.place, targets[6].position);
    assert_eq!(p16.tick, 1);
    assert_eq!(p16.sense, SenseKind::Sight);
    assert!(p16.sensed);
    let expected_strength = N::ONE - frac(21, 5) / n(5);
    assert!(
        (p16.strength - expected_strength).abs() <= tol(),
        "strength {:?} vs expected {:?}",
        p16.strength,
        expected_strength
    );
}

#[test]
fn sight_2d_range_cone_wall_layer_and_visibility() {
    let (fixed, shapes) = level_2d_with_wall();
    let sight = Sight::new(n(10), frac(1, 2), TARGET_LAYER, WALL_LAYER).expect("sight");
    let senses = Senses::new(MemoryConfig::new(16, 60)).with_sight(sight);

    let targets = vec![
        SenseTarget2d {
            entity: Entity(10),
            position: Vector {
                x: frac(9, 2),
                y: frac(44, 5),
            },
            layer: TARGET_LAYER,
            visibility: N::ONE,
        },
        SenseTarget2d {
            entity: Entity(11),
            position: Vector {
                x: frac(9, 2),
                y: frac(46, 5),
            },
            layer: TARGET_LAYER,
            visibility: N::ONE,
        },
        SenseTarget2d {
            entity: Entity(14),
            position: Vector {
                x: N::ZERO,
                y: n(7),
            },
            layer: TARGET_LAYER,
            visibility: N::ONE,
        },
        SenseTarget2d {
            entity: Entity(16),
            position: Vector {
                x: N::ZERO,
                y: frac(21, 5),
            },
            layer: TARGET_LAYER,
            visibility: frac(1, 2),
        },
        SenseTarget2d {
            entity: Entity(17),
            position: Vector {
                x: frac(9, 2),
                y: frac(14, 5),
            },
            layer: TARGET_LAYER,
            visibility: frac(1, 2),
        },
    ];
    let target_index = index_2d(&targets);
    let observers = [Observer2d {
        entity: Entity(0),
        position: Vector {
            x: N::ZERO,
            y: N::ZERO,
        },
        facing: Vector {
            x: N::ZERO,
            y: N::ONE,
        },
        look: None,
        number: 0,
        senses: &senses,
        neighbours: &[],
    }];
    let mut memories = [Memory::new()];
    let mut pass = SensePass::new();
    let mut state = SenseState::new();
    let world = SenseWorld2d {
        tick: 1,
        think_cadence: Cadence::every(1).expect("cadence"),
        ray_allowance: 32,
        fixed: &fixed,
        fixed_shapes: &shapes,
        target_index: &target_index,
        targets: &targets,
        observer_index: None,
        noises: &[],
        resolve_neighbour: None,
        custom_test: None,
    };
    let counts = pass
        .step_2d(
            &world,
            &mut state,
            &observers,
            &mut memories,
            &mut [],
            executor(false),
        )
        .expect("2d sense pass");

    assert_eq!(counts.rays_cast, 3);
    assert_eq!(counts.rays_blocked, 1);
    assert!(memories[0].of(Entity(10)).is_some());
    assert!(memories[0].of(Entity(11)).is_none());
    assert!(memories[0].of(Entity(14)).is_none());
    assert!(memories[0].of(Entity(16)).is_some());
    assert!(memories[0].of(Entity(17)).is_none());
}

#[test]
fn sight_follows_look_and_falls_back_to_facing() {
    let fixed = FixedLevel::assemble(&[]);
    let sight = Sight::new(n(10), frac(7, 10), TARGET_LAYER, WALL_LAYER)
        .expect("sight")
        .following_look();
    let senses = Senses::new(MemoryConfig::new(8, 60)).with_sight(sight);

    // Facing +z, look +x (90 degrees to the right).
    let targets = vec![
        SenseTarget3d {
            entity: Entity(1),
            position: v(5, 1, 0), // along +x (inside look cone, outside facing cone)
            layer: TARGET_LAYER,
            visibility: N::ONE,
        },
        SenseTarget3d {
            entity: Entity(2),
            position: v(0, 1, 5), // along +z (inside facing cone, outside look cone)
            layer: TARGET_LAYER,
            visibility: N::ONE,
        },
    ];
    let target_index = index_3d(&targets);
    let mut pass = SensePass::new();
    let mut state = SenseState::new();

    // With look = +x: sees Entity(1), does NOT see Entity(2).
    let obs_look = [Observer3d {
        entity: Entity(0),
        position: v(0, 1, 0),
        facing: v(0, 0, 1),
        look: Some(v(1, 0, 0)),
        number: 0,
        senses: &senses,
        neighbours: &[],
    }];
    let mut mem_look = [Memory::new()];
    let world = SenseWorld3d {
        tick: 1,
        think_cadence: Cadence::every(1).expect("cadence"),
        ray_allowance: 8,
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
        &mut state,
        &obs_look,
        &mut mem_look,
        &mut [],
        executor(false),
    )
    .expect("with look");
    assert!(mem_look[0].of(Entity(1)).is_some());
    assert!(mem_look[0].of(Entity(2)).is_none());

    // With look = None: falls back to facing (+z) -> sees Entity(2), does NOT see Entity(1).
    let obs_no_look = [Observer3d {
        look: None,
        ..obs_look[0]
    }];
    let mut mem_no_look = [Memory::new()];
    pass.step_3d(
        &world,
        &mut state,
        &obs_no_look,
        &mut mem_no_look,
        &mut [],
        executor(false),
    )
    .expect("no look");
    assert!(mem_no_look[0].of(Entity(1)).is_none());
    assert!(mem_no_look[0].of(Entity(2)).is_some());
}

#[test]
fn hearing_ignores_walls_respects_radius_and_kind_and_wakes_off_cadence() {
    let fixed = level_3d_with_wall();
    let senses_bark = Senses::new(MemoryConfig::new(8, 60))
        .with_hearing(HearingEntry::waking(NOISE_BARK, WAKE_EVENT));
    let senses_twig =
        Senses::new(MemoryConfig::new(8, 60)).with_hearing(HearingEntry::new(NOISE_TWIG));

    let mut counter = ThinkCounter::default();
    let mut choice_near = counter.join(0); // number = 0
    let mut choice_far = counter.join(0); // number = 1
    let mut choice_wrong = counter.join(0); // number = 2

    // Noise at (0, 1, 7) behind wall at z=5, radius 10.
    // Observer 0 at (0, 1, 0): dist = 7 <= 10, wall between them, listens to BARK with think_now.
    // Observer 1 at (0, 1, -4): dist = 11 > 10, beyond radius.
    // Observer 2 at (0, 1, 1): dist = 6 <= 10, listens only to TWIG, not BARK.
    // Cadence = 10, tick = 3 -> NOT observer 0's cadence turn! Hearing still runs immediately.
    let observers = [
        Observer3d {
            entity: Entity(0),
            position: v(0, 1, 0),
            facing: v(0, 0, 1),
            look: None,
            number: choice_near.number,
            senses: &senses_bark,
            neighbours: &[],
        },
        Observer3d {
            entity: Entity(1),
            position: v(0, 1, -4),
            facing: v(0, 0, 1),
            look: None,
            number: choice_far.number,
            senses: &senses_bark,
            neighbours: &[],
        },
        Observer3d {
            entity: Entity(2),
            position: v(0, 1, 1),
            facing: v(0, 0, 1),
            look: None,
            number: choice_wrong.number,
            senses: &senses_twig,
            neighbours: &[],
        },
    ];
    let noises = [
        Noise::new(v(0, 1, 7), n(10), NOISE_BARK, Some(Entity(99))).expect("bark"),
        Noise::new(v(0, 1, 7), n(10), NOISE_TWIG, None).expect("twig with no maker"),
    ];
    let empty_idx = ColliderIndex::default();
    let mut memories = [Memory::new(), Memory::new(), Memory::new()];
    let mut choices = [
        Some(&mut choice_near),
        Some(&mut choice_far),
        Some(&mut choice_wrong),
    ];
    let mut pass = SensePass::new();
    let mut state = SenseState::new();
    let world = SenseWorld3d {
        tick: 3,
        think_cadence: Cadence::every(10).expect("cadence"),
        ray_allowance: 0,
        fixed: &fixed,
        target_index: &empty_idx,
        targets: &[],
        observer_index: None,
        noises: &noises,
        resolve_neighbour: None,
        custom_test: None,
    };
    let counts = pass
        .step_3d(
            &world,
            &mut state,
            &observers,
            &mut memories,
            &mut choices,
            executor(false),
        )
        .expect("hearing pass");

    assert_eq!(counts.rays_cast, 0);
    assert_eq!(counts.hearing_formed, 2);

    // Observer 0 heard BARK through wall, off-cadence, and is marked to think now!
    let p0 = memories[0].of(Entity(99)).expect("heard bark");
    assert_eq!(p0.sense, SenseKind::Noise(NOISE_BARK));
    assert_eq!(p0.place, v(0, 1, 7));
    assert_eq!(p0.tick, 3);
    assert!(p0.sensed);
    let expected = N::ONE - frac(7, 10);
    assert!((p0.strength - expected).abs() <= tol());
    assert_eq!(choice_near.wake, Some(Wake::Event(WAKE_EVENT)));

    // Observer 1 beyond radius: heard nothing.
    assert_eq!(memories[1].percepts(), []);
    assert_eq!(choice_far.wake, None);

    // Observer 2 heard TWIG (maker = None), did NOT hear BARK, and was not woken.
    assert_eq!(memories[2].percepts().len(), 1);
    let p2 = &memories[2].percepts()[0];
    assert_eq!(p2.subject, None);
    assert_eq!(p2.sense, SenseKind::Noise(NOISE_TWIG));
    let expected2 = N::ONE - frac(6, 10);
    assert!((p2.strength - expected2).abs() <= tol());
    assert_eq!(choice_wrong.wake, None);
}

#[test]
fn proximity_senses_behind_and_ahead_and_interval_overrides_cadence() {
    let fixed = FixedLevel::assemble(&[]);
    let positions = [v(0, 1, 0), v(0, 1, -2), v(0, 1, 3), v(0, 1, 6)];
    let colliders: Vec<Collider> = positions
        .iter()
        .enumerate()
        .map(|(i, &p)| Collider {
            slot: u32::try_from(i).expect("slot"),
            shape: Shape3d::Sphere {
                center: p,
                radius: frac(1, 2),
            },
        })
        .collect();
    let mut idx = ColliderIndex::default();
    idx.build(&colliders).expect("index");
    let members: Vec<(u32, V)> = positions
        .iter()
        .enumerate()
        .map(|(i, &p)| (u32::try_from(i).expect("slot"), p))
        .collect();
    let mut np = NeighbourPass::default();
    np.gather_3d(
        Group {
            radius: n(8),
            count: 8,
        },
        &idx,
        &members,
        executor(false),
    )
    .expect("gather");

    // Proximity radius = 4. Entity 1 is behind at z=-2 (dist 2 <= 4), Entity 2 is ahead at z=3 (dist 3 <= 4),
    // Entity 3 is at z=6 (dist 6 > 4).
    let senses_own_interval = Senses::new(MemoryConfig::new(8, 60))
        .with_proximity(Proximity::new(n(4)).expect("prox"))
        .with_interval(Cadence::every(2).expect("interval"));
    let senses_cadence =
        Senses::new(MemoryConfig::new(8, 60)).with_proximity(Proximity::new(n(4)).expect("prox"));

    let resolve = |nb: thrum_npc::Neighbour| -> Option<(Entity, V, u64)> {
        positions
            .get(nb.slot as usize)
            .map(|&p| (Entity(nb.slot), p, 1 << nb.layer))
    };

    let observers = [
        Observer3d {
            entity: Entity(0),
            position: positions[0],
            facing: v(0, 0, 1),
            look: None,
            number: 0,
            senses: &senses_own_interval,
            neighbours: np.list(0),
        },
        Observer3d {
            entity: Entity(0),
            position: positions[0],
            facing: v(0, 0, 1),
            look: None,
            number: 0,
            senses: &senses_cadence,
            neighbours: np.list(0),
        },
    ];
    let mut memories = [Memory::new(), Memory::new()];
    let mut pass = SensePass::new();
    let mut state = SenseState::new();

    // Think cadence = 5. At tick 2: own_interval (every 2) runs; think_cadence (every 5) does not!
    let world = SenseWorld3d {
        tick: 2,
        think_cadence: Cadence::every(5).expect("cadence"),
        ray_allowance: 0,
        fixed: &fixed,
        target_index: &idx,
        targets: &[],
        observer_index: None,
        noises: &[],
        resolve_neighbour: Some(&resolve),
        custom_test: None,
    };
    pass.step_3d(
        &world,
        &mut state,
        &observers,
        &mut memories,
        &mut [],
        executor(false),
    )
    .expect("tick 2");

    // Observer 0 (own interval 2) sensed Entity 1 (behind) and Entity 2 (ahead), not Entity 3 (beyond radius).
    let p1 = memories[0].of(Entity(1)).expect("behind sensed");
    assert_eq!(p1.sense, SenseKind::Proximity);
    assert!((p1.strength - frac(1, 2)).abs() <= tol());
    let p2 = memories[0].of(Entity(2)).expect("ahead sensed");
    assert!((p2.strength - frac(1, 4)).abs() <= tol());
    assert!(memories[0].of(Entity(3)).is_none());

    // Observer 1 (uses think cadence 5) did NOT run at tick 2.
    assert_eq!(memories[1].percepts(), []);

    // At tick 5: observer 1 runs on think cadence 5.
    let world5 = SenseWorld3d { tick: 5, ..world };
    pass.step_3d(
        &world5,
        &mut state,
        &observers,
        &mut memories,
        &mut [],
        executor(false),
    )
    .expect("tick 5");
    assert!(memories[1].of(Entity(1)).is_some());
    assert!(memories[1].of(Entity(2)).is_some());
}
