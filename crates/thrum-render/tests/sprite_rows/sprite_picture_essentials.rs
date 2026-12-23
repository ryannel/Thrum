//! A picture's turn, mirrors, alpha and squash on retained world rows (RENDER-2D WP8.1).
//!
//! Expectations come from the source texels and the design's rules: a turn is
//! counterclockwise about the picture pivot, a mirror reverses the frame's own
//! axis before the turn, alpha multiplies coverage and blends in linear light.

use super::{BLUE, CLEAR, EXTENT, GREEN, RED};
use crate::support::sprite_fixture as fixture;
use std::{cell::RefCell, f32::consts::FRAC_PI_2, time::Duration};
use thrum_render::{
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{
        FrameError, FrameHost, SceneFrame, SceneSource, SpriteSceneRequests, SubmittedImage,
    },
    sprite::{
        NamedSheet, SpriteAppearanceChange, SpriteFrame, SpritePicture, SpritePose, SpriteRect,
        SpriteRow, SpriteScene, SpriteSink, SpriteView,
    },
    synthetic::{CaptureSource, FrameLighting},
};

const WHITE: [u8; 4] = [255; 4];
const PURE_GREEN: [u8; 4] = [0, 255, 0, 255];
const MARKED: u32 = 0;
const WHITE_FRAME: u32 = 1;
const NEIGHBOUR_FRAME: u32 = 2;
const SOLID: u32 = 3;
const ID: u128 = 40;

type Host = FrameHost<fixture::World, Scene>;

struct Scene {
    /// Base row, its published previous pose, and whether it may take picture transforms.
    marked: (SpriteRow, Option<SpritePose>, bool),
    neighbour: Option<SpriteRow>,
    changes: Vec<SpriteAppearanceChange>,
    extractions: RefCell<u32>,
}

impl SceneSource<SourceTick> for Scene {
    fn extract(&self, _: &mut RenderExtractor, _: &SourceTick) -> ExtractReport {
        unreachable!("sprite-only scene")
    }

    fn frame(
        &self,
        _: SourceTick,
        _: f32,
        _: [u32; 2],
        _: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        unreachable!("sprite-only scene")
    }

    fn extract_sprites(&self, into: &mut SpriteSink<'_>, _: &SourceTick) {
        *self.extractions.borrow_mut() += 1;
        let (row, previous, transformable) = self.marked;
        into.push_pair(0, 1, ID, row, previous);
        if transformable {
            into.allow_picture_transform(0);
        } else {
            into.allow_picture_appearance(0);
        }
        if let Some(neighbour) = self.neighbour {
            into.push(1, 1, ID + 1, neighbour);
        }
    }

    fn sprite_view(&self, _: SourceTick, _: f32, _: [u32; 2]) -> Result<SpriteView, FrameError> {
        Ok(view())
    }

    fn sprite_picture(
        &mut self,
        _: SourceTick,
        _: f32,
        _: [u32; 2],
    ) -> Result<SpritePicture<'_>, FrameError> {
        Ok(SpritePicture {
            frame: SpriteFrame {
                view: view(),
                rows: &[],
            },
            changes: &self.changes,
            lighting: thrum_render::sprite::SpritePictureLighting::default(),
            shader: thrum_render::sprite::SpritePictureShader::default(),
        })
    }
}

fn view() -> SpriteView {
    SpriteView {
        centre: [0.0; 2],
        pixels_per_unit: 1.0,
    }
}

/// Frame 0 is 4×4 green with a red top-left and a blue top-right texel. Frame 1
/// is 4×4 opaque white, frame 2 4×4 opaque blue and frame 3 8×8 opaque pure green.
/// Every frame's pivot is its centre.
fn scene_config() -> SpriteScene {
    let [width, height] = [20_u32, 8];
    let mut pixels = vec![0_u8; (width * height * 4) as usize];
    let mut put = |x: u32, y: u32, colour: [u8; 4]| {
        let at = ((y * width + x) * 4) as usize;
        pixels[at..at + 4].copy_from_slice(&colour);
    };
    for y in 0..4 {
        for x in 0..4 {
            put(x, y, GREEN);
            put(4 + x, y, WHITE);
            put(8 + x, y, BLUE);
        }
    }
    put(0, 0, RED);
    put(3, 0, BLUE);
    for y in 0..8 {
        for x in 0..8 {
            put(12 + x, y, PURE_GREEN);
        }
    }
    let rect = |x, size| SpriteRect {
        origin: [x, 0],
        size: [size; 2],
    };
    let mut sheet = NamedSheet::pixel(
        "essentials",
        fixture::sheet(
            [width, height],
            &pixels,
            &[rect(0, 4), rect(4, 4), rect(8, 4), rect(12, 8)],
        ),
    );
    sheet.centred_frames = vec![MARKED, WHITE_FRAME, NEIGHBOUR_FRAME, SOLID];
    let mut config = SpriteScene::empty(0);
    config.sheets.push(sheet);
    config.world_capacity = 2;
    config.order_band = 1.0;
    config
}

