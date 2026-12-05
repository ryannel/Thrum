struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

struct Output {
    @location(0) colour: vec4<f32>,
    @location(1) motion: vec2<f32>,
    @location(2) reactive: f32,
}

@vertex fn vertex(@builtin(vertex_index) vertex_id: u32) -> VertexOutput {
    let uv = vec2(f32((vertex_id << 1u) & 2u), f32(vertex_id & 2u));
    return VertexOutput(vec4(uv * 2.0 - 1.0, 0.0, 1.0), uv);
}

@fragment fn fragment(input: VertexOutput) -> Output {
    // Each half of the 160 by 90 target is one dense line across the
    // caster, at one receiver height. The scan does not assume the raster
    // puts the projected shadow edge at a particular world coordinate.
    let pixel = vec2<u32>(input.clip.xy);
    let sample = (pixel.y % 45u) * 160u + pixel.x;
    let x = -1.5 + 3.0 * (f32(sample) + 0.5) / 7200.0;
    let surface = select(0.0, -0.15, pixel.y >= 45u);
    let point = vec3(x, surface, 0.0);
    let direct = point_sun_visibility(point) * 0.6;
    let resolved = point_sun_visibility_footprint(point) * 0.6;
    return Output(vec4(direct, resolved, 0.0, 1.0), vec2(0.0), 0.0);
}
