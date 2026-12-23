//! The lamps of a 3D scene as each picture shows them: where they stand, how bright and how wide
//! they are, what a frame function changes, and which are left out past the scene's limit.
use std::cell::Cell;

use thrum::{LightLook3d, TestGame, prelude::*};

const DT: f64 = 1.0 / 60.0;
const WARM: Color = Color::rgb(1.0, 0.7, 0.4);

#[derive(Component)]
struct Torch;

#[derive(Clone, Copy, Default)]
struct Plan {
    strength: Option<f32>,
    reach: Option<f32>,
    hide: bool,
    tint: Option<Color>,
}

thread_local! {
    /// What the frame function does in the next picture.
    static PLAN: Cell<Plan> = Cell::default();
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "frame parameters are lent by value"
)]
fn dress(
    torches: Query<'_, Entity, With<Torch>>,
    mut lights: Shown<'_, Light3d>,
    mut models: Shown<'_, Model>,
) {
    let plan = PLAN.get();
    for torch in &torches {
        let mut light = lights.of(torch);
        if let Some(strength) = plan.strength {
            light.strength(strength);
        }
        if let Some(reach) = plan.reach {
            light.reach(reach);
        }
        if plan.hide {
            light.hide();
        }
        if let Some(tint) = plan.tint {
            models.of(torch).material(Material::glowing(tint));
        }
    }
}

fn game(build: fn(Entities<'_>), look: Look) -> Result<TestGame> {
    PLAN.set(Plan::default());
    let mut game = Game::new("Lamps")
        .component::<Torch>()
        .max_entities(256)
        .look(look)
        .scene(move |scene: &mut Scene| {
            scene.camera(Camera3d::looking_at([0.0, 1.0, 5.0], [0.0; 3]));
            scene.on_enter(build);
            scene.each_frame(dress);
        })
        .test()?;
    picture(&mut game, Plan::default())?;
    Ok(game)
}

fn picture(game: &mut TestGame, plan: Plan) -> Result {
    PLAN.set(plan);
    game.step()?;
    game.screen().advance(seconds(DT))
}

fn only(game: &mut TestGame) -> LightLook3d {
    let lights = game.screen().lights3d();
    assert_eq!(lights.len(), 1, "{lights:?}");
    lights[0]
}

#[test]
fn a_lamp_shines_from_the_middle_of_its_model_and_a_frame_function_makes_it_waver() -> Result {
    let mut game = game(
        |mut entities| {
            entities.spawn((
                Transform3d::at(1, 2, 3).facing(vec3(0, -1, 0)),
                Light3d::cone(WARM, 9, Angle::degrees(60)).lumens(500),
                Torch,
            ));
        },
        Look::standard(),
    )?;
    let lamp = only(&mut game);
    assert_eq!(lamp.at, [1.0, 2.0, 3.0]);
    assert_eq!((lamp.color, lamp.lumens, lamp.reach), (WARM, 500.0, 9.0));
    let toward = lamp.toward.expect("a cone");
    assert!(toward[1] < -0.999, "{toward:?}");
    assert!((lamp.angle.to_degrees() - 60.0).abs() < 0.01);

    let half = Plan {
        strength: Some(0.5),
        reach: Some(4.0),
        ..Plan::default()
    };
    picture(&mut game, half)?;
    let lamp = only(&mut game);
    assert_eq!((lamp.lumens, lamp.reach), (250.0, 4.0));
    let hidden = Plan {
        hide: true,
        ..Plan::default()
    };
    picture(&mut game, hidden)?;
    assert_eq!(game.screen().lights3d(), []);
    picture(&mut game, Plan::default())?;
    assert_eq!(
        only(&mut game).lumens,
        500.0,
        "a dressing lasts one picture"
    );
    Ok(())
}

#[test]
fn a_glowing_model_and_its_lamp_are_one_thing() -> Result {
    let mut game = game(
        |mut entities| {
            entities.spawn((
                Transform3d::at(0, 0, 0),
                Model::cylinder(0.1, 2)
                    .standing()
                    .material(Material::glowing(WARM)),
                Light3d::glow(6).lumens(300),
                Torch,
            ));
        },
        Look::standard(),
    )?;
    let lamp = only(&mut game);
    assert_eq!(lamp.color, WARM, "the light has its model's colour");
    assert_eq!(lamp.at, [0.0, 1.0, 0.0], "and leaves the model's middle");
    let blue = Plan {
        tint: Some(Color::BLUE),
        ..Plan::default()
    };
    picture(&mut game, blue)?;
    assert_eq!(only(&mut game).color, Color::BLUE);
    // The lamp stays in the list, dark, so that its model goes dark with it.
    let hidden = Plan {
        hide: true,
        ..Plan::default()
    };
    picture(&mut game, hidden)?;
    assert_eq!(only(&mut game).lumens, 0.0);
    Ok(())
}

#[test]
fn a_lamp_that_is_out_takes_no_place_and_keeps_its_model_dark() -> Result {
    let mut game = game(
        |mut entities| {
            let bulb = Model::sphere(0.1).material(Material::glowing(WARM));
            for index in 0..12 {
                let lumens = if index % 4 == 3 { 300 } else { 0 };
                let at = Transform3d::at(0, 0, -index);
                entities.spawn((at, bulb, Light3d::glow(3).lumens(lumens)));
            }
        },
        Look::standard().lamps(4),
    )?;
    let shown = game.screen().lights3d();
    assert_eq!(shown.len(), 12, "each model still learns how bright it is");
    let lit: Vec<bool> = shown.iter().map(|lamp| lamp.lumens > 0.0).collect();
    assert_eq!(lit[..4], [true, true, true, false], "the lit ones first");
    assert!(
        !game
            .screen()
            .diagnostics()
            .iter()
            .any(|line| line.contains("Light3d")),
        "three lit lamps are within a limit of four"
    );
    Ok(())
}

#[test]
fn past_the_limit_the_lamps_nearest_the_camera_stay_and_the_scene_is_named() -> Result {
    let mut game = game(
        |mut entities| {
            for index in 0..12 {
                entities.spawn((Transform3d::at(0, 0, -index), Light3d::point(WARM, 3)));
            }
        },
        Look::standard().lamps(4),
    )?;
    let mut shown: Vec<f32> = game.screen().lights3d().iter().map(|l| l.at[2]).collect();
    shown.sort_by(f32::total_cmp);
    assert_eq!(shown, [-3.0, -2.0, -1.0, 0.0]);
    picture(&mut game, Plan::default())?;
    let screen = game.screen();
    let told: Vec<_> = screen
        .diagnostics()
        .iter()
        .filter(|line| line.contains("Light3d"))
        .collect();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0].contains("8 more lit lamps than the 4") && told[0].contains("Look::lamps"),
        "{told:?}"
    );
    Ok(())
}
