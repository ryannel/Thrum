// A picture at half the size. What is in it is multiplied by how much of a texel is plant, so the mean
// of four is right.
@group(0) @binding(0) var whole_colour: texture_2d<f32>;
@group(0) @binding(1) var whole_shape: texture_2d<f32>;

@vertex fn halve_vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    return vec4(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

struct Halved {
    @location(0) colour: vec4<f32>,
    @location(1) shape: vec4<f32>,
}

@fragment fn halve(@builtin(position) at: vec4<f32>) -> Halved {
    let first = vec2<i32>(at.xy) * 2;
    var sum = Halved(vec4(0.0), vec4(0.0));
    for (var index = 0; index < 4; index++) {
        let texel = first + vec2(index & 1, index >> 1);
        sum.colour += textureLoad(whole_colour, texel, 0) * 0.25;
        sum.shape += textureLoad(whole_shape, texel, 0) * 0.25;
    }
    return sum;
}
