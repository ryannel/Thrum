//! Inspect raw claims before a keyed collection or validation can hide a collision.
use crate::{
    capabilities::LampShadowMethod,
    light_group::tests::CLAIMS,
    shaders::{self, Shader},
};

type Claim = (&'static str, u32, &'static str);

fn unique(raw: &[Claim]) -> Result<(), String> {
    for (i, &(_, slot, owner)) in raw.iter().enumerate() {
        if let Some((_, _, first)) = raw[..i].iter().find(|claim| claim.1 == slot) {
            return Err(format!("group 1 slot {slot}: {first} and {owner}"));
        }
    }
    Ok(())
}

fn claim(name: &str, slot: u32) -> Claim {
    let &(key, _, owner) = CLAIMS
        .iter()
        .find(|c| c.0.eq_ignore_ascii_case(name))
        .unwrap_or_else(|| panic!("unregistered group 1 resource {name}"));
    (key, slot, owner)
}

fn check(raw: &[Claim]) {
    unique(raw).unwrap_or_else(|message| panic!("{message}"));
    for c in raw {
        assert!(
            CLAIMS.contains(c),
            "group 1 claim disagrees with table: {c:?}"
        );
    }
}

#[test]
fn collision_names_both_owners() {
    let raw = [claim("chart_lighting", 30), claim("sun_path_mapping", 30)];
    assert_eq!(
        unique(&raw).unwrap_err(),
        "group 1 slot 30: ATMOSPHERE chart lighting and WATERS Sun-path mapping"
    );
}

#[test]
fn layout_and_shaders_match_table() {
    check(CLAIMS);
    // Identify layout entries by resource order, independently of their slot.
    let order = "light local_lights cluster_heads cluster_indices environment_light
        chart_lighting reflection_tags aerial_scatter aerial_transmittance sky_reflection
        sky_dfg surface_transmittance aerial_sampler sky_reflection_sampler aerial_frame
        scene_exposure cloud_optical_depth cloud_field ground_band ground_band_mapping
        sun_path_field sun_path_columns sun_path_sampler sun_path_mapping wetness_field
        scene_structure ambient_frame ambient_history soft_frame soft_values soft_samples
        lamp_maps lamp_map_distances lamp_map_sampler bounce_history bounce_frame
        probe_volume probe_atlas probe_sampler
        reflection_frame reflection_image reflection_exposure";
    let (layout, mapped) = super::light_layout_entries(
        super::LightFeatures {
            atmosphere: true,
            overlay: true,
            cloud: shaders::CloudVariant::GpuGround,
            sun_path: true,
            wetness: true,
            trace_lights: true,
            ambient_enabled: true,
            soft_sun: true,
            lamp_shadows: Some(LampShadowMethod::Traced),
            bounce: Some(true),
            probes: true,
            reflections: true,
        },
        crate::atmosphere::overlay::ChartBindings::Storage,
    );
    assert_eq!(layout.len(), CLAIMS.len());
    assert_eq!(layout.len(), order.split_whitespace().count());
    let entries: Vec<_> = order
        .split_whitespace()
        .zip(layout)
        .map(|(name, entry)| claim(name, entry.binding))
        .collect();
    check(&entries);
    let reflect = |shader: Shader| {
        let module = wgpu::naga::front::wgsl::parse_str(&shader.source()).expect("scene WGSL");
        let raw: Vec<_> = module
            .global_variables
            .iter()
            .filter_map(|(_, var)| {
                let resource = var.binding.as_ref()?;
                (resource.group == 1).then(|| claim(var.name.as_deref().unwrap(), resource.binding))
            })
            .collect();
        check(&raw);
        raw
    };
    for variant in shaders::light_variants() {
        for shader in [Shader::Scene(variant), Shader::SecondaryScene(variant)] {
            let raw = reflect(shader);
            if variant.cloud.ground() {
                assert_eq!(raw.len(), mapped);
                for entry in &entries[..mapped] {
                    assert!(raw.contains(entry), "missing {entry:?}");
                }
            }
        }
    }
    let mut full = shaders::light_variants()[4];
    full.sun = crate::capabilities::SunShadowMethod::Traced;
    full.lamps = Some(LampShadowMethod::Traced);
    full.soft_sun = true;
    full.occlusion = Some(crate::capabilities::AmbientOcclusionMethod::Traced);
    full.bounce = true;
    full.probes = true;
    full.reflections = true;
    let raw = reflect(Shader::Scene(full));
    for entry in entries {
        assert!(raw.contains(&entry), "missing {entry:?}");
    }
}

