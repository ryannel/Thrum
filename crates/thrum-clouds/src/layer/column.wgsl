fn cloud_column(point: vec3<f32>, footprint: f32, detail: f32, full: bool) -> vec4<f32> {
    let uv = cloud_shape_uv(point);
    var thresholds = vec2(0.0);
    if WEATHER_SHARED_KEYS {
        thresholds = plume_thresholds(point, shape_noise, noise_sampler, cloud.puff_noise, cloud.volume.z, footprint);
    } else {
        thresholds.x = weather_threshold(point, shape_noise, noise_sampler, cloud.puff_noise, cloud.volume.z, cloud.density_profile.x, full);
    }
    return procedural_density(point, footprint, cloud.weather, shape_noise, noise_sampler,
        uv, cloud.bank_noise, cloud.physical.y, detail, cloud.volume.xy, thresholds);
}

fn cloud_coarse_column(point: vec3<f32>, footprint: f32) -> vec4<f32> {
    return cloud_column(point, footprint, cloud.density_profile.x, false);
}
