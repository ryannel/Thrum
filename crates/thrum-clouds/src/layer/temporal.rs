use super::{COMPOSE, HISTORY_TEXTURE_OWNER, Layer, SceneSurface, Uniform, declaration};
use thrum_render::binding;
use thrum_render::contribution::{
    AfterOpaqueKind, EffectAccess, EffectCadence, EffectGraph, EffectState, HistoryBinding,
};
use thrum_render::graph::{AccessKind, ResourceDescriptor, ResourceScope};

pub(super) const PASS: &str = "cloud resolve";
pub(super) const SCALE_BYTES: u64 = size_of::<f32>() as u64;
const HISTORY_SCALE_OWNER: u64 = 120;
pub(super) const SHADER: &str = concat!(
    include_str!("params.wgsl"),
    "\n",
    include_str!("view.wgsl"),
    "\n",
    include_str!("stop_pixels.wgsl"),
    "\n",
    include_str!("resolve.wgsl")
);

pub(super) struct Temporal {
    pub(super) clock: EffectState,
    pub(super) targets: Targets,
    pipeline: thrum_render::runtime::ComputePipeline,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) exposure: [wgpu::Buffer; 2],
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) layout: wgpu::BindGroupLayout,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) land_layout: Option<wgpu::BindGroupLayout>,
}

pub(super) struct Targets {
    pub(super) textures: [[wgpu::Texture; 2]; 2],
    pub(super) scales: [wgpu::Buffer; 2],
    groups: [[wgpu::BindGroup; 2]; 2],
    compose: [wgpu::BindGroup; 2],
    /// The retained stops a land block's trace reads, by history side.
    land: Option<[wgpu::BindGroup; 2]>,
    /// The count and indices of the blocks whose retained stops were rejected,
    /// traced together after the surface pass.
    rejected: Option<wgpu::Buffer>,
}

/// The layout of the retained stops and their storage scale that the
/// sparse-stop trace reads to keep a land block's history between refreshes.
/// The rejected-block list's count word and its first index.
const REJECTED_HEADER_BYTES: u64 = 8;

pub(super) fn land_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let texture = |index| {
        binding::texture(
            index,
            wgpu::ShaderStages::COMPUTE,
            wgpu::TextureSampleType::Float { filterable: false },
            wgpu::TextureViewDimension::D2Array,
        )
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("cloud land history"),
        entries: &[
            texture(0),
            texture(1),
            binding::storage(2, wgpu::ShaderStages::COMPUTE, true, SCALE_BYTES),
            binding::storage(3, wgpu::ShaderStages::COMPUTE, false, REJECTED_HEADER_BYTES),
        ],
    })
}

