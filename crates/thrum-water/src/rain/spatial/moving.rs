//! Static local columns and one six-texel transform per receiver in
//! the existing rain texture. The transform belongs to presentation.
//! It can change between two views of the same committed weather.
use thrum_rain_model::{MovingReceiver, ShelterGrid};

pub(super) const ROWS: usize = 6;

#[expect(
    clippy::cast_possible_truncation,
    reason = "heights and bounded indices in the rain texture"
)]
pub(super) fn columns(grid: &ShelterGrid, out: &mut Vec<[f32; 4]>) -> usize {
    let first = out.len();
    for column in grid.slices() {
        for slice in column {
            out.push(slice.map_or([0.; 4], |s| {
                [
                    s.height[0] as f32,
                    s.height[1] as f32,
                    s.share as f32,
                    (s.id + 1) as f32,
                ]
            }));
        }
    }
    first
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded texture offsets and world coordinates in GPU units"
)]
pub(super) fn encode(out: &mut [[f32; 4]], bodies: &[MovingReceiver], starts: &[usize], time: f64) {
    debug_assert_eq!(bodies.len(), starts.len());
    for ((row, body), &start) in out
        .as_chunks_mut::<ROWS>()
        .0
        .iter_mut()
        .zip(bodies)
        .zip(starts)
    {
        let Some(pose) = body.pose_at(time) else {
            row[0][3] = f32::NEG_INFINITY;
            continue;
        };
        let grid = body.grid();
        let ([x, z], step, [nx, nz]) = grid.lattice();
        let [a, b, c, w] = pose.rotation;
        let v = body.precipitation_velocity();
        let [u, vv, r] = pose.velocity;
        let [wx, wy, wz] = pose.angular;
        let [px, py, pz] = pose.position;
        // Conservative bound above the table, including a listing hull.
        let roof = grid.ceiling();
        let ymax = py
            + roof.abs()
            + x.abs().max((x + step * nx as f64).abs())
            + z.abs().max((z + step * nz as f64).abs());
        row[0] = [px, py, pz, ymax].map(|n| n as f32);
        row[1] = [-a, -b, -c, w].map(|n| n as f32);
        row[2] = [v[0] - u, v[1] - vv, v[2] - r, -v[1]].map(|n| n as f32);
        row[3] = [wx, wy, wz, 0.].map(|n| n as f32);
        row[4] = [x, z, step, roof].map(|n| n as f32);
        row[5] = [nx as f32, nz as f32, start as f32, 0.];
    }
}
