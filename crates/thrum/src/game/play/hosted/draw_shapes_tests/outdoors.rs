//! The ground out to the horizon, and a camera at the ends of the world, in submitted Metal pixels.
use std::{fmt::Write as _, path::Path, time::Duration};

use thrum_app::offscreen::Offscreen;
use thrum_render::capabilities::OpenedDevice;

use super::{
    super::{super::super::assets::Assets, Hosted, sprite_looks_tests::readback},
    Image, Outcome,
};
use crate::prelude::*;

const EXTENT: [u32; 2] = [640, 360];

/// How many rows a dark band between the sky and the ground could take.
const REACH: u32 = 40;

type Host = Offscreen<Hosted>;

/// A green plain seen from one place, and from another once the scene has run for `then`.
fn open(first: &Camera3d, then: Option<&Camera3d>, device: &OpenedDevice) -> Outcome<Host> {
    let (first, then) = (*first, then.copied());
    let game = Game::new("Plain").scene(move |scene: &mut Scene| {
        scene.sky(Sky::clear().sun(30.0, 160.0));
        scene.ground(Ground::flat().material(Color::GREEN));
        scene.camera(first);
        scene.each_frame(move |mut camera: Screen<'_, Camera3d>, frame: Frame| {
            if let Some(then) = then.filter(|_| frame.seconds() > 0.05) {
                *camera = then;
            }
        });
    });
    hosted(game, device)
}

fn hosted(game: Game, device: &OpenedDevice) -> Outcome<Host> {
    let mut host = Offscreen::new(
        Hosted::new(game.test()?, Assets::default(), None)?,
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
        output.join(format!("outdoors_{name}.png")),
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

/// Below the sky each column is ground all the way down, with no line of the planet between.
fn check_horizon(device: &OpenedDevice, output: &Path) -> Outcome {
    let views = [
        ("standing", [0.0, 2.0, 0.0], [0.0, 1.8, -10.0]),
        ("orbiting", [0.0, 4.0, 5.0], [0.0, 1.6, 0.0]),
        ("roof", [0.0, 30.0, 0.0], [0.0, 25.0, -100.0]),
        ("hill", [0.0, 300.0, 0.0], [0.0, 250.0, -1000.0]),
        ("mountain", [0.0, 2000.0, 0.0], [0.0, 1000.0, -3000.0]),
        ("airliner", [0.0, 11_000.0, 0.0], [0.0, 9_000.0, -11_000.0]),
        ("away", [0.0, 5.0, 3990.0], [0.0, 3.0, 4100.0]),
        ("far_away", [250_000.0, 5.0, 0.0], [250_100.0, 3.0, 0.0]),
    ];
    for (name, eye, target) in views {
        let mut host = open(&Camera3d::looking_at(eye, target), None, device)?;
        for millis in (20..=160).step_by(20) {
            let image = picture(&mut host, millis, output, name)?;
            for x in (0..EXTENT[0]).step_by(9) {
                let [r, g, b] = image.px(x, EXTENT[1] - 1);
                assert!(g > r && g > b, "{name}: no ground at column {x}");
                // Green starts once, at the horizon.
                let green = |y| {
                    let [_, g, b] = image.px(x, y);
                    i32::from(g) - i32::from(b)
                };
                let mut starts = (1..EXTENT[1]).filter(|&y| green(y) - green(y - 1) > 12);
                let first = starts.next();
                let last = starts.next_back().or(first);
                assert!(
                    last.unwrap_or(0) - first.unwrap_or(0) < 4,
                    "{name}: an edge in the ground at column {x}, rows {first:?} and {last:?}"
                );
                let light = |y| image.px(x, y).map(u32::from).iter().sum::<u32>();
                // The sky fades into the ground with nothing darker than both between them.
                for y in 1..EXTENT[1] - 1 {
                    let above = (y.saturating_sub(REACH)..y).map(light).max();
                    let below = (y + 1..EXTENT[1].min(y + REACH)).map(light).max();
                    let around = above.min(below).expect("rows around");
                    assert!(
                        light(y) * 100 > around * 92,
                        "{name}: a dark line at column {x}, row {y}, in picture {millis}: {:?}",
                        [y - 1, y, y + 1].map(|y| image.px(x, y))
                    );
                }
            }
        }
    }
    Ok(())
}

/// A scene with only an interface has the sky behind all of it.
fn check_menu(device: &OpenedDevice, output: &Path) -> Outcome {
    #[derive(Scene, Default)]
    struct Menu;

    #[derive(Scene)]
    struct Field;

    let game = Game::new("Menu").scene(|_: &mut Scene<Menu>| {});
    let game = game.scene(|scene: &mut Scene<Field>| scene.camera(Camera3d::default()));
    let mut host = hosted(game, device)?;
    for millis in [20, 200] {
        let image = picture(&mut host, millis, output, "menu")?;
        for (x, y) in [(0, 0), (320, 180), (0, 359), (320, 359), (639, 359)] {
            let [r, g, b] = image.px(x, y);
            assert!(b >= g && g > r && b > 80, "{x}, {y}: {:?}", [r, g, b]);
        }
    }
    Ok(())
}

/// Wherever a frame function puts the camera, the next picture is drawn.
fn check_anywhere(device: &OpenedDevice, output: &Path) -> Outcome {
    let nowhere = f32::NAN;
    for eye in [
        [nowhere, 2.0, 8.0],
        [f32::INFINITY, 2.0, 8.0],
        [0.0, 1.5e5, 8.0],
        [0.0, 1e6, 8.0],
        [1e30, 1e30, 8.0],
        [0.0, -1e6, 8.0],
    ] {
        let then = Camera3d::looking_at(eye, [0.0; 3]);
        let mut host = open(&Camera3d::default(), Some(&then), device)?;
        let before = picture(&mut host, 20, output, "before")?;
        for millis in [200, 300] {
            let after = picture(&mut host, millis, output, "anywhere")?;
            if !eye.iter().all(|axis| axis.is_finite()) {
                let [a, b] = [&before, &after].map(|image| image.px(320, 300));
                assert_eq!(a[1] > a[0], b[1] > b[0], "{eye:?}: {a:?} became {b:?}");
            }
        }
    }
    Ok(())
}

pub(super) fn check(device: &OpenedDevice, output: &Path, log: &mut String) -> Outcome {
    check_horizon(device, output)?;
    check_menu(device, output)?;
    check_anywhere(device, output)?;
    writeln!(
        log,
        "Outdoors: ground to the horizon from 2 m to 11 km up, and a camera anywhere OK"
    )?;
    Ok(())
}
