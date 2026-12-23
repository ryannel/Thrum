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

/// Declarations introduced by `cooked.wgsl`, `detail_*.wgsl`, `model*.wgsl` and `material.wgsl` that must not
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
    "plant_coloured",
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
    "model_cutout",
    "ModelSurface",
    "model_mapped_normal",
    "model_surface",
    "shade_model",
    "model_fragment",
    "model_shadowed_fragment",
    "model_secondary_fragment",
    "model_secondary_shadowed_fragment",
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

/// Every struct in the composed scene shader that cooked/detail/hook/model WGSL references.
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

/// The uniforms of the composed scene shader that cooked/detail/hook/model WGSL reads.
const SEAM_GLOBALS: &[&str] = &[
    "var<uniform> view:",
    "var<uniform> light:",
    "var<uniform> scene_exposure:",
];

/// Every function in the composed scene shader that cooked/detail/hook/model WGSL calls.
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

/// Byte offsets of `binding`, which starts with `@`. The one-character search is several times
/// faster than a substring search over the thousand-odd scene sources.
fn bindings<'a>(source: &'a str, binding: &'a str) -> impl Iterator<Item = usize> + 'a {
    assert!(binding.starts_with('@'));
    source
        .match_indices('@')
        .map(|(at, _)| at)
        .filter(move |at| source[*at..].starts_with(binding))
}

/// The declaration a line opens, after any attributes on the same line.
fn declaration(line: &str) -> &str {
    if line.starts_with('@') {
        ["fn ", "var<"]
            .iter()
            .find_map(|keyword| line.find(keyword))
            .map_or(line, |at| &line[at..])
    } else {
        line
    }
}

/// `rest` up to its first `end_char`, or an empty string.
fn block(rest: &str, end_char: char) -> String {
    rest.find(end_char)
        .map_or_else(String::new, |end| rest[..=end].trim().to_owned())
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
    let mut globals = vec![String::new(); SEAM_GLOBALS.len()];
    let mut structs = vec![String::new(); SEAM_STRUCTS.len()];
    let mut fn_sigs = vec![String::new(); SEAM_FUNCTIONS.len()];
    let mut start = 0;
    // One pass over the lines finds everything the key holds.
    for raw in source.split_inclusive('\n') {
        let line = raw.trim();
        let open = declaration(line);
        let rest =
            &source[start + (raw.len() - raw.trim_start().len()) + (line.len() - open.len())..];
        start += raw.len();
        if line.starts_with("enable ") {
            enables.push(line.to_owned());
        }
        if line.starts_with('@') && line.contains("@group(2)") {
            group2_bindings.push(line.to_owned());
        }
        let slot = |headers: &[&str], found: &[String]| {
            headers
                .iter()
                .position(|header| open.starts_with(header))
                .filter(|index| found[*index].is_empty())
        };
        if open.starts_with("var<") {
            if let Some(index) = slot(SEAM_GLOBALS, &globals) {
                globals[index] = line.to_owned();
            }
        } else if open.starts_with("struct ") {
            if let Some(index) = slot(SEAM_STRUCTS, &structs) {
                structs[index] = block(rest, '}');
            }
        } else if open.starts_with("fn ")
            && let Some(index) = slot(SEAM_FUNCTIONS, &fn_sigs)
        {
            fn_sigs[index] = block(rest, '{');
        }
    }
    SceneSeamKey {
        secondary,
        traced_vertex,
        enables,
        group2_bindings,
        hook_enclosing_fn: extract_hook_enclosing_fn(source, point.start),
        structs,
        globals,
        fn_sigs,
    }
}

fn assert_no_cooked_collisions(name: &str, source: &str) {
    // Every cooked, detail, model and hook identifier holds one of these fragments, so a scene
    // without them needs only its `@group(2)` bindings compared.
    let maybe_ident = ["ooked", "COOKED_GLUE_", "lant", "model_", "ModelSurface"]
        .iter()
        .any(|fragment| source.contains(fragment));
    let taken = |symbol: &str| {
        if symbol.starts_with("@group(2)") {
            bindings(source, symbol).next().is_some()
        } else {
            maybe_ident && source.contains(symbol)
        }
    };
    for symbol in COOKED_DECLARATIONS {
        assert!(
            !taken(symbol),
            "unhooked composed scene `{name}` already contains `{symbol}`"
        );
    }
}

fn clock_bindings(source: &str) -> usize {
    bindings(source, "@group(2) @binding(12)").count()
}

struct SeamClass<'a> {
    representative: &'a (bool, &'static str, String),
    members: usize,
}

/// Threads the scene and validation work is spread over; `.config/nextest.toml` reserves them.
const WORKERS: usize = 4;

