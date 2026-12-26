//! Light that has bounced, held by probes round the camera.
//!
//! Nested grids of probes follow the camera ([`math`]). A picture takes one step, which updates one
//! in eight of them, and some out of their turn where the light changes: it asks for their rays, blends the
//! light those find into what the probes hold and moves probes out of solids. The next picture is lit by it,
//! so the step runs beside the last passes of this one and nothing waits for it. Where no light from before
//! can be right a fill comes before the picture instead, so that the first one of a room is lit. What
//! traces the rays, the device's hardware or a shader, is the affair of `raytrace::RayBatch`.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::mem::offset_of;

use glam::{Vec2, Vec3};

use crate::atmosphere::EnvironmentProducts;
use crate::binding;
use crate::contribution::{QualityInvalidation, QualityKnob, QualitySettings};
use crate::graph::{
    Access, AccessKind, CompiledPass, FrameGraph, PassBody, PassScope, PipelineKey,
    ResourceDescriptor, ResourceId, ResourceScope,
};
use crate::pass_key::{PassKey, PipelineRole};
use crate::runtime::DeviceSite;
use crate::shaders::{Shader, wgsl};
use crate::synthetic::contributed::RayInputs;
use crate::synthetic::raytrace::{
    HitRadianceProducts, RayBatch, RayBatchConfig, RayBatchRequest, RayBatchResult,
};
use crate::synthetic::{RenderError, SceneContext};

pub(crate) mod math;
pub(crate) use math::{
    ATLAS_HEIGHT, ATLAS_WIDTH, CASCADE_COUNT_U32, DISTANCE_INTERIOR, IRRADIANCE_INTERIOR,
    MAX_STEPS, PROBES_PER_STEP, ProbeState, ProbeVolumeConfig, ProbeVolumeRecord, RAYS_PER_PROBE,
    RAYS_PER_STEP, TOTAL_PROBES, VolumeSchedule,
};

/// Named compute passes for the probe volume.
pub(crate) const GENERATE_PASS: &str = "probe volume generate";
pub(crate) const TRACE_PASS: &str = crate::synthetic::raytrace::batch::TRACE_PASS;
pub(crate) const BLEND_PASS: &str = "probe volume blend";
pub(crate) const WRITE_PASS: &str = "probe volume write";
pub(crate) const FILL_PASS: &str = "probe volume fill";

/// Bytes from one step's configuration to the next: every device can bind a uniform there.
const CONFIG_STRIDE: usize = 256;
/// Where the probes' places are in the volume's record.
const PLACES_AT: u64 = offset_of!(ProbeVolumeRecord, places) as u64;
const ATLAS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const ATLAS_USAGE: wgpu::TextureUsages =
    wgpu::TextureUsages::TEXTURE_BINDING.union(wgpu::TextureUsages::STORAGE_BINDING);
/// Bytes of the rays that a step asks for, of what they find, and of the light and the distances
/// that wait for the atlas.
const REQUEST_BYTES: u64 = RAYS_PER_STEP as u64 * size_of::<RayBatchRequest>() as u64;
const RESULT_BYTES: u64 = RAYS_PER_STEP as u64 * size_of::<RayBatchResult>() as u64;
const STAGED_LIGHT_BYTES: u64 =
    PROBES_PER_STEP as u64 * (IRRADIANCE_INTERIOR * IRRADIANCE_INTERIOR) as u64 * 16;
const STAGED_DISTANCE_BYTES: u64 =
    PROBES_PER_STEP as u64 * (DISTANCE_INTERIOR * DISTANCE_INTERIOR) as u64 * 4;

/// Compute stage inside the scene frame graph.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) enum Stage {
    Generate,
    Trace,
    Blend,
    Write,
    /// The steps of a fill, before the picture's surfaces are lit. In most pictures there are none.
    Fill,
}

