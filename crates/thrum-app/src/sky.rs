//! A still scene under a physically based sky: the kit behind the starter.
//!
//! [`SkyGame`] is a complete [`Game`]: the world is still by default (a game may select
//! [`SkyGame::with_tick_duration`]), and the renderer draws Earth's
//! atmosphere and Sun with a camera meter for exposure, a lit ground that receives the Sun's
//! shadows, and cooked meshes ([`SkyGame::with_meshes`]) or another engine contribution in the
//! same lit scene. Each frame the game's update maps its [`Controls`] onto a [`Sky`]: the Sun's
//! elevation and azimuth and a look-at [`Camera`]. The meshes' WGSL material hook, named by
//! `THRUM_MATERIAL`, reloads on `L` beside the parameter file. [`run`] opens the window, or renders one PNG
//! offscreen when `THRUM_CAPTURE_PNG` names a file.
//!
//! World units are metres with +Y up and the ground at Y = 0; north is -Z and east is +X.
//!
//! ```no_run
//! use thrum_app::{Config, sky::{self, Camera, Controls, Display, MeshPlacement, SkyGame}};
//!
//! sky::run(Config::new("my-scene", "My scene"), || {
//!     let mut controls = Controls::new();
//!     let sun = controls
//!         .slider("sun.elevation", "Sun elevation", -10.0..=90.0)
//!         .default(20.0)
//!         .display(Display::plain(1, "°"))
//!         .add()?;
//!     let camera = Camera::look_at([0.0, 1.7, 6.0], [0.0, 1.0, 0.0], 40.0);
//!     let rock = MeshPlacement::new("meshes/rock", "textures/white").on_ground();
//!     let game = SkyGame::new(controls, camera, move |controls, sky| {
//!         sky.sun_elevation_degrees = controls.get(sun);
//!     });
//!     game.with_meshes(vec![rock]).map_err(Into::into)
//! });
//! ```

mod ambient;
mod camera_chain;
mod global_illumination;
mod look;
pub use ambient::{AmbientOcclusionObserver, AmbientOcclusionReport, ambient_occlusion_gpu_ns};
pub use camera_chain::CameraChainObserver;
pub use global_illumination::{GlobalIlluminationObserver, ReflectionsObserver};
pub use look::LookObserver;
pub use thrum_render::atmosphere::Aerosol;
pub use thrum_render::capabilities::{
    AmbientOcclusionMethod, AmbientOcclusionRequest, AmbientOcclusionSelection, CameraChainRequest,
    CameraChainSelection, CameraEffects, CameraStage, GlobalIlluminationFallback,
    GlobalIlluminationMethod, GlobalIlluminationRequest, GlobalIlluminationSelection,
    RayStructureSelection, ReflectionsMethod, ReflectionsRequest, ReflectionsSelection,
};
pub use thrum_render::look::{Look, ResolvedLook, Sampling};
pub use thrum_render::synthetic::SyntheticPointLight as PointLight;
#[cfg(all(target_arch = "wasm32", feature = "scene-page"))]
mod browser;
#[cfg(all(target_arch = "wasm32", not(feature = "scene-page")))]
mod browser {
    pub(super) fn feed() -> Result<thrum_asset_gpu::RemoteFeed, String> {
        Err("a scene's page reads its store with thrum-app's `scene-page` feature".into())
    }
}
#[cfg(any(test, target_os = "macos"))]
mod capture;
#[cfg(all(feature = "dev-link", target_os = "macos"))]
mod linked;
#[cfg(all(feature = "dev-link", target_os = "macos"))]
pub(crate) use capture::SETTLE_FRAMES;
#[cfg(target_os = "macos")]
pub use capture::{HeadlessDeviceError, headless_device, headless_device_for};
#[cfg(target_os = "macos")]
mod live_capture;
#[cfg(target_os = "macos")]
mod replay;
#[cfg(target_os = "macos")]
pub use replay::{REPLAY_VARIABLE, run_replay};

use std::{
    error::Error,
    sync::{Arc, Mutex},
    time::Duration,
};

#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
use thrum_asset_gpu::MaterialOutcome;
pub use thrum_asset_gpu::{AnimationSample, CookedMaterial, MeshPlacement, SkinnedPlacement};
use thrum_asset_gpu::{CookedAssets, CookedConfig, CookedStats, MaterialHook, MaterialReadError};
mod scene_controls;
pub use scene_controls::SceneControls;
#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
use scene_controls::{SceneControlsSink, SceneControlsSource};
pub use thrum_controls::{ControlId, Controls, Display, Edited, Slider, Text, Value};
use thrum_core::{
    WorldEpoch,
    sim::{SnapshotId, WorldAdvance, WorldPublication},
};
pub use thrum_render::atmosphere::HARVARD_1908;
#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
use thrum_render::{
    abi::{InstanceRecord, MaterialRecord},
    synthetic::SyntheticScene,
};
use thrum_render::{
    atmosphere::AtmosphereFrame,
    contribution::SceneContribution,
    error::RenderError,
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{FrameError, FrameWorld, SceneFrame, SceneSource},
    synthetic::{DisplayOverlay, FrameLighting, Reconstruction, SdrToneMap, SyntheticView},
};

#[cfg(not(target_arch = "wasm32"))]
use crate::Config;
use crate::GameError;
use crate::device_picture::{self, FALLBACK_EXPOSURE, FAR_M, SOLAR_LUX};
#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
use crate::{Edits, Game, Gpu, Prepared};
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
use thrum_render::{
    capabilities::DeviceCapabilities,
    runtime::{FrameConfig, FrameHost},
};

/// Environment variable naming a PNG file: [`run`] renders one frame there without a window.
pub const CAPTURE_VARIABLE: &str = "THRUM_CAPTURE_PNG";
/// Environment variable naming the cooked asset store that [`SkyGame::with_meshes`] draws
/// from; `./dev scene <folder>` cooks the folder's `assets/` and sets it.
pub const STORE_VARIABLE: &str = "THRUM_ASSET_STORE";
/// Names the cooked meshes' WGSL material hook, which `./dev scene` sets to the folder's
/// `material.wgsl` when there is one.
pub const MATERIAL_VARIABLE: &str = "THRUM_MATERIAL";

/// Failure while building a sky kit scene.
#[derive(Debug)]
pub enum SkyBuildError {
    /// A control declaration is invalid.
    Control(thrum_controls::ControlError),
    /// A cooked store or placement could not be used.
    Cooked(CookedSetupError),
    /// The fixed tick duration is invalid.
    Clock(WorldClockError),
    /// The creator's own scene setup failed.
    Scene(Box<dyn Error>),
}

impl std::fmt::Display for SkyBuildError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Control(error) => error.fmt(formatter),
            Self::Cooked(error) => error.fmt(formatter),
            Self::Clock(error) => error.fmt(formatter),
            Self::Scene(error) => error.fmt(formatter),
        }
    }
}

impl Error for SkyBuildError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(match self {
            Self::Control(error) => error,
            Self::Cooked(error) => error,
            Self::Clock(error) => error,
            Self::Scene(error) => error.as_ref(),
        })
    }
}

impl From<thrum_controls::ControlError> for SkyBuildError {
    fn from(error: thrum_controls::ControlError) -> Self {
        Self::Control(error)
    }
}

impl From<CookedSetupError> for SkyBuildError {
    fn from(error: CookedSetupError) -> Self {
        Self::Cooked(error)
    }
}

impl From<WorldClockError> for SkyBuildError {
    fn from(error: WorldClockError) -> Self {
        Self::Clock(error)
    }
}

/// Failure before the sky kit can attach its cooked placements.
#[derive(Debug)]
pub enum CookedSetupError {
    /// The scene's cooked publication is unavailable.
    Store(String),
    /// The placement table is invalid.
    Placement(thrum_asset_gpu::PlacementError),
}

impl std::fmt::Display for CookedSetupError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Store(message) => formatter.write_str(message),
            Self::Placement(error) => error.fmt(formatter),
        }
    }
}

impl Error for CookedSetupError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Store(_) => None,
            Self::Placement(error) => Some(error),
        }
    }
}

/// Linear base colour of the default ground: dry, grassy earth.
pub const DEFAULT_GROUND: [f32; 3] = thrum_render::look::EARTH;
/// Half the width of the ground square, in metres: it reaches within a pixel of the horizon
/// from standing height, where the sky's own planet surface takes over.
#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
const GROUND_HALF_WIDTH_M: f32 = 4_000.0;
/// Half the ground slab's thickness; its top face is the ground at Y = 0.
const GROUND_HALF_DEPTH_M: f32 = 0.5;
#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
const GROUND_ROUGHNESS: f32 = 0.95;

/// The near clip plane of every kit camera, in metres.
const NEAR_M: f32 = 0.1;
/// The still world's one committed endpoint.
const STILL: SourceTick = SourceTick {
    epoch: 1,
    tick: 0,
    timeline: 0,
};

/// A perspective camera at `position` looking at `target`, with +Y up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Eye position in metres, up to 100 km above sea level. Below sea level,
    /// atmospheric lighting is sampled at sea level while the view keeps its height.
    pub position: [f32; 3],
    /// Point the camera looks at, in metres; not straight above or below the eye.
    pub target: [f32; 3],
    /// Vertical field of view in degrees, between 1 and 170.
    pub vertical_fov_degrees: f32,
}

impl Camera {
    /// A camera at `position` looking at `target` with a vertical field of view in degrees.
    #[must_use]
    pub const fn look_at(position: [f32; 3], target: [f32; 3], vertical_fov_degrees: f32) -> Self {
        Self {
            position,
            target,
            vertical_fov_degrees,
        }
    }

    fn view(&self, extent: [u32; 2]) -> Result<SyntheticView, FrameError> {
        if !self.position[1].is_finite() || self.position[1] > 100_000.0 {
            return Err(FrameError::Scene(format!(
                "camera height {} m must be finite and at most 100 km above sea level",
                self.position[1]
            )));
        }
        if !(1.0..=170.0).contains(&self.vertical_fov_degrees) {
            return Err(FrameError::Scene(format!(
                "camera field of view {}° is outside 1–170°",
                self.vertical_fov_degrees
            )));
        }
        SyntheticView::perspective(
            self.position,
            self.target,
            [0.0, 1.0, 0.0],
            self.vertical_fov_degrees.to_radians(),
            extent[0] as f32 / extent[1].max(1) as f32,
            NEAR_M,
            FAR_M,
        )
        .map_err(FrameError::Render)
    }

