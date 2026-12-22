use super::{
    BindGroupLayoutEntry, RECORDS, ShaderStages, StageBindings, draw_shader, fit_receiver,
};
use crate::underwater::{cut_gpu, history::History};
use thrum_render::binding;
use wgpu::naga;

// Compile the actual underside lookup against the constrained draw layout.
// Counting slots alone misses a fragment that reads a compute-only binding.
fn check_bed_lookup(field: &[BindGroupLayoutEntry]) {
    let source = format!(
        "const LENS_GROUP = {}u; const BED_COLUMNS = {}u;\n{}",
        cut_gpu::COVER,
        cut_gpu::BED_COLUMNS,
        concat!(
            include_str!("fixture.wgsl"),
            include_str!("../../underwater/cut_gpu.wgsl"),
            include_str!("../../underwater/bed.wgsl"),
            include_str!("../../underwater/lens_input.wgsl"),
        )
    );
    let module = naga::front::wgsl::parse_str(&source)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .expect("underwater fragment");
    let probe = module
        .entry_points
        .iter()
        .position(|p| p.name == "probe")
        .unwrap();
    let used: Vec<_> = module
        .global_variables
        .iter()
        .filter_map(|(id, global)| {
            let slot = global.binding?;
            (slot.group == 3 && !info.get_entry_point(probe)[id].is_empty()).then_some(slot.binding)
        })
        .collect();
    let history = History::layout()[0];
    assert_eq!(used, [history.binding]);
    assert!(
        field
            .iter()
            .any(|e| *e == history && e.visibility.contains(ShaderStages::FRAGMENT))
    );
    let wgpu::BindingType::Buffer {
        min_binding_size: Some(bytes),
        ..
    } = history.ty
    else {
        panic!("lens prefix needs a bounded storage binding");
    };
    let offset = |record, field| {
        let (_, ty) = module
            .types
            .iter()
            .find(|(_, ty)| ty.name.as_deref() == Some(record))
            .unwrap();
        let naga::TypeInner::Struct { members, .. } = &ty.inner else {
            panic!("expected struct")
        };
        members
            .iter()
            .find(|m| m.name.as_deref() == Some(field))
            .unwrap()
            .offset
    };
    for record in ["LensRead", "LensWrite"] {
        assert_eq!(offset(record, "bed"), offset("LensHistory", "bed"));
        assert_eq!(u64::from(offset(record, "faces")), bytes.get());
    }
}

#[test]
fn cloud_lit_shore_fits_the_fragment_budget_even_without_a_mirror() {
    let limits = wgpu::Limits {
        max_uniform_buffers_per_shader_stage: 12,
        max_storage_buffers_per_shader_stage: 8,
        ..Default::default()
    };
    let fragment = ShaderStages::FRAGMENT;
    // The small receiver has twelve uniforms in the other groups
    // and three in its draw. The lens holds the last three storage slots.
    let view = [
        binding::uniform(0, fragment, 0),
        binding::uniform(1, fragment, 0),
    ];
    let environment: [_; 10] =
        std::array::from_fn(|i| binding::uniform(u32::try_from(i).unwrap(), fragment, 0));
    let mut field = RECORDS
        .map(|(i, _)| binding::uniform(i, fragment, 0))
        .to_vec();
    field.extend(cut_gpu::Buffers::render_bindings());
    field.extend(History::layout());
    field.extend((30..34).map(|i| binding::storage(i, fragment, true, 0)));
    let original = field.clone();
    let groups: [&[BindGroupLayoutEntry]; 3] = [&view, &environment, &[]];
    let count = |entries: &[BindGroupLayoutEntry]| {
        StageBindings::count(groups.into_iter().chain([entries]), fragment)
    };
    assert_eq!(count(&field).uniform_buffers, 15);
    assert!(fit_receiver(&mut field, groups, &limits, false, false).is_err());
    let lens = fit_receiver(&mut field, groups, &limits, true, false)
        .unwrap()
        .unwrap();
    assert_eq!(lens, original);
    assert_eq!(count(&field).uniform_buffers, 12);
    assert_eq!(count(&field).storage_buffers, 8);
    assert!(count(&field).fits(&limits));
    check_bed_lookup(&field);
    let shader = draw_shader(
        "var<uniform> water: W; var<uniform> map: M; var<uniform> optics: O;".into(),
        &field,
    );
    assert_eq!(shader.matches("var<storage, read>").count(), 3);
    let ample = wgpu::Limits {
        max_uniform_buffers_per_shader_stage: 15,
        ..limits
    };
    let mut wide = original.clone();
    assert!(
        fit_receiver(&mut wide, groups, &ample, true, false)
            .unwrap()
            .is_none()
    );
    assert_eq!(wide, original);
}
