//! Pure CPU probe-volume arithmetic: nested scrolling grids, octahedral mapping,
//! eight-probe weighting, cascade blending, and deterministic ray schedules.
//!
//! Kept free of GPU types so WP2.1 proves the volume's arithmetic without a device
//! and the WGSL shaders mirror the exact same equations.

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Vec2, Vec3};

/// Number of nested camera-centred probe grids.
pub(crate) const CASCADE_COUNT: usize = 4;
/// Number of nested camera-centred probe grids as `u32` for GPU descriptors.
pub(crate) const CASCADE_COUNT_U32: u32 = 4;
/// Probes along X, Y, Z in each cascade.
pub(crate) const GRID_DIMS: [u32; 3] = [20, 10, 20];
/// Probes in one cascade (`20 * 10 * 20 = 4000`).
pub(crate) const PROBES_PER_CASCADE: u32 = GRID_DIMS[0] * GRID_DIMS[1] * GRID_DIMS[2];
/// Total probes across all cascades (`16000`).
pub(crate) const TOTAL_PROBES: u32 = PROBES_PER_CASCADE * CASCADE_COUNT_U32;
/// Cell spacing in metres for each cascade, doubling outward from 1 m.
pub(crate) const CASCADE_SPACINGS: [f32; CASCADE_COUNT] = [1.0, 2.0, 4.0, 8.0];
/// Rays traced per updated probe.
pub(crate) const RAYS_PER_PROBE: u32 = 64;
/// One in `UPDATE_STRIDE` probes updates each frame (`2000` probes, `128000` rays).
pub(crate) const UPDATE_STRIDE: u32 = 8;
/// Probes updated in one frame.
pub(crate) const PROBES_PER_FRAME: u32 = TOTAL_PROBES / UPDATE_STRIDE;
/// Rays traced in one frame.
pub(crate) const RAYS_PER_FRAME: u32 = PROBES_PER_FRAME * RAYS_PER_PROBE;
/// Interior octahedral resolution for irradiance (6×6 + 1px border = 8×8).
pub(crate) const IRRADIANCE_INTERIOR: u32 = 6;
/// Tile size (including 1px wrap border) for irradiance.
pub(crate) const IRRADIANCE_TILE: u32 = IRRADIANCE_INTERIOR + 2;
/// Interior octahedral resolution for distance moments (10×10 + 1px border = 12×12).
pub(crate) const DISTANCE_INTERIOR: u32 = 10;
/// Tile size (including 1px wrap border) for distance moments.
pub(crate) const DISTANCE_TILE: u32 = DISTANCE_INTERIOR + 2;
/// Sweeps of the whole volume that fill it within one picture. Each sweep carries light one bounce
/// further, and the first ones only pass it on: their means start again with the next.
const PASSING_SWEEPS: u32 = 3;
const FILL_SWEEPS: u32 = 5;
/// Sweeps that cover the outer cascades too. A room is lit by the probes near the camera.
const WIDE_SWEEPS: u32 = 2;
/// The most steps one picture takes: its own, and the rest of a fill.
pub(crate) const MAX_STEPS: u32 = FILL_SWEEPS * UPDATE_STRIDE;
/// Probes of the two inner cascades updated in one step.
const INNER_PROBES_PER_FRAME: u32 = 2 * PROBES_PER_CASCADE / UPDATE_STRIDE;
/// A camera has jumped if it crosses this many of the finest cells between two pictures, and more
/// than this many times as many as in the pictures just before. One that drives or flies as fast as
/// that in every picture has not: it would pay for a fill in each.
const JUMP_CELLS: u32 = 5;
const JUMP_PACE: u32 = 4;
/// A change of what the sky overlay draws that the light follows, how much of its light a probe then
/// keeps, and for how many pictures. It keeps what one that found a change by itself does in the end,
/// so that the two agree.
const OVERLAY_CHANGE: f32 = 0.0015;
const OVERLAY_HYSTERESIS: f32 = 0.7;
const OVERLAY_FRAMES: u32 = 4 * UPDATE_STRIDE;
/// Irradiance atlas width per cascade layer.
pub(crate) const IRRADIANCE_ATLAS_WIDTH: u32 = GRID_DIMS[0] * IRRADIANCE_TILE;
/// Irradiance atlas height per cascade layer.
pub(crate) const IRRADIANCE_ATLAS_HEIGHT: u32 = GRID_DIMS[1] * GRID_DIMS[2] * IRRADIANCE_TILE;
/// Distance atlas width per cascade layer.
pub(crate) const DISTANCE_ATLAS_WIDTH: u32 = GRID_DIMS[0] * DISTANCE_TILE;
/// Distance atlas height per cascade layer.
pub(crate) const DISTANCE_ATLAS_HEIGHT: u32 = GRID_DIMS[1] * GRID_DIMS[2] * DISTANCE_TILE;

