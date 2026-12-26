//! Production WGSL recipes. The catalog also enumerates the sources reflected by the ABI checks.
use std::borrow::Cow;

use crate::{
    capabilities::{LampShadowMethod, RayProvider, SunShadowMethod},
    runtime::PipelineInput,
    synthetic::scene_source::SunShadows,
};

#[cfg(any(test, target_os = "macos", target_os = "ios"))]
pub(crate) mod counted_loops;
#[cfg(any(test, target_os = "macos", target_os = "ios"))]
mod covered_edges;

pub(crate) const CLUSTER_PROBE_WORKGROUP: u32 = 64;

/// A source marker gives reflected declarations a file identity across compositions.
macro_rules! wgsl {
    (@lighting_constants) => {
        include_str!(concat!(env!("OUT_DIR"), "/lighting_constants.wgsl"))
    };
    ("records/shadow_cascades.wgsl") => {
        concat!(
            include_str!(concat!(env!("OUT_DIR"), "/sun_cascade_layout.wgsl")),
            $crate::shaders::wgsl!(@file "records/shadow_cascades.wgsl"),
        )
    };
    ("present.wgsl") => {
        concat!(
            include_str!(concat!(env!("OUT_DIR"), "/srgb.wgsl")),
            $crate::shaders::wgsl!(@file "present.wgsl"),
        )
    };
    ("synthetic/display/srgb.wgsl") => {
        concat!(
            include_str!(concat!(env!("OUT_DIR"), "/srgb.wgsl")),
            $crate::shaders::wgsl!(@file "synthetic/display/srgb.wgsl"),
        )
    };
    ("atmosphere/common.wgsl") => {
        $crate::shaders::wgsl!(@atmosphere_common $crate::shaders::wgsl!(@bytes "atmosphere/sky_azimuth.wgsl"))
    };
    (@atmosphere_common $azimuth:expr) => {
        concat!(
            include_str!(concat!(env!("OUT_DIR"), "/atmosphere_luts.wgsl")),
            $crate::shaders::wgsl!(@file "records/observer.wgsl"),
            "\n// thrum-wgsl-source: atmosphere/common.wgsl\n",
            $crate::shaders::wgsl!(@bytes "atmosphere/common.wgsl"),
            $azimuth,
            $crate::shaders::wgsl!(@bytes "atmosphere/sky_projection.wgsl"),
            "\n// thrum-wgsl-end\n",
        )
    };
    ("atmosphere/geometry.wgsl") => {
        concat!(
            include_str!(concat!(env!("OUT_DIR"), "/atmosphere_geometry.wgsl")),
            $crate::shaders::wgsl!(@file "atmosphere/geometry.wgsl"),
        )
    };
    ("atmosphere/products_aerial_far.wgsl") => {
        concat!(
            include_str!(concat!(env!("OUT_DIR"), "/sun.wgsl")),
            $crate::shaders::wgsl!(@file "atmosphere/products_aerial_far.wgsl"),
        )
    };
    ("atmosphere/sky.wgsl") => {
        concat!(
            $crate::shaders::wgsl!(@lighting_constants),
            include_str!(concat!(env!("OUT_DIR"), "/sun.wgsl")),
            "\n// thrum-wgsl-source: atmosphere/sky.wgsl\n",
            $crate::shaders::wgsl!(@bytes "atmosphere/sky.wgsl"),
            $crate::shaders::wgsl!(@bytes "atmosphere/sky_draw.wgsl"),
            "\n// thrum-wgsl-end\n",
        )
    };
    ("atmosphere/volume_sky.wgsl") => {
        concat!(
            $crate::shaders::wgsl!(@lighting_constants),
            include_str!(concat!(env!("OUT_DIR"), "/sun.wgsl")),
            $crate::shaders::wgsl!(@file "atmosphere/sky.wgsl"),
            $crate::shaders::wgsl!(@file "atmosphere/volume_sky.wgsl"),
        )
    };
    ("atmosphere/transport.wgsl") => {
        concat!(
            "\n// thrum-wgsl-source: atmosphere/transport.wgsl\n",
            $crate::shaders::wgsl!(@transport "atmosphere/transport_extinction.wgsl", "atmosphere/transport_scattering.wgsl"),
            "\n// thrum-wgsl-end\n",
        )
    };
    (@transport $extinction:literal, $scattering:literal) => {
        concat!(
            $crate::shaders::wgsl!(@transport_core $extinction, $scattering),
            $crate::shaders::wgsl!(@bytes "atmosphere/transport_lit.wgsl"),
        )
    };
    (@transport_core $extinction:literal, $scattering:literal) => {
        concat!(
            $crate::shaders::wgsl!(@bytes "atmosphere/transport.wgsl"),
            $crate::shaders::wgsl!(@bytes $extinction),
            $crate::shaders::wgsl!(@bytes "atmosphere/transport_segments.wgsl"),
            $crate::shaders::wgsl!(@bytes $scattering),
        )
    };
    ("atmosphere/lut.wgsl") => {
        concat!(
            "\n// thrum-wgsl-source: atmosphere/lut.wgsl\n",
            $crate::shaders::wgsl!(@lut "atmosphere/lut_multiple.wgsl", "atmosphere/lut_sky_view.wgsl"),
            "\n// thrum-wgsl-end\n",
        )
    };
    (@lut $multiple:literal, $sky_view:literal) => {
        concat!(
            $crate::shaders::wgsl!(@bytes "atmosphere/lut.wgsl"),
            $crate::shaders::wgsl!(@bytes $multiple),
            $crate::shaders::wgsl!(@bytes "atmosphere/lut_sky_transport.wgsl"),
            $crate::shaders::wgsl!(@bytes "atmosphere/lut_open_sky.wgsl"),
            $crate::shaders::wgsl!(@bytes $sky_view),
        )
    };
    ("atmosphere/aerial.wgsl") => {
        concat!(
            "\n// thrum-wgsl-source: atmosphere/aerial.wgsl\n",
            $crate::shaders::wgsl!(@bytes "atmosphere/aerial.wgsl"),
            $crate::shaders::wgsl!(@bytes "atmosphere/aerial_main.wgsl"),
            "\n// thrum-wgsl-end\n",
        )
    };
    ("atmosphere/storage.wgsl") => {
        concat!(
            include_str!(concat!(env!("OUT_DIR"), "/atmosphere_storage.wgsl")),
            $crate::shaders::wgsl!(@file "atmosphere/storage.wgsl"),
        )
    };
    ("synthetic.wgsl") => {
        $crate::shaders::wgsl!(@opaque_forward dry, $crate::shaders::wgsl!(@bytes "synthetic/forward/default_sun.wgsl"),
            colour)
    };
    (@ambient_opaque_forward) => {
        $crate::shaders::wgsl!(@opaque_forward dry, $crate::shaders::wgsl!(@bytes "synthetic/forward/default_sun.wgsl"),
            ambient)
    };
    (@sun_path_opaque_forward $sun:expr, default) => {
        $crate::shaders::wgsl!(@opaque_forward wet, $sun, colour)
    };
    (@sun_path_opaque_forward $sun:expr, ambient) => {
        $crate::shaders::wgsl!(@opaque_forward wet, $sun, ambient)
    };
    (@opaque_indirect colour) => { $crate::shaders::wgsl!(@indirect colour, "") };
    (@opaque_indirect ambient) => { $crate::shaders::wgsl!(@indirect ambient, "") };
    (@opaque_indirect lit) => { $crate::shaders::wgsl!(@indirect colour, " + screen_bounce_light(input, surface_base, metalness, surface_ao)") };
    (@opaque_indirect contact) => { $crate::shaders::wgsl!(@indirect ambient, " + screen_bounce_light(input, surface_base, metalness, surface_ao)") };
    (@opaque_output lit) => { $crate::shaders::wgsl!(@opaque_output colour) };
    (@opaque_output contact) => { $crate::shaders::wgsl!(@opaque_output ambient) };
    (@indirect colour, $extra:literal) => {
        concat!(
        "    let indirect = indirect_radiance(surface_base,metalness,roughness,n,v,surface_ao,input.world_position,input.position)", $extra, ";\n")
    };
    (@indirect ambient, $extra:literal) => {
        concat!(
        "    let contact = ambient_contact(input);
    let response = ambient_indirect(surface_base,metalness,roughness,n,v,surface_ao,input.world_position,input.position,contact);
    let indirect = response.indirect", $extra, ";\n")
    };
    (@opaque_output colour) => {
        "    return vec4(clamp(aerial*scene_storage_scale(),vec3(0.0),vec3(MAX_FINITE_HALF)),1.0);\n"
    };
    (@opaque_output ambient) => {
        "    if contact == 1.0 {
        return vec4(clamp(aerial*scene_storage_scale(),vec3(0.0),vec3(MAX_FINITE_HALF)),1.0);
    }
    return ambient_output(aerial, response.loss, input.world_position, input.position);
"
    };
    (@opaque_air dry) => {
        "    let aerial = aerial_colour(bounded, input.world_position, input.position);\n"
    };
    (@opaque_air wet) => {
        "    let aerial = sun_path_aerial(bounded, input.world_position, input.position, submerged);\n"
    };
    // One opaque surface body with a Sun path and an optional occlusion loss.
    (@opaque_forward $path:ident, $sun:expr, $store:ident) => {
        concat!(
            $crate::shaders::wgsl!(@lighting_constants),
            include_str!(concat!(env!("OUT_DIR"), "/cluster.wgsl")),
            include_str!(concat!(env!("OUT_DIR"), "/scene_shadows.wgsl")),
            $crate::shaders::wgsl!(@file "records/view.wgsl"),
            $crate::shaders::wgsl!(@file "records/view_aux.wgsl"),
            $crate::shaders::wgsl!(@file "records/instance.wgsl"),
            $crate::shaders::wgsl!(@file "records/serials.wgsl"),
            $crate::shaders::wgsl!(@file "records/presented_instance.wgsl"),
            $crate::shaders::wgsl!(@file "records/mesh_vertex.wgsl"),
            $crate::shaders::wgsl!(@file "records/history.wgsl"),
            $crate::shaders::wgsl!("records/shadow_cascades.wgsl"),
            $crate::shaders::wgsl!(@file "records/cluster_head.wgsl"),
            $crate::shaders::wgsl!(@file "synthetic/plant_dissolve.wgsl"),
            $crate::shaders::wgsl!(@file "synthetic/forward/quad.wgsl"),
            "\n// thrum-wgsl-source: synthetic.wgsl\n",
            $crate::shaders::wgsl!(@bytes "synthetic.wgsl"),
            $crate::shaders::wgsl!(@bytes "synthetic/forward/material_surface.wgsl"),
            $sun,
            $crate::shaders::wgsl!(@bytes "synthetic/forward/material_lighting.wgsl"),
            $crate::shaders::wgsl!(@bytes "synthetic/forward/opaque_input.wgsl"),
            $crate::shaders::wgsl!(@opaque_indirect $store),
            $crate::shaders::wgsl!(@bytes "synthetic/forward/opaque_store.wgsl"),
            $crate::shaders::wgsl!(@opaque_air $path),
            $crate::shaders::wgsl!(@opaque_output $store),
            "}\n",
            $crate::shaders::wgsl!(@bytes "synthetic/forward/opaque_output.wgsl"),
            "\n// thrum-wgsl-end\n",
        )
    };
    (@diffuse_producer $body:expr) => {
        concat!(
                concat!(
                    $crate::shaders::wgsl!("atmosphere/storage.wgsl"),
                    "\n",
                    concat!(
                        $crate::shaders::wgsl!("atmosphere/geometry.wgsl"),
                        "\n",
                        $crate::shaders::wgsl!("atmosphere/common.wgsl")
                    )
                ),
                "\n",
                $crate::shaders::wgsl!("atmosphere/irradiance.wgsl"),
                "\n",
                $crate::shaders::wgsl!("environment_light.wgsl"),
                "\n",
                $body
            )
    };
    (@reflection_product $decode:literal) => {
        concat!(
            "\n// thrum-wgsl-source: atmosphere/products_reflection.wgsl\n",
            $crate::shaders::wgsl!(@bytes "atmosphere/products_reflection.wgsl"),
            $decode,
            $crate::shaders::wgsl!(@bytes "atmosphere/products_reflection_result.wgsl"),
            "\n// thrum-wgsl-end\n",
        )
    };
    (@environment_terms $decode:literal, $backface:literal) => {
        concat!(
            $crate::shaders::wgsl!(@bytes "synthetic/forward/environment_terms.wgsl"),
            $backface,
            $crate::shaders::wgsl!(@bytes "synthetic/forward/environment_reflection.wgsl"),
            $decode,
            $crate::shaders::wgsl!(@bytes "synthetic/forward/environment_surface.wgsl"),
        )
    };
    ("synthetic_environment.wgsl") => {
        $crate::shaders::wgsl!(@environment_surface "    let environment=decode_sky_light(encoded,aerial_frame.sun_lux.w*aerial_frame.colour_brightness.rgb*seen_brightness(aerial_frame,encoded.rgb/SKY_LUT_GAIN));\n")
    };
    (@environment_surface $decode:literal) => {
        concat!(
            "\n// thrum-wgsl-source: synthetic_environment.wgsl\n",
            $crate::shaders::wgsl!(@bytes "synthetic_environment.wgsl"),
            $crate::shaders::wgsl!(@environment_terms $decode, "    if nov<=0.0 || far_field.x>1e30 { return vec3(0.0); }\n"),
            "    return ",
            $crate::shaders::wgsl!(@unoccluded_environment),
            ";\n}\n",
            "\n// thrum-wgsl-end\n",
        )
    };
    (@unoccluded_environment) => { "diffuse+ao*environment*ess" };
    (@ambient_environment) => {
        $crate::shaders::wgsl!(@ambient_environment_terms "    let environment=decode_sky_light(encoded,aerial_frame.sun_lux.w*aerial_frame.colour_brightness.rgb*seen_brightness(aerial_frame,encoded.rgb/SKY_LUT_GAIN));\n")
    };
    (@ambient_environment_terms $decode:literal) => {
        concat!(
            $crate::shaders::wgsl!(@bytes "synthetic/raytrace/ambient_environment_entry.wgsl"),
            $crate::shaders::wgsl!(@environment_terms $decode, "    if nov<=0.0 || far_field.x>1e30 { return AmbientResponse(vec3(0.0), vec3(0.0)); }\n"),
            "\n    let unoccluded = ",
            $crate::shaders::wgsl!(@unoccluded_environment),
            ";\n",
            $crate::shaders::wgsl!(@bytes "synthetic/raytrace/ambient_environment_result.wgsl"),
        )
    };
    ("synthetic/air_shadow.wgsl") => {
        concat!(
            include_str!(concat!(env!("OUT_DIR"), "/air_shadow.wgsl")),
            $crate::shaders::wgsl!("records/shadow_cascades.wgsl"),
            $crate::shaders::wgsl!(@file "synthetic/air_shadow.wgsl"),
        )
    };
    ("synthetic/cluster.wgsl") => {
        concat!(
            include_str!(concat!(env!("OUT_DIR"), "/cluster.wgsl")),
            $crate::shaders::wgsl!(@file "records/cluster_head.wgsl"),
            $crate::shaders::wgsl!(@file "synthetic/cluster.wgsl"),
        )
    };
    ("synthetic/exposure.wgsl") => {
        $crate::shaders::wgsl!(@exposure_body "                ev = clamp(raw_ev, parameters.z, parameters.w);\n                inverse = CAMERA_EXPOSURE_NORMALIZATION * exp2(ev);\n                flags = 0u;\n")
    };
    (@exposure_body $resolve:literal) => {
        concat!(
            $crate::shaders::wgsl!(@lighting_constants),
            include_str!(concat!(env!("OUT_DIR"), "/exposure_modes.wgsl")),
            $crate::shaders::wgsl!(@file "records/serials.wgsl"),
            $crate::shaders::wgsl!(@file "records/exposure.wgsl"),
            $crate::shaders::wgsl!(@file "synthetic/exposure_light.wgsl"),
            "\n// thrum-wgsl-source: synthetic/exposure.wgsl\n",
            $crate::shaders::wgsl!(@bytes "synthetic/exposure.wgsl"),
            $resolve,
            $crate::shaders::wgsl!(@bytes "synthetic/exposure_result.wgsl"),
            "\n// thrum-wgsl-end\n",
        )
    };
    ("synthetic/history_gpu.wgsl") => {
        concat!(
            include_str!(concat!(env!("OUT_DIR"), "/history.wgsl")),
            $crate::shaders::wgsl!(@file "records/instance.wgsl"),
            $crate::shaders::wgsl!(@file "records/history.wgsl"),
            $crate::shaders::wgsl!(@file "records/serials.wgsl"),
            $crate::shaders::wgsl!(@file "records/presented_instance.wgsl"),
            $crate::shaders::wgsl!(@file "synthetic/history_gpu.wgsl"),
        )
    };
    ("synthetic/raytrace/view.wgsl") => {
        concat!(
            $crate::shaders::wgsl!(@file "synthetic/raytrace/view.wgsl"),
            $crate::shaders::wgsl!(@file "records/view_aux.wgsl"),
        )
    };
    ("synthetic/reference.wgsl") => {
        concat!(
            include_str!(concat!(env!("OUT_DIR"), "/reconstruction.wgsl")),
            $crate::shaders::wgsl!(@file "records/reconstruction.wgsl"),
            $crate::shaders::wgsl!(@file "synthetic/reference.wgsl"),
        )
    };
    ("synthetic/shadow.wgsl") => {
        concat!(
            $crate::shaders::wgsl!(@file "records/shadow_view.wgsl"),
            $crate::shaders::wgsl!(@file "records/instance.wgsl"),
            $crate::shaders::wgsl!(@file "records/serials.wgsl"),
            $crate::shaders::wgsl!(@file "records/presented_instance.wgsl"),
            $crate::shaders::wgsl!(@file "records/mesh_vertex.wgsl"),
            $crate::shaders::wgsl!(@file "synthetic/shadow.wgsl"),
        )
    };
    ("synthetic/lamp_shadows/casters.wgsl") => {
        concat!(
            $crate::shaders::wgsl!(@file "records/shadow_view.wgsl"),
            $crate::shaders::wgsl!(@file "records/instance.wgsl"),
            $crate::shaders::wgsl!(@file "records/serials.wgsl"),
            $crate::shaders::wgsl!(@file "records/presented_instance.wgsl"),
            $crate::shaders::wgsl!(@file "records/mesh_vertex.wgsl"),
            $crate::shaders::wgsl!(@file "synthetic/lamp_shadows/casters.wgsl"),
        )
    };
    ("synthetic/stars.wgsl") => {
        concat!(
            $crate::shaders::wgsl!(@lighting_constants),
            $crate::shaders::wgsl!(@file "records/observer.wgsl"),
            $crate::shaders::wgsl!(@file "records/exposure.wgsl"),
            $crate::shaders::wgsl!(@file "synthetic/stars.wgsl"),
        )
    };
    ("synthetic/taau.wgsl") => {
        $crate::shaders::wgsl!(@reconstruction "false")
    };
    (@reconstruction $volume:literal) => {
        concat!(
            "const VOLUME_RECONSTRUCTION: bool = ", $volume, ";\n",
            $crate::shaders::wgsl!(@lighting_constants),
            include_str!(concat!(env!("OUT_DIR"), "/reconstruction.wgsl")),
            $crate::shaders::wgsl!(@file "records/reconstruction.wgsl"),
            $crate::shaders::wgsl!(@file "records/exposure.wgsl"),
            $crate::shaders::wgsl!(@file "synthetic/taau/skyline.wgsl"),
            $crate::shaders::wgsl!(@file "synthetic/taau.wgsl"),
        )
    };
    ("synthetic/temporal.wgsl") => {
        concat!(
            $crate::shaders::wgsl!(@file "records/exposure.wgsl"),
            $crate::shaders::wgsl!(@file "synthetic/temporal.wgsl"),
        )
    };
    ("synthetic_aerial.wgsl") => {
        $crate::shaders::wgsl!(@aerial_sample_and_decode "synthetic_aerial_decode.wgsl")
    };
    (@aerial_sample_and_decode $decode:literal) => {
        concat!(
            $crate::shaders::wgsl!(@file "records/observer.wgsl"),
            "\n// thrum-wgsl-source: synthetic_aerial.wgsl\n",
            $crate::shaders::wgsl!(@bytes "synthetic_aerial.wgsl"),
            $crate::shaders::wgsl!(@bytes "synthetic_aerial_sample.wgsl"),
            $crate::shaders::wgsl!(@bytes "atmosphere/aerial_beyond.wgsl"),
            $crate::shaders::wgsl!(@bytes $decode),
            "\n// thrum-wgsl-end\n",
        )
    };
    ("synthetic_display.wgsl") => {
        concat!(
            $crate::shaders::wgsl!(@lighting_constants),
            include_str!(concat!(env!("OUT_DIR"), "/display_selectors.wgsl")),
            $crate::shaders::wgsl!(@file "records/exposure.wgsl"),
            $crate::shaders::wgsl!(@file "synthetic_display.wgsl"),
        )
    };
    ("visibility.wgsl") => {
        concat!(
            include_str!(concat!(env!("OUT_DIR"), "/visibility.wgsl")),
            $crate::shaders::wgsl!(@file "records/view.wgsl"),
            $crate::shaders::wgsl!(@file "records/instance.wgsl"),
            $crate::shaders::wgsl!(@file "records/serials.wgsl"),
            $crate::shaders::wgsl!(@file "records/presented_instance.wgsl"),
            $crate::shaders::wgsl!(@file "visibility.wgsl"),
        )
    };
    ("visibility/casters.wgsl") => {
        concat!(
            $crate::shaders::wgsl!(@file "records/shadow_view.wgsl"),
            $crate::shaders::wgsl!(@file "visibility/casters.wgsl"),
        )
    };
    ($path:literal) => {
        $crate::shaders::wgsl!(@file $path)
    };
    (@file $path:literal) => {
        concat!("\n// thrum-wgsl-source: ", $path, "\n", include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/", $path)), "\n// thrum-wgsl-end\n")
    };
    (@bytes $path:literal) => {
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/", $path))
    };
}
pub(crate) use wgsl;

#[derive(Clone, Copy)]
pub(crate) enum CloudVariant {
    Absent,
    Sampled,
    Gpu,
    SampledGround,
    GpuGround,
}

impl CloudVariant {
    pub(crate) fn from_provider(provider: Option<&crate::atmosphere::SunOpticalDepth>) -> Self {
        match provider {
            Some(field) if field.has_ground_band() => {
                if field.gpu_written() {
                    Self::GpuGround
                } else {
                    Self::SampledGround
                }
            }
            Some(field) if field.gpu_written() => Self::Gpu,
            Some(_) => Self::Sampled,
            None => Self::Absent,
        }
    }

    pub(crate) fn present(self) -> bool {
        !matches!(self, Self::Absent)
    }

    pub(crate) fn gpu(self) -> bool {
        matches!(self, Self::Gpu | Self::GpuGround)
    }
    pub(crate) fn ground(self) -> bool {
        matches!(self, Self::SampledGround | Self::GpuGround)
    }

    /// The same field without its Ground band.
    pub(crate) fn without_ground(self) -> Self {
        match self {
            Self::SampledGround => Self::Sampled,
            Self::GpuGround => Self::Gpu,
            other => other,
        }
    }

    pub(crate) fn sampling_source(self) -> String {
        self.sampling_source_for(1, "aerial_frame")
    }

    pub(crate) fn sampling_source_for(self, group: u32, atmosphere: &str) -> String {
        self.source_with(group, atmosphere, "uniform")
    }

    /// The light step's own source, which may lend the band's mapping.
    pub(crate) fn forward_source(
        self,
        charts: crate::atmosphere::overlay::ChartBindings,
    ) -> String {
        let mapping = charts.space(crate::light_group::GROUND_BAND_MAPPING);
        self.source_with(1, "aerial_frame", mapping)
    }

    fn source_with(self, group: u32, atmosphere: &str, mapping_space: &str) -> String {
        let (plane, mapping) = if self.gpu() {
            (
                crate::atmosphere::GPU_CLOUD_PLANE_SHADER_SOURCE,
                "GpuSunMapping",
            )
        } else {
            (wgsl!("atmosphere/cloud.wgsl"), "CloudField")
        };
        let mut source = format!(
            "@group({group}) @binding(13) var cloud_optical_depth: texture_2d<f32>;
             @group({group}) @binding(14) var<uniform> cloud_field: {mapping};
"
        );
        if !self.gpu() {
            use std::fmt::Write as _;
            writeln!(
                source,
                "fn cloud_sun_direction() -> vec3<f32> {{ return {atmosphere}.sun_lux.xyz; }}"
            )
            .expect("write cloud source");
        }
        source.push_str(plane);
        if self.ground() {
            use std::fmt::Write as _;
            writeln!(
                source,
                "@group({group}) @binding(22) var ground_band: texture_3d<f32>;
                 @group({group}) @binding(23) var<{mapping_space}> ground_band_mapping: GroundBandMapping;"
            )
            .expect("write ground-band source");
            source.push_str(wgsl!("atmosphere/ground_band.wgsl"));
        } else {
            source.push_str(wgsl!("atmosphere/cloud_factor.wgsl"));
        }
        source
    }
}

#[derive(Clone, Copy)]
pub(crate) enum AtmosphereVariant {
    Absent,
    Clear,
    Shadowed,
    ViewVolume(crate::atmosphere::gpu::view_volume::DepthGrid),
}

impl AtmosphereVariant {
    pub(crate) fn new(present: bool, air_shadow: bool) -> Self {
        match (present, air_shadow) {
            (false, _) => Self::Absent,
            (true, false) => Self::Clear,
            (true, true) => Self::Shadowed,
        }
    }

    pub(crate) fn present(self) -> bool {
        !matches!(self, Self::Absent)
    }

    pub(crate) fn air_shadow(self) -> bool {
        matches!(self, Self::Shadowed)
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "shader variant flags mirror independent pipeline features"
)]
#[derive(Clone, Copy)]
pub(crate) struct SceneVariant {
    pub(crate) lighting: crate::atmosphere::overlay::Lighting,
    pub(crate) charts: crate::atmosphere::overlay::ChartBindings,
    pub(crate) atmosphere: AtmosphereVariant,
    pub(crate) cloud: CloudVariant,
    pub(crate) wetness: Option<&'static str>,
    pub(crate) sun_path: Option<&'static str>,
    pub(crate) shadows: SunShadows,
    pub(crate) mapped_sun: crate::synthetic::scene_source::MappedSunFilter,
    pub(crate) sun: SunShadowMethod,
    pub(crate) lamps: Option<LampShadowMethod>,
    pub(crate) soft_sun: bool,
    pub(crate) occlusion: Option<crate::capabilities::AmbientOcclusionMethod>,
    /// LIGHTING's screen-space bounce, read by the light step.
    pub(crate) bounce: bool,
    /// LIGHTING's probe volume, replacing the environment's diffuse product in the light step.
    pub(crate) probes: bool,
    /// LIGHTING's thin translucent closure, composed only when a prepared material selects it.
    pub(crate) translucent: bool,
    /// LIGHTING's screen-space reflections, marched inside the forward light step.
    pub(crate) reflections: bool,
    /// Surfaces made by rule, asked for before the light step.
    pub(crate) laid: bool,
}

impl SceneVariant {
    /// A composed forward source with its surfaces made by rule, where this variant has them, for the
    /// picture or a view beside it.
    pub(crate) fn laid(self, source: String, beside: bool) -> String {
        if self.laid {
            crate::synthetic::laid::compose(&source, beside)
        } else {
            source
        }
    }

    /// The text that contributions are composed from. They bring their own materials, so it holds none
    /// of the surfaces made by rule.
    pub(crate) fn contributed(self, shader: fn(Self) -> Shader, own: String) -> String {
        if self.laid {
            shader(Self {
                laid: false,
                ..self
            })
            .source()
            .into_owned()
        } else {
            own
        }
    }
}

/// The answer for a 3D shader in a program that holds the 2D ones alone.
#[cold]
fn left_out() -> Cow<'static, str> {
    unreachable!("a program for 2D scenes asked for a 3D shader")
}

