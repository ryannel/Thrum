//! No adapter. Exercise production declarations and both shader entries
//! against the public view and receiver product contracts.
#[path = "../src/gpu/layout.rs"]
mod layout;
use thrum_render::{
    binding::{self, StageBindings},
    contribution::AfterOpaqueKind,
    graph::AccessKind,
};
use wgpu::{
    ShaderStages as Stage, TextureSampleType as Sample, TextureViewDimension as Dimension, naga,
};

#[test]
fn the_pair_shares_one_declared_buffer_and_leaves_scene_depth_unchanged() {
    let graph = layout::graph(130);
    graph.validate().unwrap();
    let [place, draw] = &graph.after_opaque[..] else {
        panic!("expected two passes")
    };
    assert!(graph.late_sun_visibility && graph.sun_paths.is_empty());
    assert_eq!(place.kind, AfterOpaqueKind::ComputeSun);
    assert_eq!(draw.kind, AfterOpaqueKind::Render);
    assert_eq!(place.accesses[0].kind, AccessKind::StorageWrite);
    assert_eq!(draw.accesses[0].kind, AccessKind::StorageRead);
    assert_eq!(place.accesses[0].resource, draw.accesses[0].resource);
    assert_eq!(place.accesses[0].range, 0..130 * 48);
    assert_eq!(place.accesses[0].range, draw.accesses[0].range);
    assert!(draw.depth && !draw.write_depth && !place.depth);
    let absent = layout::graph(0);
    assert!(
        absent.after_opaque.is_empty()
            && absent.resources.is_empty()
            && !absent.late_sun_visibility
    );
}

#[test]
fn the_shadowed_dispatch_and_draw_fit_portable_with_either_front_or_clear_air() {
    let limits = wgpu::Limits {
        max_bind_groups: 4,
        max_uniform_buffers_per_shader_stage: 12,
        max_storage_buffers_per_shader_stage: 8,
        ..wgpu::Limits::default()
    };
    let c = Stage::COMPUTE;
    let f = Stage::FRAGMENT;
    let both = f | c;
    let graph = layout::graph(2);
    let texture = |n| binding::texture(n, both, Sample::Float { filterable: true }, Dimension::D2);
    let shadow = |stages| {
        vec![
            binding::uniform(0, both | Stage::VERTEX, 0),
            binding::uniform(1, both, 0),
            binding::uniform(2, stages, 0),
            binding::texture(3, stages, Sample::Depth, Dimension::D2Array),
            binding::texture(6, f, Sample::Float { filterable: true }, Dimension::D2),
            binding::sampler(8, stages, wgpu::SamplerBindingType::NonFiltering),
        ]
    };
    let view = shadow(f);
    let compute = shadow(both);
    for (front, ground, textures, uniforms, storage) in [
        (false, false, 7, 8, 3),
        (true, false, 8, 11, 3),
        (true, true, 9, 10, 5),
    ] {
        let mut air = vec![
            binding::sampler(2, both, wgpu::SamplerBindingType::Filtering),
            binding::sampler(9, both, wgpu::SamplerBindingType::Filtering),
        ];
        air.extend([1, 4, 5, 6, 7, 8].map(texture));
        air.extend([0, 3, 10, 11].map(|b| binding::uniform(b, both, 0)));
        if front {
            air.extend([texture(13), binding::uniform(14, both, 0)]);
            if ground {
                air.extend([texture(15), binding::uniform(16, both, 0)]);
                air.extend([17, 18].map(|b| binding::storage(b, both, true, 0)));
            } else {
                air.extend([17, 18].map(|b| binding::uniform(b, both, 0)));
            }
        }
        let count = StageBindings::count([compute.as_slice(), &air, &layout::PLACE], c);
        assert_eq!(
            (
                count.sampled_textures,
                count.uniform_buffers,
                count.storage_buffers,
                count.samplers
            ),
            (textures, uniforms, storage, 3)
        );
        assert!(layout::fits(&limits, &graph, &compute, &view, &air));
        let tight = wgpu::Limits {
            max_uniform_buffers_per_shader_stage: uniforms - 1,
            ..limits.clone()
        };
        assert!(!layout::fits(&tight, &graph, &compute, &view, &air));
    }
}

fn validated(source: &str) -> naga::Module {
    let module = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    module
}

#[test]
fn flight_and_coverage_validate_with_their_bound_record_sizes() {
    // The renderer validates the real shadow operation on both backends.
    let air = "struct AirPath { transmission:vec3f, scatter:vec3f }
        @group(0) @binding(0) var<uniform> sky:vec4f;
        fn environment_sun_direction()->vec3f{return sky.xyz;}
        fn environment_diffuse(n:vec3f)->vec3f{return sky.rgb;}
        fn environment_aerial(p:vec3f,uv:vec2f)->AirPath{return AirPath();}
        fn environment_storage_scale()->f32{return sky.w;}
        fn sun_irradiance(p:vec3f)->vec3f{return sky.rgb;}";
    let sun = "fn point_sun_visibility(p:vec3f)->f32{return p.y;}";
    for cloud in [false, true] {
        let mut environment = air.to_owned();
        if cloud {
            environment.push_str("fn cloud_factor(p:vec3f)->f32{return p.x;}");
        }
        let source = layout::place_shader(&environment, sun, cloud);
        let module = validated(&source);
        assert_eq!(module.entry_points.len(), 1);
        assert_eq!(module.entry_points[0].stage, naga::ShaderStage::Compute);
        for (i, name) in ["Clock", "Batch", "Kind", "Lit"].into_iter().enumerate() {
            let (_, ty) = module
                .types
                .iter()
                .find(|(_, t)| t.name.as_deref() == Some(name))
                .unwrap();
            let naga::TypeInner::Struct { span, .. } = ty.inner else {
                panic!("missing record")
            };
            let wgpu::BindingType::Buffer {
                min_binding_size: Some(bytes),
                ..
            } = layout::PLACE[i].ty
            else {
                panic!("missing buffer")
            };
            assert_eq!(bytes.get(), u64::from(span), "{name}");
        }
        assert!(
            module
                .global_variables
                .iter()
                .any(|(_, v)| v.name.as_deref() == Some("sky") && v.binding.unwrap().group == 2)
        );
    }
    let draw = validated(layout::DRAW_SHADER);
    assert_eq!(draw.entry_points.len(), 2);
    // ViewAux is available only in the fragment and compute stages.
    // A valid WGSL module may still be incompatible with that layout.
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&draw)
    .unwrap();
    for (i, entry) in draw.entry_points.iter().enumerate() {
        if entry.stage == naga::ShaderStage::Vertex {
            for (handle, var) in draw.global_variables.iter() {
                if !info.get_entry_point(i)[handle].is_empty() {
                    let binding = var.binding.unwrap();
                    assert_eq!((binding.group, binding.binding), (2, 0), "quad inputs");
                }
            }
        }
    }
    assert!(
        draw.entry_points
            .iter()
            .any(|entry| entry.stage == naga::ShaderStage::Vertex)
    );
    assert!(
        draw.entry_points
            .iter()
            .any(|entry| entry.stage == naga::ShaderStage::Fragment)
    );
}
