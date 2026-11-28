use thrum_core::profile::Number;
use thrum_sim3d::{
    BuildError, Collider, DOMAIN_BOUND, QueryError, RayMode, Shape, SweepGap, SweepMode, Vector3,
};

use crate::{
    cases::{sphere, v},
    index_cases::{HALF, Probe, box_shape, n},
    oracle::{build, check_overlap, check_ray, check_sweep},
};

#[test]
fn refused_replacement_preserves_the_previous_index() {
    let kept = [
        Collider {
            slot: 3,
            shape: sphere(Vector3::ZERO, HALF),
        },
        Collider {
            slot: 9,
            shape: sphere(v(2, 0, 0), HALF),
        },
    ];
    let mut index = build(&kept);
    let probe = sphere(Vector3::ZERO, n(4));
    let mut before = Vec::new();
    let counts = index
        .overlap(probe, None, &mut before)
        .expect("valid overlap");
    let invalid = [
        (
            11,
            sphere(v(DOMAIN_BOUND, 0, 0), HALF),
            BuildError::InvalidShape(11, QueryError::OutsideDomain),
        ),
        (
            12,
            sphere(
                Vector3::new(Number::literal(f32::INFINITY), Number::ZERO, Number::ZERO),
                HALF,
            ),
            BuildError::InvalidShape(12, QueryError::NonFinite),
        ),
        (
            13,
            sphere(Vector3::ZERO, -HALF),
            BuildError::InvalidShape(13, QueryError::NegativeRadius),
        ),
        (2, kept[0].shape, BuildError::SlotOrder(2)),
        (3, kept[0].shape, BuildError::SlotOrder(3)),
    ];
    let mut after = Vec::new();
    for (slot, shape, fault) in invalid {
        let proposed = [
            Collider {
                slot: 3,
                shape: sphere(v(15, 0, 0), HALF),
            },
            Collider { slot, shape },
        ];
        let error = index.build(&proposed).expect_err("invalid replacement");
        assert_eq!(error, fault);
        assert!(error.to_string().contains(&format!("slot {slot}")));
        assert_eq!(index.overlap(probe, None, &mut after), Ok(counts));
        assert_eq!(before, after);
    }
}

#[test]
fn invalid_queries_report_the_fault_even_on_an_empty_index() {
    let index = build(&[]);
    let outside = v(0, DOMAIN_BOUND + 1, 0);
    let point = sphere(outside, Number::ZERO);
    let mut neighbors = Vec::new();
    let mut rays = Vec::new();
    let mut sweeps = Vec::new();
    assert_eq!(
        index.overlap(point, None, &mut neighbors),
        Err(QueryError::OutsideDomain)
    );
    assert_eq!(
        index.nearest(outside, HALF, 0, None, &mut neighbors),
        Err(QueryError::OutsideDomain)
    );
    assert_eq!(
        index.ray(outside, Vector3::ZERO, RayMode::First, None, &mut rays),
        Err(QueryError::OutsideDomain)
    );
    assert_eq!(
        index.sweep(
            point,
            Vector3::ZERO,
            SweepGap::Tolerance,
            SweepMode::First,
            None,
            &mut sweeps
        ),
        Err(QueryError::OutsideDomain)
    );
    assert_eq!(
        index.ray(Vector3::ZERO, outside, RayMode::First, None, &mut rays),
        Err(QueryError::MotionOutsideDomain)
    );
    assert_eq!(
        index.sweep(
            sphere(Vector3::ZERO, HALF),
            v(4_097, 0, 0),
            SweepGap::HalfTolerance,
            SweepMode::First,
            None,
            &mut sweeps
        ),
        Err(QueryError::HalfGapMotionTooLong)
    );
}

fn face_point(y: i32) -> Vector3 {
    v(DOMAIN_BOUND, y, 0) - Vector3::AXES[0] * HALF
}

fn path_box(y: i32) -> Shape {
    let tolerance = SweepGap::Tolerance.units();
    // Sphere of radius 1/2 moving eight units along +y. Widen each face,
    // then clip the expanded maximum x to the domain's face.
    let min_x = n(DOMAIN_BOUND - 1) - tolerance;
    let max_x = n(DOMAIN_BOUND);
    let center = Vector3::new((min_x + max_x) / n(2), n(y + 4), Number::ZERO);
    let extent = Vector3::new(
        (max_x - min_x) / n(2),
        n(4) + HALF + tolerance,
        HALF + tolerance,
    );
    assert_eq!(center.x + extent.x, max_x);
    box_shape(center, extent)
}

