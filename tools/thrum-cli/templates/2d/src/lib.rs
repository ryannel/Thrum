// A small ship game, steered with A and D or the arrow keys.

mod art;
mod rules;

use thrum::prelude::*;

pub fn game() -> Game {
    Game::new("Starboard")
        .add(rules_module!(crate::rules))
        .scene(play)
}

fn play(scene: &mut Scene) {
    scene.background(Color::NIGHT);
    scene.camera(Camera2d::exactly(24.0, 18.0));
    scene.players().spawn(rules::ship).control(rules::steer);
    // Escape, a pad's menu button or the button on a phone pauses, with the player's options.
    scene.pause_menu(PauseMenu::new());
}
