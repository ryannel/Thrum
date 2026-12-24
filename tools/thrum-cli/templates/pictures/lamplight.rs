//! Lamplight's yard, street and room.

use thrum::{Game, Result};

include!("play.rs");

fn main() -> Result {
    play(lamplight::game())
}