    /// Whether moving from this camera to `next` in one update is a cut: a jump further than any
    /// vehicle travels between two updates, or a turn past 60°. History from the old view would
    /// only smear across the new one.
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    fn cuts_to(&self, next: &Self) -> bool {
        const JUMP_M: f32 = 20.0;
        let between = |from: [f32; 3], to: [f32; 3]| [0, 1, 2].map(|axis| to[axis] - from[axis]);
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let moved = between(self.position, next.position);
        let old = between(self.position, self.target);
        let new = between(next.position, next.target);
        dot(moved, moved) > JUMP_M * JUMP_M
            || dot(old, new) < 0.5 * (dot(old, old) * dot(new, new)).sqrt()
    }
}

/// What the scene shows this frame; the game's update edits it from controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    /// Shared camera exposure bias in stops; positive values brighten the entire scene.
    pub exposure_compensation_ev: f32,
    /// Produce depth, unjittered motion and reactive inputs for temporal consumers, and keep
    /// their history through edits. On for a [`Look`] that builds up over frames.
    pub temporal_inputs: bool,
    /// Sun height above the horizon in degrees, -90 to 90; below zero is twilight or night.
    pub sun_elevation_degrees: f32,
    /// Sun bearing in degrees clockwise from north (-Z) through east (+X).
    pub sun_azimuth_degrees: f32,
    /// The look-at camera.
    pub camera: Camera,
    /// Keep this identity stable through motion; change it for a camera cut.
    pub camera_epoch: u64,
    /// Show exposure zones in place of the picture: exposed luminance in one-stop
    /// false-colour bands, grey at a metered mid-grey card, blues below, yellow to pink above.
    pub exposure_zones: bool,
}

impl Sky {
    /// Unit world direction from the scene toward the Sun.
    #[must_use]
    pub fn toward_sun(&self) -> [f32; 3] {
        let (sin_elevation, cos_elevation) = self.sun_elevation_degrees.to_radians().sin_cos();
        let (sin_azimuth, cos_azimuth) = self.sun_azimuth_degrees.to_radians().sin_cos();
        [
            cos_elevation * sin_azimuth,
            sin_elevation,
            -cos_elevation * cos_azimuth,
        ]
    }

    /// Refuse values the renderer cannot draw, naming the field and the fix.
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    fn check(&self) -> Result<(), String> {
        if !(-24.0..=24.0).contains(&self.exposure_compensation_ev) {
            return Err("exposure_compensation_ev must be within -24..=24".into());
        }
        if !(-90.0..=90.0).contains(&self.sun_elevation_degrees) {
            return Err(format!(
                "sun_elevation_degrees {} must be within -90..=90",
                self.sun_elevation_degrees
            ));
        }
        if !self.sun_azimuth_degrees.is_finite() {
            return Err("sun_azimuth_degrees must be finite".to_owned());
        }
        self.camera
            .view([16, 9])
            .map(drop)
            .map_err(|error| match error {
                FrameError::Render(RenderError::InvalidView) => {
                    "camera position and target must be finite, distinct and not vertically aligned"
                        .to_owned()
                }
                FrameError::Scene(message) => message,
                other => other.to_string(),
            })
    }

    fn lighting(&self, nightglow: bool) -> Result<FrameLighting, RenderError> {
        AtmosphereFrame::new(
            self.toward_sun(),
            SOLAR_LUX,
            [1.0; 3],
            self.camera.position[1].max(0.0),
            1,
        )
        .map(|light| {
            FrameLighting::Atmosphere(if nightglow {
                light.with_nightglow()
            } else {
                light
            })
        })
    }
}

/// Progress of the scene's contribution, reported by the game's status probe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContentStatus {
    /// Nothing drawn yet.
    Loading,
    /// The content generation now drawn; a new number means a hot reload swapped in.
    Drawn(u64),
    /// The content cannot draw; the message names the cause.
    Failed(String),
}

/// The kit's world: still by default, optionally advancing a game's fixed clock.
#[derive(Default)]
pub struct StillWorld {
    tick_duration: Option<Duration>,
    now: Duration,
    wall_now: Duration,
    paused: bool,
    presentation_hold: bool,
    tick: u64,
    fixed_update: Option<FixedUpdate>,
}

type FixedUpdate = Box<dyn FnMut(SourceTick, Duration) + Send>;

impl std::fmt::Debug for StillWorld {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StillWorld")
            .field("tick", &self.tick)
            .field("paused", &self.paused)
            .finish_non_exhaustive()
    }
}

impl StillWorld {
    /// Create a still world whose clock advances at the given fixed step.
    /// # Errors
    /// Refuses a step shorter than one microsecond.
    pub fn with_tick_duration(step: Duration) -> Result<Self, WorldClockError> {
        if step < Duration::from_micros(1) {
            return Err(WorldClockError::StepTooShort);
        }
        Ok(Self {
            tick_duration: Some(step),
            ..Self::default()
        })
    }

    /// Stop the clock, discarding its partial tick and holding the committed endpoint.
    ///
    /// # Panics
    /// Panics if the partial tick exceeds a `u64` nanosecond count.
    pub fn pause(&mut self) {
        self.paused = true;
        self.presentation_hold = true;
        if let Some(step) = self.tick_duration {
            self.now -= Duration::from_nanos(
                u64::try_from(self.now.as_nanos() % step.as_nanos())
                    .expect("a sub-tick fraction fits in u64 nanoseconds"),
            );
        }
    }

    /// Start a new wall-time span, holding until its first full tick commits.
    pub fn resume(&mut self, now: Duration) {
        self.wall_now = now.max(self.wall_now);
        self.paused = false;
        self.presentation_hold = true;
    }
}

/// Invalid fixed clock configuration for a kit scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldClockError {
    /// The step must be at least one microsecond.
    StepTooShort,
}
impl std::fmt::Display for WorldClockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("world tick duration must be at least one microsecond")
    }
}
impl Error for WorldClockError {}

// Measure the callback batch on the host clock. The simulated interval
// can be held, replayed or accelerated independently of the work it took.
#[cfg(not(target_arch = "wasm32"))]
fn time_updates(run: impl FnOnce()) -> Duration {
    let start = Instant::now();
    run();
    start.elapsed()
}

#[cfg(target_arch = "wasm32")]
fn time_updates(run: impl FnOnce()) -> Duration {
    let clock = web_sys::window().and_then(|window| window.performance());
    let start = clock.as_ref().map(web_sys::Performance::now);
    run();
    match (clock, start) {
        (Some(clock), Some(start)) => {
            Duration::from_secs_f64((clock.now() - start).max(0.0) / 1000.0)
        }
        _ => Duration::ZERO,
    }
}

impl FrameWorld for StillWorld {
    type Page = SourceTick;

    fn source(&self) -> SourceTick {
        SourceTick {
            tick: self.tick,
            ..STILL
        }
    }
    fn tick_duration(&self) -> Duration {
        self.tick_duration
            .unwrap_or(Duration::from_secs_f64(1.0 / 60.0))
    }
    fn has_current_page(&self) -> bool {
        true
    }
    fn is_threaded(&self) -> bool {
        false
    }
    fn advance(&mut self, now: Duration) -> Result<WorldAdvance, FrameError> {
        let previous = self.tick;
        let mut tick_cpu = Duration::ZERO;
        if let Some(step) = self.tick_duration {
            let wall_now = now.max(self.wall_now);
            if !self.paused {
                self.now += wall_now.saturating_sub(self.wall_now);
            }
            self.wall_now = wall_now;
            let due = u64::try_from(self.now.as_nanos() / step.as_nanos()).unwrap_or(u64::MAX);
            let endpoint = self.source();
            if due > previous
                && let Some(update) = &mut self.fixed_update
            {
                tick_cpu = time_updates(|| {
                    for tick in (previous..due).map(|tick| tick + 1) {
                        self.tick = tick;
                        update(SourceTick { tick, ..endpoint }, step);
                    }
                });
            }
            self.tick = due;
            if self.tick > previous {
                self.presentation_hold = false;
            }
        }
        Ok(WorldAdvance {
            tick: self.tick,
            overload: None,
            completed_ticks: u32::try_from(self.tick.saturating_sub(previous)).unwrap_or(u32::MAX),
            queued_ticks: 0,
            projected_changes: 0,
            projection_lost_ticks: 0,
            skipped_publications: 0,
            recovered_publication: false,
            tick_cpu,
        })
    }
    fn publication(&mut self) -> Result<WorldPublication<SourceTick>, FrameError> {
        Ok(WorldPublication {
            id: SnapshotId {
                epoch: WorldEpoch(STILL.epoch),
                tick: self.tick,
            },
            timeline: STILL.timeline,
            page: self.source(),
        })
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the interpolation fraction is clamped to zero through one"
    )]
    fn presentation_alpha_at(&self, lead: Duration) -> f32 {
        if !self.is_interpolating() {
            return 1.0;
        }
        self.tick_duration.map_or(1.0, |step| {
            ((self.now + lead).as_secs_f64() / step.as_secs_f64() - self.tick as f64)
                .clamp(0.0, 1.0) as f32
        })
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded presentation phase needs only f32 precision"
    )]
    fn display_phase_at(&self, lead: Duration) -> f32 {
        if !self.is_interpolating() {
            return 1.0;
        }
        self.tick_duration.map_or(1.0, |step| {
            ((self.now + lead).as_secs_f64() / step.as_secs_f64() - self.tick as f64)
                .clamp(0.0, 1.0 + 0.050 / step.as_secs_f64()) as f32
        })
    }
    fn is_interpolating(&self) -> bool {
        self.tick_duration.is_some() && !self.paused && !self.presentation_hold
    }
    fn tick_due_time(&self) -> Option<Duration> {
        if self.paused {
            return None;
        }
        self.tick_duration.map(|step| {
            self.wall_now.saturating_sub(Duration::from_nanos(
                u64::try_from(self.now.as_nanos() % step.as_nanos())
                    .expect("a sub-tick fraction fits in u64 nanoseconds"),
            ))
        })
    }
}

/// The directional lighting and the air it passes through are selected
/// together. Only the local-medium route requires a coefficient provider.
#[derive(Clone, Copy, Debug)]
enum OverlayAir {
    Average,
    Spatial,
    Medium(Aerosol),
}

/// Sky, Sun, exposure and camera policy of a still scene, sampled by the renderer.
#[derive(Debug)]
pub struct SkyScene {
    sky: Sky,
    stars: Option<Stars>,
    presentation_aerosol: Option<PresentationAerosol>,
    presentation_sky: Option<PresentationSky>,
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    render_control: Option<(f32, RenderControlUpdate)>,
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    scene_controls: Option<SceneControlsSink>,
    meter_medium: Option<MeterMedium>,
    ground: bool,
    nightglow: bool,
    sky_overlay: Option<OverlayAir>,
    overcast: bool,
    look: Look,
    reconstruction: Reconstruction,
    overlay: DisplayOverlay,
}

