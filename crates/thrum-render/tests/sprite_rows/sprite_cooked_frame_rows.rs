//! Frame rows that name a frame of a cooked sheet (RENDER-2D WP8.2).
//!
//! The sheet is cooked by `thrum-cook` from PNG sources and lent to the scene
//! through a read-only publication on this device, as residency lends it.
//! Expectations come from the source texels, the cooked frame's trim and pivot,
//! and the design's placement, blend and order rules.

use super::{BLUE, CLEAR, EXTENT, GREEN, RED};
use crate::support::sprite_fixture as fixture;
use std::{path::Path, sync::Arc};
use thrum_asset::{Ktx2Format, Profile, SheetProduct};
use thrum_cook::{CookConfig, Cooker, Durability, Quality};
use thrum_render::{
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{
        FrameError, FrameHost, SceneFrame, SceneSource, SpriteSceneRequests, SubmittedImage,
    },
    sprite::{
        SpriteFrame, SpritePicture, SpriteRow, SpriteScene, SpriteSheetPage,
        SpriteSheetPublication, SpriteSheetSource, SpriteSink, SpriteView,
    },
    synthetic::{CaptureSource, FrameLighting},
};
use thrum_test_support::Scratch;

const PURE_BLUE: [u8; 4] = [0, 0, 255, 255];
const PURE_RED: [u8; 4] = [255, 0, 0, 255];
const PURE_GREEN: [u8; 4] = [0, 255, 0, 255];
const YELLOW: [u8; 4] = [255, 255, 0, 255];
/// The marked frame's source image, its opaque rectangle and its pivot.
const MARK_SOURCE: [u32; 2] = [10, 8];
const MARK_CONTENT: ([u32; 2], [u32; 2]) = ([2, 3], [6, 4]);
const MARK_PIVOT: [u32; 2] = [3, 5];
/// The world row's place, under the alpha and order cases.
const PLACE: [f64; 2] = [20.0, 0.0];

#[derive(Debug)]
struct Lent(Arc<SpriteSheetPublication>);

impl SpriteSheetSource for Lent {
    fn sheet_publication(&self) -> Option<Arc<SpriteSheetPublication>> {
        Some(Arc::clone(&self.0))
    }
}

struct Scene {
    world: Option<SpriteRow>,
    rows: Vec<SpriteRow>,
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
        if let Some(row) = self.world {
            into.push(0, 1, 1, row);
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
        Ok(SpriteFrame {
            view: view(),
            rows: &self.rows,
        }
        .into())
    }
}

fn view() -> SpriteView {
    SpriteView {
        centre: [0.0; 2],
        pixels_per_unit: 1.0,
    }
}

fn png(path: &Path, [width, height]: [u32; 2], texel: impl Fn(u32, u32) -> [u8; 4]) {
    let mut image = image::RgbaImage::new(width, height);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        *pixel = image::Rgba(texel(x, y));
    }
    image.save(path).expect("save fixture PNG");
}

/// The marked frame's texel at source coordinates, Y down.
fn mark_texel(x: u32, y: u32) -> [u8; 4] {
    let ([left, top], [width, height]) = MARK_CONTENT;
    if !(left..left + width).contains(&x) || !(top..top + height).contains(&y) {
        return [0; 4];
    }
    match (x - left, y - top) {
        (0, 0) => RED,
        (u, 0) if u == width - 1 => BLUE,
        _ => GREEN,
    }
}

