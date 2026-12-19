//! The rules of RENDER-2D WP9's proof game (`game.rs` beside it): where each sprite stands and
//! how the two movers stride. They use whole numbers only, as rules must.

use thrum::prelude::*;

/// What a frame function does to an entity.
#[derive(Component)]
pub struct Role(pub u8);

pub const TURNED: u8 = 1;
pub const MIRRORED: u8 = 2;
pub const SQUASHED: u8 = 3;
pub const FADED: u8 = 4;
pub const MOVING: u8 = 5;
pub const FOLLOWED: u8 = 6;
pub const LAYERED: u8 = 7;

/// World places of the readings, in whole units.
pub mod at {
    pub const TURNED: [i32; 2] = [-8, 3];
    pub const MIRRORED: [i32; 2] = [-6, 3];
    pub const SQUASHED: [i32; 2] = [-3, 3];
    pub const FADED: [i32; 2] = [0, 3];
    pub const OWN_ALPHA: [i32; 2] = [2, 3];
    pub const FADED_OVER: [i32; 2] = [5, 3];
    pub const OWN_ALPHA_OVER: [i32; 2] = [8, 3];
    pub const DRAWN_TURNED: [i32; 2] = [-8, 0];
    pub const DRAWN_MIRRORED: [i32; 2] = [-6, 0];
    pub const DRAWN_SQUASHED: [i32; 2] = [-3, 0];
    pub const DRAWN_FADED: [i32; 2] = [0, 0];
    pub const LAYERED: [i32; 2] = [4, 0];
    /// The dressed mover strides between this place and `STRIDE` units to its right.
    pub const MOVING: [i32; 2] = [-9, -3];
    /// The followed mover strides between this place and `STRIDE` units to its right.
    pub const FOLLOWED: [i32; 2] = [1, -3];
    /// How far each mover goes in a tick.
    pub const STRIDE: i32 = 8;
}

/// The opaque underlay's colour.
pub const KNOWN: Color = Color::rgb(0.2, 0.4, 0.8);

fn place(at: [i32; 2]) -> Transform2d {
    Transform2d::at(at[0], at[1])
}

/// Put every proof sprite in its place.
pub fn spawn(mut entities: Entities<'_>) {
    let half = Color::rgba(1.0, 1.0, 1.0, 0.5);
    let red = Color::rgb(1.0, 0.0, 0.0);
    let corners = SpriteAsset::new("looks/corners");
    let white = SpriteAsset::new("looks/white");
    entities.spawn((place(at::TURNED), Sprite::new(corners), Role(TURNED)));
    entities.spawn((place(at::MIRRORED), Sprite::new(corners), Role(MIRRORED)));
    entities.spawn((place(at::SQUASHED), Sprite::new(white), Role(SQUASHED)));
    entities.spawn((place(at::FADED), Sprite::new(white), Role(FADED)));
    entities.spawn((place(at::OWN_ALPHA), Sprite::new(white).tint(half)));
    for over in [at::FADED_OVER, at::OWN_ALPHA_OVER] {
        entities.spawn((place(over), Sprite::new(white).tint(KNOWN)));
    }
    entities.spawn((
        place(at::FADED_OVER),
        Sprite::new(white).layer(1),
        Role(FADED),
    ));
    entities.spawn((
        place(at::OWN_ALPHA_OVER),
        Sprite::new(white).tint(half).layer(1),
    ));
    entities.spawn((
        place(at::LAYERED),
        Sprite::new(white).tint(red),
        Role(LAYERED),
    ));
    entities.spawn((place(at::MOVING), Sprite::new(white), Role(MOVING)));
    entities.spawn((
        place(at::FOLLOWED),
        Sprite::new(white).tint(red),
        Role(FOLLOWED),
    ));
}

/// Each mover goes `STRIDE` units one way and then back, so every tick moves it that far.
pub fn stride(mut movers: Query<'_, (&Role, &mut Transform2d)>) {
    for (role, at) in &mut movers {
        let start = match role.0 {
            MOVING => at::MOVING[0],
            FOLLOWED => at::FOLLOWED[0],
            _ => continue,
        };
        at.position.x = if at.position.x > Num::from(start) {
            Num::from(start)
        } else {
            Num::from(start + at::STRIDE)
        };
    }
}
