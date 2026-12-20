//! WP12.1: what the CPU decides for a lit 2D scene, with no device.
use super::{GpuLight, LightPacker, SpriteCone, SpriteLight};
use crate::sprite::{SpriteShader, SpriteView};
use std::mem::{offset_of, size_of};

#[expect(
    clippy::cast_possible_truncation,
    reason = "the packing's own f32 rounding of a view-relative place"
)]
fn relative(light: &SpriteLight) -> [f32; 2] {
    [0, 1].map(|axis| (light.position[axis] - VIEW.centre[axis]) as f32)
}
use wgpu::naga::{
    self, TypeInner,
    front::wgsl,
    valid::{Capabilities, ValidationFlags, Validator},
};

const EXTENT: [u32; 2] = [200, 100];
const VIEW: SpriteView = SpriteView {
    centre: [1000.0, -40.0],
    pixels_per_unit: 10.0,
};

fn light(x: f64, y: f64, radius: f32) -> SpriteLight {
    SpriteLight::point(
        [VIEW.centre[0] + x, VIEW.centre[1] + y],
        [1.0, 0.5, 0.25],
        radius,
    )
}

#[test]
fn lit_scene_cpu_packs_the_first_256_of_300_in_order_and_counts_44_dropped() {
    let mut packer = LightPacker::new(256);
    let lights: Vec<_> = (0..300)
        .map(|index| {
            light(
                f64::from(index % 20) - 9.5,
                f64::from(index / 20) * 0.5 - 3.5,
                1.0,
            )
        })
        .collect();
    let storage = (packer.packed.as_ptr(), packer.packed.capacity());
    let counts = packer.pack(&lights, VIEW, EXTENT);
    assert_eq!(
        (counts.packed, counts.dropped, counts.out_of_view),
        (256, 44, 0)
    );
    for (packed, given) in packer.packed().iter().zip(&lights) {
        assert_eq!(packed.centre, relative(given), "packed in the order given");
    }
    assert_eq!(
        (packer.packed.as_ptr(), packer.packed.capacity()),
        storage,
        "the first picture packs into the storage reserved when the scene is prepared"
    );
    // A second picture of 300 reuses the first's storage.
    let second: Vec<_> = lights.iter().rev().copied().collect();
    let counts = packer.pack(&second, VIEW, EXTENT);
    assert_eq!((counts.packed, counts.dropped), (256, 44));
    assert_eq!((packer.packed.as_ptr(), packer.packed.capacity()), storage);
    assert_eq!(packer.packed()[0].centre, relative(&second[0]));
}

#[test]
fn lit_scene_cpu_skips_a_light_wholly_outside_the_view_and_packs_one_on_its_edge() {
    // The view is 20 by 10 world units about its centre.
    let mut packer = LightPacker::new(256);
    let outside = light(10.0 + 2.0 + 0.01, 0.0, 2.0);
    let above = light(0.0, -(5.0 + 2.0 + 0.5), 2.0);
    let crossing = light(10.0 + 1.0, 0.0, 2.0);
    let corner = light(10.5, 5.5, 2.0);
    let counts = packer.pack(&[outside, crossing, above, corner], VIEW, EXTENT);
    assert_eq!(
        (counts.packed, counts.out_of_view, counts.dropped),
        (2, 2, 0)
    );
    assert_eq!(packer.packed()[0].centre, [11.0, 0.0]);
    assert_eq!(packer.packed()[1].centre, [10.5, 5.5]);
    // Lights out of view take none of the capacity.
    let mut packer = LightPacker::new(1);
    let counts = packer.pack(&[outside, outside, crossing], VIEW, EXTENT);
    assert_eq!(
        (counts.packed, counts.out_of_view, counts.dropped),
        (1, 2, 0)
    );
}

#[test]
fn lit_scene_cpu_drops_a_light_that_is_not_valid() {
    let mut packer = LightPacker::new(8);
    let mut nan = light(0.0, 0.0, 1.0);
    nan.colour[1] = f32::NAN;
    let empty = light(0.0, 0.0, 0.0);
    let mut cone = light(0.0, 0.0, 1.0);
    cone.cone = Some(SpriteCone {
        direction: 0.0,
        angle: 0.0,
    });
    let counts = packer.pack(&[nan, empty, cone, light(0.0, 0.0, 1.0)], VIEW, EXTENT);
    assert_eq!((counts.packed, counts.dropped), (1, 3));
}

