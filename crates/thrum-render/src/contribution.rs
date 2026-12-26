//! Seam for engine modules that simulate and draw inside the prepared scene.
//!
//! A contribution (for example cooked meshes and volumes from `thrum-asset-gpu`) never owns a
//! device, queue, submission, lighting mode or frame clock. It records into the scene's own frame
//! graph and may declare tick passes that answer the game independently of a view:
//!
//! 1. [`SceneContribution::rebuild`] whenever a scene is prepared or replaced (visual
//!    republication or device reconstruction), with a read-only [`SceneSurface`]. Generation-bound
//!    resources restart on a new generation. Effects retain owned state on a same-generation
//!    rebuild unless their descriptors changed.
//! 2. `contribution upload`, a graph Copy pass before forward, calls
//!    [`SceneContribution::encode_upload`] for bounded staged copies in the frame's encoder.
//! 3. `contribution compute`, a timed graph Compute pass after the upload and before forward,
//!    calls [`SceneContribution::encode_compute`] (for example GPU culling).
//! 4. The forward pass calls [`SceneContribution::draw`] after the scene's own geometry, with the
//!    scene's view (group 0), light (group 1) and instance (group 3) bind groups still set.
//! 5. Declared [`AfterOpaquePass`] callbacks draw after sky and stars, before temporal inputs
//!    and tone. Depth and the shared refraction source are independent requests.
//! 6. [`SceneContribution::submitted`] after the frame's encoder is submitted.
//! 7. Declared [`TickPass`] callbacks record separately, before any view of the advance.
//!    They read only committed frame state and write only their own query resources.
//!    [`SceneContribution::tick_submitted`] starts publication after the host submits.
//!
//! **Recording is not publication.** A frame may be encoded and then discarded (no drawable, a
//! timing or encode failure). Everything recorded in steps 2–5 is tentative: a contribution must
//! commit upload progress, residency, history validity and readback state only in
//! [`SceneContribution::submitted`], and restart from its last committed state at the next
//! upload. Hosts call `submitted` exactly once per submitted encoder and never for a discarded one.
//!
//! Lighting has one authority. A contribution that shades opaque surfaces compiles the scene's own
//! shader source with its own vertex entry appended and uses the scene's fragment entry, so it
//! receives exactly the scene's Sun, sky, local lights, shadows, reflections and aerial perspective.
//! The source and layouts are an internal, versioned module seam, not a stable WGSL ABI.
//!
//! Opaque casters can contribute bounds and draws to the scene’s existing Sun cascades.
//!
//! [`SceneContributions`] composes members in game-selected order without changing the legacy
//! upload, compute, shadow or opaque callbacks. An effect additionally returns an [`EffectGraph`]
//! of real resource descriptors and named simulate passes. Resource owner identities are local to
//! each member. The graph validates the declarations against the prepared generation's capability
//! record; physical resources and both sides' bind groups are created by the member in `rebuild`.
//! A named simulate pass computes with [`SceneContribution::encode_effect`] or draws into one
//! cleared mip and layer of its own colour texture with [`SceneContribution::draw_effect`]. The
//! executor opens the prepared view before the Sun and opaque passes and controls load, store and
//! timing. A skippable draw targets retained state, and its owner runs it on the first frame of
//! each epoch. A runtime skip creates no graph or pipeline.
//! Detached capture reuses persistent draw outputs and reruns transient draws. Any storage
//! written by the draw must share its colour attachment's transient or retained lifetime.
//!
//! [`EffectState`] implements the tentative protocol for an effect's clock, anchor and independent
//! history sides. Start each upload with `begin`; a reset is a full write of every producer and
//! time-sliced output. Mark a pair `produced` only after recording its whole-output producer.
//! Consumers resolve [`HistoryBinding::Result`] after the producer, including on skipped frames.
//! Call `submitted` only from the contribution's submission callback. A discarded encoder must
//! leave this bookkeeping alone; the next `begin` replaces its tentative recording. Captures use
//! [`EffectTime::capture`] and run no state producer. Physical ping-pong addressing remains the
//! effect's shader responsibility; the diagnostic uses a world-addressed periodic integer field.

mod after_opaque;
mod casters;
mod graph;
mod list;
mod quality;
mod state;
mod sun;
mod views;
pub use after_opaque::{AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass};
pub use casters::{CasterChanges, CasterTargets};
pub(crate) use graph::EffectResources;
pub use graph::{
    EffectAccess, EffectCadence, EffectDrawTarget, EffectGraph, EffectPass, SunPathResources,
    TickPass, ViewVolumeResources,
};
pub use list::{SceneContributions, ScenePlace};
pub use quality::{QualityError, QualityInvalidation, QualityKnob, QualitySettings};
pub use state::{EffectState, EffectStep, EffectTime, HistoryBinding};
pub use sun::{SunCasterVolume, SunLayer, SunLayerKey, SunLayers};
pub(crate) use views::ViewRequestState;
pub use views::{
    SecondarySceneSurface, SecondaryView, SecondaryViewError, SecondaryViewFrame,
    SecondaryViewRecord, SecondaryViewRequest, SecondaryViewSlot, ViewAir, ViewClipPlane,
};

/// Worker-side binding of replacement secondary view attachments, in slot order.
#[cfg(not(target_arch = "wasm32"))]
pub type SecondaryResizeJob =
    Box<dyn FnOnce(&[SecondaryView]) -> Result<SecondaryResize, crate::runtime::FrameError> + Send>;

#[cfg(not(target_arch = "wasm32"))]
type PublishSecondary = Box<dyn FnOnce(&mut dyn std::any::Any) + Send>;

/// Worker-side bindings for a new scene extent. Secondary handles are
/// supplied when the scene's secondary attachments also change.
#[cfg(not(target_arch = "wasm32"))]
pub type ExtentResizeJob = Box<
    dyn FnOnce(Option<&[SecondaryView]>) -> Result<SecondaryResize, crate::runtime::FrameError>
        + Send,
>;

/// Prepared contribution bindings and the graph they will record into.
#[cfg(not(target_arch = "wasm32"))]
pub struct SecondaryResize {
    pub(crate) graph: EffectGraph,
    pub(crate) draw_targets: std::collections::BTreeMap<usize, EffectDrawTarget>,
    publish: PublishSecondary,
}

#[cfg(not(target_arch = "wasm32"))]
impl SecondaryResize {
    /// Pair the replacement graph with the pointer swaps that install its
    /// bindings in the contribution. Publication must not create GPU resources.
    ///
    /// # Panics
    /// Publication panics if the job returned a replacement for a different
    /// contribution type than the owner that created the job.
    pub fn new<T: SceneContribution>(
        graph: EffectGraph,
        publish: impl FnOnce(&mut T) + Send + 'static,
    ) -> Self {
        Self {
            graph,
            draw_targets: std::collections::BTreeMap::new(),
            publish: Box::new(move |owner| {
                publish(owner.downcast_mut::<T>().expect("secondary view owner"));
            }),
        }
    }

    /// Include the prepared views the replacement will publish for its simulate draws.
    #[must_use]
    pub fn with_effect_draw_targets(
        mut self,
        targets: impl IntoIterator<Item = (usize, EffectDrawTarget)>,
    ) -> Self {
        self.draw_targets.extend(targets);
        self
    }

    pub(crate) fn publish(self, owner: &mut dyn SceneContribution) -> EffectGraph {
        (self.publish)(owner);
        self.graph
    }
}

