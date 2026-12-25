//! A kit scene answering the tools that launched it, in place of its window.

use thrum_render::{look::Look, present::SurfaceProfile, synthetic::OUTPUT_FORMAT};

use super::{
    Config, ContentStatus, SkyBuildError, SkyGame,
    capture::{SETTLE_FRAMES, apply_params, headless_device_for, params_file},
};
use crate::{
    link::{self, Followed, LinkedScene},
    offscreen::Offscreen,
};

/// What became of the scene's saved files, for the tools to pass on.
#[derive(Default)]
pub(super) struct Outcomes {
    /// The last reload's, once it is known.
    pub(super) reloaded: Option<Result<(), String>>,
    /// Newer cooked content refused since the start.
    refusals: u64,
    /// Why the last was refused, until newer content draws.
    refused_content: Option<String>,
}

impl Outcomes {
    pub(super) fn refuse_content(&mut self, reason: &str) {
        self.refusals += 1;
        self.refused_content = Some(reason.to_owned());
    }

    pub(super) fn content_drawn(&mut self) {
        self.refused_content = None;
    }
}

impl LinkedScene for SkyGame {
    fn look(&self) -> Look {
        self.look
    }

    fn content(&self) -> Option<ContentStatus> {
        self.status.as_ref()?;
        Some(self.shown_status.clone().unwrap_or(ContentStatus::Loading))
    }

    fn draws_store(&self) -> bool {
        self.kept.is_some()
    }

    fn refused_content(&self) -> (u64, Option<&str>) {
        let outcomes = &self.outcomes;
        (outcomes.refusals, outcomes.refused_content.as_deref())
    }

    fn reloaded(&self) -> Option<Result<(), &str>> {
        let outcome = self.outcomes.reloaded.as_ref()?;
        Some(outcome.as_ref().copied().map_err(String::as_str))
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
    let parameters = params_file().map(Followed::new);
    // The scene's own file is for the scene as it opens, and an option may start another view of it
    // that lacks some of those controls. A window goes on without them too.
    let _reported = apply_params(config.name, &mut game)?;
    let (device, queue, capabilities) =
        pollster::block_on(headless_device_for(&game)).map_err(|error| error.to_string())?;
    let surface = SurfaceProfile {
        format: OUTPUT_FORMAT,
        extent: config.window_size,
    };
    let output = Offscreen::with_surface(game, &device, &capabilities, &queue, surface)
        .map_err(|error| error.to_string())?;
    link::serve(config.name, output, parameters, address).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    //! Scenes that report what a cooked one would, for the link's own tests.

    use std::path::PathBuf;

    use crate::sky::{ContentStatus, ReloadError, SkyGame};

    impl SkyGame {
        /// Read `file` again as a cooked scene reads its material. `report` says what became of it.
        pub(crate) fn following(
            self,
            file: PathBuf,
            report: impl FnMut() -> Vec<Result<String, ReloadError>> + 'static,
        ) -> Self {
            let mut game = self.with_reload(|| Ok(()), report);
            game.reload_files = vec![file];
            game
        }

        /// Count the generations of a cooked store: the one that draws, and why newer ones do not.
        pub(crate) fn drawing_store(
            mut self,
            status: impl FnMut() -> ContentStatus + 'static,
            kept: impl FnMut() -> Vec<(u64, String)> + 'static,
        ) -> Self {
            self.status = Some(Box::new(status));
            self.kept = Some(Box::new(kept));
            self
        }
    }
}
