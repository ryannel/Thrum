// The chart meter and this volume represent the same submitted sky.
@group(0) @binding(17) var<uniform> sky_air: EnvironmentLight;

fn volume_sky_light() -> vec2<f32> {
    if cloud_field.far.z == 0.0 || sky_air.sky_diffuse[2].w == 0.0 { return vec2(0.0); }
    let sun = atmosphere.sun_lux.w * dot(atmosphere.colour_brightness.rgb, REC709_LUMA);
    if sun <= 0.0 { return vec2(0.0); }

    // Isotropic in-scatter per unit normal solar irradiance. Estimate the
    // lower hemisphere with the sky transport's Lambert ground, lit by
    // the same diffuse irradiance. An open sky says with a sign that it has no
    // ground, and how much light comes from below it instead. Direct sunlight stays on its own path.
    let upper = sky_air.sky_diffuse[5].w;
    let ground = abs(atmosphere.ground.w) * dot(sky_air.horizontal_irradiance.rgb, REC709_LUMA);
    let diffuse = 0.5 * (upper + ground) / sun;
    // Above the horizon use the same low-Sun interval as the cloud
    // provider. Keep the spectral twilight solution at and below it.
    let day = smoothstep(0.0, 0.04, atmosphere.sun_lux.y);
    return vec2(clamp(diffuse, 0.0, 0.5), day * sky_air.sky_diffuse[4].w);
}

fn volume_sky_cover(world_y: f32) -> f32 {
    // The projected cover at the eye is evidence for the air below
    // the bank. Transition back to clear air through its height range.
    let base = cloud_field.plane_drift.x;
    return 1.0 - smoothstep(base, max(base + 1.0, cloud_field.near.w), world_y);
}
