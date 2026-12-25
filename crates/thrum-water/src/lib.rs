//! Shared water, lit by the scene's lent environment. The host owns all clocks and submission.
/// The render projection of ground stores.
mod canopy;
mod column;
mod crest;
mod falls;
pub use falls::FallsProfile;
mod flow;
mod river_work;
pub use river_work::RiverWorkTap;
mod surveyed_flow;
pub use flow::RiverInspection;
pub use surveyed_flow::{BandSupport, SurveyedFlow};
pub mod foam;
#[cfg(test)]
mod fresnel_tests;
pub mod interaction;
pub mod liquid;
mod live_waves;
pub mod map_gpu;
mod optics;
mod overlay;
mod prepare;
pub mod quality;
pub mod query;
mod rain;
pub use rain::{RainImpactReport, SpatialRain};
mod records;
#[cfg(test)]
mod sampling_tests;
mod sight;
mod surf;
mod underwater;
pub use underwater::history::LensTap;
mod wave_history;
mod wave_quality;
pub mod wet_ground;

mod caustics;

pub use caustics::{CausticProjection, CausticTap, shafts::ShaftTap};
pub use live_waves::{ForcingWitness, LiveForcing};
pub use optics::{BodyBounds, Cavity, GatherTap, Optics, OpticsBodies, OpticsPaths};
pub use overlay::{FieldOverlay, OverlaySelection};
use std::sync::{Arc, Mutex};
pub use surf::cache::{SurfTap, SurfWitness};
use thrum_render::contribution::{
    ContributionFrame, ContributionPasses, EffectGraph, QualityError, QualityInvalidation,
    QualityKnob, QualitySettings, SceneContribution, SceneSurface,
};
use thrum_sea::display_seconds;
use thrum_sea_model::Spectrum;
use thrum_water_model::Map;

/// The surface pass's timing name.
pub const SURFACE_PASS: &str = "water surface";
/// The view-local falling rain streaks pass's timing name.
pub const RAIN_STREAKS_PASS: &str = "rain streaks";
/// Rain depth and canopy evaluator used by the surface and its conformance tests.
pub const RAIN_GAIN_WGSL: &str = concat!(
    include_str!("canopy.wgsl"),
    include_str!("rain_gain.wgsl"),
    include_str!("rain_intervals.wgsl"),
);
/// The mirror projection used by the water fragment and target conformance probes.
pub const MIRROR_PROJECTION_WGSL: &str = include_str!("optics/mirror/projection.wgsl");

/// Production flat mirror sampling shared by the device proofs.
#[doc(hidden)]
pub const MIRROR_SHARP_WGSL: &str = concat!(
    include_str!("optics/mirror/depth.wgsl"),
    include_str!("optics/mirror/sharp.wgsl")
);
const VIEW_RECORDS: &str = include_str!("view.wgsl");

/// Physical and mesh settings. Named sea states belong to the game.
#[derive(Clone, Copy, Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "individual water capabilities are independently admitted"
)]
pub struct Profile {
    /// Ambient wave field configuration.
    pub waves: thrum_sea::Profile,
    /// Omit the ambient wave field and its prepared resources. The map and
    /// interaction waves remain available. Surf requires the ambient field.
    pub omit_waves: bool,
    /// Minimum wavelength in metres for body forces. Whole wind bands below it
    /// are display-only. None admits all bands.
    pub smallest_force_wavelength_m: Option<f64>,
    /// Deep-water backscatter divided by extinction, RGB in zero through one.
    /// The game supplies its water type; the default is a pure absorber.
    pub deep_scatter: [f32; 3],
    /// Optional see-through water and screen-space reflections.
    pub optics: Option<Optics>,
    /// Allow level water to reflect off-screen opaque scenery. Requires scene reflection in optics.
    pub scene_mirror: bool,
    /// Suppress the standing rain film even when a hollows wetness provider is installed.
    /// The forward wet material and ordinary shore film can still be enabled.
    pub omit_standing_film: bool,
    /// Compose the view through water when some of the lens is submerged. Requires optics.
    pub underwater: bool,
    /// Draw underwater Sun focusing when the scene prepares this capability.
    pub caustics: bool,
    /// March the modulated Sun beam through submerged camera paths. Requires the Sun-path provider.
    pub shafts: bool,
    /// Optional body query capacity and age limits.
    pub query: Option<query::QueryLimits>,
    /// Optional interaction waves and their capacity.
    pub interaction: Option<interaction::Limits>,
    /// Give sub-metre source waves their own 2 cm interaction level. Requires interaction waves.
    pub fine_interaction: bool,
    /// Maximum renewal period of carried detail in a current. None selects four seconds.
    pub carriage_period: Option<std::time::Duration>,
    /// Draw view-local falling rain streaks from the committed rain interval and shelter.
    pub rain_streaks: bool,
}

/// Invalid water configuration or unavailable preparation dependency.
#[derive(Debug)]
pub enum WaterError {
    /// A previous map writer panicked while holding its lock.
    UnavailableMap,
    /// The selected body index does not exist in this map.
    UnknownBody(usize),
    /// The open-sea constructor requires a sea.
    UnsupportedBody,
    /// A physical wave input is outside the supported domain.
    InvalidSpectrum(String),
    /// The water type contains a nonfinite or out-of-range coefficient.
    InvalidOptics,
    /// The map supplied a nonfinite level.
    InvalidLevel,
    /// The map cannot be represented by this GPU profile.
    UnsupportedMap(&'static str),
    /// Interaction capacities exceed the supported implementation limits.
    InvalidInteractionLimits,
    /// Fall records do not match the map or the declared physical settings.
    InvalidFalls,
    /// The map refused a named fall.
    FallMap(thrum_water_model::WaterError),
    /// Surface detail cannot renew at a zero period.
    InvalidCarriagePeriod,
    /// A declared force wavelength was zero, negative or nonfinite.
    InvalidForceWavelength,
    /// Caustics need either the ambient field or interaction waves.
    MissingCausticWaves,
}
impl std::fmt::Display for WaterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnavailableMap => f.write_str("water map lock is poisoned"),
            Self::UnknownBody(index) => write!(f, "water body {index} is absent from the map"),
            Self::UnsupportedBody => f.write_str("this surface profile requires a sea body"),
            Self::InvalidSpectrum(reason) => write!(f, "water spectrum: {reason}"),
            Self::InvalidOptics => {
                f.write_str("water optical coefficients and reflection controls are outside their supported range")
            }
            Self::InvalidLevel => f.write_str("water level must be finite"),
            Self::UnsupportedMap(reason) => f.write_str(reason),
            Self::InvalidFalls => f.write_str("falls require mapped water, valid settings and a unique river with fall records"),
            Self::FallMap(error) => write!(f, "{}: {}", error.name, error.reason),
            Self::InvalidCarriagePeriod => f.write_str("carriage period must be positive"),
            Self::InvalidForceWavelength => f.write_str("smallest force wavelength must be finite and positive"),
            Self::MissingCausticWaves => f.write_str("caustics require ambient or interaction waves"),
            Self::InvalidInteractionLimits => {
                f.write_str("interaction requires 1–16 solves and at most 64 sources of each kind; the fine level requires interaction")
            }
        }
    }
}
impl std::error::Error for WaterError {}

/// A submitted secondary view of scenery reflected about a water level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MirrorViewDraw {
    /// Reflecting plane height in world metres.
    pub level: f32,
    /// Pixel dimensions of the secondary viewport.
    pub extent: [u32; 2],
}

/// Preparation facts read by diagnostics without retaining GPU resources.
#[derive(Clone, Debug, Default)]
pub struct WaterReport {
    /// The quality selection asked for and the one that runs, at the last preparation.
    pub quality: Option<quality::Resolved>,
    /// Allocated ray projection after checking device limits. Absent when caustics are off.
    pub caustic_projection: Option<CausticProjection>,
    /// Resolved water and wave kernel path. No value before successful preparation.
    pub kernel_path: Option<&'static str>,
    /// Prepared vertices, including the horizon skirt.
    pub vertices: u32,
    /// Prepared vertices by water body, in declaration order.
    pub bodies: Vec<(String, u32)>,
    /// Hollow vertices referenced by the surface submission, including shore margins.
    pub hollow_surface_vertices: u32,
    /// Actual allocation sizes, keyed by resource name.
    pub resources: Vec<(String, u64)>,
    /// Fragment-stage sampled textures used by the prepared rain water surface.
    pub surface_sampled_textures: Option<usize>,
    /// Whether the surface's direct Sun reads the scene's Ground band at the water. `None`
    /// when the scene has no Ground band; `Some(false)` when the surface's own bindings with
    /// the band's exceed a per-stage limit of the device, so the band's fog above the water
    /// does not dim its Sun.
    pub surface_reads_ground_band: Option<bool>,
    /// Last submitted interaction counters, when enabled.
    pub interaction: Option<interaction::Report>,
    /// Whether the last submitted lens admitted underwater composition, when enabled.
    pub underwater_admitted: Option<bool>,
    /// Whether the last submitted lens had an accepted predecessor at
    /// the current capacity, independent of dry or wet admission.
    pub lens_history_valid: Option<bool>,
    /// Last submitted foam counters, when enabled.
    pub foam: Option<foam::Report>,
    /// Serial of the pattern last used by a history-advancing submission.
    pub foam_pattern: Option<u64>,
    /// Number of submitted changes to the bound foam pattern.
    pub foam_pattern_invalidations: u64,
    /// Live drops in the two submitted rain bands, when prepared.
    pub rain_drops: Option<[usize; 2]>,
    /// Coupled near-field events when a physical rain domain is attached.
    pub rain_impacts: Option<RainImpactReport>,
    /// Whether the most recently submitted view evaluated the flow bands.
    pub flow_bands_ran: Option<bool>,
    /// Seconds since the flow evaluation used on the submitted surface.
    pub submitted_flow_age: Option<f64>,
    /// Display time, in water seconds, at the most recently accepted submission.
    pub water_seconds: Option<f64>,
    /// Display time at the preceding accepted submission, including a held view.
    pub prior_water_seconds: Option<f64>,
    /// Depth policy on the most recent view with a prepared river field.
    pub river_depth: Option<quality::RiverDepth>,
    /// Tick submissions that evaluated the flow field for posted query points.
    pub flow_query_evaluations: u64,
    /// Ambient bands evaluated by the last history-advancing view, coarse to fine.
    pub submitted_wind_bands: Option<[bool; 3]>,
    /// Whether that view evaluated the display's long-wave cache.
    pub submitted_long_cache: Option<bool>,
    /// Whether the last history-advancing surface used its submitted predecessor.
    pub submitted_surface_history_valid: Option<bool>,
    /// Revision and target band variances drawn by the last submitted live-forcing view.
    pub submitted_forcing: Option<(u64, [f64; 4])>,
    /// Identifies the wave and shelter targets selected by the last submitted view.
    pub submitted_forcing_witness: Option<ForcingWitness>,
    /// Index count of the selected surface topology, before per-view culling.
    pub submitted_surface_indices: Option<usize>,
    /// Colour indices sent to the primary surface pipelines after ownership
    /// and view culling. Excludes the depth replay and separate hollow tiles.
    pub drawn_surface_indices: Option<usize>,
    /// Indices replayed for opaque sheet depth in the same surface pass.
    /// Zero on the single-draw path. Absent before submission.
    pub drawn_depth_indices: Option<usize>,
    /// Viewports requested by the last submitted water surface, in slot order.
    /// The outer option is absent when mirror resources were omitted.
    pub submitted_mirrors: Option<[Option<MirrorViewDraw>; 2]>,
    /// Whether the last submitted mirror selection used matching opaque depth.
    pub submitted_mirror_visibility: bool,
}

// Open wind crests and plunging sheets supply different spray sources.
// Plain surf and flow do not need the particle tail.
enum FoamSource {
    OpenWater,
    Surf,
    Plunging,
    Flow,
}

