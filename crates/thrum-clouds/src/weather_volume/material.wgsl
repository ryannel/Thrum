// Multi-scale billow detail and wispy edge breakup toggle, set by the view
// march and light-cache fill from the `cloud billow detail` quality knob.
// Left false in CPU-parity tests and Sun-path passes.
var<private> cloud_billow_detail: bool = false;

fn weather_firm(profile: f32, threshold: f32) -> f32 {
    // Break the exposed transition into frays without cutting through
    // dense saddles or perforating the whole body of a waning bank.
    let exposure = select(PLUME_EXPOSURE, vec3(0.72, 0.32, 0.54), cloud_billow_detail);
    let edge = select(threshold,
        threshold * (exposure.x
            + exposure.y * smoothstep(PLUME_EXPOSED_RANGE.x, PLUME_EXPOSED_RANGE.y, profile)
            - exposure.z * smoothstep(PLUME_SHELTERED_RANGE.x, PLUME_SHELTERED_RANGE.y, profile)),
        WEATHER_SHARED_KEYS);
    let surviving = clamp((profile - edge) / (1.0 - edge), 0.0, 1.0);
    if WEATHER_SHARED_KEYS && threshold > 0.0 {
        if cloud_billow_detail {
            // Feather thin wisps smoothly into open sky while keeping full
            // cumulus weight in thick cores, with no opaque perimeter skirt.
            let power = mix(1.65, PLUME_EDGE_POWER, smoothstep(0.20, 0.66, profile));
            return pow(surviving, power);
        }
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
        let range = select(PLUME_COHERENCE_RANGE, vec2(0.14, 0.36), cloud_billow_detail);
        let limits = range * mean;
        threshold = mix(mean, threshold, smoothstep(limits.x, limits.y, profile));
    }
    return weather_firm(profile, threshold);
}
