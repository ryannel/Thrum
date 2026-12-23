use super::{BLUE, CLEAR, EXTENT, GREEN, RED};
use crate::support::sprite_fixture as fixture;
use std::{cell::RefCell, time::Duration};
use thrum_render::{
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{
        FrameError, FrameHost, FrameWorld, SceneFrame, SceneSource, SpriteSceneRequests,
        SubmittedImage,
    },
    sprite::{
        SpriteAppearanceChange, SpriteFrame, SpriteFrameSelection, SpritePicture, SpriteRect,
        SpriteRow, SpriteScene, SpriteSink, SpriteView,
    },
    synthetic::{CaptureSource, FrameLighting},
};

const WHITE: [u8; 4] = [255; 4];
const CYAN: [u8; 4] = [0, 255, 255, 255];
const PURE_BLUE: [u8; 4] = [0, 0, 255, 255];
const YELLOW: [u8; 4] = [255, 255, 0, 255];
const FLASHED_BLACK: [u8; 4] = [188, 0, 0, 255];
const FLASHED_CYAN: [u8; 4] = [188, 188, 188, 255];
const FLASHED_BLUE: [u8; 4] = [188, 0, 188, 255];
const A: u128 = 10;

type Host = FrameHost<fixture::World, Scene>;
type Sample = (SourceTick, f32, [u32; 2]);

struct Scene {
    marked: (u64, u128, SpriteRow),
    transformable: bool,
    neighbour: SpriteRow,
    changes: Vec<SpriteAppearanceChange>,
    flash_from_alpha: bool,
    samples: RefCell<Samples>,
}

#[derive(Default)]
struct Samples {
    views: Vec<Sample>,
    pictures: Vec<Sample>,
    extractions: Vec<SourceTick>,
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

    fn extract_sprites(&self, into: &mut SpriteSink<'_>, page: &SourceTick) {
        self.samples.borrow_mut().extractions.push(*page);
        let (generation, identity, row) = self.marked;
        into.push(0, generation, identity, row);
        if self.transformable {
            into.allow_picture_transform(0);
        } else {
            into.allow_picture_appearance(0);
        }
        into.push(1, 1, 20, self.neighbour);
    }

    fn sprite_view(
        &self,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
    ) -> Result<SpriteView, FrameError> {
        self.samples
            .borrow_mut()
            .views
            .push((source, alpha, extent));
        Ok(view())
    }

