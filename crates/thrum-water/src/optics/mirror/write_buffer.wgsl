fn mirror_store_depth(pixel: vec2<u32>, depth: f32) {
    let size = textureDimensions(base_colour);
    mirror_output.depth[(output_layer.x * size.y + pixel.y) * size.x + pixel.x] = depth;
}
