//! The 2D scene half, composed with the shared graph and surface consumer.

use std::{collections::BTreeSet, sync::Arc};

use super::{
    SpriteFrameStats, SpritePicture, SpriteScene, SpriteSink,
    interface::{self, PreparedInterface, SpriteInputs},
    pass::{self, SpriteBindings, SpritePass},
    world::SpriteWorld,
};
use crate::{
    capabilities::DeviceCapabilities,
    contribution::{
        ContributionFrame, ContributionPasses, EffectGraph, EffectTime, SceneContribution,
    },
    graph::{
        Access, AccessKind, CompiledGraph, CompiledPass, FrameGraph, GraphColorAttachment,
        GraphTextures, PassBody, PassKind, PassScope, PipelineKey, ResourceDescriptor, ResourceId,
        ResourceScope, TextureKind,
    },
    graph_record::{ExecutableGraph, RecordBinding, RecordFamily},
    pass_key::{PassKey, PipelineRole},
    present::{self, PresentationBinding, SurfacePresenter, SurfaceProfile},
    synthetic::{
        CaptureSource, PixelReadback,
        display::{DISPLAY_REFERRED_PASS, DisplayReferredStage},
    },
    timing::{GpuTimings, PassTiming, ScenePassContext, TimingCategory, TimingRecord},
};
use crate::{
    error::RenderError,
    render_config::{OUTPUT_FORMAT, SCENE_FORMAT},
};

pub(crate) struct PreparedSprites {
    pub(crate) capabilities: DeviceCapabilities,
    pub(crate) scene: SpriteScene,
    pub(crate) contribution_passes: ContributionPasses,
    pub(crate) contribution_owners: crate::timing::ContributionOwners,
    pub(crate) effects: EffectGraph,
    pub(super) sprites: SpritePass,
    pub(super) world: SpriteWorld,
    ordering: std::time::Duration,
    tone: DisplayReferredStage,
    pub(crate) interface_inputs: Option<SpriteInputs>,
}

pub(crate) struct SpriteTarget {
    pub(crate) extent: [u32; 2],
    source: CaptureSource,
    sprite_rows_bytes: u64,
    sprite_order_bytes: u64,
    generation: u64,
    textures: GraphTextures,
    scene: ResourceId,
    sdr: ResourceId,
    lights: Option<ResourceId>,
    scene_view: wgpu::TextureView,
    sdr_view: Option<wgpu::TextureView>,
    interface_view: Option<wgpu::TextureView>,
    has_interface: bool,
    float_sdr: Option<OutputGraphs>,
    pub(super) sprites: SpriteBindings,
    tone_input: wgpu::BindGroup,
    output: OutputGraphs,
    surface: Option<ResourceId>,
    pub(super) camera_centre: [f64; 2],
    pub(super) clip_scale: [f32; 2],
    /// Where the last picture was between two ticks.
    pub(super) alpha: f32,
}

struct OutputGraphs {
    plain: ExecutableGraph<SpriteGraph>,
    capture: Option<ExecutableGraph<SpriteGraph>>,
}

impl OutputGraphs {
    fn select(&self, readback: bool) -> &ExecutableGraph<SpriteGraph> {
        self.capture
            .as_ref()
            .filter(|_| readback)
            .unwrap_or(&self.plain)
    }
}

pub(crate) struct SpriteUpload {
    pub(crate) rows: u32,
    pub(crate) bytes: usize,
    pub(crate) dropped: u32,
    pub(crate) moving: u32,
    pub(crate) stats: SpriteFrameStats,
    pub(super) clip_scale: [f32; 2],
}

struct SpriteGraph;
impl RecordFamily for SpriteGraph {
    type Frame<'a> = RecordContext<'a>;
    type Error = RenderError;
}

struct RecordContext<'a> {
    scene: &'a PreparedSprites,
    interface: Option<&'a PreparedInterface>,
    target: &'a SpriteTarget,
    encoder: &'a mut wgpu::CommandEncoder,
    stats: Option<&'a mut SpriteFrameStats>,
    timings: Option<&'a mut GpuTimings>,
    readback: Option<&'a mut PixelReadback>,
    contribution: Option<&'a mut (dyn SceneContribution + 'static)>,
    frame: Option<ContributionFrame>,
    surface: Option<(
        &'a SurfacePresenter,
        &'a PresentationBinding,
        &'a wgpu::TextureView,
        [u32; 2],
    )>,
}

impl PreparedSprites {
    pub(crate) fn write_display_headroom(&self, queue: &wgpu::Queue, headroom: f32) {
        if let Some(stage) = self.tone.float() {
            stage.write_headroom(queue, headroom);
        }
    }

    /// Whether the scene declared lighting, so its graph has the light pass.
    pub(crate) fn is_lit(&self) -> bool {
        self.sprites.lights.is_some()
    }

