//! HDR lens bloom (Jimenez 2014): 13-tap downsample, 9-tap tent upsample,
//! and energy-preserving mix into scene-linear colour at output extent.

struct BloomCompositeParams {
    intensity: f32,
    inv_levels: f32,
    padding0: f32,
    padding1: f32,
}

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
    let bloom = tent_sample(in.uv) * params.inv_levels;
    let rgb = mix(scene.rgb, bloom, params.intensity);
    return vec4<f32>(rgb, scene.a);
}
