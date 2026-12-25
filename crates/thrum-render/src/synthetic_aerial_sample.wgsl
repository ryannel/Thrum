// The air to a place no further than the volume's end.
fn aerial_within(distance_metres: f32, uv: vec2<f32>) -> AerialSample {
    let distance = min(32000.0, distance_metres);
    let coordinate = sqrt(distance / 32000.0) * f32(AERIAL_INTERVALS);
    let low = min(AERIAL_INTERVALS - 1u, u32(floor(coordinate)));
    let high = low + 1u;
    let first_distance = 32000.0 * pow(f32(low) / f32(AERIAL_INTERVALS), 2.0);
    let second_distance = 32000.0 * pow(f32(high) / f32(AERIAL_INTERVALS), 2.0);
    let blend = clamp((distance - first_distance) / max(0.001, second_distance - first_distance), 0.0, 1.0);
    let scatter = mix(
        textureSampleLevel(aerial_scatter, aerial_sampler, uv, i32(low), 0.0),
        textureSampleLevel(aerial_scatter, aerial_sampler, uv, i32(high), 0.0),
        blend);
    let transmission = mix(
        textureSampleLevel(aerial_transmittance, aerial_sampler, uv, i32(low), 0.0),
        textureSampleLevel(aerial_transmittance, aerial_sampler, uv, i32(high), 0.0),
        blend);
    return AerialSample(scatter, transmission.rgb, transmission.a / NIGHT_LUT_GAIN);
}

fn aerial_sample(distance_metres: f32, uv: vec2<f32>) -> AerialSample {
    return aerial_beyond(aerial_within(distance_metres, uv), distance_metres, uv);
}

fn aerial_beyond(edge: AerialSample, distance: f32, uv: vec2<f32>) -> AerialSample {
    return aerial_continued(edge, distance, uv, i32(AERIAL_INTERVALS + 1u));
}
