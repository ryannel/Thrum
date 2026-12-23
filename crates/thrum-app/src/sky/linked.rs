//! A kit scene answering the tools that launched it, in place of its window.

use thrum_render::{look::Look, present::SurfaceProfile, synthetic::OUTPUT_FORMAT};

use super::{
    Config, ContentStatus, SkyBuildError, SkyGame,
    capture::{SETTLE_FRAMES, apply_params, headless_device_for},
};
use crate::{
    link::{self, LinkedScene},
    offscreen::Offscreen,
};

impl LinkedScene for SkyGame {
    fn look(&self) -> Look {
        self.look.clone()
    }

    fn content(&self) -> Option<ContentStatus> {
        self.status.as_ref()?;
        Some(self.shown_status.clone().unwrap_or(ContentStatus::Loading))
    }

    fn settle_frames(&self) -> u32 {
        if self.builds_up_over_frames() {
            SETTLE_FRAMES
        } else {
            0
        }
    }

    fn ticks(&self) -> bool {
        self.tick_duration.is_some()
    }
}

/// Build the scene and answer the tools at `address` until they close the link.
#[expect(
    clippy::print_stderr,
    reason = "a scene that cannot start says why to the tools that launched it"
)]
pub(super) fn run(
    config: &Config,
    game: impl FnOnce() -> Result<SkyGame, SkyBuildError>,
    address: &str,
) {
    if let Err(error) = answer(config, game, address) {
        eprintln!("{}: {error}", config.name);
        std::process::exit(1);
    }
}

fn answer(
    config: &Config,
    game: impl FnOnce() -> Result<SkyGame, SkyBuildError>,
    address: &str,
) -> Result<(), String> {
    let mut game = game().map_err(|error| error.to_string())?;
    apply_params(config.name, &mut game)?;
    let (device, queue, capabilities) =
        pollster::block_on(headless_device_for(&game)).map_err(|error| error.to_string())?;
    let surface = SurfaceProfile {
        format: OUTPUT_FORMAT,
        extent: config.window_size,
    };
    let output = Offscreen::with_surface(game, &device, &capabilities, &queue, surface)
        .map_err(|error| error.to_string())?;
    link::serve(config.name, output, address).map_err(|error| error.to_string())
}
