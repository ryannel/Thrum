//! What reaches the screen, read from submitted Metal pictures of a wall with a thing before,
//! on or behind it.
use std::{cell::Cell, time::Duration};

use thrum_app::offscreen::Offscreen;
use thrum_render::capabilities::{DeviceRecipe, OpenedDevice};

use super::{
    super::super::{Assets, Hosted, sprite_looks_tests::readback},
    gpu,
};
use crate::prelude::*;

pub(super) type Outcome<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

const EXTENT: [u32; 2] = [160, 90];
/// The face of the wall, which stands before the camera.
const FACE: f32 = -1.0;

#[derive(Clone, Copy, Debug)]
enum Drawn {
    Nothing,
    Hole { depth: f32, normal: [f32; 3] },
    Line { depth: f32 },
    Mark { depth: f32 },
}

thread_local! {
    static DRAWN: Cell<Drawn> = const { Cell::new(Drawn::Nothing) };
}

fn draw(mut draw: Draw3d<'_>) {
    match DRAWN.get() {
        Drawn::Nothing => {}
        Drawn::Hole { depth, normal } => {
            draw.decal(SpriteAsset::new("none/such"), [0.0, 1.0, depth], normal)
                .size(0.6)
                .lasting(seconds(0.001));
        }
        Drawn::Line { depth } => {
            draw.line([-0.4, 1.0, depth], [0.4, 1.0, depth])
                .width(0.2)
                .color(Color::RED);
        }
        Drawn::Mark { depth } => {
            draw.burst(EffectAsset::new("none"), [0.0, 1.0, depth]);
        }
    }
}

fn wall(scene: &mut Scene) {
    scene.sky(Sky::clear().sun(40.0, 180.0));
    scene.camera(Camera3d::looking_at([0.0, 1.0, 3.0], [0.0, 1.0, 0.0]).fov(50.0));
    scene.on_enter(|mut level: LevelMut3d<'_>| {
        let wall = Model::cuboid(8, 6, 0.4).material(Color::GREY);
        level.add(wall, Transform3d::at(0, 1, -1.2), Layer::new("wall"));
    });
    scene.each_frame(draw);
}

/// The brightness in red and in green of the middle of a picture, and of a place off to its side.
fn read(host: &mut Offscreen<Hosted>, frame: &mut u32, drawn: Drawn) -> Outcome<[[f32; 2]; 2]> {
    DRAWN.set(drawn);
    *frame += 1;
    assert!(host.step_at(Duration::from_millis(20) * *frame)?.submitted);
    let picture = readback(host)?;
    let pixels = picture.rgba.as_chunks::<4>().0;
    Ok([[80, 45], [20, 20]].map(|[x, y]| {
        let [r, g, ..] = pixels[y * EXTENT[0] as usize + x];
        [f32::from(r), f32::from(g)]
    }))
}

pub(super) fn wall_and_things() -> Outcome {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let device: OpenedDevice = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    let game = Game::new("Wall").look(Look::plain()).scene(wall);
    let mut host = Offscreen::new(
        Hosted::new(game.test()?, Assets::default(), None)?,
        &device.device,
        &device.capabilities,
        &device.queue,
        EXTENT,
    )?;
    host.enable_capture(1)?;
    let mut frame = 0;
    let mut bare = [[0.0; 2]; 2];
    for _ in 0..4 {
        bare = read(&mut host, &mut frame, Drawn::Nothing)?;
    }
    let passes = host.scene_pass_names()?;
    let own = passes.iter().any(|name| name.contains(gpu::PASS));
    assert!(own, "{passes:?}");
    let out = [0.0, 0.0, 1.0];
    let near = |got: [f32; 2], want: [f32; 2]| (0..2).all(|i| (got[i] - want[i]).abs() < 4.0);
    for (drawn, shows) in [
        (
            Drawn::Hole {
                depth: FACE,
                normal: out,
            },
            true,
        ),
        (
            Drawn::Hole {
                depth: FACE - 0.4,
                normal: [0.0, 0.0, -1.0],
            },
            false,
        ),
        (Drawn::Line { depth: 0.0 }, true),
        (Drawn::Line { depth: -2.0 }, false),
        (Drawn::Mark { depth: -2.0 }, false),
        (Drawn::Mark { depth: 0.0 }, true),
    ] {
        let [middle, side] = read(&mut host, &mut frame, drawn)?;
        assert!(
            near(side, bare[1]),
            "{drawn:?}: {side:?} beside it, {:?} bare",
            bare[1]
        );
        let [red, green] = middle;
        let [bare_red, bare_green] = bare[0];
        let as_asked = match drawn {
            _ if !shows => near(middle, bare[0]),
            Drawn::Hole { .. } => red < bare_red * 0.6 && green < bare_green * 0.6,
            Drawn::Line { .. } => red > bare_red + 30.0 && red > green + 60.0,
            _ => !near(middle, bare[0]),
        };
        assert!(as_asked, "{drawn:?}: {middle:?} over {:?}", bare[0]);
    }
    Ok(())
}
