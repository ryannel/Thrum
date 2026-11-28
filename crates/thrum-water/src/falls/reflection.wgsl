// A thin fall can be only centimetres in front of a steep bank. Its
// gathered depth can fit entirely between the broad scene march samples.
// Refine the known bank crossing on the water ray. Only the ordinary
// on-screen gather supplies depth and radiance.
fn trace_scene(
    origin: vec3<f32>, ray: vec3<f32>, limit: f32, crossing: f32, hidden: bool,
) -> GatherHit {
    let broad = trace_scene_base(origin, ray, limit, crossing, hidden);
    if crossing <= 0.10 || crossing >= limit { return broad; }

    let bank = origin + ray * crossing;
    let approach = ray.xz * 0.32;
    let rise = reflection_bed(bank.xz + approach) - reflection_bed(bank.xz - approach);
    if rise < 0.38 { return broad; }

    let broad_along = dot(broad.point - origin, ray);
    let start = max(0.06, crossing - 1.35);
    if broad.distance > 0.0 && broad_along < start { return broad; }
    let end = min(limit, crossing + 0.04);
    var best = broad;
    var support = 0.0;
    for (var i = 0u; i < 16u; i++) {
        let t = mix(start, end, f32(i) / 15.0);
        let uv = optics_project(origin + ray * t);
        if uv.z < 0.0 { continue; }
        var candidate = gather_at(uv.xy);
        if candidate.distance <= 0.0 || registered_source(candidate) { continue; }
        let relative = candidate.point - origin;
        let along = dot(relative, ray);
        let height = above_bank(candidate.point);
        if along < start || along > end || height <= 0.015 { continue; }
        let texel = candidate.distance * 2.1 * max(
            view_aux.viewport_inv_viewport.z, view_aux.viewport_inv_viewport.w,
        );
        let error = length(relative - along * ray);
        let agreement = 1.0 - smoothstep(0.016 + 0.55 * texel, 0.032 + 1.6 * texel, error);
        let score = candidate.edge * agreement * smoothstep(0.015, 0.065, height);
        if score > support {
            support = score;
            candidate.edge = score;
            best = candidate;
        }
    }
    return best;
}