    pub(crate) fn target_inputs(&self) -> Self {
        Self {
            capabilities: self.capabilities.clone(),
            scene: self.scene.clone(),
            contribution_passes: self.contribution_passes,
            contribution_owners: self.contribution_owners.clone(),
            effects: self.effects.clone(),
            sprites: self.sprites.target_inputs(),
            world: SpriteWorld::new(0),
            ordering: std::time::Duration::ZERO,
            tone: self.tone.clone(),
            interface_inputs: self.interface_inputs.clone(),
        }
    }

    pub(crate) async fn prepare(
        capabilities: &DeviceCapabilities,
        queue: &wgpu::Queue,
        scene: SpriteScene,
    ) -> Result<Self, RenderError> {
        capabilities.recipe().map_err(RenderError::Recipe)?;
        let device = capabilities.site();
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let sprites = SpritePass::prepare(
            capabilities,
            queue,
            &scene,
            PipelineRole::Sprites.pipeline_key(capabilities.generation(), 0),
            SCENE_FORMAT,
            pass::PASS,
        )?;
        let tone = DisplayReferredStage::new(device, scene.lighting().is_some());
        if let Some(error) = scope.pop().await {
            return Err(RenderError::Gpu(error));
        }
        Ok(Self {
            capabilities: capabilities.clone(),
            world: SpriteWorld::new(scene.world_capacity),
            ordering: std::time::Duration::ZERO,
            scene,
            contribution_passes: ContributionPasses::default(),
            contribution_owners: crate::timing::ContributionOwners::default(),
            effects: EffectGraph::default(),
            sprites,
            tone,
            interface_inputs: None,
        })
    }

    pub(crate) fn apply_shader(
        &mut self,
        update: &mut super::SpriteShaderUpdate,
        owner: &Arc<()>,
    ) -> std::task::Poll<Result<(), crate::runtime::FrameError>> {
        update.poll(
            &self.capabilities,
            owner,
            &mut self.sprites,
            &mut self.scene,
        )
    }

    fn select_shader(&mut self) {
        if let Some(hooks) = &mut self.sprites.hooks {
            hooks.select(self.world.shader, &mut self.sprites.pipeline);
        }
    }

    pub(crate) fn world_order(&self) -> &[u32] {
        &self.world.order
    }

    pub(crate) fn clear_world_history(&mut self) {
        self.world.clear_history();
        self.sprites.forget_world_source();
    }

    pub(crate) fn inherit_world(&mut self, previous: &mut Self) {
        std::mem::swap(&mut self.world, &mut previous.world);
        self.select_shader();
    }

    pub(crate) fn extract(
        &mut self,
        source: crate::extract::SourceTick,
        visit: impl FnOnce(&mut SpriteSink<'_>),
    ) -> std::time::Duration {
        if self.world.source() == Some(source) {
            return std::time::Duration::ZERO;
        }
        let start = crate::runtime::Instant::now();
        self.world
            .extract(&self.scene, source, self.sprites.picture_extents(), visit);
        self.select_shader();
        let extraction = start.elapsed();
        if self.scene.cooked.is_empty() {
            let order_start = crate::runtime::Instant::now();
            self.world.order_tick(self.scene.order_band);
            self.ordering = order_start.elapsed();
        }
        extraction
    }

    pub(crate) fn upload(
        &mut self,
        queue: &wgpu::Queue,
        target: &mut SpriteTarget,
        picture: SpritePicture<'_>,
        alpha: f32,
        measure_coverage: bool,
    ) -> Result<SpriteUpload, RenderError> {
        let cooked_ordering = self.sprites.sync_sheets(
            &self.capabilities,
            &self.scene,
            &mut self.world,
            &mut target.sprites,
        )?;
        let mut upload = self.sprites.upload(
            queue,
            &self.scene,
            &self.world,
            picture,
            target.extent,
            alpha,
            measure_coverage,
            &mut target.sprites,
        )?;
        upload.stats.order_cpu += std::mem::take(&mut self.ordering) + cooked_ordering;
        target.camera_centre = picture.frame.view.centre;
        target.clip_scale = upload.clip_scale;
        target.alpha = alpha;
        Ok(upload)
    }

    pub(crate) fn record<'a>(
        &'a self,
        encoder: &'a mut wgpu::CommandEncoder,
        target: &'a SpriteTarget,
        mut timings: Option<&'a mut GpuTimings>,
        readback: Option<&'a mut PixelReadback>,
        contribution: Option<&'a mut (dyn SceneContribution + 'static)>,
        stats: Option<&'a mut SpriteFrameStats>,
        time: EffectTime,
        interface: Option<&'a PreparedInterface>,
    ) -> Result<(), RenderError> {
        let frame = contribution
            .is_some()
            .then(|| target.contribution_frame(time))
            .transpose()?;
        let graph = target.graph(readback.is_some());
        if let Some(timings) = timings.as_deref_mut() {
            let count = u32::try_from(graph.plan().pipeline_pass_count_before_acquire())
                .map_err(|_| RenderError::GraphPassMismatch)?;
            timings.check_passes(target.generation, count)?;
            timings.time_scene(&self.contribution_owners, ScenePassContext::default());
        }
        graph.execute_before_acquire(&mut RecordContext {
            scene: self,
            interface,
            target,
            encoder,
            stats,
            timings,
            readback,
            contribution,
            frame,
            surface: None,
        })
    }

    pub(crate) fn present(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &SpriteTarget,
        mut timings: Option<&mut GpuTimings>,
        readback: bool,
        surface: (
            &SurfacePresenter,
            &PresentationBinding,
            &wgpu::TextureView,
            [u32; 2],
        ),
        interface: Option<&PreparedInterface>,
    ) -> Result<(), RenderError> {
        if let Some(timings) = timings.as_deref_mut() {
            timings.time_scene(&self.contribution_owners, ScenePassContext::default());
        }
        target
            .graph(readback)
            .execute_after_acquire(&mut RecordContext {
                scene: self,
                interface,
                target,
                encoder,
                stats: None,
                timings,
                readback: None,
                contribution: None,
                frame: None,
                surface: Some(surface),
            })
    }

    pub(crate) fn storage_report(&self) -> String {
        let lights = self
            .sprites
            .lights
            .as_ref()
            .map_or_else(String::new, |lights| {
                format!("\nsprite lights bytes={}", lights.bytes())
            });
        format!(
            "embedded sprite sheet {:?} {}x{}\nsprite frames bytes={}{lights}",
            self.sprites.sheets[0].0.format(),
            self.sprites.sheets[0].0.width(),
            self.sprites.sheets[0].0.height(),
            self.sprites.frames.size()
        )
    }
}