/// Cook a pixel sheet with a trimmed, off-centre marked frame and a 4×4
/// opaque white frame with its pivot at the centre.
fn cook(scratch: &Scratch) -> SheetProduct {
    let root = scratch.join("source");
    let folder = root.join("actors");
    std::fs::create_dir_all(&folder).expect("sheet folder");
    std::fs::write(
        folder.join("sheet.json"),
        format!(
            r#"{{"kind":"pixel","density":1,"page_size":64,"pivots":{{"mark":[{},{}]}}}}"#,
            MARK_PIVOT[0], MARK_PIVOT[1]
        ),
    )
    .expect("sheet description");
    png(&folder.join("mark.png"), MARK_SOURCE, mark_texel);
    png(&folder.join("solid.png"), [4, 4], |_, _| [255; 4]);
    let mut cooker = Cooker::open(CookConfig {
        source: root,
        store: scratch.join("store"),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("cooker");
    assert_eq!(cooker.cook_all().expect("cook the sheet").failed, []);
    let store = cooker.store();
    let head = store.read_head().expect("HEAD").expect("publication");
    let manifest = store.load_manifest(&head).expect("manifest");
    let hash = manifest
        .resolve("actors", &[Profile::Portable])
        .expect("actors")
        .product;
    let product = SheetProduct::open(store.map(&hash).expect("map actors")).expect("open actors");
    let (_, mark) = product
        .frames()
        .find(|(name, _)| *name == "mark")
        .expect("cooked mark");
    assert_eq!(
        (mark.trim, mark.size, mark.pivot.map(f64::from)),
        (MARK_CONTENT.0, MARK_CONTENT.1, MARK_PIVOT.map(f64::from)),
        "the cooked frame is trimmed with an off-centre pivot"
    );
    product
}

/// Upload the cooked pages as an array texture on this device, as residency does.
fn lend(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    product: SheetProduct,
    device_generation: u64,
) -> Lent {
    let pages = product.texture();
    assert_eq!(
        pages.format(),
        Ktx2Format::Rgba8Srgb,
        "pixel sheets keep texels"
    );
    let base = pages.levels()[0];
    let layers = pages.array_layers().max(1);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cooked sheet pages"),
        size: wgpu::Extent3d {
            width: base.width,
            height: base.height,
            depth_or_array_layers: layers,
        },
        mip_level_count: u32::try_from(pages.levels().len()).expect("mip count"),
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (mip, level) in (0_u32..).zip(pages.levels()) {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: mip,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            pages.level_data(level),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(level.bytes_per_row(pages.format())),
                rows_per_image: Some(level.rows_per_image(pages.format())),
            },
            wgpu::Extent3d {
                width: level.width,
                height: level.height,
                depth_or_array_layers: layers,
            },
        );
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    Lent(Arc::new(SpriteSheetPublication {
        generation: 1,
        device_generation,
        sheets: vec![SpriteSheetPage {
            name: "actors".into(),
            view,
            product: Arc::new(product),
        }],
        paint_stamp: None,
    }))
}

/// Output pixel containing a world point.
#[expect(
    clippy::cast_possible_truncation,
    reason = "fixture points lie well inside the output"
)]
fn pixel_at(image: &SubmittedImage, [x, y]: [f64; 2]) -> [u8; 4] {
    let [width, height] = EXTENT.map(|side| i32::try_from(side).expect("fixture extent"));
    let [x, y] = [x.floor() as i32, y.ceil() as i32];
    let at = usize::try_from((height / 2 - y) * width + width / 2 + x).expect("fixture pixel");
    image.rgba.as_chunks::<4>().0[at]
}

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

/// Map each source texel centre of the marked frame, relative to its pivot and
/// Y up, through rotation and signed scale to the world, and expect `colour`
/// of that texel there. Pixels just outside the content show `outside`.
fn assert_mark(
    image: &SubmittedImage,
    position: [f64; 2],
    degrees: f64,
    scale: [f64; 2],
    colour: impl Fn([u8; 4]) -> [u8; 4],
    outside: [u8; 4],
    case: &str,
) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let place = |[x, y]: [f64; 2]| {
        let [x, y] = [x * scale[0], y * scale[1]];
        [
            position[0] + x * cos - y * sin,
            position[1] + x * sin + y * cos,
        ]
    };
    let pivot = MARK_PIVOT.map(f64::from);
    let local = |x: f64, y: f64| [x - pivot[0], pivot[1] - y];
    let mut corners = Vec::new();
    for y in 0..MARK_SOURCE[1] {
        for x in 0..MARK_SOURCE[0] {
            let texel = mark_texel(x, y);
            if texel[3] == 0 {
                continue;
            }
            let at = place(local(f64::from(x) + 0.5, f64::from(y) + 0.5));
            assert_eq!(
                pixel_at(image, at),
                colour(texel),
                "{case}: texel ({x}, {y})"
            );
            if texel != GREEN {
                corners.push(at);
            }
        }
    }
    assert_eq!(corners.len(), 2, "{case}: two corner markings");
    let [left, top] = MARK_CONTENT.0.map(f64::from);
    let [width, height] = MARK_CONTENT.1.map(f64::from);
    for step in 0..12 {
        let t = f64::from(step) - 0.5;
        for point in [
            [left + t, top - 0.5],
            [left + t, top + height + 0.5],
            [left - 0.5, top + t],
            [left + width + 0.5, top + t],
        ] {
            assert_eq!(
                pixel_at(image, place(local(point[0], point[1]))),
                outside,
                "{case}: outside the trimmed content at {point:?}"
            );
        }
    }
    // The pivot is the row's position: the source texel there sits at it.
    let pivot_texel = mark_texel(MARK_PIVOT[0], MARK_PIVOT[1]);
    let at_pivot = place(local(pivot[0] + 0.5, pivot[1] + 0.5));
    assert_eq!(
        pixel_at(image, at_pivot),
        colour(pivot_texel),
        "{case}: pivot"
    );
}