/// The Sun-path receiver for a scene that may get [`Water`] with caustics while it runs. It
/// declares no shader binding until then.
#[must_use]
pub fn dormant_sun_path() -> thrum_render::sun_path::SunPathProvider {
    caustics::provider().disabled()
}

/// A single contribution containing the ambient passes and the displaced surface.
pub struct Water {
    report: Arc<Mutex<WaterReport>>,
    map: Arc<Mutex<Map>>,
    mapped: bool,
    body: usize,
    spectrum: Spectrum,
    live_waves: Option<live_waves::LiveWaves>,
    overlay: Option<OverlaySelection>,
    recorded_overlay: u32,
    crest_wind: Option<[f32; 2]>,
    recorded_crest: crest::Crests,
    previous_crest: Option<crest::Crests>,
    recorded_forcing: Option<ForcingWitness>,
    long_variances: [[f32; 4]; 8],
    recovery: [[f32; 4]; 3],
    full_long_covariance: [f32; 3],
    height_rms: f32,
    mirror_roughness: optics::MirrorRoughness,
    layer_heights: [f32; 4],
    force_heights: [f32; 4],
    display_only: [bool; 3],
    raised: wave_quality::Raised,
    sheets: sight::Sheets,
    offshore_base: [f32; 2],
    offshore_displacement: [f32; 2],
    foam_source: FoamSource,
    surf_cache_bounds: Option<[f32; 3]>,
    lens_horizontal: f64,
    surf_reach: f32,
    /// What the effective profile is resolved from: the scene's own profile.
    requested: Profile,
    /// The scene's profile with the presentation capabilities the quality selection leaves off.
    profile: Profile,
    quality: quality::Resolved,
    projection: CausticProjection,
    quality_support: quality::Support,
    quality_request: quality::Control,
    carried: Option<Box<prepare::Carried>>,
    query: Option<query::QueryMailbox>,
    interaction: Option<interaction::Mailbox>,
    interaction_tap: Option<interaction::WitnessTap>,
    foam: Option<foam::Whitewater>,
    foam_tap: Option<foam::Tap>,
    falls: Option<falls::Falls>,
    surf_tap: Option<SurfTap>,
    river_tap: Option<RiverWorkTap>,
    caustic_tap: Option<CausticTap>,
    lens_tap: Option<LensTap>,
    shaft_tap: Option<ShaftTap>,
    gather_tap: Option<GatherTap>,
    foam_pattern: Option<thrum_asset_gpu::ProductLease>,
    opaque: OpticsBodies,
    underwater: Option<underwater::Underwater>,
    prepared: Option<prepare::Prepared>,
    rain_quality: Option<QualitySettings>,
    spatial_rain: Option<SpatialRain>,
    light_quality: Option<QualitySettings>,
    optics_quality: Option<QualitySettings>,
    mirror_quality: Option<QualitySettings>,
    foam_quality: Option<QualitySettings>,
    cache_quality: QualitySettings,
    submitted_cache_levels: u32,
    submitted_mesh_density: u32,
    cache_cadence: wave_quality::Cadence,
    cascade_cadence: wave_quality::Cadence,
    flow: Option<flow::Flow>,
    flow_query_pending: Option<f64>,
    rivers_enabled: bool,
    previous: Option<records::Presentation>,
    recorded: Option<records::Presentation>,
    invalid: bool,
}
// A mapped scene may start with a hollows body anywhere in world space.
// Its reference row is needed for shared surface parameters. Each tile still
// reads its own level from the map.
fn reference_row(map: &Map, body: usize) -> thrum_water_model::Row {
    let point = match &map.body(body).expect("prepared water body").kind {
        thrum_water_model::BodyKind::Hollows(hollows) => {
            let (origin, spacing, _) = hollows.lattice();
            origin.map(|axis| axis + 0.5 * spacing)
        }
        _ => [0.0; 2],
    };
    map.row(body, point)
}

impl Water {
    /// Declare a sea surface for the selected map body. Stage changes are read at frame boundaries.
    /// # Errors
    /// Rejects nonfinite map samples or unsupported wave configurations during preparation.
    pub fn new(
        map: Arc<Mutex<Map>>,
        body: usize,
        spectrum: Spectrum,
        profile: Profile,
    ) -> Result<Self, WaterError> {
        Self::configure(map, body, spectrum, profile, false)
    }

    /// Draw every body of the map on the same wave field and surface pass.
    /// Geometry is kept separate by body, while ownership comes from the map.
    ///
    /// # Errors
    /// Rejects an empty map or invalid spectrum or water type.
    pub fn mapped(
        map: Arc<Mutex<Map>>,
        spectrum: Spectrum,
        profile: Profile,
    ) -> Result<Self, WaterError> {
        Self::configure(map, 0, spectrum, profile, true)
    }

    /// Read a tick-published sea field and its paired shelter for a sea, basin or authored chart.
    /// The game seeds the field at tick zero, before the first rendered view.
    ///
    /// # Errors
    /// Requires ambient waves and excludes hollows, prepared surf, flow bands, rain and interaction waves.
    pub fn with_live_waves(
        mut self,
        field: Arc<Mutex<Option<LiveForcing>>>,
    ) -> Result<Self, WaterError> {
        let map = self.map.lock().map_err(|_| WaterError::UnavailableMap)?;
        if self.profile.omit_waves
            || map.surf_profile().is_some()
            || (0..)
                .map_while(|id| map.body(id))
                .any(|body| matches!(body.kind, thrum_water_model::BodyKind::Hollows(_)))
            || self.interaction.is_some()
            || self.rain_quality.is_some()
            || self.flow.is_some()
        {
            return Err(WaterError::InvalidSpectrum(
                "live forcing requires sea, basins or authored charts without surf, flow bands, rain or interaction waves".into(),
            ));
        }
        drop(map);
        if let Some(query) = &mut self.query {
            query.set_live_forcing(Arc::clone(&field), self.display_only);
        }
        self.live_waves = Some(live_waves::LiveWaves::new(field));
        self.apply_quality();
        Ok(self)
    }

    /// Connect a committed physical rain domain to the water map and
    /// its view. Query exposure and the display read the same provider.
    /// # Errors
    /// Requires rain bands, ambient waves and a working map.
    pub fn with_spatial_rain(mut self, field: SpatialRain) -> Result<Self, WaterError> {
        let mut map = self.map.lock().map_err(|_| WaterError::UnavailableMap)?;
        let Some(model) = map.rain().filter(|_| self.rain_quality.is_some()) else {
            return Err(WaterError::UnsupportedMap(
                "spatial rain requires rain bands",
            ));
        };
        let model = model.clone().with_exposure(Arc::new(field.clone()));
        map.set_rain(Some(model));
        drop(map);
        self.rain_quality = Some(rain::quality(true));
        self.spatial_rain = Some(field);
        self.profile.rain_streaks = true;
        self.requested.rain_streaks = true;
        Ok(self)
    }

    /// Prepare the optional post-reconstruction field overlay for this surface.
    #[must_use]
    pub fn with_field_overlay(mut self, selection: OverlaySelection) -> Self {
        if let Some(query) = &self.query {
            query.inspect(selection.clone());
        }
        self.overlay = Some(selection);
        self
    }

    /// Shape the resolved crests of a still-water surface with a fixed wind.
    /// Use the same wind the scene supplies to its wave spectrum and foam.
    /// A live forcing field supplies its own wind whenever it publishes a view.
    #[must_use]
    pub fn with_crest_wind(mut self, metres_per_second: [f32; 2]) -> Self {
        let [x, z] = metres_per_second;
        if !self.profile.omit_waves && x.hypot(z).is_finite() && x.hypot(z) > 8.0 {
            self.crest_wind = Some(metres_per_second);
        }
        self.apply_quality();
        self
    }

    /// Whether the crest spray of thrown water is emitted and drawn at the resolved quality.
    fn spray(&self) -> bool {
        !self.quality.absent.contains(&quality::Setting::ThrownWater)
            && self.quality.runs.level(quality::Setting::ThrownWater) > 0
    }

    /// Draw the water at a quality preset, or at a level for each quality setting. With none
    /// named the water is [`quality::Preset::High`]. The physical profile, and so every body
    /// query's answer, is the same at every selection.
    ///
    /// # Panics
    /// If a previous holder of the water's quality request panicked.
    #[must_use]
    pub fn with_quality(mut self, selection: impl Into<quality::Selection>) -> Self {
        self.quality_request
            .0
            .lock()
            .expect("water quality request")
            .selection = None;
        self.quality.asked = selection.into();
        self.apply_quality();
        self
    }

    /// Select how refracted rays deliver light to the bed. The surface,
    /// receiver, depth planes and subsequent optical filtering stay shared.
    #[must_use]
    pub fn with_caustic_projection(mut self, projection: CausticProjection) -> Self {
        self.projection = projection;
        self
    }

    /// The quality selection asked for and the one that runs. Before the first preparation it
    /// is resolved with no device limit.
    #[must_use]
    pub fn quality(&self) -> &quality::Resolved {
        &self.quality
    }

    /// A handle that asks for another quality selection while the water runs. The host
    /// re-prepares the water's presentation before its next frame and resets reconstruction
    /// history; the tick's state (interaction waves, the query's mailbox and ring, and the foam
    /// stocks) is kept.
    #[must_use]
    pub fn quality_control(&self) -> quality::Control {
        self.quality_request.clone()
    }

    fn present(&self) -> quality::Present {
        quality::Present {
            optics: self.requested.optics.is_some(),
            mirrors: self.requested.scene_mirror,
            caustics: self.requested.caustics,
            shafts: self.requested.shafts,
            foam: self.foam.is_some(),
            thrown_water: self.foam.is_some()
                && (self.requested.interaction.is_some()
                    || match self.foam_source {
                        FoamSource::Plunging => true,
                        FoamSource::OpenWater => {
                            self.crest_wind.is_some() || self.live_waves.is_some()
                        }
                        FoamSource::Surf | FoamSource::Flow => false,
                    }),
        }
    }

    /// Compute the effective profile for a device's quality support without mutating accepted state.
    #[cfg(not(target_arch = "wasm32"))]
    fn effective_profile_for(&self, support: quality::Support) -> Profile {
        if self.quality_support == support {
            return self.profile;
        }
        let resolved = quality::resolve(self.quality.asked, self.present(), support);
        let runs = resolved.runs;
        let mut profile = self.requested;
        profile.scene_mirror &= runs.level(quality::Setting::Reflections) > 0;
        profile.caustics &= runs.level(quality::Setting::Caustics) > 0;
        profile.shafts &= runs.level(quality::Setting::Shafts) > 0;
        profile
    }

    /// Resolve the asked selection and set the effective profile and every knob from it.
    fn apply_quality(&mut self) {
        let resolved = quality::resolve(self.quality.asked, self.present(), self.quality_support);
        let runs = resolved.runs;
        let mut profile = self.requested;
        profile.scene_mirror &= runs.level(quality::Setting::Reflections) > 0;
        profile.caustics &= runs.level(quality::Setting::Caustics) > 0;
        profile.shafts &= runs.level(quality::Setting::Shafts) > 0;
        self.profile = profile;
        self.light_quality = profile
            .caustics
            .then(|| quality::shape(&caustics::quality::settings(profile.shafts), runs));
        self.optics_quality = profile
            .optics
            .map(|_| quality::shape(&optics::quality_settings(), runs));
        self.mirror_quality = profile
            .scene_mirror
            .then(|| quality::shape(&optics::mirror::quality(), runs));
        self.foam_quality = self
            .foam
            .as_ref()
            .map(|_| quality::shape(&foam::quality(), runs));
        self.cache_quality = quality::shape(&wave_quality::settings(), runs);
        self.quality = resolved;
    }

