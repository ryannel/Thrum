//! Earth atmosphere presentation on the renderer's existing device and graph.
//! The game supplies the sole Sun/time sample; no visual clock lives here.

use crate::shaders::wgsl;
use glam::Vec3;

use crate::error::RenderError;

mod catalogue;
mod cloud;
mod environment;
pub(crate) mod gpu;
pub(crate) mod graph;
pub(crate) mod ground_band;
mod model;
mod night;
pub(crate) mod overlay;
pub(crate) mod products;
pub(crate) mod reflection;
pub(crate) mod spectrum;
pub(crate) mod stage;

pub use catalogue::HARVARD_1908;
pub(crate) use cloud::CloudPrepared;
pub use cloud::{GpuSunMapping, SunOpticalDepth};
pub use environment::{EnvironmentEpoch, EnvironmentFrame, SurfaceSun, TrueSun};
pub use gpu::medium::ViewVolumeMediumTarget;
pub(crate) use gpu::{AtmospherePrepared, SecondaryAerial};
pub(crate) use graph::overlay_reads;
pub use ground_band::{GroundBand, GroundBandMapping};
pub use products::EnvironmentProducts;

/// Radius in metres used by the Earth profile. Long cloud rays must
/// follow the same tangent as molecular and aerosol transport.
pub const PLANET_RADIUS_METRES: f32 = crate::shader_constants::PLANET_RADIUS;

/// Resident storage of the opted-in view volume, for renderer diagnostics.
#[derive(Debug)]
pub struct ViewVolumeStorage {
    /// Cells across, down and along one view ray.
    pub grid: [u32; 3],
    /// Logical bytes of each prepared buffer and texture.
    pub resources: Vec<(&'static str, u64)>,
}

/// Submitted frames for the view volume's temporal blend to settle after a cut.
/// The reset frame already contains a complete transport column.
pub const VIEW_VOLUME_SETTLE_FRAMES: u32 = 8;

/// Cloud sampling source shared by the synthetic and cooked draw shader assemblies.
pub const CLOUD_SHADER_SOURCE: &str = concat!(
    "@group(1) @binding(13) var cloud_optical_depth: texture_2d<f32>;
",
    "@group(1) @binding(14) var<uniform> cloud_field: CloudField;
",
    "fn cloud_sun_direction() -> vec3<f32> { return aerial_frame.sun_lux.xyz; }
",
    wgsl!("atmosphere/cloud.wgsl"),
    wgsl!("atmosphere/cloud_factor.wgsl")
);

/// Projection and moment reconstruction shared by a GPU cloud
/// shadow producer and every consuming material.
pub const GPU_CLOUD_SECTION_SHADER_SOURCE: &str = wgsl!("atmosphere/cloud_section.wgsl");

/// GPU Sun-path plane sampling. Shader assemblies supply the `cloud_field`
/// mapping, `cloud_optical_depth` texture and `aerial_sampler` bindings.
pub const GPU_CLOUD_PLANE_SHADER_SOURCE: &str = concat!(
    wgsl!("atmosphere/cloud_section.wgsl"),
    wgsl!("atmosphere/cloud_gpu.wgsl")
);

/// The Earth profile's aerosol at ground level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aerosol {
    extinction_550_per_m: f32,
    angstrom_exponent: f32,
    /// The share of the light it intercepts that it scatters rather than absorbs.
    scattered: f32,
    /// How strongly it scatters forward: the mean cosine of its scattering angle.
    asymmetry: f32,
}

/// Extinction by the profile's own molecules at 550 nm and sea level, in inverse metres.
const CLEAN_AIR_550_PER_M: f32 = spectrum::EARTH.rayleigh[4];

impl Default for Aerosol {
    fn default() -> Self {
        Self {
            extinction_550_per_m: spectrum::EARTH.mie_extinction,
            angstrom_exponent: 0.0,
            scattered: Self::PROFILE_SCATTERED,
            asymmetry: Self::PROFILE_ASYMMETRY,
        }
    }
}

