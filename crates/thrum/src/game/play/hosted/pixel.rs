//! Why a pixel looks as it does, drawn by the off-screen host for the agent that asked.

use std::time::{Duration, Instant};

use thrum_app::offscreen::{
    Offscreen, OffscreenError,
    pixel::{PixelError, settle_frames},
};

use super::{Hosted, RunningGame, SceneState};
use crate::dev::PixelAsk;

/// How often a long answer says that it is still being worked on.
const WORD: Duration = Duration::from_secs(1);

/// One pixel an agent asked about, and the game whose link carries the answer.
pub(crate) struct AskedPixel {
    game: SceneState<RunningGame>,
    ask: PixelAsk,
}

impl AskedPixel {
    pub(super) fn of(game: &SceneState<RunningGame>) -> Option<Self> {
        let ask = game.borrow_mut().dev_link.as_mut()?.pixel.take()?;
        Some(Self {
            game: SceneState::clone(game),
            ask,
        })
    }

    /// Draw the answer with the game's time held at `now`, and send it.
    pub(crate) fn answer(
        self,
        output: &mut Offscreen<Hosted>,
        now: Duration,
    ) -> Result<(), OffscreenError> {
        let Self { game, ask } = self;
        let settle = settle_frames(&game.borrow_mut().look.drawn());
        let mut heard = Instant::now();
        let mut told = |part: &str| {
            if heard.elapsed() > WORD {
                heard = Instant::now();
                game.borrow_mut().dev_say(ask.id, part);
            }
        };
        // A game paused a moment ago may still be building its picture up.
        for _ in 0..settle {
            told("the whole picture");
            output.draw_at(now)?;
        }
        let explained = output.explain_pixel(ask.pixel, now, settle, ask.parts, &mut told);
        match explained {
            Ok(pixel) => {
                let mut report = pixel.report();
                report["identity"] = ask.identity;
                game.borrow_mut().dev_answer(ask.id, Ok(report));
            }
            Err(PixelError::Host(error)) => return Err(error),
            Err(refused) => {
                let error = crate::Error::invalid("dev pixel", refused.to_string());
                game.borrow_mut().dev_answer(ask.id, Err(error));
            }
        }
        Ok(())
    }
}
