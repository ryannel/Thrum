@group(3) @binding(4) var<storage, read> skin_instance: SkinInstance;

fn skin_octahedral(normal: vec3<f32>) -> vec2<f32> {
    let n = normal / (abs(normal.x) + abs(normal.y) + abs(normal.z));
    return select((1.0 - abs(n.yx)) * select(vec2(-1.0), vec2(1.0), n.xy >= vec2(0.0)),
        n.xy, n.z >= 0.0);
}

@vertex fn skin_forward(input: SkinInput) -> VertexOutput {
    let a = skin_instance.palette[input.joint.x];
    let b = skin_instance.palette[input.joint.y];
    let c = skin_instance.palette[input.joint.z];
    let d = skin_instance.palette[input.joint.w];
    let w = input.weight;
    let transform = a.current * w.x + b.current * w.y + c.current * w.z + d.current * w.w;
    let position = vec4(input.position, 1.0);
    let deformed = transform * position;
    let valid = skin_instance.flags.x != 0u;
    var output = cooked_vertex_at(view, deformed.xyz, skin_octahedral(skin_normal(transform, input.normal)),
        input.uv, skin_instance.current_model, skin_instance.flags.x);
    if valid {
        let previous = a.previous * w.x + b.previous * w.y + c.previous * w.z + d.previous * w.w;
        let old_world = skin_instance.history_model * vec4((previous * position).xyz, 1.0);
        output.clip_delta = view.previous_view_proj * old_world - output.current_clip;
    }
    return output;
}
