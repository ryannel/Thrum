//! Cooked foliage inputs. Meshes, paired UV0 masks and octahedral crown atlases are published
//! together through the existing cook, draw and texture lease paths.

mod atlas;
mod colour;
mod lod;
mod placement;
mod tiers;

pub use atlas::{
    CrownView, CrownViewTable, CrownViewTableError, MAX_CROWN_VIEWS, select_octahedral_triangle,
};
pub use colour::FoliageColourError;
pub(crate) use colour::{PlantColours, WHITE};
pub use lod::{
    CrownDetail, CrownImpostorBatch, DetailThresholds, FoliageBatchDraws, FoliageDetailBand,
    FoliageViewDraws, FoliageWind, projected_height_px, select_detail,
};
pub(crate) use lod::{NEAR_RADIUS_M, RadialView, foliage_cull_volume};
pub use placement::{
    DerivedPlant, DerivedStand, ExclusionBand, MAX_DISPLACEMENT_PER_MPS, MAX_WIND_SPEED_MPS,
    PlantKind, PlantingSample, SeededStandConfig, derive_placements, plant_phase,
    wind_displacement_bound,
};
pub(crate) use tiers::{Cover, PlantTier, TierFault, TierIndex, TierSource, check_transition_band};
pub use tiers::{
    DEFAULT_CROSSOVER_FRACTION, DEFAULT_DISPERSION, FOLIAGE_REFERENCE_HEIGHT_PX, TERMINAL_FADE,
};

/// A stable planting with its origin at the root, in world metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoliageInstance {
    /// Stable identity used for the wind phase, independent of placement order.
    pub id: u64,
    /// Root position in world metres.
    pub root: [f32; 3],
    /// Positive uniform scale.
    pub scale: f32,
    /// Clockwise turn about vertical, seen from above.
    pub yaw_degrees: f32,
}

/// One material and representation shared by the plants in a cooked mesh placement.
/// Callers group these by spatial cell when a stand spans a large area.
///
/// Foliage batches do not support [`crate::MeshPlacement::detail_normal`] (even at zero relief
/// strength); remove the `detail_normal` binding from batch placements, while keeping it on
/// rigid placements in the same [`crate::CookedConfig`].
#[derive(Clone, Debug)]
pub struct FoliageBatch {
    /// Manifest name of the paired linear texture. At UV0, R is stem motion and G is tip motion.
    pub wind_mask: String,
    /// Fixture's held crosswind along world X and Z in metres per second (maximum 12 m/s).
    pub wind: [f32; 2],
    /// Reject alpha below 0.5 in both colour and Sun depth.
    pub cutout: bool,
    /// Rooted plants sharing the mesh, material and wind mask.
    pub instances: Vec<FoliageInstance>,
}

impl FoliageInstance {
    pub(crate) fn placement(self) -> crate::MeshPlacement {
        crate::MeshPlacement::new("", "")
            .scale(self.scale)
            .yaw_degrees(self.yaw_degrees)
            .at(self.root)
    }
}

/// Foliage work actually submitted in the main view, secondary views and Sun depth.
#[derive(Clone, Debug, Default)]
pub struct FoliageDraws {
    /// Instanced geometry/cutout draw calls submitted to the main opaque pass.
    pub forward: usize,
    /// Of the main-view geometry calls, the ones using alpha-tested cutouts.
    pub cutout: usize,
    /// Plants in those visible geometry cells (some plants may be clipped by the GPU).
    pub instances: u64,
    /// Indexed triangles submitted by those geometry calls, before clipping.
    pub triangles: u64,
    /// Instanced draw calls summed over all rendered Sun depth passes (geometry + impostor).
    pub sun: usize,
    /// Visible spatial cells in the main view (geometry + impostor).
    pub cells_visible: usize,
    /// Octahedral impostor instanced draw calls submitted to the main opaque pass.
    pub impostor_draws: usize,
    /// Far crown impostor instances submitted to the main opaque pass.
    pub impostor_instances: u64,
    /// Octahedral impostor draw calls summed over rendered Sun depth passes.
    pub impostor_sun: usize,
    /// Main-view Sun caster instances staged this frame (geometry + impostor), camera-visible
    /// or not, before each Sun layer keeps the ones reaching it.
    pub sun_casters: u64,
    /// Instances drawn in both reduced geometry and impostor inside the transition overlap band.
    pub transition_overlap: u64,
    /// Main-view geometry instances sinking into their roots as they leave their outermost
    /// detail tier (WP19).
    pub terminal_fading: u64,
    /// Vertical pixels of the reference view every detail band was measured against this frame:
    /// 720 × the foliage detail scale, whatever the render extent.
    pub reference_height_px: f32,
    /// Resident GPU texture bytes for leased crown impostor atlases (counted once per atlas).
    pub resident_atlas_bytes: u64,
    /// Per-slot foliage draws submitted to active secondary views (such as water mirrors).
    pub secondary_views: Vec<FoliageViewDraws>,
    /// Main-view plants that stopped drawing in one frame while still in view and at least half
    /// drawn (their kept coverage times root-sink weight): a whole plant switched off (WP20).
    pub whole_drops: u64,
    /// Impostor Sun casters drawn undissolved into a main Sun layer their paired geometry also
    /// casts into; the WP19 hand-off keeps this zero (WP20 audit).
    pub sun_double_casts: u64,
    /// What each banded geometry batch and crown impostor batch staged, in bind order (WP20).
    pub batches: Vec<FoliageBatchDraws>,
    /// Per-frame staging counts, buffer writes and resident staging memory (WP5).
    pub staging: FoliageStagingStats,
}

