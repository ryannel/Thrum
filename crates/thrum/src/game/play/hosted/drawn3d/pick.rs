//! Which of a picture's particles, lines and decals can be on a pixel.

use glam::Vec3;
use thrum_render::{contribution::ShadowBounds, pick::PickView};

use super::{DEEP, Mark, Picture, Quad, Source, look};

/// The system of a [`Thing::Piece`](thrum_render::pick::Thing::Piece) that `Draw3d` drew.
pub(in crate::game::play) const DRAWN: &str = "Draw3d";

/// The box round one quad, with room for its turn and for a line's round ends.
fn quad_box(quad: &Quad) -> ([f32; 3], [f32; 3]) {
    // Beside a facing one's middle is where it was, and beside a lying one's the way out.
    let line = !matches!(quad.look & 15, look::FACING | look::LYING);
    let ends = [quad.a, if line { quad.b } else { quad.a }].map(Vec3::from_array);
    // A frame may be taller than it is wide.
    let [wide, tall] = [quad.extra[1] & 0xffff, quad.extra[1] >> 16];
    #[expect(clippy::cast_precision_loss, reason = "texels of a sheet")]
    let taller = if quad.look & look::FRAME != 0 {
        (tall as f32 / wide.max(1) as f32).max(1.0)
    } else {
        1.0
    };
    let reach = Vec3::splat(quad.wide_a.max(if line { quad.wide_b } else { 0.0 }) * taller);
    (
        (ends[0].min(ends[1]) - reach).to_array(),
        (ends[0].max(ends[1]) + reach).to_array(),
    )
}

fn mark_box(mark: &Mark) -> ([f32; 3], [f32; 3]) {
    let at = Vec3::from_array(mark.at);
    let reach = Vec3::from_array(mark.right).abs() * mark.half_width
        + Vec3::from_array(mark.up).abs() * mark.half_height
        + Vec3::from_array(mark.normal).abs() * DEEP;
    ((at - reach).to_array(), (at + reach).to_array())
}

fn reaches((low, high): ([f32; 3], [f32; 3]), view: &PickView) -> bool {
    ShadowBounds::new(low, high).is_some_and(|bounds| view.reaches(bounds))
}

pub(super) fn quad_reaches(quad: &Quad, view: &PickView) -> bool {
    reaches(quad_box(quad), view)
}

pub(super) fn mark_reaches(mark: &Mark, view: &PickView) -> bool {
    reaches(mark_box(mark), view)
}

/// The box round everything of one burst, line or decal.
pub(super) fn bounds(picture: &Picture, source: Source) -> Option<ShadowBounds> {
    if let Source::Decal(index) = source {
        let (low, high) = mark_box(picture.marks.get(index as usize)?);
        return ShadowBounds::new(low, high);
    }
    picture
        .quads
        .iter()
        .zip(&picture.sources)
        .filter(|(_, of)| **of == source)
        .filter_map(|(quad, _)| {
            let (low, high) = quad_box(quad);
            ShadowBounds::new(low, high)
        })
        .reduce(ShadowBounds::union)
}
