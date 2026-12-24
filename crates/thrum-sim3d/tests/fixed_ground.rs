use std::sync::Arc;

use thrum_core::profile::Number;
use thrum_sim3d::{
    DOMAIN_BOUND, FixedLevel, HeightTiles, Heightfield, MeshPlacement, MeshSource, PieceBuilder,
    RayMode, Shape, TILE_CELLS, Vector3, ray,
};

use crate::{
    cases::{n, ratio, v},
    fixed_support::piece,
};

#[test]
fn export_follows_x_then_z_cells_and_the_declared_diagonal() {
    let grid = Heightfield::new(3, 2, n(2), v(4, -1, 6), (0..6).map(n).collect())
        .expect("valid collision fixture");
    let [a, b, c, d, e, f] = [
        v(4, -1, 6),
        v(6, 0, 6),
        v(8, 1, 6),
        v(4, 2, 8),
        v(6, 3, 8),
        v(8, 4, 8),
    ];
    assert_eq!(
        grid.triangles().collect::<Vec<_>>(),
        [[a, d, e], [a, e, b], [b, e, f], [b, f, c]]
    );
    let terrain = PieceBuilder::default()
        .heightfield(0, grid)
        .expect("valid collision fixture");
    let level = FixedLevel::assemble(&[terrain]);

    // The neighbouring cells share x=6 and both contain this point.
    let hits = downward(&level, n(6), n(7), 1);
    assert_eq!(hits, vec![(Some(1), ratio(3, 2)), (Some(2), ratio(3, 2))]);
}

#[test]
fn ground_height_equals_downward_ray_on_both_halves_and_inclusive_edges() {
    let grid = Heightfield::new(2, 2, n(1), Vector3::ZERO, vec![n(0), n(0), n(0), n(4)])
        .expect("valid collision fixture");
    let mut builder = PieceBuilder::default();
    let terrain = builder
        .heightfield(0, grid)
        .expect("valid collision fixture");
    let floor = FixedLevel::assemble(std::slice::from_ref(&terrain));
    let probes = [
        (ratio(1, 4), ratio(3, 4), Some((0, n(1)))),
        (ratio(3, 4), ratio(1, 2), Some((1, n(2)))),
        (ratio(1, 2), ratio(1, 2), Some((0, n(2)))),
        (n(0), ratio(1, 2), Some((0, n(0)))),
        (n(1), ratio(1, 2), Some((1, n(2)))),
        (ratio(1, 2), n(0), Some((1, n(0)))),
        (ratio(1, 2), n(1), Some((0, n(2)))),
        (n(1), n(1), Some((0, n(4)))),
        (ratio(5, 4), ratio(1, 2), None),
    ];
    for (x, z, expected) in probes {
        let first = downward(&floor, x, z, 1).first().copied();
        assert_eq!(first, expected.map(|(id, y)| (Some(id), y)));
    }

    let source = MeshSource::new(vec![v(-2, 0, -2), v(2, 0, -2), v(0, 0, 2)], vec![[0, 1, 2]])
        .expect("valid collision fixture");
    let mesh = builder
        .mesh(
            1,
            &source,
            MeshPlacement {
                origin: v(0, 7, 0),
                axes: [v(0, 0, 2), v(0, 1, 0), v(-2, 0, 0)],
            },
        )
        .expect("valid collision fixture");
    let solid = piece(&mut builder, 63, crate::cases::cube(v(0, 9, 0), n(1)));
    let level = FixedLevel::assemble(&[terrain, mesh, solid]);
    let x = ratio(1, 4);
    let z = ratio(3, 4);
    for (layers, expected) in [
        (0, None),
        (1, Some(n(1))),
        (2, Some(n(7))),
        (3, Some(n(7))),
        (1 << 63, Some(n(10))),
        ((1 << 63) | 1, Some(n(10))),
        (u64::MAX, Some(n(10))),
    ] {
        assert_eq!(
            downward(&level, x, z, layers).first().map(|entry| entry.1),
            expected
        );
    }
}

