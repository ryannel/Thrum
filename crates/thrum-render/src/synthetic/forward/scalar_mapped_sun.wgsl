fn caster_gap(index: u32, receiver: CascadeReceiver, texel: vec2<i32>, size: f32,
    phase: vec2<f32>) -> f32 {
    let uv = (vec2<f32>(texel) + 0.5 + phase) / size;
    let delta = uv - receiver.uv;
    let depth = textureLoad(shadow_maps, texel, i32(index), 0);
    let gap = depth - receiver.depth - dot(receiver.gradient, delta);
    let tolerance = receiver.epsilon + receiver.tolerance_per_uv * length(delta);
    if depth <= 0.0 || depth <= receiver.depth + receiver.epsilon || gap <= max(receiver.bias, tolerance) {
        return 0.0;
    }
    return gap / receiver.metres_to_depth;
}

fn nearest_blocker(index: u32, receiver: CascadeReceiver, size: f32, radius: f32, lower: f32,
    upper: f32) -> vec2<f32> {
    var nearest = NO_BLOCKER;
    var centre_gap = 0.0;
    for (var tap = 0u; tap < 9u; tap++) {
        let offset = select(SHADOW_DISK[(tap * 4u + 1u) % 32u], vec2(0.0), tap == 0u);
        let pixel = receiver.uv * size + offset * radius;
        if any(pixel < vec2(0.0)) || any(pixel >= vec2(size)) { continue; }
        let gap = caster_gap(index, receiver, vec2<i32>(pixel), size, vec2(0.0));
        if tap == 0u { centre_gap = gap; }
        if gap > lower && gap <= upper { nearest = min(nearest, gap); }
    }
    return vec2(nearest, centre_gap);
}

// For the minimum footprint each map texel is integrated once. Fractional
// footprint coverage keeps the ramp continuous across the snapped raster.
fn contact_filter(layer: u32, receiver: CascadeReceiver, size: f32, lower: f32, upper: f32,
    phase: vec2<f32>) -> f32 {
    let centre = receiver.uv * size - phase;
    let lo = centre - SUN_MIN_FILTER_RADIUS;
    let hi = centre + SUN_MIN_FILTER_RADIUS;
    let first = floor(lo);
    var lit = 0.0;
    for (var y = 0u; y < 4u; y++) {
        for (var x = 0u; x < 4u; x++) {
            let sample = first + vec2(f32(x), f32(y));
            let weight = max(vec2(0.0), min(hi, sample + 1.0) - max(lo, sample));
            let texel = vec2<i32>(clamp(sample, vec2(0.0), vec2(size - 1.0)));
            let gap = caster_gap(layer, receiver, texel, size, phase);
            lit += weight.x * weight.y * select(0.0, 1.0, gap <= lower || gap > upper);
        }
    }
    let width = 2.0 * SUN_MIN_FILTER_RADIUS;
    return lit / (width * width);
}

fn filter_outline(layer: u32, receiver: CascadeReceiver, size: f32, radius: f32,
    lower: f32, upper: f32, phase: vec2<f32>) -> f32 {
    if radius <= SUN_MIN_FILTER_RADIUS {
        return contact_filter(layer, receiver, size, lower, upper, phase);
    }
    var visible = 0.0;
    // Nine bilinear taps spread the minimum footprint over neighbouring texels.
    for (var tap = 0u; tap < 9u; tap++) {
        let offset = select(SHADOW_DISK[(tap * 4u + 1u) % 32u], vec2(0.0), tap == 0u);
        let pixel = receiver.uv * size + offset * radius - phase - 0.5;
        let first = floor(pixel);
        let blend = fract(pixel);
        for (var corner = 0u; corner < 4u; corner++) {
            let step = vec2(f32(corner & 1u), f32(corner >> 1u));
            let texel = vec2<i32>(clamp(first + step, vec2(0.0), vec2(size - 1.0)));
            let weights = mix(1.0 - blend, blend, step);
            let gap = caster_gap(layer, receiver, texel, size, phase);
            visible += weights.x * weights.y * select(0.0, 1.0, gap <= lower || gap > upper);
        }
    }
    return visible / 9.0;
}
