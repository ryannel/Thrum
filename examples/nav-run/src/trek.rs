//! The reference trek's world digest of every tick and its witnesses.

use serde_json::json;

/// Run the recorded trek, straight with corrected orders or with its
/// rewinds, serially or with the rules scheduled in parallel, and return
/// every tick's world digest and the witness counts as JSON.
///
/// # Panics
/// If the runtime refuses the trace or its history.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn trek(straight: bool, parallel: bool) -> String {
    let result = trek_3d::run(straight, parallel);
    let timeline: Vec<String> = result
        .timeline()
        .into_iter()
        .map(|digest| format!("{digest:016x}"))
        .collect();
    let w = result.witnesses;
    json!({
        "timeline": timeline,
        "witnesses": {
            "built_on_demand": w.built_on_demand,
            "stale_replaced": w.stale_replaced,
            "incomplete_extended": w.incomplete_extended,
            "changed_rewinds": w.changed_rewinds,
            "abandoned_usable": w.abandoned_usable,
            "abandoned_generation": w.abandoned_generation,
        },
        "parallel_jobs": result.parallel_jobs,
    })
    .to_string()
}
