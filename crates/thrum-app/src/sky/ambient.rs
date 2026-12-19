//! Ambient occlusion on a [`SkyGame`](super::SkyGame): the request, its Metal ray-query
//! admission, and a read-only observation of the resolved method and its GPU cost.

use std::sync::{Arc, Mutex, PoisonError};

use thrum_render::capabilities::{
    AmbientOcclusionMethod, AmbientOcclusionRequest, AmbientOcclusionSelection,
};
#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
use thrum_render::capabilities::{HardwareFeature, HardwareRequest};
use thrum_render::runtime::FrameSample;

use crate::GameError;

/// The screen-space method's graph passes; the coarse depth mips run only when the extent has them.
pub(super) const SCREEN_SPACE_PASSES: [&str; 5] = [
    "screen-space occlusion depth",
    "screen-space occlusion depth mip 1",
    "screen-space occlusion depth mip 2",
    "screen-space occlusion gather",
    "screen-space occlusion resolve",
];

/// The traced method's graph passes.
pub(super) const TRACED_PASSES: [&str; 3] = [
    "ambient receiver raster",
    "traced ambient visibility",
    "traced ambient visibility filter",
];

/// Optional ray queries asked for when a game prefers traced ambient occlusion.
#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
pub(super) const TRACED_HARDWARE: [HardwareRequest; 1] = [HardwareRequest {
    feature: HardwareFeature::RayQuery,
    required: false,
}];

/// The feature whose presence states a preference for the Apple tile recipe.
#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
pub(super) const TRACED_APPLE_TILE: [HardwareFeature; 1] = [HardwareFeature::RayQuery];

/// Refuse an enabled request whose radius is not a positive finite distance.
pub(super) fn check(request: AmbientOcclusionRequest) -> Result<(), GameError> {
    match request {
        AmbientOcclusionRequest::Radius { metres, .. } if !metres.is_finite() || metres <= 0.0 => {
            Err(GameError::InvalidScene(format!(
                "ambient occlusion radius {metres} m must be a positive finite distance"
            )))
        }
        _ => Ok(()),
    }
}

/// Whether `request` prefers the traced method, which asks for ray queries on Metal.
#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
pub(super) fn prefers_traced(request: AmbientOcclusionRequest) -> bool {
    matches!(
        request,
        AmbientOcclusionRequest::Radius {
            preferred: AmbientOcclusionMethod::Traced,
            ..
        }
    )
}

/// The active method's AO GPU duration in nanoseconds, summed over its executed graph passes:
/// zero when ambient occlusion is off on a timed frame, `None` when the frame was untimed or
/// its timing faulted.
#[must_use]
pub fn ambient_occlusion_gpu_ns(sample: &FrameSample) -> Option<f64> {
    if sample.timing_fault {
        return None;
    }
    let timings = sample.gpu_pass_ns.as_ref()?;
    Some(sum_passes(
        sample.ambient_occlusion.method,
        timings
            .passes()
            .iter()
            .map(|pass| (pass.name.as_ref(), pass.nanoseconds)),
    ))
}

/// Sum the timed passes that belong to `method`; zero for no method.
pub(super) fn sum_passes<'a>(
    method: Option<AmbientOcclusionMethod>,
    passes: impl Iterator<Item = (&'a str, f64)>,
) -> f64 {
    let names: &[&str] = match method {
        None => return 0.0,
        Some(AmbientOcclusionMethod::ScreenSpace) => &SCREEN_SPACE_PASSES,
        Some(AmbientOcclusionMethod::Traced) => &TRACED_PASSES,
    };
    passes
        .filter(|(name, _)| names.contains(name))
        .map(|(_, nanoseconds)| nanoseconds)
        .sum()
}

/// The newest ambient occlusion observation of a [`SkyGame`](super::SkyGame).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AmbientOcclusionReport {
    /// The selection: prepared before the first completed frame, then the completed frame's.
    pub selection: AmbientOcclusionSelection,
    /// Whether a scene has been prepared on a device.
    pub prepared: bool,
    /// Submission order of the newest completed frame, or `None` before one completes.
    pub completed: Option<u64>,
    /// The newest completed frame's summed AO GPU duration in nanoseconds; see
    /// [`ambient_occlusion_gpu_ns`].
    pub ao_gpu_ns: Option<f64>,
    /// Completed frames observed since the game was built.
    pub frames: u64,
}

/// A shared read-only handle to a [`SkyGame`](super::SkyGame)'s ambient occlusion: clone it
/// before the game moves into a shell and read [`Self::report`] from anywhere.
#[derive(Clone, Debug, Default)]
pub struct AmbientOcclusionObserver(Arc<Mutex<AmbientOcclusionReport>>);

impl AmbientOcclusionObserver {
    /// The newest report.
    #[must_use]
    pub fn report(&self) -> AmbientOcclusionReport {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Note a prepared scene's selection, before any of its frames complete.
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    pub(super) fn prepared(&self, selection: AmbientOcclusionSelection) {
        let mut report = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        report.selection = selection;
        report.prepared = true;
        report.completed = None;
        report.ao_gpu_ns = None;
    }

    /// Note one completed frame.
    #[cfg(any(test, target_os = "macos", target_arch = "wasm32"))]
    pub(super) fn completed(&self, sample: &FrameSample) {
        let mut report = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        report.selection = sample.ambient_occlusion;
        report.prepared = true;
        report.completed = Some(sample.submission_order);
        report.ao_gpu_ns = ambient_occlusion_gpu_ns(sample);
        report.frames += 1;
    }
}
