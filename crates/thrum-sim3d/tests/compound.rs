//! WP3.1 compound-shape placement, deterministic indexing and refusal tests for `thrum-sim3d`.

use thrum_core::{
    StableId,
    profile::{Number as N, StateBytes, StateDecode, StateEncode, StateReader},
};
use thrum_sim3d::{
    Collider, ColliderIndex, CompoundBuildError, CompoundError, CompoundIndex, CompoundPlacement,
    CompoundShape, DOMAIN_BOUND, FixedLevel, MoveIndex, MoveScene, MoveSettings, PartShape,
    PartSlot, QueryError, RayMode, Shape, ShapePart, SweepGap, SweepMode, UnitTurn, Vector3,
    move_shape, ray,
};

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(N::literal(x), N::literal(y), N::literal(z))
}

fn turn(w: f32, x: f32, y: f32, z: f32) -> UnitTurn {
    UnitTurn::new(N::literal(w), N::literal(x), N::literal(y), N::literal(z)).expect("unit turn")
}

fn three_part_compound(reversed: bool) -> CompoundShape {
    let mut parts = [
        ShapePart {
            id: 30,
            shape: PartShape::Cuboid {
                half_extents: v(0.4, 0.25, 0.6),
            },
            offset: v(0.75, -0.3, 0.45),
            turn: turn(0.8, 0.2, -0.4, 0.3),
        },
        ShapePart {
            id: 10,
            shape: PartShape::Sphere {
                radius: N::literal(0.35),
            },
            offset: v(-0.6, 0.4, -0.25),
            turn: turn(0.9, -0.1, 0.3, 0.2),
        },
        ShapePart {
            id: 20,
            shape: PartShape::Capsule {
                half_height: N::literal(0.5),
                radius: N::literal(0.2),
            },
            offset: v(0.15, 0.55, -0.5),
            turn: turn(0.6, 0.5, 0.4, -0.3),
        },
    ];
    if reversed {
        parts.reverse();
    }
    CompoundShape::new(&parts).expect("valid three-part compound")
}