/// Prepared 3D contribution resources and the declarations they will install.
#[cfg(not(target_arch = "wasm32"))]
pub struct ContributionCandidate {
    pub(crate) passes: ContributionPasses,
    pub(crate) graph: EffectGraph,
    commit: PublishSecondary,
    pub(crate) initialization: Vec<wgpu::CommandBuffer>,
    pub(crate) draw_targets: std::collections::BTreeMap<usize, EffectDrawTarget>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ContributionCandidate {
    /// Stage declarations and an infallible installation on the member that prepared them.
    /// The installation must not create GPU resources.
    ///
    /// # Panics
    /// Installation panics if given a member of a different type.
    pub fn new<T: SceneContribution>(
        passes: ContributionPasses,
        graph: EffectGraph,
        commit: impl FnOnce(&mut T) + Send + 'static,
    ) -> Self {
        Self {
            passes,
            graph,
            initialization: Vec::new(),
            draw_targets: std::collections::BTreeMap::new(),
            commit: Box::new(move |owner| {
                commit(
                    owner
                        .downcast_mut::<T>()
                        .expect("contribution candidate owner"),
                );
            }),
        }
    }

    /// Add one-time initialization that writes only this candidate's own resources.
    /// The host submits this work inside the preparation attempt's GPU error scopes.
    #[must_use]
    pub fn with_initialization(mut self, commands: Vec<wgpu::CommandBuffer>) -> Self {
        self.initialization.extend(commands);
        self
    }

    /// Include the prepared views the candidate will publish for its declared simulate draws.
    #[must_use]
    pub fn with_effect_draw_targets(
        mut self,
        targets: impl IntoIterator<Item = (usize, EffectDrawTarget)>,
    ) -> Self {
        self.draw_targets.extend(targets);
        self
    }

    /// Forward a wrapped member's candidate through an adapter.
    #[must_use]
    pub fn map_owner<T: SceneContribution, M: SceneContribution>(
        self,
        member: impl FnOnce(&mut T) -> &mut M + Send + 'static,
    ) -> Self {
        let Self {
            passes,
            graph,
            commit,
            initialization,
            draw_targets,
        } = self;
        Self::new(passes, graph, move |owner| commit(member(owner)))
            .with_initialization(initialization)
            .with_effect_draw_targets(draw_targets)
    }

    pub(crate) fn commit(self, owner: &mut dyn SceneContribution) {
        (self.commit)(owner);
    }
}

/// The scene forward shader's material hook point: the fragment's one read of its material
/// record, inside `read_surface_material` before the shared shading step samples any texture.
/// A wrapper `fn(MaterialRecord, VertexOutput) -> MaterialRecord` may replace it. The renderer
/// keeps these names stable for it: `MaterialRecord.base`, `.emissive_cutoff` and `.surface`
/// (`vec4<f32>`; roughness in `surface.y`, metalness in `surface.z`) and `VertexOutput.uv`,
/// `.world_position` and `.normal`. Every composed forward variant holds it exactly once.
const MATERIAL_READ: &str = "materials[input.material]";
const MATERIAL_HOOK_NAME: &str = "scene material read";

pub use crate::synthetic::translucent::compose_translucent;

/// Why [`material_hook_point`] found no single hook point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookPointError {
    /// The source has no material hook point.
    Missing,
    /// The source has this many material hook points.
    Duplicate(usize),
}

impl std::fmt::Display for HookPointError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => write!(
                f,
                "the scene shader has no `{MATERIAL_HOOK_NAME}` hook point"
            ),
            Self::Duplicate(count) => write!(
                f,
                "the scene shader has {count} `{MATERIAL_HOOK_NAME}` hook points where exactly one is required"
            ),
        }
    }
}

impl std::error::Error for HookPointError {}

/// WGSL of contributed foliage's tier dissolve, `plant_dissolved(pixel, cover)`, true outside the
/// half-open coverage interval `cover = [lo, hi)` of a steady screen-pixel noise. The scene's
/// forward and secondary shaders include it and apply it in `shade` to a fragment's
/// `plant_cover` when a pipeline sets the `scene_plant_dissolve` override. A pass that does not
/// compose the scene, such as a Sun-depth pass, prepends it.
pub const PLANT_DISSOLVE_WGSL: &str = crate::shaders::wgsl!(@file "synthetic/plant_dissolve.wgsl");

/// The byte range of the material hook point in `source`, normally
/// [`SceneSurface::shader_source`]: the expression a material wrapper replaces.
///
/// # Errors
///
/// [`HookPointError`] when the source has no hook point or more than one.
pub fn material_hook_point(source: &str) -> Result<std::ops::Range<usize>, HookPointError> {
    let mut found = source.match_indices(MATERIAL_READ).map(|(at, _)| at);
    match (found.next(), found.count()) {
        (None, _) => Err(HookPointError::Missing),
        (Some(at), 0) => Ok(at..at + MATERIAL_READ.len()),
        (Some(_), more) => Err(HookPointError::Duplicate(more + 1)),
    }
}

use crate::synthetic::RayMotion;
pub use crate::synthetic::{
    ForwardIdentityDemand, ForwardIdentityGrant, ForwardIdentityPrimitiveKey,
    ForwardIdentitySurface, ForwardObservationRefusal, HitRadianceProducts, RayNormals, RayShape,
};

/// Ray instance mask bit 0: casts shadows (Sun and lamps).
pub const RAY_MASK_CAST_SHADOW: u8 = 0b001;
/// Ray instance mask bit 1: occludes traced ambient light.
pub const RAY_MASK_OCCLUDE_AMBIENT: u8 = 0b010;
/// Ray instance mask bit 2: visible to radiance-at-a-hit reflection rays.
pub const RAY_MASK_REFLECTED: u8 = 0b100;
/// All three ray instance mask bits set for ordinary opaque geometry.
pub const RAY_MASK_OPAQUE: u8 =
    RAY_MASK_CAST_SHADOW | RAY_MASK_OCCLUDE_AMBIENT | RAY_MASK_REFLECTED;
/// Offered beside the mask bits and no bit of a ray's mask: the placement is somebody who carries a lamp, or
/// is worn or held by them. The lamp they stand round ([`Carrier`](crate::synthetic::Carrier)) shines
/// through it.
pub const RAY_OF_CARRIER: u8 = 0b1000;
/// Default linear reflection colour (mid-grey) for a ray instance that supplies none.
pub const DEFAULT_REFLECTION_COLOUR: [f32; 3] = [0.5, 0.5, 0.5];

/// Read-only description of a prepared scene's forward pass.
#[derive(Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "what a prepared scene asks of its contributions, each on its own"
)]
pub struct SceneSurface<'a> {
    /// Pixel capacity of the prepared scene attachments, when preparing a frame host.
    pub render_capacity: Option<[u32; 2]>,
    /// Whether the prepared scene uses ray queries.
    pub ray_demand: bool,
    /// Whether a shader traces the prepared scene's rays, and so asks for a contribution's meshes as
    /// [`RayShape`]s. Never with [`Self::ray_demand`].
    pub ray_shape_demand: bool,
    /// Whether the prepared scene resolved radiance at a hit and builds a hit table.
    pub ray_hit_radiance_demand: bool,
    pub(crate) hit_radiance: Option<HitRadianceProducts>,
    /// Optional mesh-build observation for a contended diagnostic capture.
    #[cfg(all(feature = "creation-counters", target_os = "macos"))]
    pub ray_build_probe: Option<crate::synthetic::RayBuildProbe>,
    /// Prepared pipeline surfaces for all slots, lent only to a contribution
    /// that opts in through [`SceneContribution::secondary_views_enabled`].
    pub secondary_surfaces: Vec<SecondarySceneSurface<'a>>,
    /// Only this contribution's declared slots, in declaration order. Clone a handle
    /// in `rebuild`, ask it in `encode_upload`, and bind its textures and record in
    /// the same frame's own passes. A handle from a replaced surface is obsolete.
    pub secondary_views: &'a [SecondaryView],
    /// The prepared light group and shader include the shared `cloud_factor`
    /// operation. Volume contributions apply it once per lit march sample.
    pub sun_optical_depth: bool,
    /// Optional ground wetness field shared with the forward material.
    pub wetness: Option<&'a crate::wetness::PreparedWetness>,
    /// The field filled by the scene's Sun-path provider.
    pub sun_path: Option<&'a crate::sun_path::SunPathTarget>,
    pub(crate) cloud: Option<&'a crate::atmosphere::CloudPrepared>,
    pub(crate) environment: Option<&'a crate::atmosphere::AtmospherePrepared>,
    pub(crate) directional: &'a wgpu::Buffer,
    pub(crate) environment_light: &'a wgpu::Buffer,
    pub(crate) exposure: &'a [wgpu::Buffer; 2],
    /// The device every scene resource belongs to.
    pub device: &'a crate::runtime::DeviceSite,
    /// That device's queue. Contributions may create resources; they never submit.
    pub queue: &'a wgpu::Queue,
    /// Device generation; resources from another generation must not be used.
    pub generation: u64,
    /// Adapter identity and backend facts of this generation.
    pub adapter: &'a wgpu::AdapterInfo,
    /// Device features and limits of this generation.
    pub features: wgpu::Features,
    /// Adapter execution flags; unknown on an adapter-less record.
    pub downlevel: Option<wgpu::DownlevelFlags>,
    /// Device limits of this generation.
    pub limits: wgpu::Limits,
    /// The generation's resolved recipe.
    pub recipe: crate::capabilities::Recipe,
    /// The composed WGSL of the scene's forward shader (lighting, materials and entry points).
    /// It holds [`material_hook_point`] exactly once.
    pub shader_source: &'a str,
    /// Original material shader for a prepared field whose tick is dry.
    pub dry_shader_source: Option<&'a str>,
    /// The forward pipeline layout: view, light, material and instance groups.
    pub pipeline_layout: &'a crate::runtime::PipelineInput<wgpu::PipelineLayout>,
    /// Group 0 (view) layout.
    pub view_layout: &'a wgpu::BindGroupLayout,
    /// The entries of [`Self::view_layout`], for counting a pipeline layout against the limits.
    pub view_entries: &'a [wgpu::BindGroupLayoutEntry],
    /// The main view's existing packed uniform at offset zero. Mesh-stage
    /// bindings apply the recording's `ContributionFrame::view_uniform_offset`.
    pub mesh_view_uniform: wgpu::BufferBinding<'a>,
    /// Group 1 (light) layout.
    pub light_layout: &'a wgpu::BindGroupLayout,
    /// Group 2 (material) layout: material records, four texture arrays and a sampler.
    pub material_layout: &'a wgpu::BindGroupLayout,
    /// The fragment entry selected for the prepared opaque surface.
    pub fragment_entry: &'static str,
    /// Colour attachments of the forward pass: scene radiance, motion and reactive.
    pub color_formats: [wgpu::TextureFormat; 3],
    /// Optional four-target continuation surface for contributors that write winning primitive codes.
    /// Present only when forward identity observation is requested and admitted for this device
    /// and contribution set.
    pub forward_identity: Option<ForwardIdentitySurface>,
    /// Optional separate ambient receiver pass for opaque geometry.
    pub ambient_receiver: Option<AmbientReceiverSurface>,
    /// Reverse-Z depth attachment (compare `Greater`, cleared to zero).
    pub depth_format: wgpu::TextureFormat,
    /// The existing Sun depth pass, when shadows are enabled for the scene.
    pub shadow: Option<SceneShadowSurface<'a>>,
    /// The Sun's near view under water, for the draws whose layer is
    /// [`SunLayerKey::Refracted`], where it needs other pipelines than `shadow`. It cuts casters
    /// off at both ends of its range, so that a treetop does not cover what lies on the bed below
    /// it. [`CasterTargets`] chooses between them.
    pub submerged_shadow: Option<SceneShadowSurface<'a>>,
    /// The faces of the cube round a lamp, when the scene's lamps cast shadows.
    pub lamp_shadow: Option<SceneShadowSurface<'a>>,
}

