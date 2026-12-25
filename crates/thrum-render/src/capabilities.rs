//! Immutable facts captured once by the platform for one adapter generation.
//! Render preparation consumes this record; pass recording never probes a device.

use std::sync::{Arc, Mutex, PoisonError};

use crate::runtime::DeviceSite;
#[cfg(native_pinned_metal)]
pub mod metallib;

mod device;
mod hardware;
mod recipe;
#[cfg(target_os = "macos")]
pub use apple::drawable_extent;
pub use device::{
    DeviceProfile, DeviceRecipe, DeviceRestriction, DeviceWatch, FIRST_DEVICE_GENERATION,
    OpenedDevice, PORTABLE_TEXTURE_COMPRESSION, PREFERRED_SDR_FORMAT, SurfaceConfigError,
    configure_surface, metal_instance, sdr_surface_config, sdr_surface_format,
};
#[cfg(not(target_arch = "wasm32"))]
pub use device::{configure_surface_once, retry_surface_configuration};
pub use hardware::{HardwareFeature, HardwareLaunchError, HardwareRequest, HardwareSelection};
pub use recipe::{Recipe, RecipeError};

/// Generation-selected temporal provider. Portable TAAU is the admitted default.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reconstructor {
    /// Shader-based temporal reconstruction, available on every recipe.
    Taau,
    /// MetalFX temporal scaling on the Apple recipe.
    MetalFx,
}

/// The outcome of resolving a scene's request for a ray structure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RayStructureSelection {
    /// The scene asked for no structure.
    NotRequested,
    /// Ray queries are enabled and the recipe admits the structure.
    Enabled,
    /// The device generation did not enable ray queries.
    MissingRayQuery,
    /// The resolved recipe does not support ray effects.
    UnsupportedRecipe,
    /// A scene contribution refused to be prepared on the traced scene.
    UnsupportedContribution,
    /// The scene could not prepare its resources and fell back.
    PreparationFailed,
}

/// The requested or resolved method of surface Sun visibility.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SunShadowMethod {
    /// Raster cascades and caster heights.
    #[default]
    Maps,
    /// Hard centre ray on the main view.
    Traced,
}

/// The method that finds what stands between a scene's lamps and its surfaces.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LampShadowMethod {
    /// Rays from the lamp through the scene's ray structure.
    Traced,
    /// What stands round the lamp, drawn on the faces of a cube.
    Drawn,
}

/// Preferred or resolved source of a scene's ambient occlusion.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AmbientOcclusionMethod {
    /// Gather visibility from the main view's depth.
    ScreenSpace,
    /// Trace visibility against the scene's ray structure.
    Traced,
}

/// Ambient occlusion requested at scene preparation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AmbientOcclusionRequest {
    /// Prepare no ambient occlusion.
    #[default]
    Off,
    /// Occlude within a positive finite radius.
    Radius {
        /// Maximum distance in metres.
        metres: f32,
        /// The method to use when admitted.
        preferred: AmbientOcclusionMethod,
    },
}

/// The ambient occlusion selection of the prepared scene.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AmbientOcclusionSelection {
    /// The scene's original request.
    pub requested: AmbientOcclusionRequest,
    /// Admitted radius in metres.
    pub radius: Option<f32>,
    /// The method prepared by the renderer.
    pub method: Option<AmbientOcclusionMethod>,
    /// Admission reason when a traced preference resolves to screen-space.
    pub fallback: Option<RayStructureSelection>,
}

impl AmbientOcclusionSelection {
    pub(crate) fn resolve(
        requested: AmbientOcclusionRequest,
        admission: RayStructureSelection,
    ) -> Result<Self, crate::error::RenderError> {
        use AmbientOcclusionMethod::{ScreenSpace, Traced};
        let AmbientOcclusionRequest::Radius { metres, preferred } = requested else {
            return Ok(Self::default());
        };
        if !metres.is_finite() || metres <= 0.0 {
            return Err(crate::error::RenderError::InvalidLighting);
        }
        let fallback = (preferred == Traced && admission != RayStructureSelection::Enabled)
            .then_some(admission);
        Ok(Self {
            requested,
            radius: Some(metres),
            method: Some(if fallback.is_some() {
                ScreenSpace
            } else {
                preferred
            }),
            fallback,
        })
    }

    pub(crate) fn traced_radius(self) -> Option<f32> {
        self.radius
            .filter(|_| self.method == Some(AmbientOcclusionMethod::Traced))
    }

    pub(crate) fn screen_radius(self) -> Option<f32> {
        self.radius
            .filter(|_| self.method == Some(AmbientOcclusionMethod::ScreenSpace))
    }
}

/// Global illumination a scene asks for when it is prepared.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum GlobalIlluminationRequest {
    /// Prepare no bounced light.
    #[default]
    Off,
    /// Bounce light from what the main view sees, within a positive finite reach.
    Screen {
        /// Search distance in metres where the scene has no screen-space occlusion radius.
        reach: f32,
    },
    /// A probe volume lit by rays, with the screen-space bounce, within a positive finite reach.
    Probes {
        /// Search distance in metres of the screen-space bounce.
        reach: f32,
    },
}

