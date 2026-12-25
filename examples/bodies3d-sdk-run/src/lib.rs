//! Native and browser launchers for the 3D yard's scripted run.

use bodies3d_sdk::rehearsal;
use serde_json::json;

/// Run the yard and serialize what it saw and its digests.
///
/// # Panics
/// A tick was refused.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "common portable conformance runner ABI"
)]
pub fn trace(
    count: u32,
    ticks: u32,
    straight: bool,
    wire: bool,
    _control: bool,
    _mixed: bool,
    _parallel: bool,
) -> String {
    let trace = rehearsal::trace(count, ticks, straight).expect("the 3D yard's trace");
    let seen = trace.witnesses;
    let hex = |digest: &u64| format!("{digest:016x}");
    json!({
        "bodies": count, "ticks": ticks, "straight": straight, "wire": wire,
        "rewinds": trace.rewinds, "changed_rewinds": trace.changed_rewinds,
        "contacts_begun": seen.contacts_begun, "contacts_pressed": seen.contacts_pressed,
        "entered": seen.entered, "push_ticks": seen.push_ticks, "lift_ticks": seen.lift_ticks,
        "ride_ticks": seen.ride_ticks,
        "slept": seen.slept, "woken": seen.woken,
        "fold": hex(&trace.fold),
        "timeline": trace.timeline.iter().map(hex).collect::<Vec<_>>(),
        "checkpoints": trace
            .checkpoints
            .iter()
            .map(|(tick, digest)| json!([tick, hex(digest)]))
            .collect::<Vec<_>>(),
    })
    .to_string()
}
