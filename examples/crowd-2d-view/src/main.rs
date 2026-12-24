//! macOS window and device-backed records for the Crowd replay.

#[cfg(target_os = "macos")]
mod native;

#[cfg(target_os = "macos")]
fn main() {
    use thrum_app::arguments::{self, Stop};

    const NAME: &str = "crowd-2d-view";
    let refused = |argument: &str, cause: String| -> ! {
        let argument = argument.to_owned();
        arguments::end(NAME, &Stop::Refused { argument, cause })
    };
    let given = arguments::read(NAME, native::ARGUMENTS, &[], std::env::args_os().skip(1))
        .unwrap_or_else(|stop| arguments::end(NAME, &stop));
    if !given.is_empty() {
        let record = native::Record::read(given).unwrap_or_else(|stop| arguments::end(NAME, &stop));
        if let Err(error) = native::proof(&record) {
            refused("--record", error.to_string());
        }
        return;
    }
    let config = thrum_app::Config::new(NAME, "Crowd");
    let game = || crowd_2d_view::CrowdView::new(10_000, false);
    if let Ok(forced) = std::env::var("THRUM_MAC_EDR") {
        let forced = forced
            .parse()
            .unwrap_or_else(|error| refused("THRUM_MAC_EDR", format!("{forced}: {error}")));
        thrum_app::run_with_display(
            config,
            thrum_app::WindowDisplayOptions {
                forced,
                output: std::env::var_os("THRUM_MAC_EDR_PROOF").map(Into::into),
                capture: false,
                capture_limits: thrum_render::runtime::CaptureLimits::default(),
                capture_first_pixels: false,
            },
            game,
        );
    } else {
        thrum_app::run_until_closed(config, game);
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}
