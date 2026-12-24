//! What a 3D scene draws follows what the player sees, not what the scene holds: the solids and
//! the Sun's casters of submitted Metal frames, counted by the graphics chip itself.
#[cfg(target_os = "macos")]
use std::time::Duration;

#[cfg(target_os = "macos")]
use thrum_app::offscreen::Offscreen;
#[cfg(target_os = "macos")]
use thrum_render::{
    capabilities::{DeviceRecipe, OpenedDevice},
    synthetic::{CullMode, CullingCounts},
};

#[cfg(target_os = "macos")]
use super::{super::super::assets::Assets, super::mac::wait_frames, Hosted};
#[cfg(target_os = "macos")]
use crate::prelude::*;

#[cfg(target_os = "macos")]
type Outcome<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Rows of solids before the camera, and as many of them again behind it as asked.
#[cfg(target_os = "macos")]
fn rows(behind: i32) -> Game {
    Game::new("Rows")
        .max_entities(2_100)
        .scene(move |scene: &mut Scene| {
            scene.sky(Sky::clear().sun(50.0, 160.0));
            scene.ground(Ground::flat().material(Color::GREEN));
            scene.camera(Camera3d::looking_at([0.0, 2.0, 0.0], [0.0, 1.0, -8.0]).fov(50.0));
            scene.on_enter(move |mut entities: Entities<'_>| {
                let mut stand = |x: i32, z: i32| {
                    entities.spawn((
                        Transform3d::at(Num::from(x), Num::ZERO, Num::from(z)),
                        Model::cuboid(num(0.5), num(1.0), num(0.5)).standing(),
                    ));
                };
                for row in 0..5 {
                    for column in -2..3 {
                        stand(column, -6 - 2 * row);
                    }
                }
                for number in 0..behind {
                    stand(number % 40 * 2 - 40, 20 + number / 40 * 2);
                }
            });
        })
}

/// The counts of the first picture and of a later one, in which nothing has moved.
#[cfg(target_os = "macos")]
fn counts(device: &OpenedDevice, behind: i32) -> Outcome<[CullingCounts; 2]> {
    let mut host = Offscreen::new(
        Hosted::new(rows(behind).test()?, Assets::default(), None)?,
        &device.device,
        &device.capabilities,
        &device.queue,
        [320, 180],
    )?;
    let mut seen = Vec::new();
    for frame in 0..8 {
        host.step_at(Duration::from_millis(100 * frame))?;
        while host.pending_frames() != 0 {
            if let Some(sample) = host.completed()? {
                seen.extend(sample.camera_culling);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    wait_frames(&mut host)?;
    match seen[..] {
        [first, .., last] => Ok([first, last]),
        _ => Err("no frame carried its counts: the scene draws all it holds".into()),
    }
}

#[cfg(target_os = "macos")]
#[test]
fn solids_out_of_sight_are_not_drawn() -> Outcome {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let device = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    let [few, _] = counts(&device, 0)?;
    let [many, later] = counts(&device, 2_000)?;
    println!("25 solids {few:?}\n2,025 solids {many:?}");
    assert_ne!(many.mode, CullMode::Direct);
    assert_eq!(many.active - few.active, 2_000, "the scene holds them");
    // The ground and the 25 before the camera, at the most.
    assert!((1..=26).contains(&few.drawn), "{few:?}");
    assert_eq!(many.drawn, few.drawn, "the camera draws what it sees");
    // Each of the Sun's layers draws what can throw a shadow into its own share of the view, so
    // the near ones pass over almost everything that stands behind the camera.
    assert!(many.sun_layers >= 4, "{many:?}");
    let all = many.active * many.sun_layers;
    assert!(
        few.casters > 0 && many.casters < all / 4,
        "{} of {all}",
        many.casters
    );
    assert_eq!(
        (later.casters, later.sun_layers),
        (0, 0),
        "nothing moved, so the Sun's maps are as they were"
    );
    Ok(())
}