/// While this is held, a debug build refuses a shader that the thread compiles and that
/// [`Shader::draws_2d`] does not name, because an exported 2D game would not hold it.
pub(crate) struct For2d(bool);

thread_local! {
    static FOR_2D: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl For2d {
    pub(crate) fn begin() -> Self {
        let outer = FOR_2D.get();
        FOR_2D.set(true);
        Self(outer)
    }
}

impl Drop for For2d {
    fn drop(&mut self) {
        FOR_2D.set(self.0);
    }
}

impl Shader {
    /// Whether 2D scenes are drawn with it, so that a program for them alone holds it.
    const fn draws_2d(self) -> bool {
        matches!(
            self,
            Self::Present
                | Self::DisplayReferred
                | Self::CopyMarker
                | Self::Sprite
                | Self::SpriteInterface
                | Self::SpriteLit
                | Self::SpriteLights
        )
    }
}

macro_rules! shader_catalog {
    ($($name:ident => $source:expr;)*) => {
        #[derive(Clone, Copy)]
        pub(crate) enum Shader {
            $($name,)*
            Scene(SceneVariant),
            SecondaryScene(SceneVariant),
            ViewVolume(bool, CloudVariant, Option<crate::atmosphere::gpu::view_volume::DepthGrid>, u32),
            AtmosphereOverlayDiffuse(bool, CloudVariant),
            AtmosphereChartOverlay(bool, CloudVariant),
            GroundBandExposure(CloudVariant),
            WorldLightExposure(CloudVariant),
        }

        impl Shader {
            pub(crate) fn source(self) -> Cow<'static, str> {
                debug_assert!(
                    !FOR_2D.get() || self.draws_2d(),
                    "a 2D scene is drawn with a shader that Shader::draws_2d does not name"
                );
                match self {
                    $(Self::$name => {
                        const HELD: bool = !cfg!(thrum_flat) || Shader::$name.draws_2d();
                        if HELD { ($source).into() } else { left_out() }
                    })*
                    #[cfg(thrum_flat)]
                    _ => left_out(),
                    #[cfg(not(thrum_flat))]
                    Self::GroundBandExposure(variant) => crate::synthetic::exposure::ground_band_source(variant).into(),
                    #[cfg(not(thrum_flat))]
                    Self::WorldLightExposure(variant) => crate::synthetic::exposure::world_light_source(variant).into(),
                    #[cfg(not(thrum_flat))]
                    Self::Scene(variant) => crate::synthetic::scene_source::main_source(variant).into(),
                    #[cfg(not(thrum_flat))]
                    Self::ViewVolume(cascades, cloud, medium, near) => crate::atmosphere::gpu::view_volume::source(cascades, cloud, medium, near).into(),
                    #[cfg(not(thrum_flat))]
                    Self::AtmosphereChartOverlay(haze, cloud) => crate::atmosphere::overlay::chart_overlay_source(haze, cloud).into(),
                    #[cfg(not(thrum_flat))]
                    Self::AtmosphereOverlayDiffuse(haze, cloud) => crate::atmosphere::overlay::diffuse_source(haze, cloud).into(),
                    #[cfg(not(thrum_flat))]
                    Self::SecondaryScene(variant) => crate::synthetic::secondary::composed_source(variant).into(),
                }
            }
        }

        fn fixed_shaders() -> impl Iterator<Item = (&'static str, Shader)> {
            [$(stringify!($name),)*].into_iter().zip([$(Shader::$name,)*])
        }
    };
}

