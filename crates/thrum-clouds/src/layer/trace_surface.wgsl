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
    trace_texel(id.xy, depths, false);
}
