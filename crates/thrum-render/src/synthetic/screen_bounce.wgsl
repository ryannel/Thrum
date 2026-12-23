// LIGHTING WP1: the screen-space bounce, composed into ATMOSPHERE's occlusion
// gather only when a scene selects global illumination. The horizon search is
// unchanged: each sector that blocks also contributes the blocker's lit colour,
// and the occlusion value written beside it is the value without the bounce.
@group(0) @binding(9) var bounce_colour: texture_2d<f32>;
@group(0) @binding(10) var<uniform> bounce_exposure: vec4<f32>;
@group(0) @binding(11) var bounce_gathered: texture_storage_2d<rgba32float, write>;
@group(0) @binding(12) var bounce_previous: texture_2d<f32>;
@group(0) @binding(13) var bounce_history_out: texture_storage_2d<rgba32float, write>;
@group(0) @binding(14) var bounce_input: texture_2d<f32>;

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
fn sample_contact(position: vec2<f32>, delta: vec3<f32>, falloff: f32, cosine: f32, sectors: u32) {
    // Weighted in a different order from the occlusion's own sum, so the
    // compiler keeps that sum's arithmetic exactly as it is without the bounce.
    let share = f32(countOneBits(sectors)) * (cosine * falloff);
    if share <= 0.0 { return; }
    let at = vec2<i32>(position);
    let here = bounce_point(at);
    let across = bounce_point(at + vec2(1, 0)) - here;
    let below = bounce_point(at + vec2(0, 1)) - here;
    let surface = cross(below, across);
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
fn store_contact(texel: vec2<i32>, value: vec4<f32>) {
    textureStore(gathered, texel, value);
    var light = vec3(0.0);
    if bounce_weight > 0.0 {
        light = bounce_sum / bounce_weight * (1.0 - value.x);
    }
    textureStore(bounce_gathered, texel, vec4(light, 0.0));
}

@compute @workgroup_size(8, 8)
fn resolve_bounce(@builtin(global_invocation_id) id: vec3<u32>) {
    let extent = ambient_extent(frame);
    if any(id.xy >= extent) { return; }
    let texel = vec2<i32>(id.xy);
    let centre = textureLoad(geometry, texel, 0);
    if centre.y == 0.0 {
        textureStore(bounce_history_out, texel, vec4(0.0));
        return;
    }
    let raster_pixel = ambient_sample_pixel(texel, frame);
    let pixel = vec2<f32>(raster_pixel) + 0.5;
    let point = point_at(pixel, centre.y);
    let normal = oct_decode(centre.zw);
    let own = textureLoad(bounce_input, texel, 0).rgb;
    var minimum = own;
    var maximum = own;
    var sum = own;
    var total = 1.0;
    // The bounce varies more slowly than contact. Filter it over a wider
    // footprint on the same surface, with the occlusion's plane test.
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            if x == 0 && y == 0 { continue; }
            let at = texel + vec2(x, y);
            if !ambient_in_bounds(at, extent) { continue; }
            let tap = textureLoad(geometry, at, 0);
            if tap.y <= 0.0 { continue; }
            let d = point_at(vec2<f32>(ambient_sample_pixel(at, frame)) + 0.5, tap.y) - point;
            let across = abs(dot(normal, d));
            let alignment = smoothstep(0.7, 0.95, dot(normal, oct_decode(tap.zw)));
            let weight = alignment * (1.0 - smoothstep(0.035, 0.2, across / max(1e-5, length(d))));
            if weight < 0.01 { continue; }
            let colour = textureLoad(bounce_input, at, 0).rgb;
            if abs(x) <= 1 && abs(y) <= 1 {
                minimum = min(minimum, colour);
                maximum = max(maximum, colour);
            }
            sum += colour * weight;
            total += weight;
        }
    }
    var result = sum / total;
    minimum = min(minimum, result);
    maximum = max(maximum, result);
    if frame.valid != 0u {
        let previous = frame.previous * vec4(point + frame.camera.xyz, 1.0);
        let motion_at = textureLoad(motion, raster_pixel, 0).xy;
        let previous_pixel = ambient_previous_pixel(pixel, motion_at, frame);
        let previous_extent = (frame.written_extent + 1u) / 2u;
        let index = (previous_pixel - 1.5) / 2.0;
        let first = vec2<i32>(floor(index));
        let fraction = fract(index);
        var history = vec3(0.0);
        var weights = 0.0;
        if previous.w > 0.0 {
            for (var y = 0; y <= 1; y++) {
                for (var x = 0; x <= 1; x++) {
                    let at = first + vec2(x, y);
                    if !ambient_in_bounds(at, previous_extent) { continue; }
                    let tap = textureLoad(bounce_previous, at, 0);
                    let spatial = mix(1.0 - fraction, fraction, vec2<f32>(f32(x), f32(y)));
                    let weight = spatial.x * spatial.y * ambient_depth_weight(tap.w, previous.z / previous.w);
                    history += tap.rgb * weight;
                    weights += weight;
                }
            }
        }
        if weights > 0.001 {
            let old = clamp(history / weights, minimum, maximum);
            result = mix(old, result, 2.0 / f32(frame.settle + 1u));
        }
    }
    textureStore(bounce_history_out, texel, vec4(result, centre.y));
}
