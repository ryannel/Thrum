//! The reference herd and flock: a herd keeps together over a hill and a flock wheels above a
//! ridge, as a registered rule package stepped from a recorded trace.
mod level;
mod rules;
mod trace;

pub use trace::{FLOCK, HERD, SPREAD, TICKS, TraceResult, run};
