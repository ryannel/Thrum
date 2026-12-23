// The Sun caster of a copy, after live.wgsl.
@group(0) @binding(0) var<uniform> light_view_projection: mat4x4<f32>;

fn live_mesh_place(row: u32, position: vec3<f32>) -> vec4<f32> {
    return light_view_projection * vec4(live_point(live_matrix(row), position), 1.0);
}

fn live_skin_place(row: u32, input: LiveSkin) -> vec4<f32> {
    let by = live_pose(live_options(row).z, input.joint, input.weight);
    return live_mesh_place(row, live_point(by, input.position));
}

@vertex fn live_mesh_caster(@location(0) position: vec3<f32>,
                            @location(7) row: u32) -> @builtin(position) vec4<f32> {
    return live_mesh_place(row, position);
}

@vertex fn live_skin_caster(input: LiveSkin,
                            @location(7) row: u32) -> @builtin(position) vec4<f32> {
    return live_skin_place(row, input);
}