fn face_shapes() -> [Shape; 3] {
    [
        sphere(face_point(0), HALF),
        box_shape(v(DOMAIN_BOUND - 1, 0, 0), v(1, 1, 1)),
        path_box(0),
    ]
}

#[test]
fn sphere_cuboid_and_clipped_path_box_are_admitted_on_the_face() {
    for shape in face_shapes() {
        let index = build(&[Collider { slot: 10, shape }]);
        let mut result = Vec::new();
        index
            .overlap(shape, None, &mut result)
            .expect("shape on the face is admitted");
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].slot, 10);
    }
}

#[test]
fn clipped_paths_find_each_other_on_the_face() {
    let colliders = [
        Collider {
            slot: 0,
            shape: path_box(0),
        },
        Collider {
            slot: 1,
            shape: path_box(1),
        },
    ];
    let index = build(&colliders);
    let mut answers = Vec::new();
    for (first, second) in [(colliders[0], colliders[1]), (colliders[1], colliders[0])] {
        index
            .overlap(first.shape, Some(first.slot), &mut answers)
            .expect("valid path");
        assert_eq!(answers.len(), 1);
        assert_eq!(answers[0].slot, second.slot);
    }
}

#[test]
fn face_and_corner_queries_match_the_exhaustive_search() {
    let mut colliders = Vec::new();
    for (slot, shape) in (0..).zip(face_shapes()) {
        colliders.push(Collider { slot, shape });
    }
    let negative = v(-DOMAIN_BOUND + 1, 0, 0);
    let corner = v(DOMAIN_BOUND - 1, DOMAIN_BOUND - 1, DOMAIN_BOUND - 1);
    colliders.extend([
        Collider {
            slot: 3,
            shape: box_shape(negative, v(1, 1, 1)),
        },
        Collider {
            slot: 4,
            shape: box_shape(corner, v(1, 1, 1)),
        },
    ]);
    let index = build(&colliders);
    for (point, motion) in [
        (face_point(-4), v(0, 8, 0)),
        (negative + v(0, 4, 0), v(0, -4, 0)),
        (corner - v(4, 0, 0), v(4, 0, 0)),
    ] {
        let probe = Probe {
            motion,
            extent: HALF,
            ..Probe::crowd(point)
        };
        let mover = probe.shape(0);
        check_overlap(&colliders, &index, mover.translated(motion), None);
        check_ray(&colliders, &index, probe);
        check_sweep(&colliders, &index, mover, probe, SweepGap::Tolerance);
    }
}

#[test]
fn ray_visits_a_leaf_beyond_the_rounded_path_box() {
    let target = face_point(0) + Vector3::AXES[1] * SweepGap::Tolerance.units();
    let colliders = [Collider {
        slot: 8,
        shape: sphere(target, Number::ZERO),
    }];
    let index = build(&colliders);
    let start = face_point(-8);
    let motion = v(0, 8, 0);
    let mut answers = Vec::new();
    let counts = index
        .ray(start, motion, RayMode::All, None, &mut answers)
        .expect("valid ray");
    assert_eq!(counts.boxes_examined, 1);
    assert_eq!(counts.pair_tests, 1);
    assert_eq!(answers.len(), 1);
    assert_eq!(answers[0].hit.fraction, Number::ONE);
}

#[test]
fn zero_radius_nearest_excludes_nonzero_distances_that_square_to_zero() {
    let tiny = Number::literal(f32::MIN_POSITIVE);
    let index = build(&[
        Collider {
            slot: 1,
            shape: sphere(Vector3::AXES[0] * tiny, Number::ZERO),
        },
        Collider {
            slot: 2,
            shape: sphere(Vector3::ZERO, Number::ZERO),
        },
    ]);
    let mut answers = Vec::new();
    index
        .nearest(Vector3::ZERO, Number::ZERO, 2, None, &mut answers)
        .expect("valid nearest");
    assert_eq!(answers.len(), 1);
    assert_eq!(answers[0].slot, 2);
}