shader_catalog! {
    Present => wgsl!("present.wgsl");
    Between => wgsl!("between.wgsl");
    Sprite => format!(
        "const SPRITE_MAX_MIP: f32 = {}.0;\nconst SPRITE_GUTTER: f32 = {}.0;\nconst SPRITE_PIXEL: u32 = {}u;\nconst SPRITE_DISC: u32 = {}u;\nconst SPRITE_BOX: u32 = {}u;\nconst SPRITE_PLATE: u32 = {}u;\nconst SPRITE_GLYPH: u32 = {}u;\nconst SPRITE_PIXEL_FILTER_RADIUS: f32 = {:?};\n{}{}",
        crate::sprite::SHEET_MAX_MIP,
        crate::sprite::SHEET_GUTTER,
        crate::sprite::SpriteSampling::Pixel as u32,
        crate::sprite::SPRITE_DISC_KIND,
        crate::sprite::SPRITE_BOX_KIND,
        crate::sprite::SPRITE_PLATE_KIND,
        crate::sprite::SPRITE_GLYPH_KIND,
        crate::sprite::PIXEL_FILTER_RADIUS,
        wgsl!("sprite/view.wgsl"),
        wgsl!("sprite/pass.wgsl")
    );
    SpriteInterface => format!("{}{}", Shader::Sprite.source(), wgsl!("sprite/interface.wgsl"));
    SpriteLit => format!("{}{}", Shader::Sprite.source(), wgsl!("sprite/lit.wgsl"));
    SpriteLights => format!("{}{}", wgsl!("sprite/view.wgsl"), wgsl!("sprite/light.wgsl"));
    Exposure => crate::synthetic::exposure::SHADER;
    Temporal => wgsl!("synthetic/temporal.wgsl");
    History => wgsl!("synthetic/history_gpu.wgsl");
    NativeWitness => wgsl!("synthetic/native_witness.wgsl");
    Shadow => wgsl!("synthetic/shadow.wgsl");
    ClusterProbe => format!(
        "const CLUSTER_PROBE_WORKGROUP: u32 = {}u;\n{}",
        CLUSTER_PROBE_WORKGROUP,
        wgsl!("synthetic/cluster_probe.wgsl")
    );
    PickDepth => wgsl!("synthetic/pick_depth.wgsl");
    Cluster => wgsl!("synthetic/cluster.wgsl");
    RayBuild => wgsl!("synthetic/raytrace/build_probe.wgsl");
    RayView => wgsl!("synthetic/raytrace/view.wgsl");
    RayReflectionView => format!(
        "{}\n{}\n{}\n{}\n{}",
        crate::synthetic::HitRadianceProducts::SHADER_ENABLE,
        wgsl!("records/view_aux.wgsl"),
        crate::atmosphere::products::library(false),
        crate::synthetic::HitRadianceProducts::shader_source_for(1, false),
        wgsl!("synthetic/raytrace/view_reflection.wgsl"),
    );
    LampMaps => format!(
        "{}\n{}\n{}\n{}\n{}",
        crate::synthetic::HitRadianceProducts::SHADER_ENABLE,
        wgsl!("synthetic/lamp_shadows/body.wgsl"),
        wgsl!("synthetic/lamp_shadows/map.wgsl"),
        wgsl!("synthetic/lamp_shadows/faces.wgsl"),
        wgsl!("synthetic/lamp_shadows/trace.wgsl"),
    );
    LampCasters => format!(
        "const LAMP_CASTER_BITS: u32 = {bits}u;\nconst LAMP_CASTER_SLOT: u32 = {slot}u;\n{}\n{}\n{}",
        wgsl!("synthetic/lamp_shadows/body.wgsl"),
        wgsl!("synthetic/lamp_shadows/map.wgsl"),
        wgsl!("synthetic/lamp_shadows/casters.wgsl"),
        bits = crate::synthetic::LAMP_CASTER_BITS,
        slot = (1_u32 << crate::synthetic::LAMP_CASTER_BITS) - 1,
    );
    LampFold => concat!(
        wgsl!("synthetic/lamp_shadows/map.wgsl"),
        wgsl!("synthetic/lamp_shadows/faces.wgsl"),
        wgsl!("synthetic/lamp_shadows/fold.wgsl"),
    );
    SoftSun => crate::synthetic::soft_sun_shader();
    CombinedVisibility => crate::synthetic::combined_visibility_shader();
    AmbientVisibility => crate::synthetic::ambient_visibility_shader();
    ScreenOcclusion => concat!(
        wgsl!("synthetic/raytrace/ambient_common.wgsl"),
        wgsl!("synthetic/screen_occlusion.wgsl"),
        "fn sample_contact(position: vec2<f32>, normal: vec3<f32>, delta: vec3<f32>, falloff: f32, cosine: f32, sectors: u32) {}
         fn store_contact(texel: vec2<i32>, visibility: f32) { textureStore(gathered_out, texel, vec4(0.0, 0.0, 0.0, visibility)); }",
    );
    ScreenBounce => concat!(
        wgsl!("synthetic/raytrace/ambient_common.wgsl"),
        wgsl!("synthetic/screen_occlusion.wgsl"),
        wgsl!("synthetic/screen_bounce.wgsl"),
    );
    CameraBloom => concat!(
        wgsl!("synthetic/camera_bloom/source.wgsl"),
        wgsl!("synthetic/camera_bloom.wgsl"),
    );
    CameraEye => concat!(
        wgsl!(@lighting_constants),
        include_str!(concat!(env!("OUT_DIR"), "/exposure_modes.wgsl")),
        wgsl!("records/exposure.wgsl"),
        wgsl!("synthetic/exposure_light.wgsl"),
        wgsl!("synthetic/camera_eye.wgsl")
    );
    ScreenReflectionCopy => concat!(
        wgsl!("synthetic/screen_reflection/kept.wgsl"),
        wgsl!("synthetic/screen_reflection/copy.wgsl"),
    );
    CopyMarker => wgsl!("synthetic/readback/copy_marker.wgsl");
    Visibility => visibility_source();
    Pyramid => concat!(
        include_str!(concat!(env!("OUT_DIR"), "/pyramid.wgsl")),
        wgsl!("visibility/pyramid.wgsl")
    );
    Casters => casters_source();
    SecondaryVisibility => secondary_visibility_source();
    AirShadow => concat!(
                    wgsl!("directional_light.wgsl"),
                    "\n",
                    wgsl!("synthetic/air_shadow.wgsl")
                );
    Reconstruction => wgsl!("synthetic/taau.wgsl");
    VolumeReconstruction => wgsl!(@reconstruction "true");
    Reference => wgsl!("synthetic/reference.wgsl");
    DisplayReferred => crate::synthetic::display::DISPLAY_REFERRED_SHADER;
    Display => crate::synthetic::display::SHADER;
    DisplayGlow => crate::synthetic::display::GLOW_SHADER;
    DisplayPattern => wgsl!("synthetic/display/capture_pattern.wgsl");
    Stars => crate::synthetic::stars::shader_source();
    VolumeStars => format!(
        "{}\n{}",
        crate::synthetic::stars::shader_source(),
        wgsl!("synthetic/stars_volume.wgsl")
    );
    EnvironmentProducts => crate::atmosphere::products::library(false);
    EnvironmentProductsFar => crate::atmosphere::products::library(true);
    AtmosphereLuts => crate::atmosphere::gpu::lut_source();
    AtmosphereAerosolLuts => crate::atmosphere::gpu::aerosol::lut_source();
    AtmosphereAerosolAerial => crate::atmosphere::gpu::aerosol::aerial_chart_source();
    AtmosphereVolumeSky => concat!(
        wgsl!("atmosphere/storage.wgsl"),
        wgsl!("atmosphere/geometry.wgsl"),
        wgsl!("atmosphere/common.wgsl"),
        wgsl!("atmosphere/volume_sky.wgsl"),
        "\nfn terminal_diffuse(uv: vec2<f32>) -> f32 { return 0.0; }"
    );
    AtmosphereMediumSky => concat!(
        wgsl!("atmosphere/storage.wgsl"),
        wgsl!("atmosphere/geometry.wgsl"),
        wgsl!("atmosphere/common.wgsl"),
        wgsl!("atmosphere/volume_sky.wgsl"),
        wgsl!("atmosphere/volume_sky_diffuse.wgsl")
    );
    AtmosphereDiffuse => wgsl!(@diffuse_producer concat!(
        "\n// thrum-wgsl-source: atmosphere/diffuse.wgsl\n",
        wgsl!(@bytes "atmosphere/diffuse.wgsl"),
        wgsl!(@bytes "atmosphere/diffuse_nodes.wgsl"),
        wgsl!(@bytes "atmosphere/diffuse_integrate.wgsl"),
        "\n// thrum-wgsl-end\n",
    ));
    AtmosphereAerial => crate::atmosphere::spectrum::EARTH
                .shader(concat!(
                    wgsl!("atmosphere/storage.wgsl"),
                    "\n",
                    wgsl!("atmosphere/geometry.wgsl"),
                    "\n",
                    wgsl!("atmosphere/common.wgsl"),
                    "\n",
                    wgsl!("atmosphere/transport.wgsl"),
                    "\n",
                    wgsl!("atmosphere/night.wgsl"),
                    "\n",
                    wgsl!("atmosphere/aerial.wgsl")
                ));
    AtmosphereSky => concat!(
                concat!(
                    wgsl!("atmosphere/storage.wgsl"),
                    "\n",
                    concat!(
                        wgsl!("atmosphere/geometry.wgsl"),
                        "\n",
                        wgsl!("atmosphere/common.wgsl")
                    )
                ),
                "\n",
                wgsl!("atmosphere/sky.wgsl")
            );
    AtmosphereReflection => crate::atmosphere::reflection::cube_source();
    AtmosphereOverlayReflection => crate::atmosphere::overlay::reflection_source();
    AtmosphereGovernedReflection => crate::atmosphere::reflection::governed_cube_source();
    AtmosphereReflectionChain => crate::atmosphere::reflection::chain::build_source(false);
    AtmosphereOverlayReflectionChain => crate::atmosphere::reflection::chain::build_source(true);
    AtmosphereReflectionFilter => crate::atmosphere::reflection::chain::filter_source(false);
    AtmosphereOverlayReflectionFilter => crate::atmosphere::reflection::chain::filter_source(true);
    AtmosphereDfg => crate::atmosphere::reflection::dfg_source();
    ProbeVolumeGenerate => crate::synthetic::probe_volume::step_wgsl(&[
        wgsl!("synthetic/raytrace/batch_records.wgsl"),
        wgsl!("synthetic/probe_volume/grid.wgsl"),
        wgsl!("synthetic/probe_volume/generate.wgsl"),
    ]);
    ProbeRays => probe_rays(RayProvider::Hardware);
    ProbeRaysInCompute => probe_rays(RayProvider::Compute);
    ProbeVolumeBlend => crate::synthetic::probe_volume::step_wgsl(&[
        wgsl!("synthetic/raytrace/batch_records.wgsl"),
        wgsl!("synthetic/probe_volume/atlas.wgsl"),
        wgsl!("synthetic/probe_volume/grid.wgsl"),
        wgsl!("synthetic/probe_volume/blend.wgsl"),
    ]);
    ProbeVolumeWrite => crate::synthetic::probe_volume::step_wgsl(&[
        wgsl!("synthetic/probe_volume/write.wgsl"),
    ]);
    LaidGrain => crate::synthetic::laid::grain_source();
    LaidGrainHalving => wgsl!("synthetic/laid/halve.wgsl");
}

