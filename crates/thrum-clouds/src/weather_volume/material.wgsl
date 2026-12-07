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
        // Keep a dim, optically thin transition around the eroded shell.
        // Fade it to zero with the profile rather than hardening it at
        // the noise threshold. It can never exceed the uneroded bound.
        return max(pow(surviving, PLUME_EDGE_POWER), PLUME_EDGE_FLOOR * profile * profile);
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
