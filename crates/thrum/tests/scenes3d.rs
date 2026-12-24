//! A 3D scene's looks, camera and light behave as a 2D scene's do, picture by picture.
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU32, Ordering},
};

use thrum::{RulesModule, TestGame, prelude::*};

const DT: f64 = 0.1;

#[derive(Actions)]
struct Walk {
    #[bind(Mouse::look_x())]
    look: Heading,
}

#[derive(Component)]
struct Runner;

#[derive(Resource, Default)]
struct Plan {
    ticks: u32,
    teleport_at: u32,
}

mod rules {
    use super::*;

    pub(super) fn hero() -> impl Spawn {
        (
            Transform3d::at(5, 0, 0),
            Runner,
            Model::capsule(0.3, 1.8).standing(),
        )
    }

    pub(super) fn steer(_: &Walk) {}

    pub(super) fn room(mut level: LevelMut3d<'_>) {
        for (at, size) in [
            (vec3(0, 2, -4), vec3(8, 4, 0.5)),
            (vec3(4, 2, 0), vec3(0.5, 4, 8)),
            // A doorway beside a post, and a roof low over one corner.
            (vec3(-4, 2, 1.5), vec3(0.5, 4, 5)),
            (vec3(2, 2.2, -2), vec3(4, 0.4, 4)),
        ] {
            level.add(Model::cuboid(size.x, size.y, size.z), at, WALL);
        }
        level.add(Model::cylinder(0.3, 4), vec3(0, 2, 2), WALL);
        // Solid and not drawn: a camera goes through it.
        level.add_box(vec3(0, 2, 6), vec3(8, 4, 0.5), WALL);
    }

    pub(super) fn run(
        mut plan: ResMut<'_, Plan>,
        mut runners: Query<'_, &mut Transform3d, With<Runner>>,
    ) {
        plan.ticks += 1;
        for at in &mut runners {
            if plan.ticks == plan.teleport_at {
                at.teleport(vec3(-40, 2, 7));
            } else {
                at.position.x += num(0.5);
            }
        }
    }
}

fn declared() -> RulesModule {
    RulesModule::declared(
        module_path!(),
        "crate::scenes3d::rules",
        Some("run"),
        None,
        (None, None, "it", None),
    )
}

fn followed(camera: &Camera3d, teleport_at: u32) -> Result<TestGame> {
    course(camera, teleport_at).test()
}

fn course(camera: &Camera3d, teleport_at: u32) -> Game {
    let camera = *camera;
    Game::new("Follow")
        .add(declared())
        .tick_rate(10)
        .resource(Plan {
            ticks: 0,
            teleport_at,
        })
        .scene(move |scene: &mut Scene| {
            scene.camera(camera);
            scene.players().spawn(rules::hero).control(rules::steer);
            scene.rules(rules::run);
        })
}

fn close(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3)
}

/// How far the camera stands from where `offset` puts it beside the hero's drawn pose.
fn off(game: &mut TestGame, offset: [f32; 3]) -> [f32; 3] {
    let hero = game.character(Player::FIRST).expect("a hero");
    let screen = game.screen();
    let at = screen.model_pose(hero).expect("a drawn hero").position;
    let eye = screen.camera3d().eye();
    std::array::from_fn(|axis| eye[axis] - at[axis] - offset[axis])
}

#[test]
fn a_camera_is_on_the_drawn_pose_between_ticks_and_its_first_picture_does_not_ease() -> Result {
    let offset = [0.0, 3.0, 8.0];
    for damping in [0.0, 0.3] {
        let [x, y, z] = offset;
        let camera = Camera3d::following_my_character()
            .offset(x, y, z)
            .damping(seconds(damping));
        let mut game = followed(&camera, 0)?;
        game.step()?;
        game.screen().advance(seconds(DT))?;
        assert!(close(off(&mut game, offset), [0.0; 3]), "damping {damping}");
        game.step()?;
        game.screen().advance(seconds(DT / 4.0))?;
        let behind = off(&mut game, offset);
        assert_eq!(close(behind, [0.0; 3]), damping == 0.0, "{behind:?}");
    }
    Ok(())
}