impl Shader {
    pub(crate) fn compile(
        self,
        device: &impl ShaderDevice,
        label: &str,
    ) -> PipelineInput<wgpu::ShaderModule> {
        compile(device, label, self.source())
    }

    pub(crate) fn compile_with_source(
        self,
        device: &impl ShaderDevice,
        label: &str,
        inject_failure: bool,
    ) -> (String, PipelineInput<wgpu::ShaderModule>) {
        let source = self.source().into_owned();
        let module = compile(
            device,
            label,
            if inject_failure {
                "intentionally invalid WGSL".into()
            } else {
                source.as_str().into()
            },
        );
        (source, module)
    }
}

pub(crate) trait ShaderDevice {
    fn create_wgsl_module(
        &self,
        desc: wgpu::ShaderModuleDescriptor<'_>,
    ) -> PipelineInput<wgpu::ShaderModule>;
}

impl ShaderDevice for wgpu::Device {
    fn create_wgsl_module(
        &self,
        desc: wgpu::ShaderModuleDescriptor<'_>,
    ) -> PipelineInput<wgpu::ShaderModule> {
        PipelineInput::raw(self.create_shader_module(desc))
    }
}

impl ShaderDevice for crate::runtime::DeviceSite {
    fn create_wgsl_module(
        &self,
        desc: wgpu::ShaderModuleDescriptor<'_>,
    ) -> PipelineInput<wgpu::ShaderModule> {
        self.create_shader_module(desc)
    }
}

