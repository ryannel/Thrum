//! Where moving and attached things are drawn between ticks, read from submitted Metal pixels: at
//! the place a test's readings and the camera take them to have, however many ticks a picture
//! covers.
use std::{fmt::Write as _, path::Path, time::Duration};

use thrum_app::offscreen::Offscreen;
use thrum_render::capabilities::OpenedDevice;

use super::{
    super::{super::super::assets::Assets, Hosted, sprite_looks_tests::readback},
    Image, Outcome,
};
use crate::{RulesModule, prelude::*};

const EXTENT: [u32; 2] = [640, 360];

mod rules {
    use crate::prelude::*;

    #[derive(Component)]
    pub(super) struct Runner;

    #[derive(Component)]
    pub(super) struct Hub;

    #[derive(Component)]
    pub(super) struct Lamp;

    /// A runner that goes half a metre a tick.
    pub(super) fn runner() -> impl Spawn {
        let ball = Model::sphere(0.5).material(Material::glowing(Color::RED));
        (Transform3d::at(0, 5, 0), Runner, ball)
    }

    pub(super) fn run(mut runners: Query<'_, &mut Transform3d, With<Runner>>) {
        for at in &mut runners {
            at.position.x += num(0.5);
        }
    }

    /// A hub that turns a sixth of a full turn each tick, with a lamp held out from it.
    pub(super) fn hang(mut entities: Entities<'_>) {
        let hub = Model::cuboid(1, 0.4, 0.4).material(Color::BLUE);
        let hub = entities.spawn((Transform3d::at(1, 1, 0), hub, Hub));
        let lamp = Model::sphere(0.3).material(Material::glowing(Color::RED));
        let lamp = entities.spawn((lamp, Lamp));
        let out = Transform3d::at(2, 0.5, 0);
        entities.attach(lamp).to(hub).keep_local(out);
    }

    pub(super) fn turn(mut hubs: Query<'_, &mut Transform3d, With<Hub>>) {
        for at in &mut hubs {
            at.rotation = at.rotation * Rot3::about_y(Angle::degrees(60));
        }
    }

    pub(super) fn hang_flat(mut entities: Entities<'_>) {
        let hub = entities.spawn((Transform2d::at(1, 1), Hub));
        let lamp = entities.spawn((Shape2d::circle(0.6).color(Color::RED), Lamp));
        let out = Transform2d::at(0, 2);
        entities.attach(lamp).to(hub).keep_local(out);
    }

    pub(super) fn turn_flat(mut hubs: Query<'_, &mut Transform2d, With<Hub>>) {
        for at in &mut hubs {
            at.turn += Angle::degrees(60);
        }
    }
}

type Host = Offscreen<Hosted>;

fn open(game: Game, device: &OpenedDevice) -> Outcome<Host> {
    let module = RulesModule::declared(
        module_path!(),
        "crate::game::play::hosted::draw_shapes_tests::moving::rules",
        Some("run"),
        None,
        (None, None, "it", None),
    );
    let mut host = Offscreen::new(
        Hosted::new(
            game.add(module)
                .component::<rules::Hub>()
                .component::<rules::Lamp>()
                .tick_rate(10)
                .test()?,
            Assets::default(),
            None,
        )?
        .offscreen(),
        &device.device,
        &device.capabilities,
        &device.queue,
        EXTENT,
    )?;
    host.enable_capture(1)?;
    Ok(host)
}

fn picture(host: &mut Host, millis: u64, output: &Path, name: &str) -> Outcome<Image> {
    assert!(host.step_at(Duration::from_millis(millis))?.submitted);
    let rgba = readback(host)?.rgba;
    image::save_buffer(
        output.join(format!("moving_{name}.png")),
        &rgba,
        EXTENT[0],
        EXTENT[1],
        image::ColorType::Rgba8,
    )?;
    Ok(Image {
        extent: EXTENT,
        rgba,
    })
}

/// The middle of everything red, in pixels.
#[expect(clippy::cast_precision_loss, reason = "a small picture")]
fn red(image: &Image) -> Option<[f32; 2]> {
    let [width, height] = image.extent;
    let (mut count, mut sum) = (0_u32, [0_u32; 2]);
    for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))) {
        let [r, g, b] = image.px(x, y);
        // The sky pales the side of a red thing that it lights.
        if r > 120 && 4 * u16::from(r) > 5 * u16::from(g.max(b)) {
            count += 1;
            sum = [sum[0] + x, sum[1] + y];
        }
    }
    (count > 20).then(|| sum.map(|sum| sum as f32 / count as f32 + 0.5))
}

fn near(at: [f32; 2], wanted: [f32; 2], within: f32) -> bool {
    at.iter().zip(wanted).all(|(a, b)| (a - b).abs() < within)
}

/// A followed runner stays in the middle of the picture, whether a frame function dressed it or
/// not.
fn check_followed(device: &OpenedDevice, output: &Path) -> Outcome {
    // More and less than one tick to a picture.
    for (dressed, step) in [(false, 25_u64), (false, 130), (true, 150), (false, 250)] {
        {
            let game = Game::new("Chase").scene(move |scene: &mut Scene| {
                let behind = Camera3d::following_my_character().offset(0.0, 0.0, 8.0);
                scene.camera(behind.fov(40.0));
                scene.players().spawn(rules::runner);
                scene.rules(rules::run);
                scene.each_frame(
                    move |runners: Query<'_, Entity, With<rules::Runner>>,
                          mut shown: Shown<'_, Model>| {
                        for runner in &runners {
                            if dressed {
                                shown.of(runner).offset([0.0, 0.0, 0.0001]);
                            }
                        }
                    },
                );
            });
            let mut host = open(game, device)?;
            for index in 1..=4 {
                let image = picture(&mut host, 200 + index * step, output, "followed")?;
                let at = red(&image).expect("a runner");
                assert!(
                    near(at, [320.0, 180.0], 1.0),
                    "dressed {dressed}, picture {index} at every {step} ms: {at:?}"
                );
            }
        }
    }
    Ok(())
}