impl SceneSurface<'_> {
    /// Portable format guarantees from the prepared generation's enabled features.
    #[must_use]
    pub fn texture_format(&self, format: wgpu::TextureFormat) -> wgpu::TextureFormatFeatures {
        format.guaranteed_format_features(self.features)
    }

    /// Shared GPU Sun-path target declared by this scene's provider, with its
    /// [`crate::atmosphere::GpuSunMapping`]. Absent for a CPU-fed diagnostic or no provider. A
    /// contribution creates its bindings here at rebuild and declares the
    /// target's actual writes, opaque reads and resource indices in its effect graph.
    pub fn sun_path_target(&self) -> Option<(wgpu::Texture, wgpu::Buffer)> {
        self.cloud
            .and_then(crate::atmosphere::CloudPrepared::gpu_target)
    }
    /// Scene-owned RGBA16Float cube faces. RGB is scattered radiance in scene units,
    /// and alpha is transmittance. Faces use the standard cube direction convention.
    pub fn sky_overlay_target(&self) -> Option<wgpu::Texture> {
        self.environment?.overlay_target()
    }

    /// Borrow the scene-allocated ground band target and its mapping uniform.
    /// Available only when the provider declares GPU-filled optical depth.
    pub fn ground_band_target(&self) -> Option<(wgpu::Texture, wgpu::Buffer)> {
        self.cloud?.band.as_ref()?.target()
    }

    /// Scene-owned storage and camera records for this frame's medium coefficients.
    /// A contribution fills this target before the view volume integrates it.
    pub fn view_volume_medium_target(&self) -> Option<crate::atmosphere::ViewVolumeMediumTarget> {
        self.environment
            .and_then(crate::atmosphere::AtmospherePrepared::medium_target)
    }

    /// Sample after opaque drawing, on a plane advertised by
    /// [crate::atmosphere::GroundBandMapping::with_reflected_sun].
    /// Each near interval holds the reflected solar kernel after the
    /// scene and terrain shadows in its alpha channel. Multiply by Sun
    /// irradiance once. The layers follow the forward volume grid.
    #[must_use]
    pub fn reflected_medium_sun(&self) -> Option<wgpu::TextureView> {
        self.environment
            .and_then(crate::atmosphere::AtmospherePrepared::reflected_medium_sun)
    }

    /// Borrow the scene's radiance-at-a-hit bindings and WGSL library when the
    /// scene resolved radiance at a hit. Returns `None` when not requested or
    /// when the device, recipe or contribution list did not admit rays.
    ///
    /// Pair the returned [`HitRadianceProducts`] at group 0 with cloud-aware
    /// [`crate::atmosphere::EnvironmentProducts`] from
    /// [`Self::environment_products_with_cloud`] or
    /// [`Self::environment_products_for_receiver`], because
    /// [`HitRadianceProducts::shader_source`] calls `cloud_factor(world_point)`
    /// whenever the scene has a `sun_optical_depth` provider.
    #[must_use]
    pub fn ray_hit_radiance(&self) -> Option<HitRadianceProducts> {
        self.hit_radiance.clone()
    }

    /// Borrow the atmosphere's physical lighting operations for an independent
    /// contribution pipeline. Creates read-only bindings on request, sharing
    /// the existing products. Scenes with authored or diagnostic light return
    /// `None`. Rebuild the result when this surface is replaced.
    #[must_use]
    pub fn environment_products(&self) -> Option<crate::atmosphere::EnvironmentProducts> {
        self.environment_products_impl(
            None,
            true,
            false,
            crate::atmosphere::products::GroundBand::Omitted,
            crate::atmosphere::overlay::ChartBindings::Uniform,
        )
    }

    /// Borrow the environment for a lit receiver such as the water surface.
    /// Its directional sky lookup includes the active reflection overlay.
    /// When `sun_optical_depth` is true, the shader also provides
    /// `cloud_factor(world_point)`. Apply it to direct sunlight only. Under Ground weather
    /// that factor reads the Ground band at the receiver's own position.
    #[must_use]
    pub fn environment_products_with_cloud(
        &self,
    ) -> Option<crate::atmosphere::EnvironmentProducts> {
        self.environment_products_impl(
            self.cloud,
            true,
            true,
            crate::atmosphere::products::GroundBand::Bound,
            crate::atmosphere::overlay::ChartBindings::Uniform,
        )
    }

    /// [`Self::environment_products_with_cloud`] for a receiver whose own pipelines bind
    /// `receiver_groups` beside the scene's view group and these products. The products read
    /// the Ground band whenever every such pipeline layout fits the device's per-stage limits
    /// with it; otherwise they omit the band, and `cloud_factor` gives the field's attenuation
    /// above it. [`crate::atmosphere::EnvironmentProducts::reads_ground_band`] says which.
    /// Each item of `receiver_groups` is one pipeline's groups other than view and environment.
    /// When a receiver needs the uniform slots, the two overlay charts use their
    /// existing storage bindings, including on fronts without a Ground band.
    #[must_use]
    pub fn environment_products_for_receiver(
        &self,
        receiver_groups: &[&[&[wgpu::BindGroupLayoutEntry]]],
    ) -> Option<crate::atmosphere::EnvironmentProducts> {
        let products = self.environment_products_with_cloud()?;
        let mut uniform_pressure = false;
        let mut fits = true;
        for groups in receiver_groups {
            let mut layout = vec![self.view_entries, products.layout_entries()];
            layout.extend_from_slice(groups);
            let fragment = crate::binding::StageBindings::count(
                layout.iter().copied(),
                wgpu::ShaderStages::FRAGMENT,
            );
            uniform_pressure |=
                fragment.uniform_buffers > self.limits.max_uniform_buffers_per_shader_stage;
            fits &= crate::binding::StageBindings::fit_every_stage(&layout, &self.limits);
        }
        let lend_charts = uniform_pressure
            && self
                .environment
                .is_some_and(crate::atmosphere::AtmospherePrepared::has_overlay);
        if fits || (products.reads_ground_band() != Some(true) && !lend_charts) {
            Some(products)
        } else {
            self.environment_products_impl(
                self.cloud,
                true,
                true,
                crate::atmosphere::products::GroundBand::Omitted,
                crate::atmosphere::overlay::ChartBindings::Storage,
            )
        }
    }

    /// Sun visibility at a mean water exit from the Sun-path scene's cascades and
    /// height layer. Its resources are in the executor's bound view group.
    #[must_use]
    pub fn sun_path_visibility_shader(&self) -> &'static str {
        self.point_sun_visibility_shader(self.sun_path.is_some())
    }

    /// The scene's lent direct-Sun visibility at a surface point for a late draw.
    /// Provides a point sample, a filtered receiver footprint and the path
    /// under water. All return one when disabled or the scene has no Sun shadows.
    #[must_use]
    pub fn point_sun_visibility_shader(&self, enabled: bool) -> &'static str {
        if enabled && self.shadow.is_some() {
            concat!(
                include_str!(concat!(env!("OUT_DIR"), "/air_shadow.wgsl")),
                crate::shaders::wgsl!("records/shadow_cascades.wgsl"),
                "@group(0) @binding(2) var<uniform> shadows: ShadowCascades;\n",
                "@group(0) @binding(3) var shadow_maps: texture_depth_2d_array;\n",
                crate::shaders::wgsl!("synthetic/forward/point_sun.wgsl"),
                crate::shaders::wgsl!("synthetic/forward/submerged_sun.wgsl"),
            )
        } else {
            "fn point_sun_visibility(_point: vec3<f32>) -> f32 { return 1.0; }\n\
             fn point_sun_visibility_footprint(_point: vec3<f32>) -> f32 { return 1.0; }\n\
             fn submerged_sun_visibility(_p: vec3<f32>, _exit: vec3<f32>, _dx: vec3<f32>, _dy: vec3<f32>) -> f32 { return 1.0; }"
        }
    }

    /// [`Self::shader_source`] with the scene's light as functions for a draw over the finished
    /// picture: `late_surface` for a mark on what the scene drew, and `late_ambient`, `late_sunlight`
    /// and `late_air` for what hangs before it. They need the view at group 0 and the light at group
    /// 1, as a [`AfterOpaqueKind::LitRender`] pass has them. `None` for a scene without an atmosphere.
    #[must_use]
    pub fn late_light_source(&self) -> Option<String> {
        self.environment?;
        Some(crate::synthetic::scene_source::late(
            self.shader_source,
            self.shadow.is_some(),
            self.sun_optical_depth,
        ))
    }

    /// Borrow Sun, sky, diffuse and aerial products for a volume pipeline.
    /// Reflection is excluded from the bind group. The shader's entry points
    /// may use the other lighting operations and the scene storage scale.
    #[must_use]
    pub fn environment_transport_products(&self) -> Option<crate::atmosphere::EnvironmentProducts> {
        self.environment_products_impl(
            None,
            false,
            false,
            crate::atmosphere::products::GroundBand::Omitted,
            crate::atmosphere::overlay::ChartBindings::Uniform,
        )
    }

    fn environment_products_impl(
        &self,
        cloud: Option<&crate::atmosphere::CloudPrepared>,
        reflection: bool,
        surface_sky: bool,
        ground_band: crate::atmosphere::products::GroundBand,
        charts: crate::atmosphere::overlay::ChartBindings,
    ) -> Option<crate::atmosphere::EnvironmentProducts> {
        self.environment.map(|environment| {
            crate::atmosphere::products::create(
                environment,
                self.device,
                self.directional,
                self.environment_light,
                self.exposure,
                crate::atmosphere::products::ProductSelection {
                    far_aerial: self.cloud.is_some(),
                    cloud,
                    reflection,
                    surface_sky,
                    ground_band,
                    charts,
                },
            )
        })
    }
}

