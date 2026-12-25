//! What a 3D picture can show, so that nothing is worked out for what is behind the camera.
use std::collections::HashMap;

use glam::Vec3 as Point;

use super::{camera3d::View, particle::EffectSprite};
use crate::data::schema_id;

/// How tall the frames and clips of a game's sheets are, by the names that code gives them. The size of
/// a sprite in a 3D picture is its width alone, and what is not known here is drawn square.
#[derive(Debug, Default)]
pub(crate) struct Shapes(pub(crate) HashMap<u128, f32>);

impl Shapes {
    /// The way from one corner of a sprite to the other, in widths.
    pub(crate) fn across(&self, sprite: u128) -> f32 {
        self.0.get(&sprite).copied().unwrap_or(1.0).hypot(1.0)
    }

    /// The same for the longest of an effect's sprites.
    pub(crate) fn of_effect(&self, sprite: Option<&EffectSprite>) -> f32 {
        let across = |name: &String| self.across(schema_id(name, &[]));
        match sprite {
            None => self.across(0),
            Some(EffectSprite::Frame(name) | EffectSprite::Clip(name)) => across(name),
            Some(EffectSprite::Frames(names)) => names.iter().map(across).fold(1.0, f32::max),
        }
    }
}

/// The four sides of a picture's view and its eye.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sight {
    eye: Point,
    ahead: Point,
    /// The ways out through the sides, each of length one.
    sides: [Point; 4],
}

impl Sight {
    pub(crate) fn new(view: View, extent: [f32; 2]) -> Self {
        let up = (view.fov.to_radians() * 0.5).tan();
        let across = up * extent[0] / extent[1].max(1.0);
        // A little to spare, for what a shake or an anti-aliasing filter brings in.
        let [up, across] = [up, across].map(|half| half * 1.05);
        let side = |x: f32, y: f32| (view.rotation * Point::new(x, y, 1.0)).normalize();
        let [across, up] = [across, up].map(f32::recip);
        Self {
            eye: Point::from_array(view.eye),
            ahead: view.rotation * Point::NEG_Z,
            sides: [(across, 0.0), (-across, 0.0), (0.0, up), (0.0, -up)].map(|(x, y)| side(x, y)),
        }
    }

    /// Whether any of a ball may show.
    pub(crate) fn sees(&self, middle: [f32; 3], radius: f32) -> bool {
        let away = Point::from_array(middle) - self.eye;
        self.ahead.dot(away) > -radius && self.sides.iter().all(|side| side.dot(away) < radius)
    }

    /// Whether any of a straight line this wide may show.
    pub(crate) fn sees_line(&self, [from, to]: [[f32; 3]; 2], width: f32) -> bool {
        let [from, to] = [from, to].map(|at| Point::from_array(at) - self.eye);
        let out = |way: Point| way.dot(from) > width && way.dot(to) > width;
        !out(-self.ahead) && !self.sides.iter().any(|side| out(*side))
    }
}

#[cfg(test)]
mod tests {
    use glam::Quat;

    use super::*;

    #[test]
    fn it_sees_what_is_ahead_and_not_what_is_beside_or_behind() {
        let view = View {
            eye: [0.0, 1.0, 0.0],
            rotation: Quat::IDENTITY,
            fov: 90.0,
            near: 0.1,
            bend: 0.0,
        };
        let sight = Sight::new(view, [200.0, 100.0]);
        assert!(sight.sees([0.0, 1.0, -5.0], 0.1));
        assert!(!sight.sees([0.0, 1.0, 5.0], 0.1));
        assert!(!sight.sees([0.0, 7.0, -5.0], 0.1), "above a view 10 high");
        assert!(sight.sees([0.0, 7.0, -5.0], 2.0), "its lower half shows");
        assert!(sight.sees([9.0, 1.0, -5.0], 0.1) && !sight.sees([12.0, 1.0, -5.0], 0.1));
        // Both ends are outside, on two sides.
        assert!(sight.sees_line([[-50.0, 1.0, -5.0], [50.0, 1.0, -5.0]], 0.1));
        assert!(!sight.sees_line([[-50.0, 1.0, 5.0], [50.0, 1.0, 5.0]], 0.1));
    }
}
