//! The rows and lights of a 2D picture that stand beside the scene's own.

use thrum_render::sprite::{SpriteLight, SpriteRow, SpriteView};

use super::AssetReader;
use crate::{Camera2d, Color};

/// Append frame rows for drawn sprites and bursts of this picture.
pub(super) fn push_drawn_sprites(
    assets: &AssetReader,
    looks: &crate::frame::look::Looks,
    rows: &mut Vec<SpriteRow>,
) {
    for drawn in &looks.sprites {
        let Some(frame) = assets.catalog.frames.get(&drawn.asset.id) else {
            continue;
        };
        let position = [drawn.position.x.float(), drawn.position.y.float()].map(f64::from);
        if let Some(mut row) = assets.frame(frame, position) {
            let mirror = |flip: bool| if flip { -1.0 } else { 1.0 };
            row.rotation = drawn.turn;
            row.scale = [
                drawn.scale[0] * mirror(drawn.flip[0]),
                drawn.scale[1] * mirror(drawn.flip[1]),
            ];
            row.tint = drawn.shown_tint().0.map(crate::Num::float);
            row.layer = drawn.layer;
            row.unlit = if drawn.unlit { 1.0 } else { 0.0 };
            row.additive = drawn.glow;
            rows.push(row);
        }
    }
    for burst in &looks.bursts {
        let (center, size) = burst.quad();
        rows.push(SpriteRow {
            unlit: if burst.unlit { 1.0 } else { 0.0 },
            ..rectangle(center, size, burst.color, 2)
        });
    }
}

/// The picture's ambient colour and lights as the renderer takes them, or `None` with no
/// lights when the scene is not lit.
pub(super) fn picture_lights(
    screen: &crate::frame::light::ScreenLights,
    lights: &mut Vec<SpriteLight>,
) -> Option<[f32; 3]> {
    let [r, g, b, _] = screen.ambient?.0.map(crate::Num::float);
    lights.extend(screen.lights.iter().map(|light| SpriteLight {
        position: light.at.map(f64::from),
        colour: light.linear(),
        radius: light.radius,
        inner: light.inner,
        cone: light.cone.map(|cone| thrum_render::sprite::SpriteCone {
            direction: cone.direction,
            angle: cone.angle,
        }),
    }));
    Some([r, g, b])
}

/// The light pass a game's scenes need, prepared once for the game: lit when any scene is
/// lit, at the view's own extent when any lit scene is sharp, holding the most lights any lit
/// scene declares. A scene that is not lit gives each picture white ambient light and none.
pub(super) fn scene_lighting(
    views: &[super::super::super::screen::SceneView],
) -> Option<thrum_render::sprite::SpriteLighting> {
    views.iter().filter_map(|view| view.lighting).fold(
        None,
        |prepared: Option<thrum_render::sprite::SpriteLighting>, lit| {
            Some(thrum_render::sprite::SpriteLighting {
                sharp: prepared.is_some_and(|prepared| prepared.sharp) || lit.sharp,
                capacity: prepared
                    .map_or(0, |prepared| prepared.capacity)
                    .max(lit.lights),
            })
        },
    )
}

#[expect(clippy::cast_precision_loss, reason = "surface dimensions fit a float")]
pub(super) fn camera_view(camera: Camera2d, extent: [u32; 2]) -> SpriteView {
    SpriteView {
        centre: camera.shown().map(f64::from),
        pixels_per_unit: camera.bounds(extent.map(|axis| axis as f32)).0,
    }
}

pub(super) fn rectangle(centre: [f32; 2], size: [f32; 2], color: Color, layer: i32) -> SpriteRow {
    SpriteRow {
        layer,
        scale: size,
        tint: color.0.map(crate::Num::float),
        ..SpriteRow::new(
            0,
            [
                f64::from(centre[0] - size[0] / 2.0),
                f64::from(centre[1] + size[1] / 2.0),
            ],
        )
    }
}