impl Aerosol {
    /// The Earth profile's sooty aerosol, which dulls a hazy horizon.
    const PROFILE_SCATTERED: f32 = spectrum::EARTH.mie_scattering / spectrum::EARTH.mie_extinction;
    const PROFILE_ASYMMETRY: f32 = 0.8;
    /// Clean continental aerosol, whose haze brightens the horizon all round.
    const CLEAN_SCATTERED: f32 = 0.97;
    const CLEAN_ASYMMETRY: f32 = 0.65;

    /// Clear air after rain or over high ground: about 100 km of visual range.
    pub const CLEAR: Self = Self::with_visual_range(100_000.0);
    /// Ordinary fair-weather air: about 60 km of visual range. The air of a new scene.
    pub const ORDINARY: Self = Self::with_visual_range(60_000.0);
    /// Summer haze: about 30 km of visual range.
    pub const HAZY: Self = Self::with_visual_range(30_000.0);

    /// Continental aerosol that, with clean air, leaves 2% contrast at `metres`.
    /// Molecules alone leave it at 330 km, the most this gives.
    #[must_use]
    pub const fn with_visual_range(metres: f32) -> Self {
        let aerosol = 3.912 / metres - CLEAN_AIR_550_PER_M;
        Self {
            extinction_550_per_m: if aerosol > 0.0 { aerosol } else { 0.0 },
            angstrom_exponent: 1.3,
            scattered: Self::CLEAN_SCATTERED,
            asymmetry: Self::CLEAN_ASYMMETRY,
        }
    }

    /// Construct aerosol from extinction at 550 nm in inverse metres and an
    /// Ångström exponent in 0–2.
    ///
    /// # Errors
    /// Returns invalid lighting for negative or nonfinite extinction or an
    /// exponent outside the supported range.
    pub fn new(extinction_550_per_m: f32, angstrom_exponent: f32) -> Result<Self, RenderError> {
        if !extinction_550_per_m.is_finite()
            || extinction_550_per_m < 0.0
            || !(0.0..=2.0).contains(&angstrom_exponent)
        {
            return Err(RenderError::InvalidLighting);
        }
        Ok(Self {
            extinction_550_per_m,
            angstrom_exponent,
            scattered: Self::PROFILE_SCATTERED,
            asymmetry: Self::PROFILE_ASYMMETRY,
        })
    }

    fn extinction_at(self, wavelength_nm: f32) -> f32 {
        self.extinction_550_per_m * (wavelength_nm / 550.0).powf(-self.angstrom_exponent)
    }

    fn band_extinction(self) -> [f32; 8] {
        spectrum::WAVELENGTHS_NM.map(|wavelength| self.extinction_at(wavelength))
    }

    /// Aerosol-dependent charts are ready in the first submitted frame
    /// carrying a changed aerosol.
    pub const CHART_LAG_FRAMES: u32 = 1;
}

#[derive(Clone, Copy, Debug)]
struct VolumeMedium {
    epoch: u64,
    grid: gpu::view_volume::DepthGrid,
}

/// Linear reflectance of the planet surface where a scene names no ground of its own.
pub const PLANET_GROUND: [f32; 3] = [0.1; 3];

/// Checked presentation sample for the Earth atmosphere profile.
/// Directions use world +Y up; illuminance is perpendicular, above atmosphere.
#[derive(Clone, Copy, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a choice of its own that a scene makes of its air"
)]
pub struct AtmosphereFrame {
    toward_sun: [f32; 3],
    solar_illuminance_lux: f32,
    solar_colour: [f32; 3],
    camera_altitude_m: f32,
    profile_epoch: u64,
    nightglow: bool,
    night_aerial_gain: f32,
    simulation_time_seconds: f64,
    aerosol: Option<Aerosol>,
    ground: Option<[f32; 3]>,
    open: bool,
    sky_brightness: f32,
    view_volume: bool,
    medium: Option<VolumeMedium>,
    overlay_exposure_adaptation: bool,
    overlay_state: [f32; 2],
    volume_depth_factor: u8,
    // One prepared CPU result serves the packed light and the lent identity.
    surface_irradiance_lux: [f32; 3],
}

