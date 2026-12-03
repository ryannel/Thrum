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
    game.screen().picture(true)?;
    assert!(game.screen().has_text("A"));
    assert!(game.screen().has_text("B"));
    for label in ["Missing", "Locked"] {
        let error = game.screen().click(label).unwrap_err().to_string();
        assert!(error.contains(label), "{error}");
    }
    game.screen().picture(true)?;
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
