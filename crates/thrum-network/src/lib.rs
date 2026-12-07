//! Bounded first-profile networking and caller-clocked deterministic sessions.

pub mod envelope;
pub mod future_input;
pub mod input_batch;
pub mod session;
pub mod state_ack;
pub mod state_delta;

#[doc(hidden)]
pub const SIMULATION_BUILD: &str = env!("THRUM_SIMULATION_BUILD");
