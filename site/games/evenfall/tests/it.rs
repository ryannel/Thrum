use evenfall::rules::{Evening, LANTERNS, Walk};
use thrum::prelude::*;

/// Walks round the lake as a player would, from lantern to lantern, and lights every one.
#[test]
fn a_walk_round_the_lake_lights_it() -> Result {
    let mut game = evenfall::game().test()?;
    game.step()?;
    let walker = game.character(Player::FIRST)?;
    for (count, (x, z)) in LANTERNS.into_iter().enumerate() {
        for _ in 0..2_400 {
            if game.resource::<Evening>()?.lit > count as u32 {
                break;
            }
            let at = game.get::<Transform3d>(walker)?.position;
            let way = vec3(x - at.x, 0, z - at.z).normalized_or_zero();
            game.steer(Walk::LOOK, (Angle::ZERO, Angle::ZERO));
            game.steer(Walk::GO, vec2(way.x, -way.z));
            game.step()?;
        }
        assert_eq!(game.resource::<Evening>()?.lit, count as u32 + 1, "lantern {count} at {x}, {z}");
    }
    assert!(game.resource::<Evening>()?.done.is_some());
    Ok(())
}
