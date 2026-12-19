//! RENDER-2D WP9's proof game, written against `thrum`'s public API alone. The Metal device
//! test (`crates/thrum/src/game/play/hosted/sprite_looks_tests.rs`) and the Chrome record
//! build this same file. Its sheet is `looks.png` in `crates/thrum/tests/fixtures/sprite_looks/looks`:
//! `corners` is grey with a red top-left and a blue top-right corner, `white` is opaque white
//! and `dot` is a green middle.
//!
//! Its rules, where each sprite stands and how the movers stride, are `rules.rs` beside it,
//! which a hosted game declares as its `crate::rules` and this file reaches as `super::rules`.
//!
//! The camera shows exactly 20 by 10 units, so a 640 by 320 picture has 32 pixels a unit and
//! one unit of sprite is 32 pixels. The rows of the picture, from the top:
//!
//! - y = 3: dressed entities. A quarter turn, a top-to-bottom mirror, a squash, an alpha over
//!   the black background, an alpha in the entity's own colour, and each alpha over an opaque
//!   sprite of a known colour.
//! - y = 0: the same looks drawn with no entity, and the layer reading: a red entity with a
//!   larger green sprite drawn under it and a smaller blue one drawn over it.
//! - y = -3: two entities that move 8 units a tick. One is dressed with a turn, a mirror and an
//!   alpha in every picture; a green dot is drawn at the other's shown pose in every picture.
#![allow(dead_code, reason = "each build reads the parts it proves")]

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

use thrum::prelude::*;

use super::rules::{self, FADED, FOLLOWED, LAYERED, MIRRORED, MOVING, Role, SQUASHED, TURNED};

/// Grey with a red top-left and a blue top-right corner.
pub const CORNERS: SpriteAsset = SpriteAsset::new("looks/corners");
/// Opaque white.
pub const WHITE: SpriteAsset = SpriteAsset::new("looks/white");
/// A green square in the middle of a clear cell.
pub const DOT: SpriteAsset = SpriteAsset::new("looks/dot");
/// The opaque underlay's linear colour, as `rules::KNOWN` gives it.
pub const KNOWN: [f32; 3] = [0.2, 0.4, 0.8];
/// Output pixels per world unit at the proof extent.
pub const DENSITY: f32 = 32.0;
/// The proof extent.
pub const EXTENT: [u32; 2] = [640, 320];

/// A world place of the rules' table, in drawing units.
#[expect(
    clippy::cast_precision_loss,
    reason = "the places are small whole numbers"
)]
pub fn world(at: [i32; 2]) -> [f32; 2] {
    at.map(|value| value as f32)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn dress(roles: Query<'_, (Entity, &Role)>, mut shown: Shown<'_, Sprite>) {
    for (entity, role) in &roles {
        let mut sprite = shown.of(entity);
        match role.0 {
            TURNED => sprite.turn(FRAC_PI_2),
            MIRRORED => sprite.flip_y(true),
            SQUASHED => sprite.scale_xy(2.0, 0.5),
            FADED => sprite.alpha(0.5),
            MOVING => {
                sprite.turn(FRAC_PI_4);
                sprite.flip_x(true);
                sprite.alpha(0.5);
            }
            _ => {}
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn draw(roles: Query<'_, (&Role, &Pose2d)>, mut draw: Draw2d<'_>) {
    let point = |at: [f32; 2]| vec2(at[0], at[1]);
    let place = |at: [i32; 2]| vec2(at[0], at[1]);
    let _ = draw
        .sprite(CORNERS, place(rules::at::DRAWN_TURNED))
        .turn(FRAC_PI_2);
    let _ = draw
        .sprite(CORNERS, place(rules::at::DRAWN_MIRRORED))
        .flip_y(true);
    let _ = draw
        .sprite(WHITE, place(rules::at::DRAWN_SQUASHED))
        .scale_xy(2.0, 0.5);
    let _ = draw.sprite(WHITE, place(rules::at::DRAWN_FADED)).alpha(0.5);
    let green = Color::rgb(0.0, 1.0, 0.0);
    let blue = Color::rgb(0.0, 0.0, 1.0);
    for (role, pose) in &roles {
        match role.0 {
            LAYERED => {
                let at = point(pose.position);
                let _ = draw.sprite(WHITE, at).tint(green).scale(1.5).layer(-1);
                let _ = draw.sprite(WHITE, at).tint(blue).scale(0.5).layer(1);
            }
            FOLLOWED => {
                let _ = draw.sprite(DOT, point(pose.position)).layer(1);
            }
            _ => {}
        }
    }
}

/// The proof scene.
pub fn scene(scene: &mut Scene) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(20.0, 10.0));
    scene.on_enter(rules::spawn);
    scene.rules(rules::stride);
    scene.each_frame(dress);
    scene.each_frame(draw);
}

/// The proof game at ten ticks a second, with its checked rules module where it is hosted.
pub fn game(rules: Option<thrum::RulesModule>) -> Game {
    let mut game = Game::new("Sprite looks");
    if let Some(rules) = rules {
        game = game.add(rules);
    }
    game.max_entities(32).tick_rate(10).scene(scene)
}