/// The global illumination prepared for a scene.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GlobalIlluminationMethod {
    /// The screen-space bounce inside the occlusion gather.
    Screen,
    /// The probe volume with the screen-space bounce.
    Probes,
}

/// Why a request resolved to other than it asked for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GlobalIlluminationFallback {
    /// The scene's ray structure was not admitted, for the reason given, so a shader traces the
    /// probes' rays.
    RayStructure(RayStructureSelection),
    /// The scene has no sky, whose light the probes carry indoors.
    NoSky,
    /// The probe volume could not be made on this device.
    NotMade,
    /// The scene's other light fills every image that one pass of this device may read.
    NoImageLeft,
}

/// What traces the rays that light the scene's probe volume.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RayProvider {
    /// Hardware ray queries through the scene's acceleration structure.
    Hardware,
    /// A compute shader, through trees of boxes that the engine keeps of the scene. Any device can.
    Compute,
}

/// The global illumination selection of the prepared scene.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GlobalIlluminationSelection {
    /// The scene's original request.
    pub requested: GlobalIlluminationRequest,
    /// The admitted reach in metres.
    pub reach: Option<f32>,
    /// The method prepared by the renderer.
    pub method: Option<GlobalIlluminationMethod>,
    /// The ray provider lighting probes when `method == Some(GlobalIlluminationMethod::Probes)`.
    pub ray_provider: Option<RayProvider>,
    /// Whether the bounce of what the camera sees is drawn: all there is of
    /// [`GlobalIlluminationMethod::Screen`], and the tint of contacts beside the probes.
    pub screen_bounce: bool,
    /// Why the method or its rays are not what was asked for.
    pub fallback: Option<GlobalIlluminationFallback>,
}

impl GlobalIlluminationSelection {
    /// Resolve a request against the scene's ray admission. A shader traces the probes' rays where
    /// the hardware does not, unless `without` says why there can be no probes at all. Run once,
    /// before any candidate allocates; a reach that is not a positive finite distance is refused.
    pub(crate) fn resolve(
        requested: GlobalIlluminationRequest,
        admission: RayStructureSelection,
        without: Option<GlobalIlluminationFallback>,
    ) -> Result<Self, crate::error::RenderError> {
        let (reach, preferred) = match requested {
            GlobalIlluminationRequest::Off => return Ok(Self::default()),
            GlobalIlluminationRequest::Screen { reach } => {
                (reach, GlobalIlluminationMethod::Screen)
            }
            GlobalIlluminationRequest::Probes { reach } => {
                (reach, GlobalIlluminationMethod::Probes)
            }
        };
        if !reach.is_finite() || reach <= 0.0 {
            return Err(crate::error::RenderError::InvalidLighting);
        }
        let (method, ray_provider, fallback) = match (preferred, without) {
            (GlobalIlluminationMethod::Screen, _) => (preferred, None, None),
            (GlobalIlluminationMethod::Probes, Some(reason)) => {
                (GlobalIlluminationMethod::Screen, None, Some(reason))
            }
            (GlobalIlluminationMethod::Probes, None) => match admission {
                RayStructureSelection::Enabled => (preferred, Some(RayProvider::Hardware), None),
                reason => (
                    preferred,
                    Some(RayProvider::Compute),
                    Some(GlobalIlluminationFallback::RayStructure(reason)),
                ),
            },
        };
        Ok(Self {
            requested,
            reach: Some(reach),
            method: Some(method),
            ray_provider,
            screen_bounce: true,
            fallback,
        })
    }

    /// Leave out the bounce of what the camera sees, because the light step has no image left for
    /// it. Probes stay without it.
    pub(crate) fn give_way(&mut self) {
        self.screen_bounce = false;
        if self.method == Some(GlobalIlluminationMethod::Screen) {
            self.method = None;
            self.fallback = Some(GlobalIlluminationFallback::NoImageLeft);
        }
    }

    /// Whether the prepared scene runs the probe volume.
    pub(crate) fn probes(self) -> bool {
        self.method == Some(GlobalIlluminationMethod::Probes)
    }
}

/// One stage of the camera chain, named when a scene prepares it or a value is refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum CameraStage {
    /// HDR lens bloom after reconstruction.
    Bloom,
    /// Exposure that follows how bright the picture is.
    Eye,
}

impl CameraStage {
    /// Stable stage name used in refusal errors and diagnostics.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Bloom => "bloom",
            Self::Eye => "eye",
        }
    }
}

impl std::fmt::Display for CameraStage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Camera chain stages a scene asks for when it is prepared.
/// All stages are off by default; a scene with none declares no pass of the chain.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CameraChainRequest {
    /// Prepare HDR lens bloom after reconstruction.
    pub bloom: bool,
    /// Let an incident exposure follow the picture's own light under a roof and near lamps.
    pub eye: bool,
}

