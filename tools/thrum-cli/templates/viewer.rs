//! The game that `thrum view` shows a model in, built so that its own tests run.
#![expect(
    missing_docs,
    unreachable_pub,
    elided_lifetimes_in_paths,
    clippy::pedantic,
    reason = "it is written as a game is, without these lints"
)]

include!("viewer/src/lib.rs");
