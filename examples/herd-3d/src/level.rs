use thrum_core::profile::Number as N;
use thrum_sim3d::{FixedLevel, Heightfield, PieceBuilder, Vector3 as V};

pub(super) const SAMPLES: i32 = 49;
pub(super) const CELL: i32 = 2;
pub(super) const ORIGIN: i32 = -48;
/// Hill under the herd's route, and the ridge under the flock's circle.
pub(super) const HILL: [i32; 3] = [0, -20, 4];
pub(super) const RIDGE_Z: i32 = 20;
pub(super) const RIDGE_HEIGHT: i32 = 10;
const HILL_REACH: i32 = 14;
const RIDGE_REACH: i32 = 24;

pub(super) fn n(value: i32) -> N {
    N::from_i32(value)
}

pub(super) fn v(x: i32, y: i32, z: i32) -> V {
    V::new(n(x), n(y), n(z))
}

/// A rounded bump of this height that falls to the plain `reach` units from its middle.
fn bump(height: i32, reach: i32, squared: N) -> N {
    let reach = n(reach * reach);
    if squared >= reach {
        N::ZERO
    } else {
        n(height) * (N::ONE - squared / reach)
    }
}

/// Ground height of the authored terrain at a sample.
fn sample(x: i32, z: i32) -> N {
    let [hx, hz, height] = HILL;
    let hill = bump(
        height,
        HILL_REACH,
        n((x - hx) * (x - hx) + (z - hz) * (z - hz)),
    );
    let ridge = bump(RIDGE_HEIGHT, RIDGE_REACH, n((z - RIDGE_Z) * (z - RIDGE_Z)));
    hill.max(ridge)
}

pub(super) fn level() -> FixedLevel {
    let heights = (0..SAMPLES * SAMPLES)
        .map(|i| sample(ORIGIN + CELL * (i % SAMPLES), ORIGIN + CELL * (i / SAMPLES)))
        .collect();
    let terrain = Heightfield::new(SAMPLES, SAMPLES, n(CELL), v(ORIGIN, 0, ORIGIN), heights)
        .expect("valley terrain");
    FixedLevel::assemble(&[PieceBuilder::default()
        .heightfield(0, terrain)
        .expect("terrain piece")])
}
