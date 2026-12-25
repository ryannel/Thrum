use std::{cell::Cell, time::Duration};

use thrum_app::offscreen::Offscreen;
use thrum_render::capabilities::{DeviceRecipe, OpenedDevice};

use super::super::{Assets, Hosted, sprite_looks_tests::readback};
use crate::prelude::*;

pub(super) type Outcome<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

const EXTENT: [u32; 2] = [320, 180];
/// Lamps on the face of a dark wall, from the middle of the picture to its corner.
const LAMPS: [[f32; 2]; 5] = [
    [0.0, 1.0],
    [1.4, 1.0],
    [-2.7, 2.4],
    [0.0, -0.5],
    [2.6, -0.4],
];
const FACE: f32 = -1.0;

thread_local! {
    static LENS: Cell<Lens> = const { Cell::new(Lens::clean()) };
    static SEEN: Cell<Option<Camera3d>> = const { Cell::new(None) };
}

fn wall(scene: &mut Scene) {
    scene.sky(Sky::clear().sun(40.0, 180.0));
    scene.camera(Camera3d::looking_at([0.0, 1.0, 3.0], [0.0, 1.0, 0.0]).fov(50.0));
    scene.on_enter(|mut level: LevelMut3d<'_>| {
        let wall = Model::cuboid(10, 8, 0.4).material(Color::rgb(0.02, 0.02, 0.02));
        level.add(wall, Transform3d::at(0, 1, -1.2), Layer::new("wall"));
        for [x, y] in LAMPS {
            let glows = Material::matte(Color::WHITE).glow(4);
            let lamp = Model::cuboid(0.14, 0.14, 0.02).material(glows);
            level.add(lamp, Transform3d::at(x, y, FACE), Layer::new("lamp"));
        }
    });
    scene.each_frame(|camera: Screen<'_, Camera3d>| SEEN.set(Some(*camera)));
}

struct Stage {
    host: Offscreen<Hosted>,
    pictures: u32,
}

impl Stage {
    fn new(opened: &OpenedDevice, scene: impl Fn(&mut Scene) + 'static) -> Outcome<Self> {
        let game = Game::new("Wall").look(Look::plain()).scene(scene).test()?;
        let mut host = Offscreen::new(
            Hosted::new(game, Assets::default(), None)?.offscreen(),
            &opened.device,
            &opened.capabilities,
            &opened.queue,
            EXTENT,
        )?;
        host.enable_capture(1)?;
        Ok(Self { host, pictures: 0 })
    }

    fn picture(&mut self, lens: Lens) -> Outcome<Vec<[u8; 4]>> {
        LENS.set(lens);
        let mut last = Vec::new();
        for _ in 0..3 {
            self.pictures += 1;
            let time = Duration::from_millis(20) * self.pictures;
            assert!(self.host.step_at(time)?.submitted);
            last = readback(&mut self.host)?.rgba.as_chunks::<4>().0.to_vec();
        }
        Ok(last)
    }
}

/// Where on the wall the ray through a point of the picture lands.
fn lands(point: [f32; 2]) -> [f32; 2] {
    let ray = SEEN.get().expect("a camera").ray(point);
    let [from, along] = [ray.origin, ray.direction].map(|at| [at.x, at.y, at.z].map(Num::float));
    let far = (FACE + 0.01 - from[2]) / along[2];
    [0, 1].map(|axis| from[axis] + along[axis] * far)
}

fn lit(picture: &[[u8; 4]]) -> impl Iterator<Item = [f32; 2]> + '_ {
    let across = EXTENT[0] as usize;
    #[expect(clippy::cast_precision_loss, reason = "a place in a small picture")]
    let middle = move |at: usize| [(at % across) as f32 + 0.5, (at / across) as f32 + 0.5];
    let lit = picture
        .iter()
        .enumerate()
        .filter(|(_, [_, green, ..])| *green > 180);
    lit.map(move |(at, _)| middle(at))
}

pub(super) fn bent_and_darkened() -> Outcome {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let opened = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    let mut plain = Stage::new(&opened, wall)?;
    let bare = plain.picture(Lens::clean())?;
    let mut stage = Stage::new(&opened, |scene| {
        wall(scene);
        scene.lens(Lens::clean());
        scene.each_frame(|mut lens: Screen<'_, Lens>| *lens = LENS.get());
    })?;
    let clean = stage.picture(Lens::clean())?;
    assert!(bare == clean, "a clean lens changes no byte");

    let bent = stage.picture(Lens::clean().bend(1.0))?;
    let mut found = [([0.0_f32; 2], 0.0_f32); LAMPS.len()];
    for point in lit(&bent) {
        let [x, y] = lands(point);
        let far = |[u, v]: [f32; 2]| (u - x).hypot(v - y);
        let lamps = LAMPS.iter().zip(&mut found);
        let (lamp, (sum, count)) = lamps
            .min_by(|a, b| far(*a.0).total_cmp(&far(*b.0)))
            .expect("a lamp");
        assert!(far(*lamp) < 0.14, "{point:?} lands at {x} {y}");
        *sum = [sum[0] + x, sum[1] + y];
        *count += 1.0;
    }
    for (lamp, (sum, count)) in LAMPS.iter().zip(found) {
        assert!(count >= 20.0, "{lamp:?} shows in {count} pixels");
        let off = (sum[0] / count - lamp[0]).hypot(sum[1] / count - lamp[1]);
        assert!(off < 0.012, "{lamp:?} is {off} m from its rays");
    }

    let dark = stage.picture(Lens::clean().vignette(1.0).exposure(1.0))?;
    let [corner, middle] = [1, 90 * 320 + 40].map(|at| [clean[at][1], dark[at][1]]);
    assert!(corner[1] < corner[0] / 3, "{corner:?} in a corner");
    assert!(middle[1] > middle[0], "{middle:?} inside, a stop brighter");

    // By day, far below what the meter itself adapts to: the foot of the picture halves with each
    // stop, and noon can go black.
    let light = |picture: &[[u8; 4]]| {
        let floor = &picture[170 * 320..];
        floor
            .iter()
            .map(|[_, green, ..]| linear(*green))
            .sum::<f32>()
    };
    let [four, six] = [-4.0, -6.0].map(|stops| stage.picture(Lens::clean().exposure(stops)));
    let share = light(&six?) / light(&four?);
    assert!((0.2..0.3).contains(&share), "two stops leave {share}");
    let black = stage.picture(Lens::clean().exposure(-12.0))?;
    let brightest = black.iter().map(|pixel| pixel[1]).max();
    assert!(brightest < Some(12), "{brightest:?} at twelve stops down");
    Ok(())
}

fn linear(value: u8) -> f32 {
    let value = f32::from(value) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}