    #[expect(
        clippy::too_many_lines,
        reason = "validated profile and prepared water capability state are constructed together"
    )]
    fn configure(
        map: Arc<Mutex<Map>>,
        body: usize,
        spectrum: Spectrum,
        mut profile: Profile,
        mapped: bool,
    ) -> Result<Self, WaterError> {
        if profile
            .smallest_force_wavelength_m
            .is_some_and(|wavelength| !wavelength.is_finite() || wavelength <= 0.0)
        {
            return Err(WaterError::InvalidForceWavelength);
        }
        if profile.omit_waves && profile.caustics && profile.interaction.is_none() {
            return Err(WaterError::MissingCausticWaves);
        }
        let spectrum = if profile.omit_waves {
            Spectrum::still()
        } else {
            spectrum
        };
        if profile
            .carriage_period
            .is_some_and(|period| period.is_zero())
        {
            return Err(WaterError::InvalidCarriagePeriod);
        }
        if (profile.fine_interaction && profile.interaction.is_none())
            || profile.interaction.is_some_and(|limits| {
                limits.bodies > 64 || limits.impulses > 64 || !(1..=16).contains(&limits.solves)
            })
        {
            return Err(WaterError::InvalidInteractionLimits);
        }
        profile.optics = profile.optics.filter(|optics| optics.paths.any());
        if (profile.scene_mirror
            && !profile
                .optics
                .is_some_and(|optics| optics.paths.scene_reflection))
            || (profile.underwater
                && !profile
                    .optics
                    .is_some_and(|optics| optics.paths.see_through))
            || profile.optics.is_some_and(|optics| !optics.valid())
            || profile
                .deep_scatter
                .iter()
                .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
        {
            return Err(WaterError::InvalidOptics);
        }
        let long_waves =
            thrum_sea_model::LongWaves::new(spectrum.long.clone(), profile.waves.choppiness)
                .map_err(|e| WaterError::InvalidSpectrum(format!("long waves: {e:?}")))?;
        let contraction =
            thrum_sea_model::contraction_bound(&spectrum.long, profile.waves.choppiness)
                .map_err(|e| WaterError::InvalidSpectrum(format!("long waves: {e:?}")))?;
        if contraction >= thrum_sea::LONG_WAVE_CONTRACTION_LIMIT {
            return Err(WaterError::InvalidSpectrum(
                "ambient long-wave contraction must be below 0.9".into(),
            ));
        }
        if spectrum.long.len() > column::COMPONENT_LIMIT
            || !spectrum.tail_slope_variance.is_finite()
            || spectrum.tail_slope_variance < 0.0
        {
            return Err(WaterError::InvalidSpectrum(
                "requires at most 192 long components and finite nonnegative slope variance".into(),
            ));
        }
        let guard = map.lock().map_err(|_| WaterError::UnavailableMap)?;
        let declaration = guard.body(body).ok_or(WaterError::UnknownBody(body))?;
        if !mapped && !matches!(declaration.kind, thrum_water_model::BodyKind::Sea) {
            return Err(WaterError::UnsupportedBody);
        }
        let row = reference_row(&guard, body);
        let offshore_displacement = offshore_bound(&spectrum, profile.waves.choppiness);
        let lens_ambient = lens_ambient_reach(&spectrum, profile.waves.choppiness);
        let lens_horizontal = guard
            .surf_profile()
            .map_or(f64::from(lens_ambient), |surf| {
                surf_horizontal(surf, &spectrum, lens_ambient, profile.waves.choppiness)
            });
        // The lens filters short waves. Raster visibility needs the full
        // ambient bound, plus shoaling, throw and any overturning sheet.
        let surf_reach = guard.surf_profile().map_or(0.0, |surf| {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "round outward to GPU metres"
            )]
            let reach = surf_horizontal(surf, &spectrum, 0.0, profile.waves.choppiness) as f32;
            reach.next_up()
        });
        let surf_cache_bounds = if profile.interaction.is_none() {
            surf_cache_bounds(
                &guard,
                &spectrum,
                offshore_displacement,
                profile.waves.choppiness,
            )
        } else {
            None
        };
        let rain_quality =
            (!profile.omit_waves && guard.rain().is_some()).then(|| rain::quality(false));
        let flow = (!profile.omit_waves && mapped && guard.flow_bands().is_some())
            .then(|| flow::Flow::new(&guard));
        let foam_source = if flow.is_some() {
            FoamSource::Flow
        } else if mapped
            && !profile.omit_waves
            && let Some(surf) = guard.surf_profile()
        {
            if surf.section.breaker().is_some() {
                FoamSource::Plunging
            } else {
                FoamSource::Surf
            }
        } else {
            FoamSource::OpenWater
        };
        drop(guard);
        if !row.level.is_finite() {
            return Err(WaterError::InvalidLevel);
        }
        let layer_heights = records::layer_heights(&spectrum);
        let display_only = spectrum.cascades.each_ref().map(|band| {
            band.longest_wavelength()
                .zip(profile.smallest_force_wavelength_m)
                .is_some_and(|(longest, cutoff)| longest < cutoff)
        });
        let mut force_heights = layer_heights;
        for (visual, height) in display_only.into_iter().zip(&mut force_heights[1..]) {
            if visual {
                *height = 0.0;
            }
        }
        let underwater = profile
            .underwater
            .then(|| underwater::Underwater::new(long_waves.clone(), &spectrum, layer_heights));
        let query = profile
            .query
            .filter(|limits| limits.points != 0)
            .map(|limits| {
                let mailbox =
                    query::QueryMailbox::new(limits, Arc::clone(&map), long_waves, force_heights);
                if rain_quality.is_some() {
                    let variance = |band: &[thrum_sea_model::Component]| {
                        band.iter().map(|wave| 0.5 * wave.amplitude.powi(2)).sum()
                    };
                    let variances = [
                        variance(&spectrum.long),
                        variance(spectrum.cascades[0].components()),
                        variance(spectrum.cascades[1].components()),
                        variance(spectrum.cascades[2].components()),
                    ];
                    mailbox.with_rain(
                        std::array::from_fn(|i| {
                            if force_heights[i] > 0.0 {
                                variances[i]
                            } else {
                                0.0
                            }
                        }),
                        profile.carriage_period,
                        flow.is_some(),
                    )
                } else {
                    mailbox
                }
            });
        let mut water = Self {
            report: Arc::default(),
            map,
            mapped,
            body,
            live_waves: None,
            overlay: None,
            recorded_overlay: 0,
            crest_wind: None,
            recorded_crest: bytemuck::Zeroable::zeroed(),
            previous_crest: None,
            recorded_forcing: None,
            long_variances: records::long_variances(&spectrum.long),
            recovery: {
                let bands = records::recovery::moments(&spectrum);
                records::recovery::blend(bands, bands, 0.0)
            },
            full_long_covariance: records::long_covariance(&spectrum.long, 0.0),
            height_rms: records::height_rms(&spectrum),
            mirror_roughness: profile
                .optics
                .map_or_else(optics::MirrorRoughness::default, |_| {
                    optics::MirrorRoughness::new(
                        &spectrum,
                        profile.waves.choppiness,
                        layer_heights[3],
                    )
                }),
            layer_heights,
            force_heights,
            display_only,
            raised: wave_quality::Raised::default(),
            sheets: sight::Sheets::default(),
            offshore_base: offshore_displacement,
            offshore_displacement,
            foam_source,
            surf_cache_bounds,
            lens_horizontal,
            surf_reach,
            underwater,
            spectrum,
            requested: profile,
            profile,
            quality: quality::Resolved::default(),
            quality_support: quality::Support::default(),
            quality_request: quality::Control::default(),
            projection: CausticProjection::default(),
            carried: None,
            query,
            interaction: profile
                .interaction
                .map(|limits| interaction::Mailbox::new(limits, profile.fine_interaction)),
            interaction_tap: None,
            foam: None,
            foam_tap: None,
            falls: None,
            surf_tap: None,
            river_tap: None,
            caustic_tap: None,
            lens_tap: None,
            shaft_tap: None,
            gather_tap: None,
            foam_pattern: None,
            opaque: OpticsBodies::default(),
            prepared: None,
            rain_quality,
            spatial_rain: None,
            light_quality: profile
                .caustics
                .then(|| caustics::quality::settings(profile.shafts)),
            optics_quality: profile.optics.map(|_| optics::quality_settings()),
            mirror_quality: profile.scene_mirror.then(optics::mirror::quality),
            foam_quality: None,
            cache_quality: wave_quality::settings(),
            submitted_cache_levels: 0,
            submitted_mesh_density: 0,
            cache_cadence: wave_quality::Cadence::default(),
            cascade_cadence: wave_quality::Cadence::default(),
            flow,
            flow_query_pending: None,
            rivers_enabled: true,
            previous: None,
            recorded: None,
            invalid: true,
        };
        water.apply_quality();
        Ok(water)
    }
    /// Register the profile's direct-Sun receiver even when launching with caustics off.
    /// A disabled registration declares no shader bindings or resources.
    #[must_use]
    pub fn sun_path_provider(&self) -> Option<thrum_render::sun_path::SunPathProvider> {
        self.requested.caustics.then(|| {
            if self.profile.caustics {
                caustics::provider()
            } else {
                caustics::provider().disabled()
            }
        })
    }

    /// Read-only preparation report handle; no per-frame polling is required by the water.
    pub fn report(&self) -> Arc<Mutex<WaterReport>> {
        Arc::clone(&self.report)
    }
    /// Tick-page writer and answer mailbox for query-enabled water.
    pub fn query_mailbox(&self) -> Option<query::QueryMailbox> {
        self.query.clone()
    }
    /// Tick-page writer for body reactions and impacts.
    pub fn interaction_mailbox(&self) -> Option<interaction::Mailbox> {
        self.interaction.clone()
    }
    /// Select a single control for a paired river cost inspection.
    /// This does not change the play quality settings.
    ///
    /// # Errors
    /// Requires a registered river with flow, before device preparation.
    pub fn inspect_river(&mut self, control: RiverInspection) -> Result<(), &'static str> {
        if self.prepared.is_some() {
            return Err("select the inspection before preparation");
        }
        let flow = self
            .flow
            .as_mut()
            .ok_or("inspection requires a flow field")?;
        flow.inspection = Some(control);
        Ok(())
    }

    /// Attach a diagnostic receiver before transferring the contribution to the host.
    pub fn tap_interaction(&mut self) -> interaction::WitnessTap {
        self.interaction_tap
            .get_or_insert_with(Default::default)
            .clone()
    }
    /// Declare the falls of the named map rivers, using the corresponding stored samples.
    ///
    /// # Errors
    /// Refuses unmapped water, missing or duplicate rivers, invalid settings and empty fall records.
    pub fn enable_falls(
        &mut self,
        records: Vec<(usize, thrum_water_model::FallSamples)>,
        profile: FallsProfile,
    ) -> Result<(), WaterError> {
        let map = self.map.lock().map_err(|_| WaterError::UnavailableMap)?;
        let mut seen = std::collections::BTreeSet::new();
        if !self.mapped
            || !profile.valid()
            || records.is_empty()
            || records.iter().any(|(river, record)| {
                !seen.insert(*river)
                    || !map
                        .river(*river)
                        .is_some_and(|river| river.gauges == record.gauges())
                    || record.segment_capacity() == 0
            })
        {
            return Err(WaterError::InvalidFalls);
        }
        for (_, samples) in &records {
            map.validate_falls(samples).map_err(WaterError::FallMap)?;
        }
        self.falls = Some(falls::Falls::new(records, profile, &map));
        Ok(())
    }

    /// Enable transported whitewater and the shore film on mapped water.
    /// Wind is given in world x/z metres per second.
    ///
    /// # Errors
    /// Requires mapped water and a finite wind vector.
    pub fn enable_foam(&mut self, wind: [f32; 2]) -> Result<foam::Input, &'static str> {
        if !self.mapped || !wind.into_iter().all(f32::is_finite) {
            return Err("foam requires mapped water and a finite wind vector");
        }
        let input = foam::Input::default();
        self.foam = Some(foam::Whitewater {
            input: input.clone(),
            wind,
            long_bounds: column::long_bounds(&self.spectrum.long),
            jacobian_variance: records::jacobian_variance(
                &self.spectrum,
                self.profile.waves.choppiness,
            ),
        });
        self.apply_quality();
        Ok(input)
    }
    /// Attach a diagnostic receiver for submitted foam banks.
    pub fn tap_foam(&mut self) -> foam::Tap {
        self.foam_tap.get_or_insert_with(Default::default).clone()
    }

    /// Observe the same surf cache the submitted geometry consumes.
    pub fn tap_surf(&mut self) -> SurfTap {
        self.surf_tap.get_or_insert_with(Default::default).clone()
    }
    /// Request access to the shaft march's signed result for a submitted-output proof.
    pub fn tap_shafts(&mut self) -> ShaftTap {
        self.shaft_tap.get_or_insert_with(Default::default).clone()
    }

    /// Observe the scene colour and depth consumed by the fall optics gather.
    /// Attach before preparation of a scene with falls and optics enabled.
    pub fn tap_fall_gather(&mut self) -> GatherTap {
        self.gather_tap.get_or_insert_with(Default::default).clone()
    }

    /// Observe the submitted coverage layer without another render. Install
    /// before preparation on a profile with underwater rendering enabled.
    pub fn observe_lens(&mut self, tap: LensTap) {
        self.lens_tap = Some(tap);
    }

    /// Request access to the drawn caustic ladder for a submitted-output proof.
    pub fn tap_caustics(&mut self) -> CausticTap {
        self.caustic_tap
            .get_or_insert_with(Default::default)
            .clone()
    }
    /// Count owned surface fragments, chart lookups and actual refinement
    /// steps in a separate replay. The observed draw is unsuitable for timing.
    /// # Errors
    /// Must be attached before device preparation on a mapped surface.
    pub fn tap_river_work(&mut self) -> Result<RiverWorkTap, &'static str> {
        if self.prepared.is_some() || !self.mapped {
            return Err("attach a river observer before preparation on a map");
        }
        Ok(self.river_tap.get_or_insert_with(Default::default).clone())
    }
    /// Count work in a diagnostic surf cache dispatch. Attach before preparation
    /// and read the counters after the witnessed frame finishes.
    pub fn tap_surf_work(&mut self) -> SurfTap {
        let tap = self.surf_tap.get_or_insert_with(Default::default);
        tap.1 = true;
        tap.clone()
    }
    /// Lend one cooked ranked 2D texture to the whitewater pass.
    /// Attach the lease before preparation so a compact WebGPU draw
    /// reserves a texture slot. Its product can become ready later.
    pub fn lend_foam_pattern(&mut self, pattern: thrum_asset_gpu::ProductLease) {
        self.foam_pattern = Some(pattern);
    }
    /// Actual submitted mesh vertices (including the horizon skirt).
    pub fn vertices(&self) -> u32 {
        self.prepared.as_ref().map_or(0, |p| p.vertices)
    }

    /// Get the input for the frame's opaque body boxes.
    #[must_use]
    pub fn optics_bodies(&self) -> OpticsBodies {
        self.opaque.clone()
    }
    /// Allocated wave and surface resources, for paired cost records.
    pub fn resource_bytes(&self) -> Vec<(String, u64)> {
        self.prepared.as_ref().map_or_else(Vec::new, |p| {
            let mut resources = p
                .ambient
                .as_ref()
                .map_or_else(Vec::new, thrum_sea::Ambient::resource_bytes);
            resources.push((
                "water parameters".into(),
                size_of::<records::Parameters>() as u64,
            ));
            resources.push(("water mesh".into(), p.mesh.size()));
            if let Some(depth) = &p.overlay_depth {
                resources.push(("water overlay depth".into(), depth.bytes()));
            }
            if let Some(indices) = &p.indices {
                resources.push(("water surface triangle indices".into(), indices.size()));
            }
            if let Some(tiles) = &p.hollow_tiles {
                resources.push(("water hollows tile indices".into(), tiles.buffer.size()));
            }
            if let Some(sheet) = &p.sheet {
                resources.extend(sheet.resource_bytes());
            }
            if let Some(mirrors) = &p.mirrors {
                resources.extend(mirrors.resource_bytes());
            }
            if let Some(visibility) = &p.mirror_visibility {
                resources.push(("water mirror opaque visibility".into(), visibility.bytes()));
            }
            if let Some(gather) = &p.gather {
                resources.push(("water gather regions".into(), gather.bytes()));
            }
            if let Some(caustics) = &p.caustics {
                resources.push(("water caustic field".into(), caustics.bytes()));
            }
            if let Some(shafts) = &p.shafts {
                resources.push(("underwater Sun shafts".into(), shafts.bytes()));
            }
            if let Some(map) = &p.map {
                let size = map.texture.size();
                resources.push((
                    "water map lattice".into(),
                    16 * u64::from(size.width)
                        * u64::from(size.height)
                        * u64::from(size.depth_or_array_layers),
                ));
                resources.push(("water map records".into(), map.info.size()));
                if let Some(bytes) = map.hollows_bytes() {
                    resources.push(("water hollows".into(), bytes));
                }
            }
            if let Some(cut) = &p.lens_cut {
                resources.extend(cut.resource_bytes());
            }
            if let Some(history) = &p.wave_history {
                resources.extend(history.resource_bytes());
            }
            if let Some(history) = &p.lens_history {
                resources.push(("water lens coverage history".into(), history.bytes()));
            }
            if let Some(surf) = &p.surf {
                resources.extend(surf.bytes());
            }
            if let Some(cache) = &p.surf_cache {
                resources.push((surf::cache::PASS.into(), cache.bytes()));
            }
            if let Some(work) = &p.river_work {
                resources.push(("river work".into(), work.size()));
            }
            if let Some(query) = &p.query {
                resources.extend(query.resource_bytes());
            }
            if let Some(interaction) = &p.interaction {
                resources.extend(interaction.resource_bytes());
            }
            if let Some(foam) = &p.foam {
                resources.extend(foam.resource_bytes());
            }
            if let Some(rain) = &p.rain {
                resources.push((thrum_sea::rain::PASS.into(), rain.bytes()));
            }
            resources
        })
    }
}
fn offshore_bound(spectrum: &Spectrum, chop: f64) -> [f32; 2] {
    let amplitude =
        |band: &[thrum_sea_model::Component]| band.iter().map(|wave| wave.amplitude).sum::<f64>();
    let long = amplitude(&spectrum.long);
    let short = spectrum
        .cascades
        .iter()
        .flat_map(thrum_sea_model::Cascade::components)
        .map(|component| component.amplitude)
        .sum::<f64>();
    offshore_displacement(long, short, chop)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "round outward to GPU world metres"
)]
fn offshore_displacement(long: f64, short: f64, chop: f64) -> [f32; 2] {
    // All gain and filter weights on these open-water vertices are at
    // most one. The Fourier cascades have unit horizontal choppiness.
    [long * chop + short, long + short].map(|bound| (bound.mul_add(1.05, 0.05) as f32).next_up())
}

