//! What one player sees and hears: the camera, the light, the display and the sounds.

use thrum::prelude::*;

use crate::{
    art,
    rules::{Climb, EMBERS, Ember, Heard, REST, Walk},
};

/// The late Sun, behind the hero's right shoulder.
const SUN: f32 = 16.0;

pub fn island(scene: &mut Scene) {
    scene.sky(Sky::clear().sun(SUN, 118.0));
    scene.ground(Ground::flat().material(Material::matte(Color::hex(0x0f4a57)).roughness(0.15)));
    scene.camera(
        Camera3d::orbiting_my_character()
            .look(Walk::LOOK)
            .distance(7.5)
            .height(1.7)
            .pitch(-3.0)
            .damping(seconds(0.08)),
    );
    scene.each_frame(float);
    scene.each_frame(sunset);
    scene.each_frame(display);
    scene.each_frame(sounds);
    // Escape, a pad's menu button or the button on a phone pauses, with the player's options.
    scene.pause_menu(PauseMenu::new());
}

/// Embers bob where they hang.
fn float(embers: Query<Entity, With<Ember>>, mut shown: Shown<Model>, frame: Frame) {
    for (count, ember) in embers.iter().enumerate() {
        let phase = frame.seconds() * 2.0 + count as f32;
        shown.of(ember).offset([0.0, 0.12 * phase.sin(), 0.0]);
        shown.of(ember).scale(1.0 + 0.1 * (phase * 2.3).sin());
    }
}

/// The Sun goes down once the beacon burns.
fn sunset(mut sky: Screen<Sky>, climb: Res<Climb>, frame: Frame) {
    let since = climb
        .lit
        .map_or(0.0, |lit| frame.in_scene() - lit.num().f32());
    sky.sun_height = SUN - (since * 3.0).min(SUN + 2.0);
}

fn display(mut ui: Ui, climb: Res<Climb>, frame: Frame) {
    if let Some(lit) = climb.lit {
        ui.top_center(|ui| {
            ui.banner("Beacon lit");
            ui.time(lit.num().f32());
        });
        if frame.in_scene() > (lit + REST).num().f32() {
            ui.bottom_center(|ui| ui.prompt(Walk::JUMP).caption("Climb again"));
        }
        return;
    }
    let all = EMBERS.len() as u32;
    ui.top_left(|ui| ui.text(format!("Embers {} of {all}", climb.embers)));
    if climb.embers == all {
        ui.top_center(|ui| ui.text("Light the beacon"));
    } else if frame.in_scene() < 8.0 {
        ui.bottom_center(|ui| ui.prompt(Walk::JUMP).caption("Jump"));
    }
}

fn sounds(heard: Events<Heard>, mut audio: Audio) {
    for heard in heard.read() {
        match heard {
            Heard::Jump => audio
                .play(art::sounds::JUMP)
                .pitch_between(0.95, 1.1)
                .volume(0.5),
            Heard::Ember => audio.play(art::sounds::EMBER),
            Heard::Splash => audio.play(art::sounds::SPLASH),
            Heard::Beacon => audio.play(art::sounds::BEACON),
        };
    }
}
