//! Starts the yard in a window.

#[cfg(feature = "play")]
fn main() -> thrum::Result {
    bodies3d_sdk::game().run()
}

#[cfg(not(feature = "play"))]
fn main() {}
