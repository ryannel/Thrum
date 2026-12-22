//! The river walk as a program that `scripts/paired_timing.py` times in turns with another build.
//! `docs/PAIRED-TIMING.md` describes the exchange it answers.

#[cfg(target_os = "macos")]
mod river;

#[cfg(target_os = "macos")]
fn main() -> std::io::Result<()> {
    river::run()
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("paired_river times drawing on Mac Metal and does nothing here");
}
