// LIGHTING WP1: the screen-space bounce, composed into ATMOSPHERE's occlusion
// gather only when a scene selects global illumination. The horizon search is
// unchanged: each sector that blocks also contributes the blocker's lit colour,
// and the occlusion value written beside it is the value without the bounce.
@group(0) @binding(9) var bounce_colour: texture_2d<f32>;
@group(0) @binding(10) var<uniform> bounce_exposure: vec4<f32>;
@group(0) @binding(12) var bounce_previous: texture_2d<f32>;
@group(0) @binding(13) var bounce_history_out: texture_storage_2d<rgba16float, write>;

// How bright a sample may be, over the exposure's white, before it counts as a lamp's body.
const BRIGHTEST_BOUNCE: f32 = 2.0;

var<private> bounce_sum: vec3<f32>;
var<private> bounce_weight: f32;

fn bounce_point(at: vec2<i32>) -> vec3<f32> {
    let upper = vec2<i32>(frame.extent) - 1;
    let clamped = clamp(at, vec2(0), upper);
    return point_at(vec2<f32>(clamped) + 0.5, textureLoad(device_depth, clamped, 0));
}

// One blocking sector's share of the horizon. The blocker's radiance is the
// frame's lit opaque colour at the sample, divided by the storage scale it was
// written with. A blocker that faces away from the receiver adds darkness.
fn sample_contact(position: vec2<f32>, normal: vec3<f32>, delta: vec3<f32>, falloff: f32, cosine: f32, sectors: u32) {
    // Weighted in a different order from the occlusion's own sum, so the
    // compiler keeps that sum's arithmetic exactly as it is without the bounce.
    let share = f32(countOneBits(sectors)) * (cosine * falloff);
    if share <= 0.0 { return; }
    let at = vec2<i32>(position);
    // A sample close by has no normal yet.
    var surface = normal;
    if all(normal == vec3(0.0)) {
        let here = bounce_point(at);
        surface = cross(bounce_point(at + vec2(0, 1)) - here, bounce_point(at + vec2(1, 0)) - here);
    }
    let length_squared = dot(surface, surface);
    var facing = 1.0;
    if length_squared > 1e-20 {
        facing = smoothstep(0.0, 0.25, dot(surface * inverseSqrt(length_squared), -normalize(delta)));
    }
    let stored = max(textureLoad(bounce_colour, at, 0).rgb, vec3(0.0));
    let radiance = stored / max(bounce_exposure.x, 1e-30);
    // A glint or a lamp seen on screen is bounded as one bright sample: its
    // weight falls once it is brighter than the exposure's white.
    let luminance = dot(radiance, vec3(0.2126, 0.7152, 0.0722));
    let white = max(bounce_exposure.y, 1e-30);
    let bound = share / (1.0 + luminance / white);
    // Where nothing but a lamp's own body blocks, its weight cancels out, and a few samples of it
    // would paint streaks on the ceiling above. Its light is the lamp's to give.
    let kept = 1.0 - smoothstep(BRIGHTEST_BOUNCE, 3.0 * BRIGHTEST_BOUNCE, luminance / white);
    bounce_sum += radiance * (kept * bound * facing);
    bounce_weight += bound;
}

// The blocked directions' light, already weighted by how much the occlusion
// value removes: the light step adds it where the far field was taken away.
fn store_contact(texel: vec2<i32>, visibility: f32) {
    var light = vec3(0.0);
    if bounce_weight > 0.0 {
        light = bounce_sum / bounce_weight * (1.0 - visibility);
    }
    textureStore(gathered_out, texel, vec4(min(light, vec3(65504.0)), visibility));
}

// Settle the occlusion and the bounce together. They lie on the same surfaces, and move with them.
@compute @workgroup_size(8, 8)
fn resolve_bounce(@builtin(global_invocation_id) id: vec3<u32>) {
    let extent = ambient_extent(frame);
    if any(id.xy >= extent) { return; }
    let texel = vec2<i32>(id.xy);
    let surface = surface_at(texel, 0);
    if surface.depth == 0.0 {
        textureStore(history_out, texel, vec4(1.0, 0.0, 0.0, 0.0));
        textureStore(bounce_history_out, texel, vec4(0.0));
        return;
    }
    let point = point_at(surface.pixel, surface.depth);
    var minimum = vec4(1e30);
    var maximum = vec4(0.0);
    var sum = vec4(0.0);
    var total = vec2(0.0);
    // The bounce varies more slowly than contact. Filter it over a wider footprint on the same surface,
    // with the occlusion's plane test, and over the places that looked around in this picture.
    for (var y = -2; y <= 2; y++) {
        for (var x = -2 + ((texel.x + gathered_first(texel.y + y)) & 1); x <= 2; x += 2) {
            let at = texel + vec2(x, y);
            if !ambient_in_bounds(at, extent) { continue; }
            let weight = same_surface(surface, point, at);
            if weight < 0.01 { continue; }
            let tap = textureLoad(gathered, at, 0);
            let beside = abs(x) <= 1 && abs(y) <= 1;
            minimum = min(minimum, vec4(tap.rgb, select(1.0, tap.a, beside)));
            maximum = max(maximum, vec4(tap.rgb, select(0.0, tap.a, beside)));
            let share = vec2(weight, select(0.0, weight, beside));
            sum += tap * share.xxxy;
            total += share;
        }
    }
    let known = total > vec2(0.0);
    var result = select(vec4(vec3(0.0), 1.0), sum / max(total.xxxy, vec4(1e-6)), known.xxxy);
    let before = history_taps(surface, point);
    var history = vec4(0.0);
    var weights = 0.0;
    for (var i = 0; i < 4; i++) {
        let at = before.first + vec2(i & 1, i >> 1u);
        let tap = textureLoad(previous_history, at, 0).xy;
        let weight = before.weights[i] * ambient_depth_weight(tap.y, before.depth);
        history += vec4(textureLoad(bounce_previous, at, 0).rgb, tap.x) * weight;
        weights += weight;
    }
    if weights > 0.001 {
        let old = history / weights;
        result = select(old, mix(clamp(old, minimum, maximum), result, 2.0 / f32(frame.settle + 1u)), known.xxxy);
    }
    textureStore(history_out, texel, vec4(result.a, surface.depth, 0.0, 0.0));
    textureStore(bounce_history_out, texel, vec4(result.rgb, surface.depth));
}
