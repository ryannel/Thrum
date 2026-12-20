//! RENDER-2D WP13.2: the SDK's play host draws a lit scene's ambient colour, a `Light2d` at the
//! pose each picture shows, unlit and glowing sprites, a frame function's ambient colour and a
//! light drawn with no entity in submitted Metal pixels, and a scene that is not lit submits
//! the same frame with a `Light2d` in it as without. The game is `lights_tests/proof.rs` with
//! its rules in `lights_tests/rules.rs`, which the Chrome record builds too. Its sheet is WP9's,
//! cooked by Nextest's setup script `crates/thrum/tests/cook_sprite_looks.py`.
//! `THRUM_LIGHTS_OUTPUT` names a folder for the pictures and the readings; without it they go
//! to the system's temporary folder.

#[cfg(target_os = "macos")]
use std::{error::Error, fmt::Write as _, path::PathBuf, time::Duration};

#[cfg(target_os = "macos")]
use thrum_app::offscreen::Offscreen;
#[cfg(target_os = "macos")]
use thrum_render::{
    capabilities::{DeviceRecipe, OpenedDevice},
    synthetic::CaptureSource,
};

#[cfg(target_os = "macos")]
use super::{Hosted, Stored};
#[cfg(target_os = "macos")]
use crate::Transform2d;

#[cfg(target_os = "macos")]
#[expect(
    unreachable_pub,
    reason = "a hosted proof game makes these its crate's public rules"
)]
mod rules;

#[cfg(target_os = "macos")]
#[expect(unreachable_pub, reason = "a hosted proof game makes these public")]
mod proof;

#[cfg(target_os = "macos")]
use proof::{AMBIENT, BACKGROUND, DENSITY, EXTENT, FLASH, world};
#[cfg(target_os = "macos")]
use rules::{GLOW, KNOWN, at};

#[cfg(target_os = "macos")]
type Outcome<T = ()> = Result<T, Box<dyn Error>>;

/// One submitted picture with what the screen gave the renderer for it.
#[cfg(target_os = "macos")]
struct Shown {
    rgba: Vec<u8>,
    alpha: f32,
    tick: u64,
    ambient: [f32; 3],
    drawn_lights: usize,
    /// The mover's light as the SDK gave it, and the mover's two endpoints along x.
    lamp: Option<[f32; 2]>,
    stride: [f32; 2],
}

#[cfg(target_os = "macos")]
impl Shown {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "proof points lie inside the picture"
    )]
    fn at(&self, place: [f32; 2]) -> [u8; 3] {
        let column = (EXTENT[0] as f32 / 2.0 + place[0] * DENSITY).floor() as usize;
        let row = (EXTENT[1] as f32 / 2.0 - place[1] * DENSITY).floor() as usize;
        let index = (row * EXTENT[0] as usize + column) * 4;
        [self.rgba[index], self.rgba[index + 1], self.rgba[index + 2]]
    }

    /// Every pixel in a world band, with its world place.
    #[expect(
        clippy::cast_precision_loss,
        reason = "picture coordinates fit a float"
    )]
    fn band(&self, band: [f32; 4]) -> impl Iterator<Item = ([f32; 2], [u8; 3])> + '_ {
        let width = EXTENT[0] as usize;
        self.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter_map(move |(index, pixel)| {
                let x = ((index % width) as f32 + 0.5 - EXTENT[0] as f32 / 2.0) / DENSITY;
                let y = (EXTENT[1] as f32 / 2.0 - (index / width) as f32 - 0.5) / DENSITY;
                (x >= band[0] && x <= band[2] && y >= band[1] && y <= band[3])
                    .then_some(([x, y], [pixel[0], pixel[1], pixel[2]]))
            })
    }
}

/// The 8-bit sRGB code of a linear value.
#[cfg(target_os = "macos")]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a clamped code fits a byte"
)]
fn code(linear: f32) -> u8 {
    let encoded = if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (encoded.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(target_os = "macos")]
fn codes(linear: [f32; 3]) -> [u8; 3] {
    linear.map(code)
}

#[cfg(target_os = "macos")]
fn rgb(colour: crate::Color) -> [f32; 3] {
    let [r, g, b, _] = colour.0.map(crate::Num::float);
    [r, g, b]
}

#[cfg(target_os = "macos")]
fn times(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|channel| a[channel] * b[channel])
}

