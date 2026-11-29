use serde_json::json;

/// Run a recorded walk and return per-tick world digests and behaviour counts.
///
/// # Panics
/// If the runtime refuses the trace or its history.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn walk(straight: bool, parallel: bool) -> String {
    let result = walk_3d::run(straight, parallel);
    let timeline = result.timeline.map(|digest| format!("{digest:016x}"));
    let movement = ["sphere", "capsule", "cuboid"]
        .into_iter()
        .zip(result.movement.map(|[climb, stop, slide, steep, snap]| {
            json!({"climb": climb, "wall_stop": stop, "wall_slide": slide,
                       "steep_refusal": steep, "downhill_snap": snap})
        }))
        .map(|(kind, counts)| (kind.to_owned(), counts))
        .collect::<serde_json::Map<_, _>>();
    json!({
        "timeline": timeline,
        "movement": movement,
        "terrain_ray": result.ray_hits[0],
        "mesh_ray": result.ray_hits[1],
        "gate_added": result.gate_edits[0],
        "gate_removed": result.gate_edits[1],
        "changed_rewinds": result.changed_rewinds,
        "parallel_jobs": result.parallel_jobs,
    })
    .to_string()
}
