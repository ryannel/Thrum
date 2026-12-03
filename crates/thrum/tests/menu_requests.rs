use thrum::{TestGame, prelude::*};

#[derive(Scene, Default)]
struct Menu;

#[derive(Scene)]
struct Play(u32);

#[derive(Resource)]
struct Room(u32);

fn menu(mut ui: Ui<'_>, mut request: Request<'_>) {
    ui.modal("Pause", |ui| {
        if ui.button("Enter room").clicked() {
            request.scene(Play(17));
        }
    })
    .pausing();
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies these frame and rule parameters by value"
)]
fn show(mut ui: Ui<'_>, value: Res<'_, Play>, pause: Pause<'_>) {
    assert!(!pause.is_on(), "the scene request released the pause");
    ui.text(format!("Room {}", value.0));
}

fn game(accepts: bool) -> Result<TestGame> {
    Game::new("Menu request")
        .scene(move |scene: &mut Scene<Menu>| {
            if accepts {
                scene.accepts::<Play>();
            }
            scene.resource(Room(4));
            scene.each_frame(menu);
        })
        .scene(|scene: &mut Scene<Play>| scene.each_frame(show))
        .test()
}

#[test]
fn the_admitting_tick_enters_the_scene_with_the_values_and_leaves_the_pause() -> Result {
    let mut game = game(true)?;
    game.screen().picture(true)?;
    game.step()?;
    game.screen().click("Enter room")?;
    assert!(game.in_scene::<Menu>());
    game.step()?;
    assert_eq!(game.scene::<Play>()?.0, 17);
    game.screen().picture(true)?;
    assert!(game.screen().has_text("Room 17"));
    Ok(())
}

#[test]
fn a_refused_request_names_the_acceptance_and_keeps_the_world() -> Result {
    let mut game = game(false)?;
    game.screen().picture(true)?;
    game.step()?;
    let digest = game.digest();
    game.screen().click("Enter room")?;
    let error = game.step().unwrap_err().to_string();
    for phrase in ["Play", "scene.accepts::<Target>()", "does not accept"] {
        assert!(error.contains(phrase), "{error}");
    }
    assert!(game.in_scene::<Menu>());
    assert_eq!(game.resource::<Room>()?.0, 4);
    assert_eq!(game.digest(), digest);
    Ok(())
}
