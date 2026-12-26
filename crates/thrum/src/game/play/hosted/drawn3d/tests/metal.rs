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

pub(super) mod carried;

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

/// Where the middle of the room's smoke is in the picture.
const SMOKE: [usize; 2] = [96, 32];
const FLOOR: Color = Color::rgb(0.3, 0.27, 0.24);
const PLASTER: Color = Color::rgb(0.62, 0.58, 0.5);

thread_local! {
    /// The picture of the room, and whether its marks and smoke are drawn.
    static ROOM: Cell<(u16, bool)> = const { Cell::new((0, false)) };
}

/// A closed room under a ceiling of many small lamps, where the walls give back as much light as the
/// strongest few lamps.
fn room(scene: &mut Scene) {
    scene.sky(Sky::night());
    scene.camera(Camera3d::looking_at([0.0, 2.2, 2.2], [0.0, 0.4, -1.0]).fov(60.0));
    scene.on_enter(|mut level: LevelMut3d<'_>, mut entities: Entities<'_>| {
        enclose(&mut level);
        for lamp in 0..25 {
            let at = vec3(num(1.2) * (lamp % 5 - 2), 2.9, num(1.2) * (lamp / 5 - 2));
            entities.spawn((
                Transform3d::from(at),
                Light3d::point(Color::WHITE, 5).lumens(200),
            ));
        }
    });
    scene.each_frame(|mut draw: Draw3d<'_>| {
        let (picture, drawn) = ROOM.get();
        if drawn {
            let x = f32::from(picture.min(20)) * 0.12 - 1.2;
            // There and back a few times along the same slight bend.
            let turn = ((f32::from(picture) / 11.0 + 0.02) * std::f32::consts::TAU).sin();
            let bend = [turn, 0.0, turn * turn * 0.15 - 0.7];
            for (key, at, color) in [(0, bend, FLOOR), (1, [x, 0.0, 0.8], Color::BLACK)] {
                draw.trail(at)
                    .flat()
                    .width(0.5)
                    .color(color)
                    .lasting(seconds(1_000))
                    .key(key);
            }
            draw.burst(EffectAsset::new("none"), [1.0, 0.5, -2.4])
                .color(PLASTER)
                .scale(1.6);
        }
    });
}

/// Six metres square and three high, with nothing open.
fn enclose(level: &mut LevelMut3d<'_>) {
    for (size, at, color) in [
        (vec3(6, 0.2, 6), vec3(0, -0.1, 0), FLOOR),
        (vec3(6, 0.2, 6), vec3(0, 3.1, 0), PLASTER),
        (vec3(6, 3.4, 0.3), vec3(0, 1.5, -3.15), PLASTER),
        (vec3(6, 3.4, 0.3), vec3(0, 1.5, 3.15), PLASTER),
        (vec3(0.3, 3.4, 6), vec3(-3.15, 1.5, 0), PLASTER),
        (vec3(0.3, 3.4, 6), vec3(3.15, 1.5, 0), PLASTER),
    ] {
        let block = Model::cuboid(size.x, size.y, size.z).material(color);
        level.add(block, Transform3d::from(at), Layer::new("wall"));
    }
}

pub(super) fn room_and_marks() -> Outcome {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let device: OpenedDevice = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    let mut host = Offscreen::new(
        Hosted::new(
            Game::new("Room").scene(room).test()?,
            Assets::default(),
            None,
        )?
        .offscreen(),
        &device.device,
        &device.capabilities,
        &device.queue,
        EXTENT,
    )?;
    host.enable_capture(1)?;
    let mut time = 0;
    let mut show = |drawn| -> Outcome<Vec<[u8; 4]>> {
        let mut last = Vec::new();
        for picture in 0..40 {
            ROOM.set((picture, drawn));
            time += 1;
            assert!(host.step_at(Duration::from_millis(20) * time)?.submitted);
            last = readback(&mut host)?.rgba.as_chunks::<4>().0.to_vec();
        }
        Ok(last)
    };
    let (bare, marked) = (show(false)?, show(true)?);
    keep("bare", &bare)?;
    keep("marked", &marked)?;
    let across = EXTENT[0] as usize;
    // The trail goes over the middle of the floor, and the smoke stands before the wall behind it.
    let apart = |y: usize| {
        let row = (y * across + 30..y * across + 130).filter(move |at| y > 50 || at % across < 80);
        row.flat_map(|at| (0..3).map(move |i| (at, i)))
            .map(|(at, i)| marked[at][i].abs_diff(bare[at][i]))
            .max()
    };
    let worst = (44..60).filter_map(apart).max();
    assert!(
        worst <= Some(3),
        "the floor and its mark are {worst:?} apart"
    );
    let [paint, floor] = [&marked, &bare].map(|picture| picture[85 * across + 80][0]);
    assert!(
        paint < floor / 2,
        "black paint {paint} on a floor of {floor}"
    );
    let smoke = SMOKE[1] * across + SMOKE[0];
    let [before, after] = [&bare, &marked].map(|picture| f32::from(picture[smoke][1]));
    assert!(after > before + 5.0, "smoke {after} on a wall of {before}");
    Ok(())
}

fn keep(name: &str, picture: &[[u8; 4]]) -> Outcome {
    if let Ok(folder) = std::env::var("ROOM_PICTURES") {
        let mut ppm = format!("P6\n{} {}\n255\n", EXTENT[0], EXTENT[1]).into_bytes();
        ppm.extend(picture.iter().flat_map(|[r, g, b, _]| [*r, *g, *b]));
        std::fs::write(format!("{folder}/{name}.ppm"), ppm)?;
    }
    Ok(())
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
        let wall = Model::cuboid(8, 6, 0.4).material(Color::rgb(0.2, 0.2, 0.2));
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
    keep(&format!("wall-{frame}"), pixels)?;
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
        Hosted::new(game.test()?, Assets::default(), None)?.offscreen(),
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