/// The receiver pass replays opaque geometry against final forward depth.
#[derive(Clone, Copy)]
pub struct AmbientReceiverSurface {
    /// Fragment entry in the same shader source as the forward pass.
    pub fragment_entry: &'static str,
    /// Its only colour target stores a world position and validity.
    pub color_format: wgpu::TextureFormat,
    /// The forward depth format. Use Equal and disable depth writes.
    pub depth_format: wgpu::TextureFormat,
}

/// Pipeline inputs for the scene's depth-only Sun cascades.
#[derive(Clone, Copy)]
pub struct SceneShadowSurface<'a> {
    /// Group 0 contains the cascade's column-major world-to-clip matrix at binding 0.
    pub view_layout: &'a wgpu::BindGroupLayout,
    /// Reverse-Z depth format with the `Greater` comparison.
    pub depth_format: wgpu::TextureFormat,
    /// Give it to [`wgpu::PrimitiveState::unclipped_depth`]. A cascade measures depth only near
    /// its receivers, and a caster farther toward the Sun is held at the near end. A pipeline
    /// that cuts it there instead loses its shadow.
    pub unclipped_depth: bool,
}

/// Finite world-space bounds for the contribution's selected opaque casters.
#[derive(Clone, Copy)]
pub struct ShadowBounds {
    min: [f32; 3],
    max: [f32; 3],
}

impl ShadowBounds {
    /// Check a world-space axis-aligned box. Flat bounds are valid.
    #[must_use]
    pub fn new(min: [f32; 3], max: [f32; 3]) -> Option<Self> {
        (0..3)
            .all(|axis| min[axis].is_finite() && max[axis].is_finite() && min[axis] <= max[axis])
            .then_some(Self { min, max })
    }

    /// Its lowest corner and its highest.
    #[must_use]
    pub const fn corners(self) -> [[f32; 3]; 2] {
        [self.min, self.max]
    }

    /// Whether a lamp at the first three lanes, which reaches as far as the fourth, lights any of it.
    pub(crate) fn within_reach(self, [x, y, z, reach]: [f32; 4]) -> bool {
        let at = [x, y, z];
        let away: f32 = (0..3)
            .map(|axis| {
                let nearest = at[axis].clamp(self.min[axis], self.max[axis]);
                (nearest - at[axis]).powi(2)
            })
            .sum();
        away <= reach * reach
    }

    /// Smallest box containing both inputs.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self {
            min: std::array::from_fn(|axis| self.min[axis].min(other.min[axis])),
            max: std::array::from_fn(|axis| self.max[axis].max(other.max[axis])),
        }
    }

    /// Enlarge the box by a world-space displacement bound on either side.
    #[must_use]
    pub fn expanded(self, displacement: [f32; 3]) -> Option<Self> {
        if displacement.iter().any(|value| *value < 0.0) {
            return None;
        }
        Self::new(
            std::array::from_fn(|axis| self.min[axis] - displacement[axis]),
            std::array::from_fn(|axis| self.max[axis] + displacement[axis]),
        )
    }

    /// Conservatively test against a prepared WebGPU clip volume.
    #[must_use]
    pub fn overlaps_clip(self, view_proj: [[f32; 4]; 4]) -> bool {
        SecondaryShadowCascade::new(glam::Mat4::from_cols_array_2d(&view_proj)).overlaps(self)
    }

    pub(crate) fn depth_interval(self, axis: [f32; 3]) -> (f32, f32) {
        let mut min = 0.0;
        let mut max = 0.0;
        for (i, weight) in axis.into_iter().enumerate() {
            let a = weight * self.min[i];
            let b = weight * self.max[i];
            min += a.min(b);
            max += a.max(b);
        }
        (min, max)
    }
}

/// The fitted light volume of one main or secondary Sun pass.
#[derive(Clone, Copy)]
pub struct SecondaryShadowCascade {
    /// Identity of the matching layer at upload.
    pub key: SunLayerKey,
    planes: [glam::Vec4; 6],
    /// A face of the cube round a lamp, which has the key of the Sun's nearest cascade.
    lamp: Option<LampFace>,
    /// What can shade something the camera sees, for a map that no later picture reads.
    seen: Option<SunCasterVolume>,
}

impl SecondaryShadowCascade {
    pub(crate) fn new(matrix: glam::Mat4) -> Self {
        let [x, y, z, w] = std::array::from_fn(|row| matrix.row(row));
        Self {
            key: SunLayerKey::Height,
            planes: [w + x, w - x, w + y, w - y, z, w - z],
            lamp: None,
            seen: None,
        }
    }

    pub(crate) fn for_layer(matrix: glam::Mat4, key: SunLayerKey) -> Self {
        let mut layer = Self {
            key,
            ..Self::new(matrix)
        };
        // A caster above the range of a Sun map is held at its near end and still casts. Only the
        // near view under water stops there.
        if key != SunLayerKey::Refracted {
            layer.planes[5] = glam::Vec4::ZERO;
        }
        layer
    }

    /// The part of an orthographic volume between two corners of its clip space.
    pub(crate) fn within(mut self, [left, bottom, right, top]: [f32; 4]) -> Self {
        for (plane, inward) in self.planes.iter_mut().zip([left, -right, bottom, -top]) {
            plane.w -= 1.0 + inward;
        }
        self
    }

    /// Leave out the casters whose shadow the camera cannot see.
    pub(crate) fn seen_by(mut self, receivers: &SunCasterVolume) -> Self {
        self.seen = Some(*receivers);
        self
    }

    /// One face of the cube round a lamp that reaches `reach` metres.
    pub(crate) fn for_lamp(matrix: glam::Mat4, reach: f32, lamp: LampFace) -> Self {
        let mut face = Self {
            key: SunLayerKey::Cascade {
                slot: None,
                cascade: 0,
                sample: 0,
            },
            lamp: Some(lamp),
            ..Self::new(matrix)
        };
        // The projection has no far plane, and a lamp lights nothing past its reach.
        let ahead = matrix.row(3);
        face.planes[4] = glam::Vec4::new(-ahead.x, -ahead.y, -ahead.z, reach - ahead.w);
        face
    }

    /// Whether it is a face of the cube round a lamp, and no part of the Sun's shadows.
    #[must_use]
    pub fn round_a_lamp(&self) -> bool {
        self.lamp.is_some()
    }