#[test]
fn a_teleport_moves_the_view_at_once() -> Result {
    let offset = [0.0, 3.0, 8.0];
    let camera = Camera3d::following_my_character()
        .offset(0.0, 3.0, 8.0)
        .damping(seconds(0.5));
    let mut game = followed(&camera, 4)?;
    for _ in 0..4 {
        game.step()?;
        game.screen().advance(seconds(DT / 2.0))?;
    }
    let away = off(&mut game, offset);
    assert!(
        close(away, [0.0; 3]),
        "{away:?} {:?}",
        game.screen().camera3d().eye()
    );
    assert!(close(game.screen().camera3d().eye(), [-40.0, 5.0, 15.0]));
    Ok(())
}

#[test]
fn the_view_turns_in_the_picture_that_reads_the_look() -> Result {
    let mut game = followed(&Camera3d::eyes_of_my_character().look(Walk::LOOK), 0)?;
    game.step()?;
    game.screen().pointer_captured(true);
    game.screen().advance(seconds(DT / 2.0))?;
    let before = game.screen().camera3d().direction();
    game.screen().move_pointer(100.0, 0.0);
    // No tick runs between the turn and the picture.
    game.screen().advance(seconds(0.001))?;
    let after = game.screen().camera3d().direction();
    assert!(after[0] > before[0] + 0.05, "{before:?} then {after:?}");
    Ok(())
}

#[test]
fn a_look_first_spawned_late_shows_in_the_next_picture() -> Result {
    let mut game = Game::new("Late")
        .tick_rate(10)
        .scene(|scene: &mut Scene| {
            scene.camera(Camera3d::default());
        })
        .test()?;
    for _ in 0..100 {
        game.step()?;
    }
    game.screen().picture(true)?;
    let gold = Material::metal(Color::GOLD).roughness(0.2);
    let ring = game.spawn((Transform3d::at(1, 2, 3), Model::cone(1, 2).material(gold)))?;
    game.step()?;
    game.screen().picture(true)?;
    let screen = game.screen();
    assert_eq!(screen.model_look(ring).expect("a look").material, gold);
    assert_eq!(
        screen.model_pose(ring).expect("a pose").position,
        [1.0, 2.0, 3.0]
    );
    Ok(())
}

#[test]
fn a_screen_changes_a_model_for_one_picture_and_never_the_world() -> Result {
    let shown = Arc::new(AtomicU32::new(0));
    let which = Arc::clone(&shown);
    let mut game = Game::new("Dress")
        .tick_rate(10)
        .scene(move |scene: &mut Scene| {
            scene.camera(Camera3d::default());
            let which = Arc::clone(&which);
            scene.each_frame(
                move |all: Query<'_, Entity, With<Model>>, mut shown: Shown<'_, Model>| {
                    for entity in &all {
                        let mut model = shown.of(entity);
                        match which.load(Ordering::Relaxed) {
                            0 => {}
                            1 => {
                                model.offset([0.0, 1.0, 0.0]);
                                model.scale(2.0);
                                model.turn_y(std::f32::consts::FRAC_PI_2);
                                model.material(Material::glowing(Color::RED));
                            }
                            _ => {
                                model.hide();
                            }
                        }
                    }
                },
            );
        })
        .test()?;
    let model = Model::cuboid(1, 1, 1).material(Color::BLUE);
    let entity = game.spawn((Transform3d::at(3, 0, 0), model))?;
    game.step()?;
    let look = |game: &mut TestGame, which: u32| -> Result<_> {
        shown.store(which, Ordering::Relaxed);
        game.screen().picture(true)?;
        let screen = game.screen();
        let look = screen.model_look(entity).expect("a look");
        Ok((look, screen.model_pose(entity)))
    };
    let (plain, pose) = look(&mut game, 0)?;
    assert_eq!(plain.material, Material::matte(Color::BLUE));
    let still = pose.expect("a drawn model");
    assert_eq!(still.position, [3.0, 0.0, 0.0]);

    let (dressed, pose) = look(&mut game, 1)?;
    assert_eq!(dressed.material, Material::glowing(Color::RED));
    assert_eq!(dressed.scale, [2.0; 3]);
    let moved = pose.expect("a drawn model");
    assert_eq!(moved.position, [3.0, 1.0, 0.0]);
    assert_ne!(moved.rotation, still.rotation);

    let (hidden, pose) = look(&mut game, 2)?;
    assert!(hidden.hidden && pose.is_none());

    let (again, pose) = look(&mut game, 0)?;
    assert_eq!(again, plain);
    let pose = pose.expect("a drawn model");
    assert_eq!(
        (pose.position, pose.rotation),
        (still.position, still.rotation)
    );
    assert_eq!(game.get::<Transform3d>(entity)?.position, vec3(3, 0, 0));
    Ok(())
}

