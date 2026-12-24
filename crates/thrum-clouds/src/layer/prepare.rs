use std::fmt::Write as _;

use super::{
    AfterOpaqueKind, COMPOSE, Error, FIELD, Layer, SceneSurface, SkyProfile, Stops, TRACE, Uniform,
    WeatherMap, declaration,
};
use crate::{
    ground::{
        GroundField,
        band::Band,
        lighting::{self, FIRST, LightTable},
    },
    noise::{DETAIL_SIZE, Noise},
};
use thrum_render::{binding, runtime::PipelineInput};

fn validate_profile(profile: SkyProfile, max_extent: u32) -> Result<(), Error> {
    if profile.extent.contains(&0)
        || !profile.step.is_finite()
        || profile.step <= 0.0
        || profile.light_samples > 3
        || ![1, 2, 4].contains(&profile.refresh_stride)
    {
        return Err(Error::Unsupported("cloud layer extent or march controls"));
    }
    if profile.extent.into_iter().any(|side| side > max_extent) {
        return Err(Error::DeviceLimit("cloud layer texture extent"));
    }
    Ok(())
}

pub(super) fn transport_textures(
    device: &wgpu::Device,
    extent: [u32; 2],
    ground: bool,
) -> [wgpu::Texture; 2] {
    std::array::from_fn(|_| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cloud layer transport"),
            size: wgpu::Extent3d {
                width: extent[0].div_ceil(2),
                height: extent[1].div_ceil(2),
                depth_or_array_layers: if ground { 4 } else { 1 },
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    })
}

fn prepare_detail_noise(
    device: &thrum_render::runtime::DeviceSite,
    seed: u32,
    accepted: Option<&Layer>,
) -> (Noise, Option<wgpu::CommandBuffer>) {
    if let Some(layer) = accepted {
        (layer.detail_noise.clone(), None)
    } else {
        let noise = Noise::new(device, DETAIL_SIZE, "cloud detail noise");
        let command = noise.prepare(device, seed, "detail");
        (noise, Some(command))
    }
}

