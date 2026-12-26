use crate::ground::{GroundConfig, GroundGpu};
use crate::{
    Error, ShapesConfig, ShapesReport, SunPath, SunProfile, WeatherMap, WeatherProfile,
    WeatherVolumeProfile, shapes::Shapes,
};
use std::sync::{Arc, Mutex};
use thrum_cloud_model::{Field, HeapedForm, Profile, State, Type};
use thrum_render::{
    atmosphere::SunOpticalDepth,
    contribution::{
        ContributionFrame, ContributionPasses, EffectGraph, QualityError, QualityInvalidation,
        QualityKnob, QualitySettings, SceneContribution, SceneSurface,
    },
    runtime::FrameError,
};

mod attribution;
pub(crate) use attribution::{CostArm, MarchArm};
pub(crate) mod graph;
#[cfg(target_arch = "wasm32")]
mod observation;
mod preparation;
mod quality;
#[cfg(target_arch = "wasm32")]
pub use observation::{CloudSubmission, VolumeSubmission};
#[cfg(test)]
mod tests;

pub(crate) fn frame_prepare_error(error: &Error) -> FrameError {
    match error {
        Error::DeviceLimit(_) => FrameError::ContributionDeviceLimit(error.to_string()),
        Error::Model(_) | Error::Unsupported(_) | Error::Disagrees(_) => {
            FrameError::Scene(error.to_string())
        }
        Error::InputUnavailable => FrameError::InvalidState("cloud mailbox unavailable"),
    }
}

/// Immutable configuration for the Weather and Shade capabilities alone.
#[derive(Clone, Debug)]
pub struct ShadeConfig {
    /// Weather lattice seed.
    pub seed: u32,
    /// Structural weather constants.
    pub model: Profile,
    /// Game-owned type rows, copied once at preparation.
    pub types: Vec<Type>,
    /// Weather-map resolution and age bound.
    pub weather: WeatherProfile,
    /// Weather-volume levels and key interval.
    pub volume: WeatherVolumeProfile,
    /// Sun-ray levels, ground field and cadence bounds.
    pub sun: SunProfile,
}

/// A mailbox for the immutable state of the publication selected for rendering.
/// Publishing here never steps the world or owns a second weather authority.
#[derive(Clone, Default)]
pub struct WeatherInput(Arc<Mutex<Mailbox>>, WeatherPublisher);

/// CPU-only publication handle that stays with the world's fixed-tick owner.
#[derive(Clone, Default)]
pub struct WeatherPublisher(Arc<Mutex<PublishedWeather>>);

#[derive(Clone, Default)]
struct PublishedWeather {
    state: Option<Arc<State>>,
    surface: Option<Arc<thrum_cloud_model::Surface>>,
}

impl WeatherPublisher {
    /// Read the clear-air aerosol of the last published weather. The
    /// atmosphere supplies the gas extinction at 550 nm, in inverse metres.
    /// Returns none before publication or for an incompatible gas profile.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded by the committed range and slope"
    )]
    pub fn aerosol(&self, gas: f64) -> Option<thrum_render::atmosphere::Aerosol> {
        let publication = self.0.lock().ok()?;
        let air = publication.state.as_ref()?.ground();
        let extinction = thrum_cloud_model::aerosol_extinction(air.visual_range(), gas).ok()?;
        thrum_render::atmosphere::Aerosol::new(extinction as f32, air.angstrom_exponent() as f32)
            .ok()
    }

    /// Publish the weather from one committed tick.
    /// # Errors
    /// Refuses an unavailable mailbox.
    pub fn publish(&self, state: Arc<State>) -> Result<(), Error> {
        self.0.lock().map_err(|_| Error::InputUnavailable)?.state = Some(state);
        Ok(())
    }

    /// Publish surface values when the game changes a water level. The grid
    /// must keep the origin, extent and spacing used to prepare Ground.
    /// # Errors
    /// Refuses an unavailable mailbox or a change to a published lattice.
    pub fn publish_surface(&self, surface: Arc<thrum_cloud_model::Surface>) -> Result<(), Error> {
        let mut weather = self.0.lock().map_err(|_| Error::InputUnavailable)?;
        if weather
            .surface
            .as_ref()
            .is_some_and(|current| current.grid() != surface.grid())
        {
            return Err(Error::Unsupported("cloud surface field lattice changed"));
        }
        weather.surface = Some(surface);
        Ok(())
    }
}

/// Read-only handles to the most recently submitted weather-volume reader.
#[derive(Clone, Debug)]
pub struct WeatherVolumeReadback {
    /// The packed profiles read by the shared density shader.
    pub profiles: wgpu::Buffer,
    /// Reader parameters holding the level windows and key weights.
    pub view: wgpu::Buffer,
    /// Air-frame origin to subtract from the horizontal probe coordinates.
    pub anchor: [f64; 2],
    /// Shown tick and the keys and weight shared by both sides of every part face.
    pub keys: Option<(u64, crate::WeatherVolumeKeys)>,
}

