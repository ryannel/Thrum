//! A wood over a valley: pines and oaks to the river's bank, a cabin and a crate in a clearing, and a
//! kite that the gusts lift as they cross the trees. Whoever goes through it can walk, stand under it
//! in a gale, look along its edge at a low Sun or see it from a far hill, so trees that pop, swim,
//! thin out or stand where they should not show here.
//!
//! ```sh
//! cd examples/woods
//! cargo play
//! cargo play --scene 'Woods(wind: 20, cloud: 0.6, sun: 40, bearing: 60)'
//! cargo play --scene 'Woods(view: 3, wind: 6, sun: 30, bearing: 100)'
//! cargo play --scene 'Woods(view: 2, wind: 5, sun: 6, bearing: 10)'
//! ```
//!
//! A number that such a line leaves out is 0, so give it a Sun.

pub mod rules;

use rules::{Kite, Walker, Woods};
use thrum::prelude::*;

/// Describe the game with its one place.
pub fn game() -> Game {
    Game::new("Woods")
        .add(rules_module!(crate::rules))
        .component::<Walker>()
        .component::<Kite>()
        .look(Look::standard())
        .scene(woods)
}

fn woods(scene: &mut Scene<Woods>) {
    scene.sky(Sky::clear());
    scene.ground(rules::land().on(rules::GROUND));
    scene.weather(Weather::fair());
    scene.camera(Camera3d::looking_at([0.0, 40.0, 400.0], [0.0, 30.0, 300.0]).fov(60.0));
    scene.on_enter((rules::build, rules::set_out));
    scene.rules((rules::go, rules::fly));
    scene.each_frame(light);
    scene.each_frame(film);
    scene.each_frame(string);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are lent by value"
)]
fn light(place: Res<'_, Woods>, mut sky: Screen<'_, Sky>) {
    *sky = Sky::clear().sun(place.sun as f32, place.bearing as f32);
    if place.sun < 20 {
        *sky = sky.haze(0.25);
    }
}

/// The string of the kite, from the post it is tied to.
fn string(kite: Single<'_, (&Kite, &Pose3d)>, mut draw: Draw3d<'_>) {
    let (kite, at) = kite.into_inner();
    draw.line(kite.tied.f32(), at.position)
        .width(0.02)
        .color(Color::hex(0xf0_f0_e8));
}

/// See the wood from where the scene says.
#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are lent by value"
)]
fn film(
    walker: Single<'_, &Pose3d, With<Walker>>,
    place: Res<'_, Woods>,
    mut camera: Screen<'_, Camera3d>,
) {
    let walker = walker.into_inner();
    let [x, y, z] = walker.position;
    let ahead = walker.rotation.rotate(vec3(0, 0, -1)).f32();
    let from = |far: f32, up: f32| [x + ahead[0] * far, y + up, z + ahead[2] * far];
    let (eye, to) = match place.view {
        0 => (from(0.0, 1.7), from(12.0, 2.6)),
        1 => (from(0.0, 1.6), from(9.0, 9.0)),
        2 => (from(0.0, 1.8), from(30.0, 3.4)),
        3 => (from(0.0, 2.0), from(120.0, -16.0)),
        _ => (from(0.0, 60.0), from(140.0, 0.0)),
    };
    *camera = Camera3d::looking_at(eye, to).fov(60.0);
}