fn downward(level: &FixedLevel, x: Number, z: Number, layers: u64) -> Vec<(Option<usize>, Number)> {
    let mut hits = Vec::new();
    let start = Vector3::new(x, n(DOMAIN_BOUND), z);
    let motion = v(0, -2 * DOMAIN_BOUND, 0);
    level
        .ray(start, motion, layers, RayMode::All, &mut hits)
        .expect("valid collision fixture");
    assert_eq!(
        level
            .ground_height(x, z, layers)
            .expect("valid collision fixture")
            .map(Number::to_bits),
        hits.first().map(|entry| entry.hit.point.y.to_bits()),
        "ground at ({x:?}, {z:?}) on {layers:#x}"
    );
    hits.into_iter()
        .map(|entry| (entry.id.triangle, entry.hit.point.y))
        .collect()
}

#[test]
fn downward_casts_respect_the_closed_footprint_of_a_tilted_box() {
    let grid = Heightfield::new(2, 2, n(16), v(-8, -10, -8), vec![n(0); 4]).expect("valid terrain");
    let mut builder = PieceBuilder::default();
    let terrain = builder.heightfield(0, grid).expect("valid terrain layer");
    let half_edges = [v(1, 1, 0), v(-1, 1, 0), v(0, 0, 1)];
    let center = v(0, 3, 0);
    let ledge = builder
        .solid_box(1, center, half_edges)
        .expect("valid ledge");
    let level = FixedLevel::assemble(&[terrain, ledge]);

    for sign in [-1, 1] {
        for offset in [-4, 0, 1, 2, 4] {
            let delta = ratio(offset, 2048);
            let x = n(sign) * (n(2) + delta);
            let box_height = (offset <= 0).then_some(n(3) - delta);
            assert_eq!(
                level.ground_height(x, n(0), 2).expect("valid probe"),
                box_height
            );
            let expected = box_height.unwrap_or(n(-10));
            assert_eq!(
                downward(&level, x, n(0), 3).first().map(|hit| hit.1),
                Some(expected)
            );

            for (top, motion) in [(8, -32), (DOMAIN_BOUND, -2 * DOMAIN_BOUND)] {
                let start = Vector3::new(x, n(top), n(0));
                let displacement = v(0, motion, 0);
                let ledge = Shape::Cuboid { center, half_edges };
                assert_eq!(
                    ray(start, displacement, ledge)
                        .expect("valid ray")
                        .map(|hit| hit.point.y),
                    box_height
                );
                let mut hits = Vec::new();
                level
                    .ray(start, displacement, 3, RayMode::First, &mut hits)
                    .expect("valid ray");
                assert_eq!(hits[0].hit.point.y, expected);
                assert_eq!(hits[0].id.piece, usize::from(box_height.is_some()));
            }
        }
    }
}

