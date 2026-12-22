//! Multi-detail selection with hysteresis, bounded overlap, dynamic wind and impostor batches.

use std::sync::{Arc, Mutex};

use glam::{Mat4, Vec3, Vec4};

use super::atlas::CrownViewTable;
use super::placement::MAX_WIND_SPEED_MPS;
use crate::FoliageInstance;

/// Shared committed horizontal wind vector (in world m/s, clamped to 12 m/s).
///
/// Updated from `ENVIRONMENT`'s committed tick so geometry, impostors, shadows and reflections
/// all evaluate the exact same current wind sample.
#[derive(Clone, Debug)]
pub struct FoliageWind(Arc<Mutex<[f32; 2]>>);

impl FoliageWind {
    /// Create a new wind handle with an initial committed horizontal wind vector.
    #[must_use]
    pub fn new(wind: [f32; 2]) -> Self {
        Self(Arc::new(Mutex::new(clamp_wind(wind))))
    }

    /// Update the committed horizontal wind vector in world m/s.
    pub fn set(&self, wind: [f32; 2]) {
        if let Ok(mut guard) = self.0.lock() {
            *guard = clamp_wind(wind);
        }
    }

    /// Read the current committed horizontal wind vector in world m/s.
    #[must_use]
    pub fn get(&self) -> [f32; 2] {
        self.0.lock().map_or([0.0, 0.0], |guard| *guard)
    }
}

fn clamp_wind([x, z]: [f32; 2]) -> [f32; 2] {
    if !x.is_finite() || !z.is_finite() {
        return [0.0, 0.0];
    }
    let speed = x.hypot(z);
    if speed > MAX_WIND_SPEED_MPS {
        let s = MAX_WIND_SPEED_MPS / speed;
        [x * s, z * s]
    } else {
        [x, z]
    }
}

/// Detail level selected for a crown instance in one requested view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrownDetail {
    /// Full-detail geometry (close spruce / shoulder fir walking mesh).
    Full,
    /// Reduced-detail geometry (mid-distance branch mesh).
    Reduced,
    /// Bounded overlap band where both reduced geometry and impostor are submitted.
    Transition,
    /// Relightable octahedral impostor only (far canopy / skyline).
    Impostor,
}

/// Projected-height thresholds (in viewport pixels) with hysteresis and bounded overlap.
#[expect(
    clippy::struct_field_names,
    reason = "explicit _px units distinguish screen-space thresholds from metre extents"
)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetailThresholds {
    /// Projected height (px) above which full geometry is selected.
    pub full_px: f32,
    /// Projected height (px) below which reduced geometry transitions into impostor.
    pub transition_high_px: f32,
    /// Projected height (px) below which reduced geometry drops out leaving impostor only.
    pub transition_low_px: f32,
    /// Hysteresis half-band (px) preventing oscillation across boundaries.
    pub hysteresis_px: f32,
}

impl Default for DetailThresholds {
    fn default() -> Self {
        Self {
            full_px: 135.0,
            transition_high_px: 64.0,
            transition_low_px: 44.0,
            hysteresis_px: 5.0,
        }
    }
}

/// Projected-size band controlling when a geometry [`crate::FoliageBatch`] submits an instance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoliageDetailBand {
    /// Minimum projected crown height (px) for this representation.
    pub min_proj_px: f32,
    /// Maximum projected crown height (px) for this representation (`f32::INFINITY` for Full).
    pub max_proj_px: f32,
    /// Hysteresis margin (px) when keeping an already-active instance.
    pub hysteresis_px: f32,
    /// Reference crown height in metres at uniform scale 1.0.
    pub crown_height_m: f32,
    /// Local Y offset of the crown pivot in metres at scale 1.0.
    pub crown_pivot_y_m: f32,
}

impl FoliageDetailBand {
    /// Full-detail band derived from [`DetailThresholds`].
    #[must_use]
    pub fn full(thresholds: DetailThresholds, crown_height_m: f32, crown_pivot_y_m: f32) -> Self {
        Self {
            min_proj_px: thresholds.full_px,
            max_proj_px: f32::INFINITY,
            hysteresis_px: thresholds.hysteresis_px,
            crown_height_m,
            crown_pivot_y_m,
        }
    }

