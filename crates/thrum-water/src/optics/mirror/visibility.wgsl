@group(1) @binding(0) var opaque_depth: texture_depth_2d;
@group(2) @binding(0) var<storage, read_write> depths: array<f32>;
@group(2) @binding(1) var<uniform> extent: vec2<u32>;

@compute @workgroup_size(8, 6)
fn sample_opaque(@builtin(global_invocation_id) id: vec3<u32>) {
    // Use the raster viewport, not the attachment's capacity. The CPU casts
    // the corresponding ray through this texel's center in the source view.
    let pixel = ((2u * id.xy + vec2(1u)) * extent) / (2u * GRID);
    depths[id.y * GRID.x + id.x] = textureLoad(opaque_depth, vec2<i32>(pixel), 0);
}
