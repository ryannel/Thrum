//! Shared scenes for the WP17.2 (Metal) and WP17.3 (Chrome WebGPU) particle proof game.
#![allow(dead_code, reason = "each build reads the parts it proves")]

use thrum::{NewGame, RulesModule, prelude::*};

use super::rules;

pub const EXTENT: [u32; 2] = [640, 480];
pub const DENSITY: f32 = 32.0;

pub const BURST8: EffectAsset = EffectAsset::new("effects/burst8");
pub const SHEET_FRAME: EffectAsset = EffectAsset::new("effects/sheet_frame");
pub const GLOW_DOT: EffectAsset = EffectAsset::new("effects/glow_dot");
pub const ALPHA_DOT: EffectAsset = EffectAsset::new("effects/alpha_dot");
pub const LAYER1_DOT: EffectAsset = EffectAsset::new("effects/layer1_dot");
pub const LIT_DOT: EffectAsset = EffectAsset::new("effects/lit_dot");
pub const UNLIT_DOT: EffectAsset = EffectAsset::new("effects/unlit_dot");
pub const BENCH_1K: EffectAsset = EffectAsset::new("effects/bench_1k");
pub const BENCH_4K: EffectAsset = EffectAsset::new("effects/bench_4k");
pub const BENCH_16K: EffectAsset = EffectAsset::new("effects/bench_16k");

pub const AMBIENT: Color = Color::rgb(0.2, 0.25, 0.35);

#[derive(Scene, Default)]
pub struct Burst8;

#[derive(Scene, Default)]
pub struct SheetFrame;

#[derive(Scene, Default)]
pub struct GlowAndAlpha;

#[derive(Scene, Default)]
pub struct Layers;

#[derive(Scene, Default)]
pub struct LitParticles;

#[derive(Scene, Default)]
pub struct Bench1k;

#[derive(Scene, Default)]
pub struct Bench4k;

#[derive(Scene, Default)]
pub struct Bench16k;

#[derive(Default)]
struct Fired(bool);

fn fire_once(mut fired: Screen<'_, Fired>, effect: EffectAsset, at: Vec2, mut draw: Draw2d<'_>) {
    if !fired.0 {
        fired.0 = true;
        draw.burst(effect, at);
    }
}

fn burst8_frame(fired: Screen<'_, Fired>, draw: Draw2d<'_>) {
    fire_once(fired, BURST8, Vec2::ZERO, draw);
}

fn sheet_frame_frame(fired: Screen<'_, Fired>, draw: Draw2d<'_>) {
    fire_once(fired, SHEET_FRAME, Vec2::ZERO, draw);
}

fn glow_and_alpha_frame(mut fired: Screen<'_, Fired>, mut draw: Draw2d<'_>) {
    if !fired.0 {
        fired.0 = true;
        draw.burst(GLOW_DOT, vec2(-4, 0));
        draw.burst(ALPHA_DOT, vec2(4, 0));
    }
}

fn layers_frame(mut fired: Screen<'_, Fired>, mut draw: Draw2d<'_>) {
    if !fired.0 {
        fired.0 = true;
        draw.burst(LAYER1_DOT, vec2(-3, 0));
        draw.burst(LAYER1_DOT, vec2(3, 0));
    }
}

fn lit_particles_frame(mut fired: Screen<'_, Fired>, mut draw: Draw2d<'_>) {
    if !fired.0 {
        fired.0 = true;
        draw.burst(LIT_DOT, vec2(-3, 0));
        draw.burst(UNLIT_DOT, vec2(3, 0));
    }
}

fn bench_1k_frame(fired: Screen<'_, Fired>, draw: Draw2d<'_>) {
    fire_once(fired, BENCH_1K, Vec2::ZERO, draw);
}

fn bench_4k_frame(fired: Screen<'_, Fired>, draw: Draw2d<'_>) {
    fire_once(fired, BENCH_4K, Vec2::ZERO, draw);
}

fn bench_16k_frame(fired: Screen<'_, Fired>, draw: Draw2d<'_>) {
    fire_once(fired, BENCH_16K, Vec2::ZERO, draw);
}

fn burst8_scene(scene: &mut Scene<Burst8>) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(20.0, 15.0));
    scene.each_frame(burst8_frame);
}

fn sheet_frame_scene(scene: &mut Scene<SheetFrame>) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(20.0, 15.0));
    scene.each_frame(sheet_frame_frame);
}

