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
    let x = select(-1.0, 1.0, input.uv.x >= 0.5);
    let surface = select(-0.15, 0.0, input.uv.y >= 0.5);
    let direct = point_sun_visibility(vec3(x, surface, 0.0)) * 0.6;
    return Output(vec4(vec3(direct), 1.0), vec2(0.0), 0.0);
}