#[test]
fn placement_and_index_are_canonical_and_order_independent_at_origin_and_corner() {
    let forward = three_part_compound(false);
    let reversed = three_part_compound(true);
    assert_eq!(forward, reversed);
    assert_eq!(
        forward.parts().iter().map(|p| p.id).collect::<Vec<_>>(),
        vec![10, 20, 30]
    );

    let single = CompoundShape::single(PartShape::Sphere {
        radius: N::literal(0.5),
    })
    .expect("single sphere");

    for base in [v(0.0, 0.0, 0.0), v(32_760.0, -32_760.0, 32_760.0)] {
        let body_a = CompoundPlacement {
            body_id: StableId(20),
            origin: base + v(1.5, -1.0, 0.5),
            turn: turn(0.7, 0.3, -0.5, 0.4),
            shape: &forward,
        };
        let body_b = CompoundPlacement {
            body_id: StableId(10),
            origin: base + v(-2.0, 1.0, -1.5),
            turn: UnitTurn::IDENTITY,
            shape: &single,
        };

        let mut idx_ab = CompoundIndex::new();
        idx_ab.build(&[body_a, body_b]).expect("build ab");
        let mut idx_ba = CompoundIndex::new();
        idx_ba.build(&[body_b, body_a]).expect("build ba");

        assert_eq!(idx_ab.slots(), idx_ba.slots());
        assert_eq!(idx_ab.colliders(), idx_ba.colliders());
        assert_eq!(
            idx_ab.slots(),
            &[
                PartSlot {
                    body_id: StableId(10),
                    part_id: 0
                },
                PartSlot {
                    body_id: StableId(20),
                    part_id: 10
                },
                PartSlot {
                    body_id: StableId(20),
                    part_id: 20
                },
                PartSlot {
                    body_id: StableId(20),
                    part_id: 30
                },
            ]
        );

        // Ray query against every placed part matches direct thrum_sim3d::ray bit for bit.
        let mut hits_ab = Vec::new();
        let mut hits_ba = Vec::new();
        for (slot, collider) in idx_ab.colliders().iter().enumerate() {
            let target = match collider.shape {
                Shape::Sphere { center, .. }
                | Shape::Cuboid { center, .. }
                | Shape::Hull { center, .. } => center,
                Shape::Capsule { ends, .. } => (ends[0] + ends[1]) * (N::ONE / N::from_i32(2)),
                Shape::Triangle { corners } => corners[0],
            };
            let start = target - v(0.0, 0.0, 4.0);
            let motion = v(0.0, 0.0, 8.0);
            let direct = ray(start, motion, collider.shape)
                .expect("valid ray")
                .expect("direct ray hits part");

            idx_ab
                .index()
                .ray(start, motion, RayMode::All, None, &mut hits_ab)
                .expect("index ray ab");
            idx_ba
                .index()
                .ray(start, motion, RayMode::All, None, &mut hits_ba)
                .expect("index ray ba");
            assert_eq!(hits_ab, hits_ba);

            let matched = hits_ab
                .iter()
                .find(|entry| entry.slot == u32::try_from(slot).expect("slot fits"))
                .expect("indexed ray hits placed part");
            assert_eq!(matched.hit, direct);
            assert_eq!(idx_ab.resolve(matched.slot), Some(idx_ab.slots()[slot]));
        }

        // Overlap, nearest and sweep match across reversed input orders.
        let probe = Shape::Sphere {
            center: base + v(1.5, -1.0, 0.5),
            radius: N::literal(2.0),
        };
        let mut ov_ab = Vec::new();
        let mut ov_ba = Vec::new();
        idx_ab
            .index()
            .overlap(probe, None, &mut ov_ab)
            .expect("overlap ab");
        idx_ba
            .index()
            .overlap(probe, None, &mut ov_ba)
            .expect("overlap ba");
        assert_eq!(ov_ab, ov_ba);
        assert_ne!(ov_ab.len(), 0);

        let mut near_ab = Vec::new();
        let mut near_ba = Vec::new();
        idx_ab
            .index()
            .nearest(base, N::literal(10.0), 4, None, &mut near_ab)
            .expect("nearest ab");
        idx_ba
            .index()
            .nearest(base, N::literal(10.0), 4, None, &mut near_ba)
            .expect("nearest ba");
        assert_eq!(near_ab, near_ba);

        let mover = Shape::Sphere {
            center: base + v(1.5, -1.0, -3.5),
            radius: N::literal(0.25),
        };
        let mut sw_ab = Vec::new();
        let mut sw_ba = Vec::new();
        idx_ab
            .index()
            .sweep(
                mover,
                v(0.0, 0.0, 8.0),
                SweepGap::Tolerance,
                SweepMode::All,
                None,
                &mut sw_ab,
            )
            .expect("sweep ab");
        idx_ba
            .index()
            .sweep(
                mover,
                v(0.0, 0.0, 8.0),
                SweepGap::Tolerance,
                SweepMode::All,
                None,
                &mut sw_ba,
            )
            .expect("sweep ba");
        assert_eq!(sw_ab, sw_ba);
        assert_ne!(sw_ab.len(), 0);
    }
}

