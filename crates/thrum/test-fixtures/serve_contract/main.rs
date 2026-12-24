//! The windowless host `thrum serve` runs, for the launch contract's process tests. Run as
//! `sdk-fixture-serve-contract peer`, the same program is a scripted player of its match.

extern crate thrum_engine as thrum;

mod game;

fn main() -> thrum::Result {
    #[cfg(target_os = "macos")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|mode| mode == "peer")
    {
        return thrum::Game::__contract_peer(game::describe, game::probe);
    }
    game::describe().run()
}
