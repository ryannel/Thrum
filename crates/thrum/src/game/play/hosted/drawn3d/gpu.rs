//! The contribution that draws a picture's records over the finished scene, before it is rebuilt at
//! the window's size: decals first, on what they lie on, and then everything that hangs in the air.
use std::sync::Arc;

use thrum_render::{
    atmosphere::EnvironmentProducts,
    binding,
    contribution::{
        AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, ContributionFrame, ContributionPasses,
        EffectCadence, EffectGraph, QualityError, QualityInvalidation, QualityKnob,
        QualitySettings, SceneContribution, SceneDrawStage, SceneSurface,
    },
    memory::MemoryHeld,
    runtime::{DeviceSite, FrameError, PipelineInput, RenderPipeline},
    timing::{ContributedPass, PassOwners},
};

use super::{Batch, DECALS, Mark, Ordering, Picture, Quad, Shared};

pub(super) const PASS: &str = "particles and decals";
/// The name of the control by which fewer particles are thrown, on a device that cannot keep up.
const THROWN: &str = "particles.thrown_percent";

pub(super) struct Drawer {
    shared: Arc<Shared>,
    capacity: u32,
    quality: QualitySettings,
    gpu: Option<Gpu>,
    /// What this picture draws.
    quads: Vec<Batch>,
    marks: Vec<Batch>,
}

/// What a device holds.
struct Gpu {
    queue: wgpu::Queue,
    device_generation: u64,
    environment: EnvironmentProducts,
    draw_quads: RenderPipeline,
    draw_marks: RenderPipeline,
    layout: PipelineInput<wgpu::BindGroupLayout>,
    quads: wgpu::Buffer,
    marks: wgpu::Buffer,
    numbers: wgpu::Buffer,
    sampler: wgpu::Sampler,
    /// Stands in for a sheet where nothing reads one.
    blank: wgpu::TextureView,
    /// One without a sheet, and then one for each of the `sheets`.
    groups: Vec<wgpu::BindGroup>,
    /// What the last picture was written for.
    sheets: Option<Arc<thrum_render::sprite::SpriteSheetPublication>>,
    device: DeviceSite,
}

fn pass() -> AfterOpaquePass {
    AfterOpaquePass {
        name: PASS.into(),
        kind: AfterOpaqueKind::Render,
        cadence: EffectCadence::Skippable,
        accesses: Vec::new(),
        depth: true,
        write_depth: false,
        refraction: false,
        images: AfterOpaqueImages::None,
    }
}

fn entries() -> [wgpu::BindGroupLayoutEntry; 5] {
    let (vertex, fragment) = (wgpu::ShaderStages::VERTEX, wgpu::ShaderStages::FRAGMENT);
    [
        binding::storage(0, vertex, true, size_of::<Quad>() as u64),
        binding::storage(1, vertex, true, size_of::<Mark>() as u64),
        binding::uniform(2, vertex | fragment, 16),
        binding::texture(
            3,
            fragment,
            wgpu::TextureSampleType::Float { filterable: true },
            wgpu::TextureViewDimension::D2Array,
        ),
        binding::sampler(4, fragment, wgpu::SamplerBindingType::Filtering),
    ]
}

/// The shader of the quads and the decals. The `lent` parts are the scene's own.
pub(super) fn source(environment: &str, sun_visibility: &str, clouds: bool) -> String {
    let sun = if clouds {
        "fn scene_sun(at: vec3<f32>) -> vec3<f32> { return sun_irradiance(at) * cloud_factor(at); }"
    } else {
        "fn scene_sun(at: vec3<f32>) -> vec3<f32> { return sun_irradiance(at); }"
    };
    [
        environment,
        sun_visibility,
        sun,
        include_str!("scene.wgsl"),
        include_str!("quads.wgsl"),
        include_str!("decals.wgsl"),
    ]
    .join("\n")
}

impl Drawer {
    pub(super) fn new(shared: Arc<Shared>, capacity: u32) -> Self {
        Self {
            shared,
            capacity: capacity.max(1),
            quality: QualitySettings::new(vec![QualityKnob {
                name: THROWN.into(),
                effect: "Parts of a hundred of the asked particles that new bursts and streams throw",
                value: 100,
                range: 10..=100,
                invalidation: QualityInvalidation::None,
                governor_steps: Some([100, 60, 30]),
            }])
            .expect("one control inside its range"),
            gpu: None,
            quads: Vec::new(),
            marks: Vec::new(),
        }
    }

