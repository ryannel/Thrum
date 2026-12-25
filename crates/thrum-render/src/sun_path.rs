//! An optional illumination provider for the scene's direct Sun.

use crate::{abi::AbiError, binding};

use crate::light_group::{
    SUN_PATH_COLUMNS as COLUMNS, SUN_PATH_FIELD as FIELD, SUN_PATH_MAPPING as MAPPING,
    SUN_PATH_SAMPLER as SAMPLER,
};

const MAPPING_BYTES: u64 = 80;

pub(crate) const FIELD_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub(crate) const COLUMN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

/// Description of a GPU-written Sun-path field. Its shader defines
/// `sun_path(point, toward_sun)` returning the visibility point, direct
/// factor and submergence in a `SunPathSample`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SunPathProvider {
    pub(crate) source: &'static str,
    enabled: bool,
    side: u32,
    rungs: u32,
    refraction: Option<u32>,
}

impl SunPathProvider {
    /// Keep a producer registered for live edits without declaring a lighting input.
    #[must_use]
    pub const fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    /// The field admitted to the lighting layout, if enabled.
    #[must_use]
    pub const fn active(self) -> Option<Self> {
        if self.enabled { Some(self) } else { None }
    }

    /// Describe a square depth ladder and its column map. Preparation checks
    /// these dimensions against the selected device.
    #[must_use]
    pub const fn new(source: &'static str, side: u32, rungs: u32) -> Self {
        Self {
            enabled: true,
            source,
            side,
            rungs,
            refraction: None,
        }
    }

    /// Also test the segment below the surface for nearby shadow casters.
    /// Use the same refractive index as the shader's mean horizontal interface.
    /// The index must be finite and at least one.
    #[must_use]
    pub const fn with_refraction(mut self, index: f32) -> Self {
        self.refraction = Some(index.to_bits());
        self
    }

    pub(crate) fn refraction(self) -> Option<f32> {
        self.refraction.map(f32::from_bits)
    }
}

/// The scene-owned textures and uniform filled by the Sun-path contribution.
#[derive(Clone, Debug)]
pub struct SunPathTarget {
    provider: SunPathProvider,
    /// Irradiance rungs with the full mip chain.
    pub field: wgpu::Texture,
    /// World-space water level and ownership.
    pub columns: wgpu::Texture,
    /// The window, Sun and current quality values.
    pub mapping: wgpu::Buffer,
    field_view: wgpu::TextureView,
    column_view: wgpu::TextureView,
    sampler: wgpu::Sampler,
}

impl SunPathTarget {
    pub(crate) fn new(device: &wgpu::Device, provider: SunPathProvider) -> Result<Self, AbiError> {
        let limits = device.limits();
        if provider.side == 0
            || provider.rungs == 0
            || provider.side > limits.max_texture_dimension_2d
            || provider.rungs > limits.max_texture_array_layers
            || limits.max_bindings_per_bind_group <= MAPPING
        {
            return Err(AbiError::DeviceLimits);
        }
        let texture = |label, layers, mip_level_count, format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: provider.side,
                    height: provider.side,
                    depth_or_array_layers: layers,
                },
                mip_level_count,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | usage,
                view_formats: &[],
            })
        };
        let field = texture(
            "Sun-path irradiance field",
            provider.rungs,
            provider.side.ilog2() + 1,
            FIELD_FORMAT,
            wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::STORAGE_BINDING,
        );
        let columns = texture(
            "Sun-path water columns",
            1,
            1,
            COLUMN_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let field_view = field.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let column_view = columns.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Sun-path field sampling"),
            min_filter: wgpu::FilterMode::Linear,
            mag_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let mapping = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Sun-path window mapping"),
            size: MAPPING_BYTES,
            usage: wgpu::BufferUsages::UNIFORM
                | wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Ok(Self {
            provider,
            field,
            columns,
            mapping,
            field_view,
            column_view,
            sampler,
        })
    }

    pub(crate) fn accepts(&self, provider: SunPathProvider) -> bool {
        self.provider == provider
    }

    pub(crate) fn source(&self) -> &'static str {
        self.provider.source
    }

    pub(crate) fn layouts() -> [wgpu::BindGroupLayoutEntry; 4] {
        let stage = wgpu::ShaderStages::FRAGMENT;
        [
            binding::texture(
                FIELD,
                stage,
                wgpu::TextureSampleType::Float { filterable: true },
                wgpu::TextureViewDimension::D2Array,
            ),
            binding::texture(
                COLUMNS,
                stage,
                wgpu::TextureSampleType::Float { filterable: false },
                wgpu::TextureViewDimension::D2,
            ),
            binding::sampler(SAMPLER, stage, wgpu::SamplerBindingType::Filtering),
            binding::uniform(MAPPING, stage, MAPPING_BYTES),
        ]
    }

    pub(crate) fn entries(&self) -> [wgpu::BindGroupEntry<'_>; 4] {
        [
            wgpu::BindGroupEntry {
                binding: FIELD,
                resource: wgpu::BindingResource::TextureView(&self.field_view),
            },
            wgpu::BindGroupEntry {
                binding: COLUMNS,
                resource: wgpu::BindingResource::TextureView(&self.column_view),
            },
            wgpu::BindGroupEntry {
                binding: SAMPLER,
                resource: wgpu::BindingResource::Sampler(&self.sampler),
            },
            wgpu::BindGroupEntry {
                binding: MAPPING,
                resource: self.mapping.as_entire_binding(),
            },
        ]
    }
}

pub(crate) fn compose(
    mut scene: String,
    provider: Option<&str>,
    shadowed: bool,
    volume: bool,
    charts: crate::atmosphere::overlay::ChartBindings,
) -> String {
    use std::fmt::Write;

    let Some(source) = provider else {
        return scene;
    };
    if shadowed {
        scene.push_str(crate::shaders::wgsl!("synthetic/forward/point_sun.wgsl"));
        scene.push_str(crate::shaders::wgsl!(
            "synthetic/forward/submerged_sun.wgsl"
        ));
    }
    // The optics gather recovers a submerged surface by undoing
    // environment_aerial_volume. Use its very same transfer here. A
    // separately shadowed estimate leaves a signed residual in the bed
    // after subtraction, amplified as transmission falls.
    scene.push_str(if volume && shadowed {
        crate::shaders::wgsl!("synthetic/forward/sun_path_aerial.wgsl")
    } else {
        "\nfn sun_path_aerial(c: vec3<f32>, p: vec3<f32>, clip: vec4<f32>, submerged: bool) -> vec3<f32> {
    return aerial_colour(c, p, clip);
}\n"
    });
    write!(
        scene,
        "\n@group(1) @binding({FIELD}) var sun_path_field: texture_2d_array<f32>;
@group(1) @binding({COLUMNS}) var sun_path_columns: texture_2d<f32>;
@group(1) @binding({SAMPLER}) var sun_path_sampler: sampler;
struct SunPathSample {{ exit: vec3<f32>, factor: f32, submerged: bool }}
{mapping}
@group(1) @binding({MAPPING}) var<{space}> sun_path_mapping: SunPathMapping;
{source}",
        mapping = crate::shaders::wgsl!("records/sun_path_mapping.wgsl"),
        space = charts.space(MAPPING),
    )
    .expect("writing to a String");
    scene
}
