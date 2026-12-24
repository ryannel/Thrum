//! A town of two hundred houses at night, with a lit lamp at every gate: 5,000 solids and 200
//! lamps, of which a player in the street sees a few hundred. It shows what a 3D scene costs when
//! it holds far more than it shows, and that a full screen keeps its rate in it.
//!
//! ```sh
//! cd examples/town
//! cargo play
//! ```

pub mod rules;

use rules::{Crown, Town};
use thrum::prelude::*;

/// Describe the town.
pub fn game() -> Game {
    Game::new("Town")
        .add(rules_module!(crate::rules))
        .component::<Crown>()
        .max_entities(5_100)
        .scene(town)
}

fn town(scene: &mut Scene<Town>) {
    scene.sky(Sky::night());
    scene.ground(Ground::flat().material(Color::hex(0x003c_4a32)));
    scene.camera(Camera3d::looking_at([0.0, 1.7, 60.0], [0.0, 1.9, 0.0]).fov(60.0));
    scene.on_enter(rules::build);
    scene.rules(rules::sway);
    scene.each_frame(
        |frame: Frame, place: Res<'_, Town>, mut camera: Screen<'_, Camera3d>| {
            let on = if place.still {
                0.0
            } else {
                frame.in_scene() * 1.4
            };
            let turn = if place.still {
                0.0
            } else {
                (frame.in_scene() * 0.4).sin() * 4.0
            };
            *camera = Camera3d::looking_at([0.5, 1.7, 58.0 - on], [0.5 + turn, 1.9, 48.0 - on])
                .fov(camera.fov);
        },
    );
}
