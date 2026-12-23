//! The `3d` template of `thrum new`, built where it lies so that its own tests run here.
#![expect(
    missing_docs,
    unreachable_pub,
    elided_lifetimes_in_paths,
    clippy::needless_pass_by_value,
    reason = "a new game starts without these lints"
)]

include!("../../../tools/thrum-cli/templates/3d/src/lib.rs");
