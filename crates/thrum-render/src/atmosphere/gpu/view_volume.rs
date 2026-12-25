use crate::{
    atmosphere::{CloudPrepared, EnvironmentEpoch, SunOpticalDepth},
    binding,
    graph::{Access, AccessKind, FrameGraph, GraphError, ResourceDescriptor, ResourceScope},
    records::VolumeHistory,
    shaders::{CloudVariant, Shader, wgsl},
    synthetic::SyntheticView,
};
use glam::{Mat4, Vec4};

const INTERVALS: u32 = 80;
pub(crate) const NEAR_INTERVALS: u32 = 40;
pub(crate) const RESOLVE_INTERVALS: u32 = INTERVALS;
pub(crate) const RESOLVE_BANK_LAYERS: u32 = RESOLVE_INTERVALS + 1;
const NEAR_DISTANCE: f32 = 500.0;
const HISTORY_GAIN: f32 = 262_144.0;
const WIDTH: u32 = 160;
const HEIGHT: u32 = 90;

pub(crate) fn base_layers(depth_factor: u8) -> u32 {
    INTERVALS * u32::from(depth_factor) + 2
}

pub(super) fn extent(depth_factor: u8) -> [u32; 3] {
    [
        WIDTH,
        HEIGHT,
        base_layers(depth_factor) + RESOLVE_BANK_LAYERS,
    ]
}

/// The producer, resolve banks and all receivers must agree on slice positions.
/// Coefficients may be present even on the clear atmosphere's grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DepthGrid {
    Quadratic,
    Logarithmic,
}

impl DepthGrid {
    pub(in crate::atmosphere) fn source(self, near: u32) -> String {
        let layers = near * 2;
        let logarithmic = matches!(self, Self::Logarithmic);
        format!(
            "const VOLUME_LOG_DEPTH = {logarithmic};\nconst VOLUME_INTERVALS = {layers}u;\nconst VOLUME_NEAR_LAYERS = {near}u;\n\
         const VOLUME_RESOLVE_INTERVALS = {RESOLVE_INTERVALS}u;\n\
         const VOLUME_RESOLVE_BANK_LAYERS = {RESOLVE_BANK_LAYERS}u;\n\
         const VOLUME_NEAR_DISTANCE = {NEAR_DISTANCE:?};\nconst VOLUME_HISTORY_GAIN = {HISTORY_GAIN:?};\n{}",
            wgsl!("atmosphere/volume_grid.wgsl")
        )
    }
}

pub(crate) fn aerial_source(grid: DepthGrid) -> String {
    format!(
        "{}{}{}{}{}{}",
        wgsl!("records/observer.wgsl"),
        wgsl!(@bytes "synthetic_aerial.wgsl"),
        wgsl!(@bytes "atmosphere/volume_sample.wgsl"),
        wgsl!(@bytes "atmosphere/aerial_beyond.wgsl"),
        wgsl!(@bytes "atmosphere/volume_aerial_decode.wgsl"),
        grid.source(NEAR_INTERVALS),
    )
}