impl Stage {
    pub(crate) const fn slot(self) -> u32 {
        match self {
            Self::Generate => 0,
            Self::Trace => 1,
            Self::Blend => 2,
            Self::Write => 3,
            Self::Fill => 4,
        }
    }

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Generate => GENERATE_PASS,
            Self::Trace => TRACE_PASS,
            Self::Blend => BLEND_PASS,
            Self::Write => WRITE_PASS,
            Self::Fill => FILL_PASS,
        }
    }
}

/// What the fill leaves in the frame graph for the picture's own step.
pub(super) struct GraphResources {
    scene: Access,
    /// The atlas as the picture's surfaces read it.
    atlas: ResourceId,
    fill: usize,
}

/// The sizes of the volume for its shaders, with the records and the places that go by them.
fn records_wgsl() -> String {
    let [x, y, z] = math::GRID_DIMS;
    let mut source = format!(
        "const PROBE_GRID: vec3<u32> = vec3<u32>({x}u, {y}u, {z}u);\n\
         const PROBE_ATLAS_SIZE: vec2<u32> = vec2<u32>({ATLAS_WIDTH}u, {ATLAS_HEIGHT}u);\n\
         const PROBE_REACH: f32 = {:?};\n\
         const PROBE_NORMAL_BIAS: f32 = {:?};\n",
        math::REACH,
        math::NORMAL_BIAS,
    );
    for (name, size) in [
        ("PROBES_IN_CASCADE", math::PROBES_PER_CASCADE),
        ("PROBE_COUNT", TOTAL_PROBES),
        ("PROBES_HURRIED", math::HURRIED),
        ("PROBE_TURN", math::UPDATE_STRIDE),
        ("PROBE_RAYS", RAYS_PER_PROBE),
        ("PROBE_LIGHT_SIDE", IRRADIANCE_INTERIOR),
        ("PROBE_LIGHT_TILE", math::IRRADIANCE_TILE),
        ("PROBE_LIGHT_ROW", math::IRRADIANCE_ROW),
        ("PROBE_DISTANCE_SIDE", DISTANCE_INTERIOR),
        ("PROBE_DISTANCE_TILE", math::DISTANCE_TILE),
    ] {
        let _ = writeln!(source, "const {name}: u32 = {size}u;");
    }
    source + wgsl!("synthetic/probe_volume/records.wgsl")
}

/// The source of one of a step's shaders, which starts with the volume's records.
pub(crate) fn step_wgsl(parts: &[&str]) -> String {
    let mut source = records_wgsl();
    for part in parts {
        source.push('\n');
        source.push_str(part);
    }
    source
}

/// How the invocations that read the volume divide the eight probes round a place.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Readers {
    /// Each reads all of them.
    Alone,
    /// The four pixels of a quad read two each. The shader holds `forward/quad.wgsl`.
    Quad,
}

/// WGSL that binds the probe volume in `group` and reads its light. The places are those of the
/// volume, its atlas and its sampler.
#[must_use]
pub(crate) fn read_wgsl(
    group: u32,
    [volume, atlas, sampler]: [u32; 3],
    readers: Readers,
) -> String {
    let readers = match readers {
        Readers::Alone => wgsl!("synthetic/probe_volume/alone.wgsl"),
        Readers::Quad => wgsl!("synthetic/probe_volume/in_quad.wgsl"),
    };
    format!(
        "{}\n\
         @group({group}) @binding({volume}) var<storage, read> probe_volume: ProbeVolume;\n\
         @group({group}) @binding({atlas}) var probe_atlas: texture_2d_array<f32>;\n\
         @group({group}) @binding({sampler}) var probe_sampler: sampler;\n{}\n{readers}\n{}",
        records_wgsl(),
        wgsl!("synthetic/probe_volume/atlas.wgsl"),
        wgsl!("synthetic/probe_volume/read.wgsl")
    )
}

