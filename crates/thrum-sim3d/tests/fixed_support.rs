use thrum_sim3d::{
    FixedHit, MeshPlacement, MeshSource, Piece, PieceBuilder, PrimitiveId, RayHit, Shape, SweepHit,
    Vector3,
};

pub(crate) fn piece(builder: &mut PieceBuilder, layer: u8, shape: Shape) -> Piece {
    match shape {
        Shape::Triangle { corners } => builder
            .mesh(
                layer,
                &MeshSource::new(corners.to_vec(), vec![[0, 1, 2]])
                    .expect("valid collision fixture"),
                MeshPlacement::IDENTITY,
            )
            .expect("valid collision fixture"),
        Shape::Cuboid { center, half_edges } => builder
            .solid_box(layer, center, half_edges)
            .expect("valid collision fixture"),
        _ => panic!("only triangles and boxes are fixed pieces"),
    }
}

pub(crate) fn ray_words(entry: FixedHit<RayHit>) -> (PrimitiveId, [u32; 8]) {
    let RayHit {
        fraction,
        point,
        normal,
        depth,
    } = entry.hit;
    (entry.id, words(fraction, point, normal, depth))
}

pub(crate) fn sweep_words(entry: FixedHit<SweepHit>) -> (PrimitiveId, [u32; 8]) {
    let SweepHit {
        fraction,
        point,
        normal,
        depth,
    } = entry.hit;
    (entry.id, words(fraction, point, normal, depth))
}

fn words(
    fraction: thrum_core::profile::Number,
    point: Vector3,
    normal: Vector3,
    depth: thrum_core::profile::Number,
) -> [u32; 8] {
    [
        fraction, point.x, point.y, point.z, normal.x, normal.y, normal.z, depth,
    ]
    .map(thrum_core::profile::Number::to_bits)
}
