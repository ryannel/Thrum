@group(3) @binding(4) var<storage, read> skin_instance: SkinInstance;

struct DeformedInput {
    @location(0) position: vec3<f32>,
    @location(1) previous_position: vec3<f32>,
    @location(2) oct_normal: vec2<f32>,
    @location(3) uv: vec2<f32>,
}

@vertex fn skin_forward(input: DeformedInput) -> VertexOutput {
    let valid = skin_instance.flags.x != 0u;
    var output = cooked_vertex_at(
        view,
        input.position,
        input.oct_normal,
        input.uv,
        skin_instance.current_model,
        skin_instance.flags.x,
    );
    if valid {
        let old_world = skin_instance.history_model * vec4(input.previous_position, 1.0);
        output.clip_delta = view.previous_view_proj * old_world - output.current_clip;
    }
    return output;
}