impl SpriteTarget {
    pub(crate) fn camera_relative_projection(&self) -> glam::Mat4 {
        let [sx, sy] = self.clip_scale;
        glam::Mat4::from_scale(glam::Vec3::new(sx, sy, 1.0))
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "the contribution interface uses f32; conversion checks the finite range"
    )]
    fn contribution_frame(&self, time: EffectTime) -> Result<ContributionFrame, RenderError> {
        let [x, y] = self.camera_centre;
        let [sx, sy] = self.clip_scale;
        let camera = glam::Vec3::new(x as f32, y as f32, 0.0);
        let translation = glam::Vec4::new(
            (-x * f64::from(sx)) as f32,
            (-y * f64::from(sy)) as f32,
            0.0,
            1.0,
        );
        if !camera.is_finite() || !translation.is_finite() {
            return Err(RenderError::InvalidView);
        }
        let mut projection = self.camera_relative_projection();
        projection.w_axis = translation;
        Ok(ContributionFrame {
            time,
            generation: self.generation,
            view_proj: projection.to_cols_array_2d(),
            unjittered_view_proj: projection.to_cols_array_2d(),
            render_extent: self.extent,
            camera: camera.to_array(),
            exposure_side: 0,
            environment: None,
            view_uniform_offset: 0,
            sun_casters: None,
            lamps: crate::contribution::LampsReached::default(),
            sun_layers: crate::contribution::SunLayers::default(),
            history_reset: false,
        })
    }

    pub(crate) fn prepare(
        prepared: &PreparedSprites,
        extent: [u32; 2],
        source: CaptureSource,
        surface_profile: Option<SurfaceProfile>,
    ) -> Result<Self, RenderError> {
        let capabilities = &prepared.capabilities;
        let device = capabilities.site();
        let generation = capabilities.generation();
        let row_bytes = padded_row_bytes(extent, source)?;
        let readback_bytes = u64::from(row_bytes) * u64::from(extent[1]) + 32;
        let float = surface_profile.is_some_and(|profile| profile.format == SCENE_FORMAT);
        if float && prepared.tone.float().is_none() {
            return Err(RenderError::Present(
                present::PresentError::UnsupportedFormat,
            ));
        }
        if !(matches!(source, CaptureSource::Sdr | CaptureSource::SceneLinear)
            || float && source == CaptureSource::Edr)
        {
            return Err(RenderError::UnsupportedSpriteCapture);
        }
        if extent
            .into_iter()
            .any(|side| side == 0 || side > capabilities.limits().max_texture_dimension_2d)
            || readback_bytes > capabilities.limits().max_buffer_size
            || surface_profile.is_some_and(|profile| profile.extent != extent)
        {
            return Err(RenderError::TargetExtent);
        }

        let mut graph = FrameGraph::default();
        let scene = graph.resource(
            attachment_descriptor(extent, SCENE_FORMAT),
            ResourceScope::Transient,
        )?;
        // On a float surface the tap controls the display image's storage.
        // Both graph variants can refer to the same sprite target and bindings.
        let sdr_scope = if float {
            ResourceScope::Imported { initialized: false }
        } else {
            ResourceScope::Transient
        };
        let sdr = graph.resource(attachment_descriptor(extent, OUTPUT_FORMAT), sdr_scope)?;
        let key = prepared.sprites.key;
        let tone = PipelineRole::Display.key(key);
        let mut keys = BTreeSet::from([key, tone]);
        let contributions = contribution_passes(prepared, &mut graph, &mut keys)?;
        // A lit scene's light pass fills its light buffer, which the sprite pass reads.
        let lights = prepared
            .sprites
            .lights
            .as_ref()
            .map(|lights| {
                let buffer = graph.resource(
                    attachment_descriptor(lights.extent(extent), SCENE_FORMAT),
                    ResourceScope::Transient,
                )?;
                keys.insert(lights.key);
                graph.declare(
                    PassKey::SpriteLights,
                    body(Some(lights.key), vec![store(&buffer)]),
                );
                Ok::<_, RenderError>(buffer)
            })
            .transpose()?;
        let mut accesses = SpriteInputs::new(&prepared.sprites).reads(&mut graph)?;
        if let Some(buffer) = &lights {
            accesses.push(Access::new(buffer.clone(), 0..1, AccessKind::SampledRead));
        }
        accesses.push(store(&scene));
        let sprites = graph.declare(PassKey::Sprites, body(Some(key), accesses));
        for contribution in contributions {
            graph.dependency(contribution, sprites)?;
        }
        let interface_reads = prepared
            .interface_inputs
            .as_ref()
            .map(|inputs| inputs.reads(&mut graph))
            .transpose()?;
        let surface = surface_profile
            .map(|profile| {
                keys.insert(present::pipeline_key(generation));
                let input = if float { &scene } else { &sdr };
                let (output, mut pass) =
                    present::surface_pass(&mut graph, input, profile, generation)?;
                if float {
                    pass.accesses
                        .extend(interface_reads.iter().flatten().cloned());
                }
                Ok::<_, RenderError>((output, pass))
            })
            .transpose()?;
        let float_output = if float {
            let checkpoint = (source == CaptureSource::SceneLinear).then_some((&scene, sprites));
            Some(output_graphs(
                &mut graph,
                generation,
                &keys,
                surface.clone(),
                checkpoint,
                readback_bytes,
            )?)
        } else {
            None
        };
        let tone_pass = graph.declare(
            PassKey::DisplayReferred,
            body(
                Some(tone),
                vec![
                    Access::new(scene.clone(), 0..1, AccessKind::SampledRead),
                    store(&sdr),
                ],
            ),
        );
        let display_end = if let Some(reads) = interface_reads {
            interface::append_sdr(
                &mut graph, &mut keys, &sdr, reads, generation, tone_pass, true,
            )?
        } else {
            tone_pass
        };
        graph.validate_capabilities(capabilities)?;
        let checkpoint = if !float && source == CaptureSource::SceneLinear {
            &scene
        } else {
            &sdr
        };
        let sdr_bytes =
            u64::from(padded_row_bytes(extent, CaptureSource::Sdr)?) * u64::from(extent[1]) + 32;
        // Ordinary SDR and an EDR host recording SDR use the same transfer
        // and checkpoint. Stages writing the image belong before this copy.
        let sdr_output = output_graphs(
            &mut graph,
            generation,
            &keys,
            surface.clone(),
            Some((
                checkpoint,
                if checkpoint == &sdr {
                    display_end
                } else {
                    tone_pass
                },
            )),
            if float { sdr_bytes } else { readback_bytes },
        )?;
        let (output, float_sdr) = match float_output {
            Some(output) => (output, Some(sdr_output)),
            None => (sdr_output, None),
        };
        let has_interface = prepared.interface_inputs.is_some();
        let textures = GraphTextures::with_srgb_view(
            device,
            output.select(true).plan(),
            capabilities.recipe().map_err(RenderError::Recipe)?,
            has_interface.then_some(&sdr),
        );
        let make_view = |resource| {
            textures
                .texture(resource)
                .map(|texture| texture.create_view(&wgpu::TextureViewDescriptor::default()))
                .ok_or(RenderError::GraphPassMismatch)
        };
        let scene_view = make_view(&scene)?;
        let light_view = lights.as_ref().map(make_view).transpose()?;
        let sdr_view = if float { None } else { Some(make_view(&sdr)?) };
        let interface_view = sdr_view
            .as_ref()
            .filter(|_| has_interface)
            .map(|view| interface::sdr_view(view.texture()));
        let tone_input = prepared.tone.bind(device, &scene_view);
        let mut target = Self {
            extent,
            source,
            generation,
            textures,
            scene,
            sdr,
            lights,
            scene_view,
            sdr_view,
            interface_view,
            has_interface,
            sprite_rows_bytes: prepared.sprites.rows.size(),
            sprite_order_bytes: prepared.sprites.order.size(),
            sprites: prepared.sprites.bind(device, light_view),
            tone_input,
            output,
            float_sdr,
            surface: surface.map(|(surface, _)| surface),
            camera_centre: [0.0; 2],
            clip_scale: [1.0; 2],
            alpha: 1.0,
        };
        if float && source == CaptureSource::Sdr {
            target.enable_sdr(device);
        }
        Ok(target)
    }

    pub(crate) fn is_float(&self) -> bool {
        self.float_sdr.is_some()
    }

    pub(crate) fn capture_source(&self) -> CaptureSource {
        if !self.is_float() {
            self.source
        } else if self.sdr_view.is_some() {
            CaptureSource::Sdr
        } else if self.source == CaptureSource::SceneLinear {
            CaptureSource::SceneLinear
        } else {
            CaptureSource::Edr
        }
    }

    pub(crate) fn enable_sdr(&mut self, device: &wgpu::Device) {
        if !self.is_float() || self.sdr_view.is_some() {
            return;
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sprite 8-bit capture display image"),
            size: wgpu::Extent3d {
                width: self.extent[0],
                height: self.extent[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OUTPUT_FORMAT,
            usage: colour_usage(),
            view_formats: if self.has_interface {
                &[interface::SDR_VIEW]
            } else {
                &[]
            },
        });
        self.interface_view = self.has_interface.then(|| interface::sdr_view(&texture));
        self.sdr_view = Some(texture.create_view(&wgpu::TextureViewDescriptor::default()));
    }

    pub(crate) fn release_sdr(&mut self) {
        if self.is_float() {
            self.interface_view = None;
            self.sdr_view = None;
        }
    }

    fn graph(&self, capture: bool) -> &ExecutableGraph<SpriteGraph> {
        if let Some(output) = &self.float_sdr
            && self.sdr_view.is_some()
        {
            return output.select(capture);
        }
        self.output.select(capture)
    }

    pub(crate) fn plan(&self, capture: bool) -> &CompiledGraph {
        self.graph(capture).plan()
    }

    pub(crate) fn inspection_plan(&self, capture: bool, sprite_sdr: bool) -> &CompiledGraph {
        if sprite_sdr && let Some(output) = &self.float_sdr {
            return output.select(capture).plan();
        }
        self.output.select(capture).plan()
    }

    pub(crate) fn output(&self) -> &wgpu::TextureView {
        if self.is_float() {
            &self.scene_view
        } else {
            self.sdr_view
                .as_ref()
                .expect("8-bit target has a display image")
        }
    }

    pub(crate) fn readback(&self, device: &wgpu::Device) -> PixelReadback {
        self.readback_from(device, self.capture_source())
    }

    pub(crate) fn readback_from(
        &self,
        device: &wgpu::Device,
        source: CaptureSource,
    ) -> PixelReadback {
        PixelReadback::new(
            device,
            self.generation,
            self.extent,
            source,
            padded_row_bytes(self.extent, source).expect("validated sprite row size"),
            "sprite pixel readback",
        )
    }

    pub(crate) fn allocation(&self) -> (u32, u64) {
        let (count, bytes) = self.textures.allocation();
        if self.is_float() && self.sdr_view.is_some() {
            (
                count + 1,
                bytes + u64::from(self.extent[0]) * u64::from(self.extent[1]) * 4,
            )
        } else {
            (count, bytes)
        }
    }

    pub(crate) fn storage_report(&self) -> String {
        let pixels = u64::from(self.extent[0]) * u64::from(self.extent[1]);
        let sdr = self.sdr_view.as_ref().map_or_else(String::new, |view| {
            format!(
                "SDR output {:?} bytes={}\n",
                view.texture().format(),
                pixels * 4
            )
        });
        let light = self
            .sprites
            .light
            .as_ref()
            .map_or_else(String::new, |light| {
                let texture = light.view.texture();
                format!(
                    "sprite light buffer {:?} {}x{}\n",
                    texture.format(),
                    texture.width(),
                    texture.height()
                )
            });
        format!(
            "sprite colour {:?} bytes={}\n{sdr}{light}sprite view bytes={}\nsprite rows bytes={}\nsprite order bytes={}\nunique textures/nominal bytes={:?}",
            self.scene_view.texture().format(),
            pixels * 8,
            self.sprites.view.size(),
            self.sprite_rows_bytes,
            self.sprite_order_bytes,
            self.allocation()
        )
    }

    pub(crate) fn timing_metadata_capacity(&self) -> usize {
        self.output.select(true).plan().pass_order.len().max(
            self.float_sdr
                .as_ref()
                .map_or(0, |output| output.select(true).plan().pass_order.len()),
        )
    }

    pub(crate) fn timing_metadata(
        &self,
        record: &mut TimingRecord,
        capture: bool,
        presented: bool,
    ) {
        let plan = self.plan(capture);
        let limit = if presented {
            usize::MAX
        } else {
            plan.pre_acquire_passes.unwrap_or(usize::MAX)
        };
        record.skippable_passes(
            plan.pass_bindings()
                .filter(|(_, pass)| matches!(pass.key, Some(PassKey::Effect(_))))
                .map(|(_, pass)| Arc::clone(&pass.name)),
        );
        record.unmeasured(
            plan.pass_bindings()
                .take(limit)
                .filter(|(_, pass)| pass.kind == Some(PassKind::Copy))
                .map(|(_, pass)| Arc::clone(&pass.name)),
        );
    }
}

