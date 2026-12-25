// A picture that lies in a sheet of the game's, as a square of its own.
struct Lay {
    // Texels of what the sheet holds of it, and of what was cut off around that.
    origin: vec2<f32>,
    size: vec2<f32>,
    trim: vec2<f32>,
    whole: vec2<f32>,
    page: u32,
    a: u32,
    b: u32,
    c: u32,
}
@group(0) @binding(0) var<uniform> lay_from: Lay;
@group(0) @binding(1) var sheet: texture_2d_array<f32>;
@group(0) @binding(2) var pictures: texture_storage_2d_array<rgba8unorm, write>;

fn texel(at: vec2<f32>) -> vec4<f32> {
    let inside = at - lay_from.trim;
    if any(inside < vec2(0.0)) || any(inside >= lay_from.size) { return vec4(0.0); }
    return textureLoad(sheet, vec2<u32>(lay_from.origin + inside), lay_from.page, 0);
}

fn between(at: vec2<f32>) -> vec4<f32> {
    let low = clamp(at - 0.5, vec2(0.0), max(lay_from.whole - 1.0, vec2(0.0)));
    let first = floor(low);
    let share = low - first;
    let last = min(first + 1.0, max(lay_from.whole - 1.0, vec2(0.0)));
    return mix(mix(texel(first), texel(vec2(last.x, first.y)), share.x),
        mix(texel(vec2(first.x, last.y)), texel(last), share.x), share.y);
}

@compute @workgroup_size(8, 8) fn lay(@builtin(global_invocation_id) id: vec3<u32>) {
    let side = vec2<f32>(textureDimensions(pictures));
    let step = lay_from.whole / side;
    // As many taps as there are texels in one pixel of the square, up to sixteen.
    let taps = u32(clamp(ceil(max(step.x, step.y)), 1.0, 4.0));
    var sum = vec4(0.0);
    for (var y = 0u; y < taps; y++) {
        for (var x = 0u; x < taps; x++) {
            let place = (vec2<f32>(id.xy) + (vec2(f32(x), f32(y)) + 0.5) / f32(taps)) * step;
            sum += between(place);
        }
    }
    let colour = sum / f32(taps * taps);
    textureStore(pictures, id.xy, 0, vec4(sqrt(max(colour.rgb, vec3(0.0))), colour.a));
    // Level, as rough as its material says, and open to the whole sky.
    textureStore(pictures, id.xy, 1, vec4(0.5019608, 0.5019608, 1.0, 1.0));
}
