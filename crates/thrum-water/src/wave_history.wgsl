struct AcceptedWaveSample {
    parameters: Parameters,
    camera: vec4<f32>,
}
@group(3) @binding(33) var<uniform> accepted_wave: AcceptedWaveSample;
@group(3) @binding(34) var accepted_cascades: texture_2d_array<f32>;
@group(3) @binding(35) var accepted_long: texture_2d_array<f32>;

fn accepted_band(point: vec2<f32>, band: u32) -> vec3<f32> {
    let uv = point / accepted_wave.parameters.lengths[band];
    let layer = i32(band * 5u);
    let displacement = displacement_at(accepted_cascades, uv, layer, 256, true, 0).xyz;
    let age = accepted_wave.parameters.cache[5u + band].w;
    if age == 0.0 { return displacement; }
    return displacement + age * textureSampleLevel(accepted_cascades, periodic, uv, layer + 2, 0.0).xyz;
}

fn accepted_long_level(point: vec2<f32>, level: u32) -> vec3<f32> {
    let cache = accepted_wave.parameters.cache[level];
    let uv = (point - cache.xy) / (128.0 * cache.z);
    let layer = i32(level * 5u);
    let displacement = displacement_at(accepted_long, uv, layer, 128, false, 0).xyz;
    let age = accepted_wave.parameters.long_covariance[0].w;
    if age == 0.0 { return displacement; }
    return displacement + age * textureSampleLevel(accepted_long, bounded, uv, layer + 2, 0.0).xyz;
}

fn accepted_long_displacement(point: vec2<f32>, spacing: f32) -> vec3<f32> {
    let maximum = u32(accepted_wave.parameters.cache[1].w) - 1u;
    let distance = length(point - accepted_wave.camera.xz);
    let reach = 62.5 * accepted_wave.parameters.cache[maximum].z;
    let fade = 1.0 - smoothstep(0.5 * reach, reach, distance);
    if fade == 0.0 { return vec3(0.0); }
    let level = clamp(log2(max(max(spacing, 1.0), distance / 32.0)), 0.0, f32(maximum));
    let low = u32(floor(level));
    let blend = smoothstep(0.5, 1.0, fract(level));
    let a = accepted_long_level(point, low);
    if blend == 0.0 { return a * fade; }
    return mix(a, accepted_long_level(point, min(low + 1u, maximum)), blend) * fade;
}

fn accepted_displacement(point: vec2<f32>, spacing: f32, row: SurfaceRow, short_only: bool) -> vec3<f32> {
    let parameters = accepted_wave.parameters;
    let motion = cascade_motion(point, row.current, row.track, parameters.carriage.w, parameters.carriage.y);
    var displacement = vec3(0.0);
    if !short_only && row.gains.x > 0.0 {
        displacement = row.gains.x * accepted_long_displacement(point, spacing);
    }
    for (var band = 0u; band < 3u; band++) {
        let length = parameters.lengths[band];
        let gain = row.gains[band + 1u] * (1.0 - smoothstep(length / 128.0, length / 32.0, spacing));
        if gain > 0.0 && parameters.heights[band + 1u] > 0.0 {
            var sample = accepted_band(motion.departure, band);
            if motion.blend < 1.0 {
                sample = mix(accepted_band(motion.second, band), sample, motion.blend);
            }
            displacement += gain * sample;
        }
    }
    return displacement;
}
