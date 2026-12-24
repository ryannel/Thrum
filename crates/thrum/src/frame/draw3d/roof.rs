//! What the picture asks of the level: how much of the sky something is under, so that smoke in a
//! cellar is not lit by the noon outside, and the ground below a skid mark.
use glam::Vec3 as Point;

use crate::{Level3d, Vec3, vec3};

/// How far a roof can be and still keep the sky out, in metres.
const HIGH: f32 = 40.0;
/// How far something moves before it is asked again.
const FAR: f32 = 1.0;
/// Up, and four ways that rise at 35 degrees.
const WAYS: [[f32; 3]; 5] = [
    [0.0, 1.0, 0.0],
    [0.8, 0.6, 0.0],
    [-0.8, 0.6, 0.0],
    [0.0, 0.6, 0.8],
    [0.0, 0.6, -0.8],
];
/// The rays that one picture casts for things that moved. What is new is always asked for.
const RAYS: u32 = 20;

/// How far over or under a wheel its mark still finds the ground, in metres.
const NEAR: f32 = 0.5;

fn place(at: Point) -> Vec3 {
    let [x, y, z] = at.to_array();
    vec3(x, y, z)
}

/// The ground right over or under a place, and the way out of it.
pub(super) fn ground(level: Level3d<'_>, at: Point) -> Option<(Point, Point)> {
    if !at.is_finite() {
        return None;
    }
    let up = Point::Y * NEAR;
    let hit = level.ray(place(at + up), place(at - up)).first_hit()?;
    Some((
        Point::from_array(hit.point.f32()),
        Point::from_array(hit.normal.f32()),
    ))
}

/// Asks a picture's level for the sky over a place.
pub(crate) struct Roofs<'a> {
    level: Level3d<'a>,
    left: std::cell::Cell<u32>,
}

impl<'a> Roofs<'a> {
    pub(crate) fn new(level: Level3d<'a>) -> Self {
        Self {
            level,
            left: std::cell::Cell::new(RAYS),
        }
    }

    /// The part of the sky that shows from a place, by a few rays.
    #[expect(clippy::cast_precision_loss, reason = "five rays")]
    fn open(&self, at: Point) -> f32 {
        let from = place(at);
        let clear = |way: &[f32; 3]| {
            let to = place(at + Point::from_array(*way) * HIGH);
            self.level.ray(from, to).first_hit().is_none()
        };
        WAYS.iter().filter(|way| clear(way)).count() as f32 / WAYS.len() as f32
    }
}

/// The part of the sky that one thing is under.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sky {
    /// From 0 in a cellar to 1 in a field.
    pub(crate) open: f32,
    /// What it goes to, and where that was asked.
    to: f32,
    asked: Option<Point>,
}

impl Default for Sky {
    fn default() -> Self {
        Self {
            open: 1.0,
            to: 1.0,
            asked: None,
        }
    }
}

impl Sky {
    /// Ask again if it has moved, and go there within a moment, so that nothing blinks at a door.
    pub(crate) fn follow(&mut self, at: [f32; 3], dt: f32, roofs: Option<&Roofs<'_>>) {
        let (Some(roofs), at) = (roofs, Point::from_array(at)) else {
            return;
        };
        if !at.is_finite() {
            return;
        }
        match self.asked {
            None => {
                self.to = roofs.open(at);
                (self.open, self.asked) = (self.to, Some(at));
            }
            Some(asked) if asked.distance(at) > FAR && roofs.left.get() >= 5 => {
                roofs.left.set(roofs.left.get() - 5);
                (self.to, self.asked) = (roofs.open(at), Some(at));
            }
            Some(_) => {}
        }
        self.open += (self.to - self.open) * (dt * 5.0).clamp(0.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Camera3d, Game, Layer, LevelMut3d, Model, Num, Scene, Transform3d};

    #[test]
    fn a_place_under_a_roof_sees_less_of_the_sky_and_gets_there_in_a_moment() {
        fn build(mut level: LevelMut3d<'_>) {
            let roof = Model::cuboid(4, 0.2, 4);
            level.add(roof, Transform3d::at(0, 3, 0), Layer::new("roof"));
        }
        let game = Game::new("Shed")
            .scene(|scene: &mut Scene| {
                scene.camera(Camera3d::default());
                scene.on_enter(build);
            })
            .test()
            .expect("a shed");
        let state = &game.authority.state;
        let roofs = Roofs::new(state.level3d.view(None, Num::ZERO));
        // The middle of the shed sees out at its sides, where only the way up is hidden.
        let mut sky = Sky::default();
        sky.follow([0.0, 1.0, 0.0], 0.0, Some(&roofs));
        assert!((sky.open - 0.8).abs() < 1e-6, "{sky:?}");
        sky.follow([0.0, 2.5, 0.0], 0.0, Some(&roofs));
        assert!(
            (sky.open - 0.8).abs() < 1e-6,
            "it has yet to go there: {sky:?}"
        );
        for _ in 0..200 {
            sky.follow([0.0, 2.5, 0.0], 0.02, Some(&roofs));
        }
        assert!(sky.open < 0.01, "{sky:?}");
        let mut field = Sky::default();
        field.follow([20.0, 1.0, 0.0], 0.0, Some(&roofs));
        assert!((field.open - 1.0).abs() < 1e-6);
    }
}