pub(crate) fn validate_sprite_timings(
    passes: &[PassTiming],
    presented: bool,
    float: bool,
) -> Option<(Option<f64>, Option<f64>)> {
    let get = |name| {
        passes
            .iter()
            .find(|pass| pass.name.as_ref() == name)
            .map(|pass| pass.nanoseconds)
    };
    get(pass::PASS)?;
    if !float {
        get(DISPLAY_REFERRED_PASS)?;
    }
    let present = passes
        .iter()
        .find(|pass| pass.category == TimingCategory::Surface)
        .map(|pass| pass.nanoseconds);
    (present.is_some() == presented).then(|| (present, get(crate::synthetic::CONTRIBUTION_COMPUTE)))
}

fn contribution_passes(
    prepared: &PreparedSprites,
    graph: &mut FrameGraph,
    keys: &mut BTreeSet<PipelineKey>,
) -> Result<Vec<usize>, RenderError> {
    let mut ordered = Vec::new();
    if prepared.contribution_passes.upload {
        // The contribution owns the actual copies. This imported token declares the copy stage.
        let token = graph.resource(
            ResourceDescriptor::Buffer {
                bytes: 4,
                usage: wgpu::BufferUsages::COPY_DST,
            },
            ResourceScope::Imported { initialized: true },
        )?;
        ordered.push(graph.declare(
            PassKey::ContributionUpload,
            body(None, vec![Access::new(token, 0..4, AccessKind::CopyWrite)]),
        ));
    }
    if prepared.contribution_passes.compute {
        let key = PipelineRole::ContributionCompute.key(prepared.sprites.key);
        keys.insert(key);
        ordered.push(graph.declare(PassKey::ContributionCompute, body(Some(key), Vec::new())));
    }
    let effects = prepared
        .effects
        .append(graph, prepared.sprites.key, keys, &[])?;
    if let Some(&last) = ordered.last() {
        for &simulate in &effects.simulate {
            graph.dependency(last, simulate)?;
        }
    }
    for pair in ordered.windows(2) {
        graph.dependency(pair[0], pair[1])?;
    }
    ordered.extend(effects.simulate);
    Ok(ordered)
}