#[test]
fn the_sky_and_the_camera_change_from_a_frame_function() -> Result {
    fn dusk(mut sky: Screen<'_, Sky>, mut camera: Screen<'_, Camera3d>) {
        sky.sun_height = 4.0;
        camera.fov = 30.0;
    }
    let mut game = Game::new("Dusk")
        .scene(|scene: &mut Scene| {
            scene.sky(Sky::clear().sun(40.0, 90.0));
            scene.ground(Ground::flat());
            scene.camera(Camera3d::looking_at([0.0, 2.0, 6.0], [0.0, 0.0, 0.0]).fov(60.0));
            scene.each_frame(dusk);
        })
        .test()?;
    game.screen().picture(true)?;
    assert!((game.screen().camera3d().fov - 30.0).abs() < 1e-6);
    Ok(())
}

#[test]
fn a_game_with_a_flat_and_a_deep_scene_is_refused_with_what_to_do() {
    let refused = Game::new("Mixed")
        .scene(|scene: &mut Scene| {
            scene.camera(Camera2d::fit_height(10.0));
        })
        .scene(|scene: &mut Scene<Deep>| {
            scene.camera(Camera3d::default());
        })
        .test();
    let Err(error) = refused else {
        panic!("a mixed game started");
    };
    let said = error.to_string();
    assert!(
        said.contains("T0215") && said.contains("Camera3d"),
        "{said}"
    );
}

#[derive(Scene, Default)]
struct Deep;

#[test]
fn a_scene_with_only_an_interface_works_in_a_3d_game() -> Result {
    let mut game = Game::new("Menu first")
        .scene(|scene: &mut Scene| {
            scene.each_frame(|mut ui: Ui<'_>| {
                ui.center(|ui| {
                    ui.text("Play");
                });
            });
        })
        .scene(|scene: &mut Scene<Deep>| {
            scene.camera(Camera3d::default());
        })
        .test()?;
    game.screen().picture(true)?;
    assert!(game.screen().has_text("Play"));
    Ok(())
}

#[cfg(all(feature = "dev", feature = "ui"))]
#[test]
fn a_trace_tells_where_the_camera_and_each_model_were_seen() -> Result {
    let camera = Camera3d::following_my_character().offset(0.0, 3.0, 8.0);
    let mut game = followed(&camera, 0)?;
    game.start_recording()?;
    game.step_ticks(12)?;
    let run = game.finish_recording().expect("a recording");
    let report = course(&camera, 0).trace_input(run, 10, None, [640, 360])?;
    let report: serde_json::Value = serde_json::from_str(&report).expect("a JSON trace");
    let changes = report["screen"]["changes"].as_array().expect("changes");
    let change = |path: &str| {
        let found = changes.iter().find(|change| {
            change["path"]
                .as_str()
                .is_some_and(|at| at.starts_with(path))
        });
        &found.expect("a change in every tick")["after"]
    };
    assert_eq!(change("camera")["eye"], serde_json::json!([10.0, 3.0, 8.0]));
    let hero = change("model/");
    assert_eq!(hero["position"], serde_json::json!([10.0, 0.0, 0.0]));
    assert_eq!(hero["rotation"]["turn"], 0.0);
    // The camera looks at its foot, so the figure stands on the middle of the picture.
    let bounds = hero["bounds"].as_array().expect("a box on the screen");
    let edge = |index: usize| bounds[index].as_f64().expect("a number");
    assert!((edge(0) + edge(2) / 2.0 - 320.0).abs() < 1.0, "{bounds:?}");
    assert!(edge(1) < 180.0 && edge(1) + edge(3) > 179.0, "{bounds:?}");
    Ok(())
}

