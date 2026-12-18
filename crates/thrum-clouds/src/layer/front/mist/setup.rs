use super::super::prepare::{buf, buffer, kernel, sampler, tex};
use super::{
    EnvironmentProducts, GroundField, Hemisphere, LightTable, MEDIUM, Mist, SUN,
    ViewVolumeMediumTarget,
};
use crate::{Error, GroundConfig, ground::lighting::FIRST, layer};
use thrum_render::{
    atmosphere::GPU_CLOUD_PLANE_SHADER_SOURCE, binding, contribution::SceneSurface,
};
use wgpu::{ShaderStages as Stage, TextureViewDimension as View};

fn receivers(group: u32) -> String {
    format!(
        "{GPU_CLOUD_PLANE_SHADER_SOURCE}\n
        @group({group}) @binding(0) var<uniform> detail:vec4<u32>;
        @group({group}) @binding(7) var cloud_optical_depth:texture_2d<f32>;
        @group({group}) @binding(8) var<uniform> cloud_field:GpuSunMapping;
        @group({group}) @binding(12) var aerial_sampler:sampler;\n"
    )
}

fn sun_source() -> String {
    GroundField::source(0, FIRST)
        + &receivers(0)
        + include_str!("../../../ground/window.wgsl")
        + include_str!("sun.wgsl")
}

fn medium_source(target: &ViewVolumeMediumTarget) -> String {
    target.shader_source()
        + &receivers(1)
        + layer::SCATTERING
        + &LightTable::for_window(1)
        + include_str!("medium.wgsl")
}

impl Mist {
    pub(in super::super) fn prepare(
        surface: &SceneSurface<'_>,
        config: &GroundConfig,
        seed: u32,
        environment: &EnvironmentProducts,
        filter: &wgpu::Sampler,
        sky: &wgpu::Texture,
        mapping: &wgpu::Buffer,
    ) -> Result<Box<Self>, Error> {
        let (band, window) = surface.ground_band_target().ok_or(Error::Unsupported(
            "mist requires a scene ground-band target",
        ))?;
        let target = surface
            .view_volume_medium_target()
            .ok_or(Error::Unsupported("mist requires a view volume medium"))?;
        let device = surface.device;
        let field = GroundField::new(device, surface.queue, config, seed)?;
        let top = field.local_top();
        let phases = LightTable::new(device, &config.fog)?;
        let (hemisphere, ambient) = Hemisphere::new(surface, environment, true);
        let settings = buffer(device, "mist quadrature", 16, wgpu::BufferUsages::UNIFORM);
        let stage = Stage::COMPUTE;
        let layout = |name: &str, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(name),
                entries,
            })
        };
        let mut common = GroundField::layout(FIRST).to_vec();
        common.extend([
            binding::uniform(0, stage, settings.size()),
            binding::texture(
                7,
                stage,
                wgpu::TextureSampleType::Float { filterable: true },
                View::D2,
            ),
            binding::uniform(8, stage, mapping.size()),
            binding::sampler(12, stage, wgpu::SamplerBindingType::Filtering),
        ]);
        let plane = sky.create_view(&wgpu::TextureViewDescriptor::default());
        let band_view = band.create_view(&wgpu::TextureViewDescriptor::default());
        let mut inputs = field.entries(FIRST).to_vec();
        inputs.extend([
            buf(0, &settings),
            tex(7, &plane),
            buf(8, mapping),
            sampler(12, filter),
        ]);
        let sun = {
            let mut slots = common.clone();
            slots.extend([
                binding::storage_texture(
                    3,
                    stage,
                    wgpu::StorageTextureAccess::WriteOnly,
                    band.format(),
                    View::D3,
                ),
                binding::uniform(4, stage, window.size()),
            ]);
            let mut entries = inputs.clone();
            entries.extend([tex(3, &band_view), buf(4, &window)]);
            kernel(
                device,
                SUN,
                "cast_mist_sun",
                &sun_source(),
                &[Some(&layout(SUN, &slots))],
                &entries,
            )
        };
        let ray_layout = layout(MEDIUM, &ViewVolumeMediumTarget::layout_entries());
        let rays = target.bind(device, &ray_layout);
        common.extend(LightTable::layout());
        common.extend([
            binding::uniform(10, stage, ambient.size()),
            binding::sampler(13, stage, wgpu::SamplerBindingType::Filtering),
        ]);
        inputs.extend(phases.bindings(&band_view, &window));
        inputs.extend([buf(10, &ambient), sampler(13, filter)]);
        let medium = kernel(
            device,
            MEDIUM,
            "integrate",
            &medium_source(&target),
            &[Some(&ray_layout), Some(&layout(MEDIUM, &common))],
            &inputs,
        );
        Ok(Box::new(Self {
            field,
            phases,
            hemisphere,
            ambient,
            band,
            window,
            settings,
            sun,
            medium,
            rays,
            target,
            top,
            level: super::water_level(&config.surface),
            active: false,
        }))
    }
}