#[test]
fn view_volume_with_all_providers_stays_within_webgpu_texture_limit() {
    use crate::{
        atmosphere::overlay::Lighting,
        capabilities::SunShadowMethod,
        shaders::{AtmosphereVariant, CloudVariant},
        synthetic::scene_source::{MappedSunFilter, SunShadows},
    };
    const WEBGPU_MAX_SAMPLED_TEXTURES: u32 = 16;

    let (layout, mapped) = super::light_layout_entries(
        super::LightFeatures {
            atmosphere: true,
            overlay: true,
            cloud: CloudVariant::GpuGround,
            sun_path: true,
            wetness: true,
            trace_lights: false,
            ambient_enabled: false,
            soft_sun: false,
            lamp_shadows: Some(LampShadowMethod::Drawn),
            bounce: None,
            probes: false,
            reflections: false,
        },
        crate::atmosphere::overlay::ChartBindings::Storage,
    );
    // The drawn lamp maps are the main view's own, in a buffer.
    assert_eq!(layout.len(), mapped + 1);

    let mut variant = shaders::light_variants()[4];
    variant.lighting = Lighting::OverlayAndHaze;
    variant.atmosphere =
        AtmosphereVariant::ViewVolume(crate::atmosphere::gpu::view_volume::DepthGrid::Logarithmic);
    variant.cloud = CloudVariant::GpuGround;
    variant.shadows = SunShadows::Enabled;
    variant.mapped_sun = MappedSunFilter::WideScalar;
    variant.sun = SunShadowMethod::Maps;
    variant.lamps = Some(LampShadowMethod::Drawn);
    variant.soft_sun = false;
    variant.occlusion = None;
    let source = Shader::Scene(variant).source();
    let module = wgpu::naga::front::wgsl::parse_str(&source)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    let info = wgpu::naga::valid::Validator::new(
        wgpu::naga::valid::ValidationFlags::all(),
        wgpu::naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .expect("portable WebGPU view-volume shader with all providers");

    let group1_raw: Vec<_> = module
        .global_variables
        .iter()
        .filter_map(|(_, var)| {
            let resource = var.binding.as_ref()?;
            (resource.group == 1).then(|| claim(var.name.as_deref().unwrap(), resource.binding))
        })
        .collect();
    check(&group1_raw);
    assert_eq!(group1_raw.len(), layout.len());

    let entry = module
        .entry_points
        .iter()
        .position(|ep| ep.name == "shadowed_fragment")
        .expect("shadowed_fragment");
    let ep_info = info.get_entry_point(entry);
    let sampled_textures = u32::try_from(
        module
            .global_variables
            .iter()
            .filter(|&(handle, var)| {
                !ep_info[handle].is_empty()
                    && matches!(
                        module.types[var.ty].inner,
                        wgpu::naga::TypeInner::Image {
                            class: wgpu::naga::ImageClass::Sampled { .. }
                                | wgpu::naga::ImageClass::Depth { .. },
                            ..
                        }
                    )
            })
            .count(),
    )
    .expect("texture count fits u32");
    assert!(
        sampled_textures <= WEBGPU_MAX_SAMPLED_TEXTURES,
        "fragment sampled textures {sampled_textures} exceeds WebGPU limit {WEBGPU_MAX_SAMPLED_TEXTURES}"
    );

    let limits = wgpu::Limits {
        max_sampled_textures_per_shader_stage: WEBGPU_MAX_SAMPLED_TEXTURES,
        ..wgpu::Limits::default()
    };
    // 9 (material + atmosphere) + 2 (shadow) + 1 (cloud) + 1 (ground band) + 1 (wetness) + 2 (sun_path) = 16.
    let admitted = 9 + 2 + 1 + 1 + 1 + 2;
    assert_eq!(admitted, WEBGPU_MAX_SAMPLED_TEXTURES);
    assert!(
        super::admit_forward_textures(
            &limits,
            6,
            crate::binding::StageBindings::count([layout.as_slice()], wgpu::ShaderStages::FRAGMENT)
        )
        .is_ok()
    );
}

/// A lake under clouds asks for more images and records than a portable device's light step reads.
#[test]
fn the_look_gives_way_where_a_device_reads_no_more() {
    use crate::shaders::CloudVariant;
    let portable = wgpu::Limits {
        max_sampled_textures_per_shader_stage: 16,
        ..wgpu::Limits::default()
    };
    let fitted = |cloud, wetness, sun_path| {
        let mut features = super::LightFeatures {
            atmosphere: true,
            overlay: true,
            cloud,
            sun_path,
            wetness,
            trace_lights: false,
            ambient_enabled: true,
            soft_sun: false,
            lamp_shadows: Some(LampShadowMethod::Drawn),
            bounce: Some(false),
            probes: false,
            reflections: true,
        };
        super::fit_lights(&portable, true, true, &mut features).expect("a layout that fits");
        (features.bounce.is_some(), features.reflections)
    };
    let (clouds, clear) = (CloudVariant::GpuGround, CloudVariant::Absent);
    assert_eq!(fitted(clear, false, true), (true, true));
    assert_eq!(fitted(clouds, true, false), (true, true));
    // It has no more records to read from storage either, and a plant among the reeds takes two.
    assert_eq!(fitted(clouds, false, true), (false, false));
    assert_eq!(fitted(clouds, true, true), (false, false));
}

#[test]
fn connected_front_fits_the_same_layout_on_wet_dry_and_mirror_draws() {
    use crate::{
        atmosphere::overlay::ChartBindings,
        binding::{self, StageBindings},
        capabilities::AmbientOcclusionMethod,
        shaders::CloudVariant,
        synthetic::{CullMode, forward},
    };
    use wgpu::ShaderStages as Stages;
    let portable = wgpu::Limits {
        max_sampled_textures_per_shader_stage: 16,
        max_uniform_buffers_per_shader_stage: 12,
        max_storage_buffers_per_shader_stage: 8,
        ..wgpu::Limits::default()
    };
    let roomy = wgpu::Limits {
        max_sampled_textures_per_shader_stage: 32,
        max_uniform_buffers_per_shader_stage: 24,
        ..portable
    };
    let mut surface = binding::scene_material_entries().to_vec();
    // Two fragment uniforms on foliage, one on rigid cooked meshes.
    surface.push(binding::uniform(6, Stages::VERTEX_FRAGMENT, 16));
    surface.push(binding::uniform(8, Stages::FRAGMENT, 16));
    let view = forward::view_entries(false, CullMode::Direct, Some(Stages::FRAGMENT), true);
    let mut mirror = view.clone();
    mirror.push(binding::uniform(6, Stages::FRAGMENT, 16));
    mirror.push(binding::texture(
        7,
        Stages::FRAGMENT,
        wgpu::TextureSampleType::Depth,
        wgpu::TextureViewDimension::D2Array,
    ));
    for cloud in [
        CloudVariant::GpuGround,
        CloudVariant::SampledGround,
        CloudVariant::Gpu,
    ] {
        let f = super::LightFeatures {
            atmosphere: true,
            overlay: true,
            cloud,
            sun_path: true,
            wetness: true,
            trace_lights: false,
            ambient_enabled: true,
            soft_sun: false,
            lamp_shadows: Some(LampShadowMethod::Drawn),
            bounce: None,
            probes: false,
            reflections: false,
        };
        let (weather, light, cut) =
            super::forward_layout(&portable, true, true, f).expect("Portable");
        assert!(weather.cloud.present() && !weather.cloud.ground());
        assert_eq!(weather.cloud.gpu(), cloud.gpu());
        assert!(matches!(weather.charts, ChartBindings::Storage));
        assert_eq!(
            weather.mapped,
            StageBindings::count([&light[..cut]], Stages::FRAGMENT)
        );
        for (lights, camera) in [(light.as_slice(), &view), (&light[..cut], &mirror)] {
            let groups = [camera.as_slice(), lights, surface.as_slice()];
            let counts = StageBindings::count(groups, Stages::FRAGMENT);
            assert_eq!(counts.sampled_textures, 16);
            assert!(counts.fits(&portable), "{counts:?}");
            assert!(counts.uniform_buffers + counts.storage_buffers <= 20);
            assert!(StageBindings::fit_every_stage(&groups, &portable));
        }
        let (native, _, _) = super::forward_layout(&roomy, true, true, f).expect("native");
        assert_eq!(native.cloud.ground(), cloud.ground());
        let mut scene = shaders::light_variants()[4];
        scene.cloud = weather.cloud;
        scene.charts = weather.charts;
        scene.occlusion = Some(AmbientOcclusionMethod::ScreenSpace);
        for shader in [
            Shader::Scene(scene),
            Shader::Scene(shaders::SceneVariant {
                wetness: None,
                ..scene
            }),
            Shader::SecondaryScene(shaders::SceneVariant {
                occlusion: None,
                ..scene
            }),
        ] {
            let source = shader.source();
            let module = wgpu::naga::front::wgsl::parse_str(&source)
                .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
            wgpu::naga::valid::Validator::new(
                wgpu::naga::valid::ValidationFlags::all(),
                // Core WGSL pack2x16float in the occlusion output.
                wgpu::naga::valid::Capabilities::SHADER_FLOAT16_IN_FLOAT32,
            )
            .validate(&module)
            .expect("portable shader");
            assert!(source.contains("var<storage, read> chart_lighting:"));
            assert!(!source.contains("var ground_band:"));
        }
    }
}

/// Chrome on a Mac reads many images in a stage and twelve uniform records: a sunlit lake under clouds,
/// with the whole look, has to leave room for the ground's soils and for a plant's two records.
#[test]
fn a_lake_under_clouds_leaves_a_page_room_for_its_ground_and_plants() {
    use crate::{
        binding::{self, StageBindings},
        shaders::CloudVariant,
        synthetic::{CullMode, forward},
    };
    use wgpu::ShaderStages as Stages;
    let page = wgpu::Limits {
        max_sampled_textures_per_shader_stage: 48,
        max_uniform_buffers_per_shader_stage: 12,
        max_storage_buffers_per_shader_stage: 10,
        ..wgpu::Limits::default()
    };
    let view = forward::view_entries(false, CullMode::Direct, Some(Stages::FRAGMENT), true);
    let mut mirror = view.clone();
    mirror.push(binding::uniform(6, Stages::FRAGMENT, 16));
    let mut plant = binding::scene_material_entries().to_vec();
    plant.push(binding::uniform(6, Stages::VERTEX_FRAGMENT, 16));
    plant.push(binding::uniform(8, Stages::FRAGMENT, 16));
    let laid = |limits: &wgpu::Limits, sun_path| {
        let mut features = super::LightFeatures {
            atmosphere: true,
            overlay: true,
            cloud: CloudVariant::GpuGround,
            sun_path,
            wetness: true,
            trace_lights: false,
            ambient_enabled: true,
            soft_sun: false,
            lamp_shadows: Some(LampShadowMethod::Drawn),
            bounce: Some(false),
            probes: true,
            reflections: true,
        };
        let laid = super::fit_lights(limits, true, true, &mut features).expect("a page");
        (laid, features.bounce.is_some() && features.reflections)
    };
    for sun_path in [false, true] {
        let ((weather, light, cut), whole) = laid(&page, sun_path);
        assert!(
            whole,
            "the page keeps its reflections and its bounced light"
        );
        // Weather near the ground is one record too many beside a lake, so there only the clouds shade it.
        assert_eq!(weather.cloud.ground(), !sun_path);
        for (lights, camera) in [(light.as_slice(), &view), (&light[..cut], &mirror)] {
            let groups = [camera.as_slice(), lights, plant.as_slice()];
            let counts = StageBindings::count(groups, Stages::FRAGMENT);
            assert!(counts.fits(&page), "{counts:?}");
        }
        let mut scene = shaders::light_variants()[4];
        scene.cloud = weather.cloud;
        scene.charts = weather.charts;
        let whole = shaders::SceneVariant {
            occlusion: Some(crate::capabilities::AmbientOcclusionMethod::ScreenSpace),
            bounce: true,
            reflections: true,
            ..scene
        };
        for shader in [Shader::Scene(whole), Shader::SecondaryScene(scene)] {
            let source = shader.source();
            let module = wgpu::naga::front::wgsl::parse_str(&source)
                .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
            for (_, var) in module.global_variables.iter() {
                let Some(slot) = var.binding.as_ref().filter(|slot| slot.group == 1) else {
                    continue;
                };
                // A shader that reads a record from another place than the layout has it draws nothing.
                let entry = light.iter().find(|entry| entry.binding == slot.binding);
                if let Some(wgpu::BindingType::Buffer { ty, .. }) = entry.map(|entry| entry.ty) {
                    let uniform = var.space == wgpu::naga::AddressSpace::Uniform;
                    let name = &var.name;
                    assert_eq!(uniform, ty == wgpu::BufferBindingType::Uniform, "{name:?}");
                }
            }
        }
    }
    // With fewer storage records the look gives way, and the page is drawn.
    let narrow = wgpu::Limits {
        max_storage_buffers_per_shader_stage: 8,
        ..page
    };
    let ((_, light, _), whole) = laid(&narrow, true);
    assert!(!whole);
    let groups = [view.as_slice(), &light, &plant];
    assert!(StageBindings::count(groups, Stages::FRAGMENT).fits(&narrow));
}
