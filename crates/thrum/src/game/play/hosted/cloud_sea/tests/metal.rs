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

/// An open sky under scattered clouds and, after a second and a half, under a closed deck. In each the
/// camera looks level first and then down.
#[cfg(feature = "outdoors")]
fn weathered() -> Game {
    Game::new("Weather").scene(|scene: &mut Scene| {
        scene.sky(Sky::clear().sun(50.0, 140.0).open());
        scene.weather(Weather::fair());
        scene.rules(|mut weather: ResMut<'_, Weather>, tick: Tick| {
            if tick.in_scene() == seconds(1.5) {
                *weather = Weather::overcast();
            }
        });
        scene.camera(Camera3d::looking_at([0.0, 0.0, 30.0], [0.0, 0.0, 0.0]).fov(80.0));
        // Its edges cross the blocks of pixels that the clouds are worked out in.
        scene.on_enter(|mut world: Entities<'_>| {
            let mut at = Transform3d::at(6, -8, 10);
            at.rotation = Rot3::about(vec3(1, 2, 3), Angle::degrees(40));
            world.spawn((Model::cuboid(8, 8, 8).material(PILLAR), at));
        });
        scene.each_frame(|mut camera: Screen<'_, Camera3d>, frame: Frame| {
            let into = frame.seconds() % 1.5;
            if into > 1.0 {
                let down = Camera3d::looking_at([0.0, 0.0, 30.0], [0.0, -30.0, 29.99]);
                *camera = down.fov(80.0);
            }
        });
    })
}

struct Shown(Vec<[u8; 4]>);

impl Shown {
    /// The mean of a few pixels to each side of a place, which leaves out the film's grain.
    fn at(&self, x: usize, y: usize) -> [f32; 3] {
        let across = EXTENT[0] as usize;
        let row = &self.0[y * across + x - 4..y * across + x + 4];
        std::array::from_fn(|i| row.iter().map(|p| f32::from(p[i])).sum::<f32>() / 8.0)
    }

    /// The mean of a whole row.
    #[cfg(feature = "outdoors")]
    fn row(&self, y: usize) -> [f32; 3] {
        let across = EXTENT[0] as usize;
        let row = &self.0[y * across..(y + 1) * across];
        let mean = |i: usize| row.iter().map(|p| f32::from(p[i])).sum::<f32>();
        std::array::from_fn(|i| mean(i) / EXTENT[0] as f32)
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

type Host = Offscreen<Hosted>;

/// A host with its pictures and its clock, which goes on by a fiftieth of a second a picture.
struct Drawn {
    host: Host,
    pictures: u32,
}

impl Drawn {
    fn new(game: Game) -> Outcome<Self> {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::METAL;
        let instance = wgpu::Instance::new(descriptor);
        let device: OpenedDevice =
            pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
        let mut host = Offscreen::new(
            Hosted::new(game.test()?, Assets::default(), None)?,
            &device.device,
            &device.capabilities,
            &device.queue,
            EXTENT,
        )?;
        host.enable_capture(1)?;
        Ok(Self { host, pictures: 0 })
    }

    /// The last of this many pictures.
    fn show(&mut self, name: &str, pictures: u32) -> Outcome<Shown> {
        let mut last = Vec::new();
        for _ in 0..pictures {
            self.pictures += 1;
            let time = Duration::from_millis(20) * self.pictures;
            assert!(self.host.step_at(time)?.submitted);
            last = readback(&mut self.host)?.rgba.as_chunks::<4>().0.to_vec();
        }
        if let Ok(folder) = std::env::var("BELOW_PICTURES") {
            let mut ppm = format!("P6\n{} {}\n255\n", EXTENT[0], EXTENT[1]).into_bytes();
            ppm.extend(last.iter().flat_map(|[r, g, b, _]| [*r, *g, *b]));
            std::fs::write(format!("{folder}/{name}.ppm"), ppm)?;
        }
        Ok(Shown(last))
    }
}

/// An open sky has no line at its horizon under a weather either, and under a closed deck what is
/// below is as grey as what is above.
#[cfg(feature = "outdoors")]
pub(super) fn weather_below_the_horizon() -> Outcome {
    let mut drawn = Drawn::new(weathered())?;
    for name in ["fair", "overcast"] {
        let level = drawn.show(name, 50)?;
        let step = |y: usize| {
            let [a, b] = [level.row(y), level.row(y + 1)];
            (0..3).map(|i| (a[i] - b[i]).abs()).fold(0.0, f32::max)
        };
        let hardest = (38..52).map(step).fold(0.0, f32::max);
        assert!(hardest <= 7.0, "{name}: a step of {hardest} at the horizon");
        if name == "overcast" {
            let across = EXTENT[0] as usize;
            let under = level.0.iter().skip(46 * across);
            let bluest = under
                .map(|[r, _, b, _]| i32::from(*b) - i32::from(*r))
                .max();
            assert!(
                bluest < Some(30),
                "the clear sky shows by {bluest:?} round a thing under the deck"
            );
        }
        let down = drawn.show(&format!("{name} down"), 24)?.at(80, 45);
        drawn.show("turn", 1)?;
        let blue = down[2] - down[0];
        let seen = format!("{name}: {down:?} straight down");
        assert!(down[1] > 90.0, "{seen}");
        assert_eq!(blue > 40.0, name == "fair", "{seen}");
        assert!(blue > 40.0 || blue.abs() < 25.0, "{seen}");
    }
    Ok(())
}

pub(super) fn below_the_horizon() -> Outcome {
    let mut drawn = Drawn::new(Game::new("Pillar").scene(pillar))?;
    let mut show = |name: &str, sky: Sky, down: bool| {
        VIEW.set(View { sky, down });
        drawn.show(name, 30)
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