    /// Reduced-detail band derived from [`DetailThresholds`] (active down to `transition_low_px`).
    #[must_use]
    pub fn reduced(
        thresholds: DetailThresholds,
        crown_height_m: f32,
        crown_pivot_y_m: f32,
    ) -> Self {
        Self {
            min_proj_px: thresholds.transition_low_px,
            max_proj_px: thresholds.full_px,
            hysteresis_px: thresholds.hysteresis_px,
            crown_height_m,
            crown_pivot_y_m,
        }
    }

    /// True if an instance with `proj_px` should be active, applying hysteresis when `was_active`.
    ///
    /// An infinite size (a pivot within [`NEAR_RADIUS_M`] of the eye) is admitted only by a band
    /// without a finite ceiling, such as Full; `NaN` is admitted by none.
    #[must_use]
    pub fn admits(self, proj_px: f32, was_active: bool) -> bool {
        let lo = if was_active {
            (self.min_proj_px - self.hysteresis_px).max(0.0)
        } else {
            self.min_proj_px
        };
        if self.max_proj_px.is_infinite() {
            return proj_px >= lo;
        }
        let hi = if was_active {
            self.max_proj_px + self.hysteresis_px
        } else {
            self.max_proj_px
        };
        proj_px >= lo && proj_px < hi
    }
}

/// Radial distance (metres) from the eye within which a crown has no finite projected height.
///
/// Only pivots inside this sphere around the eye are infinitely large; every band with a finite
/// ceiling refuses them and Full admits them (WP21).
pub(crate) const NEAR_RADIUS_M: f32 = 0.05;

/// The per-view inputs of projected crown size: the eye and the vertical focal scale.
///
/// Size follows the 3D radial distance `|pivot - eye|`, not the planar depth `clip.w`, so it
/// depends on the eye's position and vertical field of view alone: turning the camera at a fixed
/// eye changes no plant's size, and no lateral plane through the eye switches plants on or off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RadialView {
    eye: Vec3,
    /// `0.5 * viewport_height_px * cot(fov_y / 2)`: pixels per metre of height at one metre.
    focal_px: f32,
}

impl RadialView {
    /// Inputs for a view whose eye is declared. `focal_view_proj` is the unjittered world-to-clip
    /// matrix; row 1 of any rigid perspective or reflected `P * V` has spatial norm
    /// `cot(fov_y / 2)`. Returns `None` for non-finite inputs or a non-positive scale.
    #[must_use]
    pub(crate) fn new(
        focal_view_proj: [[f32; 4]; 4],
        viewport_height_px: f32,
        eye: [f32; 3],
    ) -> Option<Self> {
        let vp = Mat4::from_cols_array_2d(&focal_view_proj);
        let eye = Vec3::from_array(eye);
        if !vp.is_finite() || !eye.is_finite() {
            return None;
        }
        let focal_px = 0.5 * viewport_height_px * vp.row(1).truncate().length();
        (focal_px.is_finite() && focal_px > 0.0).then_some(Self { eye, focal_px })
    }

    /// Inputs for a bare perspective matrix: the eye is the world point the matrix sends to
    /// `x = y = w = 0`, recovered through its inverse.
    #[must_use]
    pub(crate) fn from_view_proj(
        view_proj: [[f32; 4]; 4],
        viewport_height_px: f32,
    ) -> Option<Self> {
        let vp = Mat4::from_cols_array_2d(&view_proj);
        if !vp.is_finite() {
            return None;
        }
        let eye = vp.inverse() * Vec4::Z;
        if !eye.is_finite() || eye.w == 0.0 {
            return None;
        }
        Self::new(
            view_proj,
            viewport_height_px,
            (eye.truncate() / eye.w).to_array(),
        )
    }

    pub(crate) fn eye(self) -> Vec3 {
        self.eye
    }

    pub(crate) fn focal_px(self) -> f32 {
        self.focal_px
    }

    /// Projected crown height in viewport pixels: infinite within [`NEAR_RADIUS_M`] of the eye,
    /// `None` for a non-finite pivot or a non-positive or non-finite crown height or scale.
    #[must_use]
    pub(crate) fn projected_px(
        self,
        world_pivot: [f32; 3],
        crown_height_m: f32,
        scale: f32,
    ) -> Option<f32> {
        let height = crown_height_m * scale;
        if !(height.is_finite() && height > 0.0 && scale > 0.0) {
            return None;
        }
        let d = Vec3::from_array(world_pivot).distance(self.eye);
        if !d.is_finite() {
            return None;
        }
        if d <= NEAR_RADIUS_M {
            return Some(f32::INFINITY);
        }
        let px = height * self.focal_px / d;
        (!px.is_nan()).then_some(px)
    }
}

