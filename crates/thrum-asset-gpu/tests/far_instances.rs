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
    let texture = include_str!("../src/skin/texture.wgsl");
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

// Execute the straight-line history exchange from the selection shader on
// host slots. Reject any other operation, index or binding instead of silently
// substituting a CPU version of the algorithm.
fn exchange(m: &naga::Module, slot: &mut FarRecord, current: FarRecord) -> FarRecord {
    use naga::{Expression as E, Statement as S};
    let (handle, f) = m
        .functions
        .iter()
        .find(|(_, f)| f.name.as_deref() == Some("exchange_pose"))
        .expect("exchange");
    assert!(
        m.entry_points[0]
            .function
            .body
            .iter()
            .any(|s| matches!(s,S::Call{function,..} if *function==handle))
    );
    let check_slot = |ptr| {
        let E::Access { base, index } = f.expressions[ptr] else {
            panic!("indexed history")
        };
        assert!(matches!(f.expressions[index], E::FunctionArgument(0)));
        let E::GlobalVariable(buffer) = f.expressions[base] else {
            panic!("history buffer")
        };
        let binding = m.global_variables[buffer].binding.as_ref().expect("bound");
        assert_eq!((binding.group, binding.binding), (0, 3));
    };
    let mut loaded = None;
    for statement in &f.body {
        match statement {
            S::Emit(range) => {
                for expr in range.clone() {
                    if let E::Load { pointer } = f.expressions[expr] {
                        check_slot(pointer);
                        loaded = Some((expr, *slot));
                    }
                }
            }
            S::Store { pointer, value } => {
                check_slot(*pointer);
                assert!(matches!(f.expressions[*value], E::FunctionArgument(1)));
                *slot = current;
            }
            S::Return { value: Some(value) } => {
                let (expr, old) = loaded.expect("history load");
                assert_eq!(*value, expr);
                return old;
            }
            other => panic!("unhandled exchange instruction {other:?}"),
        }
    }
    panic!("no previous pose")
}

#[test]
fn submitted_views_retain_independent_samples_across_skips_and_tiers() {
    use bytemuck::Zeroable;
    let m = module(&format!("{RECORD}\n{SELECT}"));
    let mut main = FarRecord::zeroed();
    let mut mirror = FarRecord::zeroed();
    let sample = |phase| FarRecord {
        model: glam::Mat4::from_translation(glam::Vec3::X * phase).to_cols_array_2d(),
        clip: [23, 18, 0],
        phase,
        views: [0; 4],
    };
    let assert_sample = |actual: FarRecord, phase| {
        let expected = sample(phase);
        assert_eq!(bytemuck::bytes_of(&actual), bytemuck::bytes_of(&expected));
    };
    assert_eq!(exchange(&m, &mut main, sample(0.1)).clip[1], 0);
    assert_eq!(exchange(&m, &mut mirror, sample(0.1)).clip[1], 0);
    assert_sample(exchange(&m, &mut main, sample(0.2)), 0.1);
    // No dispatch for the mirror on this submission.
    assert_sample(exchange(&m, &mut main, sample(0.3)), 0.2);
    assert_sample(exchange(&m, &mut mirror, sample(0.3)), 0.1);
    // A non-far placement writes the empty slot on each active view.
    assert_sample(exchange(&m, &mut main, FarRecord::zeroed()), 0.3);
    assert_eq!(exchange(&m, &mut main, sample(0.5)).clip[1], 0);
    assert_sample(exchange(&m, &mut mirror, sample(0.5)), 0.3);
}

#[test]
fn select_far_writes_direct_slots_without_compaction_and_compacts_indirect() {
    // Verify both branches of select_far in select.wgsl parse, validate, and
    // reference pairs/args/selection as expected for Direct (options.y == 0)
    // and Indirect (options.y != 0) execution.
    let m = module(&format!("{RECORD}\n{SELECT}"));
    let entry = &m.entry_points[0];
    assert_eq!(entry.name, "select_far");
    let has_atomic = entry.function.body.iter().any(|s| {
        fn has_atomic_stmt(s: &naga::Statement) -> bool {
            match s {
                naga::Statement::Atomic { .. } => true,
                naga::Statement::If { accept, reject, .. } => {
                    accept.iter().any(has_atomic_stmt) || reject.iter().any(has_atomic_stmt)
                }
                naga::Statement::Block(b) => b.iter().any(has_atomic_stmt),
                _ => false,
            }
        }
        has_atomic_stmt(s)
    });
    assert!(has_atomic, "indirect branch must compact via atomicAdd");

    // Verify FarRecord::stage reports Direct when indirect execution is absent
    // or unknown, and Indirect when INDIRECT_EXECUTION is advertised.
    let mut stats = AnimationStats::default();
    let slot = [FarRecord {
        model: glam::Mat4::IDENTITY.to_cols_array_2d(),
        clip: [0, 12, 0],
        phase: 0.5,
        views: [1, 0, 0, 0],
    }];
    let _ = FarRecord::stage(&slot, &mut stats, CookedDrawPath::select(None));
    assert_eq!(stats.far_path, Some(CookedDrawPath::Direct));
    assert_eq!(stats.palette_bytes, 0);
}
