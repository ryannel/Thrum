pub(crate) use crate::cases::{box_at, capsule, cube, n, ratio, sphere, v, x};
pub(crate) use thrum_core::profile::Number;
pub(crate) use thrum_sim3d::{
    Collider, ColliderIndex, FixedLevel, Heightfield, MeshPlacement, MeshSource, MoveIndex,
    MoveResult, MoveScene, MoveSettings, MoveTarget, Piece, PieceBuilder, Shape, Surface, Vector3,
    move_shape,
};

pub(crate) const ZERO: Vector3 = Vector3::ZERO;
pub(crate) const ONE: Number = Number::ONE;

pub(crate) fn xyz(x: Number, y: Number, z: Number) -> Vector3 {
    Vector3::new(x, y, z)
}

pub(crate) fn half() -> Number {
    ratio(1, 2)
}

pub(crate) fn block(center: Vector3, size: Vector3) -> Shape {
    box_at(
        center,
        [
            x(size.x),
            xyz(Number::ZERO, size.y, Number::ZERO),
            xyz(Number::ZERO, Number::ZERO, size.z),
        ],
    )
}

pub(crate) fn piece(layer: u8, shape: Shape) -> Piece {
    let Shape::Cuboid { center, half_edges } = shape else {
        panic!("box fixture")
    };
    PieceBuilder::default()
        .solid_box(layer, center, half_edges)
        .expect("valid fixture")
}

pub(crate) fn mesh(corners: Vec<Vector3>, triangles: Vec<[u32; 3]>) -> Piece {
    PieceBuilder::default()
        .mesh(
            0,
            &MeshSource::new(corners, triangles).expect("valid fixture"),
            MeshPlacement::IDENTITY,
        )
        .expect("valid fixture")
}

pub(crate) fn index(shapes: &[Shape]) -> ColliderIndex {
    let mut index = ColliderIndex::default();
    index
        .build(
            &shapes
                .iter()
                .enumerate()
                .map(|(slot, &shape)| Collider {
                    slot: u32::try_from(slot).expect("valid fixture"),
                    shape,
                })
                .collect::<Vec<_>>(),
        )
        .expect("valid fixture");
    index
}

pub(crate) fn fixed(level: &FixedLevel) -> MoveScene<'_> {
    MoveScene {
        fixed: Some((level, u64::MAX)),
        indexes: &[],
    }
}

pub(crate) fn run(
    mover: Shape,
    motion: Vector3,
    level: &FixedLevel,
    settings: MoveSettings,
) -> MoveResult {
    move_shape(mover, motion, motion, fixed(level), settings).expect("valid fixture")
}

pub(crate) fn close(actual: Number, expected: Number, tolerance: Number) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "actual {actual:?}, expected {expected:?}, tolerance {tolerance:?}"
    );
}

pub(crate) fn near(actual: Vector3, expected: Vector3, tolerance: Number) {
    close((actual - expected).length(), Number::ZERO, tolerance);
}

pub(crate) fn stair(height: Number, ceiling: bool) -> (FixedLevel, [Shape; 3]) {
    let floor = block(v(-4, -1, 0), v(4, 1, 5));
    let step = block(xyz(n(4), height - ONE, Number::ZERO), v(4, 1, 5));
    let top = block(
        xyz(-ONE, ratio(5, 4), Number::ZERO),
        xyz(half(), ratio(1, 8), n(4)),
    );
    let mut pieces = vec![piece(0, floor), piece(0, step)];
    if ceiling {
        pieces.push(piece(0, top));
    }
    (FixedLevel::assemble(&pieces), [floor, step, top])
}
