//! The proving ground as a program that `scripts/paired_timing.py` times in turns with another
//! build. `docs/PAIRED-TIMING.md` describes the exchange it answers.

#[cfg(target_os = "macos")]
mod walks;

#[cfg(target_os = "macos")]
fn main() -> std::io::Result<()> {
    walks::run()
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("paired_walks times drawing on Mac Metal and does nothing here");
}
