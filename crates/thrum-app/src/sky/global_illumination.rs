//! LIGHTING: a sky game's global illumination request and what it resolved to.
use std::sync::{Arc, Mutex, PoisonError};

use crate::GameError;
use thrum_render::capabilities::{
    GlobalIlluminationRequest, GlobalIlluminationSelection, ReflectionsSelection,
};

/// Refuse a request whose reach is not a positive finite distance.
pub(super) fn check(request: GlobalIlluminationRequest) -> Result<(), GameError> {
    match request {
        GlobalIlluminationRequest::Screen { reach }
        | GlobalIlluminationRequest::Probes { reach }
            if !reach.is_finite() || reach <= 0.0 =>
        {
            Err(GameError::InvalidScene(format!(
                "global illumination reach {reach} m must be a positive finite distance"
            )))
        }
        _ => Ok(()),
    }
}

/// A shared read-only handle to a [`SkyGame`](super::SkyGame)'s global illumination: what
/// the scene asked for, what it resolved to and why. Clone it before the game moves into a
/// shell; it reads `None` until a scene is prepared.
#[derive(Clone, Debug, Default)]
pub struct GlobalIlluminationObserver(Arc<Mutex<Option<GlobalIlluminationSelection>>>);

impl GlobalIlluminationObserver {
    /// The prepared scene's selection.
    #[must_use]
    pub fn selection(&self) -> Option<GlobalIlluminationSelection> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    pub(super) fn prepared(&self, selection: GlobalIlluminationSelection) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(selection);
    }
}

/// A shared read-only handle to a [`SkyGame`](super::SkyGame)'s reflections: what
/// the scene asked for and what it resolved to.
#[derive(Clone, Debug, Default)]
pub struct ReflectionsObserver(Arc<Mutex<Option<ReflectionsSelection>>>);

impl ReflectionsObserver {
    /// The prepared scene's selection.
    #[must_use]
    pub fn selection(&self) -> Option<ReflectionsSelection> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    pub(super) fn prepared(&self, selection: ReflectionsSelection) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(selection);
    }
}
