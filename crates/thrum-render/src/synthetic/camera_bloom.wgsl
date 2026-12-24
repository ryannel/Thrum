//! HDR lens bloom (Jimenez 2014): limited source, 13-tap downsample, 9-tap tent
//! upsample, and energy-preserving mix into scene-linear colour at output extent.

struct BloomCompositeParams {
    intensity: f32,
    inv_weight: f32,
    padding0: f32,
    padding1: f32,
}

/// Luminance, in pre-exposed scene-linear units where white is about 1, that a texel's light
/// into the glow approaches however bright the texel is.
const GLOW_SOURCE_LIMIT: f32 = 800.0;

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var scene_tex: texture_2d<f32>;
@group(0) @binding(3) var<uniform> params: BloomCompositeParams;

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

fn sanitize_rgb(c: vec3<f32>) -> vec3<f32> {
    let finite = (c == c) & (c <= vec3<f32>(65504.0));
    return max(select(vec3<f32>(0.0), c, finite), vec3<f32>(0.0));
}

/// Light a texel gives the glow: its own colour with luminance rolled off toward
/// `GLOW_SOURCE_LIMIT`. A Sun's disc is stored thousands of times brighter than white; spread
/// whole, its glow is itself brighter than white and draws as a solid disc, and a highlight a
/// few texels wide pulses as its samples cross the texel grid.
fn glow_source(c: vec3<f32>) -> vec3<f32> {
    let colour = sanitize_rgb(c);
    let luminance = dot(colour, vec3<f32>(0.2126, 0.7152, 0.0722));
    return colour / (1.0 + luminance / GLOW_SOURCE_LIMIT);
}

/// One axis of the 13-tap filter at `d` texels from its centre. The filter is the mean of two
/// separable ones, each a row of bilinear taps: `x` has taps at -1 and 1, `y` at -2, 0 and 2.
fn axis_weights(d: f32) -> vec2<f32> {
    let tap = max(vec3<f32>(0.0), 1.0 - abs(abs(d) - vec3<f32>(1.0, 0.0, 2.0)));
    return vec2<f32>(0.5 * tap.x, 0.5 * tap.y + 0.25 * tap.z);
}

/// The 13-tap downsample of the full picture, texel by texel, so each texel is limited before
/// it is averaged and the composite can take back exactly what the pyramid received.
@fragment
fn prefilter_fragment(in: VertexOut) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(src_tex));
    let centre = in.uv * vec2<f32>(size) - 0.5;
    let first = vec2<i32>(floor(centre)) - 2;
    var columns: array<vec2<f32>, 6>;
    for (var x = 0; x < 6; x++) {
        columns[x] = 0.5 * axis_weights(f32(first.x + x) - centre.x);
    }
    let border = any(first < vec2<i32>(0)) || any(first + 5 >= size);
    var sum = vec3<f32>(0.0);
    for (var y = 0; y < 6; y++) {
        let row = axis_weights(f32(first.y + y) - centre.y);
        for (var x = 0; x < 6; x++) {
            var source = first + vec2<i32>(x, y);
            if border {
                // Mirror past the border, as the sampler does for the other levels.
                let low = select(source, -1 - source, source < vec2<i32>(0));
                let inside = select(low, 2 * size - 1 - low, low >= size);
                source = clamp(inside, vec2<i32>(0), size - 1);
            }
            sum += dot(row, columns[x]) * glow_source(textureLoad(src_tex, source, 0).rgb);
        }
    }
    return vec4<f32>(sum, 1.0);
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

@fragment
fn composite_fragment(in: VertexOut) -> @location(0) vec4<f32> {
    let coord = vec2<i32>(in.position.xy);
    let scene = textureLoad(scene_tex, coord, 0);
    if params.intensity <= 0.0 {
        return scene;
    }
    // Trade what the pyramid took from this texel for what it brings back, so the frame's summed
    // light is the input's.
    let bloom = tent_sample(in.uv) * params.inv_weight;
    let rgb = max(scene.rgb + (bloom - glow_source(scene.rgb)) * params.intensity, vec3<f32>(0.0));
    return vec4<f32>(rgb, scene.a);
}
