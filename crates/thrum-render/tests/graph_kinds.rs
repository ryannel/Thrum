//! Graph texture validation and Metal texture roundtrips.
pub(crate) mod support;
use std::collections::BTreeSet;
use support::{access, descriptor, pass};
use thrum_render::graph::{
    AccessKind as A, FrameGraph, GraphError as E, ResourceDescriptor, ResourceScope as S,
    TextureKind as K,
};

fn bad_shape(kind: K, layers: u32, samples: u32) -> E {
    let mut graph = FrameGraph::default();
    let mut desc = descriptor(kind, 4);
    if let ResourceDescriptor::Texture {
        layers: l,
        samples: s,
        ..
    } = &mut desc
    {
        *l = layers;
        *s = samples;
    }
    graph
        .resource(desc, S::Transient)
        .expect_err("invalid texture shape")
}
#[test]
fn refuses_volume_layers() {
    assert_eq!(bad_shape(K::D3 { depth: 4 }, 2, 1), E::InvalidVolume);
}
#[test]
fn refuses_volume_multisampling() {
    assert_eq!(bad_shape(K::D3 { depth: 4 }, 1, 4), E::InvalidVolume);
}
#[test]
fn refuses_cube_with_other_than_six_faces() {
    assert_eq!(bad_shape(K::Cube, 5, 1), E::InvalidCube);
}
#[test]
fn refuses_nonsquare_cube() {
    let mut graph = FrameGraph::default();
    let mut desc = descriptor(K::Cube, 4);
    if let ResourceDescriptor::Texture { height, .. } = &mut desc {
        *height = 2;
    }
    assert_eq!(
        graph
            .resource(desc, S::Transient)
            .expect_err("nonsquare cube"),
        E::InvalidCube
    );
}

fn refused(
    kind: K,
    range: std::ops::Range<u64>,
    usage: A,
    view: Option<wgpu::TextureViewDimension>,
    error: &E,
) {
    let mut graph = FrameGraph::default();
    let resource = graph
        .resource(descriptor(kind, 4), S::Imported { initialized: true })
        .expect("valid graph-kind fixture");
    let mut a = access(&resource, range, usage);
    a.view = view;
    graph.pass(pass("misuse", vec![a]));
    assert_eq!(
        graph
            .compile(1, &BTreeSet::new())
            .expect_err("invalid declaration must be refused"),
        *error
    );
}

#[test]
fn refuses_cube_storage_view() {
    refused(
        K::Cube,
        0..6,
        A::StorageWrite,
        None,
        &E::CubeStorageView { pass: 0 },
    );
}
#[test]
fn refuses_volume_attachment() {
    refused(
        K::D3 { depth: 4 },
        0..1,
        A::AttachmentClear,
        None,
        &E::VolumeAttachment { pass: 0 },
    );
}
#[test]
fn refuses_mip_range_outside_descriptor() {
    refused(
        K::D3 { depth: 4 },
        3..4,
        A::SampledRead,
        None,
        &E::InvalidRange { pass: 0 },
    );
}
#[test]
fn refuses_layer_range_outside_descriptor() {
    refused(
        K::Cube,
        17..19,
        A::SampledRead,
        None,
        &E::InvalidRange { pass: 0 },
    );
}
#[test]
fn refuses_storage_binding_spanning_mips() {
    refused(
        K::D2,
        0..6,
        A::StorageWrite,
        Some(wgpu::TextureViewDimension::D2Array),
        &E::InvalidTextureView { pass: 0 },
    );
}

#[test]
fn successive_mip_views_share_one_storage_binding_slot() {
    let mut graph = FrameGraph::default();
    let resource = graph
        .resource(descriptor(K::D2, 4), S::Transient)
        .expect("mipped array");
    graph.pass(pass(
        "write successive mip views",
        vec![access(&resource, 0..9, A::StorageWrite)],
    ));
    graph.pass(pass(
        "read complete array",
        vec![access(&resource, 0..9, A::SampledRead)],
    ));
    graph
        .validate_texture_support(&wgpu::Limits::default(), wgpu::Features::empty())
        .expect("portable storage support");
    let compiled = graph
        .compile(3, &BTreeSet::new())
        .expect("one storage binding reused across successive mip dispatches");
    assert_eq!(compiled.pass_order, [0, 1]);
    assert_eq!(compiled.transient_slots, 1);
}
#[test]
fn refuses_incompatible_view() {
    refused(
        K::D3 { depth: 4 },
        0..1,
        A::SampledRead,
        Some(wgpu::TextureViewDimension::D2),
        &E::InvalidTextureView { pass: 0 },
    );
}