    /// Whether the scene's rays shade this lamp already, so that only what is offered to no ray is
    /// to be drawn here ([`SceneContribution::casters_beyond_rays`]).
    #[must_use]
    pub fn beyond_rays(&self) -> bool {
        self.lamp.is_some_and(|lamp| lamp.beyond_rays)
    }

    /// Whether a part of somebody who carries a lamp, standing at `foot`, belongs to this lamp's carrier, whom
    /// the lamp shines through. Ask it only of what is carried, for a house may have its origin anywhere.
    #[must_use]
    pub fn carried_by(&self, foot: [f32; 3]) -> bool {
        self.lamp
            .and_then(|lamp| lamp.carrier)
            .is_some_and(|(lamp, carrier)| carrier.holds(lamp, foot))
    }

    /// World width of the cascade's narrower lateral clip axis. Meaningful for the orthographic
    /// fitted Sun layers, where a caster's size against this width sets its texel footprint.
    #[must_use]
    pub fn lateral_width_m(&self) -> f32 {
        let width = |plane: glam::Vec4| 2.0 / plane.truncate().length().max(f32::MIN_POSITIVE);
        width(self.planes[0]).min(width(self.planes[2]))
    }

    /// Conservatively test world bounds against the cascade's clip volume.
    /// Casters outside the camera frustum can still overlap this volume.
    #[must_use]
    pub fn overlaps(&self, bounds: ShadowBounds) -> bool {
        bounds.overlaps_planes(&self.planes) && self.seen.is_none_or(|seen| seen.overlaps(bounds))
    }
}

impl ShadowBounds {
    fn overlaps_planes(self, planes: &[glam::Vec4]) -> bool {
        let bounds = self;
        let magnitude = glam::Vec3::from_array(bounds.min)
            .abs()
            .max(glam::Vec3::from_array(bounds.max).abs());
        !planes.iter().any(|plane| {
            let (_, high) = bounds.depth_interval(plane.truncate().to_array());
            // Keep boxes at the clip boundary despite CPU/GPU rounding.
            let guard =
                16.0 * f32::EPSILON * (magnitude.dot(plane.truncate().abs()) + plane.w.abs() + 1.0);
            high + plane.w < -guard
        })
    }
}

/// What a face of the cube round a lamp is drawn for.
#[derive(Clone, Copy, Default)]
pub(crate) struct LampFace {
    pub(crate) beyond_rays: bool,
    /// Where the lamp is and whoever carries it.
    pub(crate) carrier: Option<([f32; 3], crate::synthetic::Carrier)>,
}

/// The lamps whose shadow maps this frame makes, each a place and a reach, so that a contribution
/// prepares what shades them though neither the camera nor the Sun sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LampsReached {
    lamps: [[f32; 4]; crate::synthetic::LAMP_MAPS],
    count: usize,
}

impl Default for LampsReached {
    fn default() -> Self {
        Self {
            lamps: [[0.0; 4]; crate::synthetic::LAMP_MAPS],
            count: 0,
        }
    }
}

impl LampsReached {
    pub(crate) fn new(lamps: impl Iterator<Item = [f32; 4]>) -> Self {
        let mut all = Self::default();
        for (place, lamp) in all.lamps.iter_mut().zip(lamps) {
            *place = lamp;
            all.count += 1;
        }
        all
    }

    /// Whether any of them reaches a box.
    #[must_use]
    pub fn reach(&self, bounds: ShadowBounds) -> bool {
        self.lamps[..self.count]
            .iter()
            .any(|&lamp| bounds.within_reach(lamp))
    }
}

/// Per-frame camera facts a contribution may need on the CPU (for example to cull).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContributionFrame {
    /// Source clock of this recording; captures are explicitly read-only.
    pub time: EffectTime,
    /// Resolved exposure side used by this frame's forward pass, also used to
    /// select [`crate::atmosphere::EnvironmentProducts::group`].
    pub exposure_side: usize,
    /// The atmosphere's sole sampled environment, absent for diagnostic and
    /// authored photometric lighting. Every callback receives the same sample.
    pub environment: Option<crate::atmosphere::EnvironmentFrame>,
    /// Column-major world-to-clip matrix of the frame being encoded. In 3D it
    /// uses jittered reverse-Z and the forward raster frustum, while motion uses
    /// the separately bound unjittered matrices. In 2D it is unjittered and maps
    /// world X and Y to the sprite view's output pixels.
    pub view_proj: [[f32; 4]; 4],
    /// The same world-to-clip projection without raster jitter.
    pub unjittered_view_proj: [[f32; 4]; 4],
    /// Main receiver influence before fitting caster depth, when Sun maps exist.
    pub sun_casters: Option<SunCasterVolume>,
    /// Main cascades, the shared height map and any refracted view at ordinary upload.
    pub sun_layers: SunLayers<
        {
            (crate::shader_constants::SUN_CASCADE_COUNT
                * crate::shader_constants::SUN_OUTLINE_SAMPLES
                + 2) as usize
        },
    >,
    /// The lamps whose shadows are made for this frame.
    pub lamps: LampsReached,
    /// Pixel extent rasterized into the top-left of the scene attachments.
    pub render_extent: [u32; 2],
    /// Dynamic byte offset of the packed main view selected for this recording.
    pub view_uniform_offset: u32,
    /// Declared world-space camera position, without matrix inversion. In 2D
    /// this is the view centre in X and Y, with Z zero. In 3D a secondary camera
    /// must copy coordinates 0 and 2 exactly to stand on this camera's vertical.
    pub camera: [f32; 3],
    /// Device generation of the encoder.
    pub generation: u64,
    /// The scene restarts view history this frame (camera cut, replacement or device change):
    /// no geometry may claim valid motion history.
    pub history_reset: bool,
}

/// Graph passes a contribution needs, fixed for its lifetime.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContributionPasses {
    /// Declare the `contribution upload` Copy pass.
    pub upload: bool,
    /// Declare the timed `contribution compute` pass.
    pub compute: bool,
}

/// A contribution's legacy drawing requirement, before its graph is prepared.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SceneDrawStage {
    /// Draw into the Sun's shadow cascades.
    Shadow,
    /// Draw into the forward opaque pass.
    Opaque,
}

/// Preparation context for an upload/simulate contribution in a 2D scene.
pub struct SpriteContributionSurface<'a> {
    /// Device site, capabilities, limits and generation for this scene.
    pub capabilities: &'a crate::capabilities::DeviceCapabilities,
    /// The scene's queue. Contributions may stage writes and never submit.
    pub queue: &'a wgpu::Queue,
}