fn surf_amplitude(surf: &thrum_water_model::SurfProfile, spectrum: &Spectrum) -> f64 {
    spectrum
        .long
        .iter()
        .map(|wave| {
            let [x, z] = wave.wave_vector;
            wave.amplitude * thrum_water_model::shoaling(x.hypot(z), surf.lag_floor).max(1.0)
        })
        .sum()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "round outward to GPU world metres"
)]
fn lens_ambient_reach(spectrum: &Spectrum, chop: f64) -> f32 {
    let long = spectrum.long.iter().map(|wave| wave.amplitude).sum::<f64>();
    let short: f64 = spectrum
        .cascades
        .iter()
        .map(|cascade| {
            let amplitude = cascade
                .components()
                .iter()
                .map(|wave| wave.amplitude)
                .sum::<f64>();
            amplitude * underwater::cascade_geometry_weight(cascade.length(), 0.25)
        })
        .sum();
    ((long * chop + short).mul_add(1.05, 0.05) as f32).next_up()
}

fn surf_horizontal(
    surf: &thrum_water_model::SurfProfile,
    spectrum: &Spectrum,
    ambient: f32,
    chop: f64,
) -> f64 {
    // The phase vector is normalised for chop and throw. Every blend and
    // depth limiter is bounded by one. Include the ambient cascade reach.
    (((chop + surf.section.maximum_throw()) * surf_amplitude(surf, spectrum)).max(
        surf.section
            .breaker()
            .map_or(0.0, thrum_water_model::BreakerRun::reach),
    ) * 1.05
        + f64::from(ambient)
        + 0.05)
        .next_up()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "round outward to GPU world metres"
)]
fn surf_cache_bounds(
    map: &Map,
    spectrum: &Spectrum,
    ambient: [f32; 2],
    chop: f64,
) -> Option<[f32; 3]> {
    let surf = map.surf_profile()?;
    let bodies = (0..).map_while(|index| map.body(index));
    let mut limits = [f64::INFINITY, f64::NEG_INFINITY];
    for body in bodies {
        if matches!(body.kind, thrum_water_model::BodyKind::Chart(_)) {
            // A chart can edit its sampled levels independently of these bounds.
            return None;
        }
        limits[0] = limits[0].min(body.level + body.stage.min);
        limits[1] = limits[1].max(body.level + body.stage.max);
    }
    let height_factor = surf
        .section
        .rows()
        .flat_map(|(_, row)| row)
        .map(|point| point.height.abs())
        .fold(1.0_f64, f64::max);
    let amplitude = surf_amplitude(surf, spectrum);
    let pulse = surf
        .section
        .breaker()
        .map_or(0.0, thrum_water_model::BreakerRun::vertical_reach);
    let wave_height = (height_factor * amplitude).max(pulse) * 1.05 + f64::from(ambient[1]) + 1.0;
    let swash = map.profile().margin_height;
    let highest_bed = map
        .bed()
        .heights()
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    // Overlap can lift the surface from the displaced bed; outside the
    // overlap, the section and contour stay inside the wave and swash bounds.
    let lo = ((limits[0] - wave_height - swash) as f32).next_down();
    let hi = ((limits[1].max(highest_bed) + wave_height + swash) as f32).next_up();
    let horizontal = (surf_horizontal(surf, spectrum, ambient[0], chop) as f32).next_up();
    [lo, hi, horizontal]
        .iter()
        .all(|bound| bound.is_finite())
        .then_some([lo, hi, horizontal.next_up()])
}

struct PreviousReport {
    interaction: Option<interaction::Report>,
    foam: Option<foam::Report>,
    foam_pattern_invalidations: u64,
}

impl Water {
    fn prepare_state(
        &self,
        surface: &SceneSurface<'_>,
        profile: Profile,
        carried: Option<prepare::Carried>,
    ) -> Result<(prepare::Prepared, PreviousReport), thrum_render::runtime::FrameError> {
        let map = self.map.lock().map_err(|_| {
            thrum_render::runtime::FrameError::Scene(WaterError::UnavailableMap.to_string())
        })?;
        let previous_report = {
            let report = self.report.lock().expect("water report");
            PreviousReport {
                interaction: report.interaction,
                foam: report.foam,
                foam_pattern_invalidations: report.foam_pattern_invalidations,
            }
        };
        let prepared = prepare::new(
            surface,
            (profile, self.projection),
            &map,
            self.mapped,
            self.spectrum.long.len(),
            (
                self.live_waves.is_some(),
                self.crest_wind.is_some(),
                (!self
                    .flow
                    .as_ref()
                    .is_some_and(|f| f.inspection == Some(RiverInspection::Rectangle)))
                .then_some(self.offshore_base[0]),
            ),
            self.overlay.as_ref(),
            self.spatial_rain.as_ref(),
            self.query.clone(),
            self.interaction.clone(),
            previous_report.interaction,
            self.foam
                .clone()
                .map(|whitewater| (whitewater, previous_report.foam.unwrap_or_default())),
            (
                self.surf_tap.as_ref().is_some_and(|tap| tap.1),
                self.lens_tap.as_ref(),
                self.river_tap.is_some(),
            ),
            (self.falls.as_ref(), self.gather_tap.as_ref()),
            (self.spray(), carried, self.foam_pattern.is_some()),
        )
        .map_err(thrum_render::runtime::FrameError::Scene)?;
        Ok((prepared, previous_report))
    }