fn glow_and_alpha_scene(scene: &mut Scene<GlowAndAlpha>) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(20.0, 15.0));
    scene.on_enter(rules::spawn_backdrop);
    scene.each_frame(glow_and_alpha_frame);
}

fn layers_scene(scene: &mut Scene<Layers>) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(20.0, 15.0));
    scene.on_enter(rules::spawn_layers);
    scene.each_frame(layers_frame);
}

fn lit_particles_scene(scene: &mut Scene<LitParticles>) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(20.0, 15.0));
    scene.lighting(Lighting2d::ambient(AMBIENT));
    scene.each_frame(lit_particles_frame);
}

fn bench_1k_scene(scene: &mut Scene<Bench1k>) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(20.0, 15.0));
    scene.max_particles(16_384);
    scene.each_frame(bench_1k_frame);
}

fn bench_4k_scene(scene: &mut Scene<Bench4k>) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(20.0, 15.0));
    scene.max_particles(16_384);
    scene.each_frame(bench_4k_frame);
}

fn bench_16k_scene(scene: &mut Scene<Bench16k>) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(20.0, 15.0));
    scene.max_particles(16_384);
    scene.each_frame(bench_16k_frame);
}

pub fn game(module: Option<RulesModule>, first: &str) -> Game {
    let mut builder = Game::new("ParticlesProof").component::<rules::LayerSprite>();
    if let Some(module) = module {
        builder = builder.add(module);
    }
    match first {
        "SheetFrame" => builder
            .scene(sheet_frame_scene)
            .scene(burst8_scene)
            .scene(glow_and_alpha_scene)
            .scene(layers_scene)
            .scene(lit_particles_scene)
            .scene(bench_1k_scene)
            .scene(bench_4k_scene)
            .scene(bench_16k_scene),
        "GlowAndAlpha" => builder
            .scene(glow_and_alpha_scene)
            .scene(burst8_scene)
            .scene(sheet_frame_scene)
            .scene(layers_scene)
            .scene(lit_particles_scene)
            .scene(bench_1k_scene)
            .scene(bench_4k_scene)
            .scene(bench_16k_scene),
        "Layers" => builder
            .scene(layers_scene)
            .scene(burst8_scene)
            .scene(sheet_frame_scene)
            .scene(glow_and_alpha_scene)
            .scene(lit_particles_scene)
            .scene(bench_1k_scene)
            .scene(bench_4k_scene)
            .scene(bench_16k_scene),
        "LitParticles" => builder
            .scene(lit_particles_scene)
            .scene(burst8_scene)
            .scene(sheet_frame_scene)
            .scene(glow_and_alpha_scene)
            .scene(layers_scene)
            .scene(bench_1k_scene)
            .scene(bench_4k_scene)
            .scene(bench_16k_scene),
        "Bench1k" => builder
            .scene(bench_1k_scene)
            .scene(burst8_scene)
            .scene(sheet_frame_scene)
            .scene(glow_and_alpha_scene)
            .scene(layers_scene)
            .scene(lit_particles_scene)
            .scene(bench_4k_scene)
            .scene(bench_16k_scene),
        "Bench4k" => builder
            .scene(bench_4k_scene)
            .scene(burst8_scene)
            .scene(sheet_frame_scene)
            .scene(glow_and_alpha_scene)
            .scene(layers_scene)
            .scene(lit_particles_scene)
            .scene(bench_1k_scene)
            .scene(bench_16k_scene),
        "Bench16k" => builder
            .scene(bench_16k_scene)
            .scene(burst8_scene)
            .scene(sheet_frame_scene)
            .scene(glow_and_alpha_scene)
            .scene(layers_scene)
            .scene(lit_particles_scene)
            .scene(bench_1k_scene)
            .scene(bench_4k_scene),
        _ => describe(builder),
    }
}

pub fn describe(builder: NewGame) -> Game {
    builder
        .component::<rules::LayerSprite>()
        .scene(burst8_scene)
        .scene(sheet_frame_scene)
        .scene(glow_and_alpha_scene)
        .scene(layers_scene)
        .scene(lit_particles_scene)
        .scene(bench_1k_scene)
        .scene(bench_4k_scene)
        .scene(bench_16k_scene)
}