const WALL: Layer = Layer::new("wall");

/// A character that stands in the room, seen from behind at 5 m.
fn in_the_room(at: Vec3, pitch: f32) -> Result<TestGame> {
    let camera = Camera3d::orbiting_my_character()
        .look(Walk::LOOK)
        .pitch(pitch)
        .damping(seconds(0.1));
    let mut game = Game::new("Room")
        .add(declared())
        .component::<Runner>()
        .resource(Plan::default())
        .scene(move |scene: &mut Scene| {
            scene.camera(camera);
            scene.ground(Ground::flat().on(WALL));
            scene.on_enter(rules::room);
            scene.players().spawn(rules::hero).control(rules::steer);
        })
        .test()?;
    game.step()?;
    let hero = game.character(Player::FIRST)?;
    let mut placed = Transform3d::ORIGIN;
    placed.teleport(at);
    game.set(hero, placed)?;
    Ok(game)
}

/// How far the camera stands from the head of a character at `at`, one picture later.
fn away(game: &mut TestGame, at: Vec3) -> Result<f32> {
    game.screen().advance(seconds(1.0 / 60.0))?;
    let [x, y, z] = game.screen().camera3d().eye();
    let eye = vec3(x, y, z);
    // No less than the near plane's corners need.
    let touched = game
        .level3d()
        .touching(eye, &Collider3d::sphere(0.13))
        .any();
    assert!(!touched && y > 0.13, "seen from {eye:?}");
    Ok((eye - at - Vec3::UP * num(1.6)).length().f32())
}

#[test]
fn an_orbiting_camera_stays_out_of_the_walls_and_the_ground() -> Result {
    for (at, pitch) in [
        (vec3(0, 0, 0), -15.0),
        (vec3(3, 0, -3), 0.0),
        (vec3(-3, 0, -3), 40.0),
        (vec3(0.8, 0, 2), 60.0),
    ] {
        let mut game = in_the_room(at, pitch)?;
        let (mut nearest, mut furthest) = (f32::MAX, 0.0_f32);
        for step in 0..120 {
            game.steer(Walk::LOOK, Angle::degrees(step * 3));
            game.step()?;
            let away = away(&mut game, at)?;
            (nearest, furthest) = (nearest.min(away), furthest.max(away));
        }
        assert!(nearest < 3.5, "{at:?}: something was behind it, {nearest}");
        assert!(
            furthest > nearest + 1.0,
            "{at:?}: and then was not, {furthest}"
        );
    }
    Ok(())
}

#[test]
fn an_orbiting_camera_goes_gently_back_when_its_way_is_clear() -> Result {
    let at = vec3(0, 0, 0);
    let mut game = in_the_room(at, 0.0)?;
    let mut last = away(&mut game, at)?;
    assert!(last < 2.0, "the post is behind it: {last}");
    game.run(|mut level: LevelMut3d<'_>| level.clear())?;
    for _ in 0..90 {
        game.step()?;
        let next = away(&mut game, at)?;
        assert!(next >= last && next - last < 0.25, "{last} then {next}");
        last = next;
    }
    assert!(last > 4.9, "{last}");
    Ok(())
}

/// Where the camera and the middle of a character's body are, one picture later.
fn seen(game: &mut TestGame) -> Result<(Vec3, Vec3)> {
    game.step()?;
    game.screen().advance(seconds(1.0 / 60.0))?;
    let [x, y, z] = game.screen().camera3d().eye();
    let hero = game.character(Player::FIRST)?;
    let middle = game.get::<Transform3d>(hero)?.position + Vec3::UP * num(0.6);
    Ok((vec3(x, y, z), middle))
}

/// A character 1.2 m high under a roof, seen from this far above its feet.
fn under_a_roof(roof: f32, height: f32) -> Result<TestGame> {
    let camera = Camera3d::orbiting_my_character()
        .look(Walk::LOOK)
        .height(height);
    let hero = || {
        (
            Transform3d::ORIGIN,
            Collider3d::capsule(0.3, 1.2).standing(),
        )
    };
    let mut game = Game::new("Tunnel")
        .scene(move |scene: &mut Scene| {
            scene.camera(camera);
            scene.ground(Ground::flat().on(WALL));
            scene.on_enter(move |mut level: LevelMut3d<'_>| {
                let slab = Model::cuboid(9, 3, 9);
                level.add(slab, vec3(0, num(roof) + num(1.5), 0), WALL);
            });
            scene.players().spawn(hero).control(|_: &Walk| {});
        })
        .test()?;
    game.step()?;
    Ok(game)
}

