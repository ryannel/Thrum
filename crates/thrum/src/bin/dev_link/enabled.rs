//! Windowless fixture with the dev feature and the tool's launch address.

mod fixture;

fn main() -> thrum::Result {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--retain-inputs")) {
        return retained();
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

fn retained() -> thrum::Result {
    use std::io::Write as _;
    use thrum::{Game, RulesModule, Scene};
    let address = std::env::var("THRUM_DEV_LINK").expect("fixture address");
    let mut game = Game::new("Solo trace")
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
        .test()?;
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
