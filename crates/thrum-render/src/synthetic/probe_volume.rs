//! Cascaded irradiance probe volume (LIGHTING WP2).
//!
//! Owns the camera-centred scrolling probe grids, irradiance and distance atlases,
//! ray-request generation, blending, relocation and atlas writes. A picture takes one step, which
//! updates every eighth probe. Where no light from before can be right it takes the rest of a fill
//! as well, so that the first picture of a room is lit. Delegates ray
//! tracing exclusively to `RAY-TRACING`'s batch provider (`raytrace::RayBatch`), which the device's
//! hardware or a shader answers.

use std::collections::BTreeSet;

use glam::Vec3;

use crate::atmosphere::EnvironmentProducts;
use crate::binding;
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
    CASCADE_COUNT_U32, DISTANCE_ATLAS_HEIGHT, DISTANCE_ATLAS_WIDTH, DISTANCE_INTERIOR,
    IRRADIANCE_ATLAS_HEIGHT, IRRADIANCE_ATLAS_WIDTH, IRRADIANCE_INTERIOR, MAX_STEPS,
    PROBES_PER_FRAME, ProbeState, ProbeVolumeConfig, RAYS_PER_FRAME, RAYS_PER_PROBE, TOTAL_PROBES,
    VolumeSchedule,
};

/// Named compute passes for the probe volume.
pub(crate) const GENERATE_PASS: &str = "probe volume generate";
pub(crate) const TRACE_PASS: &str = crate::synthetic::raytrace::batch::TRACE_PASS;
pub(crate) const BLEND_PASS: &str = "probe volume blend";
pub(crate) const WRITE_PASS: &str = "probe volume write";
pub(crate) const FILL_PASS: &str = "probe volume fill";

/// Bytes from one step's configuration to the next: every device can bind a uniform there.
const CONFIG_STRIDE: usize = 256;

/// Compute stage inside the scene frame graph.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) enum Stage {
    Generate,
    Trace,
    Blend,
    Write,
    /// The rest of a fill, and nothing in most pictures.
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

/// Graph resource handles for the probe volume passes.
#[derive(Clone)]
pub(super) struct GraphResources {
    #[expect(dead_code, reason = "kept for future graph-level inspection")]
    pub states: ResourceId,
}

/// WGSL prelude binding the probe volume at `@group(group)` starting at `first_binding`.
#[must_use]
pub(crate) fn read_wgsl(group: u32, first_binding: u32) -> String {
    let b0 = first_binding;
    let b1 = first_binding + 1;
    let b2 = first_binding + 2;
    let b3 = first_binding + 3;
    let b4 = first_binding + 4;
    format!(
        "{}\n\
         @group({group}) @binding({b0}) var<uniform> probe_config: ProbeVolumeConfig;\n\
         @group({group}) @binding({b1}) var<storage, read> probe_states: array<ProbeState>;\n\
         @group({group}) @binding({b2}) var probe_irradiance_atlas: texture_2d_array<f32>;\n\
         @group({group}) @binding({b3}) var probe_distance_atlas: texture_2d_array<f32>;\n\
         @group({group}) @binding({b4}) var probe_sampler: sampler;\n{}",
        wgsl!("synthetic/probe_volume/records.wgsl"),
        wgsl!("synthetic/probe_volume/read.wgsl")
    )
}

/// WGSL helper supplied to `RAY-TRACING`'s batch provider so ray hits evaluate the
/// exact same `probe_irradiance(world_point, world_normal, fallback)` as the forward
/// light step. Ray hits pass `vec3(0.0)` as the fallback, so that
/// a closed room never takes its first bounce from the open sky.
#[must_use]
pub(crate) fn hit_indirect_wgsl(group: u32) -> String {
    format!(
        "{}\n\
         fn ray_hit_indirect_irradiance(world_point: vec3<f32>, world_normal: vec3<f32>) -> vec3<f32> {{\n\
             return probe_irradiance(world_point, world_normal, vec3<f32>(0.0));\n\
         }}\n",
        read_wgsl(group, 0),
    )
}