/// What distant heaped density cost and read across the submitted frames.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeapedRecord {
    /// Whether the latest submitted frame walked the formation index.
    pub walks: bool,
    /// Submitted frames that read the sparse coarse levels.
    pub sparse_frames: u64,
    /// Submitted frames that walked the formation index.
    pub walk_frames: u64,
    /// Weather volume fill words dispatched, summed over submitted frames.
    pub fill_words: u64,
    /// The largest fill word count in one frame.
    pub fill_words_peak: u64,
    /// Coarse bricks filled, summed over submitted frames.
    pub bricks_filled: u64,
    /// The most coarse bricks filled in one frame.
    pub bricks_filled_peak: u32,
    /// The most bricks any frame left missing.
    pub missing_peak: u32,
    /// Residency of the latest submitted frame, when coarse levels exist.
    pub coarse: Option<crate::CoarseRecord>,
}

#[derive(Default)]
struct Mailbox {
    heaped: HeapedRecord,
    light: Option<crate::LightRecord>,
    field_overlay: crate::FieldOverlay,
    ground: Option<(wgpu::Texture, wgpu::Buffer)>,
    condensate: Option<crate::GroundProducts>,
    weather_columns: Option<wgpu::Texture>,
    weather_volume: Option<WeatherVolumeReadback>,
    resources: Vec<(String, u64)>,
    shape_resources: Vec<(String, u64)>,
    sky: Option<crate::SkyProducts>,
    front: Option<crate::FrontReport>,
    shapes: Option<ShapesReport>,
    placed_map: Option<(wgpu::Texture, [f64; 2], Arc<State>)>,
    cost_work: Option<[(&'static str, u64); 7]>,
    #[cfg(target_arch = "wasm32")]
    observation: observation::Observation,
}

impl WeatherInput {
    /// Select an internal field to display, independent of the weather publication.
    /// # Errors
    /// Refuses an unavailable mailbox.
    pub fn set_field_overlay(&self, overlay: crate::FieldOverlay) -> Result<(), Error> {
        self.0
            .lock()
            .map_err(|_| Error::InputUnavailable)?
            .field_overlay = overlay;
        Ok(())
    }

    /// Resolved settings and cost inputs for the last submitted convective line.
    pub fn front_report(&self) -> Option<crate::FrontReport> {
        self.0.lock().ok()?.front
    }

    pub(crate) fn begin_front(
        &self,
        resources: Vec<(String, u64)>,
        ground: (wgpu::Texture, wgpu::Buffer),
        mist: Option<crate::GroundProducts>,
    ) {
        if let Ok(mut mailbox) = self.0.lock() {
            mailbox.resources = resources;
            mailbox.front = None;
            mailbox.sky = None;
            mailbox.ground = Some(ground);
            mailbox.condensate = mist;
        }
    }

    pub(crate) fn submitted_front(&self, report: crate::FrontReport) {
        if let Ok(mut mailbox) = self.0.lock() {
            mailbox.front = Some(report);
        }
    }

    pub(crate) fn front_state(
        &self,
    ) -> (Option<Arc<State>>, Option<Arc<thrum_cloud_model::Surface>>) {
        let Ok(input) = self.1.0.lock() else {
            return (None, None);
        };
        (input.state.clone(), input.surface.clone())
    }

    fn frame_input(&self) -> Option<(PublishedWeather, crate::FieldOverlay)> {
        let overlay = self.0.lock().ok()?.field_overlay;
        let weather = self.1.0.lock().ok()?.clone();
        Some((weather, overlay))
    }

    /// The most recent surface published by the game, when it supplies live levels.
    #[must_use]
    pub fn ground_surface(&self) -> Option<Arc<thrum_cloud_model::Surface>> {
        self.1.0.lock().ok()?.surface.clone()
    }

    /// Physical weather columns on the current device, for optional readback after submission.
    pub fn weather_columns(&self) -> Option<wgpu::Texture> {
        self.0.lock().ok()?.weather_columns.clone()
    }

    /// The volume and its shared reader parameters, for optional GPU probes.
    pub fn weather_volume(&self) -> Option<WeatherVolumeReadback> {
        self.0.lock().ok()?.weather_volume.clone()
    }

    /// Optional readback handles for the latest submitted visible layer.
    pub fn sky_products(&self) -> Option<crate::SkyProducts> {
        self.0.lock().ok()?.sky.clone()
    }
    /// Distant heaped density reader, fill and residency over submitted frames.
    pub fn heaped_record(&self) -> Option<HeapedRecord> {
        self.0.lock().ok().map(|mailbox| mailbox.heaped)
    }
    /// The local light cache's selection, fill, size and fallbacks over submitted frames.
    pub fn light_record(&self) -> Option<crate::LightRecord> {
        self.0.lock().ok()?.light
    }
    /// Placement and lease outcomes observed by the latest submitted frame.
    pub fn shapes_report(&self) -> Option<ShapesReport> {
        self.0.lock().ok()?.shapes
    }
    /// The submitted placed-column map and its fine air-frame origin. Each texel is
    /// slot-plus-one, volume weight, un-eroded optical depth and life envelope.
    pub fn placed_map(&self) -> Option<(wgpu::Texture, [f64; 2], Arc<State>)> {
        self.0.lock().ok()?.placed_map.clone()
    }

    /// Publish the weather lease from the same page the scene extracts.
    /// # Errors
    /// Refuses an unavailable mailbox.
    pub fn publish(&self, state: Arc<State>) -> Result<(), Error> {
        self.1.publish(state)
    }

    /// Publish from a world lane without giving it access to GPU products.
    #[must_use]
    pub fn publisher(&self) -> WeatherPublisher {
        self.1.clone()
    }

    /// Inspect the current device's submitted ground product and mapping.
    /// The handles are replaced on device rebuild; reading them is optional and
    /// never participates in the effect's progress.
    pub fn ground_product(&self) -> Option<(wgpu::Texture, wgpu::Buffer)> {
        self.0.lock().ok()?.ground.clone()
    }

    /// Current ground-band and coefficient readback handles, if Ground was declared.
    pub fn ground_condensate_products(&self) -> Option<crate::GroundProducts> {
        self.0.lock().ok()?.condensate.clone()
    }

    /// Enable submission work counts for the paired Shade cost probe.
    pub fn observe_cost_work(&self) {
        if let Ok(mut mailbox) = self.0.lock() {
            mailbox.cost_work = Some([("", 0); 7]);
        }
    }

    /// Work counts from the last submitted frame, keyed by the recorded pass names.
    pub fn cost_work(&self) -> Option<[(&'static str, u64); 7]> {
        self.0.lock().ok()?.cost_work
    }

    /// Prepared texture payloads and uniform-buffer bytes, excluding driver allocation overhead.
    pub fn resource_bytes(&self) -> Vec<(String, u64)> {
        self.0.lock().map_or_else(
            |_| Vec::new(),
            |mailbox| {
                mailbox
                    .resources
                    .iter()
                    .chain(&mailbox.shape_resources)
                    .cloned()
                    .collect()
            },
        )
    }
}

/// Weather and cloud shade, optionally extended with [`Self::with_sky`].
/// The default owns no visible layer; neither capability owns a clock.
pub struct Shade {
    heaped_form: HeapedForm,
    quality: QualitySettings,
    sky: Option<crate::SkyProfile>,
    sky_follows_extent: bool,
    deck_light: crate::layer::DeckLight,
    high_ice: f64,
    surface_rain: bool,
    shapes: Option<ShapesConfig>,
    ground: Option<GroundConfig>,
    config: ShadeConfig,
    input: WeatherInput,
    gpu: Option<Box<Prepared>>,
    generation: u64,
    dropped: u64,
    valid_recording: bool,
    last_upload_bytes: u64,
}

struct Prepared {
    placed_map: Option<crate::shapes::map::ShapeMap>,
    recorded_placed_state: Option<Arc<State>>,
    shapes: Option<Box<Shapes>>,
    sky: Option<crate::layer::Layer>,
    weather: WeatherMap,
    sun: SunPath,
    ground: Option<GroundGpu>,
    queue: wgpu::Queue,
    device: wgpu::Device,
    #[cfg(target_arch = "wasm32")]
    ground_reference: Option<crate::sun_path::ground_reference::GroundReference>,
}

impl Shade {
    /// Create an unattached effect. Device resources are prepared by `rebuild`.
    /// # Errors
    /// Rejects invalid authoritative field data.
    pub fn new(config: ShadeConfig) -> Result<Self, Error> {
        Field::new(config.seed, config.model, config.types.clone()).map_err(Error::Model)?;
        Ok(Self {
            heaped_form: HeapedForm::default(),
            quality: quality::base(!config.volume.coarse.is_empty())?,
            sky: None,
            sky_follows_extent: false,
            deck_light: crate::layer::DeckLight::Own,
            high_ice: 0.0,
            surface_rain: false,
            shapes: None,
            ground: None,
            config,
            input: WeatherInput::default(),
            gpu: None,
            generation: 0,
            dropped: 0,
            valid_recording: false,
            last_upload_bytes: 0,
        })
    }
    /// Let a surface contribution draw sheltered drops and impacts from
    /// the same front. The distant shaft, its light and extinction remain
    /// in the sky. A front without a surface still draws its own shower.
    #[must_use]
    pub fn with_surface_rain(mut self) -> Self {
        self.surface_rain = true;
        self
    }

    /// Select the density source shared with the game's authoritative field.
    #[must_use]
    pub fn with_heaped_form(mut self, form: HeapedForm) -> Self {
        self.heaped_form = form;
        self
    }

    /// Refuse a shade whose clouds are not those of `field`, which a game asks about its weather.
    /// Give it the shade once its form is chosen. Clouds that the rules and the picture disagree
    /// about look like nothing worse than a shadow in the wrong place.
    /// # Errors
    /// Names what differs: the seed, the model, the cloud types or the heaped form.
    pub fn agreeing_with(self, field: &Field) -> Result<Self, Error> {
        let config = &self.config;
        let own = Field::new(config.seed, config.model, config.types.clone())
            .map_err(Error::Model)?
            .with_heaped_form(self.heaped_form);
        match own.difference(field) {
            Some(what) => Err(Error::Disagrees(what)),
            None => Ok(self),
        }
    }

    /// Clone the mailbox the game's extractor publishes into.
    pub fn input(&self) -> WeatherInput {
        self.input.clone()
    }
    /// Draw a sheet of thin ice far above the heaps, with this optical depth where it is thickest.
    /// It is in the sky wherever there is cloud, and behind a closed deck there is none to see.
    #[must_use]
    pub fn with_high_ice(mut self, depth: f64) -> Self {
        self.high_ice = depth;
        self
    }

    /// Configure or replace the visible Sky capability. Shadow-only scenes allocate none of it.
    /// # Errors
    /// Refuses unsupported refresh or local-light sample counts.
    pub fn with_sky(mut self, profile: crate::SkyProfile) -> Result<Self, Error> {
        if ![1, 2, 4].contains(&profile.refresh_stride) || profile.light_samples > 3 {
            return Err(Error::Unsupported("Sky refresh or local-light samples"));
        }
        self.configure_quality(quality::sky(profile, self.ground.is_some()))?;
        self.sky = Some(profile);
        Ok(self)
    }
    /// Match the Sky layer to the scene's render extent and follow later resizes.
    /// # Errors
    /// Rejects an invalid Sky profile.
    pub fn with_sky_following_extent(self, profile: crate::SkyProfile) -> Result<Self, Error> {
        let mut shade = self.with_sky(profile)?;
        shade.sky_follows_extent = true;
        Ok(shade)
    }

    /// Configure or replace Shapes for the ground path and any declared visible layer.
    /// # Errors
    /// Rejects an invalid placement range or volume capacity.
    pub fn with_shapes(mut self, config: ShapesConfig) -> Result<Self, Error> {
        config.validate()?;
        self.configure_quality([quality::placed()])?;
        self.shapes = Some(config);
        Ok(self)
    }

    /// Select ground condensate. The scene must declare a view-volume medium.
    #[must_use]
    pub fn with_ground(mut self, config: GroundConfig) -> Self {
        self.configure_ground_quality();
        self.ground = Some(config);
        self
    }

    /// Share the extractor mailbox when composing this effect with another contribution.
    #[must_use]
    pub fn with_input(mut self, input: WeatherInput) -> Self {
        self.input = input;
        self
    }
    /// Select a moving convective line for the visible sky, light and Sun path.
    /// The caller sets up the scene with this shade's provider, input and sky overlay.
    ///
    ///
    /// When Ground is supplied, use the scene's view volume medium.
    /// The near layer is resolved to 300 metres and tapers away by 500
    /// metres. Author the distant cloud base above the near mist.
    ///
    /// # Errors
    /// Requires a visible sky without a second set of cloud shapes.
    pub fn into_front(
        self,
        source: thrum_cloud_model::Front,
    ) -> Result<impl SceneContribution, Error> {
        let sky = self
            .sky
            .filter(|_| self.shapes.is_none())
            .ok_or(Error::Unsupported("weather front requires a dedicated sky"))?;
        crate::layer::front::Sky::new(
            source,
            self.config.seed,
            sky.extent,
            self.input,
            self.ground,
            self.surface_rain,
        )
    }

    /// Declare the shared GPU field in the scene before preparing it.
    /// # Errors
    /// Rejects an empty target extent.
    pub fn provider(&self) -> Result<SunOpticalDepth, thrum_render::error::RenderError> {
        let sun = SunOpticalDepth::gpu_target([self.config.sun.ground_size; 2], 1)?;
        if let Some(ground) = &self.ground {
            Ok(sun.with_ground_band(crate::ground::band::provider(ground)?))
        } else {
            Ok(sun)
        }
    }
    fn has_sky_overlay(&self) -> bool {
        self.gpu
            .as_ref()
            .and_then(|gpu| gpu.sky.as_ref())
            .is_some_and(crate::layer::Layer::has_overlay)
    }

    /// Frames dropped for unavailable or mismatched publication inputs.
    pub fn dropped_frames(&self) -> u64 {
        self.dropped
    }
}

impl SceneContribution for Shade {
    fn pass_owners(
        &self,
        pass: thrum_render::timing::ContributedPass,
    ) -> thrum_render::timing::PassOwners {
        use thrum_render::timing::{ContributedPass, PassOwners};
        match pass {
            ContributedPass::Upload
            | ContributedPass::Compute
            | ContributedPass::Effect(_)
            | ContributedPass::AfterOpaque(_) => PassOwners::system("clouds"),
            // It draws in passes of its own, never in the scene's.
            _ => PassOwners::none(),
        }
    }

    fn memory(&self) -> Vec<thrum_render::memory::MemoryHeld> {
        let Some(gpu) = &self.gpu else {
            return Vec::new();
        };
        let mut held = thrum_render::memory::MemoryTally::default();
        gpu.weather.tally(&mut held);
        gpu.sun.tally(&mut held);
        if let Some(sky) = &gpu.sky {
            sky.tally(&mut held);
        }
        if let Some(shapes) = &gpu.shapes {
            for (_, bytes) in shapes.resource_bytes() {
                held.bytes("placed clouds", bytes);
            }
        }
        vec![held.finish(
            "clouds",
            Some("ground mist and small tables are not counted"),
        )]
    }

    fn needs_render_capacity(&self, extent: [u32; 2]) -> bool {
        (self.ground.is_some() || self.sky_follows_extent)
            && self
                .gpu
                .as_ref()
                .and_then(|gpu| gpu.sky.as_ref())
                .is_some_and(|layer| !layer.has_render_capacity(extent))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn extent_resize_job(
        &self,
        extent: [u32; 2],
        _resize_secondary: bool,
    ) -> Result<Option<thrum_render::contribution::ExtentResizeJob>, FrameError> {
        let Some(gpu) = &self.gpu else {
            return Ok(None);
        };
        let Some(layer) = gpu
            .sky
            .as_ref()
            .filter(|_| self.needs_render_capacity(extent))
        else {
            return Ok(None);
        };
        let device = gpu.device.clone();
        let inputs = layer.resize_inputs(extent);
        let mut graph = self.effect_graph();
        let mut bytes = gpu.resource_bytes(
            None,
            gpu.sun.ground(),
            gpu.sun.mapping(),
            gpu.ground.as_ref().map(|ground| &ground.targets),
        );
        let fixed_layer_bytes = layer.fixed_resource_bytes();
        Ok(Some(Box::new(move |_| {
            let targets = inputs.prepare(&device);
            targets.update_graph(&mut graph);
            bytes.extend(targets.resource_bytes());
            bytes.extend(fixed_layer_bytes);
            Ok(thrum_render::contribution::SecondaryResize::new(
                graph,
                move |shade: &mut Self| {
                    let gpu = shade.gpu.as_mut().expect("cloud resize owner");
                    let layer = gpu.sky.as_mut().expect("cloud layer resize owner");
                    targets.install(layer);
                    let mut mailbox = shade
                        .input
                        .0
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    mailbox.resources = bytes;
                },
            ))
        })))
    }

    fn quality_knobs(&self) -> Vec<QualityKnob> {
        self.quality
            .knobs()
            .iter()
            .filter(|knob| knob.name != quality::OVERLAY || self.has_sky_overlay())
            .cloned()
            .collect()
    }
    fn set_quality_knob(&mut self, name: &str, value: u32) -> Result<(), QualityError> {
        if name == quality::OVERLAY && !self.has_sky_overlay() {
            return Err(QualityError::UnknownKnob { name: name.into() });
        }
        self.quality.set(name, value)
    }
    fn commit_quality_knobs(&mut self) -> QualityInvalidation {
        let invalidation = self.quality.commit();
        if invalidation == QualityInvalidation::None {
            // A knob that invalidates nothing, such as the heaped reader
            // selection, still takes effect from the next recording.
            self.apply_reader();
            self.apply_local_light();
            self.apply_billow_detail();
        } else {
            self.apply_quality();
        }
        invalidation
    }
    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: true,
            compute: false,
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn supports_candidate_preparation(&self) -> bool {
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn prepare_candidate(
        &self,
        surface: &SceneSurface<'_>,
    ) -> Result<thrum_render::contribution::ContributionCandidate, FrameError> {
        let mut staged = self.stage(surface)?;
        let graph = staged.graph(self);
        let initialization = std::mem::take(&mut staged.initialization);
        Ok(thrum_render::contribution::ContributionCandidate::new(
            self.passes(),
            graph,
            move |shade: &mut Self| staged.install(shade),
        )
        .with_initialization(initialization))
    }

    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        let target = surface
            .sun_path_target()
            .ok_or(preparation::MISSING_TARGET)?;
        if let Some(gpu) = &self.gpu
            && self.generation == surface.generation
            && gpu.sun.ground() == &target.0
            && gpu.sun.mapping() == &target.1
            && surface
                .render_capacity
                .is_none_or(|extent| !self.needs_render_capacity(extent))
            && gpu.ground.as_ref().is_none_or(|ground| {
                surface.view_volume_medium_target().is_some_and(|target| {
                    ground.targets.medium.target.coefficients == target.coefficients
                }) && surface
                    .ground_band_target()
                    .is_some_and(|(texture, mapping)| {
                        ground.targets.band.texture == texture
                            && ground.targets.band.mapping == mapping
                    })
            })
        {
            return Ok(());
        }
        let mut staged = self.stage(surface)?;
        if !staged.initialization.is_empty() {
            surface
                .queue
                .submit(std::mem::take(&mut staged.initialization));
        }
        staged.install(self);
        Ok(())
    }

    fn effect_graph(&self) -> EffectGraph {
        self.gpu.as_ref().map_or_else(EffectGraph::default, |gpu| {
            gpu.declaration(
                self.generation,
                gpu.sky.as_ref(),
                gpu.sun.ground(),
                gpu.sun.mapping(),
                gpu.ground.as_ref().map(|ground| &ground.targets),
            )
        })
    }
    fn encode_upload(&mut self, _encoder: &mut wgpu::CommandEncoder, frame: &ContributionFrame) {
        self.valid_recording = false;
        let arm = self.cost_arm(frame);
        let land_before = self.land_before(frame);
        let march = self.march_arm(frame);
        let Some(gpu) = &mut self.gpu else {
            return;
        };
        let Some((
            PublishedWeather {
                state: Some(state),
                surface,
            },
            field_overlay,
        )) = self.input.frame_input()
        else {
            gpu.sun.disable(&gpu.queue);
            self.dropped += 1;
            return;
        };
        let Some(environment) = frame.environment else {
            gpu.sun.disable(&gpu.queue);
            self.dropped += 1;
            return;
        };
        if state.tick() != frame.time.tick {
            gpu.sun.disable(&gpu.queue);
            self.dropped += 1;
            return;
        }
        let camera = [f64::from(frame.camera[0]), f64::from(frame.camera[2])];
        if frame.history_reset && !frame.time.capture {
            gpu.weather.volume.invalidate();
        }
        let weather = gpu.weather.upload(&gpu.queue, frame.time, &state, camera);
        let result = weather.and_then(|()| {
            if let (Some(shapes), Some(map)) = (&mut gpu.shapes, &mut gpu.placed_map) {
                let (_, kind) = gpu.weather.density_data(&state);
                let instance_bytes = shapes.upload(
                    &gpu.queue,
                    frame.generation,
                    &state,
                    kind,
                    &gpu.weather,
                    camera,
                )?;
                map.upload(&gpu.queue, &gpu.weather, instance_bytes);
                gpu.recorded_placed_state = Some(Arc::clone(&state));
            }
            gpu.sun.upload_with_shapes(
                &gpu.queue,
                &gpu.weather,
                frame.time,
                &state,
                camera,
                environment.true_sun.toward_sun,
                frame.history_reset,
                gpu.shapes.as_deref(),
                gpu.placed_map
                    .as_ref()
                    .is_some_and(crate::shapes::map::ShapeMap::runs),
            )?;
            if let Some(ground) = &mut gpu.ground {
                let travel = state.display_travel(
                    f64::from(frame.time.display_phase),
                    frame.time.tick_duration.as_secs_f64(),
                    frame.history_reset,
                );
                let surface_changed = if let Some(surface) = surface {
                    ground.field.update_surface(&gpu.queue, surface)?
                } else {
                    false
                };
                if surface_changed && let Some(sky) = &mut gpu.sky {
                    sky.invalidate_ground();
                }
                ground.field.set_upper_heights(gpu.sun.frame_heights);
                ground
                    .field
                    .set_sun_angular_radius(environment.true_sun.angular_radius_radians);
                ground.field.upload(&gpu.queue, &state, travel);
                ground
                    .phases
                    .upload(&gpu.queue, environment.true_sun.angular_radius_radians)?;
                let anchor = crate::ground::band::Band::anchor(camera, travel);
                let reset_ground = frame.history_reset || surface_changed;
                if ground.band_cadence.plan(anchor, reset_ground) {
                    ground
                        .targets
                        .band
                        .upload(&gpu.queue, camera, travel, ground.field.heights());
                }
                ground
                    .medium_cadence
                    .plan(crate::ground::MediumView::new(frame), reset_ground);
                if ground.targets.medium.sky_params.is_some() {
                    ground
                        .targets
                        .medium
                        .lighting
                        .upload(&gpu.queue, environment.true_sun.angular_radius_radians)?;
                }
            }
            Ok(())
        });
        if result.is_err() {
            gpu.sun.disable(&gpu.queue);
            self.dropped += 1;
        } else {
            self.valid_recording = true;
            if let Some(sky) = &mut gpu.sky
                && sky
                    .set_cost_arm(arm, land_before)
                    .set_march_arm(march)
                    .upload(
                        &gpu.weather,
                        &state,
                        frame,
                        gpu.shapes.as_deref(),
                        field_overlay,
                    )
                    .is_err()
            {
                self.valid_recording = false;
                self.dropped += 1;
            }
            if self.valid_recording {
                self.last_upload_bytes = gpu.weather.fill_work().1
                    + gpu.weather.volume.fill_work().1
                    + gpu.weather.volume.view_upload_bytes()
                    + if gpu.sky.is_some() {
                        crate::layer::Layer::upload_bytes()
                    } else {
                        0
                    };
            }
        }
    }
    fn effect_runs(&self, index: usize, frame: &ContributionFrame) -> bool {
        let arm = self.cost_arm(frame);
        let all_off = arm == CostArm::NoCloudPasses;
        self.valid_recording
            && self.gpu.as_ref().is_some_and(|gpu| {
                if index == 1 {
                    return !all_off && arm != CostArm::NoVolumeFill && gpu.weather.volume.runs();
                }
                if all_off {
                    return false;
                }
                let index = index - usize::from(index > 1);
                let index = match (&gpu.ground, index) {
                    (Some(ground), 6) => return ground.band_cadence.runs(),
                    (Some(ground), 7) => return ground.medium_cadence.runs(),
                    (Some(_), 8..) => index - 2,
                    _ => index,
                };
                match index {
                    0 => arm != CostArm::HeldWeatherMap && gpu.weather.runs(),
                    6 if gpu
                        .sky
                        .as_ref()
                        .is_some_and(crate::layer::Layer::has_overlay) =>
                    {
                        gpu.sky
                            .as_ref()
                            .is_some_and(crate::layer::Layer::overlay_runs)
                    }
                    6 | 7 => gpu
                        .placed_map
                        .as_ref()
                        .is_some_and(crate::shapes::map::ShapeMap::runs),
                    _ => arm != CostArm::HeldSunPath && gpu.sun.runs(index - 1),
                }
            })
    }
    fn encode_effect(
        &mut self,
        index: usize,
        pass: &mut wgpu::ComputePass<'_>,
        frame: &ContributionFrame,
    ) {
        if self.valid_recording
            && let Some(gpu) = &self.gpu
        {
            if index == 1 {
                return gpu.weather.volume.encode(pass);
            }
            let index = index - usize::from(index > 1);
            let index = match (&gpu.ground, index) {
                (Some(ground), 6) => return ground.targets.band.encode(pass),
                (Some(ground), 7) => {
                    return ground.targets.medium.encode(
                        pass,
                        frame.exposure_side,
                        gpu.shapes.as_deref(),
                    );
                }
                (Some(_), 8..) => index - 2,
                _ => index,
            };
            match index {
                0 => gpu.weather.encode_map(pass),
                6 if gpu
                    .sky
                    .as_ref()
                    .is_some_and(crate::layer::Layer::has_overlay) =>
                {
                    if let Some(sky) = &gpu.sky {
                        sky.encode_overlay(pass, gpu.shapes.as_deref());
                    }
                }
                6 | 7 => {
                    if let (Some(map), Some(shapes)) = (&gpu.placed_map, &gpu.shapes) {
                        map.encode(shapes, pass);
                    }
                }
                _ => gpu
                    .sun
                    .encode_with_shapes(index - 1, pass, gpu.shapes.as_deref()),
            }
        }
    }
    fn after_opaque_runs(&self, index: usize, frame: &ContributionFrame) -> bool {
        let Some(sky) = self.gpu.as_ref().and_then(|gpu| gpu.sky.as_ref()) else {
            return false;
        };
        let arm = self.cost_arm(frame);
        match index + usize::from(sky.has_overlay()) {
            2 => !frame.time.capture && !matches!(arm, CostArm::NoResolve | CostArm::NoCloudPasses),
            4 => self.valid_recording && sky.field_runs(),
            _ => arm != CostArm::NoCloudPasses,
        }
    }
    fn encode_after_opaque(
        &mut self,
        index: usize,
        pass: &mut wgpu::ComputePass<'_>,
        frame: &ContributionFrame,
    ) {
        if self.valid_recording
            && let Some(gpu) = self.gpu.as_mut()
            && let Some(sky) = &mut gpu.sky
        {
            sky.encode(
                index + usize::from(sky.has_overlay()),
                pass,
                frame,
                gpu.shapes.as_deref(),
            );
        }
    }
    fn draw_after_opaque(
        &self,
        index: usize,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &ContributionFrame,
    ) {
        if self.valid_recording
            && let Some(sky) = self.gpu.as_ref().and_then(|gpu| gpu.sky.as_ref())
        {
            let field = index + usize::from(sky.has_overlay()) == 4;
            let arm = self.cost_arm(frame);
            if field || !matches!(arm, CostArm::NoCompose | CostArm::NoCloudPasses) {
                sky.draw(pass, frame, field);
            }
        }
    }
    fn submitted(&mut self, history_advanced: bool) {
        if self.valid_recording
            && let Some(gpu) = &mut self.gpu
        {
            if let Ok(mut input) = self.input.0.lock() {
                let volume = &gpu.weather.volume;
                // The reader the shaders were handed, not the selection alone.
                let walks = volume.reader_word() == 1;
                let words = volume.fill_work().0;
                let coarse = volume.coarse_record();
                let record = &mut input.heaped;
                record.walks = walks;
                if walks {
                    record.walk_frames += 1;
                } else {
                    record.sparse_frames += 1;
                }
                record.fill_words += words;
                record.fill_words_peak = record.fill_words_peak.max(words);
                if let Some(coarse) = coarse {
                    record.bricks_filled += u64::from(coarse.filled);
                    record.bricks_filled_peak = record.bricks_filled_peak.max(coarse.filled);
                    record.missing_peak = record.missing_peak.max(coarse.missing);
                }
                record.coarse = coarse;
            }
            if let Ok(mut input) = self.input.0.lock()
                && input.cost_work.is_some()
            {
                input.cost_work = Some([
                    (crate::weather::PASS, gpu.weather.fill_work().0),
                    (
                        crate::weather_volume::PASS,
                        gpu.weather.volume.fill_work().0,
                    ),
                    (crate::sun_path::PATH_PASSES[0], gpu.sun.work(0)),
                    (crate::sun_path::PATH_PASSES[1], gpu.sun.work(1)),
                    (crate::sun_path::PATH_PASSES[2], gpu.sun.work(2)),
                    (crate::sun_path::GROUND_PASS, gpu.sun.work(3)),
                    (crate::sun_path::FAR_PASS, gpu.sun.work(4)),
                ]);
            }
            gpu.weather.submitted();
            gpu.sun.submitted();
            if let Some(ground) = &mut gpu.ground {
                ground.band_cadence.submitted();
                ground.medium_cadence.submitted();
            }
            if let Some(sky) = &mut gpu.sky {
                sky.submitted();
                sky.overlay_submitted();
                if let Ok(mut input) = self.input.0.lock() {
                    input.light = sky.light_record();
                }
            }
            let shapes_report = gpu.shapes.as_mut().map(|shapes| {
                let mut report = shapes.submitted(history_advanced);
                if let Some(map) = &mut gpu.placed_map {
                    map.submitted(&mut report);
                }
                report
            });
            if (cfg!(target_arch = "wasm32") || gpu.sky.is_some() || gpu.shapes.is_some())
                && let Ok(mut input) = self.input.0.lock()
            {
                if let Some(sky) = &gpu.sky {
                    input.sky = Some(sky.products(self.last_upload_bytes));
                    let volume = gpu.weather.volume();
                    input.weather_volume = Some(WeatherVolumeReadback {
                        profiles: volume.profiles().clone(),
                        view: volume.view_data().clone(),
                        anchor: volume.anchor,
                        keys: volume.published_keys(),
                    });
                }
                if let Some(shapes) = &gpu.shapes {
                    input.shapes = shapes_report;
                    input.shape_resources = shapes.resource_bytes();
                }
                if let (Some(map), Some(state)) =
                    (&gpu.placed_map, gpu.recorded_placed_state.take())
                {
                    input.placed_map = Some((map.texture.clone(), gpu.weather.origins()[0], state));
                }
                #[cfg(target_arch = "wasm32")]
                input.observe(
                    gpu,
                    self.generation,
                    self.input
                        .1
                        .0
                        .lock()
                        .ok()
                        .and_then(|weather| weather.state.clone()),
                );
            }
        }
    }
}
