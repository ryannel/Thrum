//! Starts the sweep scene; `--scene` picks the close view or a cost arm (see the crate's guide).

fn main() -> thrum::Result {
    horde_sweep::game().run()
}
