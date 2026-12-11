//! The reference herd and flock, and the reference crowd: a herd keeps together over a hill and a
//! flock wheels above a ridge; two herds of ground bodies walk through each other and pass a
//! gap in a line of walls without touching. Each is a registered rule package stepped from a
//! recorded trace.
mod crowd;
mod crowd_trace;
mod level;
mod rules;
mod trace;

pub use crowd_trace::{CROWD_TICKS, CrowdResult, run_crowd};
pub use trace::{FLOCK, HERD, SPREAD, TICKS, TraceResult, run};