/// GPU-shared cascade descriptor (32 bytes, 16-byte aligned).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub(crate) struct CascadeGpu {
    /// Current integer world cell of grid corner `(0, 0, 0)` and cell spacing in `w`.
    pub origin_cell: [i32; 3],
    pub spacing: f32,
    /// Previous frame's integer world cell of grid corner `(0, 0, 0)`; `w` is 1 if reset.
    pub prev_origin_cell: [i32; 3],
    pub reset: u32,
}

/// GPU-shared probe volume uniform (160 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub(crate) struct ProbeVolumeConfig {
    pub cascades: [CascadeGpu; CASCADE_COUNT],
    /// `[dim_x, dim_y, dim_z, frame_index]`.
    pub dims_frame: [u32; 4],
    /// `[rays_per_probe, update_stride, probes_per_frame, reset_all]`.
    pub schedule: [u32; 4],
    /// `[fill, normal_bias_scale, max_ray_reach, hysteresis]`. `fill` is zero for a picture's
    /// ordinary step, one for a fill step whose means start again and two for one that adds to them.
    pub params: [f32; 4],
    /// Deterministic 3×3 ray rotation columns (padded to vec4 for WGSL alignment).
    pub ray_rot_x: [f32; 4],
    pub ray_rot_y: [f32; 4],
    pub ray_rot_z: [f32; 4],
}

/// Per-probe relocation offset, classification state and the light its rays see (32 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub(crate) struct ProbeState {
    pub offset: [f32; 3],
    pub state: u32,
    /// `[mean, variance, evidence, following]` of the light its rays see, in the atlas's encoding.
    /// The evidence sums how far the samples keep to one side of the mean, below nothing where they
    /// are darker. The last counts the updates for which the probe still follows a change.
    pub seen: [f32; 4],
}

/// CPU state for one scrolling probe grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CascadeState {
    pub origin_cell: [i32; 3],
    pub prev_origin_cell: [i32; 3],
    pub spacing: f32,
    pub dims: [u32; 3],
    pub reset: bool,
}

impl CascadeState {
    #[must_use]
    pub(crate) fn new(spacing: f32, dims: [u32; 3], camera: Vec3) -> Self {
        let origin = centered_origin(camera, spacing, dims);
        Self {
            origin_cell: origin,
            prev_origin_cell: origin,
            spacing,
            dims,
            reset: true,
        }
    }

    /// Scroll the grid by whole cells to stay centred on `camera`.
    /// Returns `true` if the move left no cell of the grid where it was.
    pub(crate) fn scroll(&mut self, camera: Vec3, force_reset: bool) -> bool {
        let target = centered_origin(camera, self.spacing, self.dims);
        let overflow = force_reset
            || (target[0] - self.origin_cell[0]).abs() >= self.dims[0].cast_signed()
            || (target[1] - self.origin_cell[1]).abs() >= self.dims[1].cast_signed()
            || (target[2] - self.origin_cell[2]).abs() >= self.dims[2].cast_signed();
        if overflow {
            self.prev_origin_cell = target;
            self.origin_cell = target;
            self.reset = true;
            true
        } else {
            self.prev_origin_cell = self.origin_cell;
            self.origin_cell = target;
            self.reset = false;
            false
        }
    }

    /// The most cells along one axis from where the grid was at `before`.
    fn crossed_since(&self, before: &Self) -> u32 {
        (0..3)
            .map(|axis| self.origin_cell[axis].abs_diff(before.origin_cell[axis]))
            .max()
            .unwrap_or(0)
    }

    #[must_use]
    pub(crate) fn to_gpu(self) -> CascadeGpu {
        CascadeGpu {
            origin_cell: self.origin_cell,
            spacing: self.spacing,
            prev_origin_cell: self.prev_origin_cell,
            reset: u32::from(self.reset),
        }
    }
}

/// Full CPU state for the cascaded probe volume, with pending/commit separation
/// so discarded frames never advance probe state.
#[derive(Clone, Debug)]
pub(crate) struct VolumeSchedule {
    cascades: [CascadeState; CASCADE_COUNT],
    frame_index: u32,
    /// Cells of the finest grid the camera has lately crossed in a picture.
    pace: u32,
    initialized: bool,
    last_sun_dir: Vec3,
    last_sun_irradiance: Vec3,
    last_overlay: Vec2,
    sun_adapt_frames: u32,
    sun_adapt_hysteresis: f32,
    pending: Option<PendingStep>,
}

#[derive(Clone, Debug)]
struct PendingStep {
    cascades: [CascadeState; CASCADE_COUNT],
    frame_index: u32,
    pace: u32,
    last_sun_dir: Vec3,
    last_sun_irradiance: Vec3,
    last_overlay: Vec2,
    sun_adapt_frames: u32,
    sun_adapt_hysteresis: f32,
}