fn change() -> SpriteAppearanceChange {
    SpriteAppearanceChange {
        slot: 0,
        generation: 1,
        identity: ID,
        frame: None,
        tint: None,
        flash: None,
        pose: None,
        scale_multiplier: None,
        pivot_offset: None,
        turn: None,
        flip_x: false,
        flip_y: false,
        hidden: false,
    }
}

fn submit(host: &mut Host, device: &wgpu::Device, tick: u64, alpha: f32) -> SubmittedImage {
    let world = host.world_mut();
    world.tick = tick;
    world.alpha = alpha;
    fixture::capture(host, device, EXTENT, CaptureSource::Sdr)
}

/// Output pixel whose top-left corner is the world point.
fn pixel(image: &SubmittedImage, [x, y]: [i32; 2]) -> [u8; 4] {
    let [width, height] = EXTENT.map(|side| i32::try_from(side).expect("fixture extent"));
    let at = usize::try_from((height / 2 - y) * width + width / 2 + x).expect("fixture pixel");
    image.rgba.as_chunks::<4>().0[at]
}

/// Output pixel containing a world point.
#[expect(
    clippy::cast_possible_truncation,
    reason = "fixture points lie well inside the output"
)]
fn pixel_at(image: &SubmittedImage, point: [f64; 2]) -> [u8; 4] {
    pixel(image, [point[0].floor() as i32, point[1].ceil() as i32])
}

/// The marked frame's colour at texel (u, v), counted from the top left.
fn marked_texel(u: usize, v: usize) -> [u8; 4] {
    match (u, v) {
        (0, 0) => RED,
        (3, 0) => BLUE,
        _ => GREEN,
    }
}

/// Map every texel centre of the 4×4 marked frame through `linear`, which takes
/// a Y-up offset from the centred pivot to world units, and read its pixel.
/// Also check that the ring of pixels just outside the frame shows `outside`.
fn assert_marked(
    image: &SubmittedImage,
    pivot: [f64; 2],
    linear: [[f64; 2]; 2],
    outside: [u8; 4],
    case: &str,
) {
    let apply = |[x, y]: [f64; 2]| {
        [
            pivot[0] + linear[0][0] * x + linear[0][1] * y,
            pivot[1] + linear[1][0] * x + linear[1][1] * y,
        ]
    };
    for v in 0..4 {
        for u in 0..4 {
            let local = [u as f64 + 0.5 - 2.0, 2.0 - v as f64 - 0.5];
            assert_eq!(
                pixel_at(image, apply(local)),
                marked_texel(u, v),
                "{case}: texel ({u}, {v})"
            );
        }
    }
    for step in -5..5 {
        let along = f64::from(step) + 0.5;
        for point in [[along, -2.5], [along, 2.5], [-2.5, along], [2.5, along]] {
            assert_eq!(
                pixel_at(image, [pivot[0] + point[0], pivot[1] + point[1]]),
                outside,
                "{case}: outside the frame at {point:?}"
            );
        }
    }
}

const IDENTITY: [[f64; 2]; 2] = [[1.0, 0.0], [0.0, 1.0]];
const QUARTER: [[f64; 2]; 2] = [[0.0, -1.0], [1.0, 0.0]];
const MIRROR_Y: [[f64; 2]; 2] = [[1.0, 0.0], [0.0, -1.0]];
const MIRROR_X: [[f64; 2]; 2] = [[-1.0, 0.0], [0.0, 1.0]];
const HALF: [[f64; 2]; 2] = [[-1.0, 0.0], [0.0, -1.0]];

fn decode(code: u8) -> f64 {
    let signal = f64::from(code) / 255.0;
    if signal <= 0.04045 {
        signal / 12.92
    } else {
        ((signal + 0.055) / 1.055).powf(2.4)
    }
}

fn encode(linear: f64) -> f64 {
    let signal = if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    signal * 255.0
}

fn assert_within_one(measured: [u8; 4], expected: [f64; 3], case: &str) {
    for channel in 0..3 {
        assert!(
            (f64::from(measured[channel]) - expected[channel]).abs() <= 1.0,
            "{case}: channel {channel} measured {measured:?}, expected {expected:?}"
        );
    }
}

