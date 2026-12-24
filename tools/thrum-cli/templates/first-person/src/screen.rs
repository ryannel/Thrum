//! What one player sees and hears: the eyes, the light, the display and the sounds.

use thrum::prelude::*;

use crate::{
    art,
    rules::{EYES, Evening, HANGING, Heard, REST, STONE, Walk},
};

/// How high the Sun is before a lantern burns, and once they all do.
const DUSK: f32 = 18.0;
const NIGHT: f32 = -7.0;

pub fn cloister(scene: &mut Scene) {
    scene.sky(Sky::clear().sun(DUSK, 150.0));
    scene.ground(Ground::flat().on(STONE).material(Color::hex(0xb59a80)));
    scene.camera(
        Camera3d::eyes_of_my_character()
            .look(Walk::LOOK)
            .height(EYES.f32())
            .fov(70.0),
    );
    scene.each_frame(nightfall);
    scene.each_frame(display);
    scene.each_frame(sounds);
}

/// Night falls a little with every lantern.
fn nightfall(mut sky: Screen<Sky>, evening: Res<Evening>, frame: Frame) {
    let lit = evening.lit as f32 / HANGING.len() as f32;
    let height = DUSK + (NIGHT - DUSK) * lit;
    sky.sun_height += (height - sky.sun_height) * (frame.dt() * 0.8).min(1.0);
}

fn display(mut ui: Ui, evening: Res<Evening>, frame: Frame) {
    let plain = Style::new().align(Align::Center).panel(Panel::None);
    if let Some(done) = evening.done {
        ui.top_center(|ui| {
            ui.banner("All alight");
            ui.time(done.num().f32());
        });
        if frame.in_scene() > (done + REST).num().f32() {
            ui.bottom_center(|ui| ui.prompt(Walk::JUMP).caption("Another evening"));
        }
        return;
    }
    ui.center(|ui| ui.text("+").style(plain));
    ui.top_left(|ui| ui.text(format!("Lanterns {} of {}", evening.lit, HANGING.len())));
    if frame.in_scene() < 8.0 {
        ui.bottom_center(|ui| ui.prompt(Walk::THROW).caption("Throw"));
    }
}

fn sounds(heard: Events<Heard>, mut audio: Audio) {
    for heard in heard.read() {
        match heard {
            Heard::Throw => audio
                .play(art::sounds::THROW)
                .pitch_between(0.9, 1.1)
                .volume(0.4),
            Heard::Jump => audio.play(art::sounds::JUMP).volume(0.3),
            Heard::Bounce => audio
                .play(art::sounds::BOUNCE)
                .pitch_between(0.8, 1.2)
                .volume(0.2),
            Heard::Light => audio.play(art::sounds::LIGHT),
            Heard::Done => audio.play(art::sounds::EVENING),
        };
    }
}