type StarBasis = dyn Fn(SourceTick, f32, [f32; 3]) -> [[f32; 3]; 3] + Send;
struct Stars {
    catalogue: &'static [[f32; 4]],
    basis: Box<StarBasis>,
}

impl std::fmt::Debug for Stars {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stars")
            .field("count", &self.catalogue.len())
            .finish_non_exhaustive()
    }
}

struct PresentationAerosol(Box<dyn Fn(SourceTick, f32) -> Aerosol + Send>);

impl std::fmt::Debug for PresentationAerosol {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PresentationAerosol")
            .finish_non_exhaustive()
    }
}

type SampleSky = dyn Fn(SourceTick, f32, &mut Sky) + Send;
struct PresentationSky(Box<SampleSky>);

impl std::fmt::Debug for PresentationSky {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PresentationSky").finish_non_exhaustive()
    }
}

#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
type ApplyRenderControl = dyn FnMut(f32, &Sky) + Send;

#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
struct RenderControlUpdate(Box<ApplyRenderControl>);

#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
impl std::fmt::Debug for RenderControlUpdate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RenderControlUpdate")
            .finish_non_exhaustive()
    }
}

struct MeterMedium(Box<dyn Fn(Camera, SourceTick, f32) -> [f32; 3] + Send>);

impl std::fmt::Debug for MeterMedium {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MeterMedium").finish_non_exhaustive()
    }
}

impl SceneSource<SourceTick> for SkyScene {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        // The still world's only instance is the ground slab in slot 0; other content comes
        // from the contribution.
        into.extract(*page, [0.0; 3], |sink| {
            if self.ground {
                let centre = [0.0, -f64::from(GROUND_HALF_DEPTH_M), 0.0];
                sink.push(0, 1, 1, centre, 0);
            }
        })
    }

    fn frame(
        &self,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
        lighting: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        let mut sky = self.sky;
        if let Some(sample) = &self.presentation_sky {
            (sample.0)(source, alpha, &mut sky);
        }
        let camera = sky.camera;
        let view = camera
            .view(extent)?
            .with_history_epoch(sky.camera_epoch)
            .with_temporal_inputs(
                sky.temporal_inputs || self.reconstruction != Reconstruction::Off,
            );
        let lighting = match lighting {
            Some(published) => published,
            None => sky.lighting(self.nightglow)?,
        };
        let lighting = self
            .air(lighting, source, alpha)
            .map_err(FrameError::Render)?;
        let view = match lighting {
            // A flat incident-light meter, darkened below daylight so twilight reads dim.
            FrameLighting::Atmosphere(_) => device_picture::meter_daylight(
                &view,
                sky.exposure_compensation_ev,
                if self.nightglow { -12.0 } else { 0.0 },
            )
            .and_then(|view| {
                if self.overcast {
                    view.with_overcast_adaptation()
                } else {
                    Ok(view)
                }
            })
            .and_then(|view| {
                self.meter_medium.as_ref().map_or(Ok(view), |medium| {
                    view.with_meter_medium_factor((medium.0)(camera, source, alpha))
                })
            }),
            FrameLighting::Diagnostic(_) | FrameLighting::Photometric(_) => {
                view.with_exposure(FALLBACK_EXPOSURE)
            }
        }?
        .with_display_overlay(if sky.exposure_zones {
            DisplayOverlay::ExposureZones
        } else {
            self.overlay
        });
        let view = self
            .look
            .dress(&view, self.reconstruction, extent)
            .map_err(FrameError::Render)?;
        let view = match (&self.stars, lighting) {
            (Some(stars), FrameLighting::Atmosphere(air)) => {
                let basis = (stars.basis)(source, alpha, air.toward_sun());
                view.with_celestial_basis(basis)?
                    .with_celestial_epoch(sky.camera_epoch)
            }
            _ => view,
        };
        Ok(SceneFrame { view, lighting })
    }
}

impl SkyScene {
    fn air(
        &self,
        lighting: FrameLighting,
        source: SourceTick,
        alpha: f32,
    ) -> Result<FrameLighting, RenderError> {
        let FrameLighting::Atmosphere(frame) = lighting else {
            return Ok(lighting);
        };
        let mut frame = self.look.light(frame)?;
        if let Some(sample) = &self.presentation_aerosol {
            frame = frame.with_aerosol((sample.0)(source, alpha));
        } else if let Some(OverlayAir::Medium(fixed)) = self.sky_overlay {
            frame = frame.with_aerosol(fixed);
        }
        Ok(FrameLighting::Atmosphere(match self.sky_overlay {
            Some(OverlayAir::Spatial) => {
                frame.with_view_volume().with_overlay_exposure_adaptation()
            }
            Some(OverlayAir::Medium(_)) => frame
                .with_logarithmic_view_volume_medium(1)
                .with_overlay_exposure_adaptation(),
            Some(OverlayAir::Average) | None => frame,
        }))
    }
}

/// Changed sky and scene-control values carried to the render owner.
#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
#[derive(Clone, Debug, Default)]
pub struct SkyEdits(
    Option<Sky>,
    Option<f32>,
    Option<SceneControls>,
    Option<CameraEffects>,
);

#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
impl Edits for SkyEdits {
    fn merge(self, newer: Self) -> Self {
        self.merge_edits(newer)
    }
    fn is_empty(&self) -> bool {
        self.no_changes()
    }
}

#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
impl SkyEdits {
    fn merge_edits(self, newer: Self) -> Self {
        let snapshot = match (self.2, newer.2) {
            (Some(previous), Some(next)) if previous.revision() > next.revision() => Some(previous),
            (previous, next) => next.or(previous),
        };
        Self(
            newer.0.or(self.0),
            newer.1.or(self.1),
            snapshot,
            newer.3.or(self.3),
        )
    }
    fn no_changes(&self) -> bool {
        self.0.is_none() && self.1.is_none() && self.2.is_none() && self.3.is_none()
    }
}

#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
type Update = Box<dyn FnMut(&Controls, &mut Sky)>;
#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
type CameraEffectsDriver = Box<dyn FnMut(&Controls) -> CameraEffects>;
type StatusProbe = Box<dyn FnMut() -> ContentStatus>;
#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
type StatusReadouts = Box<dyn FnMut(&mut Controls)>;
type KeptProbe = Box<dyn FnMut() -> Vec<(u64, String)>>;
/// A scene file could not be read or its reload was refused.
#[derive(Debug)]
pub enum ReloadError {
    /// The material hook could not be read.
    Material(MaterialReadError),
    /// The scene kept its previous file because the replacement was refused.
    Refused(String),
}

impl std::fmt::Display for ReloadError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Material(error) => error.fmt(formatter),
            Self::Refused(message) => formatter.write_str(message),
        }
    }
}

impl Error for ReloadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Material(error) => Some(error),
            Self::Refused(_) => None,
        }
    }
}

type Reload = Box<dyn FnMut() -> Result<(), ReloadError>>;
type ReloadReport = Box<dyn FnMut() -> Vec<Result<String, ReloadError>>>;

/// A still scene under the sky, hosted by the app shell. See the [module](self) example.
pub struct SkyGame {
    stars: Option<Stars>,
    tick_duration: Option<Duration>,
    fixed_update: Option<FixedUpdate>,
    presentation_aerosol: Option<PresentationAerosol>,
    presentation_sky: Option<PresentationSky>,
    meter_medium: Option<MeterMedium>,
    look: Look,
    look_observer: LookObserver,
    nightglow: bool,
    overlay: DisplayOverlay,
    sky_overlay: Option<OverlayAir>,
    overcast: bool,
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    name: &'static str,
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    controls: Controls,
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    sky: Sky,
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    sent: Option<Sky>,
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    refused: Option<String>,
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    update: Update,
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    render_control: Option<ControlId>,
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    render_control_update: Option<RenderControlUpdate>,
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    render_control_value: Option<f32>,
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    scene_controls: Option<SceneControlsSource>,
    ground: Option<[f32; 3]>,
    local_lights: Vec<PointLight>,
    sun_optical_depth: Option<thrum_render::atmosphere::SunOpticalDepth>,
    wetness: Option<thrum_render::wetness::WetnessProvider>,
    sun_path: Option<thrum_render::sun_path::SunPathProvider>,
    contribution: Option<Box<dyn SceneContribution>>,
    status: Option<StatusProbe>,
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    readouts: Option<StatusReadouts>,
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    shown_status: Option<ContentStatus>,
    /// New loader failures once content has drawn, each with the generation that stays drawn.
    kept: Option<KeptProbe>,
    reload: Option<(Reload, ReloadReport)>,
    #[cfg(all(feature = "dev-link", target_os = "macos"))]
    outcomes: linked::Outcomes,
    /// The files `reload` reads, watched by the window and a live capture.
    #[cfg(target_os = "macos")]
    reload_files: Vec<PathBuf>,
    #[cfg(all(
        target_arch = "wasm32",
        feature = "browser-capture",
        feature = "scene-page"
    ))]
    cooked_stats: Option<Arc<Mutex<CookedStats>>>,
    ambient_observer: AmbientOcclusionObserver,
    global_illumination_observer: GlobalIlluminationObserver,
    camera_chain_observer: CameraChainObserver,
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    camera_effects_driver: Option<CameraEffectsDriver>,
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    refused_effects: Option<String>,
    reflections_observer: ReflectionsObserver,
}

impl SkyGame {
    /// Render the scene with `look`, replacing every rendering choice made so far. A new scene
    /// has [`Look::standard`]; [`Look::reference`] is the bare picture an exact comparison or a
    /// cost harness names. The calls below change one field of the look.
    #[must_use]
    pub fn with_look(mut self, look: Look) -> Self {
        self.look = look;
        #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
        {
            self.sky.temporal_inputs = look.builds_up_over_frames();
        }
        self
    }

    /// The scene's look, as requested.
    #[must_use]
    pub fn look(&self) -> Look {
        self.look
    }

    /// A handle reporting what the prepared scene's look resolved to on its device: the method
    /// behind each feature and the reason for each fallback, printable as one line. The window
    /// and a capture print that line too.
    #[must_use]
    pub fn observe_look(&self) -> LookObserver {
        self.look_observer.clone()
    }

    /// Set the haze in the air, such as [`Aerosol::CLEAR`] or [`Aerosol::HAZY`]. A new scene has
    /// [`Aerosol::ORDINARY`], about 60 km of visual range.
    #[must_use]
    pub fn with_air(mut self, air: Aerosol) -> Self {
        self.look.air = Some(air);
        self
    }

