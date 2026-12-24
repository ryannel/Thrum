//! Starts the square in a window, seen from above or, with `--scene Street`, by somebody who stands in it.

#[cfg(feature = "play")]
fn main() -> thrum::Result {
    walkers3d_sdk::game().run()
}

#[cfg(not(feature = "play"))]
fn main() {}
