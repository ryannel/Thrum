use thrum_sim3d::{ColliderIndex, RayMode, SweepGap, SweepMode, Vector3};

use crate::{
    cases::v,
    index_cases::{Crowd, Probe},
    oracle::build,
};

#[test]
fn a_rebuild_matches_a_fresh_index_even_after_shrinking() {
    let other = Crowd::Spread.colliders(24, v(150, 70, 11));
    let large = Crowd::ThreeDeep.colliders(10_000, Vector3::ZERO);
    let small = Crowd::Coincident.colliders(3, Vector3::ZERO);
    let mut reused = build(&other);
    for colliders in [&small[..], &large, &small, &[]] {
        reused.build(colliders).expect("valid replacement");
        assert_equivalent(&reused, &build(colliders));
    }
}

fn assert_equivalent(reused: &ColliderIndex, fresh: &ColliderIndex) {
    let mut a = Vec::new();
    let mut b = Vec::new();
    let mut sa = Vec::new();
    let mut sb = Vec::new();
    let mut ra = Vec::new();
    let mut rb = Vec::new();
    for point in [Vector3::ZERO, v(150, 70, 11)] {
        let probe = Probe::crowd(point);
        let shape = probe.shape(0);
        assert_eq!(
            reused.overlap(shape, None, &mut a),
            fresh.overlap(shape, None, &mut b)
        );
        assert_eq!(a, b);
        assert_eq!(
            reused.nearest(point, probe.radius, 4, None, &mut a),
            fresh.nearest(point, probe.radius, 4, None, &mut b)
        );
        assert_eq!(a, b);
        assert_eq!(
            reused.ray(point, probe.motion, RayMode::All, None, &mut ra),
            fresh.ray(point, probe.motion, RayMode::All, None, &mut rb)
        );
        assert_eq!(ra, rb);
        assert_eq!(
            reused.sweep(
                shape,
                probe.motion,
                SweepGap::Tolerance,
                SweepMode::All,
                None,
                &mut sa
            ),
            fresh.sweep(
                shape,
                probe.motion,
                SweepGap::Tolerance,
                SweepMode::All,
                None,
                &mut sb
            )
        );
        assert_eq!(sa, sb);
    }
}

#[test]
fn an_index_can_be_shared_between_threads() {
    fn require_sync<T: Sync>() {}
    require_sync::<ColliderIndex>();
}

#[test]
fn visit_bounds_finds_each_collider_whose_bounds_reach_the_box() {
    let colliders = Crowd::Mixed.colliders(300, Vector3::ZERO);
    let mut index = ColliderIndex::default();
    index.build(&colliders).expect("index");
    let mut found_any = 0;
    for (min, max) in [
        (v(-2, -2, -2), v(2, 2, 2)),
        (v(4, -9, 1), v(9, -3, 3)),
        (v(3, 3, 3), v(3, 3, 3)),
        (v(200, 200, 200), v(201, 201, 201)),
    ] {
        let mut found = Vec::new();
        index.visit_bounds(min, max, |slot| found.push(slot));
        found.sort_unstable();
        found_any += found.len();
        let want: Vec<_> = colliders
            .iter()
            .filter(|collider| {
                let (low, high) = collider.shape.bounds();
                [
                    (low.x, high.x, min.x, max.x),
                    (low.y, high.y, min.y, max.y),
                    (low.z, high.z, min.z, max.z),
                ]
                .into_iter()
                .all(|(low, high, min, max)| low <= max && high >= min)
            })
            .map(|collider| collider.slot)
            .collect();
        assert_eq!(found, want, "box from {min:?} to {max:?}");
    }
    assert!(found_any > 20, "{found_any} found");
}
