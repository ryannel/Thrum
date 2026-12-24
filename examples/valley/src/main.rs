//! Starts on foot at noon; `--scene` picks another view (see the crate's guide).

#[cfg(feature = "play")]
fn main() -> thrum::Result {
    valley::game().run()
}

#[cfg(not(feature = "play"))]
fn main() {}
