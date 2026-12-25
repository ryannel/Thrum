// The scene without a lens: one exact fp16 texel, with no filtering, and the colour as it is.
fn picture_scene(at: vec2<f32>, pixel: vec2<i32>) -> vec3<f32> {
    return textureLoad(scene, pixel, 0).rgb;
}

fn picture_film(colour: vec3<f32>, at: vec2<f32>) -> vec3<f32> {
    return colour;
}
