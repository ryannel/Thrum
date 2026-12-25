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
    for (name, secondary) in [("Scene", false), ("SecondaryScene", true)] {
        let scene = thrum_render::composed_source(name);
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

#[test]
fn the_box_round_a_posed_copy_is_where_its_joints_took_it() {
    let mut data: Vec<Row> = Vec::new();
    data.extend(rows(Mat4::from_translation(Vec3::new(10.0, 0.0, 0.0))));
    data.resize(COPY_ROWS, [0.0; 4]);
    data[COPY_ROWS - 1][2] = f32::from_bits(u32::try_from(COPY_ROWS).unwrap());
    data.extend(rows(Mat4::IDENTITY));
    data.extend(rows(Mat4::from_translation(Vec3::new(0.0, 5.0, 0.0))));
    let vertex = |x: f32, weights: [f32; 4]| SkinVertex {
        position: [x, 0.0, 0.0],
        joints: [0, 1, 0, 0],
        weights,
        ..SkinVertex::default()
    };
    let vertices = [
        vertex(0.0, [1.0, 0.0, 0.0, 0.0]),
        vertex(2.0, [0.5, 0.5, 0.0, 0.0]),
    ];
    let filled = posed_box(&data, 0, &vertices).unwrap();
    assert_eq!(filled.corners(), [[10.0, 0.0, 0.0], [12.0, 2.5, 0.0]]);
    assert!(posed_box(&data[..COPY_ROWS], 0, &vertices).is_none());
}