fn stats(image: &SubmittedImage) -> thrum_render::sprite::SpriteFrameStats {
    image.sample.sprites.expect("sprite stats")
}

#[expect(clippy::print_stdout, reason = "report the submitted proof by recipe")]
pub(crate) fn check() {
    for recipe in fixture::RECIPES {
        let Some(thrum_test_support::Opened {
            device,
            queue,
            capabilities,
            ..
        }) = fixture::open("picture turn, mirror and alpha", recipe)
        else {
            return;
        };
        let pivot = [-20.0, 10.0];
        let scene = Scene {
            marked: (SpriteRow::new(MARKED, pivot), None, false),
            neighbour: None,
            changes: Vec::new(),
            extractions: RefCell::default(),
        };
        let mut host = pollster::block_on(FrameHost::new_2d(
            &capabilities,
            &queue,
            fixture::scene_config(EXTENT),
            fixture::World {
                running: false,
                ..fixture::World::default()
            },
            scene,
            scene_config(),
            SpriteSceneRequests::default(),
        ))
        .expect("prepare the sprite scene");

        // Turn and mirrors on a row marked for art changes alone.
        let base = submit(&mut host, &device, 0, 1.0);
        assert_marked(&base, pivot, IDENTITY, CLEAR, "extracted row");
        let mut images = Vec::new();
        for (case, turn, flip_x, flip_y, linear) in [
            ("quarter turn", Some(FRAC_PI_2), false, false, QUARTER),
            ("mirror on Y", None, false, true, MIRROR_Y),
            ("mirror on X", None, true, false, MIRROR_X),
            ("both mirrors", None, true, true, HALF),
            ("half turn", Some(2.0 * FRAC_PI_2), false, false, HALF),
        ] {
            host.continuous_source_mut().changes = vec![SpriteAppearanceChange {
                turn,
                flip_x,
                flip_y,
                ..change()
            }];
            let image = submit(&mut host, &device, 0, 1.0);
            assert_marked(&image, pivot, linear, CLEAR, case);
            let stats = stats(&image);
            assert_eq!(stats.dropped_appearance_changes, 0, "{case}");
            assert_eq!(stats.world_upload_rows, 1, "{case}: one row uploaded");
            images.push(image);
        }
        assert_eq!(
            images[3].rgba, images[4].rgba,
            "both mirrors draw a half turn"
        );
        // Corners named by the item, about the pivot.
        let corner = |image: &SubmittedImage, [x, y]: [f64; 2]| {
            pixel_at(image, [pivot[0] + x, pivot[1] + y])
        };
        let [left, right, top, bottom] = [-1.5, 1.5, 1.5, -1.5];
        assert_eq!(corner(&base, [left, top]), RED);
        assert_eq!(corner(&base, [right, top]), BLUE);
        assert_eq!(corner(&images[0], [left, bottom]), RED);
        assert_eq!(corner(&images[0], [left, top]), BLUE);
        assert_eq!(corner(&images[1], [left, bottom]), RED);
        assert_eq!(corner(&images[1], [right, bottom]), BLUE);
        assert_eq!(corner(&images[2], [right, top]), RED);
        assert_eq!(corner(&images[2], [left, top]), BLUE);
        println!(
            "{recipe}: quarter turn, mirror on Y, mirror on X and both mirrors (= half turn) from source texels on an art-only row, no change dropped"
        );

        // A picture with no change restores the extracted row while the tick holds.
        host.continuous_source_mut().changes.clear();
        let restored = submit(&mut host, &device, 0, 1.0);
        assert_eq!(restored.rgba, base.rgba, "restored while the tick holds");
        assert_eq!(stats(&restored).world_upload_rows, 1);
        // A change in a discarded picture is absent from the next submission.
        host.continuous_source_mut().changes = vec![SpriteAppearanceChange {
            turn: Some(FRAC_PI_2),
            flip_y: true,
            ..change()
        }];
        let last = host.last_submission();
        host.advance(Duration::ZERO)
            .expect("advance held world")
            .encode_scene()
            .expect("encode a turned picture")
            .skip();
        assert_eq!(host.last_submission(), last);
        host.continuous_source_mut().changes.clear();
        let after_discard = submit(&mut host, &device, 0, 1.0);
        assert_eq!(after_discard.rgba, base.rgba, "discarded turn is absent");
        // A turn that is not finite drops its change and counts it.
        for turn in [f32::NAN, f32::INFINITY] {
            host.continuous_source_mut().changes = vec![SpriteAppearanceChange {
                turn: Some(turn),
                flip_x: true,
                ..change()
            }];
            let refused = submit(&mut host, &device, 0, 1.0);
            assert_eq!(stats(&refused).dropped_appearance_changes, 1, "{turn}");
            assert_eq!(refused.rgba, base.rgba, "{turn} turn drew the base row");
        }
        println!(
            "{recipe}: no-change restore, discarded turn absent, non-finite turns dropped and counted"
        );

        // The published pair turns from 0 to 90 degrees; a picture turn of
        // minus 45 degrees at fraction 0.5 submits the unrotated aligned texels
        // at the midpoint of the pair.
        let scene = host.continuous_source_mut();
        scene.marked = (
            SpriteRow {
                rotation: FRAC_PI_2,
                ..SpriteRow::new(MARKED, [-10.0, 10.0])
            },
            Some(SpriteRow::new(MARKED, [-30.0, 6.0]).into()),
            false,
        );
        scene.changes.clear();
        let gliding = submit(&mut host, &device, 1, 0.5);
        let midpoint = [-20.0, 8.0];
        scene_turn(&mut host, -FRAC_PI_2 / 2.0);
        let turned = submit(&mut host, &device, 1, 0.5);
        assert_ne!(
            gliding.rgba, turned.rgba,
            "the unturned row is drawn at 45 degrees"
        );
        assert_marked(
            &turned,
            midpoint,
            IDENTITY,
            CLEAR,
            "gliding row turned back",
        );
        assert_eq!(stats(&turned).dropped_appearance_changes, 0);
        assert_eq!(turned.sample.moving, 1, "the row still interpolates");
        println!(
            "{recipe}: a -45 degree turn at fraction 0.5 of a 0-90 degree pair draws the aligned texels at the pair's midpoint"
        );

        // A pose the picture replaced takes the turn on top of its rotation.
        let scene = host.continuous_source_mut();
        scene.marked = (SpriteRow::new(MARKED, [30.0, -10.0]), None, true);
        scene.changes = vec![SpriteAppearanceChange {
            pose: Some(SpritePose {
                position: pivot,
                rotation: FRAC_PI_2,
                scale: [1.0; 2],
            }),
            turn: Some(FRAC_PI_2),
            ..change()
        }];
        let posed = submit(&mut host, &device, 2, 0.5);
        assert_marked(&posed, pivot, HALF, CLEAR, "replaced pose plus turn");
        assert_eq!(stats(&posed).dropped_appearance_changes, 0);

        // A scale multiplier of 2 by 0.5 on a row marked for picture transforms.
        let scene = host.continuous_source_mut();
        scene.marked = (SpriteRow::new(SOLID, pivot), None, true);
        scene.changes.clear();
        let unscaled = submit(&mut host, &device, 3, 1.0);
        assert_solid(&unscaled, pivot, [4.0, 4.0], "unscaled 8×8");
        assert_eq!(
            pixel_at(&unscaled, [pivot[0] + 3.5, pivot[1] - 3.5]),
            PURE_GREEN
        );
        assert_eq!(pixel_at(&unscaled, [pivot[0] + 4.5, pivot[1] - 3.5]), CLEAR);
        host.continuous_source_mut().changes = vec![SpriteAppearanceChange {
            scale_multiplier: Some([2.0, 0.5]),
            ..change()
        }];
        let squashed = submit(&mut host, &device, 3, 1.0);
        assert_solid(&squashed, pivot, [8.0, 2.0], "2 by 0.5 about the pivot");
        assert_eq!(stats(&squashed).dropped_appearance_changes, 0);
        println!(
            "{recipe}: a replaced pose adds the turn; a 2 by 0.5 multiplier covers 16×4 about the pivot"
        );

        check_alpha(&mut host, &device, recipe, pivot);
        assert_eq!(*host.continuous_source_mut().extractions.get_mut(), 5);
    }
}

