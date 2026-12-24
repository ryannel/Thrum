//! Windowless fixture with the dev feature and the tool's launch address.

extern crate thrum_engine as thrum;

mod fixture;

fn main() -> thrum::Result {
    match std::env::args().nth(1).as_deref() {
        Some("--retain-inputs") => return retained(false),
        Some("--retain-reload") => return retained(true),
        _ => {}
    }
    fixture::run(
        |game| {
            let address = std::env::var("THRUM_DEV_LINK").map_err(|error| {
                thrum::Error::invalid("fixture launch address", error.to_string())
            })?;
            game.__dev_connect(
                address
                    .parse::<std::net::SocketAddr>()
                    .map_err(|error| thrum::Error::invalid(address, error.to_string()))?,
            )?;
            Ok(true)
        },
        |game| {
            game.__dev_pump();
        },
    )
}

fn retained(reload: bool) -> thrum::Result {
    use std::io::Write as _;
    use thrum::{Game, RulesModule, Scene};
    let address = std::env::var("THRUM_DEV_LINK").expect("fixture address");
    let build = || {
        Game::new("Solo trace")
            .add(RulesModule::declared(
                module_path!(),
                "crate::fixture",
                Some("fixture"),
                None,
                (None, None, "it", None),
            ))
            .prefab(fixture::ENEMY, ())
            .prefab(fixture::CRATE, ())
            .scene(|_: &mut Scene| {})
    };
    let mut game = build().test()?;
    if reload {
        game.step_ticks(11)?;
        let image = game.__take_reload_handoff()?;
        let (restored, kept, diagnostic, _, _) = build().__start_for_reload(&image)?;
        assert!(kept, "{diagnostic:?}");
        game = restored;
    }
    game.__dev_connect(address.parse().expect("fixture listener"))?;
    writeln!(
        std::io::stdout().lock(),
        "{}",
        serde_json::json!({"attached":true})
    )
    .expect("fixture handshake");
    while game.__dev_pump() {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    Ok(())
}