/// Layout entries for the probe volume in forward light group 1 (slots 35..=39).
pub(in crate::synthetic) fn forward_layout_entries() -> [wgpu::BindGroupLayoutEntry; 5] {
    use crate::light_group as slots;
    let vis = wgpu::ShaderStages::FRAGMENT;
    [
        binding::uniform(
            slots::PROBE_CONFIG,
            vis,
            size_of::<ProbeVolumeConfig>() as u64,
        ),
        binding::storage(
            slots::PROBE_STATES,
            vis,
            true,
            size_of::<ProbeState>() as u64,
        ),
        binding::texture(
            slots::PROBE_IRRADIANCE_ATLAS,
            vis,
            wgpu::TextureSampleType::Float { filterable: true },
            wgpu::TextureViewDimension::D2Array,
        ),
        binding::texture(
            slots::PROBE_DISTANCE_ATLAS,
            vis,
            wgpu::TextureSampleType::Float { filterable: true },
            wgpu::TextureViewDimension::D2Array,
        ),
        binding::sampler(
            slots::PROBE_SAMPLER,
            vis,
            wgpu::SamplerBindingType::Filtering,
        ),
    ]
}

impl ProbeVolume {
    /// Forward light-group binding entries for group 1 (slots 35..=39).
    pub(in crate::synthetic) fn forward_light_bindings(&self) -> [wgpu::BindGroupEntry<'_>; 5] {
        use crate::light_group as slots;
        [
            wgpu::BindGroupEntry {
                binding: slots::PROBE_CONFIG,
                resource: step_config(&self.config_buffer),
            },
            wgpu::BindGroupEntry {
                binding: slots::PROBE_STATES,
                resource: self.states_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: slots::PROBE_IRRADIANCE_ATLAS,
                resource: wgpu::BindingResource::TextureView(&self.irradiance_view),
            },
            wgpu::BindGroupEntry {
                binding: slots::PROBE_DISTANCE_ATLAS,
                resource: wgpu::BindingResource::TextureView(&self.distance_view),
            },
            wgpu::BindGroupEntry {
                binding: slots::PROBE_SAMPLER,
                resource: wgpu::BindingResource::Sampler(&self.sampler),
            },
        ]
    }
}

/// GPU resources and compute pipelines for the cascaded probe volume.
pub(in crate::synthetic) struct ProbeVolume {
    schedule: VolumeSchedule,
    /// Probes that each step of the pending picture updates.
    steps: Vec<u32>,
    config_buffer: wgpu::Buffer,
    states_buffer: wgpu::Buffer,
    irradiance_view: wgpu::TextureView,
    distance_view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    generate_pipeline: crate::runtime::ComputePipeline,
    generate_group: wgpu::BindGroup,
    ray_batch: RayBatch,
    ray_batch_group: wgpu::BindGroup,
    read_group: wgpu::BindGroup,
    blend_pipeline: crate::runtime::ComputePipeline,
    blend_group: wgpu::BindGroup,
    write_pipeline: crate::runtime::ComputePipeline,
    write_group: wgpu::BindGroup,
    memory_bytes: u64,
}

