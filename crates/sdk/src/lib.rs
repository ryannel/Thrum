#![doc = include_str!("../README.md")]

// Only the compiler knows for certain how this build ends a panic, and an engine that ends one the
// other way does not link.
#[cfg(any(
    all(panic = "abort", thrum_lacks = "abort"),
    all(panic = "unwind", thrum_lacks = "unwind")
))]
compile_error!(env!("THRUM_LACKS"));

// The engine and all it uses come compiled. The build script says where they are.
#[cfg(not(all(panic = "abort", thrum_both)))]
extern crate thrum_engine;
// A game whose panics end it has both kinds in development, because Cargo's tests unwind.
#[cfg(all(panic = "abort", thrum_both))]
extern crate thrum_engine_abort as thrum_engine;

pub use thrum_engine::*;