    /// Name the linear colour of the land the sky sees below the horizon, for a scene that draws
    /// its own land in place of the kit's ground. It lights shade from below and colours the
    /// distance. A scene with [`Self::with_ground`]'s ground uses that ground's colour.
    #[must_use]
    pub fn with_land_colour(mut self, colour: [f32; 3]) -> Self {
        self.look.ground = Some(colour);
        self
    }

    /// Ask for camera chain stages, such as bloom, when this scene is prepared. A stage left out
    /// is off, whatever strength it had.
    #[must_use]
    pub fn with_camera_chain(mut self, request: CameraChainRequest) -> Self {
        self.look.camera_chain = request;
        if !request.bloom {
            self.look.camera_effects.bloom_intensity = 0.0;
        }
        self
    }

    /// The requested camera chain stages.
    #[must_use]
    pub fn camera_chain(&self) -> CameraChainRequest {
        self.look.camera_chain
    }

    /// A handle reporting what the prepared scene's camera chain resolved to.
    #[must_use]
    pub fn observe_camera_chain(&self) -> CameraChainObserver {
        self.camera_chain_observer.clone()
    }

    /// Set initial camera effects values for this view.
    ///
    /// # Errors
    /// [`GameError::InvalidScene`] if any value is out of range or names an unprepared stage.
    pub fn with_camera_effects(mut self, effects: CameraEffects) -> Result<Self, GameError> {
        camera_chain::check_effects(self.look.camera_chain, effects)?;
        self.look.camera_effects = effects;
        Ok(self)
    }

    /// Drive per-picture camera effects from controls on each update. A refused value is
    /// reported once with its reason, and the previous effects stay.
    #[must_use]
    pub fn with_camera_effects_driver<F>(mut self, driver: F) -> Self
    where
        F: FnMut(&Controls) -> CameraEffects + 'static,
    {
        #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
        {
            self.camera_effects_driver = Some(Box::new(driver));
        }
        #[cfg(not(any(test, target_os = "macos", target_arch = "wasm32")))]
        {
            let _ = &mut self;
            drop(driver);
        }
        self
    }
    /// Ask for ambient occlusion within `request`'s radius, by its preferred method. A
    /// [`AmbientOcclusionMethod::Traced`] preference asks Metal for optional ray queries and
    /// the Apple tile recipe; where either is missing (Chrome, for one) it resolves to
    /// screen-space occlusion and the [`AmbientOcclusionSelection`] names the reason. The
    /// standard look asks for screen-space occlusion within two metres.
    /// # Errors
    /// [`GameError::InvalidScene`] when an enabled radius is not a positive finite distance.
    pub fn with_ambient_occlusion(
        mut self,
        request: AmbientOcclusionRequest,
    ) -> Result<Self, GameError> {
        ambient::check(request)?;
        self.look.ambient_occlusion = request;
        Ok(self)
    }

    /// The requested ambient occlusion.
    #[must_use]
    pub fn ambient_occlusion(&self) -> AmbientOcclusionRequest {
        self.look.ambient_occlusion
    }

    /// Ask for bounced light. [`GlobalIlluminationRequest::Screen`] tints shade with the
    /// colour of what the Sun strikes beside it on screen, on every recipe, Chrome included;
    /// its reach is the ambient occlusion radius where screen-space occlusion is on.
    /// [`GlobalIlluminationRequest::Probes`], which the standard look asks for, adds a probe
    /// volume lit by hardware rays. Without them it resolves to `Screen`, and the
    /// [`GlobalIlluminationSelection`] names the reason.
    /// # Errors
    /// [`GameError::InvalidScene`] when the reach is not a positive finite distance.
    pub fn with_global_illumination(
        mut self,
        request: GlobalIlluminationRequest,
    ) -> Result<Self, GameError> {
        global_illumination::check(request)?;
        self.look.global_illumination = request;
        Ok(self)
    }

    /// The requested global illumination.
    #[must_use]
    pub fn global_illumination(&self) -> GlobalIlluminationRequest {
        self.look.global_illumination
    }

    /// A handle reporting what the prepared scene's global illumination resolved to.
    #[must_use]
    pub fn observe_global_illumination(&self) -> GlobalIlluminationObserver {
        self.global_illumination_observer.clone()
    }

    /// Ask for glossy screen-space reflections. [`ReflectionsRequest::Screen`] marches
    /// the reflected ray through the last submitted frame's depth and colour on every
    /// recipe and device, Chrome included. The standard look asks for them.
    #[must_use]
    pub fn with_reflections(mut self, request: ReflectionsRequest) -> Self {
        self.look.reflections = request;
        self
    }

    /// The requested reflections.
    #[must_use]
    pub fn reflections(&self) -> ReflectionsRequest {
        self.look.reflections
    }

    /// A handle reporting what the prepared scene's reflections resolved to.
    #[must_use]
    pub fn observe_reflections(&self) -> ReflectionsObserver {
        self.reflections_observer.clone()
    }

    /// A handle reporting the prepared and newest completed frame's ambient occlusion
    /// selection and AO GPU duration. GPU durations appear only on timed frames, such as
    /// while the profiler is on; observing never turns timing on.
    #[must_use]
    pub fn observe_ambient_occlusion(&self) -> AmbientOcclusionObserver {
        self.ambient_observer.clone()
    }

    /// Open the headless Metal device this game's window would: see [`headless_device_for`].
    /// # Errors
    /// Returns the adapter or device initialization error.
    #[cfg(target_os = "macos")]
    pub async fn headless_device(
        &self,
    ) -> Result<(wgpu::Device, wgpu::Queue, DeviceCapabilities), HeadlessDeviceError> {
        headless_device_for(self).await
    }

    /// Whether this scene's picture builds up over submitted frames, so that one frame alone
    /// would not show it: its look does, or the view volume's air.
    #[cfg(target_os = "macos")]
    fn builds_up_over_frames(&self) -> bool {
        self.look.builds_up_over_frames()
            || matches!(
                self.sky_overlay,
                Some(OverlayAir::Spatial | OverlayAir::Medium(_))
            )
    }

    /// Drain the host's completed frames into the observation, for a capture that draws
    /// without a shell.
    /// # Errors
    /// Returns a device polling fault.
    #[cfg(any(test, target_os = "macos"))]
    fn drain_completed(
        &self,
        host: &mut FrameHost<StillWorld, SkyScene>,
    ) -> Result<(), FrameError> {
        while let Some(sample) = host.poll_completed()? {
            self.ambient_observer.completed(&sample);
        }
        Ok(())
    }

    /// Use the physical atmosphere's nightglow below twilight.
    #[must_use]
    pub fn with_nightglow(mut self) -> Self {
        self.nightglow = true;
        self
    }

    /// Set immutable equatorial star directions with perpendicular incident
    /// illuminance in lux in the fourth lane. At each atmospheric view
    /// `basis` gets the same endpoint, interpolation fraction and direction
    /// to the Sun as the lighting. Return a proper equatorial-to-world
    /// rotation in columns. Invalid rotations fail the view.
    #[must_use]
    pub fn with_stars(
        mut self,
        catalogue: &'static [[f32; 4]],
        basis: impl Fn(SourceTick, f32, [f32; 3]) -> [[f32; 3]; 3] + Send + 'static,
    ) -> Self {
        self.stars = Some(Stars {
            catalogue,
            basis: Box::new(basis),
        });
        self
    }

    /// Set the scene's authored Sun-path optical depth independently of the visible sky.
    #[must_use]
    pub fn with_sun_optical_depth(
        mut self,
        field: thrum_render::atmosphere::SunOpticalDepth,
    ) -> Self {
        self.sun_optical_depth = Some(field);
        self
    }

    /// Let the incident camera adapt to broad cloud cover in the sky overlay.
    /// This affects display gain only.
    #[must_use]
    pub fn with_overcast_adaptation(mut self) -> Self {
        self.overcast = true;
        self
    }

    /// Allocate the directional sky overlay written by a scene contribution.
    /// A supplied aerosol also declares the view volume and its near medium provider.
    #[must_use]
    pub fn with_sky_overlay(mut self, medium: Option<Aerosol>) -> Self {
        self.sky_overlay = Some(medium.map_or(OverlayAir::Average, OverlayAir::Medium));
        self
    }

    /// Allocate the sky overlay and sample sunlight through the view volume.
    /// Uses the atmosphere's aerosol without a local medium contribution.
    /// The overlay still supplies the camera's adaptation to cloud cover.
    #[must_use]
    pub fn with_shadowed_sky_overlay(mut self) -> Self {
        self.sky_overlay = Some(OverlayAir::Spatial);
        self
    }

    /// Register a contribution's field for the scene's direct Sun.
    #[must_use]
    pub fn with_sun_path(
        mut self,
        provider: Option<thrum_render::sun_path::SunPathProvider>,
    ) -> Self {
        self.sun_path = provider;
        self
    }

    /// Register the field used by the scene's forward materials and water film.
    #[must_use]
    pub fn with_wetness(mut self, field: thrum_render::wetness::WetnessProvider) -> Self {
        self.wetness = Some(field);
        self
    }

