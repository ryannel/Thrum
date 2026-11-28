//! Native and browser launchers for the SDK crowd's portable scripts.

use crowd_sdk::rehearsal::{self, Witnesses};
use serde_json::{Value, json};

fn witnesses(w: Witnesses) -> Value {
    json!({
        "up_mm": w.movement[0], "down_mm": w.movement[1],
        "left_mm": w.movement[2], "right_mm": w.movement[3],
        "hits": w.hits, "deaths": w.deaths, "gems": w.gems, "same_tick_gems": w.same_tick_gems, "respawns": w.respawns,
        "rotation_degrees": w.rotation_degrees, "prefabs": w.prefabs, "refusals": w.refusals,
    })
}

/// Run and serialize the retained SDK crowd trace.
///
/// # Panics
/// A committed tick or a replay failed to produce the scripted result.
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
    let trace = rehearsal::trace(count, ticks, straight).expect("SDK crowd trace");
    let mut row = witnesses(trace.witnesses);
    row["bodies"] = json!(count);
    row["ticks"] = json!(ticks);
    row["straight"] = json!(straight);
    row["wire"] = json!(wire);
    row["rewinds"] = json!(trace.rewinds);
    row["fold"] = json!(format!("{:016x}", trace.fold));
    row["timeline"] = json!(
        trace
            .timeline
            .iter()
            .map(|digest| format!("{digest:016x}"))
            .collect::<Vec<_>>()
    );
    row["checkpoints"] = json!(
        trace
            .checkpoints
            .iter()
            .map(|(tick, digest)| json!([tick, format!("{digest:016x}")]))
            .collect::<Vec<_>>()
    );
    row.to_string()
}
