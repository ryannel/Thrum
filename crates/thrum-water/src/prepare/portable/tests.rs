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
    let mut field: Vec<_> = RECORDS[..3]
        .iter()
        .map(|&(i, _)| binding::uniform(i, fragment, 0))
        .collect();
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

#[test]
fn wet_front_surface_and_film_share_the_portable_limits() {
    use super::super::{WET_GROUND_BINDING, declaration, film_declaration};
    use crate::{
        foam::Foam, interaction::Interaction, map_gpu, optics::mirror::Mirrors, rain::Rain,
    };
    let f = ShaderStages::FRAGMENT;
    let both = ShaderStages::VERTEX_FRAGMENT;
    let limits = wgpu::Limits {
        max_sampled_textures_per_shader_stage: 16,
        max_uniform_buffers_per_shader_stage: 12,
        max_storage_buffers_per_shader_stage: 8,
        ..Default::default()
    };
    let texture = |binding, stages| {
        binding::texture(
            binding,
            stages,
            wgpu::TextureSampleType::Float { filterable: true },
            wgpu::TextureViewDimension::D2Array,
        )
    };
    // View volume, Sun shadows, and a front with five lighting uniforms
    // and two charts lent as storage. Film also samples the existing depth.
    let mut view: Vec<_> = (0..3).map(|i| binding::uniform(i, f, 0)).collect();
    view.push(texture(3, f));
    let mut environment: Vec<_> = (0..5).map(|i| binding::uniform(i, f, 0)).collect();
    environment.extend((5..12).map(|i| texture(i, f)));
    environment.extend((12..14).map(|i| binding::storage(i, f, true, 0)));
    let water = declaration(true).input_entries();
    let film = film_declaration(true).input_entries();
    let check = |field: &[BindGroupLayoutEntry], inputs: &[BindGroupLayoutEntry]| {
        let groups = [view.as_slice(), environment.as_slice(), inputs, field];
        let count = StageBindings::count(groups, f);
        assert!(
            StageBindings::fit_every_stage(&groups, &limits),
            "{count:?}"
        );
        assert!(count.uniform_buffers + count.storage_buffers <= 20);
        count
    };
    let rain = Rain::bindings();
    let rain_resources = StageBindings::count([rain.as_slice()], f);
    assert_eq!(
        rain_resources.storage_buffers + rain_resources.uniform_buffers,
        0
    );
    assert_eq!(rain_resources.sampled_textures, 1);
    let streaks = Rain::streak_bindings();
    let inputs = super::super::rain_streaks_declaration().input_entries();
    let fragment = check(&streaks, &inputs);
    let vertex = StageBindings::count([streaks.as_slice()], ShaderStages::VERTEX);
    assert_eq!(vertex.storage_buffers, 1);
    assert_eq!(fragment.storage_buffers, 2, "only the two lighting charts");
    for foam in [false, true] {
        for lens in [false, true] {
            for mirror in [false, true] {
                let mut field = vec![
                    binding::uniform(0, both, 0),
                    texture(1, both),
                    texture(2, both),
                    binding::sampler(3, both, wgpu::SamplerBindingType::Filtering),
                    binding::sampler(4, both, wgpu::SamplerBindingType::Filtering),
                ];
                field.extend(map_gpu::bindings(both));
                field.push(binding::storage(18, both, true, 0));
                field.extend(Interaction::sample_layout(7, both));
                field.push(crate::optics::uniform(f));
                if foam {
                    field.extend(Foam::sample_layout());
                    field.push(texture(12, f));
                }
                field.extend(rain);
                if lens {
                    field.extend(cut_gpu::Buffers::render_bindings());
                    field.extend(History::layout());
                }
                let groups: [&[_]; 3] = [&view, &environment, &water];
                if mirror {
                    field.extend(Mirrors::layout());
                    let count =
                        StageBindings::count(groups.into_iter().chain([field.as_slice()]), f);
                    if count.sampled_textures > 16 {
                        Mirrors::pack_depth(&mut field);
                    }
                }
                let lens_field =
                    fit_receiver(&mut field, groups, &limits, true, foam).expect("connected draw");
                let surface_counts = check(&field, &water);
                if let Some(full) = lens_field.filter(|_| lens) {
                    assert!(
                        cut_gpu::Buffers::render_bindings()
                            .iter()
                            .all(|e| full.contains(e))
                    );
                }
                let mut tiles: Vec<_> = field
                    .iter()
                    .filter(|e| super::film_uses(e.binding, foam))
                    .copied()
                    .collect();
                tiles.push(thrum_render::wetness::PreparedWetness::layout(
                    WET_GROUND_BINDING,
                ));
                let film_counts = check(&tiles, &film);
                assert!(!field.iter().any(|e| e.binding == WET_GROUND_BINDING));
                assert!(!tiles.iter().any(|e| matches!(e.binding, 2 | 36 | 37)));
                eprintln!(
                    "shore {foam} lens {lens} mirror {mirror} surface {surface_counts:?} film {film_counts:?}"
                );
            }
        }
    }
}