    /// A scene with `controls` in the panel, `camera`, the Sun 30° high in the south-east and
    /// the default ground, rendered with [`Look::standard`]. `update` runs before every frame
    /// (and after every control edit) to map the controls onto the [`Sky`]; a value the renderer
    /// cannot draw is reported and the previous sky kept.
    /// # Panics
    /// Panics if the supplied controls already use the kit's reserved `profiler` keys.
    pub fn new(
        mut controls: Controls,
        camera: Camera,
        update: impl FnMut(&Controls, &mut Sky) + 'static,
    ) -> Self {
        crate::profile::declare(&mut controls).expect("kit reserves the profiler group");
        #[cfg(not(any(test, target_os = "macos", target_arch = "wasm32")))]
        drop((controls, camera, update));
        Self {
            stars: None,
            tick_duration: None,
            fixed_update: None,
            presentation_aerosol: None,
            presentation_sky: None,
            meter_medium: None,
            look: Look::standard(),
            look_observer: LookObserver::default(),
            nightglow: false,
            overlay: DisplayOverlay::Off,
            sky_overlay: None,
            overcast: false,
            #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
            name: "thrum",
            #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
            controls,
            #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
            sky: Sky {
                exposure_compensation_ev: 0.0,
                temporal_inputs: Look::standard().builds_up_over_frames(),
                sun_elevation_degrees: 30.0,
                sun_azimuth_degrees: 135.0,
                camera,
                camera_epoch: 0,
                exposure_zones: false,
            },
            #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
            sent: None,
            #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
            refused: None,
            #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
            update: Box::new(update),
            #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
            render_control: None,
            #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
            render_control_update: None,
            #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
            render_control_value: None,
            #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
            scene_controls: None,
            ground: Some(DEFAULT_GROUND),
            local_lights: Vec::new(),
            sun_optical_depth: None,
            wetness: None,
            sun_path: None,
            contribution: None,
            status: None,
            #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
            readouts: None,
            #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
            shown_status: None,
            kept: None,
            reload: None,
            #[cfg(all(feature = "dev-link", target_os = "macos"))]
            outcomes: linked::Outcomes::default(),
            #[cfg(target_os = "macos")]
            reload_files: Vec::new(),
            #[cfg(all(
                target_arch = "wasm32",
                feature = "browser-capture",
                feature = "scene-page"
            ))]
            cooked_stats: None,
            ambient_observer: AmbientOcclusionObserver::default(),
            global_illumination_observer: GlobalIlluminationObserver::default(),
            camera_chain_observer: CameraChainObserver::default(),
            #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
            camera_effects_driver: None,
            #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
            refused_effects: None,
            reflections_observer: ReflectionsObserver::default(),
        }
    }

    /// The ground: a flat, rough surface at Y = 0, about 8 km across, lit by the Sun and sky
    /// and receiving the Sun's shadows. `colour` is its linear base colour (each channel 0–1;
    /// [`DEFAULT_GROUND`] unless set), and `None` removes it, leaving the sky's distant planet
    /// surface below the horizon.
    #[must_use]
    pub fn with_ground(mut self, colour: Option<[f32; 3]>) -> Self {
        self.ground = colour;
        self
    }

    /// Place world-space point lights, in metres and RGB candela, in the sky scene.
    #[must_use]
    pub fn with_local_lights(mut self, lights: Vec<PointLight>) -> Self {
        self.local_lights = lights;
        self
    }

    /// Select the registry's temporal reconstructor and jittered sampling when
    /// this scene is prepared, or one plain sample a pixel.
    #[must_use]
    pub fn with_temporal_sampling(mut self, enabled: bool) -> Self {
        self.look.sampling = if enabled {
            Sampling::Taau
        } else {
            Sampling::Spatial
        };
        self
    }
    /// Prepare jittered temporal reconstruction using MetalFX on the Apple tile
    /// recipe and TAAU on the portable recipe. Unsupported native providers
    /// resolve through the renderer's prepared TAAU twin. The standard look does this.
    #[must_use]
    pub fn with_recipe_temporal_sampling(mut self) -> Self {
        self.look.sampling = Sampling::Recipe;
        self
    }

    /// Use recipe-selected reconstruction, with the governor started on every recipe that can
    /// rebuild a picture over frames, the portable one included.
    #[must_use]
    pub fn with_apple_quality_governor(mut self) -> Self {
        self.look.sampling = Sampling::Governed;
        self
    }

    /// Choose the display response independently of the physical meter and
    /// of the history stored for reconstruction. The standard look has [`SdrToneMap::Standard`].
    #[must_use]
    pub fn with_sdr_tone_map(mut self, tone_map: SdrToneMap) -> Self {
        self.look.tone_map = tone_map;
        self
    }

    /// Prepare a renderer diagnostic overlay, including the read-only temporal
    /// input witness. Exposure zones selected by the controls take precedence.
    #[must_use]
    pub fn with_display_overlay(mut self, overlay: DisplayOverlay) -> Self {
        self.overlay = overlay;
        self
    }

    /// Apply a numeric scene control with the accepted sky on the render owner.
    /// The value travels on the frame request and is applied before fixed ticks and rendering.
    /// # Errors
    /// Refuses an undeclared or non-numeric control on the supported shells.
    #[cfg_attr(
        not(any(test, target_os = "macos", target_arch = "wasm32")),
        expect(
            clippy::unnecessary_wraps,
            reason = "the shells that host the sky refuse a bad key; the signature is shared"
        )
    )]
    pub fn with_render_control(
        mut self,
        key: &str,
        update: impl FnMut(f32, &Sky) + Send + 'static,
    ) -> Result<Self, GameError> {
        #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
        {
            let id = self
                .controls
                .lookup(key)
                .map_err(|error| GameError::InvalidScene(error.to_string()))?;
            if !matches!(self.controls.value(id), Value::Number(_)) {
                return Err(GameError::InvalidScene(format!(
                    "numeric render control required: {key}"
                )));
            }
            self.render_control = Some(id);
            self.render_control_update = Some(RenderControlUpdate(Box::new(update)));
        }
        #[cfg(not(any(test, target_os = "macos", target_arch = "wasm32")))]
        {
            let _ = (&mut self, key);
            drop(update);
        }
        Ok(self)
    }

    /// Deliver a revisioned snapshot of selected editable controls with the accepted sky.
    /// The initial snapshot is delivered before tick zero, and edits before the next fixed update.
    ///
    /// # Errors
    /// Rejects undeclared or read-only keys and selections outside the 1–32 control limit.
    #[cfg_attr(
        not(any(test, target_os = "macos", target_arch = "wasm32")),
        expect(
            clippy::unnecessary_wraps,
            reason = "the shells that host the sky refuse a bad key; the signature is shared"
        )
    )]
    pub fn with_scene_controls(
        mut self,
        keys: &[&str],
        update: impl FnMut(&SceneControls, &Sky) + Send + 'static,
    ) -> Result<Self, GameError> {
        #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
        {
            use thrum_controls::Kind;

            if !(1..=32).contains(&keys.len()) {
                return Err(GameError::InvalidScene(
                    "select 1 to 32 editable scene controls".into(),
                ));
            }
            let mut ids = Vec::with_capacity(keys.len());
            for &key in keys {
                let id = self
                    .controls
                    .lookup(key)
                    .map_err(|error| GameError::InvalidScene(error.to_string()))?;
                if !matches!(
                    self.controls.specs()[id.index()].kind(),
                    Kind::Slider { .. } | Kind::Toggle | Kind::Text
                ) {
                    return Err(GameError::InvalidScene(format!(
                        "editable scene control required: {key}"
                    )));
                }
                ids.push(id);
            }
            ids.sort_unstable();
            ids.dedup();
            self.scene_controls = Some(SceneControlsSource {
                ids,
                accepted: None,
                sink: Some(SceneControlsSink {
                    applied: None,
                    update: Box::new(update),
                }),
            });
        }
        #[cfg(not(any(test, target_os = "macos", target_arch = "wasm32")))]
        {
            let _ = (&mut self, keys);
            drop(update);
        }
        Ok(self)
    }

    /// Advance this game's world at a fixed step. The default kit world stays still.
    /// # Errors
    /// Rejects zero or sub-microsecond steps.
    pub fn with_tick_duration(mut self, step: Duration) -> Result<Self, WorldClockError> {
        if step < Duration::from_micros(1) {
            return Err(WorldClockError::StepTooShort);
        }
        self.tick_duration = Some(step);
        Ok(self)
    }

    /// Run game-owned updates for each committed tick of the configured fixed clock.
    /// The callback is also called at tick zero to publish the initial game state.
    #[must_use]
    pub fn with_fixed_update(self, mut update: impl FnMut(u64, Duration) + Send + 'static) -> Self {
        self.with_fixed_update_endpoint(move |endpoint, step| update(endpoint.tick, step))
    }

    /// Run game-owned updates at tick zero and after each fixed tick commits.
    /// The endpoint carries the world's epoch, timeline and that tick.
    #[must_use]
    pub fn with_fixed_update_endpoint(
        mut self,
        update: impl FnMut(SourceTick, Duration) + Send + 'static,
    ) -> Self {
        self.fixed_update = Some(Box::new(update));
        self
    }

    /// Run a second game-owned update on the same committed tick, after the existing update.
    #[must_use]
    pub fn and_fixed_update(self, mut update: impl FnMut(u64, Duration) + Send + 'static) -> Self {
        self.and_fixed_update_endpoint(move |endpoint, step| update(endpoint.tick, step))
    }

    /// Run a second game-owned update with the full identity of the committed endpoint.
    #[must_use]
    pub fn and_fixed_update_endpoint(
        mut self,
        mut update: impl FnMut(SourceTick, Duration) + Send + 'static,
    ) -> Self {
        let mut previous = self.fixed_update.take();
        self.with_fixed_update_endpoint(move |endpoint, step| {
            if let Some(previous) = &mut previous {
                previous(endpoint, step);
            }
            update(endpoint, step);
        })
    }

    /// Sample a game-owned camera from the same interpolation fraction used to draw the scene.
    #[must_use]
    pub fn with_presentation_camera(self, camera: impl Fn(f32) -> Camera + Send + 'static) -> Self {
        self.with_endpoint_camera(move |_, alpha| camera(alpha))
    }

    /// Sample a game-owned camera using the presented world endpoint and interpolation fraction.
    #[must_use]
    pub fn with_endpoint_camera(
        self,
        camera: impl Fn(SourceTick, f32) -> Camera + Send + 'static,
    ) -> Self {
        self.with_endpoint_sky(move |source, alpha, sky| sky.camera = camera(source, alpha))
    }

    /// Sample the camera and local sky together at the presented endpoint.
    /// The callback edits a fresh copy of the controls for this view. A lighting
    /// publication from the world still takes precedence over local sunlight.
    /// Replaces any earlier presentation camera or sky sampler.
    #[must_use]
    pub fn with_endpoint_sky(
        mut self,
        sample: impl Fn(SourceTick, f32, &mut Sky) + Send + 'static,
    ) -> Self {
        self.presentation_sky = Some(PresentationSky(Box::new(sample)));
        self
    }

    /// Sample clear air at the same endpoint as the camera. This replaces
    /// the fixed aerosol, leaving the published Sun and any local medium
    /// provider intact. The sampler must be ready at scene preparation.
    #[must_use]
    pub fn with_endpoint_aerosol(
        mut self,
        sample: impl Fn(SourceTick, f32) -> Aerosol + Send + 'static,
    ) -> Self {
        self.presentation_aerosol = Some(PresentationAerosol(Box::new(sample)));
        self
    }

    /// Sample the incident meter's RGB medium factor at the presentation camera
    /// and world endpoint, using the frame's interpolation fraction.
    #[must_use]
    pub fn with_meter_medium(
        mut self,
        sample: impl Fn(Camera, SourceTick, f32) -> [f32; 3] + Send + 'static,
    ) -> Self {
        self.meter_medium = Some(MeterMedium(Box::new(sample)));
        self
    }

    /// Publish game-owned readouts into the panel when the scene status is polled.
    #[must_use]
    pub fn with_status_readouts(self, readouts: impl FnMut(&mut Controls) + 'static) -> Self {
        #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
        {
            let mut game = self;
            game.readouts = Some(Box::new(readouts));
            game
        }
        #[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
        {
            drop(readouts);
            self
        }
    }

    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    fn take_world(&mut self) -> StillWorld {
        let mut world = StillWorld {
            tick_duration: self.tick_duration,
            fixed_update: self.fixed_update.take(),
            ..StillWorld::default()
        };
        let endpoint = world.source();
        if let (Some(step), Some(update)) = (world.tick_duration, &mut world.fixed_update) {
            update(endpoint, step);
        }
        world
    }

    /// Draw cooked meshes from the store named by `THRUM_ASSET_STORE` ([`STORE_VARIABLE`]),
    /// which `./dev scene <folder>` cooks from the folder's `assets/` and keeps cooking as
    /// they change. The window logs each newly drawn generation; a capture waits for the first.
    /// When `THRUM_MATERIAL` ([`MATERIAL_VARIABLE`]) names a WGSL material hook, it is loaded
    /// with the window and reloaded on `L`; a hook that fails to compile is explained by file and
    /// line while the previous material keeps drawing.
    ///
    /// # Errors
    /// The variable is unset or names a store nothing was cooked into, or a placement's
    /// transform is not rigid with one uniform scale; each message says what to do.
    pub fn with_meshes(self, meshes: Vec<MeshPlacement>) -> Result<Self, CookedSetupError> {
        self.with_meshes_and_material(meshes, None)
    }

    /// Draw cooked meshes with an optional initial WGSL material hook on both platforms.
    /// The native file watcher can replace this initial hook when a material file is configured.
    ///
    /// # Errors
    /// Returns the same asset and placement errors as [Self::with_meshes].
    pub fn with_meshes_and_material(
        self,
        meshes: Vec<MeshPlacement>,
        initial: Option<(&str, &str)>,
    ) -> Result<Self, CookedSetupError> {
        self.with_meshes_and_texture_lease(meshes, initial, &[])
            .map(|(game, _)| game)
    }

    /// Draw cooked meshes and lend named 2D textures from the same publication.
    /// # Errors
    /// Returns the same asset and placement errors as [Self::with_meshes].
    pub fn with_meshes_and_texture_lease(
        self,
        meshes: Vec<MeshPlacement>,
        initial: Option<(&str, &str)>,
        textures: &[&str],
    ) -> Result<(Self, thrum_asset_gpu::ProductLease), CookedSetupError> {
        let (game, lease, _) = self.with_cooked_draws(meshes, initial, |config| {
            config.leased = textures
                .iter()
                .map(|name| thrum_asset_gpu::LeaseRequest {
                    name: (*name).into(),
                    dimension: wgpu::TextureDimension::D2,
                })
                .collect();
        })?;
        Ok((game, lease))
    }

    /// Draw cooked meshes with an optional initial WGSL material hook, after `configure`
    /// adjusts the cooked settings, for example to add selectable surfaces
    /// ([`CookedConfig::mesh_lods`]) or request a draw path. Returns the shared observations.
    ///
    /// # Errors
    /// Returns the same asset and placement errors as [Self::with_meshes].
    pub fn with_cooked_scene(
        self,
        meshes: Vec<MeshPlacement>,
        initial: Option<(&str, &str)>,
        configure: impl FnOnce(&mut CookedConfig),
    ) -> Result<(Self, Arc<Mutex<CookedStats>>), CookedSetupError> {
        let (game, _, stats) = self.with_cooked_draws(meshes, initial, configure)?;
        Ok((game, stats))
    }

    /// Draw skinned and static meshes from one cooked publication. The animation observations
    /// are available to proof scenes without inspecting the host's internal buffers.
    ///
    /// # Errors
    /// Returns the same asset and placement errors as [Self::with_meshes].
    pub fn with_skinned_meshes(
        self,
        meshes: Vec<MeshPlacement>,
        skins: Vec<SkinnedPlacement>,
        isolate_skin_draw: bool,
    ) -> Result<(Self, Arc<Mutex<CookedStats>>), CookedSetupError> {
        self.with_skinned_meshes_request(
            meshes,
            skins,
            isolate_skin_draw,
            thrum_asset_gpu::SkinningRequest::Auto,
        )
    }

    /// Draw skinned and static meshes with an explicit skinning path request.
    ///
    /// # Errors
    /// Returns the same asset and placement errors as [Self::with_meshes].
    pub fn with_skinned_meshes_request(
        self,
        meshes: Vec<MeshPlacement>,
        skins: Vec<SkinnedPlacement>,
        isolate_skin_draw: bool,
        skinning: thrum_asset_gpu::SkinningRequest,
    ) -> Result<(Self, Arc<Mutex<CookedStats>>), CookedSetupError> {
        let (game, _, stats) = self.with_cooked_draws(meshes, None, |config| {
            config.skinned = skins;
            config.skinning = skinning;
            config.isolate_skin_draw = isolate_skin_draw;
        })?;
        Ok((game, stats))
    }

    fn with_cooked_draws(
        self,
        meshes: Vec<MeshPlacement>,
        initial: Option<(&str, &str)>,
        configure: impl FnOnce(&mut CookedConfig),
    ) -> Result<(Self, thrum_asset_gpu::ProductLease, Arc<Mutex<CookedStats>>), CookedSetupError>
    {
        #[cfg(not(target_arch = "wasm32"))]
        let source: thrum_asset_gpu::CookedSource = cooked_store(std::env::var_os(STORE_VARIABLE))
            .map_err(CookedSetupError::Store)?
            .into();
        #[cfg(target_arch = "wasm32")]
        let source = thrum_asset_gpu::CookedSource::Remote(
            browser::feed().map_err(CookedSetupError::Store)?,
        );
        let names = meshes
            .iter()
            .map(|mesh| {
                if mesh.texture.is_empty() {
                    format!("model {} with its own materials", mesh.mesh)
                } else {
                    format!("mesh {} with texture {}", mesh.mesh, mesh.texture)
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        let status_names = names.clone();
        let mut config = CookedConfig::new(source, meshes);
        configure(&mut config);
        let assets = CookedAssets::new(config).map_err(CookedSetupError::Placement)?;
        let lease = assets.lease();
        let stats = assets.stats();
        let material = assets.material();
        // Every target reports Loading until the initial hook is accepted, so a capture or
        // proof that waits for Drawn sees the scene's material, never the built-in one.
        let mut initial_material = initial.is_some().then_some(material.clone());
        let mut material_error = None;
        if let Some((name, source)) = initial {
            material.request(MaterialHook {
                name: name.into(),
                source: source.into(),
            });
        }
        let kept = Arc::clone(&stats);
        let observation = Arc::clone(&stats);
        #[cfg(all(
            target_arch = "wasm32",
            feature = "browser-capture",
            feature = "scene-page"
        ))]
        let capture_stats = Arc::clone(&stats);
        let mut shown = 0;
        let mut game =
            self.with_contribution(Box::new(assets), move || match cooked_status(&stats) {
                ContentStatus::Failed(error) => ContentStatus::Failed(format!(
                    "{status_names}: {error}; fix the asset and save again"
                )),
                status => {
                    if let Some(error) = &material_error {
                        return ContentStatus::Failed(String::clone(error));
                    }
                    if let Some(material) = &initial_material {
                        for outcome in material.take_outcomes() {
                            if !matches!(outcome, MaterialOutcome::Promoted { .. }) {
                                let error = outcome.to_string();
                                material_error = Some(error.clone());
                                return ContentStatus::Failed(error);
                            }
                        }
                        if material.accepted().is_none() {
                            return ContentStatus::Loading;
                        }
                        initial_material = None;
                    }
                    status
                }
            });
        #[cfg(all(
            target_arch = "wasm32",
            feature = "browser-capture",
            feature = "scene-page"
        ))]
        {
            game.cooked_stats = Some(capture_stats);
        }
        game.kept = Some(Box::new(move || {
            kept.lock()
                .map_or_else(|_| Vec::new(), |stats| {
                    kept_errors(&stats, &mut shown)
                        .into_iter()
                        .map(|(generation, error)| {
                            (generation, format!("{names}: {error}; restore the named asset under assets/ and save again"))
                        })
                        .collect()
                })
        }));
        #[cfg(target_arch = "wasm32")]
        return Ok((game, lease, observation));
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(path) = std::env::var_os(MATERIAL_VARIABLE).map(PathBuf::from) else {
                return Ok((game, lease, observation));
            };
            let reload = material.clone();
            #[cfg(target_os = "macos")]
            let watched = path.clone();
            let report = move || {
                material
                    .take_outcomes()
                    .iter()
                    .map(material_drawn)
                    .collect()
            };
            let game = game.with_reload(
                move || {
                    reload.request(MaterialHook::read(&path).map_err(ReloadError::Material)?);
                    Ok(())
                },
                report,
            );
            #[cfg(target_os = "macos")]
            let game = {
                let mut game = game;
                game.reload_files = vec![watched];
                game
            };
            Ok((game, lease, observation))
        }
    }

    /// Draw an engine contribution lit by the sky. `status` reports its progress: the window
    /// logs each change, and a capture waits until it is drawn. [`Self::with_meshes`] does this
    /// for cooked meshes.
    #[must_use]
    pub fn with_contribution(
        mut self,
        contribution: Box<dyn SceneContribution>,
        mut status: impl FnMut() -> ContentStatus + 'static,
    ) -> Self {
        self.contribution = Some(match self.contribution.take() {
            Some(existing) => Box::new(thrum_render::contribution::SceneContributions::new(vec![
                existing,
                contribution,
            ])),
            None => contribution,
        });
        self.status = Some(match self.status.take() {
            Some(mut existing) => Box::new(move || match (existing(), status()) {
                (ContentStatus::Failed(error), _) | (_, ContentStatus::Failed(error)) => {
                    ContentStatus::Failed(error)
                }
                (ContentStatus::Loading, _) | (_, ContentStatus::Loading) => ContentStatus::Loading,
                (ContentStatus::Drawn(a), ContentStatus::Drawn(b)) => {
                    ContentStatus::Drawn(a.max(b))
                }
            }),
            None => Box::new(status),
        });
        self
    }

    /// Reload a game file when the window opens and on `L`, after the parameter file: `reload`
    /// starts it (an error is shown and nothing changes), and `report`, polled every frame,
    /// returns what became of earlier reloads, problems as errors. A capture reloads once and
    /// waits for the first report, refusing a problem.
    #[must_use]
    pub fn with_reload(
        mut self,
        reload: impl FnMut() -> Result<(), ReloadError> + 'static,
        report: impl FnMut() -> Vec<Result<String, ReloadError>> + 'static,
    ) -> Self {
        self.reload = Some((Box::new(reload), Box::new(report)));
        self
    }

    /// Show what became of earlier reloads.
    #[expect(
        clippy::print_stderr,
        reason = "reload outcomes are reported to the person editing the file"
    )]
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    fn poll_reload(&mut self) {
        if let Some((_, report)) = self.reload.as_mut() {
            for line in report() {
                #[cfg(all(feature = "dev-link", target_os = "macos"))]
                {
                    self.outcomes.reloaded = Some(match &line {
                        Ok(_) => Ok(()),
                        Err(error) => Err(error.to_string()),
                    });
                }
                match line {
                    Ok(line) => eprintln!("{}: {line}", self.name),
                    Err(error) => eprintln!("{}: {error}", self.name),
                }
            }
        }
    }

    /// Run the update and return the sky if it changed since it was last sent.
    #[expect(
        clippy::print_stderr,
        reason = "a refused sky is explained to the person editing the scene"
    )]
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    fn update(&mut self) -> SkyEdits {
        let mut sky = self.sky;
        (self.update)(&self.controls, &mut sky);
        if let Err(error) = sky.check() {
            if self.refused.as_ref() != Some(&error) {
                eprintln!(
                    "{}: sky refused: {error}; keeping the previous sky",
                    self.name
                );
                self.refused = Some(error);
            }
            return SkyEdits::default();
        }
        self.refused = None;
        self.sky = sky;
        let edits = (self.sent != Some(sky)).then_some(sky);
        self.sent = Some(sky);
        let control = self.render_control.map(|id| match self.controls.value(id) {
            Value::Number(value) => *value,
            _ => unreachable!("registered numeric render control"),
        });
        let control_edit = control
            .filter(|value| Some(value.to_bits()) != self.render_control_value.map(f32::to_bits));
        self.render_control_value = control;
        let snapshot = self
            .scene_controls
            .as_mut()
            .and_then(|source| source.accept(&self.controls));
        let effects_edit = self.drive_effects();
        SkyEdits(edits, control_edit, snapshot, effects_edit)
    }

    /// Run the camera effects driver and return its value if it is accepted and new.
    #[expect(
        clippy::print_stderr,
        reason = "refused camera effects are explained to the person editing the scene"
    )]
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    fn drive_effects(&mut self) -> Option<CameraEffects> {
        let candidate = self.camera_effects_driver.as_mut()?(&self.controls);
        if let Err(error) = camera_chain::check_effects(self.look.camera_chain, candidate) {
            let error = error.to_string();
            if self.refused_effects.as_ref() != Some(&error) {
                eprintln!(
                    "{}: camera effects refused: {error}; keeping the previous effects",
                    self.name
                );
                self.refused_effects = Some(error);
            }
            return None;
        }
        self.refused_effects = None;
        (candidate != self.look.camera_effects).then(|| {
            self.look.camera_effects = candidate;
            candidate
        })
    }

    /// Latest content status polled by the native or browser shell.
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    pub fn content_status(&self) -> Option<&ContentStatus> {
        self.shown_status.as_ref()
    }

    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    fn publish_readouts(&mut self) {
        if let Some(publish) = self.readouts.as_mut() {
            publish(&mut self.controls);
        }
    }

    /// Poll the content probe and log a change. Offscreen callers can wait
    /// for the first cooked generation before recording a capture or timing.
    #[expect(
        clippy::print_stderr,
        reason = "content progress and hot reloads are reported to the person editing assets"
    )]
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    pub fn poll_status(&mut self) -> Option<ContentStatus> {
        #[cfg(target_os = "macos")]
        self.publish_readouts();
        let status = (self.status.as_mut()?)();
        if self.shown_status.as_ref() != Some(&status) {
            match &status {
                ContentStatus::Loading => {}
                ContentStatus::Drawn(generation) => {
                    #[cfg(all(feature = "dev-link", target_os = "macos"))]
                    self.outcomes.content_drawn();
                    eprintln!("{}: content generation {generation} drawn", self.name);
                }
                ContentStatus::Failed(error) => {
                    eprintln!("{}: content failed: {error}", self.name);
                }
            }
            self.shown_status = Some(status.clone());
        }
        Some(status)
    }

    /// Poll for content failures after the first draw and log each once: the loader refused a
    /// newer generation and the returned one keeps drawing.
    #[expect(
        clippy::print_stderr,
        reason = "a refused asset edit is explained to the person editing assets"
    )]
    #[cfg(any(
        target_os = "macos",
        all(target_arch = "wasm32", feature = "scene-page")
    ))]
    fn poll_kept(&mut self) -> Vec<(u64, String)> {
        let Some(kept) = self.kept.as_mut() else {
            return Vec::new();
        };
        let kept = kept();
        for (generation, error) in &kept {
            #[cfg(all(feature = "dev-link", target_os = "macos"))]
            self.outcomes.refuse_content(error);
            eprintln!(
                "{}: content generation {generation} kept: {error}",
                self.name
            );
        }
        kept
    }

    /// Prepare the still scene on `capabilities`' device, with the contribution attached.
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    async fn build_host(
        &mut self,
        capabilities: &DeviceCapabilities,
        queue: &wgpu::Queue,
        config: FrameConfig,
    ) -> Result<FrameHost<StillWorld, SkyScene>, GameError> {
        drop(self.update());
        self.sky.check().map_err(GameError::InvalidScene)?;
        let render_control = self.render_control_update.take().and_then(|mut update| {
            let value = self.render_control_value?;
            (update.0)(value, &self.sky);
            Some((value, update))
        });
        let scene_controls = self.scene_controls.as_mut().and_then(|source| {
            let mut sink = source.sink.take()?;
            if let Some(snapshot) = &source.accepted {
                sink.apply(snapshot, &self.sky);
            }
            Some(sink)
        });
        let world = self.take_world();
        let mut look = self.look;
        // The slab is the land. A look without a ground keeps the planet's own grey under it.
        look.ground = look.ground.map(|land| self.ground.unwrap_or(land));
        ambient::check(look.ambient_occlusion)?;
        global_illumination::check(look.global_illumination)?;
        let mut scene = ground_scene(self.ground, &self.local_lights)?;
        look.request(&mut scene)
            .map_err(|error| GameError::InvalidScene(error.to_string()))?;
        scene.star_catalogue = self.stars.as_ref().map(|stars| stars.catalogue);
        scene.sky_overlay = self.sky_overlay.is_some();
        scene.sun_optical_depth.clone_from(&self.sun_optical_depth);
        scene.wetness.clone_from(&self.wetness);
        scene.sun_path = self.sun_path;
        let reconstruction = look.sampling.reconstruction(capabilities);
        let mut host = FrameHost::new(
            capabilities,
            queue,
            config,
            world,
            SkyScene {
                sky: self.sky,
                stars: self.stars.take(),
                presentation_aerosol: self.presentation_aerosol.take(),
                presentation_sky: self.presentation_sky.take(),
                render_control,
                scene_controls,
                meter_medium: self.meter_medium.take(),
                ground: self.ground.is_some(),
                nightglow: self.nightglow,
                sky_overlay: self.sky_overlay,
                overcast: self.overcast,
                look,
                reconstruction,
                overlay: self.overlay,
            },
            scene,
            FALLBACK_EXPOSURE,
        )
        .await?;
        if let Some(contribution) = self.contribution.take() {
            host.set_scene_contribution(contribution)?;
        }
        self.look_observer.prepared(host.resolved_look());
        self.ambient_observer
            .prepared(host.ambient_occlusion_selection());
        self.global_illumination_observer
            .prepared(host.global_illumination_selection());
        self.camera_chain_observer
            .prepared(host.camera_chain_selection());
        self.reflections_observer
            .prepared(host.reflections_selection());
        device_picture::govern(&look, reconstruction, &mut host)?;
        Ok(host)
    }
}