fn struct_layout(module: &naga::Module, name: &str) -> (u32, Vec<u32>) {
    module
        .types
        .iter()
        .find_map(|(_, ty)| match &ty.inner {
            TypeInner::Struct { members, span } if ty.name.as_deref() == Some(name) => {
                Some((*span, members.iter().map(|member| member.offset).collect()))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{name} in the light pass's WGSL"))
}

#[test]
fn lit_scene_cpu_light_record_has_the_shader_structs_size_and_offsets() {
    let source = crate::shaders::Shader::SpriteLights.source();
    let module = wgsl::parse_str(&source).expect("valid light pass WGSL");
    let (size, offsets) = struct_layout(&module, "SpriteLight");
    assert_eq!(size as usize, size_of::<GpuLight>());
    let expected = [
        offset_of!(GpuLight, colour),
        offset_of!(GpuLight, centre),
        offset_of!(GpuLight, direction),
        offset_of!(GpuLight, radius),
        offset_of!(GpuLight, inner),
        offset_of!(GpuLight, cone),
    ];
    assert_eq!(
        offsets
            .iter()
            .map(|offset| *offset as usize)
            .collect::<Vec<_>>(),
        expected
    );
    assert_eq!(size_of::<GpuLight>(), 48);
}

fn validate(name: &str, source: &str, entries: &[&str]) {
    let module = wgsl::parse_str(source).unwrap_or_else(|why| panic!("{name}: {why}"));
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .unwrap_or_else(|why| panic!("{name}: {}", why.emit_to_string(source)));
    for entry in entries {
        assert!(
            module.entry_points.iter().any(|point| point.name == *entry),
            "{name} declares {entry}"
        );
    }
}

#[test]
fn lit_scene_cpu_lit_sprite_shader_validates_alone_and_with_a_games_shader() {
    validate(
        "lit sprite shader",
        &crate::shaders::Shader::SpriteLit.source(),
        &["vertex", "fragment", "fragment_lit"],
    );
    validate(
        "light pass",
        &crate::shaders::Shader::SpriteLights.source(),
        &["vertex", "fragment"],
    );
    let hook = "fn shade_sprite(sample: SpriteSample) -> vec4<f32> {\n    \
                return vec4(sample.color.rgb * vec3(0.5, 1.0, 0.25), sample.color.a);\n}\n";
    validate(
        "lit sprite shader with a game's shader",
        &SpriteShader::compose_lit(hook),
        &["vertex", "shade_world_sprite", "shade_world_sprite_lit"],
    );
    // A game's shader is checked in its lit composition as well as its plain one.
    let shader = SpriteShader::new("dusk.wgsl", hook).expect("a valid game shader");
    assert!(
        shader
            .lit_source()
            .ends_with("return lit_colour(shade_world(input), input.row_index, input.clip);\n}\n")
    );
    // The scene that is not lit compiles the module it always did, with no light term.
    let plain = crate::shaders::Shader::Sprite.source();
    assert!(!plain.contains("light_buffer") && !plain.contains("lit_colour"));
}

#[test]
fn lit_scene_cpu_counts_the_output_pixels_its_lights_cover_inside_the_view() {
    // The view is 20 by 10 world units at 10 pixels a unit. A light of radius 1 in the
    // middle covers 20 by 20 pixels; one of radius 2 whose centre lies a unit past the
    // right edge covers the 10 by 40 pixels of its quad inside the view; one out of view
    // covers none.
    let mut packer = LightPacker::new(8);
    let counts = packer.pack(
        &[
            light(0.0, 0.0, 1.0),
            light(11.0, 0.0, 2.0),
            light(30.0, 0.0, 2.0),
        ],
        VIEW,
        EXTENT,
    );
    assert_eq!((counts.packed, counts.out_of_view), (2, 1));
    assert!((counts.covered_pixels - 800.0).abs() < 1e-9, "{counts:?}");
}
