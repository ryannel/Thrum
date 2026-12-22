//! Shared world rules for the WP17.2 (Metal) and WP17.3 (Chrome WebGPU) particle proof game.

use thrum::prelude::*;

#[derive(Component)]
pub struct LayerSprite;

pub fn spawn_layers(mut entities: Entities<'_>) {
    entities.spawn((
        Transform2d::at(-3, 0),
        Sprite::named("looks/white")
            .layer(0)
            .tint(Color::rgb(0.9, 0.1, 0.1)),
        LayerSprite,
    ));
    entities.spawn((
        Transform2d::at(3, 0),
        Sprite::named("looks/white")
            .layer(2)
            .tint(Color::rgb(0.1, 0.1, 0.9)),
        LayerSprite,
    ));
}

pub fn spawn_backdrop(mut entities: Entities<'_>) {
    entities.spawn((
        Transform2d::at(-4, 0),
        Sprite::named("looks/white")
            .layer(0)
            .tint(Color::rgb(0.4, 0.4, 0.4)),
        LayerSprite,
    ));
    entities.spawn((
        Transform2d::at(4, 0),
        Sprite::named("looks/white")
            .layer(0)
            .tint(Color::rgb(0.4, 0.4, 0.4)),
        LayerSprite,
    ));
}
