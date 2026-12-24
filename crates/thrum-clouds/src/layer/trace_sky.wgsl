@compute @workgroup_size(8,8)
fn trace_sky(@builtin(global_invocation_id) id:vec3<u32>, @builtin(workgroup_id) group:vec3<u32>,
             @builtin(num_workgroups) groups:vec3<u32>, @builtin(local_invocation_index) lane:u32) {
    let size=cloud.active_extent;
    // A frame that traces everything has a lattice of every block.
    let stride=select(cloud.temporal.z,1u,cloud.temporal.w!=0u);
    let phase_index = cloud.temporal.y % (stride * stride);
    var texel = id.xy * stride + vec2(phase_index % stride, phase_index / stride);
    // The groups after the lattice trace the blocks whose retained stops the
    // surface pass rejected. In this dispatch their long rays overlap the sky's
    // instead of the frame waiting on them in a pass of their own.
    let lattice_rows = (size.y + 8u * stride - 1u) / (8u * stride);
    let listed = group.y >= lattice_rows;
    if listed { texel = cloud_land_listed(((group.y - lattice_rows) * groups.x + group.x) * 64u + lane); }
    if any(texel >= size) { return; }
    // Land and mixed blocks share the sky's rotating phase, in the same
    // compact dispatch, so no idle lane waits on a traced neighbour.
    let depths = cloud_block_depths(scene_depth, texel);
    let all_sky = !listed && all(depths == vec4(0.0));
    // The cost attribution's land-off arm (fourth camera word 2).
    if RUNTIME_CHOICES && !listed && !all_sky && cloud.previous_camera.w == 2.0 { return; }
    // One call: the compiler copies the whole march out at each.
    trace_texel(texel, depths, all_sky);
}
