@group(1) @binding(4) var<storage, read> far_pairs: array<FarPair>;
@group(1) @binding(5) var pose_rows: texture_2d<f32>;

@group(0) @binding(0) var<uniform> light_view_projection: mat4x4<f32>;
fn skin_caster_position(input: SkinInput, index: u32) -> vec4<f32> {
    let now = far_pairs[index].current;
    if now.clip.y == 0u { return vec4(0.0); }
    return light_view_projection * now.model * vec4((far_skin(input,now)*vec4(input.position,1.0)).xyz,1.0);
}

@vertex fn skin_caster(input: SkinInput, @builtin(instance_index) index: u32) -> @builtin(position) vec4<f32> {
    return skin_caster_position(input, index);
}