pub(crate) fn forward_resolve_source(
    mapped_sun: crate::synthetic::scene_source::MappedSunFilter,
    sun: crate::capabilities::SunShadowMethod,
    cloud: CloudVariant,
) -> String {
    use crate::synthetic::scene_source::MappedSunFilter;
    let terrain = if sun == crate::capabilities::SunShadowMethod::Traced {
        "fn forward_air_terrain_visibility(point: vec3<f32>, depth: f32) -> f32 {
    let direction = light.direction_to_light.xyz;
    return select(1.0, 0.0, shadow_ray_blocked(point, direction, 1e30));
}\n"
    } else if matches!(
        mapped_sun,
        MappedSunFilter::LocalScalar | MappedSunFilter::WideScalar | MappedSunFilter::TerrainScalar
    ) {
        "fn forward_air_cascade(index: u32, point: vec3<f32>) -> f32 {
    let clip = shadows.light_view_proj[index] * vec4(point, 1.0);
    let p = clip.xyz / clip.w;
    let uv = p.xy * vec2(0.5, -0.5) + vec2(0.5);
    if any(uv < vec2(0.0)) || any(uv > vec2(1.0)) || p.z < 0.0 || p.z > 1.0 {
        return 1.0;
    }
    let compare_depth = p.z + shadows.cascade_metrics[index].w;
    let size = f32(textureDimensions(shadow_maps).x);
    let coord = uv * size - 0.5;
    let base = floor(coord);
    let frac = coord - base;
    let extent = vec2(size - 1.0);
    let c00 = vec2<i32>(clamp(base, vec2(0.0), extent));
    let c10 = vec2<i32>(clamp(base + vec2(1.0, 0.0), vec2(0.0), extent));
    let c01 = vec2<i32>(clamp(base + vec2(0.0, 1.0), vec2(0.0), extent));
    let c11 = vec2<i32>(clamp(base + vec2(1.0), vec2(0.0), extent));
    let depths = vec4(
        textureLoad(shadow_maps, c00, i32(index), 0),
        textureLoad(shadow_maps, c10, i32(index), 0),
        textureLoad(shadow_maps, c01, i32(index), 0),
        textureLoad(shadow_maps, c11, i32(index), 0));
    let lit = select(vec4(0.0), vec4(1.0), vec4(compare_depth) >= depths);
    return mix(mix(lit.x, lit.y, frac.x), mix(lit.z, lit.w, frac.x), frac.y);
}
fn forward_air_terrain_visibility(point: vec3<f32>, depth: f32) -> f32 {
    let choice = sun_cascade_choice(shadows.profile, shadows.cascade_metrics[0].x, depth);
    if choice.fade >= 1.0 { return 1.0; }
    var value = forward_air_cascade(choice.layer, point);
    if choice.blend > 0.0 {
        value = mix(value, forward_air_cascade(choice.layer + 1u, point), choice.blend);
    }
    return mix(value, 1.0, choice.fade);
}\n"
    } else {
        "fn forward_air_cascade(index: u32, point: vec3<f32>) -> f32 {
    let clip = shadows.light_view_proj[index] * vec4(point, 1.0);
    let p = clip.xyz / clip.w;
    let uv = p.xy * vec2(0.5, -0.5) + vec2(0.5);
    if any(uv < vec2(0.0)) || any(uv > vec2(1.0)) || p.z < 0.0 || p.z > 1.0 {
        return 1.0;
    }
    let compare_depth = p.z + shadows.cascade_metrics[index].w;
    let size = f32(textureDimensions(shadow_maps).x);
    let coord = uv * size - 0.5;
    let base = floor(coord);
    let frac = coord - base;
    let extent = vec2(size - 1.0);
    var depths: vec4<f32>;
    if all(base >= vec2(0.0)) && all(base + vec2(1.0) <= extent) {
        depths = textureGather(shadow_maps, shadow_filter_sampler, (base + 1.0) / size, i32(index)).wzxy;
    } else {
        let c00 = vec2<i32>(clamp(base, vec2(0.0), extent));
        let c10 = vec2<i32>(clamp(base + vec2(1.0, 0.0), vec2(0.0), extent));
        let c01 = vec2<i32>(clamp(base + vec2(0.0, 1.0), vec2(0.0), extent));
        let c11 = vec2<i32>(clamp(base + vec2(1.0), vec2(0.0), extent));
        depths = vec4(
            textureLoad(shadow_maps, c00, i32(index), 0),
            textureLoad(shadow_maps, c10, i32(index), 0),
            textureLoad(shadow_maps, c01, i32(index), 0),
            textureLoad(shadow_maps, c11, i32(index), 0));
    }
    let lit = select(vec4(0.0), vec4(1.0), vec4(compare_depth) >= depths);
    return mix(mix(lit.x, lit.y, frac.x), mix(lit.z, lit.w, frac.x), frac.y);
}
fn forward_air_terrain_visibility(point: vec3<f32>, depth: f32) -> f32 {
    let choice = sun_cascade_choice(shadows.profile, shadows.cascade_metrics[0].x, depth);
    if choice.fade >= 1.0 { return 1.0; }
    var value = forward_air_cascade(choice.layer, point);
    if choice.blend > 0.0 {
        value = mix(value, forward_air_cascade(choice.layer + 1u, point), choice.blend);
    }
    return mix(value, 1.0, choice.fade);
}\n"
    };
    // Cloud and fog optical depth are already applied once when integrating U(z) in
    // view_volume.wgsl (cloud_vis on dry air, ground_medium's tau on medium.y).
    // Resolve only terrain visibility along [0, d] here, matching volume_medium_visibility.
    let visibility = if cloud.ground() {
        "fn forward_air_sun_visibility(point: vec3<f32>, depth: f32) -> f32 {
    let band = ground_band_sample(point);
    if band.z >= 1.0 && band.y == 0.0 { return 0.0; }
    let local = forward_air_terrain_visibility(point, depth);
    return mix(local, min(local, band.y), band.z);
}\n"
    } else {
        "fn forward_air_sun_visibility(point: vec3<f32>, depth: f32) -> f32 {
    return forward_air_terrain_visibility(point, depth);
}\n"
    };
    let mapped = sun == crate::capabilities::SunShadowMethod::Maps;
    format!(
        "{terrain}{visibility}const VOLUME_MAPPED_SUN = {mapped};\n{}",
        wgsl!("atmosphere/volume_forward_resolve.wgsl")
    )
}

const MOTION_BYTES: u64 = size_of::<VolumeHistory>() as u64;

#[derive(Clone)]
struct HistoryFrame {
    view: SyntheticView,
    environment_epoch: EnvironmentEpoch,
    provider_epochs: [Option<u64>; 2],
    toward_sun: [f32; 3],
}

/// Volume history stores absolute incident sources. A dropped-draw twilight
/// step can expose radiance from the still-bright previous sky against today's
/// much darker meter. Discard only the volume history in that case, just as
/// the Sun-following charts rebuild after a two-degree gap.
fn twilight_history_stale(previous: [f32; 3], current: [f32; 3]) -> bool {
    const LOWER: f32 = -0.309_017; // -18 degrees.
    const UPPER: f32 = 0.104_528_464; // +6 degrees.
    const MAX_TANGENT: f32 = 0.034_920_77; // 2 degrees.
    let a = glam::Vec3::from_array(previous);
    let b = glam::Vec3::from_array(current);
    if a.y.min(b.y) > UPPER || a.y.max(b.y) < LOWER {
        return false;
    }
    let dot = a.dot(b);
    dot <= 0.0 || a.cross(b).length_squared() > (dot * MAX_TANGENT).powi(2)
}