/// WGSL helper supplied to `RAY-TRACING`'s batch provider so ray hits evaluate the
/// exact same `probe_irradiance(world_point, world_normal, seen_from, fallback)` as the forward
/// light step. Ray hits pass `vec3(0.0)` as the fallback, so that
/// a closed room never takes its first bounce from the open sky.
#[must_use]
pub(crate) fn hit_indirect_wgsl(group: u32) -> String {
    format!(
        "{}\n\
         fn ray_hit_indirect_irradiance(world_point: vec3<f32>, world_normal: vec3<f32>, seen_from: vec3<f32>) -> vec3<f32> {{\n\
             return probe_irradiance(world_point, world_normal, seen_from, vec3<f32>(0.0));\n\
         }}\n",
        read_wgsl(group, [0, 1, 2], Readers::Alone),
    )
}

/// Where the forward light group binds the volume, its atlas and its sampler.
pub(in crate::synthetic) const FORWARD_SLOTS: [u32; 3] = [
    crate::light_group::PROBE_VOLUME,
    crate::light_group::PROBE_ATLAS,
    crate::light_group::PROBE_SAMPLER,
];

/// What a reader of the volume binds: one storage buffer, one image and a sampler.
fn reader_layout(
    [volume, atlas, sampler]: [u32; 3],
    stage: wgpu::ShaderStages,
) -> [wgpu::BindGroupLayoutEntry; 3] {
    [
        binding::storage(volume, stage, true, size_of::<ProbeVolumeRecord>() as u64),
        atlas_layout(atlas, stage),
        binding::sampler(sampler, stage, wgpu::SamplerBindingType::Filtering),
    ]
}

fn atlas_layout(at: u32, stage: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    binding::texture(
        at,
        stage,
        wgpu::TextureSampleType::Float { filterable: true },
        wgpu::TextureViewDimension::D2Array,
    )
}

/// Layout entries for the probe volume in the forward light group.
pub(in crate::synthetic) fn forward_layout_entries() -> [wgpu::BindGroupLayoutEntry; 3] {
    // A late draw asks once for each particle, in its vertex stage.
    reader_layout(FORWARD_SLOTS, wgpu::ShaderStages::VERTEX_FRAGMENT)
}

impl ProbeVolume {
    /// The volume's bindings in the forward light group.
    pub(in crate::synthetic) fn forward_light_bindings(&self) -> [wgpu::BindGroupEntry<'_>; 3] {
        reader_entries(
            FORWARD_SLOTS,
            &self.volume_buffer,
            &self.atlas,
            &self.sampler,
        )
    }
}

fn reader_entries<'a>(
    slots: [u32; 3],
    volume: &'a wgpu::Buffer,
    atlas: &'a wgpu::TextureView,
    sampler: &'a wgpu::Sampler,
) -> [wgpu::BindGroupEntry<'a>; 3] {
    let bound = [
        volume.as_entire_binding(),
        wgpu::BindingResource::TextureView(atlas),
        wgpu::BindingResource::Sampler(sampler),
    ];
    std::array::from_fn(|at| wgpu::BindGroupEntry {
        binding: slots[at],
        resource: bound[at].clone(),
    })
}

/// GPU resources and compute pipelines for the cascaded probe volume.
pub(in crate::synthetic) struct ProbeVolume {
    /// How many probes a picture updates, which gives way when a frame is late.
    pub(in crate::synthetic) settings: QualitySettings,
    schedule: VolumeSchedule,
    /// The probes that each step of the pending picture updates, how many of them are out of their turn,
    /// and the rays for each.
    steps: Vec<[u32; 3]>,
    /// Whether those steps fill the volume for this very picture.
    fills: bool,
    config_buffer: wgpu::Buffer,
    /// A [`ProbeVolumeRecord`].
    volume_buffer: wgpu::Buffer,
    atlas: wgpu::TextureView,
    sampler: wgpu::Sampler,
    enter: ComputeStep,
    choose: ComputeStep,
    generate: ComputeStep,
    ray_batch: RayBatch,
    ray_batch_group: wgpu::BindGroup,
    read_group: wgpu::BindGroup,
    blend: ComputeStep,
    write: ComputeStep,
    memory_bytes: u64,
}

