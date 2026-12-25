const VOLUME_FORWARD_INTERVALS: u32 = 8u;

fn volume_bank_sample(
    volume: texture_2d_array<f32>,
    distance_metres: f32,
    uv: vec2<f32>,
    bank_base: u32,
) -> vec4<f32> {
    let distance = min(32000.0, distance_metres);
    let coordinate = volume_grid_coordinate(distance, VOLUME_RESOLVE_INTERVALS);
    let low = min(VOLUME_RESOLVE_INTERVALS - 1u, u32(floor(coordinate)));
    let high = low + 1u;
    let first_distance = volume_grid_distance(low, VOLUME_RESOLVE_INTERVALS);
    let second_distance = volume_grid_distance(high, VOLUME_RESOLVE_INTERVALS);
    let blend = clamp((distance - first_distance) / max(0.001, second_distance - first_distance), 0.0, 1.0);
    return mix(
        textureSampleLevel(volume, aerial_sampler, uv, i32(bank_base + low), 0.0),
        textureSampleLevel(volume, aerial_sampler, uv, i32(bank_base + high), 0.0),
        blend);
}

// Compare projected strides in the plane normal to sunlight. For a
// quadratic grid with end D and N steps, the local stride at range
// s is 2 sqrt(s D)/N. The footprint of a column grows linearly with
// s. The least favourable ratio for the volume occurs at the hit.
fn volume_sun_weight(d: f32, ray: vec3<f32>) -> f32 {
    let inv = aerial_frame.inverse_view_projection;
    let eye = aerial_frame.camera_altitude.xyz;
    let centre = inv[3].xyz - eye * inv[3].w;
    let pitch = (inv[1].xyz - eye * inv[1].w) * (2.0 / f32(textureDimensions(aerial_scatter).y));
    let angular = dot(pitch, pitch) / max(1e-12, dot(centre, centre));
    let c = cross(ray, aerial_frame.sun_lux.xyz);
    let sideways = dot(c, c);
    let pixel = 2.0 / f32(VOLUME_FORWARD_INTERVALS);
    // Three Sun samples per near interval. The fixed forward banks
    // determine the comparison even during a double-depth diagnostic.
    let cell = 2.0 / (3.0 * f32(VOLUME_RESOLVE_INTERVALS / 2u));
    var span = angular + sideways * cell * cell * VOLUME_NEAR_DISTANCE / d;
    if VOLUME_LOG_DEPTH {
        // Do not lower the opaque blocker guard when the density grid
        // gets finer. A neighbouring column can still see beyond the
        // receiver. Increase the guard where the new spacing is wider.
        let stride = (0.5 * log(2.0) * VOLUME_OCTAVES) * (1.0 + VOLUME_OFFSET / d);
        span = max(span, angular + sideways * cell * cell * stride * stride);
    }
    return smoothstep(4.0, 16.0, sideways * pixel * pixel / max(1e-12, span));
}

fn aerial_colour(colour: vec3<f32>, world_position: vec3<f32>, screen_position: vec4<f32>) -> vec3<f32> {
    let camera = aerial_frame.camera_altitude.xyz;
    let offset = world_position - camera;
    let raw_distance = length(offset);
    let distance = min(32000.0, raw_distance);
    let uv = aerial_uv(screen_position);
    let edge = aerial_within(distance, uv);
    // Shadows reach no further than the volume.
    let end = aerial_beyond(edge, raw_distance, uv);
    let more = end.scatter.rgb - edge.scatter.rgb;
    let bank_base = volume_base_intervals(textureNumLayers(aerial_scatter)) + 2u;
    let m = volume_bank_sample(aerial_transmittance, distance, uv, bank_base);
    let m_end = m.rgb;
    let u_end = volume_bank_sample(aerial_scatter, distance, uv, bank_base).rgb;
    if distance <= 1e-4 || dot(u_end, u_end) <= 1e-12 {
        return composite_aerial(end, colour, m_end + u_end + more);
    }
    let direction = offset / raw_distance;
    // The volume and the fragment both see the mapped Sun. Close to
    // its direction a neighbouring column can see past a thin trunk.
    // Across the light one pixel step can span an entire tree shadow.
    // Use the finer integral there as mist becomes the main attenuator.
    var from_grid = 0.0;
    var split = 0.0;
    if VOLUME_MAPPED_SUN && m.a > 0.0 {
        let share = m.a / max(0.001, 1.0 - edge.transmission.g);
        split = smoothstep(0.0, 0.5, share);
        from_grid = split * volume_sun_weight(distance, direction);
        if from_grid >= 1.0 {
            return composite_aerial(end, colour, end.scatter.rgb);
        }
    }
    // Inside the narrow cone and at close range split each interval
    // along this exact pixel ray. Move the extra boundary continuously
    // out of the near endpoint as the mist forms.
    let steps = select(VOLUME_FORWARD_INTERVALS, 2u * VOLUME_FORWARD_INTERVALS, split > 0.0);
    var direct = vec3(0.0);
    var u_prev = vec3(0.0);
    var prev_distance = 0.0;
    for (var i = 1u; i <= steps; i++) {
        let extra = steps > VOLUME_FORWARD_INTERVALS && (i & 1u) != 0u;
        let edge = select(f32(i), f32(i - 1u) + split, extra);
        let fraction = edge / f32(steps);
        // A quadratic partition leaves almost twice the mean spacing
        // next to the hit. In mist use equal lengths to resolve thin
        // shadows there. Grow the partition with the extra boundaries.
        let point = distance * fraction;
        let range = mix(point * fraction, point, split);
        let next_distance = select(range, distance, i == steps);
        if next_distance <= prev_distance { continue; }
        let u_cur = select(
            volume_bank_sample(aerial_scatter, next_distance, uv, bank_base).rgb,
            u_end,
            i == steps);
        let delta_u = u_cur - u_prev;
        let mid_distance = 0.5 * (prev_distance + next_distance);
        let sample_point = camera + direction * mid_distance;
        let vis = forward_air_sun_visibility(sample_point, mid_distance);
        direct += delta_u * vis;
        u_prev = u_cur;
        prev_distance = next_distance;
    }
    return composite_aerial(end, colour, mix(m_end + direct + more, end.scatter.rgb, from_grid));
}
