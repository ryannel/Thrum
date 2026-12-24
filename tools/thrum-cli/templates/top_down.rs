//! The game `thrum new my-game --template top-down` writes, built so that its own tests run.
#![expect(
    missing_docs,
    clippy::pedantic,
    reason = "a new game starts without these lints"
)]

include!("top-down/src/lib.rs");
