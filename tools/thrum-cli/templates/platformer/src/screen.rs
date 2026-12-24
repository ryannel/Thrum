//! Local controls and presentation for the rooftop course.

use thrum::prelude::*;

use crate::{
    art,
    rules::{Facing, Hero, Jumped, Landed, Level},
};

const MENU: InputContext = InputContext::new("menu");

/// The colour each player's hero is seen in.
const COATS: [Color; 4] = [
    Color::WHITE,
    Color::rgb(1.0, 0.45, 0.35),
    Color::rgb(0.35, 1.0, 0.7),
    Color::rgb(1.0, 1.0, 0.3),
];

#[derive(LocalActions)]
struct ScreenKeys {
    #[bind(Key::Escape, Pad::START)]
    pause: Button,
    #[bind(Key::Tab)]
    context: Button,
    #[bind(Key::M)]
    damping: Button,
}

#[derive(LocalActions)]
#[context(InputContext::PLAY)]
struct Look {
    #[bind(Mouse::look_x())]
    heading: Heading,
}

pub(crate) fn level(scene: &mut Scene<Level>) {
    scene.background(Color::rgb(0.035, 0.058, 0.11));
    scene.camera(
        Camera2d::exactly(16.0, 9.0)
            // Everybody who plays at this screen, up to half as wide again while they are apart.
            .keeping_us_in_view(24.0)
            .damping(seconds(0.15))
            .inside_level()
            .dead_zone(1.5, 3.0)
            .look_ahead(seconds(0.3)),
    );
    scene.split(Split::shared());
    scene.each_frame(animate);
    scene.each_frame(dust);
    scene.each_frame(shake_on_landing);
    scene.each_frame(menu);
    scene.each_frame(go_home);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are supplied by the SDK"
)]
fn animate(
    heroes: Query<'_, (&Hero, &Facing)>,
    players: Players<'_>,
    mut shown: Shown<'_, Sprite>,
) {
    for player in players.iter() {
        let Some(hero) = players.character(player) else {
            continue;
        };
        let Some((state, facing)) = heroes.get(hero) else {
            continue;
        };
        let mut sprite = shown.of(hero);
        sprite.tint(COATS[player.index() as usize]);
        sprite.flip_x(facing.0 == Side::Left);
        sprite.play(if !state.on_floor {
            art::hero::AIR
        } else if state.velocity.x != Num::ZERO {
            art::hero::RUN
        } else {
            art::hero::STAND
        });
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are supplied by the SDK"
)]
fn dust(events: Events<'_, Jumped>, mut draw: Draw2d<'_>) {
    for jump in events.read() {
        draw.burst(EffectAsset::new("jump_dust"), jump.at)
            .color(Color::rgb(0.9, 0.7, 0.4))
            .lasting(seconds(0.28));
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are supplied by the SDK"
)]
fn shake_on_landing(events: Events<'_, Landed>, mut camera: Screen<'_, Camera2d>) {
    // A full jump lands at about 16 units a second; a short hop or a step down does not shake.
    for landing in events.read() {
        if landing.speed > 13 {
            camera.shake(0.2);
        }
    }
}

/// Whoever joined may go home while the game is paused.
#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are supplied by the SDK"
)]
fn go_home(mut ui: Ui<'_>, seats: LocalSeats<'_>, pause: Pause<'_>) {
    if !pause.is_on() {
        return;
    }
    ui.left(|ui| {
        for friend in seats.iter().skip(1) {
            let who = friend.player().index() + 1;
            if ui.button(format!("Player {who} goes home")).clicked() {
                friend.leave();
            }
        }
    });
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are supplied by the SDK"
)]
fn menu(
    keys: MyInput<'_, ScreenKeys>,
    _: MyInput<'_, Look>,
    pause: Pause<'_>,
    mut context: Screen<'_, InputContext>,
    mut camera: Screen<'_, Camera2d>,
) {
    if keys.pause.pressed {
        pause.toggle();
    }
    if keys.context.pressed {
        *context = if *context == MENU {
            InputContext::PLAY
        } else {
            MENU
        };
    }
    if keys.damping.pressed {
        let rig = camera.rig();
        rig.damping = if rig.damping < seconds(0.3) {
            seconds(1)
        } else {
            seconds(0.15)
        };
    }
}
