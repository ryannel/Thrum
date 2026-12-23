//! The game `thrum new --template 3d` writes, built where it lies so that its own tests run here.
#![expect(
    missing_docs,
    unreachable_pub,
    elided_lifetimes_in_paths,
    clippy::pedantic,
    reason = "a new game starts without these lints"
)]

include!("3d/src/lib.rs");
