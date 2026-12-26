use thrum_core::profile::Number;
use thrum_sim3d::{
    FixedHit, FixedLevel, Heightfield, MeshPlacement, MeshSource, PieceBuilder, PrimitiveId,
    RayMode, Shape, SweepGap, SweepMode, Vector3, overlap, ray, sweep,
};

use crate::{
    cases::{box_at, capsule, cube, n, ratio, sphere, triangle, v},
    fixed_support::{piece, ray_words, sweep_words},
};

const MESH: u64 = 1 << 2;
const TERRAIN: u64 = 1 << 8;
const BOX: u64 = 1 << 63;
const ALL: u64 = MESH | TERRAIN | BOX;

fn mixed() -> (FixedLevel, Vec<(PrimitiveId, u64, Shape)>) {
    let mut builder = PieceBuilder::default();
    let source = MeshSource::new(
        vec![v(-1, 0, -1), v(1, 0, -1), v(0, 0, 1)],
        vec![[0, 1, 2]; 2],
    )
    .expect("valid collision fixture");
    let mesh = builder
        .mesh(
            2,
            &source,
            MeshPlacement {
                origin: v(0, 2, 0),
                axes: [v(0, 0, 2), v(0, 1, 0), v(-3, 0, 0)],
            },
        )
        .expect("valid collision fixture");
    let terrain = builder
        .heightfield(
            8,
            Heightfield::new(2, 2, n(2), v(-1, -2, -1), vec![n(0); 4])
                .expect("valid collision fixture"),
        )
        .expect("valid collision fixture");
    let solid = cube(v(0, -5, 0), n(1));
    let wall = piece(&mut builder, 63, solid);
    let level = FixedLevel::assemble(&[mesh.clone(), terrain, mesh, wall]);

    // World-space oracle geometry, independent of placement and grid export.
    let placed_mesh = triangle([v(3, 2, -2), v(3, 2, 2), v(-3, 2, 0)]);
    let primitives = [
        (0, Some(0), MESH, placed_mesh),
        (0, Some(1), MESH, placed_mesh),
        (
            1,
            Some(0),
            TERRAIN,
            triangle([v(-1, -2, -1), v(-1, -2, 1), v(1, -2, 1)]),
        ),
        (
            1,
            Some(1),
            TERRAIN,
            triangle([v(-1, -2, -1), v(1, -2, 1), v(1, -2, -1)]),
        ),
        (2, Some(0), MESH, placed_mesh),
        (2, Some(1), MESH, placed_mesh),
        (3, None, BOX, solid),
    ]
    .map(|(piece, triangle, layer, shape)| (PrimitiveId { piece, triangle }, layer, shape));
    (level, primitives.to_vec())
}

#[test]
fn complete_ordered_answers_match_exhaustive_pairs() {
    let queries = [
        sphere(v(0, 2, 0), n(1)),
        capsule([v(0, 1, 0), v(0, 3, 0)], ratio(1, 2)),
        box_at(
            v(0, 2, 0),
            [v(2, 2, 1), v(2, -1, -2), v(-1, 2, -2)].map(|edge| edge / n(4)),
        ),
    ];
    for (level, primitives) in [(FixedLevel::default(), Vec::new()), mixed()] {
        for layers in [0, MESH, TERRAIN, BOX, MESH | TERRAIN, ALL] {
            let candidates: Vec<_> = primitives
                .iter()
                .filter(|(_, layer, _)| layer & layers != 0)
                .map(|&(id, _, shape)| (id, shape))
                .collect();
            let mut ray_answers = Vec::new();
            check_rays(&level, layers, &candidates, &mut ray_answers);
            for mover in queries {
                for shift in [0, -4, -7] {
                    check_overlaps(
                        &level,
                        layers,
                        &candidates,
                        mover.translated(v(0, shift, 0)),
                    );
                }
                check_sweeps(&level, layers, &candidates, mover);
            }
            check_overlaps(&level, layers, &candidates, sphere(v(0, -2, 0), n(5)));
        }
    }
}

fn check_rays(
    level: &FixedLevel,
    layers: u64,
    primitives: &[(PrimitiveId, Shape)],
    answers: &mut Vec<FixedHit<thrum_sim3d::RayHit>>,
) {
    let start = v(0, 7, 0);
    let motion = v(0, -15, 0);
    let mut expected: Vec<_> = primitives
        .iter()
        .filter_map(|&(id, shape)| {
            ray(start, motion, shape)
                .expect("valid collision fixture")
                .map(|hit| FixedHit { id, hit })
        })
        .collect();
    expected.sort_by(|a, b| {
        a.hit
            .fraction
            .partial_cmp(&b.hit.fraction)
            .expect("valid collision fixture")
            .then(a.id.cmp(&b.id))
    });
    for (mode, expected) in [
        (RayMode::All, expected.as_slice()),
        (RayMode::First, &expected[..expected.len().min(1)]),
    ] {
        level
            .ray(start, motion, layers, mode, answers)
            .expect("valid collision fixture");
        assert!(
            answers
                .iter()
                .copied()
                .map(ray_words)
                .eq(expected.iter().copied().map(ray_words)),
            "{layers:#x} {mode:?}: {answers:?} != {expected:?}"
        );
    }
}