#[derive(Clone)]
pub(crate) struct ViewVolume {
    pipeline: crate::runtime::ComputePipeline,
    scene_layout: wgpu::BindGroupLayout,
    groups: [wgpu::BindGroup; 2],
    compare: Option<wgpu::Sampler>,
    histories: [[wgpu::Texture; 2]; 2],
    motion: wgpu::Buffer,
    medium: Option<(wgpu::Texture, DepthGrid)>,
    intervals: u32,
    submitted: Option<HistoryFrame>,
    pending: Option<HistoryFrame>,
    phase: u16,
}

pub(super) fn texture_entry(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

pub(super) fn buffer_entry(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: buffer.as_entire_binding(),
    }
}

pub(super) fn read_texture(
    binding: u32,
    dimension: wgpu::TextureViewDimension,
) -> wgpu::BindGroupLayoutEntry {
    binding::texture(
        binding,
        wgpu::ShaderStages::COMPUTE,
        wgpu::TextureSampleType::Float { filterable: true },
        dimension,
    )
}

fn write_volume(binding: u32) -> wgpu::BindGroupLayoutEntry {
    binding::storage_texture(
        binding,
        wgpu::ShaderStages::COMPUTE,
        wgpu::StorageTextureAccess::WriteOnly,
        wgpu::TextureFormat::Rgba16Float,
        wgpu::TextureViewDimension::D2Array,
    )
}

pub(crate) fn source(
    cascades: bool,
    cloud: CloudVariant,
    medium_grid: Option<DepthGrid>,
    near: u32,
) -> String {
    let medium = medium_grid.is_some();
    let exchange = if cloud.gpu() {
        concat!(
            wgsl!("environment_light.wgsl"),
            wgsl!("atmosphere/volume_sky_light.wgsl")
        )
    } else {
        "fn volume_sky_light() -> vec2<f32> { return vec2(0.0); }
         fn volume_sky_cover(world_y: f32) -> f32 { return 0.0; }"
    };
    let ground = cloud.ground();
    let cascade = if cascades {
        concat!(
            wgsl!("records/shadow_cascades.wgsl"),
            wgsl!("atmosphere/volume_cascade.wgsl")
        )
    } else {
        "fn volume_terrain_visibility(point: vec3<f32>, depth: f32) -> f32 { return 1.0; }
         fn volume_cascade_fade(depth: f32) -> f32 { return 1.0; }"
    };
    let cloud = if cloud.present() {
        let source = cloud.sampling_source();
        let direction = if cloud.gpu() {
            "cloud_field.path_border.xyz"
        } else {
            "aerial_frame.sun_lux.xyz"
        };
        format!(
            "@group(1) @binding(3) var<uniform> aerial_frame: Atmosphere;\n\
             @group(1) @binding(4) var aerial_sampler: sampler;\n{source}\n\
             fn volume_cloud_path() -> vec3<f32> {{\n\
                 if !cloud_path_supported() {{ return vec3(0.0); }}\n\
                 return {direction};\n\
             }}\n{}",
            wgsl!("atmosphere/volume_cloud_segment.wgsl")
        )
    } else {
        "fn volume_cloud_projection(direction: vec3<f32>) -> f32 { return -1.0; }\n\
         fn volume_cloud_visibility(eye: vec3<f32>, direction: vec3<f32>,\n\
             projection: f32, start: f32, end: f32) -> f32 { return 1.0; }"
            .to_owned()
    };
    let medium_code = if medium {
        wgsl!("atmosphere/volume_medium.wgsl")
    } else {
        "fn medium_cell(xy: vec2<i32>, layer: u32, point: vec3<f32>) -> vec4<f32> { return vec4(0.0); }"
    };
    let surface = if ground {
        "fn volume_ground_visibility(point: vec3<f32>, depth: f32) -> f32 {
            let band = ground_band_sample(point);
            return mix(1.0, band.y, band.z * volume_cascade_fade(depth));
        }
         fn volume_medium_visibility(point: vec3<f32>, depth: f32) -> f32 {
            let band = ground_band_sample(point);
            // A band cell can straddle the crest. Resolve foreground
            // blockers at cascade resolution while retaining distant
            // terrain outside the shadow maps. Both estimate visibility
            // of the same Sun, so use one bound, never their product.
            if band.z >= 1.0 && band.y == 0.0 { return 0.0; }
            let local = volume_terrain_visibility(point, depth);
            return mix(local, min(local, band.y), band.z);
        }"
    } else {
        "fn volume_ground_visibility(point: vec3<f32>, depth: f32) -> f32 { return 1.0; }
         fn volume_medium_visibility(point: vec3<f32>, depth: f32) -> f32 {
            return volume_terrain_visibility(point, depth);
        }"
    };
    format!(
        "{}\n{}{}\n{cascade}\n{cloud}\n{exchange}\n{surface}\nconst VOLUME_HAS_MEDIUM = {medium};\n{medium_code}",
        super::aerosol::aerial_source(wgsl!("atmosphere/view_volume.wgsl")),
        wgsl!("atmosphere/volume_history.wgsl"),
        medium_grid.unwrap_or(DepthGrid::Quadratic).source(near),
    )
}

impl ViewVolume {
    pub(crate) fn grid(&self) -> DepthGrid {
        self.medium
            .as_ref()
            .map_or(DepthGrid::Quadratic, |(_, grid)| *grid)
    }