    fn install_prepared(
        &mut self,
        prepared: prepare::Prepared,
        reset_query: bool,
        PreviousReport {
            interaction,
            foam,
            foam_pattern_invalidations,
        }: PreviousReport,
    ) {
        if let Some(mailbox) = &self.query
            && prepared.query.is_some()
        {
            if reset_query {
                mailbox.reset_readback();
            }
            mailbox.set_rain_tracks(prepared.map.as_ref());
        }
        if let Some(tap) = &self.lens_tap
            && prepared.lens_history.is_some()
        {
            tap.clear();
        }
        if self.falls.is_some()
            && let Some(tap) = &self.gather_tap
            && let Some(gather) = &prepared.gather
        {
            tap.publish(gather.witness.clone());
        }
        self.prepared = Some(prepared);
        *self.report.lock().expect("water report") = WaterReport {
            quality: Some(self.quality.clone()),
            kernel_path: Some("portable-wgsl"),
            caustic_projection: self
                .prepared
                .as_ref()
                .and_then(|p| p.caustics.as_ref())
                .map(caustics::Caustics::projection),
            vertices: self.vertices(),
            hollow_surface_vertices: 0,
            bodies: self.prepared.as_ref().expect("prepared").bodies.clone(),
            resources: self.resource_bytes(),
            surface_sampled_textures: self
                .prepared
                .as_ref()
                .and_then(|p| p.surface_sampled_textures),
            surface_reads_ground_band: self
                .prepared
                .as_ref()
                .and_then(|p| p.environment.reads_ground_band()),
            interaction,
            underwater_admitted: None,
            lens_history_valid: None,
            foam,
            foam_pattern: None,
            foam_pattern_invalidations,
            rain_drops: None,
            rain_impacts: None,
            flow_bands_ran: None,
            submitted_flow_age: None,
            water_seconds: None,
            prior_water_seconds: None,
            river_depth: None,
            flow_query_evaluations: 0,
            submitted_wind_bands: None,
            submitted_long_cache: None,
            submitted_surface_history_valid: None,
            submitted_forcing: None,
            submitted_forcing_witness: None,
            submitted_surface_indices: None,
            drawn_surface_indices: None,
            drawn_depth_indices: None,
            submitted_mirrors: None,
            submitted_mirror_visibility: false,
        };
        self.previous = None;
        self.submitted_cache_levels = 0;
        self.submitted_mesh_density = 0;
        self.cache_cadence = wave_quality::Cadence::default();
        self.cascade_cadence = wave_quality::Cadence::default();
        self.flow_query_pending = None;
        if let Some(flow) = &mut self.flow {
            flow.reset();
        }
        if let Some(tap) = &self.foam_tap {
            *tap.0.lock().expect("foam witness") = None;
        }
        if let Some(tap) = &self.river_tap {
            *tap.0.lock().expect("river work") = None;
        }
        if let Some(tap) = &self.surf_tap {
            *tap.0.lock().expect("surf witness") = None;
        }
        if let Some(tap) = &self.caustic_tap {
            *tap.0.lock().expect("caustic tap") = self
                .prepared
                .as_ref()
                .and_then(|prepared| prepared.caustics.as_ref())
                .map(|caustics| caustics.texture().clone());
        }
        if let Some(tap) = &self.shaft_tap {
            *tap.0.lock().expect("shaft tap") = self
                .prepared
                .as_ref()
                .and_then(|prepared| prepared.shafts.as_ref())
                .map(|shafts| shafts.texture().clone());
        }
    }
}

impl SceneContribution for Water {
    fn pass_owners(
        &self,
        pass: thrum_render::timing::ContributedPass,
    ) -> thrum_render::timing::PassOwners {
        use thrum_render::timing::{ContributedPass, PassOwners};
        match pass {
            ContributedPass::Upload
            | ContributedPass::Compute
            | ContributedPass::Effect(_)
            | ContributedPass::AfterOpaque(_) => PassOwners::system("water"),
            // It draws in passes of its own, never in the scene's.
            _ => PassOwners::none(),
        }
    }

