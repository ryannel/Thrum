//! Native and browser launchers for the walkers' scripted runs.

use serde_json::json;
use walkers3d_sdk::rehearsal;

mod costs;
pub use costs::costs;

/// Run a scene and serialize what it saw and its digests.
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
    let trace = rehearsal::trace(count, ticks, straight).expect("the walkers' trace");
    let seen = trace.witnesses;
    let hex = |digest: &u64| format!("{digest:016x}");
    json!({
        "bodies": count, "ticks": ticks, "straight": straight, "wire": wire,
        "rewinds": trace.rewinds, "changed_rewinds": trace.changed_rewinds,
        "visited": seen.visited, "high": seen.high, "raised": seen.raised, "waited": seen.waited,
        "shut_out": seen.shut_out, "in_walls": seen.in_walls, "trips": seen.trips,
        "replays": seen.replays,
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