    pub(in crate::atmosphere) fn medium_read(
        &self,
        graph: &mut FrameGraph,
        produced: Option<Access>,
    ) -> Result<Option<Access>, crate::error::RenderError> {
        match (&self.medium, produced) {
            (Some(_), Some(access)) => Ok(Some(access)),
            (None, None) => Ok(None),
            (None, Some(_)) => Err(crate::error::EffectGraphError::InvalidViewVolumeMedium.into()),
            (Some((medium, _)), None) => {
                let resource = graph.resource(
                    ResourceDescriptor::of_texture(medium),
                    ResourceScope::Imported { initialized: true },
                )?;
                Ok(Some(Access::new(
                    resource,
                    0..u64::from(medium.depth_or_array_layers()),
                    AccessKind::SampledRead,
                )))
            }
        }
    }

    pub(super) fn medium_target(
        &self,
        observer: &wgpu::Buffer,
    ) -> Option<super::medium::ViewVolumeMediumTarget> {
        let (medium, grid) = self.medium.as_ref()?;
        Some(super::medium::ViewVolumeMediumTarget {
            coefficients: medium.clone(),
            grid: *grid,
            observer: observer.clone(),
            history: self.motion.clone(),
        })
    }

    pub(super) fn storage(
        &self,
        air: &super::AtmospherePrepared,
    ) -> crate::atmosphere::ViewVolumeStorage {
        let bytes = |texture: &wgpu::Texture| {
            let texels = texture.size();
            u64::from(texels.width)
                * u64::from(texels.height)
                * u64::from(texels.depth_or_array_layers)
                * u64::from(
                    texture
                        .format()
                        .block_copy_size(None)
                        .expect("uncompressed view volume"),
                )
        };
        let mut resources = [
            (
                "view volume in-scatter and terminal pair",
                bytes(&air.aerial_textures[0]),
            ),
            (
                "view volume transmittance and night in-scatter",
                bytes(&air.aerial_textures[1]),
            ),
            (
                "view volume low bands history A",
                bytes(&self.histories[0][0]),
            ),
            (
                "view volume high bands history A",
                bytes(&self.histories[0][1]),
            ),
            (
                "view volume low bands history B",
                bytes(&self.histories[1][0]),
            ),
            (
                "view volume high bands history B",
                bytes(&self.histories[1][1]),
            ),
            ("view volume history camera", self.motion.size()),
            (
                "atmosphere aerosol",
                air.aerosol.as_ref().expect("volume optics").size(),
            ),
        ]
        .to_vec();
        if let Some((medium, _)) = &self.medium {
            resources.push(("view volume medium coefficients", bytes(medium)));
        }
        crate::atmosphere::ViewVolumeStorage {
            grid: [WIDTH, HEIGHT, self.intervals],
            resources,
        }
    }

    #[cfg(feature = "creation-counters")]
    pub(crate) fn submitted_phase(&self) -> u16 {
        self.phase
    }

