//! Pictures of a wood of shapes: its trees near by, the cards that stand for them far off, how one
//! gives way to the other, and the shade that either casts.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use thrum_asset_gpu::InstanceLook;
use thrum_asset_gpu::wood::{
    OWNER, PlantForm, PlantShape, Planted, Planting, Wood, WoodAir, WoodFeed,
};
use thrum_render::{
    abi::MaterialRecord,
    contribution::SceneContribution as _,
    extract::{ExtractReport, RenderExtractor, RenderRow, SourceTick},
    pick::{PickAsk, PickedThing, Thing},
    runtime::{FrameConfig, FrameError, FrameHost, SceneFrame, SceneSource},
    synthetic::{FrameLighting, PhotometricEnvironment, SyntheticScene, SyntheticView},
};

use crate::static_scene::Ticking;

const EXTENT: [u32; 2] = [480, 300];
/// Nothing in it is blue but the sky.
const LIGHT: FrameLighting = FrameLighting::Photometric(PhotometricEnvironment {
    toward_sun: [0.6, 0.6, 0.53],
    sun_lux: 60_000.0,
    sun_colour: [1.0; 3],
    ambient_lux: [12_000.0; 3],
    background_radiance: [0.0, 0.0, 9_000.0],
});

/// Whatever camera the test holds, over a wide white floor.
struct Camera(Arc<Mutex<SyntheticView>>);
impl SceneSource<SourceTick> for Camera {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        let wide = [[4_000.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 4_000.0]];
        into.extract(*page, [0.0; 3], |rows| {
            rows.push_row(RenderRow::new(0, 1, 1, [0.0, -0.5, 0.0], 0).with_basis(wide));
        })
    }
    fn frame(
        &self,
        _: SourceTick,
        _: f32,
        _: [u32; 2],
        _: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        let view = *self.0.lock().expect("camera");
        Ok(SceneFrame {
            view,
            lighting: LIGHT,
        })
    }
}

struct Stage {
    device: wgpu::Device,
    host: FrameHost<Ticking, Camera>,
    camera: Arc<Mutex<SyntheticView>>,
    feed: WoodFeed,
}

/// A spire of so many rings and sides, which leans nowhere near its middle line.
fn spire(sides: u16, rings: u16) -> PlantShape {
    let mut shape = PlantShape::default();
    let turn = |side: u16| f32::from(side) / f32::from(sides) * std::f32::consts::TAU;
    for ring in 0..=rings {
        let up = f32::from(ring) / f32::from(rings);
        for side in 0..=sides {
            let (sin, cos) = turn(side).sin_cos();
            let wide = 1.8 * (1.0 - up) + 0.02;
            shape
                .positions
                .push([cos * wide, 1.0 + 6.0 * up, sin * wide]);
            shape.normals.push([cos * 0.96, 0.28, sin * 0.96]);
        }
    }
    let across = u32::from(sides) + 1;
    for ring in 0..u32::from(rings) {
        for side in 0..u32::from(sides) {
            let at = ring * across + side;
            let above = at + across;
            shape
                .indices
                .extend([at, above, at + 1, at + 1, above, above + 1]);
        }
    }
    shape
}

fn green() -> InstanceLook {
    InstanceLook::Painted {
        colour: [0.10, 0.34, 0.07],
        roughness: 0.9,
        metalness: 0.0,
        glow: [0.0; 3],
    }
}

fn wood(key: u128, shape: PlantShape, places: impl IntoIterator<Item = [f32; 3]>) -> Planting {
    let turned = |at: [f32; 3]| {
        let (sin, cos) = (at[0] * 1.7 + at[2]).sin_cos();
        Planted {
            at,
            turn: [cos, sin],
            scale: 1.0,
        }
    };
    Planting {
        id: 7,
        key,
        form: PlantForm::Shapes([(shape, green())].into()),
        places: places.into_iter().map(turned).collect(),
    }
}

/// So many rows of as many trees, 9 metres apart, from here to the north.
fn rows(count: u16, from: f32) -> Vec<[f32; 3]> {
    let half = f32::from(count) * 4.5;
    (0..count * count)
        .map(|index| {
            let [x, z] = [index % count, index / count].map(|at| f32::from(at) * 9.0);
            [x - half, 0.0, from - z]
        })
        .collect()
}

