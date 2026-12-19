//! RENDER-2D WP9.2: the SDK's play host draws a frame function's turn, squash, mirror and
//! alpha, and its sprites that are no entity, in submitted Metal pixels. The game is
//! `sprite_looks_tests/proof.rs` with its rules in `sprite_looks_tests/rules.rs`, which the
//! Chrome record builds too; its sheet is `tests/fixtures/sprite_looks/looks`. The test cooks
//! its sheet with the workspace's `thrum-cook`. `THRUM_SPRITE_LOOKS_OUTPUT` names a folder
//! for the pictures and the readings; without it they go to the system's temporary folder.

#[cfg(target_os = "macos")]
use std::{
    error::Error,
    fmt::Write as _,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

#[cfg(target_os = "macos")]
use thrum_app::offscreen::Offscreen;
#[cfg(target_os = "macos")]
use thrum_render::{
    capabilities::{DeviceRecipe, OpenedDevice},
    runtime::SubmittedImage,
    synthetic::CaptureSource,
};

#[cfg(target_os = "macos")]
use super::{Assets, Hosted, Stored};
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
use proof::{DENSITY, EXTENT, KNOWN, world};
#[cfg(target_os = "macos")]
use rules::at;

/// How far each mover goes in a tick, in drawing units.
#[cfg(target_os = "macos")]
const STRIDE: f32 = 8.0;

#[cfg(target_os = "macos")]
type Outcome<T = ()> = Result<T, Box<dyn Error>>;

/// Cook the proof sheet with the workspace's cooker and read its catalog.
#[cfg(target_os = "macos")]
fn cooked(output: &Path) -> Outcome<Assets> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.join("../..");
    let fixture = manifest.join("tests/fixtures/sprite_looks");
    let store = output.join("store");
    let cargo = option_env!("CARGO").unwrap_or("cargo");
    let cook = |args: &[&std::ffi::OsStr]| -> Outcome<Vec<u8>> {
        let result = Command::new(cargo)
            .args([
                "run",
                "--locked",
                "--offline",
                "-q",
                "-p",
                "thrum-cook",
                "--",
            ])
            .args(args)
            .current_dir(&root)
            .output()?;
        if !result.status.success() {
            return Err(format!(
                "thrum-cook {args:?} failed: {}",
                String::from_utf8_lossy(&result.stderr)
            )
            .into());
        }
        Ok(result.stdout)
    };
    let catalog = cook(&["sdk-catalog".as_ref(), fixture.as_os_str()])?;
    if store.exists() {
        std::fs::remove_dir_all(&store)?;
    }
    cook(&["cook".as_ref(), fixture.as_os_str(), store.as_os_str()])?;
    Ok(Assets::read(std::str::from_utf8(&catalog)?, Some(store))?)
}

