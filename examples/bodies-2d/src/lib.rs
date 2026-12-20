//! Recorded-trace reference bodies, through the registered simulation runtime. Two traces:
//! `bodies`, circles and boxes poured into a walled box, pushed by a kinematic paddle a
//! player steers, and struck by a rule's impulses; and `piles`, a pyramid struck by a ball
//! at 500 units a second and a pile of capsules and convex polygons that settles and sleeps.
mod costs;
mod rules;
mod trace;
pub use costs::CostWorld;
pub use rules::{BALL, Bodies, Candidate, PUSHER, Resources, Simulation};
pub use trace::{TraceResult, frames, run_trace};

/// Retained trace for the bodies conformance workload.
pub const RETAINED_BODIES_TRACE: &str = include_str!("../retained/bodies.txt");

/// Retained trace for the piles conformance workload.
pub const RETAINED_PILES_TRACE: &str = include_str!("../retained/piles.txt");
