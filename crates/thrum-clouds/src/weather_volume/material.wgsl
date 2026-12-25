// The one edge of heaped cloud. The view, the Sun's path, the near medium and the model's
// `plume_edge_density` all make density here, so that a cloud shades what it is seen to hide.
fn weather_firm(profile: f32, threshold: f32) -> f32 {
    // Break the exposed transition into frays without cutting through
    // dense saddles or perforating the whole body of a waning bank.
    let edge = select(threshold,
        threshold * (PLUME_EXPOSURE.x
            + PLUME_EXPOSURE.y * smoothstep(PLUME_EXPOSED_RANGE.x, PLUME_EXPOSED_RANGE.y, profile)
            - PLUME_EXPOSURE.z * smoothstep(PLUME_SHELTERED_RANGE.x, PLUME_SHELTERED_RANGE.y, profile)),
        WEATHER_SHARED_KEYS);
    let surviving = clamp((profile - edge) / (1.0 - edge), 0.0, 1.0);
    if WEATHER_SHARED_KEYS && threshold > 0.0 {
        // Feather thin wisps smoothly into open sky while keeping full
        // cumulus weight in thick cores, with no opaque perimeter skirt.
        return pow(surviving, mix(PLUME_EDGE_POWER.x, PLUME_EDGE_POWER.y,
            smoothstep(PLUME_WISP_RANGE.x, PLUME_WISP_RANGE.y, profile)));
    }
    return pow(surviving, HEAPED_FIRM_POWER);
}

// Suppress the lower tail of the threshold variation in weak material.
// Otherwise isolated low-threshold pockets become opaque dots below a bank.
fn weather_filtered_firm(profile: f32, thresholds: vec2<f32>) -> f32 {
    let mean = thresholds.y;
    var threshold = thresholds.x;
    if WEATHER_SHARED_KEYS && mean > 0.0 {
        let limits = PLUME_COHERENCE_RANGE * mean;
        threshold = mix(mean, threshold, smoothstep(limits.x, limits.y, profile));
    }
    return weather_firm(profile, threshold);
}