impl Stage {
    fn new(test: &str) -> Option<Self> {
        let opened = thrum_test_support::open(
            test,
            Some(wgpu::Backend::Metal),
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction::default(),
        )?;
        let mut scene = SyntheticScene::grid(1).expect("scene");
        scene.sun_shadows = true;
        scene.materials[0] = MaterialRecord {
            base_rgba: [0.6, 0.6, 0.6, 1.0],
            ..MaterialRecord::default()
        };
        let camera = Arc::new(Mutex::new(scene.view));
        let mut host = pollster::block_on(FrameHost::new(
            &opened.capabilities,
            &opened.queue,
            FrameConfig {
                render_extent: EXTENT,
                surface: None,
            },
            Ticking,
            Camera(Arc::clone(&camera)),
            scene,
            1.0 / 12_000.0,
        ))
        .expect("host");
        let feed = WoodFeed::default();
        host.set_scene_contribution(Box::new(Wood::new(feed.clone())))
            .expect("wood");
        Some(Self {
            device: opened.device,
            host,
            camera,
            feed,
        })
    }

    /// How near a tree shows as its model from the next picture on, in hundredths.
    fn detail(&mut self, share: u32) {
        let mut wood = Wood::new(self.feed.clone());
        wood.set_quality_knob("wood-detail-percent", share)
            .expect("a share");
        wood.commit_quality_knobs();
        self.host
            .set_scene_contribution(Box::new(wood))
            .expect("wood");
    }

    fn picture(&mut self, eye: [f32; 3], target: [f32; 3]) -> Vec<u8> {
        #[expect(clippy::cast_precision_loss, reason = "a small picture")]
        let shape = EXTENT[0] as f32 / EXTENT[1] as f32;
        *self.camera.lock().expect("camera") =
            SyntheticView::perspective(eye, target, [0.0, 1.0, 0.0], 0.9, shape, 0.1, 4_000.0)
                .expect("camera");
        self.host.capture_pixels().expect("picture")
    }

    /// The front thing at a pixel of the last picture.
    fn pixel(&mut self, pixel: [u32; 2]) -> Option<PickedThing> {
        self.host.ask_pick(PickAsk { id: 1, pixel });
        for frame in 1..9 {
            let now = Duration::from_millis(17 * frame);
            let drawn = self.host.drive(now, None).expect("a picture");
            assert!(drawn.submitted);
            while self.host.pending_frames() > 0 {
                let ended = self.device.poll(wgpu::PollType::wait_indefinitely());
                ended.expect("the picture's end");
                self.host.poll_completed().expect("a picture");
            }
            if let Some(picked) = self.host.take_pick() {
                return picked.expect("an answer").things.into_iter().next();
            }
        }
        None
    }
}

/// The pixels that show a tree.
fn trees(picture: &[u8]) -> Vec<bool> {
    let pixels = picture.as_chunks::<4>().0.iter();
    pixels
        .map(|&[r, g, b, _]| g > r.saturating_add(6) && g > b.saturating_add(6))
        .collect()
}

fn count(pixels: &[bool]) -> usize {
    pixels.iter().filter(|pixel| **pixel).count()
}

/// The mean of the pixels that show a tree in both pictures, as light.
fn mean(picture: &[u8], both: &[bool]) -> [f32; 3] {
    let pixels = picture.as_chunks::<4>().0.iter().zip(both);
    let (mut sum, mut count) = ([0.0_f32; 3], 0.0);
    for (pixel, _) in pixels.filter(|(_, both)| **both) {
        count += 1.0;
        for (sum, code) in sum.iter_mut().zip(pixel) {
            *sum += (f32::from(*code) / 255.0).powf(2.2);
        }
    }
    sum.map(|sum| sum / count)
}

#[test]
fn a_card_looks_like_the_tree_that_it_stands_for() {
    let Some(mut stage) = Stage::new("wood cards") else {
        return;
    };
    stage
        .feed
        .show([wood(1, spire(24, 20), [[0.0; 3], [5.0, 0.0, -2.0]])]);
    // From the side, from above and with the Sun behind them, both as models and as cards.
    let views = [
        ([0.0, 3.0, 22.0], [1.5, 3.4, 0.0]),
        ([-14.0, 18.0, 14.0], [1.5, 2.6, 0.0]),
        ([12.0, 1.6, 16.0], [1.0, 3.6, 0.0]),
    ];
    let models = {
        stage.detail(400);
        views.map(|(eye, target)| stage.picture(eye, target))
    };
    stage.detail(25);
    for ((eye, target), model) in views.into_iter().zip(models) {
        let card = stage.picture(eye, target);
        let (as_model, as_card) = (trees(&model), trees(&card));
        let both: Vec<_> = as_model
            .iter()
            .zip(&as_card)
            .map(|(a, b)| *a && *b)
            .collect();
        let either = as_model.iter().zip(&as_card).filter(|(a, b)| **a || **b);
        let either = either.count();
        assert!(count(&as_model) > 3_000, "{} pixels", count(&as_model));
        assert!(
            count(&both) * 100 > either * 90,
            "from {eye:?} {} of {either} pixels are in both",
            count(&both)
        );
        let (model, card) = (mean(&model, &both), mean(&card, &both));
        let apart = [0, 1, 2].map(|channel| card[channel] / model[channel] - 1.0);
        assert!(
            apart.iter().all(|apart| apart.abs() < 0.12),
            "from {eye:?} the colours are {apart:?} apart"
        );
    }
}