#[test]
fn an_orbiting_camera_under_a_low_roof_stays_out_of_it_and_out_of_the_character() -> Result {
    for (roof, height) in [(1.3, 1.6), (1.3, 1.15), (1.3, 0.0), (2.3, 2.2), (9.0, 0.0)] {
        let mut game = under_a_roof(roof, height)?;
        for turn in 0..24 {
            game.steer(Walk::LOOK, Angle::degrees(turn * 15));
            let (eye, middle) = seen(&mut game)?;
            assert!(
                eye.y > num(0.19) && eye.y < num(roof - 0.19),
                "in the roof at {roof} or the ground, from {height}: {eye:?}"
            );
            let away = eye.distance(middle).f32();
            assert!(away > 1.0, "{away} m from it, under {roof} from {height}");
        }
    }
    Ok(())
}

#[test]
fn an_orbiting_camera_keeps_the_character_in_view_through_a_jump_under_a_roof() -> Result {
    let mut game = under_a_roof(2.3, 1.6)?;
    let hero = game.character(Player::FIRST)?;
    let (mut last, _) = seen(&mut game)?;
    for tick in 0..90 {
        // Up to the roof and down again in half a second.
        let up = (tick as f32 / 30.0 * std::f32::consts::PI).sin().max(0.0);
        game.set(hero, Transform3d::at(0, up, 0))?;
        let (eye, middle) = seen(&mut game)?;
        let away = eye.distance(middle).f32();
        assert!(
            eye.y < num(2.11) && away > 1.0,
            "tick {tick}: {away} m, {eye:?}"
        );
        let moved = eye.distance(last).f32();
        assert!(moved < 0.3, "tick {tick}: the camera jumped {moved} m");
        last = eye;
    }
    let (eye, middle) = seen(&mut game)?;
    assert!(eye.distance(middle) > 2, "and it goes back: {eye:?}");
    Ok(())
}

/// A ledge up to the hero's middle hides its legs from behind until the camera comes nearer, which
/// it does gently, and it stands back again when the hero walks on.
#[test]
fn an_orbiting_camera_comes_over_a_ledge_to_show_the_legs() -> Result {
    for pitch in [-6.0, -8.0] {
        let camera = Camera3d::orbiting_my_character().pitch(pitch);
        let hero = || {
            (
                Transform3d::ORIGIN,
                Collider3d::capsule(0.3, 1.8).standing(),
            )
        };
        let mut game = Game::new("Ledge")
            .scene(move |scene: &mut Scene| {
                scene.camera(camera);
                scene.ground(Ground::flat().on(WALL));
                scene.on_enter(|mut level: LevelMut3d<'_>| {
                    level.add(Model::cuboid(9, 1.5, 0.4), vec3(0, 0.75, 2.4), WALL);
                });
                scene.players().spawn(hero).control(|_: &Walk| {});
            })
            .test()?;
        game.step()?;
        let hero = game.character(Player::FIRST)?;
        let away = |game: &mut TestGame, x: f32| -> Result<(f32, bool)> {
            game.set(hero, Transform3d::at(x, 0, 0))?;
            game.step()?;
            game.screen().advance(seconds(1.0 / 60.0))?;
            let [ex, ey, ez] = game.screen().camera3d().eye();
            let shins = vec3(x, 0.36, 0);
            let eye = vec3(ex, ey, ez);
            let sight = game.level3d().ray(shins, eye);
            let away = (eye - vec3(x, 1.6, 0)).length().f32();
            Ok((away, sight.on(WALL).first_hit().is_none()))
        };
        // It runs up from beside the ledge.
        let (mut last, _) = away(&mut game, 6.0)?;
        assert!(last > 4.5, "{last}");
        for picture in 0..180 {
            let (now, sees) = away(&mut game, 0.0)?;
            assert!((now - last).abs() < 0.1, "{last} then {now}");
            assert!(sees || picture < 150, "from {now} at {pitch}");
            last = now;
        }
        assert!(last > 2.4 && last < 4.5, "{last}");
        for _ in 0..240 {
            last = away(&mut game, 9.0)?.0;
        }
        assert!(last > 4.9, "{last}");
    }
    Ok(())
}

