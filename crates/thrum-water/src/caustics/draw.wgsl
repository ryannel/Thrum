struct CausticVertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) displacement_in_texels: vec2<f32>,
}

@vertex fn caustic_vertex(
    @builtin(vertex_index) vertex: u32,
    @builtin(instance_index) rung: u32,
) -> CausticVertex {
    let scale = caustic_grid_scale(rung);
    let extent = caustic_draw.window.z;
    let spacing = extent / f32(512u >> scale);
    let rest = caustic_rest(vertex, scale, spacing);
    let ray = caustic_rays[CAUSTIC_RAY_OFFSETS[scale] + vertex];
    let displacement = ray.xy + ray.zw * caustic_rung_depth(rung);
    let projected = rest + displacement;
    let clip = projected * (2.0 / extent) - 1.0;
    return CausticVertex(vec4(clip.x, -clip.y, 0.0, 1.0), displacement * (512.0 / extent));
}

@fragment fn caustic_fragment(input: CausticVertex) -> @location(0) f32 {
    let x = vec2(1.0, 0.0) - dpdxFine(input.displacement_in_texels);
    let y = vec2(0.0, 1.0) - dpdyFine(input.displacement_in_texels);
    // Each landing triangle carries the irradiance of its original area.
    // Taking the absolute determinant keeps crossings additive after a fold.
    return min(abs(x.x * y.y - x.y * y.x), 128.0);
}
