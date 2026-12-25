use std::collections::HashSet;

use super::*;
use crate::{Model, frame::model::Solid};

fn made(model: &Model) -> Made {
    let Solid::Made(made) = model.solid else {
        panic!("{model:?} is a made shape");
    };
    made
}

#[test]
fn a_shape_gets_more_triangles_the_nearer_it_is_seen_and_one_mesh_for_each_distance() {
    let shelf = shelf();
    let cup = made(&Model::cylinder(0.04, 0.09).hollow(0.004));
    let [far, near] = [Near(3), Near(6)].map(|near| surface(cup.0, near).indices.len());
    assert!(near > 2 * far, "{near} {far}");
    let first = shelf.mesh(cup, Near(3), For::Tick);
    assert_eq!(first as usize, Mesh::ALL.len(), "after the scene's own");
    assert_eq!(shelf.mesh(cup, Near(3), For::Tick), first);
    assert_ne!(shelf.mesh(cup, Near(6), For::Tick), first);
    assert!(shelf.take_notice().is_none());
}

fn shelf() -> Shelf {
    Shelf::new(
        MeshRows::new(Mesh::ALL.map(Mesh::build).into()),
        1 << 27,
        &[],
    )
}

fn with_part_of_the_room(part: u32) -> Shelf {
    let meshes = MeshRows::new(Mesh::ALL.map(Mesh::build).into());
    Shelf::with_room(meshes, 1 << 27, ROOM.map(|most| most / part))
}

fn vase(number: u16) -> Made {
    let wide = 0.18 + 0.0001 * f32::from(number % 250);
    let foot = 0.1 + 0.0001 * f32::from(number / 250);
    made(
        &Model::lathe([[foot, 0.0], [wide, 0.25], [0.06, 0.5], [0.1, 0.6]])
            .smooth()
            .hollow(0.01),
    )
}

/// A level of many shapes has each of them, and the next room looks like the first. In a quarter of the room
/// there is place for one of them and not for two.
#[test]
fn a_scene_gives_its_room_to_the_next() {
    const MANY: u16 = 60;
    let shelf = with_part_of_the_room(4);
    for room in 0..3 {
        shelf.begin(room);
        shelf.lay_level();
        let first = u16::try_from(room).unwrap() * MANY;
        let own: HashSet<_> = (first..first + MANY)
            .map(|number| shelf.mesh(vase(number), Near::LEVEL, For::Level))
            .collect();
        assert_eq!(own.len(), usize::from(MANY), "room {room}");
        assert!(!own.contains(&(Mesh::Cuboid as u32)), "room {room}");
        assert_eq!(shelf.eased(), 0);
    }
    assert!(shelf.take_notice().is_none());
}

#[test]
fn what_a_tick_or_the_level_shows_keeps_its_mesh_and_too_many_are_plainer_and_said_once() {
    let shelf = shelf();
    let mut notices = 0;
    let mut drawn = Vec::new();
    for tick in 0..12 {
        shelf.begin(0);
        if tick == 0 {
            shelf.lay_level();
        }
        let level = (tick == 0).then(|| shelf.mesh(vase(999), Near::LEVEL, For::Level));
        drawn = (0..450)
            .map(|number| shelf.mesh(vase(number), Near(2), For::Tick))
            .collect();
        if let Some(level) = level {
            assert!(!drawn.contains(&level), "the level still shows it");
        }
        notices += u32::from(shelf.take_notice().is_some());
    }
    let own: HashSet<_> = drawn.iter().collect();
    assert_eq!(own.len(), PLACES, "the level's, and one place for the rest");
    assert_eq!(
        drawn
            .iter()
            .filter(|mesh| **mesh == Mesh::Tube as u32)
            .count(),
        450 - PLACES + 1
    );
    assert_eq!(
        (notices, shelf.eased()),
        (1, 0),
        "plainer ones need no fewer places"
    );
}

/// Shapes that are too fine to fit together all come, plainer: in a level at once, elsewhere within a few ticks.
#[test]
fn a_scene_of_too_much_detail_is_drawn_plainer() {
    let points = |many: u16| (0..many).map(|at| [f32::from(at % 2), f32::from(at) * 0.3, 0.0]);
    let coil = |number: usize| {
        let thick = f32::from(u16::try_from(number).unwrap());
        made(&Model::pipe(points(24), 0.6 + 0.0001 * thick).smooth())
    };
    for by in [For::Tick, For::Level] {
        let shelf = with_part_of_the_room(32);
        let mut last = 0;
        let corners = {
            let mut held = shelf.held.borrow_mut();
            let near = Shelf::light_enough(&mut held, coil(0), Near(6), by);
            held.corners(coil(0), Near(near))
        };
        let many = ROOM[0] as usize / 32 / corners * 5 / 4;
        for tick in 0..8 {
            shelf.begin(0);
            loop {
                let eased = shelf.eased();
                shelf.lay_level();
                let own: HashSet<_> = (0..many)
                    .map(|number| shelf.mesh(coil(number), Near(6), by))
                    .collect();
                last = own.len();
                if by == For::Tick || shelf.eased() == eased {
                    break;
                }
            }
            assert!(by == For::Tick || last == many, "tick {tick}: {last}");
        }
        assert_eq!(last, many);
        assert!(shelf.eased() > 0);
        assert!(shelf.take_notice().is_some());
    }
}

