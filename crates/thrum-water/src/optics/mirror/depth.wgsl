fn mirror_load_depth(image: texture_2d_array<f32>, pixel: vec2<i32>, slot: i32) -> f32 {
    return textureLoad(image, pixel, slot, 0).x;
}