impl ProbeVolume {
    #[expect(
        clippy::too_many_lines,
        reason = "GPU resource and pipeline setup for four probe-volume compute passes"
    )]
    pub(in crate::synthetic) fn new(
        device: &DeviceSite,
        queue: &wgpu::Queue,
        environment: EnvironmentProducts,
        hit_radiance: &HitRadianceProducts,
    ) -> Self {
        let config_size = CONFIG_STRIDE as u64 * u64::from(MAX_STEPS);
        let batch_config_size = size_of::<RayBatchConfig>() as u64;
        let states_size = u64::from(TOTAL_PROBES) * size_of::<ProbeState>() as u64;
        let requests_size = u64::from(RAYS_PER_FRAME) * size_of::<RayBatchRequest>() as u64;
        let results_size = u64::from(RAYS_PER_FRAME) * size_of::<RayBatchResult>() as u64;
        let staged_irr_size =
            u64::from(PROBES_PER_FRAME) * u64::from(IRRADIANCE_INTERIOR * IRRADIANCE_INTERIOR) * 16;
        let staged_dist_size =
            u64::from(PROBES_PER_FRAME) * u64::from(DISTANCE_INTERIOR * DISTANCE_INTERIOR) * 4;

        let config_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe volume config"),
            size: config_size,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let batch_config_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe ray batch config"),
            size: batch_config_size,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let batch_cfg = RayBatchConfig {
            ray_count: RAYS_PER_FRAME,
            ..Default::default()
        };
        queue.write_buffer(&batch_config_buffer, 0, bytemuck::bytes_of(&batch_cfg));

        let states_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe volume states"),
            size: states_size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let requests_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe ray requests"),
            size: requests_size,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let results_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe ray results"),
            size: results_size,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let staged_irr_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe staged irradiance"),
            size: staged_irr_size,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let staged_dist_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe staged distance"),
            size: staged_dist_size,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });

        let irr_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("probe irradiance atlas"),
            size: wgpu::Extent3d {
                width: IRRADIANCE_ATLAS_WIDTH,
                height: IRRADIANCE_ATLAS_HEIGHT,
                depth_or_array_layers: CASCADE_COUNT_U32,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let irradiance_view = irr_tex.create_view(&wgpu::TextureViewDescriptor {
            label: Some("probe irradiance atlas view"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });

        let dist_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("probe distance atlas"),
            size: wgpu::Extent3d {
                width: DISTANCE_ATLAS_WIDTH,
                height: DISTANCE_ATLAS_HEIGHT,
                depth_or_array_layers: CASCADE_COUNT_U32,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let distance_view = dist_tex.create_view(&wgpu::TextureViewDescriptor {
            label: Some("probe distance atlas view"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("probe atlas sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let irr_bytes = u64::from(IRRADIANCE_ATLAS_WIDTH)
            * u64::from(IRRADIANCE_ATLAS_HEIGHT)
            * u64::from(CASCADE_COUNT_U32)
            * 8;
        let dist_bytes = u64::from(DISTANCE_ATLAS_WIDTH)
            * u64::from(DISTANCE_ATLAS_HEIGHT)
            * u64::from(CASCADE_COUNT_U32)
            * 8;
        let memory_bytes = config_size
            + batch_config_size
            + states_size
            + requests_size
            + results_size
            + staged_irr_size
            + staged_dist_size
            + irr_bytes
            + dist_bytes;

        // Read-only bind group layout for `@group(3)` inside the ray batch trace pass.
        let compute_vis = wgpu::ShaderStages::COMPUTE;
        let read_layout = device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("probe volume read layout"),
                entries: &[
                    step_config_layout(),
                    binding::storage(1, compute_vis, true, size_of::<ProbeState>() as u64),
                    binding::texture(
                        2,
                        compute_vis,
                        wgpu::TextureSampleType::Float { filterable: true },
                        wgpu::TextureViewDimension::D2Array,
                    ),
                    binding::texture(
                        3,
                        compute_vis,
                        wgpu::TextureSampleType::Float { filterable: true },
                        wgpu::TextureViewDimension::D2Array,
                    ),
                    binding::sampler(4, compute_vis, wgpu::SamplerBindingType::Filtering),
                ],
            })
            .into_raw();
        let read_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("probe volume read bindings"),
            layout: &read_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: step_config(&config_buffer),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: states_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&irradiance_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&distance_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        // Pass 1: generate ray requests & invalidate newly scrolled cells.
        let gen_layout = device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("probe generate layout"),
                entries: &[
                    step_config_layout(),
                    binding::storage(1, compute_vis, false, size_of::<ProbeState>() as u64),
                    binding::storage(2, compute_vis, false, size_of::<RayBatchRequest>() as u64),
                ],
            })
            .into_raw();
        let generate_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("probe generate bindings"),
            layout: &gen_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: step_config(&config_buffer),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: states_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: requests_buffer.as_entire_binding(),
                },
            ],
        });
        let gen_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("probe generate pipeline layout"),
            bind_group_layouts: &[Some(&gen_layout)],
            immediate_size: 0,
        });
        let gen_mod = Shader::ProbeVolumeGenerate.compile(device, "probe generate shader");
        let generate_pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some(GENERATE_PASS),
            layout: Some(&gen_pl),
            module: &gen_mod,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });

        // Pass 2: ray batch provider (delegated to RAY-TRACING's raytrace::batch).
        let ray_batch = RayBatch::new(
            device,
            environment,
            hit_radiance,
            &read_layout,
            &hit_indirect_wgsl(3),
        );
        let ray_batch_group = ray_batch.create_batch_group(
            device,
            &batch_config_buffer,
            &requests_buffer,
            &results_buffer,
        );

        // Pass 3: blend ray results & relocate probes into staging buffers.
        let blend_layout = device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("probe blend layout"),
                entries: &[
                    step_config_layout(),
                    binding::storage(1, compute_vis, false, size_of::<ProbeState>() as u64),
                    binding::storage(2, compute_vis, true, size_of::<RayBatchRequest>() as u64),
                    binding::storage(3, compute_vis, true, size_of::<RayBatchResult>() as u64),
                    binding::texture(
                        4,
                        compute_vis,
                        wgpu::TextureSampleType::Float { filterable: true },
                        wgpu::TextureViewDimension::D2Array,
                    ),
                    binding::texture(
                        5,
                        compute_vis,
                        wgpu::TextureSampleType::Float { filterable: true },
                        wgpu::TextureViewDimension::D2Array,
                    ),
                    binding::storage(6, compute_vis, false, 16),
                    binding::storage(7, compute_vis, false, 4),
                ],
            })
            .into_raw();
        let blend_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("probe blend bindings"),
            layout: &blend_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: step_config(&config_buffer),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: states_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: requests_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: results_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&irradiance_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&distance_view),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: staged_irr_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: staged_dist_buffer.as_entire_binding(),
                },
            ],
        });
        let blend_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("probe blend pipeline layout"),
            bind_group_layouts: &[Some(&blend_layout)],
            immediate_size: 0,
        });
        let blend_mod = Shader::ProbeVolumeBlend.compile(device, "probe blend shader");
        let blend_pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some(BLEND_PASS),
            layout: Some(&blend_pl),
            module: &blend_mod,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });

        // Pass 4: write interior + 1px octahedral wrap border into atlas storage textures.
        let write_layout = device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("probe write layout"),
                entries: &[
                    step_config_layout(),
                    binding::storage(1, compute_vis, true, 16),
                    binding::storage(2, compute_vis, true, 4),
                    binding::storage_texture(
                        3,
                        compute_vis,
                        wgpu::StorageTextureAccess::WriteOnly,
                        wgpu::TextureFormat::Rgba16Float,
                        wgpu::TextureViewDimension::D2Array,
                    ),
                    binding::storage_texture(
                        4,
                        compute_vis,
                        wgpu::StorageTextureAccess::WriteOnly,
                        wgpu::TextureFormat::Rgba16Float,
                        wgpu::TextureViewDimension::D2Array,
                    ),
                ],
            })
            .into_raw();
        let write_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("probe write bindings"),
            layout: &write_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: step_config(&config_buffer),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: staged_irr_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: staged_dist_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&irradiance_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&distance_view),
                },
            ],
        });
        let write_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("probe write pipeline layout"),
            bind_group_layouts: &[Some(&write_layout)],
            immediate_size: 0,
        });
        let write_mod = Shader::ProbeVolumeWrite.compile(device, "probe write shader");
        let write_pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some(WRITE_PASS),
            layout: Some(&write_pl),
            module: &write_mod,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });

        Self {
            schedule: VolumeSchedule::new(),
            steps: Vec::new(),
            config_buffer,
            states_buffer,
            irradiance_view,
            distance_view,
            sampler,
            generate_pipeline,
            generate_group,
            ray_batch,
            ray_batch_group,
            read_group,
            blend_pipeline,
            blend_group,
            write_pipeline,
            write_group,
            memory_bytes,
        }
    }

    pub(in crate::synthetic) fn memory_bytes(&self) -> u64 {
        self.memory_bytes
    }

    #[expect(
        clippy::unused_self,
        reason = "constant per-frame ray budget queried on an active probe volume"
    )]
    pub(in crate::synthetic) fn rays_per_frame(&self) -> u32 {
        RAYS_PER_FRAME
    }

    /// Prepare the pending picture's steps without committing state until `submitted()`.
    pub(in crate::synthetic) fn update(
        &mut self,
        queue: &wgpu::Queue,
        camera: Vec3,
        cut: bool,
        sun_dir: Vec3,
        sun_irradiance: Vec3,
    ) {
        let configs = self.schedule.prepare(camera, cut, sun_dir, sun_irradiance);
        let mut slots = vec![[0_u8; CONFIG_STRIDE]; configs.len()];
        for (slot, config) in slots.iter_mut().zip(&configs) {
            slot[..size_of::<ProbeVolumeConfig>()].copy_from_slice(bytemuck::bytes_of(config));
        }
        queue.write_buffer(&self.config_buffer, 0, slots.as_flattened());
        self.steps.clear();
        self.steps
            .extend(configs.iter().map(|config| config.schedule[2]));
    }

    /// Commit the pending frame update after GPU submission succeeds.
    pub(in crate::synthetic) fn submitted(&mut self) {
        self.schedule.submitted();
    }

    /// Invalidate probe history (e.g. on timeline/epoch reset).
    pub(in crate::synthetic) fn invalidate(&mut self) {
        self.schedule.invalidate();
    }

    /// Declare the probe volume's resources and its ordered compute passes in the frame graph.
    pub(in crate::synthetic) fn append_graph(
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
        let persistent = |owner| ResourceScope::History {
            owner,
            epoch: base.device_generation,
            initialized: true,
        };
        let states = graph.resource(
            ResourceDescriptor::Buffer {
                bytes: u64::from(TOTAL_PROBES) * size_of::<ProbeState>() as u64,
                usage: wgpu::BufferUsages::STORAGE,
            },
            persistent(0x5056_0001),
        )?;
        let requests = graph.resource(
            ResourceDescriptor::Buffer {
                bytes: u64::from(RAYS_PER_FRAME) * size_of::<RayBatchRequest>() as u64,
                usage: wgpu::BufferUsages::STORAGE,
            },
            ResourceScope::Transient,
        )?;
        let results = graph.resource(
            ResourceDescriptor::Buffer {
                bytes: u64::from(RAYS_PER_FRAME) * size_of::<RayBatchResult>() as u64,
                usage: wgpu::BufferUsages::STORAGE,
            },
            ResourceScope::Transient,
        )?;
        let staged_irr = graph.resource(
            ResourceDescriptor::Buffer {
                bytes: u64::from(PROBES_PER_FRAME)
                    * u64::from(IRRADIANCE_INTERIOR * IRRADIANCE_INTERIOR)
                    * 16,
                usage: wgpu::BufferUsages::STORAGE,
            },
            ResourceScope::Transient,
        )?;
        let staged_dist = graph.resource(
            ResourceDescriptor::Buffer {
                bytes: u64::from(PROBES_PER_FRAME)
                    * u64::from(DISTANCE_INTERIOR * DISTANCE_INTERIOR)
                    * 4,
                usage: wgpu::BufferUsages::STORAGE,
            },
            ResourceScope::Transient,
        )?;
        let irr_desc = ResourceDescriptor::Texture {
            dimension: crate::graph::TextureKind::D2,
            width: IRRADIANCE_ATLAS_WIDTH,
            height: IRRADIANCE_ATLAS_HEIGHT,
            layers: CASCADE_COUNT_U32,
            mips: 1,
            samples: 1,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
        };
        let dist_desc = ResourceDescriptor::Texture {
            dimension: crate::graph::TextureKind::D2,
            width: DISTANCE_ATLAS_WIDTH,
            height: DISTANCE_ATLAS_HEIGHT,
            layers: CASCADE_COUNT_U32,
            mips: 1,
            samples: 1,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
        };
        let irradiance_prev = graph.resource(irr_desc.clone(), persistent(0x5056_0002))?;
        let irradiance_next = graph.resource(irr_desc.clone(), persistent(0x5056_0003))?;
        let distance_prev = graph.resource(dist_desc.clone(), persistent(0x5056_0004))?;
        let distance_next = graph.resource(dist_desc.clone(), persistent(0x5056_0005))?;
        let irradiance_full = graph.resource(irr_desc, persistent(0x5056_0006))?;
        let distance_full = graph.resource(dist_desc, persistent(0x5056_0007))?;

        let mut declare = |stage: Stage, accesses| {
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
            );
        };

        // Pass 1: generate ray requests & invalidate newly scrolled cells.
        declare(
            Stage::Generate,
            vec![Access::new(
                requests.clone(),
                0..1,
                AccessKind::StorageWrite,
            )],
        );

        // Pass 2: ray batch trace (reads previous atlases for multi-bounce hit indirect light).
        declare(
            Stage::Trace,
            vec![
                scene.clone(),
                Access::new(requests.clone(), 0..1, AccessKind::StorageRead),
                Access::new(irradiance_prev.clone(), 0..1, AccessKind::SampledRead),
                Access::new(distance_prev.clone(), 0..1, AccessKind::SampledRead),
                Access::new(results.clone(), 0..1, AccessKind::StorageWrite),
            ],
        );

        // Pass 3: blend + relocate.
        declare(
            Stage::Blend,
            vec![
                Access::new(requests.clone(), 0..1, AccessKind::StorageRead),
                Access::new(results.clone(), 0..1, AccessKind::StorageRead),
                Access::new(irradiance_prev, 0..1, AccessKind::SampledRead),
                Access::new(distance_prev, 0..1, AccessKind::SampledRead),
                Access::new(states.clone(), 0..1, AccessKind::StorageWrite),
                Access::new(staged_irr.clone(), 0..1, AccessKind::StorageWrite),
                Access::new(staged_dist.clone(), 0..1, AccessKind::StorageWrite),
            ],
        );

        // Pass 4: write atlases + wrap borders.
        declare(
            Stage::Write,
            vec![
                Access::new(staged_irr, 0..1, AccessKind::StorageRead),
                Access::new(staged_dist, 0..1, AccessKind::StorageRead),
                Access::new(irradiance_next.clone(), 0..1, AccessKind::StorageWrite),
                Access::new(distance_next.clone(), 0..1, AccessKind::StorageWrite),
            ],
        );

        // Pass 5: all four again for each further step of a fill.
        declare(
            Stage::Fill,
            vec![
                scene,
                Access::new(states.clone(), 0..1, AccessKind::StorageRead),
                Access::new(irradiance_next, 0..1, AccessKind::SampledRead),
                Access::new(distance_next, 0..1, AccessKind::SampledRead),
                Access::new(irradiance_full.clone(), 0..1, AccessKind::StorageWrite),
                Access::new(distance_full.clone(), 0..1, AccessKind::StorageWrite),
            ],
        );

        // Forward opaque pass reads the updated probe volume.
        forward_accesses.push(Access::new(states.clone(), 0..1, AccessKind::StorageRead));
        forward_accesses.push(Access::new(irradiance_full, 0..1, AccessKind::SampledRead));
        forward_accesses.push(Access::new(distance_full, 0..1, AccessKind::SampledRead));

        Ok(GraphResources { states })
    }

    pub(in crate::synthetic) fn encode(
        &self,
        stage: Stage,
        frame: &mut SceneContext<'_>,
        compiled: &CompiledPass,
    ) -> Result<(), RenderError> {
        let fill = [Stage::Generate, Stage::Trace, Stage::Blend, Stage::Write];
        let (stages, steps) = match stage {
            Stage::Fill => (&fill[..], self.steps.get(1..).unwrap_or_default()),
            _ => (&[stage][..], self.steps.get(..1).unwrap_or_default()),
        };
        if stage == Stage::Fill && steps.is_empty() {
            return Ok(());
        }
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
        let offsets = (0_u32..)
            .step_by(CONFIG_STRIDE)
            .skip(usize::from(stage == Stage::Fill));
        for (offset, &probes) in offsets.zip(steps) {
            for stage in stages {
                match (stage, &scene) {
                    (Stage::Generate, _) => {
                        pass.set_pipeline(&self.generate_pipeline);
                        pass.set_bind_group(0, &self.generate_group, &[offset]);
                        pass.dispatch_workgroups(TOTAL_PROBES.div_ceil(64), 1, 1);
                    }
                    (Stage::Trace, Some(scene)) => self.ray_batch.dispatch(
                        &mut pass,
                        scene,
                        &self.ray_batch_group,
                        (&self.read_group, offset),
                        probes * RAYS_PER_PROBE,
                    ),
                    (Stage::Blend, _) => {
                        pass.set_pipeline(&self.blend_pipeline);
                        pass.set_bind_group(0, &self.blend_group, &[offset]);
                        pass.dispatch_workgroups(probes, 1, 1);
                    }
                    (Stage::Write, _) => {
                        pass.set_pipeline(&self.write_pipeline);
                        pass.set_bind_group(0, &self.write_group, &[offset]);
                        pass.dispatch_workgroups(probes, 1, 1);
                    }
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
mod layout_tests {
    use super::*;
    use math::CascadeGpu;
    use std::mem::offset_of;

    #[test]
    fn probe_volume_wgsl_records_match_rust_layout() {
        let source = read_wgsl(1, 35);
        let module = wgpu::naga::front::wgsl::parse_str(&source).expect("parse read.wgsl");
        let mut layouter = wgpu::naga::proc::Layouter::default();
        layouter
            .update(module.to_ctx())
            .expect("compute WGSL layouts");

        let check = |name: &str, expected_size: u32, expected_offsets: &[(&str, usize)]| {
            let (handle, ty) = module
                .types
                .iter()
                .find(|(_, ty)| ty.name.as_deref() == Some(name))
                .unwrap_or_else(|| panic!("missing WGSL struct {name}"));
            assert_eq!(layouter[handle].size, expected_size, "{name} size mismatch");
            let wgpu::naga::TypeInner::Struct { members, .. } = &ty.inner else {
                panic!("{name} is not a struct");
            };
            for &(field, expected) in expected_offsets {
                let member = members
                    .iter()
                    .find(|m| m.name.as_deref() == Some(field))
                    .unwrap_or_else(|| panic!("missing {name}.{field}"));
                assert_eq!(member.offset as usize, expected, "{name}.{field} offset");
            }
        };

        check(
            "ProbeCascade",
            u32::try_from(size_of::<CascadeGpu>()).unwrap(),
            &[
                ("origin_cell", offset_of!(CascadeGpu, origin_cell)),
                ("spacing", offset_of!(CascadeGpu, spacing)),
                ("prev_origin_cell", offset_of!(CascadeGpu, prev_origin_cell)),
                ("reset", offset_of!(CascadeGpu, reset)),
            ],
        );
        check(
            "ProbeVolumeConfig",
            u32::try_from(size_of::<ProbeVolumeConfig>()).unwrap(),
            &[
                ("cascades", offset_of!(ProbeVolumeConfig, cascades)),
                ("dims_frame", offset_of!(ProbeVolumeConfig, dims_frame)),
                ("schedule", offset_of!(ProbeVolumeConfig, schedule)),
                ("params", offset_of!(ProbeVolumeConfig, params)),
                ("ray_rot_x", offset_of!(ProbeVolumeConfig, ray_rot_x)),
                ("ray_rot_y", offset_of!(ProbeVolumeConfig, ray_rot_y)),
                ("ray_rot_z", offset_of!(ProbeVolumeConfig, ray_rot_z)),
            ],
        );
        check(
            "ProbeState",
            u32::try_from(size_of::<ProbeState>()).unwrap(),
            &[
                ("offset", offset_of!(ProbeState, offset)),
                ("state", offset_of!(ProbeState, state)),
            ],
        );

        // Also validate the three compute shaders parse and validate cleanly under portable WebGPU capabilities.
        for (name, src) in [
            ("generate.wgsl", Shader::ProbeVolumeGenerate.source()),
            ("blend.wgsl", Shader::ProbeVolumeBlend.source()),
            ("write.wgsl", Shader::ProbeVolumeWrite.source()),
        ] {
            let parsed = wgpu::naga::front::wgsl::parse_str(&src)
                .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&src)));
            wgpu::naga::valid::Validator::new(
                wgpu::naga::valid::ValidationFlags::all(),
                wgpu::naga::valid::Capabilities::empty(),
            )
            .validate(&parsed)
            .unwrap_or_else(|e| panic!("{name} validation: {e:?}"));
        }
    }
}
