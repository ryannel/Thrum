//! Shared profiler control declarations. Live windows are owned by Mac and web shells.
use thrum_controls::{ControlError, Controls};

mod system_costs;
pub use system_costs::{
    ExclusiveSystemCost, SharedSystemCost, SystemCostBreakdown, SystemCostScratch,
    SystemCostUnavailable, attribute_frame_sample, attribute_submission,
};

#[cfg(any(target_os = "macos", target_arch = "wasm32", test))]
mod window;
#[cfg(any(target_os = "macos", target_arch = "wasm32", test))]
pub(crate) use window::ProfileWindow;

/// Whether this program carries the profiler.
#[cfg(any(target_os = "macos", target_arch = "wasm32", test))]
const CARRIED: bool = cfg!(feature = "panel");
const TOGGLE: &str = "profiler.enabled";
const TABLE: &str = "profiler.rows";

/// Declare the shared profiler group, off by default. Shells supply its rows.
/// # Errors
/// Refuses keys already declared by the app.
pub fn declare(controls: &mut Controls) -> Result<(), ControlError> {
    controls.toggle(TOGGLE, "Frame profiler", false)?;
    let table = controls.table(TABLE, "Recent frame timings")?;
    controls.show_rows(table, vec![("Profiler".into(), "off".into())]);
    Ok(())
}

#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
pub(crate) fn enabled(controls: &Controls) -> Option<bool> {
    if !CARRIED {
        return None;
    }
    controls
        .find(TOGGLE)
        .map(|id| matches!(controls.value(id), thrum_controls::Value::Flag(true)))
}

#[cfg(target_os = "macos")]
pub(crate) fn revision(controls: &Controls) -> u64 {
    if !CARRIED {
        return 0;
    }
    controls
        .find(TOGGLE)
        .map_or(0, |id| controls.revision_of(id))
}

/// Format the completed timing rows for a live development observer. The names
/// come from the same executed pass records the rolling panel reads.
#[must_use]
pub fn completed_pass_rows(sample: &thrum_render::runtime::FrameSample) -> Vec<(String, String)> {
    let Some(timings) = &sample.gpu_pass_ns else {
        return Vec::new();
    };
    timings
        .passes()
        .iter()
        .map(|pass| {
            (
                pass.name.to_string(),
                format!("{:.3} ms", pass.nanoseconds / 1e6),
            )
        })
        .chain(
            timings
                .not_run_passes()
                .iter()
                .map(|name| (name.to_string(), "Not run".into())),
        )
        .collect()
}

#[cfg(test)]
pub(crate) mod test_frames {
    pub(crate) use super::window::tests::sample;
}