    fn prepare(&self, surface: &SceneSurface<'_>) -> Result<Gpu, FrameError> {
        let device = surface.device;
        let own = entries();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(PASS),
            entries: &own,
        });
        let pass = pass();
        let environment = surface
            .environment_products_for_receiver(&[&[&pass.input_entries(), &own]])
            .ok_or(FrameError::InvalidState("Draw3d needs a scene with a sky"))?;
        let text = source(
            &environment.shader_source_in(2),
            surface.point_sun_visibility_shader(true),
            surface.sun_optical_depth,
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(PASS),
            source: wgpu::ShaderSource::Wgsl(text.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(PASS),
            bind_group_layouts: &[
                Some(surface.view_layout),
                Some(&pass.input_layout(device)),
                Some(&environment.layout),
                Some(&layout),
            ],
            immediate_size: 0,
        });
        let pipeline = |label, [vertex, fragment]: [&str; 2], cull_mode, targets: &[_]| {
            device.render(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vertex),
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    cull_mode,
                    ..wgpu::PrimitiveState::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fragment),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let over = |format, write_mask| {
            Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask,
            })
        };
        let [colour, motion, reactive] = surface.color_formats;
        let colour = over(colour, wgpu::ColorWrites::COLOR);
        // A mark takes the motion of what it is on. No more is written of it than its colour.
        let kept = |format| {
            Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::empty(),
            })
        };
        let buffer = |label, size: usize, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let bytes = u64::from(self.capacity) * size_of::<Quad>() as u64;
        if bytes > surface.limits.max_storage_buffer_binding_size {
            return Err(FrameError::InvalidState(
                "a scene's max_particles is more than this device can draw",
            ));
        }
        let mut gpu = Gpu {
            queue: surface.queue.clone(),
            device_generation: surface.generation,
            draw_quads: pipeline(
                "particles and lines",
                ["quad_vertex", "quad_fragment"],
                None,
                &[
                    colour.clone(),
                    over(motion, wgpu::ColorWrites::ALL),
                    over(reactive, wgpu::ColorWrites::ALL),
                ],
            ),
            // The far sides of a box show when the eye is inside it too.
            draw_marks: pipeline(
                "decals",
                ["mark_vertex", "mark_fragment"],
                Some(wgpu::Face::Front),
                &[colour, kept(motion), kept(reactive)],
            ),
            quads: buffer(
                "particles and lines",
                self.capacity as usize * size_of::<Quad>(),
                wgpu::BufferUsages::STORAGE,
            ),
            marks: buffer(
                "decals",
                DECALS * size_of::<Mark>(),
                wgpu::BufferUsages::STORAGE,
            ),
            numbers: buffer("a picture's numbers", 16, wgpu::BufferUsages::UNIFORM),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(PASS),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..wgpu::SamplerDescriptor::default()
            }),
            blank: device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("no sheet"),
                    size: wgpu::Extent3d::default(),
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..wgpu::TextureViewDescriptor::default()
                }),
            groups: Vec::new(),
            sheets: None,
            device: device.clone(),
            environment,
            layout,
        };
        gpu.groups = vec![gpu.group(&gpu.blank)];
        Ok(gpu)
    }
}

