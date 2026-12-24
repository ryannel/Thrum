//! The town holds what its page says.

use thrum::prelude::*;
use town::rules::{ON_A_LOT, Town};

#[test]
fn the_town_holds_five_thousand_solids_and_two_hundred_lit_lamps() -> Result {
    let mut game = town::game().test_in(Town::default())?;
    game.step()?;
    assert_eq!(game.find::<With<Model>>().len(), 200 * ON_A_LOT);
    assert_eq!(game.find::<With<Light3d>>().len(), 200);
    Ok(())
}