    pub(super) fn new(
        device: &crate::runtime::DeviceSite,
        air: &super::AtmospherePrepared,
        cascades: bool,
        cloud: Option<(&SunOpticalDepth, &CloudPrepared)>,
        sky: &wgpu::Buffer,
    ) -> Self {
        use wgpu::{ShaderStages as Stages, TextureViewDimension as Dim};
        let motion = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("view volume history camera"),
            size: MOTION_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let intervals = INTERVALS * u32::from(air.frame.volume_depth_factor);
        let medium = air.frame.medium.map(|m| {
            (
                super::medium::coefficients(device, WIDTH, HEIGHT, intervals / 2),
                m.grid,
            )
        });
        let histories = std::array::from_fn(|_| {
            std::array::from_fn(|band| {
                device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("view volume history source density"),
                    size: wgpu::Extent3d {
                        width: WIDTH,
                        height: HEIGHT,
                        depth_or_array_layers: intervals
                            + if band == 0 && medium.is_some() {
                                intervals / 2
                            } else {
                                0
                            },
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba16Float,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::STORAGE_BINDING,
                    view_formats: &[],
                })
            })
        });
        let history_views = histories.each_ref().map(|side| {
            side.each_ref().map(|texture| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(Dim::D2Array),
                    ..Default::default()
                })
            })
        });
        let mut entries = vec![
            binding::uniform(0, Stages::COMPUTE, super::UNIFORM_BYTES),
            read_texture(1, Dim::D2),
            read_texture(2, Dim::D2),
            write_volume(3),
            write_volume(4),
            binding::sampler(5, Stages::COMPUTE, wgpu::SamplerBindingType::Filtering),
            super::aerosol::layout(),
            write_volume(9),
            write_volume(10),
            read_texture(11, Dim::D2Array),
            read_texture(12, Dim::D2Array),
            binding::uniform(15, Stages::COMPUTE, MOTION_BYTES),
        ];
        entries.extend(super::night::layout_entries());
        let weather = cloud.is_some_and(|(_, c)| c.variant().gpu());
        if weather {
            entries.push(binding::uniform(
                17,
                Stages::COMPUTE,
                crate::light::ENVIRONMENT_BYTES,
            ));
        }
        if medium.is_some() {
            entries.push(read_texture(16, Dim::D2Array));
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("view volume air and history"),
            entries: &entries,
        });
        let mut scene_entries = Vec::new();
        let compare = cascades.then(|| {
            scene_entries.extend([
                binding::uniform(
                    0,
                    Stages::COMPUTE,
                    size_of::<crate::records::ShadowCascades>() as u64,
                ),
                binding::texture(
                    1,
                    Stages::COMPUTE,
                    wgpu::TextureSampleType::Depth,
                    Dim::D2Array,
                ),
                binding::sampler(2, Stages::COMPUTE, wgpu::SamplerBindingType::Comparison),
            ]);
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("view volume Sun comparison"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                compare: Some(wgpu::CompareFunction::GreaterEqual),
                ..Default::default()
            })
        });
        if let Some((_, cloud)) = cloud {
            scene_entries.extend([
                binding::uniform(3, Stages::COMPUTE, super::UNIFORM_BYTES),
                binding::sampler(4, Stages::COMPUTE, wgpu::SamplerBindingType::Filtering),
                read_texture(13, Dim::D2),
                binding::uniform(14, Stages::COMPUTE, cloud.uniform.size()),
            ]);
        }
        if cloud.is_some_and(|(_, cloud)| cloud.band.is_some()) {
            scene_entries.extend(crate::atmosphere::ground_band::GroundBandPrepared::layout(
                Stages::COMPUTE,
            ));
        }
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("view volume shadow providers"),
            entries: &scene_entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("view volume integration"),
            bind_group_layouts: &[Some(&layout), Some(&scene_layout)],
            immediate_size: 0,
        });
        let module = Shader::ViewVolume(
            cascades,
            CloudVariant::from_provider(cloud.map(|(field, _)| field)),
            air.frame.medium.map(|m| m.grid),
            intervals / 2,
        )
        .compile(device, "view volume integration");
        let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some("view volume integration"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("view_volume_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let multiple = air
            .textures
            .multiple_scattering
            .create_view(&wgpu::TextureViewDescriptor::default());
        let groups = std::array::from_fn(|previous| {
            let next = 1 - previous;
            let mut entries = [
                buffer_entry(0, &air.uniform),
                texture_entry(1, &air.transmittance_view),
                texture_entry(2, &multiple),
                texture_entry(3, &air.aerial_views[0]),
                texture_entry(4, &air.aerial_views[1]),
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&air.aerial_sampler),
                },
                super::aerosol::entry(air.aerosol.as_ref().expect("view volume declares aerosol")),
                texture_entry(9, &history_views[next][0]),
                texture_entry(10, &history_views[next][1]),
                texture_entry(11, &history_views[previous][0]),
                texture_entry(12, &history_views[previous][1]),
                buffer_entry(15, &motion),
            ]
            .into_iter()
            .chain(air.night.bindings())
            .collect::<Vec<_>>();
            if weather {
                entries.push(buffer_entry(17, sky));
            }
            let medium_view = medium
                .as_ref()
                .map(|(texture, _)| super::medium::array_view(texture));
            if let Some(view) = &medium_view {
                entries.push(texture_entry(16, view));
            }
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("view volume integration inputs"),
                layout: &layout,
                entries: &entries,
            })
        });
        Self {
            pipeline,
            scene_layout: scene_layout.into_raw(),
            histories,
            compare,
            groups,
            motion,
            medium,
            intervals,
            submitted: None,
            pending: None,
            phase: 0,
        }
    }

    pub(crate) fn prepare_scene_group(
        &self,
        device: &wgpu::Device,
        shadow: Option<(&wgpu::Buffer, &wgpu::TextureView)>,
        cloud: Option<&CloudPrepared>,
        observer: (&wgpu::Buffer, &wgpu::Sampler),
    ) -> wgpu::BindGroup {
        let mut entries = Vec::new();
        if let Some(((samples, maps), compare)) = shadow.zip(self.compare.as_ref()) {
            entries.extend([
                buffer_entry(0, samples),
                texture_entry(1, maps),
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(compare),
                },
            ]);
        }
        if let Some(cloud) = cloud {
            entries.extend([
                buffer_entry(3, observer.0),
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(observer.1),
                },
                texture_entry(13, &cloud.view),
                buffer_entry(14, &cloud.uniform),
            ]);
        }
        if let Some(band) = cloud.and_then(|cloud| cloud.band.as_ref()) {
            entries.extend(band.entries());
        }
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("view volume shadow provider inputs"),
            layout: &self.scene_layout,
            entries: &entries,
        })
    }

    pub(super) fn update(
        &mut self,
        queue: &wgpu::Queue,
        environment_epoch: EnvironmentEpoch,
        provider_epochs: [Option<u64>; 2],
        view: &SyntheticView,
        toward_sun: [f32; 3],
    ) {
        let previous = self.submitted.as_ref().filter(|frame| {
            frame.environment_epoch == environment_epoch
                && frame.provider_epochs == provider_epochs
                && frame.view.history_epoch() == view.history_epoch()
                && !view.history_reset()
                && !(self.medium.is_some() && twilight_history_stale(frame.toward_sun, toward_sun))
        });
        let previous_view = previous.map_or(view, |frame| &frame.view);
        let eye = glam::Vec3::from_array(view.camera_position());
        let world = Mat4::from_cols_array_2d(&view.inverse_view_proj_columns())
            * Vec4::new(0.0, 0.0, 0.0, 1.0);
        let forward = (world.truncate() / world.w - eye).normalize_or_zero();
        let phase = if previous.is_some() { self.phase } else { 0 };
        let record = VolumeHistory {
            previous_view_projection: previous_view.view_proj_columns(),
            previous_eye_valid: glam::Vec3::from_array(previous_view.camera_position())
                .extend(f32::from(previous.is_some()))
                .to_array(),
            current_view_forward_phase: forward.extend(f32::from(phase)).to_array(),
        };
        queue.write_buffer(&self.motion, 0, bytemuck::bytes_of(&record));
        self.pending = Some(HistoryFrame {
            view: *view,
            environment_epoch,
            provider_epochs,
            toward_sun,
        });
    }

    pub(super) fn submitted(&mut self) {
        if let Some(frame) = self.pending.take() {
            self.submitted = Some(frame);
            self.phase = self.phase.wrapping_add(1);
        }
    }

    pub(in crate::atmosphere) fn graph_reads_and_writes(
        &self,
        graph: &mut FrameGraph,
    ) -> Result<Vec<Access>, GraphError> {
        let motion = graph.resource(
            ResourceDescriptor::Buffer {
                bytes: MOTION_BYTES,
                usage: self.motion.usage(),
            },
            ResourceScope::Imported { initialized: true },
        )?;
        let mut accesses = vec![Access::new(
            motion,
            0..MOTION_BYTES,
            AccessKind::UniformRead,
        )];
        for (side, kind) in [AccessKind::SampledRead, AccessKind::StorageWrite]
            .into_iter()
            .enumerate()
        {
            for (band, texture) in self.histories[side].iter().enumerate() {
                let desc = ResourceDescriptor::of_texture(texture);
                let resource = graph.resource(
                    desc,
                    ResourceScope::History {
                        owner: 0x564f_4c00
                            + u64::try_from(side * 2 + band).expect("four history images"),
                        epoch: 0,
                        initialized: side == 0,
                    },
                )?;
                accesses.push(Access::new(
                    resource,
                    0..u64::from(texture.depth_or_array_layers()),
                    kind,
                ));
            }
        }
        Ok(accesses)
    }

    pub(crate) fn dispatch(&self, compute: &mut wgpu::ComputePass<'_>, scene: &wgpu::BindGroup) {
        let previous = usize::from(self.phase & 1);
        let edge = crate::shader_constants::AERIAL_WORKGROUP_EDGE;
        compute.set_pipeline(&self.pipeline);
        compute.set_bind_group(0, &self.groups[previous], &[]);
        compute.set_bind_group(1, scene, &[]);
        compute.dispatch_workgroups(WIDTH.div_ceil(edge), HEIGHT.div_ceil(edge), 1);
    }
}

