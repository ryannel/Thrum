//! Cull complete wake samples before evaluating the material coordinates.
//! XY tiles cover the two horizontal axes in the air frame. The mask
//! preserves CPU insertion order, including for overlapping sections.

use bytemuck::{Pod, Zeroable};
use thrum_cloud_model::{AirWake, State};

const SIDE: usize = 24;
const LANES: usize = AirWake::LIMIT.div_ceil(u32::BITS as usize);
const _: () = assert!(LANES <= 4);

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Wake {
    pub(super) centre_radius: [f32; 4],
    pub(super) drag_inverse: [f32; 4],
    pub(super) circulation: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct AirGrid {
    pub(super) origin_scale: [f32; 4],
    pub(super) masks: [[u32; 4]; SIDE * SIDE],
    pub(super) wakes: [Wake; AirWake::LIMIT],
}

impl AirGrid {
    pub(super) fn shader() -> String {
        format!(
            "const MIST_SIDE: u32 = {SIDE}u;\n\
             const MIST_LANES: u32 = {LANES}u;\n\
             const MIST_CAPACITY: u32 = {}u;\n\
             const MIST_SUPPORT: f32 = {:.1};\n{}",
            AirWake::LIMIT,
            AirWake::SUPPORT,
            include_str!("rolling.wgsl")
        )
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "bounded local wake parameters and tile coordinates clamped to the grid"
    )]
    pub(super) fn fill(&mut self, state: &State, travel: [f64; 2]) {
        let n = state.air_wakes().len();
        let mut lo = [f32::INFINITY; 2];
        let mut hi = [f32::NEG_INFINITY; 2];
        for (target, sample) in self.wakes.iter_mut().zip(state.air_wakes()) {
            // The body and its wake remain in world metres even when
            // the wind has carried the air frame hundreds of kilometres.
            let [u, y, v] = sample.centre;
            let [x, y, z] = [u + travel[0], y, v + travel[1]].map(|value| value as f32);
            let [a, b, c] = sample.drag.map(|v| v as f32);
            let [u, v] = sample.across.map(|v| v as f32);
            let span = sample.width as f32 * AirWake::SUPPORT as f32;
            *target = Wake {
                centre_radius: [x, y, z, sample.radius as f32],
                drag_inverse: [a, b, c, sample.width.recip() as f32],
                circulation: [u, v, sample.overturn as f32, sample.renewal as f32],
            };
            for (i, p) in [x, z].into_iter().enumerate() {
                lo[i] = lo[i].min(p - span);
                hi[i] = hi[i].max(p + span);
            }
        }
        let scale: [f32; 2] = std::array::from_fn(|i| SIDE as f32 / (hi[i] - lo[i]).max(0.01));
        self.origin_scale = [lo[0], lo[1], scale[0], scale[1]];
        self.masks.fill([0; 4]);
        for (i, wake) in self.wakes[..n].iter().enumerate() {
            let span = AirWake::SUPPORT as f32 / wake.drag_inverse[3];
            let [x, _, z, _] = wake.centre_radius;
            // Cull corners of the square around the support disk as well.
            // Work in tile coordinates to keep the subtractions local.
            let gap = |axis: usize, cell: usize, centre: f32| {
                let t = (centre - lo[axis]) * scale[axis] - cell as f32;
                (-t).max(t - 1.).max(0.) / scale[axis]
            };
            let tile = |a: usize, p: f32| (((p - lo[a]) * scale[a]) as usize).min(SIDE - 1);
            for row in tile(1, z - span)..=tile(1, z + span) {
                let dz = gap(1, row, z);
                let reach = span * span - dz * dz;
                for column in tile(0, x - span)..=tile(0, x + span) {
                    let dx = gap(0, column, x);
                    if dx * dx <= reach {
                        self.masks[row * SIDE + column][i / 32] |= 1 << (i % 32);
                    }
                }
            }
        }
    }
}
