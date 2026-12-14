//! The link trek's world digest of every tick and its witnesses.

use serde_json::json;

/// Run the recorded link trek, straight with corrected orders or with its
/// rewinds, serially or with the rules scheduled in parallel, and return
/// every tick's world digest and the witness counts as JSON.
///
/// # Panics
/// If the runtime refuses the trace or its history.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn link_trek(straight: bool, parallel: bool) -> String {
    let result = trek_3d::run_links(straight, parallel);
    let timeline: Vec<String> = result
        .timeline()
        .into_iter()
        .map(|digest| format!("{digest:016x}"))
        .collect();
    let w = result.witnesses;
    json!({
        "timeline": timeline,
        "witnesses": {
            "jump_taken": w.jump_taken,
            "drop_taken": w.drop_taken,
            "ladder_taken": w.ladder_taken,
            "stale_link": w.stale_link,
            "changed_rewinds": w.changed_rewinds,
            "abandoned_closed": w.abandoned_closed,
        },
        "parallel_jobs": result.parallel_jobs,
    })
    .to_string()
}
