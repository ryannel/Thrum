//! Target-independent conformance run of the reference bodies. Platform launch is tooling-owned.
use bodies_2d::{Simulation, run_trace};
use serde_json::json;

/// Execute the bodies trace and return JSON without regenerating any reference.
/// The switches mirror the shared conformance runner ABI; bodies read only `straight`.
///
/// # Panics
/// If a rule or history invariant fails.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "primitive Wasm ABI mirrors the target runner's trace switches"
)]
pub fn trace(
    count: u32,
    ticks: u32,
    straight: bool,
    wire: bool,
    control: bool,
    _variant: bool,
    _parallel: bool,
) -> String {
    let mut simulation = Simulation::new(count, 1);
    let result = run_trace(&mut simulation, u64::from(ticks), straight);
    json!({ "bodies": count, "ticks": ticks, "straight": straight, "wire": wire, "control": control,
        "trace": "bodies", "fold": format!("{:016x}", result.fold),
        "checkpoints": result.checkpoints.iter().map(|&(tick, digest)| json!([tick, format!("{digest:016x}")])).collect::<Vec<_>>(),
        "timeline": result.timeline.iter().map(|digest| format!("{digest:016x}")).collect::<Vec<_>>(),
        "rewinds": result.rewinds, "changed_rewinds": result.changed_rewinds, "poured": result.poured,
        "begins": result.begins, "presses": result.presses, "ends": result.ends, "pushes": result.pushes,
        "strikes": result.strikes, "hardest": result.hardest, "touching": result.touching })
    .to_string()
}
