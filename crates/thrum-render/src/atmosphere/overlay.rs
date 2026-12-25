//! Physical sky radiance for the optional world-light producers.

use crate::shaders::{CloudVariant, Shader, wgsl};

const EDGE: u32 = 48;
// Store physical radiance with headroom for the bright sky near the Sun.
// Decode before the BRDF and exposure, just as for the clear-sky encoding.
const GAIN: f32 = 32.0;
pub(crate) use crate::light_group::{
    CHART_LIGHTING as CHART_LIGHTING_BINDING, REFLECTION_TAGS as REFLECTION_TAGS_BINDING,
};
pub(crate) const REFLECTION_TAGS_BYTES: u64 = size_of::<ReflectionTags>() as u64;

#[repr(C, align(16))]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ChartLighting {
    pub(crate) mode: u32,
    pub(crate) cloudy: u32,
    pub(crate) haze: f32,
    pub(crate) classifications: u32,
}

#[repr(C, align(16))]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ReflectionTags {
    pub(crate) tags: [[u32; 4]; 2],
}

pub(crate) const CHART_LIGHTING_BYTES: u64 = size_of::<ChartLighting>() as u64;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Lighting {
    #[default]
    Clear,
    Overlay,
    OverlayAndHaze,
}

#[derive(Clone)]
pub(super) struct Target {
    pub(super) texture: wgpu::Texture,
    pub(super) view: wgpu::TextureView,
    pub(super) lighting: Lighting,
    pub(super) chart_lighting: wgpu::Buffer,
    pub(super) reflection_tags: wgpu::Buffer,
}

impl Target {
    pub(super) fn new(device: &wgpu::Device, queue: &wgpu::Queue, view_volume: bool) -> Self {
        let size = wgpu::Extent3d {
            width: EDGE,
            height: EDGE,
            depth_or_array_layers: 6,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sky overlay"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        // Until the contribution publishes its first valid weather frame the
        // overlay is transparent, including after a device replacement.
        queue.write_texture(
            texture.as_image_copy(),
            bytemuck::cast_slice(&vec![[0_u16, 0, 0, 0x3c00]; (6 * EDGE * EDGE) as usize]),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(EDGE * 8),
                rows_per_image: Some(EDGE),
            },
            size,
        );
        let overlay = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });
        let chart_lighting = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("atmosphere chart lighting"),
            size: CHART_LIGHTING_BYTES,
            usage: wgpu::BufferUsages::UNIFORM
                | wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let reflection_tags = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("atmosphere reflection tags"),
            size: REFLECTION_TAGS_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        Self {
            texture,
            view: overlay,
            chart_lighting,
            reflection_tags,
            lighting: if view_volume {
                Lighting::Overlay
            } else {
                Lighting::OverlayAndHaze
            },
        }
    }
}

pub(super) fn prepare_diffuse(
    device: &crate::runtime::DeviceSite,
    uniform: &wgpu::Buffer,
    chart: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    environment: &wgpu::Buffer,
    target: &Target,
    (directional, cloud): (&wgpu::Buffer, Option<&super::CloudPrepared>),
) -> (crate::runtime::ComputePipeline, wgpu::BindGroup) {
    let haze = target.lighting == Lighting::OverlayAndHaze;
    let variant = cloud.map_or(CloudVariant::Absent, super::CloudPrepared::variant);
    let diffuse = pipeline(
        device,
        "atmosphere overlay diffuse irradiance",
        "diffuse_main",
        Shader::AtmosphereOverlayDiffuse(haze, variant),
    );
    let mut entries = vec![
        buffer(0, uniform),
        view(1, chart),
        sampler_entry(2, sampler),
        buffer(3, environment),
        view(5, &target.view),
        buffer(6, directional),
    ];
    entries.push(buffer(8, &target.chart_lighting));
    if haze && let Some(cloud) = cloud {
        entries.extend([view(13, &cloud.view), buffer(14, &cloud.uniform)]);
        if let Some(band) = &cloud.band {
            entries.extend(band.entries());
        }
    }
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("atmosphere overlay diffuse inputs"),
        layout: &diffuse.get_bind_group_layout(0),
        entries: &entries,
    });
    (diffuse, group)
}

