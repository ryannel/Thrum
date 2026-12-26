//! Reflect the same WGSL recipes that the renderer uses to create its shader modules.

use std::{
    borrow::Cow,
    collections::BTreeSet,
    fs,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};

use thrum_render::{
    RecordLayout,
    synthetic::{SyntheticScene, SyntheticView},
};
use thrum_test_support::{composed, records};
use wgpu::naga::{
    front::wgsl::Frontend,
    valid::{Capabilities, ValidationFlags, Validator},
};

/// Bounded worker count matching `threads-required = 4` in `.config/nextest.toml`.
const VALIDATION_WORKERS: usize = 4;

/// The kit's record check, then naga's validation of the whole composed shader, which the renderer's check does
/// beyond reflection.
fn check<'a>(source: &str, name: &str, layouts: &'a [RecordLayout]) -> BTreeSet<&'a str> {
    let module = records::parse(name, source);
    let records = records::bound_module(&module, layouts);
    Validator::new(ValidationFlags::all(), Capabilities::all())
        .validate(&module)
        .unwrap_or_else(|err| panic!("{name}: {}", err.emit_to_string(source)));
    records
}

/// Run bound-record reflection and full Naga validation on every whole shader that holds something the ones
/// before it do not, across at most [`VALIDATION_WORKERS`] threads.
fn check_sources<'a>(
    sources: &[(&'a str, Cow<'a, str>)],
    layouts: &'a [RecordLayout],
) -> BTreeSet<&'a str> {
    let texts: Vec<&str> = sources.iter().map(|(_, source)| source.as_ref()).collect();
    let covering = composed::covering(&texts).into_iter();
    let distinct: Vec<(&str, &str)> = covering.map(|at| (sources[at].0, texts[at])).collect();

    let worker_count = VALIDATION_WORKERS.min(distinct.len().max(1));
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            let distinct = &distinct;
            let next = &next;
            handles.push(scope.spawn(move || {
                let mut frontend = Frontend::new();
                let mut validator = Validator::new(ValidationFlags::all(), Capabilities::all());
                let mut local_checked = BTreeSet::new();
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&(name, source)) = distinct.get(index) else {
                        break;
                    };
                    let module = frontend
                        .parse(source)
                        .unwrap_or_else(|err| panic!("{name}: {}", err.emit_to_string(source)));
                    local_checked.extend(records::bound_module(&module, layouts));
                    validator.reset();
                    validator
                        .validate(&module)
                        .unwrap_or_else(|err| panic!("{name}: {}", err.emit_to_string(source)));
                }
                local_checked
            }));
        }
        let mut checked = BTreeSet::new();
        for handle in handles {
            match handle.join() {
                Ok(local) => checked.extend(local),
                Err(payload) => std::panic::resume_unwind(payload),
            }
        }
        checked
    })
}

#[test]
fn all_production_buffer_structs_match_rust_records() {
    let layouts = thrum_render::record_layouts();
    let sources = thrum_render::composed_sources();
    let checked = check_sources(&sources, &layouts);
    assert_eq!(checked, layouts.iter().map(|layout| layout.name).collect());
    assert_eq!(
        checked.len(),
        layouts.len(),
        "duplicate host layout registration"
    );
    println!("Reflected {} host records", checked.len());
}