impl Layer {
    #[expect(
        clippy::too_many_lines,
        reason = "prepare the layer's texture bindings and fixed pipelines together"
    )]
    pub(crate) fn new(
        surface: &SceneSurface<'_>,
        weather: &WeatherMap,
        sun: &crate::SunPath,
        target: (&wgpu::Texture, &wgpu::Buffer),
        placed_map: Option<&wgpu::Texture>,
        profile: SkyProfile,
        follows_extent: bool,
        shapes: Option<&crate::shapes::Shapes>,
        accepted: Option<&Self>,
        ground: Option<(&GroundField, &LightTable, &Band, &wgpu::Buffer)>,
    ) -> Result<(Self, Option<wgpu::CommandBuffer>), Error> {
        validate_profile(profile, surface.limits.max_texture_dimension_2d)?;
        let device = surface.device;
        let (detail_noise, initialization) = prepare_detail_noise(device, weather.seed(), accepted);
        let environment = if ground.is_some() && shapes.is_some() {
            surface.environment_transport_products()
        } else {
            surface.environment_products()
        }
        .ok_or(Error::Unsupported(
            "cloud Sky requires the physical environment",
        ))?;
        let params = ground.map_or_else(
            || super::parameter_buffer(device),
            |(_, _, _, params)| params.clone(),
        );
        let lighting =
            super::light::Lighting::new(surface, weather, &environment, ground.is_some())?;
        let sparse_stops = weather.volume.local_volumes() && ground.is_none() && shapes.is_none();
        let ground_stops = ground.is_some();
        let stops = if ground_stops {
            Stops::PerPixel
        } else if sparse_stops {
            Stops::SparseSky
        } else {
            Stops::Centre
        };
        let render_capacity = surface.render_capacity.unwrap_or(profile.extent);
        let capacity = if ground_stops || follows_extent {
            std::array::from_fn(|i| profile.extent[i].max(render_capacity[i]))
        } else {
            profile.extent
        };
        let retained = accepted.filter(|layer| {
            let texture = &layer.textures[0];
            [texture.width(), texture.height()] == capacity.map(|side| side.div_ceil(2))
        });
        let textures = retained.map_or_else(
            || transport_textures(device, capacity, stops != Stops::Centre),
            |layer| layer.textures.clone(),
        );
        let uniform_entry = binding::uniform(
            0,
            wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::FRAGMENT,
            size_of::<Uniform>() as u64,
        );
        let texture_entry = |binding, storage, filterable| {
            let visibility = wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::FRAGMENT;
            if storage {
                binding::storage_texture(
                    binding,
                    visibility,
                    wgpu::StorageTextureAccess::WriteOnly,
                    wgpu::TextureFormat::Rgba16Float,
                    wgpu::TextureViewDimension::D2Array,
                )
            } else {
                binding::texture(
                    binding,
                    visibility,
                    wgpu::TextureSampleType::Float { filterable },
                    wgpu::TextureViewDimension::D2Array,
                )
            }
        };
        let mut trace_entries = vec![
            uniform_entry,
            texture_entry(1, false, false),
            texture_entry(2, false, false),
            texture_entry(3, true, false),
            texture_entry(4, true, false),
            texture_entry(5, false, true),
            texture_entry(6, false, true),
            texture_entry(7, false, true),
            binding::storage(9, wgpu::ShaderStages::COMPUTE, true, 0),
            binding::uniform(10, wgpu::ShaderStages::COMPUTE, lighting.ambient.size()),
            binding::texture(
                11,
                wgpu::ShaderStages::COMPUTE,
                wgpu::TextureSampleType::Float { filterable: true },
                wgpu::TextureViewDimension::D3,
            ),
            binding::texture(
                12,
                wgpu::ShaderStages::COMPUTE,
                wgpu::TextureSampleType::Float { filterable: true },
                wgpu::TextureViewDimension::D3,
            ),
            binding::sampler(
                13,
                wgpu::ShaderStages::COMPUTE,
                wgpu::SamplerBindingType::Filtering,
            ),
            binding::uniform(8, wgpu::ShaderStages::COMPUTE, 96),
        ];
        let use_textures = weather.volume.use_textures();
        trace_entries.extend(crate::WeatherVolume::read_layout(20, 21, 22, use_textures));
        trace_entries.push(binding::storage(23, wgpu::ShaderStages::COMPUTE, false, 0));
        let light_cache = {
            let (fine, coarse) = weather.volume.light_levels();
            super::light_cache::LightCache::new(
                device,
                surface.queue,
                &fine,
                coarse
                    .map(|bricks| bricks.slots)
                    .filter(|_| stops == Stops::SparseSky),
            )
        };
        if ground.is_some() {
            trace_entries.extend(GroundField::layout(FIRST));
            trace_entries.extend(LightTable::layout());
        }
        let trace_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(TRACE),
            entries: &trace_entries,
        });
        let views: Vec<_> = weather.textures()[..2]
            .iter()
            .map(|t| {
                t.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..Default::default()
                })
            })
            .chain(textures.iter().map(super::stop_view))
            .chain(sun.products().iter().map(|t| {
                t.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..wgpu::TextureViewDescriptor::default()
                })
            }))
            .collect();
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: params.as_entire_binding(),
        }];
        entries.extend(views.iter().enumerate().map(|(i, v)| wgpu::BindGroupEntry {
            binding: [1, 2, 3, 4, 5, 6, 7][i],
            resource: wgpu::BindingResource::TextureView(v),
        }));
        entries.push(wgpu::BindGroupEntry {
            binding: 8,
            resource: target.1.as_entire_binding(),
        });
        entries.push(wgpu::BindGroupEntry {
            binding: 9,
            resource: lighting.phase.as_entire_binding(),
        });
        entries.push(wgpu::BindGroupEntry {
            binding: 10,
            resource: lighting.ambient.as_entire_binding(),
        });
        entries.extend([
            sun.shape_noise.bind(11),
            detail_noise.bind(12),
            wgpu::BindGroupEntry {
                binding: 13,
                resource: wgpu::BindingResource::Sampler(&sun.shape_noise.sampler),
            },
        ]);
        entries.extend(weather.volume.read_entries(20, 21, 22));
        entries.push(wgpu::BindGroupEntry {
            binding: 23,
            resource: light_cache.buffer.as_entire_binding(),
        });
        if let Some((field, phases, band, _)) = ground {
            entries.extend(field.entries(FIRST));
            entries.extend(phases.entries(band));
        }
        #[cfg(not(target_arch = "wasm32"))]
        let trace_bindings = super::resize::TraceBindings::new(&trace_layout, &entries);
        let trace_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(TRACE),
            layout: &trace_layout,
            entries: &entries,
        });
        let input = declaration(TRACE, AfterOpaqueKind::Compute, Vec::new()).input_layout(device);
        let mut layouts = vec![Some(&environment.layout), Some(&input), Some(&trace_layout)];
        // Sparse stops never draw placed shapes, so their trace takes the
        // fourth group for the retained stops that land blocks keep.
        let land_layout = (stops == Stops::SparseSky).then(|| super::temporal::land_layout(device));
        if let Some(shapes) = shapes {
            layouts.push(Some(&shapes.layout));
        } else if let Some(land) = &land_layout {
            layouts.push(Some(land));
        }
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(TRACE),
            bind_group_layouts: &layouts,
            immediate_size: 0,
        });
        let quality = accepted.map_or(
            super::Quality {
                stride: profile.refresh_stride,
                light_samples: profile.light_samples,
                layer_percent: 100,
                step: profile.step,
                cap: super::MAX_TRACE_SAMPLES,
                lengthen: 0,
                sunlight: 100,
            },
            |layer| layer.quality,
        );
        let local_volumes = weather.volume.local_volumes();
        let has_coarse = weather.volume.has_coarse();
        let light_cache_enabled = light_cache.enabled();
        let compile_sparse_trace = stops == Stops::SparseSky && quality.stride > 1;
        let source = crate::weather_volume::key_shader(
            trace_shader(
                &environment,
                shapes.is_some(),
                stops,
                use_textures,
                light_cache_enabled,
                light_cache.requests,
                compile_sparse_trace,
            ),
            local_volumes,
            has_coarse,
        );
        let overlay = surface.sky_overlay_target().map(|target| {
            super::overlay::Overlay::new(
                surface,
                target,
                &environment,
                &trace_layout,
                shapes,
                ground.is_some(),
                local_volumes,
                has_coarse,
                use_textures,
            )
        });
        let fill_source = light_cache_enabled.then(|| {
            crate::weather_volume::key_shader(
                fill_light_shader_source(
                    &environment.shader_source,
                    use_textures,
                    light_cache.requests,
                ),
                local_volumes,
                has_coarse,
            )
        });
        let (trace, trace_sparse, fill_light) = trace_pipelines(
            device,
            &source,
            fill_source.as_deref(),
            &pipeline_layout,
            compile_sparse_trace,
        );
        let (field_layout, field_group) = field_bindings(
            device,
            weather,
            target.0,
            placed_map,
            environment.exposure_buffers(),
            ground.map(|(field, _, band, _)| (field, band)),
        );
        let (compose, compose_group, compose_layout) = compose(
            surface,
            &params,
            &textures,
            uniform_entry,
            |binding, storage| texture_entry(binding, storage, false),
            &input,
            ground_stops && local_volumes && shapes.is_none(),
        );
        let field_pipeline =
            field_pipeline(surface, &compose_layout, &field_layout, ground.is_some());
        let temporal = super::temporal::Temporal::new(
            surface,
            &params,
            &textures,
            &compose_layout,
            environment.exposure_buffers(),
            retained.map(|layer| &layer.temporal),
            land_layout.as_ref(),
        );
        #[cfg(not(target_arch = "wasm32"))]
        let resize_bindings = super::resize::Bindings {
            trace: trace_bindings,
            compose_layout,
        };
        Ok((
            Self {
                quality,
                environment,
                lighting,
                temporal,
                refresh: retained.map_or_else(super::refresh::RefreshCycle::default, |layer| {
                    layer.refresh.clone()
                }),
                committed: retained.and_then(|layer| layer.committed),
                pending: None,
                ordinal: accepted.map_or(0, |layer| layer.ordinal),
                trace_stride: accepted.map_or(1, |layer| layer.trace_stride),
                params,
                queue: surface.queue.clone(),
                textures,
                detail_noise,
                trace,
                trace_sparse,
                fill_light,
                light_cache: {
                    let mut cache = light_cache;
                    if let Some(layer) = accepted {
                        cache.set_selection(layer.local_light);
                    }
                    cache
                },
                local_light: accepted.map_or_else(Default::default, |layer| layer.local_light),
                local_light_age: accepted.map_or(4.0, |layer| layer.local_light_age),
                light_record: super::light_cache::LightRecord::default(),
                compose,
                field_pipeline,
                field_overlay: crate::FieldOverlay::Off,
                trace_group,
                cost_arm: (crate::shade::CostArm::Production, false),
                march_arm: crate::shade::MarchArm::Production,
                billow_detail: super::BillowDetail::Enabled,
                #[cfg(not(target_arch = "wasm32"))]
                resize_bindings,
                compose_group,
                field_group,
                has_placed_map: placed_map.is_some(),
                stops,
                profile_extent: profile.extent,
                follows_extent,
                local_volumes,
                render_extent: render_capacity,
                overlay,
            },
            initialization,
        ))
    }
}

