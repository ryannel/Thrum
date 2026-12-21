//! Rules of RENDER-2D WP16's proof game (`proof.rs` beside it): layer-0 and layer-2
//! sprites for reading (7).

use thrum::prelude::*;

/// Layer-0 sprite colour (red).
pub const LAYER0: Color = Color::rgb(1.0, 0.0, 0.0);
/// Layer-2 sprite colour (blue).
pub const LAYER2: Color = Color::rgb(0.0, 0.0, 1.0);

/// Spawn two sprites on layers 0 and 2 so a shape on layer 1 covers the first and is
/// covered by the second.
pub fn spawn_layered(mut entities: Entities<'_>) {
    let white = SpriteAsset::new("looks/white");
    entities.spawn((
        Transform2d::at(6, 4),
        Sprite::new(white).tint(LAYER0).layer(0),
    ));
    entities.spawn((
        Transform2d::at(7, 4),
        Sprite::new(white).tint(LAYER2).layer(2),
    ));
}
