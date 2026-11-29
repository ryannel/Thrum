//! A recorded walk through 3D collision, stepped by the registered runtime.
mod level;
mod rules;
mod trace;
mod witness;

pub use trace::{TraceResult, run};
