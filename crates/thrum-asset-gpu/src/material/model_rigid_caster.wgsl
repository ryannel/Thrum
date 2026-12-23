// The masked caster's vertices, after shadow.wgsl's view and position.
@vertex fn masked_vertex(
    @location(0) position: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) model_x: vec4<f32>,
    @location(4) model_y: vec4<f32>,
    @location(5) model_z: vec4<f32>,
    @location(6) model_w: vec4<f32>,
) -> MaskedCaster {
    let model = mat4x4(model_x, model_y, model_z, model_w);
    return MaskedCaster(caster_position(position, model), uv);
}
