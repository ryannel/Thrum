//! WP5.1 / WP13: the documented scroll and the legacy hook compile in every hooked variant,
//! and the unhooked source never sees the clock.

use std::collections::{BTreeMap, BTreeSet};

use thrum_render::contribution::{HookPointError, material_hook_point};
use wgpu::naga;

use super::{combine, combine_foliage, cooked_scene};

/// The `wgsl` example of this module's documentation that reads the clock, as published.
fn documented_scroll() -> String {
    let docs = include_str!("../material.rs")
        .lines()
        .filter_map(|line| line.strip_prefix("//!"))
        .map(|line| line.strip_prefix(' ').unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n");
    let example = docs
        .split("```wgsl\n")
        .skip(1)
        .filter_map(|block| block.split("```").next())
        .find(|block| block.contains("cooked_simulation_seconds()"))
        .expect("a documented clock example");
    example.into()
}

/// A hook written before the clock existed, building its own point with the three-argument
/// constructor.
const LEGACY: &str =
    "fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    let moved = CookedSurfacePoint(at.uv * 2.0, at.world, at.normal);
    out.roughness = mix(surface.roughness, 0.95, smoothstep(0.6, 0.9, moved.normal.y));
    return out;
}";

/// Declarations introduced by `cooked.wgsl`, `detail_*.wgsl` and `material.wgsl` that must not
/// collide with any unhooked composed scene source.
const COOKED_DECLARATIONS: &[&str] = &[
    "@group(2) @binding(6)",
    "@group(2) @binding(7)",
    "@group(2) @binding(8)",
    "@group(2) @binding(9)",
    "@group(2) @binding(10)",
    "@group(2) @binding(12)",
    "PlantSample",
    "PlantVertex",
    "plant_sample",
    "plant_mask",
    "plant_weight",
    "plant_position",
    "plant_sunk",
    "plant_alpha_cutoff",
    "plant_rejected",
    "plant_vertex",
    "CookedVertex",
    "cooked_octahedral",
    "cooked_vertex",
    "cooked_vertex_at",
    "CookedVolume",
    "cooked_density",
    "cooked_density_sampler",
    "cooked_volume",
    "CookedVolumeOutput",
    "cooked_volume_vertex",
    "cooked_density_at",
    "cooked_box_exit",
    "cooked_volume_fragment",
    "cooked_detail_chart",
    "cooked_detail_normal",
    "shade_cooked_detail",
    "cooked_detail_fragment",
    "cooked_detail_shadowed_fragment",
    "cooked_detail_secondary_fragment",
    "cooked_detail_secondary_shadowed_fragment",
    "CookedSurface",
    "CookedSurfacePoint",
    "cooked_clock",
    "cooked_simulation_seconds",
    "COOKED_GLUE_EXPONENT",
    "COOKED_GLUE_EMISSION_LIMIT",
    "cooked_glue_finite",
    "cooked_glue_finite3",
    "cooked_glue_finite4",
    "cooked_hooked_material",
    "cooked_surface",
];

/// Every struct in the composed scene shader that cooked/detail/hook WGSL references.
const SEAM_STRUCTS: &[&str] = &[
    "struct VertexOutput",
    "struct MaterialRecord",
    "struct ViewRecord",
    "struct LightRecord",
    "struct FragmentOutput",
    "struct OpaqueFragmentOutput",
    "struct SecondaryOpaqueOutput",
    "struct ShadowReceiver",
];

/// Every function in the composed scene shader that cooked/detail/hook WGSL calls.
const SEAM_FUNCTIONS: &[&str] = &[
    "fn read_material(",
    "fn read_surface_material(",
    "fn shade_material(",
    "fn opaque_fragment_output(",
    "fn secondary_fragment_output(",
    "fn unshadowed_receiver(",
    "fn forward_shadow_receiver(",
    "fn outside_secondary_clip(",
    "fn shadow_tangent_surface(",
    "fn ambient_source(",
    "fn aerial_colour(",
    "fn scene_storage_scale(",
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

/// Each distinct hook-bearing composed scene source (`SecondaryScene` and every primary `Scene*`
/// forward source carrying `material_hook_point`).
fn scenes() -> Vec<(bool, &'static str, String)> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (name, source) in thrum_render::composed_sources() {
        let is_scene = name == "SecondaryScene" || name == "Scene" || name.starts_with("Scene ");
        match material_hook_point(&source) {
            Ok(_) => {
                assert!(is_scene, "unexpected hook-bearing composed source `{name}`");
                let secondary = name == "SecondaryScene";
                if seen.insert((secondary, source.as_ref().to_owned())) {
                    out.push((secondary, name, source.into_owned()));
                }
            }
            Err(HookPointError::Duplicate(count)) => {
                panic!("composed source `{name}` has {count} material hook points");
            }
            Err(HookPointError::Missing) => {
                assert!(
                    !is_scene,
                    "composed scene source `{name}` is missing its material hook point"
                );
            }
        }
    }
    out
}