fn compile(
    device: &impl ShaderDevice,
    label: &str,
    source: Cow<'_, str>,
) -> PipelineInput<wgpu::ShaderModule> {
    device.create_wgsl_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source),
    })
}

/// Compile the display text that a lens lends.
pub(crate) fn compile_lens(
    device: &impl ShaderDevice,
    label: &str,
    source: &str,
) -> PipelineInput<wgpu::ShaderModule> {
    compile(device, label, source.into())
}

pub(crate) fn compile_sprite_hook(
    device: &impl ShaderDevice,
    label: &str,
    hook: &crate::sprite::SpriteShader,
    lit: bool,
) -> PipelineInput<wgpu::ShaderModule> {
    if lit {
        compile(device, label, hook.lit_source().into())
    } else {
        compile(device, label, hook.source().into())
    }
}

pub(crate) fn compile_ray_reflection_view(
    device: &impl ShaderDevice,
    environment_source: &str,
    hit_radiance_source: &str,
) -> PipelineInput<wgpu::ShaderModule> {
    let source = format!(
        "{}\n{}\n{}\n{}\n{}",
        crate::synthetic::HitRadianceProducts::SHADER_ENABLE,
        wgsl!("records/view_aux.wgsl"),
        environment_source,
        hit_radiance_source,
        wgsl!("synthetic/raytrace/view_reflection.wgsl"),
    );
    compile(device, "traced reflection view", source.into())
}