impl Default for VolumeSchedule {
    fn default() -> Self {
        Self::new()
    }
}

impl VolumeSchedule {
    #[must_use]
    pub(crate) fn new() -> Self {
        let cascades =
            std::array::from_fn(|i| CascadeState::new(CASCADE_SPACINGS[i], GRID_DIMS, Vec3::ZERO));
        Self {
            cascades,
            frame_index: 0,
            pace: 0,
            initialized: false,
            last_sun_dir: Vec3::Y,
            last_sun_irradiance: Vec3::ZERO,
            last_overlay: Vec2::ZERO,
            sun_adapt_frames: 0,
            sun_adapt_hysteresis: 0.97,
            pending: None,
        }
    }

    /// Fill the volume again for the next picture.
    pub(crate) fn invalidate(&mut self) {
        self.initialized = false;
        self.sun_adapt_frames = 0;
        self.sun_adapt_hysteresis = 0.97;
        self.pending = None;
    }

    /// Prepare the next picture's steps without committing them until `submitted()`. The first is
    /// the one every picture takes. The rest follow only where the light has to be right at once:
    /// in a new volume, after a cut and after a jump. `cut` says that what the probes hold may be
    /// another place's. `overlay` says which sky the overlay draws.
    pub(crate) fn prepare(
        &mut self,
        camera: Vec3,
        cut: bool,
        sun_dir: Vec3,
        sun_irradiance: Vec3,
        overlay: Vec2,
    ) -> Vec<ProbeVolumeConfig> {
        let mut next_cascades = self.cascades;
        let force_reset = !self.initialized || cut;
        for cascade in &mut next_cascades {
            cascade.scroll(camera, force_reset);
        }
        let reset_all = force_reset;
        let crossed = if reset_all {
            0
        } else {
            next_cascades[0].crossed_since(&self.cascades[0])
        };
        let jumped = crossed >= JUMP_CELLS && crossed > self.pace.saturating_mul(JUMP_PACE);
        let next_frame = if reset_all { 0 } else { self.frame_index };

        // Keep hysteresis high (0.97) when lighting is steady so dark interiors never
        // flicker from 64-ray Monte Carlo noise; lower it when the Sun accumulates a
        // meaningful change since the last adaptation anchor (frame-rate independent).
        let (mut next_adapt_frames, mut next_adapt_h) = if reset_all {
            (0, 0.97_f32)
        } else {
            (
                self.sun_adapt_frames.saturating_sub(1),
                self.sun_adapt_hysteresis,
            )
        };
        let mut next_sun_dir = if reset_all || !self.initialized {
            sun_dir
        } else {
            self.last_sun_dir
        };
        let mut next_sun_irr = if reset_all || !self.initialized {
            sun_irradiance
        } else {
            self.last_sun_irradiance
        };
        let mut next_overlay = if reset_all {
            overlay
        } else {
            self.last_overlay
        };
        if !reset_all && self.initialized {
            let dir_delta = (sun_dir - self.last_sun_dir).length();
            let irr_scale = self
                .last_sun_irradiance
                .length()
                .max(sun_irradiance.length())
                .max(1.0);
            let irr_delta = (sun_irradiance - self.last_sun_irradiance).length() / irr_scale;
            let sun_change = dir_delta.max(irr_delta);
            if sun_change >= 0.0015 {
                next_sun_dir = sun_dir;
                next_sun_irr = sun_irradiance;
                if sun_change >= 0.12 {
                    next_adapt_h = 0.45;
                    next_adapt_frames = UPDATE_STRIDE * 2;
                } else {
                    let target_h = (0.90 - sun_change * 3.0).clamp(0.65, 0.88);
                    next_adapt_h = if next_adapt_frames > 0 {
                        next_adapt_h.min(target_h)
                    } else {
                        target_h
                    };
                    next_adapt_frames = next_adapt_frames.max(UPDATE_STRIDE);
                }
            }
            // A turning sky darkens every place at one pace. A probe left to find that by itself
            // finds it sooner or later than the one beside it, and the ground is mottled meanwhile.
            if (overlay - self.last_overlay).abs().max_element() >= OVERLAY_CHANGE {
                next_overlay = overlay;
                next_adapt_h = if next_adapt_frames > 0 {
                    next_adapt_h.min(OVERLAY_HYSTERESIS)
                } else {
                    OVERLAY_HYSTERESIS
                };
                next_adapt_frames = next_adapt_frames.max(OVERLAY_FRAMES);
            }
        }
        let hysteresis = if next_adapt_frames > 0 {
            next_adapt_h
        } else {
            0.97
        };

        let fill = reset_all || jumped;
        let step = |step: u32| {
            let sweep = step / UPDATE_STRIDE;
            let frame = next_frame.wrapping_add(step);
            let rot = ray_rotation(frame);
            let mut cascades = next_cascades;
            // Cells enter once, in the first step.
            for cascade in &mut cascades {
                cascade.reset &= step == 0;
                if step > 0 {
                    cascade.prev_origin_cell = cascade.origin_cell;
                }
            }
            ProbeVolumeConfig {
                cascades: cascades.map(CascadeState::to_gpu),
                dims_frame: [GRID_DIMS[0], GRID_DIMS[1], GRID_DIMS[2], frame],
                schedule: [
                    RAYS_PER_PROBE,
                    UPDATE_STRIDE,
                    if fill && sweep >= WIDE_SWEEPS {
                        INNER_PROBES_PER_FRAME
                    } else {
                        PROBES_PER_FRAME
                    },
                    u32::from(reset_all && step == 0),
                ],
                params: [
                    match (fill, sweep < PASSING_SWEEPS) {
                        (false, _) => 0.0,
                        (true, true) => 1.0,
                        (true, false) => 2.0,
                    },
                    0.08,
                    250.0,
                    hysteresis,
                ],
                ray_rot_x: rot.x_axis.extend(0.0).to_array(),
                ray_rot_y: rot.y_axis.extend(0.0).to_array(),
                ray_rot_z: rot.z_axis.extend(0.0).to_array(),
            }
        };
        let steps = if fill { MAX_STEPS } else { 1 };
        self.pending = Some(PendingStep {
            cascades: next_cascades,
            frame_index: next_frame.wrapping_add(steps),
            pace: crossed.max(self.pace / 2),
            last_sun_dir: next_sun_dir,
            last_sun_irradiance: next_sun_irr,
            last_overlay: next_overlay,
            sun_adapt_frames: next_adapt_frames,
            sun_adapt_hysteresis: next_adapt_h,
        });
        (0..steps).map(step).collect()
    }

