use thrum_core::profile::Number as N;
use thrum_sim3d::{
    FixedLevel, Heightfield, MeshPlacement, MeshSource, Piece, PieceBuilder, Vector3 as V,
};

pub(super) const TERRAIN: usize = 0;
pub(super) const STEP: usize = 1;
pub(super) const LOWER: usize = 2;
pub(super) const RAMP: usize = 3;
pub(super) const WALL: usize = 4;
pub(super) const GATE: usize = 7;
pub(super) const LANES: [i32; 3] = [-13, -1, 11];

pub(super) fn n(value: i32) -> N {
    N::from_i32(value)
}
pub(super) fn v(x: i32, y: i32, z: i32) -> V {
    V::new(n(x), n(y), n(z))
}
pub(super) fn rise() -> N {
    n(3) / n(8)
}
pub(super) fn ramp_corners() -> [V; 3] {
    [v(9, -4, -40), v(9, -4, 40), v(21, 12, 0)]
}

pub(super) struct Course {
    pieces: Vec<Piece>,
    gate: Piece,
    pub(super) terrain: Heightfield,
}

impl Course {
    pub(super) fn new() -> Self {
        let mut builder = PieceBuilder::default();
        let terrain =
            Heightfield::new(4, 11, n(4), v(-12, 0, -20), vec![N::ZERO; 44]).expect("walk terrain");
        let slope = MeshSource::new(
            vec![v(-20, -2, 0), v(20, -2, 0), v(0, 6, 4)],
            vec![[0, 1, 2]],
        )
        .expect("walk slope");
        let mut pieces = vec![
            builder
                .heightfield(0, terrain.clone())
                .expect("terrain piece"),
            solid(
                &mut builder,
                V::new(n(2), rise() - N::ONE, N::ZERO),
                v(2, 1, 20),
            ),
            solid(&mut builder, v(10, -1, 0), v(6, 1, 20)),
            builder
                .mesh(
                    0,
                    &slope,
                    MeshPlacement {
                        origin: v(9, 0, 0),
                        axes: [v(0, 0, 2), v(0, 2, 0), v(3, 0, 0)],
                    },
                )
                .expect("turned and nonuniformly scaled ramp"),
        ];
        for lane in LANES {
            pieces.push(solid(&mut builder, v(8, 1, lane + 3), v(4, 2, 1)));
        }
        let gate = solid(&mut builder, v(-8, 1, 4), v(1, 1, 2));
        Self {
            pieces,
            gate,
            terrain,
        }
    }

    pub(super) fn level(&self, gate: bool) -> FixedLevel {
        let mut pieces = self.pieces.clone();
        if gate {
            pieces.push(self.gate.clone());
        }
        FixedLevel::assemble(&pieces)
    }
}

fn solid(builder: &mut PieceBuilder, center: V, size: V) -> Piece {
    let [x, y, z] = V::AXES;
    builder
        .solid_box(0, center, [x * size.x, y * size.y, z * size.z])
        .expect("walk box")
}