fn scene_turn(host: &mut Host, turn: f32) {
    host.continuous_source_mut().changes = vec![SpriteAppearanceChange {
        turn: Some(turn),
        ..change()
    }];
}

/// An opaque green rectangle of the given half extent about the pivot. The
/// pixel filter may soften its edges, so read coverage from linear light: summed
/// along the two pixel rows and columns through the pivot it is the rectangle's
/// width and height, centred on the pivot, and the clear far outside is black.
fn assert_solid(image: &SubmittedImage, pivot: [f64; 2], half: [f64; 2], case: &str) {
    let coverage = |point: [f64; 2]| {
        let at = pixel_at(image, [pivot[0] + point[0], pivot[1] + point[1]]);
        assert_eq!(
            [at[0], at[2], at[3]],
            [0, 0, 255],
            "{case}: green over black at {point:?}"
        );
        decode(at[1])
    };
    let line = |along_x: bool, offset: f64| {
        let (mut sum, mut moment) = (0.0, 0.0);
        for step in -16..16 {
            let t = f64::from(step) + 0.5;
            let value = coverage(if along_x { [t, offset] } else { [offset, t] });
            sum += value;
            moment += value * t;
        }
        (sum, moment / sum)
    };
    for (axis, along_x, extent) in [(0, true, 2.0 * half[0]), (1, false, 2.0 * half[1])] {
        for offset in [-0.5, 0.5] {
            let (size, centre) = line(along_x, offset);
            assert!(
                (size - extent).abs() < 0.1 && centre.abs() < 0.05,
                "{case}: axis {axis} covers {size} centred at {centre}, expected {extent} about the pivot"
            );
        }
        let middle = coverage(if along_x { [0.5, 0.5] } else { [0.5, -0.5] });
        assert!((middle - 1.0).abs() < 0.01, "{case}: opaque at the pivot");
    }
    for point in [[-14.5, 0.5], [14.5, 0.5], [0.5, 10.5], [0.5, -10.5]] {
        assert_eq!(coverage(point), 0.0, "{case}: clear at {point:?}");
    }
}