fn ray_batch_source(
    provider: RayProvider,
    environment_source: &str,
    hit_radiance_source: &str,
) -> String {
    format!(
        "{}\n{}\n{}\n{}\n{}",
        match provider {
            RayProvider::Hardware => crate::synthetic::HitRadianceProducts::SHADER_ENABLE,
            RayProvider::Compute => "",
        },
        environment_source,
        hit_radiance_source,
        wgsl!("synthetic/raytrace/batch_records.wgsl"),
        wgsl!("synthetic/raytrace/batch.wgsl"),
    )
}

/// The probe volume's rays as `provider` traces them, in a scene without clouds.
fn probe_rays(provider: RayProvider) -> String {
    ray_batch_source(
        provider,
        &crate::atmosphere::products::library(false),
        &crate::synthetic::HitRadianceProducts::shader_source_with_indirect(
            provider,
            1,
            false,
            &crate::synthetic::probe_volume::hit_indirect_wgsl(3),
        ),
    )
}

pub(crate) fn compile_ray_batch(
    device: &impl ShaderDevice,
    provider: RayProvider,
    environment_source: &str,
    hit_radiance_source: &str,
) -> PipelineInput<wgpu::ShaderModule> {
    let source = ray_batch_source(provider, environment_source, hit_radiance_source);
    compile(device, "ray batch compute", source.into())
}

impl crate::runtime::DeviceSite {
    /// Create a shader module and remember its WGSL identity during Metal preparation.
    pub fn create_shader_module(
        &self,
        desc: wgpu::ShaderModuleDescriptor<'_>,
    ) -> PipelineInput<wgpu::ShaderModule> {
        #[cfg(live_shaders)]
        return crate::live_shaders::module(self, desc);
        #[cfg(not(live_shaders))]
        self.create_module(desc)
    }

    /// Create a shader module from exactly the given text.
    pub(crate) fn create_module(
        &self,
        desc: wgpu::ShaderModuleDescriptor<'_>,
    ) -> PipelineInput<wgpu::ShaderModule> {
        #[cfg(native_pinned_metal)]
        let preparation = self.metal_preparation();
        #[cfg(native_pinned_metal)]
        let source = preparation.and_then(|_| match &desc.source {
            wgpu::ShaderSource::Wgsl(source) => Some(blake3::hash(source.as_bytes())),
            _ => None,
        });
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let shader = self.create_metal_module(desc);
        #[cfg(target_arch = "wasm32")]
        let shader = wgpu::Device::create_shader_module(self, for_browser(desc));
        #[cfg(not(any(target_os = "macos", target_os = "ios", target_arch = "wasm32")))]
        let shader = wgpu::Device::create_shader_module(self, desc);
        #[cfg(native_pinned_metal)]
        if let (Some(preparation), Some(source)) = (preparation, source) {
            return preparation.shader(shader, source);
        }
        PipelineInput::raw(shader)
    }

    /// Create a shader module from the text as it is written, whose lines a refusal can name.
    #[cfg(live_shaders)]
    pub(crate) fn written_module(
        &self,
        desc: wgpu::ShaderModuleDescriptor<'_>,
    ) -> wgpu::ShaderModule {
        wgpu::Device::create_shader_module(self, desc)
    }

    /// Leave out what a shader does not need on Metal: the sample mask that keeps the edges of an
    /// opaque entry's triangles, which hides nothing behind it, and a count in loops that end anyway.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[expect(
        unsafe_code,
        reason = "wgpu takes a shader without its loop counts only on the caller's word"
    )]
    fn create_metal_module(&self, desc: wgpu::ShaderModuleDescriptor<'_>) -> wgpu::ShaderModule {
        let wgpu::ShaderSource::Wgsl(source) = &desc.source else {
            return wgpu::Device::create_shader_module(self, desc);
        };
        // What doesn't parse is refused below, in its own words.
        let Ok(mut module) = wgpu::naga::front::wgsl::parse_str(source) else {
            return wgpu::Device::create_shader_module(self, desc);
        };
        let mut checks = wgpu::ShaderRuntimeChecks::checked();
        checks.force_loop_bounding = !counted_loops::all_end(&module);
        let barycentrics = self
            .features()
            .contains(wgpu::Features::SHADER_BARYCENTRICS);
        let desc = if barycentrics && covered_edges::without_masks(&mut module) {
            wgpu::ShaderModuleDescriptor {
                label: desc.label,
                source: wgpu::ShaderSource::Naga(Cow::Owned(module)),
            }
        } else {
            desc
        };
        // SAFETY: Every check stays but the one that ends endless loops, and each loop here counts to a
        // bound or follows a ray query to its end.
        unsafe { self.create_shader_module_trusted(desc, checks) }
    }
}