#[cfg(target_os = "macos")]
fn within_one(found: [u8; 3], expected: [u8; 3]) -> bool {
    (0..3).all(|channel| found[channel].abs_diff(expected[channel]) <= 1)
}

#[cfg(target_os = "macos")]
fn check(log: &mut String, what: &str, found: [u8; 3], expected: [u8; 3]) -> Outcome {
    writeln!(
        log,
        "{what}: {found:?}, expected {expected:?} within one code"
    )?;
    if within_one(found, expected) {
        Ok(())
    } else {
        Err(format!("{what}: {found:?} against {expected:?}").into())
    }
}

/// Run one scene of the proof game and keep four pictures, at a quarter and three quarters
/// between two pairs of ticks.
#[cfg(target_os = "macos")]
fn pictures(
    scene: &str,
    device: &OpenedDevice,
    output: &std::path::Path,
    log: &mut String,
) -> Outcome<Vec<Shown>> {
    let assets = super::sprite_looks_tests::cooked()?;
    let game = proof::game(None, scene).test()?;
    assets.verify(&game)?;
    let cooked = assets.store.clone().map(Into::into);
    let mut host = Offscreen::new(
        Hosted::new(game, assets, cooked)?,
        &device.device,
        &device.capabilities,
        &device.queue,
        EXTENT,
    )?;
    for frame in 0..10 {
        host.step_at(Duration::from_millis(100 * frame))?;
        super::super::mac::wait_frames(&mut host)?;
    }
    host.enable_capture(1)?;
    let mut shown = Vec::new();
    for (index, millis) in [1025_u64, 1075, 1125, 1175].into_iter().enumerate() {
        assert!(host.step_at(Duration::from_millis(millis))?.submitted);
        let submitted = super::sprite_looks_tests::readback(&mut host)?;
        assert_eq!(submitted.pixel_source, CaptureSource::Sdr);
        assert_eq!(submitted.extent, EXTENT);
        let stats = submitted.sample.sprites.ok_or("sprite pass recorded")?;
        assert_eq!((stats.pending_sheet_rows, stats.missing_frame_rows), (0, 0));
        let (ambient, drawn_lights, lamp, stride) = {
            let source = host.host().source();
            let game = source.game.borrow_mut();
            let looks = game.screen.looks.borrow();
            let lights = &looks.lights;
            let ambient = lights.ambient.map_or([1.0; 3], rgb);
            let drawn = lights
                .lights
                .iter()
                .filter(|light| light.entity.is_none())
                .count();
            let lamp = lights
                .lights
                .iter()
                .find(|light| light.entity.is_some())
                .map(|light| light.at);
            let page = game.runtime.latest().ok_or("published pair")?;
            let mover = game.single::<crate::With<rules::Mover>>()?;
            let handle = game.runtime.handle(mover.stable()).ok_or("live mover")?;
            let x = |at: Transform2d| at.position.x.float();
            let to = x(page
                .component::<Stored<Transform2d>>(handle)
                .ok_or("pose")?
                .0);
            let from = x(page
                .previous_component::<Stored<Transform2d>>(handle)
                .ok_or("previous pose")?
                .0);
            (ambient, drawn, lamp, [from, to])
        };
        let alpha = submitted.sample.presentation_alpha;
        let name = format!("{}-{index}", scene.to_lowercase());
        let path = output.join(format!("{name}.png"));
        image::save_buffer(
            &path,
            &submitted.rgba,
            EXTENT[0],
            EXTENT[1],
            image::ColorType::Rgba8,
        )?;
        writeln!(
            log,
            "{name} at {millis} ms: tick {} fraction {alpha:.4} submission {} lights packed {} dropped {} ambient {ambient:?} drawn lights {drawn_lights} lamp {lamp:?} mover {stride:?}; saved {} T2={}",
            submitted.sample.tick,
            submitted.sample.submission_order,
            stats.lights,
            stats.dropped_lights,
            path.display(),
            thrum_asset::ContentHash::of(&submitted.rgba)
        )?;
        shown.push(Shown {
            rgba: submitted.rgba.clone(),
            alpha,
            tick: submitted.sample.tick,
            ambient,
            drawn_lights,
            lamp,
            stride,
        });
        host.recycle(submitted);
    }
    Ok(shown)
}