    fn memory(&self) -> Vec<thrum_render::memory::MemoryHeld> {
        vec![thrum_render::memory::MemoryHeld {
            owner: "water".into(),
            parts: self.resource_bytes(),
            missing: None,
        }]
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn supports_candidate_preparation(&self) -> bool {
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn prepare_candidate(
        &self,
        surface: &SceneSurface<'_>,
    ) -> Result<thrum_render::contribution::ContributionCandidate, thrum_render::runtime::FrameError>
    {
        let support = quality::Support::from_limits(&surface.limits);
        let profile = self.effective_profile_for(support);
        let (prepared, previous_report) = self.prepare_state(surface, profile, None)?;
        let graph = prepared.graph();
        let draw_targets = prepared
            .caustics
            .as_ref()
            .map_or_default(caustics::Caustics::draw_targets);
        Ok(thrum_render::contribution::ContributionCandidate::new(
            self.passes(),
            graph,
            move |water: &mut Self| {
                if water.quality_support != support {
                    water.quality_support = support;
                    water.apply_quality();
                }
                water.carried = None;
                water.install_prepared(prepared, true, previous_report);
            },
        )
        .with_effect_draw_targets(draw_targets))
    }

    fn secondary_view_slots(&self) -> Vec<thrum_render::contribution::SecondaryViewSlot> {
        if self.profile.scene_mirror {
            optics::mirror::slots()
        } else {
            Vec::new()
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn secondary_resize_job(
        &self,
    ) -> Result<
        Option<thrum_render::contribution::SecondaryResizeJob>,
        thrum_render::runtime::FrameError,
    > {
        Ok(self
            .prepared
            .as_ref()
            .and_then(prepare::Prepared::mirror_resize_job))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn extent_resize_job(
        &self,
        extent: [u32; 2],
        resize_secondary: bool,
    ) -> Result<
        Option<thrum_render::contribution::ExtentResizeJob>,
        thrum_render::runtime::FrameError,
    > {
        Ok(self
            .prepared
            .as_ref()
            .and_then(|p| p.resize_job(Some(extent), resize_secondary)))
    }

    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: true,
            compute: false,
        }
    }
    fn needs_render_capacity(&self, extent: [u32; 2]) -> bool {
        self.prepared.as_ref().is_some_and(|p| {
            p.overlay_depth
                .as_ref()
                .is_some_and(|depth| depth.needs_capacity(extent))
                || p.lens_history
                    .as_ref()
                    .is_some_and(|lens| lens.needs_capacity(extent))
        })
    }

    fn rebuild(
        &mut self,
        surface: &SceneSurface<'_>,
    ) -> Result<(), thrum_render::runtime::FrameError> {
        let support = quality::Support::from_limits(&surface.limits);
        if self.quality_support != support {
            self.quality_support = support;
            self.apply_quality();
        }
        let carried = self.carried.take().map(|state| *state);
        let reset_query = !carried.as_ref().is_some_and(prepare::Carried::has_query);
        let (prepared, previous_report) = self.prepare_state(surface, self.profile, carried)?;
        self.install_prepared(prepared, reset_query, previous_report);
        Ok(())
    }
    fn stage_reprepare(&mut self, sun_path: Option<&mut thrum_render::sun_path::SunPathProvider>) {
        let selection = self
            .quality_request
            .0
            .lock()
            .expect("water quality request")
            .selection
            .take();
        if let Some(selection) = selection {
            self.quality.asked = selection;
            self.apply_quality();
            if let (Some(target), Some(next)) = (sun_path, self.sun_path_provider()) {
                *target = next;
            }
            self.carried = self.prepared.take().map(|p| Box::new(p.into_carried()));
        } else if self.prepared.is_none()
            && let (Some(target), Some(next)) = (sun_path, self.sun_path_provider())
        {
            // Water that comes into a running scene has to bring its own field.
            *target = next;
        }
    }

    fn wants_reprepare(&self) -> bool {
        self.quality_request.pending().is_some()
    }
    fn quality_knobs(&self) -> Vec<QualityKnob> {
        self.rain_quality
            .iter()
            .chain(self.light_quality.iter())
            .chain(self.optics_quality.iter())
            .chain(self.mirror_quality.iter())
            .chain(self.foam_quality.iter())
            .chain(std::iter::once(&self.cache_quality))
            .chain(self.flow.iter().map(|flow| &flow.quality))
            .chain(self.falls.iter().map(|falls| &falls.quality))
            .flat_map(|settings| settings.knobs().iter().cloned())
            .collect()
    }
    fn set_quality_knob(&mut self, name: &str, value: u32) -> Result<(), QualityError> {
        if name == falls::SPACING
            && let Some(falls) = &mut self.falls
        {
            return falls.quality.set(name, value);
        }
        if matches!(name, flow::CADENCE | flow::DEPTH)
            && let Some(flow) = &mut self.flow
        {
            return flow.quality.set(name, value);
        }
        if let Some(settings) = self.light_quality.as_mut()
            && settings.knobs().iter().any(|knob| knob.name == name)
        {
            return settings.set(name, value);
        }
        if let Some(settings) = self
            .optics_quality
            .iter_mut()
            .chain(self.mirror_quality.iter_mut())
            .chain(self.foam_quality.iter_mut())
            .chain(std::iter::once(&mut self.cache_quality))
            .find(|settings| settings.knobs().iter().any(|knob| knob.name == name))
        {
            return settings.set(name, value);
        }
        self.rain_quality
            .as_mut()
            .ok_or_else(|| QualityError::UnknownKnob { name: name.into() })?
            .set(name, value)
    }
    fn commit_quality_knobs(&mut self) -> QualityInvalidation {
        if let Some(flow) = self.flow.as_mut()
            && let Some(depth) = self.quality_request.take_depth()
        {
            flow.quality
                .set(flow::DEPTH, u32::from(depth == quality::RiverDepth::Full))
                .expect("declared river depth knob");
        }
        let invalidation = self
            .rain_quality
            .as_mut()
            .map_or(QualityInvalidation::None, QualitySettings::commit);
        if invalidation == QualityInvalidation::EffectHistory
            && let Some(rain) = self
                .prepared
                .as_mut()
                .and_then(|prepared| prepared.rain.as_mut())
        {
            rain.invalidate();
        }
        let light = self
            .light_quality
            .as_mut()
            .map_or(QualityInvalidation::None, QualitySettings::commit);
        let optics = self
            .optics_quality
            .as_mut()
            .map_or(QualityInvalidation::None, QualitySettings::commit);
        let mirror = self
            .mirror_quality
            .as_mut()
            .map_or(QualityInvalidation::None, QualitySettings::commit);
        let foam = self
            .foam_quality
            .as_mut()
            .map_or(QualityInvalidation::None, QualitySettings::commit);
        let cache = self.cache_quality.commit();
        if cache == QualityInvalidation::EffectHistory {
            self.cache_cadence = wave_quality::Cadence::default();
            self.cascade_cadence = wave_quality::Cadence::default();
        }
        let falls = self
            .falls
            .as_mut()
            .map_or(QualityInvalidation::None, |falls| falls.quality.commit());
        invalidation
            .max(light)
            .max(optics)
            .max(mirror)
            .max(foam)
            .max(cache)
            .max(falls)
            .max(
                self.flow
                    .as_mut()
                    .map_or(QualityInvalidation::None, |flow| flow.quality.commit()),
            )
    }
    fn effect_graph(&self) -> EffectGraph {
        self.prepared
            .as_ref()
            .map_or_else(EffectGraph::default, prepare::Prepared::graph)
    }
    #[expect(
        clippy::too_many_lines,
        reason = "one frame transaction preserves the committed and displayed map reads and records water producers in order"
    )]
    fn encode_upload(&mut self, encoder: &mut wgpu::CommandEncoder, frame: &ContributionFrame) {
        let Some(p) = self.prepared.as_mut() else {
            return;
        };
        *p.recorded_indices.get_mut() = 0;
        if let Some(work) = &p.river_work {
            encoder.clear_buffer(work, 0, None);
        }
        let now = display_seconds(frame.time);
        let live = self
            .live_waves
            .as_mut()
            .and_then(|field| field.sample(frame.time, now));
        self.recorded_forcing = live.as_ref().map(|frame| frame.witness.clone());
        let anchor = [frame.camera[0].floor(), frame.camera[2].floor()];
        self.recorded_crest = live.as_ref().map_or_else(
            || {
                self.crest_wind
                    .map_or_else(bytemuck::Zeroable::zeroed, |wind| {
                        crest::Crests::new(
                            &self.spectrum.long,
                            wind,
                            anchor,
                            now,
                            self.height_rms,
                            self.profile.waves.choppiness,
                        )
                    })
            },
            |sample| {
                crest::Crests::new(
                    &sample.long,
                    sample.wind,
                    anchor,
                    now,
                    sample.rms,
                    sample.choppiness,
                )
            },
        );
        if let Some(mailbox) = &self.interaction {
            self.recorded_crest
                .keep_clear(&mailbox.bodies_at(frame.time.tick));
        }
        self.offshore_displacement = self.recorded_crest.expand_bounds(
            live.as_ref()
                .map_or(self.offshore_base, |sample| sample.displacement),
        );
        self.recorded_overlay = self.overlay.as_ref().map_or(0, OverlaySelection::word);

        // The procedural Gale can move beyond its previous reconstruction
        // footprint during a hitch. Give the first view back current water
        // only, then resume motion from that submitted view.
        let gale_hitch = self.recorded_crest.active()
            && p.spray_index().is_some()
            && self
                .previous
                .is_some_and(|p| frame.time.tick.saturating_sub(p.endpoint.tick) > 8);
        self.invalid = frame.history_reset
            || gale_hitch
            || self.previous.is_none_or(|p| {
                frame.time.epoch != p.endpoint.epoch
                    || frame.time.timeline != p.endpoint.timeline
                    || frame.time.tick < p.endpoint.tick
                    || now < p.seconds
            });
        let cache_levels = self.cache_quality.knobs()[0].value;
        let cache_changed = self.submitted_cache_levels != cache_levels;
        let mesh_density = self.cache_quality.knobs()[3].value;
        // A different triangulation can invalidate water reprojection even
        // while the camera and opaque scene still have a valid predecessor.
        self.invalid |= cache_changed || self.submitted_mesh_density != mesh_density;
        let raised = {
            let map = self.map.lock().expect("water map lock");
            // Surf and live waves shape the fields beyond what a body's gains say.
            let plain = self.mapped && live.is_none() && map.surf_profile().is_none();
            self.raised.record(plain.then_some(&map))
        };
        let refresh = frame.history_reset || frame.time.capture || gale_hitch || raised;
        let anchor = [f64::from(frame.camera[0]), f64::from(frame.camera[2])];
        let (rebuild_cache, cache_age) = self.cache_cadence.record(
            self.cache_quality.knobs()[1].value,
            now,
            refresh || cache_changed,
        );
        let (rebuild_visual, cascade_age) =
            self.cascade_cadence
                .record(self.cache_quality.knobs()[2].value, now, refresh);
        if let Some(ambient) = &mut p.ambient {
            ambient.set_active_cache_levels(cache_levels);
            ambient.set_display_work(
                self.raised
                    .wind(self.display_only.map(|visual| rebuild_visual || !visual)),
                rebuild_cache && self.raised.swell(),
            );
        }
        let previous = self.previous.map_or(now, |p| p.seconds);
        let map = self.map.lock().expect("water map lock");
        let rivers_enabled = map.rivers_enabled();
        let flow_bands_enabled = rivers_enabled && map.flow_bands_enabled();
        self.rivers_enabled = rivers_enabled;
        let live_map = live.as_ref().and_then(|sample| sample.map.as_deref());
        let surface_map = live_map.unwrap_or(&map);
        let row = reference_row(surface_map, self.body);
        let film = p.film_reader();
        let (displayed_map, displayed_hollows, columns_changed) = match &mut p.map {
            Some(gpu) => {
                let (displayed, hollow_levels, changed) =
                    gpu.record(&p.queue, surface_map, frame.time, live_map.is_some());
                if let Some(tiles) = &mut p.hollow_tiles {
                    tiles.record(&p.queue, hollow_levels);
                    self.report
                        .lock()
                        .expect("water report")
                        .hollow_surface_vertices = tiles.index_count() / 6 * 4;
                }
                (displayed, hollow_levels, changed)
            }
            None => (surface_map, &[][..], false),
        };
        if let Some((mirrors, quality)) = p.mirrors.as_mut().zip(self.mirror_quality.as_ref()) {
            mirrors.record(
                &p.queue,
                frame,
                displayed_map,
                (
                    (!self.mapped).then_some(self.body),
                    p.wet_ground.as_ref().filter(|_| film.is_some()),
                    displayed_hollows,
                ),
                &self.opaque,
                (
                    quality,
                    p.mirror_visibility
                        .as_mut()
                        .expect("prepared mirror visibility"),
                ),
            );
        }
        if self.recorded_overlay == FieldOverlay::Queries as u32
            && let Some((markers, mailbox)) = p.query_markers.as_mut().zip(self.query.as_ref())
        {
            markers.record(&p.queue, &mailbox.markers(displayed_map));
        }
        let light_quality = self
            .light_quality
            .as_ref()
            .map(caustics::quality::Values::read);
        if let Some((caustics, quality)) = p.caustics.as_mut().zip(light_quality) {
            self.sheets.record(displayed_map, frame.view_proj);
            caustics.record(
                &p.queue,
                frame,
                self.mapped
                    .then_some((displayed_map, columns_changed, &self.sheets)),
                row.level,
                live.as_ref()
                    .map_or(self.spectrum.tail_slope_variance, |sample| {
                        f64::from(sample.tail)
                    }),
                quality,
            );
        }
        if let Some(rain) = &mut p.rain {
            rain.record(
                &p.queue,
                &map,
                frame,
                (now, previous),
                self.rain_quality.as_ref().expect("prepared rain settings"),
                self.invalid || frame.time.capture,
            );
        }
        if let (Some(config), Some(sheet)) = (&self.falls, &mut p.sheet) {
            sheet.record(
                &p.queue,
                config,
                displayed_map,
                now,
                previous,
                self.invalid || frame.time.capture,
            );
        }
        if !frame.time.capture
            && let (Some(config), Some(plunges)) = (&self.falls, &mut p.plunges)
            && plunges.record(
                config,
                &map,
                frame.time.tick_duration,
                p.interaction.is_some(),
            )
            && let Some(foam) = &p.foam
        {
            foam.write_plunges(&p.queue, &plunges.births);
        }
        if let Some(interaction) = &mut p.interaction {
            interaction.record(&p.queue, encoder, frame, &map, p.plunges.as_ref());
        }
        let flow_age = self.flow.as_mut().map_or(0.0, |flow| {
            flow.record(frame, now, self.invalid, flow_bands_enabled)
        });
        if let Some(gather) = &mut p.gather {
            gather.mirror_stand_in = self.requested.scene_mirror && !self.profile.scene_mirror;
            if let Some(mesh) = &mut p.rest_mesh {
                mesh.set_surf_density(mesh_density == 1);
            }
            let underwater_admitted = self
                .underwater
                .as_mut()
                .zip(p.rest_mesh.as_ref())
                .is_some_and(|(water, mesh)| {
                    let expanded_crest = live.is_some() || self.recorded_crest.active();
                    let horizontal = if expanded_crest {
                        f64::from(self.offshore_displacement[0])
                    } else if displayed_map.surf_profile().is_some() {
                        self.lens_horizontal
                    } else {
                        water.ambient_reach(now)
                    };
                    let admitted = water.admitted(
                        frame,
                        displayed_map,
                        now,
                        &underwater::Admission {
                            mesh,
                            horizontal,
                            transformed_ceiling: self
                                .surf_cache_bounds
                                .map(|limits| f64::from(limits[1])),
                            live_ceiling: expanded_crest
                                .then(|| f64::from(self.offshore_displacement[1])),
                            wake: p.interaction.as_ref(),
                            wind_current: cache_age == 0.0
                                && (cascade_age == 0.0 || !self.display_only.contains(&true)),
                            rain: p.rain.as_ref().map_or(0.0, rain::Rain::height_bound),
                            flow: self
                                .flow
                                .as_ref()
                                .filter(|_| flow_bands_enabled)
                                .map_or([0.; 2], |flow| flow.height_bound(flow_age)),
                            domain: if self.mapped {
                                underwater::ShortWaveDomain::Mapped
                            } else {
                                underwater::ShortWaveDomain::Open(row.gains)
                            },
                            level: row.level,
                        },
                    );
                    p.lens_cut.as_mut().expect("underwater cut").record(
                        &p.queue,
                        frame,
                        mesh,
                        admitted,
                        horizontal,
                        p.hollow_tiles.as_ref(),
                    );
                    admitted
                });
            let shaft_extent =
                light_quality
                    .filter(|_| p.shafts.is_some())
                    .map_or([0; 2], |quality| {
                        caustics::shafts::Shafts::extent(frame.render_extent, quality.shaft_divisor)
                    });
            gather.record(
                &p.queue,
                frame,
                self.mapped.then_some(displayed_map),
                (
                    &self.opaque,
                    p.sheet.as_ref().map_or(&[], falls::Sheet::reflectors),
                ),
                row.level,
                self.offshore_displacement,
                live.as_ref()
                    .map_or(self.mirror_roughness, |sample| sample.mirror_roughness)
                    .with_foam(p.foam.is_some()),
                underwater_admitted,
                film,
                shaft_extent,
                self.optics_quality.as_ref(),
            );
        }
        let inlet = surf::inlet(displayed_map, &self.spectrum.long, now);
        if let Some(cache) = &mut p.surf_cache {
            cache.record(
                &p.queue,
                (&self.spectrum, inlet),
                self.layer_heights,
                frame,
                (
                    self.surf_cache_bounds,
                    (self.offshore_displacement[0] + self.surf_reach).next_up(),
                    self.recorded_overlay == FieldOverlay::Breaking as u32,
                    mesh_density == 1,
                ),
                [now, now - previous, self.profile.waves.choppiness],
            );
        }
        if let Some(foam) = &mut p.foam {
            if let Some(live) = &live {
                foam.update_forcing(
                    live.wind,
                    live.jacobian_variances,
                    column::long_bounds(&live.long),
                );
            }
            let long = live
                .as_ref()
                .map_or(self.spectrum.long.as_slice(), |sample| &sample.long);
            let choppiness = live
                .as_ref()
                .map_or(self.profile.waves.choppiness, |sample| sample.choppiness);
            self.invalid |= foam.record(
                &p.queue,
                encoder,
                frame,
                long,
                choppiness,
                now,
                p.interaction
                    .as_ref()
                    .map_or(&[], interaction::Interaction::impacts),
                foam::Budget::read(self.foam_quality.as_ref().expect("foam quality settings")),
            );
        }
        if let Some(pattern) = &self.foam_pattern {
            self.invalid |= p.record_pattern(pattern, frame.generation);
        }
        if let Some(query) = &mut p.query {
            query.record_frame(frame.time, &map);
        }
        drop(map);
        let sample = records::Presentation::sample(
            now,
            frame.time,
            row.level,
            self.previous.filter(|_| !self.invalid),
        );
        self.recorded = Some(sample);
        let previous_level = self.previous.map_or(row.level, |p| p.level);
        if let Some(ambient) = &mut p.ambient {
            if let Some(live) = &live {
                ambient
                    .set_live_choppiness(live.choppiness)
                    .expect("bounded choppiness");
                ambient
                    .upload_forcing(&p.queue, encoder, &live.publication, now, anchor, &[])
                    .expect("validated live forcing and camera");
            } else {
                ambient
                    .upload(&p.queue, encoder, &self.spectrum, now, anchor, &[])
                    .expect("validated water spectrum and camera");
            }
        }
        let mut parameters = records::Parameters::new(
            row,
            &self.spectrum,
            p.ambient.as_ref(),
            now - previous,
            self.invalid,
            previous_level,
            self.long_variances,
            self.height_rms,
            self.layer_heights,
            self.profile.deep_scatter,
            records::carriage(now, self.profile.carriage_period),
        );
        parameters.overlay[0] = self.recorded_overlay;
        // The last lane travels with every surface view, including configurations
        // without the overlay. Keep slope statistics identical at every quality.
        parameters.overlay[3] = 2 + u32::from(
            self.quality
                .runs
                .level(quality::Setting::SurfaceDetail)
                .min(2),
        );
        if matches!(self.recorded_overlay, value if value == FieldOverlay::ShoreLag as u32
            || value == FieldOverlay::ShoreExposure as u32)
            && let Some(incident) = overlay::shore_component(&self.spectrum.long)
        {
            parameters.overlay[1..3].copy_from_slice(&incident);
        }
        parameters.crest_now = self.recorded_crest;
        parameters.crest_now.set_spray_exposure(sample.exposure);
        parameters.crest_before = if self.invalid {
            self.recorded_crest
        } else {
            self.previous_crest.unwrap_or(self.recorded_crest)
        };
        if let Some(live) = &live {
            parameters.lengths[3] = live.tail;
            parameters.scatter[3] = live.rms;
            parameters.heights = live.heights;
            parameters.long_covariance = live.covariance;
        }
        // An overturning sheet resolves material detail even at Low.
        if parameters.lengths[3] > 0. && (parameters.overlay[3] > 2 || p.surf_cache.is_some()) {
            parameters.ripples =
                records::ripples::frame(self.spectrum.cascades[2].length(), now, sample.exposure);
        }
        parameters.recovery = live
            .as_ref()
            .map_or(self.recovery, |sample| sample.recovery);
        if let Some(cache) = &p.surf_cache {
            // The cache and all surface passes use the same rest grid.
            parameters.long_covariance[6][3] = cache.plunge_centre[0];
            parameters.long_covariance[7][3] = cache.plunge_centre[1];
            parameters.cavity = cache.cavity(now);
            parameters.inlet = inlet;
        }
        // The extra lane holds the geometric disc radius. The shader
        // folds it into the covariance of the sun-reflecting normals.
        parameters.long_covariance[5][3] = frame
            .environment
            .map_or(0.0, |e| e.true_sun.angular_radius_radians);
        parameters.set_cache_budget(
            cache_levels,
            live.as_ref()
                .map_or(self.full_long_covariance, |sample| sample.full_covariance),
        );
        parameters.set_wave_age(
            cache_age,
            self.display_only
                .map(|visual| if visual { cascade_age } else { 0.0 }),
        );
        // The solved cross-shore direction uses w on unused covariance rows.
        if let Some(surf) = &p.surf {
            parameters.long_covariance[2][3] = surf.section_axis[0];
            parameters.long_covariance[3][3] = surf.section_axis[1];
            parameters.long_covariance[4][3] = f32::from(mesh_density == 1);
        }
        if let Some(flow) = &mut self.flow {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "display age is in GPU seconds"
            )]
            {
                parameters.cache[0][3] = flow_age as f32;
                // The long-wave covariance occupies xyz. w on row 0 is
                // the swell age, w on row 1 is the river refinement mode.
                parameters.long_covariance[1][3] =
                    if flow.inspection == Some(RiverInspection::Raster) {
                        -1.
                    } else {
                        f32::from(flow.depth() == quality::RiverDepth::Play)
                    };
            }
            if flow.runs()
                && let Some(ambient) = &mut p.ambient
            {
                ambient.upload_flow(&p.queue, now);
            }
        }
        if let Some(history) = &mut p.lens_history {
            history.record(
                &p.queue,
                frame,
                p.gather.as_ref().is_some_and(|gather| gather.under),
                self.invalid,
                &self.opaque,
            );
        }
        if let Some((history, ambient)) = p.wave_history.as_mut().zip(p.ambient.as_ref()) {
            history.record(encoder, &p.queue, ambient, &parameters, frame.camera);
        }
        p.queue
            .write_buffer(&p.parameters, 0, bytemuck::bytes_of(&parameters));
    }
    fn effect_draw_target(
        &self,
        index: usize,
    ) -> Option<&thrum_render::contribution::EffectDrawTarget> {
        self.prepared.as_ref()?.caustics.as_ref()?.target(index)
    }
    fn draw_effect(
        &mut self,
        index: usize,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &ContributionFrame,
    ) {
        if let Some(p) = &self.prepared
            && let Some(caustics) = &p.caustics
        {
            caustics.draw(index, pass, frame, p.render_group());
        }
    }
    fn effect_runs(&self, index: usize, frame: &ContributionFrame) -> bool {
        self.prepared.as_ref().is_some_and(|p| {
            if let Some(caustics) = p
                .caustics
                .as_ref()
                .filter(|caustics| caustics.contains(index))
            {
                !frame.time.capture && caustics.runs(index)
            } else if index < p.ambient_passes
                && let Some(ambient) = &p.ambient
            {
                if ambient
                    .flow_pass_start()
                    .is_some_and(|start| index >= start)
                {
                    self.flow.as_ref().is_some_and(flow::Flow::runs)
                } else {
                    ambient.pass_has_work(index)
                }
            } else if index == p.ambient_passes
                && let Some(interaction) = &p.interaction
            {
                interaction.pending()
            } else if index == p.surf_cache_index() && p.surf_cache.is_some() {
                true
            } else if index >= p.rain_offset() {
                p.rain.as_ref().is_some_and(|rain| rain.pending)
            } else {
                p.foam.as_ref().is_some_and(foam::Foam::pending)
            }
        })
    }
    fn encode_effect(
        &mut self,
        index: usize,
        pass: &mut wgpu::ComputePass<'_>,
        frame: &ContributionFrame,
    ) {
        if let Some(p) = &self.prepared {
            if let Some(caustics) = p
                .caustics
                .as_ref()
                .filter(|caustics| caustics.contains(index))
            {
                caustics.encode(index, pass, frame);
            } else if index < p.ambient_passes
                && let Some(ambient) = &p.ambient
            {
                ambient.encode_pass(index, pass);
            } else if index == p.ambient_passes
                && let Some(interaction) = &p.interaction
            {
                interaction.encode(pass);
            } else if index == p.surf_cache_index()
                && let Some(cache) = &p.surf_cache
            {
                cache.encode(pass);
            } else if index >= p.rain_offset() {
                if let Some(rain) = &p.rain {
                    rain.bands.encode(index - p.rain_offset(), pass);
                }
            } else if let Some(foam) = &p.foam {
                foam.encode(pass);
            }
        }
    }
    fn tick_has_work(&self, _index: usize) -> bool {
        self.prepared
            .as_ref()
            .and_then(|p| p.query.as_ref())
            .is_some_and(query::Readback::has_work)
    }
    fn encode_tick_upload(
        &mut self,
        _index: usize,
        encoder: &mut wgpu::CommandEncoder,
        _step: std::time::Duration,
    ) {
        self.flow_query_pending = None;
        let resources_grew = if let Some(p) = &mut self.prepared
            && let Some(query) = &mut p.query
        {
            let live = query.live_forcing();
            let live = live
                .as_ref()
                .map(|field| field.lock().expect("live query field"));
            let map = self.map.lock().expect("water map lock");
            let grew = query.record(
                &p.queue,
                &self.spectrum,
                &self.profile,
                self.force_heights,
                &map,
                p.map.as_ref(),
                p.interaction.as_ref(),
                live.as_ref().and_then(|field| field.as_ref()),
            );
            if let Some(time) = query.flow_query_time()
                && self
                    .flow
                    .as_ref()
                    .is_some_and(|flow| flow.needs_query(time))
                && let Some(ambient) = &mut p.ambient
                && let Some(first) = ambient.flow_pass_start()
            {
                // Tick submissions may come between any two displayed frames.
                // Reconstruct the one field at the source frame's time before
                // reading it, including points posted since that view was made.
                ambient.upload_flow(&p.queue, time);
                for index in first..p.ambient_passes {
                    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: Some("river flow bands for query"),
                        timestamp_writes: None,
                    });
                    ambient.encode_pass(index, &mut pass);
                }
                self.flow_query_pending = Some(time);
            }
            grew
        } else {
            false
        };
        if resources_grew {
            self.report.lock().expect("water report").resources = self.resource_bytes();
        }
    }
    fn encode_tick(&mut self, _index: usize, pass: &mut wgpu::ComputePass<'_>) {
        if let Some(query) = self.prepared.as_ref().and_then(|p| p.query.as_ref()) {
            query.encode(pass);
        }
    }
    fn encode_tick_readback(&mut self, _index: usize, encoder: &mut wgpu::CommandEncoder) {
        if let Some(query) = self.prepared.as_ref().and_then(|p| p.query.as_ref()) {
            query.copy(encoder);
        }
    }
    fn tick_submitted(&mut self, _passes: &[usize]) {
        if let Some(time) = self.flow_query_pending.take()
            && let Some(flow) = &mut self.flow
        {
            flow.submit_query(time);
            self.report
                .lock()
                .expect("water report")
                .flow_query_evaluations += 1;
        }
        if let Some(query) = self.prepared.as_mut().and_then(|p| p.query.as_mut()) {
            query.submit();
        }
    }
    fn draw_after_opaque(
        &self,
        index: usize,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &ContributionFrame,
    ) {
        if let Some(p) = &self.prepared {
            if p.lens_compare_index() == Some(index) {
                let under = p.underwater.as_ref().expect("lens medium pipeline");
                pass.set_pipeline(&under.lens_medium);
                pass.set_bind_group(
                    2,
                    p.environment
                        .group(frame.exposure_side)
                        .expect("exposure side"),
                    &[],
                );
                pass.set_bind_group(3, p.render_group(), &[]);
                pass.draw(0..3, 0..1);
                return;
            }
            if p.spray_index() == Some(index) {
                let crest = self.recorded_crest.active()
                    || matches!(self.foam_source, FoamSource::Plunging);
                p.draw_spray(pass, frame, crest);
                return;
            }
            if p.rain_streaks_index() == Some(index) {
                if p.rain
                    .as_ref()
                    .is_some_and(|rain| rain.streak_intensity() > 0.0)
                {
                    p.draw_rain_streaks(pass, frame);
                }
                return;
            }
            if p.overlay_index() == Some(index) {
                if self.recorded_overlay == FieldOverlay::Queries as u32 {
                    if let Some(markers) = &p.query_markers {
                        markers.draw(
                            pass,
                            p.environment
                                .group(frame.exposure_side)
                                .expect("exposure side"),
                        );
                    }
                } else {
                    p.draw_overlay(
                        pass,
                        frame,
                        self.cache_quality.knobs()[3].value == 1,
                        self.offshore_displacement,
                    );
                }
                return;
            }
            let gather_index = p.gather_index();
            if (p.sheet_offset()..gather_index).contains(&index) {
                p.sheet.as_ref().expect("waterfall pass").draw(
                    pass,
                    frame,
                    &p.environment,
                    index == p.sheet_offset() + 1,
                );
                return;
            }
            let index = index - gather_index;
            let film = p.film.as_ref().filter(|_| {
                index == usize::from(p.gather.is_some()) + usize::from(p.lens_cut.is_some())
            });
            let under = p.underwater.as_ref().filter(|_| {
                p.gather.as_ref().is_some_and(|gather| gather.under)
                    || p.lens_history
                        .as_ref()
                        .is_some_and(underwater::history::History::compares)
            });
            let surface = under.map_or(&p.pipeline, |pipelines| &pipelines.surface);
            let river = under.map_or(p.river_pipeline.as_ref(), |pipelines| {
                pipelines.river.as_ref()
            });
            pass.set_pipeline(film.unwrap_or(surface));
            pass.set_bind_group(
                2,
                p.environment
                    .group(frame.exposure_side)
                    .expect("exposure side"),
                &[],
            );
            let field = film
                .and(p.standing_group())
                .unwrap_or_else(|| p.render_group());
            pass.set_bind_group(3, field, &[]);
            if film.is_some() {
                pass.draw(0..3, 0..1);
                return;
            }
            if let Some(under) = under
                && p.gather.as_ref().is_some_and(|gather| gather.under)
            {
                pass.set_pipeline(&under.through_lens);
                let header = p.lens_cut.as_ref().expect("prepared lens").output();
                pass.set_vertex_buffer(0, header.slice(..8));
                pass.draw(0..3, 0..1);
                pass.set_pipeline(surface);
            }
            pass.set_vertex_buffer(0, p.mesh.slice(..));
            let mut river_active = false;
            if let Some(indices) = &p.indices {
                let mut drawn = 0;
                pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                let reduced = self.cache_quality.knobs()[3].value == 1;
                let view = prepare::support::View::new(
                    frame,
                    (self.offshore_displacement[0] + self.surf_reach).next_up(),
                );
                for draw in &p.draws {
                    if draw.is_river_body && !self.rivers_enabled {
                        continue;
                    }
                    let triangles = draw.indices(reduced);
                    if !triangles.is_empty()
                        && (self.interaction.is_some()
                            || draw.visible(frame, self.offshore_displacement))
                    {
                        if draw.river != river_active {
                            let pipeline = if draw.river {
                                river.expect("sampled river pipeline")
                            } else {
                                surface
                            };
                            pass.set_pipeline(pipeline);
                            river_active = draw.river;
                        }
                        draw.draw_supported(
                            triangles,
                            p.map.as_ref().filter(|_| self.surf_reach == 0.0),
                            &view,
                            |range| {
                                drawn += range.len();
                                // Keep the original range order at the translucent
                                // shore. A later ring must not mask an earlier
                                // contact before its colour has been blended.
                                if let Some(depth) = &p.sea_depth {
                                    pass.set_pipeline(depth);
                                    pass.draw_indexed(range.clone(), 0, 0..1);
                                    pass.set_pipeline(surface);
                                }
                                pass.draw_indexed(range, 0, 0..1);
                            },
                        );
                    }
                }
                p.recorded_indices
                    .store(drawn, std::sync::atomic::Ordering::Relaxed);
            }
            if let Some(tiles) = &p.hollow_tiles
                && tiles.index_count() > 0
            {
                if river_active {
                    pass.set_pipeline(surface);
                }
                pass.set_index_buffer(tiles.buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..tiles.index_count(), 0, 0..1);
            }
        }
    }
    fn after_opaque_runs(&self, index: usize, _: &ContributionFrame) -> bool {
        self.prepared.as_ref().is_some_and(|p| {
            if p.overlay_index() == Some(index) {
                self.recorded_overlay != 0
            } else if p.overlay_depth_index() == Some(index) {
                self.recorded_overlay != 0 && self.recorded_overlay != FieldOverlay::Queries as u32
            } else if p.mirror_visibility_index() == Some(index) {
                p.mirror_visibility
                    .as_ref()
                    .is_some_and(optics::mirror::visibility::Visibility::active)
            } else if p.mirror_index() == Some(index) {
                p.mirrors
                    .as_ref()
                    .is_some_and(optics::mirror::Mirrors::active)
            } else if index == p.gather_index() {
                p.gather.as_ref().is_some_and(optics::Gather::runs)
            } else if p.shaft_index() == Some(index) || p.lens_resolve_index() == Some(index) {
                p.gather.as_ref().is_some_and(|gather| gather.under)
            } else if p.rain_streaks_index() == Some(index) {
                p.rain
                    .as_ref()
                    .is_some_and(|rain| rain.streak_intensity() > 0.0)
            } else if p.lens_compare_index() == Some(index) {
                p.lens_history
                    .as_ref()
                    .is_some_and(underwater::history::History::compares)
            } else {
                p.lens_cut
                    .as_ref()
                    .is_some_and(underwater::cut_gpu::Cut::runs)
            }
        })
    }

    fn encode_after_opaque(
        &mut self,
        index: usize,
        pass: &mut wgpu::ComputePass<'_>,
        frame: &ContributionFrame,
    ) {
        if let Some(p) = &self.prepared {
            if p.mirror_visibility_index() == Some(index) {
                p.mirror_visibility
                    .as_ref()
                    .expect("prepared mirror visibility")
                    .encode(pass);
            } else if p.mirror_index() == Some(index) {
                p.mirrors
                    .as_ref()
                    .expect("prepared water mirrors")
                    .encode(pass);
            } else if index == p.gather_index() {
                if let Some(gather) = &p.gather {
                    gather.encode(
                        pass,
                        p.environment
                            .group(frame.exposure_side)
                            .expect("exposure side"),
                    );
                }
            } else if p.lens_resolve_index() == Some(index) {
                p.lens_cut
                    .as_ref()
                    .expect("lens resolver")
                    .resolve(pass, frame.render_extent);
            } else if p.shaft_index() == Some(index) {
                let quality = caustics::quality::Values::read(
                    self.light_quality.as_ref().expect("shaft quality"),
                );
                p.shafts.as_ref().expect("shaft pass").encode(
                    pass,
                    frame,
                    p.environment
                        .group(frame.exposure_side)
                        .expect("exposure side"),
                    quality.shaft_divisor,
                );
            } else if p.overlay_depth_index() == Some(index) {
                p.overlay_depth
                    .as_ref()
                    .expect("overlay depth pass")
                    .encode(pass, frame);
            } else if let Some(cut) = &p.lens_cut {
                cut.encode(pass);
            }
        }
    }
    fn encode_after_opaque_readback(&mut self, index: usize, encoder: &mut wgpu::CommandEncoder) {
        if let Some(p) = &mut self.prepared
            && p.mirror_visibility_index() == Some(index)
            && let Some(visibility) = &mut p.mirror_visibility
        {
            visibility.copy(encoder);
        }
    }

    fn submitted(&mut self, history_advanced: bool) {
        if history_advanced {
            self.previous_crest = Some(self.recorded_crest);
        }
        if let Some(p) = &mut self.prepared {
            if let Some(mirrors) = &mut p.mirrors {
                mirrors.submitted(history_advanced);
                let mut report = self.report.lock().expect("water report");
                report.submitted_mirrors = Some(mirrors.draws);
                report.submitted_mirror_visibility = mirrors.used_visibility;
            }
            if let Some(visibility) = &mut p.mirror_visibility {
                visibility.submitted(history_advanced);
            }
            if let Some(ambient) = &mut p.ambient {
                ambient.display_submitted();
            }
            if let Some(history) = &mut p.wave_history {
                history.submitted(history_advanced);
            }
            if let Some(history) = &mut p.lens_history {
                history.submitted(history_advanced);
            }
        }
        if self.live_waves.is_some() {
            let mut report = self.report.lock().expect("water report");
            report.submitted_forcing = self.recorded_forcing.as_ref().map(|witness| {
                (
                    witness.publication.revision(),
                    witness.publication.target_band_variances(),
                )
            });
            report.submitted_forcing_witness = self.recorded_forcing.take();
        }
        if let Some(sample) = self.recorded {
            self.cache_cadence.submit(sample.seconds, history_advanced);
            self.cascade_cadence
                .submit(sample.seconds, history_advanced);
        }
        if history_advanced
            && let Some(caustics) = self
                .prepared
                .as_mut()
                .and_then(|prepared| prepared.caustics.as_mut())
        {
            caustics.submitted();
        }
        if let Some(sample) = self.recorded {
            let now = sample.seconds;
            let mut report = self.report.lock().expect("water report");
            report.prior_water_seconds = report.water_seconds;
            report.water_seconds = Some(now);
            if let Some(flow) = &mut self.flow {
                flow.submit(history_advanced);
                report.flow_bands_ran = Some(flow.runs());
                report.river_depth =
                    (flow.inspection != Some(RiverInspection::Raster)).then(|| flow.depth());
                report.submitted_flow_age = Some(flow.field_age(now));
            }
        }
        if self.underwater.is_some() {
            self.report
                .lock()
                .expect("water report")
                .underwater_admitted = self
                .prepared
                .as_ref()
                .and_then(|p| p.gather.as_ref())
                .map(|gather| gather.under);
        }
        if let Some(rain) = self
            .prepared
            .as_mut()
            .and_then(|prepared| prepared.rain.as_mut())
        {
            rain.submitted();
            let mut report = self.report.lock().expect("water report");
            report.rain_drops = Some(rain.recorded_drops);
            report.rain_impacts = rain.impacts();
        }
        if history_advanced {
            if let Some(p) = &mut self.prepared {
                self.submitted_cache_levels = self.cache_quality.knobs()[0].value;
                self.submitted_mesh_density = self.cache_quality.knobs()[3].value;
                let (pattern, changed) = p.submit_pattern();
                let mut report = self.report.lock().expect("water report");
                report.lens_history_valid = p
                    .lens_history
                    .as_ref()
                    .map(underwater::history::History::history_valid);
                report.submitted_wind_bands = p.ambient.as_ref().map(|_| {
                    self.raised.wind(
                        self.display_only
                            .map(|visual| !visual || self.cascade_cadence.evaluates()),
                    )
                });
                report.submitted_long_cache = p
                    .ambient
                    .as_ref()
                    .map(|_| self.cache_cadence.evaluates() && self.raised.swell());
                report.submitted_surface_history_valid = Some(!self.invalid);
                let drawn = p
                    .recorded_indices
                    .load(std::sync::atomic::Ordering::Relaxed);
                report.drawn_surface_indices = Some(drawn);
                report.drawn_depth_indices = Some(if p.sea_depth.is_some() { drawn } else { 0 });
                report.submitted_surface_indices =
                    Some(p.surface_indices[usize::from(self.cache_quality.knobs()[3].value == 1)]);
                if let Some(tap) = &self.river_tap {
                    tap.0.lock().expect("river work").clone_from(&p.river_work);
                }
                report.foam_pattern = pattern;
                report.foam_pattern_invalidations += u64::from(changed);
                if let Some(tap) = &self.surf_tap {
                    *tap.0.lock().expect("surf witness") =
                        p.surf_cache.as_ref().map(|cache| cache.witness(&p.mesh));
                }
            }
            self.previous = self.recorded.take();
            if let Some(map) = self.prepared.as_mut().and_then(|p| p.map.as_mut()) {
                map.commit();
            }
            if let Some(query) = self.prepared.as_mut().and_then(|p| p.query.as_mut()) {
                query.submit_frame();
            }
            if let Some(interaction) = self.prepared.as_mut().and_then(|p| p.interaction.as_mut()) {
                self.report.lock().expect("water report").interaction = interaction.submit();
                if let Some(tap) = &self.interaction_tap {
                    *tap.0.lock().expect("interaction witness") = interaction.witness();
                }
            }
            if let Some(foam) = self.prepared.as_mut().and_then(|p| p.foam.as_mut()) {
                self.report.lock().expect("water report").foam = foam.submit();
                if let Some(tap) = &self.foam_tap {
                    *tap.0.lock().expect("foam witness") = foam.witness();
                }
            }
        }
    }
}
