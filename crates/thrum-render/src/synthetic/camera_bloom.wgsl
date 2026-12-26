//! HDR lens bloom (Jimenez 2014): the picture's light, limited and halved, then a chain of 13-tap
//! downsamples and one of 9-tap tent upsamples. The display pass adds what they gather to the picture.
//! Follows `camera_bloom/source.wgsl`.

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> VertexOut {
    let x = f32((index << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(index & 2u) * 2.0 - 1.0;
    var out: VertexOut;
    out.position = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

// Below this luminance the limit takes next to nothing, even from the brightest texel that can hide in
// an average of sixteen.
const GLOW_PLAIN: f32 = GLOW_SOURCE_LIMIT / 400.0;

/// The full picture at half its size: four texels a side, weighed 1, 3, 3 and 1. Four filtered samples
/// give that at once. Where one of them is bright each texel is read and limited before it is averaged,
/// so the display can take back exactly what the glow received.
@fragment
fn prefilter_fragment(in: VertexOut) -> @location(0) vec4<f32> {
    let extent = textureDimensions(src_tex);
    let texel = 1.0 / vec2<f32>(extent);
    var sum = vec3<f32>(0.0);
    var brightest = 0.0;
    for (var i = 0; i < 4; i++) {
        let side = vec2<f32>(f32(i & 1), f32(i >> 1u)) * 1.5 - 0.75;
        let light = sanitize_rgb(textureSampleLevel(src_tex, linear_sampler, in.uv + side * texel, 0.0).rgb);
        brightest = max(brightest, dot(light, vec3<f32>(0.2126, 0.7152, 0.0722)));
        sum += glow_source(light);
    }
    if brightest < GLOW_PLAIN {
        return vec4<f32>(sum * 0.25, 1.0);
    }
    let size = vec2<i32>(extent);
    let centre = in.uv * vec2<f32>(size) - 0.5;
    let first = vec2<i32>(floor(centre)) - 1;
    sum = vec3<f32>(0.0);
    var weights = 0.0;
    for (var i = 0; i < 16; i++) {
        let at = first + vec2<i32>(i & 3, i >> 2u);
        let away = max(vec2<f32>(0.0), 2.0 - abs(vec2<f32>(at) - centre));
        // Mirror past the border, as the sampler does.
        let low = select(at, -1 - at, at < vec2<i32>(0));
        let inside = select(low, 2 * size - 1 - low, low >= size);
        let weight = away.x * away.y;
        sum += weight * glow_source(textureLoad(src_tex, clamp(inside, vec2<i32>(0), size - 1), 0).rgb);
        weights += weight;
    }
    return vec4<f32>(sum / weights, 1.0);
}

@fragment
fn downsample_fragment(in: VertexOut) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(src_tex));
    let uv = in.uv;
    let x = texel.x;
    let y = texel.y;

    let a = sanitize_rgb(textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(-2.0 * x, -2.0 * y), 0.0).rgb);
    let b = sanitize_rgb(textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(0.0, -2.0 * y), 0.0).rgb);
    let c = sanitize_rgb(textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(2.0 * x, -2.0 * y), 0.0).rgb);

    let d = sanitize_rgb(textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(-x, -y), 0.0).rgb);
    let e = sanitize_rgb(textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(x, -y), 0.0).rgb);

    let f = sanitize_rgb(textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(-2.0 * x, 0.0), 0.0).rgb);
    let g = sanitize_rgb(textureSampleLevel(src_tex, linear_sampler, uv, 0.0).rgb);
    let h = sanitize_rgb(textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(2.0 * x, 0.0), 0.0).rgb);

    let i = sanitize_rgb(textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(-x, y), 0.0).rgb);
    let j = sanitize_rgb(textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(x, y), 0.0).rgb);

    let k = sanitize_rgb(textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(-2.0 * x, 2.0 * y), 0.0).rgb);
    let l = sanitize_rgb(textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(0.0, 2.0 * y), 0.0).rgb);
    let m = sanitize_rgb(textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(2.0 * x, 2.0 * y), 0.0).rgb);

    let sum = (d + e + i + j) * 0.125
        + (b + f + h + l) * 0.0625
        + (a + c + k + m) * 0.03125
        + g * 0.125;
    return vec4<f32>(sum, 1.0);
}

fn tent_sample(uv: vec2<f32>) -> vec3<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(src_tex));
    let x = texel.x;
    let y = texel.y;

    let a = textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(-x, -y), 0.0).rgb;
    let b = textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(0.0, -y), 0.0).rgb;
    let c = textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(x, -y), 0.0).rgb;

    let d = textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(-x, 0.0), 0.0).rgb;
    let e = textureSampleLevel(src_tex, linear_sampler, uv, 0.0).rgb;
    let f = textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(x, 0.0), 0.0).rgb;

    let g = textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(-x, y), 0.0).rgb;
    let h = textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(0.0, y), 0.0).rgb;
    let i = textureSampleLevel(src_tex, linear_sampler, uv + vec2<f32>(x, y), 0.0).rgb;

    return (e * 4.0 + (b + d + f + h) * 2.0 + (a + c + g + i)) * (1.0 / 16.0);
}

@fragment
fn upsample_fragment(in: VertexOut) -> @location(0) vec4<f32> {
    return vec4<f32>(tent_sample(in.uv), 1.0);
}
