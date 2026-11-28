@group(3) @binding(15) var<storage, read_write> fall_gather_inputs: array<vec4<f32>>;

fn record_fall_gather(pixel: vec2<u32>, colour: vec4<f32>, depth: f32) {
    let at = 2u * (pixel.y * textureDimensions(opaque_colour).x + pixel.x);
    if at + 1u < arrayLength(&fall_gather_inputs) {
        fall_gather_inputs[at] = colour;
        fall_gather_inputs[at + 1u] = vec4(depth, 0.0, 0.0, 1.0);
    }
}
