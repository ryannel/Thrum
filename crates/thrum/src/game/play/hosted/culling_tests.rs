//! What a 3D scene draws follows what the player sees, not what the scene holds: the solids and
//! the Sun's casters of submitted Metal frames, counted by the graphics chip itself. And the Sun's
//! maps, which are kept from one picture to the next, show the scene as it is.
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
use super::{
    super::super::assets::Assets, super::mac::wait_frames, Hosted, sprite_looks_tests::readback,
};
#[cfg(target_os = "macos")]
use crate::{RulesModule, prelude::*};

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
        Hosted::new(rows(behind).test()?, Assets::default(), None)?.offscreen(),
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

#[cfg(target_os = "macos")]
mod rules {
    use crate::prelude::*;

    /// Something that casts, by what it does.
    #[derive(Component)]
    pub(super) enum Stunt {
        /// Turns where it stands.
        Turns,
        /// Is somewhere else at once.
        Jumps,
        /// Goes a millimetre a tick.
        Creeps,
        /// Is another model for a while.
        Changes,
        /// Is gone for a while.
        Leaves,
        /// Goes round high above the others, where only a coarse map can hold it.
        Flies,
        /// Stands still and goes on.
        Halts,
        /// The screen alone hides it or makes it larger.
        Hides,
        Swells,
    }

    fn model(stunt: Stunt, other: bool) -> Model {
        match stunt {
            Stunt::Changes if other => Model::ring(0.6, 0.2).lying().material(Color::RED),
            Stunt::Changes => Model::cuboid(0.8, 0.8, 0.8).material(Color::BLUE),
            Stunt::Flies => Model::sphere(1.6).material(Color::WHITE),
            Stunt::Turns => {
                let bar = Model::pipe([[-1.2, 0.3, 0.0], [0.0, 0.0, 0.0], [1.2, 0.0, 0.3]], 0.1);
                bar.material(Material::rust(Color::RED))
            }
            Stunt::Leaves => Model::arch(1, 1.2, 0.4, 0.2).material(Material::brick(Color::RED)),
            // Seen from so near and so far that it has another mesh.
            Stunt::Jumps => Model::cylinder(0.3, 1.2)
                .hollow(0.05)
                .material(Color::WHITE),
            _ => Model::cuboid(0.5, 1.2, 0.5).material(Color::WHITE),
        }
    }

    fn place(stunt: Stunt) -> Vec3 {
        match stunt {
            Stunt::Turns => vec3(-3, 1.6, -6),
            Stunt::Jumps => vec3(-1.5, 0.6, -5),
            Stunt::Creeps => vec3(0, 0.6, -4),
            Stunt::Changes => vec3(1.5, 0.6, -5),
            Stunt::Leaves => vec3(3, 0.6, -6),
            Stunt::Flies => vec3(4, 14, -14),
            Stunt::Halts => vec3(-2, 0.6, -8),
            Stunt::Hides => vec3(0, 0.6, -7),
            Stunt::Swells => vec3(2, 0.6, -8),
        }
    }

    pub(super) fn build(mut entities: Entities<'_>) {
        for stunt in [
            Stunt::Turns,
            Stunt::Jumps,
            Stunt::Creeps,
            Stunt::Changes,
            Stunt::Leaves,
            Stunt::Flies,
            Stunt::Halts,
            Stunt::Hides,
            Stunt::Swells,
        ] {
            entities.spawn((Transform3d::from(place(stunt)), model(stunt, false), stunt));
        }
    }

    pub(super) fn act(
        mut all: Query<'_, (Entity, &mut Transform3d, &mut Model, &Stunt)>,
        tick: Tick,
        mut entities: Entities<'_>,
    ) {
        let count = tick.number().0;
        let every = |ticks: u64| count.is_multiple_of(ticks);
        let phase = Angle::turns(tick.in_scene().num() * 2 / 3);
        let mut here = false;
        for (entity, at, look, stunt) in &mut all {
            let home = place(*stunt);
            here |= *stunt == Stunt::Leaves;
            match stunt {
                Stunt::Turns => at.rotation = Rot3::about_y(phase),
                Stunt::Jumps if every(25) => {
                    let side = if every(50) { num(-1.2) } else { num(1.2) };
                    at.teleport(home + vec3(side, 0, 1));
                }
                Stunt::Creeps => at.position.x += num(0.001),
                Stunt::Changes if every(30) => *look = model(*stunt, every(60)),
                Stunt::Leaves if count % 40 == 20 => {
                    entities.despawn(entity);
                }
                Stunt::Flies => at.position = home + vec3(phase.sin() * 5, 0, phase.cos() * 5),
                Stunt::Halts if count % 40 < 20 => at.position.y = home.y + phase.sin(),
                _ => {}
            }
        }
        if !here && every(40) {
            let stunt = Stunt::Leaves;
            entities.spawn((Transform3d::from(place(stunt)), model(stunt, false), stunt));
        }
    }
}

