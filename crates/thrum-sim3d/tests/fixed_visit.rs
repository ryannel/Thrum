//! The read-only visitor navigation builds its tiles from.

use thrum_core::profile::Number;
use thrum_sim3d::{
    DOMAIN_BOUND, FixedLevel, FixedPrimitive, Heightfield, MeshPlacement, MeshSource, Piece,
    PieceBuilder, PrimitiveId, SweepGap, Vector3,
};

use crate::cases::{n, ratio, v};

const MESH_LAYER: u8 = 0;
const TERRAIN_LAYER: u8 = 1;
const BOX_LAYER: u8 = 2;
const OTHER_BOX_LAYER: u8 = 5;

fn level() -> (FixedLevel, Vec<Piece>) {
    let mut builder = PieceBuilder::default();
    // A ramp of four triangles, turned a quarter about y and scaled by two.
    let source = MeshSource::new(
        vec![
            v(0, 0, 0),
            v(2, 0, 0),
            v(2, 1, 2),
            v(0, 1, 2),
            v(4, 0, 0),
            v(4, 2, 2),
        ],
        vec![[0, 1, 2], [0, 2, 3], [1, 4, 5], [1, 5, 2]],
    )
    .expect("valid ramp");
    let mesh = builder
        .mesh(
            MESH_LAYER,
            &source,
            MeshPlacement {
                origin: v(-6, 1, 3),
                axes: [v(0, 0, -2), v(0, 2, 0), v(2, 0, 0)],
            },
        )
        .expect("valid placement");
    let heights = (0..36)
        .map(|i| ratio((i * 7) % 11 - 5, 4))
        .collect::<Vec<_>>();
    let terrain = builder
        .heightfield(
            TERRAIN_LAYER,
            Heightfield::new(6, 6, n(2), v(-4, 0, -4), heights).expect("valid grid"),
        )
        .expect("valid layer");
    let half = |x, y, z| [v(x, 0, 0), v(0, y, 0), v(0, 0, z)];
    let near_box = builder
        .solid_box(BOX_LAYER, v(3, 1, 3), half(1, 1, 1))
        .expect("valid box");
    let turned = builder
        .solid_box(
            OTHER_BOX_LAYER,
            v(-1, 2, 1),
            [
                Vector3::new(ratio(3, 5), Number::ZERO, ratio(4, 5)),
                v(0, 1, 0),
                Vector3::new(ratio(-4, 5), Number::ZERO, ratio(3, 5)),
            ],
        )
        .expect("valid box");
    let pieces = vec![mesh, terrain, near_box, turned];
    (FixedLevel::assemble(&pieces), pieces)
}

fn all_layers() -> u64 {
    (1 << MESH_LAYER) | (1 << TERRAIN_LAYER) | (1 << BOX_LAYER) | (1 << OTHER_BOX_LAYER)
}

fn bounds(primitive: FixedPrimitive) -> (Vector3, Vector3) {
    let corners: Vec<Vector3> = match primitive {
        FixedPrimitive::Triangle(corners) => corners.to_vec(),
        FixedPrimitive::TerrainCell(corners) => corners.to_vec(),
        FixedPrimitive::Box { center, half_edges } => {
            let extent = half_edges.iter().fold(Vector3::ZERO, |sum, edge| {
                sum + Vector3::new(edge.x.abs(), edge.y.abs(), edge.z.abs())
            });
            vec![center - extent, center + extent]
        }
    };
    corners
        .iter()
        .skip(1)
        .fold((corners[0], corners[0]), |(low, high), c| {
            (
                Vector3::new(low.x.min(c.x), low.y.min(c.y), low.z.min(c.z)),
                Vector3::new(high.x.max(c.x), high.y.max(c.y), high.z.max(c.z)),
            )
        })
}

fn reaches((low, high): (Vector3, Vector3), min: Vector3, max: Vector3) -> bool {
    low.x <= max.x
        && high.x >= min.x
        && low.y <= max.y
        && high.y >= min.y
        && low.z <= max.z
        && high.z >= min.z
}

fn visit(
    level: &FixedLevel,
    min: Vector3,
    max: Vector3,
    layers: u64,
) -> Vec<(PrimitiveId, FixedPrimitive)> {
    let mut out = Vec::new();
    level.visit_primitives(min, max, layers, |id, primitive| out.push((id, primitive)));
    out
}

fn everything(level: &FixedLevel) -> Vec<(PrimitiveId, FixedPrimitive)> {
    let bound = n(DOMAIN_BOUND);
    visit(
        level,
        Vector3::new(-bound, -bound, -bound),
        Vector3::new(bound, bound, bound),
        all_layers(),
    )
}

fn sorted(mut list: Vec<(PrimitiveId, FixedPrimitive)>) -> Vec<(PrimitiveId, FixedPrimitive)> {
    list.sort_by_key(|(id, _)| *id);
    list
}

