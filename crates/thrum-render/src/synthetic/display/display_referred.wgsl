@group(0) @binding(0) var scene: texture_2d<f32>;

@vertex fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let positions = array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    return vec4(positions[index], 0.0, 1.0);
}

@fragment fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let linear = textureLoad(scene, vec2<i32>(position.xy), 0).rgb;
    return vec4(srgb_encode(clamp(linear, vec3(0.0), vec3(1.0))), 1.0);
}

// The largest dither a lit 2D scene adds before the 8-bit rounding, in codes. A
// colour stored exactly as a code keeps 0.46 of a code after the half-float scene
// target (RENDER-2D mechanism 10), so this leaves every such code as it was.
const LIT_DITHER_CODES: f32 = 0.45;

// One uniform value in [0, 1) per pixel (PCG, Jarzynski and Olano 2020), fixed so
// captures stay deterministic.
fn pixel_noise(pixel: vec2<u32>) -> f32 {
    var v = pixel * 1664525u + 1013904223u;
    v.x += v.y * 1664525u;
    v.y += v.x * 1664525u;
    v = v ^ (v >> vec2(16u));
    v.x += v.y * 1664525u;
    return f32(v.x >> 8u) * (1.0 / 16777216.0);
}

// A lit scene's transfer: a falloff across a dark floor would band at 8 bits.
@fragment fn dithered_fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let linear = textureLoad(scene, vec2<i32>(position.xy), 0).rgb;
    let encoded = srgb_encode(clamp(linear, vec3(0.0), vec3(1.0)));
    let noise = (2.0 * pixel_noise(vec2<u32>(position.xy)) - 1.0) * LIT_DITHER_CODES / 255.0;
    return vec4(encoded + vec3(noise), 1.0);
}

// Current display headroom and the greatest stored half-float at or below it.
@group(1) @binding(0) var<uniform> edr_headroom: vec2<f32>;

@fragment fn float_fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let linear = textureLoad(scene, vec2<i32>(position.xy), 0).rgb;
    return vec4(min(linear, vec3(edr_headroom.y)), 1.0);
}
