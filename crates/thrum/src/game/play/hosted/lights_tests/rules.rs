//! The rules of RENDER-2D WP13's proof game (`proof.rs` beside it): where each sprite and the
//! lamp stand, and how the lamp strides. They use whole numbers only, as rules must.

use thrum::prelude::*;

/// The entity whose light moves.
#[derive(Component)]
pub struct Mover;

/// World places of the readings, in whole units.
pub mod at {
    /// Two lit sprites with a gap of background between them, at x = -7.
    pub const LEFT: [i32; 2] = [-8, 3];
    pub const RIGHT: [i32; 2] = [-6, 3];
    /// A sprite marked unlit.
    pub const UNLIT: [i32; 2] = [-3, 3];
    /// An unlit sprite given a glow, over the background.
    pub const GLOW: [i32; 2] = [-1, 3];
    /// A lit sprite far from every light.
    pub const FAR: [i32; 2] = [8, 3];
    /// The mover strides between this place and `STRIDE` units to its right.
    pub const MOVER: [i32; 2] = [-9, -3];
    /// Where a frame function draws a light with no entity.
    pub const FLASH: [i32; 2] = [6, -3];
    /// How far the mover goes in a tick.
    pub const STRIDE: i32 = 8;
}

/// The lit sprites' colour.
pub const KNOWN: Color = Color::rgb(0.2, 0.4, 0.8);
/// The glow's colour.
pub const GLOW: Color = Color::rgb(0.25, 0.25, 0.25);
/// The mover's lamp.
pub const LAMP: Color = Color::rgb(1.0, 0.8, 0.5);

fn place(at: [i32; 2]) -> Transform2d {
    Transform2d::at(at[0], at[1])
}

fn spawn(entities: &mut Entities<'_>, lamp: bool) {
    let white = SpriteAsset::new("looks/white");
    let dot = SpriteAsset::new("looks/dot");
    for at in [at::LEFT, at::RIGHT, at::FAR] {
        entities.spawn((place(at), Sprite::new(white).tint(KNOWN)));
    }
    entities.spawn((place(at::UNLIT), Sprite::new(white).tint(KNOWN).unlit()));
    entities.spawn((
        place(at::GLOW),
        Sprite::new(white).tint(GLOW).glow(1.0).unlit(),
    ));
    let sprite = Sprite::new(dot).unlit();
    if lamp {
        entities.spawn((place(at::MOVER), sprite, Mover, Light2d::point(LAMP, 2)));
    } else {
        entities.spawn((place(at::MOVER), sprite, Mover));
    }
}

/// Every proof sprite in its place, and the mover with its lamp.
pub fn spawn_lit(mut entities: Entities<'_>) {
    spawn(&mut entities, true);
}

/// The same, with no lamp on the mover.
pub fn spawn_dark(mut entities: Entities<'_>) {
    spawn(&mut entities, false);
}

/// The mover goes `STRIDE` units one way and then back, so every tick moves it that far.
pub fn stride(mut movers: Query<'_, &mut Transform2d, With<Mover>>) {
    for at in &mut movers {
        let start = Num::from(at::MOVER[0]);
        at.position.x = if at.position.x > start {
            start
        } else {
            Num::from(at::MOVER[0] + at::STRIDE)
        };
    }
}
