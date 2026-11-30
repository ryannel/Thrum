//! Local controls and presentation for the rooftop course.

use thrum::prelude::*;

use crate::{
    art,
    rules::{Controls, Jumped, Level},
};

const MENU: InputContext = InputContext::new("menu");

#[derive(LocalActions)]
struct ScreenKeys {
    #[bind(Key::Escape)]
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

#[derive(Default)]
struct Animation {
    airborne_until: f32,
    left: bool,
}

pub(crate) fn level(scene: &mut Scene<Level>) {
    scene.background(Color::rgb(0.035, 0.058, 0.11));
    scene.camera(
        Camera2d::exactly(16.0, 9.0)
            .following_my_character()
            .damping(seconds(0.15)),
    );
    scene.each_frame(animate);
    scene.each_frame(dust);
    scene.each_frame(menu);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are supplied by the SDK"
)]
fn animate(
    frame: Frame,
    controls: MyInput<'_, Controls>,
    players: Players<'_>,
    events: Events<'_, Jumped>,
    mut shown: Shown<'_, Sprite>,
    mut animation: Screen<'_, Animation>,
) {
    let Some(hero) = players.character(Player::FIRST) else {
        return;
    };
    if events.read().next().is_some() {
        animation.airborne_until = frame.seconds() + 0.5;
    }
    let motion = Num::from(controls.run);
    if motion != Num::ZERO {
        animation.left = motion < Num::ZERO;
    }
    let mut sprite = shown.of(hero);
    sprite.flip_x(animation.left);
    sprite.play(if frame.seconds() < animation.airborne_until {
        art::hero::AIR
    } else if motion != Num::ZERO {
        art::hero::RUN
    } else {
        art::hero::STAND
    });
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are supplied by the SDK"
)]
fn dust(events: Events<'_, Jumped>, mut draw: Draw2d<'_>) {
    for jump in events.read() {
        draw.burst(EffectAsset::new("jump_dust"), jump.at)
            .lasting(seconds(0.28));
    }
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