/// Per-frame staging work and resident staging memory across foliage and crown impostor batches (WP5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FoliageStagingStats {
    /// Total per-plant entry visits this frame across admission, projection, staging,
    /// history maintenance (clears, copies and exit scans) and buffer comparisons.
    pub plants_tested: u64,
    /// Plant model matrices derived from root, scale and yaw during staging this frame.
    pub placements_derived: u64,
    /// Number of `queue.write_buffer` calls to foliage/impostor instance buffers this frame.
    pub instance_buffer_writes: u64,
    /// Total bytes written to foliage/impostor instance buffers this frame.
    pub instance_bytes_written: u64,
    /// Of those writes, the ones to buffers the main view draws. A geometry batch keeps its
    /// off-camera Sun casters behind its visible plants in the same buffer, so one write can
    /// carry bytes for both; it counts here unless it holds Sun casters alone.
    pub main_buffer_writes: u64,
    /// Of those bytes, the main view's visible plants.
    pub main_bytes_written: u64,
    /// Of those writes, the ones holding Sun casters alone.
    pub sun_buffer_writes: u64,
    /// Of those bytes, plants staged for the Sun alone.
    pub sun_bytes_written: u64,
    /// Of those writes, the ones to secondary-view buffers.
    pub secondary_buffer_writes: u64,
    /// Of those bytes, the secondary views' plants.
    pub secondary_bytes_written: u64,
    /// Elapsed CPU time spent in foliage and impostor staging this frame, in nanoseconds.
    pub staging_cpu_ns: u64,
    /// Spatial groups visited during candidate discovery this frame.
    pub groups_visited: u64,
    /// Distinct batch entries visited across admission and staging this frame.
    pub distinct_entries_visited: u64,
    /// Entry visits attributable to main-view admission, projection and staging.
    pub main_entry_visits: u64,
    /// Entry visits attributable to secondary-view admission, projection and staging.
    pub secondary_entry_visits: u64,
    /// Entry visits attributable to Sun-caster staging.
    pub sun_entry_visits: u64,
    /// Entry visits in history clears, copies and exit scans.
    pub history_entry_visits: u64,
    /// Entry visits in buffer equality comparisons.
    pub comparison_entry_visits: u64,
    /// One-time bind and spatial index build time for this bound publication, in nanoseconds.
    pub bind_cpu_ns: u64,
    /// Resident CPU bytes for prepared per-entry placement data.
    pub prepared_bytes: u64,
    /// Resident CPU bytes for planting colours by ID.
    pub colour_bytes: u64,
    /// Resident CPU bytes for spatial group indices.
    pub index_bytes: u64,
    /// Peak staging scratch buffer bytes retained/allocated.
    pub peak_scratch_bytes: u64,
    /// Total GPU instance buffer bytes allocated for foliage and impostor batches.
    pub gpu_instance_buffer_bytes: u64,
}

impl FoliageStagingStats {
    /// Count one write of a buffer holding `main` bytes of visible plants, then `sun` bytes of
    /// plants staged for the Sun alone.
    pub(crate) fn wrote_main(&mut self, main: usize, sun: usize) {
        self.instance_buffer_writes += 1;
        self.instance_bytes_written += (main + sun) as u64;
        self.main_buffer_writes += u64::from(main > 0);
        self.sun_buffer_writes += u64::from(main == 0);
        self.main_bytes_written += main as u64;
        self.sun_bytes_written += sun as u64;
    }

    /// Count one write of a secondary view's buffer.
    pub(crate) fn wrote_secondary(&mut self, bytes: usize) {
        self.instance_buffer_writes += 1;
        self.instance_bytes_written += bytes as u64;
        self.secondary_buffer_writes += 1;
        self.secondary_bytes_written += bytes as u64;
    }
}

/// Rasterized sample counts from a diagnostic forward replay without depth rejection.
#[derive(Clone, Copy, Debug, Default)]
pub struct FoliageCoverage {
    /// Captured render viewport in pixels.
    pub extent: [u32; 2],
    /// Number of projected candidates, including the empty parts of cutout cards.
    pub candidate_fragments: u64,
    /// Candidates surviving the same alpha test as the shading pass.
    pub covered_fragments: u64,
    /// Unique pixels touched by one or more surviving samples.
    pub covered_pixels: u64,
}
