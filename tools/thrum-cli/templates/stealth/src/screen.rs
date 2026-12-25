//! What one player sees and hears: the camera, the night, the display and the sounds.

use thrum::prelude::*;

use crate::{
    art,
    rules::{Guard, Heard, Mood, Night, REST, STONE, Sneak, Thief},
};

pub fn court(scene: &mut Scene) {
    scene.sky(Sky::night());
    scene.ground(Ground::flat().on(STONE).material(Color::hex(0x5d6b52)));
    scene.camera(
        Camera3d::orbiting_my_character()
            .look(Sneak::LOOK)
            .distance(4.6)
            .height(1.75)
            .pitch(-10.0)
            .damping(seconds(0.08)),
    );
    scene.each_frame(cloaks);
    scene.each_frame(display);
    scene.each_frame(sounds);
    // Escape, a pad's menu button or the button on a phone pauses, with the player's options.
    scene.pause_menu(PauseMenu::new());
}

/// The thief wears the night, and the guards their coats.
fn cloaks(
    thieves: Query<Entity, With<Thief>>,
    guards: Query<Entity, With<Guard>>,
    mut shown: Shown<Model>,
) {
    for thief in &thieves {
        shown.of(thief).tint(Color::hex(0x93a4d8));
    }
    for guard in &guards {
        shown.of(guard).tint(Color::hex(0xe0a07c));
    }
}

fn display(
    mut ui: Ui,
    me: Me,
    night: Res<Night>,
    guards: Query<&Guard>,
    thieves: Query<&Thief>,
    doors: Query<&Door3d>,
    frame: Frame,
) {
    if let Some(over) = night.over() {
        ui.top_center(|ui| {
            if night.caught.is_some() {
                ui.banner("Caught");
            } else {
                ui.banner("Away with the bell");
                ui.time(over.num().f32());
            }
        });
        if night.away.is_some() && frame.in_scene() > (over + REST).num().f32() {
            ui.bottom_center(|ui| ui.prompt(Sneak::THROW).caption("Another night"));
        }
        return;
    }
    let errand = if night.carried.is_some() {
        "Out by the gate"
    } else {
        "Take the bell from the house"
    };
    ui.top_left(|ui| ui.text(errand));
    if guards.iter().any(|guard| guard.mood == Mood::After) {
        ui.top_center(|ui| ui.text("They are after you"));
    } else if guards.iter().any(|guard| guard.mood == Mood::Wary) {
        ui.top_center(|ui| ui.text("What was that?"));
    }
    let thief = thieves.get(me.character());
    if let Some(door) = thief.and_then(|thief| doors.get(thief.reaches?)) {
        let word = if door.is_open() {
            "Shut the door"
        } else {
            "Open the door"
        };
        ui.bottom_center(|ui| ui.prompt(Sneak::HAND).caption(word));
    } else if frame.in_scene() < 10.0 {
        ui.bottom_center(|ui| {
            ui.prompt(Sneak::RUN).caption("Run, and be heard");
            ui.prompt(Sneak::THROW).caption("Throw a pebble");
        });
    }
}

fn sounds(heard: Events<Heard>, mut audio: Audio) {
    for heard in heard.read() {
        match heard {
            Heard::Step { loud } => audio
                .play(art::sounds::STEP)
                .pitch_between(0.9, 1.1)
                .volume(if *loud { 0.6 } else { 0.12 }),
            Heard::Throw => audio.play(art::sounds::THROW).volume(0.3),
            Heard::Clatter => audio
                .play(art::sounds::CLATTER)
                .pitch_between(0.9, 1.15)
                .volume(0.6),
            // Until the game has sounds of its own for them, a door is a low clatter.
            Heard::Door(place, how) => {
                let loud = match how {
                    DoorUse::Struck | DoorUse::Burst => 0.9,
                    DoorUse::Opened | DoorUse::Shut => 0.35,
                    _ => continue,
                };
                audio
                    .play(art::sounds::CLATTER)
                    .at(*place)
                    .volume(loud)
                    .pitch(0.45)
            }
            Heard::Bell => audio.play(art::sounds::BELL),
            Heard::Caught => audio.play(art::sounds::CAUGHT),
            Heard::Away => audio.play(art::sounds::AWAY),
        };
    }
}