    fn sprite_picture(
        &mut self,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
    ) -> Result<SpritePicture<'_>, FrameError> {
        self.samples
            .get_mut()
            .pictures
            .push((source, alpha, extent));
        if self.flash_from_alpha {
            let (generation, identity, _) = self.marked;
            self.changes.clear();
            self.changes.push(SpriteAppearanceChange {
                generation,
                identity,
                frame: Some(SpriteFrameSelection { sheet: 0, frame: 2 }),
                tint: Some([0.0, 0.0, 0.0, 1.0]),
                flash: Some([1.0, 0.0, 0.0, alpha]),
                ..base_change()
            });
        }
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

fn scene_config() -> SpriteScene {
    let mut pixels = Vec::new();
    for _ in 0..2 {
        for (colour, width) in [
            (RED, 2),
            (GREEN, 2),
            (WHITE, 2),
            (CLEAR, 2),
            (PURE_BLUE, 2),
            (BLUE, 1),
            (YELLOW, 1),
            (BLUE, 14),
        ] {
            for _ in 0..width {
                pixels.extend(colour);
            }
        }
    }
    let art = fixture::sheet(
        [26, 2],
        &pixels,
        &[(0, 2), (2, 2), (4, 6), (10, 16)].map(|(x, width)| SpriteRect {
            origin: [x, 0],
            size: [width, 2],
        }),
    );
    let mut config = SpriteScene::new(art, 0);
    config.world_capacity = 2;
    config.order_band = 1.0;
    config
}

fn base_change() -> SpriteAppearanceChange {
    SpriteAppearanceChange {
        slot: 0,
        generation: 1,
        identity: A,
        frame: None,
        tint: None,
        flash: None,
        scale_multiplier: None,
        pose: None,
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
    let expected_source = world.source();
    let before = host.source().samples.borrow().pictures.len();
    let image = fixture::capture(host, device, EXTENT, CaptureSource::Sdr);
    let samples = host.source().samples.borrow();
    assert_eq!(samples.pictures.len(), before + 1);
    let (source, sampled_alpha, extent) = samples.pictures[before];
    assert_eq!(source, expected_source);
    assert_eq!(source.tick, image.sample.tick);
    assert_eq!(sampled_alpha, image.sample.presentation_alpha);
    assert_eq!(extent, image.extent);
    image
}

fn pixel(bytes: &[u8], point: [i32; 2], extent: [u32; 2]) -> [u8; 4] {
    let [width, height] = extent.map(|side| i32::try_from(side).expect("fixture extent"));
    let [x, y] = point;
    let at = usize::try_from((height / 2 - y) * width + width / 2 + x).expect("fixture pixel");
    bytes.as_chunks::<4>().0[at]
}

#[expect(
    clippy::print_stdout,
    reason = "report the submitted appearance proof by recipe"
)]
pub(crate) fn check() {
    for recipe in fixture::RECIPES {
        let Some(thrum_test_support::Opened {
            gpu,
            device,
            queue,
            capabilities,
        }) = fixture::open("picture appearance on retained world row", recipe)
        else {
            return;
        };
        let scene = Scene {
            marked: (1, A, SpriteRow::new(0, [-18.0, 8.0])),
            transformable: false,
            neighbour: SpriteRow {
                sort: Some(-10.0),
                ..SpriteRow::new(1, [3.0, 8.0])
            },
            changes: Vec::new(),
            flash_from_alpha: false,
            samples: RefCell::default(),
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
        let samples = host.continuous_source_mut().samples.get_mut();
        assert_eq!(samples.views.len(), 1);
        assert_eq!(
            (
                samples.views[0].0.tick,
                samples.views[0].1,
                samples.views[0].2
            ),
            (0, 0.0, EXTENT)
        );
        let no_pictures: [Sample; 0] = [];
        assert_eq!(samples.pictures, no_pictures);
        let base = submit(&mut host, &device, 0, 1.0);
        assert_eq!(pixel(&base.rgba, [-18, 8], EXTENT), RED);
        let scene = host.continuous_source_mut();
        scene.marked.2.position = [14.0, 8.0];
        scene.changes.push(SpriteAppearanceChange {
            frame: Some(SpriteFrameSelection { sheet: 0, frame: 2 }),
            tint: Some([0.0, 1.0, 1.0, 1.0]),
            flip_x: true,
            ..base_change()
        });
        for (alpha, pivot, flash, colours, order_bytes) in [
            (
                0.25,
                -10,
                Some([1.0, 0.0, 0.0, 0.5]),
                [FLASHED_CYAN, FLASHED_BLACK, FLASHED_BLUE],
                8,
            ),
            (0.75, 6, None, [CYAN, CLEAR, PURE_BLUE], 0),
        ] {
            host.continuous_source_mut().changes[0].flash = flash;
            let image = submit(&mut host, &device, 1, alpha);
            for (dx, colour) in [-1, -3, -6].into_iter().zip(colours) {
                assert_eq!(
                    pixel(&image.rgba, [pivot + dx, 8], EXTENT),
                    colour,
                    "alpha {alpha}, offset {dx}"
                );
            }
            assert_eq!(pixel(&image.rgba, [pivot, 8], EXTENT), CLEAR);
            assert_eq!(
                pixel(&image.rgba, [if pivot < 0 { 5 } else { -11 }, 8], EXTENT),
                CLEAR
            );
            let stats = image.sample.sprites.expect("sprite stats");
            assert_eq!(stats.world_upload_bytes, 128);
            assert_eq!(
                (stats.world_upload_rows, stats.order_upload_bytes),
                (1, order_bytes)
            );
            if pivot == 6 {
                assert_eq!(pixel(&image.rgba, [4, 8], EXTENT), CYAN);
            }
        }
        let repeated = submit(&mut host, &device, 1, 0.75);
        let stats = repeated.sample.sprites.expect("sprite stats");
        assert_eq!((stats.world_upload_rows, stats.order_upload_bytes), (0, 0));
        let kept = host.sprite_world_order().expect("retained order").to_vec();
        assert_eq!(kept, [1, 0]);
        host.continuous_source_mut().changes[0].hidden = true;
        let hidden = submit(&mut host, &device, 1, 0.75);
        assert_eq!(pixel(&hidden.rgba, [4, 8], EXTENT), GREEN);
        assert_eq!(pixel(&hidden.rgba, [5, 8], EXTENT), CLEAR);
        let stats = hidden.sample.sprites.expect("sprite stats");
        assert_eq!((stats.world_upload_rows, stats.order_upload_bytes), (0, 4));
        assert_eq!(host.sprite_world_order(), Some(kept.as_slice()));
        host.continuous_source_mut().changes.clear();
        let restored = submit(&mut host, &device, 1, 0.75);
        assert_eq!(pixel(&restored.rgba, [6, 8], EXTENT), RED);
        let stats = restored.sample.sprites.expect("sprite stats");
        assert_eq!((stats.world_upload_rows, stats.order_upload_bytes), (1, 8));

        let scene = host.continuous_source_mut();
        scene.changes.push(SpriteAppearanceChange {
            tint: Some([0.0, 0.0, 0.0, 1.0]),
            ..base_change()
        });
        let before_discard = scene.samples.get_mut().pictures.len();
        let last = host.last_submission();
        host.advance(Duration::ZERO)
            .expect("advance held world")
            .encode_scene()
            .expect("encode tinted picture")
            .skip();
        assert_eq!(host.last_submission(), last);
        let scene = host.continuous_source_mut();
        assert_eq!(scene.samples.get_mut().pictures.len(), before_discard + 1);
        scene.changes.clear();
        let after_discard = submit(&mut host, &device, 1, 0.75);
        assert_eq!(after_discard.rgba, restored.rgba);
        let stats = after_discard.sample.sprites.expect("sprite stats");
        assert_eq!((stats.world_upload_rows, stats.order_upload_bytes), (1, 0));
        assert_eq!(host.sprite_world_order(), Some(kept.as_slice()));
        assert_eq!(
            host.continuous_source_mut()
                .samples
                .get_mut()
                .extractions
                .len(),
            2
        );
        println!(
            "{recipe}: selected, tinted, flipped pixels at alphas 0.25 and 0.75, flash on black and expiry, hide and restore, and discarded tint isolation"
        );

        check_order_and_reuse(&mut host, &device, recipe);
        check_picture_production(&mut host, &device, recipe);
        check_view_lifecycle(&mut host, &gpu, recipe);
    }
}

#[expect(
    clippy::print_stdout,
    reason = "report the submitted overlap proof by recipe"
)]
fn check_order_and_reuse(host: &mut Host, device: &wgpu::Device, recipe: &str) {
    let clip = SpriteAppearanceChange {
        frame: Some(SpriteFrameSelection { sheet: 0, frame: 3 }),
        ..base_change()
    };
    for (timeline, first_tick, ax, bx, transformable) in
        [(1, 2, -7, 7, false), (2, 6, -30, 22, true)]
    {
        host.world_mut().timeline = timeline;
        let scene = host.continuous_source_mut();
        scene.marked.2.position = [f64::from(ax), -4.0];
        scene.transformable = transformable;
        scene.neighbour.position = [f64::from(bx), -4.0];
        scene.neighbour.sort = Some(0.0);
        let change = if transformable {
            SpriteAppearanceChange {
                scale_multiplier: Some([2.0; 2]),
                pose: None,
                pivot_offset: Some([24.0, 0.0]),
                ..clip
            }
        } else {
            clip
        };
        scene.changes.clear();
        scene.changes.push(change);
        for (index, (sort, expected)) in
            [(-0.25, GREEN), (0.25, GREEN), (-0.25, GREEN), (1.25, BLUE)]
                .into_iter()
                .enumerate()
        {
            let tick = first_tick + index as u64;
            host.continuous_source_mut().marked.2.sort = Some(sort);
            if transformable && index == 1 {
                // Settle this tick in a picture that omits the transform.
                host.world_mut().tick = tick;
                host.continuous_source_mut().changes[0] = clip;
                host.advance(Duration::ZERO)
                    .expect("advance held world")
                    .encode_scene()
                    .expect("encode without transform")
                    .skip();
                host.continuous_source_mut().changes[0] = change;
            }
            let image = submit(host, device, tick, 1.0);
            assert_eq!(
                pixel(&image.rgba, [bx + 1, -4], EXTENT),
                expected,
                "sort {sort}, pivot separation {}",
                bx - ax
            );
            if transformable {
                // At aligned 2×, both output pixels in column 1 must
                // reconstruct from the displaced pivot.
                for x in [ax + 26, ax + 27] {
                    assert_eq!(
                        pixel(&image.rgba, [x, -5], EXTENT),
                        YELLOW,
                        "sort {sort}, transformed marking at x={x}"
                    );
                }
            }
        }
        assert_eq!(host.sprite_world_order(), Some([1, 0].as_slice()));
        println!(
            "{recipe}: fixed overlap pixel B, B, B, A at {} units separation",
            bx - ax
        );
        if transformable {
            host.continuous_source_mut().changes[0].flip_x = true;
            let mirrored = submit(host, device, first_tick + 3, 1.0);
            for x in [ax + 20, ax + 21] {
                assert_eq!(
                    pixel(&mirrored.rgba, [x, -5], EXTENT),
                    YELLOW,
                    "mirrored transformed marking at x={x}"
                );
            }
            println!("{recipe}: aligned 2× marking follows the displaced pivot and both X signs");
        }
    }
    let scene = host.continuous_source_mut();
    scene.marked.0 = 2;
    scene.marked.1 = 30;
    let reused = submit(host, device, 10, 1.0);
    let stats = reused.sample.sprites.expect("sprite stats");
    assert_eq!(stats.dropped_appearance_changes, 1);
    assert_eq!(pixel(&reused.rgba, [23, -4], EXTENT), GREEN);
    assert_eq!(pixel(&reused.rgba, [-30, -4], EXTENT), RED);
    host.continuous_source_mut().changes.clear();
    println!("{recipe}: stale address rejected after slot reuse");
}

