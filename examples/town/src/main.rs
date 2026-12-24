//! Walks down one street of the town; `--scene 'Town(still: true)'` stands at its end.

fn main() -> thrum::Result {
    town::game().run()
}
