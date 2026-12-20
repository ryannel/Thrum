//! Starts the night street; `--scene` picks the close view or a cost arm (see the crate's guide).

fn main() -> thrum::Result {
    night_street::game().run()
}