impl Temporal {
    pub(super) fn new(
        surface: &SceneSurface<'_>,
        params: &wgpu::Buffer,
        fresh: &[wgpu::Texture; 2],
        compose_layout: &wgpu::BindGroupLayout,
        exposure: &[wgpu::Buffer; 2],
        accepted: Option<&Self>,
        land_layout: Option<&wgpu::BindGroupLayout>,
    ) -> Self {
        let device = surface.device;
        let mut entries = vec![binding::uniform(
            0,
            wgpu::ShaderStages::COMPUTE,
            size_of::<Uniform>() as u64,
        )];
        for binding in 1..=6 {
            entries.push(if binding >= 5 {
                binding::storage_texture(
                    binding,
                    wgpu::ShaderStages::COMPUTE,
                    wgpu::StorageTextureAccess::WriteOnly,
                    wgpu::TextureFormat::Rgba16Float,
                    wgpu::TextureViewDimension::D2Array,
                )
            } else {
                binding::texture(
                    binding,
                    wgpu::ShaderStages::COMPUTE,
                    wgpu::TextureSampleType::Float { filterable: false },
                    wgpu::TextureViewDimension::D2Array,
                )
            });
        }
        entries.extend([
            binding::uniform(7, wgpu::ShaderStages::COMPUTE, SCALE_BYTES),
            binding::storage(8, wgpu::ShaderStages::COMPUTE, true, SCALE_BYTES),
            binding::storage(9, wgpu::ShaderStages::COMPUTE, false, SCALE_BYTES),
        ]);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(PASS),
            entries: &entries,
        });
        let input = declaration(PASS, AfterOpaqueKind::Compute, Vec::new()).input_layout(device);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(PASS),
            bind_group_layouts: &[Some(surface.view_layout), Some(&input), Some(&layout)],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(PASS),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some(PASS),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("resolve"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let targets = Targets::new(
            device,
            params,
            fresh,
            compose_layout,
            &layout,
            exposure,
            accepted.map(|temporal| &temporal.targets),
            land_layout,
        );
        let mut clock = EffectState::new(2);
        clock.rebuild(surface.generation, 1);
        Self {
            clock,
            targets,
            pipeline,
            #[cfg(not(target_arch = "wasm32"))]
            exposure: exposure.clone(),
            #[cfg(not(target_arch = "wasm32"))]
            layout: layout.into_raw(),
            #[cfg(not(target_arch = "wasm32"))]
            land_layout: land_layout.cloned(),
        }
    }

    pub(super) fn append_graph(
        &self,
        graph: &mut EffectGraph,
        epoch: u64,
        first: usize,
        params: EffectAccess,
    ) -> usize {
        let stop_layers = u64::from(self.targets.textures[0][0].depth_or_array_layers());
        let stop_access = |resource, kind| EffectAccess {
            resource,
            range: 0..stop_layers,
            kind,
            history: None,
            view: None,
        };
        let history = graph.resources.len();
        for (i, texture) in self.targets.textures[0].iter().enumerate() {
            graph.resources.push((
                ResourceDescriptor::of_texture(texture),
                ResourceScope::History {
                    owner: HISTORY_TEXTURE_OWNER + i as u64,
                    epoch,
                    initialized: true,
                },
            ));
        }
        let mut resolve_reads: Vec<_> = (first..first + 2)
            .map(|i| stop_access(i, AccessKind::SampledRead))
            .collect();
        resolve_reads.push(params);
        for resource in history..history + 2 {
            let mut previous = stop_access(resource, AccessKind::SampledRead);
            previous.history = Some(HistoryBinding::Previous);
            let mut next = stop_access(resource, AccessKind::StorageWrite);
            next.history = Some(HistoryBinding::Next);
            resolve_reads.extend([previous, next]);
        }
        let scale = graph.resources.len();
        graph.resources.push((
            ResourceDescriptor::Buffer {
                bytes: SCALE_BYTES,
                usage: wgpu::BufferUsages::STORAGE,
            },
            ResourceScope::History {
                owner: HISTORY_SCALE_OWNER,
                epoch,
                initialized: true,
            },
        ));
        let history_access = |kind| EffectAccess {
            resource: scale,
            range: 0..SCALE_BYTES,
            kind,
            history: None,
            view: None,
        };
        resolve_reads.extend([
            EffectAccess {
                history: Some(HistoryBinding::Previous),
                ..history_access(AccessKind::StorageRead)
            },
            EffectAccess {
                history: Some(HistoryBinding::Next),
                ..history_access(AccessKind::StorageWrite)
            },
        ]);
        let mut resolve = declaration(PASS, AfterOpaqueKind::Compute, resolve_reads);
        resolve.cadence = EffectCadence::Skippable;
        graph.after_opaque.push(resolve);
        history
    }

    pub(super) fn encode(
        &mut self,
        pass: &mut wgpu::ComputePass<'_>,
        extent: [u32; 2],
        exposure_side: usize,
    ) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(
            2,
            &self.targets.groups[self.clock.side(0, HistoryBinding::Previous)][exposure_side],
            &[],
        );
        pass.dispatch_workgroups(extent[0].div_ceil(8), extent[1].div_ceil(8), 1);
        self.clock.produced(0);
        self.clock.produced(1);
    }
    /// The retained stops for this frame's trace, when it keeps land history.
    pub(super) fn land_group(&self) -> Option<&wgpu::BindGroup> {
        let side = self.clock.side(0, HistoryBinding::Previous);
        self.targets.land.as_ref().map(|groups| &groups[side])
    }
    /// The rejected-block list, whose count the upload clears each frame.
    pub(super) fn rejected(&self) -> Option<&wgpu::Buffer> {
        self.targets.rejected.as_ref()
    }
    pub(super) fn result_group(&self) -> &wgpu::BindGroup {
        &self.targets.compose[self.clock.side(0, HistoryBinding::Result)]
    }
}