fn trace_pipelines(
    device: &thrum_render::runtime::DeviceSite,
    source: &str,
    fill_source: Option<&str>,
    pipeline_layout: &wgpu::PipelineLayout,
    compile_sparse_trace: bool,
) -> (
    thrum_render::runtime::ComputePipeline,
    Option<[thrum_render::runtime::ComputePipeline; 2]>,
    Option<thrum_render::runtime::ComputePipeline>,
) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(TRACE),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let make = |module: &wgpu::ShaderModule, label, entry| {
        device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some(label),
            layout: Some(pipeline_layout),
            module,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
    };
    let trace = make(&shader, TRACE, "trace");
    let sparse = compile_sparse_trace.then(|| {
        [
            make(&shader, "cloud trace sky", "trace_sky"),
            make(&shader, "cloud trace surface", "trace_surface"),
        ]
    });
    let fill = fill_source.map(|fill_source| {
        let fill_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cloud local light cache"),
            source: wgpu::ShaderSource::Wgsl(fill_source.into()),
        });
        make(&fill_shader, "cloud local light cache", "fill_light_cache")
    });
    (trace, sparse, fill)
}

const FILL_LIGHT_SHADER: &str = concat!(
    include_str!("../layer.wgsl"),
    include_str!("billow.wgsl"),
    include_str!("trace_library.wgsl"),
    include_str!("light_cache.wgsl"),
    include_str!("light_cache_fill.wgsl"),
);

