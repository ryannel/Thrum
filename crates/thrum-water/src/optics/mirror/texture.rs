use thrum_render::{
    binding,
    contribution::{
        AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, EffectAccess, EffectCadence,
        EffectGraph, SceneSurface, SecondaryView,
    },
    graph::{AccessKind, ResourceDescriptor, ResourceScope},
};

use super::{COUNT, RECORD_BYTES, STATE_BYTES, records};
use wgpu::util::DeviceExt;

pub(super) const PASS: &str = "water mirror filter";
const COLOUR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;
const OWNER: u64 = 0x6d69_7272;

pub(super) struct Images {
    colour: wgpu::Texture,
    depth: wgpu::Texture,
    colour_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    layers: [Layer; COUNT],
}

struct Layer {
    base: wgpu::BindGroup,
    levels: Vec<wgpu::BindGroup>,
}

#[derive(Clone)]
pub(super) struct Filter {
    device: thrum_render::runtime::DeviceSite,
    base: wgpu::ComputePipeline,
    base_layout: wgpu::BindGroupLayout,
    mip: wgpu::ComputePipeline,
    mip_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl Filter {
    pub(super) fn new(surface: &SceneSurface<'_>) -> Self {
        let device = surface.device;
        let compute = wgpu::ShaderStages::COMPUTE;
        let dimension = wgpu::TextureViewDimension::D2;
        let sampled = |index, sample| binding::texture(index, compute, sample, dimension);
        let write = |index, format| {
            binding::storage_texture(
                index,
                compute,
                wgpu::StorageTextureAccess::WriteOnly,
                format,
                dimension,
            )
        };
        let float = wgpu::TextureSampleType::Float { filterable: false };
        let input = declaration(Vec::new()).input_layout(device);
        let source =
            SecondaryView::record_wgsl().to_owned() + &records() + include_str!("filter.wgsl");
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(PASS),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline = |entry, entries: &[wgpu::BindGroupLayoutEntry]| {
            let group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(entry),
                entries,
            });
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(entry),
                bind_group_layouts: &[Some(surface.view_layout), Some(&input), Some(&group)],
                immediate_size: 0,
            });
            let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                module: &shader,
                entry_point: Some(entry),
                cache: None,
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            });
            (pipeline, group.into_raw())
        };
        let (base, base_layout) = pipeline(
            "copy_mirror",
            &[
                sampled(0, float),
                sampled(1, wgpu::TextureSampleType::Depth),
                binding::uniform(2, compute, RECORD_BYTES),
                write(3, COLOUR),
                write(4, DEPTH),
                binding::storage(7, compute, false, STATE_BYTES),
                binding::uniform(8, compute, 16),
            ],
        );
        let (mip, mip_layout) = pipeline("filter_mirror", &[sampled(5, float), write(6, COLOUR)]);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some(PASS),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        Self {
            device: device.clone(),
            base,
            base_layout,
            mip,
            mip_layout,
            sampler,
        }
    }

    pub(super) fn sampler(&self) -> &wgpu::Sampler {
        &self.sampler
    }
}