fn extract_block(source: &str, header: &str, end_char: char) -> String {
    let Some(start) = source.find(header) else {
        return String::new();
    };
    let rest = &source[start..];
    let Some(end) = rest.find(end_char) else {
        return String::new();
    };
    rest[..=end].trim().to_owned()
}

fn extract_hook_enclosing_fn(source: &str, hook_start: usize) -> String {
    let before = &source[..hook_start];
    let fn_start = before.rfind("\nfn ").map_or(0, |index| index + 1);
    let rest = &source[fn_start..];
    let mut depth = 0usize;
    let mut seen_open = false;
    let mut end = rest.len();
    for (index, ch) in rest.char_indices() {
        match ch {
            '{' => {
                depth += 1;
                seen_open = true;
            }
            '}' => {
                depth = depth.saturating_sub(1);
                if seen_open && depth == 0 {
                    end = index + 1;
                    break;
                }
            }
            _ => {}
        }
    }
    rest[..end].trim().to_owned()
}

/// Compiler-relevant interface presented by a composed scene source to cooked/detail/hook WGSL.
///
/// Two hook-bearing scene sources with the same `SceneSeamKey` and no declaration collisions
/// expose identical extensions, `@group(2)` bindings, hook call-site, referenced structs,
/// uniforms, function signatures and `cooked_vertex_source` branch to `cooked_scene` and
/// `combine`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct SceneSeamKey {
    secondary: bool,
    traced_vertex: bool,
    enables: Vec<String>,
    group2_bindings: Vec<String>,
    hook_enclosing_fn: String,
    structs: Vec<String>,
    globals: Vec<String>,
    fn_sigs: Vec<String>,
}

fn scene_seam_key(secondary: bool, source: &str) -> SceneSeamKey {
    let point = material_hook_point(source).expect("one hook point");
    let traced_vertex = source.contains("fn shadow_tangent_surface(");
    let mut enables = Vec::new();
    let mut group2_bindings = Vec::new();
    let mut view_decl = String::new();
    let mut light_decl = String::new();
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("enable ") {
            enables.push(trimmed.to_owned());
        }
        if trimmed.contains("@group(2)") {
            group2_bindings.push(trimmed.to_owned());
        }
        if view_decl.is_empty() && trimmed.contains("var<uniform> view:") {
            view_decl = trimmed.to_owned();
        }
        if light_decl.is_empty() && trimmed.contains("var<uniform> light:") {
            light_decl = trimmed.to_owned();
        }
    }
    let structs = SEAM_STRUCTS
        .iter()
        .map(|header| extract_block(source, header, '}'))
        .collect();
    let fn_sigs = SEAM_FUNCTIONS
        .iter()
        .map(|header| extract_block(source, header, '{'))
        .collect();
    SceneSeamKey {
        secondary,
        traced_vertex,
        enables,
        group2_bindings,
        hook_enclosing_fn: extract_hook_enclosing_fn(source, point.start),
        structs,
        globals: vec![view_decl, light_decl],
        fn_sigs,
    }
}

fn assert_no_cooked_collisions(name: &str, source: &str) {
    // Fast pre-filter: every cooked/detail/hook identifier carries one of these prefixes,
    // and @group(2) bindings 8..=10 and 12 are checked via the `@group(2) @binding(` check.
    let maybe_ident = source.contains("cooked_")
        || source.contains("Cooked")
        || source.contains("COOKED_GLUE_")
        || source.contains("plant_")
        || source.contains("Plant");
    if maybe_ident {
        for symbol in COOKED_DECLARATIONS {
            assert!(
                !source.contains(symbol),
                "unhooked composed scene `{name}` already contains `{symbol}`"
            );
        }
    } else {
        for binding in [
            "@group(2) @binding(6)",
            "@group(2) @binding(7)",
            "@group(2) @binding(8)",
            "@group(2) @binding(9)",
            "@group(2) @binding(10)",
            "@group(2) @binding(12)",
        ] {
            assert!(
                !source.contains(binding),
                "unhooked composed scene `{name}` already contains `{binding}`"
            );
        }
    }
}

struct SeamClass<'a> {
    representative: &'a (bool, &'static str, String),
    members: usize,
}

