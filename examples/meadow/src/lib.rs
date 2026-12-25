//! A meadow of rolling ground: grass that stands on its soil with nothing set, hay with flowers in
//! the hollows, a dry bank and bare earth between them. Whoever goes through it can walk, run, stand
//! still or turn on the spot, in any wind and under any Sun, so grass that pops, crawls, thins out or
//! changes its colour with distance shows here.
//!
//! ```sh
//! cd examples/meadow
//! cargo play
//! cargo play --scene 'Meadow(above: 20, pace: 14, wind: 4, sun: 9, bearing: 15)'
//! cargo play --scene 'Meadow(behind: true, pace: 6, wind: 18, cloud: 0.7, sun: 50, bearing: 120)'
//! ```
//!
//! A number that such a line leaves out is 0, so give it a Sun.

pub mod rules;

use rules::{Meadow, Walker};
use thrum::prelude::*;

/// Describe the game with its one place.
pub fn game() -> Game {
    Game::new("Meadow")
        .add(rules_module!(crate::rules))
        .component::<Walker>()
        .look(Look::standard())
        .scene(meadow)
}

fn meadow(scene: &mut Scene<Meadow>) {
    scene.sky(Sky::clear());
    scene.ground(rules::land().on(rules::GROUND));
    scene.weather(Weather::fair());
    scene.camera(Camera3d::looking_at([0.0, 40.0, 400.0], [0.0, 30.0, 300.0]).fov(60.0));
    scene.on_enter(rules::set_out);
    scene.rules(rules::go);
    scene.each_frame(light);
    scene.each_frame(film);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are lent by value"
)]
fn light(place: Res<'_, Meadow>, mut sky: Screen<'_, Sky>) {
    *sky = Sky::clear().sun(place.sun as f32, place.bearing as f32);
    if place.sun < 20 {
        *sky = sky.haze(0.25);
    }
}

/// See the meadow through the walker's eyes, from behind him or from over him.
#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are lent by value"
)]
fn film(
    walker: Single<'_, &Pose3d, With<Walker>>,
    place: Res<'_, Meadow>,
    mut camera: Screen<'_, Camera3d>,
) {
    let walker = walker.into_inner();
    let [x, y, z] = walker.position;
    let ahead = walker.rotation.rotate(vec3(0, 0, -1)).f32();
    let from = |far: f32, up: f32| [x + ahead[0] * far, y + up, z + ahead[2] * far];
    let (eye, to) = match (place.behind, place.above) {
        (true, _) => (from(-5.5, 2.4), from(9.0, 0.9)),
        (_, 0) => (from(0.0, 1.7), from(12.0, 0.9)),
        (_, up) => (from(0.0, up as f32), from(60.0 + 1.2 * up as f32, 0.0)),
    };
    *camera = Camera3d::looking_at(eye, to).fov(60.0);
}
