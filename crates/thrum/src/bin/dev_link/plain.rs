//! Windowless fixture without the dev feature.

mod fixture;

fn main() -> thrum::Result {
    fixture::run(|_| Ok(false), |_| {})
}
