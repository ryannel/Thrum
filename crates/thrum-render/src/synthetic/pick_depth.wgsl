@group(0) @binding(0) var solid: texture_depth_2d;
@group(0) @binding(1) var<uniform> pixel: vec4<u32>;
@group(0) @binding(2) var<storage, read_write> held: vec4<f32>;
@compute @workgroup_size(1)
fn hold() {
    held = vec4(textureLoad(solid, pixel.xy, 0), 0.0, 0.0, 0.0);
}
