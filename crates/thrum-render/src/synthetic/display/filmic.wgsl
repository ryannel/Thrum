// Exposed luminance in stops relative to the incident meter's grey.
fn exposed_stops(luminance: f32, storage_inverse_gain: f32) -> f32 {
    return log2(luminance) - log2(max(storage_inverse_gain, 1.17549435e-38)) - log2(ZONE_REFERENCE);
}

// Show `stored` at display luminance `level`, compressing chroma along a line of constant
// luminance. The tightest of six gamut bounds determines one RGB scale.
fn fit_gamut(stored: vec3<f32>, luminance: f32, level: f32, stops: f32, limit: f32) -> vec3<f32> {
    let chroma = stored / luminance - vec3(1.0);
    let high = max(0.0, max(chroma.r, max(chroma.g, chroma.b)));
    let low = max(0.0, -min(chroma.r, min(chroma.g, chroma.b)));
    let gain = 1.10 - 0.66*smoothstep(2.6, 9.0, stops);
    let demand = gain * max(low, high * level / max(1e-6, limit-level));
    let square = demand * demand;
    let curve = inverseSqrt(sqrt(1.0 + square*square));
    // Even pure blue fits uncompressed up to one stop below grey.
    let scale = mix(1.0, gain*curve, smoothstep(-2.0, -1.0, stops));
    return clamp(vec3(level) + chroma*(level*scale), vec3(0.), vec3(limit));
}

// Luminance in stops relative to the incident meter's exposed grey.
// Keep the incident low-light grade through two stops below grey.
// Both branches join at grey with value G and slope contrast. The
// shoulder spends most of its range on surfaces, reserving the top
// six percent for very bright sources.
fn filmic(stored: vec3<f32>, storage_inverse_gain: f32) -> vec3<f32> {
    let luminance = dot(stored, REC709_LUMA);
    if luminance <= 0.0 { return vec3(0.0); }
    let grey = ZONE_REFERENCE;
    if storage_inverse_gain >= luminance / (0.25 * grey) {
        return stored / storage_inverse_gain;
    }
    let contrast = 1.42;
    let stops = exposed_stops(luminance, storage_inverse_gain);
    var level: f32;
    if stops > 0.0 {
        let span = 0.94 - grey;
        let x = stops * (0.69314718 * contrast * grey / span);
        level = grey + span * (1.0 - exp(-x * (1.0 + 0.65*x)))
            + 0.06*smoothstep(16.0, 21.0, stops);
    } else {
        let t = (exp2(stops) - 0.25) / 0.75;
        level = grey * (0.25 + 0.75*t*(1.0 - (contrast - 1.0)*t*(1.0 - t)));
    }
    return fit_gamut(stored, luminance, level, stops, 1.0);
}