impl AtmosphereFrame {
    /// Admit and normalize one finite Sun sample. The fixed profile supports
    /// camera altitudes from sea level to 100 km and nonnegative Rec.709 colour
    /// with photometric luminance one (within 0.001).
    ///
    /// # Errors
    /// Returns invalid lighting for unsupported altitude, colour or direction.
    pub fn new(
        toward_sun: [f32; 3],
        solar_illuminance_lux: f32,
        solar_colour: [f32; 3],
        camera_altitude_m: f32,
        profile_epoch: u64,
    ) -> Result<Self, RenderError> {
        let direction = Vec3::from_array(toward_sun);
        let scale = direction.abs().max_element();
        let y = Vec3::from_array(solar_colour).dot(crate::light::LUMA);
        if !direction.is_finite()
            || scale <= 0.0
            || !solar_illuminance_lux.is_finite()
            || !(0.0..=1_000_000.0).contains(&solar_illuminance_lux)
            || !solar_colour.iter().all(|x| x.is_finite() && *x >= 0.0)
            || (y - 1.0).abs() > 0.001
            || !camera_altitude_m.is_finite()
            || !(0.0..=100_000.0).contains(&camera_altitude_m)
        {
            return Err(RenderError::InvalidLighting);
        }
        let toward_sun = (direction / scale).normalize().to_array();
        let transmission = model::sun_transmittance(camera_altitude_m, toward_sun[1]);
        Ok(Self {
            toward_sun,
            solar_illuminance_lux,
            solar_colour,
            camera_altitude_m,
            profile_epoch,
            nightglow: false,
            night_aerial_gain: 1.0,
            simulation_time_seconds: 0.0,
            aerosol: None,
            ground: None,
            open: false,
            sky_brightness: 1.0,
            view_volume: false,
            medium: None,
            overlay_exposure_adaptation: false,
            overlay_state: [0.0; 2],
            volume_depth_factor: 1,
            surface_irradiance_lux: std::array::from_fn(|i| {
                solar_colour[i] * solar_illuminance_lux * transmission[i]
            }),
        })
    }

    /// Select variable aerosol for the scene's prepared atmosphere. Supply
    /// aerosol with subsequent frame samples to update its charts in place.
    #[must_use]
    pub fn with_aerosol(mut self, aerosol: Aerosol) -> Self {
        let transmission = model::sun_transmittance_with_aerosol(
            self.camera_altitude_m,
            self.toward_sun[1],
            aerosol,
        );
        self.surface_irradiance_lux = std::array::from_fn(|i| {
            self.solar_colour[i] * self.solar_illuminance_lux * transmission[i]
        });
        self.aerosol = Some(aerosol);
        self
    }

    /// Set the linear colour of the land the sky sees below the horizon. It lights the scene
    /// from below and shows in reflections, and distant ground past the scene's own takes it.
    /// Light scattered many times keeps the planet's 10% average. [`PLANET_GROUND`] unless set.
    ///
    /// # Errors
    /// Returns invalid lighting unless each channel is within 0–1.
    pub fn with_ground_colour(mut self, colour: [f32; 3]) -> Result<Self, RenderError> {
        if !colour.iter().all(|channel| (0.0..=1.0).contains(channel)) {
            return Err(RenderError::InvalidLighting);
        }
        self.ground = Some(colour);
        Ok(self)
    }

