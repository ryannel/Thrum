//! What is below the horizon, read from submitted Metal pictures of a pillar that hangs in the air.
use std::{cell::Cell, time::Duration};

use thrum_app::offscreen::Offscreen;
use thrum_render::capabilities::{DeviceRecipe, OpenedDevice};

use super::super::super::{Assets, Hosted, sprite_looks_tests::readback};
use crate::prelude::*;

pub(super) type Outcome<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

const EXTENT: [u32; 2] = [160, 90];
const PILLAR: Color = Color::rgb(0.6, 0.05, 0.03);
const TOP: f32 = -4.0;

#[derive(Clone, Copy)]
struct View {
    sky: Sky,
    /// Whether it looks straight down, and not level.
    down: bool,
}

thread_local! {
    static VIEW: Cell<View> = const { Cell::new(View { sky: Sky::clear(), down: false }) };
}

fn pillar(scene: &mut Scene) {
    scene.sky(Sky::clear().over_clouds(TOP));
    scene.camera(Camera3d::looking_at([0.0, 0.0, 30.0], [0.0, 0.0, 0.0]).fov(80.0));
    scene.on_enter(|mut level: LevelMut3d<'_>| {
        let tall = Model::cuboid(4, 160, 4).material(PILLAR);
        level.add(tall, vec3(0, -80, 0), Layer::new("pillar"));
    });
    scene.each_frame(
        |mut sky: Screen<'_, Sky>, mut camera: Screen<'_, Camera3d>, frame: Frame| {
            let view = VIEW.get();
            *sky = view.sky;
            let target = if view.down {
                [20.0, -30.0, 29.99]
            } else {
                [0.0, 0.0, 0.0]
            };
            let eye = if view.down {
                [20.0, 0.0, 30.0]
            } else {
                [0.0, 0.0, 30.0]
            };
            *camera = Camera3d::looking_at(eye, target).fov(80.0);
            let _ = frame;
        },
    );
}

struct Shown(Vec<[u8; 4]>);

impl Shown {
    /// The mean of a few pixels to each side of a place, which leaves out the film's grain.
    fn at(&self, x: usize, y: usize) -> [f32; 3] {
        let across = EXTENT[0] as usize;
        let row = &self.0[y * across + x - 4..y * across + x + 4];
        std::array::from_fn(|i| row.iter().map(|p| f32::from(p[i])).sum::<f32>() / 8.0)
    }

    /// The largest step from one row to the next in a column of sky.
    fn hardest(&self, rows: std::ops::Range<usize>) -> f32 {
        let step = |y: usize| {
            let [a, b] = [self.at(12, y), self.at(12, y + 1)];
            (0..3).map(|i| (a[i] - b[i]).abs()).fold(0.0, f32::max)
        };
        rows.map(step).fold(0.0, f32::max)
    }
}

pub(super) fn below_the_horizon() -> Outcome {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let device: OpenedDevice = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    let game = Game::new("Pillar").scene(pillar).test()?;
    let mut host = Offscreen::new(
        Hosted::new(game, Assets::default(), None)?,
        &device.device,
        &device.capabilities,
        &device.queue,
        EXTENT,
    )?;
    host.enable_capture(1)?;
    let mut time = 0;
    let mut show = |name: &str, sky: Sky, down: bool| -> Outcome<Shown> {
        VIEW.set(View { sky, down });
        let mut last = Vec::new();
        for _ in 0..30 {
            time += 1;
            assert!(host.step_at(Duration::from_millis(20) * time)?.submitted);
            last = readback(&mut host)?.rgba.as_chunks::<4>().0.to_vec();
        }
        if let Ok(folder) = std::env::var("BELOW_PICTURES") {
            let mut ppm = format!("P6\n{} {}\n255\n", EXTENT[0], EXTENT[1]).into_bytes();
            ppm.extend(last.iter().flat_map(|[r, g, b, _]| [*r, *g, *b]));
            std::fs::write(format!("{folder}/{name}.ppm"), ppm)?;
        }
        Ok(Shown(last))
    };
    for (name, sky) in [
        ("noon", Sky::clear().sun(60.0, 140.0)),
        ("dusk", Sky::dusk()),
    ] {
        let land = show(&format!("{name} land"), sky, false)?.hardest(38..52);
        let open = show(&format!("{name} open"), sky.open(), false)?.hardest(38..52);
        // The bands of a dusk are as hard as the edge of the land.
        if name == "noon" {
            assert!(open <= 7.0, "{name}: a step of {open} at an open horizon");
            assert!(land > 2.0 * open, "{name}: {land} over land, {open} open");
        }
        // The sky below is a sky: as light as that of the same slope above, or lighter.
        let down = show(&format!("{name} down"), sky.open(), true)?;
        let [.., blue] = down.at(100, 45);
        assert!(
            blue > if name == "noon" { 90.0 } else { 20.0 },
            "{name}: {blue} straight down"
        );
    }
    let sky = Sky::clear().sun(50.0, 140.0).over_clouds(TOP);
    let clouds = show("clouds", sky, false)?;
    let red = |[r, g, _]: [f32; 3]| r - g;
    assert!(
        red(clouds.at(80, 60)) > 40.0,
        "the pillar stands over the clouds"
    );
    let (deep, beside) = (clouds.at(80, 87), clouds.at(130, 87));
    assert!(red(deep) < 20.0, "the clouds swallow it, but for {deep:?}");
    assert!(beside[1] > 110.0, "white cloud, not {beside:?}");
    let down = show("clouds down", sky, true)?.at(100, 45);
    assert!(
        down[1] > 110.0 && red(down).abs() < 25.0,
        "white cloud, not {down:?}"
    );
    Ok(())
}
