//! Every model shader compiles on every vertex stage and scene.

use wgpu::naga;

use super::{CASTER, FORWARD, SECONDARY, SURFACE};
use crate::skin::draw as skin;

/// Rigid, then skinned from a palette, once per frame and from pose rows: `(textured,
/// preskinned)`.
const SKINS: [Option<(bool, bool)>; 4] = [
    None,
    Some((false, false)),
    Some((false, true)),
    Some((true, false)),
];

fn validate(name: &str, source: &str) {
    let module = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
}

/// Compile a model on `scene` with one of the vertex stages, which `turn` picks.
pub(crate) fn validate_scene(name: &str, scene: &str, secondary: bool, turn: usize) {
    let skinned = SKINS[turn % SKINS.len()];
    let vertex = match skinned {
        None => crate::draw::cooked_vertex_source(scene),
        Some((textured, preskinned)) => skin::vertex_source(scene, textured, preskinned),
    };
    let entries = if secondary { SECONDARY } else { FORWARD };
    validate(
        &format!("{name}, skin {skinned:?}"),
        &format!("{scene}\n{vertex}\n{SURFACE}\n{entries}"),
    );
}

/// The scene variants are met one by one where the material hooks are.
#[test]
fn model_shaders_compile_on_every_vertex_stage() {
    for wanted in ["Scene", "SecondaryScene"] {
        let (name, scene) = thrum_render::composed_sources()
            .into_iter()
            .find(|(name, _)| *name == wanted)
            .expect("a composed scene");
        for turn in 0..SKINS.len() {
            validate_scene(name, &scene, wanted == "SecondaryScene", turn);
        }
    }
    for skinned in SKINS {
        let (group, vertex) = match skinned {
            None => (
                "1",
                format!(
                    "{}\n{}",
                    include_str!("../../shadow.wgsl"),
                    include_str!("../../material/model_rigid_caster.wgsl")
                ),
            ),
            Some((textured, preskinned)) => (
                "2",
                format!(
                    "{}\n{}",
                    skin::caster_source(textured, preskinned),
                    skin::masked_caster_source(textured, preskinned)
                ),
            ),
        };
        validate(
            &format!("masked caster {skinned:?}"),
            &format!("const MODEL_GROUP: u32 = {group}u;\n{CASTER}\n{vertex}"),
        );
    }
}