/// A sweep stops anywhere within its tolerance of the roof, and the camera must not show it.
#[test]
fn an_orbiting_camera_is_steady_under_a_level_roof() -> Result {
    for roof in [1.3, 1.6, 1.9, 2.0, 2.1, 2.3] {
        let mut game = under_a_roof(roof, 1.6)?;
        let hero = game.character(Player::FIRST)?;
        seen(&mut game)?;
        let mut last: Option<Vec3> = None;
        for tick in 0..120 {
            let along = (tick as f32 / 60.0).mul_add(1.0, -1.0);
            game.set(hero, Transform3d::at(along, 0, along * 0.3))?;
            let (eye, middle) = seen(&mut game)?;
            let off = eye - middle;
            let moved = last.map_or(0.0, |last| off.distance(last).f32());
            assert!(moved < 0.01, "under {roof} it moved {moved} m at {along}");
            last = Some(off);
        }
    }
    Ok(())
}

#[test]
fn a_part_moves_and_grows_with_its_parent_on_the_screen() -> Result {
    /// How far the picture stretches it.
    #[derive(Component)]
    struct Figure(Vec3);

    #[expect(
        clippy::needless_pass_by_value,
        reason = "a frame function takes its parameters by value"
    )]
    fn bow(figures: Query<'_, (Entity, &Figure)>, mut shown: Shown<'_, Model>) {
        for (figure, Figure(scale)) in &figures {
            let [x, y, z] = scale.f32();
            shown.of(figure).offset([0.0, 1.0, 0.0]);
            shown.of(figure).scale_xyz(x, y, z);
        }
    }

    let hat_of = |scale: Vec3, leaning: Transform3d| -> Result<([f32; 3], [f32; 3])> {
        let mut game = Game::new("Figure")
            .component::<Figure>()
            .scene(|scene: &mut Scene| {
                scene.camera(Camera3d::default());
                scene.each_frame(bow);
            })
            .test()?;
        let body = Model::capsule(0.3, 1.8).standing();
        // It faces -x, so what is ahead of it is there too.
        let facing = Transform3d::at(4, 0, 2).turned_y(Angle::degrees(90));
        let figure = game.spawn((facing, body, Figure(scale)))?;
        let hat = game.run(move |mut entities: Entities<'_>| {
            let hat = entities.spawn((Transform3d::ORIGIN, Model::cone(0.4, 0.5)));
            entities.attach(hat).to(figure).keep_local(leaning);
            hat
        })?;
        game.step()?;
        game.screen().advance(seconds(0.02))?;
        let screen = game.screen();
        let pose = screen.model_pose(hat).expect("a hat");
        Ok((pose.position, screen.model_look(hat).expect("a hat").scale))
    };

    let ahead = Transform3d::at(0, 2, -1);
    let (at, size) = hat_of(vec3(2, 2, 2), ahead)?;
    assert!(close(at, [2.0, 5.0, 2.0]), "{at:?}");
    assert!(close(size, [2.0; 3]), "{size:?}");

    // Squashed, a part gets shorter as its parent does, on whichever of its sides is upright.
    let (at, size) = hat_of(vec3(1, 0.5, 1), ahead)?;
    assert!(close(at, [3.0, 2.0, 2.0]), "{at:?}");
    assert!(close(size, [1.0, 0.5, 1.0]), "{size:?}");
    let lying = ahead.facing(Vec3::UP);
    let (_, size) = hat_of(vec3(1, 0.5, 1), lying)?;
    assert!(close(size, [1.0, 1.0, 0.5]), "{size:?}");
    Ok(())
}