#[derive(Clone)]
pub(super) struct ChartLightingPass {
    classify: (crate::runtime::ComputePipeline, wgpu::BindGroup),
    changed_haze: Option<(crate::runtime::ComputePipeline, wgpu::BindGroup)>,
    cached_haze: Option<(crate::runtime::ComputePipeline, wgpu::BindGroup)>,
}

impl ChartLightingPass {
    pub(super) fn select(
        &self,
        classify: bool,
        haze: bool,
    ) -> Option<(&crate::runtime::ComputePipeline, &wgpu::BindGroup)> {
        let pair = match (classify, haze) {
            (true, true) => self.changed_haze.as_ref(),
            (true, false) => Some(&self.classify),
            (false, true) => self.cached_haze.as_ref(),
            (false, false) => None,
        };
        pair.map(|(pipeline, group)| (pipeline, group))
    }
}

pub(super) fn prepare_chart_lighting(
    device: &crate::runtime::DeviceSite,
    [snapshot, live]: [&wgpu::Buffer; 2],
    chart: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    target: &Target,
    (directional, cloud): (&wgpu::Buffer, Option<&super::CloudPrepared>),
) -> ChartLightingPass {
    let haze = target.lighting == Lighting::OverlayAndHaze;
    let variant = cloud.map_or(CloudVariant::Absent, super::CloudPrepared::variant);
    let faces = target.texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let mut entries = vec![buffer(8, &target.chart_lighting)];
    if haze {
        entries.extend([
            buffer(0, snapshot),
            view(1, chart),
            sampler_entry(2, sampler),
            buffer(4, live),
            view(5, &target.view),
            buffer(6, directional),
        ]);
        if let Some(cloud) = cloud {
            entries.extend([view(13, &cloud.view), buffer(14, &cloud.uniform)]);
            if let Some(band) = &cloud.band {
                entries.extend(band.entries());
            }
        }
    }
    let prepare = |entry, entries: &[wgpu::BindGroupEntry<'_>]| {
        let pipeline = pipeline(
            device,
            "atmosphere chart overlay",
            entry,
            Shader::AtmosphereChartOverlay(haze, variant),
        );
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atmosphere chart overlay inputs"),
            layout: &pipeline.get_bind_group_layout(0),
            entries,
        });
        (pipeline, group)
    };
    let cached_haze = haze.then(|| prepare("haze_main", &entries));
    entries.push(view(7, &faces));
    let changed_haze = haze.then(|| prepare("changed_haze_main", &entries));
    let classify = prepare(
        "classify_main",
        &[buffer(8, &target.chart_lighting), view(7, &faces)],
    );
    ChartLightingPass {
        classify,
        changed_haze,
        cached_haze,
    }
}

pub(crate) fn chart_overlay_source(haze: bool, cloud: CloudVariant) -> String {
    let mut source = format!(
        "{}\n{}\n{}",
        wgsl!("atmosphere/chart_lighting.wgsl"),
        include_str!("chart_overlay_classify.wgsl"),
        include_str!("chart_overlay.wgsl"),
    );
    if haze {
        use std::fmt::Write;
        write!(
            source,
            "\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
            wgsl!(@lighting_constants),
            wgsl!("atmosphere/storage.wgsl"),
            wgsl!("atmosphere/geometry.wgsl"),
            wgsl!("atmosphere/common.wgsl"),
            wgsl!("directional_light.wgsl"),
            include_str!("chart_overlay_meter.wgsl"),
            include_str!("chart_haze.wgsl"),
            include_str!("overlay.wgsl"),
        )
        .expect("append chart haze shader");
        source.push_str("\n@group(0) @binding(6) var<uniform> overlay_sun: DirectionalLight;\n");
        source.push_str("fn overlay_open_sun() -> f32 { return dot(overlay_sun.irradiance.rgb, REC709_LUMA) * max(overlay_sun.direction_to_light.y, 0.0); }\n");
        append_cloud_factor(&mut source, cloud, "live_atmosphere");
    }
    source
}

fn append_cloud_factor(source: &mut String, cloud: CloudVariant, observer: &str) {
    if cloud.present() {
        use std::fmt::Write;
        source.push_str(&cloud.sampling_source_for(0, observer));
        writeln!(source, "fn overlay_sun_factor() -> f32 {{ return cloud_factor({observer}.camera_altitude.xyz); }}")
            .expect("append cloud factor");
    } else {
        source.push_str("\nfn overlay_sun_factor() -> f32 { return 1.0; }\n");
    }
}

