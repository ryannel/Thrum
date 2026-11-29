use thrum_core::profile::Number;
use thrum_sim3d::{
    DOMAIN_BOUND, FixedLevel, Heightfield, MeshPlacement, MeshSource, PieceBuilder, RayMode,
    Vector3,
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
