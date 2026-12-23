//! A 3D scene's looks, camera and light behave as a 2D scene's do, picture by picture.
use std::sync::{
    Arc,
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