#[test]
fn a_far_wood_covers_what_its_trees_would() {
    let Some(mut stage) = Stage::new("a far wood") else {
        return;
    };
    stage.feed.show([wood(1, spire(12, 6), rows(60, -500.0))]);
    let view = ([0.0, 60.0, 0.0], [0.0, 10.0, -600.0]);
    let cards = trees(&stage.picture(view.0, view.1));
    // Four times nearer to their models than the control lets a player come.
    stage.feed.show([wood(2, spire(4, 1), rows(60, -500.0))]);
    stage.detail(400);
    let models = trees(&stage.picture(view.0, view.1));
    let [cards, models] = [cards, models].map(|pixels| count(&pixels));
    assert!(models > 4_000, "{models}");
    assert!(
        cards * 10 > models * 8 && cards * 10 < models * 13,
        "{cards} pixels of cards and {models} of models"
    );
}

#[test]
fn a_wood_shades_the_ground_and_a_gale_moves_it() {
    let Some(mut stage) = Stage::new("a wood's shade") else {
        return;
    };
    let view = ([0.0, 16.0, 30.0], [0.0, 0.0, 0.0]);
    let bare = stage.picture(view.0, view.1);
    // Enough triangles to cast as cards into the wider maps.
    stage.feed.show([wood(1, spire(48, 60), rows(5, 14.0))]);
    let still = stage.picture(view.0, view.1);
    let trees = trees(&still);
    let shaded = |picture: &[u8]| -> Vec<bool> {
        let pairs = picture
            .as_chunks::<4>()
            .0
            .iter()
            .zip(bare.as_chunks::<4>().0);
        pairs
            .zip(&trees)
            .map(|((now, bare), tree)| !tree && now[0] < bare[0] / 4 * 3)
            .collect()
    };
    let shade = count(&shaded(&still));
    assert!(shade > 2_000, "{shade} pixels of shade");

    let apart = |a: &[u8], b: &[u8]| {
        let pairs = a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0);
        pairs.filter(|(a, b)| a[1].abs_diff(b[1]) > 20).count()
    };
    assert_eq!(apart(&still, &stage.picture(view.0, view.1)), 0);
    let blow = |seconds: f64| WoodAir {
        wind: Arc::new(|_| [22.0, 0.0]),
        seconds,
    };
    stage.feed.blow(blow(1.0));
    let gale = stage.picture(view.0, view.1);
    assert!(apart(&still, &gale) > 1_500, "{}", apart(&still, &gale));
    stage.feed.blow(blow(1.7));
    let swung = stage.picture(view.0, view.1);
    assert!(apart(&gale, &swung) > 300, "{}", apart(&gale, &swung));
}

#[test]
fn a_pixel_names_its_tree_as_a_model_and_as_a_card() {
    let Some(mut stage) = Stage::new("a tree's pixel") else {
        return;
    };
    // By itself near by, as a card near by, and among a square of cards that never changes.
    for (detail, z) in [(400, -20.0), (25, -20.0), (25, -300.0)] {
        stage.feed.show([wood(1, spire(24, 12), [[2.0, 0.0, z]])]);
        stage.detail(detail);
        let view = ([0.0, 4.0, 0.0], [2.0, 4.0, z]);
        let green = trees(&stage.picture(view.0, view.1));
        let middle = [EXTENT[0] / 2, EXTENT[1] / 2 + 1];
        assert!(green[(middle[1] * EXTENT[0] + middle[0]) as usize]);
        let tree = stage.pixel(middle);
        let Some(PickedThing {
            thing:
                Thing::Piece {
                    system: OWNER,
                    key: 7,
                    part,
                },
            bounds: Some([left, top, right, bottom]),
            ..
        }) = tree
        else {
            panic!("at {detail} and {z} the tree is {tree:?}");
        };
        assert!(part != 0 && left < 240.0 && right > 240.0 && top < 150.0 && bottom > 150.0);
        // Its box is round the one tree: no wider than it is high.
        assert!(right - left < bottom - top, "{left} to {right}");
        let sky = stage.pixel([4, 4]);
        assert_eq!(sky.map(|sky| sky.thing), Some(Thing::Sky));
    }
}
