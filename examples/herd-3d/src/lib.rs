//! The reference herd and flock, and the reference crowd: a herd keeps together over a hill and a
//! flock wheels above a ridge; two herds of ground bodies walk through each other and pass a
//! gap in a line of walls without touching. Each is a registered rule package stepped from a
//! recorded trace.
mod bank;
mod bank_trace;
mod crowd;
mod crowd_trace;
mod level;
mod rules;
mod trace;
mod visit;
mod visit_trace;

pub use bank::{BIRDS, CADENCE, DEER, EVENTS, FLOCK_OPTIONS, HERD_OPTIONS, STAY, names};
pub use bank_trace::{BANK_TICKS, BankResult, run_bank};
pub use crowd_trace::{CROWD_TICKS, CrowdResult, run_crowd};
pub use trace::{FLOCK, HERD, SPREAD, TICKS, TraceResult, run};
pub use visit::{
    GUARD_SLOT, VISIT_ACTIVITIES, VISIT_CHARACTERS, VISIT_DEER, VISIT_DEER_OPTIONS,
    VISIT_GUARD_OPTIONS, format_visit_why, visit_names, visit_routine_names,
};
pub use visit_trace::{VISIT_TICKS, VisitResult, run_visit};
