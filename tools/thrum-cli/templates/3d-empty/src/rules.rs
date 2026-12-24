//! Everything that changes the world: one ball, and the step that moves it.

use thrum::prelude::*;

/// What a body lands on.
pub const GROUND: Layer = Layer::new("ground");

pub fn world(scene: &mut Scene) {
    scene.physics3d(Physics3d::default());
    scene.on_enter(build);
    scene.rules(physics3d::step);
}

fn build(mut entities: Entities) {
    entities.spawn((
        Transform3d::at(0, 4, 0),
        Body3d::dynamic().bounce(0.5).friction(0.6),
        Collider3d::sphere(0.5),
        Model::sphere(0.5).material(Color::hex(0xe2694a)),
    ));
}
