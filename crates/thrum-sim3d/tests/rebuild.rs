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
