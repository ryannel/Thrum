// After the waterfall composite, opaque alpha also carries fall coverage.
@compute @workgroup_size(8, 8)
fn gather_falls(@builtin(global_invocation_id) id: vec3<u32>) {
    capture_water(id.xy, true);
}