#[cfg(test)]
mod twilight_history_tests {
    use super::twilight_history_stale;

    #[test]
    fn skips_stale_twilight_volume_light_without_resetting_fixed_or_dark_samples() {
        let direction = |degrees: f32| {
            let (y, x) = degrees.to_radians().sin_cos();
            [x, y, 0.0]
        };
        assert!(twilight_history_stale(direction(-3.0), direction(-11.0)));
        assert!(twilight_history_stale(direction(-11.0), direction(-22.0)));
        assert!(twilight_history_stale(direction(8.0), direction(-20.0)));
        assert!(!twilight_history_stale(direction(-8.0), direction(-9.2)));
        assert!(!twilight_history_stale(direction(-8.0), direction(-8.0)));
        assert!(!twilight_history_stale(direction(-19.0), direction(-24.0)));
        assert!(!twilight_history_stale(direction(14.0), direction(9.0)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_history_layout_and_portable_sources_validate() {
        for (cascades, cloud, medium) in [
            (false, CloudVariant::Absent, None),
            (true, CloudVariant::Absent, None),
            (true, CloudVariant::Sampled, None),
            (false, CloudVariant::Gpu, None),
            (false, CloudVariant::Absent, Some(DepthGrid::Quadratic)),
            (true, CloudVariant::GpuGround, Some(DepthGrid::Logarithmic)),
        ] {
            let module = wgpu::naga::front::wgsl::parse_str(&source(
                cascades,
                cloud,
                medium,
                NEAR_INTERVALS,
            ))
            .expect("view volume WGSL");
            wgpu::naga::valid::Validator::new(
                wgpu::naga::valid::ValidationFlags::all(),
                wgpu::naga::valid::Capabilities::empty(),
            )
            .validate(&module)
            .expect("portable view volume");
            let sky = module.global_variables.iter().find_map(|(_, variable)| {
                (variable.name.as_deref() == Some("sky_air")).then_some(variable)
            });
            assert_eq!(sky.is_some(), cloud.gpu());
            if let Some(sky) = sky {
                let binding = sky.binding.as_ref().expect("sky buffer binding");
                assert_eq!((binding.group, binding.binding), (0, 17));
                assert_eq!(sky.space, wgpu::naga::AddressSpace::Uniform);
            }
            let ty = module
                .types
                .iter()
                .find_map(|(_, ty)| (ty.name.as_deref() == Some("VolumeHistory")).then_some(ty))
                .expect("history record");
            let wgpu::naga::TypeInner::Struct { members, span } = &ty.inner else {
                panic!("history layout");
            };
            assert_eq!(u64::from(*span), MOTION_BYTES);
            assert_eq!(
                members
                    .iter()
                    .map(|member| member.offset as usize)
                    .collect::<Vec<_>>(),
                [
                    std::mem::offset_of!(VolumeHistory, previous_view_projection),
                    std::mem::offset_of!(VolumeHistory, previous_eye_valid),
                    std::mem::offset_of!(VolumeHistory, current_view_forward_phase),
                ]
            );
        }
    }

    #[test]
    fn view_volume_receiver_sun_layers_and_indexing() {
        const WEBGPU_MAX_ARRAY_LAYERS: u32 = 256;
        let base_intervals = |total: u32| {
            total
                - 2
                - if (total & 1) != 0 {
                    RESOLVE_BANK_LAYERS
                } else {
                    0
                }
        };
        for (factor, expected_intervals, expected_base, expected_full) in
            [(1u8, 80u32, 82u32, 163u32), (2u8, 160u32, 162u32, 243u32)]
        {
            let base = base_layers(factor);
            let full = extent(factor)[2];
            assert_eq!(base, expected_base);
            assert_eq!(full, expected_full);
            assert!(
                full <= WEBGPU_MAX_ARRAY_LAYERS,
                "factor {factor}: {full} layers exceeds WebGPU 256 limit"
            );
            // Sky terminal pair sits at intervals + 1 on the base-range view.
            assert_eq!(base - 1, expected_intervals + 1);
            // aerial_sample indexes `intervals` on both base-range and full forward views.
            assert_eq!(base_intervals(base), expected_intervals);
            assert_eq!(base_intervals(full), expected_intervals);
        }
    }

    #[test]
    fn view_volume_receiver_sun_resolve_telescopes_blocks_thin_and_keeps_foreground() {
        for grid in [DepthGrid::Quadratic, DepthGrid::Logarithmic] {
            check_forward_resolve(grid);
        }
    }

    fn check_forward_resolve(grid: DepthGrid) {
        const FORWARD_INTERVALS: u32 = 8;
        const OFFSET: f32 = NEAR_DISTANCE / 255.0;
        let grid_distance = |layer: u32, layers: u32| -> f32 {
            let near = layers / 2;
            if layer <= near {
                let t = layer as f32 / near as f32;
                match grid {
                    DepthGrid::Quadratic => NEAR_DISTANCE * t * t,
                    DepthGrid::Logarithmic => OFFSET * ((8.0 * t).exp2() - 1.0),
                }
            } else {
                let t = (layer - near) as f32 / (layers - near) as f32;
                NEAR_DISTANCE + (32000.0 - NEAR_DISTANCE) * t * t
            }
        };
        let grid_coordinate = |distance: f32, layers: u32| -> f32 {
            let near = layers / 2;
            if distance <= NEAR_DISTANCE {
                let t = match grid {
                    DepthGrid::Quadratic => (distance / NEAR_DISTANCE).sqrt(),
                    DepthGrid::Logarithmic => (1.0 + distance / OFFSET).log2() / 8.0,
                };
                t * near as f32
            } else {
                let t = ((distance - NEAR_DISTANCE) / (32000.0 - NEAR_DISTANCE)).sqrt();
                near as f32 + t * (layers - near) as f32
            }
        };
        // A medium writer can use twice the base count. Every reader
        // has to recover the same physical distances at the join.
        for layers in [RESOLVE_INTERVALS, 2 * RESOLVE_INTERVALS] {
            let at = |i| grid_distance(i, layers);
            assert_eq!(at(0), 0.);
            assert_eq!(at(layers / 2), NEAR_DISTANCE);
            assert_eq!(at(layers), 32_000.);
            for i in 0..layers {
                assert!(at(i) < at(i + 1));
                assert!((grid_coordinate(at(i), layers) - i as f32).abs() < 0.0001);
            }
            if matches!(grid, DepthGrid::Logarithmic) {
                // A 10 m ray crosses at least twelve whole intervals.
                assert!(at(layers * 12 / RESOLVE_INTERVALS) < 10.);
            }
        }
        // Distinct warm direct-Sun chromaticity U(z) vs cool multiple-scattered base M(z).
        let warm = [1.0_f32, 0.42, 0.10];
        let cool = [0.16_f32, 0.36, 0.88];
        let u_bank: Vec<[f32; 3]> = (0..=RESOLVE_INTERVALS)
            .map(|s| {
                let z = grid_distance(s, RESOLVE_INTERVALS);
                let amp = (1.0 - (-0.015 * z).exp()) * 8.0;
                warm.map(|c| c * amp)
            })
            .collect();
        let m_bank: Vec<[f32; 3]> = (0..=RESOLVE_INTERVALS)
            .map(|s| {
                let z = grid_distance(s, RESOLVE_INTERVALS);
                let amp = (1.0 - (-0.008 * z).exp()) * 1.5;
                cool.map(|c| c * amp)
            })
            .collect();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "non-negative volume slice coordinate clamped below 80"
        )]
        let floor_slice = |coord: f32| (coord.floor() as u32).min(RESOLVE_INTERVALS - 1);
        let sample_bank = |bank: &[[f32; 3]], distance: f32| -> [f32; 3] {
            let d = distance.min(32000.0);
            let coord = grid_coordinate(d, RESOLVE_INTERVALS);
            let low = floor_slice(coord);
            let high = low + 1;
            let d0 = grid_distance(low, RESOLVE_INTERVALS);
            let d1 = grid_distance(high, RESOLVE_INTERVALS);
            let blend = ((d - d0) / (d1 - d0).max(0.001)).clamp(0.0, 1.0);
            std::array::from_fn(|c| {
                bank[low as usize][c] + (bank[high as usize][c] - bank[low as usize][c]) * blend
            })
        };
        let resolve = |distance: f32, vis: &dyn Fn(f32) -> f32| -> [f32; 3] {
            let m_end = sample_bank(&m_bank, distance);
            let u_end = sample_bank(&u_bank, distance);
            let mut direct = [0.0_f32; 3];
            let mut u_prev = [0.0_f32; 3];
            let mut prev_d = 0.0_f32;
            for i in 1..=FORWARD_INTERVALS {
                let frac = i as f32 / FORWARD_INTERVALS as f32;
                let next_d = if i == FORWARD_INTERVALS {
                    distance
                } else {
                    distance * frac * frac
                };
                let u_cur = if i == FORWARD_INTERVALS {
                    u_end
                } else {
                    sample_bank(&u_bank, next_d)
                };
                let tau = f32::midpoint(prev_d, next_d);
                assert!(
                    tau > 0.0 && tau < distance,
                    "sample {tau} must lie strictly in (0, {distance})"
                );
                let v = vis(tau);
                for c in 0..3 {
                    direct[c] += (u_cur[c] - u_prev[c]) * v;
                }
                u_prev = u_cur;
                prev_d = next_d;
            }
            std::array::from_fn(|c| m_end[c] + direct[c])
        };

        // 1. Open path telescopes per channel to M(d) + U(d).
        for d in [0.5_f32, 3.2, 7.5, 42.0, 320.0, 4500.0] {
            let open = resolve(d, &|_| 1.0);
            let m = sample_bank(&m_bank, d);
            let u = sample_bank(&u_bank, d);
            for c in 0..3 {
                assert!(
                    (open[c] - (m[c] + u[c])).abs() <= 1e-5,
                    "open path at {d} m ch {c}: {} vs {}",
                    open[c],
                    m[c] + u[c]
                );
            }
        }

        // 2. Thin blocker whose back face is shallower than its containing near depth slice
        //    across slice-straddling depths while sunlit air continues behind it.
        let mut pre_repair_leaks = 0u32;
        for step in 0..16 {
            let d = 1.4 + step as f32 * 0.4;
            let d_back = d + 0.35;
            let vis = |t: f32| if t < d_back { 0.0 } else { 1.0 };
            let slice_low = floor_slice(grid_coordinate(d, RESOLVE_INTERVALS));
            let z0 = grid_distance(slice_low, RESOLVE_INTERVALS);
            let z1 = grid_distance(slice_low + 1, RESOLVE_INTERVALS);
            let gl_c = z0 + (z1 - z0) * 0.887_298_34;
            if gl_c > d_back {
                pre_repair_leaks += 1;
            }
            let blocked = resolve(d, &vis);
            let m = sample_bank(&m_bank, d);
            assert_eq!(
                blocked, m,
                "occluded thin blocker at {d} m must return pure M(d)"
            );
            // Zero warm direct-Sun chromaticity leak: R/B ratio matches cool M(d).
            assert!((blocked[0] / blocked[2] - cool[0] / cool[2]).abs() <= 1e-5);
        }
        assert!(
            pre_repair_leaks >= 4,
            "fixture must straddle slice quadrature points where pre-repair leaked"
        );

        // 3. Sunlit foreground sub-intervals in front of a shaded receiver still contribute.
        let d = 80.0_f32;
        let foreground = resolve(d, &|t| if t < 35.0 { 1.0 } else { 0.0 });
        let m = sample_bank(&m_bank, d);
        let u = sample_bank(&u_bank, d);
        for c in 0..3 {
            assert!(
                foreground[c] > m[c] + 1e-3 && foreground[c] < m[c] + u[c] - 1e-3,
                "sunlit foreground ch {c}: {} not strictly between {} and {}",
                foreground[c],
                m[c],
                m[c] + u[c]
            );
        }
    }

    #[test]
    fn view_volume_receiver_sun_forward_wgsl_validates() {
        use crate::{
            atmosphere::overlay::Lighting,
            capabilities::SunShadowMethod,
            shaders::{AtmosphereVariant, SceneVariant, Shader},
            synthetic::scene_source::{MappedSunFilter, SunShadows},
        };
        for (mapped_sun, sun, caps) in [
            (
                MappedSunFilter::WideScalar,
                SunShadowMethod::Maps,
                wgpu::naga::valid::Capabilities::empty(),
            ),
            (
                MappedSunFilter::WideGather,
                SunShadowMethod::Maps,
                wgpu::naga::valid::Capabilities::all(),
            ),
            (
                MappedSunFilter::WideGather,
                SunShadowMethod::Traced,
                wgpu::naga::valid::Capabilities::all(),
            ),
        ] {
            for cloud in [
                CloudVariant::Absent,
                CloudVariant::Sampled,
                CloudVariant::Gpu,
                CloudVariant::SampledGround,
                CloudVariant::GpuGround,
            ] {
                for shadows in [SunShadows::Disabled, SunShadows::Enabled] {
                    if sun == SunShadowMethod::Traced && shadows == SunShadows::Disabled {
                        continue;
                    }
                    let variant = SceneVariant {
                        lighting: if cloud.ground() {
                            Lighting::OverlayAndHaze
                        } else {
                            Lighting::Clear
                        },
                        atmosphere: AtmosphereVariant::ViewVolume(DepthGrid::Logarithmic),
                        cloud,
                        charts: crate::atmosphere::overlay::ChartBindings::for_ground(
                            cloud.ground(),
                        ),
                        wetness: None,
                        sun_path: None,
                        shadows,
                        mapped_sun,
                        sun,
                        lamps: None,
                        soft_sun: false,
                        occlusion: None,
                        bounce: false,
                        probes: false,
                        translucent: false,
                        reflections: false,
                        laid: false,
                    };
                    let source = Shader::Scene(variant).source();
                    let module = wgpu::naga::front::wgsl::parse_str(&source)
                        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
                    wgpu::naga::valid::Validator::new(
                        wgpu::naga::valid::ValidationFlags::all(),
                        caps,
                    )
                    .validate(&module)
                    .unwrap_or_else(|e| panic!("validation failed: {e:?}"));
                }
            }
        }
    }
}
