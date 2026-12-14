//! The reference trek: walkers of two nav agents cross the strip over nav
//! tiles built on demand round them, through a gate that closes and opens,
//! stepped by the registered runtime from a recorded trace that rewinds and
//! replays with corrected orders.

mod rules;
mod state;
mod trace;

pub use rules::{
    ALLOWANCE, Frames, GOALS, INTEREST_RADIUS, Observations, Order, agents, goal, start,
};
pub use state::{HeldPath, TrekState, WALKERS, Walker};
pub use trace::{
    REWINDS, StoreCounts, TICKS, TickRecord, TraceResult, WINDOW, Witnesses, frames,
    predicted_ticks, run, run_with_store,
};
