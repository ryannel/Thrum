//! Four places that show how a 3D scene looks with nothing set but its sky and its lamps: a yard
//! at noon, a street at dusk, a lit room at night, and a room by day with no light but what comes
//! in when its door opens. Each is built from the SDK's shapes and materials alone, and its camera
//! moves, so a fault that only shows in motion shows here.
//!
//! ```sh
//! cd examples/lamplight
//! cargo play
//! cargo play --scene 'Street(still: false)'
//! cargo play --scene 'Room(still: true)'
//! cargo play --scene 'Doorway(still: true)'
//! ```
//!
//! `still` holds the camera at the start of its path. `THRUM_LAMPLIGHT_LOOK` set to `plain` when the
//! crate is built draws the same places with every part of the look off.

pub mod rules;

use rules::{Door, Doorway, Flame, Room, Street, Worn, Yard};
use thrum::prelude::*;

/// Describe the game with its four places.
pub fn game() -> Game {
    let look = match option_env!("THRUM_LAMPLIGHT_LOOK") {
        Some("plain") => Look::plain(),
        _ => Look::standard(),
    };
    Game::new("Lamplight")
        .add(rules_module!(crate::rules))
        .component::<Door>()
        .component::<Flame>()
        .component::<Worn>()
        .look(look)
        .scene(yard)
        .scene(street)
        .scene(room)
        .scene(doorway)
}

fn yard(scene: &mut Scene<Yard>) {
    scene.sky(Sky::clear().sun(52.0, 130.0));
    scene.ground(Ground::flat().material(Color::hex(0x7d_8a_55)));
    scene.camera(Camera3d::looking_at([7.0, 2.4, 9.0], [0.0, 1.0, 0.0]).fov(50.0));
    scene.on_enter(rules::build_yard);
    scene.rules((rules::walk, rules::lift));
    scene.each_frame(
        |frame: Frame, place: Res<'_, Yard>, mut camera: Screen<'_, Camera3d>| {
            let round = if place.still {
                0.0
            } else {
                frame.in_scene() * 0.12
            };
            let (s, c) = (0.66 + round).sin_cos();
            look(&mut camera, [11.4 * s, 2.4, 11.4 * c], [0.0, 1.0, 0.0]);
        },
    );
}

fn street(scene: &mut Scene<Street>) {
    scene.sky(Sky::dusk());
    scene.ground(Ground::flat().material(Material::matte(Color::hex(0x2c_2e_31)).roughness(0.45)));
    scene.camera(Camera3d::looking_at([1.2, 1.7, 14.0], [0.0, 1.9, 0.0]).fov(55.0));
    scene.on_enter(rules::build_street);
    scene.rules(rules::walk);
    scene.each_frame(flicker);
    scene.each_frame(
        |frame: Frame, place: Res<'_, Street>, mut camera: Screen<'_, Camera3d>| {
            let on = if place.still {
                0.0
            } else {
                frame.in_scene() * 1.3
            };
            look(&mut camera, [1.2, 1.7, 14.0 - on], [0.4, 1.9, -on]);
        },
    );
}

fn room(scene: &mut Scene<Room>) {
    scene.sky(Sky::night());
    scene.ground(Ground::flat().material(Color::hex(0x4c_5a_3a)));
    scene.camera(Camera3d::looking_at([3.0, 1.6, 2.4], [-1.0, 1.0, -1.5]).fov(65.0));
    scene.on_enter(rules::build_room);
    scene.rules(rules::walk);
    scene.each_frame(flicker);
    scene.each_frame(
        |frame: Frame, place: Res<'_, Room>, mut camera: Screen<'_, Camera3d>| {
            let sway = if place.still {
                0.0
            } else {
                (frame.in_scene() * 0.35).sin()
            };
            look(
                &mut camera,
                [3.0 - 1.2 * sway, 1.6, 2.4 - 0.5 * sway],
                [-1.0 + 2.2 * sway, 1.0, -1.5],
            );
        },
    );
}

fn doorway(scene: &mut Scene<Doorway>) {
    // The Sun stands before the door, high enough to reach a few paces in.
    scene.sky(Sky::clear().sun(35.0, 20.0));
    scene.ground(Ground::flat().material(Color::hex(0x7d_8a_55)));
    scene.camera(Camera3d::looking_at([2.6, 1.6, 2.2], [-0.5, 1.0, -3.0]).fov(65.0));
    scene.on_enter(rules::build_doorway);
    scene.rules((rules::walk, rules::swing));
    scene.each_frame(
        |frame: Frame, place: Res<'_, Doorway>, mut camera: Screen<'_, Camera3d>| {
            let sway = if place.still {
                0.0
            } else {
                (frame.in_scene() * 0.35).sin()
            };
            look(
                &mut camera,
                [2.6 - 0.8 * sway, 1.6, 2.2],
                [-0.5 - 0.6 * sway, 1.0, -3.0],
            );
        },
    );
}

/// Put the camera at a point, looking at another, with the field of view it has.
fn look(camera: &mut Camera3d, eye: [f32; 3], target: [f32; 3]) {
    *camera = Camera3d::looking_at(eye, target).fov(camera.fov);
}

/// Flames waver, and a worn lamp cuts out now and then.
#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are lent by value"
)]
fn flicker(
    flames: Query<'_, Entity, With<Flame>>,
    worn: Query<'_, Entity, With<Worn>>,
    mut shown: Shown<'_, Light3d>,
    frame: Frame,
) {
    let t = frame.in_scene();
    for flame in &flames {
        shown
            .of(flame)
            .strength(1.0 + (t * 11.0).sin() * 0.12 + (t * 23.7).sin() * 0.08);
    }
    for lamp in &worn {
        let out = (t * 1.7).sin() > 0.7 && (t * 31.0).sin() > 0.0;
        shown.of(lamp).strength(if out { 0.15 } else { 1.0 });
    }
}