const TRACE_SHADER: &str = concat!(
    include_str!("../layer.wgsl"),
    include_str!("billow.wgsl"),
    "@group(1) @binding(0) var scene_depth:texture_depth_2d;\n",
    include_str!("trace_library.wgsl"),
    include_str!("stop_pixels.wgsl"),
    include_str!("trace_stops.wgsl"),
    include_str!("trace.wgsl"),
);
const DISABLED_LIGHT_CACHE_STUB: &str = r"
struct CloudLightCacheSample { day: vec2<f32>, low: vec2<f32>, probes: vec3<f32>, sky_far: f32, weight: f32 }
fn cloud_light_cache_none() -> CloudLightCacheSample { return CloudLightCacheSample(vec2(0.0), vec2(0.0), vec3(0.0), 0.0, 0.0); }
fn cloud_light_cache_selected() -> bool { return false; }
fn cloud_light_cache_read(point: vec3<f32>, distance: f32, deck: f32) -> CloudLightCacheSample { return cloud_light_cache_none(); }
fn cloud_daylight_cached(world: vec3<f32>, cache: CloudLightCacheSample, distance: f32, transmission: f32, shared_sun: f32) -> CloudDaylightLight { return CloudDaylightLight(0.0, 0.0, vec3(0.0)); }
fn cloud_valley_low_cached(world: vec3<f32>, point: vec3<f32>, cache: CloudLightCacheSample, distance: f32, twilight: f32, refine: f32) -> vec2<f32> { return vec2(0.0); }
fn cloud_valley_low_cached_light(cache: CloudLightCacheSample, distance: f32, transmission: f32) -> CloudLowLight { return CloudLowLight(0.0, vec3(0.0), 0.0); }
";
const OVERLAY_SHADER: &str = concat!(
    include_str!("../layer.wgsl"),
    include_str!("billow.wgsl"),
    include_str!("trace_library.wgsl"),
    "fn cloud_placed(point: vec3<f32>, footprint: f32) -> vec4<f32> { return cloud_coarse_placed(point, footprint); }",
    include_str!("cube.wgsl"),
    include_str!("overlay.wgsl"),
);

