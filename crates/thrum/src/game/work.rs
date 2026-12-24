//! What a test game says about the work it has done, where a time would say how busy the machine is.

use super::TestGame;

impl TestGame {
    #[doc(hidden)]
    /// Count the slots of the world that this game has looked at one by one: to list the living, to
    /// match a query's rows, to find where a collider stands and to take a digest. A tick in which
    /// little changed looks at little, however many entities there are and however much room.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Still").max_entities(16_000).scene(|_: &mut Scene| {}).test().unwrap();
    /// game.step_ticks(2).unwrap();
    /// let before = game.slots_looked_at();
    /// game.step().unwrap();
    /// assert_eq!(game.slots_looked_at(), before);
    /// ```
    pub fn slots_looked_at(&self) -> u64 {
        self.runtime.looked()
    }
}
