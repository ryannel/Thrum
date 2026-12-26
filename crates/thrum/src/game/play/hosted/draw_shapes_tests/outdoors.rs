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
const REACH: usize = 40;

/// How many seconds the camera stays at each place.
const STAY: f32 = 0.1;

type Host = Offscreen<Hosted>;

/// A green plain seen from one place, and then from each of the others for `STAY` seconds.
fn open(first: &Camera3d, then: Vec<Camera3d>, device: &OpenedDevice) -> Outcome<Host> {
    let first = *first;
    let game = Game::new("Plain").scene(move |scene: &mut Scene| {
        scene.sky(Sky::clear().sun(30.0, 160.0));
        scene.ground(Ground::flat().material(Color::GREEN));
        scene.camera(first);
        scene.each_frame(move |mut camera: Screen<'_, Camera3d>, frame: Frame| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a small index"
            )]
            let place = (frame.seconds() / STAY) as usize;
            if let Some(then) = place.checked_sub(1).and_then(|index| then.get(index)) {
                *camera = *then;
            }
        });
    });
    hosted(game, device)
}

fn hosted(game: Game, device: &OpenedDevice) -> Outcome<Host> {
    played(game.test()?, device)
}

fn played(game: crate::TestGame, device: &OpenedDevice) -> Outcome<Host> {
    let mut host = Offscreen::new(
        Hosted::new(game, Assets::default(), None)?.offscreen(),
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

/// Below the sky each column is ground all the way down, with no line of the planet between, and the
/// haze over it only grows with distance, until the ground is the colour of the sky.
fn check_horizon(device: &OpenedDevice, output: &Path) -> Outcome {
    let views = [
        ("standing", [0.0, 2.0, 0.0], [0.0, 1.8, -10.0]),
        ("roof", [0.0, 30.0, 0.0], [0.0, 25.0, -100.0]),
        ("mountain", [0.0, 2000.0, 0.0], [0.0, 1000.0, -3000.0]),
        ("airliner", [0.0, 11000.0, 0.0], [0.0, 9000.0, -11000.0]),
        ("far_away", [250_000.0, 5.0, 0.0], [250_100.0, 3.0, 0.0]),
    ];
    for (name, eye, target) in views {
        let camera = Camera3d::looking_at(eye, target);
        // Rows from here on are surely ground: a level look meets the picture just above it.
        let down = (eye[1] - target[1]) / (target[0] - eye[0]).hypot(target[2] - eye[2]);
        let level = 0.5 - 0.5 * down / (0.5 * camera.fov.to_radians()).tan();
        let horizon = level * EXTENT[1] as f32 + 2.0;
        let mut host = open(&camera, Vec::new(), device)?;
        for millis in (20..=100).step_by(20) {
            let image = picture(&mut host, millis, output, name)?;
            for x in (0..EXTENT[0]).step_by(37) {
                let column: Vec<_> = (0..EXTENT[1])
                    .map(|y| image.px(x, y).map(i32::from))
                    .collect();
                let green = |y: usize| column[y][1] - column[y][2];
                // How green a row is beside its red and its blue. From an airliner all the ground is far,
                // and there is more blue in it than green.
                let own = |y: usize| 2 * column[y][1] - column[y][0] - column[y][2];
                assert!(
                    own(column.len() - 1) > own(0) + 40,
                    "{name}: no ground at column {x}"
                );
                // Green starts once, at the horizon.
                let mut starts = (1..column.len()).filter(|&y| green(y) - green(y - 1) > 12);
                let first = starts.next();
                let last = starts.next_back().or(first);
                assert!(
                    last.unwrap_or(0) - first.unwrap_or(0) < 4,
                    "{name}: an edge in the ground at column {x}, rows {first:?} and {last:?}"
                );
                // Going up from the nearest ground, its own colour only ever fades.
                let mut least = i32::MAX;
                let ground = (0..column.len()).rev();
                for y in ground.take_while(|&y| y as f32 > horizon) {
                    least = least.min(own(y));
                    assert!(
                        own(y) < least + 8,
                        "{name}: the haze thins out again at column {x}, row {y}, in picture {millis}: {:?}",
                        column[y]
                    );
                }
                // The sky fades into the ground with nothing darker than both between them.
                let light: Vec<_> = column.iter().map(|px| px.iter().sum::<i32>()).collect();
                for y in 1..light.len() - 1 {
                    let above = light[y.saturating_sub(REACH)..y].iter().max();
                    let below = light[y + 1..light.len().min(y + REACH)].iter().max();
                    let around = above.min(below).expect("rows around");
                    assert!(
                        light[y] * 100 > around * 92,
                        "{name}: a dark line at column {x}, row {y}, in picture {millis}: {:?}",
                        &column[y - 1..=y + 1]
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
    for millis in [20, 40] {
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
    let home = Camera3d::default();
    let from = |eye| Camera3d::looking_at(eye, [0.0; 3]);
    let nowhere = [[f32::NAN, 2.0, 8.0], [f32::INFINITY, 2.0, 8.0]];
    let far = [
        [0.0, 1.5e5, 8.0],
        [0.0, 1e6, 8.0],
        [1e30, 1e30, 8.0],
        [0.0, -1e6, 8.0],
    ];
    let places = nowhere.into_iter().chain(far).map(from).collect();
    let mut host = open(&home, places, device)?;
    let before = picture(&mut host, 50, output, "before")?.px(320, 300);
    for place in 1..=6 {
        for millis in [30, 70] {
            let after = picture(&mut host, place * 100 + millis, output, "anywhere")?.px(320, 300);
            // A camera with no place shows the last view that had one.
            if place <= 2 {
                let away = before.iter().zip(after).map(|(a, b)| a.abs_diff(b)).max();
                assert!(
                    away < Some(12),
                    "place {place}: {before:?} became {after:?}"
                );
            }
        }
    }
    Ok(())
}

/// A saved rule goes on under the same sky: the next picture is the last one, a tick later.
#[cfg(all(feature = "outdoors", feature = "dev"))]
fn check_saved_rule(mut host: Host, saved: Game, output: &Path) -> Outcome {
    let before = picture(&mut host, 140, output, "before_a_save")?;
    let (next, kept) = {
        let mut running = host.host().source().game.borrow_mut();
        let handoff = running.take_code_handoff()?;
        let (next, outcome) = super::super::content::start(&running, saved, handoff)?;
        (next, outcome.kept_world)
    };
    assert!(kept, "the world goes on");
    super::super::reload::install_program(host.host_mut(), next, Assets::default(), kept)?;
    let after = picture(&mut host, 160, output, "after_a_save")?;
    let changed = before.rgba.iter().zip(&after.rgba);
    let changed = changed.map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
    assert!(changed < 24, "a saved rule changed the sky by {changed}");
    Ok(())
}

/// With the Sun low, a storm still shows its sky and the ground, and neither is white.
#[cfg(feature = "outdoors")]
fn check_storm_at_dusk(device: &OpenedDevice, output: &Path) -> Outcome {
    let game = Game::new("Dusk").scene(|scene: &mut Scene| {
        scene.sky(Sky::clear().sun(4.0, 190.0));
        scene.ground(Ground::flat().material(Color::hex(0x006f_8f4a)));
        scene.camera(Camera3d::looking_at([0.0, 2.0, 0.0], [0.0, 4.6, -10.0]).fov(65.0));
        scene.weather(Weather::storm());
    });
    let mut host = hosted(game, device)?;
    for millis in [20, 40, 60] {
        let image = picture(&mut host, millis, output, "storm_at_dusk")?;
        let green = |y| i32::from(image.px(320, y)[1]);
        let (sky, ground) = (green(60), green(330));
        assert!(
            (90..225).contains(&sky) && (30..90).contains(&ground),
            "picture {millis}: the sky is {sky} and the ground {ground}"
        );
    }
    Ok(())
}

/// Under a thunderhead a closed sky is darker than without it, down to the horizon, and no colour comes
/// into it there. The camera opens for the dark ground, and the deck further off once turned white.
#[cfg(feature = "outdoors")]
fn check_thunderhead(device: &OpenedDevice, output: &Path) -> Outcome {
    let seen = |weather: Weather, name: &str| -> Outcome<[[f32; 3]; 3]> {
        let game = Game::new("Omen").scene(move |scene: &mut Scene| {
            scene.sky(Sky::clear().sun(45.0, 200.0));
            scene.ground(Ground::flat().material(Color::hex(0x005b_6f3c)));
            scene.camera(Camera3d::looking_at([0.0, 2.0, 0.0], [0.0, 4.5, -10.0]).fov(45.0));
            scene.weather(weather);
        });
        let mut host = hosted(game, device)?;
        for millis in [20, 40, 60, 80] {
            picture(&mut host, millis, output, name)?;
        }
        let image = picture(&mut host, 100, output, name)?;
        // Overhead, half way down and at the horizon.
        Ok(
            [0..60, 110..170, 250..280].map(|rows: std::ops::Range<u32>| {
                let mut sum = [0.0; 3];
                let mut count = 0.0;
                for (y, x) in rows.flat_map(|y| (0..EXTENT[0]).step_by(5).map(move |x| (y, x))) {
                    let pixel = image.px(x, y).map(f32::from);
                    sum = std::array::from_fn(|channel| sum[channel] + pixel[channel]);
                    count += 1.0;
                }
                sum.map(|channel| channel / count)
            }),
        )
    };
    for (weather, name) in [
        (Weather::overcast(), "overcast"),
        (Weather::storm(), "storm"),
    ] {
        let mut under = weather;
        under.call_thunderhead(Vec3::ZERO, Seconds::ZERO);
        let deck = seen(weather, name)?;
        let under = seen(under, &format!("{name}_under_a_thunderhead"))?;
        for (deck, under) in deck.iter().zip(&under) {
            let green = [deck, under].map(|part| part[1]);
            let warm = [deck, under].map(|part| part[0] - part[2]);
            assert!(
                green[1] < green[0] + 6.0 && warm[1] < warm[0] + 6.0,
                "{name}: {deck:?} without a thunderhead and {under:?} under it"
            );
        }
        assert!(
            under[0][1] < 0.8 * deck[0][1],
            "{name}: it is dark under a thunderhead: {deck:?} became {under:?}"
        );
    }
    Ok(())
}

/// A storm closes the sky over a scene, and a scene without weather in the same game stays clear.
#[cfg(feature = "outdoors")]
pub(super) fn check_weather(device: &OpenedDevice, output: &Path) -> Outcome {
    #[derive(Scene, Default)]
    struct Moor;

    #[derive(Scene)]
    struct Desert;

    fn view<S: crate::SceneType>(scene: &mut Scene<S>) {
        scene.sky(Sky::clear().sun(40.0, 160.0));
        scene.camera(Camera3d::looking_at([0.0, 2.0, 0.0], [0.0, 12.0, -20.0]));
    }
    let game = || {
        let game = Game::new("Weather").scene(|scene: &mut Scene<Moor>| {
            view(scene);
            scene.weather(Weather::storm());
        });
        game.scene(view::<Desert>)
    };
    let light = |game: crate::TestGame, name| -> Outcome<(Host, i32)> {
        let mut host = played(game, device)?;
        let mut sky = 0;
        for millis in (20..=120).step_by(20) {
            let image = picture(&mut host, millis, output, name)?;
            let [red, _, blue] = image.px(320, 60).map(i32::from);
            sky = blue - red;
        }
        Ok((host, sky))
    };
    check_storm_at_dusk(device, output)?;
    check_thunderhead(device, output)?;
    let (_, clear) = light(game().test_in(Desert)?, "desert")?;
    let (host, storm) = light(game().test()?, "storm")?;
    assert!(
        storm * 3 < clear,
        "how blue a storm's sky is, {storm}, beside a clear one, {clear}"
    );
    #[cfg(feature = "dev")]
    check_saved_rule(host, game(), output)?;
    #[cfg(not(feature = "dev"))]
    drop(host);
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
