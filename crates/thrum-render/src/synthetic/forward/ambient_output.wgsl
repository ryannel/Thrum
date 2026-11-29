struct AmbientColours {
    unoccluded: vec3<f32>,
    occluded: vec3<f32>,
}

fn bounded_radiance(colour: vec3<f32>) -> vec3<f32> {
    let finite = select(vec3(0.0), colour, colour >= vec3(0.0));
    return min(finite, vec3(3.402823e38));
}

fn ambient_half(colour: vec3<f32>) -> vec3<f32> {
    return vec3(unpack2x16float(pack2x16float(colour.rg)),
                unpack2x16float(pack2x16float(vec2(colour.b, 0.0))).x);
}

fn ambient_output(direct: vec3<f32>, indirect: AmbientColours, emission: vec3<f32>,
                  world_position: vec3<f32>, pixel: vec4<f32>) -> vec4<f32> {
    let unoccluded = bounded_radiance(direct + indirect.unoccluded + emission);
    let aerial = aerial_colour(unoccluded, world_position, pixel);
    let scale = scene_storage_scale();
    let stored = aerial * scale;
    let upper = clamp(stored, vec3(0.0), vec3(MAX_FINITE_HALF));
    let loss = max(vec3(0.0), indirect.unoccluded - indirect.occluded);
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
    let peak = max(before.r, max(before.g, before.b));

    // Neutral Highlights can lift a weaker channel when the peak fades faster
    // than that channel. Reduce only the peak's occlusion enough to keep every
    // stored channel/peak ratio bounded by the unoccluded ratio. Do this on
    // binary16 values, since storage rounding itself can change those ratios.
    let ratio = after / select(before, vec3(1.0), before == vec3(0.0));
    let required = peak * max(ratio.r, max(ratio.g, ratio.b));
    var packed = pack2x16float(vec2(required, 0.0));
    let rounded = unpack2x16float(packed).x;
    if any(after * peak > before * rounded) {
        packed += 1u;
    }
    let kept_peak = unpack2x16float(packed).x;
    // Leave conversion to the colour attachment, just as on the off path.
    let adjusted = select(lower, max(lower, vec3(kept_peak)), before == vec3(peak));
    return vec4(min(upper, adjusted), 1.0);
}
