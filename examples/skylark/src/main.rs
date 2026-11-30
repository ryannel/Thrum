//! Starts the same Skylark game used by its windowless tests.

fn main() -> thrum::Result {
    skylark::game().run()
}