/// Where the last picture was meant to show the lamp, in pixels.
fn lamp(host: &Host, flat: bool) -> Option<[f32; 2]> {
    let mut game = host.host().source().game.borrow_mut();
    let lamp = game.single::<With<rules::Lamp>>().expect("a lamp");
    let page = game.runtime.latest().expect("a page");
    let alpha = game.screen.drawn_alpha.expect("a picture");
    if flat {
        let looks = game.screen.looks.borrow();
        let handle = game.runtime.handle(lamp.stable()).expect("a live lamp");
        let showing = game.standing(&page).showing(alpha, Some(&looks));
        let stood = showing.shown::<Transform2d>(handle, lamp).expect("a place");
        let [x, y] = stood.pose.position;
        return (!stood.hidden).then_some([320.0 + x * 40.0, 180.0 - y * 40.0]);
    }
    let at = game.screen().model_pose(lamp)?.position;
    let view = game.screen.view3d.expect("a view");
    view.pixel(at, EXTENT.map(|axis| axis as f32))
}

/// A lamp on a turning hub is drawn where the hub's own picture carries it, between ticks and at
/// them, moves as a frame function moves the hub and is hidden with it.
fn check_carried(device: &OpenedDevice, output: &Path) -> Outcome {
    let solid = Game::new("Hub").scene(|scene: &mut Scene| {
        scene.camera(Camera3d::looking_at([0.0, 1.0, 12.0], [0.0, 1.0, 0.0]).fov(40.0));
        scene.on_enter(rules::hang);
        scene.rules(rules::turn);
        scene.each_frame(
            |hubs: Query<'_, Entity, With<rules::Hub>>,
             mut shown: Shown<'_, Model>,
             frame: Frame| {
                for hub in &hubs {
                    if frame.seconds() > 0.9 {
                        shown.of(hub).offset([-2.0, 0.0, 0.0]);
                    }
                    if frame.seconds() > 1.2 {
                        shown.of(hub).hide();
                    }
                }
            },
        );
    });
    let flat = Game::new("Flat hub").scene(|scene: &mut Scene| {
        scene.camera(Camera2d::exactly(16.0, 9.0));
        scene.on_enter(rules::hang_flat);
        scene.rules(rules::turn_flat);
        scene.each_frame(
            |hubs: Query<'_, Entity, With<rules::Hub>>,
             mut shown: Shown<'_, Sprite>,
             frame: Frame| {
                for hub in &hubs {
                    if frame.seconds() > 0.9 {
                        shown.of(hub).offset([-2.0, 0.0]);
                    }
                    if frame.seconds() > 1.2 {
                        shown.of(hub).hide();
                    }
                }
            },
        );
    });
    for (game, flat) in [(solid, false), (flat, true)] {
        let mut host = open(game, device)?;
        for millis in [150, 230, 380, 630, 650, 1160] {
            let name = if flat { "carried_flat" } else { "carried" };
            let image = picture(&mut host, millis, output, name)?;
            let at = red(&image).expect("a lamp");
            let wanted = lamp(&host, flat).expect("a lamp");
            assert!(
                near(at, wanted, 1.5),
                "flat {flat} at {millis} ms: {at:?}, not {wanted:?}"
            );
        }
        let hidden = picture(&mut host, 1250, output, "hidden")?;
        assert_eq!((red(&hidden), lamp(&host, flat)), (None, None));
    }
    Ok(())
}

/// What follows a cut is the same whatever was drawn before it, so that a shot does not show how
/// long its scene took to load.
fn check_cut(device: &OpenedDevice, output: &Path) -> Outcome {
    let shot = |before: u32| -> Outcome<Vec<u8>> {
        let game = Game::new("Cut").scene(|scene: &mut Scene| {
            scene.camera(Camera3d::looking_at([4.0, 5.0, 7.0], [0.0, 1.0, 0.0]).fov(40.0));
            scene.on_enter(rules::hang);
        });
        let mut host = open(game, device)?;
        for _ in 0..before {
            picture(&mut host, 0, output, "before_a_cut")?;
        }
        host.host().world().snap_camera();
        for millis in [0, 20, 40, 60, 80] {
            picture(&mut host, millis, output, "after_a_cut")?;
        }
        Ok(picture(&mut host, 100, output, &format!("cut_after_{before}"))?.rgba)
    };
    let (soon, late) = (shot(1)?, shot(4)?);
    let apart = soon.iter().zip(&late).filter(|(a, b)| a != b).count();
    assert_eq!(apart, 0, "a slower start changes the picture");
    Ok(())
}

pub(super) fn check(device: &OpenedDevice, output: &Path, log: &mut String) -> Outcome {
    check_followed(device, output)?;
    check_carried(device, output)?;
    check_cut(device, output)?;
    writeln!(
        log,
        "Moving things: a followed model stays put at any picture rate, and a part goes with its parent in 2D and 3D OK"
    )?;
    Ok(())
}