#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
impl Game for SkyGame {
    type World = StillWorld;
    type Scene = SkyScene;
    type Edits = SkyEdits;
    type Readback = ();

    fn hardware_requests(&self) -> &[thrum_render::capabilities::HardwareRequest] {
        self.look.hardware_requests()
    }

    fn prefer_apple_tile_with(&self) -> &[thrum_render::capabilities::HardwareFeature] {
        self.look.prefer_apple_tile_with()
    }

    fn observe_frame(&mut self, sample: &thrum_render::runtime::FrameSample) {
        self.ambient_observer.completed(sample);
    }

    #[expect(
        clippy::print_stderr,
        reason = "what the look resolved to is reported to the person or agent running the scene"
    )]
    async fn prepare<'a>(
        &'a mut self,
        gpu: Gpu<'a>,
        _world_advanced: Box<dyn Fn() + Send>,
    ) -> Result<Prepared<StillWorld, SkyScene>, GameError> {
        let host = self
            .build_host(
                gpu.capabilities,
                gpu.queue,
                FrameConfig {
                    render_extent: gpu.surface.extent,
                    surface: Some(gpu.surface),
                },
            )
            .await?;
        eprintln!("{}: {}", self.name, host.resolved_look());
        if let Some(why) = host.device_capabilities().take_ray_failure() {
            eprintln!("{}: no rays: {why}", self.name);
        }
        let prepared = Prepared::inline(host);
        #[cfg(target_os = "macos")]
        let prepared = Prepared {
            origin: Some(Instant::now()),
            ..prepared
        };
        Ok(prepared)
    }

    #[cfg(target_arch = "wasm32")]
    fn content_drawn(&mut self) -> Result<bool, GameError> {
        match self.poll_status() {
            None | Some(ContentStatus::Drawn(_)) => Ok(true),
            Some(ContentStatus::Loading) => Ok(false),
            Some(ContentStatus::Failed(error)) => Err(GameError::Rejected(error)),
        }
    }

    fn controls(&self) -> &Controls {
        &self.controls
    }

    fn controls_mut(&mut self) -> &mut Controls {
        &mut self.controls
    }

    fn take_edits(&mut self) -> (SkyEdits, Option<bool>) {
        (self.update(), None)
    }

    fn frame_edits(&mut self) -> SkyEdits {
        #[cfg(target_os = "macos")]
        {
            drop(self.poll_status());
            drop(self.poll_kept());
        }
        // The browser report consumes the same content outcomes for the live page. A release
        // page asks for no report, so the readouts are published here for both.
        #[cfg(target_arch = "wasm32")]
        self.publish_readouts();
        self.poll_reload();
        self.update()
    }

    #[expect(
        clippy::print_stderr,
        reason = "a file that cannot be reloaded is explained to the person editing it"
    )]
    fn reload(&mut self) {
        #[cfg(all(feature = "dev-link", target_os = "macos"))]
        {
            self.outcomes.reloaded = None;
        }
        if let Some((reload, _)) = self.reload.as_mut()
            && let Err(error) = reload()
        {
            #[cfg(all(feature = "dev-link", target_os = "macos"))]
            {
                self.outcomes.reloaded = Some(Err(error.to_string()));
            }
            eprintln!(
                "{}: {error}; nothing changed (fix it and save, or press L)",
                self.name
            );
        }
    }

    #[cfg(target_os = "macos")]
    fn reload_files(&self) -> Vec<PathBuf> {
        self.reload_files.clone()
    }

    fn replay(&self) -> SkyEdits {
        let snapshot = self
            .scene_controls
            .as_ref()
            .and_then(|source| source.accepted.clone());
        SkyEdits(
            Some(self.sky),
            self.render_control_value,
            snapshot,
            Some(self.look.camera_effects),
        )
    }

    fn apply(host: &mut FrameHost<StillWorld, SkyScene>, edits: SkyEdits) -> Result<(), GameError> {
        if let Some(sky) = edits.0
            && host.source().sky != sky
        {
            if sky.temporal_inputs && !host.source().sky.camera.cuts_to(&sky.camera) {
                host.continuous_source_mut().sky = sky;
            } else {
                host.source_mut().sky = sky;
            }
        }
        if let Some(effects) = edits.3
            && host.source().look.camera_effects != effects
        {
            host.continuous_source_mut().look.camera_effects = effects;
        }
        if !edits.no_changes() {
            let source = host.continuous_source_mut();
            if let (Some(snapshot), Some(sink)) = (&edits.2, &mut source.scene_controls) {
                sink.apply(snapshot, &source.sky);
            }
            if let Some((value, update)) = &mut source.render_control {
                *value = edits.1.unwrap_or(*value);
                (update.0)(*value, &source.sky);
            }
        }
        Ok(())
    }

    fn readback(_host: &FrameHost<StillWorld, SkyScene>) {}

    fn observe(&mut self, (): ()) {}
}

