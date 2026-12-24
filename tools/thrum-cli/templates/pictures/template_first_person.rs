//! The game `thrum new my-game --template first-person` writes.
#![expect(
    missing_docs,
    unreachable_pub,
    elided_lifetimes_in_paths,
    clippy::pedantic,
    reason = "a new game starts without these lints"
)]

include!("../first-person/src/lib.rs");
include!("play.rs");

fn main() -> Result {
    play(game())
}
