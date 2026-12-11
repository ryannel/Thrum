//! Cross-target, bit-for-bit conformance for the reference herd and flock.

use serde_json::json;

/// Run the recorded herd and flock and return per-tick world digests and witness counts.
///
/// # Panics
/// If the runtime refuses the trace or its history.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn herd(straight: bool, parallel: bool) -> String {
    let result = herd_3d::run(straight, parallel);
    let timeline: Vec<String> = result
        .timeline
        .iter()
        .map(|digest| format!("{digest:016x}"))
        .collect();
    let group = |i: usize, members: u32| {
        let [neighbours, boxes, pairs] = result.work[i];
        json!({"members": members, "terms": result.terms[i], "neighbours": neighbours,
               "boxes_examined": boxes, "pair_tests": pairs})
    };
    json!({
        "timeline": timeline,
        "route_corners": result.route_corners,
        "route_length": result.route_length,
        "spread_bits": format!("{:08x}", result.spread.to_bits()),
        "spread_within": result.spread <= thrum_core::profile::Number::from_i32(herd_3d::SPREAD),
        "spread_limit": herd_3d::SPREAD,
        "below_ground": result.below_ground,
        "below_floor_over_ridge": result.below_floor_over_ridge,
        "over_ridge": result.over_ridge,
        "changed_rewinds": result.changed_rewinds,
        "stepped": result.stepped,
        "one_query_each": result.one_query_each,
        "herd": group(0, herd_3d::HERD),
        "flock": group(1, herd_3d::FLOCK),
        "parallel_jobs": result.parallel_jobs,
        "lowest_clearance": result
            .lowest
            .iter()
            .map(|(height, _)| f32::from_bits(height.to_bits()))
            .fold(f32::INFINITY, f32::min),
    })
    .to_string()
}

/// Run the recorded crowd and return per-tick world digests and witness counts.
///
/// # Panics
/// If the runtime refuses the trace or its history.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn crowd(straight: bool, parallel: bool) -> String {
    let result = herd_3d::run_crowd(straight, parallel);
    let timeline: Vec<String> = result
        .timeline
        .iter()
        .map(|digest| format!("{digest:016x}"))
        .collect();
    let float = |value: thrum_core::profile::Number| f32::from_bits(value.to_bits());
    json!({
        "timeline": timeline,
        "overlaps": result.overlaps,
        "closest": float(result.closest),
        "wall_breaches": result.wall_breaches,
        "wall_closest": float(result.wall_closest),
        "beyond": result.beyond,
        "members": result.members,
        "all_beyond_at": result.all_beyond_at,
        "first_overlap": result.first_overlap.map(|(tick, pair, gap)| json!([tick, pair, float(gap)])),
        "changed_rewinds": result.changed_rewinds,
        "stepped": result.stepped,
        "one_query_each": result.one_query_each,
        "neighbours": result.work[0],
        "edges": result.work[1],
        "steps": result.work[2],
        "slip": float(result.slip),
        "parallel_jobs": result.parallel_jobs,
    })
    .to_string()
}