impl Targets {
    pub(super) fn new(
        device: &wgpu::Device,
        params: &wgpu::Buffer,
        fresh: &[wgpu::Texture; 2],
        compose_layout: &wgpu::BindGroupLayout,
        layout: &wgpu::BindGroupLayout,
        exposure: &[wgpu::Buffer; 2],
        accepted: Option<&Self>,
        land_layout: Option<&wgpu::BindGroupLayout>,
    ) -> Self {
        let textures = accepted.map_or_else(
            || {
                std::array::from_fn(|_| {
                    std::array::from_fn(|_| {
                        device.create_texture(&wgpu::TextureDescriptor {
                            label: Some("cloud layer history"),
                            size: fresh[0].size(),
                            mip_level_count: 1,
                            sample_count: 1,
                            dimension: wgpu::TextureDimension::D2,
                            format: wgpu::TextureFormat::Rgba16Float,
                            usage: wgpu::TextureUsages::TEXTURE_BINDING
                                | wgpu::TextureUsages::STORAGE_BINDING
                                | wgpu::TextureUsages::COPY_SRC,
                            view_formats: &[],
                        })
                    })
                })
            },
            |old| old.textures.clone(),
        );
        // Pair the scale with the cloud history side, not with the view's
        // rotating exposure buffers. A skipped resolve cannot advance this pair.
        let scales = accepted.map_or_else(
            || {
                std::array::from_fn(|_| {
                    device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("cloud history storage scale"),
                        size: SCALE_BYTES,
                        usage: wgpu::BufferUsages::STORAGE,
                        mapped_at_creation: false,
                    })
                })
            },
            |old| old.scales.clone(),
        );
        let groups =
            std::array::from_fn(|side| {
                let views = [
                    &fresh[0],
                    &fresh[1],
                    &textures[side][0],
                    &textures[side][1],
                    &textures[1 - side][0],
                    &textures[1 - side][1],
                ]
                .map(super::stop_view);
                let mut entries = vec![wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                }];
                entries.extend(views.iter().zip(1..=6).map(|(view, binding)| {
                    wgpu::BindGroupEntry {
                        binding,
                        resource: wgpu::BindingResource::TextureView(view),
                    }
                }));
                std::array::from_fn(|exposure_side| {
                    entries.truncate(7);
                    entries.extend([
                        wgpu::BindGroupEntry {
                            binding: 7,
                            resource: exposure[exposure_side].as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 8,
                            resource: scales[side].as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 9,
                            resource: scales[1 - side].as_entire_binding(),
                        },
                    ]);
                    device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some(PASS),
                        layout,
                        entries: &entries,
                    })
                })
            });
        let compose = std::array::from_fn(|side| {
            compose_group(device, params, &textures[side], compose_layout)
        });
        let rejected = land_layout.map(|_| {
            let size = fresh[0].size();
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cloud rejected land blocks"),
                size: 4 + 4 * u64::from(size.width) * u64::from(size.height),
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        });
        let land = land_layout
            .zip(rejected.as_ref())
            .map(|(layout, rejected)| {
                std::array::from_fn(|side| {
                    let views = textures[side].each_ref().map(super::stop_view);
                    device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("cloud land history"),
                        layout,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: wgpu::BindingResource::TextureView(&views[0]),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::TextureView(&views[1]),
                            },
                            wgpu::BindGroupEntry {
                                binding: 2,
                                resource: scales[side].as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 3,
                                resource: rejected.as_entire_binding(),
                            },
                        ],
                    })
                })
            });
        Self {
            textures,
            scales,
            groups,
            compose,
            land,
            rejected,
        }
    }
}

pub(super) fn compose_group(
    device: &wgpu::Device,
    params: &wgpu::Buffer,
    textures: &[wgpu::Texture; 2],
    layout: &wgpu::BindGroupLayout,
) -> wgpu::BindGroup {
    let views = textures.each_ref().map(super::stop_view);
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(COMPOSE),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&views[0]),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&views[1]),
            },
        ],
    })
}

impl Layer {
    pub(crate) fn submitted(&mut self) {
        if let Some(sample) = self.pending.take() {
            self.committed = Some(sample);
            self.refresh.commit(sample.weather, sample.cleared_history);
            self.ordinal = self.ordinal.wrapping_add(1);
            if self.programs.fill_light.is_some() {
                self.light_cache.record_into(&mut self.light_record);
                self.light_cache
                    .submitted(self.ordinal, &mut self.light_record);
            }
        }
        self.temporal.clock.submitted();
    }
}
