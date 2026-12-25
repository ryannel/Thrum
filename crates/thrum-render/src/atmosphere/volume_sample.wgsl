fn volume_base_intervals(total_layers: u32) -> u32 {
    return total_layers - 2u - select(0u, VOLUME_RESOLVE_BANK_LAYERS, (total_layers & 1u) != 0u);
}

// The air to a place no further than the volume's end.
fn aerial_within(distance_metres: f32, uv: vec2<f32>) -> AerialSample {
    let distance = min(32000.0, distance_metres);
    let layers = volume_base_intervals(textureNumLayers(aerial_scatter));
    let coordinate = volume_grid_coordinate(distance, layers);
    let low = min(layers - 1u, u32(floor(coordinate)));
    let high = low + 1u;
    let first_distance = volume_grid_distance(low, layers);
    let second_distance = volume_grid_distance(high, layers);
    let blend = clamp((distance - first_distance) / max(0.001, second_distance - first_distance), 0.0, 1.0);
    let scatter = mix(
        textureSampleLevel(aerial_scatter, aerial_sampler, uv, i32(low), 0.0),
        textureSampleLevel(aerial_scatter, aerial_sampler, uv, i32(high), 0.0),
        blend);
    let transmission = mix(
        textureSampleLevel(aerial_transmittance, aerial_sampler, uv, i32(low), 0.0),
        textureSampleLevel(aerial_transmittance, aerial_sampler, uv, i32(high), 0.0),
        blend);
    return AerialSample(scatter, transmission.rgb, transmission.a / NIGHT_LUT_GAIN + scatter.a);
}

fn aerial_sample(distance_metres: f32, uv: vec2<f32>) -> AerialSample {
    return aerial_beyond(aerial_within(distance_metres, uv), distance_metres, uv);
}

fn aerial_beyond(edge: AerialSample, distance: f32, uv: vec2<f32>) -> AerialSample {
    if distance <= 32000.0 { return edge; }
    return aerial_continued(edge, distance, uv, i32(volume_base_intervals(textureNumLayers(aerial_scatter)) + 1u));
}
