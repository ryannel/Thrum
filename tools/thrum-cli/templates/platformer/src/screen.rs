//! Local controls and presentation for the rooftop course.

use thrum::prelude::*;

use crate::{
    art,
    rules::{Facing, Hero, Jumped, Landed, Level},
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

pub(crate) fn level(scene: &mut Scene<Level>) {
    scene.background(Color::rgb(0.035, 0.058, 0.11));
    scene.camera(
        Camera2d::exactly(16.0, 9.0)
            .following_my_character()
            .damping(seconds(0.15))
            .inside_level()
            .dead_zone(1.5, 3.0)
            .look_ahead(seconds(0.3)),
    );
    scene.each_frame(animate);
    scene.each_frame(dust);
    scene.each_frame(shake_on_landing);
    scene.each_frame(menu);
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
    let Some(hero) = players.character(Player::FIRST) else {
        return;
    };
    let Some((state, facing)) = heroes.get(hero) else {
        return;
    };
    let mut sprite = shown.of(hero);
    sprite.flip_x(facing.0 == Side::Left);
    sprite.play(if !state.on_floor {
        art::hero::AIR
    } else if state.velocity.x != Num::ZERO {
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