#[test]
fn transient_reuse_requires_identical_dimension() {
    let mut graph = FrameGraph::default();
    for kind in [K::D2, K::D3 { depth: 1 }, K::D2] {
        let mut desc = descriptor(kind, 4);
        // Same physical sizes/layers/mips; only the dimension differs.
        if let ResourceDescriptor::Texture { layers, .. } = &mut desc {
            *layers = 1;
        }
        let resource = graph
            .resource(desc, S::Transient)
            .expect("valid graph-kind fixture");
        graph.pass(pass(
            "write",
            vec![access(&resource, 0..1, A::StorageWrite)],
        ));
        graph.pass(pass("read", vec![access(&resource, 0..1, A::SampledRead)]));
    }
    let compiled = graph
        .compile(1, &BTreeSet::new())
        .expect("valid graph-kind fixture");
    assert_eq!(compiled.transient_slots, 2);
    let slots: Vec<_> = compiled
        .lifetimes
        .iter()
        .map(|life| life.transient_slot)
        .collect();
    assert_eq!(slots, [Some(0), Some(1), Some(0)]);
}

#[test]
fn capability_record_refuses_storage_access_counts_and_extents() {
    let limits = wgpu::Limits::default();
    let features = wgpu::Features::empty();
    for (format, kind) in [
        (wgpu::TextureFormat::Rgba8UnormSrgb, A::StorageWrite),
        (wgpu::TextureFormat::Rgba32Float, A::StorageReadWrite),
    ] {
        let mut graph = FrameGraph::default();
        let mut desc = descriptor(K::D3 { depth: 4 }, 4);
        if let ResourceDescriptor::Texture { format: f, .. } = &mut desc {
            *f = format;
        }
        let resource = graph
            .resource(desc, S::Imported { initialized: true })
            .expect("valid graph-kind fixture");
        graph.pass(pass(
            "unsupported access",
            vec![access(&resource, 0..1, kind)],
        ));
        assert_eq!(
            graph
                .validate_texture_support(&limits, features)
                .expect_err("invalid declaration must be refused"),
            E::StorageFormat { pass: 0 }
        );
    }
    let mut graph = FrameGraph::default();
    let mut accesses = Vec::new();
    for _ in 0..=limits.max_storage_textures_per_shader_stage {
        let resource = graph
            .resource(descriptor(K::D3 { depth: 4 }, 4), S::Transient)
            .expect("valid graph-kind fixture");
        accesses.push(access(&resource, 0..1, A::StorageWrite));
    }
    graph.pass(pass("too many bindings", accesses));
    assert_eq!(
        graph
            .validate_texture_support(&limits, features)
            .expect_err("invalid declaration must be refused"),
        E::StorageTextureLimit { pass: 0 }
    );
    for kind in [K::D2, K::Cube, K::D3 { depth: 4 }] {
        let mut graph = FrameGraph::default();
        let limit = if matches!(kind, K::D3 { .. }) {
            limits.max_texture_dimension_3d
        } else {
            limits.max_texture_dimension_2d
        };
        graph
            .resource(descriptor(kind, limit + 1), S::Transient)
            .expect("valid graph-kind fixture");
        assert_eq!(
            graph
                .validate_texture_support(&limits, features)
                .expect_err("invalid declaration must be refused"),
            E::TextureExtentLimit
        );
    }
    let mut graph = FrameGraph::default();
    graph
        .resource(
            descriptor(
                K::D3 {
                    depth: limits.max_texture_dimension_3d + 1,
                },
                4,
            ),
            S::Transient,
        )
        .expect("valid graph-kind fixture");
    assert_eq!(
        graph
            .validate_texture_support(&limits, features)
            .expect_err("invalid declaration must be refused"),
        E::TextureExtentLimit
    );
}

#[test]
fn metal_every_texel_every_mip_all_scopes_resize_and_replacement() {
    let Some(gpu) = thrum_test_support::gpu(
        "metal_every_texel_every_mip_all_scopes_resize_and_replacement",
        Some(wgpu::Backend::Metal),
    ) else {
        return;
    };
    support::gpu::prove_kinds(&gpu);
}

#[test]
fn the_graphs_of_a_device_with_no_optional_feature_match_their_record() {
    let Some(gpu) = thrum_test_support::gpu(
        "the_graphs_of_a_device_with_no_optional_feature_match_their_record",
        Some(wgpu::Backend::Metal),
    ) else {
        return;
    };
    support::prove_scenes(&gpu);
}
