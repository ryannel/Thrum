//! Windowless fixture with the dev feature and the tool's launch address.

mod fixture;

fn main() -> thrum::Result {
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
