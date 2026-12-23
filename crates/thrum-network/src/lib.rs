//! Bounded first-profile networking and caller-clocked deterministic sessions.

pub mod envelope;
pub mod future_input;
pub mod input_batch;
pub mod session;

#[doc(hidden)]
pub const SIMULATION_BUILD: &str = env!("THRUM_SIMULATION_BUILD");