#[cfg(target_os = "macos")]
fn readback(host: &mut Offscreen<Hosted>) -> Outcome<SubmittedImage> {
    super::super::mac::wait_frames(host)?;
    let limit = std::time::Instant::now() + Duration::from_secs(8);
    while std::time::Instant::now() < limit {
        host.completed()?;
        if let Some(image) = host.image()? {
            return Ok(image);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    Err("no submitted image".into())
}

/// One submitted picture, read in world units.
#[cfg(target_os = "macos")]
struct Picture<'a> {
    pixels: &'a [[u8; 4]],
}

#[cfg(target_os = "macos")]
impl Picture<'_> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "proof points lie inside the picture"
    )]
    fn at(&self, x: f32, y: f32) -> [u8; 4] {
        let column = (EXTENT[0] as f32 / 2.0 + x * DENSITY).floor() as usize;
        let row = (EXTENT[1] as f32 / 2.0 - y * DENSITY).floor() as usize;
        self.pixels[row * EXTENT[0] as usize + column]
    }

    /// The colour at a sprite's local point, about its pivot.
    fn local(&self, pivot: [f32; 2], x: f32, y: f32) -> [u8; 4] {
        self.at(pivot[0] + x, pivot[1] + y)
    }

    /// The covered run through the pivot along each axis, in output pixels.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "proof points lie inside the picture"
    )]
    fn extent(&self, pivot: [f32; 2]) -> ([usize; 2], [f32; 2]) {
        let width = EXTENT[0] as usize;
        let column = (EXTENT[0] as f32 / 2.0 + pivot[0] * DENSITY).floor() as usize;
        let row = (EXTENT[1] as f32 / 2.0 - pivot[1] * DENSITY).floor() as usize;
        let lit = |pixel: [u8; 4]| pixel[0] > 127;
        let span = |at: &dyn Fn(usize) -> [u8; 4], from: usize, limit: usize| {
            let mut low = from;
            while low > 0 && lit(at(low - 1)) {
                low -= 1;
            }
            let mut high = from;
            while high + 1 < limit && lit(at(high + 1)) {
                high += 1;
            }
            (high + 1 - low, (low + high + 1) as f32 / 2.0)
        };
        let (across, centre_x) = span(&|x| self.pixels[row * width + x], column, width);
        let (down, centre_y) = span(
            &|y| self.pixels[y * width + column],
            row,
            EXTENT[1] as usize,
        );
        (
            [across, down],
            [
                (centre_x - EXTENT[0] as f32 / 2.0) / DENSITY,
                (EXTENT[1] as f32 / 2.0 - centre_y) / DENSITY,
            ],
        )
    }

    /// The weighted centre, in world units, of the pixels in a band that `weight` counts.
    #[expect(
        clippy::cast_precision_loss,
        reason = "picture coordinates fit a float"
    )]
    fn centroid(&self, band: [f32; 4], weight: impl Fn([u8; 4]) -> f32) -> [f32; 2] {
        let width = EXTENT[0] as usize;
        let mut sum = [0.0_f64; 3];
        for (index, &pixel) in self.pixels.iter().enumerate() {
            let x = ((index % width) as f32 + 0.5 - EXTENT[0] as f32 / 2.0) / DENSITY;
            let y = (EXTENT[1] as f32 / 2.0 - (index / width) as f32 - 0.5) / DENSITY;
            if x < band[0] || x > band[2] || y < band[1] || y > band[3] {
                continue;
            }
            let w = f64::from(weight(pixel));
            sum[0] += w * f64::from(x);
            sum[1] += w * f64::from(y);
            sum[2] += w;
        }
        assert!(sum[2] > 0.0, "nothing in the band {band:?}");
        #[expect(clippy::cast_possible_truncation, reason = "world units fit a float")]
        [(sum[0] / sum[2]) as f32, (sum[1] / sum[2]) as f32]
    }
}

#[cfg(target_os = "macos")]
#[derive(Debug, PartialEq)]
enum Hue {
    Red,
    Green,
    Blue,
    Grey,
    Black,
    Other,
}