pub(super) fn fill_light_shader_source(
    environment_shader: &str,
    use_textures: bool,
    requests: u32,
) -> String {
    let source = layer_shader(
        environment_shader,
        FILL_LIGHT_SHADER,
        false,
        false,
        false,
        use_textures,
    );
    format!("const LIGHT_REQUESTS: u32 = {requests}u;\n{source}")
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "independent shader composition switches"
)]
pub(super) fn trace_shader(
    environment: &thrum_render::atmosphere::EnvironmentProducts,
    shapes: bool,
    stops: Stops,
    use_textures: bool,
    light_cache_enabled: bool,
    requests: u32,
    compile_sparse_trace: bool,
) -> String {
    trace_shader_source(
        &environment.shader_source,
        shapes,
        stops,
        use_textures,
        light_cache_enabled,
        requests,
        compile_sparse_trace,
    )
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "independent shader composition switches"
)]
pub(super) fn trace_shader_source(
    environment_shader: &str,
    shapes: bool,
    stops: Stops,
    use_textures: bool,
    light_cache_enabled: bool,
    requests: u32,
    compile_sparse_trace: bool,
) -> String {
    let source = layer_shader(
        environment_shader,
        TRACE_SHADER,
        shapes,
        stops == Stops::PerPixel,
        false,
        use_textures,
    );
    let surface = stops != Stops::Centre;
    let sparse_stops = stops == Stops::SparseSky;
    let light_cache = if light_cache_enabled {
        format!(
            "const LIGHT_CACHE_ENABLED: bool = true;\nconst LIGHT_REQUESTS: u32 = {requests}u;\n{}",
            include_str!("light_cache.wgsl")
        )
    } else {
        format!("const LIGHT_CACHE_ENABLED: bool = false;\n{DISABLED_LIGHT_CACHE_STUB}")
    };
    let (sparse_entries, land) = if compile_sparse_trace {
        (
            include_str!("trace_sparse.wgsl"),
            include_str!("land_history.wgsl"),
        )
    } else {
        (
            "",
            "fn cloud_land_carry(texel: vec2<u32>, depths: vec4<f32>, distances: vec4<f32>,
                                camera: vec3<f32>) -> bool { return false; }
             fn cloud_land_defer(texel: vec2<u32>) {}
             fn cloud_land_listed(index: u32) -> vec2<u32> { return vec2(0xffffffffu); }",
        )
    };
    format!(
        "{light_cache}\n{source}\n{sparse_entries}\n{land}\nconst SURFACE_STOPS: bool = {surface};\nconst SPARSE_STOPS: bool = {sparse_stops};"
    )
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "independent shader composition switches"
)]
fn layer_shader(
    environment_shader: &str,
    transport: &str,
    shapes: bool,
    ground: bool,
    coarse: bool,
    use_textures: bool,
) -> String {
    let placed = placed_source(3, shapes, !coarse, coarse || ground);
    format!(
        "{environment_shader}\n{}\n{transport}\n{}\n{}\n{}\n{}\n{}\n{}\n{placed}\n{}",
        include_str!("params.wgsl"),
        density_and_light_source(2, use_textures, ground),
        include_str!("light.wgsl"),
        super::SCATTERING,
        include_str!("transport.wgsl"),
        super::sun_source(2),
        include_str!("../erosion.wgsl"),
        lighting::trace_source(ground),
    )
}

// Generate the coarse sampler for the view volume and the Ground handover
// from the same code used by the overlay.
pub(crate) fn placed_source(group: u32, shapes: bool, detailed: bool, coarse: bool) -> String {
    let mut source = if shapes {
        format!(
            "{}\nfn cloud_placed_interval(point: vec3<f32>, ray: vec3<f32>) -> vec2<f32> {{
                return placed_ray_interval(point.xz - cloud.weather[0].xy, ray.xz);
            }}",
            crate::shapes::shader(group)
        )
    } else {
        "fn cloud_placed_interval(point: vec3<f32>, ray: vec3<f32>) -> vec2<f32> { return vec2(1e20); }".into()
    };
    let variants = [
        (
            detailed,
            "cloud_placed",
            "60.0 * cloud.physical.y",
            include_str!("placed.wgsl"),
        ),
        (
            coarse,
            "cloud_coarse_placed",
            "0.0",
            include_str!("placed_coarse.wgsl"),
        ),
    ];
    for (_, name, edge, erosion) in variants.into_iter().filter(|variant| variant.0) {
        writeln!(
            source,
            "\nfn {name}(point: vec3<f32>, footprint: f32) -> vec4<f32> {{"
        )
        .expect("shader function header");
        if shapes {
            writeln!(
                source,
                "    let medium = placed_sample(point - vec3(cloud.weather[0].x, 0.0, cloud.weather[0].y), footprint, {edge});"
            )
            .expect("placed-volume sample");
            source.push_str(include_str!("placed_column.wgsl"));
            source.push_str(erosion);
        } else {
            source.push_str("    return vec4(0.0);\n}\n");
        }
    }
    source
}

