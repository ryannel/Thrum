@compute @workgroup_size(8,8)
fn trace_sky(@builtin(global_invocation_id) id:vec3<u32>, @builtin(workgroup_id) group:vec3<u32>,
             @builtin(num_workgroups) groups:vec3<u32>, @builtin(local_invocation_index) lane:u32) {
    let size=cloud.active_extent;
    let stride=cloud.temporal.z;
    let phase_index = cloud.temporal.y % (stride * stride);
    let offset = vec2(phase_index % stride, phase_index / stride);
    // The groups after the lattice trace the blocks whose retained stops the
    // surface pass rejected. In this dispatch their long rays overlap the sky's
    // instead of the frame waiting on them in a pass of their own.
    let lattice_rows = (size.y + 8u * stride - 1u) / (8u * stride);
    if group.y >= lattice_rows {
        let listed = cloud_land_listed(((group.y - lattice_rows) * groups.x + group.x) * 64u + lane);
        if listed.x != 0xffffffffu {
            trace_texel(listed, cloud_block_depths(scene_depth, listed), false, false);
        }
        return;
    }
    let texel = id.xy * stride + offset;
    if any(texel >= size) { return; }
    // Land and mixed blocks share the sky's rotating phase, in the same
    // compact dispatch, so no idle lane waits on a traced neighbour.
    let depths = cloud_block_depths(scene_depth, texel);
    let all_sky = all(depths == vec4(0.0));
    // The cost attribution's land-off arm (fourth camera word 2).
    if !all_sky && cloud.previous_camera.w == 2.0 { return; }
    trace_texel(texel, depths, all_sky, false);
}

@compute @workgroup_size(8,8)
fn trace_surface(@builtin(global_invocation_id) id:vec3<u32>) {
    let size=cloud.active_extent;
    if any(id.xy >= size) { return; }
    let depths = cloud_block_depths(scene_depth, id.xy);
    if all(depths == vec4(0.0)) { return; }
    // The phase dispatch traced this frame's lattice. Off its phase a block
    // with valid history keeps it; only a rejected block is traced out of turn.
    let stride = cloud.temporal.z;
    let phase_index = cloud.temporal.y % (stride * stride);
    let offset = vec2(phase_index % stride, phase_index / stride);
    if all(id.xy % stride == offset) { return; }
    trace_texel(id.xy, depths, false, true);
}
