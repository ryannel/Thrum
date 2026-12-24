//! The game `thrum new my-game --template stealth` writes, built so that its own tests run.
#![expect(
    missing_docs,
    unreachable_pub,
    elided_lifetimes_in_paths,
    clippy::pedantic,
    reason = "a new game starts without these lints"
)]

include!("stealth/src/lib.rs");
