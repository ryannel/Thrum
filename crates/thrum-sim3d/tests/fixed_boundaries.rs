use thrum_sim3d::{
    DOMAIN_BOUND, FixedHit, FixedLevel, MeshPlacement, MeshSource, PieceBuilder, PrimitiveId,
    QueryError, RayMode, Shape, SourceError, SweepGap, SweepMode, overlap, ray, sweep,
};

use crate::{
    cases::{cube, frames, n, ratio, ray_cases, sphere, triangle, v},
    fixed_support::{piece, ray_words, sweep_words},
};

#[test]
fn reviewed_edge_on_and_transverse_endpoint() {
    let frame = frames()[0];
    for case in ray_cases(frame)
        .into_iter()
        .filter(|case| case.id.starts_with("triangle-rounded-"))
    {
        let level = FixedLevel::assemble(&[piece(&mut PieceBuilder::default(), 0, case.struck)]);
        let motion = if case.id.contains("transverse") {
            case.motion / n(2)
        } else {
            case.motion
        };
        let mut actual = Vec::new();
        level
            .ray(case.start, motion, 1, RayMode::All, &mut actual)
            .expect("valid collision fixture");
        if case.expected.is_some() {
            assert_eq!(actual.len(), 1, "{}", case.id);
            assert_eq!(actual[0].hit.fraction, n(1), "{}", case.id);
            assert_eq!(actual[0].hit.point, v(1, 3, 0), "{}", case.id);
        } else {
            assert!(actual.is_empty(), "{} {actual:?}", case.id);
        }
    }
}

#[test]
fn axial_endpoint_allowance_matches_the_pair_test_in_both_frames() {
    for frame in frames().into_iter().take(2) {
        let cases = ray_cases(frame);
        for kind in ["triangle", "cuboid"] {
            for (suffix, hits) in [("flush", true), ("limit", true), ("miss", false)] {
                let name = format!("{kind}-finite-32-{suffix}");
                let case = cases
                    .iter()
                    .find(|case| case.id == name)
                    .expect("valid collision fixture");
                let struck = frame.shape(case.struck);
                let level = FixedLevel::assemble(&[piece(&mut PieceBuilder::default(), 0, struck)]);
                let start = frame.point(case.start);
                let motion = frame.vector(case.motion);
                let mut actual = Vec::new();
                level
                    .ray(start, motion, 1, RayMode::First, &mut actual)
                    .expect("valid collision fixture");
                let expected = ray(start, motion, struck).expect("valid collision fixture");
                assert_eq!(actual.len(), usize::from(hits), "{} {name}", frame.name);
                if let Some(hit) = expected {
                    let id = PrimitiveId {
                        piece: 0,
                        triangle: (kind == "triangle").then_some(0),
                    };
                    assert_eq!(hit.fraction, n(1));
                    assert_eq!(ray_words(actual[0]), ray_words(FixedHit { id, hit }));
                } else {
                    assert!(!hits);
                }
            }
        }
    }
}

#[test]
fn sweeps_first_enter_sliver_line_and_point_with_clear_endpoints() {
    let sliver = triangle([v(0, -2, 0), v(0, 2, 0), v(0, 0, 1) / n(1024)]);
    let line = triangle([v(0, -2, 0), v(0, 2, 0), v(0, 0, 0)]);
    let point = triangle([v(0, 0, 0); 3]);
    for struck in [sliver, line, point] {
        let mover = sphere(v(-3, 0, 0), ratio(1, 16));
        let motion = v(6, 0, 0);
        assert!(!overlap(mover, struck).expect("valid collision fixture"));
        assert!(!overlap(mover.translated(motion), struck).expect("valid collision fixture"));
        let level = FixedLevel::assemble(&[piece(&mut PieceBuilder::default(), 0, struck)]);
        for gap in [SweepGap::Tolerance, SweepGap::HalfTolerance] {
            let mut actual = Vec::new();
            level
                .sweep(mover, motion, 1, gap, SweepMode::First, &mut actual)
                .expect("valid collision fixture");
            let hit = sweep(mover, motion, struck, gap)
                .expect("valid collision fixture")
                .expect("valid collision fixture");
            assert!(hit.fraction > n(0) && hit.fraction < ratio(1, 2));
            assert_eq!(actual.len(), 1);
            assert_eq!(
                sweep_words(actual[0]),
                sweep_words(FixedHit {
                    id: PrimitiveId {
                        piece: 0,
                        triangle: Some(0)
                    },
                    hit,
                })
            );
        }
    }
}

#[test]
fn domain_face_is_inclusive_and_invalid_placements_are_named() {
    let bound = DOMAIN_BOUND;
    let mut builder = PieceBuilder::default();
    let level = FixedLevel::assemble(&[piece(&mut builder, 63, cube(v(bound - 1, 0, 0), n(1)))]);
    let mut hits = Vec::new();
    level
        .ray(
            v(bound, 2, 0),
            v(0, -4, 0),
            1 << 63,
            RayMode::First,
            &mut hits,
        )
        .expect("valid collision fixture");
    assert_eq!(hits[0].hit.point, v(bound, 1, 0));
    assert_eq!(
        level.ray(
            v(bound + 1, 2, 0),
            v(0, -4, 0),
            1 << 63,
            RayMode::First,
            &mut hits
        ),
        Err(QueryError::OutsideDomain)
    );
    assert_eq!(
        level.ray(
            v(bound, 2, 0),
            v(1, 0, 0),
            1 << 63,
            RayMode::First,
            &mut hits
        ),
        Err(QueryError::MotionOutsideDomain)
    );
    let Shape::Triangle { corners } = triangle([v(0, 0, 0), v(0, 1, 0), v(1, 0, 0)]) else {
        unreachable!()
    };
    let source =
        MeshSource::new(corners.to_vec(), vec![[0, 1, 2]]).expect("valid collision fixture");
    assert_eq!(
        builder
            .mesh(
                0,
                &source,
                MeshPlacement {
                    origin: v(bound, 0, 0),
                    ..MeshPlacement::IDENTITY
                }
            )
            .err(),
        Some(SourceError::Geometry(QueryError::OutsideDomain))
    );
    assert_eq!(builder.built(), 1);
}