impl CameraChainRequest {
    /// Empty request: no camera chain stage is prepared.
    pub const NONE: Self = Self {
        bloom: false,
        eye: false,
    };

    /// Request bloom.
    #[must_use]
    pub const fn with_bloom(mut self) -> Self {
        self.bloom = true;
        self
    }

    /// Request an exposure that follows the picture as an eye does.
    #[must_use]
    pub const fn with_eye(mut self) -> Self {
        self.eye = true;
        self
    }

    /// Whether any stage is requested.
    #[must_use]
    pub const fn any(self) -> bool {
        self.bloom || self.eye
    }

    /// Whether no stage is requested.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        !self.any()
    }

    /// First requested stage, in chain order, if any.
    #[must_use]
    pub const fn first_stage(self) -> Option<CameraStage> {
        if self.bloom {
            Some(CameraStage::Bloom)
        } else if self.eye {
            Some(CameraStage::Eye)
        } else {
            None
        }
    }
}

/// Per-view camera effects values given with each picture.
/// All effects are off at their defaults.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CameraEffects {
    /// Bloom mix weight in `0.0..=1.0`. Zero leaves the picture unchanged.
    pub bloom_intensity: f32,
}

impl CameraEffects {
    /// Set bloom intensity after validating that it is finite and in `0.0..=1.0`.
    ///
    /// # Errors
    /// Refuses non-finite values or values outside `0.0..=1.0`.
    pub fn with_bloom_intensity(
        mut self,
        intensity: f32,
    ) -> Result<Self, crate::error::RenderError> {
        self.bloom_intensity = intensity;
        self.validate()?;
        Ok(self)
    }

    /// Check that all effect values are finite and within their valid ranges.
    ///
    /// # Errors
    /// Refuses non-finite or out-of-range values.
    pub fn validate(self) -> Result<(), crate::error::RenderError> {
        if !self.bloom_intensity.is_finite() || !(0.0..=1.0).contains(&self.bloom_intensity) {
            return Err(crate::error::RenderError::InvalidCameraEffects(
                "bloom intensity must be finite and in 0.0..=1.0",
            ));
        }
        Ok(())
    }

    /// Whether bloom has a non-zero intensity for this picture.
    #[must_use]
    pub fn bloom_active(self) -> bool {
        self.bloom_intensity > 0.0
    }
}

/// The camera chain selection resolved for a prepared scene before allocation.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CameraChainSelection {
    /// The scene's original request.
    pub requested: CameraChainRequest,
    /// Whether bloom is prepared for presented views.
    pub bloom: bool,
    /// Whether the exposure follows the picture.
    pub eye: bool,
}

impl CameraChainSelection {
    /// Resolve a camera chain request for a 3D scene before any candidate allocates.
    #[must_use]
    pub const fn resolve(requested: CameraChainRequest) -> Self {
        Self {
            requested,
            bloom: requested.bloom,
            eye: requested.eye,
        }
    }

    /// Whether any stage of the camera chain is prepared.
    #[must_use]
    pub const fn any(self) -> bool {
        self.bloom || self.eye
    }

    /// Validate per-picture camera effects against the stages prepared for the scene.
    ///
    /// # Errors
    /// Refuses invalid values or any active value for a stage the scene did not name.
    pub fn validate_effects(self, effects: CameraEffects) -> Result<(), crate::error::RenderError> {
        effects.validate()?;
        if effects.bloom_active() && !self.bloom {
            return Err(crate::error::RenderError::UnpreparedCameraStage(
                CameraStage::Bloom,
            ));
        }
        Ok(())
    }
}

/// Glossy reflections a scene asks for when it is prepared.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ReflectionsRequest {
    /// Prepare no screen-space reflections.
    #[default]
    Off,
    /// Trace glossy reflections against the last submitted frame's colour and depth.
    Screen,
}

/// The reflections method prepared for a scene.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReflectionsMethod {
    /// Screen-space reflections marched against the last submitted frame.
    Screen,
}

/// The reflections selection of the prepared scene.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ReflectionsSelection {
    /// The scene's original request.
    pub requested: ReflectionsRequest,
    /// The method prepared by the renderer. None where the scene asked for one and its other light
    /// fills every image that one pass of this device may read.
    pub method: Option<ReflectionsMethod>,
}

impl ReflectionsSelection {
    /// Resolve a reflections request before any candidate allocates.
    /// `Screen` resolves on every recipe.
    #[must_use]
    pub const fn resolve(requested: ReflectionsRequest) -> Self {
        match requested {
            ReflectionsRequest::Off => Self {
                requested,
                method: None,
            },
            ReflectionsRequest::Screen => Self {
                requested,
                method: Some(ReflectionsMethod::Screen),
            },
        }
    }

