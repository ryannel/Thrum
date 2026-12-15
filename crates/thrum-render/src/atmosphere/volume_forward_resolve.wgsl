const VOLUME_FORWARD_INTERVALS: u32 = 8u;

fn volume_bank_sample(
    volume: texture_2d_array<f32>,
    distance_metres: f32,
    uv: vec2<f32>,
    bank_base: u32,
) -> vec3<f32> {
    let distance = min(32000.0, distance_metres);
    let coordinate = volume_grid_coordinate(distance, VOLUME_RESOLVE_INTERVALS);
    let low = min(VOLUME_RESOLVE_INTERVALS - 1u, u32(floor(coordinate)));
    let high = low + 1u;
    let first_distance = volume_grid_distance(low, VOLUME_RESOLVE_INTERVALS);
    let second_distance = volume_grid_distance(high, VOLUME_RESOLVE_INTERVALS);
    let blend = clamp((distance - first_distance) / max(0.001, second_distance - first_distance), 0.0, 1.0);
    return mix(
        textureSampleLevel(volume, aerial_sampler, uv, i32(bank_base + low), 0.0).rgb,
        textureSampleLevel(volume, aerial_sampler, uv, i32(bank_base + high), 0.0).rgb,
        blend);
}

fn aerial_colour(colour: vec3<f32>, world_position: vec3<f32>, screen_position: vec4<f32>) -> vec3<f32> {
    let camera = aerial_frame.camera_altitude.xyz;
    let offset = world_position - camera;
    let raw_distance = length(offset);
    let distance = min(32000.0, raw_distance);
    let uv = aerial_uv(screen_position);
    let end = aerial_sample(distance, uv);
    let bank_base = volume_base_intervals(textureNumLayers(aerial_scatter)) + 2u;
    let m_end = volume_bank_sample(aerial_transmittance, distance, uv, bank_base);
    let u_end = volume_bank_sample(aerial_scatter, distance, uv, bank_base);
    if distance <= 1e-4 || dot(u_end, u_end) <= 1e-12 {
        return composite_aerial(end, colour, m_end + u_end);
    }
    let direction = offset / raw_distance;
    var direct = vec3(0.0);
    var u_prev = vec3(0.0);
    var prev_distance = 0.0;
    for (var i = 1u; i <= VOLUME_FORWARD_INTERVALS; i++) {
        let fraction = f32(i) / f32(VOLUME_FORWARD_INTERVALS);
        let next_distance = select(distance * fraction * fraction, distance, i == VOLUME_FORWARD_INTERVALS);
        let u_cur = select(
            volume_bank_sample(aerial_scatter, next_distance, uv, bank_base),
            u_end,
            i == VOLUME_FORWARD_INTERVALS);
        let delta_u = u_cur - u_prev;
        let mid_distance = 0.5 * (prev_distance + next_distance);
        let sample_point = camera + direction * mid_distance;
        let vis = forward_air_sun_visibility(sample_point, mid_distance);
        direct += delta_u * vis;
        u_prev = u_cur;
        prev_distance = next_distance;
    }
    return composite_aerial(end, colour, m_end + direct);
}