/// Between ticks a part goes round with its parent, and a camera that follows it, a frame
/// function's `Pose3d` and the picture agree on where it is.
#[test]
fn a_part_a_camera_and_a_frame_function_agree_between_ticks() -> Result {
    #[derive(Component)]
    struct Wheel;

    #[derive(Component)]
    struct Valve;

    fn turn(mut wheels: Query<'_, &mut Transform3d, With<Wheel>>) {
        for at in &mut wheels {
            at.position.x += num(1.0);
            at.rotation = at.rotation * Rot3::about_y(Angle::degrees(90));
        }
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "a frame function takes its parameters by value"
    )]
    fn follow(valves: Query<'_, Entity, With<Valve>>, mut camera: Screen<'_, Camera3d>) {
        for valve in &valves {
            camera.follow(valve);
        }
    }

    let seen = Arc::new(Mutex::new([0.0; 3]));
    let kept = Arc::clone(&seen);
    let see = move |valves: Query<'_, &Pose3d, With<Valve>>| {
        for valve in &valves {
            *kept.lock().expect("a pose") = valve.position;
        }
    };

    let mut game = Game::new("Wheel")
        .component::<Wheel>()
        .component::<Valve>()
        .tick_rate(10)
        .scene(|scene: &mut Scene| {
            scene.camera(Camera3d::following_my_character().offset(0.0, 0.0, 6.0));
            scene.rules(turn);
            scene.each_frame((follow, see));
        })
        .test()?;
    let wheel = game.spawn((Transform3d::ORIGIN, Model::sphere(1), Wheel))?;
    let valve = game.run(move |mut entities: Entities<'_>| {
        let valve = entities.spawn((Transform3d::ORIGIN, Model::sphere(0.1), Valve));
        let out = Transform3d::at(2, 0, 0);
        entities.attach(valve).to(wheel).keep_local(out);
        valve
    })?;
    game.step_ticks(2)?;
    for _ in 0..4 {
        game.screen().advance(seconds(0.025))?;
        let screen = game.screen();
        let shown = screen.model_pose(valve).expect("a valve").position;
        let [x, _, z] = screen.model_pose(wheel).expect("a wheel").position;
        let eye = screen.camera3d().eye();
        assert!(
            close(eye, [shown[0], shown[1], shown[2] + 6.0]),
            "{eye:?} from {shown:?}"
        );
        let seen = *seen.lock().expect("a pose");
        assert!(close(seen, shown), "{seen:?}, not {shown:?}");
        // It stays two metres from the hub all the way round, wherever the hub is drawn.
        let out = (shown[0] - x).hypot(shown[2] - z);
        assert!((out - 2.0).abs() < 1e-3, "{out} m from the hub");
    }
    Ok(())
}

const FOX: ModelAsset = ModelAsset::new("fox", [-1.0, 1.0, 0.0], [1.0, 2.0, 4.0]);
const IDLE: ModelClip = ModelClip::new("fox", "Idle", 2.0);
const RUN: ModelClip = ModelClip::new("fox", "Run", 0.5);

/// What the fox's picture plays, and how far into it.
fn plays(game: &mut TestGame, fox: Entity, dt: f64) -> Result<Option<(ModelClip, f32)>> {
    game.screen().advance(seconds(dt))?;
    let clip = game.screen().model_look(fox).expect("a fox").clip;
    Ok(clip.map(|(clip, at)| (clip, (at * 1_000.0).round() / 1_000.0)))
}