#[cfg(target_os = "macos")]
fn hue(pixel: [u8; 4]) -> Hue {
    let [r, g, b, _] = pixel.map(i32::from);
    match (r, g, b) {
        (200.., ..60, ..60) => Hue::Red,
        (..60, 200.., ..60) => Hue::Green,
        (..60, ..60, 200..) => Hue::Blue,
        (..20, ..20, ..20) => Hue::Black,
        _ if (r - g).abs() < 8 && (g - b).abs() < 8 && (100..160).contains(&r) => Hue::Grey,
        _ => Hue::Other,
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
fn within_one(found: [u8; 4], expected: [u8; 3]) -> bool {
    (0..3).all(|channel| found[channel].abs_diff(expected[channel]) <= 1)
}

/// Readings (1), (2), (3) and (6), for dressed entities and for drawn sprites.
#[cfg(target_os = "macos")]
fn read_still(picture: &Picture<'_>, log: &mut String) -> Outcome {
    let q = 0.375;
    for (name, pivot) in [
        ("dressed", world(at::TURNED)),
        ("drawn", world(at::DRAWN_TURNED)),
    ] {
        let corners = [
            picture.local(pivot, -q, q),
            picture.local(pivot, q, q),
            picture.local(pivot, -q, -q),
            picture.local(pivot, q, -q),
        ];
        writeln!(
            log,
            "(1) {name} quarter turn: top-left {:?} top-right {:?} bottom-left {:?} bottom-right {:?}",
            corners[0], corners[1], corners[2], corners[3]
        )?;
        // A quarter turn counterclockwise takes the top-left corner to the bottom-left
        // and the top-right to the top-left.
        assert_eq!(
            corners.map(hue),
            [Hue::Blue, Hue::Grey, Hue::Red, Hue::Grey],
            "{name} turn"
        );
    }
    for (name, pivot) in [
        ("dressed", world(at::MIRRORED)),
        ("drawn", world(at::DRAWN_MIRRORED)),
    ] {
        let corners = [
            picture.local(pivot, -q, q),
            picture.local(pivot, q, q),
            picture.local(pivot, -q, -q),
            picture.local(pivot, q, -q),
        ];
        writeln!(
            log,
            "(1) {name} top-to-bottom mirror: top-left {:?} top-right {:?} bottom-left {:?} bottom-right {:?}",
            corners[0], corners[1], corners[2], corners[3]
        )?;
        assert_eq!(
            corners.map(hue),
            [Hue::Grey, Hue::Grey, Hue::Red, Hue::Blue],
            "{name} mirror"
        );
    }
    for (name, pivot) in [
        ("dressed", world(at::SQUASHED)),
        ("drawn", world(at::DRAWN_SQUASHED)),
    ] {
        let (size, centre) = picture.extent(pivot);
        writeln!(
            log,
            "(2) {name} scale 2 by 0.5: covers {size:?} output pixels (one unit is {DENSITY}), centred at {centre:?}, pivot {pivot:?}"
        )?;
        assert!(
            size[0].abs_diff(64) <= 1 && size[1].abs_diff(16) <= 1,
            "{name} {size:?}"
        );
        assert!((0..2).all(|axis| (centre[axis] - pivot[axis]).abs() * DENSITY <= 0.5));
    }
    let half = code(0.5);
    assert_eq!(half, 188);
    let over = KNOWN.map(|value| code(0.5 + 0.5 * value));
    for (name, pivot, expected) in [
        (
            "frame function's alpha over black",
            world(at::FADED),
            [half; 3],
        ),
        (
            "entity colour's alpha over black",
            world(at::OWN_ALPHA),
            [half; 3],
        ),
        (
            "drawn sprite's alpha over black",
            world(at::DRAWN_FADED),
            [half; 3],
        ),
        (
            "frame function's alpha over the known colour",
            world(at::FADED_OVER),
            over,
        ),
        (
            "entity colour's alpha over the known colour",
            world(at::OWN_ALPHA_OVER),
            over,
        ),
    ] {
        let found = picture.at(pivot[0], pivot[1]);
        writeln!(
            log,
            "(3) {name}: {found:?}, expected {expected:?} within one code"
        )?;
        assert!(
            within_one(found, expected),
            "{name}: {found:?} against {expected:?}"
        );
    }
    let pivot = world(at::LAYERED);
    let layers = [
        picture.local(pivot, 0.0, 0.0),
        picture.local(pivot, 0.375, 0.0),
        picture.local(pivot, 0.625, 0.0),
        picture.local(pivot, 0.875, 0.0),
    ];
    writeln!(
        log,
        "(6) layers at the entity's place: over {:?}, entity {:?}, under {:?}, outside {:?}",
        layers[0], layers[1], layers[2], layers[3]
    )?;
    assert_eq!(
        layers.map(hue),
        [Hue::Blue, Hue::Red, Hue::Green, Hue::Black]
    );
    Ok(())
}

/// Readings (4) and (5) at one fraction between two ticks.
#[cfg(target_os = "macos")]
fn read_motion(
    picture: &Picture<'_>,
    host: &Offscreen<Hosted>,
    alpha: f32,
    log: &mut String,
) -> Outcome {
    let source = host.host().source();
    let game = source.game.borrow_mut();
    let page = game.runtime.latest().ok_or("published pair")?;
    let mut ends = Vec::new();
    for role in [rules::MOVING, rules::FOLLOWED] {
        let entity = game
            .find::<crate::With<rules::Role>>()
            .into_iter()
            .find(|&entity| {
                game.get::<rules::Role>(entity)
                    .is_ok_and(|value| value.0 == role)
            })
            .ok_or("mover")?;
        let handle = game.runtime.handle(entity.stable()).ok_or("live mover")?;
        let x = |at: Transform2d| at.position.x.float();
        let to = x(page
            .component::<Stored<Transform2d>>(handle)
            .ok_or("pose")?
            .0);
        let from = x(page
            .previous_component::<Stored<Transform2d>>(handle)
            .ok_or("previous pose")?
            .0);
        assert_eq!((to - from).abs(), STRIDE);
        ends.push((from, to));
    }
    let ((from, to), (followed_from, followed_to)) = (ends[0], ends[1]);
    let y = world(at::MOVING)[1];
    let band = |x: [f32; 2]| [x[0] - 1.0, y - 1.0, x[1] + 1.0, y + 1.0];
    let moving = picture.centroid(
        band([world(at::MOVING)[0], world(at::MOVING)[0] + STRIDE]),
        |pixel| f32::from(pixel[0]),
    );
    let along = (moving[0] - from) * (to - from).signum();
    let expected = alpha * STRIDE;
    writeln!(
        log,
        "(4) at fraction {alpha:.4}, the dressed sprite moving {from} -> {to} is drawn {along:.4} units along (expected {expected:.4}), {:.3} output pixels off, y {:.4}",
        (along - expected) * DENSITY,
        moving[1]
    )?;
    assert!((along - expected).abs() * DENSITY <= 0.5);
    let followed_band = band([world(at::FOLLOWED)[0], world(at::FOLLOWED)[0] + STRIDE]);
    let entity = picture.centroid(followed_band, |pixel| {
        if hue(pixel) == Hue::Red { 1.0 } else { 0.0 }
    });
    let dot = picture.centroid(followed_band, |pixel| {
        if hue(pixel) == Hue::Green { 1.0 } else { 0.0 }
    });
    let shown = followed_from + alpha * (followed_to - followed_from);
    let apart = [
        (dot[0] - entity[0]) * DENSITY,
        (dot[1] - entity[1]) * DENSITY,
    ];
    writeln!(
        log,
        "(5) at fraction {alpha:.4}, the entity's pivot is drawn at {entity:?} (its shown pose x {shown:.4}), the sprite drawn at its pose at {dot:?}: {apart:?} output pixels apart"
    )?;
    assert!(apart.iter().all(|value| value.abs() <= 0.5), "{apart:?}");
    assert!((entity[0] - shown).abs() * DENSITY <= 0.5);
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "device: cooks a sheet and reads submitted Metal pixels"]
fn sprite_looks_on_metal() -> Outcome {
    let output = std::env::var_os("THRUM_SPRITE_LOOKS_OUTPUT").map_or_else(
        || std::env::temp_dir().join(format!("thrum-sprite-looks-{}", std::process::id())),
        PathBuf::from,
    );
    std::fs::create_dir_all(&output)?;
    let assets = cooked(&output)?;
    let game = proof::game(None).test()?;
    assets.verify(&game)?;
    let cooked = assets.store.clone().map(Into::into);
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    let mut log = format!("device={}\n", capabilities.adapter().name);
    let mut host = Offscreen::new(
        Hosted::new(game, assets, cooked)?,
        &device,
        &capabilities,
        &queue,
        EXTENT,
    )?;
    for frame in 0..10 {
        host.step_at(Duration::from_millis(100 * frame))?;
        super::super::mac::wait_frames(&mut host)?;
    }
    host.enable_capture(1)?;
    for (index, millis) in [1025_u64, 1075, 1125, 1175].into_iter().enumerate() {
        assert!(host.step_at(Duration::from_millis(millis))?.submitted);
        let submitted = readback(&mut host)?;
        assert_eq!(submitted.pixel_source, CaptureSource::Sdr);
        assert_eq!(submitted.extent, EXTENT);
        let stats = submitted.sample.sprites.ok_or("sprite pass recorded")?;
        let alpha = submitted.sample.presentation_alpha;
        writeln!(
            log,
            "picture {index} at {millis} ms: tick {} fraction {alpha:.4} submission {} world rows {} frame rows {} changes {} dropped changes {} draws {}",
            submitted.sample.tick,
            submitted.sample.submission_order,
            stats.world_rows,
            stats.frame_rows,
            stats.appearance_changes,
            stats.dropped_appearance_changes,
            stats.draws
        )?;
        assert_eq!(
            (
                stats.dropped_appearance_changes,
                stats.pending_sheet_rows,
                stats.missing_frame_rows,
                stats.draws
            ),
            (0, 0, 0, 1)
        );
        let picture = Picture {
            pixels: submitted.rgba.as_chunks::<4>().0,
        };
        let path = output.join(format!("sprite-looks-{index}.png"));
        image::save_buffer(
            &path,
            &submitted.rgba,
            EXTENT[0],
            EXTENT[1],
            image::ColorType::Rgba8,
        )?;
        writeln!(
            log,
            "saved {} T2={}",
            path.display(),
            thrum_asset::ContentHash::of(&submitted.rgba)
        )?;
        read_still(&picture, &mut log)?;
        read_motion(&picture, &host, alpha, &mut log)?;
        host.recycle(submitted);
    }
    print!("{log}");
    std::fs::write(output.join("readings.txt"), &log)?;
    Ok(())
}
