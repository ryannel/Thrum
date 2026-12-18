struct GroundBandMapping {
    region: vec4<f32>,
    top_m: f32,
    border_m: f32,
    padding: vec2<f32>, // optional reflected Sun plane and validity
}

// The fourth coefficient uses the angle from the virtual eye of this
// level. A different level or an ordinary band cannot use that kernel.
fn ground_reflected_sun(level:f32)->bool {
    let survey=ground_band_mapping.padding;
    return survey.y==1.0 && abs(level-survey.x)<0.001;
}

// Return the optical-depth factor, the surface visibility, and the band's
// weight. Ground and height endpoints are at texel centres.
fn ground_band_sample(point: vec3<f32>) -> vec3<f32> {
    if !cloud_path_supported() { return vec3(1.0, 1.0, 0.0); }
    let region = ground_band_mapping.region;
    let edge = min(point.xz - region.xy, region.zw - point.xz);
    let border = min(edge.x, edge.y);
    if border <= 0.0 { return vec3(1.0, 1.0, 0.0); }
    let size = vec3<f32>(textureDimensions(ground_band));
    let uv = ((point.xz - region.xy) / (region.zw - region.xy) * (size.xy - 1.0) + 0.5) / size.xy;
    let ground = textureSampleLevel(ground_band, aerial_sampler, vec3(uv, 0.5 / size.z), 0.0).g;
    let top = ground_band_mapping.top_m;
    let height = point.y - ground;
    if height >= top { return vec3(1.0, 1.0, 0.0); }
    let level = (clamp(height / top, 0.0, 1.0) * (size.z - 1.0) + 0.5) / size.z;
    let band = textureSampleLevel(ground_band, aerial_sampler, vec3(uv, level), 0.0);
    // The producer samples the 2D field at the top nodes. Where their
    // horizontal interpolation differs from the field at the receiver, fade
    // that residual in the last metre to meet the actual field continuously.
    let top_weight = smoothstep(0.0, 1.0, top - height);
    let border_weight = smoothstep(0.0, ground_band_mapping.border_m, border);
    return vec3(exp(-max(0.0, band.r)), band.b, border_weight * top_weight);
}

fn cloud_factor(point: vec3<f32>) -> f32 {
    let band = ground_band_sample(point);
    if band.z >= 1.0 { return band.x; }
    return mix(cloud_plane_factor(point), band.x, band.z);
}
