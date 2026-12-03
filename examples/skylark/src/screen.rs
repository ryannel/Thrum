//! Local controls and presentation for the rooftop course.

use thrum::prelude::*;

use crate::{
    art,
    rules::{Facing, Hero, Jumped, Level},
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
            .damping(seconds(0.15)),
    );
    scene.each_frame(animate);
    scene.each_frame(dust);
    scene.accepts::<Level>();
    scene.each_frame(clock);
    scene.each_frame(menu);
    scene.each_frame(damping);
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

fn clock(mut ui: Ui<'_>, frame: Frame) {
    ui.top_left(|ui| {
        ui.text("LEVEL TIME");
        ui.time(frame.in_scene());
    });
}

#[derive(Params)]
#[params(frame)]
struct Menu<'a> {
    keys: MyInput<'a, ScreenKeys>,
    look: MyInput<'a, Look>,
    context: Screen<'a, InputContext>,
    local: Screen<'a, bool>,
    ui: Ui<'a>,
    request: Request<'a>,
    level: Res<'a, Level>,
}

fn menu(params: Menu<'_>) {
    let Menu {
        keys,
        look: _look,
        mut context,
        mut local,
        mut ui,
        mut request,
        level,
    } = params;
    if keys.pause.pressed {
        *local = !*local;
    }
    if keys.context.pressed {
        *context = if *context == MENU {
            InputContext::PLAY
        } else {
            MENU
        };
    }
    if *local {
        ui.modal("Paused", |ui| {
            if ui.button("Resume").clicked() {
                *local = false;
            }
            if ui.button("Restart level").clicked() {
                *local = false;
                request.scene((*level).clone());
            }
        })
        .pausing();
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies these frame and rule parameters by value"
)]
fn damping(keys: MyInput<'_, ScreenKeys>, mut camera: Screen<'_, Camera2d>) {
    if keys.damping.pressed {
        let rig = camera.rig();
        rig.damping = if rig.damping < seconds(0.3) {
            seconds(1)
        } else {
            seconds(0.15)
        };
    }
}
