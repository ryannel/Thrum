use super::super as layer;
use super::grid::{Bins, Parameters, SIZE};
use super::{FILL, Gpu, Kernel, OVERLAY, Sky, grid, lighting::Lighting};
use crate::noise::{Noise, SHAPE_SIZE};
use thrum_render::{
    binding,
    contribution::{AfterOpaqueKind, SceneSurface},
    runtime::{DeviceSite, FrameError},
};
use wgpu::{
    BindGroupEntry as Entry, BindingResource as Resource, ShaderStages as Stage,
    TextureViewDimension as View,
};

pub(super) fn buffer(
    device: &DeviceSite,
    name: &str,
    size: u64,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(name),
        size,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn cirrus_texture(device: &DeviceSite) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cirrus releases"),
        size: wgpu::Extent3d {
            width: super::Cirrus::SIDE,
            height: super::Cirrus::SIDE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

fn volume(
    device: &DeviceSite,
    label: &str,
    [width, height, depth_or_array_layers]: [u32; 3],
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers,
        },
        dimension: wgpu::TextureDimension::D3,
        mip_level_count: 1,
        sample_count: 1,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

pub(super) fn tex(binding: u32, view: &wgpu::TextureView) -> Entry<'_> {
    Entry {
        binding,
        resource: Resource::TextureView(view),
    }
}

pub(super) fn buf(binding: u32, b: &wgpu::Buffer) -> Entry<'_> {
    Entry {
        binding,
        resource: b.as_entire_binding(),
    }
}

pub(super) fn sampler(binding: u32, s: &wgpu::Sampler) -> Entry<'_> {
    Entry {
        binding,
        resource: Resource::Sampler(s),
    }
}

pub(super) fn kernel(
    device: &DeviceSite,
    label: &str,
    entry: &str,
    source: &str,
    groups: &[Option<&wgpu::BindGroupLayout>],
    entries: &[Entry<'_>],
) -> Kernel {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    compiled(device, label, entry, &module, groups, entries)
}

pub(super) fn compiled(
    device: &DeviceSite,
    label: &str,
    entry: &str,
    module: &wgpu::ShaderModule,
    groups: &[Option<&wgpu::BindGroupLayout>],
    entries: &[Entry<'_>],
) -> Kernel {
    let layout = (!groups.is_empty()).then(|| {
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: groups,
            immediate_size: 0,
        })
    });
    let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: layout.as_deref(),
        module,
        entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout: &pipeline.get_bind_group_layout(if groups.is_empty() {
            0
        } else {
            u32::try_from(groups.len() - 1).expect("bounded layout")
        }),
        entries,
    });
    Kernel { pipeline, group }
}

fn texture_slot(index: u32, dim: View, format: wgpu::TextureFormat) -> wgpu::BindGroupLayoutEntry {
    binding::storage_texture(
        index,
        Stage::COMPUTE,
        wgpu::StorageTextureAccess::WriteOnly,
        format,
        dim,
    )
}

pub(super) fn view_source(environment: &str, overlay: bool) -> String {
    let main = if overlay {
        concat!(
            include_str!("../cube.wgsl"),
            "\n",
            include_str!("overlay.wgsl")
        )
    } else {
        include_str!("view.wgsl")
    };
    [
        environment,
        &grid::shader(),
        include_str!("../params.wgsl"),
        include_str!("shower_common.wgsl"),
        include_str!("billow.wgsl"),
        include_str!("ray.wgsl"),
        main,
    ]
    .join("\n")
}

pub(super) fn compose_source() -> String {
    [
        include_str!("../params.wgsl"),
        include_str!("../view.wgsl"),
        include_str!("compose.wgsl"),
    ]
    .join("\n")
}

pub(super) fn shower_source() -> String {
    [
        include_str!("../params.wgsl"),
        include_str!("../view.wgsl"),
        include_str!("shower_common.wgsl"),
        include_str!("shower.wgsl"),
    ]
    .join("\n")
}

fn compose(
    surface: &SceneSurface<'_>,
    params: &wgpu::Buffer,
    shower: &wgpu::Buffer,
    targets: &[wgpu::TextureView; 2],
    filter: &wgpu::Sampler,
    input: &wgpu::BindGroupLayout,
) -> (
    thrum_render::runtime::RenderPipeline,
    thrum_render::runtime::RenderPipeline,
    wgpu::BindGroup,
) {
    let device = surface.device;
    let texture = |i| {
        binding::texture(
            i,
            Stage::FRAGMENT,
            wgpu::TextureSampleType::Float { filterable: true },
            View::D2Array,
        )
    };
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(layer::COMPOSE),
        entries: &[
            binding::uniform(0, Stage::VERTEX_FRAGMENT, params.size()),
            binding::uniform(4, Stage::VERTEX, shower.size()),
            texture(1),
            texture(2),
            binding::sampler(3, Stage::FRAGMENT, wgpu::SamplerBindingType::Filtering),
        ],
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(layer::COMPOSE),
        layout: &layout,
        entries: &[
            buf(0, params),
            tex(1, &targets[0]),
            tex(2, &targets[1]),
            sampler(3, filter),
            buf(4, shower),
        ],
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(layer::COMPOSE),
        source: wgpu::ShaderSource::Wgsl(compose_source().into()),
    });
    let drops = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("open-air shower"),
        source: wgpu::ShaderSource::Wgsl(shower_source().into()),
    });
    (
        layer::prepare::compose_pipeline(surface, input, &layout, &shader, true),
        layer::prepare::compose_pipeline(surface, input, &layout, &drops, false),
        group,
    )
}

