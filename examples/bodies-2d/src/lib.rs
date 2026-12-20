//! Recorded-trace reference bodies, through the registered simulation runtime: circles
//! and boxes poured into a walled box, pushed by a kinematic paddle a player steers, and
//! struck by a rule's impulses.
mod rules;
mod trace;
pub use rules::{BALL, Bodies, Candidate, PUSHER, Resources, Simulation};
pub use trace::{TraceResult, frames, run_trace};

/// Retained trace for the bodies conformance workload.
pub const RETAINED_BODIES_TRACE: &str = include_str!("../retained/bodies.txt");
