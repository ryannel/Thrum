
fn fall_coverage(hit: GatherHit) -> f32 {
    return textureLoad(gathered_radiance, gather_texel(hit.pixel), 0).a;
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
    let viewport = view_aux.viewport_inv_viewport.xy;
    let segment = (optics_project(origin + ray * interval.y).xy
        - optics_project(origin + ray * interval.x).xy) * viewport;
    let across = normalize(vec2(segment.y, -segment.x) + vec2(1e-5, 0.0));
    let footprint = 2.1 * across * view_aux.viewport_inv_viewport.zw;
    let offsets = array(0.0, -1.0, 1.0);
    var best = empty_hit();
    for (var i = 0u; i <= 10u; i++) {
        let along = mix(interval.x, interval.y, f32(i) / 10.0);
        let sample_uv = optics_project(origin + ray * along);
        if sample_uv.z < 0.0 { continue; }
        for (var offset = 0u; offset < 3u; offset++) {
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

// The wind-filtered normal represents the resolved wave. Near a bright
// fall, also sample the level surface and a slightly tilted small facet.
// Aim the tilt toward a visible fall to spend the extra ray there. Both
// rays still need a tagged depth and radiance hit in the scene gather.
fn resolve_level_fall(
    background: vec3<f32>, origin: vec3<f32>, view_ray: vec3<f32>, normal: vec3<f32>,
    reach: f32, mask: u32, fresnel: f32, resolved: GatherHit,
) -> vec3<f32> {
    let falls = mask & optics.shaft_extent.z;
    if falls == 0u || normal.y < 0.82 { return background; }
    if resolved.distance > 0.0 && fall_coverage(resolved) > 0.018 && resolved.edge > 0.4 {
        return background;
    }
    let up = vec3(0.0, 1.0, 0.0);
    var ray = reflect(-view_ray, up);
    var hit = trace_bodies(origin, ray, reach, falls, 0.0);
    if hit.edge < 0.30 {
        let body = optics.bodies[firstTrailingBit(falls)];
        let planar = (0.5 * (body.low.xyz + body.high.xyz) - origin) * vec3(1.0, 0.0, 1.0);
        let inward = normalize(planar + vec3(0.0001, 0.0, 0.0));
        let facet_ray = reflect(-view_ray, normalize(up + 0.088 * inward));
        let facet = trace_bodies(origin, facet_ray, reach, falls, 0.0);
        if facet.edge > hit.edge {
            hit = facet;
            ray = facet_ray;
        }
    }
    if hit.distance <= 0.0 { return background; }
    let along = dot(hit.point - origin, ray);
    let weight = 0.94 * hit.edge * reach_weight(along, reach)
        * smoothstep(0.82, 0.98, normal.y);
    return reflect_layer(ReflectionLayer(hit, along, weight), background, fresnel);
}