#[test]
fn a_shape_with_nothing_to_draw_takes_no_place_and_says_nothing() {
    let shelf = shelf();
    for model in [
        Model::pipe([[0, 0, 0]], 0.1),
        Model::pipe([[1, 2, 3]; 4], 0.1),
        Model::lathe([[0.5, 0.0]]).size(1, 1, 1),
    ] {
        shelf.mesh(made(&model), Near::LEVEL, For::Level);
        let drawn = super::super::solids::parts(&model, crate::Pose3d::default(), [1.0; 3]);
        assert_eq!(drawn.count(), 0, "{model:?}");
    }
    assert!(shelf.held.borrow().places.is_empty());
    assert!(shelf.take_notice().is_none());
}

#[test]
fn a_shape_that_goes_to_and_fro_keeps_its_mesh() {
    let view = |far: f32| {
        Some(View {
            eye: [0.0, 0.0, far],
            rotation: glam::Quat::IDENTITY,
            fov: 60.0,
            near: 0.1,
            bend: 0.0,
        })
    };
    let from = |was: Near, far: f32| was.seen(view(far), [0.0; 3], 0.0);
    let first = from(Near(1), 5.0);
    let turned = (50..200).map(|far| 0.1 * f64::from(far));
    #[expect(clippy::cast_possible_truncation, reason = "a few metres")]
    let turned = turned
        .map(|far| far as f32)
        .find(|far| from(first, *far) != first);
    let turned = turned.expect("another mesh from farther off");
    assert_ne!(
        from(Near(1), turned - 0.1),
        first,
        "it was kept for a while"
    );
    assert_eq!(from(from(first, turned), turned - 0.1), from(first, turned));
}

#[test]
fn a_mesh_fills_its_metre_and_its_rows_stretch_gives_true_normals() {
    for model in [
        Model::ring(0.5, 0.1),
        Model::cuboid(3, 1, 0.2).rounded(0.05),
        Model::stairs(1, 0.6, 0.9, 3),
    ] {
        let shape = made(&model).0;
        let size = Vec3::from_array(shape.size().f32());
        let mesh = surface(shape, Near::LEVEL);
        assert_eq!(
            super::super::meshes::tests::open_edges(&mesh),
            0,
            "{model:?}"
        );
        for corner in &mesh.vertices {
            let at = Vec3::from_array(corner.position);
            assert!(at.abs().max_element() < 0.501, "{model:?} {at}");
            // As the inverse of the row's stretch turns it.
            let normal = Vec3::from_array(corner.normal) / size;
            assert!((normal.length() - 1.0).abs() < 1e-2, "{model:?} {normal}");
        }
    }
}

/// The pictures of a game, one after another, at sixteen milliseconds each.
#[cfg(target_os = "macos")]
fn pictures(
    game: crate::Game,
    extent: [u32; 2],
    count: u64,
    mut see: impl FnMut(u64, &[[u8; 4]]),
) -> Result<(), Box<dyn std::error::Error>> {
    use super::super::{Hosted, sprite_looks_tests::readback};

    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let recipe = thrum_render::capabilities::DeviceRecipe::default();
    let device = pollster::block_on(recipe.open(&instance, None))?;
    let hosted = Hosted::new(game.test()?, super::super::Assets::default(), None)?;
    let (gpu, capabilities) = (&device.device, &device.capabilities);
    let mut host =
        thrum_app::offscreen::Offscreen::new(hosted, gpu, capabilities, &device.queue, extent)?;
    host.enable_capture(1)?;
    for frame in 0..count {
        let at = std::time::Duration::from_millis(16 * frame);
        assert!(host.step_at(at)?.submitted, "picture {frame}");
        see(frame, readback(&mut host)?.rgba.as_chunks::<4>().0);
    }
    Ok(())
}

