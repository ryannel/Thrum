use thrum_sim3d::{
    FixedLevel, Heightfield, MeshPlacement, MeshSource, PieceBuilder, QueryError, RayMode,
    SourceError,
};

use crate::{
    cases::{n, v},
    fixed_support::ray_words,
};

// Hand-written little-endian packets: counts/version as integers and all
// other non-index words as binary32. No acceleration structure data.
const MESH: &[u8] = &[
    1, 0, 0, 0, 3, 0, 0, 0, 1, 0, 0, 0, // header
    0, 0, 0, 0, 0, 0, 0, 128, 0, 0, 0, 0, // (0, -0, 0)
    0, 0, 0, 64, 0, 0, 0, 0, 0, 0, 0, 0, // (2, 0, 0)
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 64, // (0, 0, 2)
    0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, // triangle
];

const GRID: &[u8] = &[
    1, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, // version, width, depth
    0, 0, 0, 64, // spacing 2
    0, 0, 128, 63, 0, 0, 0, 64, 0, 0, 128, 64, // origin (1, 2, 4)
    0, 0, 0, 0, 0, 0, 128, 63, 0, 0, 0, 64, 0, 0, 128, 64, // heights 0, 1, 2, 4
];

#[test]
fn hand_authored_packets_round_trip_and_build_the_same_pieces() {
    let mesh = MeshSource::decode(MESH).expect("valid collision fixture");
    let grid = Heightfield::decode(GRID).expect("valid collision fixture");
    assert_eq!(mesh.encode(), MESH);
    assert_eq!(grid.encode(), GRID);
    let hand_mesh = MeshSource::new(vec![v(0, 0, 0), v(2, 0, 0), v(0, 0, 2)], vec![[0, 1, 2]])
        .expect("valid collision fixture");
    let hand_grid = Heightfield::new(2, 2, n(2), v(1, 2, 4), [0, 1, 2, 4].map(n).to_vec())
        .expect("valid collision fixture");
    assert!(grid.triangles().eq(hand_grid.triangles()));
    assert_eq!(
        grid.triangles().collect::<Vec<_>>(),
        [
            [v(1, 2, 4), v(1, 4, 6), v(3, 6, 6)],
            [v(1, 2, 4), v(3, 6, 6), v(3, 3, 4)]
        ]
    );

    let mut builder = PieceBuilder::default();
    let placement = MeshPlacement {
        origin: v(2, 5, 5),
        axes: [v(0, 0, 2), v(0, 1, 0), v(-2, 0, 0)],
    };
    let decoded = FixedLevel::assemble(&[
        builder
            .mesh(0, &mesh, placement)
            .expect("valid collision fixture"),
        builder
            .heightfield(1, grid)
            .expect("valid collision fixture"),
    ]);
    let hand = FixedLevel::assemble(&[
        builder
            .mesh(0, &hand_mesh, placement)
            .expect("valid collision fixture"),
        builder
            .heightfield(1, hand_grid)
            .expect("valid collision fixture"),
    ]);
    for (layers, start, count) in [(1, v(1, 10, 6), 1), (2, v(2, 10, 5), 2)] {
        let mut decoded_hits = Vec::new();
        let mut hand_hits = Vec::new();
        let motion = v(0, -10, 0);
        decoded
            .ray(start, motion, layers, RayMode::All, &mut decoded_hits)
            .expect("valid collision fixture");
        hand.ray(start, motion, layers, RayMode::All, &mut hand_hits)
            .expect("valid collision fixture");
        assert_eq!(hand_hits.len(), count);
        assert!(
            decoded_hits
                .into_iter()
                .map(ray_words)
                .eq(hand_hits.into_iter().map(ray_words))
        );
    }
}

#[test]
fn rejects_wrong_version_truncated_nonfinite_and_outside_payloads() {
    let mesh: fn(&[u8]) -> _ = |bytes| MeshSource::decode(bytes).err();
    let grid: fn(&[u8]) -> _ = |bytes| Heightfield::decode(bytes).err();
    for (bytes, decode, sample) in [(MESH, mesh, 12), (GRID, grid, 28)] {
        assert_eq!(decode(&edited(bytes, 0, 2)), Some(SourceError::Version(2)));
        for end in 0..bytes.len() {
            assert_eq!(
                decode(&bytes[..end]),
                Some(SourceError::Truncated),
                "length {end}"
            );
        }
        assert_eq!(
            decode(&edited(bytes, sample, 0x7fc0_0001)),
            Some(SourceError::Geometry(QueryError::NonFinite)),
        );
        assert_eq!(
            decode(&edited(bytes, sample, n(32_769).to_bits())),
            Some(SourceError::Geometry(QueryError::OutsideDomain)),
        );
        let mut trailing = bytes.to_vec();
        trailing.push(0);
        assert_eq!(decode(&trailing), Some(SourceError::TrailingBytes));
    }
    assert_eq!(
        mesh(&edited(MESH, 56, 3)),
        Some(SourceError::CornerIndex(3))
    );
    assert_eq!(grid(&edited(GRID, 4, 1)), Some(SourceError::Layout));
}

fn edited(bytes: &[u8], offset: usize, word: u32) -> Vec<u8> {
    let mut packet = bytes.to_vec();
    packet[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
    packet
}

#[test]
fn grid_checks_unrounded_horizontal_and_vertical_extents() {
    let bound = n(32_768);
    let step = n(1) / n(2048);
    let outside = Some(SourceError::Geometry(QueryError::OutsideDomain));
    for (origin_x, origin_y, origin_z, spacing, height, expected) in [
        (bound - n(1), n(0), n(0), n(1), n(0), None),
        (bound - n(1), n(0), n(0), n(1) + step, n(0), outside),
        (n(0), n(0), bound - n(1), n(1) + step, n(0), outside),
        (n(0), bound, n(0), n(1), step, outside),
        (n(0), -bound, n(0), n(1), -step, outside),
        (n(0), -bound, n(0), n(1), n(0), None),
    ] {
        let origin = thrum_sim3d::Vector3::new(origin_x, origin_y, origin_z);
        let packet: Vec<_> = [
            1,
            2,
            2,
            spacing.to_bits(),
            origin_x.to_bits(),
            origin_y.to_bits(),
            origin_z.to_bits(),
            0,
            0,
            0,
            height.to_bits(),
        ]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
        let field = Heightfield::new(2, 2, spacing, origin, vec![n(0), n(0), n(0), height]);
        assert_eq!(field.err(), expected);
        assert_eq!(Heightfield::decode(&packet).err(), expected);
    }
}
