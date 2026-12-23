use thrum_render::{
    atmosphere::EnvironmentProducts,
    binding,
    contribution::{
        AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, EffectAccess, EffectCadence,
        EffectGraph, SceneSurface, SecondaryView,
    },
    graph::{AccessKind, ResourceDescriptor, ResourceScope},
};

use super::{COUNT, RECORD_BYTES, STATE_BYTES, surface_records};
use wgpu::util::DeviceExt;

pub(super) const PASS: &str = "water mirror filter";
const COLOUR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;
const OWNER: u64 = 0x6d69_7272;

pub(super) struct Images {
    colour: wgpu::Texture,
    depth: Option<(wgpu::Texture, wgpu::TextureView)>,
    colour_view: wgpu::TextureView,

    layers: [Layer; COUNT],
}

struct Layer {
    base: wgpu::BindGroup,
    levels: Vec<wgpu::BindGroup>,
}

#[derive(Clone)]
struct Medium {
    light: [wgpu::BindGroup; 2],
    coefficients: wgpu::TextureView,
    reflected_sun: wgpu::TextureView,
}

impl Medium {
    fn prepare(surface: &SceneSurface<'_>) -> Option<(EnvironmentProducts, Self)> {
        let target = surface.view_volume_medium_target()?;
        let light = surface.environment_products_with_cloud()?;
        if light.reads_ground_band() != Some(true) {
            return None;
        }
        let coefficients = target
            .coefficients
            .create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });
        let groups = [light.group(0)?.clone(), light.group(1)?.clone()];
        Some((
            light,
            Self {
                light: groups,
                coefficients,
                reflected_sun: surface.reflected_medium_sun()?,
            },
        ))
    }
}

#[derive(Clone)]
pub(super) struct Filter {
    medium: Option<Medium>,
    pub(super) exposure_side: usize,
    device: thrum_render::runtime::DeviceSite,
    base: thrum_render::runtime::ComputePipeline,
    base_layout: wgpu::BindGroupLayout,
    mip: thrum_render::runtime::ComputePipeline,
    mip_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    buffered: bool,
}

