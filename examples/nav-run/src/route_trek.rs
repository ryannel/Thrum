//! The route trek's world digest of every tick and its witnesses.

use serde_json::json;

/// Run the recorded route trek, straight with corrected orders or with its
/// rewinds, serially or with the rules scheduled in parallel, and return
/// every tick's world digest and the witness counts as JSON.
///
/// # Panics
/// If the runtime refuses the trace or its history.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn route_trek(straight: bool, parallel: bool) -> String {
    let result = trek_routes::run_routes(straight, parallel);
    let timeline: Vec<String> = result
        .timeline()
        .into_iter()
        .map(|digest| format!("{digest:016x}"))
        .collect();
    let w = result.witnesses;
    json!({
        "timeline": timeline,
        "witnesses": {
            "arrived": w.arrived,
            "no_way": w.no_way,
            "walked_on": w.walked_on,
            "stale_searched": w.stale_searched,
            "waiting_ticks": w.waiting_ticks,
            "changed_rewinds": w.changed_rewinds,
            "abandoned_shut": w.abandoned_shut,
            "abandoned_served": w.abandoned_served,
        },
        "parallel_jobs": result.parallel_jobs,
    })
    .to_string()
}
