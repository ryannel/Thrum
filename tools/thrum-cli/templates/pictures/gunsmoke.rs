//! Gunsmoke's room and track.

use thrum::{Game, Result};

include!("play.rs");

fn main() -> Result {
    play(gunsmoke::game())
}