fn submit(
    host: &mut FrameHost<fixture::World, Scene>,
    device: &wgpu::Device,
    tick: u64,
) -> SubmittedImage {
    host.world_mut().tick = tick;
    fixture::capture(host, device, EXTENT, CaptureSource::Sdr)
}

#[expect(clippy::print_stdout, reason = "report the submitted proof by recipe")]
pub(crate) fn check() {
    let scratch = Scratch::new("sprite-cooked-frame-rows");
    let mut cooked = Some(cook(&scratch));
    for recipe in fixture::RECIPES {
        let Some(thrum_test_support::Opened {
            device,
            queue,
            capabilities,
            ..
        }) = fixture::open("cooked frame rows", recipe)
        else {
            return;
        };
        let product = cooked.take().unwrap_or_else(|| cook(&scratch));
        let mut config = SpriteScene::empty(4);
        config.world_capacity = 1;
        config.set_sheet_source(lend(&device, &queue, product, capabilities.generation()));
        let actors = config.add_cooked_sheet("actors").expect("actors slot");
        let [mark, solid] = ["mark", "solid"].map(|name| actors.frame(name));
        let frame_row = |frame, position, degrees: f32, scale| SpriteRow {
            sheet: actors.slot(),
            rotation: degrees.to_radians(),
            scale,
            ..SpriteRow::new(frame, position)
        };
        let world = SpriteRow {
            layer: 1,
            sort: Some(0.0),
            tint: [0.0, 0.0, 1.0, 1.0],
            ..frame_row(solid, PLACE, 0.0, [4.0; 2])
        };
        let mut host = pollster::block_on(FrameHost::new_2d(
            &capabilities,
            &queue,
            fixture::scene_config(EXTENT),
            fixture::World {
                running: false,
                ..fixture::World::default()
            },
            Scene {
                world: Some(world),
                rows: Vec::new(),
            },
            config,
            SpriteSceneRequests::default(),
        ))
        .expect("prepare the cooked sprite scene");

        // Placement by the cooked pivot through the trim, with rotation and mirrors.
        let position = [-20.0, 10.0];
        for (degrees, scale) in [
            (0.0, [1.0, 1.0]),
            (90.0, [1.0, 1.0]),
            (0.0, [-1.0, 1.0]),
            (0.0, [1.0, -1.0]),
            (90.0, [-1.0, 1.0]),
            (-90.0, [-1.0, -1.0]),
        ] {
            host.continuous_source_mut().rows = vec![frame_row(mark, position, degrees, scale)];
            let image = submit(&mut host, &device, 0);
            let case = format!("{degrees} degrees, scale {scale:?}");
            let stats = image.sample.sprites.expect("sprite stats");
            assert_eq!(
                (stats.frame_rows, stats.world_rows, stats.missing_frame_rows),
                (1, 1, 0),
                "{case}"
            );
            assert_mark(
                &image,
                position,
                f64::from(degrees),
                scale.map(f64::from),
                |texel| texel,
                CLEAR,
                &case,
            );
        }
        println!(
            "{recipe}: a trimmed cooked frame with an off-centre pivot is placed by its pivot at 0 and 90 degrees, mirrored on X, on Y, and turned and mirrored together"
        );

        check_alpha_order_capacity(&mut host, &device, recipe, &frame_row, [mark, solid]);
    }
}