/// A browser refuses a slope that it cannot prove every pixel of a quad to ask for. The shaders whose quads
/// share work (`forward/quad.wgsl`) say themselves which pixels come by, so there it need not.
#[cfg(any(target_arch = "wasm32", test))]
fn for_browser(mut desc: wgpu::ShaderModuleDescriptor<'_>) -> wgpu::ShaderModuleDescriptor<'_> {
    if let wgpu::ShaderSource::Wgsl(source) = &mut desc.source
        && source.contains("fn quad_sum(")
    {
        // On the first line, which keeps the numbers of the others.
        *source = format!("diagnostic(off, derivative_uniformity); {source}").into();
    }
    desc
}

/// Create a native module from the stage record and Metal library from the local cook.
///
/// # Safety
/// The recipe must admit passthrough, and the caller must verify the library belongs to the
/// same shader and pipeline layout as the checked WGSL catalog entry.
#[cfg(native_pinned_metal)]
#[expect(
    unsafe_code,
    reason = "wgpu requires the caller to establish native shader provenance"
)]
pub(crate) unsafe fn compile_metal_library(
    device: &wgpu::Device,
    desc: wgpu::ShaderModuleDescriptorPassthrough<'_>,
) -> wgpu::ShaderModule {
    // SAFETY: The caller provides the registry admission and exact build-time stage identity.
    unsafe { device.create_shader_module_passthrough(desc) }
}

fn visibility_source() -> &'static str {
    concat!(wgsl!("visibility.wgsl"), wgsl!("visibility/occlusion.wgsl"))
}

fn casters_source() -> String {
    format!(
        "{}{}",
        visibility_source(),
        wgsl!("visibility/casters.wgsl")
    )
}

fn secondary_visibility_source() -> String {
    let base = visibility_source().replace(
        "let bounds = world_bounds(slot, mesh);\n    let center = bounds.center;",
        "let bounds = world_bounds(slot, mesh);\n    if !secondary_in_view(bounds) { return false; }\n    let center = bounds.center;",
    );
    format!(
        "{base}\n{}\n{}",
        crate::contribution::SecondaryView::record_wgsl(),
        wgsl!("visibility/secondary.wgsl")
    )
}

/// Composed renderer WGSL for ABI reflection tooling.
#[doc(hidden)]
pub fn composed_sources() -> Vec<(&'static str, Cow<'static, str>)> {
    let composed = recipes().into_iter();
    composed.map(|(name, recipe)| (name, recipe())).collect()
}

/// The first of [`composed_sources`] with this name, and none of the others.
///
/// # Panics
/// Fails when no source has the name.
#[doc(hidden)]
pub fn composed_source(wanted: &str) -> Cow<'static, str> {
    let found = recipes().into_iter().find(|(name, _)| *name == wanted);
    found.expect("a composed source of that name").1()
}

type Recipe = Box<dyn FnOnce() -> Cow<'static, str>>;