    /// Commit the pending frame update after GPU submission succeeds.
    pub(crate) fn submitted(&mut self) {
        if let Some(step) = self.pending.take() {
            self.cascades = step.cascades;
            self.frame_index = step.frame_index;
            self.pace = step.pace;
            self.last_sun_dir = step.last_sun_dir;
            self.last_sun_irradiance = step.last_sun_irradiance;
            self.last_overlay = step.last_overlay;
            self.sun_adapt_frames = step.sun_adapt_frames;
            self.sun_adapt_hysteresis = step.sun_adapt_hysteresis;
            self.initialized = true;
        }
    }
}

#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "world cell index for a finite camera coordinate fits in i32"
)]
pub(crate) fn centered_origin(camera: Vec3, spacing: f32, dims: [u32; 3]) -> [i32; 3] {
    [
        (camera.x / spacing).floor() as i32 - dims[0].cast_signed() / 2,
        (camera.y / spacing).floor() as i32 - dims[1].cast_signed() / 2,
        (camera.z / spacing).floor() as i32 - dims[2].cast_signed() / 2,
    ]
}

/// Deterministic 3×3 rotation matrix from `frame_index` alone (Arvo's fast random rotation
/// driven by a Halton/golden-ratio sequence).
#[must_use]
pub(crate) fn ray_rotation(frame_index: u32) -> Mat3 {
    let f = (frame_index.wrapping_add(1)) as f32;
    let u1 = (f * 0.754_877_7).fract();
    let u2 = (f * 0.569_840_3).fract();
    let u3 = (f * 0.430_159_7).fract();
    let theta = std::f32::consts::TAU * u1;
    let phi = std::f32::consts::TAU * u2;
    let z = u3;
    let r = z.sqrt();
    let v = Vec3::new(phi.sin() * r, phi.cos() * r, (1.0 - z).max(0.0).sqrt());
    let (st, ct) = theta.sin_cos();
    let rz = Mat3::from_cols(
        Vec3::new(ct, st, 0.0),
        Vec3::new(-st, ct, 0.0),
        Vec3::new(0.0, 0.0, 1.0),
    );
    // Householder reflection: (2 v v^T - I) * Rz
    let h = Mat3::from_cols(
        2.0 * v.x * v - Vec3::X,
        2.0 * v.y * v - Vec3::Y,
        2.0 * v.z * v - Vec3::Z,
    );
    h * rz
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec2;

    impl CascadeState {
        fn storage_coord(&self, world_cell: [i32; 3]) -> [u32; 3] {
            [
                world_cell[0]
                    .rem_euclid(self.dims[0].cast_signed())
                    .cast_unsigned(),
                world_cell[1]
                    .rem_euclid(self.dims[1].cast_signed())
                    .cast_unsigned(),
                world_cell[2]
                    .rem_euclid(self.dims[2].cast_signed())
                    .cast_unsigned(),
            ]
        }

        fn storage_index(&self, storage: [u32; 3]) -> u32 {
            (storage[1] * self.dims[2] + storage[2]) * self.dims[0] + storage[0]
        }

        fn world_cell_at_storage(&self, storage: [u32; 3]) -> [i32; 3] {
            [
                self.origin_cell[0]
                    + (storage[0].cast_signed() - self.origin_cell[0])
                        .rem_euclid(self.dims[0].cast_signed()),
                self.origin_cell[1]
                    + (storage[1].cast_signed() - self.origin_cell[1])
                        .rem_euclid(self.dims[1].cast_signed()),
                self.origin_cell[2]
                    + (storage[2].cast_signed() - self.origin_cell[2])
                        .rem_euclid(self.dims[2].cast_signed()),
            ]
        }

        fn world_position(&self, world_cell: [i32; 3]) -> Vec3 {
            (Vec3::new(
                world_cell[0] as f32,
                world_cell[1] as f32,
                world_cell[2] as f32,
            ) + Vec3::splat(0.5))
                * self.spacing
        }

        fn is_newly_entered(&self, world_cell: [i32; 3]) -> bool {
            if self.reset {
                return true;
            }
            let rx = world_cell[0] - self.prev_origin_cell[0];
            let ry = world_cell[1] - self.prev_origin_cell[1];
            let rz = world_cell[2] - self.prev_origin_cell[2];
            rx < 0
                || ry < 0
                || rz < 0
                || rx >= self.dims[0].cast_signed()
                || ry >= self.dims[1].cast_signed()
                || rz >= self.dims[2].cast_signed()
        }

        fn outer_cell_blend(&self, point: Vec3) -> Option<f32> {
            let origin_f = Vec3::new(
                self.origin_cell[0] as f32,
                self.origin_cell[1] as f32,
                self.origin_cell[2] as f32,
            );
            let rel = point / self.spacing - (origin_f + Vec3::splat(0.5));
            let max_c = Vec3::new(
                (self.dims[0] - 1) as f32,
                (self.dims[1] - 1) as f32,
                (self.dims[2] - 1) as f32,
            );
            if rel.x < 0.0
                || rel.y < 0.0
                || rel.z < 0.0
                || rel.x > max_c.x
                || rel.y > max_c.y
                || rel.z > max_c.z
            {
                return None;
            }
            let margin = rel.min(max_c - rel);
            let min_margin = margin.x.min(margin.y).min(margin.z);
            Some((1.0 - min_margin).clamp(0.0, 1.0))
        }
    }

    fn fibonacci_direction(ray_index: u32, ray_count: u32) -> Vec3 {
        let golden_ratio = f32::midpoint(1.0, 5.0_f32.sqrt());
        let i = ray_index as f32 + 0.5;
        let n = ray_count.max(1) as f32;
        let phi = std::f32::consts::TAU * (i / golden_ratio).fract();
        let cos_theta = 1.0 - 2.0 * i / n;
        let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
        Vec3::new(phi.cos() * sin_theta, cos_theta, phi.sin() * sin_theta).normalize()
    }

    fn ray_direction(frame_index: u32, ray_index: u32, ray_count: u32) -> Vec3 {
        (ray_rotation(frame_index) * fibonacci_direction(ray_index, ray_count)).normalize()
    }

    fn probe_updates_on_frame(probe_index: u32, frame_index: u32, stride: u32) -> bool {
        let s = stride.max(1);
        probe_index.wrapping_add(frame_index).is_multiple_of(s)
    }

    fn oct_encode(dir: Vec3) -> Vec2 {
        let sum = dir.x.abs() + dir.y.abs() + dir.z.abs();
        if sum <= 1e-12 {
            return Vec2::ZERO;
        }
        let mut p = Vec2::new(dir.x, dir.y) / sum;
        if dir.z < 0.0 {
            let sign_x = if p.x >= 0.0 { 1.0 } else { -1.0 };
            let sign_y = if p.y >= 0.0 { 1.0 } else { -1.0 };
            p = Vec2::new((1.0 - p.y.abs()) * sign_x, (1.0 - p.x.abs()) * sign_y);
        }
        p
    }

    fn oct_decode(oct: Vec2) -> Vec3 {
        let mut v = Vec3::new(oct.x, oct.y, 1.0 - oct.x.abs() - oct.y.abs());
        if v.z < 0.0 {
            let sign_x = if v.x >= 0.0 { 1.0 } else { -1.0 };
            let sign_y = if v.y >= 0.0 { 1.0 } else { -1.0 };
            v.x = (1.0 - oct.y.abs()) * sign_x;
            v.y = (1.0 - oct.x.abs()) * sign_y;
        }
        v.normalize()
    }

    #[derive(Clone, Copy, Debug)]
    struct CornerProbe {
        position: Vec3,
        sees: f32,
        active: bool,
    }

    fn eight_probe_weights(
        world_position: Vec3,
        biased_position: Vec3,
        normal: Vec3,
        alpha: Vec3,
        corners: &[CornerProbe; 8],
    ) -> [f32; 8] {
        let mut raw = [0.0_f32; 8];
        let mut sum = 0.0_f32;
        for (i, corner) in corners.iter().enumerate() {
            if !corner.active {
                continue;
            }
            let dx = if (i & 1) != 0 { alpha.x } else { 1.0 - alpha.x };
            let dy = if (i & 2) != 0 { alpha.y } else { 1.0 - alpha.y };
            let dz = if (i & 4) != 0 { alpha.z } else { 1.0 - alpha.z };
            let trilinear = dx * dy * dz;

            let to_probe = corner.position - world_position;
            let to_probe_len = to_probe.length();
            let facing = if to_probe_len > 1e-6 {
                (to_probe / to_probe_len).dot(normal)
            } else {
                1.0
            };
            if facing <= 0.0 {
                continue;
            }
            let w_facing = facing * facing;

            let dist = (biased_position - corner.position).length();
            let w_vis = if dist <= corner.sees {
                1.0
            } else {
                let variance = 0.015;
                let diff = dist - corner.sees;
                let chebyshev = variance / (variance + diff * diff);
                chebyshev * chebyshev * chebyshev
            };

            let w = trilinear * w_facing * w_vis;
            raw[i] = w;
            sum += w;
        }
        if sum > 1e-6 {
            for w in &mut raw {
                *w /= sum;
            }
        }
        raw
    }

    fn blend_cascades(inner: &CascadeState, point: Vec3, inner_val: Vec3, outer_val: Vec3) -> Vec3 {
        match inner.outer_cell_blend(point) {
            Some(t) => inner_val.lerp(outer_val, t),
            None => outer_val,
        }
    }

    #[test]
    fn probe_volume_scrolling_preserves_staying_probes_and_marks_only_entered_new() {
        let mut grid = CascadeState::new(1.0, [8, 4, 8], Vec3::new(0.0, 2.0, 0.0));
        let old_origin = grid.origin_cell;

        // Record world position and storage index of every cell before scrolling.
        let mut before = std::collections::HashMap::new();
        for x in 0..8_i32 {
            for y in 0..4_i32 {
                for z in 0..8_i32 {
                    let wc = [old_origin[0] + x, old_origin[1] + y, old_origin[2] + z];
                    let sc = grid.storage_coord(wc);
                    before.insert(wc, (grid.world_position(wc), grid.storage_index(sc)));
                }
            }
        }

        // Scroll by +2 in X and -1 in Z (whole cells).
        let overflow = grid.scroll(Vec3::new(2.3, 2.0, -0.7), false);
        assert!(!overflow);
        assert_eq!(
            grid.origin_cell,
            [old_origin[0] + 2, old_origin[1], old_origin[2] - 1]
        );

        let mut stayed = 0_usize;
        let mut entered = 0_usize;
        for x in 0..8_i32 {
            for y in 0..4_i32 {
                for z in 0..8_i32 {
                    let wc = [
                        grid.origin_cell[0] + x,
                        grid.origin_cell[1] + y,
                        grid.origin_cell[2] + z,
                    ];
                    let sc = grid.storage_coord(wc);
                    assert_eq!(grid.world_cell_at_storage(sc), wc);
                    if let Some(&(prev_pos, prev_idx)) = before.get(&wc) {
                        assert!(!grid.is_newly_entered(wc), "staying cell {wc:?} marked new");
                        assert_eq!(grid.world_position(wc), prev_pos);
                        assert_eq!(grid.storage_index(sc), prev_idx);
                        stayed += 1;
                    } else {
                        assert!(
                            grid.is_newly_entered(wc),
                            "entered cell {wc:?} not marked new"
                        );
                        entered += 1;
                    }
                }
            }
        }
        // Staying cells: 6 along X, 4 along Y, 7 along Z = 168; entered = 256 - 168 = 88.
        assert_eq!(stayed, 6 * 4 * 7);
        assert_eq!(entered, 8 * 4 * 8 - stayed);
    }

    #[test]
    fn probe_volume_eight_weights_sum_to_one_drop_behind_and_drop_occluded() {
        let cell_origin = Vec3::ZERO;
        let corners_all_open: [CornerProbe; 8] = std::array::from_fn(|i| {
            let pos = cell_origin
                + Vec3::new(
                    if (i & 1) != 0 { 1.0 } else { 0.0 },
                    if (i & 2) != 0 { 1.0 } else { 0.0 },
                    if (i & 4) != 0 { 1.0 } else { 0.0 },
                );
            CornerProbe {
                position: pos,
                sees: 10.0,
                active: true,
            }
        });

        let point = Vec3::new(0.4, 0.3, 0.6);
        let normal = Vec3::Y;
        let biased = point + normal * 0.08;
        let weights = eight_probe_weights(point, biased, normal, point, &corners_all_open);
        let total: f32 = weights.iter().sum();
        assert!((total - 1.0).abs() < 1e-5, "weights sum {total} != 1");

        // The 4 bottom probes (y = 0, bit 1 == 0) are behind the upward-facing surface at y = 0.3.
        for (i, &w) in weights.iter().enumerate() {
            if (i & 2) == 0 {
                assert_eq!(w, 0.0, "probe {i} behind surface must have weight 0");
            } else {
                assert!(w > 0.0, "probe {i} in front must have positive weight");
            }
        }

        // Now mark corner 7 (1, 1, 1) as seeing a wall at distance 0.25 (closer than the point).
        let mut corners_occluded = corners_all_open;
        corners_occluded[7].sees = 0.25;
        let weights_occ = eight_probe_weights(point, biased, normal, point, &corners_occluded);
        let total_occ: f32 = weights_occ.iter().sum();
        assert!(
            (total_occ - 1.0).abs() < 1e-5,
            "occluded weights sum {total_occ} != 1"
        );
        assert!(
            weights_occ[7] < weights[7] * 0.1,
            "occluded probe weight {} did not fall far below open weight {}",
            weights_occ[7],
            weights[7]
        );
    }

    #[test]
    fn probe_volume_blends_from_inner_to_outer_across_outer_cell() {
        let inner = CascadeState::new(1.0, [10, 6, 10], Vec3::ZERO);
        let inner_val = Vec3::new(1.0, 0.0, 0.0);
        let outer_val = Vec3::new(0.0, 0.0, 1.0);
        let max_x = (inner.origin_cell[0] + inner.dims[0].cast_signed() - 1) as f32 + 0.5;
        let mid_y = (inner.origin_cell[1] as f32) + 2.5;
        let mid_z = (inner.origin_cell[2] as f32) + 4.5;

        // Well inside the inner core (> 1 cell from boundary): 100% inner.
        let deep = blend_cascades(
            &inner,
            Vec3::new(max_x - 1.5, mid_y, mid_z),
            inner_val,
            outer_val,
        );
        assert!((deep - inner_val).length() < 1e-5);

        // Halfway across the outer cell: 50/50 blend.
        let half = blend_cascades(
            &inner,
            Vec3::new(max_x - 0.5, mid_y, mid_z),
            inner_val,
            outer_val,
        );
        assert!((half - Vec3::new(0.5, 0.0, 0.5)).length() < 1e-5);

        // At the outer boundary: 100% outer.
        let edge = blend_cascades(&inner, Vec3::new(max_x, mid_y, mid_z), inner_val, outer_val);
        assert!((edge - outer_val).length() < 1e-5);

        // Outside the inner grid: 100% outer.
        let outside = blend_cascades(
            &inner,
            Vec3::new(max_x + 0.5, mid_y, mid_z),
            inner_val,
            outer_val,
        );
        assert!((outside - outer_val).length() < 1e-5);
    }

    #[test]
    fn probe_volume_ray_directions_and_schedule_are_deterministic() {
        for frame in [0_u32, 1, 7, 42, 1024] {
            let dirs_a: Vec<Vec3> = (0..RAYS_PER_PROBE)
                .map(|r| ray_direction(frame, r, RAYS_PER_PROBE))
                .collect();
            let dirs_b: Vec<Vec3> = (0..RAYS_PER_PROBE)
                .map(|r| ray_direction(frame, r, RAYS_PER_PROBE))
                .collect();
            assert_eq!(dirs_a, dirs_b);
            for d in &dirs_a {
                assert!((d.length() - 1.0).abs() < 1e-5);
            }
            let active_a: Vec<u32> = (0..TOTAL_PROBES)
                .filter(|&p| probe_updates_on_frame(p, frame, UPDATE_STRIDE))
                .collect();
            let active_b: Vec<u32> = (0..TOTAL_PROBES)
                .filter(|&p| probe_updates_on_frame(p, frame, UPDATE_STRIDE))
                .collect();
            assert_eq!(active_a, active_b);
            assert_eq!(active_a.len(), PROBES_PER_FRAME as usize);
        }
    }

    #[test]
    fn the_volume_fills_in_one_picture_only_where_its_light_is_another_places() {
        let mut volume = VolumeSchedule::new();
        let mut steps = |camera: Vec3, cut: bool, sun: Vec3| {
            let steps = volume.prepare(camera, cut, sun, Vec3::splat(100.0), Vec2::ZERO);
            volume.submitted();
            steps
        };
        let noon = Vec3::Y;
        let first = steps(Vec3::ZERO, false, noon);
        assert_eq!(first.len(), MAX_STEPS as usize, "a new volume");
        // Every probe near the camera is reached in each sweep, and enters its cell once.
        let frames: Vec<_> = first.iter().map(|step| step.dims_frame[3]).collect();
        assert_eq!(frames, (0..MAX_STEPS).collect::<Vec<_>>());
        assert!(first[0].cascades.iter().all(|cascade| cascade.reset == 1));
        assert!(
            first[1..].iter().all(|step| step.schedule[3] == 0
                && step.cascades.iter().all(|cascade| cascade.reset == 0))
        );
        assert_eq!(steps(Vec3::ZERO, false, noon).len(), 1, "a still camera");
        assert_eq!(steps(Vec3::X, false, noon).len(), 1, "a walk");
        assert_eq!(
            steps(Vec3::X, false, Vec3::X).len(),
            1,
            "a change of the Sun"
        );
        assert_eq!(
            steps(Vec3::X, true, noon).len(),
            MAX_STEPS as usize,
            "a cut"
        );
        let jump = Vec3::X * 12.0;
        assert_eq!(steps(jump, false, noon).len(), MAX_STEPS as usize, "a jump");
        assert_eq!(steps(jump, false, noon).len(), 1);
    }

    #[test]
    fn a_turning_sky_brings_every_probe_along() {
        let mut volume = VolumeSchedule::new();
        let mut keeps = |cover: f32| {
            let overlay = Vec2::new(cover, 0.5);
            let steps = volume.prepare(Vec3::ZERO, false, Vec3::Y, Vec3::ONE, overlay);
            volume.submitted();
            steps[0].params[3]
        };
        let steady: f32 = keeps(0.2);
        assert!(steady > 0.9 && keeps(0.2) > 0.9, "a still sky");
        // The sky moves on in steps of 1/512, 14 pictures apart, and every probe is reached meanwhile.
        for picture in 0_u8..56 {
            let share = keeps(0.2 + f32::from(1 + picture / 14) / 512.0);
            assert!(share < 0.75, "picture {picture} keeps {share}");
        }
        let after: Vec<f32> = (0..OVERLAY_FRAMES)
            .map(|_| keeps(0.2 + 4.0 / 512.0))
            .collect();
        assert!(after.last().is_some_and(|share| *share > 0.9), "{after:?}");
    }

    #[test]
    fn a_camera_that_keeps_travelling_fast_pays_for_one_fill() {
        // Cells crossed in successive pictures: at one speed, with uneven picture times, with every
        // other picture shown twice, and at more than the whole grid in a picture.
        for pictures in [&[7_u8][..], &[4, 7, 5, 16, 6], &[0, 7], &[25, 60]] {
            let mut volume = VolumeSchedule::new();
            let mut at = 0.0;
            let mut fills = 0;
            for &cells in pictures.iter().cycle().take(120) {
                at += f32::from(cells);
                let steps = volume.prepare(Vec3::X * at, false, Vec3::Y, Vec3::ONE, Vec2::ZERO);
                volume.submitted();
                fills += usize::from(steps.len() > 1);
            }
            assert!(
                fills <= 2,
                "a new volume and the start: {fills} of {pictures:?}"
            );
            // A cut is one however fast the camera goes, and so is a jump soon after it stops.
            let mut fills_at = |x: f32, cut| {
                let steps = volume.prepare(Vec3::X * x, cut, Vec3::Y, Vec3::ONE, Vec2::ZERO);
                volume.submitted();
                steps.len() > 1
            };
            assert!(fills_at(at + 7.0, true));
            for _ in 0..6 {
                assert!(!fills_at(at + 7.0, false));
            }
            assert!(fills_at(at - 30.0, false), "{pictures:?}");
        }
    }

    #[test]
    fn a_step_updates_no_probe_with_the_four_beside_it() {
        // `evidence_beside` in blend.wgsl reads those while the step writes its own.
        let [x, _, z] = GRID_DIMS;
        for beside in [1, x - 1, x, x * (z - 1)] {
            assert_ne!(beside % UPDATE_STRIDE, 0);
        }
    }

    #[test]
    fn a_fill_whose_picture_was_never_submitted_is_asked_for_again() {
        let mut volume = VolumeSchedule::new();
        for _ in 0..2 {
            let steps = volume.prepare(Vec3::ZERO, false, Vec3::Y, Vec3::ONE, Vec2::ZERO);
            assert_eq!(steps.len(), MAX_STEPS as usize);
        }
        volume.submitted();
        volume.invalidate();
        let steps = volume.prepare(Vec3::ZERO, false, Vec3::Y, Vec3::ONE, Vec2::ZERO);
        assert_eq!(steps.len(), MAX_STEPS as usize, "after a live edit");
    }

    #[test]
    fn probe_volume_octahedral_round_trip() {
        for r in 0..64 {
            let d = fibonacci_direction(r, 64);
            let rt = oct_decode(oct_encode(d));
            assert!(
                (d - rt).length() < 1e-5,
                "oct round-trip mismatch: {d:?} vs {rt:?}"
            );
        }
    }
}
