// The lens's glow on the picture, in the place of no_glow.wgsl. Follows `camera_bloom/source.wgsl`.
@group(0) @binding(5) var glow: texture_2d<f32>;
@group(0) @binding(6) var glow_filter: sampler;

struct GlowParams {
    intensity: f32,
    inv_weight: f32,
    padding0: f32,
    padding1: f32,
}
@group(0) @binding(7) var<uniform> glow_params: GlowParams;

// Trade what the glow took from this texel for what it brings back, so the picture's summed light is
// what it was. Four samples half a texel out are a tent, and the picture has twice the glow's texels.
fn picture_glow(colour: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
    if glow_params.intensity <= 0.0 { return colour; }
    let part = 0.5 / vec2<f32>(textureDimensions(glow));
    let light = textureSampleLevel(glow, glow_filter, uv - part, 0.0).rgb
        + textureSampleLevel(glow, glow_filter, uv + part, 0.0).rgb
        + textureSampleLevel(glow, glow_filter, uv + vec2(part.x, -part.y), 0.0).rgb
        + textureSampleLevel(glow, glow_filter, uv + vec2(-part.x, part.y), 0.0).rgb;
    let bloom = light * 0.25 * glow_params.inv_weight;
    return max(colour + (bloom - glow_source(colour)) * glow_params.intensity, vec3(0.0));
}
