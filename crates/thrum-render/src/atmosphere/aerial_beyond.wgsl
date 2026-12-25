// The air past the end of a volume. A volume holds what is nearer than 32 km, and land goes on to the
// horizon. The rest of a ray to land is the air between two heights along a straight and level world,
// which the vertical columns of the transmittance chart give. The light of that air is a part of what
// the whole rest of the ray sends, as large as the part of it that the land leaves to see. So haze only
// grows with distance, and at the horizon it is the sky's own.
fn aerial_direction(uv: vec2<f32>) -> vec3<f32> {
    let ndc = vec2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let far = aerial_frame.inverse_view_projection * vec4(ndc, 0.0, 1.0);
    return normalize(far.xyz / far.w - aerial_frame.camera_altitude.xyz);
}

// The share of light that a straight way through level air lets by.
fn aerial_passes(from_height: f32, to_height: f32, way: f32) -> vec3<f32> {
    // A way that hardly climbs is that of the air round its middle.
    let half = max(0.5 * abs(to_height - from_height), 50.0);
    let middle = clamp(0.5 * (from_height + to_height), half, max(half, H - half));
    let low = sample_sun_transmittance(middle - half, 1.0, surface_transmittance, aerial_sampler);
    let high = sample_sun_transmittance(middle + half, 1.0, surface_transmittance, aerial_sampler);
    return pow(clamp(low / max(high, vec3(1e-20)), vec3(1e-20), vec3(1.0)), vec3(way / (2.0 * half)));
}

// `edge` is the volume's end, and `beyond` the layer that holds the light of all the air past it.
fn aerial_continued(edge: AerialSample, distance: f32, uv: vec2<f32>, beyond: i32) -> AerialSample {
    if distance <= 32000.0 { return edge; }
    let direction = aerial_direction(uv);
    let height = aerial_frame.camera_altitude.w;
    let start = height + direction.y * 32000.0;
    let passes = aerial_passes(start, height + direction.y * distance, distance - 32000.0);
    // What the whole rest of the ray lets by: to the ground of a level world, or out of the air where the
    // sky's round Earth has left the ray above its horizon. Both hold between the two horizons.
    var all = vec3(0.0);
    if !blocked(height, direction.y) {
        let there = vec3(0.0, height, 0.0) + direction * 32000.0;
        all = sample_sun_transmittance(min(altitude(there), H), dot(normalize(there + vec3(0.0, R, 0.0)), direction),
            surface_transmittance, aerial_sampler);
    }
    if direction.y < 0.0 {
        let ground = -height / direction.y;
        all = max(all, aerial_passes(start, 0.0, max(ground - 32000.0, 0.0)));
    }
    let part = clamp((vec3(1.0) - passes) / max(vec3(1.0) - all, vec3(1e-4)), vec3(0.0), vec3(1.0));
    let light = textureSampleLevel(aerial_transmittance, aerial_sampler, uv, beyond, 0.0).rgb;
    let scatter = edge.scatter.rgb + edge.transmission * light * part;
    let luminance = vec3<f32>(0.2126, 0.7152, 0.0722);
    let grown = dot(scatter, luminance) / max(dot(edge.scatter.rgb, luminance), 1e-20);
    let night = 1.0 + edge.transmission.g * (1.0 - max(passes.g, all.g)) / max(1.0 - edge.transmission.g, 1e-4);
    return AerialSample(vec4(scatter, edge.scatter.a * grown), edge.transmission * passes, edge.night * night);
}
