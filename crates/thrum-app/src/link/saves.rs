//! Files saved while a scene is held: its parameters, its own files, the engine's shaders and its
//! cooked assets. The scene draws nothing between requests, so a request that shows it takes every
//! save first, waits until the scene has answered it, and says which saves it refused.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use thrum_render::live_shaders;

use super::{LinkError, LinkedScene, Session, say};
use crate::{
    offscreen::{OffscreenError, pixel::RESTORE_WAIT},
    sky::ContentStatus,
};

/// How long a scene may take to say what became of a file it was told to read again, and to draw
/// cooked content that has been published.
const ANSWER_WAIT: Duration = Duration::from_secs(40);
/// Frames after which a new shader draws, and a pass that runs only while a scene is prepared has
/// asked for the scene to be prepared again.
const SHADER_FRAMES: u64 = live_shaders::FRAMES_BEFORE_RELOAD + 2;

/// A file whose saves a running scene shows.
#[derive(Debug)]
pub struct Followed {
    path: PathBuf,
    /// What it held when the scene last read it. `None` while it is missing.
    held: Option<Vec<u8>>,
}

impl Followed {
    /// Follow `path`. Make this before the scene reads the file, so that no save is missed.
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        let held = std::fs::read(&path).ok();
        Self { path, held }
    }

    /// Whether it holds something else than at the last call.
    fn saved(&mut self) -> bool {
        let now = std::fs::read(&self.path).ok();
        let saved = self.held != now;
        self.held = now;
        saved
    }
}

/// The files a scene follows, and what it refused of them.
#[derive(Debug, Default)]
pub(super) struct Saves {
    parameters: Option<Followed>,
    /// The files that [`crate::Game::reload`] reads.
    own: Vec<Followed>,
    refused_parameters: Vec<String>,
    refused_own: Option<String>,
    refused_shaders: Option<String>,
    refused_content: Option<String>,
    /// The newest cooked generation the scene has answered, and its refusals counted by then.
    answered: (u64, u64),
}

impl Saves {
    pub(super) fn new(parameters: Option<Followed>, own: Vec<PathBuf>) -> Self {
        Self {
            parameters,
            own: own.into_iter().map(Followed::new).collect(),
            ..Self::default()
        }
    }

    /// The scene still draws a plain material in place of its own.
    pub(super) fn materials_missing(&mut self) {
        self.refused_content = Some(format!(
            "the scene's own materials have not compiled in {} s, and a plain one stands in",
            RESTORE_WAIT.as_secs()
        ));
    }

    /// Why each refused save is not in the picture. A refusal stands until a save is accepted.
    pub(super) fn refused(&self) -> Vec<&str> {
        self.refused_parameters
            .iter()
            .chain(&self.refused_own)
            .chain(&self.refused_shaders)
            .chain(&self.refused_content)
            .map(String::as_str)
            .collect()
    }
}

impl<G: LinkedScene> Session<G> {
    /// Bring every save into the scene. `published` is the newest generation of its cooked store.
    pub(super) fn take_saves(&mut self, published: Option<u64>) -> Result<(), LinkError> {
        self.take_parameters()?;
        let mut own_saved = false;
        for file in &mut self.saves.own {
            own_saved |= file.saved();
        }
        if own_saved {
            self.reload_own()?;
        }
        self.take_shaders()?;
        self.await_content(published)
    }

    /// Apply the parameter file as the window does: every value it refuses stays, and the others
    /// change.
    fn take_parameters(&mut self) -> Result<(), LinkError> {
        let Some(file) = &mut self.saves.parameters else {
            return Ok(());
        };
        if !file.saved() {
            return Ok(());
        }
        let path = file.path.display();
        let refused = match &file.held {
            None => vec![format!("{path}: the file is gone or cannot be read")],
            Some(held) => match self.output.parameters(&String::from_utf8_lossy(held)) {
                Ok(()) => Vec::new(),
                Err(OffscreenError::Parameters(error)) => vec![format!("{path}: {error}")],
                Err(OffscreenError::RefusedParameters(report)) => report
                    .problems
                    .iter()
                    .map(|problem| format!("{path}: {problem}"))
                    .collect(),
                Err(error) => return Err(error.into()),
            },
        };
        self.saves.refused_parameters = refused;
        self.unsettle();
        Ok(())
    }

    /// Have the scene read its own files again, and draw until it says what became of them.
    pub(super) fn reload_own(&mut self) -> Result<(), LinkError> {
        if self.saves.own.is_empty() {
            return Ok(());
        }
        self.output.reload();
        let started = Instant::now();
        self.saves.refused_own = loop {
            if let Some(outcome) = self.output.game().reloaded() {
                break outcome.err().map(str::to_owned);
            }
            if started.elapsed() > ANSWER_WAIT {
                let files: Vec<_> = self
                    .saves
                    .own
                    .iter()
                    .map(|file| file.path.display().to_string())
                    .collect();
                break Some(format!(
                    "{}: the scene has not said in {} s what became of the save",
                    files.join(", "),
                    ANSWER_WAIT.as_secs()
                ));
            }
            self.draw()?;
        };
        self.unsettle();
        Ok(())
    }

    /// Compile the engine's saved shaders, or learn what became of a save that the thread watching
    /// them has already compiled.
    fn take_shaders(&mut self) -> Result<(), LinkError> {
        let tick = self.tick();
        let told = std::thread::scope(|scope| {
            let compiled = scope.spawn(live_shaders::report);
            while !compiled.is_finished() {
                say(&mut self.link, &mut self.answering, tick, Some("shaders"));
                std::thread::sleep(Duration::from_millis(1));
            }
            compiled.join()
        })
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        self.saves.refused_shaders = match told {
            None => None,
            Some(Ok(_)) => {
                for _ in 0..SHADER_FRAMES {
                    self.draw()?;
                }
                self.unsettle();
                None
            }
            Some(Err(error)) => Some(format!("{error}; the picture keeps the last good shaders")),
        };
        Ok(())
    }

    /// Draw until the scene shows the cooked generation `published`, or refuses it.
    fn await_content(&mut self, published: Option<u64>) -> Result<(), LinkError> {
        let game = self.output.game();
        let wanted = published.filter(|_| game.draws_store()).unwrap_or(0);
        let (answered, refusals) = self.saves.answered;
        let started = Instant::now();
        self.saves.refused_content = loop {
            let game = self.output.game();
            match game.content() {
                None => break None,
                Some(ContentStatus::Failed(reason)) => break Some(reason),
                Some(ContentStatus::Drawn(generation)) if generation >= wanted => break None,
                Some(ContentStatus::Drawn(_)) => {
                    let (count, reason) = game.refused_content();
                    if count > refusals || answered >= wanted {
                        break reason
                            .map(str::to_owned)
                            .or_else(|| self.saves.refused_content.take());
                    }
                }
                Some(ContentStatus::Loading) => {}
            }
            if started.elapsed() > ANSWER_WAIT {
                break Some(format!(
                    "the saved assets are cooked, and the scene has not drawn them in {} s",
                    ANSWER_WAIT.as_secs()
                ));
            }
            self.draw()?;
            std::thread::sleep(Duration::from_millis(1));
        };
        let (refusals, _) = self.output.game().refused_content();
        self.saves.answered = (answered.max(wanted), refusals);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
