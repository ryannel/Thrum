//! What one player sees and hears of the evening.

use thrum::prelude::*;

use crate::{
    art,
    rules::{Evening, Heard, LANTERNS, Lantern, Walk},
};

/// The Sun as the walk begins, and how many degrees it sinks each second.
const SUN: f32 = -0.5;
const SINKS: f32 = 0.02;

pub fn lake(scene: &mut Scene) {
    scene.sky(Sky::clear().sun(SUN, 344.0).haze(0.3));
    scene.lens(Lens::clean().vignette(0.2));
    scene.camera(
        Camera3d::orbiting_my_character()
            .look(Walk::LOOK)
            .distance(5.5)
            .height(1.7)
            .pitch(-3.0)
            .damping(seconds(0.1)),
    );
    scene.each_frame((sundown, flicker, display, sounds));
    scene.pause_menu(PauseMenu::new());
}

/// The Sun sinks by itself, and goes quickly once the last lantern burns, so that the stars come out.
fn sun(evening: &Evening, frame: &Frame) -> f32 {
    let since = evening.done.map_or(0.0, |done| frame.in_scene() - done.num().f32());
    (SUN - frame.in_scene() * SINKS - since * 0.7).max(-12.0)
}

/// How much of the dusk is left, from 1 to 0.
fn dusk(evening: &Evening, frame: &Frame) -> f32 {
    ((sun(evening, frame) + 9.0) / 9.0).clamp(0.0, 1.0)
}

/// The eye opens as the night comes.
fn sundown(mut sky: Screen<Sky>, mut lens: Screen<Lens>, evening: Res<Evening>, frame: Frame) {
    sky.sun_height = sun(&evening, &frame);
    lens.exposure = -1.3 * dusk(&evening, &frame);
}

/// The lanterns waver, and burn lower as the eye opens.
fn flicker(lanterns: Query<(Entity, &Lantern)>, mut shown: Shown<Light3d>, evening: Res<Evening>, frame: Frame) {
    let low = dusk(&evening, &frame).max(0.04);
    for (count, (entity, _)) in lanterns.iter().filter(|(_, lantern)| lantern.lit).enumerate() {
        let beat = frame.seconds() * 7.0 + count as f32 * 1.9;
        shown.of(entity).strength(low * (1.0 + 0.06 * beat.sin() * (beat * 0.37).sin()));
    }
}

fn display(mut ui: Ui, evening: Res<Evening>, frame: Frame) {
    if evening.done.is_some() {
        ui.top_center(|ui| ui.banner("The lake is lit"));
        return;
    }
    ui.top_left(|ui| ui.text(format!("Lanterns {} of {}", evening.lit, LANTERNS.len())));
    if evening.lit == 0 && frame.in_scene() < 10.0 {
        ui.bottom_center(|ui| ui.text("Walk to a lantern, and it lights. There are six round the lake."));
    }
}

fn sounds(heard: Events<Heard>, mut audio: Audio) {
    for heard in heard.read() {
        match heard {
            Heard::Lit(at) => audio.play(art::sounds::EMBER).at(*at).radius(40.0),
            Heard::All => audio.play(art::sounds::BEACON).volume(0.7),
        };
    }
}
