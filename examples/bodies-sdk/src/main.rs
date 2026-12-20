//! Starts the field and the yard in a window.

#[cfg(feature = "play")]
fn main() -> thrum::Result {
    bodies_sdk::game().run()
}

#[cfg(not(feature = "play"))]
fn main() {}
