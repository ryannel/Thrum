use wgpu::naga;

use super::*;
use crate::draw::model;

fn validate(name: &str, source: &str) -> naga::Module {
    let module = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
    module
}

#[test]
fn the_shaders_compile_on_each_scene_and_as_casters() {
    for (wanted, secondary) in [("Scene", false), ("SecondaryScene", true)] {
        let (name, scene) = thrum_render::composed_sources()
            .into_iter()
            .find(|(name, _)| *name == wanted)
            .expect("a composed scene");
        let entries = if secondary {
            model::SECONDARY
        } else {
            model::FORWARD
        };
        let vertex = forward_source(&scene);
        validate(
            name,
            &format!("{scene}\n{vertex}\n{}\n{entries}", model::SURFACE),
        );
    }
    let module = validate("casters", &caster_source());
    let names: Vec<_> = module.entry_points.iter().map(|it| &it.name).collect();
    assert_eq!(names, ["live_mesh_caster", "live_skin_caster"]);
    validate(
        "masked casters",
        &format!(
            "const MODEL_GROUP: u32 = 2u;\n{}\n{}\n{MASKED}",
            model::CASTER,
            caster_source()
        ),
    );
}

#[test]
fn a_frustum_keeps_what_a_view_can_see() {
    let view = glam::camera::rh::proj::directx::perspective(1.0, 1.0, 0.1, 100.0)
        * glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO, Vec3::Y);
    let frustum = Frustum::new(view.to_cols_array_2d());
    for (centre, seen) in [
        (Vec3::ZERO, true),
        (Vec3::new(0.0, 0.0, 7.0), false),
        (Vec3::new(3.0, 0.0, 0.0), true),
        (Vec3::new(4.5, 0.0, 0.0), false),
        (Vec3::new(0.0, 0.0, -120.0), false),
    ] {
        assert_eq!(frustum.sees(centre, Vec3::splat(0.5)), seen, "{centre}");
    }
}

#[test]
fn a_matrix_becomes_its_rows() {
    let matrix = Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0));
    assert_eq!(rows(matrix).map(|[.., w]| w), [1.0, 2.0, 3.0]);
}
