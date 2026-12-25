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
    let span = cloud_span(id.xy, depths, false);
    if !span.marches { return; }
    // A rejected block, or every block when the history is invalid, joins the
    // list the phase dispatch traces, so its march neither holds a SIMD group
    // of kept blocks nor runs alone. A diagnostic traces them all (`land_arm`).
    let keep = (cloud.temporal.x == 1u || cloud.temporal.x == 2u) && cloud.temporal.w == 0u && cloud.previous_camera.w == 0.0;
    if !keep || !cloud_land_carry(id.xy, depths, select(span.distances, vec4(0.0), span.sky), span.camera) {
        cloud_land_defer(id.xy);
    }
}
