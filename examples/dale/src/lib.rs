//! A dale a kilometre long, shaped by a function and laid with four soils: grass, rock where it is
//! steep, snow where it is high, and a muddy track that a painted map lays along its floor. The
//! camera goes through it on foot, behind a runner and sixty metres up, at noon and in a low Sun,
//! so ground that swims, repeats or changes as it comes near shows here.
//!
//! ```sh
//! cd examples/dale
//! cargo play
//! cargo play --scene 'Dale(behind: true, above: false, low_sun: true, still: false)'
//! cargo play --scene 'Dale(behind: false, above: true, low_sun: false, still: false)'
//! ```
//!
//! `still` holds the camera at the start of its way.

pub mod art;
pub mod rules;

use rules::{Dale, Runner};
use thrum::prelude::*;

/// Describe the game with its one place.
pub fn game() -> Game {
    Game::new("Dale")
        .add(rules_module!(crate::rules))
        .component::<Runner>()
        .look(Look::standard())
        .scene(dale)
}

fn dale(scene: &mut Scene<Dale>) {
    scene.sky(Sky::clear().sun(55.0, 150.0));
    scene.ground(rules::land().on(rules::GROUND));
    scene.camera(Camera3d::looking_at([0.0, 40.0, 400.0], [0.0, 30.0, 300.0]).fov(60.0));
    scene.on_enter(rules::set_out);
    scene.rules(rules::run);
    scene.each_frame(light);
    scene.each_frame(film);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are lent by value"
)]
fn light(place: Res<'_, Dale>, mut sky: Screen<'_, Sky>) {
    *sky = if place.low_sun {
        Sky::clear().sun(9.0, 232.0).haze(0.25)
    } else {
        Sky::clear().sun(55.0, 150.0)
    };
}

/// Take the camera down the dale behind the runner, at the height of the view that was asked for.
#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are lent by value"
)]
fn film(
    runner: Single<'_, &Pose3d, With<Runner>>,
    place: Res<'_, Dale>,
    mut camera: Screen<'_, Camera3d>,
) {
    let at = runner.into_inner().position;
    let (back, up, ahead, down) = match (place.behind, place.above) {
        (false, false) => (0.0, 1.7, 12.0, 0.9),
        (true, _) => (9.0, 4.2, 14.0, 1.0),
        (_, true) => (0.0, 60.0, 90.0, 20.0),
    };
    let way = |z: f32| {
        let turn = |wide: f32| (z / wide * std::f32::consts::TAU).sin();
        turn(700.0) * 60.0 + turn(310.0) * 18.0
    };
    let eye = [way(at[2] + back), at[1] + up, at[2] + back];
    let to = [way(at[2] - ahead), at[1] + down, at[2] - ahead];
    *camera = Camera3d::looking_at(eye, to).fov(60.0);
}
