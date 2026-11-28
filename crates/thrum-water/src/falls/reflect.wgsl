
fn fall_coverage(hit: GatherHit) -> f32 {
    return textureLoad(gathered_radiance, hit.pixel, 0).a;
}

fn source_matches(hit: GatherHit, body: OpticsBody) -> bool {
    return body.low.w == 0.0 || fall_coverage(hit) > 0.018;
}

// A narrow fall can fit between two screen-space march samples. A small
// cone around the reflection ray can see water on the unresolved facets.
// Accept only tagged, on-screen radiance whose reconstructed point agrees
// with that cone. The box supplies a search interval, never a colour hit.
fn nearby_fall(origin: vec3<f32>, ray: vec3<f32>, interval: vec2<f32>, body: OpticsBody) -> GatherHit {
    if interval.x >= interval.y || ray.y <= 0.0 { return empty_hit(); }
    let footprint = 2.1 * view_aux.viewport_inv_viewport.zw;
    let offsets = array(vec2(0.0), vec2(-1.0, 0.0), vec2(1.0, 0.0), vec2(0.0, -1.0), vec2(0.0, 1.0));
    var best = empty_hit();
    for (var i = 0u; i <= 12u; i++) {
        let along = mix(interval.x, interval.y, f32(i) / 12.0);
        let sample_uv = optics_project(origin + ray * along);
        if sample_uv.z < 0.0 { continue; }
        for (var offset = 0u; offset < 5u; offset++) {
            var candidate = gather_at(sample_uv.xy + footprint * offsets[offset]);
            if candidate.distance <= 0.0 || !trace_source(candidate, origin, body, true, 0.0) { continue; }
            let relative = candidate.point - origin;
            let travel = dot(relative, ray);
            if travel < interval.x || travel > interval.y { continue; }
            let deviation = length(relative - travel * ray);
            let radius = 0.10 + 0.032 * travel;
            let support = 1.0 - smoothstep(0.12 * radius, radius, deviation);
            candidate.edge *= support * smoothstep(0.018, 0.21, fall_coverage(candidate));
            if candidate.edge > best.edge {
                best = candidate;
            }
        }
    }
    best.edge *= 0.76;
    return best;
}