#[test]
fn steep_box_face_matches_its_mesh_and_beats_lower_terrain() {
    let mut builder = PieceBuilder::default();
    let half_edges = [v(4, 8192, 0), v(8192, -4, 0), v(0, 0, 16)];
    let solid = builder
        .solid_box(0, v(8192, 0, 0), half_edges)
        .expect("valid steep box");
    let face = MeshSource::new(
        vec![
            v(-4, -8188, -16),
            v(4, 8196, -16),
            v(4, 8196, 16),
            v(-4, -8188, 16),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    )
    .expect("valid face");
    let mesh = builder
        .mesh(1, &face, MeshPlacement::IDENTITY)
        .expect("valid face piece");
    let grid = Heightfield::new(
        2,
        2,
        n(2),
        Vector3::new(n(-1), ratio(17, 4), n(-1)),
        vec![n(0); 4],
    )
    .expect("valid terrain");
    let terrain = builder.heightfield(2, grid).expect("valid terrain piece");
    let level = FixedLevel::assemble(&[solid, mesh, terrain]);

    for x in [
        n(0),
        ratio(1, 4096),
        ratio(1, 2048),
        ratio(1, 1024),
        ratio(513, 4096),
    ] {
        let expected = n(4) + n(2048) * x;
        for (layers, expected) in [
            (1, expected),
            (2, expected),
            (5, expected.max(ratio(17, 4))),
        ] {
            assert_eq!(
                downward(&level, x, n(0), layers).first().map(|hit| hit.1),
                Some(expected),
                "{x:?} {layers}"
            );
        }
    }
}

#[test]
fn tilted_flat_box_keeps_its_closed_edges_above_terrain() {
    let a = v(1, 2, 3);
    let b = v(2, -1, 0);
    let mut builder = PieceBuilder::default();
    let flat = builder
        .solid_box(0, Vector3::ZERO, [a, b, Vector3::ZERO])
        .expect("valid flat cuboid");
    let source = MeshSource::new(
        vec![a + b, a - b, -a - b, -a + b],
        vec![[0, 1, 2], [0, 2, 3]],
    )
    .expect("valid mesh");
    let mesh = builder
        .mesh(1, &source, MeshPlacement::IDENTITY)
        .expect("valid mesh piece");
    let terrain = builder
        .heightfield(
            2,
            Heightfield::new(2, 2, n(10), v(-5, -10, -5), vec![n(0); 4]).expect("valid grid"),
        )
        .expect("valid terrain");
    let level = FixedLevel::assemble(&[flat, mesh, terrain]);

    for (x, z, top) in [
        (a.x, a.z, Some(a.y)),
        ((a + b).x, (a + b).z, Some((a + b).y)),
        ((a - b).x, (a - b).z, Some((a - b).y)),
        (-a.x, -a.z, Some(-a.y)),
        (ratio(1, 2), ratio(3, 2), Some(n(1))),
        (n(0), n(0), Some(n(0))),
        (n(3) + ratio(1, 2048), n(3), None),
        (n(1), n(3) + ratio(1, 2048), None),
    ] {
        for (layers, expected) in [
            (1, top),
            (2, top),
            (4, Some(n(-10))),
            (5, top.or(Some(n(-10)))),
        ] {
            assert_eq!(
                downward(&level, x, z, layers).first().map(|hit| hit.1),
                expected
            );
        }
        let mut hits = Vec::new();
        level
            .ray(
                Vector3::new(x, n(16), z),
                v(0, -32, 0),
                5,
                RayMode::First,
                &mut hits,
            )
            .expect("valid short ray");
        let (piece, y) = top.map_or((2, n(-10)), |y| (0, y));
        assert_eq!((hits[0].id.piece, hits[0].hit.point.y), (piece, y));
    }
}

#[test]
fn flat_box_rays_distinguish_in_plane_entry_from_parallel_misses() {
    let a = v(1, 2, 3);
    let b = v(2, -1, 0);
    for center in [Vector3::ZERO, v(32720, -32720, 32720)] {
        let box_shape = Shape::Cuboid {
            center,
            half_edges: [a, Vector3::ZERO, b],
        };
        for (offset, motion, expected) in [
            (a / n(2), Vector3::ZERO, Some(n(0))),
            (a + b, Vector3::ZERO, Some(n(0))),
            (a * n(2), Vector3::ZERO, None),
            (v(0, 1, 0), Vector3::ZERO, None),
            (a * n(2), -a * n(2), Some(ratio(1, 2))),
            (a * n(2) + b, -a * n(2), Some(ratio(1, 2))),
            (a * n(2) + b * n(2), -a * n(2), None),
            (a * n(2) + v(0, 1, 0), -a * n(2), None),
            (a + b + v(0, 1, 0), v(0, -2, 0), Some(ratio(1, 2))),
            (a + b - v(0, 1, 0), v(0, 2, 0), Some(ratio(1, 2))),
            (a + v(0, 1, 0), v(0, -1, 0), Some(n(1))),
            (
                a + v(0, 1, 0),
                Vector3::new(n(0), ratio(-63, 64), n(0)),
                Some(n(1)),
            ),
            (
                a + v(0, 1, 0),
                Vector3::new(n(0), ratio(-31, 32), n(0)),
                None,
            ),
        ] {
            let hit = ray(center + offset, motion, box_shape).expect("valid flat box ray");
            assert_eq!(
                hit.map(|hit| hit.fraction),
                expected,
                "{center:?}, {offset:?}, {motion:?}"
            );
            if let Some(hit) = hit {
                assert_eq!(hit.depth, n(0));
                assert_eq!(hit.point, center + offset + motion * hit.fraction);
            }
        }
    }
}

#[test]
fn solid_box_keeps_its_closed_edge_after_a_long_cast_or_nonuniform_scale() {
    let slope = ratio(1, 5);
    let scaled = v(10, 7, 0) / n(10);
    let cases = [
        (
            Vector3::new(-slope, n(1), n(0)),
            Vector3::new(n(1), slope, n(0)),
            Vector3::new(-slope, n(1), n(0)),
            n(1),
            slope,
        ),
        (Vector3::ZERO, scaled, v(-7, 10, 0), n(8), scaled.y - n(10)),
    ];

    for (center, a, b, edge_x, edge_y) in cases {
        let c = v(0, 0, 1);
        let mut builder = PieceBuilder::default();
        let solid = builder
            .solid_box(0, center, [a, b, c])
            .expect("valid solid box");
        let edge = Vector3::new(edge_x, edge_y, n(0));
        let inside = center + a + b;
        let source = MeshSource::new(
            vec![edge - c, edge + c, inside + c, inside - c],
            vec![[0, 1, 2], [0, 2, 3]],
        )
        .expect("valid face");
        let mesh = builder
            .mesh(1, &source, MeshPlacement::IDENTITY)
            .expect("valid mesh piece");
        let terrain = builder
            .heightfield(
                2,
                Heightfield::new(2, 2, n(32), v(-16, -24, -16), vec![n(0); 4]).expect("valid grid"),
            )
            .expect("valid terrain");
        let level = FixedLevel::assemble(&[solid, mesh, terrain]);

        for z in [n(-1), n(0), n(1)] {
            for (x, hits_box) in [
                (edge_x - ratio(1, 1024), true),
                (edge_x, true),
                (edge_x + edge_x * ratio(1, 1 << 23), false),
                (edge_x + ratio(1, 1024), false),
            ] {
                let box_height = downward(&level, x, z, 1).first().map(|hit| hit.1);
                let face_height = downward(&level, x, z, 2).first().map(|hit| hit.1);
                assert_eq!(box_height.is_some(), hits_box, "{center:?} {x:?} {z:?}");
                assert_eq!(face_height.is_some(), hits_box, "{center:?} {x:?} {z:?}");
                assert_eq!(
                    downward(&level, x, z, 5).first().map(|hit| hit.1),
                    box_height.or(Some(n(-24)))
                );
                if let (Some(solid), Some(face)) = (box_height, face_height) {
                    assert!((solid - face).abs() <= ratio(1, 256), "{solid:?} {face:?}");
                }
                let start = Vector3::new(x, n(8), z);
                let motion = v(0, -32, 0);
                let pair = ray(
                    start,
                    motion,
                    Shape::Cuboid {
                        center,
                        half_edges: [a, b, c],
                    },
                )
                .expect("valid pair ray");
                assert_eq!(pair.is_some(), hits_box);
                let mut hits = Vec::new();
                level
                    .ray(start, motion, 5, RayMode::First, &mut hits)
                    .expect("valid short ray");
                if let Some(pair) = pair {
                    assert_eq!(hits[0].id.piece, 0);
                    assert_eq!(hits[0].hit, pair);
                    if x == edge_x {
                        assert!((pair.point.y - edge_y).abs() <= ratio(1, 1 << 18));
                    }
                } else {
                    assert_eq!(hits[0].id.piece, 2);
                    assert_eq!(hits[0].hit.point.y, n(-24));
                }
            }
        }
    }
}

#[test]
fn oblique_solid_box_ray_meets_a_closed_corner_in_either_direction() {
    let [a, b, c] = [v(1, 2, 2), v(2, 1, -2), v(-2, 2, -1)];
    let direction = -a + b + c;
    for center in [Vector3::ZERO, v(32704, -32704, 32704)] {
        let corner = center + a + b + c;
        for half_edges in [[a, b, c], [c, b, a], [-b, a, c]] {
            let shape = Shape::Cuboid { center, half_edges };
            for motion in [direction, -direction] {
                let hit = ray(corner - motion, motion * n(2), shape)
                    .expect("valid oblique ray")
                    .expect("closed corner hit");
                assert_eq!(hit.fraction, ratio(1, 2));
                assert_eq!(hit.point, corner);
                assert_eq!(hit.depth, n(0));

                let outside = corner - motion + b * ratio(1, 512);
                assert_eq!(ray(outside, motion * n(2), shape), Ok(None));
            }
            let at_corner = ray(corner, Vector3::ZERO, shape)
                .expect("valid stationary ray")
                .expect("closed corner hit");
            assert_eq!(at_corner.fraction, n(0));
            assert_eq!(at_corner.point, corner);
            assert_eq!(at_corner.depth, n(0));
        }
    }
}

/// Heights of a rolling square of 130 by 130 cells, made 64 cells at a time.
struct Rolling(Vec<Vec<Number>>);

fn rolling(x: i32, z: i32) -> Number {
    let (x, z) = (x.min(130), z.min(130));
    n((x * 7 + z * 13) % 11 + (x * z) % 5) / n(4)
}

impl Rolling {
    fn new() -> Self {
        let tile = |at: i32| {
            let (x, z) = (at % 3 * TILE_CELLS, at / 3 * TILE_CELLS);
            (0..65)
                .flat_map(|row| (0..65).map(move |column| rolling(x + column, z + row)))
                .collect()
        };
        Self((0..9).map(tile).collect())
    }
}

impl HeightTiles for Rolling {
    fn heights(&self, x: i32, z: i32) -> &[Number] {
        &self.0[usize::try_from(z * 3 + x).expect("a tile of the field")]
    }

    fn range(&self, x: i32, z: i32) -> [Number; 2] {
        let heights = self.heights(x, z).iter();
        heights.fold([n(99), n(-99)], |[low, high], &height| {
            [low.min(height), high.max(height)]
        })
    }
}

#[test]
fn ground_made_by_tiles_answers_as_ground_held_whole_does() {
    let heights = (0..131).flat_map(|z| (0..131).map(move |x| rolling(x, z)));
    let origin = v(-65, 2, -65);
    let whole = Heightfield::new(131, 131, n(1), origin, heights.collect()).expect("a grid");
    let range = [n(-40), n(40)];
    let tiled = Heightfield::tiled(131, 131, n(1), origin, Arc::new(Rolling::new()), range)
        .expect("the same grid by tiles");
    assert_eq!(whole.encode(), tiled.encode());
    let level = |grid| {
        let piece = PieceBuilder::default()
            .heightfield(0, grid)
            .expect("a piece");
        FixedLevel::assemble(&[piece])
    };
    let (whole, tiled) = (level(whole), level(tiled));
    let mut met = 0;
    for at in 0..60 {
        let (x, z) = (
            n(at * 17 % 130 - 64) + n(1) / n(3),
            n(at * 29 % 130 - 64) + n(1) / n(5),
        );
        let height = whole.ground_height(x, z, 1).expect("a point");
        assert_eq!(height, tiled.ground_height(x, z, 1).expect("a point"));
        let (start, motion) = (Vector3::new(x, n(5), z), v(at - 30, -2, 25 - at));
        let [mut a, mut b] = [Vec::new(), Vec::new()];
        whole
            .ray(start, motion, 1, RayMode::All, &mut a)
            .expect("a ray");
        tiled
            .ray(start, motion, 1, RayMode::All, &mut b)
            .expect("a ray");
        assert_eq!(a, b);
        met += a.len();
    }
    assert!(met > 60, "{met}");
}