/// Readings (1), (3), (4) and (5) of one lit picture.
#[cfg(target_os = "macos")]
fn read_still(picture: &Shown, log: &mut String) -> Outcome {
    let ambient = picture.ambient;
    let lit = |colour: [f32; 3]| codes(times(colour, ambient));
    check(
        log,
        "(1) background",
        picture.at([-4.0, 4.5]),
        lit(BACKGROUND),
    )?;
    check(
        log,
        "(1) gap between sprites",
        picture.at([-7.0, 3.0]),
        lit(BACKGROUND),
    )?;
    check(
        log,
        "(1) sprite",
        picture.at(world(at::LEFT)),
        lit(rgb(KNOWN)),
    )?;
    check(
        log,
        "(3) unlit sprite",
        picture.at(world(at::UNLIT)),
        codes(rgb(KNOWN)),
    )?;
    let glow = std::array::from_fn(|c| BACKGROUND[c] * ambient[c] + rgb(GLOW)[c]);
    check(
        log,
        "(3) unlit glow over the background",
        picture.at(world(at::GLOW)),
        codes(glow),
    )?;
    check(
        log,
        "(4) sprite far from every light",
        picture.at(world(at::FAR)),
        lit(rgb(KNOWN)),
    )?;
    let flash = if picture.drawn_lights > 0 {
        std::array::from_fn(|c| BACKGROUND[c] * (ambient[c] + FLASH[c]))
    } else {
        times(BACKGROUND, ambient)
    };
    check(
        log,
        &format!(
            "(5) background at the drawn light's place, {} drawn",
            picture.drawn_lights
        ),
        picture.at(world(at::FLASH)),
        codes(flash),
    )
}

