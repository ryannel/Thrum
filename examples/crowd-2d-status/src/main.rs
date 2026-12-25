//! Native window and web packaging entry point for the Crowd status display.

#[cfg(target_arch = "wasm32")]
mod browser;

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use std::{env, path::PathBuf};

    use crowd_2d_status::CrowdStatus;
    use thrum_app::{
        Config, ExtentWindow, GameError, InterfaceScript, WindowExtentCapture,
        arguments::{self, Stop},
    };

    const NAME: &str = "crowd-2d-status";
    if let Err(stop) = arguments::read(NAME, &[], &[], env::args_os().skip(1)) {
        arguments::end(NAME, &stop);
    }
    let store = env::var_os("THRUM_ASSET_STORE").unwrap_or_else(|| {
        let argument = "THRUM_ASSET_STORE".into();
        let cause = "it names no store of cooked fonts. ./dev scene examples/crowd-2d-status cooks one and sets it";
        arguments::end(NAME, &Stop::Refused { argument, cause: cause.into() })
    });
    let script = env::var_os("THRUM_CROWD_INPUT")
        .zip(env::var_os("THRUM_CROWD_WITNESS"))
        .map(|(input, output)| InterfaceScript {
            input: input.into(),
            output: output.into(),
        });
    let game =
        || Ok::<_, GameError>(CrowdStatus::new(PathBuf::from(store).into()).with_script(script));
    let mut config = Config::new(NAME, "Crowd");
    config.window_size = [960, 640];
    if let Some(output) = env::var_os("THRUM_CROWD_CAPTURE") {
        thrum_app::run_with_extent_capture(
            config,
            WindowExtentCapture {
                scripted: false,
                window: ExtentWindow::Points([560, 370]),
                output: output.into(),
                status: true,
                resize: None,
            },
            game,
        );
    } else {
        thrum_app::run_until_closed(config, game);
    }
}
