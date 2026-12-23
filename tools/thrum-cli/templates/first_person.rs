//! The game `thrum new --template first-person` writes, built so that its own tests run here.
#![expect(
    missing_docs,
    unreachable_pub,
    elided_lifetimes_in_paths,
    clippy::pedantic,
    reason = "a new game starts without these lints"
)]

include!("first-person/src/lib.rs");
