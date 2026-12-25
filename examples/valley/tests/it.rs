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
fn every_leaf_comes_to_the_lake_and_they_lie_apart_there() -> Result {
    let mut game = valley::game().test()?;
    game.step_for(seconds(150))?;
    let leaves: Vec<Vec3> = game.run(|leaves: Query<'_, &Transform3d, With<Leaf>>| {
        leaves.iter().map(|at| at.position).collect()
    })?;
    assert_eq!(leaves.iter().filter(|at| at.z < 21).count(), 0);
    // A leaf is 16 cm long.
    let lies_on_one = |index: usize| {
        let mut before = leaves[..index].iter();
        before.any(|at| at.distance(leaves[index]) < num(0.09))
    };
    let on_others = (0..leaves.len())
        .filter(|&index| lies_on_one(index))
        .count();
    let reach = |axis: fn(&Vec3) -> Num| {
        let all = || leaves.iter().map(axis);
        all().fold(axis(&leaves[0]), Num::max) - all().fold(axis(&leaves[0]), Num::min)
    };
    let [wide, long] = [reach(|at| at.x), reach(|at| at.z)];
    println!("{on_others} on others, over {wide:?} by {long:?} m");
    assert!(
        on_others < 30 && wide > 5,
        "{on_others} on others, {wide:?}"
    );
    Ok(())
}