#[expect(clippy::print_stdout, reason = "report the submitted proof by recipe")]
fn check_alpha_order_capacity(
    host: &mut FrameHost<fixture::World, Scene>,
    device: &wgpu::Device,
    recipe: &str,
    frame_row: &impl Fn(u32, [f64; 2], f32, [f32; 2]) -> SpriteRow,
    [mark, solid]: [u32; 2],
) {
    // Alpha 0.5 over an opaque world row blends in linear light.
    host.continuous_source_mut().rows = vec![SpriteRow {
        layer: 2,
        tint: [1.0, 1.0, 1.0, 0.5],
        ..frame_row(mark, PLACE, 90.0, [-1.0, 1.0])
    }];
    let faded = submit(host, device, 0);
    let blend = |texel: [u8; 4]| {
        [0, 1, 2].map(|c| encode(0.5 * decode(texel[c]) + 0.5 * decode(PURE_BLUE[c])))
    };
    let (sin, cos) = (1.0_f64, 0.0_f64);
    for y in 0..MARK_SOURCE[1] {
        for x in 0..MARK_SOURCE[0] {
            let texel = mark_texel(x, y);
            if texel[3] == 0 {
                continue;
            }
            let local = [
                f64::from(MARK_PIVOT[0]) - f64::from(x) - 0.5,
                f64::from(MARK_PIVOT[1]) - f64::from(y) - 0.5,
            ];
            let at = [
                PLACE[0] + local[0] * cos - local[1] * sin,
                PLACE[1] + local[0] * sin + local[1] * cos,
            ];
            let measured = pixel_at(&faded, at);
            let expected = blend(texel);
            for channel in 0..3 {
                assert!(
                    (f64::from(measured[channel]) - expected[channel]).abs() <= 1.0,
                    "alpha 0.5 over the world row at texel ({x}, {y}): {measured:?} against {expected:?}"
                );
            }
        }
    }
    assert_eq!(
        pixel_at(&faded, [PLACE[0] + 7.5, PLACE[1] + 7.5]),
        PURE_BLUE
    );
    println!(
        "{recipe}: a turned, mirrored frame row at alpha 0.5 over an opaque world row is the linear-light blend within one code"
    );

    // Three frame rows at the world row's place: below, on and above its layer.
    let tinted = |layer, sort, tint| SpriteRow {
        layer,
        sort,
        tint,
        ..frame_row(solid, PLACE, 0.0, [1.0; 2])
    };
    let below = tinted(0, None, [1.0, 0.0, 0.0, 1.0]);
    let above = tinted(2, None, [1.0, 1.0, 0.0, 1.0]);
    let on_after = tinted(1, Some(0.0), [0.0, 1.0, 0.0, 1.0]);
    let on_before = tinted(1, Some(-0.5), [0.0, 1.0, 0.0, 1.0]);
    let centre = [PLACE[0] + 0.5, PLACE[1] + 0.5];
    for (rows, expected, case) in [
        (
            vec![below, on_after, above],
            YELLOW,
            "the frame row above covers all",
        ),
        (
            vec![below, on_after],
            PURE_GREEN,
            "an equal sort value draws after the world row",
        ),
        (
            vec![below, on_before],
            PURE_BLUE,
            "a lower sort value draws before the world row",
        ),
        (
            vec![below],
            PURE_BLUE,
            "the world row covers the frame row below",
        ),
        (
            vec![above, on_before, below],
            YELLOW,
            "list order does not move layers",
        ),
    ] {
        host.continuous_source_mut().rows = rows;
        let image = submit(host, device, 0);
        assert_eq!(pixel_at(&image, centre), expected, "{case}");
        assert_eq!(image.sample.sprites.expect("stats").draws, 1);
    }
    let solo = {
        host.continuous_source_mut().world = None;
        host.continuous_source_mut().rows = vec![below];
        submit(host, device, 1)
    };
    assert_eq!(
        pixel_at(&solo, centre),
        PURE_RED,
        "the frame row below is drawn"
    );
    println!(
        "{recipe}: frame rows below, on and above a world row's layer at one place draw in mechanism 4's order"
    );

    // A row beyond the declared capacity of four is dropped and counted.
    let places: Vec<_> = (0..5)
        .map(|i| [-40.0 + 6.0 * f64::from(i), -20.0])
        .collect();
    host.continuous_source_mut().rows = places
        .iter()
        .map(|&place| tinted(0, None, [1.0, 1.0, 0.0, 1.0]).with_position(place))
        .collect();
    let crowded = submit(host, device, 1);
    let stats = crowded.sample.sprites.expect("sprite stats");
    assert_eq!(stats.frame_rows, 4);
    assert_eq!(crowded.sample.dropped_presentation, 1);
    for (index, place) in places.iter().enumerate() {
        assert_eq!(
            pixel_at(&crowded, [place[0] + 0.5, place[1] + 0.5]),
            if index < 4 { YELLOW } else { CLEAR },
            "frame row {index}"
        );
    }
    println!(
        "{recipe}: the fifth frame row beyond a capacity of four is dropped and counted while four draw"
    );
}

trait WithPosition {
    fn with_position(self, position: [f64; 2]) -> Self;
}

impl WithPosition for SpriteRow {
    fn with_position(mut self, position: [f64; 2]) -> Self {
        self.position = position;
        self
    }
}
