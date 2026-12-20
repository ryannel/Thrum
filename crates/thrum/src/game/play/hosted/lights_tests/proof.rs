//! RENDER-2D WP13's proof game, written against `thrum`'s public API alone. The Metal device
//! test (`crates/thrum/src/game/play/hosted/lights_tests.rs`) and the Chrome record build this
//! same file. Its sheet is WP9's, `crates/thrum/tests/fixtures/sprite_looks/looks`: `white` is
//! opaque white and `dot` a green square in a clear cell.
//!
//! The camera shows exactly 20 by 10 units, so a 640 by 320 picture has 32 pixels a unit. Three
//! scenes hold the same sprites over a grey background:
//!
//! - `Lit` declares a dark ambient colour. Its mover carries a `Light2d` and strides 8 units a
//!   tick. A frame function sets the ambient colour to white in every fourth half tick and
//!   draws a light with no entity two half ticks later.
//! - `Plain` declares no lighting and its mover carries the same `Light2d`.
//! - `Bare` declares no lighting and its mover carries no light.
#![allow(dead_code, reason = "each build reads the parts it proves")]

use thrum::prelude::*;

use super::rules;

/// The lit scene.
#[derive(Scene, Default)]
pub struct Lit;
/// A scene that is not lit, whose mover carries a light.
#[derive(Scene, Default)]
pub struct Plain;
/// A scene that is not lit, whose mover carries none.
#[derive(Scene, Default)]
pub struct Bare;

/// Ticks a second.
pub const RATE: u32 = 10;
/// The background's linear colour.
pub const BACKGROUND: [f32; 3] = [0.5, 0.5, 0.5];
/// The lit scene's ambient colour.
pub const AMBIENT: Color = Color::rgb(0.035, 0.055, 0.1);
/// The light drawn with no entity.
pub const FLASH: [f32; 3] = [0.6, 0.6, 0.6];
/// Output pixels per world unit at the proof extent.
pub const DENSITY: f32 = 32.0;
/// The proof extent.
pub const EXTENT: [u32; 2] = [640, 320];

/// Which half tick since the scene's entry a picture shows. Each picture at a quarter past a
/// tick is an even half tick, and at three quarters an odd one.
#[expect(
    clippy::cast_possible_truncation,
    reason = "half ticks of a short proof fit"
)]
pub fn half_tick(in_scene: f32) -> i64 {
    (in_scene * RATE as f32 * 2.0).floor() as i64
}

/// Whether a picture's frame function sets the ambient colour to white.
pub const fn white(half: i64) -> bool {
    half.rem_euclid(4) == 0
}

/// Whether a picture's frame function draws the light with no entity.
pub const fn flash(half: i64) -> bool {
    half.rem_euclid(4) == 2
}

/// A world place of the rules' table, in drawing units.
#[expect(
    clippy::cast_precision_loss,
    reason = "the places are small whole numbers"
)]
pub fn world(at: [i32; 2]) -> [f32; 2] {
    at.map(|value| value as f32)
}

fn night(frame: Frame, mut lighting: Screen<'_, Lighting2d>, mut draw: Draw2d<'_>) {
    let half = half_tick(frame.in_scene());
    lighting.ambient = if white(half) { Color::WHITE } else { AMBIENT };
    if flash(half) {
        let [r, g, b] = FLASH;
        let _ = draw.light(
            Light2d::point(Color::rgb(r, g, b), 1.5).inner(0.75),
            vec2(rules::at::FLASH[0], rules::at::FLASH[1]),
        );
    }
}

fn common<S: thrum::SceneType>(scene: &mut Scene<S>) {
    let [r, g, b] = BACKGROUND;
    scene.background(Color::rgb(r, g, b));
    scene.camera(Camera2d::exactly(20.0, 10.0));
    scene.rules(rules::stride);
    scene.each_frame(night);
}

/// The lit scene.
pub fn lit(scene: &mut Scene<Lit>) {
    scene.lighting(Lighting2d::ambient(AMBIENT));
    scene.on_enter(rules::spawn_lit);
    common(scene);
}

/// The scene that is not lit, with the light.
pub fn plain(scene: &mut Scene<Plain>) {
    scene.on_enter(rules::spawn_lit);
    common(scene);
}

/// The scene that is not lit, without the light.
pub fn bare(scene: &mut Scene<Bare>) {
    scene.on_enter(rules::spawn_dark);
    common(scene);
}

/// The proof game with its three scenes, `Lit` first unless `first` names another, with its
/// checked rules module where it is hosted.
pub fn game(rules: Option<thrum::RulesModule>, first: &str) -> Game {
    let mut game = Game::new("Lights");
    if let Some(rules) = rules {
        game = game.add(rules);
    }
    let game = game.max_entities(32).tick_rate(RATE);
    match first {
        "Plain" => game.scene(plain).scene(lit).scene(bare),
        "Bare" => game.scene(bare).scene(lit).scene(plain),
        _ => game.scene(lit).scene(plain).scene(bare),
    }
}