/// Smallest internal render extent whose Halton jitter the foliage culling margin covers: a
/// quarter-size mirror at half render scale of a 1280×720 view.
pub(crate) const CULL_FLOOR_EXTENT: [f32; 2] = [160.0, 90.0];

/// The world-to-clip matrix of one view's foliage culling volume.
///
/// It is `unjittered_view_proj` with its four side planes widened by a fixed NDC margin
/// `(1 / 160, 1 / 90)`, the largest sub-pixel Halton shift of any target down to the 160×90
/// floor, so every jitter phase's raster volume lies inside it while admission stays identical
/// across all 32 phases and every render scale. Only a smaller diagnostic target widens it to
/// `1 / extent`. Testing `(1 + pad_x) w ± x >= 0` equals testing `|x / (1 + pad_x)| <= w`, so
/// the margin scales the matrix's first two rows.
#[must_use]
pub(crate) fn foliage_cull_volume(
    unjittered_view_proj: [[f32; 4]; 4],
    extent: [f32; 2],
) -> [[f32; 4]; 4] {
    let pad = |axis: usize| {
        let floor = CULL_FLOOR_EXTENT[axis];
        let extent = extent[axis];
        1.0 / if extent.is_finite() && extent >= 1.0 {
            extent.min(floor)
        } else {
            1.0
        }
    };
    let shrink = Mat4::from_diagonal(Vec4::new(
        1.0 / (1.0 + pad(0)),
        1.0 / (1.0 + pad(1)),
        1.0,
        1.0,
    ));
    (shrink * Mat4::from_cols_array_2d(&unjittered_view_proj)).to_cols_array_2d()
}

/// Projected screen-space height in pixels of a crown for any perspective view matrix
/// (including reflected mirror cameras), from the 3D radial distance between the pivot and the
/// eye the matrix implies. Returns `f32::INFINITY`, which only a band without a finite ceiling
/// admits, for a pivot within [`NEAR_RADIUS_M`] of the eye, and `NaN`, which no band admits,
/// for non-finite or non-positive inputs.
#[must_use]
pub fn projected_height_px(
    view_proj: [[f32; 4]; 4],
    viewport_height_px: f32,
    world_pivot: [f32; 3],
    crown_height_m: f32,
    scale: f32,
) -> f32 {
    RadialView::from_view_proj(view_proj, viewport_height_px)
        .and_then(|view| view.projected_px(world_pivot, crown_height_m, scale))
        .unwrap_or(f32::NAN)
}

/// Select the crown detail level for one instance in one view, with hysteresis from `previous`.
#[must_use]
pub fn select_detail(
    proj_px: f32,
    thresholds: DetailThresholds,
    previous: Option<CrownDetail>,
) -> CrownDetail {
    let h = thresholds.hysteresis_px;
    match previous {
        Some(CrownDetail::Full) if proj_px >= thresholds.full_px - h => return CrownDetail::Full,
        Some(CrownDetail::Impostor) if proj_px < thresholds.transition_low_px + h => {
            return CrownDetail::Impostor;
        }
        Some(CrownDetail::Transition)
            if proj_px >= thresholds.transition_low_px - h
                && proj_px < thresholds.transition_high_px + h =>
        {
            return CrownDetail::Transition;
        }
        Some(CrownDetail::Reduced)
            if proj_px >= thresholds.transition_high_px - h && proj_px < thresholds.full_px + h =>
        {
            return CrownDetail::Reduced;
        }
        _ => {}
    }

    if proj_px >= thresholds.full_px {
        CrownDetail::Full
    } else if proj_px >= thresholds.transition_high_px {
        CrownDetail::Reduced
    } else if proj_px >= thresholds.transition_low_px {
        CrownDetail::Transition
    } else {
        CrownDetail::Impostor
    }
}

