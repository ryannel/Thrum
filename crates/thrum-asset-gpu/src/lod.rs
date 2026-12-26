//! Selection of preloaded, seam-compatible surface variants for the main view.

use glam::{Mat4, Vec3, Vec4};
use thrum_render::contribution::ContributionFrame;

/// The placement indices of one surface, from finest to coarsest.
#[derive(Clone, Debug)]
pub struct MeshLod {
    /// Each pair gives a placement index and its world-space geometric error in metres.
    /// The finest error is zero. Later errors are positive and monotonically increasing.
    pub levels: Vec<(usize, f32)>,
    /// Minimum corner of the world-space box containing every variant.
    pub min: [f32; 3],
    /// Maximum corner of the world-space box containing every variant.
    pub max: [f32; 3],
    /// Maximum projected error in render pixels.
    pub pixel_error: f32,
}

impl MeshLod {
    pub(crate) fn valid(&self) -> bool {
        !self.levels.is_empty()
            && self.levels.first().is_some_and(|&(_, error)| error == 0.0)
            && self.levels.windows(2).all(|pair| pair[0].1 < pair[1].1)
            && self.levels.iter().all(|&(_, error)| error.is_finite())
            && self
                .min
                .iter()
                .zip(self.max)
                .all(|(min, max)| min.is_finite() && max.is_finite() && *min <= max)
            && self.pixel_error.is_finite()
            && self.pixel_error > 0.0
    }

    pub(crate) fn select(&self, frame: &ContributionFrame, view: &ViewVolume) -> (usize, bool) {
        let min = Vec3::from_array(self.min);
        let max = Vec3::from_array(self.max);
        let camera = Vec3::from_array(frame.camera);
        let distance = (camera - camera.clamp(min, max)).length();
        let limit = self.pixel_error * distance;
        let level = self
            .levels
            .iter()
            .rposition(|&(_, error)| error * view.focal <= limit);
        (level.unwrap_or(0), view.contains(min, max))
    }
}

/// The deterministic main-view clip volume for one frame.
///
/// It comes from the unjittered projection, so raster jitter never moves a placement across a
/// level or visibility boundary. Its four side planes are widened by more than the largest
/// sub-pixel Halton offset, so a jittered raster never clips a visible edge pixel and the result
/// is the same for every jitter phase of a stationary camera.
pub(crate) struct ViewVolume {
    planes: [Vec4; 6],
    focal: f32,
}

/// The side-plane margin, in clip-space `w` units, on each axis. Halton offsets stay within half
/// a pixel, `1 / extent` in clip space; the margin is at least that and never less than
/// `1 / 160` and `1 / 90`, so it is constant across every jitter phase.
pub(crate) fn jitter_margin(extent: [u32; 2]) -> [f32; 2] {
    [(extent[0], 160.0_f32), (extent[1], 90.0)]
        .map(|(pixels, floor)| (1.0 / pixels.max(1) as f32).max(1.0 / floor))
}

impl ViewVolume {
    pub(crate) fn new(frame: &ContributionFrame) -> Self {
        let projection = Mat4::from_cols_array_2d(&frame.unjittered_view_proj);
        let [x, y, z, w] = std::array::from_fn(|row| projection.row(row));
        let [pad_x, pad_y] = jitter_margin(frame.render_extent);
        let focal = y.truncate().length() * frame.render_extent[1] as f32 * 0.5;
        Self {
            planes: [
                (1.0 + pad_x) * w + x,
                (1.0 + pad_x) * w - x,
                (1.0 + pad_y) * w + y,
                (1.0 + pad_y) * w - y,
                z,
                w - z,
            ],
            focal,
        }
    }

    /// Whether any part of the world-space box can reach the view.
    pub(crate) fn contains(&self, min: Vec3, max: Vec3) -> bool {
        self.planes
            .iter()
            .all(|&plane| inside_plane(plane, min, max))
    }
}

pub(crate) fn inside_plane(plane: Vec4, min: Vec3, max: Vec3) -> bool {
    let n = plane.truncate();
    let far = n.max(Vec3::ZERO).dot(max) + n.min(Vec3::ZERO).dot(min);
    let tolerance =
        16.0 * f32::EPSILON * (min.abs().max(max.abs()).dot(n.abs()) + plane.w.abs() + 1.0);
    far + plane.w >= -tolerance
}

/// Recorded terrain work on one accepted cooked submission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshLodSample {
    /// The zero-based surface ordinal within the placement selection.
    pub surface: usize,
    /// The selected level, with zero the finest.
    pub level: usize,
    /// Whether this surface was submitted to the primary forward pass.
    pub visible: bool,
    /// Index count of the submitted main draw, divided by three, or zero when culled.
    pub triangles: u32,
    /// Whether the geometry supplied rigid motion to the primary view.
    pub history_valid: bool,
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use thrum_render::contribution::EffectTime;

    use super::*;

    #[test]
    fn level_tracks_projected_error_and_visibility_is_independent() {
        let lod = MeshLod {
            levels: vec![(3, 0.0), (4, 1.0), (5, 4.0)],
            min: [-0.5, -0.5, 0.2],
            max: [0.5, 0.5, 0.7],
            pixel_error: 5.0,
        };
        let mut frame = ContributionFrame {
            time: EffectTime {
                epoch: 1,
                timeline: 1,
                tick: 0,
                tick_duration: Duration::from_secs(1),
                alpha: 1.0,
                display_phase: 1.0,
                capture: false,
            },
            exposure_side: 0,
            environment: None,
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            unjittered_view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            sun_casters: None,
            lamps: thrum_render::contribution::LampsReached::default(),
            sun_layers: thrum_render::contribution::SunLayers::default(),
            render_extent: [1000, 1000],
            view_uniform_offset: 0,
            camera: [0.0, 0.0, -600.0],
            generation: 1,
            history_reset: false,
        };
        let select = |frame: &ContributionFrame| lod.select(frame, &ViewVolume::new(frame));
        assert!(lod.valid());
        assert_eq!(select(&frame), (2, true));
        frame.camera[2] = -250.0;
        assert_eq!(select(&frame), (1, true));
        frame.camera[2] = -5.0;
        assert_eq!(select(&frame), (0, true));
        frame.camera[2] = -250.0;
        assert_eq!(select(&frame), (1, true));
        frame.unjittered_view_proj = Mat4::from_translation(Vec3::X * 5.0).to_cols_array_2d();
        assert_eq!(select(&frame), (1, false));
    }
}