/// Things that move, jump, change, come and go, before a camera that turns and cuts, under a Sun
/// that jumps and then goes on.
#[cfg(target_os = "macos")]
fn stunts() -> Outcome<Hosted> {
    use rules::Stunt;
    let module = RulesModule::declared(
        module_path!(),
        "crate::game::play::hosted::culling_tests::rules",
        Some("act"),
        None,
        (None, None, "it", None),
    );
    // Two hosts draw alike only while neither gives anything up to a busy graphics chip.
    let look = Look::standard().gives_way(&[]);
    let game = Game::new("Stunts")
        .look(look)
        .add(module)
        .scene(|scene: &mut Scene| {
            scene.ground(Ground::flat().material(Color::GREEN));
            scene.camera(Camera3d::looking_at([0.0, 3.0, 2.0], [0.0, 0.5, -6.0]).fov(55.0));
            scene.on_enter(rules::build);
            scene.rules(rules::act);
            scene.each_frame(
                |all: Query<'_, (Entity, &Stunt)>,
                 mut shown: Shown<'_, Model>,
                 mut camera: Screen<'_, Camera3d>,
                 mut sky: Screen<'_, Sky>,
                 frame: Frame| {
                    let time = frame.in_scene();
                    for (entity, stunt) in &all {
                        match stunt {
                            Stunt::Hides if time % 0.8 > 0.5 => shown.of(entity).hide(),
                            Stunt::Swells => {
                                shown.of(entity).scale(1.0 + 0.5 * (time * 4.0).sin());
                            }
                            _ => {}
                        }
                    }
                    let height = 35.0
                        + if time > 1.0 {
                            15.0 + (time - 1.0) * 2.0
                        } else {
                            0.0
                        };
                    *sky = Sky::clear().sun(height, 215.0);
                    let (turn, away) =
                        ((time * 1.5).sin() * 2.0, if time > 1.5 { 9.0 } else { 0.0 });
                    *camera =
                        Camera3d::looking_at([turn + away, 3.0, 2.0], [turn, 0.5, -6.0]).fov(55.0);
                },
            );
        });
    Ok(Hosted::new(game.test()?, Assets::default(), None)?)
}

/// The same scene twice, picture by picture: with the Sun's maps kept, and with every map drawn
/// whole each time, as the picture after a capture has them.
#[cfg(target_os = "macos")]
#[test]
fn the_suns_kept_maps_show_what_maps_drawn_whole_do() -> Outcome {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let device = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    let open = || -> Outcome<_> {
        let (device, extent) = (&device, [320, 180]);
        let (capabilities, queue) = (&device.capabilities, &device.queue);
        let mut host = Offscreen::new(stunts()?, &device.device, capabilities, queue, extent)?;
        host.enable_capture(1)?;
        Ok(host)
    };
    let (mut kept, mut whole) = (open()?, open()?);
    // Now a picture between two ticks and now one after several.
    for frame in 0..36 {
        let at = Duration::from_millis(47 * frame);
        if frame > 0 {
            whole.host_mut().render_once()?;
        }
        let [kept, whole] = [&mut kept, &mut whole].map(|host| -> Outcome<_> {
            assert!(host.step_at(at)?.submitted);
            Ok(readback(host)?.rgba)
        });
        let (kept, whole) = (kept?, whole?);
        let pairs = kept.as_chunks::<4>().0.iter().zip(whole.as_chunks::<4>().0);
        let far = |(a, b): &(&[u8; 4], &[u8; 4])| (0..3).any(|at| a[at].abs_diff(b[at]) > 8);
        let old = pairs.filter(far).count();
        assert!(
            old <= 10,
            "{old} pixels show an old shadow in picture {frame}"
        );
    }
    Ok(())
}
