@vertex fn water_overlay_vertex(@location(0) vertex: vec4<f32>,
    @builtin(vertex_index) index: u32) -> VertexOut {
    var output = displaced_water_vertex(vertex, index, false);
    output.clip = vec4(output.current.xy, max(output.current.z, 0.0000001), output.current.w);
    return output;
}

fn field_signed(value: f32) -> vec3<f32> {
    let cold = vec3(0.05, 0.30, 0.96);
    let warm = vec3(1.0, 0.26, 0.04);
    return mix(vec3(0.09), select(cold, warm, value > 0.0), sqrt(clamp(abs(value), 0.0, 1.0)));
}

@fragment fn water_field_overlay(input: VertexOut) -> @location(0) vec4<f32> {
    let visibility = overlay_visibility(input.world);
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
            let strength = log2(1.0 + 31.0 * clamp(stock, 0.0, 1.0)) / 5.0;
            colour = mix(vec3(0.015, 0.045, 0.09), vec3(0.58, 0.97, 1.0), strength);
        }
        case 11u: {
            let index = surf_breaking_index(input.rest);
            if index <= 0.0 { discard; }
            colour = field_signed(2.0 * (index - 1.0));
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
    let view_y = normalize(view.camera_xyz_time.xyz - input.world).y;
    let depth = input.world.y - reflection_bed(input.world.xz);
    let wet = smoothstep(0.0, 0.08, depth);
    let coverage = wet * surface_opacity(row, input.world, view_y) * visibility;
    return vec4(colour * (environment_exposure.x * environment_exposure.y), 0.72 * coverage);
}
