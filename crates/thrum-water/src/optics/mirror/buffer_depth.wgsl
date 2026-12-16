// When texture slots run out, the colour array supplies the common stride.
// Bounds match the out-of-range zero read on the sampled path.
fn mirror_load_depth(image: texture_2d_array<f32>, pixel: vec2<i32>, slot: i32) -> f32 {
    let size = textureDimensions(image, 0);
    if any(pixel < vec2(0)) || any(vec2<u32>(pixel) >= size) { return 0.0; }
    return mirrors.depth[(u32(slot) * size.y + u32(pixel.y)) * size.x + u32(pixel.x)];
}

fn mirror_light(
    slot: i32, surface: vec3<f32>, surface_normal: vec3<f32>, moments: vec3<f32>, depth: f32,
    minimum_band_lod: f32,
) -> vec4<f32> {
    return mirror_light_from(mirror_colour,slot,surface,surface_normal,moments,depth,minimum_band_lod);
}