#[derive(Clone, Copy)]
pub(crate) enum ChartBindings {
    Uniform,
    Storage,
    /// The first so many records of [`LENT`] are storage as well.
    Lent(usize),
}

/// Small records of the light group whose buffers are storage too, in the order that a stage short of
/// uniform slots reads them from there.
pub(crate) const LENT: [(u32, &str); 3] = [
    (crate::light_group::SUN_PATH_MAPPING, "sun_path_mapping"),
    (
        crate::light_group::REFLECTION_EXPOSURE,
        "reflection_exposure",
    ),
    (
        crate::light_group::GROUND_BAND_MAPPING,
        "ground_band_mapping",
    ),
];

impl ChartBindings {
    /// Ground weather adds a band texture and mapping to the light group. Its readers
    /// lend the chart records as storage, whose usage they already carry, so the group
    /// stays inside WebGPU's portable uniform budget.
    pub(crate) fn for_ground(ground: bool) -> Self {
        if ground { Self::Storage } else { Self::Uniform }
    }

    pub(crate) fn layout(self, visibility: wgpu::ShaderStages) -> [wgpu::BindGroupLayoutEntry; 2] {
        let ty = match self {
            Self::Uniform => wgpu::BufferBindingType::Uniform,
            Self::Storage | Self::Lent(_) => wgpu::BufferBindingType::Storage { read_only: true },
        };
        [
            (CHART_LIGHTING_BINDING, CHART_LIGHTING_BYTES),
            (REFLECTION_TAGS_BINDING, REFLECTION_TAGS_BYTES),
        ]
        .map(|(binding, bytes)| crate::binding::buffer(binding, visibility, ty, bytes))
    }

    fn lent(self) -> &'static [(u32, &'static str)] {
        match self {
            Self::Uniform | Self::Storage => &[],
            Self::Lent(records) => &LENT[..records],
        }
    }

    /// Moves the lent records of the light group's entries to storage.
    pub(crate) fn lend(self, entries: &mut [wgpu::BindGroupLayoutEntry]) {
        for entry in entries {
            if self
                .lent()
                .iter()
                .any(|(binding, _)| *binding == entry.binding)
                && let wgpu::BindingType::Buffer { ty, .. } = &mut entry.ty
            {
                *ty = wgpu::BufferBindingType::Storage { read_only: true };
            }
        }
    }

    /// A light step's whole source, with the lent records read from storage.
    pub(crate) fn lent_source(self, source: String) -> String {
        self.lent().iter().fold(source, |source, (_, name)| {
            source.replace(
                &format!("var<uniform> {name}:"),
                &format!("var<storage, read> {name}:"),
            )
        })
    }

    pub(crate) fn source(self, source: &str, group: u32) -> String {
        let address = match self {
            Self::Uniform => "uniform",
            Self::Storage | Self::Lent(_) => "storage, read",
        };
        with_reflection_gain(&format!(
            "{source}\n{}\n@group({group}) @binding({CHART_LIGHTING_BINDING}) var<{address}> chart_lighting: ChartLighting;\n@group({group}) @binding({REFLECTION_TAGS_BINDING}) var<{address}> reflection_tags: ReflectionTags;\n{}",
            wgsl!("atmosphere/chart_lighting.wgsl"),
            include_str!("chart_reflection_sample.wgsl"),
        ))
    }
}

pub(crate) fn reflection_source() -> String {
    let coordinates = super::reflection::ReflectionCoordinates::REFERENCE;
    let integrate = "            let encoded = textureSampleLevel(reflection_sky,reflection_sampler,uv,0.0);\n            if !cloudy {\n                radiance += prepared.w * encoded;\n            } else {\n                radiance += vec4(prepared.w * overlay_radiance(direction,encoded,reflection_sampler) / OVERLAY_REFLECTION_GAIN,0.0);\n            }\n";
    with_reflection_gain(&format!(
        "{}\n{}\n{}\n{}
@group(0) @binding(6) var<uniform> overlay_flags: EnvironmentLight;
@group(0) @binding(7) var<uniform> overlay_chart: ChartLighting;
@group(0) @binding(8) var<storage, read_write> reflection_tags: ReflectionTags;
fn reflection_is_cloudy() -> bool {{
    return select(overlay_chart.cloudy != 0u, overlay_flags.sky_diffuse[2].w != 0.0, overlay_chart.mode == 0u);
}}
fn publish_reflection_encoding(mip: u32, cloudy: bool) {{
    reflection_tags.tags[mip / 4u][mip % 4u] = u32(cloudy);
}}
",
        super::reflection::cube_source_with(coordinates, "", integrate),
        include_str!("overlay.wgsl"),
        wgsl!("environment_light.wgsl"),
        wgsl!("atmosphere/chart_lighting.wgsl"),
    ))
}

