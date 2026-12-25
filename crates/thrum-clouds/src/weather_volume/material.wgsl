// The one edge of heaped cloud. The view, the Sun's path, the near medium and the model's
// `plume_edge_density` all make density here, so that a cloud shades what it is seen to hide.
// A plume's second number is the share of its water that has condensed at the sample's height.
fn weather_firm(profile: f32, thresholds: vec2<f32>) -> f32 {
    if WEATHER_SHARED_KEYS {
        if profile <= thresholds.x { return 0.0; }
        return plume_solid(profile, thresholds.x) * thresholds.y;
    }
    return pow(clamp((profile - thresholds.x) / (1.0 - thresholds.x), 0.0, 1.0), HEAPED_FIRM_POWER);
}
