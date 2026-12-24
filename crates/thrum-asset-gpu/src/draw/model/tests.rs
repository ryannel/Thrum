//! Every model shader compiles on every vertex stage and scene.

use wgpu::naga;

use super::{CASTER, FORWARD, SECONDARY, SURFACE, joined};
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

/// Seventy-eight parts made 1,476 draws in nineteen Sun layers before their solid ones were joined.
#[test]
fn a_sun_layer_draws_a_models_solid_parts_as_one() {
    let part = |cutout, at: u32| (cutout, at * 30..at * 30 + 30, at..at + 1);
    let ranges = |parts: &[(bool, std::ops::Range<u32>, std::ops::Range<u32>)], casts| {
        joined(parts.iter().cloned(), casts)
            .map(|piece| (piece.part, piece.indices, piece.meshlets))
            .collect::<Vec<_>>()
    };
    let solid: Vec<_> = (0..78).map(|at| part(false, at)).collect();
    assert_eq!(ranges(&solid, true), [(0, 0..2_340, 0..78)]);
    assert_eq!(
        ranges(&solid, false).len(),
        78,
        "a camera sees each material"
    );
    // A cutout needs its own texels, and a gap in the buffer belongs to nobody.
    let mixed = [
        part(false, 0),
        part(false, 1),
        part(true, 2),
        part(false, 3),
        part(false, 5),
    ];
    assert_eq!(
        ranges(&mixed, true),
        [
            (0, 0..60, 0..2),
            (2, 60..90, 2..3),
            (3, 90..120, 3..4),
            (4, 150..180, 5..6),
        ]
    );
}