#[expect(clippy::print_stdout, reason = "report the submitted proof by recipe")]
fn check_alpha(host: &mut Host, device: &wgpu::Device, recipe: &str, pivot: [f64; 2]) {
    // A white row on layer 1 half over an opaque blue neighbour on layer 0.
    let scene = host.continuous_source_mut();
    scene.marked = (
        SpriteRow {
            layer: 1,
            ..SpriteRow::new(WHITE_FRAME, pivot)
        },
        None,
        false,
    );
    scene.neighbour = Some(SpriteRow::new(NEIGHBOUR_FRAME, [pivot[0] + 2.0, pivot[1]]));
    scene.changes.clear();
    let opaque = submit(host, device, 4, 1.0);
    let order = host.sprite_world_order().expect("retained order").to_vec();
    assert_eq!(order, [1, 0], "the white row draws over its neighbour");
    let over_black = [pivot[0] - 1.5, pivot[1] + 0.5];
    let over_blue = [pivot[0] + 1.5, pivot[1] + 0.5];
    let beside = [pivot[0] + 3.5, pivot[1] + 0.5];
    assert_eq!(pixel_at(&opaque, over_black), WHITE);
    assert_eq!(pixel_at(&opaque, over_blue), WHITE);
    assert_eq!(pixel_at(&opaque, beside), BLUE);

    host.continuous_source_mut().changes = vec![SpriteAppearanceChange {
        tint: Some([1.0, 1.0, 1.0, 0.5]),
        ..change()
    }];
    let half = submit(host, device, 4, 1.0);
    assert_eq!(stats(&half).dropped_appearance_changes, 0);
    assert_within_one(
        pixel_at(&half, over_black),
        [188.0; 3],
        "white at 0.5 over black",
    );
    let blend = [0, 1, 2].map(|channel| encode(0.5 + 0.5 * decode(BLUE[channel])));
    assert_within_one(
        pixel_at(&half, over_blue),
        blend,
        "white at 0.5 over the blue neighbour",
    );
    assert_eq!(pixel_at(&half, beside), BLUE);
    assert_eq!(host.sprite_world_order(), Some(order.as_slice()));

    host.continuous_source_mut().changes = vec![SpriteAppearanceChange {
        hidden: true,
        ..change()
    }];
    let hidden = submit(host, device, 4, 1.0);
    host.continuous_source_mut().changes = vec![SpriteAppearanceChange {
        tint: Some([1.0, 1.0, 1.0, 0.0]),
        ..change()
    }];
    let clear = submit(host, device, 4, 1.0);
    assert_eq!(stats(&clear).dropped_appearance_changes, 0);
    assert_eq!(stats(&clear).world_rows, 2, "the faded row is still drawn");
    assert_eq!(clear.rgba, hidden.rgba, "alpha 0 leaves what is under it");
    assert_eq!(pixel_at(&clear, over_black), CLEAR);
    assert_eq!(pixel_at(&clear, over_blue), BLUE);
    assert_eq!(host.sprite_world_order(), Some(order.as_slice()));
    host.continuous_source_mut().changes.clear();
    println!(
        "{recipe}: white at alpha 0.5 is code 188 over black and the linear blend over blue within one code; alpha 0 equals the hidden row and the retained order holds"
    );
}
