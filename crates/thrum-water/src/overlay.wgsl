fn field_signed(value: f32) -> vec3<f32> {
    let cold = vec3(0.05, 0.30, 0.96);
    let warm = vec3(1.0, 0.26, 0.04);
    return mix(vec3(0.09), select(cold, warm, value > 0.0), sqrt(clamp(abs(value), 0.0, 1.0)));
}

@fragment fn water_field_overlay(input: VertexOut) -> @location(0) vec4<f32> {
    let row = surface_pixel(input.rest, input.body);
    var colour: vec3<f32>;
    switch water.overlay.x {
        case 1u: {
            let hue = fract(f32(input.body) * 0.618 + vec3(0.05, 0.38, 0.72));
            colour = vec3(0.12) + 0.7 * abs(2.0 * hue - 1.0);
        }
        case 2u: {
            let depth = max(0.0, row.level - row.bed);
            let amount = clamp(log2(1.0 + depth) / 8.0, 0.0, 1.0);
            colour = mix(vec3(1.0, 0.55, 0.08), vec3(0.03, 0.16, 0.72), amount);
        }
        case 3u: {
            let flow = row.current / (1.0 + length(row.current));
            colour = vec3(0.5 + 0.5 * flow.x, 0.08, 0.5 + 0.5 * flow.y);
        }
        case 4u: {
            colour = field_signed((input.world.y - row.level) * 0.66);
        }
        case 5u: {
            colour = field_signed(2.0 * wake_at(input.rest, 0.0).x);
        }
        case 6u: {
            colour = field_signed(12.0 * overlay_variance(input));
        }
        case 7u, 8u, 9u, 10u: {
            let stock = overlay_stocks(input.world.xz, row.current)[water.overlay.x - 7u];
            colour = mix(vec3(0.035, 0.11, 0.19), vec3(0.92, 0.96, 1.0), sqrt(clamp(stock, 0.0, 1.0)));
        }
        case 11u: {
            colour = field_signed(input.breaking_face_weight);
        }
        case 12u, 13u: {
            let shore = overlay_shore(input);
            if shore.w == 0.0 || (shore.z == 0.0 && water.overlay.x == 12u) { discard; }
            colour = field_signed(shore.x / 20.0);
            if water.overlay.x == 13u {
                colour = mix(vec3(0.08, 0.10, 0.32), vec3(1.0, 0.72, 0.12), shore.y);
            }
        }
        default: { discard; }
    }
    if !row.owned { discard; }
    return vec4(colour, 0.78);
}