impl Images {
    pub(super) fn new(
        filter: &Filter,
        slots: &[SecondaryView; COUNT],
        state: &wgpu::Buffer,
    ) -> Self {
        let device = &filter.device;
        let [width, height] = slots[0].maximum_extent();
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: u32::try_from(COUNT).expect("two mirror slots"),
        };
        let levels = width.max(height).ilog2() + 1;
        let texture = |format, mip_level_count| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(PASS),
                size,
                mip_level_count,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let colour = texture(COLOUR, levels);
        let depth = texture(DEPTH, 1);
        let colour_view = colour.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
        let layers = std::array::from_fn(|layer| {
            let slot = &slots[layer];
            let layer = u32::try_from(layer).expect("two mirror slots");
            let subresource = |texture: &wgpu::Texture, mip| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_mip_level: mip,
                    mip_level_count: Some(1),
                    base_array_layer: layer,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            };
            let layer_id = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(PASS),
                contents: bytemuck::bytes_of(&[layer, 0, 0, 0]),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let base = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS),
                layout: &filter.base_layout,
                entries: &[
                    view(0, slot.colour()),
                    view(1, slot.depth()),
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: slot.record().as_entire_binding(),
                    },
                    view(3, &subresource(&colour, 0)),
                    view(4, &subresource(&depth, 0)),
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: state.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 8,
                        resource: layer_id.as_entire_binding(),
                    },
                ],
            });
            let levels = (1..levels)
                .map(|mip| {
                    device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some(PASS),
                        layout: &filter.mip_layout,
                        entries: &[
                            view(5, &subresource(&colour, mip - 1)),
                            view(6, &subresource(&colour, mip)),
                        ],
                    })
                })
                .collect();
            Layer { base, levels }
        });
        Self {
            colour,
            depth,
            colour_view,
            depth_view,
            layers,
        }
    }

    pub(super) fn bytes(&self) -> [u64; 2] {
        [(&self.colour, 8), (&self.depth, 4)].map(|(texture, bytes)| {
            (0..texture.mip_level_count())
                .map(|mip| {
                    let size = texture
                        .size()
                        .mip_level_size(mip, wgpu::TextureDimension::D2);
                    bytes
                        * u64::from(size.width)
                        * u64::from(size.height)
                        * u64::from(size.depth_or_array_layers)
                })
                .sum()
        })
    }

    pub(super) fn views(&self) -> [&wgpu::TextureView; 2] {
        [&self.colour_view, &self.depth_view]
    }

    pub(super) fn encode(&self, filter: &Filter, mask: u32, pass: &mut wgpu::ComputePass<'_>) {
        let dispatch = |pass: &mut wgpu::ComputePass<'_>, mip| {
            let size = self
                .colour
                .size()
                .mip_level_size(mip, wgpu::TextureDimension::D2);
            pass.dispatch_workgroups(size.width.div_ceil(8), size.height.div_ceil(8), 1);
        };
        for (i, layer) in self.layers.iter().enumerate() {
            if mask & (1 << i) == 0 {
                continue;
            }
            pass.set_pipeline(&filter.base);
            pass.set_bind_group(2, &layer.base, &[]);
            dispatch(pass, 0);
            pass.set_pipeline(&filter.mip);
            for (mip, group) in (1..).zip(&layer.levels) {
                pass.set_bind_group(2, group, &[]);
                dispatch(pass, mip);
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn resize_graph(&self, graph: &mut EffectGraph, index: usize) {
        let indices: [usize; 2] =
            std::array::from_fn(|i| graph.after_opaque[index].accesses[i].resource);
        for (resource, texture) in indices.into_iter().zip([&self.colour, &self.depth]) {
            graph.resources[resource].0 = ResourceDescriptor::of_texture(texture);
            for access in graph
                .after_opaque
                .iter_mut()
                .flat_map(|pass| &mut pass.accesses)
            {
                if access.resource == resource {
                    access.range.end =
                        u64::from(texture.mip_level_count() * texture.depth_or_array_layers());
                }
            }
        }
    }

    pub(super) fn declare(
        &self,
        graph: &mut EffectGraph,
        state: &wgpu::Buffer,
    ) -> [EffectAccess; 3] {
        let reads = [(0, &self.colour), (1, &self.depth)].map(|(index, texture)| {
            let resource = graph.resources.len();
            graph.resources.push((
                ResourceDescriptor::of_texture(texture),
                ResourceScope::Persistent {
                    owner: OWNER + index,
                    epoch: 0,
                    initialized: true,
                },
            ));
            EffectAccess {
                resource,
                range: 0..u64::from(texture.mip_level_count() * texture.depth_or_array_layers()),
                kind: AccessKind::SampledRead,
                view: Some(wgpu::TextureViewDimension::D2Array),
                history: None,
            }
        });
        let resource = graph.resources.len();
        graph.resources.push((
            ResourceDescriptor::Buffer {
                bytes: state.size(),
                usage: state.usage(),
            },
            ResourceScope::Persistent {
                owner: OWNER + 2,
                epoch: 0,
                initialized: true,
            },
        ));
        let [colour, depth] = reads;
        let reads = [
            colour,
            depth,
            EffectAccess {
                resource,
                range: 0..state.size(),
                kind: AccessKind::StorageRead,
                view: None,
                history: None,
            },
        ];
        let writes = reads.each_ref().map(|read| EffectAccess {
            // The producer binds one mip and array layer per dispatch.
            kind: AccessKind::StorageWrite,
            view: None,
            ..read.clone()
        });
        graph.after_opaque.push(declaration(writes.into()));
        reads
    }
}

fn view(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

fn declaration(accesses: Vec<EffectAccess>) -> AfterOpaquePass {
    AfterOpaquePass {
        name: PASS.into(),
        kind: AfterOpaqueKind::Compute,
        cadence: EffectCadence::Skippable,
        accesses,
        depth: false,
        write_depth: false,
        refraction: false,
        images: AfterOpaqueImages::None,
    }
}
