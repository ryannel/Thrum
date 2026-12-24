@group(0) @binding(0) var<uniform> ground_light_view_projection: mat4x4<f32>;

@vertex fn ground_caster(@builtin(vertex_index) index: u32, square: GroundPatch)
    -> @builtin(position) vec4<f32> {
    return ground_light_view_projection * vec4(ground_point(index, square).world, 1.0);
}
