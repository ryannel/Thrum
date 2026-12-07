//! An internal part of [Thrum](https://github.com/ryannel/Thrum), not a standalone API.
//!
//! Shared simulation identities, a fixed-step clock and the active V1 simulation.

mod clock;
pub mod ids;
pub mod profile;
pub mod sim;
pub use clock::{ClockConfig, ClockError, ClockReport, ClockSample, ClockState, TickClock};
pub use ids::{ActorId, Handle, Origin, PeerId, StableId, WorldEpoch};

#[doc(hidden)]
pub const SIMULATION_BUILD: &str = env!("THRUM_SIMULATION_BUILD");
