//! Native and browser launchers for the SDK bodies' scripted run.

use bodies_sdk::rehearsal;
use serde_json::json;

/// Run and serialize the SDK bodies' trace.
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
    let trace = rehearsal::trace(count, ticks, straight).expect("SDK bodies trace");
    let w = trace.witnesses;
    json!({
        "bodies": count, "ticks": ticks, "straight": straight, "wire": wire,
        "rewinds": trace.rewinds, "changed_rewinds": trace.changed_rewinds,
        "contacts_begun": w.contacts_begun, "contacts_pressed": w.contacts_pressed,
        "shattered": w.shattered, "push_ticks": w.push_ticks, "lift_ticks": w.lift_ticks,
        "slept": w.slept, "woken": w.woken, "rocks": w.rocks, "hardest": w.hardest,
        "fold": format!("{:016x}", trace.fold),
        "timeline": trace.timeline.iter().map(|digest| format!("{digest:016x}")).collect::<Vec<_>>(),
        "checkpoints": trace
            .checkpoints
            .iter()
            .map(|(tick, digest)| json!([tick, format!("{digest:016x}")]))
            .collect::<Vec<_>>(),
    })
    .to_string()
}