#[test]
fn invalid_compounds_and_out_of_domain_placements_are_refused_by_name() {
    assert_eq!(CompoundShape::new(&[]), Err(CompoundError::EmptyParts));

    let valid_part = ShapePart {
        id: 7,
        shape: PartShape::Sphere {
            radius: N::literal(0.5),
        },
        offset: Vector3::ZERO,
        turn: UnitTurn::IDENTITY,
    };
    assert_eq!(
        CompoundShape::new(&[valid_part, valid_part]),
        Err(CompoundError::DuplicatePartId(7))
    );

    // Non-positive and non-finite part sizes.
    for bad_shape in [
        PartShape::Sphere { radius: N::ZERO },
        PartShape::Sphere {
            radius: N::literal(-0.5),
        },
        PartShape::Sphere {
            radius: N::literal(f32::NAN),
        },
        PartShape::Capsule {
            half_height: N::ZERO,
            radius: N::literal(0.2),
        },
        PartShape::Capsule {
            half_height: N::literal(0.5),
            radius: N::literal(-0.1),
        },
        PartShape::Capsule {
            half_height: N::literal(f32::INFINITY),
            radius: N::literal(0.2),
        },
        PartShape::Cuboid {
            half_extents: v(0.5, 0.0, 0.5),
        },
        PartShape::Cuboid {
            half_extents: v(0.5, -0.2, 0.5),
        },
        PartShape::Cuboid {
            half_extents: v(f32::NAN, 0.5, 0.5),
        },
    ] {
        let part = ShapePart {
            id: 4,
            shape: bad_shape,
            offset: Vector3::ZERO,
            turn: UnitTurn::IDENTITY,
        };
        assert_eq!(
            CompoundShape::new(&[part]),
            Err(CompoundError::InvalidPartSize(4))
        );
    }

    // Non-finite offset.
    assert_eq!(
        CompoundShape::new(&[ShapePart {
            id: 5,
            shape: PartShape::Sphere {
                radius: N::literal(0.5)
            },
            offset: v(f32::INFINITY, 0.0, 0.0),
            turn: UnitTurn::IDENTITY,
        }]),
        Err(CompoundError::NonFiniteOffset(5))
    );

    // Non-unit, zero-norm and non-finite part turns.
    for bad_turn in [
        UnitTurn {
            w: N::ZERO,
            x: N::ZERO,
            y: N::ZERO,
            z: N::ZERO,
        },
        UnitTurn {
            w: N::literal(2.0),
            x: N::ZERO,
            y: N::ZERO,
            z: N::ZERO,
        },
        UnitTurn {
            w: N::ONE,
            x: N::literal(0.05),
            y: N::ZERO,
            z: N::ZERO,
        },
        UnitTurn {
            w: N::literal(f32::NAN),
            x: N::ZERO,
            y: N::ZERO,
            z: N::ZERO,
        },
    ] {
        assert_eq!(
            CompoundShape::new(&[ShapePart {
                id: 9,
                shape: PartShape::Sphere {
                    radius: N::literal(0.5)
                },
                offset: Vector3::ZERO,
                turn: bad_turn,
            }]),
            Err(CompoundError::NonUnitTurn(9))
        );
    }

    // Out-of-domain placement at the origin (huge offset) and at a domain corner.
    let bound = DOMAIN_BOUND as f32;
    let far_part = CompoundShape::new(&[ShapePart {
        id: 1,
        shape: PartShape::Sphere {
            radius: N::literal(1.0),
        },
        offset: v(bound, 0.0, 0.0),
        turn: UnitTurn::IDENTITY,
    }])
    .expect("valid local shape");
    let mut out = Vec::new();
    assert_eq!(
        far_part.place(Vector3::ZERO, UnitTurn::IDENTITY, &mut out),
        Err(CompoundError::InvalidPlacedPart(
            1,
            QueryError::OutsideDomain
        ))
    );
    assert_eq!(out.len(), 0);

    let corner_shape = CompoundShape::single(PartShape::Cuboid {
        half_extents: v(1.0, 1.0, 1.0),
    })
    .expect("unit cuboid");
    assert_eq!(
        corner_shape.place(
            v(bound - 0.5, bound - 0.5, bound - 0.5),
            UnitTurn::IDENTITY,
            &mut out
        ),
        Err(CompoundError::InvalidPlacedPart(
            0,
            QueryError::OutsideDomain
        ))
    );
    assert_eq!(out.len(), 0);

    // CompoundIndex preserves previous state on duplicate body or domain error.
    let mut idx = CompoundIndex::new();
    let ok_placement = CompoundPlacement {
        body_id: StableId(1),
        origin: Vector3::ZERO,
        turn: UnitTurn::IDENTITY,
        shape: &corner_shape,
    };
    idx.build(&[ok_placement]).expect("initial build");
    let before_slots = idx.slots().to_vec();
    let before_colliders = idx.colliders().to_vec();

    assert_eq!(
        idx.build(&[ok_placement, ok_placement]),
        Err(CompoundBuildError::DuplicateBody(StableId(1)))
    );
    assert_eq!(idx.slots(), before_slots.as_slice());
    assert_eq!(idx.colliders(), before_colliders.as_slice());

    let oob_placement = CompoundPlacement {
        body_id: StableId(2),
        origin: v(bound, bound, bound),
        turn: UnitTurn::IDENTITY,
        shape: &corner_shape,
    };
    assert_eq!(
        idx.build(&[ok_placement, oob_placement]),
        Err(CompoundBuildError::Body(
            StableId(2),
            CompoundError::InvalidPlacedPart(0, QueryError::OutsideDomain)
        ))
    );
    assert_eq!(idx.slots(), before_slots.as_slice());
    assert_eq!(idx.colliders(), before_colliders.as_slice());
}

