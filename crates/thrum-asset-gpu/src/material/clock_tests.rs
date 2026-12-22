//! WP5.1: the documented scroll and the legacy hook compile in every hooked variant, and the
//! unhooked source never sees the clock.

use std::collections::BTreeSet;

use wgpu::naga;

use super::{combine, cooked_scene};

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

/// Each distinct forward source the scene composes that has the material hook point.
fn scenes() -> Vec<(bool, String)> {
    let mut seen = BTreeSet::new();
    thrum_render::composed_sources()
        .into_iter()
        .filter_map(|(name, source)| {
            let secondary = match name {
                "SecondaryScene" => true,
                "Scene" | "Scene soft Sun" => false,
                _ => return None,
            };
            seen.insert(source.to_string())
                .then(|| (secondary, source.into_owned()))
        })
        .collect()
}

#[test]
fn the_documented_scroll_and_a_legacy_hook_compile_in_every_hooked_variant() {
    let scroll = documented_scroll();
    assert!(scroll.contains("fract(at.uv.y - 0.25 * cooked_simulation_seconds()) < 0.125"));
    let scenes = scenes();
    assert!(scenes.iter().any(|(secondary, _)| *secondary));
    assert!(scenes.iter().any(|(secondary, _)| !secondary));
    // Validate on every core: the debug build takes seconds for the four hundred-odd sources.
    let threads = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    let compiled: usize = std::thread::scope(|scope| {
        let workers: Vec<_> = scenes
            .chunks(scenes.len().div_ceil(threads))
            .enumerate()
            .map(|(chunk, part)| {
                let scroll = scroll.as_str();
                scope.spawn(move || {
                    let mut compiled = 0;
                    for (offset, (secondary, scene)) in part.iter().enumerate() {
                        for detail in [false, true] {
                            let composed = cooked_scene(scene, detail, *secondary, false);
                            for (hook, source) in [("scroll", scroll), ("legacy", LEGACY)] {
                                let combined = combine(&composed, source).expect("one hook point");
                                let name = format!(
                                    "scene {chunk}.{offset} secondary {secondary} detail {detail} {hook}"
                                );
                                assert_eq!(
                                    combined.text.matches("@group(2) @binding(12)").count(),
                                    1,
                                    "{name}"
                                );
                                validate(&name, &combined.text);
                                compiled += 1;
                            }
                        }
                    }
                    compiled
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| worker.join().expect("validation worker"))
            .sum()
    });
    assert_eq!(compiled, scenes.len() * 4);
    eprintln!(
        "{compiled} hooked variants of {} scene sources compiled",
        scenes.len()
    );
}

#[test]
fn the_unhooked_source_never_declares_or_reads_the_clock() {
    for (secondary, scene) in scenes() {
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
    }
}
