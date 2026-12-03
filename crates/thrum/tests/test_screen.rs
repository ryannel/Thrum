use thrum::prelude::*;

#[derive(Command)]
struct Chosen(u32);

#[derive(Resource, Default)]
struct Choice(u32);

#[derive(Params)]
#[params(frame)]
struct Controls<'a> {
    ui: Ui<'a>,
    outbox: Outbox<'a>,
    local: Screen<'a, bool>,
}

fn cards(mut params: Controls<'_>) {
    params.ui.modal("Upgrades", |ui| {
        let options = if *params.local {
            [("B", 2), ("A", 1)]
        } else {
            [("A", 1), ("B", 2)]
        };
        for (key, value) in options {
            if ui.card(key, "Upgrade").key(key).chosen() {
                assert_eq!(params.outbox.send(Chosen(value)), Delivery::Queued);
            }
        }
        let _ = ui.button("Locked").enabled(false).clicked();
    });
}

fn reorder(mut params: Controls<'_>) {
    *params.local = true;
}

fn read(mut commands: Commands<'_, Chosen>, mut choice: ResMut<'_, Choice>) {
    for (_, value) in commands.read() {
        choice.0 = value.0;
    }
}

fn camera(mut camera: Screen<'_, Camera2d>) {
    camera.ease_to(
        Camera2d::fit(24.0, 18.0).centered_on(vec2(8, 0)),
        seconds(1),
    );
}

#[test]
fn frame_params_keyed_activation_and_camera_ease_use_the_screen_clock() -> Result {
    fn tick(tick: Tick) -> TickNumber {
        tick.number()
    }
    let mut game = Game::new("Cards")
        .resource(Choice::default())
        .scene(|scene: &mut Scene| {
            scene.each_frame(cards);
            scene.each_frame(reorder);
            scene.each_frame(camera);
            scene.rules(read);
        })
        .test()?;

    let game_tick = game.run(tick)?;
    let digest = game.digest();
    assert!(game.screen().has_text("Upgrades"));
    assert!(game.screen().has_text("A"));
    assert!(game.screen().has_text("B"));
    for label in ["Missing", "Locked"] {
        let error = game.screen().click(label).unwrap_err().to_string();
        assert!(error.contains(label), "{error}");
    }
    game.screen().advance(seconds(0.0))?;
    game.screen().choose("B")?;
    game.screen().advance(seconds(0.5))?;
    assert_eq!(game.screen().camera2d().centre(), [4.0, 0.0]);
    game.screen().advance(seconds(0.5))?;
    assert_eq!(game.screen().camera2d().centre(), [8.0, 0.0]);
    assert_eq!(game.digest(), digest);
    assert_eq!(game.run(tick)?, game_tick);
    game.step()?;
    assert_ne!(game.run(tick)?, game_tick);
    assert_eq!(game.resource::<Choice>()?.0, 2);
    Ok(())
}

#[test]
fn ui_and_outbox_in_rules_explain_where_they_belong() {
    for kind in ["Ui", "Outbox"] {
        let source = format!(
            "use thrum::prelude::*; fn wrong(_: {kind}) {{}} fn main() {{ Scene::<()>::default().rules(wrong); }}"
        );
        let output = crate::support::check_game(&source);
        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("frame function") && stderr.contains("Scene::each_frame"),
            "{stderr}"
        );
    }
}

#[derive(Resource)]
struct Shop(bool);

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies this frame parameter by value"
)]
fn shop(value: Res<'_, Shop>, mut ui: Ui<'_>, mut out: Outbox<'_>) {
    ui.modal("Shop", |ui| {
        if ui.button(if value.0 { "B" } else { "A" }).clicked() {
            assert_eq!(
                out.send(Chosen(if value.0 { 2 } else { 1 })),
                Delivery::Queued
            );
        }
    });
}

#[test]
fn ordinary_queries_and_clicks_see_current_world_but_a_discard_keeps_the_old_submission() -> Result
{
    fn new() -> Result<thrum::TestGame> {
        Game::new("Shop")
            .resource(Shop(false))
            .resource(Choice::default())
            .scene(|scene: &mut Scene| {
                scene.each_frame(shop);
                scene.rules(read);
            })
            .test()
    }
    let mut direct = new()?;
    direct.screen().click("A")?;
    direct.step()?;
    assert_eq!(direct.resource::<Choice>()?, Choice(1));

    let mut observed = new()?;
    assert!(observed.screen().has_text("Shop"));
    observed.set_resource(Shop(true))?;
    observed.screen().picture(false)?;
    assert!(observed.screen().has_text("A"));
    assert!(!observed.screen().has_text("B"));
    assert!(observed.screen().click("B").is_err());
    observed.screen().advance(seconds(0.1))?;
    assert!(!observed.screen().has_text("A"));
    assert!(observed.screen().has_text("B"));
    observed.screen().click("B")?;
    observed.step()?;
    assert_eq!(observed.resource::<Choice>()?, Choice(2));

    observed.set_resource(Shop(false))?;
    assert!(observed.screen().has_text("A"));
    Ok(())
}

#[derive(LocalActions)]
struct LocalMenu {
    #[bind(Key::Escape)]
    toggle: Button,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies this frame parameter by value"
)]
fn local_menu(mut ui: Ui<'_>, keys: MyInput<'_, LocalMenu>, mut open: Screen<'_, bool>) {
    if keys.toggle.pressed {
        *open = !*open;
    }
    if *open {
        ui.modal("Paused", |ui| {
            if ui.button("Resume").clicked() {
                *open = false;
            }
        })
        .pausing();
    } else {
        ui.text("Playing");
    }
}

#[test]
fn ordinary_queries_and_actions_observe_local_changes_without_a_world_tick() -> Result {
    let mut game = Game::new("Menu")
        .scene(|scene: &mut Scene| scene.each_frame(local_menu))
        .test()?;
    let digest = game.digest();
    let mut screen = game.screen();
    assert!(screen.has_text("Playing"));
    screen.key(Key::Escape, true);
    screen.key(Key::Escape, false);
    assert!(screen.has_text("Paused"));
    screen.click("Resume")?;
    assert!(screen.has_text("Playing"));
    assert!(!screen.has_text("Paused"));

    // A direct click also refreshes controls, not just a preceding text query.
    screen.key(Key::Escape, true);
    screen.key(Key::Escape, false);
    screen.click("Resume")?;
    assert!(screen.has_text("Playing"));
    assert_eq!(game.digest(), digest);
    Ok(())
}
