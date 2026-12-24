// A floor, a Sun, a camera and one ball that falls. Build your game from here.
//
// `rules.rs` is the world and everything that changes it. This file is what a player sees.
// `thrum docs bodies` says what a body can do, and `thrum docs scenes3d` what a scene can show.

mod rules;

use rules::GROUND;
use thrum::prelude::*;

pub fn game() -> Game {
    Game::new("Empty")
        .add(rules_module!(crate::rules))
        .scene((rules::world, screen))
}

fn screen(scene: &mut Scene) {
    scene.sky(Sky::clear().sun(35.0, 130.0));
    scene.ground(Ground::flat().on(GROUND).material(Color::hex(0x8a9a5b)));
    scene.camera(Camera3d::looking_at([0.0, 4.0, 9.0], [0.0, 1.0, 0.0]));
    // Escape, a pad's menu button or the button on a phone pauses, with the player's options.
    scene.pause_menu(PauseMenu::new());
}

#[cfg(test)]
mod tests {
    use super::game;
    use thrum::prelude::*;

    #[test]
    fn the_ball_comes_to_rest_on_the_floor() -> Result {
        let mut game = game().test()?;
        game.step_for(seconds(5))?;
        let ball = game.find::<With<Body3d>>()[0];
        let height = game.get::<Transform3d>(ball)?.position.y;
        assert!((height - num(0.5)).abs() < num(0.05), "{height:?}");
        Ok(())
    }
}
