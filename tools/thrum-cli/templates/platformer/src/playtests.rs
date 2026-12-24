//! Plays that `thrum playtest` repeats over many seeds, such as
//! `thrum playtest --compare feel.jump_speed=14,16`.

use thrum::{Playtest, prelude::*};

use crate::rules::*;

/// Someone runs for the end and leaps the spikes, now a little early and now a little late.
pub fn rooftops(test: &mut Playtest) {
    test.lasts(seconds(10));
    let mut leap = num(13.0);
    test.bot(move |game, random| {
        let x = place(game)?.x;
        game.steer(Controls::RUN, 1);
        if x < 11 {
            leap = random.between(num(11.0), num(14.5));
        }
        if x > leap && x < 17 {
            game.hold(Controls::JUMP);
        } else {
            game.release(Controls::JUMP);
        }
        Ok(())
    });
    test.goal("cleared", |game| {
        Ok(matches!(game.phase::<Stage>()?, Stage::Cleared))
    });
    test.ends_when(|game| {
        let hero = game.get::<Hero>(game.character(Player::FIRST)?)?;
        Ok(hero.dying != Timer::default())
    });
    test.number("reached", |game| Ok(place(game)?.x))
        .more_is_better();
    test.number("coins", |game| Ok(game.resource::<Run>()?.coins))
        .more_is_better();
    test.count::<Jumped>("jumps");
}

fn place(game: &thrum::TestGame) -> Result<Vec2> {
    Ok(game
        .get::<Transform2d>(game.character(Player::FIRST)?)?
        .position)
}
