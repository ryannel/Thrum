use wgpu::naga;

use super::*;
use crate::{abi::TextureClasses, shaders::Shader, shaders::light_variants};

fn laid(pattern: Pattern) -> Laid {
    Laid {
        pattern,
        colours: [[0.5, 0.25, 0.125], [0.0, 0.0, 1.0]],
        size: 0.2,
        turn: 0.5,
        tall: 1.0,
        age: 0.25,
        layer: 3,
        lie: Lie {
            scale: [2.0, 3.0, 0.5],
            shift: [1.0, -2.0, 0.25],
            wrap: [6.0, 3.0],
            body: Body::Box,
            seed: 7,
            ..Lie::default()
        },
    }
}

/// Parse and check a shader as the device would.
fn sound_shader(name: &str, source: &str) {
    let module = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
}

#[test]
fn every_scene_can_ask_what_is_laid_on_a_surface() {
    for variant in light_variants() {
        let variant = crate::shaders::SceneVariant {
            laid: true,
            ..variant
        };
        for (name, shader, fragments) in [
            (
                "main",
                Shader::Scene(variant),
                ["fragment", "shadowed_fragment"],
            ),
            (
                "secondary",
                Shader::SecondaryScene(variant),
                ["secondary_fragment", "secondary_shadowed_fragment"],
            ),
        ] {
            let source = shader.source();
            for plain in ["vertex", "compacted_vertex"].into_iter().chain(fragments) {
                assert_eq!(entry(plain, false), plain);
                let own = entry(plain, true);
                assert!(own != plain && source.contains(&format!("fn {own}(")));
            }
            sound_shader(name, &source);
        }
        let plain = variant.contributed(Shader::Scene, String::new());
        assert!(
            !plain.contains("laid"),
            "contributions bring their own materials"
        );
    }
}

#[test]
fn the_grains_are_sound_shaders() {
    sound_shader("grain", &Shader::LaidGrain.source());
    sound_shader("halve", &Shader::LaidGrainHalving.source());
}

#[test]
fn a_row_holds_its_pattern_and_the_colour_it_has_from_far_off() {
    let row = laid(Pattern::Checks).on(MaterialRecord {
        surface: [1.0, 0.5, 0.0, 1.0],
        ..MaterialRecord::default()
    });
    assert!(sound(&row));
    assert_eq!(row.flags[1] >> 24, Pattern::Checks as u32);
    assert_eq!(row.texture_layers[1], 2.0_f32.to_bits());
    assert_eq!(row.texture_layers[3], 3 | BOX << 8 | 7 << 16);
    assert!((row.base_rgba[0] - 0.25).abs() < 1e-6);
    assert!((row.surface[1] - 0.5).abs() < 1e-6);
    // Only a scene that was prepared for it takes such a row.
    let classes = TextureClasses::defaults(&wgpu::Limits::default()).expect("one layer of each");
    assert!(crate::synthetic::live_materials::pack(&row, &classes, true).is_ok());
    assert!(crate::synthetic::live_materials::pack(&row, &classes, false).is_err());
}

#[test]
fn a_row_with_a_place_that_is_no_number_is_refused() {
    let mut row = laid(Pattern::Brick);
    row.lie.shift[1] = f32::NAN;
    assert!(!sound(&row.on(MaterialRecord::default())));
}
