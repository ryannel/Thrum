@group(3) @binding(4) var<storage, read> far_pairs: array<FarPair>;
@group(3) @binding(5) var pose_rows: texture_2d<f32>;

@vertex fn skin_forward(input: SkinInput, @builtin(instance_index) index: u32) -> VertexOutput {
    let pair = far_pairs[index];
    if pair.current.clip.y == 0u { return VertexOutput(); }
    let skin = far_skin(input, pair.current);
    let point = vec4(input.position, 1.0);
    let valid = pair.previous.clip.y != 0u;
    var output = cooked_vertex_at(view, (skin*point).xyz, skin_octahedral(skin_normal(skin,input.normal)),
        input.uv, pair.current.model, u32(valid));
    if valid {
        let old = pair.previous.model * vec4((far_skin(input,pair.previous)*point).xyz,1.0);
        output.clip_delta = view.previous_view_proj * old - output.current_clip;
    }
    return output;
}