/// An engine module drawing into the prepared scene. See the module documentation.
///
/// [`Self::passes`], [`Self::rebuild`] and [`Self::encode_upload`] are required. The other hooks
/// have default bodies that do nothing, so an implementation writes only the hooks it uses. Two
/// rules follow from those defaults:
///
/// - A wrapper that stands in front of other contributions, such as [`SceneContributions`], must
///   forward every hook, the defaulted ones included: a hook it leaves to its default never
///   reaches the contributions behind it, and nothing at compile time says so.
/// - [`Self::encode_compute`] is called only in a frame where [`Self::computes`] returned true,
///   and [`Self::submitted`] is where the work [`Self::encode_upload`] staged is committed.
pub trait SceneContribution: wgpu::WasmNotSend + std::any::Any {
    /// What a tool calls this effect when it has to name one: its type, without what it is generic
    /// over.
    fn name(&self) -> &'static str {
        let whole = std::any::type_name::<Self>();
        whole.split_once('<').map_or(whole, |(name, _)| name)
    }

    /// Whether this member can prepare beside its accepted state, which stays on screen if the new
    /// scene fails. A member that cannot is prepared again in place, after the scene is replaced.
    /// Both draw with rays.
    #[cfg(not(target_arch = "wasm32"))]
    fn supports_candidate_preparation(&self) -> bool {
        false
    }

    /// Create a traced or Maps candidate using the declared secondary view slots.
    /// Until installation, writes must be confined to resources owned by the candidate.
    ///
    /// # Errors
    /// Returns a preparation fault or the default refusal for a legacy member.
    #[cfg(not(target_arch = "wasm32"))]
    fn prepare_candidate(
        &self,
        _surface: &SceneSurface<'_>,
    ) -> Result<ContributionCandidate, crate::runtime::FrameError> {
        Err(crate::runtime::FrameError::InvalidState(
            "contribution does not support candidate preparation",
        ))
    }

    /// Legacy drawing stages this contribution needs. Pure upload/simulate
    /// contributions declare an empty list and implement [Self::rebuild_2d].
    fn draw_stages(&self) -> Vec<SceneDrawStage> {
        vec![SceneDrawStage::Opaque]
    }

    /// Name a configured input that the contribution must refuse in a 2D scene.
    fn sprite_stage_refusal(&self) -> Option<String> {
        None
    }

    /// Prepare generation-bound upload/simulate resources for a sprite scene.
    /// # Errors
    /// Refuses a contribution that cannot prepare with the supplied capabilities.
    fn rebuild_2d(
        &mut self,
        _surface: &SpriteContributionSurface<'_>,
    ) -> Result<(), crate::runtime::FrameError> {
        Err(crate::runtime::FrameError::Render(
            crate::error::RenderError::UnsupportedSpriteContribution,
        ))
    }

    /// Whether this contribution asks the scene to prepare radiance at a hit.
    ///
    /// When admitted, [`SceneSurface::ray_hit_radiance`] returns the layout and
    /// WGSL library (paired at group 0 with
    /// [`SceneSurface::environment_products_with_cloud`] or
    /// [`SceneSurface::environment_products_for_receiver`]), and after-opaque
    /// passes read the current frame's bind group from
    /// [`HitRadianceProducts::group`]. Where rays cannot run, the request
    /// resolves to off and this contribution is still prepared without it.
    fn requests_ray_hit_radiance(&self) -> bool {
        false
    }

    /// Offer every opaque placement this contribution holds for this recording,
    /// including off-camera placements and geometry outside all shadow passes.
    /// Called only with one of the scene's two ray demands, after staged uploads and
    /// before the scene structure is built. Offer the same mesh and transform the frame
    /// draws, including a tentative publication switch, in stable placement order.
    /// The mesh must belong to this device generation and have a build recorded
    /// by this point. Metal does not hold the scene structure back for a build of the same
    /// submission, so a mesh that must count in its first picture is offered when its build
    /// is done. The default offers no instances.
    fn ray_instances(&self, _instances: &mut RayInstances<'_>) {}

    /// Whether this contribution needs replacement resources before rendering at this capacity.
    /// The default reuses size-independent resources across scene resizes.
    fn needs_render_capacity(&self, _extent: [u32; 2]) -> bool {
        false
    }

    /// Opt opaque geometry into secondary views. The default receives no
    /// pipeline surfaces and records no extra upload, caster or opaque draw.
    fn secondary_views_enabled(&self) -> bool {
        false
    }
    /// Camera inputs after all ordinary uploads have asked for their slots.
    /// Stage per-view culling here; run it in the existing contribution compute
    /// callback. The list is empty when every slot is idle.
    fn encode_secondary_upload(
        &mut self,
        _encoder: &mut wgpu::CommandEncoder,
        _frame: &ContributionFrame,
        _views: &[SecondaryViewFrame],
    ) {
    }
    /// Draw opaque geometry with the view's groups 0 and 1 already bound.
    /// Build pipelines from the corresponding prepared secondary surface.
    fn draw_secondary(&self, _index: usize, _pass: &mut wgpu::RenderPass<'_>) {}
    /// Draw this view's Sun casters with its caster view at group 0 and the
    /// scene's instance/history group 1 bound. Only opted-in producers run.
    fn draw_secondary_shadow(
        &self,
        _index: usize,
        _cascade: &SecondaryShadowCascade,
        _pass: &mut wgpu::RenderPass<'_>,
    ) {
    }
    /// Fixed slot declarations for this contribution. These are admitted and
    /// prepared before `rebuild`; their handles are on `SceneSurface`.
    /// Returning no slots retains the original shaders, resources and graph.
    fn secondary_view_slots(&self) -> Vec<SecondaryViewSlot> {
        Vec::new()
    }

    /// Snapshot the inputs for rebinding owned secondary views on a preparation
    /// thread. Only slot owners need a job. The old bindings stay live until
    /// the host publishes the candidate on the render owner.
    /// # Errors
    /// Refuses a contribution that owns slots but cannot prepare replacements.
    #[cfg(not(target_arch = "wasm32"))]
    fn secondary_resize_job(
        &self,
    ) -> Result<Option<SecondaryResizeJob>, crate::runtime::FrameError> {
        if self.secondary_view_slots().is_empty() {
            Ok(None)
        } else {
            Err(crate::runtime::FrameError::InvalidState(
                "contribution has no detached secondary view preparation",
            ))
        }
    }
    /// Snapshot the extent-dependent resources to replace on the worker.
    /// # Errors
    /// Refuses a resize that cannot be prepared without touching live state.
    #[cfg(not(target_arch = "wasm32"))]
    fn extent_resize_job(
        &self,
        extent: [u32; 2],
        resize_secondary: bool,
    ) -> Result<Option<ExtentResizeJob>, crate::runtime::FrameError> {
        if self.needs_render_capacity(extent) {
            return Err(crate::runtime::FrameError::InvalidState(
                "contribution has no detached render capacity preparation",
            ));
        }
        if !resize_secondary {
            return Ok(None);
        }
        Ok(self.secondary_resize_job()?.map(|job| {
            let resize: ExtentResizeJob =
                Box::new(move |views| job(views.expect("replacement secondary views")));
            resize
        }))
    }

    /// Whether a late compute, skippable render or pre-tone pass runs, asked after upload.
    fn after_opaque_runs(&self, _index: usize, _frame: &ContributionFrame) -> bool {
        true
    }
    /// Record a declared late compute pass. The renderer binds the view at group 0 and
    /// requested scene inputs at group 1. Owned outputs and history sides are prebound by
    /// the effect; mark a history produced only after recording its whole-output writer.
    fn encode_after_opaque(
        &mut self,
        _index: usize,
        _pass: &mut wgpu::ComputePass<'_>,
        _frame: &ContributionFrame,
    ) {
    }
    /// Record copies from a late compute pass into effect-owned readback buffers.
    /// Called only for a recorded pass, on its tentative encoder after the compute pass ends.
    fn encode_after_opaque_readback(&mut self, _index: usize, _encoder: &mut wgpu::CommandEncoder) {
    }
    /// Runtime controls available to a caller without effect-specific knowledge.
    fn quality_knobs(&self) -> Vec<QualityKnob> {
        Vec::new()
    }
    /// Stage a named control for the next frame boundary.
    /// # Errors
    /// Refuses unknown names and values outside the declared range.
    fn set_quality_knob(&mut self, name: &str, _value: u32) -> Result<(), QualityError> {
        Err(QualityError::UnknownKnob { name: name.into() })
    }
    /// Apply staged values before frame preparation. Effects reset their own state here.
    /// A view-history result also asks the host to invalidate reconstruction.
    fn commit_quality_knobs(&mut self) -> QualityInvalidation {
        QualityInvalidation::None
    }
    /// Whether the contribution asks to be re-prepared before the next frame, because what it
    /// declares has changed, as a quality preset does. The host re-prepares it along the path
    /// a visual republication takes and resets reconstruction history.
    fn wants_reprepare(&self) -> bool {
        false
    }
    /// Commit pending presentation choices before the host reads view declarations.
    /// A registered Sun-path producer can enable or disable its field here. The host
    /// prepares the matching lighting layout before rebuilding members.
    fn stage_reprepare(&mut self, _sun_path: Option<&mut crate::sun_path::SunPathProvider>) {}
    /// Poll dependencies that must be restored before the first view after a live
    /// re-preparation. Returning false holds the previous picture, never the world.
    fn reprepare_ready(&mut self) -> bool {
        true
    }
    /// Draw a declared late pass. The renderer binds the view at group 0 and requested
    /// inputs at group 1. Scene composition writes linear colour, unjittered pixel
    /// motion (previous minus current), and reactive coverage. Invalid motion is
    /// `(65504, 65504)`. A pre-tone diagnostic writes only resolved linear colour.
    fn draw_after_opaque(
        &self,
        _index: usize,
        _pass: &mut wgpu::RenderPass<'_>,
        _frame: &ContributionFrame,
    ) {
    }
    /// Real resources and named simulate passes, prepared before the first frame.
    fn effect_graph(&self) -> EffectGraph {
        EffectGraph::default()
    }

    /// Whether this tick pass holds unexpired posts and has capacity to record them.
    fn tick_has_work(&self, _index: usize) -> bool {
        false
    }

    /// Stage the posts for this recording only. Leave them queued until submission.
    fn encode_tick_upload(
        &mut self,
        _index: usize,
        _encoder: &mut wgpu::CommandEncoder,
        _tick_duration: std::time::Duration,
    ) {
    }

    /// Record compute for the staged posts, reading only committed frame state.
    fn encode_tick(&mut self, _index: usize, _pass: &mut wgpu::ComputePass<'_>) {}

    /// Record the staged posts' result copies into the effect's own readbacks.
    fn encode_tick_readback(&mut self, _index: usize, _encoder: &mut wgpu::CommandEncoder) {}

    /// Commit the listed passes' posts and start their asynchronous maps.
    /// Rebuild must invalidate pending results from a replaced device generation.
    fn tick_submitted(&mut self, _passes: &[usize]) {}

    /// Whether a named simulate pass records work, asked after upload.
    fn effect_runs(&self, _index: usize, _frame: &ContributionFrame) -> bool {
        true
    }

    /// Record a named simulate pass. Pipelines and both history bindings already exist.
    fn encode_effect(
        &mut self,
        _index: usize,
        _pass: &mut wgpu::ComputePass<'_>,
        _frame: &ContributionFrame,
    ) {
    }

    /// Return the colour view and clear value prepared for a simulate draw.
    fn effect_draw_target(&self, _index: usize) -> Option<&EffectDrawTarget> {
        None
    }

    /// Record a simulate draw in the executor's open pass. Use [Self::submitted] to commit state.
    fn draw_effect(
        &mut self,
        _index: usize,
        _pass: &mut wgpu::RenderPass<'_>,
        _frame: &ContributionFrame,
    ) {
    }

    /// Record copies of a named simulate compute pass into its own readback buffers.
    /// Called only for a recorded pass, on the same tentative encoder.
    fn encode_effect_readback(&mut self, _index: usize, _encoder: &mut wgpu::CommandEncoder) {}

    /// The graph passes this contribution records into; constant for its lifetime.
    fn passes(&self) -> ContributionPasses;

    /// (Re)create generation-bound pipelines and resources for `surface`.
    /// Effects keep their epoch and state on a same-generation rebuild when their own descriptors
    /// are unchanged; device replacement starts a fresh epoch.
    ///
    /// # Errors
    /// A description of why this contribution cannot draw into the surface; the host then
    /// detaches it and leaves the scene unchanged.
    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), crate::runtime::FrameError>;

    /// Prepare resources during explicit host attachment, retaining a classified failure
    /// when the contribution can distinguish scene input from GPU preparation.
    /// # Errors
    /// Refuses a contribution that cannot draw into the current scene.
    fn rebuild_for_attachment(
        &mut self,
        surface: &SceneSurface<'_>,
    ) -> Result<(), crate::runtime::FrameError> {
        self.rebuild(surface)
    }

    /// Record tentative bounded copies in the `contribution upload` pass.
    fn encode_upload(&mut self, encoder: &mut wgpu::CommandEncoder, frame: &ContributionFrame);

    /// Whether [`Self::encode_compute`] records any dispatch this frame (asked after
    /// [`Self::encode_upload`]). When false the timed pass is not begun, so the frame reports no
    /// contribution time instead of an empty pass some backends leave without timestamps.
    /// The default records no dispatch.
    fn computes(&self, _frame: &ContributionFrame) -> bool {
        false
    }

    /// Record work in the timed `contribution compute` pass, after this frame's upload. Called
    /// only when [`Self::computes`] returned true this frame. The default records nothing.
    fn encode_compute(&mut self, _pass: &mut wgpu::ComputePass<'_>, _frame: &ContributionFrame) {}

    /// Record copies that must follow this frame's compute (for example a counter readback);
    /// still before forward and still tentative. The default records nothing.
    fn encode_after_compute(&mut self, _encoder: &mut wgpu::CommandEncoder) {}

    /// Draw at the end of the forward pass. Groups 0, 1 and 3 are the scene's. The default
    /// draws nothing.
    fn draw(&self, _pass: &mut wgpu::RenderPass<'_>) {}

    /// Whether this contribution supports the four-target forward identity draw.
    ///
    /// A contribution declaring no [`SceneDrawStage::Opaque`] draws needs no identity variant
    /// and returns `true` by default. An opaque contribution defaults to unsupported (`false`)
    /// until it opts in and prepares a four-target pipeline from [`SceneSurface::forward_identity`].
    fn supports_forward_identity(&self) -> bool {
        !self.draw_stages().contains(&SceneDrawStage::Opaque)
    }

    /// Report the codes needed by this contribution for the selected main view's
    /// forward identity draw, pushing one entry per participating opaque contributor
    /// in draw order. Non-opaque contributors push nothing.
    fn collect_forward_identity_demands(
        &self,
        _frame: &ContributionFrame,
        _demands: &mut Vec<ForwardIdentityDemand>,
    ) {
    }

    /// Receive the disjoint code ranges assigned for this frame's forward identity draw,
    /// consuming from the front of `grants` in the same order as
    /// [`Self::collect_forward_identity_demands`]. Non-participating contributors consume nothing.
    ///
    /// # Errors
    /// Returns [`ForwardObservationRefusal::InvalidCodeGrant`] if the grant slice does not
    /// match this contribution's demand or contains an invalid code range.
    fn apply_forward_identity_grants(
        &mut self,
        _grants: &mut &[ForwardIdentityGrant],
    ) -> Result<(), ForwardObservationRefusal> {
        Ok(())
    }

    /// Clear any tentative per-frame identity code grant before an ordinary draw or after refusal.
    fn clear_forward_identity_grants(&mut self) {}

    /// Draw the forward pass's things again for a [pick](crate::pick), each on its own.
    ///
    /// The scene's groups 0, 1 and 3 are bound as for [`Self::draw`], and everything still holds the
    /// frame that was just submitted. The default gives the whole contribution as one thing.
    fn draw_picked(&self, picked: &mut crate::pick::PickPass<'_, '_>) {
        if self.draw_stages().contains(&SceneDrawStage::Opaque) {
            let system = system_of(
                &self.pass_owners(crate::timing::ContributedPass::Opaque),
                self.name(),
            );
            picked.thing(crate::pick::Thing::System(system), |pass| self.draw(pass));
        }
    }

    /// The things that one after-opaque pass draws and that a [pick](crate::pick) at `view` may
    /// find, in the order they are drawn. The default gives the pass as one thing.
    fn late_things(
        &self,
        index: usize,
        _view: &crate::pick::PickView,
        _frame: &ContributionFrame,
    ) -> Vec<crate::pick::Thing> {
        let owners = self.pass_owners(crate::timing::ContributedPass::AfterOpaque(index));
        vec![crate::pick::Thing::System(system_of(&owners, self.name()))]
    }

    /// Draw one of [`Self::late_things`] alone, as [`Self::draw_after_opaque`] draws them all.
    fn draw_late_thing(
        &self,
        index: usize,
        _thing: &crate::pick::Thing,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &ContributionFrame,
    ) {
        self.draw_after_opaque(index, pass, frame);
    }

    /// The box in the world that one of this contribution's pieces fills, in the last frame.
    fn thing_bounds(&self, _thing: &crate::pick::Thing) -> Option<ShadowBounds> {
        None
    }

    /// Draw opaque geometry into the four-target forward identity continuation pass.
    ///
    /// Groups 0, 1 and 3 are the scene's, matching [`Self::draw`]. Called once in place of
    /// [`Self::draw`] on an admitted identity frame.
    fn draw_with_identity(&self, _pass: &mut wgpu::RenderPass<'_>) {}

    /// Replay the same opaque draws in the optional ambient receiver pass.
    /// Forward-only or translucent contributions may leave this empty.
    fn draw_ambient_receivers(&self, _pass: &mut wgpu::RenderPass<'_>) {}

    /// Bounds of the opaque casters selected by this frame's upload recording.
    /// The selection must stay fixed through both cascade draws and forward.
    fn shadow_bounds(&self) -> Option<ShadowBounds> {
        None
    }

    /// Say which casters do not stand where the last [submitted](Self::submitted) picture drew
    /// them. Asked once for each recording, after its uploads.
    ///
    /// The Sun's maps are kept between pictures and drawn again only where a caster moved, so a
    /// contribution that answers this pays for its shadows only while something in it moves. The
    /// default says that anything may have moved, which draws every map whole in every picture.
    ///
    /// A capture draws every map whole, and so does the picture after it, whatever is said here. So a
    /// contribution may commit its casters in every [`Self::submitted`], or only in one that
    /// advanced the history.
    fn caster_changes(&self, changes: &mut CasterChanges) {
        if self.shadow_bounds().is_some() {
            changes.everything();
        }
    }

    /// Append the selected casters to a cascade pass with its view bound at group 0.
    fn draw_shadow(&self, _pass: &mut wgpu::RenderPass<'_>) {}

    /// Append main casters for this exact fitted Sun layer. Legacy casters
    /// keep the existing callback unless they opt into CPU layer culling.
    fn draw_main_shadow(&self, _cascade: &SecondaryShadowCascade, pass: &mut wgpu::RenderPass<'_>) {
        self.draw_shadow(pass);
    }

    /// The boxes of this frame's casters that it draws round a lamp and offers to no ray: people,
    /// cloth, a tree in the wind. Where the scene's rays shade its lamps, faces are drawn only round
    /// those that reach one of these.
    fn casters_beyond_rays(&self, _boxes: &mut Vec<ShadowBounds>) {}

    /// Append the casters one face of the cube round a lamp may see, with its view bound at
    /// group 0. Draw with pipelines made for [`SceneSurface::lamp_shadow`]: the view is a
    /// perspective, and `face` bounds what it sees. A device that traces no rays asks for some
    /// forty faces a picture. One that does asks only round a lamp that reaches a
    /// [caster no ray meets](Self::casters_beyond_rays), and then for those alone
    /// ([`SecondaryShadowCascade::beyond_rays`]). A contribution that leaves this empty lets the
    /// lamps shine through what it draws there.
    fn draw_lamp_shadow(&self, _face: &SecondaryShadowCascade, _pass: &mut wgpu::RenderPass<'_>) {}

    /// Whether the last [`Self::draw_main_shadow`] call encoded any draw. A Sun layer
    /// that received no draw is timed as cleared: tile-based GPUs write no valid
    /// timestamps for a pass without draws. The default assumes a contribution
    /// with caster bounds draws into every layer; one that culls per layer in
    /// [`Self::draw_main_shadow`] reports what it actually drew.
    fn main_shadow_drew(&self) -> bool {
        self.shadow_bounds().is_some()
    }

    /// The systems whose work `pass` records. The default is unknown, so a
    /// contribution that does not name its systems is charged to unassigned time
    /// rather than guessed from a pass label or timing bucket.
    fn pass_owners(&self, _pass: crate::timing::ContributedPass) -> crate::timing::PassOwners {
        crate::timing::PassOwners::unknown()
    }

    /// The encoder holding this frame's recording was submitted: commit it. `history_advanced`
    /// is false for a capture, which renders without making itself the scene's previous frame.
    /// This is where a contribution commits what [`Self::encode_upload`] staged; the default
    /// has nothing to commit.
    fn submitted(&mut self, _history_advanced: bool) {}

    /// GPU memory this contribution holds, under the name of what it draws, for a tool that asks
    /// where memory went. The default says that it keeps no account, under the names its passes
    /// have in [`Self::pass_owners`], or else its type's.
    fn memory(&self) -> Vec<crate::memory::MemoryHeld> {
        let named = self.pass_owners(crate::timing::ContributedPass::Upload);
        let owner = if named.systems().is_empty() {
            let whole = std::any::type_name::<Self>();
            let plain = whole.split('<').next().unwrap_or(whole);
            plain.rsplit("::").next().unwrap_or(plain).to_owned()
        } else {
            named.systems().join(", ")
        };
        vec![crate::memory::MemoryHeld::unknown(
            owner,
            "this part of the scene keeps no account of its memory",
        )]
    }
}

pub(crate) struct ContributedHit {
    pub(crate) color: [f32; 3],
    pub(crate) normals: Option<RayNormals>,
    pub(crate) motion: RayMotion,
}

pub(crate) struct ContributedShape {
    pub(crate) shape: RayShape,
    pub(crate) transform: [f32; 12],
    pub(crate) mask: u8,
    pub(crate) color: [f32; 3],
    pub(crate) motion: RayMotion,
}

/// Receives opaque placements for the rays of the current scene.
///
/// A scene is traced by hardware or by a shader, as [`SceneSurface::ray_demand`] and
/// [`SceneSurface::ray_shape_demand`] say. What is offered for the other of the two is ignored.
pub struct RayInstances<'a>(pub(crate) RayReceiver<'a>);

pub(crate) enum RayReceiver<'a> {
    Structure(StructureInstances<'a>),
    Shapes(&'a mut Vec<ContributedShape>),
}

pub(crate) struct StructureInstances<'a> {
    pub(crate) entries: &'a mut Vec<Option<wgpu::TlasInstance>>,
    pub(crate) hit_entries: Option<&'a mut Vec<ContributedHit>>,
    pub(crate) next_identity: u32,
    /// What lamps are carried by, by identity, with its place.
    pub(crate) carried: Vec<(u32, [f32; 3])>,
    pub(crate) limit: usize,
    pub(crate) overflowed: bool,
}

impl RayInstances<'_> {
    /// Offer one placement of `mesh` using its row-major affine world transform.
    /// Bit 0 enables shadow casting and bit 1 enables ambient light occlusion.
    /// Set both for ordinary opaque geometry, regardless of enabled light effects.
    /// In a scene with radiance at a hit enabled, this marks the instance reflected
    /// (bit 2) with the default mid-grey reflection colour.
    pub fn offer(&mut self, mesh: &wgpu::Blas, transform: [f32; 12], mask: u8) {
        let reflected_mask = match &self.0 {
            RayReceiver::Structure(structure) if structure.hit_entries.is_some() => {
                (mask & 0b11) | RAY_MASK_REFLECTED
            }
            _ => mask & 0b11,
        };
        self.offer_reflected(mesh, [transform; 2], reflected_mask, None, None);
    }

    /// Offer one placement with explicit reflection mask (bit 2), [`RAY_OF_CARRIER`], linear reflection
    /// colour (mid-grey when `None`) and object-space triangle normals for radiance at a hit.
    /// The second transform is where it stood in the last picture. What passes by too fast then leaves
    /// no light behind, and where a door goes the light follows it sooner.
    ///
    /// In a scene without radiance at a hit, bit 2, `reflection_colour`, `normals` and where it stood
    /// are ignored so non-reflection scenes remain unchanged.
    pub fn offer_reflected(
        &mut self,
        mesh: &wgpu::Blas,
        [transform, before]: [[f32; 12]; 2],
        mask: u8,
        reflection_colour: Option<[f32; 3]>,
        normals: Option<&RayNormals>,
    ) {
        let RayReceiver::Structure(structure) = &mut self.0 else {
            return;
        };
        if structure.entries.len() == structure.limit {
            structure.overflowed = true;
            return;
        }
        let effective_mask = if let Some(hits) = &mut structure.hit_entries {
            hits.push(ContributedHit {
                color: reflection_colour.unwrap_or(DEFAULT_REFLECTION_COLOUR),
                normals: normals.cloned(),
                motion: RayMotion::between(&before, &transform),
            });
            mask & RAY_MASK_OPAQUE
        } else {
            mask & 0b11
        };
        structure.entries.push(Some(wgpu::TlasInstance::new(
            mesh,
            transform,
            structure.next_identity,
            effective_mask,
        )));
        if mask & RAY_OF_CARRIER != 0 {
            let foot = [3, 7, 11].map(|row| transform[row]);
            structure.carried.push((structure.next_identity, foot));
        }
        structure.next_identity += 1;
    }

    /// Offer one placement of a mesh for a shader to trace, by its row-major affine world
    /// transforms, with the masks and the reflection colour of [`Self::offer_reflected`].
    pub fn offer_shape(
        &mut self,
        shape: &RayShape,
        [transform, before]: [[f32; 12]; 2],
        mask: u8,
        reflection_colour: Option<[f32; 3]>,
    ) {
        if let RayReceiver::Shapes(shapes) = &mut self.0 {
            shapes.push(ContributedShape {
                shape: shape.clone(),
                transform,
                mask: mask & RAY_MASK_OPAQUE,
                color: reflection_colour.unwrap_or(DEFAULT_REFLECTION_COLOUR),
                motion: RayMotion::between(&before, &transform),
            });
        }
    }
}

/// Pieces of a prepared scene that a [`SceneSurface`] lends out.
pub(crate) struct SurfaceParts {
    pub(crate) shader_source: String,
    pub(crate) dry_shader_source: Option<String>,
    pub(crate) pipeline_layout: crate::runtime::PipelineInput<wgpu::PipelineLayout>,
    pub(crate) light_layout: crate::runtime::PipelineInput<wgpu::BindGroupLayout>,
    pub(crate) material_layout: crate::runtime::PipelineInput<wgpu::BindGroupLayout>,
    pub(crate) fragment_entry: &'static str,
}

/// What a tool calls the system behind a pass: its first owner, or the module that draws it.
fn system_of(owners: &crate::timing::PassOwners, name: &str) -> std::sync::Arc<str> {
    let module = name.split("::").next().unwrap_or(name);
    owners
        .systems()
        .first()
        .cloned()
        .unwrap_or_else(|| module.split('_').collect::<Vec<_>>().join("-").into())
}

#[cfg(test)]
mod cascade_tests {
    use super::SecondaryShadowCascade;

    #[test]
    fn lateral_width_reads_the_narrower_orthographic_axis() {
        // Orthographic light: lateral half-widths 40 m and 15 m, turned off the world axes.
        let scale = glam::Mat4::from_scale(glam::Vec3::new(1.0 / 40.0, 1.0 / 15.0, 1.0 / 500.0));
        let turn =
            glam::Mat4::from_quat(glam::Quat::from_euler(glam::EulerRot::XYZ, 1.1, 0.4, 0.2));
        let light = scale * turn * glam::Mat4::from_translation(glam::Vec3::new(3.0, -90.0, 7.0));
        let width = SecondaryShadowCascade::new(light).lateral_width_m();
        assert!((width - 30.0).abs() < 1e-3, "{width}");
    }
}