    /// Whether the scene asked for reflections and the light step had no image left for them.
    pub(crate) const fn gave_way(self) -> bool {
        matches!(self.requested, ReflectionsRequest::Screen) && self.method.is_none()
    }

    /// Whether the prepared scene runs screen-space reflections.
    #[must_use]
    pub(crate) const fn screen(self) -> bool {
        matches!(self.method, Some(ReflectionsMethod::Screen))
    }
}

/// Selection of the scene's direct-light shadow methods for one preparation.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ShadowSelection {
    /// Requested Sun method.
    pub requested_sun: SunShadowMethod,
    /// Resolved Sun method.
    pub sun: SunShadowMethod,
    /// Requested lamp shadows.
    pub requested_lamps: bool,
    /// Resolved method for the lamps, or `None` where they shine through everything.
    pub lamps: Option<LampShadowMethod>,
    /// Shared refusal reason for any requested traced methods.
    pub fallback: Option<RayStructureSelection>,
}

impl ShadowSelection {
    pub(crate) fn resolve(
        sun: SunShadowMethod,
        lamps: bool,
        admission: RayStructureSelection,
    ) -> Self {
        let admitted = admission == RayStructureSelection::Enabled;
        Self {
            requested_sun: sun,
            sun: if admitted { sun } else { SunShadowMethod::Maps },
            requested_lamps: lamps,
            lamps: lamps.then_some(if admitted {
                LampShadowMethod::Traced
            } else {
                LampShadowMethod::Drawn
            }),
            fallback: (!admitted && (sun == SunShadowMethod::Traced || lamps)).then_some(admission),
        }
    }
}

/// Selection of the scene's radiance-at-a-hit operation for one preparation.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HitRadianceSelection {
    /// Whether the scene or an attached contribution requested radiance at a hit.
    pub requested: bool,
    /// Whether the prepared scene provides radiance at a hit.
    pub enabled: bool,
    /// Refusal reason when requested and not enabled.
    pub fallback: Option<RayStructureSelection>,
}

impl HitRadianceSelection {
    pub(crate) fn resolve(requested: bool, admission: RayStructureSelection) -> Self {
        let admitted = admission == RayStructureSelection::Enabled;
        Self {
            requested,
            enabled: requested && admitted,
            fallback: (requested && !admitted).then_some(admission),
        }
    }
}
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) mod apple;

/// Why the last scene fell back from rays, or nothing, and whether a host has been given it.
#[derive(Debug, Default)]
struct RayFailure {
    why: String,
    told: bool,
}

/// Enabled GPU capabilities and identity for one device generation.
#[derive(Clone, Debug)]
pub struct DeviceCapabilities {
    /// The generation's pipeline creation authority, minted once here and
    /// shared by every clone of this record.
    site: DeviceSite,
    generation: u64,
    adapter: wgpu::AdapterInfo,
    features: wgpu::Features,
    limits: wgpu::Limits,
    downlevel: Option<wgpu::DownlevelFlags>,
    unified_memory: Option<bool>,
    recipe: Result<Recipe, RecipeError>,
    preferred_recipe: Option<Recipe>,
    preferred_recipe_declined: Option<RecipeError>,
    ray_failure: Arc<Mutex<RayFailure>>,
    reconstructor: Reconstructor,
    hardware: Vec<HardwareSelection>,
    #[cfg(all(feature = "creation-counters", target_os = "macos"))]
    pub(crate) observe_ray_preparation: bool,
    #[cfg(feature = "creation-counters")]
    pub(crate) fail_traced_pipeline: bool,
    #[cfg(feature = "creation-counters")]
    pub(crate) fail_traced_pipeline_internal: bool,
    #[cfg(feature = "creation-counters")]
    pub(crate) fails_probes_by: &'static [RayProvider],
}

impl DeviceCapabilities {
    pub(crate) fn no_reconstructor(
        requested: crate::synthetic::Reconstruction,
    ) -> Result<(), crate::runtime::FrameError> {
        use crate::synthetic::Reconstruction;
        if requested == Reconstruction::Off {
            Ok(())
        } else {
            Err(crate::runtime::FrameError::SpriteReconstruction(requested))
        }
    }

    /// Refuse any camera chain stage on a 2D scene at preparation.
    ///
    /// # Errors
    /// Returns [`crate::runtime::FrameError::SpriteCameraChain`] naming the stage.
    pub fn no_camera_chain(
        requested: CameraChainRequest,
    ) -> Result<(), crate::runtime::FrameError> {
        if let Some(stage) = requested.first_stage() {
            Err(crate::runtime::FrameError::SpriteCameraChain(stage))
        } else {
            Ok(())
        }
    }

    /// Resolve the provider once during preparation. Native providers require
    /// separate qualification before they can replace this portable default.
    #[must_use]
    pub fn reconstructor(&self) -> Reconstructor {
        self.reconstructor
    }
    /// Registry default for fullscreen output on fast Mac displays, shared by both recipes.
    #[cfg(target_os = "macos")]
    #[must_use]
    pub const fn mac_fullscreen_output_scale() -> crate::synthetic::RenderScale {
        crate::synthetic::RenderScale::Native
    }