fn padded_row_bytes(extent: [u32; 2], source: CaptureSource) -> Result<u32, RenderError> {
    extent[0]
        .checked_mul(source.bytes_per_pixel())
        .and_then(|value| value.checked_add(255))
        .map(|value| value / 256 * 256)
        .ok_or(RenderError::TargetExtent)
}

fn colour_usage() -> wgpu::TextureUsages {
    wgpu::TextureUsages::RENDER_ATTACHMENT
        | wgpu::TextureUsages::TEXTURE_BINDING
        | wgpu::TextureUsages::COPY_SRC
}

fn attachment_descriptor(
    [width, height]: [u32; 2],
    format: wgpu::TextureFormat,
) -> ResourceDescriptor {
    ResourceDescriptor::Texture {
        dimension: TextureKind::D2,
        width,
        height,
        layers: 1,
        mips: 1,
        samples: 1,
        format,
        usage: colour_usage(),
    }
}

fn output_graphs(
    graph: &mut FrameGraph,
    generation: u64,
    keys: &BTreeSet<PipelineKey>,
    surface: Option<(ResourceId, PassBody)>,
    checkpoint: Option<(&ResourceId, usize)>,
    readback_bytes: u64,
) -> Result<OutputGraphs, RenderError> {
    let plain =
        bind(graph.compile_surface_variant(None, generation, keys, None, surface.clone())?)?;
    let capture = if let Some((image, producer)) = checkpoint {
        let buffer = graph.resource(
            ResourceDescriptor::Buffer {
                bytes: readback_bytes,
                usage: wgpu::BufferUsages::COPY_DST,
            },
            ResourceScope::Imported { initialized: false },
        )?;
        let readback = body(
            None,
            vec![
                Access::new(image.clone(), 0..1, AccessKind::CopyRead),
                Access::new(buffer, 0..readback_bytes, AccessKind::CopyWrite),
            ],
        );
        Some(bind(graph.compile_surface_variant(
            Some((PassKey::Readback, readback)),
            generation,
            keys,
            Some(producer),
            surface,
        )?)?)
    } else {
        None
    };
    Ok(OutputGraphs { plain, capture })
}