impl Gpu {
    fn group(&self, sheet: &wgpu::TextureView) -> wgpu::BindGroup {
        let resources = [
            self.quads.as_entire_binding(),
            self.marks.as_entire_binding(),
            self.numbers.as_entire_binding(),
            wgpu::BindingResource::TextureView(sheet),
            wgpu::BindingResource::Sampler(&self.sampler),
        ];
        let entries: Vec<_> = (0..)
            .zip(resources)
            .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
            .collect();
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(PASS),
            layout: &self.layout,
            entries: &entries,
        })
    }

    fn upload(&mut self, picture: &Picture, capacity: u32, tall: u32) {
        let same = match (&picture.sheets, &self.sheets) {
            (Some(new), Some(old)) => Arc::ptr_eq(new, old),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.groups.truncate(1);
            let sheets = picture.sheets.iter().flat_map(|offered| &offered.sheets);
            // Sheets of a device that is gone cannot be read on this one.
            if picture
                .sheets
                .as_ref()
                .is_some_and(|offered| offered.device_generation == self.device_generation)
            {
                let groups: Vec<_> = sheets.map(|page| self.group(&page.view)).collect();
                self.groups.extend(groups);
            }
            self.sheets.clone_from(&picture.sheets);
        }
        let quads = &picture.quads[..picture.quads.len().min(capacity as usize)];
        self.queue
            .write_buffer(&self.quads, 0, bytemuck::cast_slice(quads));
        self.queue
            .write_buffer(&self.marks, 0, bytemuck::cast_slice(&picture.marks));
        #[expect(clippy::cast_precision_loss, reason = "a picture's height in pixels")]
        let pixel = 1.0 / tall.max(1) as f32;
        let numbers = [pixel, 0.0, 0.0, 0.0];
        self.queue
            .write_buffer(&self.numbers, 0, bytemuck::bytes_of(&numbers));
    }

    fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &RenderPipeline,
        corners: u32,
        batches: &[Batch],
    ) {
        if batches.is_empty() {
            return;
        }
        pass.set_pipeline(pipeline);
        for batch in batches {
            let group = batch.sheet.map_or(0, |sheet| sheet + 1);
            if let Some(group) = self.groups.get(group) {
                pass.set_bind_group(3, group, &[]);
                pass.draw(0..corners, batch.records.clone());
            }
        }
    }
}

impl SceneContribution for Drawer {
    fn pass_owners(&self, pass: ContributedPass) -> PassOwners {
        match pass {
            ContributedPass::Upload | ContributedPass::AfterOpaque(_) => {
                PassOwners::system("particles")
            }
            // It draws in a pass of its own, never in the scene's.
            _ => PassOwners::none(),
        }
    }

    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: true,
            compute: false,
        }
    }

    fn draw_stages(&self) -> Vec<SceneDrawStage> {
        Vec::new()
    }

    fn effect_graph(&self) -> EffectGraph {
        EffectGraph {
            late_sun_visibility: true,
            after_opaque: vec![pass()],
            ..EffectGraph::default()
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
        let gpu = self.prepare(surface)?;
        Ok(thrum_render::contribution::ContributionCandidate::new(
            self.passes(),
            self.effect_graph(),
            move |drawer: &mut Self| drawer.gpu = Some(gpu),
        ))
    }

    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        self.gpu = Some(self.prepare(surface)?);
        Ok(())
    }

    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, frame: &ContributionFrame) {
        let picture = self.shared.picture();
        self.quads.clone_from(&picture.batches);
        self.marks.clone_from(&picture.mark_batches);
        if let Some(gpu) = &mut self.gpu
            && !(self.quads.is_empty() && self.marks.is_empty())
        {
            gpu.upload(&picture, self.capacity, frame.render_extent[1]);
        }
    }

    fn after_opaque_runs(&self, _: usize, _: &ContributionFrame) -> bool {
        !(self.quads.is_empty() && self.marks.is_empty())
    }

    fn draw_after_opaque(
        &self,
        _: usize,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &ContributionFrame,
    ) {
        let Some(gpu) = &self.gpu else { return };
        let light = gpu.environment.group(frame.exposure_side);
        pass.set_bind_group(2, light.expect("exposure side"), &[]);
        gpu.draw(pass, &gpu.draw_marks, 14, &self.marks);
        gpu.draw(pass, &gpu.draw_quads, 4, &self.quads);
    }

    fn quality_knobs(&self) -> Vec<QualityKnob> {
        self.quality.knobs().to_vec()
    }

    fn set_quality_knob(&mut self, name: &str, value: u32) -> Result<(), QualityError> {
        self.quality.set(name, value)
    }

    fn commit_quality_knobs(&mut self) -> QualityInvalidation {
        let changed = self.quality.commit();
        let thrown = self.quality.knobs()[0].value;
        self.shared.thrown.store(thrown, Ordering::Relaxed);
        changed
    }

    fn memory(&self) -> Vec<MemoryHeld> {
        let parts = self.gpu.iter().flat_map(|gpu| {
            [
                ("particles and lines".into(), gpu.quads.size()),
                ("decals".into(), gpu.marks.size()),
            ]
        });
        vec![MemoryHeld {
            owner: "particles".into(),
            parts: parts.collect(),
            missing: None,
        }]
    }
}