    /// Optional timestamp feature to request while the platform creates its
    /// device. The enabled result is captured in this record afterward.
    #[must_use]
    pub fn requested_timing_features(adapter: &wgpu::Adapter) -> wgpu::Features {
        adapter.features() & Self::TIMING_FEATURES
    }
    /// Timing features every profile requests where offered.
    pub const TIMING_FEATURES: wgpu::Features =
        wgpu::Features::TIMESTAMP_QUERY.union(wgpu::Features::MAPPABLE_PRIMARY_BUFFERS);
    /// What every profile requests where offered so that the Sun's maps can store their depth in
    /// half the memory: a caster above a map's range is held at its near end instead of cut off.
    pub const SUN_MAP_FEATURES: wgpu::Features = wgpu::Features::DEPTH_CLIP_CONTROL;
    /// What every profile requests where offered so that Metal can skip what an opaque surface hides
    /// and still shade the edges of its triangles by their own slopes.
    pub const EDGE_FEATURES: wgpu::Features = wgpu::Features::SHADER_BARYCENTRICS;
    /// Compressed-texture families a native request asks for where offered.
    pub const CONTENT_FEATURES: wgpu::Features = wgpu::Features::TEXTURE_COMPRESSION_ASTC
        .union(wgpu::Features::TEXTURE_COMPRESSION_BC)
        .union(wgpu::Features::TEXTURE_COMPRESSION_BC_SLICED_3D);
    /// Compressed-texture families the adapter offers, so cooked content can use its native
    /// profile (ASTC on Apple GPUs, BC on desktop) instead of the uncompressed portable one.
    #[must_use]
    pub fn requested_content_features(adapter: &wgpu::Adapter) -> wgpu::Features {
        adapter.features() & Self::CONTENT_FEATURES
    }
    /// Capture the adapter and enabled device at platform creation. This mints
    /// the generation's [`DeviceSite`]; capture each generation once.
    #[must_use]
    pub fn capture(adapter: &wgpu::Adapter, device: &wgpu::Device, generation: u64) -> Self {
        let site = DeviceSite::mint(device, generation);
        let mut record = Self::from_info(
            site,
            generation,
            adapter.get_info(),
            Some(adapter.get_downlevel_capabilities().flags),
        );
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            record.unified_memory = apple::unified_memory(adapter);
        }
        record.resolve_environment();
        record
    }

    /// Select the build's offline stage libraries and preparation mode for this Metal generation.
    /// Call before sharing the capabilities with the host or creating pipelines through its site.
    #[cfg(native_pinned_metal)]
    pub fn set_metal_preparation(&mut self, preparation: Option<metallib::Preparation>) {
        if self.adapter.backend == wgpu::Backend::Metal {
            let admitted = self.hardware.iter().any(|selection| {
                selection.request.feature == HardwareFeature::MetalShaderPassthrough
                    && selection.declined.is_none()
            }) && self.features.contains(wgpu::Features::PASSTHROUGH_SHADERS);
            let archive_admitted = self.hardware.iter().any(|selection| {
                selection.request.feature == HardwareFeature::MetalPipelineArchive
                    && selection.declined.is_none()
            }) && self.features.contains(wgpu::Features::PIPELINE_CACHE);
            let preparation = preparation.and_then(|config| {
                config.attach(
                    &self.site,
                    admitted,
                    archive_admitted,
                    self.generation == FIRST_DEVICE_GENERATION,
                )
            });
            self.site.set_metal_preparation(preparation);
        }
    }

    /// Serialize an explicitly harvested archive at the end of preparation.
    ///
    /// # Errors
    /// The cache could not be serialized or the new file could not be written.
    #[cfg(native_pinned_metal)]
    pub fn save_metal_archive(&self) -> std::io::Result<()> {
        self.site
            .metal_preparation()
            .map_or(Ok(()), metallib::PipelinePreparation::save_archive)
    }

    /// Capture from a device when the adapter handle is no longer retained.
    /// The live platform should pass its adapter directly to `capture`. The
    /// record's site is [untracked](DeviceSite::untracked): re-capturing a raw
    /// handle never reaches, or forges, a generation's ledger.
    #[must_use]
    pub fn capture_device(device: &wgpu::Device, generation: u64) -> Self {
        let site = DeviceSite::untracked(device.clone());
        let mut record = Self::from_info(site, generation, device.adapter_info(), None);
        record.resolve_environment();
        record
    }

    fn from_info(
        site: DeviceSite,
        generation: u64,
        adapter: wgpu::AdapterInfo,
        downlevel: Option<wgpu::DownlevelFlags>,
    ) -> Self {
        let device: &wgpu::Device = &site;
        Self {
            downlevel,
            unified_memory: None,
            recipe: Ok(Recipe::Portable),
            preferred_recipe: None,
            preferred_recipe_declined: None,
            ray_failure: Arc::default(),
            reconstructor: Reconstructor::Taau,
            features: device.features(),
            limits: device.limits(),
            site,
            generation,
            adapter,
            hardware: Vec::new(),
            #[cfg(all(feature = "creation-counters", target_os = "macos"))]
            observe_ray_preparation: false,
            #[cfg(feature = "creation-counters")]
            fail_traced_pipeline: false,
            #[cfg(feature = "creation-counters")]
            fail_traced_pipeline_internal: false,
            #[cfg(feature = "creation-counters")]
            fails_probes_by: &[],
        }
    }

    fn resolve_environment(&mut self) {
        #[cfg(target_arch = "wasm32")]
        let requested: Option<String> = None;
        #[cfg(not(target_arch = "wasm32"))]
        let requested = match std::env::var("THRUM_RECIPE") {
            Ok(value) => Some(value),
            Err(std::env::VarError::NotPresent) => None,
            Err(std::env::VarError::NotUnicode(_)) => {
                self.recipe = Err(RecipeError::InvalidOverride);
                self.preferred_recipe_declined = None;
                return;
            }
        };
        let (recipe, declined) = recipe::resolve_with_preference(
            self.adapter.backend,
            self.unified_memory,
            self.adapter.transient_saves_memory,
            requested.as_deref(),
            self.preferred_recipe,
        );
        self.recipe = recipe;
        self.preferred_recipe_declined = declined;
    }

    /// Select an explicit diagnostic recipe before constructing any targets.
    /// A whole recipe change requires preparing and publishing a new generation.
    /// # Errors
    /// Refuses invalid requests and Apple selection with unsupported/unknown facts.
    pub fn with_recipe_override(mut self, requested: &str) -> Result<Self, RecipeError> {
        let (recipe, declined) = recipe::resolve_with_preference(
            self.adapter.backend,
            self.unified_memory,
            self.adapter.transient_saves_memory,
            Some(requested),
            self.preferred_recipe,
        );
        self.recipe = Ok(recipe?);
        self.preferred_recipe_declined = declined;
        Ok(self)
    }

    /// State a host recipe preference used only when no `THRUM_RECIPE` is named.
    /// A preference never fails a launch and never overrides a named recipe.
    #[must_use]
    pub fn with_preferred_recipe(mut self, preferred: Recipe) -> Self {
        self.preferred_recipe = Some(preferred);
        self.resolve_environment();
        self
    }

    /// Explicit diagnostic mask. Removes unified-memory admission for Apple tile;
    /// cannot invent adapter facts.
    #[must_use]
    pub fn without_apple_tile_facts(mut self) -> Self {
        self.unified_memory = Some(false);
        self.resolve_environment();
        self
    }

    /// Resolved recipe, or a rejected diagnostic request. Preparation checks this
    /// before allocating GPU resources.
    /// # Errors
    /// Returns the invalid or unsupported request captured at platform creation.
    pub fn recipe(&self) -> Result<Recipe, RecipeError> {
        self.recipe
    }

    /// Why a host's preferred recipe was not taken when no recipe was named.
    #[must_use]
    pub fn preferred_recipe_declined(&self) -> Option<RecipeError> {
        self.preferred_recipe_declined
    }

    /// Whether a launch hardware feature was admitted and enabled on this generation.
    #[must_use]
    pub fn hardware_enabled(&self, feature: HardwareFeature) -> bool {
        self.hardware
            .iter()
            .any(|selection| selection.request.feature == feature && selection.declined.is_none())
            && self.features.contains(feature.flag())
    }

    pub(crate) fn resolve_ray_structure(&self, requested: bool) -> RayStructureSelection {
        if !requested {
            RayStructureSelection::NotRequested
        } else if !self
            .features
            .contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY)
        {
            // A device that cannot trace names that first: it is why the launch kept
            // the recipe of a launch with no ray selection.
            RayStructureSelection::MissingRayQuery
        } else if self.recipe != Ok(Recipe::AppleTile) {
            RayStructureSelection::UnsupportedRecipe
        } else {
            RayStructureSelection::Enabled
        }
    }

    /// Keep why a scene could not be made with rays, for the host that goes on without them.
    pub(crate) fn rays_failed(&self, why: &dyn std::fmt::Display) {
        let mut failure = self.ray_failure.lock().expect("ray failure");
        let why = why.to_string();
        if why != failure.why {
            *failure = RayFailure { why, told: false };
        }
    }

    /// Why the last scene that asked for rays goes on without them although this device has them:
    /// a ray shader that does not compile, or a structure that could not be made. A host is given a
    /// reason once, however often the scene is prepared again and fails for it.
    #[must_use]
    pub fn take_ray_failure(&self) -> Option<String> {
        let failure = self.ray_failure.lock();
        let mut failure = failure.unwrap_or_else(PoisonError::into_inner);
        let new = !std::mem::replace(&mut failure.told, true) && !failure.why.is_empty();
        new.then(|| failure.why.clone())
    }

    /// Inject a shader validation failure after allocating the traced candidate's structure.
    #[cfg(feature = "creation-counters")]
    #[must_use]
    pub fn with_traced_pipeline_failure(mut self) -> Self {
        self.fail_traced_pipeline = true;
        self
    }

    /// Supply a native-link Internal error at the traced pipeline scope boundary.
    #[cfg(feature = "creation-counters")]
    #[must_use]
    pub fn with_traced_pipeline_internal_failure(mut self) -> Self {
        self.fail_traced_pipeline_internal = true;
        self
    }

    /// Fail the preparation of a probe volume whose rays one of `providers` traces, so that the
    /// next one is tried, and none after the last.
    #[cfg(feature = "creation-counters")]
    #[must_use]
    pub fn with_failing_probe_volumes(mut self, providers: &'static [RayProvider]) -> Self {
        self.fails_probes_by = providers;
        self
    }

    /// Actual native unified-memory fact, unknown without a retained native adapter.
    #[must_use]
    pub fn unified_memory(&self) -> Option<bool> {
        self.unified_memory
    }

    /// Stable diagnostic digest of this generation's identity and enabled facts.
    /// Offered features and platform display state are deliberately excluded.
    #[must_use]
    pub fn registry_digest(&self) -> String {
        let identity = format!(
            "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
            self.adapter,
            self.features,
            self.limits,
            self.downlevel,
            self.unified_memory,
            self.recipe,
            self.generation
        );
        let hash = identity
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
            });
        format!("{hash:016x}")
    }

    /// Complete driver-reported Metal resource residency, including shared assets,
    /// buffers, prepared variants and any simultaneously retained generations.
    /// An explicit diagnostic read, outside pass recording. Other backends return unknown.
    #[must_use]
    pub fn resident_device_bytes(&self) -> Option<u64> {
        if self.adapter.backend != wgpu::Backend::Metal {
            return None;
        }
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            apple::resident_bytes(&self.site)
        }
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        {
            None
        }
    }

    /// Device generation used by pipelines and submissions.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Adapter identity and driver facts for recipe selection and cache keys.
    #[must_use]
    pub fn adapter(&self) -> &wgpu::AdapterInfo {
        &self.adapter
    }

    /// Features enabled on this device, rather than merely offered by the adapter.
    #[must_use]
    pub fn features(&self) -> wgpu::Features {
        self.features
    }

    /// Launch requests and their disposition on this generation.
    #[must_use]
    pub fn hardware(&self) -> &[HardwareSelection] {
        &self.hardware
    }

    /// Adapter-read execution facts, unknown when no adapter was retained.
    #[must_use]
    pub fn downlevel(&self) -> Option<wgpu::DownlevelFlags> {
        self.downlevel
    }

    /// Explicit diagnostic mask. Only removes support; cannot invent adapter facts.
    #[must_use]
    pub fn without_indirect_execution(mut self) -> Self {
        if let Some(flags) = &mut self.downlevel {
            flags.remove(wgpu::DownlevelFlags::INDIRECT_EXECUTION);
        }
        self
    }

    /// Time initial mesh builds for ray-demanding scenes prepared with this
    /// diagnostic copy. The generation's device and capabilities are unchanged.
    #[cfg(all(feature = "creation-counters", target_os = "macos"))]
    #[must_use]
    pub fn with_ray_preparation_observation(mut self) -> Self {
        self.observe_ray_preparation = true;
        self
    }

    /// Format guarantees derived from this generation's enabled features. The
    /// engine uses the portable format contract, even when an adapter offers more.
    #[must_use]
    pub fn texture_format(&self, format: wgpu::TextureFormat) -> wgpu::TextureFormatFeatures {
        format.guaranteed_format_features(self.features)
    }

    /// Limits enabled on this device.
    #[must_use]
    pub fn limits(&self) -> &wgpu::Limits {
        &self.limits
    }

    /// Whether this record describes the supplied device handle.
    #[must_use]
    pub fn matches(&self, device: &wgpu::Device) -> bool {
        *self.site == *device
    }

    /// The generation's pipeline creation authority.
    #[must_use]
    pub fn site(&self) -> &DeviceSite {
        &self.site
    }

    pub(crate) fn device(&self) -> &DeviceSite {
        &self.site
    }
}

