@group(2) @binding(4) var base_depth: texture_storage_2d<r32float, write>;
fn mirror_store_depth(pixel: vec2<u32>, depth: f32) {
    textureStore(base_depth, pixel, vec4(depth));
}