/// One of a step's own passes. Its first binding is the step's configuration.
struct ComputeStep {
    pipeline: crate::runtime::ComputePipeline,
    group: wgpu::BindGroup,
}

impl ComputeStep {
    /// `bound` is what the shader binds after the configuration, in order.
    fn new(
        device: &DeviceSite,
        pass: &'static str,
        (shader, entry_point): (Shader, &'static str),
        config: &wgpu::Buffer,
        bound: Vec<(wgpu::BindGroupLayoutEntry, wgpu::BindingResource<'_>)>,
    ) -> Self {
        let (mut layout, mut resources) = (vec![step_config_layout()], vec![step_config(config)]);
        for (entry, resource) in bound {
            layout.push(entry);
            resources.push(resource);
        }
        for (entry, at) in layout.iter_mut().zip(0..) {
            entry.binding = at;
        }
        let layout = device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(pass),
                entries: &layout,
            })
            .into_raw();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(pass),
            layout: &layout,
            entries: &resources
                .into_iter()
                .zip(0..)
                .map(|(resource, binding)| wgpu::BindGroupEntry { binding, resource })
                .collect::<Vec<_>>(),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(pass),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some(pass),
            layout: Some(&pipeline_layout),
            module: &shader.compile(device, pass),
            entry_point: Some(entry_point),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self { pipeline, group }
    }

    fn dispatch(&self, pass: &mut wgpu::ComputePass<'_>, step: u32, groups: u32) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[step]);
        pass.dispatch_workgroups(groups, 1, 1);
    }
}