    /// Let the sky go on below the horizon, with no planet in it: a scene that hangs in the air.
    /// What is seen there lights the scene from below and shows in reflections, as the land does.
    /// With [`Self::with_ground_colour`] too it has a floor, such as a sea of cloud, whose edge haze
    /// hides.
    #[must_use]
    pub fn with_open_sky(mut self) -> Self {
        self.open = true;
        self
    }

    /// Draw the daylit sky this many times as bright as it is, with the haze over distant things and
    /// their mirror images, and leave the light it gives as it is. Colours are named as they look,
    /// about twice as bright as the grass, brick and earth they stand for, so a true sky looks dull
    /// over them. The glow round the Sun is raised less. The whole of it shows with the Sun 20
    /// degrees up, and none once it has set or under a Moon. The mirror image of a sky with cloud
    /// keeps its true brightness.
    ///
    /// # Errors
    /// Returns invalid lighting for a brightness outside 1–4, including one that is not finite.
    pub fn with_sky_brightness(mut self, brightness: f32) -> Result<Self, RenderError> {
        if !(1.0..=4.0).contains(&brightness) {
            return Err(RenderError::InvalidLighting);
        }
        self.sky_brightness = brightness;
        Ok(self)
    }

    /// How bright the camera sees the sky with the Sun, or the Moon, where it is.
    pub(crate) fn seen_sky_brightness(self) -> f32 {
        // The sine of 20 degrees, and far more light than a Moon gives.
        const HIGH: f32 = 0.342;
        const DAYLIGHT: f32 = 10_000.0;
        let height = (self.toward_sun[1] / HIGH).clamp(0.0, 1.0);
        let day = (self.solar_illuminance_lux / DAYLIGHT).min(1.0);
        1.0 + (self.sky_brightness - 1.0) * day * height * height * (3.0 - 2.0 * height)
    }

    /// The land's colour below the horizon.
    #[must_use]
    pub fn ground_colour(self) -> [f32; 3] {
        self.ground.unwrap_or(PLANET_GROUND)
    }

    /// Whether the scene said what is below it, with [`Self::with_ground_colour`] or
    /// [`Self::with_open_sky`].
    pub(crate) fn names_ground(self) -> bool {
        self.open || self.ground.is_some()
    }

    /// The observer record's ground lane: the tint over the planet's own grey, zero when a scene
    /// names no ground, then the radiance the ground returns for each lux, by luminance.
    /// For an open sky the last is below zero, by the light that comes from below it, and
    /// it has no tint but for a floor.
    pub(crate) fn ground_record(self) -> [f32; 4] {
        const OPEN: f32 = 0.3;
        if self.open && self.ground.is_none() {
            return [0.0, 0.0, 0.0, -OPEN / std::f32::consts::PI];
        }
        let sign = if self.open { -1.0 } else { 1.0 };
        let ground = self.ground_colour();
        let [r, g, b] = std::array::from_fn(|i| ground[i] / PLANET_GROUND[i] - 1.0);
        let luminance = if ground == PLANET_GROUND {
            PLANET_GROUND[0]
        } else {
            Vec3::from_array(ground).dot(crate::light::LUMA)
        };
        [r, g, b, sign * luminance / std::f32::consts::PI]
    }

    pub(crate) fn variable_aerosol(self) -> bool {
        self.aerosol.is_some()
    }

    /// Declare the view volume at scene preparation. Subsequent frame samples
    /// keep the declaration while they change Sun, aerosol or camera.
    #[must_use]
    pub fn with_view_volume(mut self) -> Self {
        self.view_volume = true;
        self.aerosol = Some(self.aerosol.unwrap_or_default());
        self
    }

    /// Declare a provider on the same quadratic grid as clear air. A zero
    /// coefficient field retains the air sample locations. Change the epoch
    /// when a provider reset invalidates the previous samples.
    #[must_use]
    pub fn with_view_volume_medium(self, source_epoch: u64) -> Self {
        self.with_medium(source_epoch, gpu::view_volume::DepthGrid::Quadratic)
    }

