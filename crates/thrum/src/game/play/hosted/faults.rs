//! What a game's window does when the game's own code fails.

use thrum_render::runtime::FrameError;

use super::TestGame;
use crate::Error;

/// Go on without what failed. A game that its maker's tools are attached to waits at its last tick
/// for a correction. Any other ends, and says why.
pub(super) fn go_on(game: &mut TestGame, result: Result<(), Error>) -> Result<(), FrameError> {
    let Err(error) = result else {
        return Ok(());
    };
    #[cfg(feature = "dev")]
    if game.dev_link.is_some() {
        game.stop_at(&error);
        return Ok(());
    }
    let _ = game;
    Err(FrameError::World(error.to_string()))
}

/// Run the ticks that a picture asked for. One that fails is the picture's answer.
#[cfg(feature = "dev")]
pub(super) fn step_for_picture(game: &mut TestGame, armed: Option<u64>) {
    if let Err(error) = game.run_picture_steps(armed) {
        game.stop_at(&error);
        let asked = game.dev_link.as_ref().and_then(|link| link.picture);
        if let Some(id) = asked {
            game.publish_dev_picture(id, Err(error));
        }
    }
}