pub(super) fn overlay_source(
    environment: &thrum_render::atmosphere::EnvironmentProducts,
    shapes: bool,
    ground: bool,
    use_textures: bool,
) -> String {
    layer_shader(
        &environment.shader_source,
        OVERLAY_SHADER,
        shapes,
        ground,
        true,
        use_textures,
    )
}

fn field_bindings(
    device: &thrum_render::runtime::DeviceSite,
    weather: &WeatherMap,
    sun: &wgpu::Texture,
    placed_map: Option<&wgpu::Texture>,
    exposure: &[wgpu::Buffer; 2],
    ground: Option<(&GroundField, &Band)>,
) -> (PipelineInput<wgpu::BindGroupLayout>, [wgpu::BindGroup; 2]) {
    use wgpu::TextureViewDimension::{D2, D2Array};
    let fields = [
        (&weather.textures()[0], D2Array),
        (&weather.textures()[1], D2Array),
        (placed_map.unwrap_or(&weather.textures()[0]), D2Array),
        (sun, D2),
    ];
    let mut entries: Vec<_> = fields
        .map(|(_, dimension)| dimension)
        .into_iter()
        .zip(0..)
        .map(|(dimension, binding)| {
            binding::texture(
                binding,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::TextureSampleType::Float { filterable: false },
                dimension,
            )
        })
        .collect();
    entries.push(binding::uniform(4, wgpu::ShaderStages::FRAGMENT, 16));
    if let Some((_, band)) = ground {
        let fragment = wgpu::ShaderStages::FRAGMENT;
        entries.extend(GroundField::layout(5).map(|mut entry| {
            entry.visibility = fragment;
            entry
        }));
        entries.extend([
            binding::texture(
                8,
                fragment,
                wgpu::TextureSampleType::Float { filterable: false },
                wgpu::TextureViewDimension::D3,
            ),
            binding::uniform(9, fragment, band.mapping.size()),
        ]);
    }
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("cloud internal fields"),
        entries: &entries,
    });
    let views = fields.map(|(texture, dimension)| {
        texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(dimension),
            ..Default::default()
        })
    });
    let groups = std::array::from_fn(|side| {
        let mut entries: Vec<_> = views
            .iter()
            .zip(0..)
            .map(|(view, binding)| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::TextureView(view),
            })
            .collect();
        entries.push(wgpu::BindGroupEntry {
            binding: 4,
            resource: exposure[side].as_entire_binding(),
        });
        if let Some((field, band)) = ground {
            entries.extend(field.entries(5));
            entries.extend([
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::TextureView(&band.view),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: band.mapping.as_entire_binding(),
                },
            ]);
        }
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cloud internal fields"),
            layout: &layout,
            entries: &entries,
        })
    });
    (layout, groups)
}

pub(super) fn compose(
    surface: &SceneSurface<'_>,
    params: &wgpu::Buffer,
    textures: &[wgpu::Texture; 2],
    uniform_entry: wgpu::BindGroupLayoutEntry,
    texture_entry: impl Fn(u32, bool) -> wgpu::BindGroupLayoutEntry,
    input: &wgpu::BindGroupLayout,
    filter_ground_plume_metadata: bool,
) -> (
    thrum_render::runtime::RenderPipeline,
    wgpu::BindGroup,
    wgpu::BindGroupLayout,
) {
    let device = surface.device;
    let mut sampled = [texture_entry(1, false), texture_entry(2, false)];
    for entry in &mut sampled {
        entry.ty = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        };
    }
    let compose_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(COMPOSE),
        entries: &[uniform_entry, sampled[0], sampled[1]],
    });
    let compose_group = super::temporal::compose_group(device, params, textures, &compose_layout);
    let compose_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(COMPOSE),
        source: wgpu::ShaderSource::Wgsl(
            format!(
                "const FILTER_GROUND_PLUME_METADATA: bool = {filter_ground_plume_metadata};\n{}\n{}\n{}",
                include_str!("params.wgsl"),
                concat!(include_str!("view.wgsl"), include_str!("stop_pixels.wgsl")),
                include_str!("compose.wgsl")
            )
            .into(),
        ),
    });
    let compose = compose_pipeline(surface, input, &compose_layout, &compose_shader, true);
    (compose, compose_group, compose_layout.into_raw())
}