#[test]
fn production_shader_creation_goes_through_the_catalog() {
    fn check_directory(dir: &Path) {
        for entry in fs::read_dir(dir).expect("renderer source directory") {
            let path = entry.expect("renderer source entry").path();
            if path.is_dir() && path.file_name().is_some_and(|name| name != "tests") {
                check_directory(&path);
            }
            let Some(stem) = path.file_stem().and_then(|name| name.to_str()) else {
                continue;
            };
            if path.extension().is_some_and(|ext| ext == "rs")
                && stem != "shaders"
                && stem != "tests"
                && !stem.ends_with("_tests")
            {
                let source = fs::read_to_string(&path).expect("renderer source");
                assert!(
                    !source.contains("create_shader_module"),
                    "{} bypasses the reflected shader catalog",
                    path.display()
                );
            }
        }
    }
    check_directory(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
}

#[test]
#[should_panic(expected = "has no Rust Pod record")]
fn a_new_bound_struct_requires_a_host_record() {
    check(
        "struct Unknown { value: vec4<f32> }\n@group(2) @binding(0) var<uniform> probe: Unknown;",
        "probe",
        &thrum_render::record_layouts(),
    );
}

#[test]
#[should_panic(expected = "ViewRecord.padding scalar kind")]
fn a_same_size_type_change_fails() {
    let source = thrum_render::composed_source("Scene");
    let changed = source.replace(
        "hand: f32,\n    padding: u32",
        "hand: f32,\n    padding: i32",
    );
    assert_ne!(source, changed, "mutated the bound view declaration");
    check(&changed, "mutated scene", &thrum_render::record_layouts());
}

#[test]
fn synthetic_view_record_matches_scene_wgsl_layout_and_offsets() {
    let view = SyntheticView::perspective(
        [0.0, 2.0, 6.0],
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        1.0,
        16.0 / 9.0,
        0.1,
        100.0,
    )
    .expect("valid perspective synthetic view")
    .with_exposure(0.5)
    .expect("valid fixed exposure")
    .with_jitter_phase(7, [64, 32]);
    assert!(
        view.view_proj_columns()
            .into_iter()
            .flatten()
            .all(f32::is_finite)
    );
    assert_eq!(view.camera_position(), [0.0, 2.0, 6.0]);

    let scene = SyntheticScene::grid(2).expect("two-slot synthetic scene");
    let packed_instance = scene.instances[0]
        .pack(u32::try_from(scene.materials.len()).expect("material count fits u32"))
        .expect("packed instance record");

    let layouts = thrum_render::record_layouts();
    let source = thrum_render::composed_source("Scene");
    let checked = check(&source, "Scene", &layouts);
    assert!(checked.contains("ViewRecord"));
    assert!(checked.contains("ViewAuxRecord"));
    assert!(checked.contains("InstanceRecord"));

    let find_layout = |name: &str| {
        layouts
            .iter()
            .find(|layout| layout.name == name)
            .unwrap_or_else(|| panic!("missing host layout {name}"))
    };
    let view_record = find_layout("ViewRecord");
    assert_eq!(view_record.size, 240);
    assert_eq!(
        view_record
            .members
            .iter()
            .map(|member| (member.name, member.offset))
            .collect::<Vec<_>>(),
        vec![
            ("view_proj", 0),
            ("previous_view_proj", 64),
            ("camera_xyz_time", 128),
            ("pre_exposure_inv_exposure_jitter", 144),
            ("unjittered_view_proj", 160),
            ("mip_bias", 224),
            ("jitter_phase", 228),
            ("hand", 232),
            ("padding", 236),
        ]
    );

    let view_aux = find_layout("ViewAuxRecord");
    assert_eq!(view_aux.size, 144);
    assert_eq!(
        view_aux
            .members
            .iter()
            .map(|member| (member.name, member.offset))
            .collect::<Vec<_>>(),
        vec![
            ("inverse_view_proj", 0),
            ("viewport_inv_viewport", 64),
            ("near_far", 80),
            ("time", 96),
            ("flags", 112),
            ("subrectangle", 128),
        ]
    );

    let instance_record = find_layout("InstanceRecord");
    assert_eq!(packed_instance.len(), instance_record.size);
}

/// The view record is full, so there a moved field also makes the record larger. This one has as many
/// fields as its host's and is as large.
#[test]
#[should_panic(expected = "ProbeRecord.moved offset")]
fn a_moved_field_fails_by_its_offset_in_a_record_of_the_same_size() {
    #[repr(C)]
    struct ProbeRecord {
        kept: u32,
        moved: u32,
        tail: [u32; 2],
    }
    let layouts = [thrum_test_support::record!(ProbeRecord, kept, moved, tail)];
    let source = |moved: &str, tail: &str| {
        format!(
            "struct ProbeRecord {{ kept: u32, {moved}: u32, tail: {tail}, }}\n\
             @group(0) @binding(0) var<uniform> probe: ProbeRecord;\n"
        )
    };
    check(&source("moved", "vec2<u32>"), "the probe", &layouts);
    check(
        &source("@align(8) moved", "u32"),
        "the moved probe",
        &layouts,
    );
}

#[test]
#[should_panic(expected = "broken variant")]
fn a_function_body_validation_error_in_one_variant_fails_even_with_matching_declarations() {
    #[repr(C)]
    struct ProbeRecord {
        value: [f32; 4],
    }
    let layouts = [thrum_test_support::record!(ProbeRecord, value)];
    let valid = "struct ProbeRecord { value: vec4<f32>, }\n\
@group(0) @binding(0) var<uniform> probe_buf: ProbeRecord;\n\
fn probe() -> vec4<f32> { return probe_buf.value; }\n";
    let broken = "struct ProbeRecord { value: vec4<f32>, }\n\
@group(0) @binding(0) var<uniform> probe_buf: ProbeRecord;\n\
fn probe() -> vec4<f32> { return probe_buf.value.xyz; }\n";
    assert_eq!(
        check_sources(&[("valid variant", Cow::Borrowed(valid))], &layouts),
        BTreeSet::from(["ProbeRecord"])
    );
    let sources = [
        ("valid variant", Cow::Borrowed(valid)),
        ("broken variant", Cow::Borrowed(broken)),
    ];
    drop(check_sources(&sources, &layouts));
}
