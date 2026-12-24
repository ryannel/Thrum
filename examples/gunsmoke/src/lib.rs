//! Everything that `Draw3d` draws, in two places. In a dim room with sixty-four lamps a gun shoots at
//! a wall and at a crate that slides past it: a flash that lights its own smoke, tracers, sparks, dust
//! and holes. Over a track in the Sun a rocket flies in a corkscrew until it bursts, and a car slides
//! round on bumpy ground.
//!
//! ```sh
//! cd examples/gunsmoke
//! cargo play
//! cargo play --scene 'Track(still: false)'
//! ```
//!
//! `still` holds the camera at the start of its path.

pub mod art;
pub mod rules;
mod screen;

use rules::{Car, Crate, Gun, Rocket, Room, Track};
use thrum::prelude::*;

/// Describe the game with its two places.
pub fn game() -> Game {
    Game::new("Gunsmoke")
        .add(rules_module!(crate::rules))
        .component::<Gun>()
        .component::<Crate>()
        .component::<Rocket>()
        .component::<Car>()
        .scene(room)
        .scene(track)
}

fn room(scene: &mut Scene<Room>) {
    scene.sky(Sky::night());
    scene.camera(Camera3d::looking_at([2.6, 1.7, 4.6], [-0.4, 1.2, -1.0]).fov(62.0));
    scene.on_enter(rules::build_room);
    scene.rules((rules::slide, rules::shoot.every(seconds(0.25))));
    scene.each_frame((screen::shots, screen::scrapes, screen::look_round));
}

fn track(scene: &mut Scene<Track>) {
    scene.sky(Sky::clear().sun(34.0, 120.0));
    scene.camera(Camera3d::looking_at([3.0, 4.2, 15.0], [0.0, 1.6, 0.0]).fov(55.0));
    scene.level_shapes(64);
    scene.on_enter(rules::build_track);
    scene.rules((rules::drive, rules::fly));
    scene.each_frame((screen::rockets, screen::wheels, screen::walk_round));
}