/// The carrier of a sky ray can differ. The colour, motion and reactive
/// attachments all have the same blend contract at this boundary.
pub(super) fn compose_pipeline(
    surface: &SceneSurface<'_>,
    input: &wgpu::BindGroupLayout,
    compose_layout: &wgpu::BindGroupLayout,
    compose_shader: &wgpu::ShaderModule,
    write_motion: bool,
) -> thrum_render::runtime::RenderPipeline {
    let device = surface.device;
    let compose_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(COMPOSE),
        bind_group_layouts: &[Some(surface.view_layout), Some(input), Some(compose_layout)],
        immediate_size: 0,
    });
    let mut targets = surface.color_formats.map(|format| {
        Some(wgpu::ColorTargetState {
            format,
            blend: Some(wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::SrcAlpha,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent::REPLACE,
            }),
            write_mask: wgpu::ColorWrites::ALL,
        })
    });
    if let Some(motion) = &mut targets[1] {
        if !write_motion {
            motion.write_mask = wgpu::ColorWrites::empty();
        }
        motion.blend = Some(wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::REPLACE,
        });
    }
    if let Some(reactive) = &mut targets[2] {
        reactive.blend = Some(wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Max,
            },
            alpha: wgpu::BlendComponent::REPLACE,
        });
    }
    device.render(&wgpu::RenderPipelineDescriptor {
        label: Some(COMPOSE),
        layout: Some(&compose_pipeline_layout),
        vertex: wgpu::VertexState {
            module: compose_shader,
            entry_point: Some("vertex"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: compose_shader,
            entry_point: Some("fragment"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn field_pipeline(
    surface: &SceneSurface<'_>,
    layer_layout: &wgpu::BindGroupLayout,
    field_layout: &wgpu::BindGroupLayout,
    ground: bool,
) -> thrum_render::runtime::RenderPipeline {
    let device = surface.device;
    let input = declaration(FIELD, AfterOpaqueKind::PreTone, Vec::new()).input_layout(device);
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(FIELD),
        bind_group_layouts: &[
            Some(surface.view_layout),
            Some(&input),
            Some(layer_layout),
            Some(field_layout),
        ],
        immediate_size: 0,
    });
    let ground_source = if ground {
        GroundField::source(3, 5) + include_str!("field_ground.wgsl")
    } else {
        "fn ground_field_value(field:u32, uv:vec2<f32>)->f32 { return 0.0; }".into()
    };
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(FIELD),
        source: wgpu::ShaderSource::Wgsl(
            format!(
                "{}\n{ground_source}\n{}",
                include_str!("params.wgsl"),
                include_str!("field_overlay.wgsl"),
            )
            .into(),
        ),
    });
    device.render(&wgpu::RenderPipelineDescriptor {
        label: Some(FIELD),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: surface.color_formats[0],
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

pub(crate) fn density_and_light_source(group: u32, use_textures: bool, ground: bool) -> String {
    format!(
        "@group({group}) @binding(1) var columns: texture_2d_array<f32>;
         @group({group}) @binding(2) var optical: texture_2d_array<f32>;
         @group({group}) @binding(9) var<storage, read> cloud_phase: array<f32>;
         @group({group}) @binding(10) var<uniform> cloud_ambient: array<vec4<f32>, {}>;
         {}
         {}\n{}\n{}\n{}\n{}\n{}",
        if ground { 35 } else { 2 },
        crate::weather_volume::read_bindings(group, 20, 21, 22, use_textures),
        crate::weather_volume::READ_SHADER,
        crate::weather_volume::read_impl(use_textures),
        include_str!("../weather_volume/density.wgsl"),
        include_str!("../weather_volume/threshold.wgsl"),
        include_str!("column.wgsl"),
        include_str!("source_light.wgsl"),
    )
}
