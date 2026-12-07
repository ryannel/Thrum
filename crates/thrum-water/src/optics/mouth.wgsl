// A graded outlet and its tidal receiver share an optical transition.
// Use the authored mouth segment on both sides so the handoff does not
// follow the fragment that happened to win water-map ownership, while
// keeping the flat receiver side bounded to one join length outside the mouth.
fn mouth_reflection_weight(slot: u32, point: vec2<f32>) -> f32 {
    let body = surface_body(slot);
    var weight = 0.0;
    for (var id = 0u; id < map.size_count_sea.z; id++) {
        let chart = map.bodies[id];
        if chart.layers.x != 2u { continue; }
        for (var e = 0u; e < chart.layers.w; e++) {
            let join = chart.joins[e];
            let receiver = u32(join.x);
            if join.z <= 0.0 || receiver != map.size_count_sea.w { continue; }
            if body != id && body != receiver { continue; }
            let segment = chart.ends[e];
            let delta = segment.zw - segment.xy;
            let offset = point - segment.xy;
            let distance = length(offset - delta * clamp(dot(offset, delta) / dot(delta, delta), 0.0, 1.0));
            let reach_start = select(0.0, 3.0 * join.y, body == id);
            let reach_end = select(join.y, 5.0 * join.y, body == id);
            weight = max(weight, 1.0 - smoothstep(reach_start, reach_end, distance));
        }
    }
    return weight;
}