#[test]
fn every_primitive_reaching_the_box_once_in_a_fixed_order() {
    let (level, pieces) = level();
    let all = everything(&level);
    // Four triangles, 25 terrain cells and two boxes.
    assert_eq!(all.len(), 4 + 25 + 2);
    let mut ids: Vec<_> = all.iter().map(|(id, _)| *id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), all.len(), "a primitive was given twice");

    let layer_of = |id: PrimitiveId| pieces[id.piece].layer();
    let boxes = [
        (v(-3, -1, -3), v(3, 3, 3)),
        (v(-8, 0, -1), v(-5, 4, 6)),
        (v(1, -2, 1), v(2, 2, 2)),
        (v(-1, 1, -1), v(0, 3, 0)),
        (v(4, 0, 4), v(5, 1, 5)),
        (v(-20, -20, -20), v(-10, -10, -10)),
    ];
    for (min, max) in boxes {
        for layers in [all_layers(), 1 << TERRAIN_LAYER, (1 << BOX_LAYER) | 1, 0] {
            let given = visit(&level, min, max, layers);
            assert_eq!(given, visit(&level, min, max, layers), "order changed");
            let expected: Vec<_> = all
                .iter()
                .copied()
                .filter(|&(id, primitive)| {
                    layers & (1 << layer_of(id)) != 0 && reaches(bounds(primitive), min, max)
                })
                .collect();
            assert_eq!(
                sorted(given),
                sorted(expected),
                "{min:?} {max:?} {layers:b}"
            );
        }
    }
}

#[test]
fn bounds_just_outside_by_less_than_the_sweep_tolerance_are_not_given() {
    let (level, _) = level();
    let gap = SweepGap::Tolerance.units() / n(2);
    let lift = Vector3::new(Number::ZERO, gap, Number::ZERO);
    for (id, primitive) in everything(&level) {
        let (low, high) = bounds(primitive);
        let along_x = Vector3::new(gap, Number::ZERO, Number::ZERO);
        let along_z = Vector3::new(Number::ZERO, Number::ZERO, gap);
        let mut misses = vec![
            // Beyond the high x face, the low z face, and the high y face.
            (
                Vector3::new(high.x, low.y, low.z) + along_x,
                high + along_x + along_x,
            ),
            (
                low - along_z - along_z,
                Vector3::new(high.x, high.y, low.z) - along_z,
            ),
        ];
        match primitive {
            FixedPrimitive::TerrainCell(_) => {
                // Over and under the cell, inside its ground square.
                misses.push((
                    Vector3::new(low.x, high.y, low.z) + lift,
                    Vector3::new(high.x, high.y, high.z) + lift + lift,
                ));
                misses.push((
                    Vector3::new(low.x, low.y, low.z) - lift - lift,
                    Vector3::new(high.x, low.y, high.z) - lift,
                ));
            }
            _ => misses.push((
                Vector3::new(low.x, high.y, low.z) + lift,
                high + lift + lift,
            )),
        }
        for (min, max) in misses {
            assert!(
                visit(&level, min, max, all_layers())
                    .iter()
                    .all(|(given, _)| *given != id),
                "{id:?} given for {min:?}..{max:?}"
            );
        }
        // A face that touches is reached.
        assert!(
            visit(&level, high, high + lift, all_layers())
                .iter()
                .any(|(given, _)| *given == id),
            "{id:?} missed at its corner"
        );
    }
}

#[test]
fn a_layer_not_chosen_is_not_given() {
    let (level, pieces) = level();
    let bound = n(DOMAIN_BOUND);
    let (min, max) = (
        Vector3::new(-bound, -bound, -bound),
        Vector3::new(bound, bound, bound),
    );
    for layer in [MESH_LAYER, TERRAIN_LAYER, BOX_LAYER, OTHER_BOX_LAYER] {
        let others = all_layers() & !(1 << layer);
        assert!(
            visit(&level, min, max, others)
                .iter()
                .all(|(id, _)| pieces[id.piece].layer() != layer)
        );
    }
}

#[test]
fn each_piece_bounds_contain_its_primitives_and_name_its_layer() {
    let (level, pieces) = level();
    assert_eq!(
        pieces.iter().map(Piece::layer).collect::<Vec<_>>(),
        [MESH_LAYER, TERRAIN_LAYER, BOX_LAYER, OTHER_BOX_LAYER]
    );
    for (id, primitive) in everything(&level) {
        let (low, high) = bounds(primitive);
        let (piece_low, piece_high) = pieces[id.piece].world_bounds();
        assert!(
            piece_low.x <= low.x
                && piece_low.y <= low.y
                && piece_low.z <= low.z
                && high.x <= piece_high.x
                && high.y <= piece_high.y
                && high.z <= piece_high.z,
            "{id:?}"
        );
    }
}