fn store(id: &ResourceId) -> Access {
    Access::new(id.clone(), 0..1, AccessKind::AttachmentClear)
}

fn body(pipeline: Option<PipelineKey>, accesses: Vec<Access>) -> PassBody {
    PassBody {
        scope: PassScope::View(1),
        pipeline,
        accesses,
        external_side_effect: true,
    }
}

fn bind(plan: CompiledGraph) -> Result<ExecutableGraph<SpriteGraph>, RenderError> {
    let bindings = plan
        .pass_bindings()
        .map(|(id, pass)| {
            type Callback = fn(&mut RecordContext<'_>, &CompiledPass) -> Result<(), RenderError>;
            let key = pass.key.ok_or(RenderError::GraphPassMismatch)?;
            let (kind, record): (PassKind, Callback) = match key {
                PassKey::SpriteLights => (PassKind::Render, record_lights),
                PassKey::Sprites => (PassKind::Render, record_sprites),
                PassKey::DisplayReferred => (PassKind::Render, record_tone),
                PassKey::Interface => (PassKind::Render, record_interface),
                PassKey::Surface => (PassKind::Render, record_present),
                PassKey::Readback => (PassKind::Copy, record_capture),
                PassKey::ContributionUpload => (PassKind::Copy, record_upload),
                PassKey::ContributionCompute => (PassKind::Compute, record_compute),
                PassKey::Effect(index) => {
                    let index = index as usize;
                    return Ok(RecordBinding::new(
                        id,
                        PassKind::Compute,
                        move |frame, pass| record_effect(frame, index, pass),
                    ));
                }
                // 3D scene passes. Every key is listed, so a new key does not
                // compile until it is bound here or refused.
                PassKey::Opaque
                | PassKey::Display
                | PassKey::ShadowNear
                | PassKey::ShadowFar
                | PassKey::SunCascade(_)
                | PassKey::HorizonHeights
                | PassKey::AirShadow
                | PassKey::CasterCull
                | PassKey::Cluster
                | PassKey::History
                | PassKey::Exposure
                | PassKey::Stars
                | PassKey::Atmosphere(_)
                | PassKey::CameraVisibility
                | PassKey::PrepassList
                | PassKey::DepthPrepass
                | PassKey::DepthPyramid
                | PassKey::FinalCull
                | PassKey::CullingStats
                | PassKey::TemporalExposure
                | PassKey::TemporalWitness
                | PassKey::Taau
                | PassKey::MetalFx
                | PassKey::AfterOpaque(_)
                | PassKey::AfterOpaqueCopy
                | PassKey::Secondary { .. }
                | PassKey::RayStructureBuild
                | PassKey::RayTree
                | PassKey::RayReflectionView
                | PassKey::NativeProviderBefore(_)
                | PassKey::SoftSun(_)
                | PassKey::CombinedVisibility
                | PassKey::AmbientReceiver
                | PassKey::Ambient(_)
                | PassKey::ScreenOcclusion(_)
                | PassKey::ProbeVolume(_)
                | PassKey::CameraBloom(_)
                | PassKey::CameraEye
                | PassKey::LampMaps
                | PassKey::LampCasters
                | PassKey::ScreenReflectionCopy
                | PassKey::ForwardIdentity
                | PassKey::ForwardObservationCopy
                | PassKey::NativeProvider(_) => return Err(RenderError::GraphPassMismatch),
            };
            Ok(RecordBinding::new(id, kind, record))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(plan.bind(bindings)?)
}

fn record_sprites(frame: &mut RecordContext<'_>, pass: &CompiledPass) -> Result<(), RenderError> {
    let draws = frame.scene.sprites.draw(
        frame.encoder,
        pass,
        &frame.target.scene,
        &frame.target.scene_view,
        &frame.target.sprites,
        frame.timings.as_deref_mut(),
    )?;
    if let Some(stats) = frame.stats.as_deref_mut() {
        stats.draws += draws;
    }
    Ok(())
}

fn record_lights(frame: &mut RecordContext<'_>, pass: &CompiledPass) -> Result<(), RenderError> {
    let lights = frame
        .scene
        .sprites
        .lights
        .as_ref()
        .ok_or(RenderError::GraphPassMismatch)?;
    let (Some(resource), Some(bindings)) = (&frame.target.lights, &frame.target.sprites.light)
    else {
        return Err(RenderError::GraphPassMismatch);
    };
    lights.draw(
        frame.encoder,
        pass,
        resource,
        bindings,
        frame.timings.as_deref_mut(),
    )
}

fn record_tone(frame: &mut RecordContext<'_>, pass: &CompiledPass) -> Result<(), RenderError> {
    frame.scene.tone.encode(
        frame.encoder,
        frame.target.generation,
        pass,
        GraphColorAttachment {
            resource: &frame.target.sdr,
            range: 0..1,
            view: frame
                .target
                .sdr_view
                .as_ref()
                .ok_or(RenderError::GraphPassMismatch)?,
            clear: wgpu::Color::BLACK,
        },
        &frame.target.tone_input,
        frame.timings.as_deref_mut(),
    )
}

fn record_interface(frame: &mut RecordContext<'_>, pass: &CompiledPass) -> Result<(), RenderError> {
    let interface = frame.interface.ok_or(RenderError::GraphPassMismatch)?;
    let view = frame
        .target
        .interface_view
        .as_ref()
        .ok_or(RenderError::GraphPassMismatch)?;
    interface.encode_sdr(
        frame.encoder,
        pass,
        GraphColorAttachment {
            resource: &frame.target.sdr,
            range: 0..1,
            view,
            clear: wgpu::Color::BLACK,
        },
        frame.timings.as_deref_mut(),
    )
}

fn record_capture(frame: &mut RecordContext<'_>, _: &CompiledPass) -> Result<(), RenderError> {
    let readback = frame.readback.as_deref_mut().ok_or(RenderError::Readback)?;
    let view = if frame.target.capture_source() == CaptureSource::SceneLinear {
        &frame.target.scene_view
    } else {
        frame
            .target
            .sdr_view
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?
    };
    readback.copy_texture(frame.encoder, view.texture(), None)
}

fn record_present(frame: &mut RecordContext<'_>, pass: &CompiledPass) -> Result<(), RenderError> {
    let (presenter, binding, view, extent) = frame.surface.ok_or(RenderError::GraphPassMismatch)?;
    let resource = frame
        .target
        .surface
        .as_ref()
        .ok_or(RenderError::GraphPassMismatch)?;
    if frame.target.is_float() {
        presenter
            .validate_output(binding, view, extent)
            .map_err(RenderError::Present)?;
        return frame
            .scene
            .tone
            .float()
            .ok_or(RenderError::GraphPassMismatch)?
            .encode(
                frame.encoder,
                pass,
                (frame.target.generation, &frame.target.tone_input, None),
                GraphColorAttachment {
                    resource,
                    range: 0..1,
                    view,
                    clear: wgpu::Color::BLACK,
                },
                frame.timings.as_deref_mut(),
                (presenter, binding),
                frame.interface,
            );
    }
    presenter
        .encode_compiled(
            frame.encoder,
            binding,
            view,
            extent,
            frame.timings.as_deref_mut(),
            pass,
            resource,
        )
        .map_err(RenderError::Present)
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "all graph callbacks share one signature"
)]
fn record_upload(frame: &mut RecordContext<'_>, _: &CompiledPass) -> Result<(), RenderError> {
    if let Some((entry, time)) = frame.contribution.as_deref_mut().zip(frame.frame.as_ref()) {
        entry.encode_upload(frame.encoder, time);
    }
    Ok(())
}

fn record_compute(frame: &mut RecordContext<'_>, pass: &CompiledPass) -> Result<(), RenderError> {
    if let Some((entry, time)) = frame.contribution.as_deref_mut().zip(frame.frame.as_ref()) {
        if entry.computes(time) {
            let mut compute = pass
                .begin_compute(
                    frame.encoder,
                    frame.target.generation,
                    frame.timings.as_deref_mut(),
                )?
                .ok_or(RenderError::GraphPassMismatch)?;
            entry.encode_compute(&mut compute, time);
        }
        entry.encode_after_compute(frame.encoder);
    }
    Ok(())
}

fn record_effect(
    frame: &mut RecordContext<'_>,
    index: usize,
    pass: &CompiledPass,
) -> Result<(), RenderError> {
    if let Some((entry, time)) = frame.contribution.as_deref_mut().zip(frame.frame.as_ref())
        && !time.time.capture
        && entry.effect_runs(index, time)
    {
        let mut compute = pass
            .begin_compute(
                frame.encoder,
                frame.target.generation,
                frame.timings.as_deref_mut(),
            )?
            .ok_or(RenderError::GraphPassMismatch)?;
        entry.encode_effect(index, &mut compute, time);
        drop(compute);
        entry.encode_effect_readback(index, frame.encoder);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
