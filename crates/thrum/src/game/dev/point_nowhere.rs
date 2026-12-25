//! Questions about a picture, asked of a game that draws none.

use super::Reply;
use crate::{Error, Result, TestGame, dev::Pointed};

#[expect(
    clippy::unused_self,
    reason = "the calls are those that a game with a picture answers"
)]
impl TestGame {
    pub(super) fn ask_pixel(&mut self, _: u64, _: &Pointed) -> Result<Reply> {
        Err(Error::invalid("pixel", "this game draws no picture"))
    }

    pub(super) fn watch_pointing(&mut self, _: u64) -> Result<Reply> {
        Err(Error::invalid("pointing", "this game draws no picture"))
    }

    pub(super) fn unwatch_pointing(&mut self, _: u64) {}
}
