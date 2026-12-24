//! The shared light-group schema, with camera-dependent products supplied by
//! each view and the world's light/environment/exposure resources borrowed.

use crate::light_group as slots;
pub(in crate::synthetic) type AerialBindings<'a> = (
    [&'a wgpu::TextureView; 2],
    &'a wgpu::Sampler,
    &'a wgpu::Buffer,
);

pub(in crate::synthetic) struct LightBindings<'a> {
    pub(in crate::synthetic) directional: &'a wgpu::Buffer,
    pub(in crate::synthetic) environment_light: &'a wgpu::Buffer,
    pub(in crate::synthetic) local: &'a wgpu::Buffer,
    pub(in crate::synthetic) heads: &'a wgpu::Buffer,
    pub(in crate::synthetic) indices: &'a wgpu::Buffer,
    pub(in crate::synthetic) atmosphere: Option<&'a crate::atmosphere::AtmospherePrepared>,
    pub(in crate::synthetic) cloud: Option<&'a crate::atmosphere::CloudPrepared>,
    pub(in crate::synthetic) weather: super::Weather,
    pub(in crate::synthetic) wetness: Option<&'a crate::wetness::PreparedWetness>,
    pub(in crate::synthetic) sun_path: Option<&'a crate::sun_path::SunPathTarget>,
    pub(in crate::synthetic) aerial: Option<AerialBindings<'a>>,
    pub(in crate::synthetic) probes: Option<&'a super::super::probe_volume::ProbeVolume>,
    pub(in crate::synthetic) reflections: Option<&'a super::super::screen_reflection::Target>,
}

impl LightBindings<'_> {
    pub(in crate::synthetic) fn bind(
        self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        exposure: &[wgpu::Buffer; 2],
        structure: Option<&wgpu::Tlas>,
        lamps: Option<&super::super::lamp_shadows::LampShadows>,
        soft: Option<(&super::super::raytrace::soft::SoftTarget, usize)>,
        ambient: Option<(&wgpu::Buffer, &wgpu::TextureView)>,
        bounce: Option<super::super::screen_occlusion::BounceInputs<'_>>,
    ) -> [wgpu::BindGroup; 2] {
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: slots::LIGHT,
                resource: self.directional.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: slots::LOCAL_LIGHTS,
                resource: self.local.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: slots::CLUSTER_HEADS,
                resource: self.heads.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: slots::CLUSTER_INDICES,
                resource: self.indices.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: slots::ENVIRONMENT_LIGHT,
                resource: self.environment_light.as_entire_binding(),
            },
        ];
        if let Some(atmosphere) = self.atmosphere {
            entries.extend(atmosphere.chart_consumer_bindings());
            let (views, sampler, uniform) = self
                .aerial
                .unwrap_or_else(|| atmosphere.aerial_forward_sampled());
            let (reflection, dfg, reflection_sampler) = atmosphere.reflection_sampled();
            entries.extend([
                wgpu::BindGroupEntry {
                    binding: slots::AERIAL_SCATTER,
                    resource: wgpu::BindingResource::TextureView(views[0]),
                },
                wgpu::BindGroupEntry {
                    binding: slots::AERIAL_TRANSMITTANCE,
                    resource: wgpu::BindingResource::TextureView(views[1]),
                },
                wgpu::BindGroupEntry {
                    binding: slots::AERIAL_SAMPLER,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: slots::AERIAL_FRAME,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: slots::SKY_REFLECTION,
                    resource: wgpu::BindingResource::TextureView(reflection),
                },
                wgpu::BindGroupEntry {
                    binding: slots::SKY_DFG,
                    resource: wgpu::BindingResource::TextureView(dfg),
                },
                wgpu::BindGroupEntry {
                    binding: slots::SKY_REFLECTION_SAMPLER,
                    resource: wgpu::BindingResource::Sampler(reflection_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: slots::SURFACE_TRANSMITTANCE,
                    resource: wgpu::BindingResource::TextureView(atmosphere.transmittance_view()),
                },
            ]);
        }
        if let Some(cloud) = self.cloud {
            entries.extend([
                wgpu::BindGroupEntry {
                    binding: slots::CLOUD_OPTICAL_DEPTH,
                    resource: wgpu::BindingResource::TextureView(&cloud.view),
                },
                wgpu::BindGroupEntry {
                    binding: slots::CLOUD_FIELD,
                    resource: cloud.uniform.as_entire_binding(),
                },
            ]);
        }
        if self.weather.cloud.ground()
            && let Some(band) = self.cloud.and_then(|cloud| cloud.band.as_ref())
        {
            entries.extend(band.entries());
        }
        if let Some(sun_path) = self.sun_path {
            entries.extend(sun_path.entries());
        }
        if let Some(wetness) = self.wetness {
            entries.push(wetness.forward_entry());
        }
        if let Some(structure) = structure {
            entries.push(wgpu::BindGroupEntry {
                binding: slots::SCENE_STRUCTURE,
                resource: structure.as_binding(),
            });
        }
        if let Some((target, side)) = soft {
            entries.extend(target.light_bindings(side));
        }
        if let Some(inputs) = ambient {
            entries.extend(super::super::raytrace::ambient::light_bindings(inputs));
        }
        if let Some(lamps) = lamps {
            entries.extend(lamps.bindings());
        }
        if let Some(inputs) = bounce {
            entries.extend(super::super::screen_occlusion::bounce_light_bindings(
                inputs,
            ));
        }
        if let Some(probes) = self.probes {
            entries.extend(probes.forward_light_bindings());
        }
        if let Some(reflections) = self.reflections {
            entries.extend(reflections.forward_light_bindings());
        }
        std::array::from_fn(|side| {
            entries.push(wgpu::BindGroupEntry {
                binding: slots::SCENE_EXPOSURE,
                resource: exposure[side].as_entire_binding(),
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("synthetic clustered light lists"),
                layout,
                entries: &entries,
            });
            entries.pop();
            group
        })
    }
}
