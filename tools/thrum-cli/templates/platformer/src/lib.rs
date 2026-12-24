// A hero who runs and jumps over the roofs of two levels.

/// The generated sprite, animation and tile catalog.
pub mod art;
pub mod playtests;
pub mod rules;
mod screen;

use thrum::prelude::*;

/// Describe Skylark and its authored levels. A second player joins with Start on another pad.
pub fn game() -> Game {
    Game::new("Skylark")
        .local_players(LocalPlayers::up_to(2))
        .add(rules_module!(crate::rules))
        .settings::<rules::Feel>()
        .content::<rules::LevelDef>("levels")
        .scene((rules::level, screen::level))
        .add(rules::prefabs)
        .playtest(playtests::rooftops)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether the picture's view keeps to the level: inside it across, and centred on it
    /// up and down, where the level is lower than the view.
    fn keeps_to(view: Rect, level: Rect) -> bool {
        let across = view.min.x >= level.min.x - 0.001 && view.max.x <= level.max.x + 0.001;
        let middle = (view.min.y + view.max.y) / 2 - (level.min.y + level.max.y) / 2;
        let up = if view.max.y - view.min.y > level.max.y - level.min.y {
            middle.abs() < 0.001
        } else {
            view.min.y >= level.min.y - 0.001 && view.max.y <= level.max.y + 0.001
        };
        across && up
    }

    #[test]
    fn the_view_keeps_to_the_level_from_one_end_to_the_other() -> Result {
        let mut game = game().test()?;
        game.screen().window(1920.0, 1080.0);
        let level = game.level2d().bounds();
        let hero = game.character(Player::FIRST)?;
        let (mut left, mut right) = (false, false);
        for picture in 0..900 {
            let x = game.get::<Transform2d>(hero)?.position.x;
            left |= x < level.min.x + 0.6;
            right |= x > level.max.x - 1;
            if right {
                break;
            }
            // Walk to the left end, then run right to the far end, jumping the spikes.
            game.screen().key(Key::A, !left);
            game.screen().key(Key::D, left);
            game.screen().key(Key::Space, left && x > 12 && x < 18);
            game.step()?;
            game.screen().advance(seconds(1.0 / 60.0))?;
            let view = game.screen().camera2d().view();
            assert!(
                keeps_to(view, level),
                "picture {picture} shows {view:?} outside {level:?}"
            );
        }
        assert!(
            left && right,
            "the hero reached the left end: {left}, the right end: {right}"
        );
        Ok(())
    }

    #[test]
    fn a_second_player_joins_with_a_pad_and_goes_home_again() -> Result {
        let mut game = game().test()?;
        game.screen().key(Key::D, true);
        game.step_ticks(30)?;
        let pad = game.plug_in_pad();
        for button in [Pad::START, Pad::SOUTH] {
            game.pad(pad).press(button);
            game.step()?;
        }
        let friend = game.players().iter().nth(1).expect("a second player");
        let place = |game: &thrum::TestGame, player| -> Result<Num> {
            Ok(game.get::<Transform2d>(game.character(player)?)?.position.x)
        };
        game.screen().key(Key::D, false);
        let (mine, theirs) = (place(&game, Player::FIRST)?, place(&game, friend)?);
        game.pad(pad).stick(Pad::LEFT_STICK, 1.0, 0.0);
        game.step_ticks(20)?;
        assert_eq!(place(&game, Player::FIRST)?, mine);
        assert!(place(&game, friend)? > theirs + 1);

        game.pad(pad).press(Pad::START);
        game.step()?;
        game.screen().advance(seconds(0.02))?;
        game.step()?;
        game.screen().click("Player 2 goes home")?;
        game.screen().advance(seconds(0.02))?;
        game.screen().key(Key::Escape, true);
        game.step_ticks(3)?;
        assert_eq!(game.players().count(), 1);
        Ok(())
    }
}