/// The scene's one instance row: the ground slab, or an inactive row (generation zero) that
/// draws nothing, since the renderer needs at least one.
#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
fn ground_scene(
    ground: Option<[f32; 3]>,
    lights: &[PointLight],
) -> Result<SyntheticScene, GameError> {
    let mut scene = SyntheticScene::grid(1).map_err(FrameError::Render)?;
    scene.sun_shadows = true;
    scene.local_lights.extend_from_slice(lights);
    let Some(colour) = ground else {
        scene.instances[0].deactivate();
        return Ok(scene);
    };
    if !colour.iter().all(|channel| (0.0..=1.0).contains(channel)) {
        return Err(GameError::InvalidScene(format!(
            "ground colour {colour:?} must be linear RGB with each channel within 0–1"
        )));
    }
    let [r, g, b] = colour;
    scene.materials = vec![MaterialRecord {
        base_rgba: [r, g, b, 1.0],
        surface: [1.0, GROUND_ROUGHNESS, 0.0, 1.0],
        ..MaterialRecord::default()
    }];
    // The synthetic cube spans -1..1 on each axis: scale it to a wide, thin slab.
    let half = [
        GROUND_HALF_WIDTH_M,
        GROUND_HALF_DEPTH_M,
        GROUND_HALF_WIDTH_M,
    ];
    let mut slab = InstanceRecord::identity(0, 0);
    for (axis, extent) in half.into_iter().enumerate() {
        slab.current[axis][axis] = extent;
        slab.normal[axis][axis] = extent.recip();
    }
    slab.current[3][1] = -GROUND_HALF_DEPTH_M;
    slab.previous = slab.current;
    scene.instances[0] = slab;
    Ok(scene)
}

