//! Playing a game many times without a window, and saying what happened.
//!
//! A game's own worker program plays one trial at a time and answers in lines of JSON
//! ([`protocol`]). The [`Runner`] keeps a set of workers busy and settles what each play came to,
//! including a play that panicked, hung or took its program down. [`Report`] turns those plays into
//! spreads, comparisons and the seeds worth watching. The crate holds no game types: the SDK
//! implements the worker, and `thrum playtest` drives the rest.
//!
//! [`explore`] is for a player that nobody wrote: it searches the game by itself.

pub mod explore;
pub mod protocol;
mod report;
mod runner;
mod stats;

pub use report::{Failed, LookAt, Measured, Report, Variant, Verdict, Versus};
pub use runner::{Plays, Printed, Runner, RunnerError};
pub use stats::{Change, Comparison, LEAST_PAIRS, Proportion, Spread, compare};

/// A number as a report shows it: whole when it is whole, three figures of a fraction, and an
/// exponent for one too long to read.
#[must_use]
pub fn told(value: f64) -> String {
    if value.abs() >= 1e9 {
        return format!("{value:.2e}");
    }
    let places = match value.abs() {
        whole if whole.fract() == 0.0 => 0,
        large if large >= 100.0 => 0,
        middling if middling >= 10.0 => 1,
        units if units >= 1.0 => 2,
        _ => 3,
    };
    format!("{value:.places$}")
}