pub(crate) fn diffuse_source(haze: bool, cloud: CloudVariant) -> String {
    let diffuse = wgsl!(@diffuse_producer concat!(
        include_str!("diffuse_nodes.wgsl"),
        include_str!("overlay_diffuse.wgsl"),
        include_str!("overlay.wgsl"),
        include_str!("chart_overlay_meter.wgsl"),
        wgsl!("atmosphere/chart_lighting.wgsl"),
    ));
    if !haze {
        return format!(
            "{diffuse}\n{}\n{}\n{}",
            wgsl!(@lighting_constants),
            wgsl!("directional_light.wgsl"),
            include_str!("overlay_diffuse_no_haze.wgsl")
        );
    }
    let mut source = format!(
        "{diffuse}\n{}\n{}\n{}",
        wgsl!(@lighting_constants),
        wgsl!("directional_light.wgsl"),
        include_str!("overlay_haze.wgsl")
    );
    append_cloud_factor(&mut source, cloud, "atmosphere");
    source
}

pub(crate) fn with_reflection_gain(source: &str) -> String {
    format!("const OVERLAY_REFLECTION_GAIN: f32 = {GAIN:?};\n{source}")
}

pub(crate) fn reflection_product(lighting: Lighting) -> &'static str {
    if lighting == Lighting::Clear {
        wgsl!(@reflection_product
            "    let solar=atmosphere.sun_lux.w*atmosphere.colour_brightness.rgb;\n    let radiance=decode_sky_light(encoded,solar*seen_brightness(atmosphere,encoded.rgb/SKY_LUT_GAIN));\n    let light=decode_sky_light(encoded,solar);\n")
    } else {
        wgsl!(@reflection_product "    let solar=atmosphere.sun_lux.w*atmosphere.colour_brightness.rgb;\n    let radiance=sample_overlay_reflection(encoded,ray,level,solar*seen_brightness(atmosphere,encoded.rgb/SKY_LUT_GAIN));\n    let light=sample_overlay_reflection(encoded,ray,level,solar);\n")
    }
}

pub(crate) fn forward_environment(lighting: Lighting, ambient: bool) -> &'static str {
    match (lighting == Lighting::Clear, ambient) {
        (true, false) => wgsl!("synthetic_environment.wgsl"),
        (true, true) => wgsl!(@ambient_environment),
        (false, false) => {
            wgsl!(@environment_surface "    let environment=sample_overlay_reflection(encoded,ray,level,aerial_frame.sun_lux.w*aerial_frame.colour_brightness.rgb*seen_brightness(aerial_frame,encoded.rgb/SKY_LUT_GAIN));\n")
        }
        (false, true) => {
            wgsl!(@ambient_environment_terms "    let environment=sample_overlay_reflection(encoded,ray,level,aerial_frame.sun_lux.w*aerial_frame.colour_brightness.rgb*seen_brightness(aerial_frame,encoded.rgb/SKY_LUT_GAIN));\n")
        }
    }
}

pub(crate) fn aerial_source(lighting: Lighting) -> &'static str {
    if lighting == Lighting::OverlayAndHaze {
        wgsl!(@aerial_sample_and_decode "atmosphere/overlay_aerial_decode.wgsl")
    } else {
        wgsl!("synthetic_aerial.wgsl")
    }
}

fn pipeline(
    device: &crate::runtime::DeviceSite,
    name: &str,
    entry: &str,
    shader: Shader,
) -> crate::runtime::ComputePipeline {
    let module = shader.compile(device, name);
    device.compute(&wgpu::ComputePipelineDescriptor {
        label: Some(name),
        layout: None,
        module: &module,
        entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

fn buffer(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: buffer.as_entire_binding(),
    }
}

fn view(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

fn sampler_entry(binding: u32, sampler: &wgpu::Sampler) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::Sampler(sampler),
    }
}