/// The cooked store `THRUM_ASSET_STORE` names, refused with the next step when it is unset or
/// nothing was cooked there.
#[cfg(not(target_arch = "wasm32"))]
fn cooked_store(variable: Option<std::ffi::OsString>) -> Result<PathBuf, String> {
    let store = variable.map(PathBuf::from).ok_or(
        "THRUM_ASSET_STORE is not set, so there are no cooked meshes to draw; run the scene \
         with ./dev scene <its folder>, which cooks its assets/ and sets it",
    )?;
    if !store.join("HEAD").is_file() {
        return Err(format!(
            "asset store {} has no HEAD: nothing has been cooked there; run ./dev scene <the \
             scene's folder>, or cargo run --release -p thrum-cook -- cook <its assets folder> {}",
            store.display(),
            store.display()
        ));
    }
    Ok(store)
}

/// What cooked assets show: the drawn generation, or why nothing is drawn yet.
/// A drawn material hook, or why the previous material still draws.
#[cfg(not(target_arch = "wasm32"))]
fn material_drawn(outcome: &MaterialOutcome) -> Result<String, ReloadError> {
    match outcome {
        MaterialOutcome::Promoted { .. } => Ok(outcome.to_string()),
        MaterialOutcome::Rejected { .. } => Err(ReloadError::Refused(format!(
            "{outcome}; fix the reported material hook and save it again"
        ))),
        _ => Err(ReloadError::Refused(outcome.to_string())),
    }
}

/// Loader failures recorded after the `shown` count and after the first draw, each with the
/// generation drawn when polled (a failure and a newer swap in one poll pair with the newer one);
/// none before the first draw, when [`cooked_status`] reports the newest as the failure.
fn kept_errors(stats: &CookedStats, shown: &mut u64) -> Vec<(u64, String)> {
    let since = (*shown).max(stats.failures_before_first_draw);
    let fresh = usize::try_from(stats.failures.saturating_sub(since))
        .unwrap_or(usize::MAX)
        .min(stats.errors.len());
    *shown = stats.failures;
    let Some(generation) = stats.drawn else {
        return Vec::new();
    };
    stats.errors[stats.errors.len() - fresh..]
        .iter()
        .map(|error| (generation, error.clone()))
        .collect()
}

fn cooked_status(stats: &Mutex<CookedStats>) -> ContentStatus {
    let Ok(stats) = stats.lock() else {
        return ContentStatus::Failed("cooked asset observations were poisoned".into());
    };
    match (stats.drawn, stats.errors.last()) {
        (Some(generation), _) => ContentStatus::Drawn(generation),
        (None, Some(error)) => ContentStatus::Failed(error.clone()),
        (None, None) => ContentStatus::Loading,
    }
}

/// Read one query parameter from the browser URL (returns `None` off wasm32 or when absent).
#[must_use]
pub fn browser_query_param(name: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let window = web_sys::window()?;
        let location =
            js_sys::Reflect::get(&window, &wasm_bindgen::JsValue::from_str("location")).ok()?;
        let search = js_sys::Reflect::get(&location, &wasm_bindgen::JsValue::from_str("search"))
            .ok()?
            .as_string()?;
        let query = search.strip_prefix('?').unwrap_or(&search);
        for pair in query.split('&') {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            if key == name {
                return Some(value.to_owned());
            }
        }
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = name;
        None
    }
}

/// Open the scene `game` builds in a window until it is closed (`config.frames_variable`
/// bounds a scripted run; `THRUM_REPORT=1` prints the frames report at the end), or, when
/// `THRUM_CAPTURE_PNG` names a file, render one frame there offscreen after applying
/// `THRUM_PARAMS` and waiting for cooked meshes to draw. Failures, including an error `game`
/// returns, are explained on standard error with a nonzero exit.
#[cfg(target_os = "macos")]
pub fn run(config: Config, game: impl FnOnce() -> Result<SkyGame, SkyBuildError>) {
    crate::arguments::admit(&config, &[DRAWN]);
    let named = move || {
        game().map(|mut game| {
            game.name = config.name;
            game
        })
    };
    let launch = Launch::from_vars(std::env::vars_os());
    #[cfg(feature = "dev-link")]
    if let Some(address) = &launch.tools {
        linked::run(&config, named, address);
        return;
    }
    match (launch.capture, launch.live) {
        (Some(path), Some(seconds)) => live_capture::run(&config, named, &path, &seconds),
        (Some(path), None) => capture::run(&config, named, &path),
        (None, _) => crate::run_until_closed(config, named),
    }
}

/// What `--help` says of a scene beside its arguments.
#[cfg(target_os = "macos")]
const DRAWN: &str = "THRUM_CAPTURE_PNG=<file> draws one picture there and opens no window. ./dev scene <folder> cooks \
the scene's assets and runs it.";

/// How the environment asks a scene to run in place of its window.
#[cfg(target_os = "macos")]
#[derive(Default)]
struct Launch {
    /// The PNG to write.
    capture: Option<PathBuf>,
    /// Seconds to run for first.
    live: Option<std::ffi::OsString>,
    /// The development tools to answer.
    #[cfg(feature = "dev-link")]
    tools: Option<String>,
}

#[cfg(target_os = "macos")]
impl Launch {
    fn from_vars(vars: impl Iterator<Item = (std::ffi::OsString, std::ffi::OsString)>) -> Self {
        let mut launch = Self::default();
        for (key, value) in vars {
            match key.to_str() {
                Some(CAPTURE_VARIABLE) => launch.capture = Some(value.into()),
                Some(live_capture::LIVE_VARIABLE) => launch.live = Some(value),
                #[cfg(feature = "dev-link")]
                Some(crate::link::ADDRESS_VARIABLE) => launch.tools = value.into_string().ok(),
                _ => {}
            }
        }
        launch
    }
}

#[cfg(test)]
mod tests;

#[cfg(all(
    target_arch = "wasm32",
    feature = "browser-capture",
    feature = "scene-page"
))]
pub use browser::stage_capture_replacement;
#[cfg(all(target_arch = "wasm32", feature = "scene-page"))]
pub use browser::{BrowserScene, create_scene, open_scene, run, use_store};

/// Report the available runners on native platforms without a sky window shell.
#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
#[expect(
    clippy::print_stderr,
    reason = "the scene runner explains its supported platforms"
)]
pub fn run(config: Config, _game: impl FnOnce() -> Result<SkyGame, SkyBuildError>) {
    eprintln!(
        "{}: the native sky window is unavailable on {}; run ./dev scene <folder> --web in Chrome, or run the native scene on macOS",
        config.name,
        std::env::consts::OS
    );
    std::process::exit(1);
}
