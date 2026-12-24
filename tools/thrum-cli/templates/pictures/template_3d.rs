//! The game `thrum new my-game --template 3d` writes.
#![expect(
    missing_docs,
    unreachable_pub,
    elided_lifetimes_in_paths,
    clippy::pedantic,
    reason = "a new game starts without these lints"
)]

include!("../3d/src/lib.rs");
include!("play.rs");

fn main() -> Result {
    play(game())
}