/// Reading (2): the lamp's brightest point and its entity's sprite pivot.
#[cfg(target_os = "macos")]
fn read_motion(picture: &Shown, log: &mut String) -> Outcome {
    let [from, to] = picture.stride;
    assert_eq!((to - from).abs(), 8.0);
    let y = world(at::MOVER)[1];
    let shown_x = from + picture.alpha * (to - from);
    // Within the picture on every side: the mover's row sits two units above the bottom edge.
    let band = [shown_x - 1.9, y - 1.9, shown_x + 1.9, y + 1.9];
    let dark = codes(times(BACKGROUND, picture.ambient));
    let green = |pixel: [u8; 3]| pixel[1] > 150 && pixel[0] < 90 && pixel[2] < 90;
    let mut sum = [0.0_f64; 3];
    let mut pivot = [0.0_f64; 3];
    let mut peak = (0_i32, Vec::new());
    for (place, pixel) in picture.band(band) {
        if green(pixel) {
            pivot[0] += f64::from(place[0]);
            pivot[1] += f64::from(place[1]);
            pivot[2] += 1.0;
            continue;
        }
        let weight: i32 = (0..3)
            .map(|c| i32::from(pixel[c]) - i32::from(dark[c]))
            .sum::<i32>()
            .max(0);
        sum[0] += f64::from(weight) * f64::from(place[0]);
        sum[1] += f64::from(weight) * f64::from(place[1]);
        sum[2] += f64::from(weight);
        let brightness = pixel.iter().map(|&value| i32::from(value)).sum::<i32>();
        if brightness > peak.0 + 2 {
            peak = (brightness, vec![place]);
        } else if brightness + 2 >= peak.0 {
            peak.1.push(place);
        }
    }
    if sum[2] == 0.0 || pivot[2] == 0.0 {
        return Err(format!(
            "no light or no pivot in the mover's band {band:?} at fraction {} of {from} -> {to}: weight {}, green pixels {}, lamp {:?}",
            picture.alpha, sum[2], pivot[2], picture.lamp
        )
        .into());
    }
    #[expect(clippy::cast_possible_truncation, reason = "world units fit a float")]
    let centre = |sum: [f64; 3]| [(sum[0] / sum[2]) as f32, (sum[1] / sum[2]) as f32];
    let light = centre(sum);
    let pivot = centre(pivot);
    #[expect(clippy::cast_precision_loss, reason = "a few pixels")]
    let brightest = {
        let count = peak.1.len() as f32;
        [0, 1].map(|axis| peak.1.iter().map(|place| place[axis]).sum::<f32>() / count)
    };
    let along = (light[0] - from) * (to - from).signum();
    let apart = [0, 1].map(|axis| (light[axis] - pivot[axis]) * DENSITY);
    let brightest_apart = [0, 1].map(|axis| (brightest[axis] - pivot[axis]) * DENSITY);
    writeln!(
        log,
        "(2) at fraction {:.4} the mover {from} -> {to}: the light's centre of brightness {light:?} is {along:.4} units along (expected {:.4}), {apart:?} output pixels from the sprite's pivot {pivot:?}; its brightest pixels ({} within two codes of the peak) centre on {brightest:?}, {brightest_apart:?} pixels from the pivot; the SDK gave the light at {:?}",
        picture.alpha,
        picture.alpha * 8.0,
        peak.1.len(),
        picture.lamp,
    )?;
    if (along - picture.alpha * 8.0).abs() * DENSITY > 2.0
        || apart.iter().any(|value| value.abs() > 2.0)
        || brightest_apart.iter().any(|value| value.abs() > 2.0)
    {
        return Err(format!("the light is not at its entity's pivot: {log}").into());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "device: cooks a sheet and reads submitted Metal pixels"]
fn lights_on_metal() -> Outcome {
    let output = std::env::var_os("THRUM_LIGHTS_OUTPUT").map_or_else(
        || std::env::temp_dir().join(format!("thrum-lights-{}", std::process::id())),
        PathBuf::from,
    );
    std::fs::create_dir_all(&output)?;
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let device = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    let mut log = format!("device={}\n", device.capabilities.adapter().name);
    let lit = pictures("Lit", &device, &output, &mut log)?;
    let mut seen = [false; 4];
    for (index, picture) in lit.iter().enumerate() {
        writeln!(log, "lit picture {index}, tick {}:", picture.tick)?;
        read_still(picture, &mut log)?;
        read_motion(picture, &mut log)?;
        let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|c| (a[c] - b[c]).abs() < 1e-6);
        let white = near(picture.ambient, [1.0; 3]);
        let next = lit.get(index + 1);
        if white && next.is_some_and(|next| near(next.ambient, rgb(AMBIENT))) {
            seen[0] = true;
        }
        if picture.drawn_lights > 0 && next.is_some_and(|next| next.drawn_lights == 0) {
            seen[1] = true;
        }
        let fraction = (picture.alpha - 0.25).abs() < 0.01;
        seen[2] |= fraction;
        seen[3] |= (picture.alpha - 0.75).abs() < 0.01;
    }
    writeln!(
        log,
        "(4) a white picture followed by a dark one: {}; (5) a picture with a drawn light followed by one without: {}; (2) fractions 0.25 and 0.75 read: {} {}",
        seen[0], seen[1], seen[2], seen[3]
    )?;
    assert_eq!(seen, [true; 4], "{log}");
    let plain = pictures("Plain", &device, &output, &mut log)?;
    let bare = pictures("Bare", &device, &output, &mut log)?;
    for (index, (with, without)) in plain.iter().zip(&bare).enumerate() {
        let same = with.rgba == without.rgba;
        writeln!(
            log,
            "(6) not lit, picture {index}: the frame with a Light2d equals the frame without: {same}"
        )?;
        assert!(same, "{log}");
    }
    print!("{log}");
    std::fs::write(output.join("readings.txt"), &log)?;
    Ok(())
}