/// Every picture of a scene has all of its shapes, from its first one on, and so has the next room.
#[cfg(target_os = "macos")]
#[test]
fn a_scene_opens_with_every_made_shape() -> Result<(), Box<dyn std::error::Error>> {
    use crate::{Camera3d, Color, Game, LevelMut3d, Look, Material, Scene, Scenes, Tick, vec3};

    const ROWS: u16 = 6;
    const COLUMNS: u16 = 10;
    let camera = Camera3d::looking_at([0.0, 8.0, 0.01], [0.0; 3]).fov(40.0);
    let room = move |first: u16| {
        move |mut level: LevelMut3d<'_>| {
            for number in 0..ROWS * COLUMNS {
                let wide = 0.18 + 0.0001 * f32::from(first + number);
                let vase =
                    Model::lathe([[0.1, 0.0], [wide, 0.25], [0.12, 0.5], [0.15, 0.6]]).smooth();
                let at =
                    [number % COLUMNS, number / COLUMNS].map(|at| Num::from(i32::from(at)) / 2);
                let white = Material::glowing(Color::WHITE);
                let at = vec3(at[0] - Num::ratio(9, 4), 0, at[1] - Num::ratio(5, 4));
                level.place(vase.standing().material(white), at);
            }
        }
    };
    let game = Game::new("Rooms")
        .look(Look::plain().gives_way(&[]))
        .scene(move |scene: &mut Scene| {
            scene.camera(camera);
            scene.on_enter(room(0));
            scene.rules(|tick: Tick, mut scenes: Scenes<'_>| {
                if tick.in_scene() >= crate::seconds(0.1) {
                    scenes.go_to(Second);
                }
            });
        })
        .scene(move |scene: &mut Scene<Second>| {
            scene.camera(camera);
            scene.on_enter(room(100));
        });
    let mut fewest = usize::MAX;
    pictures(game, [160, 90], 16, |frame, pixels| {
        // Where the top of each vase is, 7.4 m under the camera.
        let metre = 45.0 / (7.4 * 20.0_f32.to_radians().tan());
        let seen = (0..ROWS * COLUMNS)
            .filter(|number| {
                let [x, z] = [number % COLUMNS, number / COLUMNS].map(f32::from);
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a pixel"
                )]
                let [x, y] = [
                    80.0 + (x / 2.0 - 2.25) * metre,
                    45.0 + (z / 2.0 - 1.25) * metre,
                ]
                .map(|at| at as usize);
                pixels[y * 160 + x][1] > 200
            })
            .count();
        assert_eq!(seen, usize::from(ROWS * COLUMNS), "picture {frame}");
        fewest = fewest.min(seen);
    })?;
    assert_eq!(fewest, usize::from(ROWS * COLUMNS));
    Ok(())
}

/// Hollow things and a rag cast the Sun's shadow of their outline, as solid ones do.
#[cfg(target_os = "macos")]
#[test]
fn a_thin_wall_casts_the_shadow_of_what_it_goes_round() -> Result<(), Box<dyn std::error::Error>> {
    use crate::{Camera3d, Color, Game, Ground, LevelMut3d, Look, Scene, Sky, vec3};

    let vase = Model::lathe([[0.05, 0.0], [0.1, 0.12], [0.03, 0.25], [0.05, 0.3]]).smooth();
    let bucket = Model::cylinder(0.12, 0.25).tapered(1.3);
    let over = [
        [0.0, -0.3, 0.05],
        [0.0, 0.0, 0.03],
        [0.0, 0.0, -0.03],
        [0.0, -0.4, -0.06],
    ];
    let shapes = [
        bucket,
        bucket.hollow(0.004),
        vase,
        vase.hollow(0.006),
        Model::band(over, 0.3, 0.004),
    ];
    let game = Game::new("Shadows")
        .look(Look::plain().gives_way(&[]))
        .scene(move |scene: &mut Scene| {
            scene.sky(Sky::clear().sun(40.0, 180.0));
            scene.ground(Ground::flat().material(Color::GREY));
            scene.camera(Camera3d::looking_at([0.0, 4.0, 0.01], [0.0; 3]).fov(45.0));
            scene.on_enter(move |mut level: LevelMut3d<'_>| {
                for (place, shape) in (-2_i32..).zip(shapes) {
                    let at = vec3(Num::from(4 * place) / 5, 0, 0);
                    level.place(shape.standing().material(Color::WHITE), at);
                }
            });
        });
    let mut dark = [0; 5];
    pictures(game, [240, 134], 6, |_, pixels| {
        // The ground in front, where nothing stands.
        let ground = u32::from(pixels[120 * 240 + 120][1]);
        dark = [0; 5];
        for (at, pixel) in pixels.iter().enumerate() {
            let [x, y] = [at % 240, at / 240];
            // Beside the things themselves, whose insides are dark too.
            if y.abs_diff(67) > 8 && u32::from(pixel[1]) * 2 < ground {
                dark[(x.saturating_sub(39) / 32).min(4)] += 1;
            }
        }
    })?;
    let [bucket, hollow_bucket, vase, hollow_vase, rag] = dark;
    assert!(bucket > 20 && vase > 10 && rag > 20, "{dark:?}");
    assert!(hollow_bucket * 10 > bucket * 8, "{dark:?}");
    // The sun shines in at its mouth.
    assert!(hollow_vase * 3 > vase * 2, "{dark:?}");
    Ok(())
}

#[cfg(target_os = "macos")]
#[derive(crate::Scene)]
struct Second;
