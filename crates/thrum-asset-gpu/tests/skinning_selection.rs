//! Device-free tests of skinning path selection, frame skinning plan and compute shader layout.
use std::mem::{offset_of, size_of};

use thrum_asset::animation::SkinVertex;
use thrum_asset_gpu::{
    DeformedVertex, SkinningCapabilities, SkinningFallback, SkinningFramePlan,
    SkinningInstancePlan, SkinningPath, SkinningRequest,
};
use wgpu::{Backend, DeviceType, DownlevelFlags, Limits, naga};

const DEFORM: &str = include_str!("../src/skin/deform.wgsl");
const COMPUTE: &str = include_str!("../src/skin/compute.wgsl");
const PRESKINNED_SHADOW: &str = include_str!("../src/skin/preskinned_shadow.wgsl");

fn capable_record() -> SkinningCapabilities {
    SkinningCapabilities {
        backend: Backend::Metal,
        device_type: DeviceType::IntegratedGpu,
        downlevel: Some(DownlevelFlags::COMPUTE_SHADERS | DownlevelFlags::INDIRECT_EXECUTION),
        limits: Limits::default(),
    }
}

#[test]
fn request_to_skin_once_falls_back_on_unknown_unsupported_and_no_win() {
    // Unknown capability facts (e.g. adapter-less capture): every compute-once request falls back.
    let mut unknown = capable_record();
    unknown.downlevel = None;
    for request in [
        SkinningRequest::Auto,
        SkinningRequest::ComputeOnce,
        SkinningRequest::ForceComputeOnce,
    ] {
        let selection = request.resolve_with_win(&unknown, true);
        assert_eq!(selection.requested, request);
        assert_eq!(selection.path, SkinningPath::Vertex);
        assert_eq!(
            selection.reason,
            Some(SkinningFallback::UnknownCapabilities)
        );
    }

    // Lacking compute shader support.
    let mut no_compute = capable_record();
    no_compute.downlevel = Some(DownlevelFlags::empty());
    for request in [
        SkinningRequest::Auto,
        SkinningRequest::ComputeOnce,
        SkinningRequest::ForceComputeOnce,
    ] {
        let selection = request.resolve_with_win(&no_compute, true);
        assert_eq!(selection.path, SkinningPath::Vertex);
        assert_eq!(selection.reason, Some(SkinningFallback::UnsupportedCompute));
    }

    // Lacking required storage buffers or workgroup size.
    let mut few_storage = capable_record();
    few_storage.limits.max_storage_buffers_per_shader_stage = 2;
    assert_eq!(
        SkinningRequest::ComputeOnce
            .resolve_with_win(&few_storage, true)
            .reason,
        Some(SkinningFallback::UnsupportedCompute)
    );
    let mut small_workgroup = capable_record();
    small_workgroup.limits.max_compute_workgroup_size_x = 32;
    assert_eq!(
        SkinningRequest::ComputeOnce
            .resolve_with_win(&small_workgroup, true)
            .reason,
        Some(SkinningFallback::UnsupportedCompute)
    );

    // Capable device with no recorded win: Auto and ComputeOnce fall back with NoRecordedWin;
    // ForceComputeOnce runs ComputeOnce for measurement and parity.
    let capable = capable_record();
    for request in [SkinningRequest::Auto, SkinningRequest::ComputeOnce] {
        let selection = request.resolve_with_win(&capable, false);
        assert_eq!(selection.path, SkinningPath::Vertex);
        assert_eq!(selection.reason, Some(SkinningFallback::NoRecordedWin));
    }
    let forced = SkinningRequest::ForceComputeOnce.resolve_with_win(&capable, false);
    assert_eq!(forced.path, SkinningPath::ComputeOnce);
    assert_eq!(forced.reason, None);

    // Capable device with a recorded win resolves to ComputeOnce with no fallback reason.
    for request in [SkinningRequest::Auto, SkinningRequest::ComputeOnce] {
        let selection = request.resolve_with_win(&capable, true);
        assert_eq!(selection.path, SkinningPath::ComputeOnce);
        assert_eq!(selection.reason, None);
    }

    // Explicit Vertex request always selects Vertex with no fallback reason.
    let vertex = SkinningRequest::Vertex.resolve_with_win(&capable, true);
    assert_eq!(vertex.path, SkinningPath::Vertex);
    assert_eq!(vertex.reason, None);

    // Unmeasured backend/device class defaults to Vertex via the recorded-win table.
    let unmeasured = SkinningCapabilities {
        backend: Backend::Gl,
        device_type: DeviceType::Other,
        downlevel: Some(DownlevelFlags::COMPUTE_SHADERS),
        limits: Limits::default(),
    };
    let resolved = SkinningRequest::Auto.resolve(&unmeasured);
    assert_eq!(resolved.path, SkinningPath::Vertex);
    assert_eq!(resolved.reason, Some(SkinningFallback::NoRecordedWin));

    assert_eq!(SkinningRequest::parse("auto"), Some(SkinningRequest::Auto));
    assert_eq!(
        SkinningRequest::parse("vertex"),
        Some(SkinningRequest::Vertex)
    );
    assert_eq!(
        SkinningRequest::parse("compute-once"),
        Some(SkinningRequest::ComputeOnce)
    );
    assert_eq!(
        SkinningRequest::parse("force-compute-once"),
        Some(SkinningRequest::ForceComputeOnce)
    );
    assert_eq!(SkinningRequest::parse("unknown"), None);
}

