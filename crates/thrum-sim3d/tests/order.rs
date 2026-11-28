use thrum_core::profile::Number;
use thrum_sim3d::{Collider, RayMode, SweepGap, SweepMode, Vector3};

use crate::{
    cases::{sphere, v},
    index_cases::{HALF, n},
    oracle::build,
};

#[test]
fn overlaps_and_nearest_sort_by_center_distance_then_slot() {
    let colliders = [
        Collider {
            slot: 2,
            shape: sphere(v(3, 0, 0), Number::ONE),
        },
        Collider {
            slot: 5,
            shape: sphere(v(-2, 0, 0), Number::ONE),
        },
        Collider {
            slot: 6,
            shape: sphere(Vector3::ZERO, Number::ONE),
        },
        Collider {
            slot: 11,
            shape: sphere(v(0, 2, 0), Number::ONE),
        },
        Collider {
            slot: 21,
            shape: sphere(v(0, 0, 2), Number::ONE),
        },
    ];
    let index = build(&colliders);
    let mut answers = Vec::new();
    index
        .overlap(sphere(Vector3::ZERO, n(2)), None, &mut answers)
        .expect("valid overlap");
    assert_eq!(
        answers.iter().map(|answer| answer.slot).collect::<Vec<_>>(),
        [6, 5, 11, 21, 2]
    );
    assert_eq!(
        answers
            .iter()
            .map(|answer| answer.distance_squared)
            .collect::<Vec<_>>(),
        [n(0), n(4), n(4), n(4), n(9)]
    );
    index
        .nearest(Vector3::ZERO, n(2), 3, None, &mut answers)
        .expect("valid nearest");
    assert_eq!(
        answers.iter().map(|answer| answer.slot).collect::<Vec<_>>(),
        [6, 5, 11]
    );
    index
        .nearest(Vector3::ZERO, n(2), 2, Some(6), &mut answers)
        .expect("valid nearest");
    assert_eq!(
        answers.iter().map(|answer| answer.slot).collect::<Vec<_>>(),
        [5, 11]
    );
}

#[test]
fn casts_sort_by_fraction_then_slot_and_keep_the_requested_initial_contacts() {
    let colliders = [
        Collider {
            slot: 1,
            shape: sphere(v(8, 0, 0), Number::ONE),
        },
        Collider {
            slot: 2,
            shape: sphere(v(4, 0, 0), Number::ONE),
        },
        Collider {
            slot: 3,
            shape: sphere(Vector3::ZERO, Number::ONE),
        },
        Collider {
            slot: 7,
            shape: sphere(v(4, 0, 0), Number::ONE),
        },
        Collider {
            slot: 9,
            shape: sphere(v(-1, 0, 0), Number::ONE),
        },
    ];
    let index = build(&colliders);
    let motion = v(12, 0, 0);
    let mut rays = Vec::new();
    index
        .ray(Vector3::ZERO, motion, RayMode::All, None, &mut rays)
        .expect("valid ray");
    assert_eq!(
        rays.iter().map(|answer| answer.slot).collect::<Vec<_>>(),
        [3, 9, 2, 7, 1]
    );
    assert_eq!(rays[2].hit.fraction, Number::ONE / n(4));
    let first_ray = rays[0];
    index
        .ray(Vector3::ZERO, motion, RayMode::First, None, &mut rays)
        .expect("valid ray");
    assert_eq!(rays, [first_ray]);

    let mover = sphere(Vector3::ZERO, HALF);
    let gap = SweepGap::Tolerance;
    let mut sweeps = Vec::new();
    index
        .sweep(mover, motion, gap, SweepMode::All, None, &mut sweeps)
        .expect("valid sweep");
    assert_eq!(
        sweeps.iter().map(|answer| answer.slot).collect::<Vec<_>>(),
        [3, 9, 2, 7, 1]
    );
    assert_eq!(sweeps[0].hit.fraction, Number::ZERO);
    assert_eq!(sweeps[1].hit.fraction, Number::ZERO);
    assert!(sweeps[2].hit.fraction > Number::ZERO);
    assert_eq!(sweeps[2].hit.fraction, sweeps[3].hit.fraction);
    assert!(sweeps[3].hit.fraction < sweeps[4].hit.fraction);
    let initial_and_next = [sweeps[0], sweeps[1], sweeps[2]];
    index
        .sweep(mover, motion, gap, SweepMode::First, None, &mut sweeps)
        .expect("valid sweep");
    assert_eq!(sweeps, [initial_and_next[0]]);
    index
        .sweep(
            mover,
            motion,
            gap,
            SweepMode::FirstAlongPath,
            None,
            &mut sweeps,
        )
        .expect("valid sweep");
    assert_eq!(sweeps, initial_and_next);

    index
        .ray(v(2, 0, 0), motion, RayMode::First, None, &mut rays)
        .expect("valid ray");
    assert_eq!(rays[0].slot, 2);
    index
        .sweep(
            sphere(v(2, 0, 0), HALF),
            motion,
            gap,
            SweepMode::First,
            None,
            &mut sweeps,
        )
        .expect("valid sweep");
    assert_eq!(sweeps[0].slot, 2);
}