fn field_kernels(
    device: &DeviceSite,
    params: &wgpu::Buffer,
    [parcels, indices, columns]: [&wgpu::Buffer; 3],
    field: [&wgpu::TextureView; 2],
    air: [&wgpu::TextureView; 3],
    noise: &Noise,
    ground: &wgpu::Texture,
    storm: bool,
) -> (Kernel, Lighting, Kernel, wgpu::Sampler) {
    let mid = field[0];
    let shallow = air[0];
    let filter = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("cloud field"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let fill = kernel(
        device,
        FILL,
        "deposit",
        &grid::fill_shader(),
        &[],
        &[
            buf(0, params),
            buf(1, parcels),
            buf(2, indices),
            tex(3, mid),
            noise.bind(4),
            sampler(5, &noise.sampler),
            tex(6, shallow),
            buf(7, columns),
        ],
    );
    let (light, shadow) = Lighting::prepare(
        device,
        params,
        field,
        air,
        [&filter, &noise.sampler],
        ground,
        storm,
    );

    (fill, light, shadow, filter)
}

fn source_buffers(
    device: &DeviceSite,
    source: &thrum_cloud_model::Front,
    cells: [u32; 3],
    storage: grid::Capacity,
) -> [wgpu::Buffer; 3] {
    let [parcel_bytes, index_bytes] = storage.bytes();
    let parcels = buffer(
        device,
        "front parcels",
        parcel_bytes,
        wgpu::BufferUsages::STORAGE,
    );
    let indices = buffer(
        device,
        "front tiles",
        index_bytes,
        wgpu::BufferUsages::STORAGE,
    );
    let count = if source.has_deck() {
        u64::from(cells[0]) * u64::from(cells[2]) * u64::from(source.deck_layers())
    } else {
        1
    };
    let columns = buffer(
        device,
        "lifted layer",
        16 * count,
        wgpu::BufferUsages::STORAGE,
    );

    [parcels, indices, columns]
}

impl Sky {
    fn prepare_mist(
        &self,
        surface: &SceneSurface<'_>,
        environment: &layer::EnvironmentProducts,
        filter: &wgpu::Sampler,
        ground: &wgpu::Texture,
        mapping: &wgpu::Buffer,
    ) -> Result<Option<Box<super::mist::Mist>>, FrameError> {
        self.mist
            .as_ref()
            .map(|config| {
                super::mist::Mist::prepare(
                    surface,
                    config,
                    self.seed,
                    environment,
                    filter,
                    ground,
                    mapping,
                )
            })
            .transpose()
            .map_err(|e| crate::shade::frame_prepare_error(&e))
    }

    pub(super) fn prepare(
        &self,
        surface: &SceneSurface<'_>,
    ) -> Result<(Gpu, wgpu::CommandBuffer), FrameError> {
        let device = surface.device;
        let environment = surface
            .environment_products()
            .ok_or(FrameError::InvalidState("front requires the atmosphere"))?;
        let (ground, mapping) = surface
            .sun_path_target()
            .ok_or(FrameError::InvalidState("front requires a Sun path target"))?;
        let overlay = surface
            .sky_overlay_target()
            .ok_or(FrameError::InvalidState(
                "front requires a sky light target",
            ))?;
        let capacity = surface.render_capacity.unwrap_or(self.extent);
        let storage = grid::Capacity::for_source(&self.source);
        if capacity.contains(&0)
            || surface.limits.max_texture_dimension_3d < SIZE[0]
            || storage
                .bytes()
                .into_iter()
                .any(|b| b > surface.limits.max_storage_buffer_binding_size)
        {
            return Err(FrameError::ContributionDeviceLimit(
                "front volume or tile storage".into(),
            ));
        }
        let noise = Noise::new(device, SHAPE_SIZE, "front billows");
        let init = noise.prepare(device, self.seed, "shape");
        let grid = grid::Grid::new(&self.source);
        let params = buffer(
            device,
            "front parameters",
            size_of::<Parameters>() as u64,
            wgpu::BufferUsages::UNIFORM,
        );
        let cells = grid::volume(&self.source);
        let [parcels, indices, columns] = source_buffers(device, &self.source, cells, storage);
        let view = layer::parameter_buffer(device);
        let shower_light = buffer(
            device,
            "local rain light",
            32,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::UNIFORM,
        );
        let transport = layer::prepare::transport_textures(device, capacity, false);
        let density = volume(device, "frontal condensate", cells);
        let lighting = volume(device, "frontal lighting", cells);
        let ice = cirrus_texture(device);
        let releases = ice.create_view(&wgpu::TextureViewDescriptor::default());
        // Without mixed parcels the dispatch has no shallow tail and
        // the zero inverse height disables all reads. Keep legal bindings.
        let mixed = grid::mixed_volume(&self.source);
        let shallow_density = volume(device, "mixed layer condensate", mixed);
        let shallow_lighting = volume(device, "mixed layer light", mixed);
        let shallow = shallow_density.create_view(&wgpu::TextureViewDescriptor::default());
        let bright = shallow_lighting.create_view(&wgpu::TextureViewDescriptor::default());
        let mid = density.create_view(&wgpu::TextureViewDescriptor::default());
        let lit = lighting.create_view(&wgpu::TextureViewDescriptor::default());
        let (fill, light, shadow, filter) = field_kernels(
            device,
            &params,
            [&parcels, &indices, &columns],
            [&mid, &lit],
            [&shallow, &bright, &releases],
            &noise,
            &ground,
            self.source.has_cold_pool() && !self.source.has_deck(),
        );
        let input = layer::declaration(layer::TRACE, AfterOpaqueKind::Compute, Vec::new())
            .input_layout(device);
        let shared_view = |index| {
            binding::texture(
                index,
                Stage::COMPUTE,
                wgpu::TextureSampleType::Float { filterable: true },
                View::D3,
            )
        };
        let shared_filter =
            |index| binding::sampler(index, Stage::COMPUTE, wgpu::SamplerBindingType::Filtering);
        let format = wgpu::TextureFormat::Rgba16Float;
        let slots = [
            binding::uniform(0, Stage::COMPUTE, params.size()),
            shared_view(1),
            shared_filter(2),
            shared_view(3),
            shared_filter(4),
            binding::uniform(5, Stage::COMPUTE, view.size()),
            shared_view(8),
            shared_view(9),
            shared_view(12),
            binding::texture(
                10,
                Stage::COMPUTE,
                wgpu::TextureSampleType::Float { filterable: true },
                View::D2,
            ),
            texture_slot(6, View::D2Array, format),
            texture_slot(7, View::D2Array, format),
            binding::storage(11, Stage::COMPUTE, false, shower_light.size()),
        ];
        let resources = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("front light and view"),
            entries: &slots,
        });
        let reflect_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("front sky light"),
            entries: &slots[..10],
        });
        let targets = transport.each_ref().map(layer::stop_view);
        let entries = [
            buf(0, &params),
            tex(1, &lit),
            sampler(2, &filter),
            noise.bind(3),
            sampler(4, &noise.sampler),
            buf(5, &view),
            tex(8, &mid),
            tex(9, &bright),
            tex(12, &shallow),
            tex(10, &releases),
            tex(6, &targets[0]),
            tex(7, &targets[1]),
            buf(11, &shower_light),
        ];
        let trace = kernel(
            device,
            layer::TRACE,
            "weather_view",
            &view_source(&environment.shader_source, false),
            &[Some(&environment.layout), Some(&input), Some(&resources)],
            &entries,
        );
        let cube_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(OVERLAY),
            entries: &[texture_slot(0, View::D2Array, format)],
        });
        let faces = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(OVERLAY),
            layout: &cube_layout,
            entries: &[tex(
                0,
                &overlay.create_view(&wgpu::TextureViewDescriptor::default()),
            )],
        });
        let reflect = kernel(
            device,
            OVERLAY,
            "weather_overlay",
            &view_source(&environment.shader_source, true),
            &[
                Some(&environment.layout),
                Some(&cube_layout),
                Some(&reflect_layout),
            ],
            &entries[..10],
        );
        let (compose, streaks, blend) =
            compose(surface, &view, &shower_light, &targets, &filter, &input);
        let mist = self.prepare_mist(surface, &environment, &filter, &ground, &mapping)?;
        Ok((
            Gpu {
                mist,
                queue: surface.queue.clone(),
                generation: surface.generation,
                environment,
                params,
                view,
                parcels,
                indices,
                columns,
                transport,
                noise,
                ground,
                mapping,
                overlay,
                density,
                lighting,
                shallow_density,
                shallow_lighting,
                ice,
                fill,
                light,
                shadow,
                trace,
                faces,
                reflect,
                compose,
                streaks,
                shower_light,
                blend,
                grid,
                bins: Bins::new(storage),
                capacity,
                active: [0; 2],
                field: None,
                previous: None,
                pending: None,
                report: super::FrontReport::default(),
            },
            init,
        ))
    }
}