#[test]
fn unit_turn_composition_and_state_decode_refuse_non_unit() {
    let a = turn(0.7, 0.3, -0.5, 0.4);
    let b = turn(0.5, -0.6, 0.2, 0.6);
    let sample = v(1.25, -2.5, 0.75);
    let via_then = a.then(b).rotate(sample);
    let sequential = b.rotate(a.rotate(sample));
    assert!((via_then - sequential).length() < N::literal(1e-5));

    // Round-trip valid CompoundShape.
    let compound = three_part_compound(false);
    let mut bytes = StateBytes::new(4096);
    bytes.record(|digest| compound.encode(digest));
    let raw = bytes.into_bytes().expect("encode fits");
    let mut reader = StateReader::new(&raw, 4096).expect("reader");
    let decoded = CompoundShape::decode(&mut reader).expect("decode compound");
    assert_eq!(decoded, compound);

    // Non-unit UnitTurn is refused by StateDecode.
    let bad = UnitTurn {
        w: N::literal(2.0),
        x: N::ZERO,
        y: N::ZERO,
        z: N::ZERO,
    };
    let mut bad_bytes = StateBytes::new(256);
    bad_bytes.record(|digest| bad.encode(digest));
    let raw_bad = bad_bytes.into_bytes().expect("bad bytes");
    let mut bad_reader = StateReader::new(&raw_bad, 256).expect("reader");
    assert!(UnitTurn::decode(&mut bad_reader).is_err());
}

#[test]
fn move_shape_with_no_body_in_reach_returns_identical_bits() {
    let mover = Shape::Capsule {
        ends: [v(0.0, 0.5, 0.0), v(0.0, 1.5, 0.0)],
        radius: N::literal(0.35),
    };
    let motion = v(1.25, -0.1, 0.75);
    let velocity = v(2.5, -0.2, 1.5);
    let settings = MoveSettings::default();
    let empty_level = FixedLevel::default();

    let empty_index = ColliderIndex::default();
    let baseline = move_shape(
        mover,
        motion,
        velocity,
        MoveScene {
            fixed: Some((&empty_level, 1)),
            indexes: &[MoveIndex {
                index: &empty_index,
                omit: &[],
            }],
        },
        settings,
    )
    .expect("baseline move");

    // Place a compound body far out of reach in a CompoundIndex.
    let far_compound = three_part_compound(false);
    let mut cidx = CompoundIndex::new();
    cidx.build(&[CompoundPlacement {
        body_id: StableId(99),
        origin: v(500.0, 0.0, -500.0),
        turn: turn(0.7, 0.3, -0.5, 0.4),
        shape: &far_compound,
    }])
    .expect("far compound index");
    assert!(!cidx.is_empty());
    let _ = Collider {
        slot: 0,
        shape: cidx.colliders()[0].shape,
    };

    let with_far_body = move_shape(
        mover,
        motion,
        velocity,
        MoveScene {
            fixed: Some((&empty_level, 1)),
            indexes: &[MoveIndex {
                index: cidx.index(),
                omit: &[],
            }],
        },
        settings,
    )
    .expect("move with far body");

    assert_eq!(baseline.end, with_far_body.end);
    assert_eq!(baseline.blocked, with_far_body.blocked);
    assert_eq!(baseline.velocity, with_far_body.velocity);
    assert_eq!(baseline.resting, with_far_body.resting);
}