/// Verify every hook-bearing composed scene source at the seam and group them into
/// compiler-equivalent representatives for `naga` validation.
fn seam_representatives<'a>(
    scenes: &'a [(bool, &'static str, String)],
    hooks: &[(&str, &str)],
) -> BTreeMap<SceneSeamKey, SeamClass<'a>> {
    let mut classes: BTreeMap<SceneSeamKey, SeamClass<'a>> = BTreeMap::new();
    for entry in scenes {
        let (secondary, name, scene) = entry;
        assert_no_cooked_collisions(name, scene);
        for detail in [false, true] {
            let composed = cooked_scene(scene, detail, *secondary, false);
            for (hook_name, source) in hooks {
                let combined = combine(&composed, source).expect("one hook point");
                assert_eq!(
                    combined.text.matches("@group(2) @binding(12)").count(),
                    1,
                    "scene `{name}` secondary {secondary} detail {detail} {hook_name}"
                );
            }
        }
        for (hook_name, source) in hooks {
            let combined = combine_foliage(scene, source).expect("one foliage hook point");
            assert_eq!(
                combined.text.matches("@group(2) @binding(12)").count(),
                1,
                "foliage scene `{name}` secondary {secondary} {hook_name}"
            );
        }
        let key = scene_seam_key(*secondary, scene);
        classes
            .entry(key)
            .and_modify(|class| class.members += 1)
            .or_insert(SeamClass {
                representative: entry,
                members: 1,
            });
    }
    classes
}

#[test]
fn the_documented_scroll_and_a_legacy_hook_compile_in_every_hooked_variant() {
    let scroll = documented_scroll();
    assert!(scroll.contains("fract(at.uv.y - 0.25 * cooked_simulation_seconds()) < 0.125"));
    let hooks = [("scroll", scroll.as_str()), ("legacy", LEGACY)];
    let scenes = scenes();
    assert!(scenes.iter().any(|(secondary, _, _)| *secondary));
    assert!(scenes.iter().any(|(secondary, _, _)| !secondary));

    let classes = seam_representatives(&scenes, &hooks);
    let mapped: usize = classes.values().map(|class| class.members).sum();
    assert_eq!(mapped, scenes.len());
    assert!(classes.keys().any(|key| key.secondary));
    assert!(classes.keys().any(|key| !key.secondary));
    assert!(classes.keys().any(|key| key.traced_vertex));
    assert!(classes.keys().any(|key| !key.traced_vertex));

    let mut validated = 0usize;
    for (class_index, (key, class)) in classes.iter().enumerate() {
        let (secondary, scene_name, scene) = class.representative;
        for detail in [false, true] {
            let composed = cooked_scene(scene, detail, *secondary, false);
            for (hook_name, source) in hooks {
                let combined = combine(&composed, source).expect("one hook point");
                let label = format!(
                    "class {class_index} ({scene_name}, {} members, traced {}) secondary {secondary} detail {detail} {hook_name}",
                    class.members, key.traced_vertex
                );
                assert_eq!(
                    combined.text.matches("@group(2) @binding(12)").count(),
                    1,
                    "{label}"
                );
                validate(&label, &combined.text);
                validated += 1;
            }
        }
        for (hook_name, source) in hooks {
            let combined = combine_foliage(scene, source).expect("one foliage hook point");
            let label = format!(
                "class {class_index} ({scene_name}, {} members, traced {}) secondary {secondary} foliage {hook_name}",
                class.members, key.traced_vertex
            );
            assert_eq!(
                combined.text.matches("@group(2) @binding(12)").count(),
                1,
                "{label}"
            );
            validate(&label, &combined.text);
            validated += 1;
        }
    }
    assert_eq!(validated, classes.len() * 6);
    eprintln!(
        "{validated} hooked variants validated across {} seam classes covering {} hook-bearing scene sources",
        classes.len(),
        scenes.len()
    );
}

#[test]
fn the_unhooked_source_never_declares_or_reads_the_clock() {
    for (secondary, _, scene) in scenes() {
        for detail in [false, true] {
            let composed = cooked_scene(&scene, detail, secondary, false);
            let unhooked = format!(
                "{composed}\n{}",
                crate::draw::cooked_vertex_source(&composed)
            );
            assert!(!unhooked.contains("cooked_clock"));
            assert!(!unhooked.contains("cooked_simulation_seconds"));
            assert!(!unhooked.contains("@group(2) @binding(12)"));
        }
        let unhooked_foliage = format!(
            "{scene}\n{}\n{}\n{}",
            crate::draw::cooked_vertex_source(&scene),
            crate::draw::foliage::WIND,
            crate::draw::foliage::FORWARD,
        );
        assert!(!unhooked_foliage.contains("cooked_clock"));
        assert!(!unhooked_foliage.contains("cooked_simulation_seconds"));
        assert!(!unhooked_foliage.contains("@group(2) @binding(12)"));
    }
}