impl Filter {
    pub(super) fn new(surface: &SceneSurface<'_>, buffered: bool) -> Self {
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
        let medium = Medium::prepare(surface);
        let air = medium.as_ref().map_or_else(
            || "fn mirror_air(pixel:vec2<f32>, depth:f32, source:vec4<f32>)->vec4<f32>{return source;}".to_owned(),
            |(light,_)| crate::prepare::receiver_environment(light)
                + crate::VIEW_RECORDS
                + include_str!("reflected.wgsl"),
        );
        let source = air
            + SecondaryView::record_wgsl()
            + &surface_records(buffered)
            + include_str!("filter.wgsl")
            + if buffered {
                include_str!("write_buffer.wgsl")
            } else {
                include_str!("write_texture.wgsl")
            };
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(PASS),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline = |entry, entries: &[wgpu::BindGroupLayoutEntry]| {
            let group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(entry),
                entries,
            });
            let mut layouts = [Some(surface.view_layout), Some(&input), None, Some(&group)];
            if entry == "copy_mirror"
                && let Some((light, _)) = &medium
            {
                layouts[2] = Some(&light.layout);
            }
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(entry),
                bind_group_layouts: &layouts,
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
        let mut copy = vec![
            sampled(0, float),
            sampled(1, wgpu::TextureSampleType::Depth),
            binding::uniform(2, compute, RECORD_BYTES),
            write(3, COLOUR),
            binding::storage(7, compute, false, if buffered { 0 } else { STATE_BYTES }),
            binding::uniform(8, compute, 16),
        ];
        if !buffered {
            copy.push(write(4, DEPTH));
        }
        if medium.is_some() {
            copy.extend([9, 10].map(|index| {
                binding::texture(
                    index,
                    compute,
                    wgpu::TextureSampleType::Float { filterable: true },
                    wgpu::TextureViewDimension::D2Array,
                )
            }));
        }
        let (base, base_layout) = pipeline("copy_mirror", &copy);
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
            medium: medium.map(|(_, bindings)| bindings),
            exposure_side: 0,
            base,
            base_layout,
            mip,
            mip_layout,
            sampler,
            buffered,
        }
    }

    pub(super) fn state(
        &self,
        slots: &[SecondaryView; COUNT],
    ) -> Result<wgpu::Buffer, &'static str> {
        let [width, height] = slots[0].maximum_extent();
        let size = if self.buffered {
            STATE_BYTES + u64::from(width) * u64::from(height) * COUNT as u64 * 4
        } else {
            STATE_BYTES
        };
        if size > self.device.limits().max_storage_buffer_binding_size
            || size > self.device.limits().max_buffer_size
        {
            return Err("water mirror storage exceeds device limits");
        }
        Ok(self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water mirror levels and optional depth"),
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }))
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
        let depth = (!filter.buffered).then(|| {
            let image = texture(DEPTH, 1);
            let view = image.create_view(&wgpu::TextureViewDescriptor::default());
            (image, view)
        });
        let colour_view = colour.create_view(&wgpu::TextureViewDescriptor::default());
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
            let depth_slice = depth.as_ref().map(|(image, _)| subresource(image, 0));
            let base_colour = subresource(&colour, 0);
            let mut entries = vec![
                view(0, slot.colour()),
                view(1, slot.depth()),
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: slot.record().as_entire_binding(),
                },
                view(3, &base_colour),
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: state.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: layer_id.as_entire_binding(),
                },
            ];
            if let Some(depth) = &depth_slice {
                entries.push(view(4, depth));
            }
            if let Some(m) = &filter.medium {
                entries.push(view(9, &m.coefficients));
                entries.push(view(10, &m.reflected_sun));
            }
            let base = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS),
                layout: &filter.base_layout,
                entries: &entries,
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
            layers,
        }
    }

    pub(super) fn bytes(&self) -> [u64; 2] {
        let size = self.colour.size();
        let pixels = |s: wgpu::Extent3d| {
            u64::from(s.width) * u64::from(s.height) * u64::from(s.depth_or_array_layers)
        };
        let colour = (0..self.colour.mip_level_count())
            .map(|mip| 8 * pixels(size.mip_level_size(mip, wgpu::TextureDimension::D2)))
            .sum();
        [colour, 4 * pixels(size)]
    }

    pub(super) fn views(&self) -> (&wgpu::TextureView, Option<&wgpu::TextureView>) {
        (&self.colour_view, self.depth.as_ref().map(|(_, view)| view))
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
            pass.set_bind_group(3, &layer.base, &[]);
            if let Some(m) = &filter.medium {
                pass.set_bind_group(2, m.light.get(filter.exposure_side), &[]);
            }
            dispatch(pass, 0);
            pass.set_pipeline(&filter.mip);
            for (mip, group) in (1..).zip(&layer.levels) {
                pass.set_bind_group(3, group, &[]);
                dispatch(pass, mip);
            }
        }
    }

    fn resources(&self, state: &wgpu::Buffer) -> Vec<(ResourceDescriptor, u64)> {
        let texture = |t: &wgpu::Texture| {
            (
                ResourceDescriptor::of_texture(t),
                u64::from(t.mip_level_count() * t.depth_or_array_layers()),
            )
        };
        let mut resources = vec![texture(&self.colour)];
        if let Some((image, _)) = &self.depth {
            resources.push(texture(image));
        }
        resources.push((
            ResourceDescriptor::Buffer {
                bytes: state.size(),
                usage: state.usage(),
            },
            state.size(),
        ));
        resources
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn resize_graph(&self, graph: &mut EffectGraph, index: usize, state: &wgpu::Buffer) {
        for (i, (descriptor, end)) in self.resources(state).into_iter().enumerate() {
            let resource = graph.after_opaque[index].accesses[i].resource;
            graph.resources[resource].0 = descriptor;
            for access in graph
                .after_opaque
                .iter_mut()
                .flat_map(|pass| &mut pass.accesses)
            {
                if access.resource == resource {
                    access.range.end = end;
                }
            }
        }
    }

    pub(super) fn declare(
        &self,
        graph: &mut EffectGraph,
        state: &wgpu::Buffer,
    ) -> Vec<EffectAccess> {
        let reads: Vec<_> = self
            .resources(state)
            .into_iter()
            .enumerate()
            .map(|(index, (descriptor, end))| {
                let texture = !matches!(descriptor, ResourceDescriptor::Buffer { .. });
                let resource = graph.resources.len();
                graph.resources.push((
                    descriptor,
                    ResourceScope::Persistent {
                        owner: OWNER + index as u64,
                        epoch: 0,
                        initialized: true,
                    },
                ));
                EffectAccess {
                    resource,
                    range: 0..end,
                    kind: if texture {
                        AccessKind::SampledRead
                    } else {
                        AccessKind::StorageRead
                    },
                    view: texture.then_some(wgpu::TextureViewDimension::D2Array),
                    history: None,
                }
            })
            .collect();
        let writes = reads.iter().map(|read| EffectAccess {
            // The producer binds one mip and array layer per dispatch.
            kind: AccessKind::StorageWrite,
            view: None,
            ..read.clone()
        });
        graph.after_opaque.push(declaration(writes.collect()));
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