fn check_overlaps(
    level: &FixedLevel,
    layers: u64,
    primitives: &[(PrimitiveId, Shape)],
    mover: Shape,
) {
    let mut expected = Vec::new();
    for &(id, shape) in primitives {
        if overlap(mover, shape).expect("valid collision fixture") {
            let offset = centroid(shape) - centroid(mover);
            expected.push((offset.dot(offset), id));
        }
    }
    expected.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .expect("valid collision fixture")
            .then(a.1.cmp(&b.1))
    });
    let mut actual = Vec::new();
    level
        .overlap(mover, layers, &mut actual)
        .expect("valid collision fixture");
    assert!(
        actual
            .iter()
            .map(|entry| (entry.distance_squared.to_bits(), entry.id))
            .eq(expected
                .iter()
                .map(|&(distance, id)| (distance.to_bits(), id))),
        "{layers:#x} {mover:?}: {actual:?} != {expected:?}"
    );
}

fn check_sweeps(
    level: &FixedLevel,
    layers: u64,
    primitives: &[(PrimitiveId, Shape)],
    mover: Shape,
) {
    let motion = v(0, -9, 0);
    let gap = SweepGap::Tolerance;
    let mut expected: Vec<_> = primitives
        .iter()
        .filter_map(|&(id, shape)| {
            sweep(mover, motion, shape, gap)
                .expect("valid collision fixture")
                .map(|hit| FixedHit { id, hit })
        })
        .collect();
    expected.sort_by(|a, b| {
        a.hit
            .fraction
            .partial_cmp(&b.hit.fraction)
            .expect("valid collision fixture")
            .then(a.id.cmp(&b.id))
    });
    let initial = expected
        .iter()
        .take_while(|entry| entry.hit.fraction == Number::ZERO)
        .count();
    if layers == ALL && !primitives.is_empty() {
        assert_eq!(
            initial, 4,
            "both mesh pieces and both triangles begin in contact"
        );
        assert!(expected.len() > initial + 1, "more than one later hit");
    }
    let mut actual = Vec::new();
    for (mode, length) in [
        (SweepMode::All, expected.len()),
        (SweepMode::First, 1),
        (SweepMode::FirstAlongPath, initial + 1),
    ] {
        level
            .sweep(mover, motion, layers, gap, mode, &mut actual)
            .expect("valid collision fixture");
        let expected = &expected[..expected.len().min(length)];
        assert!(
            actual
                .iter()
                .copied()
                .map(sweep_words)
                .eq(expected.iter().copied().map(sweep_words)),
            "{layers:#x} {mover:?} {mode:?}: {actual:?} != {expected:?}"
        );
    }
}

fn centroid(shape: Shape) -> Vector3 {
    match shape {
        Shape::Sphere { center, .. }
        | Shape::Cuboid { center, .. }
        | Shape::Hull { center, .. } => center,
        Shape::Capsule { ends, .. } => (ends[0] + ends[1]) / n(2),
        Shape::Triangle { corners } => (corners[0] + corners[1] + corners[2]) / n(3),
    }
}

#[test]
fn surfaces_are_two_sided_and_only_boxes_are_solid() {
    let (level, _) = mixed();
    let mut overlaps = Vec::new();
    for (layers, y) in [(MESH, 1), (TERRAIN, -3), (BOX, -5)] {
        level
            .overlap(sphere(v(0, y, 0), n(0)), layers, &mut overlaps)
            .expect("valid collision fixture");
        assert_eq!(overlaps.len(), usize::from(layers == BOX));
    }
    let mut rays = Vec::new();
    for (layers, y) in [(MESH, 2), (TERRAIN, -2)] {
        for side in [-1, 1] {
            level
                .ray(
                    v(0, y + 2 * side, 0),
                    v(0, -4 * side, 0),
                    layers,
                    RayMode::First,
                    &mut rays,
                )
                .expect("valid collision fixture");
            assert_eq!(rays.len(), 1);
            assert_eq!(rays[0].hit.point, v(0, y, 0));
            assert_eq!(rays[0].hit.normal, v(0, side, 0));
        }
    }
}
