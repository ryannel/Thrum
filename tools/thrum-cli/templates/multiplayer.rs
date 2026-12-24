//! The game `thrum new my-game --template multiplayer` writes, built so that its own tests run.
#![expect(
    missing_docs,
    unreachable_pub,
    dead_code,
    clippy::pedantic,
    reason = "a new game starts without these lints"
)]

include!("multiplayer/src/lib.rs");
