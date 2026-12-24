// A cloister at dusk: throw sparks to light every lantern.
//
// `rules.rs` is the world and everything that changes it. `screen.rs` is what a player sees and
// hears. The tests at the end of this file play the game with no window.

use thrum::prelude::*;

mod art;
mod rules;
mod screen;

pub fn game() -> Game {
    Game::new("Lamplight")
        .add(rules_module!(crate::rules))
        .scene((rules::cloister, screen::cloister))
        .add(rules::prefabs)
}

#[cfg(test)]
mod tests {
    use thrum::{TestGame, prelude::*};

    use super::{
        game,
        rules::{Evening, HANGING, Walk},
    };

    /// Stand at a place, aim at a point as a player would, a little high, and throw.
    fn throw(game: &mut TestGame, from: Vec3, target: Vec3) -> Result {
        let player = game.character(Player::FIRST)?;
        game.set(player, Transform3d::from(from))?;
        let eye = from + Vec3::UP * num(1.5);
        let away = target - eye;
        let level = vec2(away.x, away.z).length();
        let time = level / 17;
        let drop = time * time * num(4.5) - time * 2;
        let pitch = Angle::of(vec2(level, away.y + drop));
        let yaw = Angle::of(vec2(-away.z, -away.x));
        game.steer(Walk::LOOK, (yaw, pitch));
        game.press(Walk::THROW);
        game.step_for(seconds(1.5))
    }

    #[test]
    fn a_spark_lights_a_lantern_and_the_last_one_ends_the_evening() -> Result {
        let mut game = game().test()?;
        game.step()?;
        // Where a player can stand to reach each one.
        let places = [
            vec3(-5, 0, 1),
            vec3(-5, 0, -7),
            vec3(-8, 0, -3),
            vec3(0, 0, -6),
            vec3(11.4, 1.5, -6.9),
            vec3(9.5, 1.5, -1),
            vec3(2.5, 0, -6),
            vec3(2, 0, 8),
        ];
        for (count, (from, ([x, y, z], _))) in places.into_iter().zip(HANGING).enumerate() {
            throw(&mut game, from, vec3(x, y, z))?;
            assert_eq!(
                game.resource::<Evening>()?.lit,
                count as u32 + 1,
                "lantern {count}"
            );
        }
        assert!(game.resource::<Evening>()?.done.is_some());
        game.screen().advance(seconds(0.02))?;
        assert!(game.screen().has_text("All alight"));
        Ok(())
    }

    #[test]
    fn a_throw_makes_the_lighter_and_the_view_jump() -> Result {
        let mut game = game().test()?;
        game.step()?;
        game.screen().advance(seconds(0.02))?;
        assert_eq!(game.screen().camera3d().direction()[1], 0.0);
        game.press(Walk::THROW);
        game.step()?;
        game.screen().advance(seconds(0.02))?;
        game.screen().advance(seconds(0.03))?;
        assert!(game.screen().camera3d().direction()[1] > 0.005);
        Ok(())
    }

    #[test]
    fn a_walk_goes_where_the_player_looks_and_climbs_the_steps() -> Result {
        let mut game = game().test()?;
        game.step()?;
        let player = game.character(Player::FIRST)?;
        game.set(player, Transform3d::at(9.5, 0, 6))?;
        game.steer(Walk::GO, Stick::UP);
        game.step_for(seconds(1.5))?;
        let at = game.get::<Transform3d>(player)?.position;
        assert!(
            (at.y - num(1.5)).abs() < num(0.05),
            "on the terrace, at {at:?}"
        );
        Ok(())
    }
}
