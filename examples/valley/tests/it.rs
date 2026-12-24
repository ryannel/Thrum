//! The valley as its rules find it, with no window.

use thrum::prelude::*;
use valley::rules::{Leaf, Steer, Walker};

#[test]
fn somebody_wades_in_and_swims_while_the_river_brings_its_leaves() -> Result {
    let mut game = valley::game().test()?;
    let walker = game.find::<With<Walker>>()[0];
    let depth = |game: &thrum::TestGame| -> Result<Num> {
        let at = game.get::<Transform3d>(walker)?.position;
        let water = game.level3d().water(at);
        Ok(water.map_or(Num::ZERO, |water| water.height - at.y))
    };
    assert_eq!(depth(&game)?, Num::ZERO, "on the shore");
    // South-east, to the middle of the lake.
    game.player(Player::FIRST).steer(Steer::GO, vec2(0.5, -0.8));
    let mut deepest = Num::ZERO;
    for _ in 0..12 {
        game.step_for(seconds(1))?;
        deepest = deepest.max(depth(&game)?);
    }
    assert!(deepest > num(1.2) && deepest < num(1.45), "{deepest:?}");
    let leaves: Vec<Vec3> = game.run(|leaves: Query<'_, &Transform3d, With<Leaf>>| {
        leaves.iter().map(|at| at.position).collect()
    })?;
    assert!(
        leaves.iter().all(|at| at.z > -115),
        "none is left at the source"
    );
    Ok(())
}

#[test]
fn every_leaf_comes_to_the_lake_and_none_stops_on_a_bank() -> Result {
    let mut game = valley::game().test()?;
    game.step_for(seconds(180))?;
    let short = game.run(|leaves: Query<'_, &Transform3d, With<Leaf>>| {
        leaves.iter().filter(|at| at.position.z < 21).count()
    })?;
    assert_eq!(short, 0);
    Ok(())
}
