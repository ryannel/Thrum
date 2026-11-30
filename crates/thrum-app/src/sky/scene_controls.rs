#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
use super::{Controls, Sky};
use std::sync::Arc;
use thrum_controls::{ControlId, Value};

/// Accepted values of the editable controls selected by the game.
#[derive(Clone, Debug)]
pub struct SceneControls {
    revision: u64,
    values: Arc<[(ControlId, Value)]>,
}

impl SceneControls {
    /// Revision of the accepted controls model when the snapshot was taken.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The accepted value of a slider registered for transport.
    #[must_use]
    pub fn number(&self, slider: thrum_controls::Slider) -> Option<f32> {
        match self.value(slider.id()) {
            Some(Value::Number(value)) => Some(*value),
            _ => None,
        }
    }

    /// The accepted value of a control registered for transport.
    #[must_use]
    pub fn value(&self, id: ControlId) -> Option<&Value> {
        self.values
            .binary_search_by_key(&id, |(id, _)| *id)
            .ok()
            .map(|index| &self.values[index].1)
    }
}

#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
type ApplySceneControls = dyn FnMut(&SceneControls, &Sky) + Send;

#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
pub(super) struct SceneControlsSink {
    pub(super) applied: Option<u64>,
    pub(super) update: Box<ApplySceneControls>,
}

#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
impl SceneControlsSink {
    pub(super) fn apply(&mut self, snapshot: &SceneControls, sky: &Sky) {
        if self
            .applied
            .is_none_or(|applied| snapshot.revision() > applied)
        {
            (self.update)(snapshot, sky);
            self.applied = Some(snapshot.revision());
        }
    }
}

#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
impl std::fmt::Debug for SceneControlsSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SceneControlsSink")
            .field("applied", &self.applied)
            .finish_non_exhaustive()
    }
}

#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
pub(super) struct SceneControlsSource {
    pub(super) ids: Vec<ControlId>,
    pub(super) accepted: Option<SceneControls>,
    pub(super) sink: Option<SceneControlsSink>,
}

#[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
impl SceneControlsSource {
    pub(super) fn accept(&mut self, controls: &Controls) -> Option<SceneControls> {
        if self.accepted.as_ref().is_some_and(|snapshot| {
            self.ids
                .iter()
                .all(|&id| controls.value(id) == snapshot.value(id).expect("registered control"))
        }) {
            return None;
        }
        let snapshot = SceneControls {
            revision: controls.revision(),
            values: self
                .ids
                .iter()
                .map(|&id| (id, controls.value(id).clone()))
                .collect(),
        };
        self.accepted = Some(snapshot.clone());
        Some(snapshot)
    }
}