/// Write the proof game's `.effect.ron` files into `assets_dir/effects/`.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_effects(assets_dir: &std::path::Path) -> std::io::Result<()> {
    let dir = assets_dir.join("effects");
    std::fs::create_dir_all(&dir)?;
    let files = [
        (
            "burst8.effect.ron",
            r#"Effect(
    count: 8,
    life: (1.0, 1.0),
    speed: (2.5, 4.5),
    direction: (0.0, 6.2831855),
    size: [(0.0, 0.5), (1.0, 0.5)],
    color: [
        (0.0, (1.0, 0.2, 0.1, 1.0)),
        (0.5, (0.2, 0.9, 0.3, 1.0)),
        (1.0, (0.1, 0.3, 1.0, 1.0)),
    ],
    layer: 2,
)"#,
        ),
        (
            "sheet_frame.effect.ron",
            r#"Effect(
    sprite: Frame("looks/corners"),
    count: 1,
    life: (2.0, 2.0),
    speed: (0.0, 0.0),
    size: [(0.0, 1.0), (1.0, 1.0)],
    color: [(0.0, (1.0, 1.0, 1.0, 1.0))],
    layer: 2,
)"#,
        ),
        (
            "glow_dot.effect.ron",
            r#"Effect(
    count: 1,
    life: (2.0, 2.0),
    speed: (0.0, 0.0),
    size: [(0.0, 0.8), (1.0, 0.8)],
    color: [(0.0, (0.3, 0.2, 0.1, 1.0))],
    glow: 1.0,
    layer: 2,
)"#,
        ),
        (
            "alpha_dot.effect.ron",
            r#"Effect(
    count: 1,
    life: (2.0, 2.0),
    speed: (0.0, 0.0),
    size: [(0.0, 0.8), (1.0, 0.8)],
    color: [(0.0, (0.0, 0.8, 0.2, 0.5))],
    glow: 0.0,
    layer: 2,
)"#,
        ),
        (
            "layer1_dot.effect.ron",
            r#"Effect(
    count: 1,
    life: (2.0, 2.0),
    speed: (0.0, 0.0),
    size: [(0.0, 0.8), (1.0, 0.8)],
    color: [(0.0, (0.1, 0.9, 0.1, 1.0))],
    layer: 1,
)"#,
        ),
        (
            "lit_dot.effect.ron",
            r#"Effect(
    count: 1,
    life: (2.0, 2.0),
    speed: (0.0, 0.0),
    size: [(0.0, 0.8), (1.0, 0.8)],
    color: [(0.0, (0.8, 0.6, 0.4, 1.0))],
    unlit: false,
    layer: 2,
)"#,
        ),
        (
            "unlit_dot.effect.ron",
            r#"Effect(
    count: 1,
    life: (2.0, 2.0),
    speed: (0.0, 0.0),
    size: [(0.0, 0.8), (1.0, 0.8)],
    color: [(0.0, (0.8, 0.6, 0.4, 1.0))],
    unlit: true,
    layer: 2,
)"#,
        ),
        (
            "bench_1k.effect.ron",
            r#"Effect(
    count: 1000,
    life: (10.0, 10.0),
    from: Rect(16.0, 12.0),
    speed: (0.5, 2.0),
    direction: (0.0, 6.2831855),
    gravity: (0.0, -2.0),
    drag: 0.5,
    size: [(0.0, 0.15), (1.0, 0.05)],
    color: [(0.0, (1.0, 0.8, 0.3, 1.0)), (1.0, (1.0, 0.2, 0.1, 0.0))],
)"#,
        ),
        (
            "bench_4k.effect.ron",
            r#"Effect(
    count: 4096,
    life: (10.0, 10.0),
    from: Rect(16.0, 12.0),
    speed: (0.5, 2.0),
    direction: (0.0, 6.2831855),
    gravity: (0.0, -2.0),
    drag: 0.5,
    size: [(0.0, 0.15), (1.0, 0.05)],
    color: [(0.0, (1.0, 0.8, 0.3, 1.0)), (1.0, (1.0, 0.2, 0.1, 0.0))],
)"#,
        ),
        (
            "bench_16k.effect.ron",
            r#"Effect(
    count: 16384,
    life: (10.0, 10.0),
    from: Rect(16.0, 12.0),
    speed: (0.5, 2.0),
    direction: (0.0, 6.2831855),
    gravity: (0.0, -2.0),
    drag: 0.5,
    size: [(0.0, 0.15), (1.0, 0.05)],
    color: [(0.0, (1.0, 0.8, 0.3, 1.0)), (1.0, (1.0, 0.2, 0.1, 0.0))],
)"#,
        ),
    ];
    for (name, body) in files {
        std::fs::write(dir.join(name), body)?;
    }
    Ok(())
}