#[expect(clippy::print_stdout, reason = "report the picture samples by recipe")]
fn check_picture_production(host: &mut Host, device: &wgpu::Device, recipe: &str) {
    host.continuous_source_mut().flash_from_alpha = true;
    let source = host.world_mut().source();
    let before = host.source().samples.borrow().pictures.len();
    let pivot = [-30, -4];

    let first = submit(host, device, source.tick, 0.25);
    let endpoint = host
        .capture_pixels()
        .expect("capture the same committed tick");
    assert_eq!(pixel(&first.rgba, pivot, EXTENT), [137, 0, 0, 255]);
    assert_eq!(pixel(&endpoint, pivot, EXTENT), [255, 0, 0, 255]);

    let last = host.last_submission();
    host.world_mut().alpha = 0.5;
    host.advance(Duration::ZERO)
        .expect("advance held world")
        .encode_scene()
        .expect("encode a half-strength flash")
        .skip();
    assert_eq!(host.last_submission(), last);

    let next = submit(host, device, source.tick, 0.75);
    assert_eq!(pixel(&next.rgba, pivot, EXTENT), [225, 0, 0, 255]);
    assert_eq!(
        host.source().samples.borrow().pictures[before..],
        [0.25, 1.0, 0.5, 0.75].map(|alpha| (source, alpha, EXTENT))
    );
    println!(
        "{recipe}: the callback rebuilt the same row for a submission at 0.25, endpoint at 1, discarded encoding at 0.5 and submission at 0.75, with no source edits between pictures"
    );
    let scene = host.continuous_source_mut();
    scene.flash_from_alpha = false;
    scene.changes.clear();
}

