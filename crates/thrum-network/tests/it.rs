//! The package's integration tests, one module a file, built into one program. Declare a new test file here.

pub mod support;

mod ahead;
mod authority_failure;
mod commands;
mod envelope;
mod error_types;
mod future_input;
mod input_batch;
mod match_life;
mod negotiation;
mod playout_position;
mod reliable_delivery;
mod results;
mod roster;
mod untrusted;
