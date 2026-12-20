// Light before contact and the part blocked by it, in the same scene units.
// Keep the original value for highlight bounds and the loss for transmission.
struct AmbientResponse {
    indirect: vec3<f32>,
    loss: vec3<f32>,
}

struct AmbientHalfColour {
    nearest: vec3<f32>,
    down: vec3<f32>,
}

fn ambient_half(colour: vec3<f32>) -> AmbientHalfColour {
    let rg = pack2x16float(colour.rg);
    let b = pack2x16float(vec2(colour.b, 0.0));
    let nearest = vec3(unpack2x16float(rg), unpack2x16float(b).x);
    let bits = vec3(rg & 0xffffu, rg >> 16u, b);
    let down = bits - select(vec3(0u), vec3(1u), nearest > colour);
    return AmbientHalfColour(nearest, vec3(unpack2x16float(down.r | (down.g << 16u)),
                                           unpack2x16float(down.b).x));
}

fn ambient_highlight_peak(before: vec3<f32>, after: vec3<f32>) -> f32 {
    let peak = max(before.r, max(before.g, before.b));
    let ratio = after / select(before, vec3(1.0), before == vec3(0.0));
    let required = peak * max(ratio.r, max(ratio.g, ratio.b));
    var packed = pack2x16float(vec2(required, 0.0));
    if any(after * peak > before * unpack2x16float(packed).x) {
        packed += 1u;
    }
    return unpack2x16float(packed).x;
}

fn ambient_output(aerial: vec3<f32>, loss: vec3<f32>,
                  world_position: vec3<f32>, pixel: vec4<f32>) -> vec4<f32> {
    let scale = scene_storage_scale();
    let stored = aerial * scale;
    let upper = clamp(stored, vec3(0.0), vec3(MAX_FINITE_HALF));
    if all(loss == vec3(0.0)) { return vec4(upper, 1.0); }
    // Aerial scatter and direct and emissive radiance have no occlusion loss.
    let lower = clamp(stored - ambient_transmission(world_position, pixel) * loss * scale,
                      vec3(0.0), upper);
    let upper_peak = max(upper.r, max(upper.g, upper.b));
    if scene_exposure.x * scene_exposure.y >= upper_peak / 0.76 {
        return vec4(lower, 1.0);
    }
    let before = ambient_half(upper);
    let after = ambient_half(lower);
    // Neutral Highlights can lift a weaker channel when the peak fades faster
    // than that channel. Reduce only the peak's occlusion enough to keep every
    // stored channel/peak ratio bounded by the unoccluded ratio. Do this on
    // binary16 values for both attachment conversion modes: Metal truncates
    // positive colours, while a target can also round them to nearest.
    let kept_peak = max(ambient_highlight_peak(before.nearest, after.nearest),
                        ambient_highlight_peak(before.down, after.down));
    // Leave conversion to the colour attachment, just as on the off path.
    let adjusted = select(lower, max(lower, vec3(kept_peak)), upper == vec3(upper_peak));
    return vec4(min(upper, adjusted), 1.0);
}