#[test]
fn a_rule_and_then_a_screen_choose_the_clip_of_a_model() -> Result {
    let waves = Arc::new(AtomicU32::new(0));
    let asked = Arc::clone(&waves);
    let mut game = Game::new("Fox")
        .tick_rate(10)
        .scene(move |scene: &mut Scene| {
            let asked = Arc::clone(&asked);
            scene.camera(Camera3d::default());
            scene.each_frame(
                move |foxes: Query<'_, Entity, With<Model>>, mut shown: Shown<'_, Model>| {
                    for fox in &foxes {
                        if asked.load(Ordering::Relaxed) == 1 {
                            shown.of(fox).play(RUN.speed(0.5));
                        }
                    }
                },
            );
            scene.rules(|mut foxes: Query<'_, &mut Model>, tick: Tick| {
                for fox in &mut foxes {
                    if tick.seconds() >= seconds(0.5) {
                        fox.play(IDLE, tick);
                    }
                }
            });
        })
        .test()?;
    let fox = game.spawn((Transform3d::ORIGIN, Model::new(FOX)))?;
    game.step()?;
    assert_eq!(plays(&mut game, fox, DT)?, None, "a model stands still");
    for _ in 0..4 {
        game.step()?;
    }
    // On the way to the tick where it starts, a clip shows its first pose and not its last.
    assert_eq!(plays(&mut game, fox, DT / 2.0)?, Some((IDLE, 0.0)));
    game.step()?;
    assert_eq!(plays(&mut game, fox, DT)?, Some((IDLE, 0.1)));
    game.step()?;
    assert_eq!(plays(&mut game, fox, DT / 2.0)?, Some((IDLE, 0.15)));
    waves.store(1, Ordering::Relaxed);
    assert_eq!(plays(&mut game, fox, 0.0)?, Some((RUN, 0.0)));
    assert_eq!(plays(&mut game, fox, 0.04)?, Some((RUN, 0.02)));
    waves.store(0, Ordering::Relaxed);
    let after = plays(&mut game, fox, 0.0)?.expect("the world's clip");
    assert_eq!(after.0, IDLE);
    Ok(())
}

#[test]
fn a_view_from_the_eyes_hides_the_body_it_belongs_to() -> Result {
    fn body() -> impl Spawn {
        (Transform3d::ORIGIN, Model::capsule(0.3, 1.8))
    }

    fn no_own_body(mut shown: Shown<'_, Model>, me: Me) {
        if let Some(me) = me.character() {
            shown.of(me).hide();
        }
    }

    /// Runs after `no_own_body`, in the written order.
    fn wave(mut shown: Shown<'_, Model>, me: Me) {
        if let Some(me) = me.character() {
            shown.of(me).scale(2.0);
        }
    }

    let mut game = Game::new("Eyes")
        .scene(|scene: &mut Scene| {
            scene.camera(Camera3d::eyes_of_my_character().height(1.7));
            scene.players().spawn(body);
            scene.each_frame((no_own_body, (wave, || {})));
        })
        .test()?;
    game.step()?;
    game.screen().advance(seconds(0.02))?;
    let me = game.character(Player::FIRST)?;
    let look = game.screen().model_look(me).expect("a body");
    assert!(
        look.hidden && look.scale.map(f32::to_bits) == [2.0_f32.to_bits(); 3],
        "{look:?}"
    );
    Ok(())
}

#[test]
fn a_model_from_a_file_is_measured_as_it_is_drawn() {
    let own = Model::new(FOX);
    assert_eq!(FOX.size(), vec3(2, 1, 4));
    assert_eq!(
        own.collider(),
        Collider3d::cuboid(2, 1, 4).offset(0, 1.5, 2)
    );
    assert_eq!(
        own.height(3).collider(),
        Collider3d::cuboid(6, 3, 12).offset(0, 4.5, 6)
    );
    assert_eq!(
        own.standing().size(1, 1, 1).collider(),
        Collider3d::cuboid(1, 1, 1).standing()
    );
    assert_eq!(
        Model::sphere(2).standing().collider(),
        Collider3d::sphere(2).standing()
    );
}
