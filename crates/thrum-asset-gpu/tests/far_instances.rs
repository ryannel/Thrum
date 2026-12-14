//! Device-free reflection of the actual selection and skinning programs.
use std::mem::{offset_of, size_of};
use thrum_asset_gpu::{AnimationStats, CookedDrawPath, records::FarRecord};
use wgpu::{DownlevelFlags, naga};

const RECORD: &str = include_str!("../src/skin/far.wgsl");
const SELECT: &str = include_str!("../src/skin/select.wgsl");

fn module(source: &str) -> naga::Module {
    let m = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&m)
    .expect("valid shader");
    m
}

#[test]
fn record_matches_selection_and_caster() {
    let deform = include_str!("../src/skin/deform.wgsl");
    let texture = include_str!("../src/skin/texture.wgsl").replace("@group(3)", "@group(1)");
    let caster = include_str!("../src/skin/far_shadow.wgsl");
    for source in [
        format!("{RECORD}\n{SELECT}"),
        format!("{deform}\n{RECORD}\n{texture}\n{caster}"),
    ] {
        let m = module(&source);
        let (_, ty) = m
            .types
            .iter()
            .find(|(_, t)| t.name.as_deref() == Some("FarRecord"))
            .expect("record");
        let naga::TypeInner::Struct { members, span } = &ty.inner else {
            panic!("struct")
        };
        assert_eq!(*span as usize, size_of::<FarRecord>());
        assert_eq!(
            members
                .iter()
                .map(|m| m.offset as usize)
                .collect::<Vec<_>>(),
            [
                offset_of!(FarRecord, model),
                offset_of!(FarRecord, clip),
                offset_of!(FarRecord, phase),
                offset_of!(FarRecord, views)
            ]
        );
    }
}

#[test]
fn indexed_path_and_upload_are_reported() {
    let slots = vec![
        FarRecord {
            model: glam::Mat4::IDENTITY.to_cols_array_2d(),
            clip: [17, 12, 0],
            phase: 0.25,
            views: [1, 0, 0, 0],
        };
        2000
    ];
    for (facts, path) in [
        (None, CookedDrawPath::Direct),
        (Some(DownlevelFlags::empty()), CookedDrawPath::Direct),
        (
            Some(DownlevelFlags::INDIRECT_EXECUTION),
            CookedDrawPath::Indirect,
        ),
    ] {
        let mut stats = AnimationStats::default();
        let bytes = FarRecord::stage(&slots, &mut stats, CookedDrawPath::select(facts));
        assert_eq!(stats.far_path, Some(path));
        assert_eq!(bytes.len(), 2000 * 96);
        assert_eq!(stats.record_bytes, bytes.len() as u64);
        assert_eq!(stats.palette_bytes, 0);
        assert_eq!(&bytes[76..80], &0.25_f32.to_ne_bytes());
    }
}
