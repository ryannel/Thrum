//! The game `thrum new my-game --template 2d` writes, built so that its own tests run.
#![expect(
    missing_docs,
    unreachable_pub,
    reason = "a new game starts without these lints"
)]

include!("2d/src/lib.rs");
