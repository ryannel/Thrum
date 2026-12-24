//! A valley 256 m across with a lake in its hollow and a river that runs into it, from two calls to
//! `pour`. Leaves ride the river to the lake, and whoever walks in wades, and then swims.
//!
//! ```sh
//! cd examples/valley
//! cargo play
//! cargo play --scene 'Valley(view: 1, low_sun: true, storm: false, dry: false)'
//! ```
//!
//! The views from one to six are [`VIEWS`]: along the shore, into the edge of the water, low over
//! the lake, from above, down the river, and close to the leaves.

pub mod rules;

use rules::{Leaf, Steer, Valley, Walker};
use thrum::prelude::*;

/// Where each view's eye and what it looks at begin, and where they are twelve seconds on.
pub const VIEWS: [[[f32; 3]; 4]; 6] = [
    [
        [-17.0, 2.3, 26.0],
        [-9.0, 1.9, 24.0],
        [6.0, 0.6, 52.0],
        [6.0, 0.4, 50.0],
    ],
    [
        [-6.0, 1.7, 16.0],
        [-3.0, 1.6, 17.0],
        [2.0, 0.2, 24.0],
        [4.0, 0.2, 26.0],
    ],
    [
        [0.0, 1.0, 70.0],
        [3.0, 0.9, 62.0],
        [-3.0, 0.8, 10.0],
        [-3.0, 0.8, 10.0],
    ],
    [
        [34.0, 34.0, 92.0],
        [20.0, 30.0, 80.0],
        [0.0, 0.0, 20.0],
        [0.0, 0.0, 10.0],
    ],
    [
        [12.0, 2.6, -24.0],
        [11.0, 2.4, -10.0],
        [4.0, 0.8, -6.0],
        [2.0, 0.6, 10.0],
    ],
    [
        [2.4, 1.1, 10.0],
        [2.2, 1.0, 17.0],
        [0.0, 0.2, 14.0],
        [0.0, 0.2, 21.0],
    ],
];

/// Describe the game with its one place.
pub fn game() -> Game {
    Game::new("Valley")
        .add(rules_module!(crate::rules))
        .component::<Leaf>()
        .component::<Walker>()
        .scene(valley)
}

fn valley(scene: &mut Scene<Valley>) {
    scene.ground(rules::land().on(rules::GROUND));
    scene.sky(Sky::clear().sun(52.0, 130.0));
    scene.weather(Weather::fair());
    scene.camera(
        Camera3d::orbiting_my_character()
            .look(Steer::LOOK)
            .distance(5.0)
            .height(1.6)
            .damping(seconds(0.12)),
    );
    scene.on_enter((rules::pour, rules::cast, rules::gather));
    scene.players().spawn(rules::arrive).control(rules::walk);
    scene.rules(rules::drift);
    scene.each_frame((light, watch));
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are lent by value"
)]
fn light(place: Res<'_, Valley>, mut sky: Screen<'_, Sky>) {
    if place.low_sun {
        *sky = Sky::clear().sun(9.0, 200.0);
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are lent by value"
)]
fn watch(place: Res<'_, Valley>, mut camera: Screen<'_, Camera3d>, frame: Frame) {
    let view = (place.view as usize).checked_sub(1);
    let Some(way) = view.and_then(|view| VIEWS.get(view)) else {
        return;
    };
    let part = (frame.in_scene() / 12.0).min(1.0);
    let mix =
        |from: [f32; 3], to: [f32; 3]| [0, 1, 2].map(|at| from[at] + (to[at] - from[at]) * part);
    *camera = Camera3d::looking_at(mix(way[0], way[1]), mix(way[2], way[3]));
}