    /// Concentrate near samples around the observer for a medium with short
    /// spatial features, such as ground mist. The provider must integrate
    /// the longer cells at the far end of the near range. Keep this grid
    /// fixed for the prepared view, even as the mist clears.
    #[must_use]
    pub fn with_logarithmic_view_volume_medium(self, source_epoch: u64) -> Self {
        self.with_medium(source_epoch, gpu::view_volume::DepthGrid::Logarithmic)
    }

    fn with_medium(mut self, epoch: u64, grid: gpu::view_volume::DepthGrid) -> Self {
        self = self.with_view_volume();
        self.medium = Some(VolumeMedium { epoch, grid });
        self
    }

    /// Use the sky overlay's open-sky display exposure when a view volume is present.
    /// Keep this declaration in subsequent frame samples. The incident meter still
    /// measures local light.
    #[must_use]
    pub fn with_overlay_exposure_adaptation(mut self) -> Self {
        self.overlay_exposure_adaptation = true;
        self
    }

    /// Say which sky the overlay draws with two numbers from 0 to 1, such as how much of it is covered
    /// and by which kind of cloud. While they change, light that is gathered over many pictures
    /// follows them everywhere at once.
    #[must_use]
    pub fn with_overlay_state(mut self, state: [f32; 2]) -> Self {
        self.overlay_state = state.map(|share| if share.is_finite() { share } else { 0.0 });
        self
    }

    /// Double the view volume's depth resolution for convergence measurements.
    #[cfg(feature = "creation-counters")]
    #[must_use]
    pub fn with_double_view_volume_slices(mut self) -> Self {
        self = self.with_view_volume();
        self.volume_depth_factor = 2;
        self
    }

    pub(crate) fn view_volume(self) -> bool {
        self.view_volume
    }

    /// Include the clear Earth moonless background and its scattered light.
    /// The profile is supported up to 15 km observer altitude.
    #[must_use]
    pub fn with_nightglow(mut self) -> Self {
        self.nightglow = true;
        self
    }

    /// Scale the existing night in-scatter along finite view paths. This
    /// presentation calibration keeps transmittance, the disk-free sky and
    /// physical incident illumination unchanged. Unit gain keeps the Earth
    /// profile's uncalibrated aerial perspective.
    ///
    /// # Errors
    /// Returns invalid lighting for a gain outside 1–4, including nonfinite gain.
    pub fn with_night_aerial_gain(mut self, gain: f32) -> Result<Self, RenderError> {
        if !(1.0..=4.0).contains(&gain) {
            return Err(RenderError::InvalidLighting);
        }
        self.night_aerial_gain = gain;
        Ok(self)
    }

    /// Set the simulation's sampled presentation time in seconds. Static callers
    /// retain time zero. This changes chart contents without replacing resources.
    ///
    /// # Errors
    /// Returns invalid lighting when the time is nonfinite.
    pub fn with_simulation_time(mut self, seconds: f64) -> Result<Self, RenderError> {
        if !seconds.is_finite() {
            return Err(RenderError::InvalidLighting);
        }
        self.simulation_time_seconds = seconds;
        Ok(self)
    }

    /// Whether the night profile can contribute for this view.
    #[must_use]
    pub fn nightglow_active(self) -> bool {
        self.nightglow
            && self.camera_altitude_m <= crate::shader_constants::NIGHT_TERMINAL_MAX_ALTITUDE
    }

    /// Unit world-space receiver-to-Sun direction.
    #[must_use]
    pub fn toward_sun(self) -> [f32; 3] {
        self.toward_sun
    }

    /// The checked simulation presentation time supplied by the source.
    #[must_use]
    pub fn simulation_time_seconds(self) -> f64 {
        self.simulation_time_seconds
    }

    pub(crate) fn directional(self) -> ([f32; 3], [f32; 3]) {
        (self.toward_sun, self.surface_irradiance_lux)
    }
}

#[cfg(test)]
mod tests;
