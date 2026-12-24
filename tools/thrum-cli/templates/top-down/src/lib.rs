use thrum::prelude::*;

mod rules;

pub fn game() -> Game {
    Game::new("Crowd")
        .add(rules_module!(crate::rules))
        .scene((rules::arena, screen))
}

fn screen(scene: &mut Scene) {
    scene.background(Color::rgb(0.030, 0.044, 0.071));
    scene.camera(Camera2d::fit(24.0, 17.0));
    scene.each_frame(status);
    // Escape, a pad's menu button or the button on a phone pauses, with the player's options.
    scene.pause_menu(PauseMenu::new());
}

fn status(mut ui: Ui<'_>, frame: Frame, crowd: Res<'_, rules::Crowd>) {
    ui.top_left(|ui| {
        ui.text(format!("Crowd {}", crowd.count));
        ui.bar(f32::from(crowd.count) / 32.0);
        ui.time(frame.in_scene());
    });
}
