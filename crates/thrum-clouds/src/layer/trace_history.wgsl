@group(3) @binding(0) var previous_trace_front: texture_2d_array<f32>;

// Only clear air and optically thick, depth-coherent interiors are eligible
// for sparse sampling. Mixed surface stops are already always traced.
fn cloud_needs_current(uv: vec2<f32>) -> bool {
    if cloud.temporal.x == 0u { return true; }
    let eye = atmosphere.camera_altitude.xyz;
    let hit = cloud.inverse_raster * vec4(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
    let ray = normalize(hit.xyz / hit.w - eye);
    let sky = cloud.previous_raster * vec4(ray, 0.0);
    let size = vec2<f32>(cloud.active_extent);
    let limit = vec2<i32>(cloud.active_extent) - 1;
    let sky_uv = sky.xy / max(sky.w, 1e-8) * vec2(0.5, -0.5) + 0.5;
    if sky.w <= 0.0 || any(sky_uv < vec2(0.0)) || any(sky_uv >= vec2(1.0)) { return true; }
    let guess = textureLoad(previous_trace_front, vec2<i32>(sky_uv * size), 0, 0);
    if guess.w >= 0.0 { return true; }
    let point = select(vec4(ray, 0.0), vec4(eye + ray * (1000.0 * guess.x)
        - vec3(cloud.drift.z, 0.0, cloud.drift.w), 1.0), guess.y > 0.0);
    let clip = cloud.previous_raster * point;
    let reprojected = (clip.xy / max(clip.w, 1e-8) * vec2(0.5, -0.5) + 0.5) * size - 0.5;
    let at = vec2<i32>(floor(reprojected));
    if clip.w <= 0.0 || any(at < vec2(0)) || any(at >= limit) { return true; }
    let radius = i32(cloud.temporal.z) - 1;
    for (var corner = 0u; corner < 4u; corner++) {
        let delta = select(vec2(-radius), vec2(radius + 1), vec2(corner & 1u, corner >> 1u) != vec2(0u));
        let tap = textureLoad(previous_trace_front, clamp(at + delta, vec2(0), limit), 0, 0);
        if tap.w >= 0.0 { return true; }
        if guess.y == 0.0 {
            if tap.y > 0.0 { return true; }
        } else if guess.y < 0.92 || tap.y < 0.92
            || abs(guess.x - tap.x) > max(0.25, 0.08 * guess.x) {
            return true;
        }
    }
    return false;
}