#[cfg(test)]
mod ambient_occlusion_selection {
    use super::{
        AmbientOcclusionMethod::{ScreenSpace, Traced},
        AmbientOcclusionRequest::{Off, Radius},
        AmbientOcclusionSelection, RayStructureSelection,
    };

    #[test]
    fn resolves_one_method_at_the_requested_radius() {
        use RayStructureSelection::{
            Enabled, MissingRayQuery, NotRequested, PreparationFailed, UnsupportedContribution,
            UnsupportedRecipe,
        };
        for admission in [
            Enabled,
            MissingRayQuery,
            NotRequested,
            PreparationFailed,
            UnsupportedContribution,
            UnsupportedRecipe,
        ] {
            assert_eq!(
                AmbientOcclusionSelection::resolve(Off, admission).unwrap(),
                AmbientOcclusionSelection::default(),
            );
            for preferred in [ScreenSpace, Traced] {
                let request = Radius {
                    metres: 1.3,
                    preferred,
                };
                let result = AmbientOcclusionSelection::resolve(request, admission).unwrap();
                let fallback = preferred == Traced && admission != Enabled;
                assert_eq!(result.requested, request);
                assert_eq!(result.radius, Some(1.3));
                assert_eq!(
                    result.method,
                    Some(if fallback { ScreenSpace } else { preferred })
                );
                assert_eq!(result.fallback, fallback.then_some(admission));
                for metres in [0.0, -1.0, f32::NAN, f32::INFINITY] {
                    assert!(
                        AmbientOcclusionSelection::resolve(Radius { metres, preferred }, admission)
                            .is_err()
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod global_illumination_selection {
    use super::{
        GlobalIlluminationFallback,
        GlobalIlluminationMethod::Screen,
        GlobalIlluminationRequest::{Off, Probes},
        GlobalIlluminationSelection, RayStructureSelection,
    };
    use RayStructureSelection::{
        Enabled, MissingRayQuery, NotRequested, PreparationFailed, UnsupportedContribution,
        UnsupportedRecipe,
    };

    const ADMISSIONS: [RayStructureSelection; 6] = [
        Enabled,
        MissingRayQuery,
        NotRequested,
        PreparationFailed,
        UnsupportedContribution,
        UnsupportedRecipe,
    ];

    #[test]
    fn off_resolves_to_nothing_on_every_admission() {
        for admission in ADMISSIONS {
            assert_eq!(
                GlobalIlluminationSelection::resolve(Off, admission, None).unwrap(),
                GlobalIlluminationSelection::default()
            );
            assert!(!GlobalIlluminationSelection::default().screen_bounce);
        }
    }

    /// Apple's recipe with ray queries (`Enabled`), Apple's recipe without
    /// them and the portable recipe (`UnsupportedRecipe`, `MissingRayQuery`).
    #[test]
    fn screen_resolves_to_screen_on_both_mac_recipes_and_the_portable_recipe() {
        for admission in [Enabled, UnsupportedRecipe, MissingRayQuery, NotRequested] {
            let request = super::GlobalIlluminationRequest::Screen { reach: 1.5 };
            let selection = GlobalIlluminationSelection::resolve(request, admission, None).unwrap();
            assert_eq!(selection.requested, request);
            assert_eq!(selection.reach, Some(1.5));
            assert_eq!(selection.method, Some(Screen));
            assert_eq!(selection.fallback, None);
            assert!(selection.screen_bounce);
        }
    }

    #[test]
    fn a_shader_traces_the_probes_rays_where_the_hardware_is_not_admitted() {
        for admission in ADMISSIONS {
            let request = Probes { reach: 2.0 };
            let selection = GlobalIlluminationSelection::resolve(request, admission, None).unwrap();
            assert_eq!(selection.requested, request);
            assert_eq!(selection.reach, Some(2.0));
            assert!(selection.probes() && selection.screen_bounce);
            let (provider, fallback) = if admission == Enabled {
                (super::RayProvider::Hardware, None)
            } else {
                let reason = GlobalIlluminationFallback::RayStructure(admission);
                (super::RayProvider::Compute, Some(reason))
            };
            assert_eq!(selection.ray_provider, Some(provider));
            assert_eq!(selection.fallback, fallback);

            let why = Some(GlobalIlluminationFallback::NoSky);
            let mut without =
                GlobalIlluminationSelection::resolve(request, admission, why).unwrap();
            assert_eq!(without.method, Some(Screen));
            assert_eq!((without.ray_provider, without.fallback), (None, why));

            // The probes stay where there is no image for the bounce of what the camera sees.
            let mut selection = selection;
            selection.give_way();
            assert!(selection.probes() && !selection.screen_bounce);
            without.give_way();
            assert_eq!(without.method, None);
            assert_eq!(
                without.fallback,
                Some(GlobalIlluminationFallback::NoImageLeft)
            );
        }
    }

    #[test]
    fn a_reach_that_is_not_a_positive_finite_distance_is_refused() {
        for reach in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for request in [
                super::GlobalIlluminationRequest::Screen { reach },
                Probes { reach },
            ] {
                for admission in ADMISSIONS {
                    assert!(matches!(
                        GlobalIlluminationSelection::resolve(request, admission, None),
                        Err(crate::error::RenderError::InvalidLighting)
                    ));
                }
            }
        }
    }
}