impl ProbeVolume {
    pub(in crate::synthetic) fn new(
        device: &DeviceSite,
        queue: &wgpu::Queue,
        environment: EnvironmentProducts,
        hit_radiance: &HitRadianceProducts,
    ) -> Self {
        let settings = QualitySettings::new(vec![QualityKnob {
            name: "light probe updates".into(),
            effect: "Probes of bounced light updated for each picture; with fewer it follows a change later",
            value: math::UPDATES[0],
            range: math::UPDATES[2]..=math::UPDATES[0],
            invalidation: QualityInvalidation::None,
            governor_steps: Some(math::UPDATES),
        }])
        .expect("valid light probe control");
        let vis = wgpu::ShaderStages::COMPUTE;
        let mut memory_bytes = 0;
        let mut buffer = |label, size, usage| {
            memory_bytes += size;
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let uniform = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
        let storage = wgpu::BufferUsages::STORAGE;
        let config_buffer = buffer(
            "probe volume config",
            CONFIG_STRIDE as u64 * u64::from(MAX_STEPS),
            uniform,
        );
        let batch_config = buffer(
            "probe ray batch config",
            size_of::<RayBatchConfig>() as u64,
            uniform,
        );
        let volume_buffer = buffer(
            "probe volume",
            size_of::<ProbeVolumeRecord>() as u64,
            storage | wgpu::BufferUsages::COPY_DST,
        );
        let states = buffer(
            "probe states",
            size_of::<ProbeState>() as u64 * u64::from(TOTAL_PROBES),
            storage,
        );
        let requests = buffer("probe ray requests", REQUEST_BYTES, storage);
        let results = buffer("probe ray results", RESULT_BYTES, storage);
        let staged_light = buffer("probe staged irradiance", STAGED_LIGHT_BYTES, storage);
        let staged_distance = buffer("probe staged distance", STAGED_DISTANCE_BYTES, storage);
        let rays = RayBatchConfig {
            ray_count: RAYS_PER_STEP,
            ..Default::default()
        };
        queue.write_buffer(&batch_config, 0, bytemuck::bytes_of(&rays));

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("probe atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_WIDTH,
                height: ATLAS_HEIGHT,
                depth_or_array_layers: CASCADE_COUNT_U32,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: ATLAS_FORMAT,
            usage: ATLAS_USAGE,
            view_formats: &[],
        });
        memory_bytes += crate::memory::texture_bytes(&texture);
        let atlas = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("probe atlas"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("probe atlas sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // What the rays read of the volume at the points they hit.
        let read_layout = device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("probe volume read layout"),
                entries: &reader_layout([0, 1, 2], vis),
            })
            .into_raw();
        let read_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("probe volume read bindings"),
            layout: &read_layout,
            entries: &reader_entries([0, 1, 2], &volume_buffer, &atlas, &sampler),
        });
        let ray_batch = RayBatch::new(
            device,
            environment,
            hit_radiance,
            &read_layout,
            &hit_indirect_wgsl(3),
        );
        let ray_batch_group =
            ray_batch.create_batch_group(device, &batch_config, &requests, &results);

        let places = || {
            wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &volume_buffer,
                offset: PLACES_AT,
                size: None,
            })
        };
        // An entry's place is its place in the list.
        let held = |read_only, least: usize| binding::storage(0, vis, read_only, least as u64);
        let image = || wgpu::BindingResource::TextureView(&atlas);
        let [enter, choose, generate] = ["enter", "choose", "main"].map(|entry_point| {
            ComputeStep::new(
                device,
                GENERATE_PASS,
                (Shader::ProbeVolumeGenerate, entry_point),
                &config_buffer,
                vec![
                    (
                        held(false, size_of::<ProbeState>()),
                        states.as_entire_binding(),
                    ),
                    (
                        held(false, size_of::<ProbeVolumeRecord>()),
                        volume_buffer.as_entire_binding(),
                    ),
                    (
                        held(false, size_of::<RayBatchRequest>()),
                        requests.as_entire_binding(),
                    ),
                ],
            )
        });
        let blend = ComputeStep::new(
            device,
            BLEND_PASS,
            (Shader::ProbeVolumeBlend, "main"),
            &config_buffer,
            vec![
                (
                    held(false, size_of::<ProbeState>()),
                    states.as_entire_binding(),
                ),
                (held(false, 4), places()),
                (
                    held(true, size_of::<RayBatchRequest>()),
                    requests.as_entire_binding(),
                ),
                (
                    held(true, size_of::<RayBatchResult>()),
                    results.as_entire_binding(),
                ),
                (atlas_layout(0, vis), image()),
                (
                    binding::sampler(0, vis, wgpu::SamplerBindingType::Filtering),
                    wgpu::BindingResource::Sampler(&sampler),
                ),
                (held(false, 16), staged_light.as_entire_binding()),
                (held(false, 4), staged_distance.as_entire_binding()),
            ],
        );
        let write = ComputeStep::new(
            device,
            WRITE_PASS,
            (Shader::ProbeVolumeWrite, "main"),
            &config_buffer,
            vec![
                (held(true, 16), staged_light.as_entire_binding()),
                (held(true, 4), staged_distance.as_entire_binding()),
                (
                    binding::storage_texture(
                        0,
                        vis,
                        wgpu::StorageTextureAccess::WriteOnly,
                        ATLAS_FORMAT,
                        wgpu::TextureViewDimension::D2Array,
                    ),
                    image(),
                ),
            ],
        );
        Self {
            settings,
            schedule: VolumeSchedule::new(),
            steps: Vec::new(),
            fills: false,
            config_buffer,
            volume_buffer,
            atlas,
            sampler,
            enter,
            choose,
            generate,
            ray_batch,
            ray_batch_group,
            read_group,
            blend,
            write,
            memory_bytes,
        }
    }

    pub(in crate::synthetic) fn memory_bytes(&self) -> u64 {
        self.memory_bytes
    }

    /// The rays of a picture that fills nothing.
    pub(in crate::synthetic) fn rays_per_frame(&self) -> u32 {
        math::updates(self.settings.knobs()[0].value) * RAYS_PER_PROBE
    }

    /// Prepare the pending picture's steps without committing state until `submitted()`. `sky` is the
    /// way to the Sun, the light it gives and which sky the overlay draws.
    pub(in crate::synthetic) fn update(
        &mut self,
        queue: &wgpu::Queue,
        camera: Vec3,
        cut: bool,
        sky: (Vec3, Vec3, Vec2),
    ) {
        let updates = self.settings.knobs()[0].value;
        let configs = self.schedule.prepare(camera, cut, sky, updates);
        let mut slots = vec![[0_u8; CONFIG_STRIDE]; configs.len()];
        for (slot, config) in slots.iter_mut().zip(&configs) {
            slot[..size_of::<ProbeVolumeConfig>()].copy_from_slice(bytemuck::bytes_of(config));
        }
        queue.write_buffer(&self.config_buffer, 0, slots.as_flattened());
        queue.write_buffer(
            &self.volume_buffer,
            offset_of!(ProbeVolumeRecord, eye) as u64,
            bytemuck::bytes_of(&camera.extend(0.0).to_array()),
        );
        self.fills = configs[0].filling == 1;
        self.steps.clear();
        self.steps.extend(
            configs
                .iter()
                .map(|step| [step.probes(), step.hurried(), step.rays]),
        );
    }

    /// Take none of the steps that `update` prepared, for a capture that is never committed: it reads
    /// the light as the last picture left it. Where the probes hold none, or another place's, the
    /// capture fills them for itself and the next picture fills them again.
    pub(in crate::synthetic) fn hold(&mut self, cut: bool) {
        if self.schedule.held() && !cut {
            self.steps.clear();
        } else {
            self.schedule.invalidate();
        }
    }

    /// Commit the pending frame update after GPU submission succeeds.
    pub(in crate::synthetic) fn submitted(&mut self) {
        self.schedule.submitted();
    }

    /// Invalidate probe history (e.g. on timeline/epoch reset).
    pub(in crate::synthetic) fn invalidate(&mut self) {
        self.schedule.invalidate();
    }

    /// Declare the volume and what fills it before the picture's surfaces read it.
    pub(super) fn append_fill(
        graph: &mut FrameGraph,
        keys: &mut BTreeSet<PipelineKey>,
        base: PipelineKey,
        rays: &RayInputs,
        forward_accesses: &mut Vec<Access>,
    ) -> Result<GraphResources, RenderError> {
        let scene = match (&rays.tree, &rays.structure) {
            (Some(tree), _) => Access::new(tree.clone(), 0..1, AccessKind::StorageRead),
            (None, Some(structure)) => Access::new(structure.clone(), 0..1, AccessKind::RayQuery),
            (None, None) => return Err(RenderError::GraphPassMismatch),
        };
        let volume = Self::volume_resource(graph, base, 0x5056_0001)?;
        let before = Self::atlas_resource(graph, base, 0x5056_0002)?;
        let atlas = Self::atlas_resource(graph, base, 0x5056_0003)?;
        // All four stages for each step.
        let fill = Self::declare(
            graph,
            keys,
            base,
            Stage::Fill,
            vec![
                scene.clone(),
                Access::new(volume.clone(), 0..1, AccessKind::StorageWrite),
                Access::new(before, 0..1, AccessKind::SampledRead),
                Access::new(atlas.clone(), 0..1, AccessKind::StorageWrite),
            ],
        );
        forward_accesses.push(Access::new(volume.clone(), 0..1, AccessKind::StorageRead));
        forward_accesses.push(Access::new(atlas.clone(), 0..1, AccessKind::SampledRead));
        Ok(GraphResources { scene, atlas, fill })
    }

    /// Declare the picture's own step, which `readers` of the volume come before. A fill takes its place.
    pub(super) fn append_step(
        graph: &mut FrameGraph,
        keys: &mut BTreeSet<PipelineKey>,
        base: PipelineKey,
        filled: &GraphResources,
        readers: &[usize],
    ) -> Result<(), RenderError> {
        let mut buffer = |bytes| {
            let usage = wgpu::BufferUsages::STORAGE;
            graph.resource(
                ResourceDescriptor::Buffer { bytes, usage },
                ResourceScope::Transient,
            )
        };
        let requests = buffer(REQUEST_BYTES)?;
        let results = buffer(RESULT_BYTES)?;
        let staged_light = buffer(STAGED_LIGHT_BYTES)?;
        let staged_distance = buffer(STAGED_DISTANCE_BYTES)?;
        let stepped = Self::atlas_resource(graph, base, 0x5056_0004)?;
        let volume = Self::volume_resource(graph, base, 0x5056_0005)?;
        let access = |resource: &ResourceId, kind| Access::new(resource.clone(), 0..1, kind);
        let (reads, writes) = (AccessKind::StorageRead, AccessKind::StorageWrite);
        let generate = Self::declare(
            graph,
            keys,
            base,
            Stage::Generate,
            vec![access(&requests, writes)],
        );
        // A ray's hit is lit by what the probes held before.
        let trace = Self::declare(
            graph,
            keys,
            base,
            Stage::Trace,
            vec![
                filled.scene.clone(),
                access(&requests, reads),
                access(&filled.atlas, AccessKind::SampledRead),
                access(&results, writes),
            ],
        );
        let blend = Self::declare(
            graph,
            keys,
            base,
            Stage::Blend,
            vec![
                access(&requests, reads),
                access(&results, reads),
                access(&filled.atlas, AccessKind::SampledRead),
                access(&volume, writes),
                access(&staged_light, writes),
                access(&staged_distance, writes),
            ],
        );
        Self::declare(
            graph,
            keys,
            base,
            Stage::Write,
            vec![
                access(&staged_light, reads),
                access(&staged_distance, reads),
                access(&stepped, writes),
            ],
        );
        for reader in readers {
            graph.dependency(*reader, generate)?;
        }
        for pass in [trace, blend] {
            graph.select_producer(filled.fill, pass, &filled.atlas)?;
        }
        Ok(())
    }

    fn persistent(base: PipelineKey, owner: u32) -> ResourceScope {
        ResourceScope::History {
            owner: owner.into(),
            epoch: base.device_generation,
            initialized: true,
        }
    }

    /// Where the grids and the probes are, after a fill or after the picture's own step.
    fn volume_resource(
        graph: &mut FrameGraph,
        base: PipelineKey,
        owner: u32,
    ) -> Result<ResourceId, RenderError> {
        Ok(graph.resource(
            ResourceDescriptor::Buffer {
                bytes: size_of::<ProbeVolumeRecord>() as u64,
                usage: wgpu::BufferUsages::STORAGE,
            },
            Self::persistent(base, owner),
        )?)
    }

    /// The atlas as the last picture left it, after a fill, or after the picture's own step.
    fn atlas_resource(
        graph: &mut FrameGraph,
        base: PipelineKey,
        owner: u32,
    ) -> Result<ResourceId, RenderError> {
        Ok(graph.resource(
            ResourceDescriptor::Texture {
                dimension: crate::graph::TextureKind::D2,
                width: ATLAS_WIDTH,
                height: ATLAS_HEIGHT,
                layers: CASCADE_COUNT_U32,
                mips: 1,
                samples: 1,
                format: ATLAS_FORMAT,
                usage: ATLAS_USAGE,
            },
            Self::persistent(base, owner),
        )?)
    }

    fn declare(
        graph: &mut FrameGraph,
        keys: &mut BTreeSet<PipelineKey>,
        base: PipelineKey,
        stage: Stage,
        accesses: Vec<Access>,
    ) -> usize {
        let key = PipelineRole::ProbeVolume(stage.slot()).key(base);
        keys.insert(key);
        graph.declare(
            PassKey::ProbeVolume(stage),
            PassBody {
                scope: PassScope::View(1),
                pipeline: Some(key),
                accesses,
                external_side_effect: true,
            },
        )
    }

    pub(in crate::synthetic) fn encode(
        &self,
        stage: Stage,
        frame: &mut SceneContext<'_>,
        compiled: &CompiledPass,
    ) -> Result<(), RenderError> {
        let fill = [Stage::Generate, Stage::Trace, Stage::Blend, Stage::Write];
        if stage == Stage::Fill && (!self.fills || self.steps.is_empty()) {
            return Ok(());
        }
        let (stages, steps) = match stage {
            Stage::Fill => (&fill[..], &self.steps[..]),
            _ if self.fills => (&[stage][..], &[][..]),
            _ => (&[stage][..], &self.steps[..]),
        };
        let scene = if stages.contains(&Stage::Trace) {
            Some(self.ray_batch.scene_groups(frame)?)
        } else {
            None
        };
        let mut pass = compiled
            .begin_compute(
                frame.encoder,
                frame.generation,
                frame.timings.as_deref_mut(),
            )?
            .ok_or(RenderError::GraphPassMismatch)?;
        let offsets = (0_u32..).step_by(CONFIG_STRIDE);
        for (step, (offset, &[probes, hurried, rays])) in offsets.zip(steps).enumerate() {
            for stage in stages {
                match (stage, &scene) {
                    (Stage::Generate, _) => {
                        // Cells enter once. All steps of a fill and its readers know the volume is new.
                        if step == 0 {
                            (self.enter).dispatch(&mut pass, offset, TOTAL_PROBES.div_ceil(64));
                        }
                        if hurried > 0 {
                            self.choose.dispatch(&mut pass, offset, hurried);
                        }
                        (self.generate).dispatch(&mut pass, offset, probes.div_ceil(64));
                    }
                    (Stage::Trace, Some(scene)) => self.ray_batch.dispatch(
                        &mut pass,
                        scene,
                        &self.ray_batch_group,
                        &self.read_group,
                        probes * rays,
                    ),
                    (Stage::Blend, _) => self.blend.dispatch(&mut pass, offset, probes),
                    (Stage::Write, _) => self.write.dispatch(&mut pass, offset, probes),
                    (Stage::Trace | Stage::Fill, _) => return Err(RenderError::GraphPassMismatch),
                }
            }
        }
        Ok(())
    }
}

