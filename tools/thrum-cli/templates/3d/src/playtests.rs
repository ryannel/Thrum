//! Plays that `thrum playtest` repeats over many seeds, such as
//! `thrum playtest --compare feel.jump=7,8`.

use thrum::{Playtest, prelude::*};

use crate::rules::{BEACON, Climb, EMBERS, Walk};

/// Someone gathers the embers in order and lights the beacon, jumping now early and now late.
pub fn climb(test: &mut Playtest) {
    test.lasts(seconds(40));
    let mut reach = num(0.9);
    test.bot(move |game, random| {
        let hero = game.character(Player::FIRST)?;
        let at = game.get::<Transform3d>(hero)?.position;
        let next = EMBERS.get(game.resource::<Climb>()?.embers as usize);
        let goal = next.map_or(BEACON, |&[x, y, z]| vec3(x, y, z));
        let way = vec3(goal.x - at.x, 0, goal.z - at.z).normalized_or_zero();
        // Looking north, a push up walks north.
        game.steer(Walk::LOOK, (Angle::ZERO, Angle::ZERO));
        game.steer(Walk::GO, vec2(way.x, -way.z));
        if random.chance(num(0.1)) {
            reach = random.between(num(0.5), num(1.1));
        }
        let ahead = at + way * reach;
        let ground = game.level3d().ground_height(ahead.x, ahead.z);
        let step = ground.map_or(num(-9.0), |ground| ground - at.y);
        if step.abs() > num(0.35) {
            game.press(Walk::JUMP);
        }
        Ok(())
    });
    test.goal("lit", |game| Ok(game.resource::<Climb>()?.lit.is_some()));
    test.number("embers", |game| Ok(game.resource::<Climb>()?.embers))
        .more_is_better();
    test.times("splashes", |game| {
        let hero = game.character(Player::FIRST)?;
        Ok(game.get::<Transform3d>(hero)?.position.y < 0)
    })
    .less_is_better();
}