/// Check one scene source at the seam and return its key.
///
/// Every scene is combined once for each path. The detail text only adds to the plain text and
/// each hook is appended whole, so the class loop's other combinations repeat this count.
fn check_scene(
    (secondary, name, scene): &(bool, &'static str, String),
    hook: &str,
) -> SceneSeamKey {
    assert_no_cooked_collisions(name, scene);
    let composed = cooked_scene(scene, true, *secondary, false);
    for (path, combined) in [
        ("rigid", combine(&composed, hook)),
        ("foliage", combine_foliage(scene, hook)),
    ] {
        assert_eq!(
            clock_bindings(&combined.expect("one hook point").text),
            1,
            "{path} scene `{name}` secondary {secondary}"
        );
    }
    scene_seam_key(*secondary, scene)
}

/// Verify every hook-bearing composed scene source at the seam and group them into
/// compiler-equivalent representatives for `naga` validation.
fn seam_representatives<'a>(
    scenes: &'a [(bool, &'static str, String)],
    hook: &str,
) -> BTreeMap<SceneSeamKey, SeamClass<'a>> {
    let keys: Vec<SceneSeamKey> = std::thread::scope(|scope| {
        let workers: Vec<_> = scenes
            .chunks(scenes.len().div_ceil(WORKERS).max(1))
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .iter()
                        .map(|scene| check_scene(scene, hook))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers.into_iter().flat_map(joined).collect()
    });
    let mut classes: BTreeMap<SceneSeamKey, SeamClass<'a>> = BTreeMap::new();
    for (key, entry) in keys.into_iter().zip(scenes) {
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

/// A worker's result, or its own panic.
fn joined<T>(worker: std::thread::ScopedJoinHandle<'_, T>) -> T {
    worker
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// Validate one class's representative with every hook, rigid (plain and detail) and foliage.
fn validate_class(
    class_index: usize,
    key: &SceneSeamKey,
    class: &SeamClass<'_>,
    hooks: &[(&str, &str)],
) -> usize {
    let (secondary, scene_name, scene) = class.representative;
    let label = |variant: &str| {
        format!(
            "class {class_index} ({scene_name}, {} members, traced {}) secondary {secondary} {variant}",
            class.members, key.traced_vertex
        )
    };
    let mut validated = 0;
    let mut check = |label: &str, text: &str| {
        assert_eq!(clock_bindings(text), 1, "{label}");
        validate(label, text);
        validated += 1;
    };
    for detail in [false, true] {
        let composed = cooked_scene(scene, detail, *secondary, false);
        for (hook_name, source) in hooks {
            let combined = combine(&composed, source).expect("one hook point");
            check(
                &label(&format!("detail {detail} {hook_name}")),
                &combined.text,
            );
        }
    }
    for (hook_name, source) in hooks {
        let combined = combine_foliage(scene, source).expect("one foliage hook point");
        check(&label(&format!("foliage {hook_name}")), &combined.text);
    }
    // A model's own materials have no hook point, so they never read the clock.
    crate::draw::model::tests::validate_scene(&label("model"), scene, *secondary, class_index);
    validated
}

#[test]
fn the_documented_scroll_and_a_legacy_hook_compile_in_every_hooked_variant() {
    let scroll = documented_scroll();
    assert!(scroll.contains("fract(at.uv.y - 0.25 * cooked_simulation_seconds()) < 0.125"));
    let hooks = [("scroll", scroll.as_str()), ("legacy", LEGACY)];
    let scenes = scenes();
    assert!(scenes.iter().any(|(secondary, _, _)| *secondary));
    assert!(scenes.iter().any(|(secondary, _, _)| !secondary));

    let classes = seam_representatives(&scenes, &scroll);
    let mapped: usize = classes.values().map(|class| class.members).sum();
    assert_eq!(mapped, scenes.len());
    assert!(classes.keys().any(|key| key.secondary));
    assert!(classes.keys().any(|key| !key.secondary));
    assert!(classes.keys().any(|key| key.traced_vertex));
    assert!(classes.keys().any(|key| !key.traced_vertex));

    let classes: Vec<_> = classes.iter().enumerate().collect();
    let validated: usize = std::thread::scope(|scope| {
        let workers: Vec<_> = classes
            .chunks(classes.len().div_ceil(WORKERS))
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .iter()
                        .map(|(index, (key, class))| validate_class(*index, key, class, &hooks))
                        .sum::<usize>()
                })
            })
            .collect();
        workers.into_iter().map(joined).sum()
    });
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
        let unhooked_foliage = crate::draw::foliage::forward_source(
            &scene,
            &crate::draw::cooked_vertex_source(&scene),
        );
        assert!(!unhooked_foliage.contains("cooked_clock"));
        assert!(!unhooked_foliage.contains("cooked_simulation_seconds"));
        assert!(!unhooked_foliage.contains("@group(2) @binding(12)"));
    }
}