/// One step's configuration, which a compute pass finds at the step's own offset.
fn step_config(buffer: &wgpu::Buffer) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::Buffer(wgpu::BufferBinding {
        buffer,
        offset: 0,
        size: wgpu::BufferSize::new(size_of::<ProbeVolumeConfig>() as u64),
    })
}

fn step_config_layout() -> wgpu::BindGroupLayoutEntry {
    let mut entry = binding::uniform(
        0,
        wgpu::ShaderStages::COMPUTE,
        size_of::<ProbeVolumeConfig>() as u64,
    );
    if let wgpu::BindingType::Buffer {
        has_dynamic_offset, ..
    } = &mut entry.ty
    {
        *has_dynamic_offset = true;
    }
    entry
}

impl SceneContext<'_> {
    pub(super) fn probe_volume(
        &mut self,
        stage: Stage,
        compiled: &CompiledPass,
    ) -> Result<(), RenderError> {
        let probes = self
            .prepared
            .probe_volume
            .as_deref()
            .ok_or(RenderError::GraphPassMismatch)?;
        probes.encode(stage, self, compiled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_and_a_reader_need_nothing_that_a_browser_lacks() {
        for source in [
            Shader::ProbeVolumeGenerate.source(),
            Shader::ProbeVolumeBlend.source(),
            Shader::ProbeVolumeWrite.source(),
            read_wgsl(1, FORWARD_SLOTS, Readers::Alone).into(),
            [
                wgsl!("synthetic/forward/quad.wgsl"),
                &read_wgsl(1, FORWARD_SLOTS, Readers::Quad),
            ]
            .concat()
            .into(),
        ] {
            let module = wgpu::naga::front::wgsl::parse_str(&source)
                .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&source)));
            wgpu::naga::valid::Validator::new(
                wgpu::naga::valid::ValidationFlags::all(),
                wgpu::naga::valid::Capabilities::empty(),
            )
            .validate(&module)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&source)));
        }
    }
}