fn recipes() -> Vec<(&'static str, Recipe)> {
    fn of(shader: Shader) -> Recipe {
        Box::new(move || shader.source())
    }
    let mut sources: Vec<(&'static str, Recipe)> = fixed_shaders()
        .map(|(name, shader)| (name, of(shader)))
        .collect();
    sources.push((
        "SpriteHook",
        Box::new(|| {
            crate::sprite::SpriteShader::compose(
                "fn shade_sprite(sample: SpriteSample) -> vec4<f32> { return sample.color; }",
            )
            .into()
        }),
    ));
    sources.push((
        "SpriteHookLit",
        Box::new(|| {
            crate::sprite::SpriteShader::compose_lit(
                "fn shade_sprite(sample: SpriteSample) -> vec4<f32> { return sample.color; }",
            )
            .into()
        }),
    ));
    sources.push((
        "AtmosphereOverlayDiffuse",
        of(Shader::AtmosphereOverlayDiffuse(
            false,
            CloudVariant::Absent,
        )),
    ));
    for cloud in [
        CloudVariant::Absent,
        CloudVariant::Sampled,
        CloudVariant::Gpu,
        CloudVariant::SampledGround,
        CloudVariant::GpuGround,
    ] {
        sources.push((
            "AtmosphereOverlayDiffuse",
            of(Shader::AtmosphereOverlayDiffuse(true, cloud)),
        ));
        sources.push(("WorldLightExposure", of(Shader::WorldLightExposure(cloud))));
    }
    for variant in [CloudVariant::SampledGround, CloudVariant::GpuGround] {
        sources.push((
            "GroundBandExposure",
            of(Shader::GroundBandExposure(variant)),
        ));
    }
    for cascades in [false, true] {
        for cloud in [
            CloudVariant::Absent,
            CloudVariant::Sampled,
            CloudVariant::Gpu,
            CloudVariant::SampledGround,
            CloudVariant::GpuGround,
        ] {
            use crate::atmosphere::gpu::view_volume::DepthGrid;
            for medium in [
                None,
                Some(DepthGrid::Quadratic),
                Some(DepthGrid::Logarithmic),
            ] {
                sources.push((
                    "ViewVolume",
                    of(Shader::ViewVolume(
                        cascades,
                        cloud,
                        medium,
                        crate::atmosphere::gpu::view_volume::NEAR_INTERVALS,
                    )),
                ));
            }
        }
    }
    for atmosphere in [
        AtmosphereVariant::Absent,
        AtmosphereVariant::Clear,
        AtmosphereVariant::Shadowed,
        AtmosphereVariant::ViewVolume(crate::atmosphere::gpu::view_volume::DepthGrid::Quadratic),
        AtmosphereVariant::ViewVolume(crate::atmosphere::gpu::view_volume::DepthGrid::Logarithmic),
    ] {
        for cloud in [
            CloudVariant::Absent,
            CloudVariant::Sampled,
            CloudVariant::Gpu,
            CloudVariant::SampledGround,
            CloudVariant::GpuGround,
        ] {
            if !atmosphere.present() && cloud.present() {
                continue;
            }
            for shadows in [SunShadows::Disabled, SunShadows::Enabled] {
                let variant = SceneVariant {
                    lighting: crate::atmosphere::overlay::Lighting::Clear,
                    charts: crate::atmosphere::overlay::ChartBindings::for_ground(cloud.ground()),
                    atmosphere,
                    cloud,
                    wetness: None,
                    sun_path: None,
                    shadows,
                    mapped_sun: crate::synthetic::scene_source::MappedSunFilter::WideGather,
                    sun: SunShadowMethod::Maps,
                    lamps: None,
                    soft_sun: false,
                    occlusion: None,
                    bounce: false,
                    probes: false,
                    translucent: false,
                    reflections: false,
                    laid: false,
                };
                sources.push(("SecondaryScene", of(Shader::SecondaryScene(variant))));
                for sun in [SunShadowMethod::Maps, SunShadowMethod::Traced] {
                    if sun == SunShadowMethod::Traced && shadows == SunShadows::Disabled {
                        continue;
                    }
                    for lamps in [
                        None,
                        Some(LampShadowMethod::Traced),
                        Some(LampShadowMethod::Drawn),
                    ] {
                        let variant = SceneVariant {
                            sun,
                            lamps,
                            ..variant
                        };
                        for occlusion in [
                            None,
                            Some(crate::capabilities::AmbientOcclusionMethod::ScreenSpace),
                            Some(crate::capabilities::AmbientOcclusionMethod::Traced),
                        ] {
                            let variant = SceneVariant {
                                occlusion,
                                ..variant
                            };
                            sources.push(("Scene", of(Shader::Scene(variant))));
                            sources.push((
                                "Scene bounce",
                                of(Shader::Scene(SceneVariant {
                                    bounce: true,
                                    ..variant
                                })),
                            ));
                            if atmosphere.present() {
                                sources.push((
                                    "Scene probes",
                                    of(Shader::Scene(SceneVariant {
                                        bounce: true,
                                        probes: true,
                                        ..variant
                                    })),
                                ));
                            }
                            if sun == SunShadowMethod::Traced {
                                let soft = SceneVariant {
                                    soft_sun: true,
                                    ..variant
                                };
                                sources.push(("Scene soft Sun", of(Shader::Scene(soft))));
                            }
                        }
                    }
                }
            }
        }
    }
    for variant in light_variants() {
        sources.push(("Scene", of(Shader::Scene(variant))));
        sources.push(("SecondaryScene", of(Shader::SecondaryScene(variant))));
    }
    sources
}

// Exercise the provider seams without depending on the crates that implement them.
pub(crate) fn light_variants() -> [SceneVariant; 5] {
    use crate::atmosphere::overlay::Lighting;
    const PATH: &str = "fn sun_path(point: vec3<f32>, toward_sun: vec3<f32>) -> SunPathSample {
        let uv = point.xz * sun_path_mapping.window.w;
        let field = textureSampleLevel(sun_path_field, sun_path_sampler, uv, 0, 0.0);
        let level = textureLoad(sun_path_columns, vec2<i32>(0), 0).x;
        return SunPathSample(point, field.x, point.y < level);
    }";
    const WET: &str = "fn wet_material(p: vec3<f32>, n: vec3<f32>, base: vec3<f32>, roughness: f32, metalness: f32) -> vec4<f32> {
        return vec4<f32>(base, roughness * textureLoad(wetness_field, vec2<i32>(0), 0).x);
    }";
    let base = SceneVariant {
        lighting: Lighting::Clear,
        charts: crate::atmosphere::overlay::ChartBindings::Uniform,
        atmosphere: AtmosphereVariant::Shadowed,
        cloud: CloudVariant::Gpu,
        wetness: None,
        sun_path: None,
        shadows: SunShadows::Enabled,
        mapped_sun: crate::synthetic::scene_source::MappedSunFilter::WideGather,
        sun: SunShadowMethod::Maps,
        lamps: None,
        soft_sun: false,
        occlusion: None,
        bounce: false,
        probes: false,
        translucent: false,
        reflections: false,
        laid: false,
    };
    [
        SceneVariant {
            lighting: Lighting::Overlay,
            ..base
        },
        SceneVariant {
            lighting: Lighting::OverlayAndHaze,
            ..base
        },
        SceneVariant {
            sun_path: Some(PATH),
            ..base
        },
        SceneVariant {
            wetness: Some(WET),
            ..base
        },
        SceneVariant {
            lighting: Lighting::OverlayAndHaze,
            cloud: CloudVariant::GpuGround,
            charts: crate::atmosphere::overlay::ChartBindings::Storage,
            wetness: Some(WET),
            sun_path: Some(PATH),
            ..base
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::{CLUSTER_PROBE_WORKGROUP, Shader};
    use crate::shader_constants::{
        AERIAL_WORKGROUP_EDGE, ATMOSPHERE_EXTENTS, HISTORY_WORKGROUP, LUT_WORKGROUP_EDGE,
        PYRAMID_WORKGROUP_EDGE, RECONSTRUCTION_WORKGROUP_EDGE,
    };

    #[test]
    fn a_browser_is_told_only_of_shaders_whose_quads_share_work() {
        let told = |source: &'static str| {
            let desc = super::for_browser(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            match desc.source {
                wgpu::ShaderSource::Wgsl(source) => source.into_owned(),
                _ => unreachable!("it stays text"),
            }
        };
        assert_eq!(told("fn alone() {}"), "fn alone() {}");
        let quad = told(super::wgsl!("synthetic/forward/quad.wgsl"));
        assert!(quad.starts_with("diagnostic(off, derivative_uniformity); "));
        wgpu::naga::front::wgsl::parse_str(&quad).expect("a directive that a parser knows");
    }

    #[test]
    fn a_band_less_receiver_keeps_its_field_and_storage_charts() {
        use super::CloudVariant;
        use crate::atmosphere::overlay::ChartBindings;
        // A receiver that drops the Ground band still samples the same plane field.
        assert!(matches!(
            CloudVariant::GpuGround.without_ground(),
            CloudVariant::Gpu
        ));
        assert!(matches!(
            CloudVariant::SampledGround.without_ground(),
            CloudVariant::Sampled
        ));
        assert!(matches!(
            CloudVariant::Gpu.without_ground(),
            CloudVariant::Gpu
        ));
        // The forward light group under Ground weather declares its charts as storage,
        // matching the layout `preparation` builds for the same scene.
        for variant in [CloudVariant::SampledGround, CloudVariant::GpuGround] {
            let source = ChartBindings::for_ground(variant.ground()).source("", 1);
            assert!(source.contains("var<storage, read> chart_lighting"));
        }
        let source = ChartBindings::for_ground(CloudVariant::Gpu.ground()).source("", 1);
        assert!(source.contains("var<uniform> chart_lighting"));
    }

    #[test]
    fn sky_view_ray_reads_zenith_row_from_host_extent() {
        use wgpu::naga::{Expression, Literal};

        let module = wgpu::naga::front::wgsl::parse_str(&Shader::AtmosphereLuts.source())
            .expect("production sky LUT WGSL");
        let (zenith, constant) = module
            .constants
            .iter()
            .find(|(_, constant)| constant.name.as_deref() == Some("SKY_ZENITH_ROW"))
            .expect("zenith row derived from the sky LUT height");
        assert!(matches!(
            module.global_expressions[constant.init],
            Expression::Literal(Literal::U32(row)) if row == ATMOSPHERE_EXTENTS[2][1] - 1
        ));
        let (_, ray) = module
            .functions
            .iter()
            .find(|(_, function)| function.name.as_deref() == Some("sky_view_ray"))
            .expect("sky LUT ray mapping");
        assert!(
            ray.expressions
                .iter()
                .any(|(_, expression)| matches!(*expression, Expression::Constant(handle) if handle == zenith)),
            "sky_view_ray must use the derived zenith row"
        );
    }

    #[test]
    fn lighting_and_display_functions_read_generated_parameters() {
        for (shader, function, expected) in [
            (
                Shader::AtmosphereLuts,
                "medium_densities",
                &[
                    "RAYLEIGH_SCALE_HEIGHT",
                    "MIE_SCALE_HEIGHT",
                    "OZONE_CENTRE",
                    "OZONE_HALF_WIDTH",
                ][..],
            ),
            (
                Shader::AtmosphereLuts,
                "night_terminal",
                &["NIGHT_TERMINAL_MAX_ALTITUDE"][..],
            ),
            (
                Shader::AtmosphereAerial,
                "project_spectrum",
                &["REC709_LUMA"][..],
            ),
            (Shader::Display, "exposure_zone", &["REC709_LUMA"][..]),
            (Shader::Display, "srgb_encode", &["SRGB_SLOPE"][..]),
            (Shader::Exposure, "resolve", &["REC709_LUMA"][..]),
            (
                Shader::CameraEye,
                "camera_ev",
                &["INCIDENT_METER_LUX_SCALE"][..],
            ),
            (Shader::CameraEye, "key_stops", &["ADAPTED_LUX"][..]),
        ] {
            let module =
                wgpu::naga::front::wgsl::parse_str(&shader.source()).expect("production WGSL");
            let body = module
                .functions
                .iter()
                .map(|(_, body)| body)
                .chain(module.entry_points.iter().map(|entry| &entry.function))
                .find(|body| body.name.as_deref() == Some(function))
                .expect(function);
            for name in expected {
                assert!(
                    body.expressions.iter().any(|(_, expression)| {
                        matches!(*expression, wgpu::naga::Expression::Constant(handle)
                        if module.constants[handle].name.as_deref() == Some(name))
                    }),
                    "{function} must read {name}"
                );
            }
        }
    }

    #[test]
    fn composed_compute_entries_match_host_dispatch_dimensions() {
        let square = |edge| [edge, edge, 1];
        for (shader, names, workgroup) in [
            (Shader::History, &["publish"][..], [HISTORY_WORKGROUP, 1, 1]),
            (
                Shader::ClusterProbe,
                &["copy_lists"][..],
                [CLUSTER_PROBE_WORKGROUP, 1, 1],
            ),
            (
                Shader::AtmosphereAerial,
                &["aerial_main"][..],
                square(AERIAL_WORKGROUP_EDGE),
            ),
            (
                Shader::AtmosphereLuts,
                &["transmittance_main", "multiple_main", "sky_main"][..],
                square(LUT_WORKGROUP_EDGE),
            ),
            (
                Shader::Pyramid,
                &["pyramid_mip0", "pyramid_down"][..],
                square(PYRAMID_WORKGROUP_EDGE),
            ),
            (
                Shader::Reconstruction,
                &["reconstruct"][..],
                square(RECONSTRUCTION_WORKGROUP_EDGE),
            ),
            (
                Shader::VolumeReconstruction,
                &["reconstruct"][..],
                square(RECONSTRUCTION_WORKGROUP_EDGE),
            ),
            (
                Shader::Reference,
                &["accumulate"][..],
                square(RECONSTRUCTION_WORKGROUP_EDGE),
            ),
        ] {
            let module =
                wgpu::naga::front::wgsl::parse_str(&shader.source()).expect("production WGSL");
            for name in names {
                let entry = module
                    .entry_points
                    .iter()
                    .find(|entry| entry.name == *name)
                    .expect(name);
                assert_eq!(entry.workgroup_size, workgroup, "{name}");
            }
        }
    }
}
