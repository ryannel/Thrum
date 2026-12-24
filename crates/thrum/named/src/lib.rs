//! The engine as `thrum`, which is what every game calls it.
//!
//! A game depends on [the `thrum` package](../../../sdk/README.md), which names the engine's crate the same
//! way and brings it compiled. The engine's own tests and doc examples read as a game's code does, and take
//! the name from here.

pub use thrum_engine::*;