/// One spatial cell of far-crown octahedral impostors sharing one species atlas pair.
///
/// A crown impostor shades a reconstructed atlas sample directly and has no mesh UV, so it is
/// distinct from [`crate::MaterialReload`]'s mesh material hook contract (which applies to rigid
/// meshes and solid/cutout [`crate::FoliageBatch`] geometry).
#[derive(Clone, Debug)]
pub struct CrownImpostorBatch {
    /// Species identifier (e.g. `"close-spruce"` or `"shoulder-fir"`).
    pub species: String,
    /// Manifest name of the sRGB unlit colour + linear coverage atlas texture.
    pub colour_atlas: String,
    /// Manifest name of the linear object-space normal + normalized depth atlas texture.
    pub data_atlas: String,
    /// Parsed octahedral view table (`crown-views.json`).
    pub view_table: Arc<CrownViewTable>,
    /// Rooted tree instances in this spatial cell.
    pub instances: Vec<FoliageInstance>,
    /// Maximum projected crown height (px) at which this impostor is submitted (top of transition).
    pub max_proj_px: f32,
    /// Hysteresis margin (px) when retaining an active impostor.
    pub hysteresis_px: f32,
    /// Bounded transition band `(low_px, high_px)` where reduced geometry also draws.
    pub transition_band_px: (f32, f32),
    /// Linear base colour tint multiplied with the atlas albedo.
    pub colour_factor: [f32; 4],
    /// Material roughness matching the geometry crown.
    pub roughness: f32,
    /// Fallback wind if no shared [`FoliageWind`] is configured.
    pub wind: [f32; 2],
    /// Whether far impostors cast into Sun cascades.
    pub casts_shadows: bool,
}

/// Foliage workload submitted into one secondary view slot (such as a water basin mirror).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FoliageViewDraws {
    /// Secondary view slot index (`0` or `1`).
    pub slot: usize,
    /// Visible spatial cells in this view.
    pub cells: usize,
    /// Visible foliage instances in this view (geometry + impostor).
    pub instances: u64,
    /// Geometry/cutout instanced draw calls submitted to this view.
    pub geometry_draws: usize,
    /// Octahedral impostor instanced draw calls submitted to this view.
    pub impostor_draws: usize,
    /// Instances drawn in both geometry and impostor inside the transition overlap band.
    pub transition_overlap: u64,
}

/// What one banded geometry batch or crown impostor batch staged this frame (WP20).
///
/// Geometry batches name their index in [`crate::CookedConfig::meshes`], impostor batches theirs
/// in [`crate::CookedConfig::crown_impostors`], so a caller can total any tier of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FoliageBatchDraws {
    /// Index of the batch's placement among the config's meshes or crown impostors.
    pub source: usize,
    /// The batch is a crown impostor batch.
    pub impostor: bool,
    /// Instances staged for the main view, camera-visible.
    pub main: u64,
    /// Instances staged as main-view Sun casters, camera-visible or not.
    pub sun_casters: u64,
    /// Instances staged for every active secondary view together.
    pub secondary: u64,
    /// Camera-visible instances sinking out of their terminal tier.
    pub terminal_fading: u64,
    /// Plants that stopped drawing in one frame while still in view and at least half drawn.
    pub whole_drops: u64,
    /// Impostor Sun casters drawn undissolved into a main Sun layer the paired geometry also
    /// casts into (always zero for geometry batches).
    pub sun_double_casts: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detail_selection_uses_hysteresis_and_bounded_overlap() {
        let t = DetailThresholds::default();
        assert_eq!(select_detail(200.0, t, None), CrownDetail::Full);
        assert_eq!(select_detail(90.0, t, None), CrownDetail::Reduced);
        assert_eq!(select_detail(52.0, t, None), CrownDetail::Transition);
        assert_eq!(select_detail(25.0, t, None), CrownDetail::Impostor);

        // Hysteresis holds Full slightly below full_px.
        assert_eq!(
            select_detail(t.full_px - 2.0, t, Some(CrownDetail::Full)),
            CrownDetail::Full
        );
        // Hysteresis holds Impostor slightly above transition_low_px.
        assert_eq!(
            select_detail(t.transition_low_px + 2.0, t, Some(CrownDetail::Impostor)),
            CrownDetail::Impostor
        );
    }

    #[test]
    fn projected_height_matches_perspective_formula() {
        let fov = 60_f32.to_radians();
        let proj =
            glam::camera::rh::proj::directx::perspective_infinite_reverse(fov, 16.0 / 9.0, 0.1);
        let view = glam::camera::rh::view::look_at_mat4(
            Vec3::new(0.0, 5.0, 20.0),
            Vec3::new(0.0, 5.0, 0.0),
            Vec3::Y,
        );
        let vp = (proj * view).to_cols_array_2d();
        let px = projected_height_px(vp, 720.0, [0.0, 5.0, 0.0], 10.0, 1.0);
        let expected = (10.0 / 20.0) * 0.5 * 720.0 / (fov * 0.5).tan();
        assert!((px - expected).abs() < 1e-2, "px={px} expected={expected}");
    }
}
