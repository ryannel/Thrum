//! What a sky game's look resolved to on its device.
use std::sync::{Arc, Mutex, PoisonError};

use thrum_render::look::ResolvedLook;

/// A shared read-only handle to a [`SkyGame`](super::SkyGame)'s resolved look. Clone it before
/// the game moves into a shell; it reads `None` until a scene is prepared.
#[derive(Clone, Debug, Default)]
pub struct LookObserver(Arc<Mutex<Option<ResolvedLook>>>);

impl LookObserver {
    /// What the prepared scene's rendering requests became.
    #[must_use]
    pub fn resolved(&self) -> Option<ResolvedLook> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    pub(super) fn prepared(&self, resolved: ResolvedLook) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(resolved);
    }
}