#[expect(clippy::print_stdout, reason = "report the lifecycle proof by recipe")]
fn check_view_lifecycle(host: &mut Host, gpu: &thrum_test_support::Gpu, recipe: &str) {
    let resized = [98, 68];
    let before = host
        .continuous_source_mut()
        .samples
        .get_mut()
        .pictures
        .len();
    assert!(
        host.resize_scene_surface(resized)
            .expect("view-only resize")
    );
    let samples = host.continuous_source_mut().samples.get_mut();
    assert_eq!(samples.pictures.len(), before);
    assert_eq!(samples.views.len(), 2);
    assert_eq!(samples.views[1].2, resized);

    let (_, queue, caps) = fixture::metal(&gpu.fresh_adapter(), recipe, 2);
    let mut candidate = pollster::block_on(
        host.device_prepare_inputs()
            .expect("device inputs")
            .prepare(&caps, &queue, Some(fixture::profile(resized))),
    )
    .expect("prepare the replacement device");
    host.publish_device(&mut candidate)
        .expect("view-only device publication");
    let samples = host.continuous_source_mut().samples.get_mut();
    assert_eq!(samples.pictures.len(), before);
    assert_eq!(samples.views.len(), 3);
    assert_eq!(samples.views[2].2, resized);
    host.world_mut().alpha = 0.25;
    let pixels = host
        .capture_pixels()
        .expect("capture the committed endpoint");
    let samples = host.continuous_source_mut().samples.get_mut();
    assert_eq!(samples.pictures.len(), before + 1);
    assert_eq!(samples.views.len(), 3);
    let (source, alpha, extent) = samples.pictures[before];
    assert_eq!(
        (source.timeline, source.tick, alpha, extent),
        (2, 10, 1.0, resized)
    );
    assert_eq!(pixel(&pixels, [-30, -4], resized), RED);
    println!(
        "{recipe}: view-only creation, resize and device replacement, one endpoint picture at alpha 1"
    );
}