#[test]
fn prepared_frame_skins_multi_view_instance_once_and_far_from_pose_texture() {
    // One near/mid instance drawn in main view, one mirror, and two shadow cascades (4 draws),
    // plus one far instance drawn in the same four views/cascades.
    let instances = [
        SkinningInstancePlan {
            far: false,
            main_view: true,
            secondary_views: 1,
            shadow_cascades: 2,
        },
        SkinningInstancePlan {
            far: true,
            main_view: true,
            secondary_views: 1,
            shadow_cascades: 2,
        },
    ];

    let compute_once = SkinningFramePlan::build(SkinningPath::ComputeOnce, &instances);
    assert_eq!(compute_once.compute_skin_dispatches, 1);
    assert_eq!(compute_once.near_mid_skin_evaluations, 1);
    assert_eq!(compute_once.near_mid_draws, 4);
    assert_eq!(compute_once.far_pose_texture_draws, 4);

    let vertex = SkinningFramePlan::build(SkinningPath::Vertex, &instances);
    assert_eq!(vertex.compute_skin_dispatches, 0);
    assert_eq!(vertex.near_mid_skin_evaluations, 4);
    assert_eq!(vertex.near_mid_draws, 4);
    assert_eq!(vertex.far_pose_texture_draws, 4);
}

#[test]
fn compute_skinning_shaders_validate_and_match_rust_vertex_layouts() {
    let parse_and_validate = |source: &str| {
        let module = naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("valid WGSL");
        module
    };

    let compute = parse_and_validate(&format!("{DEFORM}\n{COMPUTE}"));
    let _shadow = parse_and_validate(&format!("{DEFORM}\n{PRESKINNED_SHADOW}"));

    let find_struct = |name: &str| {
        let (_, ty) = compute
            .types
            .iter()
            .find(|(_, t)| t.name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("missing struct {name}"));
        let naga::TypeInner::Struct { members, span } = &ty.inner else {
            panic!("{name} is not a struct");
        };
        (
            *span as usize,
            members
                .iter()
                .map(|m| m.offset as usize)
                .collect::<Vec<_>>(),
        )
    };

    let (src_span, src_offsets) = find_struct("SourceSkinVertex");
    assert_eq!(src_span, size_of::<SkinVertex>());
    assert_eq!(
        src_offsets,
        [
            offset_of!(SkinVertex, position),
            offset_of!(SkinVertex, position) + 4,
            offset_of!(SkinVertex, position) + 8,
            offset_of!(SkinVertex, normal),
            offset_of!(SkinVertex, normal) + 4,
            offset_of!(SkinVertex, normal) + 8,
            offset_of!(SkinVertex, uv),
            offset_of!(SkinVertex, joints),
            offset_of!(SkinVertex, weights),
        ]
    );

    let (dst_span, dst_offsets) = find_struct("DeformedVertex");
    assert_eq!(dst_span, size_of::<DeformedVertex>());
    assert_eq!(
        dst_offsets,
        [
            offset_of!(DeformedVertex, position),
            offset_of!(DeformedVertex, position) + 4,
            offset_of!(DeformedVertex, position) + 8,
            offset_of!(DeformedVertex, previous_position),
            offset_of!(DeformedVertex, previous_position) + 4,
            offset_of!(DeformedVertex, previous_position) + 8,
            offset_of!(DeformedVertex, oct_normal),
            offset_of!(DeformedVertex, uv),
        ]
    );
}
