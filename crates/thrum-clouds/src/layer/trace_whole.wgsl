@compute @workgroup_size(8,8)
fn trace(@builtin(global_invocation_id) id:vec3<u32>) {
    let size=cloud.active_extent;
    let stride=cloud.temporal.z;
    let phase_index = cloud.temporal.y % (stride * stride);
    let offset = vec2(phase_index % stride, phase_index / stride);
    // Dispatch just the current phase of a sparse trace. This visits the
    // same texels as a full dispatch with skipped lanes, without idle groups.
    let texel=select(id.xy*stride+offset,id.xy,cloud.temporal.w!=0u);
    if any(texel>=size) {return;}
    trace_texel(texel, vec4(0.0), false);
}
