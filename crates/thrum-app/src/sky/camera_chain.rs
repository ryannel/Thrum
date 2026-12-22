//! POST-PROCESS: a sky game's camera chain request and what it resolved to.
use std::sync::{Arc, Mutex, PoisonError};

use crate::GameError;
use thrum_render::capabilities::{CameraChainRequest, CameraChainSelection, CameraEffects};

/// Validate per-picture camera effects against a scene's requested stages.
#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
pub(super) fn check_effects(
    request: CameraChainRequest,
    effects: &CameraEffects,
) -> Result<(), GameError> {
    CameraChainSelection::resolve(request)
        .validate_effects(effects)
        .map_err(|error| GameError::InvalidScene(error.to_string()))
}

/// A shared read-only handle to a [`SkyGame`](super::SkyGame)'s camera chain selection:
/// what stages the scene asked for and what was prepared. Clone it before the game moves
/// into a shell; it reads `None` until a scene is prepared.
#[derive(Clone, Debug, Default)]
pub struct CameraChainObserver(Arc<Mutex<Option<CameraChainSelection>>>);

impl CameraChainObserver {
    /// The prepared scene's selection.
    #[must_use]
    pub fn selection(&self) -> Option<CameraChainSelection> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    pub(super) fn prepared(&self, selection: CameraChainSelection) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(selection);
    }
}
