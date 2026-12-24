// An island to climb: gather the embers, then light the beacon at the top.
//
// `rules.rs` is the world and everything that changes it. `screen.rs` is what a player sees and
// hears. `playtests.rs` is a player for `thrum playtest`, which plays the climb over and over with
// no window. The tests at the end of this file do so once.

mod art;
mod playtests;
mod rules;
mod screen;

use thrum::prelude::*;

pub fn game() -> Game {
    Game::new("Beacon")
        .add(rules_module!(crate::rules))
        .settings::<rules::Feel>()
        .scene((rules::island, screen::island))
        .add(rules::prefabs)
        .playtest(playtests::climb)
}

#[cfg(test)]
mod tests {
    use thrum::TestGame;

    use super::{
        game,
        rules::{BEACON, Climb, EMBERS, Hero, Walk},
    };
    use thrum::prelude::*;

    /// Walk to a place with a jump wherever the way is blocked or drops off, as a player would.
    fn go(game: &mut TestGame, x: f32, z: f32) -> Result {
        let hero = game.character(Player::FIRST)?;
        for _ in 0..600 {
            let at = game.get::<Transform3d>(hero)?.position;
            let way = vec3(num(x) - at.x, 0, num(z) - at.z);
            if way.length() < num(0.3) {
                break;
            }
            // Looking north, a push up walks north.
            let push = way.normalized_or_zero();
            game.steer(Walk::LOOK, (Angle::ZERO, Angle::ZERO));
            game.steer(Walk::GO, vec2(push.x, -push.z));
            let ahead = at + push * num(0.9);
            let ground = game.level3d().ground_height(ahead.x, ahead.z);
            let step = ground.map_or(num(-9.0), |ground| ground - at.y);
            if step > num(0.35) || step < num(-0.35) {
                game.press(Walk::JUMP);
            }
            game.step()?;
        }
        game.steer(Walk::GO, Stick::ZERO);
        game.step_for(seconds(0.3))
    }

    #[test]
    fn the_island_can_be_climbed_and_the_beacon_lit() -> Result {
        let mut game = game().test()?;
        go(&mut game, 0.0, 4.0)?;
        for [x, _, z] in EMBERS {
            go(&mut game, x, z)?;
        }
        assert_eq!(game.resource::<Climb>()?.embers, EMBERS.len() as u32);
        go(&mut game, BEACON.x.f32(), BEACON.z.f32() + 1.5)?;
        assert!(game.resource::<Climb>()?.lit.is_some());
        game.screen().advance(seconds(0.02))?;
        assert!(game.screen().has_text("Beacon lit"));
        Ok(())
    }

    #[test]
    fn the_sea_gives_the_hero_back() -> Result {
        let mut game = game().test()?;
        game.step()?;
        let hero = game.character(Player::FIRST)?;
        let start = game.get::<Hero>(hero)?.safe;
        game.steer(Walk::GO, Stick::RIGHT);
        game.step_until(seconds(5), |game| {
            Ok(game.get::<Transform3d>(hero)?.position.y < num(0.3))
        })?;
        game.steer(Walk::GO, Stick::ZERO);
        game.step_for(seconds(2))?;
        assert_eq!(game.get::<Transform3d>(hero)?.position.x, start.x);
        Ok(())
    }
}
