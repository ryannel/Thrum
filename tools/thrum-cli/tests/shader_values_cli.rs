//! A sprite shader's `Inputs` in the tool (RENDER-2D WP15): the catalog's typed constant for
//! each field, the check's refusals with their file, line and column, and the values a reload
//! keeps. That a misused constant does not compile is proved by `ShaderInputs::set`'s
//! `compile_fail` examples in the SDK.

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

use thrum_render::sprite::{SpriteShader, SpriteShaderValue, pack_shader_inputs};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "thrum-shader-values-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        drop(fs::remove_dir_all(&path));
        fs::create_dir_all(path.join("assets")).expect("scratch assets");
        Self(path)
    }

    fn shader(&self, name: &str, text: &str) {
        fs::write(self.0.join("assets").join(name), text).expect("write the shader");
    }

    fn catalog(&self) -> Result<String, String> {
        thrum_cli::asset_catalog(&self.0.join("assets"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

const SHADE: &str = "fn shade_sprite(sample: SpriteSample) -> vec4<f32> {
    return sample.color * inputs.level;
}
";

const DUSK: &str = "struct Inputs {
    level: f32,
    drift: vec2<f32>,
    glow: vec3<f32>,
    tint: vec4<f32>,
}

fn shade_sprite(sample: SpriteSample) -> vec4<f32> {
    let pulse = 0.5 + 0.5 * sin(thrum.time + thrum.scene_time);
    return sample.color * inputs.level * pulse + inputs.tint * inputs.glow.x * inputs.drift.y;
}
";

#[test]
fn each_field_of_inputs_is_a_typed_constant_beside_the_shaders_own() {
    let scratch = Scratch::new();
    scratch.shader("dusk.wgsl", DUSK);
    let catalog = scratch
        .catalog()
        .unwrap_or_else(|finding| panic!("{finding}"));
    // A long line is broken as rustfmt has it.
    let lines = catalog.split_whitespace().collect::<Vec<_>>().join(" ");
    for line in [
        "pub const DUSK: ::thrum::ShaderAsset = ::thrum::ShaderAsset::new(\"dusk\");",
        "pub mod r#dusk {",
        "pub const LEVEL: ::thrum::ShaderInput<f32> = ::thrum::__derive::shader_input(\"dusk\", \"level\");",
        "pub const DRIFT: ::thrum::ShaderInput<[f32; 2]> = ::thrum::__derive::shader_input(\"dusk\", \"drift\");",
        "pub const GLOW: ::thrum::ShaderInput<[f32; 3]> = ::thrum::__derive::shader_input(\"dusk\", \"glow\");",
        "pub const TINT: ::thrum::ShaderInput<[f32; 4]> = ::thrum::__derive::shader_input(\"dusk\", \"tint\");",
    ] {
        assert!(lines.contains(line), "missing {line} in\n{catalog}");
    }
}

#[test]
fn a_shader_with_no_inputs_has_only_its_own_constant() {
    let scratch = Scratch::new();
    scratch.shader(
        "plain.wgsl",
        "fn shade_sprite(sample: SpriteSample) -> vec4<f32> { return sample.color; }\n",
    );
    let catalog = scratch
        .catalog()
        .unwrap_or_else(|finding| panic!("{finding}"));
    assert!(catalog.contains("pub const PLAIN: ::thrum::ShaderAsset"));
    assert!(!catalog.contains("mod r#plain"), "{catalog}");
    assert!(!catalog.contains("ShaderInput"), "{catalog}");
}

/// Each refusal names the file, the line and the column of what it refuses.
#[test]
fn the_check_refuses_what_the_engine_cannot_bind_at_its_place() {
    let seventeen = (0..17).fold(String::new(), |mut text, n| {
        use std::fmt::Write as _;
        let _ = writeln!(text, "    f{n}: f32,");
        text
    });
    let cases = [
        (
            "a field of another type",
            format!("struct Inputs {{\n    level: f32,\n    count: i32,\n}}\n{SHADE}"),
            3,
            5,
            "count",
        ),
        (
            "a matrix",
            format!("struct Inputs {{\n  level: f32, frame: mat4x4<f32>,\n}}\n{SHADE}"),
            2,
            15,
            "frame",
        ),
        (
            "a seventeenth field",
            format!("struct Inputs {{\n{seventeen}}}\n{SHADE}"),
            18,
            5,
            "more than 16",
        ),
        (
            "a second struct named Inputs",
            format!("struct Inputs {{ level: f32 }}\n\n  struct Inputs {{ other: f32 }}\n{SHADE}"),
            3,
            3,
            "one struct named Inputs",
        ),
        (
            "a binding of the file's own",
            format!(
                "struct Inputs {{ level: f32 }}\n@group(0) @binding(15) var<uniform> mine: Inputs;\n{SHADE}"
            ),
            2,
            1,
            "binding",
        ),
        (
            "a global of the file's own",
            format!("struct Inputs {{ level: f32 }}\nvar<private> mine: f32;\n{SHADE}"),
            2,
            1,
            "binding or global",
        ),
    ];
    for (case, text, line, column, words) in cases {
        let scratch = Scratch::new();
        scratch.shader("bad.wgsl", &text);
        let refused = scratch.catalog().expect_err(&format!("{case} is refused"));
        let place = format!("bad.wgsl:{line}:{column}: T0617");
        assert!(
            refused.contains(&place) && refused.contains(words),
            "{case}: expected {place} and {words:?} in {refused}"
        );
    }
}

/// The renderer packs a picture's values in the layout of the shader it draws with, by name
/// and width, so a reload whose Inputs gained one field and lost another keeps the value of
/// every field that kept its name and type.
#[test]
fn a_reload_keeps_the_value_of_every_field_that_kept_its_name_and_type() {
    let before = SpriteShader::new(
        "assets/dusk.wgsl",
        &format!(
            "struct Inputs {{ level: f32, gone: vec2<f32>, tint: vec4<f32>, kind: f32 }}\n{SHADE}"
        ),
    )
    .expect("the first edition");
    let after = SpriteShader::new(
        "assets/dusk.wgsl",
        &format!(
            "struct Inputs {{ added: vec3<f32>, tint: vec4<f32>, level: f32, kind: vec2<f32> }}\n{SHADE}"
        ),
    )
    .expect("the saved edition");
    let values = [
        SpriteShaderValue {
            name: "level",
            components: 1,
            value: [0.5, 0.0, 0.0, 0.0],
        },
        SpriteShaderValue {
            name: "gone",
            components: 2,
            value: [7.0, 8.0, 0.0, 0.0],
        },
        SpriteShaderValue {
            name: "tint",
            components: 4,
            value: [0.1, 0.2, 0.3, 0.4],
        },
        SpriteShaderValue {
            name: "kind",
            components: 1,
            value: [9.0, 0.0, 0.0, 0.0],
        },
    ];
    let read = |shader: &SpriteShader, name: &str| {
        let mut block = [0_u8; 256];
        pack_shader_inputs(shader.inputs(), &values, &mut block);
        let field = shader
            .inputs()
            .iter()
            .find(|field| field.name == name)
            .expect("a field");
        (0..usize::from(field.components))
            .map(|index| {
                let at = field.offset as usize + 4 * index;
                f32::from_le_bytes(block[at..at + 4].try_into().expect("four bytes"))
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(read(&before, "level"), [0.5]);
    assert_eq!(read(&before, "gone"), [7.0, 8.0]);
    assert_eq!(read(&before, "kind"), [9.0]);
    // The saved edition moved level and tint, added a field and retyped kind.
    assert_eq!(read(&after, "level"), [0.5]);
    assert_eq!(read(&after, "tint"), [0.1, 0.2, 0.3, 0.4]);
    assert_eq!(read(&after, "added"), [0.0; 3]);
    assert_eq!(read(&after, "kind"), [0.0; 2]);
    assert_eq!(
        after
            .inputs()
            .iter()
            .map(|field| (field.name.as_str(), field.offset))
            .collect::<Vec<_>>(),
        [("added", 0), ("tint", 16), ("level", 32), ("kind", 40)]
    );
}
